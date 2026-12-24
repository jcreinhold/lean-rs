//! A visitor borrows only its closure. No resource or registration is needed.

use lean_rs_sys::closure::lean_apply_2;
use lean_rs_sys::lean_object;
use lean_rs_sys::object::{lean_box, lean_is_closure, lean_is_scalar};

use super::arguments::Slot;
use crate::abi::traits::LeanBoxedAbi;
use crate::{DecodeCallResult, LeanError, LeanIo, LeanResult, LeanType};

impl Slot<'_, *mut lean_object> {
    /// Borrow a synchronous Lean visitor for this entry on this thread.
    ///
    /// # Errors
    ///
    /// Rejects a non-closure. Invocation reports IO and conversion errors.
    ///
    /// # Safety
    ///
    /// The slot must hold a Lean function of exactly `P → IO D`. It must
    /// accept the owned boxed payload and world token and return an owned
    /// IO result. A closure tag alone does not establish this signature.
    #[allow(
        unsafe_code,
        reason = "the native declaration establishes the boxed closure signature"
    )]
    pub unsafe fn visitor<P, D>(&self) -> LeanResult<impl Fn(P) -> Result<D, String> + '_>
    where
        P: LeanType + for<'lean> LeanBoxedAbi<'lean>,
        D: LeanType + for<'lean> LeanBoxedAbi<'lean>,
    {
        let visitor = self.object();
        let ptr = visitor.as_raw_borrowed();
        // SAFETY: the slot keeps ptr live. Inspect the tag only on heap objects.
        if unsafe { lean_is_scalar(ptr) || !lean_is_closure(ptr) } {
            return Err(LeanError::abi_conversion("expected a Lean visitor"));
        }
        Ok(move |value: P| {
            let runtime = visitor.runtime();
            let payload = value.into_boxed(runtime);
            // SAFETY: boxed application consumes a fresh closure reference,
            // the payload and the erased world token. The declaration fixes
            // the owned result to IO D. The original survives reentry.
            unsafe {
                let raw = lean_apply_2(visitor.clone().into_raw(), payload.into_raw(), lean_box(0));
                LeanIo::<D>::decode_c(raw, runtime).map_err(|e| e.to_string())
            }
        })
    }
}
