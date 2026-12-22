//! Valid owned-object laws. These tests require the linked Lean runtime.

#![allow(
    unsafe_code,
    clippy::expect_used,
    reason = "valid native roundtrips establish the exact decoder input"
)]

use lean_rs::abi::structure::alloc_ctor_with_objects;
use lean_rs::abi::traits::{IntoLean, LeanBoxedAbi, TryFromLean};
use lean_rs::{LeanDiagnosticCode, LeanRuntime};

#[test]
fn nested_native_containers_preserve_values_and_owned_references() {
    type Nested = Vec<Option<Result<(String, u64), bool>>>;
    let runtime = LeanRuntime::init().expect("runtime initialization");
    let expected: Nested = vec![None, Some(Ok(("native".to_owned(), u64::MAX))), Some(Err(true))];
    let boxed = expected.clone().into_boxed(runtime);
    let retained = boxed.clone();
    // SAFETY: both owned objects were encoded as this exact nested native
    // type above; cloning acquired an independent reference for each decoder.
    let first = unsafe { Nested::from_boxed(boxed) }.expect("first native decode");
    // SAFETY: retained is the independent reference to the same initialized
    // native value. Decoding first released only its own reference.
    let second = unsafe { Nested::from_boxed(retained) }.expect("retained native decode");
    assert_eq!(first, expected);
    assert_eq!(second, expected);
}

#[test]
fn scalar_decoders_reject_a_valid_constructor_without_scalar_storage() {
    let runtime = LeanRuntime::init().expect("runtime initialization");
    let empty = alloc_ctor_with_objects(runtime, 0, []);
    for error in [
        u64::try_from_lean(empty.clone()).expect_err("empty ctor has no UInt64 storage"),
        usize::try_from_lean(empty.clone()).expect_err("empty ctor has no USize storage"),
        i64::try_from_lean(empty.clone()).expect_err("empty ctor has no Int64 storage"),
        isize::try_from_lean(empty.clone()).expect_err("empty ctor has no ISize storage"),
        f64::try_from_lean(empty).expect_err("empty ctor has no Float storage"),
    ] {
        assert_eq!(error.code(), LeanDiagnosticCode::AbiConversion);
    }
}

#[test]
fn boxed_float_decoding_preserves_initialized_bit_patterns() {
    let runtime = LeanRuntime::init().expect("runtime initialization");
    for bits in [
        0,
        1 << 63,
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
        0x7ff8_0000_0000_0042,
    ] {
        let value = f64::from_bits(bits);
        let decoded = f64::try_from_lean(value.into_lean(runtime)).expect("boxed Float");
        assert_eq!(decoded.to_bits(), bits);
    }
}

#[test]
fn machine_bounds_and_heap_integers_preserve_every_bit() {
    use lean_rs::abi::{Int, Nat, nat};

    let runtime = LeanRuntime::init().expect("runtime initialization");
    for n in [0_u64, (1 << 63) - 1, 1 << 63, u64::MAX] {
        let obj = Nat::from(n).into_lean(runtime);
        assert_eq!(nat::try_to_u64(obj.clone()).expect("fits u64"), n);
        assert_eq!(nat::try_to_usize(obj.clone()).expect("fits usize"), n as usize);
        assert_eq!(Nat::try_from_lean(obj).expect("Nat"), Nat::from(n));
    }
    for n in [
        i64::MIN,
        i64::from(i32::MIN) - 1,
        i64::from(i32::MIN),
        -1,
        0,
        i64::from(i32::MAX),
        i64::from(i32::MAX) + 1,
        i64::MAX,
    ] {
        let obj = Int::from(n).into_lean(runtime);
        assert_eq!(Int::try_from_lean(obj).expect("Int"), Int::from(n));
    }
    for bits in [64_usize, 128, 257, 4096] {
        let value = (Nat::from(1_u8) << bits) + 0xaabb_ccdd_u32;
        let obj = value.clone().into_lean(runtime);
        assert!(nat::try_to_u64(obj.clone()).is_err());
        assert!(nat::try_to_usize(obj.clone()).is_err());
        assert_eq!(Nat::try_from_lean(obj).expect("large Nat"), value);
        let positive = Int::from(value);
        for n in [-&positive, positive] {
            let obj = n.clone().into_lean(runtime);
            assert_eq!(Int::try_from_lean(obj.clone()).expect("large Int"), n);
            assert_eq!(Int::try_from_lean(obj).expect("retained Int"), n);
            assert!(i64::try_from(n).is_err());
        }
    }
}

#[test]
fn byte_arrays_and_integers_reject_incompatible_payloads() {
    use lean_rs::abi::{ByteArray, Int, Nat, nat};

    let runtime = LeanRuntime::init().expect("runtime initialization");
    let bytes = vec![0_u8, 255, 128, 0];
    let packed = ByteArray::from(bytes.clone()).into_lean(runtime);
    let boxed = bytes.clone().into_lean(runtime);
    assert!(Vec::<u8>::try_from_lean(packed.clone()).is_err());
    assert!(ByteArray::try_from_lean(boxed.clone()).is_err());
    assert!(Int::try_from_lean(packed.clone()).is_err());
    assert!(nat::try_to_u64(packed.clone()).is_err());
    assert!(Nat::try_from_lean(boxed).is_err());
    assert_eq!(ByteArray::try_from_lean(packed).expect("packed bytes").as_ref(), bytes);
    let negative = Int::from(i64::MIN).into_lean(runtime);
    assert!(Nat::try_from_lean(negative.clone()).is_err());
    assert!(nat::try_to_u64(negative).is_err());
    assert!(Int::try_from_lean(Nat::from(1_u64 << 32).into_lean(runtime)).is_err());
}
