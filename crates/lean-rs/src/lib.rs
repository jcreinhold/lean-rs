//! Rust bindings for calling Lean 4 and implementing native Lean functions.
//!
//! `lean-rs` is the typed FFI binding to the Lean 4 runtime—the
//! minimum surface a Rust crate needs to drive a compiled Lean library:
//! bring the runtime up, open a Lake-built capability bundle, initialise a
//! module, and call typed `@[export]` functions with first-class type
//! marshalling. The standard Lean service layer (`LeanHost`,
//! `LeanCapabilities`, `LeanSession`, plus the evidence and meta surfaces)
//! lives in the sibling
//! [`lean-rs-host`](https://docs.rs/lean-rs-host) crate, with its own
//! bundled `lean_rs_host_*` shim sources. The default `host-compat` feature
//! keeps the native host bridge and worker tokens available during migration.
//! Direct bindings can disable default features.
//!
//! When Lean owns the executable, the generated native adapter uses
//! [`entry::io`] to borrow the caller's runtime. The Rust implementation
//! receives a Rust value and returns a `Result`. It does not initialize Lean.
//!
//! ## Happy Path
//!
//! Bring the runtime up once, open the capability your build script built,
//! look up a typed export, and call it:
//!
//! ```ignore
//! let runtime = lean_rs::LeanRuntime::init()?;
//! let capability = lean_rs::LeanCapability::from_build_manifest(
//!     runtime,
//!     lean_rs::build_manifest!("LEAN_RS_CAPABILITY_MY_CAPABILITY_MANIFEST"),
//! )?;
//! let add = capability.exported::<(u64, u64), u64>("my_export_add")?;
//! let sum = add.call(3, 4)?;
//! ```
//!
//! None of these calls needs `unsafe`. The build script records the Lean
//! type of each safe `@[export]` declaration in the manifest, and
//! [`LeanCapability::exported`] returns a handle only when that type is the
//! one the Rust signature names, here `UInt64 → UInt64 → UInt64`; otherwise
//! it returns an error naming both types. [`LeanType`] lists which Rust type
//! names which Lean type. Loading a library some other way, decoding raw
//! objects, and binding an export without a recorded type stay `unsafe`.
//!
//! [`LeanRuntime::init`] is the single doorway. It brings Lean up
//! (process-once, idempotent) and returns a `'static` borrow that
//! anchors the `'lean` lifetime every later handle carries; use-before-
//! init is structurally impossible.
//!
//! Worker threads that did not start inside Lean must be attached for
//! the duration of their Lean work via [`LeanThreadGuard::attach`].
//!
//! ## Module map
//!
//! - [`error`]—typed error boundary. [`LeanError`] is a three-variant
//!   enum (`LeanException` for Lean-thrown `IO` errors, `Host` for
//!   host failures, `Cancelled` for cooperative host
//!   cancellation); payload structs ([`LeanException`],
//!   [`HostFailure`], [`LeanCancelled`]) have private fields so the
//!   bounded-message invariant is structural. Every error projects to a
//!   [`LeanDiagnosticCode`] via `.code()`.
//! - [`module`]—load a Lake-built Lean capability and call typed
//!   exported functions. [`LeanCapability`] is the normal shipped-crate
//!   surface and checks its manifest and artifacts before `dlopen`;
//!   [`LeanLibraryBundle`] anchors dependency dylibs;
//!   [`LeanLibrary`] is the advanced one-dylib RAII handle; [`LeanModule`]
//!   proves a module's initializer succeeded; [`LeanCapability::exported`]
//!   checks an export's recorded Lean type and returns a [`LeanExported`]
//!   whose `.call` is safe; [`LeanModule::exported_unchecked`] is the
//!   explicit unsafe path for arbitrary exports and returns a
//!   [`LeanUncheckedExport`]. Both handles are generic over the argument
//!   tuple, with `.call` stamped per arity `0..=12`.
//! - [`handle`]—opaque, lifetime-bound receipts for the four core
//!   Lean semantic values ([`LeanName`], [`LeanLevel`], [`LeanExpr`],
//!   [`LeanDeclaration`]). Construction and inspection happen Lean-side
//!   through [`LeanModule::exported_unchecked`] against caller-authored shims.
//! - [`callback`]—RAII callback registrations for Lean-to-Rust calls.
//!   [`LeanCallbackHandle`] hides the registry id, payload decoder, and
//!   trampoline. A checked export takes `&LeanCallbackHandle` as the interop
//!   shims' `Handle` structure; an unchecked one takes its two `USize` ABI
//!   values.
//! - [`runtime`]—process-wide [`LeanRuntime`] anchor,
//!   [`LeanThreadGuard`] attach RAII, and the lifetime-bound owned /
//!   borrowed object handles [`Obj`] / [`ObjRef`].
//! - [`abi`]—unsafe native conversion contracts and sealed C representations,
//!   plus safe owned-data inspection. Semantic handles cannot be created by
//!   decoding arbitrary objects through a safe conversion trait.
//! - `host_bridge` (with `host-compat`)—operations on explicitly attested host
//!   capabilities and immutable import scopes.
//!
//! ## Layering
//!
//! This crate re-exports `lean-rs-runtime`, which owns the runtime and
//! checked calls. The safe host and worker child use `lean-rs-host-native`
//! directly for their attested operations. The default compatibility paths
//! re-export those same types and share the same import lock.
//! Embedders that genuinely need the raw `lean_*` symbols can depend
//! on `lean-rs-sys` directly, accepting its full `unsafe` discipline.
//!
//! ## Curation policy
//!
//! Items at `lean_rs::*` are the curated semver surface. The crate
//! root re-exports the typed-FFI primitive plus the four handle types
//! and the `lean-rs` error model. Refactors that reshape internal modules
//! are free as long as those re-exports stay stable. The public-
//! surface baseline lives at `docs/api-review/lean-rs-public.txt`.

