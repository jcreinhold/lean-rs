//! Static, link-free validation of Lean capability manifests.
//!
//! Lives in `lean-toolchain` so the worker parent crate can fast-fail bad
//! manifests on the client side without re-linking `libleanshared` through
//! `lean-rs`. The runtime preflight in `lean-rs` reuses the same parser and
//! diagnostic shapes and layers symbol-table inspection on top.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use crate::export_types::{self, LeanExportType};
use crate::{
    LeanExportAbiRepr, LeanExportArgAbi, LeanExportOwnership, LeanExportResultConvention, LeanExportReturnAbi,
    LeanExportSignature, LeanExportSymbolKind, LeanLibraryDependency, LeanLoaderCheck, LeanLoaderDiagnosticCode,
    LeanLoaderReport,
};

/// Parsed Lean capability manifest.
///
/// The shape downstream `build.rs` emits through
/// `lean-toolchain::CargoLeanCapability`. The parser performs only schema-shape
/// validation; semantic checks live in [`check_static`] and the runtime
/// preflight in `lean-rs`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapabilityManifest {
    /// Path to the primary capability dylib.
    pub primary_dylib: PathBuf,
    /// Lake package name used by the root module initializer.
    pub package: String,
    /// Root Lean module name initialized by Rust.
    pub module: String,
    /// Dependency dylibs that must be opened before the primary.
    pub dependencies: Vec<LeanLibraryDependency>,
    /// Lean version recorded by the build script, if any.
    pub lean_version: Option<String>,
    /// Resolved Lean toolchain version, if any.
    pub resolved_lean_version: Option<String>,
    /// SHA-256 of the Lean header used to build the capability, if any.
    pub lean_header_sha256: Option<String>,
    /// Trusted ABI signatures for safe exported-symbol lookup.
    pub exports: Vec<LeanExportSignature>,
    /// Lean types of the capability's `@[export]` declarations, as the build
    /// read them; empty when the manifest records none.
    pub export_types: Vec<LeanExportType>,
    /// SHA-256 of each dylib the build hashed, keyed by the path the manifest
    /// records for it.
    pub dylib_sha256: BTreeMap<PathBuf, String>,
}

impl CapabilityManifest {
    /// Parse a Lean capability manifest from disk.
    ///
    /// # Errors
    ///
    /// Returns a `LeanLoaderCheck` describing the first parsing failure.
    pub fn read(path: &Path) -> Result<Self, LeanLoaderCheck> {
        let bytes = std::fs::read(path).map_err(|err| {
            let code = if err.kind() == std::io::ErrorKind::NotFound {
                LeanLoaderDiagnosticCode::MissingManifest
            } else {
                LeanLoaderDiagnosticCode::MalformedManifest
            };
            LeanLoaderCheck::error(
                code,
                path.display().to_string(),
                format!("failed to read Lean capability manifest '{}': {err}", path.display()),
                "rebuild the Lean capability through CargoLeanCapability and ensure the manifest file is packaged",
            )
        })?;
        Self::from_bytes(path, &bytes)
    }

