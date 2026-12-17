//! Build-script paired capability opener.
//!
//! This module is the runtime half of
//! [`lean_toolchain::CargoLeanCapability`]. It lets shipped crates open the
//! dylib path their `build.rs` embedded without repeating environment-path
//! lookup and module-initialization names at every call site.
//!
//! The [`LeanBuiltCapability`] descriptor itself is link-free and lives in
//! `lean-toolchain` so the worker parent crate can consume it without
//! relinking `libleanshared`. It is re-exported here for source compatibility.

// Native loading and generic binding require caller-established artifact and
// value contracts. Manifest slot/kind checks are additional diagnostics; they
// cannot establish semantic trust for native code.
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::path::Path;

use super::bundle::BundleLifetime;
use super::exported::lean_signature;
use super::initializer::InitializerName;
use super::preflight::{
    CapabilityManifest, LeanLoaderCheck, LeanLoaderDiagnosticCode, check_manifest, manifest_error_to_lean_error,
    report_into_error,
};
use super::{
    DecodeCallResult, LeanArgs, LeanExported, LeanLibrary, LeanLibraryBundle, LeanLibraryDependency, LeanModule,
    LeanType, LeanTypedArgs, LeanUncheckedExport,
};
use crate::error::{LeanError, LeanResult};
use crate::runtime::LeanRuntime;
use lean_toolchain::{LeanExportSignature, LeanExportSymbolKind, LeanExportType};

// Build-script descriptor lives in `lean-toolchain` (below `lean-rs`) so the
// worker parent crate can construct and consume it without relinking
// `libleanshared`. Re-exported here for the historical `lean_rs::LeanBuiltCapability`
// path.
pub use lean_toolchain::{BuiltCapabilityArtifact, LeanBuiltCapability, LeanBuiltCapabilityError};

fn built_capability_error_to_lean_error(err: &LeanBuiltCapabilityError) -> LeanError {
    LeanError::module_init(err.to_string())
}

/// A capability manifest that a lean-rs build script wrote, embedded in the
/// program when it was built.
///
/// Make one with [`build_manifest!`](crate::build_manifest) and open it with
/// [`LeanCapability::from_build_manifest`].
#[derive(Clone, Copy, Debug)]
pub struct LeanBuildManifest {
    path: &'static str,
    bytes: &'static [u8],
}

impl LeanBuildManifest {
    /// Wrap the manifest a build script wrote; [`build_manifest!`](crate::build_manifest)
    /// is the caller.
    ///
    /// # Safety
    ///
    /// `bytes` must be the manifest that `lean_toolchain::CargoLeanCapability`
    /// wrote at `path` for a capability the program's own build compiled.
    #[doc(hidden)]
    #[must_use]
    pub const unsafe fn __from_build_script(path: &'static str, bytes: &'static [u8]) -> Self {
        Self { path, bytes }
    }
}

/// Embed the capability manifest a lean-rs build script wrote.
///
/// `$env` names the variable the build script set with
/// `cargo:rustc-env`: `LEAN_RS_CAPABILITY_<TARGET>_MANIFEST` unless the
/// script chose another name, as `BuiltLeanCapability::manifest_env_var`
/// reports. The manifest's bytes become part of the program; pass the
/// result to [`LeanCapability::from_build_manifest`].
///
/// ```ignore
/// let capability = lean_rs::LeanCapability::from_build_manifest(
///     runtime,
///     lean_rs::build_manifest!("LEAN_RS_CAPABILITY_MY_CAPABILITY_MANIFEST"),
/// )?;
/// ```
#[macro_export]
macro_rules! build_manifest {
    ($env:literal) => {
        // SAFETY: the build script set `$env` to the manifest it wrote for this
        // program's own capability, and the bytes are read from that file.
        unsafe {
            $crate::LeanBuildManifest::__from_build_script(
                ::core::env!($env),
                ::core::include_bytes!(::core::env!($env)),
            )
        }
    };
}

