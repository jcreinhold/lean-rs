use std::{error::Error, fs, path::PathBuf};

use lean_toolchain::{BuiltLeanCapability, CargoLeanCapability};
use serde_json::{Value, json};

const EXPORTS: &[(&str, &str)] = &[
    ("contract_send", "send"),
    ("contract_echo", "echo"),
    ("contract_split", "split"),
];

fn main() -> Result<(), Box<dyn Error>> {
    let project = CargoLeanCapability::new("lean", "Contract")
        .lean_sysroot(lean_toolchain::discover_toolchain(&Default::default())?.prefix)
        .package("contract")
        .interop(false);
    let library = project.clone().build()?;
    let path = PathBuf::from(std::env::var("OUT_DIR")?).join("contract.rs");
    library.generate_bindings("contract", EXPORTS)?;
    let original = fs::read(&path)?;
    library.generate_bindings("contract", EXPORTS)?;
    if fs::read(&path)? != original {
        return Err("repeated export generation changed the adapter source".into());
    }

    // Exercise the real manifest once, before the negative compiler cases.
    println!("cargo:rerun-if-env-changed=CHECK_BINDING_METADATA");
    if std::env::var_os("CHECK_BINDING_METADATA").is_some() {
        check_metadata(&project, &library)?;
        if fs::read(path)? != original {
            return Err("legacy and structured generation disagree".into());
        }
    }
    Ok(())
}

fn check_metadata(project: &CargoLeanCapability, library: &BuiltLeanCapability) -> Result<(), Box<dyn Error>> {
    let path = library.manifest_path();
    let original = fs::read(path)?;
    let mut manifest: Value = serde_json::from_slice(&original)?;
    let rows = manifest["export_types"].as_array_mut().ok_or("missing exports")?;
    let row = rows
        .iter()
        .find(|r| r["symbol"] == "contract_split")
        .ok_or("missing split")?;
    assert_eq!(row["declaration"], "split");
    assert_eq!(row["lean_type"], "Int8 → ByteArray → IO (Except Int8 (Array UInt8))");
    let int = json!({"name":"Int8", "args":[]});
    assert_eq!(
        row["binding"],
        json!({
            "version":1, "direction":"rust_to_lean", "module":"Contract",
            "signature":{"kind":"call", "effect":"io", "args":[
                {"ownership":"owned", "type":int},
                {"ownership":"owned", "type":{"name":"ByteArray", "args":[]}}
            ], "result":{"name":"Except", "args":[int, {"name":"Array", "args":[{"name":"UInt8","args":[]}]}]}}
        })
    );
    let err = library
        .generate_bindings("other", &[("contract_other", "other")])
        .unwrap_err();
    assert!(err.to_string().contains("unsupported type"), "{err}");

    // The old rows describe the very same dylib. A fresh probe may use them,
    // but a handle returned before the replacement must refuse them.
    for row in rows {
        row.as_object_mut()
            .ok_or("invalid row")?
            .remove("binding")
            .ok_or("missing binding")?;
    }
    fs::write(path, serde_json::to_vec_pretty(&manifest)?)?;
    let err = library.generate_bindings("contract", EXPORTS).unwrap_err();
    assert!(err.to_string().contains("changed since this build"), "{err}");
    let previous = project.probe_ready()?.ok_or("previous format did not probe ready")?;
    previous.generate_bindings("contract", EXPORTS)?;
    fs::write(path, original)?;
    Ok(())
}
