//! Lean-owned Rust resources and synchronous Lean visitors.
//!
//! The Lake generator supplies the native entries. Application code receives
//! a shared borrow and a callback that cannot escape or move to another thread.
//! No registry or lock is held while the handler or the callback runs.

use std::any::Any;
use std::ffi::c_void;
use std::sync::OnceLock;

use lean_rs_sys::closure::lean_apply_2;
use lean_rs_sys::external::{
    lean_alloc_external, lean_get_external_class, lean_get_external_data, lean_register_external_class,
};
use lean_rs_sys::lean_object;
use lean_rs_sys::object::{lean_box, lean_is_closure, lean_is_external, lean_is_scalar};

use super::run;
use crate::abi::traits::{IntoLean, LeanBoxedAbi};
use crate::error::panic::catch_callback_panic;
use crate::{DecodeCallResult, LeanAbi, LeanError, LeanIo, LeanResult, LeanRuntime, LeanType, Obj};

// Lean stores a thin data pointer. Keep the trait object's metadata in
// this allocation so all resource types share one external class.
struct Payload(Box<dyn Any + Send + Sync>);

struct Class(*mut c_void);

// SAFETY: Lean owns the immutable class descriptor for the process lifetime.
// Threads only pass its address back to Lean or compare it for identity.
#[allow(unsafe_code, reason = "publish Lean's permanent class identity")]
unsafe impl Send for Class {}
// SAFETY: sharing a class never gives access to mutable class data.
#[allow(unsafe_code, reason = "share Lean's permanent class identity")]
unsafe impl Sync for Class {}

#[allow(unsafe_code, reason = "register the two callbacks for a Rust-only leaf")]
fn class() -> *mut c_void {
    static CLASS: OnceLock<Class> = OnceLock::new();
    // SAFETY: both functions live as long as the linked Lean executable.
    // Only wrap constructs instances of this class.
    CLASS
        .get_or_init(|| Class(unsafe { lean_register_external_class(finalize, foreach) }))
        .0
}

// Resource data contains no Lean children. The visitor is borrowed.
extern "C" fn foreach(_: *mut c_void, _: *mut lean_object) {}

#[allow(unsafe_code, reason = "recover the box on Lean's final reference release")]
unsafe extern "C" fn finalize(data: *mut c_void) {
    // There is no IO result to receive a destructor failure.
    let _outcome = catch_callback_panic(|| {
        // SAFETY: Lean calls this exactly once for the pointer transferred
        // in wrap, after the last borrow ends. Payload is Send.
        drop(unsafe { Box::from_raw(data.cast::<Payload>()) });
        Ok(())
    });
}

#[allow(unsafe_code, reason = "transfer a unique payload to a fresh external object")]
fn wrap<T: Send + Sync + 'static>(runtime: &LeanRuntime, state: T) -> Obj<'_> {
    let class = class();
    let data = Box::into_raw(Box::new(Payload(Box::new(state))));
    // SAFETY: the permanent class owns the matching finalizer. The fresh
    // external object transfers its one owned reference to the Obj.
    unsafe { Obj::from_owned_raw(runtime, lean_alloc_external(class, data.cast())) }
}

#[allow(unsafe_code, reason = "inspect only the private class while the owner is live")]
fn borrow<'a, T: 'static>(owner: &'a Obj<'_>) -> LeanResult<&'a T> {
    let ptr = owner.as_raw_borrowed();
    // SAFETY: the owner keeps ptr live. Only a heap external has a class
    // field, and only our own class guarantees a Payload allocation.
    let payload = unsafe {
        if lean_is_scalar(ptr) || !lean_is_external(ptr) || lean_get_external_class(ptr) != class() {
            return Err(LeanError::abi_conversion("expected a lean-rs resource"));
        }
        &*lean_get_external_data(ptr).cast::<Payload>()
    };
    payload
        .0
        .downcast_ref()
        .ok_or_else(|| LeanError::abi_conversion("wrong Rust resource type"))
}