/// Parse a build-script manifest and check it as
/// [`LeanCapability::from_build_manifest`] requires, loading no native code.
///
/// The manifest must record the Lean header digest this process was built
/// against and the SHA-256 of every dylib it names, and the primary dylib
/// must pass preflight.
pub(super) fn check_build_manifest(path: &Path, bytes: &[u8]) -> LeanResult<CapabilityManifest> {
    let parsed = CapabilityManifest::from_bytes(path, bytes).map_err(manifest_error_to_lean_error)?;
    if parsed.lean_header_sha256.is_none() {
        return Err(manifest_error_to_lean_error(LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::UnsupportedToolchainFingerprint,
            path.display().to_string(),
            format!(
                "Lean capability manifest '{}' records no Lean header digest",
                path.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability",
        )));
    }
    parsed.check_dylib_digests().map_err(manifest_error_to_lean_error)?;
    let report = check_manifest(path, &parsed);
    if !report.is_ok() {
        return Err(report_into_error(report));
    }
    Ok(parsed)
}

/// Opened Lean capability whose dylib path and initializer names came from
/// the build-script pairing.
pub struct LeanCapability<'lean> {
    bundle: LeanLibraryBundle<'lean>,
    initialized_module: InitializerName,
    package: String,
    module: String,
    export_signatures: HashMap<String, LeanExportSignature>,
    /// Lean type of each safe `@[export]` symbol, as the build's reader spelled it.
    export_types: HashMap<String, String>,
}

/// Typed failure from manifest-backed checked export lookup.
#[derive(Debug)]
pub enum LeanCheckedExportError {
    /// The manifest records no Lean type for the requested symbol.
    MissingLeanType { symbol: String },
    /// The recorded Lean type is not the one the Rust signature names.
    LeanTypeMismatch {
        symbol: String,
        /// The Lean type `Args` and `R` name.
        expected: String,
        /// The Lean type the build recorded.
        recorded: String,
    },
    /// The manifest has no trusted signature entry for the requested symbol.
    MissingSignatureMetadata { symbol: String },
    /// The manifest signature does not match the requested Rust call shape.
    SignatureMismatch {
        symbol: String,
        expected: Box<LeanExportSignature>,
        manifest: Box<LeanExportSignature>,
    },
    /// The function or global kind the manifest records, or its recorded Lean
    /// type implies, does not match the dylib.
    SymbolKindMismatch {
        symbol: String,
        manifest: LeanExportSymbolKind,
        actual: LeanExportSymbolKind,
    },
    /// The manifest entry exists, but the symbol is absent from the loaded library.
    MissingSymbol { symbol: String, source: LeanError },
    /// The initialized module could not be reopened before lookup.
    Module(LeanError),
}

impl std::fmt::Display for LeanCheckedExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingLeanType { symbol } => write!(
                f,
                "the capability manifest records no Lean type for export '{symbol}'; if it is an `unsafe` Lean \
                 export, which gets none, bind it with the unsafe `LeanModule::exported_unchecked`"
            ),
            Self::LeanTypeMismatch {
                symbol,
                expected,
                recorded,
            } => write!(
                f,
                "export '{symbol}' has Lean type `{recorded}`, but the Rust signature names `{expected}`"
            ),
            Self::MissingSignatureMetadata { symbol } => {
                write!(f, "missing trusted export signature metadata for symbol '{symbol}'")
            }
            Self::SignatureMismatch {
                symbol,
                expected,
                manifest,
            } => write!(
                f,
                "export signature mismatch for symbol '{symbol}': requested {expected:?}, manifest has {manifest:?}"
            ),
            Self::SymbolKindMismatch {
                symbol,
                manifest,
                actual,
            } => write!(
                f,
                "export symbol kind mismatch for symbol '{symbol}': manifest has {manifest:?}, dylib has {actual:?}"
            ),
            Self::MissingSymbol { symbol, source } => {
                write!(
                    f,
                    "manifest-backed export symbol '{symbol}' is missing from the loaded library: {source}"
                )
            }
            Self::Module(err) => write!(f, "failed to initialize module before checked export lookup: {err}"),
        }
    }
}

