//! Native prover operations. Safe dispatch requires an application-attested image and import scope.
//! All clients share this crate's single import transaction lock and the binding runtime.

pub mod host_bridge;
pub mod module;

/// Bounded diagnostics and runtime controls used by host services.
pub mod support {
    pub use lean_rs_runtime::abi::string_from_str;
    pub use lean_rs_runtime::error::{
        host_callback_panic, host_cancelled, host_internal, host_module_init, host_resource_exhausted,
        host_resource_exhausted_with_facts, host_unsupported,
    };
}
