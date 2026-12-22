//! Owned Lean integers. Only Lean inspects the representation of a heap integer.

use lean_rs_sys::nat_int::{
    lean_cstr_to_int, lean_int_big_div, lean_int_big_mod, lean_int_big_neg, lean_int_big_nonneg,
};
use lean_rs_sys::object::{lean_is_mpz, lean_is_scalar, lean_unbox};
use lean_rs_sys::scalar::{lean_int64_to_int, lean_scalar_to_int64};
use num_bigint::Sign;

use super::Int;
use super::traits::{IntoLean, TryFromLean, conversion_error};
use crate::{LeanResult, LeanRuntime, Obj};

#[allow(
    unsafe_code,
    reason = "construct one owned Lean integer with the runtime's width dispatch"
)]
pub(crate) fn from_i64(runtime: &LeanRuntime, n: i64) -> Obj<'_> {
    // SAFETY: every i64 is accepted and the result transfers one owned reference.
    unsafe { Obj::from_owned_raw(runtime, lean_int64_to_int(n)) }
}

impl<'lean> IntoLean<'lean> for Int {
    #[allow(unsafe_code, reason = "pass a canonical decimal numeral to Lean")]
    fn into_lean(self, runtime: &'lean LeanRuntime) -> Obj<'lean> {
        if let Ok(n) = i64::try_from(&self) {
            return from_i64(runtime, n);
        }
        let mut decimal = self.to_str_radix(10);
        decimal.push('\0');
        // SAFETY: the optional minus and decimal digits contain no NUL. The terminated
        // buffer outlives the call, which returns one owned Lean Int.
        unsafe { Obj::from_owned_raw(runtime, lean_cstr_to_int(decimal.as_ptr().cast())) }
    }
}

impl<'lean> TryFromLean<'lean> for Int {
    #[allow(
        unsafe_code,
        reason = "check the tagged payload before interpreting it as a signed integer"
    )]
    fn try_from_lean(obj: Obj<'lean>) -> LeanResult<Self> {
        let raw = obj.as_raw_borrowed();
        // SAFETY: only scalar pointers reach the two scalar projections. A Lean
        // Int uses at most 32 payload bits, including the sign bit.
        unsafe {
            if lean_is_scalar(raw) {
                if u32::try_from(lean_unbox(raw)).is_err() {
                    return Err(conversion_error("invalid Lean Int scalar"));
                }
                return Ok(Self::from(lean_scalar_to_int64(raw)));
            }
        }
        decode_heap(obj)
    }
}

/// A heap `Nat` is a valid Lean `Int`. The heap branch of `lean_nat_to_int` is identity.
/// Use Lean's arithmetic on positive magnitudes. A radix of 2^24 keeps both the
/// divisor and every remainder in the small Int range and yields three bytes per step.
#[allow(
    unsafe_code,
    reason = "read a checked MPZ through Lean's borrowing integer operations"
)]
pub(super) fn decode_heap(mut obj: Obj<'_>) -> LeanResult<Int> {
    let runtime = obj.runtime();
    let raw = obj.as_raw_borrowed();
    // SAFETY: the scalar test precedes the header read. Only a live MPZ
    // reaches the sign query and negation. Negation borrows its input.
    let sign = unsafe {
        if lean_is_scalar(raw) || !lean_is_mpz(raw) {
            return Err(conversion_error("expected a Lean integer object"));
        }
        if lean_int_big_nonneg(raw) {
            Sign::Plus
        } else {
            obj = Obj::from_owned_raw(runtime, lean_int_big_neg(raw));
            Sign::Minus
        }
    };
    let radix = from_i64(runtime, 1 << 24);
    let mut bytes = Vec::new();
    loop {
        let n = obj.as_raw_borrowed();
        // SAFETY: obj owns a nonnegative Int throughout. Scalar quotients terminate
        // the loop. For MPZ quotients both operations borrow n and the nonzero
        // radix. Their results are owned and the remainder fits a scalar.
        unsafe {
            if lean_is_scalar(n) {
                bytes.extend_from_slice(&lean_scalar_to_int64(n).to_le_bytes());
                break;
            }
            let divisor = radix.as_raw_borrowed();
            let rem = Obj::from_owned_raw(runtime, lean_int_big_mod(n, divisor));
            bytes.extend_from_slice(&lean_unbox(rem.as_raw_borrowed()).to_le_bytes()[..3]);
            obj = Obj::from_owned_raw(runtime, lean_int_big_div(n, divisor));
        }
    }
    Ok(Int::from_bytes_le(sign, &bytes))
}