impl std::error::Error for LeanCheckedExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::MissingSymbol { source, .. } | Self::Module(source) => Some(source),
            Self::MissingLeanType { .. }
            | Self::LeanTypeMismatch { .. }
            | Self::MissingSignatureMetadata { .. }
            | Self::SignatureMismatch { .. }
            | Self::SymbolKindMismatch { .. } => None,
        }
    }
}

impl<'lean> LeanCapability<'lean> {
    /// Retain all loaded images for the life of the process, including dependencies.
    /// Use before handing initialized code to a longer-lived native registration.
    pub fn pin_for_process(&self) {
        self.bundle.pin_for_process();
    }

    /// Open and initialize the capability whose manifest a lean-rs build
    /// script wrote.
    ///
    /// `manifest` comes from [`build_manifest!`](crate::build_manifest), which
    /// embeds the manifest that `lean_toolchain::CargoLeanCapability` wrote
    /// when the program was built. Before loading native code this checks
    /// that the manifest records the Lean header digest of the Lean that
    /// `lean-rs` was built against, that every dylib it names still has the
    /// SHA-256 the build recorded, and that the primary dylib defines the
    /// initializers and symbols it lists. The libraries stay loaded for the
    /// rest of the process.
    ///
    /// Safe loading trusts the program's own build output, as linking does:
    /// nothing else may rewrite the build's dylibs while the program loads
    /// them.
    ///
    /// # Errors
    ///
    /// Returns [`LeanError`] when the manifest is malformed, records no Lean
    /// header digest or a different one, records no SHA-256 for a dylib or a
    /// different one, fails preflight, or when a library cannot be opened or
    /// its module initializer fails.
    pub fn from_build_manifest(runtime: &'lean LeanRuntime, manifest: LeanBuildManifest) -> LeanResult<Self> {
        let parsed = check_build_manifest(Path::new(manifest.path), manifest.bytes)?;
        // SAFETY: a lean-rs build script wrote this manifest for the program's
        // own build, so its dylibs are native code the program chose to run,
        // built against the Lean headers `check_build_manifest` matched. Each
        // dylib still has the hash the build recorded with its export types,
        // and the bundle stays loaded for the process, so no handle or value
        // outlives its code.
        let bundle = unsafe {
            LeanLibraryBundle::open_with_lifetime(
                runtime,
                parsed.primary_dylib,
                parsed.dependencies,
                BundleLifetime::Process,
            )
        }?;
        Self::from_bundle(
            bundle,
            parsed.package,
            parsed.module,
            parsed.exports,
            parsed.export_types,
        )
    }

    /// Open and initialize exactly one captured capability-manifest snapshot.
    ///
    /// Unlike [`Self::from_build_manifest`], this method checks no dylib
    /// hashes and requires no header digest. Schema, fingerprint and symbol
    /// preflight inspect the same parsed bytes that provide library paths,
    /// checked ABI signatures and export types.
    /// Artifact coordination must span this call, including all initializers;
    /// a captured manifest is storage metadata, not evidence of a loaded ABI.
    ///
    /// # Errors
    /// Returns [`LeanError`] for malformed metadata, preflight failure, or a
    /// dependency/primary load or module-initialization failure.
    /// # Safety
    ///
    /// The actual primary artifact and all transitive dependencies must satisfy
    /// [`LeanLibrary::open`]'s native-code, runtime, initializer, and unload
    /// requirements. Manifest metadata and paths do not establish native trust.
    /// Each recorded export type must be the Lean type of the symbol the
    /// loaded library defines under that name, since [`Self::exported`]
    /// relies on it.
    pub unsafe fn from_manifest_snapshot(
        runtime: &'lean LeanRuntime,
        manifest_path: &Path,
        bytes: &[u8],
    ) -> LeanResult<Self> {
        // SAFETY: the caller attests the actual images and retains normal ownership.
        unsafe { Self::load_snapshot(runtime, manifest_path, bytes, BundleLifetime::Scoped) }
    }

