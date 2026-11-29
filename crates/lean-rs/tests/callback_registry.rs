//! Public callback registry tests.
//!
//! These tests reuse the Lean callback-loop export from the trampoline
//! spike, but the Rust side goes through the public RAII registry
//! instead of passing a stack pointer and test-local trampoline.

#![allow(unsafe_code, clippy::expect_used, clippy::panic)]

#[path = "../examples/support/callback_fixture.rs"]
mod callback_fixture;
use std::sync::{Arc, Mutex};

use lean_rs::abi::traits::IntoLean;
use lean_rs::module::{LeanIo, LeanLibrary};
use lean_rs::{
    HostStage, LeanCallbackFlow, LeanCallbackHandle, LeanCallbackStatus, LeanCheckedExportError, LeanDiagnosticCode,
    LeanError, LeanProgressCallback, LeanProgressScope, LeanProgressTick, LeanRuntime, LeanStringEvent,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SeenEvent {
    current: u64,
    total: u64,
}

impl From<LeanProgressTick> for SeenEvent {
    fn from(value: LeanProgressTick) -> Self {
        Self {
            current: value.current,
            total: value.total,
        }
    }
}

fn callback_loop<'lean, 'lib>(
    library: &'lib LeanLibrary<'lean>,
) -> lean_rs::LeanUncheckedExport<'lean, 'lib, (usize, usize, u64), LeanIo<u8>> {
    let module = library
        .initialize_module("lean_rs_interop_consumer", "LeanRsInteropConsumer")
        .expect("consumer root module initializes");
    // SAFETY: the fixture/export signature is pinned by the Lean source for this call.
    unsafe { module.exported_unchecked::<(usize, usize, u64), LeanIo<u8>>("lean_rs_interop_consumer_callback_loop") }
        .expect("callback loop export resolves")
}

fn string_callback_loop<'lean, 'lib>(
    library: &'lib LeanLibrary<'lean>,
) -> lean_rs::LeanUncheckedExport<'lean, 'lib, (usize, usize, Vec<String>), LeanIo<u8>> {
    let module = library
        .initialize_module("lean_rs_interop_consumer", "LeanRsInteropConsumer")
        .expect("consumer root module initializes");
    // SAFETY: the fixture/export signature is pinned by the Lean source for this call.
    unsafe {
        module.exported_unchecked::<(usize, usize, Vec<String>), LeanIo<u8>>(
            "lean_rs_interop_consumer_string_callback_loop",
        )
    }
    .expect("string callback loop export resolves")
}

#[test]
fn registered_callback_runs_through_typed_lean_export() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let callback_loop = callback_loop(capability.library());
    let events = Arc::new(Mutex::new(Vec::new()));
    let callback_events = Arc::clone(&events);
    let callback = LeanCallbackHandle::<LeanProgressTick>::register(move |event| {
        callback_events
            .lock()
            .expect("callback events lock is not poisoned")
            .push(SeenEvent::from(event));
        LeanCallbackFlow::Continue
    })
    .expect("callback registration succeeds");

    let (handle, trampoline) = callback.abi_parts();
    // SAFETY: The live registry registration supplies the exact trampoline and handle for this synchronous export.
    let status = unsafe { callback_loop.call(handle, trampoline, 4) }.expect("callback loop returns");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Ok),);
    assert!(callback.last_error().is_none());
    assert_eq!(
        events.lock().expect("callback events lock is not poisoned").as_slice(),
        &[
            SeenEvent { current: 0, total: 4 },
            SeenEvent { current: 1, total: 4 },
            SeenEvent { current: 2, total: 4 },
            SeenEvent { current: 3, total: 4 },
        ],
    );
}

#[test]
fn scoped_progress_callback_can_borrow_stack_context() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let callback_loop = callback_loop(capability.library());
    let events = Mutex::new(Vec::new());
    let callback = LeanProgressCallback::register(|event| {
        events
            .lock()
            .expect("callback events lock is not poisoned")
            .push(SeenEvent::from(event));
        LeanCallbackFlow::Continue
    })
    .expect("scoped progress callback registration succeeds");

    let (handle, trampoline) = callback.abi_parts();
    // SAFETY: The live registry registration supplies the exact trampoline and handle for this synchronous export.
    let status = unsafe { callback_loop.call(handle, trampoline, 3) }.expect("callback loop returns");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Ok));
    assert_eq!(
        events.lock().expect("callback events lock is not poisoned").as_slice(),
        &[
            SeenEvent { current: 0, total: 3 },
            SeenEvent { current: 1, total: 3 },
            SeenEvent { current: 2, total: 3 },
        ],
    );
}

