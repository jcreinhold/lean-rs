//! The fixed prover shim ABI and limits shared by host and worker clients.
//! No native linking, discovery or application policy.

#![forbid(unsafe_code)]

pub mod host_shim_abi;

/// Default heartbeat ceiling—matches Lean's own `maxHeartbeats` default
/// at 4.29.1 (`Lean.Core.maxHeartbeats`).
pub const LEAN_HEARTBEAT_LIMIT_DEFAULT: u64 = 200_000;

/// Upper bound on the heartbeat ceiling. 1000× the default; values above
/// saturate at this ceiling so a runaway elaborator finishes in bounded
/// real time on every supported host.
pub const LEAN_HEARTBEAT_LIMIT_MAX: u64 = 200_000_000;

/// Default byte budget for the diagnostic collection returned per call
/// (64 KiB ≈ 16 default-bounded messages).
pub const LEAN_DIAGNOSTIC_BYTE_LIMIT_DEFAULT: usize = 64 * 1024;

/// Upper bound on the diagnostic byte budget (1 MiB).
pub const LEAN_DIAGNOSTIC_BYTE_LIMIT_MAX: usize = 1024 * 1024;

/// Lake output directory for the bundled shims on a validated Lean version.
/// Versions without a dedicated directory use Lake's default.
#[must_use]
pub fn shim_output_key(version: &str) -> Option<&'static str> {
    (version == "4.37.0").then_some("lean-4.37.0")
}
