//! Runtime implementation shared by the lean-rs facade and native adapters.
//! Use lean-rs for the curated binding API.

pub mod abi;
pub mod callback;
pub mod entry;
pub mod error;
pub mod handle;
pub mod module;
pub mod runtime;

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
#[path = "test_support/scalar_fixture.rs"]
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
