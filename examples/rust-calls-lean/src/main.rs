#![forbid(unsafe_code)]

use lean_rs::{LeanCapability, LeanCheckedExportError, LeanRuntime, build_manifest};

mod demo {
    include!(concat!(env!("OUT_DIR"), "/demo.rs"));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = LeanRuntime::init()?;
    let capability = LeanCapability::from_build_manifest(runtime, build_manifest!("LEAN_RS_CAPABILITY_DEMO_MANIFEST"))?;
    let demo = demo::Bindings::bind(&capability)?;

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

    // Both results use a pointer at the C boundary. The Lean types still have to match.
    assert!(matches!(
        capability.exported::<(u64, u64), Vec<u8>>("demo_sum_as_string"),
        Err(LeanCheckedExportError::LeanTypeMismatch { .. })
    ));
    Ok(())
}