    /// Parse one already captured manifest snapshot without rereading its path.
    ///
    /// The path is diagnostic context. Callers that coordinate artifact writers
    /// can retain the exact metadata validated before opening any library.
    ///
    /// # Errors
    /// Returns the first JSON/schema-shape validation failure.
    pub fn from_bytes(path: &Path, bytes: &[u8]) -> Result<Self, LeanLoaderCheck> {
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|err| {
            LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::MalformedManifest,
                path.display().to_string(),
                format!("Lean capability manifest '{}' is not valid JSON: {err}", path.display()),
                "rebuild the Lean capability through CargoLeanCapability",
            )
        })?;
        let schema_version = required_u64(&value, "schema_version", path)?;
        if schema_version != u64::from(crate::CAPABILITY_MANIFEST_SCHEMA_VERSION) {
            return Err(LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::UnsupportedManifestSchema,
                path.display().to_string(),
                format!(
                    "unsupported Lean capability manifest schema {schema_version}; supported schema is {}",
                    crate::CAPABILITY_MANIFEST_SCHEMA_VERSION
                ),
                "rebuild the Lean capability with the same lean-rs version as the runtime crate",
            ));
        }
        let primary_dylib = PathBuf::from(required_string(&value, "primary_dylib", path)?);
        let package = required_string(&value, "package", path)?;
        let module = required_string(&value, "module", path)?;
        let dependencies = dependencies_from_manifest(&value, path)?;
        let exports = exports_from_manifest(&value, path)?;
        let export_types = export_types_from_manifest(&value, path)?;
        let dylib_sha256 = dylib_digests_from_manifest(&value, path)?;
        let fingerprint = value.get("toolchain_fingerprint").unwrap_or(&serde_json::Value::Null);
        let lean_version =
            optional_string(fingerprint, "lean_version").or_else(|| optional_string(&value, "lean_version"));
        let resolved_lean_version = optional_string(fingerprint, "resolved_version")
            .or_else(|| optional_string(&value, "resolved_lean_version"));
        let lean_header_sha256 =
            optional_string(fingerprint, "header_sha256").or_else(|| optional_string(&value, "lean_header_sha256"));
        Ok(Self {
            primary_dylib,
            package,
            module,
            dependencies,
            lean_version,
            resolved_lean_version,
            lean_header_sha256,
            exports,
            export_types,
            dylib_sha256,
        })
    }

    /// Check that the build hashed every dylib the manifest names and that
    /// each file still has that hash.
    ///
    /// A safe binding trusts the recorded export types only for the native
    /// code they were read from. The check reads each file once; a file
    /// replaced after the check is outside what it can see.
    ///
    /// # Errors
    ///
    /// Returns a [`LeanLoaderDiagnosticCode::DylibDigestMismatch`] check for
    /// the first dylib with no recorded hash or a different one, and a
    /// [`LeanLoaderDiagnosticCode::MissingTransitiveDependency`] or
    /// [`LeanLoaderDiagnosticCode::MissingPrimaryDylib`] check for a file it
    /// cannot read.
    pub fn check_dylib_digests(&self) -> Result<(), LeanLoaderCheck> {
        let primary = std::iter::once((
            self.primary_dylib.as_path(),
            LeanLoaderDiagnosticCode::MissingPrimaryDylib,
        ));
        let dependencies = self.dependencies.iter().map(|dependency| {
            (
                dependency.path_ref(),
                LeanLoaderDiagnosticCode::MissingTransitiveDependency,
            )
        });
        for (dylib, missing) in primary.chain(dependencies) {
            let subject = dylib.display().to_string();
            let rebuild = "rebuild the Lean capability through CargoLeanCapability";
            let Some(recorded) = self.dylib_sha256.get(dylib) else {
                return Err(LeanLoaderCheck::error(
                    LeanLoaderDiagnosticCode::DylibDigestMismatch,
                    subject,
                    format!("the manifest records no SHA-256 for {}", dylib.display()),
                    rebuild,
                ));
            };
            let actual = crate::build_helpers::file_sha256(dylib).map_err(|error| {
                LeanLoaderCheck::error(
                    missing,
                    subject.clone(),
                    format!("could not read {} ({error})", dylib.display()),
                    rebuild,
                )
            })?;
            if actual != *recorded {
                return Err(LeanLoaderCheck::error(
                    LeanLoaderDiagnosticCode::DylibDigestMismatch,
                    subject,
                    format!(
                        "{} has SHA-256 {actual}, but the manifest records {recorded}",
                        dylib.display()
                    ),
                    rebuild,
                ));
            }
        }
        Ok(())
    }
}

