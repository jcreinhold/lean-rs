//! The `LeanProgressScope` that `LeanProgressCallback::scope` lends cannot
//! leave the body. The scope drops the registration when the body returns, so
//! a kept `LeanProgressScope` would point at freed memory.

use lean_rs::{LeanCallbackFlow, LeanError, LeanProgressCallback};

fn main() -> Result<(), LeanError> {
    let mut kept = None;
    LeanProgressCallback::scope(
        |_| LeanCallbackFlow::Continue,
        |progress| {
            kept = Some(progress);
            Ok::<_, LeanError>(())
        },
    )?;
    assert!(kept.is_some());
    Ok(())
}