    /// Open a snapshot whose initializers may register process-lifetime callbacks.
    /// Retain each initializer's inputs before it runs, even if a later step fails.
    ///
    /// # Safety
    /// Satisfy [`Self::from_manifest_snapshot`] and keep any external resources used
    /// by registered callbacks valid for the rest of the process.
    ///
    /// # Errors
    /// Reports invalid metadata, loading failures and initializer errors as for [`Self::from_manifest_snapshot`].
    pub unsafe fn from_retained_manifest_snapshot(
        runtime: &'lean LeanRuntime,
        manifest_path: &Path,
        bytes: &[u8],
    ) -> LeanResult<Self> {
        // SAFETY: the caller attests the snapshot and all initializer contracts.
        unsafe { Self::load_snapshot(runtime, manifest_path, bytes, BundleLifetime::Process) }
    }

    /// # Safety
    /// The actual images and manifest custody must satisfy [`Self::from_manifest_snapshot`].
    unsafe fn load_snapshot(
        runtime: &'lean LeanRuntime,
        manifest_path: &Path,
        bytes: &[u8],
        lifetime: BundleLifetime,
    ) -> LeanResult<Self> {
        let manifest = CapabilityManifest::from_bytes(manifest_path, bytes).map_err(manifest_error_to_lean_error)?;
        let report = check_manifest(manifest_path, &manifest);
        if !report.is_ok() {
            return Err(report_into_error(report));
        }
        // SAFETY: the caller attests this snapshot's native images and initialization contract.
        let bundle = unsafe {
            LeanLibraryBundle::open_with_lifetime(runtime, manifest.primary_dylib, manifest.dependencies, lifetime)
        }?;
        Self::from_bundle(
            bundle,
            manifest.package,
            manifest.module,
            manifest.exports,
            manifest.export_types,
        )
    }

    /// Open and initialize a build-script produced Lean capability from a
    /// direct dylib path.
    ///
    /// This compatibility path cannot carry dependency ordering or export
    /// types by itself. Prefer [`Self::from_build_manifest`] for shipped
    /// crates.
    ///
    /// # Errors
    ///
    /// Returns [`LeanError`] when the dylib path cannot be resolved, the
    /// dynamic loader cannot open it, or the configured module initializer
    /// fails.
    /// # Safety
    ///
    /// The actual primary artifact and all transitive dependencies must satisfy
    /// [`LeanLibrary::open`]'s native-code, runtime, initializer, and unload
    /// requirements. Manifest metadata and paths do not establish native trust.
    pub unsafe fn from_build_env(runtime: &'lean LeanRuntime, mut spec: LeanBuiltCapability) -> LeanResult<Self> {
        let dylib_path = spec
            .dylib_path()
            .map_err(|err| built_capability_error_to_lean_error(&err))?;
        let package = spec.take_package_name().ok_or_else(|| {
            LeanError::linking("LeanBuiltCapability is missing the Lake package name; call `.package(...)`")
        })?;
        let module = spec.take_module_name().ok_or_else(|| {
            LeanError::linking("LeanBuiltCapability is missing the root Lean module name; call `.module(...)`")
        })?;
        let dependencies = spec.take_dependencies();
        // SAFETY: the caller established native trust for the primary artifact and dependencies.
        unsafe { Self::open_with_dependencies_and_exports(runtime, dylib_path, package, module, dependencies, [], []) }
    }

    /// Open and initialize a capability from an explicit dylib path and
    /// initializer names.
    ///
    /// # Errors
    ///
    /// Returns [`LeanError`] when the dynamic loader cannot open the dylib or
    /// the configured module initializer fails.
    /// # Safety
    ///
    /// The actual primary artifact and all transitive dependencies must satisfy
    /// [`LeanLibrary::open`]'s native-code, runtime, initializer, and unload
    /// requirements. Manifest metadata and paths do not establish native trust.
    pub unsafe fn open(
        runtime: &'lean LeanRuntime,
        dylib_path: impl AsRef<Path>,
        package: impl Into<String>,
        module: impl Into<String>,
    ) -> LeanResult<Self> {
        let package = package.into();
        let module = module.into();
        // SAFETY: the caller established native trust for the primary artifact and dependencies.
        unsafe { Self::open_with_dependencies_and_exports(runtime, dylib_path, package, module, [], [], []) }
    }