/// Static manifest validation: file-exists, JSON parse, schema check,
/// toolchain fingerprint match, and primary-dylib staleness.
///
/// This is the cheap, link-free preflight the worker parent runs before
/// spawning a child. The runtime preflight in `lean-rs` also inspects
/// the dylib's symbol table.
#[must_use]
pub fn check_static(manifest_path: &Path) -> LeanLoaderReport {
    let manifest = match CapabilityManifest::read(manifest_path) {
        Ok(manifest) => manifest,
        Err(check) => return LeanLoaderReport::new(Some(manifest_path.to_path_buf()), vec![check]),
    };

    let mut checks = Vec::new();
    check_fingerprint(&manifest, &mut checks);
    check_staleness(manifest_path, &manifest, &mut checks);
    check_dependency_paths(&manifest, &mut checks);
    check_primary_dylib_present(&manifest, &mut checks);

    LeanLoaderReport::new(Some(manifest_path.to_path_buf()), checks)
}

/// Validate the toolchain fingerprint against this `lean-toolchain` build.
pub fn check_fingerprint(manifest: &CapabilityManifest, checks: &mut Vec<LeanLoaderCheck>) {
    if let Some(digest) = manifest.lean_header_sha256.as_deref() {
        if digest != crate::LEAN_HEADER_DIGEST {
            checks.push(LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::UnsupportedToolchainFingerprint,
                digest,
                format!(
                    "manifest Lean header digest {digest} does not match this process digest {}",
                    crate::LEAN_HEADER_DIGEST
                ),
                "rebuild the Lean capability with the same Lean ABI used by this Rust binary",
            ));
        }
        return;
    }
    if let Some(version) = manifest.lean_version.as_deref()
        && lean_rs_abi::supported_for(version).is_none()
    {
        checks.push(LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::UnsupportedToolchainFingerprint,
            version,
            format!("legacy manifest was built with unsupported Lean toolchain {version}"),
            "rebuild the Lean capability so the manifest records a Lean header digest",
        ));
        return;
    }
    if let Some(resolved) = manifest.resolved_lean_version.as_deref()
        && resolved != crate::LEAN_RESOLVED_VERSION
    {
        checks.push(LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::UnsupportedToolchainFingerprint,
            resolved,
            format!(
                "legacy manifest resolved Lean version {resolved} does not match this process resolved version {}",
                crate::LEAN_RESOLVED_VERSION
            ),
            "rebuild the Lean capability so the manifest records a Lean header digest",
        ));
    }
}

/// Warn if the manifest is older than its primary dylib.
pub fn check_staleness(manifest_path: &Path, manifest: &CapabilityManifest, checks: &mut Vec<LeanLoaderCheck>) {
    let Ok(manifest_modified) = std::fs::metadata(manifest_path).and_then(|metadata| metadata.modified()) else {
        return;
    };
    let Ok(primary_modified) = std::fs::metadata(&manifest.primary_dylib).and_then(|metadata| metadata.modified())
    else {
        return;
    };
    if primary_modified > manifest_modified {
        checks.push(LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::StaleManifest,
            manifest_path.display().to_string(),
            format!(
                "manifest '{}' is older than primary dylib '{}'",
                manifest_path.display(),
                manifest.primary_dylib.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability so the manifest matches the dylib",
        ));
    }
}

fn check_dependency_paths(manifest: &CapabilityManifest, checks: &mut Vec<LeanLoaderCheck>) {
    for dependency in &manifest.dependencies {
        if !dependency.path_ref().is_file() {
            checks.push(LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::MissingTransitiveDependency,
                dependency.path_ref().display().to_string(),
                format!(
                    "Lean dependency dylib '{}' named by the manifest is missing",
                    dependency.path_ref().display()
                ),
                "rebuild the Lean capability through CargoLeanCapability and package every manifest dependency",
            ));
        }
    }
}

