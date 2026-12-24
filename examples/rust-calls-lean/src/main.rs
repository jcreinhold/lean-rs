#![forbid(unsafe_code)]

use lean_rs::abi::{ByteArray, Int, Nat};
use lean_rs::{LeanCapability, LeanCheckedExportError, LeanRuntime, build_manifest};

mod demo {
    include!(concat!(env!("OUT_DIR"), "/demo.rs"));
}

fn sample() -> demo::lean_types::Sample {
    use demo::lean_types::{Change, Item, Sample};

    let item = |label: &str, quantity, payload| Item {
        label: label.into(),
        quantity,
        payload,
    };
    let wide = (Nat::from(1_u8) << 200_usize) + 17_u8;
    let signed = Int::from(wide.clone());
    let batch = vec![
        item("empty", Nat::default(), Some(ByteArray::default())),
        item("missing", Nat::from(u64::MAX), None),
        item("next", Nat::from(u64::MAX) + 1_u8, None),
    ];
    Sample {
        lower: Nat::from(u64::MAX >> 1),
        upper: Nat::from(1_u64 << 63),
        offsets: vec![
            Int::from(0),
            Int::from(-1),
            Int::from(i32::MIN) - 1_u8,
            Int::from(i32::MIN),
            Int::from(i32::MAX),
            Int::from(i32::MAX) + 1_u8,
            Int::from(i64::MIN) - 1_u8,
            Int::from(i64::MIN),
            Int::from(i64::MAX),
            Int::from(i64::MAX) + 1_u8,
            -&signed,
            signed,
        ],
        changes: vec![
            None,
            Some(Change::Clear),
            Some(Change::Put(item("λ", wide, Some(ByteArray::from(vec![0, 128, 255]))))),
            Some(Change::Batch(batch, 255)),
        ],
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    use demo::lean_types::{Change, Item};

    let runtime = LeanRuntime::init()?;
    let capability = LeanCapability::from_build_manifest(runtime, build_manifest!("LEAN_RS_CAPABILITY_DEMO_MANIFEST"))?;
    let demo = demo::Bindings::bind(&capability)?;

    let expected = sample();
    let actual = demo
        .check_sample(expected.clone())?
        .ok_or("Lean rejected the Rust sample")?;
    assert_eq!(actual, expected, "wrong sample from Lean");
    let mut swapped = expected;
    std::mem::swap(&mut swapped.lower, &mut swapped.upper);
    assert_eq!(demo.check_sample(swapped)?, None, "Lean accepted swapped bounds");

    let answer = demo.sum_as_string(5, 20)?;
    assert_eq!(answer, "25");
    println!("5 + 20 = {answer}");

    let labels = vec![Some("Lean λ".into()), None, Some("Rust".into())];
    let reversed = demo.reverse_labels(labels.clone())?;
    assert_eq!(reversed, labels.into_iter().rev().collect::<Vec<_>>());
    println!("{reversed:?}");

    // The outer result reports call failures. Lean's Except is an ordinary value.
    assert_eq!(demo.bounds(5, -300)?, Err("reversed bounds".into()));
    assert_eq!(demo.bounds(-128, -7)?, Ok((-128, -7)));

    let bytes = ByteArray::from(vec![0, 128, 255]);
    assert_eq!(demo.append_marker(bytes.clone())?.as_ref(), &[0, 128, 255, 255]);
    assert_eq!(demo.append_marker(ByteArray::default())?.as_ref(), &[255]);
    let wide = (Nat::from(1_u8) << 200_usize) + 17_u8;
    assert_eq!(demo.next_nat(wide.clone())?, &wide + 1_u8);
    let offset = -Int::from(wide);
    assert_eq!(demo.negate(offset.clone())?, -&offset);
    let packet = demo.packet(bytes.clone(), offset.clone())?;
    assert_eq!(packet, (bytes, (Nat::from(3_u8), offset + 3_u8)));

    let item = Item {
        label: "λ".into(),
        quantity: Nat::from(1_u8) << 200_usize,
        payload: Some(ByteArray::from(vec![0, 255])),
    };
    let mut bumped = item.clone();
    bumped.quantity += 5_u8;
    let other = Item {
        label: "last".into(),
        quantity: Nat::from(0_u8),
        payload: None,
    };
    let delta = Nat::from(5_u8);
    assert_eq!(demo.apply_change(Change::Clear, delta.clone())?, Change::Clear);
    assert_eq!(
        demo.apply_change(Change::Put(item.clone()), delta.clone())?,
        Change::Put(bumped.clone())
    );
    let batch = Change::Batch(vec![item.clone(), other.clone()], 255);
    let last = Item {
        quantity: delta.clone(),
        ..other
    };
    assert_eq!(demo.apply_change(batch, delta)?, Change::Batch(vec![last, bumped], 255));
    assert_eq!(demo.first_item(vec![item.clone()])?, Ok(item));
    assert_eq!(demo.first_item(vec![])?, Err("empty".to_owned()));

    // A packed byte buffer and a boxed array use different Lean layouts.
    assert!(matches!(
        capability.exported::<(Vec<u8>,), ByteArray>("demo_bytes"),
        Err(LeanCheckedExportError::LeanTypeMismatch { .. })
    ));
    assert!(matches!(
        capability.exported::<(Int,), Nat>("demo_next_nat"),
        Err(LeanCheckedExportError::LeanTypeMismatch { .. })
    ));
    assert!(matches!(
        capability.exported::<(u64,), Nat>("demo_next_nat"),
        Err(LeanCheckedExportError::LeanTypeMismatch { .. })
    ));

    // Both results use a pointer at the C boundary. The Lean types still have to match.
    assert!(matches!(
        capability.exported::<(u64, u64), Vec<u8>>("demo_sum_as_string"),
        Err(LeanCheckedExportError::LeanTypeMismatch { .. })
    ));
    Ok(())
}
