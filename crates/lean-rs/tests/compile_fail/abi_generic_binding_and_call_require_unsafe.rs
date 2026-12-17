use lean_rs::{LeanModule, LeanUncheckedExport};

fn bind(module: &LeanModule<'_, '_>) {
    let _ = module.exported_unchecked::<(String,), String>("native_string");
}

fn invoke(handle: &LeanUncheckedExport<'_, '_, (String,), String>) {
    let _ = handle.call(String::new());
}

fn checked_slots(capability: &lean_rs::LeanCapability<'_>) {
    let _ = capability.exported_by_abi::<(String,), String>("native_string");
}

fn retain(runtime: &lean_rs::LeanRuntime, path: &std::path::Path, bytes: &[u8]) {
    let _ = lean_rs::LeanCapability::from_retained_manifest_snapshot(runtime, path, bytes);
}

fn main() {}
