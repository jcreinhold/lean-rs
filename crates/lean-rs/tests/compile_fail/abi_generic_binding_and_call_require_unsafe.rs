use lean_rs::{LeanModule, LeanUncheckedExport};

fn bind(module: &LeanModule<'_, '_>) {
    let _ = module.exported_unchecked::<(String,), String>("native_string");
}

fn invoke(handle: &LeanUncheckedExport<'_, '_, (String,), String>) {
    let _ = handle.call(String::new());
}

fn main() {}