    /// Open and initialize a capability with explicitly described dependency
    /// dylibs.
    ///
    /// This is the runtime form artifact manifests feed. Use
    /// [`LeanCapability::from_build_manifest`] for shipped crates when
    /// build-script metadata is available.
    ///
    /// # Errors
    ///
    /// Returns [`LeanError`] when a dependency or primary dylib cannot be
    /// loaded, or when a dependency or primary module initializer fails.
    /// # Safety
    ///
    /// The actual primary artifact and all transitive dependencies must satisfy
    /// [`LeanLibrary::open`]'s native-code, runtime, initializer, and unload
    /// requirements. Manifest metadata and paths do not establish native trust.
    pub unsafe fn open_with_dependencies(
        runtime: &'lean LeanRuntime,
        dylib_path: impl AsRef<Path>,
        package: impl Into<String>,
        module: impl Into<String>,
        dependencies: impl IntoIterator<Item = LeanLibraryDependency>,
    ) -> LeanResult<Self> {
        // SAFETY: the caller established native trust for the primary artifact and dependencies.
        unsafe { Self::open_with_dependencies_and_exports(runtime, dylib_path, package, module, dependencies, [], []) }
    }

    unsafe fn open_with_dependencies_and_exports(
        runtime: &'lean LeanRuntime,
        dylib_path: impl AsRef<Path>,
        package: impl Into<String>,
        module: impl Into<String>,
        dependencies: impl IntoIterator<Item = LeanLibraryDependency>,
        export_signatures: impl IntoIterator<Item = LeanExportSignature>,
        export_types: impl IntoIterator<Item = LeanExportType>,
    ) -> LeanResult<Self> {
        let package = package.into();
        let module = module.into();
        // SAFETY: the caller established the complete loaded artifact/dependency contract.
        let bundle = unsafe { LeanLibraryBundle::open(runtime, dylib_path, dependencies) }?;
        Self::from_bundle(bundle, package, module, export_signatures, export_types)
    }

    fn from_bundle(
        bundle: LeanLibraryBundle<'lean>,
        package: String,
        module: String,
        export_signatures: impl IntoIterator<Item = LeanExportSignature>,
        export_types: impl IntoIterator<Item = LeanExportType>,
    ) -> LeanResult<Self> {
        let initialized_module = bundle.initialize_module(&package, &module)?.into_initializer();
        let export_signatures = export_signatures
            .into_iter()
            .map(|signature| (signature.symbol().to_owned(), signature))
            .collect();
        let export_types = export_types
            .into_iter()
            .map(|row| (row.symbol().to_owned(), row.lean_type().to_owned()))
            .collect();
        Ok(Self {
            bundle,
            initialized_module,
            package,
            module,
            export_signatures,
            export_types,
        })
    }

