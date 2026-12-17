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
            ],
        )?;
    Ok(())
}
