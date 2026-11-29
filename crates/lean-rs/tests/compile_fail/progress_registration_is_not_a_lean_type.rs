//! A progress callback from `LeanProgressCallback::register` cannot pass to a
//! checked export. `mem::forget` could leak it, which skips the drop that ends
//! the registration, and Lean could then call the closure after its borrows
//! end. Only the `LeanProgressScope` that `LeanProgressCallback::scope` lends
//! passes to a checked export.

use lean_rs::{LeanCapability, LeanIo, LeanProgressCallback};

fn bind(capability: &LeanCapability<'_>) {
    let _run = capability.exported::<(&LeanProgressCallback<'_>, u64), LeanIo<u8>>("tick_handle_loop");
}

fn main() {
    let _ = bind;
}