    /// Look up an export whose recorded Lean type is the one `Args` and `R`
    /// name.
    ///
    /// The build records the Lean type of each `@[export]` declaration in the
    /// capability manifest, except an `unsafe` one, whose type does not state
    /// all its rules. This lookup spells the Lean type of `Args` and
    /// `R` through [`LeanType`] and returns a handle only when the two
    /// spellings are equal: `(u64, Vec<String>)` to `LeanIo<()>` binds to
    /// `UInt64 → Array String → IO Unit`. The handle's `call` is safe.
    ///
    /// The first lookup pins the capability's libraries for the rest of the
    /// process, so values a call returns stay valid after the capability
    /// drops.
    ///
    /// # Errors
    ///
    /// Returns [`LeanCheckedExportError::MissingLeanType`] when the manifest
    /// records no Lean type for `name`, as for an `unsafe` export,
    /// [`LeanCheckedExportError::LeanTypeMismatch`] when the recorded type
    /// differs, [`LeanCheckedExportError::SymbolKindMismatch`] when the type
    /// implies a function but the library holds a global or the reverse, and
    /// [`LeanCheckedExportError::MissingSymbol`] when the library does not
    /// export `name` or holds it as a scalar global, which lean-rs cannot
    /// read.
    pub fn exported<Args, R>(&self, name: &str) -> Result<LeanExported<'lean, '_, Args, R>, LeanCheckedExportError>
    where
        Args: LeanArgs<'lean> + LeanTypedArgs,
        R: DecodeCallResult<'lean> + LeanType,
    {
        let recorded = self
            .export_types
            .get(name)
            .ok_or_else(|| LeanCheckedExportError::MissingLeanType {
                symbol: name.to_owned(),
            })?;
        let expected = lean_signature::<Args, R>();
        if &expected != recorded {
            return Err(LeanCheckedExportError::LeanTypeMismatch {
                symbol: name.to_owned(),
                expected,
                recorded: recorded.clone(),
            });
        }
        // Lean compiles a nullary export that is not `IO` to a global and
        // every other export to a function. Checking the kind here means a
        // global the symbol table failed to list is refused, not called.
        let expected_kind = if Args::ARITY == 0 && !R::EXPECTS_IO_RESULT {
            LeanExportSymbolKind::Global
        } else {
            LeanExportSymbolKind::Function
        };
        let actual_kind = self.symbol_kind(name);
        if expected_kind != actual_kind {
            return Err(LeanCheckedExportError::SymbolKindMismatch {
                symbol: name.to_owned(),
                manifest: expected_kind,
                actual: actual_kind,
            });
        }
        self.pin_for_process();
        // SAFETY: the recorded Lean type equals the one `Args` and `R` name,
        // and the capability's constructor ensured the record describes the
        // loaded symbol. Its kind was checked above.
        let unchecked = unsafe { self.bind_unchecked::<Args, R>(name) }?;
        // SAFETY: as above; this is the check `from_checked` requires.
        Ok(unsafe { LeanExported::from_checked(unchecked) })
    }

    /// Look up an exported symbol only if trusted manifest ABI metadata
    /// exactly matches the requested Rust call shape.
    ///
    /// C-slot metadata checks representation and ownership. It does not
    /// distinguish boxed value layouts or establish native semantic types.
    ///
    /// # Safety
    ///
    /// The native symbol must implement the complete Lean argument/result
    /// contracts selected by `Args` and `R`, including nested boxed layouts,
    /// scalar refinements, callbacks, runtime identity, and ownership. Each
    /// invocation must also satisfy [`LeanUncheckedExport::call`]'s
    /// requirements.
    ///
    /// # Errors
    ///
    /// Returns [`LeanCheckedExportError`] when metadata is missing, the Rust
    /// shape disagrees with the manifest, the manifest's function/global kind
    /// disagrees with the loaded dylib, or the symbol cannot be resolved.
    pub unsafe fn exported_by_abi<Args, R>(
        &self,
        name: &str,
    ) -> Result<LeanUncheckedExport<'lean, '_, Args, R>, LeanCheckedExportError>
    where
        Args: LeanArgs<'lean>,
        R: DecodeCallResult<'lean>,
    {
        self.check_export_shape::<Args, R>(name)?;
        // SAFETY: the caller established the complete native value contract.
        // Slot metadata and the loaded function/global kind were checked above.
        unsafe { self.bind_unchecked::<Args, R>(name) }
    }

    /// Resolve `name` in the initialized module without checking its type.
    ///
    /// # Safety
    ///
    /// As for [`LeanModule::exported_unchecked`].
    unsafe fn bind_unchecked<Args, R>(
        &self,
        name: &str,
    ) -> Result<LeanUncheckedExport<'lean, '_, Args, R>, LeanCheckedExportError>
    where
        Args: LeanArgs<'lean>,
        R: DecodeCallResult<'lean>,
    {
        // Construction already initialized this exact module in the still-owned
        // library. Binding does not need to enter its native initializer again.
        let module = LeanModule::new(self.bundle.library(), self.initialized_module.clone());
        // SAFETY: the caller established the complete native value contract.
        unsafe { module.exported_unchecked::<Args, R>(name) }.map_err(|source| LeanCheckedExportError::MissingSymbol {
            symbol: name.to_owned(),
            source,
        })
    }

    fn symbol_kind(&self, name: &str) -> LeanExportSymbolKind {
        if self.library().globals().contains(name) {
            LeanExportSymbolKind::Global
        } else {
            LeanExportSymbolKind::Function
        }
    }

