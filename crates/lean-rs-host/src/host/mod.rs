//! High-level surface for hosting Lean capabilities.
//!
//! [`lean_rs_host_native::host_bridge`] binds the prover shims and checks their import scopes.
//! The safe host organizes those calls into four parts.
//!
//! - `lean-rs` handles ([`lean_rs::handle::LeanName`],
//!   [`lean_rs::handle::LeanLevel`], [`lean_rs::handle::LeanExpr`],
//!   [`lean_rs::handle::LeanDeclaration`]) pass through the session methods here.
//! - [`LeanHost`], [`LeanCapabilities`], [`LeanSession`]—Lake-project
//!   entry point, capability loading (either user-dylib-backed or
//!   shims-only, with manifest-checked host-shim bindings resolved when a
//!   session is constructed), and a long-lived session that owns the imported
//!   `Lean.Environment` and dispatches every typed query, elaboration,
//!   kernel check, bulk operation, and meta call.
//! - [`elaboration`]—bounded [`elaboration::LeanElabOptions`], typed
//!   [`elaboration::LeanDiagnostic`] / [`elaboration::LeanElabFailure`],
//!   and the published byte / heartbeat ceilings consumed by
//!   [`LeanSession::elaborate`] and [`LeanSession::kernel_check`].
//! - [`evidence`]—opaque [`evidence::LeanEvidence`] kernel-checked
//!   evidence handle plus the [`evidence::EvidenceStatus`] /
//!   [`evidence::LeanKernelOutcome`] taxonomy returned by
//!   [`LeanSession::kernel_check`], and the bounded
//!   [`evidence::ProofSummary`] projection returned by
//!   [`LeanSession::summarize_evidence`].
//!
//! [`meta`] sits alongside at its own sub-module path: it holds the
//! optional bounded `MetaM` capability, which only
//! [`LeanSession::run_meta`] touches.
//!
//! ## Declaration lookup
//!
//! The application supplies its artifact loaders to [`LeanHost::load_capabilities`] and its
//! approved [`lean_rs_host_native::module::TrustedHostImports`] to [`LeanCapabilities::session`].
//! The session retains that receipt alongside the imported environment. [`LeanSession::query_declaration`]
//! checks the pair before looking up a name.
//!
//! Use [`LeanHost::load_shims_only`] instead of
//! [`LeanHost::load_capabilities`] when the host only needs the bundled
//! session services and will not call ad-hoc user `@[export]` symbols.
//!
//! Construction or inspection of the handle types in [`lean_rs::handle`]
//! outside of a session belongs to the lower-level `lean-rs` crate.

pub mod declaration_search;
pub mod elaboration;
pub mod evidence;
pub mod meta;
pub mod process;

pub(crate) mod lake;

mod bracketed;
mod cancellation;
mod capabilities;
#[allow(
    clippy::module_inception,
    reason = "the LeanHost type is the natural name for this file"
)]
mod host;
mod progress;
mod project_initializer;
mod session;
mod shim_bindings;
#[cfg(unix)]
mod shim_sources;

pub use self::bracketed::{
    LeanBracketedDeclarationInfo, LeanBracketedImportRequest, LeanBracketedImportResult, LeanBracketedRejectedOperation,
};
pub use self::cancellation::LeanCancellationToken;
#[cfg(unix)]
pub use self::capabilities::prepare_host_artifacts_in;
pub use self::capabilities::{
    LeanCapabilities, LeanPreparedHostArtifacts, prepare_host_artifacts, ready_host_artifacts,
};
pub use self::declaration_search::{
    DeclarationFlags, DeclarationInspection, DeclarationInspectionBudgets, DeclarationInspectionFields,
    DeclarationInspectionRequest, DeclarationInspectionResult, DeclarationNameMatch, DeclarationNameMatchKind,
    DeclarationProofSearchFacts, DeclarationRenderedInfo, DeclarationSearchFacts, DeclarationSearchPruning,
    DeclarationSearchRequest, DeclarationSearchResult, DeclarationSearchRow, DeclarationSearchTimings,
    LeanDerivedWorkFacts,
};
pub use self::host::LeanHost;
pub use self::process::{
    DeclarationVerificationBatchItem, DeclarationVerificationBatchOutcome, DeclarationVerificationBatchRequest,
    DeclarationVerificationBatchRow, DeclarationVerificationFacts, DeclarationVerificationOutcome,
    DeclarationVerificationRequest, DeclarationVerificationStatus, DeclarationVerificationTarget, ProofAttemptEnvelope,
    ProofAttemptOutcome, ProofAttemptRequest, ProofAttemptRow, ProofAttemptStatus, ProofBoundaryCandidate,
    ProofCandidate, ProofEditTarget, ProofPositionSelector, ProofPositionSummary,
};
pub use self::progress::{LeanProgressEvent, LeanProgressSink};
pub use self::session::{
    HeaderImportState, LeanDeclarationFilter, LeanHostRuntimeMetadata, LeanImportLevel, LeanImportProfileMode,
    LeanImportProfilerOptions, LeanImportStats, LeanSession, LeanSessionImportProfile, LeanSourceRange, SessionStats,
};

// Native host service tests use the application boundary in tests/host_services.rs.
