//! The typed export path needs no `unsafe`: a build-script manifest opens the
//! capability, `exported` checks each binding against the Lean type the build
//! recorded, and `call` checks that the thread is attached. The `unsafe` block
//! inside `build_manifest!` belongs to `lean-rs`, so this crate's
//! `forbid(unsafe_code)` does not reach it. A callback whose closure borrows a
//! local passes the same way inside `LeanProgressCallback::scope`.

#![forbid(unsafe_code)]

use std::error::Error;
use std::sync::atomic::{AtomicU64, Ordering};

use lean_rs::{
    LeanCallbackFlow, LeanCallbackHandle, LeanCapability, LeanIo, LeanProgressCallback, LeanProgressScope,
    LeanProgressTick, LeanResult, LeanRuntime,
};

// A real build script sets its own manifest variable. Any variable that names
// a file when this crate compiles serves for a compile check.
fn open(runtime: &LeanRuntime) -> LeanResult<LeanCapability<'_>> {
    LeanCapability::from_build_manifest(runtime, lean_rs::build_manifest!("CARGO_MANIFEST_PATH"))
}

fn add(capability: &LeanCapability<'_>) -> Result<u64, Box<dyn Error>> {
    let add = capability.exported::<(u64, u64), u64>("add")?;
    Ok(add.call(2, 3)?)
}

fn ticks(capability: &LeanCapability<'_>) -> Result<u8, Box<dyn Error>> {
    let callback = LeanCallbackHandle::<LeanProgressTick>::register(|_| LeanCallbackFlow::Continue)?;
    let run = capability.exported::<(&LeanCallbackHandle<LeanProgressTick>, u64), LeanIo<u8>>("tick_handle_loop")?;
    Ok(run.call(&callback, 3)?)
}

fn scoped_ticks(capability: &LeanCapability<'_>) -> Result<u64, Box<dyn Error>> {
    let seen = AtomicU64::new(0);
    LeanProgressCallback::scope(
        |_| {
            seen.fetch_add(1, Ordering::Relaxed);
            LeanCallbackFlow::Continue
        },
        |progress| -> Result<u8, Box<dyn Error>> {
            let run = capability.exported::<(LeanProgressScope<'_>, u64), LeanIo<u8>>("tick_handle_loop")?;
            Ok(run.call(progress, 3)?)
        },
    )?;
    Ok(seen.load(Ordering::Relaxed))
}

fn main() {
    let _ = (open, add, ticks, scoped_ticks);
}