#[test]
fn scoped_progress_callback_decodes_progress_shim_statuses() {
    let runtime = LeanRuntime::init().expect("Lean runtime initialisation must succeed");
    let callback = LeanProgressCallback::register(|_| {
        panic!("lean-rs scoped progress callback deliberate panic");
    })
    .expect("scoped progress callback registration succeeds");
    let (handle, trampoline) = callback.abi_parts();
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let callback_loop = callback_loop(capability.library());

    // SAFETY: The live registry registration supplies the exact trampoline and handle for this synchronous export.
    let status = unsafe { callback_loop.call(handle, trampoline, 1) }
        .expect("callback loop returns after contained callback panic");
    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Panic));

    let raw = Err::<(), u8>(status).into_lean(runtime);
    let err = callback
        .decode_result::<()>(raw)
        .expect_err("panic status decodes to stored callback error");

    assert_eq!(err.code(), LeanDiagnosticCode::Internal);
    let LeanError::Host(host) = err else {
        panic!("expected progress callback panic to decode as a host failure");
    };
    assert_eq!(host.stage(), HostStage::CallbackPanic);
    assert!(
        host.message()
            .contains("lean-rs scoped progress callback deliberate panic")
    );
}

#[test]
fn scoped_progress_callback_rejects_stop_status_for_progress_shims() {
    let runtime = LeanRuntime::init().expect("Lean runtime initialisation must succeed");
    let callback = LeanProgressCallback::register(|_| LeanCallbackFlow::Stop)
        .expect("scoped progress callback registration succeeds");
    let raw = Err::<(), u8>(LeanCallbackStatus::Stopped.as_abi()).into_lean(runtime);

    let err = callback
        .decode_result::<()>(raw)
        .expect_err("progress shims do not define stop semantics");

    assert_eq!(err.code(), LeanDiagnosticCode::Internal);
    let LeanError::Host(host) = err else {
        panic!("expected stop status to decode as a host failure");
    };
    assert!(host.message().contains("do not define stop semantics"));
}

#[test]
fn registered_string_callback_decodes_owned_events() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let callback_loop = string_callback_loop(capability.library());
    let events = Arc::new(Mutex::new(Vec::new()));
    let callback_events = Arc::clone(&events);
    let callback = LeanCallbackHandle::<LeanStringEvent>::register(move |event| {
        callback_events
            .lock()
            .expect("callback events lock is not poisoned")
            .push(event.value);
        LeanCallbackFlow::Continue
    })
    .expect("string callback registration succeeds");

    let (handle, trampoline) = callback.abi_parts();
    // SAFETY: The live registry registration supplies the exact trampoline and handle for this synchronous export.
    let status = unsafe {
        callback_loop.call(
            handle,
            trampoline,
            vec!["alpha".to_owned(), "βeta".to_owned(), "with\0nul".to_owned()],
        )
    }
    .expect("string callback loop returns");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Ok));
    assert!(callback.last_error().is_none());
    assert_eq!(
        events.lock().expect("callback events lock is not poisoned").as_slice(),
        &["alpha".to_owned(), "βeta".to_owned(), "with\0nul".to_owned()],
    );
}

#[test]
fn callback_can_stop_lean_loop_cleanly() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let callback_loop = callback_loop(capability.library());
    let events = Arc::new(Mutex::new(Vec::new()));
    let callback_events = Arc::clone(&events);
    let callback = LeanCallbackHandle::<LeanProgressTick>::register(move |event| {
        callback_events
            .lock()
            .expect("callback events lock is not poisoned")
            .push(SeenEvent::from(event));
        if event.current == 2 {
            LeanCallbackFlow::Stop
        } else {
            LeanCallbackFlow::Continue
        }
    })
    .expect("callback registration succeeds");

    let (handle, trampoline) = callback.abi_parts();
    // SAFETY: The live registry registration supplies the exact trampoline and handle for this synchronous export.
    let status =
        unsafe { callback_loop.call(handle, trampoline, 5) }.expect("callback loop returns after requested stop");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Stopped));
    assert!(callback.last_error().is_none());
    assert_eq!(
        events.lock().expect("callback events lock is not poisoned").as_slice(),
        &[
            SeenEvent { current: 0, total: 5 },
            SeenEvent { current: 1, total: 5 },
            SeenEvent { current: 2, total: 5 },
        ],
    );
}

#[test]
fn callback_panic_is_contained_at_registry_trampoline() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let callback_loop = callback_loop(capability.library());
    let callback = LeanCallbackHandle::<LeanProgressTick>::register(|event| {
        assert_ne!(
            event.current, 2,
            "lean-rs callback registry deliberate panic at {}",
            event.current,
        );
        LeanCallbackFlow::Continue
    })
    .expect("callback registration succeeds");

    let (handle, trampoline) = callback.abi_parts();
    // SAFETY: The live registry registration supplies the exact trampoline and handle for this synchronous export.
    let status = unsafe { callback_loop.call(handle, trampoline, 5) }
        .expect("callback loop returns after contained callback panic");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Panic),);
    let err = callback.last_error().expect("callback panic records a LeanError");
    assert_eq!(err.code(), LeanDiagnosticCode::Internal);
    let LeanError::Host(host) = err else {
        panic!("expected callback panic to record a host failure");
    };
    assert_eq!(host.stage(), HostStage::CallbackPanic);
    assert!(host.message().contains("lean-rs callback registry deliberate panic"));
}

