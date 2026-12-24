//! Native adapters for a Lean executable calling Rust.
//!
//! The executable owns Lean's runtime and threads. An adapter decodes
//! its input before invoking application code, which receives only Rust
//! values. A Rust error or an unwinding panic becomes an `IO.Error`.
//! Aborts, including `panic = "abort"`, terminate the process.

use lean_rs_sys::lean_object;

use crate::abi::structure::alloc_ctor_with_objects;
use crate::abi::traits::IntoLean;
use crate::error::{bound_message, panic::catch_callback_panic};
use crate::{LeanAbi, LeanResult, LeanRuntime, LeanType, Obj};

mod arguments;
pub mod resource;
mod visitor;

/// Implementation detail of the matching Lake generator.
/// Claim the supplied arguments before decoding any of them. The generated
/// closure borrows its slots only for this invocation.
///
/// # Errors
///
/// A conversion error, handler error or unwinding panic becomes an IO error.
///
/// # Safety
///
/// Call only on a live, attached Lean thread. Each supplied slot must
/// match its declared Lean type and carry one owned reference if boxed.
/// Generated entries pass every slot here. A compatibility wrapper that
/// captures a raw argument must consume it before any other fallible work.
/// Keep the runtime live throughout and return the owned result to Lean
/// as the matching `IO R`.
#[allow(
    unsafe_code,
    reason = "the adapter establishes the calling thread and all slot ownership"
)]
#[doc(hidden)]
pub unsafe fn call<A: arguments::Inputs, R>(
    args: A,
    implementation: impl for<'a> FnOnce(A::Owned<'a>) -> LeanResult<Result<R, String>>,
) -> *mut lean_object
where
    R: LeanType + for<'lean> IntoLean<'lean>,
{
    // SAFETY: all inputs are transferred by the native caller on this runtime.
    unsafe {
        run(|runtime| {
            let owned = args.acquire(runtime);
            Ok(implementation(owned)?.map(|output| output.into_lean(runtime)))
        })
    }
}

/// Implement a unary Lean `@[extern]` returning `IO` with a Rust function.
///
/// Takes ownership of the argument. Returns one owned Lean `IO` result
/// to the native caller. Errors are bounded at [`crate::LEAN_ERROR_MESSAGE_LIMIT`]
/// UTF-8 bytes.
///
/// # Safety
///
/// Call only from a matching Lean native entry on an initialized Lean
/// thread. The runtime must stay live and the thread attached throughout.
/// The declared Lean types must match `A → IO R` exactly. `arg` must be a
/// valid native argument for `A`, including one transferred reference for
/// a boxed value from this runtime. A borrowed `@&` argument is invalid.
/// Return the result to the caller as its owned `IO R` value.
#[allow(
    unsafe_code,
    reason = "only a native adapter can attest the calling thread and owned argument"
)]
pub unsafe fn io<A, R, C>(arg: C, implementation: fn(A) -> Result<R, String>) -> *mut lean_object
where
    A: LeanType + for<'lean> LeanAbi<'lean, CRepr = C>,
    R: LeanType + for<'lean> IntoLean<'lean>,
{
    // SAFETY: the adapter transfers an owned A on an initialized Lean thread.
    unsafe {
        run(|runtime| {
            let value = A::from_c(arg, runtime)?;
            Ok(implementation(value).map(|output| output.into_lean(runtime)))
        })
    }
}

/// # Safety
///
/// The caller must keep this Lean thread attached and the runtime live
/// until the returned owned IO result is transferred back to Lean.
#[allow(unsafe_code, reason = "borrow the calling Lean thread for one native entry")]
unsafe fn run(
    operation: impl for<'lean> FnOnce(&'lean LeanRuntime) -> LeanResult<Result<Obj<'lean>, String>>,
) -> *mut lean_object {
    let call = |runtime: &LeanRuntime| {
        let result = catch_callback_panic(|| operation(runtime));
        match result {
            Ok(Ok(output)) => alloc_ctor_with_objects(runtime, 0, [output]),
            Ok(Err(message)) => user_error(runtime, message),
            Err(error) => user_error(runtime, error.to_string()),
        }
        .into_raw()
    };
    // SAFETY: the native caller keeps the runtime and its thread live for this call.
    unsafe { LeanRuntime::with_caller(call) }
}

fn user_error(runtime: &LeanRuntime, message: String) -> Obj<'_> {
    // IO.Error.userError is constructor 18 in Init.System.IOError, as in
    // error::io's decoder. lean_io_result_mk_error wraps it with tag 1.
    let message = bound_message(message).into_lean(runtime);
    let error = alloc_ctor_with_objects(runtime, 18, [message]);
    alloc_ctor_with_objects(runtime, 1, [error])
}
