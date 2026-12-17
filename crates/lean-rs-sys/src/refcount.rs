//! Reference-count fast paths from Lean 4.37’s `lean.h`.
//!
//! The header encodes the runtime mode in the RC sign:
//! - `m_rc > 0` —single-threaded: bump or decrement in place.
//! - `m_rc < 0` — thread-shared or frozen. Increments subtract from live counts.
//! - `m_rc == 0`—persistent (compact regions); never refcounted.
//!
//! Read the mode before issuing any write. Lean stores persistent literals in read-only memory.

// These mirrors of `lean.h`'s `static inline` helpers must inline through the
// FFI boundary for the fast paths to be free; that is the design.
#![allow(clippy::inline_always)]

use core::sync::atomic::Ordering;

use crate::object::{lean_is_scalar, load_rc};
use crate::repr::LeanObjectRepr;
use crate::types::lean_object;

// Pinned by the supported lean.h digest and allocator_config.c.
const RC_STICKY: i32 = i32::MIN + 0x1000_0000;
const RC_INC_MAX: usize = 0x1_0000;

unsafe extern "C" {
    /// Lean's cold path for increments above `LEAN_RC_INC_MAX`.
    ///
    /// # Safety
    ///
    /// Pass a live non-scalar object and an increment above the inline limit.
    /// For a single-threaded object the caller must have exclusive access to the count.
    pub fn lean_inc_ref_huge_n(o: *mut lean_object, n: usize);

    /// Cold path for refcount-zero decrement (`lean.h:552`). Invoked by
    /// [`lean_dec_ref`] when the live count would cross to zero and the
    /// object actually needs freeing.
    pub fn lean_dec_ref_cold(o: *mut lean_object);

    /// Mark a heap object—and everything reachable from it—as
    /// multi-threaded (`lean.h:612`).
    pub fn lean_mark_mt(o: *mut lean_object);

    /// Mark a heap object as persistent so its refcount is no longer
    /// updated (`lean.h:613`).
    pub fn lean_mark_persistent(o: *mut lean_object);
}

/// Add `n` references using Lean's sticky-count thresholds. Counts that
/// overflow into the frozen range keep the object alive indefinitely.
///
/// # Safety
///
/// `o` must be a live non-scalar Lean object. For a single-threaded
/// object the caller must hold exclusive access to its reference count.
#[inline(always)]
pub unsafe fn lean_inc_ref_n(o: *mut lean_object, n: usize) {
    if n > RC_INC_MAX {
        // SAFETY: live non-scalar object and an increment above the header's inline limit.
        unsafe { lean_inc_ref_huge_n(o, n) };
        return;
    }
    // SAFETY: the caller holds a live reference to this non-scalar object.
    let cur = unsafe { load_rc(o) };
    let delta = n as i32;
    if cur > 0 {
        // Like lean_internal_add_rc, a bounded increment wraps into the frozen range.
        // SAFETY: a nonzero count identifies a writable header held by the caller.
        unsafe {
            (*o.cast::<LeanObjectRepr>())
                .m_rc
                .store(cur.wrapping_add(delta), Ordering::Relaxed);
        };
    } else if cur < 0 && cur > RC_STICKY {
        // Multi-threaded: m_rc is negated, so increment-by-n is fetch_sub(n).
        // SAFETY: a nonzero count identifies a writable header held by the caller.
        unsafe { (*o.cast::<LeanObjectRepr>()).m_rc.fetch_sub(delta, Ordering::Relaxed) };
    }
}

/// Bump `o`'s refcount by one (`lean.h:548–550`).
///
/// # Safety
///
/// Same as [`lean_inc_ref_n`].
#[inline(always)]
pub unsafe fn lean_inc_ref(o: *mut lean_object) {
    // SAFETY: forwards to lean_inc_ref_n with the same precondition.
    unsafe { lean_inc_ref_n(o, 1) }
}

/// Bump `o`'s refcount by one, or no-op for scalar-tagged pointers
/// (`lean.h:561`).
///
/// # Safety
///
/// `o` must be either a scalar-tagged pointer (low bit set) or a valid Lean
/// heap object. The scalar branch is unconditionally safe; the heap branch
/// inherits [`lean_inc_ref`]'s precondition.
#[inline(always)]
pub unsafe fn lean_inc(o: *mut lean_object) {
    // SAFETY: scalar check inspects pointer bits only; the heap branch
    // inherits `lean_inc_ref`'s precondition (non-scalar object).
    unsafe {
        if !lean_is_scalar(o) {
            lean_inc_ref(o);
        }
    }
}

/// Bump `o`'s refcount by `n`, or no-op for scalar-tagged pointers
/// (`lean.h:562`).
///
/// # Safety
///
/// Same as [`lean_inc`].
#[inline(always)]
pub unsafe fn lean_inc_n(o: *mut lean_object, n: usize) {
    // SAFETY: scalar check inspects pointer bits only; the heap branch
    // inherits `lean_inc_ref_n`'s precondition (non-scalar object).
    unsafe {
        if !lean_is_scalar(o) {
            lean_inc_ref_n(o, n);
        }
    }
}