fn check_primary_dylib_present(manifest: &CapabilityManifest, checks: &mut Vec<LeanLoaderCheck>) {
    if !manifest.primary_dylib.is_file() {
        checks.push(LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MissingPrimaryDylib,
            manifest.primary_dylib.display().to_string(),
            format!(
                "primary Lean capability dylib '{}' named by the manifest is missing",
                manifest.primary_dylib.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability and package the primary dylib",
        ));
    }
}

fn dependencies_from_manifest(
    value: &serde_json::Value,
    path: &Path,
) -> Result<Vec<LeanLibraryDependency>, LeanLoaderCheck> {
    let Some(raw_dependencies) = value.get("dependencies") else {
        return Ok(Vec::new());
    };
    let dependencies = raw_dependencies.as_array().ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            format!(
                "Lean capability manifest '{}' field `dependencies` must be an array",
                path.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })?;
    let mut out = Vec::with_capacity(dependencies.len());
    for dependency in dependencies {
        let dylib = required_string(dependency, "dylib_path", path)?;
        let mut descriptor = LeanLibraryDependency::path(dylib);
        if dependency
            .get("export_symbols_for_dependents")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
        {
            descriptor = descriptor.export_symbols_for_dependents();
        }
        if let Some(initializer) = dependency.get("initializer") {
            let package = required_string(initializer, "package", path)?;
            let module = required_string(initializer, "module", path)?;
            descriptor = descriptor.initializer(package, module);
        }
        out.push(descriptor);
    }
    Ok(out)
}

/// The optional `export_types` array; a manifest without one records no types.
fn export_types_from_manifest(value: &serde_json::Value, path: &Path) -> Result<Vec<LeanExportType>, LeanLoaderCheck> {
    let Some(rows) = value.get("export_types") else {
        return Ok(Vec::new());
    };
    export_types::rows_from_json(rows).map_err(|reason| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            format!(
                "Lean capability manifest '{}' field `export_types` is malformed: {reason}",
                path.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })
}

/// The optional `primary_dylib_sha256` and per-dependency `sha256` fields, keyed by dylib path.
fn dylib_digests_from_manifest(
    value: &serde_json::Value,
    path: &Path,
) -> Result<BTreeMap<PathBuf, String>, LeanLoaderCheck> {
    let dependencies = value
        .get("dependencies")
        .and_then(serde_json::Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let entries = std::iter::once((value, "primary_dylib", "primary_dylib_sha256")).chain(
        dependencies
            .iter()
            .map(|dependency| (dependency, "dylib_path", "sha256")),
    );
    let mut digests = BTreeMap::new();
    for (entry, path_field, digest_field) in entries {
        let Some(digest) = entry.get(digest_field) else {
            continue;
        };
        let digest = digest
            .as_str()
            .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
            .ok_or_else(|| {
                LeanLoaderCheck::error(
                    LeanLoaderDiagnosticCode::MalformedManifest,
                    path.display().to_string(),
                    format!(
                        "Lean capability manifest '{}' field `{digest_field}` is not a lowercase hex SHA-256",
                        path.display()
                    ),
                    "rebuild the Lean capability through CargoLeanCapability",
                )
            })?;
        let dylib = required_string(entry, path_field, path)?;
        digests.insert(PathBuf::from(dylib), digest.to_owned());
    }
    Ok(digests)
}

fn exports_from_manifest(value: &serde_json::Value, path: &Path) -> Result<Vec<LeanExportSignature>, LeanLoaderCheck> {
    let raw_exports = value.get("exports").ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            format!(
                "Lean capability manifest '{}' is missing required array field `exports`",
                path.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })?;
    let exports = raw_exports.as_array().ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            format!(
                "Lean capability manifest '{}' field `exports` must be an array",
                path.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })?;
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(exports.len());
    for export in exports {
        let symbol = required_string(export, "symbol", path)?;
        if !seen.insert(symbol.clone()) {
            return Err(LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::MalformedManifest,
                symbol,
                "Lean capability manifest contains duplicate export signature metadata",
                "emit at most one signature entry for each exported symbol",
            ));
        }
        let kind = parse_export_kind(export, path)?;
        let args = export_args_from_manifest(export, path)?;
        let result = export_return_from_manifest(export, path)?;
        if kind == LeanExportSymbolKind::Global && !args.is_empty() {
            return Err(LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::MalformedManifest,
                symbol,
                "Lean capability manifest describes a global export with function arguments",
                "record globals with an empty `args` array",
            ));
        }
        if kind == LeanExportSymbolKind::Global && result.convention() == LeanExportResultConvention::IoResult {
            return Err(LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::MalformedManifest,
                symbol,
                "Lean capability manifest describes a global export as an IO result",
                "record globals with a pure return convention",
            ));
        }
        out.push(match kind {
            LeanExportSymbolKind::Function => LeanExportSignature::function(symbol, args, result),
            LeanExportSymbolKind::Global => LeanExportSignature::global(symbol, result),
        });
    }
    Ok(out)
}

