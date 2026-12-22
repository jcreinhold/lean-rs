//! Lean natural numbers. Use [`Nat`] for lossless values, or the checked
//! readers here when a caller needs a machine-sized result.

use lean_rs_sys::nat_int::{lean_cstr_to_nat, lean_int_big_le, lean_int_big_nonneg};
use lean_rs_sys::object::{lean_is_mpz, lean_is_scalar, lean_unbox};
use lean_rs_sys::scalar::{lean_uint64_to_nat, lean_usize_to_nat};

use super::traits::{IntoLean, TryFromLean, conversion_error};
use super::{Nat, int};
use crate::{LeanResult, LeanRuntime, Obj};

#[allow(
    unsafe_code,
    reason = "construct one owned Lean natural with the runtime's width dispatch"
)]
pub(crate) fn from_u64(runtime: &LeanRuntime, n: u64) -> Obj<'_> {
    // SAFETY: every u64 is accepted and the result transfers one owned reference.
    unsafe { Obj::from_owned_raw(runtime, lean_uint64_to_nat(n)) }
}

/// Construct a Lean `Nat` from a Rust `usize`.
#[must_use]
#[allow(unsafe_code, reason = "construct one owned Lean natural from a machine word")]
pub fn from_usize(runtime: &LeanRuntime, n: usize) -> Obj<'_> {
    // SAFETY: every usize is accepted and the result transfers one owned reference.
    unsafe { Obj::from_owned_raw(runtime, lean_usize_to_nat(n)) }
}

impl<'lean> IntoLean<'lean> for Nat {
    #[allow(unsafe_code, reason = "pass a canonical decimal numeral to Lean")]
    fn into_lean(self, runtime: &'lean LeanRuntime) -> Obj<'lean> {
        if let Ok(n) = u64::try_from(&self) {
            return from_u64(runtime, n);
        }
        let mut decimal = self.to_str_radix(10);
        decimal.push('\0');
        // SAFETY: the decimal digits contain no NUL. The terminated buffer
        // outlives the call, which returns one owned Lean Nat.
        unsafe { Obj::from_owned_raw(runtime, lean_cstr_to_nat(decimal.as_ptr().cast())) }
    }
}

#[allow(unsafe_code, reason = "inspect only scalar-tagged payloads")]
fn small(obj: &Obj<'_>) -> Option<usize> {
    let raw = obj.as_raw_borrowed();
    // SAFETY: only scalar pointers are unboxed.
    unsafe { lean_is_scalar(raw).then(|| lean_unbox(raw)) }
}

impl<'lean> TryFromLean<'lean> for Nat {
    fn try_from_lean(obj: Obj<'lean>) -> LeanResult<Self> {
        if let Some(n) = small(&obj) {
            return Ok(Self::from(n));
        }
        Self::try_from(int::decode_heap(obj)?).map_err(|_| conversion_error("negative Lean integer cannot be a Nat"))
    }
}

/// Decode an owned Lean `Nat` into a Rust `u64`, including heap integers.
///
/// # Errors
///
/// Returns a conversion error for a wrong object shape or an out-of-range value.
pub fn try_to_u64(obj: Obj<'_>) -> LeanResult<u64> {
    if let Some(n) = small(&obj) {
        return Ok(n as u64);
    }
    // Bound the work of decoding even if the input has millions of digits.
    let raw = obj.as_raw_borrowed();
    let max = from_u64(obj.runtime(), u64::MAX);
    #[allow(unsafe_code, reason = "compare a checked heap integer before converting it")]
    // SAFETY: small ruled out a scalar. Only a live MPZ reaches the sign and
    // range checks. Both operations borrow their arguments.
    unsafe {
        if !lean_is_mpz(raw) || !lean_int_big_nonneg(raw) || !lean_int_big_le(raw, max.as_raw_borrowed()) {
            return Err(conversion_error("expected a Lean Nat that fits Rust u64"));
        }
    }
    u64::try_from(int::decode_heap(obj)?).map_err(|_| conversion_error("Lean Nat does not fit Rust u64"))
}

/// Decode an owned Lean `Nat` into a Rust `usize`, including heap integers.
///
/// # Errors
///
/// Returns a conversion error for a wrong object shape or an out-of-range value.
pub fn try_to_usize(obj: Obj<'_>) -> LeanResult<usize> {
    usize::try_from(try_to_u64(obj)?).map_err(|_| conversion_error("Lean Nat does not fit Rust usize"))
}