    pub(super) fn check_export_shape<Args, R>(&self, name: &str) -> Result<(), LeanCheckedExportError>
    where
        Args: LeanArgs<'lean>,
        R: DecodeCallResult<'lean>,
    {
        let manifest =
            self.export_signatures
                .get(name)
                .ok_or_else(|| LeanCheckedExportError::MissingSignatureMetadata {
                    symbol: name.to_owned(),
                })?;
        let expected = match manifest.kind() {
            LeanExportSymbolKind::Function => {
                LeanExportSignature::function(name, Args::export_abi_args(), R::export_abi_return())
            }
            LeanExportSymbolKind::Global if Args::ARITY == 0 && !R::EXPECTS_IO_RESULT => {
                LeanExportSignature::global(name, R::export_abi_return())
            }
            LeanExportSymbolKind::Global => {
                LeanExportSignature::function(name, Args::export_abi_args(), R::export_abi_return())
            }
        };
        if &expected != manifest {
            return Err(LeanCheckedExportError::SignatureMismatch {
                symbol: name.to_owned(),
                expected: Box::new(expected),
                manifest: Box::new(manifest.clone()),
            });
        }

        let actual_kind = self.symbol_kind(name);
        if manifest.kind() != actual_kind {
            return Err(LeanCheckedExportError::SymbolKindMismatch {
                symbol: name.to_owned(),
                manifest: manifest.kind(),
                actual: actual_kind,
            });
        }

        Ok(())
    }

    /// Return an initialized module handle.
    ///
    /// Lean module initializers are idempotent, so obtaining the handle after
    /// construction is cheap and safe.
    ///
    /// # Errors
    ///
    /// Returns [`LeanError`] if the module initializer unexpectedly fails when
    /// invoked again.
    pub fn module(&self) -> LeanResult<LeanModule<'lean, '_>> {
        self.bundle.initialize_module(&self.package, &self.module)
    }