fn parse_export_kind(value: &serde_json::Value, path: &Path) -> Result<LeanExportSymbolKind, LeanLoaderCheck> {
    let kind = required_string(value, "kind", path)?;
    LeanExportSymbolKind::from_manifest_name(&kind).ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            kind,
            "Lean capability manifest export `kind` must be `function` or `global`",
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })
}

fn export_args_from_manifest(value: &serde_json::Value, path: &Path) -> Result<Vec<LeanExportArgAbi>, LeanLoaderCheck> {
    let raw_args = value.get("args").ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            "Lean capability manifest export is missing required array field `args`",
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })?;
    let args = raw_args.as_array().ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            "Lean capability manifest export field `args` must be an array",
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })?;
    args.iter().map(|arg| export_arg_from_manifest(arg, path)).collect()
}

fn export_arg_from_manifest(value: &serde_json::Value, path: &Path) -> Result<LeanExportArgAbi, LeanLoaderCheck> {
    let repr = parse_export_repr(value, path)?;
    let ownership = parse_export_ownership(value, path)?;
    validate_ownership(repr, ownership, path)?;
    Ok(LeanExportArgAbi::new(repr, ownership))
}

fn export_return_from_manifest(value: &serde_json::Value, path: &Path) -> Result<LeanExportReturnAbi, LeanLoaderCheck> {
    let raw_return = value.get("return").ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            "Lean capability manifest export is missing required object field `return`",
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })?;
    let repr = parse_export_repr(raw_return, path)?;
    let ownership = parse_export_ownership(raw_return, path)?;
    validate_ownership(repr, ownership, path)?;
    let convention = parse_export_result_convention(raw_return, path)?;
    if convention == LeanExportResultConvention::IoResult
        && (repr != LeanExportAbiRepr::LeanObject || ownership != LeanExportOwnership::Owned)
    {
        return Err(LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            "Lean capability manifest IO result must use owned `lean_object` return ABI",
            "record IO exports with `repr: lean_object`, `ownership: owned`, and `convention: io_result`",
        ));
    }
    Ok(LeanExportReturnAbi::new(repr, ownership, convention))
}

fn parse_export_repr(value: &serde_json::Value, path: &Path) -> Result<LeanExportAbiRepr, LeanLoaderCheck> {
    let repr = required_string(value, "repr", path)?;
    LeanExportAbiRepr::from_manifest_name(&repr).ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            repr,
            "Lean capability manifest ABI `repr` is not supported",
            "use a supported Lean export ABI representation",
        )
    })
}

fn parse_export_ownership(value: &serde_json::Value, path: &Path) -> Result<LeanExportOwnership, LeanLoaderCheck> {
    let ownership = required_string(value, "ownership", path)?;
    LeanExportOwnership::from_manifest_name(&ownership).ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            ownership,
            "Lean capability manifest ABI `ownership` must be `none` or `owned`",
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })
}

