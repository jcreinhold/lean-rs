fn main() -> Result<(), Box<dyn std::error::Error>> {
    lean_toolchain::CargoLeanCapability::new("lean", "Demo")
        .package("demo")
        .interop(false)
        .build()?
        .generate_bindings(
            "demo",
            &[
                ("demo_sum_as_string", "sum_as_string"),
                ("demo_reverse", "reverse_labels"),
                ("demo_bounds", "bounds"),
                ("demo_bytes", "append_marker"),
                ("demo_next_nat", "next_nat"),
                ("demo_negate", "negate"),
                ("demo_packet", "packet"),
                ("demo_update", "apply_change"),
                ("demo_first", "first_item"),
                ("demo_sample", "check_sample"),
            ],
        )?;
    Ok(())
}
