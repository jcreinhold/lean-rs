//! Runtime memory guardrail entry points.
//!
//! These symbols are exported by `libleanshared` but are not part of
//! `lean.h`'s object ABI. They configure Lean's best-effort memory checks;
//! they do not reclaim retained runtime state.

unsafe extern "C" {
    /// Set Lean's process-global maximum memory in bytes.
    ///
    /// # Safety
    ///
    /// No other thread may check or set Lean's memory limit during this call.
    /// Lean 4.37 uses a non-atomic global. Set it once before runtime startup.
    pub fn lean_internal_set_max_memory(max: usize) -> crate::lean_obj_res;
}