fn parse_export_result_convention(
    value: &serde_json::Value,
    path: &Path,
) -> Result<LeanExportResultConvention, LeanLoaderCheck> {
    let convention = required_string(value, "convention", path)?;
    LeanExportResultConvention::from_manifest_name(&convention).ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            convention,
            "Lean capability manifest return `convention` must be `pure` or `io_result`",
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })
}

fn validate_ownership(
    repr: LeanExportAbiRepr,
    ownership: LeanExportOwnership,
    path: &Path,
) -> Result<(), LeanLoaderCheck> {
    let expected = if repr == LeanExportAbiRepr::LeanObject {
        LeanExportOwnership::Owned
    } else {
        LeanExportOwnership::None
    };
    if ownership == expected {
        return Ok(());
    }
    Err(LeanLoaderCheck::error(
        LeanLoaderDiagnosticCode::MalformedManifest,
        path.display().to_string(),
        format!(
            "Lean capability manifest ABI ownership `{}` does not match representation `{}`",
            ownership.as_str(),
            repr.as_str()
        ),
        "use `owned` for `lean_object` slots and `none` for scalar slots",
    ))
}

fn required_string(value: &serde_json::Value, field: &str, path: &Path) -> Result<String, LeanLoaderCheck> {
    value
        .get(field)
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            LeanLoaderCheck::error(
                LeanLoaderDiagnosticCode::MalformedManifest,
                path.display().to_string(),
                format!(
                    "Lean capability manifest '{}' is missing non-empty string field `{field}`",
                    path.display()
                ),
                "rebuild the Lean capability through CargoLeanCapability",
            )
        })
}

