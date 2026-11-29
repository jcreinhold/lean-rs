//! Safe Rust FFI primitive for embedding Lean 4 from a host application.
//!
//! `lean-rs` is the typed FFI binding to the Lean 4 runtime—the
//! minimum surface a Rust crate needs to drive a compiled Lean library:
//! bring the runtime up, open a Lake-built capability bundle, initialise a
//! module, and call typed `@[export]` functions with first-class type
//! marshalling. The standard Lean service layer (`LeanHost`,
//! `LeanCapabilities`, `LeanSession`, plus the evidence and meta surfaces)
//! lives in the sibling
//! [`lean-rs-host`](https://docs.rs/lean-rs-host) crate, with its own
//! bundled `lean_rs_host_*` shim sources. This crate owns the closed native host
//! bridge and the callback ABI that the generic interop shims call.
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
//! - [`host_bridge`]—concrete safe operations on explicitly attested host
//!   capabilities and immutable import scopes.
//!
//! ## Layering
//!
//! `lean-rs-sys → lean-toolchain → lean-rs → lean-rs-host`. The first
//! two crates expose raw FFI and toolchain metadata; this crate is the
//! safe surface every direct typed-FFI consumer depends on. The
//! standard Lean service layer lives in `lean-rs-host`, and worker
//! process facades live in `lean-rs-worker-*`.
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

pub mod abi;
pub mod callback;
pub mod error;
pub mod handle;
pub mod host_bridge;
pub mod module;
pub mod runtime;

/// **Internal extension point.** Not part of the public API; not covered
/// by semver. Exists so the sibling `lean-rs-host` crate can construct
/// `LeanError` values via the narrow constructor wrappers it
/// uses without bypassing the structural bounding invariant: external
/// callers cannot mint `LeanError` values with unbounded messages. The
/// internal bridge stays narrow on purpose:
/// every extra re-export here is interface surface external readers
/// might mistake for a stable API. Add a wrapper only when a real call
/// site needs it.
///
/// External crates must not depend on anything under this path.
#[doc(hidden)]
pub mod __host_internals {
    use crate::runtime::LeanRuntime;
    use crate::runtime::obj::Obj;

    pub use crate::error::host_callback_panic;
    pub use crate::error::host_cancelled;
    pub use crate::error::host_internal;
    pub use crate::error::host_module_init;
    pub use crate::error::host_resource_exhausted;
    pub use crate::error::host_resource_exhausted_with_facts;
    pub use crate::error::host_unsupported;

    /// Build a Lean `String` object without allocating an intermediate Rust
    /// owned `String`.
    #[must_use]
    pub fn string_from_str<'lean>(runtime: &'lean LeanRuntime, value: &str) -> Obj<'lean> {
        crate::abi::string::from_str(runtime, value)
    }

    /// Set Lean's process-global runtime memory limit for an isolated worker
    /// or profiling process.
    ///
    /// This is a guardrail only. It can make Lean throw before the OS kills
    /// the process, but it does not free retained runtime/import state.
    pub fn set_runtime_memory_limit_bytes_for_guardrail(limit_bytes: usize) {
        crate::runtime::memory::set_memory_limit_bytes_for_guardrail(limit_bytes);
    }
}

#[cfg(feature = "fuzzing")]
pub mod fuzz_entry;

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
pub use crate::runtime::obj::{Obj, ObjRef};
pub use crate::runtime::{LeanRuntime, LeanThreadGuard};

/// Version of the `lean-rs` crate, matching `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
extern crate self as lean_rs;

#[cfg(test)]
#[path = "../examples/support/scalar_fixture.rs"]
mod scalar_fixture;

#[cfg(test)]
#[allow(clippy::expect_used, reason = "failed fixture admission is a test setup failure")]
fn fixed_test_library() -> module::LeanLibrary<'static> {
    static FIXTURE: std::sync::OnceLock<scalar_fixture::ScalarFixture> = std::sync::OnceLock::new();
    // Admission needs the setup that `scripts/prerelease.sh` makes, so a failed solo run names it.
    let fixture = FIXTURE.get_or_init(|| {
        scalar_fixture::ScalarFixture::admit().expect(
            "admit the reviewed fixture. Run these tests as scripts/prerelease.sh does: build fixtures/lean, set \
             LEAN_SYSROOT to the Lean prefix of the build, leave LEAN_PATH unset, and build and run with the variables \
             that scripts/select_test_fixtures.py prints",
        )
    });
    let library = fixture
        .open_owned(LeanRuntime::init().expect("paired runtime"))
        .expect("load retained fixture");
    library.pin_for_process();
    library
}

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_constant_matches_package() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }
}