#[test]
fn checked_export_passes_a_tick_handle_to_lean() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let events = Arc::new(Mutex::new(Vec::new()));
    let callback_events = Arc::clone(&events);
    let callback = LeanCallbackHandle::<LeanProgressTick>::register(move |event| {
        callback_events
            .lock()
            .expect("callback events lock is not poisoned")
            .push(SeenEvent::from(event));
        LeanCallbackFlow::Continue
    })
    .expect("callback registration succeeds");
    let tick_loop = capability
        .exported::<(&LeanCallbackHandle<LeanProgressTick>, u64), LeanIo<u8>>(
            "lean_rs_interop_consumer_tick_handle_loop",
        )
        .expect("the recorded Lean type matches the Rust signature");

    let status = tick_loop.call(&callback, 3).expect("tick loop returns");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Ok));
    assert!(callback.last_error().is_none());
    assert_eq!(
        events.lock().expect("callback events lock is not poisoned").as_slice(),
        &[
            SeenEvent { current: 0, total: 3 },
            SeenEvent { current: 1, total: 3 },
            SeenEvent { current: 2, total: 3 },
        ],
    );
}

#[test]
fn checked_export_passes_a_scoped_callback_to_lean() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let events = Mutex::new(Vec::new());

    let status = LeanProgressCallback::scope(
        |event| {
            events
                .lock()
                .expect("callback events lock is not poisoned")
                .push(SeenEvent::from(event));
            LeanCallbackFlow::Continue
        },
        |progress| {
            let tick_loop = capability
                .exported::<(LeanProgressScope<'_>, u64), LeanIo<u8>>("lean_rs_interop_consumer_tick_handle_loop")
                .expect("the recorded Lean type matches the Rust signature");
            tick_loop.call(progress, 3)
        },
    )
    .expect("tick loop returns");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Ok));
    assert_eq!(
        events.lock().expect("callback events lock is not poisoned").as_slice(),
        &[
            SeenEvent { current: 0, total: 3 },
            SeenEvent { current: 1, total: 3 },
            SeenEvent { current: 2, total: 3 },
        ],
    );
}

#[test]
fn checked_export_passes_a_string_handle_to_lean() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let rows = Arc::new(Mutex::new(Vec::new()));
    let callback_rows = Arc::clone(&rows);
    let callback = LeanCallbackHandle::<LeanStringEvent>::register(move |event| {
        callback_rows
            .lock()
            .expect("callback rows lock is not poisoned")
            .push(event.value);
        LeanCallbackFlow::Continue
    })
    .expect("string callback registration succeeds");
    let stream = capability
        .exported::<(&LeanCallbackHandle<LeanStringEvent>,), LeanIo<u8>>("lean_rs_interop_consumer_jsonl_handle_stream")
        .expect("the recorded Lean type matches the Rust signature");

    let status = stream.call(&callback).expect("string stream returns");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Ok));
    assert!(callback.last_error().is_none());
    assert_eq!(
        rows.lock().expect("callback rows lock is not poisoned").len(),
        3,
        "the consumer streams three JSONL rows"
    );
}

#[test]
fn checked_export_refuses_a_handle_for_another_payload() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    let err = capability
        .exported::<(&LeanCallbackHandle<LeanStringEvent>, u64), LeanIo<u8>>(
            "lean_rs_interop_consumer_tick_handle_loop",
        )
        .expect_err("a string callback handle is not a tick callback handle");
    let LeanCheckedExportError::LeanTypeMismatch { expected, recorded, .. } = err else {
        panic!("expected a Lean type mismatch, got {err:?}");
    };
    assert_eq!(expected, "LeanRsInterop.Callback.String.Handle → UInt64 → IO UInt8");
    assert_eq!(recorded, "LeanRsInterop.Callback.Tick.Handle → UInt64 → IO UInt8");
}

#[test]
fn checked_export_refuses_an_unsafe_lean_export() {
    let capability = callback_fixture::capability().expect("admitted callback fixture pair");
    // Rust has types for `unsafeAdd`'s arguments and result, but the type
    // reader records no type for an `unsafe` export, so the checked lookup
    // finds none.
    let err = capability
        .exported::<(u64, u64), u64>("lean_rs_interop_consumer_unsafe_add")
        .expect_err("a checked binding cannot reach an unsafe export");
    assert!(
        matches!(
            &err,
            LeanCheckedExportError::MissingLeanType { symbol } if symbol == "lean_rs_interop_consumer_unsafe_add"
        ),
        "expected a missing Lean type, got {err:?}"
    );
    assert!(
        err.to_string().contains("LeanModule::exported_unchecked"),
        "the error should name the unchecked binding: {err}"
    );
    let module = capability.module().expect("consumer root module initializes");
    // SAFETY: `unsafeAdd` adds two `UInt64` values and has no other rule.
    let add = unsafe { module.exported_unchecked::<(u64, u64), u64>("lean_rs_interop_consumer_unsafe_add") }
        .expect("the unsafe export resolves");
    // SAFETY: as above.
    assert_eq!(unsafe { add.call(2, 3) }.expect("unsafe add returns"), 5);
}