    /// Borrow the underlying library for advanced symbol access.
    #[must_use]
    pub fn library(&self) -> &LeanLibrary<'lean> {
        self.bundle.library()
    }

    /// Borrow the bundle that anchors this capability and its dependencies.
    #[must_use]
    pub fn bundle(&self) -> &LeanLibraryBundle<'lean> {
        &self.bundle
    }

    /// Lake package name used by the initializer.
    #[must_use]
    pub fn package_name(&self) -> &str {
        &self.package
    }

    /// Root Lean module name used by the initializer.
    #[must_use]
    pub fn module_name(&self) -> &str {
        &self.module
    }

    /// Trusted export signatures parsed from the capability manifest.
    pub fn export_signatures(&self) -> impl Iterator<Item = &LeanExportSignature> {
        self.export_signatures.values()
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::{
        BuiltCapabilityArtifact, CapabilityManifest, LeanBuiltCapability, LeanBuiltCapabilityError,
        LeanLibraryDependency,
    };
    use crate::module::test_dir::{TempDir, temp_dir};
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn built_capability_path_is_resolved_without_runtime_env() {
        let spec = LeanBuiltCapability::path("/tmp/libcap.so")
            .env_var("LEAN_RS_CAPABILITY_CAP_DYLIB")
            .package("pkg")
            .module("Cap");

        let path = match spec.dylib_path() {
            Ok(path) => path,
            Err(err) => panic!("expected path, got {err}"),
        };
        assert_eq!(path, std::path::PathBuf::from("/tmp/libcap.so"));
        assert_eq!(spec.package_name(), Some("pkg"));
        assert_eq!(spec.module_name(), Some("Cap"));
    }

    #[test]
    fn missing_runtime_env_is_typed() {
        let spec = LeanBuiltCapability::env("LEAN_RS_TEST_MISSING_CAPABILITY_DYLIB")
            .package("pkg")
            .module("Cap");
        let err = match spec.dylib_path() {
            Ok(path) => panic!("expected missing env error, got {}", path.display()),
            Err(err) => err,
        };
        assert!(matches!(
            err,
            LeanBuiltCapabilityError::EnvVarNotSet {
                kind: BuiltCapabilityArtifact::Dylib,
                ..
            }
        ));
    }

    #[test]
    fn missing_runtime_manifest_env_is_typed() {
        let spec = LeanBuiltCapability::manifest_env("LEAN_RS_TEST_MISSING_CAPABILITY_MANIFEST");
        let err = match spec.resolved_manifest_path() {
            Ok(path) => panic!("expected missing manifest env error, got {}", path.display()),
            Err(err) => err,
        };
        assert!(matches!(
            err,
            LeanBuiltCapabilityError::EnvVarNotSet {
                kind: BuiltCapabilityArtifact::Manifest,
                ..
            }
        ));
    }

    #[test]
    fn manifest_descriptor_parses_dependencies() {
        let (_dir, path) = temp_manifest_path("manifest_descriptor_parses_dependencies");
        write_manifest(
            &path,
            r#"{
  "schema_version": 2,
  "target_name": "Cap",
  "package": "pkg",
  "module": "Cap",
  "primary_dylib": "/tmp/libcap.so",
  "exports": [],
  "dependencies": [
    {
      "dylib_path": "/tmp/libdep.so",
      "export_symbols_for_dependents": true,
      "initializer": { "package": "dep_pkg", "module": "Dep" }
    }
  ]
}"#,
        );

        let manifest = match CapabilityManifest::read(&path) {
            Ok(manifest) => manifest,
            Err(err) => panic!("expected manifest to parse, got {err}"),
        };
        assert_eq!(manifest.primary_dylib, PathBuf::from("/tmp/libcap.so"));
        assert_eq!(manifest.package, "pkg");
        assert_eq!(manifest.module, "Cap");
        assert_eq!(manifest.dependencies.len(), 1);
        let Some(dependency) = manifest.dependencies.first() else {
            panic!("expected one dependency");
        };
        assert!(dependency.exports_symbols_for_dependents());
        assert_eq!(dependency.path_ref(), std::path::Path::new("/tmp/libdep.so"));
        let Some(initializer) = dependency.module_initializer() else {
            panic!("expected dependency initializer");
        };
        assert_eq!(initializer.package_name(), "dep_pkg");
        assert_eq!(initializer.module_name(), "Dep");
    }

    #[test]
    fn unsupported_manifest_schema_is_typed() {
        let (_dir, path) = temp_manifest_path("unsupported_manifest_schema_is_typed");
        write_manifest(
            &path,
            r#"{
  "schema_version": 999,
  "package": "pkg",
  "module": "Cap",
  "primary_dylib": "/tmp/libcap.so",
  "exports": []
}"#,
        );

        let Err(err) = CapabilityManifest::read(&path) else {
            panic!("expected unsupported schema error");
        };
        assert_eq!(err.code(), crate::LeanLoaderDiagnosticCode::UnsupportedManifestSchema);
        assert!(err.message().contains("unsupported Lean capability manifest schema"));
    }

    #[test]
    fn built_capability_records_dependency_descriptors() {
        let spec = LeanBuiltCapability::path("/tmp/libcap.so").dependency(
            LeanLibraryDependency::path("/tmp/libdep.so")
                .export_symbols_for_dependents()
                .initializer("dep_pkg", "Dep"),
        );

        let dependencies = spec.dependency_descriptors();
        assert_eq!(dependencies.len(), 1);
        let Some(dependency) = dependencies.first() else {
            panic!("expected one dependency descriptor");
        };
        assert!(dependency.exports_symbols_for_dependents());
        let Some(initializer) = dependency.module_initializer() else {
            panic!("dependency initializer is recorded");
        };
        assert_eq!(initializer.package_name(), "dep_pkg");
        assert_eq!(initializer.module_name(), "Dep");
    }

    fn temp_manifest_path(name: &str) -> (TempDir, PathBuf) {
        let dir = temp_dir(name).expect("create manifest test dir");
        let path = dir.path().join("capability.json");
        (dir, path)
    }

    fn write_manifest(path: &std::path::Path, contents: &str) {
        fs::write(path, contents).expect("write manifest fixture");
    }
}
