//! Take ownership before any conversion can fail. A pair here groups native
//! slots in the generated Rust code. A Lean product is one object slot.

use lean_rs_sys::lean_object;

use crate::{LeanAbi, LeanCReprAbi, LeanResult, LeanRuntime, LeanType, Obj};

pub struct Slot<'lean, C: LeanCReprAbi> {
    value: C::Owned<'lean>,
    runtime: &'lean LeanRuntime,
}

impl<C: LeanCReprAbi> Slot<'_, C> {
    /// Consume one native argument.
    ///
    /// # Errors
    ///
    /// Returns the type's conversion error if decoding fails.
    ///
    /// # Safety
    ///
    /// The source declaration must give this slot exactly the Lean type
    /// represented by A, including scalar refinements and all boxed fields.
    #[allow(unsafe_code, reason = "only the generator knows the slot's full Lean type")]
    pub unsafe fn decode<A>(self) -> LeanResult<A>
    where
        A: LeanType + for<'a> LeanAbi<'a, CRepr = C>,
    {
        // SAFETY: the declaration fixes A. Transfer the slot to its consuming decoder.
        unsafe { A::from_c(C::release(self.value), self.runtime) }
    }
}

impl Slot<'_, *mut lean_object> {
    pub(super) fn object(&self) -> &Obj<'_> {
        &self.value
    }
}

pub trait Inputs {
    type Owned<'lean>;

    /// # Safety
    ///
    /// Each object is a live owned reference from this attached runtime.
    #[allow(unsafe_code, reason = "take ownership of the caller's native arguments")]
    unsafe fn acquire(self, runtime: &LeanRuntime) -> Self::Owned<'_>;
}

impl<C: LeanCReprAbi> Inputs for C {
    type Owned<'lean> = Slot<'lean, C>;

    #[allow(unsafe_code, reason = "acquire the transferred reference of each boxed slot")]
    unsafe fn acquire(self, runtime: &LeanRuntime) -> Self::Owned<'_> {
        // SAFETY: each boxed slot transfers an independent reference.
        let value = unsafe { self.claim(runtime) };
        Slot { value, runtime }
    }
}

impl<A: Inputs, B: Inputs> Inputs for (A, B) {
    type Owned<'lean> = (A::Owned<'lean>, B::Owned<'lean>);

    #[allow(unsafe_code, reason = "claim both parts of the transferred argument list")]
    unsafe fn acquire(self, runtime: &LeanRuntime) -> Self::Owned<'_> {
        // SAFETY: each part has independent ownership from the same caller.
        unsafe { (self.0.acquire(runtime), self.1.acquire(runtime)) }
    }
}

#[test]
#[allow(
    unsafe_code,
    clippy::expect_used,
    reason = "exercise an owned String pair on an initialized Lean thread"
)]
fn failed_first_decode_releases_later_inputs() {
    use lean_rs_sys::object::lean_is_exclusive;

    use crate::abi::traits::IntoLean;
    use crate::{DecodeCallResult, LeanIo};

    let runtime = LeanRuntime::init().expect("init");
    let first = "first".to_owned().into_lean(runtime);
    let last = "last".to_owned().into_lean(runtime);
    // SAFETY: both arguments transfer fresh references to valid Strings.
    // The encode-only &str decoder rejects a valid String without fabricating
    // an invalid Lean input. The entry returns an owned IO Unit.
    let result = unsafe {
        let raw = super::call((first.clone().into_raw(), last.clone().into_raw()), |(a, b)| {
            let _text = a.decode::<&str>()?;
            let _tail = b.decode::<String>()?;
            Ok(Ok(()))
        });
        LeanIo::<()>::decode_c(raw, runtime)
    };
    let error = result.expect_err("cannot decode a borrowed string");
    assert!(error.to_string().contains("&str cannot decode"), "{error}");
    for obj in [first, last] {
        // SAFETY: each retained reference keeps its heap String alive.
        assert!(unsafe { lean_is_exclusive(obj.as_raw_borrowed()) });
    }
}