/// Construct a Lean resource from one owned input. Lean can share the
/// result across tasks and run its destructor on any thread. A destructor
/// panic is contained, with no channel for reporting it.
///
/// # Errors
///
/// Conversion errors, handler errors and unwinding panics produce a Lean
/// `IO.Error`.
///
/// # Safety
///
/// Call on a live, attached Lean thread with the exact native signature
/// `A → IO (LeanRs.Resource Tag)`, where `Tag` names `T`. Transfer a valid
/// owned argument from that runtime and return the owned result to Lean.
/// The adapter and its finalizer must remain linked for the process lifetime.
#[allow(unsafe_code, reason = "the generated adapter attests the owned native input")]
pub unsafe fn create<A, T, C>(arg: C, implementation: fn(A) -> Result<T, String>) -> *mut lean_object
where
    A: LeanType + for<'lean> LeanAbi<'lean, CRepr = C>,
    T: Send + Sync + 'static,
{
    // SAFETY: the adapter transfers an owned A on an initialized Lean thread.
    unsafe {
        run(|runtime| {
            let input = A::from_c(arg, runtime)?;
            Ok(implementation(input).map(|state| wrap(runtime, state)))
        })
    }
}

/// Borrow a resource for an operation with a typed Lean visitor. The
/// visitor runs synchronously on this thread. It can re-enter the operation.
/// Release application locks before calling it.
///
/// # Errors
///
/// The visitor reports Lean IO and conversion errors as strings. The handler
/// decides whether to propagate them. Entry conversion failures, handler
/// errors and unwinding panics produce a Lean `IO.Error`.
///
/// # Safety
///
/// Call on a live, attached Lean thread with the exact native signature
/// `LeanRs.Resource Tag → A → (P → IO D) → IO R`, where `Tag` names `T`.
/// Transfer one owned reference each for the resource and callback, and a
/// valid owned native `A`, all from this runtime. No argument may be borrowed.
/// The callback must accept boxed `P` and the world token and return an
/// owned Lean `IO D`. Return the owned result to Lean.
#[allow(
    unsafe_code,
    reason = "the generated adapter attests the resource and closure signatures"
)]
pub unsafe fn visit<T, A, P, D, R, C>(
    state: *mut lean_object,
    arg: C,
    callback: *mut lean_object,
    implementation: fn(&T, A, &dyn Fn(P) -> Result<D, String>) -> Result<R, String>,
) -> *mut lean_object
where
    T: Send + Sync + 'static,
    A: LeanType + for<'lean> LeanAbi<'lean, CRepr = C>,
    P: LeanType + for<'lean> LeanBoxedAbi<'lean>,
    D: LeanType + for<'lean> LeanBoxedAbi<'lean>,
    R: LeanType + for<'lean> IntoLean<'lean>,
{
    // SAFETY: acquire both owned objects before the fallible A decode.
    // All three inputs belong to this initialized thread's Lean runtime.
    unsafe {
        run(|runtime| {
            let owner = Obj::from_owned_raw(runtime, state);
            let visitor = Obj::from_owned_raw(runtime, callback);
            let input = A::from_c(arg, runtime)?;
            let resource = borrow(&owner)?;
            if lean_is_scalar(callback) || !lean_is_closure(callback) {
                return Err(LeanError::abi_conversion("expected a Lean visitor"));
            }
            let invoke = |value: P| {
                let payload = value.into_boxed(runtime);
                // SAFETY: boxed IO application consumes a fresh closure
                // reference, the payload, and the erased world token.
                // The declared visitor fixes the owned result to IO D.
                let raw = lean_apply_2(visitor.clone().into_raw(), payload.into_raw(), lean_box(0));
                LeanIo::<D>::decode_c(raw, runtime).map_err(|e| e.to_string())
            };
            Ok(implementation(resource, input, &invoke).map(|out| out.into_lean(runtime)))
        })
    }
}

#[cfg(test)]
mod tests;
