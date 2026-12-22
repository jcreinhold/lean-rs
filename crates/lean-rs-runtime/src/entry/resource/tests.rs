#![allow(clippy::expect_used)]

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lean_rs_sys::closure::lean_alloc_closure;
use lean_rs_sys::external::{lean_alloc_external, lean_register_external_class};
use lean_rs_sys::lean_object;
use lean_rs_sys::object::{lean_is_exclusive, lean_object_byte_size, lean_object_data_byte_size};

use super::{borrow, visit, wrap};
use crate::abi::traits::IntoLean;
use crate::{DecodeCallResult, LeanIo, LeanRuntime, Obj};

#[test]
#[allow(unsafe_code, reason = "check Lean's size queries on an owned external object")]
fn resource_reports_its_native_allocation_size() {
    let rt = LeanRuntime::init().expect("init");
    let owner = wrap(rt, 42_u32);
    // lean_external_object has an eight-byte header and two pointers.
    let expected = size_of::<u64>() + 2 * size_of::<*mut c_void>();
    let ptr = owner.as_raw_borrowed();
    // SAFETY: owner keeps the fully initialized heap object live for both reads.
    let sizes = unsafe { (lean_object_byte_size(ptr), lean_object_data_byte_size(ptr)) };
    assert_eq!(sizes, (expected, expected));
}

#[test]
#[allow(unsafe_code, reason = "construct an unrelated external class with inert callbacks")]
fn resource_checks_class_before_payload_and_checks_rust_type() {
    extern "C" fn finalize(_: *mut c_void) {}
    extern "C" fn foreach(_: *mut c_void, _: *mut lean_object) {}

    let rt = LeanRuntime::init().expect("init");
    // SAFETY: the callbacks ignore the null data pointer and outlive this object.
    let foreign = unsafe {
        let class = lean_register_external_class(finalize, foreach);
        Obj::from_owned_raw(rt, lean_alloc_external(class, std::ptr::null_mut()))
    };
    for obj in [foreign, ().into_lean(rt), "text".to_owned().into_lean(rt)] {
        assert!(borrow::<String>(&obj).is_err());
    }
    let obj = wrap(rt, "text".to_owned());
    assert!(borrow::<Vec<u8>>(&obj).is_err());
    assert_eq!(borrow::<String>(&obj).expect("valid resource"), "text");
}

#[test]
fn final_reference_contains_a_panicking_destructor_once() {
    struct State(Arc<AtomicUsize>);
    impl Drop for State {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
            std::panic::resume_unwind(Box::new("drop failure"));
        }
    }
    let rt = LeanRuntime::init().expect("init");
    let calls = Arc::new(AtomicUsize::new(0));
    let owner = wrap(rt, State(Arc::clone(&calls)));
    let alias = owner.clone();
    drop(owner);
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    drop(alias);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[test]
#[allow(
    unsafe_code,
    reason = "call an owned resource entry with a boxed String → IO String visitor"
)]
fn unwind_after_visitor_releases_inputs_and_returns_an_io_error() {
    unsafe extern "C" fn echo(input: *mut lean_object, _: *mut lean_object) -> *mut lean_object {
        // SAFETY: the visitor receives one owned string and a scalar world
        // token. String has the same boxed and native representation.
        unsafe { crate::entry::io::<String, String, _>(input, Ok) }
    }

    let rt = LeanRuntime::init().expect("init");
    let owner = wrap(rt, 17_u32);
    let input = String::from("echo").into_lean(rt);
    // SAFETY: echo is a boxed binary closure with no captured arguments.
    // The entry receives one fresh reference per input from this runtime.
    let (visitor, result) = unsafe {
        let closure = lean_alloc_closure(echo as *const () as *mut c_void, 2, 0);
        let visitor = Obj::from_owned_raw(rt, closure);
        let raw = visit::<u32, String, String, String, (), _>(
            owner.clone().into_raw(),
            input.clone().into_raw(),
            visitor.clone().into_raw(),
            |_, text, call| {
                let reply = call(text)?;
                std::panic::resume_unwind(Box::new(format!("after {reply}")))
            },
        );
        (visitor, LeanIo::<()>::decode_c(raw, rt))
    };
    let error = result.expect_err("handler unwound");
    assert!(error.to_string().contains("after echo"), "{error}");
    for obj in [owner, input, visitor] {
        // SAFETY: all three retained aliases are live heap allocations.
        assert!(unsafe { lean_is_exclusive(obj.as_raw_borrowed()) });
    }
}