/// Decrement `o`'s refcount, taking the cold path to free if it reaches zero
/// (`lean.h:554–560`).
///
/// # Safety
///
/// `o` must be a valid non-scalar Lean heap object. The runtime invariant
/// that `m_rc == 0` means "persistent, no refcounting" is honoured: this
/// function is a no-op in that case.
///
/// # Panics
///
/// The single-threaded fast path only runs when `m_rc > 1`, so subtracting
/// 1 cannot underflow; the panic guard exists to catch a future invariant
/// breach (e.g. unsynchronized concurrent mutation) rather than a
/// recoverable condition.
#[inline(always)]
pub unsafe fn lean_dec_ref(o: *mut lean_object) {
    // SAFETY: precondition above; cold path is `LEAN_EXPORT`'d.
    let cur = unsafe { load_rc(o) };
    if cur > 1 {
        // `cur > 1` so subtracting 1 cannot wrap; `strict_sub` surfaces any
        // future invariant breach as a panic instead of silently wrapping.
        // SAFETY: a nonzero count identifies a writable header held by the caller.
        unsafe {
            (*o.cast::<LeanObjectRepr>())
                .m_rc
                .store(cur.strict_sub(1), Ordering::Relaxed);
        };
    } else if cur != 0 {
        // Either ST with cur==1, or MT with negated count whose abs value is
        // the live count. The C source calls `lean_dec_ref_cold` in either
        // case; the cold path handles MT subtraction internally.
        // SAFETY: cold path is the only safe way to free; it takes ownership.
        unsafe { lean_dec_ref_cold(o) }
    }
}

/// Decrement `o`'s refcount, or no-op for scalar-tagged pointers
/// (`lean.h:563`).
///
/// # Safety
///
/// Same as [`lean_inc`].
#[inline(always)]
pub unsafe fn lean_dec(o: *mut lean_object) {
    // SAFETY: scalar check inspects pointer bits only; heap branch inherits
    // `lean_dec_ref`'s precondition (non-scalar Lean heap object).
    unsafe {
        if !lean_is_scalar(o) {
            lean_dec_ref(o);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Pure-Rust coverage of the refcount fast paths over a synthetic,
    //! Rust-owned object header. These never cross the refcount to zero, so
    //! the `lean_dec_ref_cold` extern is never reached and the tests run
    //! unchanged under `cargo miri test`—where they validate the
    //! atomic field provenance and alignment the FFI relies on.

    use super::{lean_dec, lean_dec_ref, lean_inc, lean_inc_n, lean_inc_ref, lean_inc_ref_n};
    use crate::object::lean_box;
    use crate::repr::test_support::MockObject;

    #[test]
    fn increment_respects_sticky_boundary_and_single_thread_overflow() {
        for (before, after) in [
            (super::RC_STICKY + 1, super::RC_STICKY),
            (super::RC_STICKY, super::RC_STICKY),
            (i32::MIN + 1, i32::MIN + 1),
            (i32::MAX, i32::MIN),
        ] {
            let obj = MockObject::new(before, 0, 0);
            // SAFETY: the mock supplies the full header. The count never needs a payload.
            unsafe { lean_inc_ref(obj.ptr()) };
            assert_eq!(obj.rc(), after);
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls the linked Lean increment helper")]
    fn huge_increment_uses_runtime_without_narrowing() {
        let obj = MockObject::new(1, 0, 0);
        // SAFETY: this live, exclusively held synthetic header suffices for
        // the count-only cold helper. There is no decrement or destruction.
        unsafe { lean_inc_ref_n(obj.ptr(), usize::MAX) };
        assert!(obj.rc() <= super::RC_STICKY);
    }

    #[test]
    fn persistent_literal_needs_only_read_access() {
        // Immutable, four-byte aligned storage with an all-zero Lean header.
        static LITERAL: [i32; 2] = [0; 2];
        let obj = LITERAL.as_ptr().cast_mut().cast();
        // SAFETY: a zero count denotes a persistent header. The count accessors
        // only read this field and do not require a payload or writable memory.
        unsafe {
            assert!(crate::object::lean_is_persistent(obj));
            lean_inc(obj);
            lean_dec(obj);
            assert!(crate::object::lean_is_persistent(obj));
        }
    }

    #[test]
    fn single_threaded_inc_dec_round_trips() {
        let obj = MockObject::new(1, 0, 0);
        let o = obj.ptr();
        // SAFETY: `o` is a valid non-scalar header; rc stays > 0 throughout,
        // so the decrement never reaches the cold path.
        unsafe {
            lean_inc_ref(o);
            assert_eq!(obj.rc(), 2);
            lean_dec_ref(o);
            assert_eq!(obj.rc(), 1);
        }
    }

    #[test]
    fn inc_ref_n_adds_in_place() {
        let obj = MockObject::new(1, 0, 0);
        let o = obj.ptr();
        // SAFETY: as above; only the single-threaded store path runs.
        unsafe {
            lean_inc_ref_n(o, 9);
        }
        assert_eq!(obj.rc(), 10);
    }

    #[test]
    fn multi_threaded_inc_decrements_negated_count() {
        // Multi-threaded objects store the live count negated; an increment is
        // a `fetch_sub`, so the field moves further negative.
        let obj = MockObject::new(-1, 0, 0);
        let o = obj.ptr();
        // SAFETY: valid non-scalar header; the MT branch is a relaxed
        // `fetch_sub` with no cold-path dispatch.
        unsafe {
            lean_inc_ref(o);
        }
        assert_eq!(obj.rc(), -2);
    }

    #[test]
    fn scalar_pointers_are_left_untouched() {
        // A scalar-tagged pointer never aliases an allocation; inc/dec must be
        // pure pointer-bit no-ops that touch no memory.
        // SAFETY: `lean_box` is pointer arithmetic; `lean_inc`/`lean_dec`
        // inspect the scalar tag and return without dereferencing.
        unsafe {
            let scalar = lean_box(42);
            lean_inc(scalar);
            lean_inc_n(scalar, 7);
            lean_dec(scalar);
            assert_eq!(scalar, lean_box(42));
        }
    }
}
