#![allow(unsafe_code, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lean_rs::module::LeanIo;
use lean_rs::{
    LeanCallbackFlow, LeanCallbackHandle, LeanCallbackStatus, LeanCapability, LeanLibraryDependency, LeanProgressTick,
    LeanRuntime,
};

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("crates/<name> lives two directories below the workspace root")
        .to_path_buf()
}

/// Ask Lake for a library the workspace already built; the test builds nothing.
fn built_library(package_dir: &[&str], target: &str) -> PathBuf {
    let root = package_dir.iter().fold(workspace_root(), |path, part| path.join(part));
    lean_toolchain::LakeWorkspace::new(&root)
        .built_shared_library(target)
        .expect("Lake answers for the fixture library")
        .unwrap_or_else(|| panic!("build `{target}` in {} first", root.display()))
}

fn interop_dylib_path() -> PathBuf {
    built_library(
        &["crates", "lean-rs", "shims", "lean-rs-interop-shims"],
        "LeanRsInterop",
    )
}

fn consumer_dylib_path() -> PathBuf {
    built_library(&["fixtures", "interop-shims"], "LeanRsInteropConsumer")
}

fn open_consumer_capability() -> LeanCapability<'static> {
    let runtime = LeanRuntime::init().expect("Lean runtime initialisation succeeds");
    // SAFETY: this test owns the Lake-built consumer and interop images from the selected
    // toolchain. Their named initializers and dependency order match the fixture sources.
    unsafe {
        LeanCapability::open_with_dependencies(
            runtime,
            consumer_dylib_path(),
            "lean_rs_interop_consumer",
            "LeanRsInteropConsumer",
            [LeanLibraryDependency::path(interop_dylib_path())
                .export_symbols_for_dependents()
                .initializer("lean_rs_interop_shims", "LeanRsInterop")],
        )
    }
    .expect("consumer capability opens through public bundle loader")
}

#[test]
fn public_capability_bundle_keeps_transitive_dependency_after_opener_returns() {
    let capability = open_consumer_capability();
    let module = capability.module().expect("consumer module initializes");
    // SAFETY: the fixture/export signature is pinned by the Lean source for this call.
    let callback_loop = unsafe {
        module.exported_unchecked::<(usize, usize, u64), LeanIo<u8>>("lean_rs_interop_consumer_callback_loop")
    }
    .expect("callback loop export resolves");

    let seen = Arc::new(Mutex::new(Vec::new()));
    let callback_seen = Arc::clone(&seen);
    let callback = LeanCallbackHandle::<LeanProgressTick>::register(move |tick| {
        callback_seen
            .lock()
            .expect("callback vector lock is not poisoned")
            .push((tick.current, tick.total));
        LeanCallbackFlow::Continue
    })
    .expect("callback registration succeeds");

    let (handle, trampoline) = callback.abi_parts();
    // SAFETY: the fixture accepts the live registered callback and its matching trampoline;
    // both remain valid for the synchronous call and the fixture returns IO UInt8.
    let status =
        unsafe { callback_loop.call(handle, trampoline, 2) }.expect("callback loop runs after opener returned");

    assert_eq!(LeanCallbackStatus::from_abi(status), Some(LeanCallbackStatus::Ok));
    assert_eq!(
        seen.lock().expect("callback vector lock is not poisoned").as_slice(),
        &[(0, 2), (1, 2)],
    );
    assert_eq!(capability.bundle().dependency_count(), 1);
}
