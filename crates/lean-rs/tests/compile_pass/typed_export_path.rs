//! The typed export path needs no `unsafe`: a build-script manifest opens the
//! capability, `exported` checks each binding against the Lean type the build
//! recorded, and `call` checks that the thread is attached. The `unsafe` block
//! inside `build_manifest!` belongs to `lean-rs`, so this crate's
//! `forbid(unsafe_code)` does not reach it.

#![forbid(unsafe_code)]

use std::error::Error;

use lean_rs::{
    LeanCallbackFlow, LeanCallbackHandle, LeanCapability, LeanIo, LeanProgressTick, LeanResult, LeanRuntime,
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

fn main() {
    let _ = (open, add, ticks);
}
