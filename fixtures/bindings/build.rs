fn main() -> Result<(), Box<dyn std::error::Error>> {
    let library = lean_toolchain::CargoLeanCapability::new("lean", "Contract")
        .package("contract")
        .interop(false)
        .build()?;
    let exports = [("contract_send", "send"), ("contract_echo", "echo")];
    let path = std::path::PathBuf::from(std::env::var("OUT_DIR")?).join("contract.rs");
    library.generate_bindings("contract", &exports)?;
    let original = std::fs::read(&path)?;
    library.generate_bindings("contract", &exports)?;
    if std::fs::read(path)? != original {
        return Err("repeated export generation changed the adapter source".into());
    }
    Ok(())
}
