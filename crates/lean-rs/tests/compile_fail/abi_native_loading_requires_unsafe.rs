use lean_rs::module::{LeanLibrary, LeanLibraryBundle};
use lean_rs::{LeanBuildManifest, LeanBuiltCapability, LeanCapability, LeanRuntime};

fn load(runtime: &LeanRuntime, spec: LeanBuiltCapability) {
    let _ = LeanLibrary::open(runtime, "native.dylib");
    let _ = LeanLibrary::open_globally(runtime, "native.dylib");
    let _ = LeanLibraryBundle::open(runtime, "native.dylib", []);
    let _ = LeanCapability::from_build_env(runtime, spec);
    let _ = LeanCapability::from_manifest_snapshot(runtime, std::path::Path::new("capability.json"), b"{}");
    let _ = LeanBuildManifest::__from_build_script("capability.json", b"{}");
}

fn main() {}