#[cfg(feature = "fuzzing")]
pub use lean_rs_runtime::fuzz_entry;
pub use lean_rs_runtime::{abi, callback, entry, error, handle, runtime};

#[cfg(feature = "host-compat")]
pub use lean_rs_host_native::host_bridge;
#[doc(hidden)]
#[cfg(feature = "host-compat")]
pub use lean_rs_host_native::support as __host_internals;

/// Compiled libraries, typed exports and their runtime ownership.
pub mod module {
    #[cfg(feature = "host-compat")]
    pub use lean_rs_host_native::module::{
        AuthorizedWorkerSnapshot, HostImportIdentity, HostImportOptions, LoadedHostArtifacts, TrustedBracketedImports,
        TrustedHostCapability, TrustedHostImports, TrustedWorkerCapability, WorkerBinaryBinding, WorkerBindingFailure,
        WorkerExportContract, WorkerStringBinding, WorkerUnitBinding,
    };
    pub use lean_rs_runtime::module::{
        BuiltCapabilityArtifact, DecodeCallResult, LeanAbi, LeanArgs, LeanBuildManifest, LeanBuiltCapability,
        LeanBuiltCapabilityError, LeanCReprAbi, LeanCapability, LeanCheckedExportError, LeanExportAbiRepr,
        LeanExportArgAbi, LeanExportOwnership, LeanExportResultConvention, LeanExportReturnAbi, LeanExportSignature,
        LeanExportSymbolKind, LeanExported, LeanIo, LeanLibrary, LeanLibraryBundle, LeanLibraryDependency,
        LeanLoaderCheck, LeanLoaderDiagnosticCode, LeanLoaderReport, LeanLoaderSeverity, LeanModule,
        LeanModuleInitializer, LeanType, LeanTypedArgs, LeanUncheckedExport,
    };
}

pub use crate::abi::traits::{LeanAbi, LeanCReprAbi};
pub use crate::callback::{
    LeanCallbackFlow, LeanCallbackHandle, LeanCallbackPayload, LeanCallbackStatus, LeanProgressCallback,
    LeanProgressScope, LeanProgressTick, LeanStringEvent,
};
pub use crate::error::{
    HostFailure, HostStage, LEAN_ERROR_MESSAGE_LIMIT, LeanCancelled, LeanDiagnosticCode, LeanError, LeanException,
    LeanExceptionKind, LeanResult, ResourceExhaustedFacts,
};
pub use crate::handle::{LeanDeclaration, LeanExpr, LeanLevel, LeanName};
pub use crate::module::{
    DecodeCallResult, LeanArgs, LeanBuildManifest, LeanBuiltCapability, LeanCapability, LeanCheckedExportError,
    LeanExportAbiRepr, LeanExportArgAbi, LeanExportOwnership, LeanExportResultConvention, LeanExportReturnAbi,
    LeanExportSignature, LeanExportSymbolKind, LeanExported, LeanIo, LeanLibrary, LeanLibraryBundle,
    LeanLibraryDependency, LeanLoaderCheck, LeanLoaderDiagnosticCode, LeanLoaderReport, LeanLoaderSeverity, LeanModule,
    LeanModuleInitializer, LeanType, LeanTypedArgs, LeanUncheckedExport,
};
pub use lean_rs_runtime::build_manifest;
pub use lean_rs_runtime::{LeanRuntime, LeanThreadGuard, Obj, ObjRef, VERSION};