fn optional_string(value: &serde_json::Value, field: &str) -> Option<String> {
    value
        .get(field)
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn required_u64(value: &serde_json::Value, field: &str, path: &Path) -> Result<u64, LeanLoaderCheck> {
    value.get(field).and_then(serde_json::Value::as_u64).ok_or_else(|| {
        LeanLoaderCheck::error(
            LeanLoaderDiagnosticCode::MalformedManifest,
            path.display().to_string(),
            format!(
                "Lean capability manifest '{}' is missing unsigned integer field `{field}`",
                path.display()
            ),
            "rebuild the Lean capability through CargoLeanCapability",
        )
    })
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::{CapabilityManifest, check_fingerprint};
    use crate::{
        CAPABILITY_MANIFEST_SCHEMA_VERSION, LeanExportAbiRepr, LeanExportArgAbi, LeanExportOwnership,
        LeanExportResultConvention, LeanExportReturnAbi, LeanExportSignature, LeanExportSymbolKind,
        LeanLoaderDiagnosticCode,
    };
    use std::path::{Path, PathBuf};

    use crate::test_dir::{TempDir, temp_dir};

    #[test]
    fn manifest_round_trips_export_signatures() {
        let (_dir, path) = temp_manifest_path("manifest_round_trips_export_signatures");
        let signature = LeanExportSignature::function(
            "cap_u8_identity",
            vec![LeanExportArgAbi::new(LeanExportAbiRepr::U8, LeanExportOwnership::None)],
            LeanExportReturnAbi::new(
                LeanExportAbiRepr::U8,
                LeanExportOwnership::None,
                LeanExportResultConvention::Pure,
            ),
        );
        write_manifest(&path, CAPABILITY_MANIFEST_SCHEMA_VERSION, &[signature.to_json()]);

        let manifest = CapabilityManifest::read(&path).expect("manifest parses");

        assert_eq!(manifest.exports, vec![signature]);
        let Some(parsed) = manifest.exports.first() else {
            panic!("expected export signature");
        };
        assert_eq!(parsed.symbol(), "cap_u8_identity");
        assert_eq!(parsed.kind(), LeanExportSymbolKind::Function);
        assert_eq!(parsed.args().len(), 1);
    }

    #[test]
    fn old_manifest_schema_is_rejected() {
        let (_dir, path) = temp_manifest_path("old_manifest_schema_is_rejected");
        write_manifest(&path, 1, &[]);

        let err = CapabilityManifest::read(&path).expect_err("schema v1 is obsolete");

        assert_eq!(err.code(), LeanLoaderDiagnosticCode::UnsupportedManifestSchema);
    }

    #[test]
    fn fingerprint_accepts_header_identical_resolved_alias() {
        let Some(alias) = header_identical_alias() else {
            return;
        };
        let manifest = manifest_with_fingerprint(alias, alias, Some(crate::LEAN_HEADER_DIGEST.to_owned()));
        let mut checks = Vec::new();

        check_fingerprint(&manifest, &mut checks);

        assert!(
            checks.is_empty(),
            "header-identical version aliases should pass: {checks:?}"
        );
    }

    #[test]
    fn fingerprint_rejects_mismatched_header_digest() {
        let manifest = manifest_with_fingerprint(
            crate::LEAN_VERSION,
            crate::LEAN_RESOLVED_VERSION,
            Some("0000000000000000000000000000000000000000000000000000000000000000".to_owned()),
        );
        let mut checks = Vec::new();

        check_fingerprint(&manifest, &mut checks);

        assert_eq!(
            checks.first().map(crate::LeanLoaderCheck::code),
            Some(LeanLoaderDiagnosticCode::UnsupportedToolchainFingerprint)
        );
    }

    #[test]
    fn fingerprint_with_digest_treats_version_as_metadata() {
        let manifest = manifest_with_fingerprint(
            "4.31.0-local-dev",
            "4.31.0-other-alias",
            Some(crate::LEAN_HEADER_DIGEST.to_owned()),
        );
        let mut checks = Vec::new();

        check_fingerprint(&manifest, &mut checks);

        assert!(checks.is_empty(), "matching digest should be authoritative: {checks:?}");
    }

    #[test]
    fn legacy_fingerprint_without_digest_checks_resolved_version() {
        let Some(alias) = header_identical_alias() else {
            return;
        };
        let manifest = manifest_with_fingerprint(alias, alias, None);
        let mut checks = Vec::new();

        check_fingerprint(&manifest, &mut checks);

        assert_eq!(
            checks.first().map(crate::LeanLoaderCheck::code),
            Some(LeanLoaderDiagnosticCode::UnsupportedToolchainFingerprint)
        );
    }

    #[test]
    fn every_dylib_needs_a_recorded_digest_that_still_matches() {
        let (dir, path) = temp_manifest_path("every_dylib_needs_a_recorded_digest_that_still_matches");
        let primary = dir.path().join("libcap.dylib");
        let dependency = dir.path().join("libdep.dylib");
        std::fs::write(&primary, b"primary code").expect("write primary dylib");
        std::fs::write(&dependency, b"dependency code").expect("write dependency dylib");
        let hash = |dylib: &Path| crate::build_helpers::file_sha256(dylib).expect("hash dylib");
        let with_dependency = |sha256: Option<String>| {
            let mut entry = serde_json::json!({"dylib_path": dependency.display().to_string()});
            if let (Some(entry), Some(sha256)) = (entry.as_object_mut(), sha256) {
                entry.insert("sha256".to_owned(), sha256.into());
            }
            serde_json::json!({"primary_dylib_sha256": hash(&primary), "dependencies": [entry]})
        };
        let code = |manifest: &CapabilityManifest| manifest.check_dylib_digests().map_err(|check| check.code());

        let recorded = manifest_with(&path, &primary, with_dependency(Some(hash(&dependency)))).expect("parses");
        assert_eq!(code(&recorded), Ok(()));
        let unrecorded = manifest_with(&path, &primary, with_dependency(None)).expect("parses");
        assert_eq!(code(&unrecorded), Err(LeanLoaderDiagnosticCode::DylibDigestMismatch));

        std::fs::write(&dependency, b"other dependency code").expect("rewrite dependency dylib");
        assert_eq!(code(&recorded), Err(LeanLoaderDiagnosticCode::DylibDigestMismatch));
        std::fs::remove_file(&primary).expect("remove primary dylib");
        assert_eq!(code(&recorded), Err(LeanLoaderDiagnosticCode::MissingPrimaryDylib));
    }

    #[test]
    fn malformed_digests_and_export_types_are_refused() {
        let (dir, path) = temp_manifest_path("malformed_digests_and_export_types_are_refused");
        let primary = dir.path().join("libcap.dylib");
        let upper = "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855";
        for fields in [
            serde_json::json!({"primary_dylib_sha256": "e3b0"}),
            serde_json::json!({"primary_dylib_sha256": upper}),
            serde_json::json!({"export_types": {}}),
            serde_json::json!({"export_types": [{"symbol": "f", "declaration": "A.f"}]}),
        ] {
            let error = manifest_with(&path, &primary, fields.clone()).expect_err("a malformed field is refused");
            assert_eq!(error.code(), LeanLoaderDiagnosticCode::MalformedManifest, "{fields}");
        }
        let row = serde_json::json!({"symbol": "f", "declaration": "A.f", "lean_type": "Unit"});
        let manifest = manifest_with(&path, &primary, serde_json::json!({"export_types": [row]})).expect("parses");
        assert_eq!(
            manifest.export_types.first().map(crate::LeanExportType::lean_type),
            Some("Unit")
        );
    }

    /// Parse a schema-current manifest for `primary_dylib` with `fields` added.
    fn manifest_with(
        path: &Path,
        primary_dylib: &Path,
        fields: serde_json::Value,
    ) -> Result<CapabilityManifest, crate::LeanLoaderCheck> {
        let mut value = serde_json::json!({
            "schema_version": CAPABILITY_MANIFEST_SCHEMA_VERSION,
            "target_name": "Cap",
            "package": "pkg",
            "module": "Cap",
            "primary_dylib": primary_dylib.display().to_string(),
            "dependencies": [],
            "exports": [],
        });
        if let (Some(object), serde_json::Value::Object(extra)) = (value.as_object_mut(), fields) {
            object.extend(extra);
        }
        CapabilityManifest::from_bytes(path, value.to_string().as_bytes())
    }

    fn temp_manifest_path(name: &str) -> (TempDir, PathBuf) {
        let dir = temp_dir(name).expect("create manifest test dir");
        let path = dir.path().join("capability.json");
        (dir, path)
    }

    fn write_manifest(path: &Path, schema_version: u32, exports: &[serde_json::Value]) {
        let manifest = serde_json::json!({
            "schema_version": schema_version,
            "target_name": "Cap",
            "package": "pkg",
            "module": "Cap",
            "primary_dylib": "/tmp/libcap.so",
            "dependencies": [],
            "exports": exports,
        });
        std::fs::write(path, serde_json::to_vec_pretty(&manifest).expect("encode manifest")).expect("write manifest");
    }

    fn manifest_with_fingerprint(
        lean_version: &str,
        resolved_lean_version: &str,
        lean_header_sha256: Option<String>,
    ) -> CapabilityManifest {
        CapabilityManifest {
            primary_dylib: PathBuf::from("/tmp/libcap.so"),
            package: "pkg".to_owned(),
            module: "Cap".to_owned(),
            dependencies: Vec::new(),
            lean_version: Some(lean_version.to_owned()),
            resolved_lean_version: Some(resolved_lean_version.to_owned()),
            lean_header_sha256,
            exports: Vec::new(),
            export_types: Vec::new(),
            dylib_sha256: std::collections::BTreeMap::new(),
        }
    }

    /// Another release in the window that ships the active `lean.h`, if any.
    fn header_identical_alias() -> Option<&'static str> {
        lean_rs_abi::supported_for(crate::LEAN_VERSION)?
            .versions
            .iter()
            .copied()
            .find(|version| *version != crate::LEAN_VERSION)
    }
}
