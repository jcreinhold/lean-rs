//! Compile-fail tests pinning structural invariants of the curated
//! `lean_rs::*` surface that the type markers alone cannot express:
//!
//! 1. `LeanModule::exported_unchecked` is `unsafe fn`—arbitrary dynamic-export
//!    lookup cannot be validated from a symbol name plus caller-chosen
//!    `Args`/`R`, so calling it requires an `unsafe` block.
//! 2. `LeanIo<T>` is an opaque type-level marker whose single field is private,
//!    so downstream code cannot construct a value.
//! 3. Native loading, raw decoding, unchecked binding and calls, and
//!    artifact/contract trust require unsafe assertions. C representations are
//!    sealed; safe owned-data conversions cannot manufacture semantic handles
//!    or authorize native container elements. Imports require an immutable
//!    attested scope.
//! 4. The typed path (a build-script manifest, `LeanCapability::exported`, and
//!    `LeanExported::call`) compiles under `#![forbid(unsafe_code)]`.
//!
//! Each negative case is a standalone `.rs` file with a matching `.stderr`
//! snapshot. The snapshots capture `rustc` diagnostics, whose exact wording
//! and whitespace drift across platforms and toolchain versions, so the suite
//! runs only when `RUN_TRYBUILD=1` is set—the pinned `compile-fail` CI job
//! sets it on a single OS + the repo's pinned stable toolchain. Locally,
//! regenerate after a refactor or toolchain bump with:
//!
//! ```sh
//! TRYBUILD=overwrite RUN_TRYBUILD=1 \
//!   cargo test -p lean-rs --test compile_fail_surface
//! ```

#[test]
fn surface_invariants_are_enforced_by_the_type_system() {
    if std::env::var_os("RUN_TRYBUILD").is_none() {
        eprintln!(
            "skipping trybuild snapshot test; set RUN_TRYBUILD=1 to run (the pinned \
             compile-fail CI job does). Regenerate with `TRYBUILD=overwrite RUN_TRYBUILD=1 \
             cargo test -p lean-rs --test compile_fail_surface`"
        );
        return;
    }
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/compile_fail/exported_unchecked_requires_unsafe.rs");
    t.compile_fail("tests/compile_fail/lean_io_not_constructible.rs");
    t.compile_fail("tests/compile_fail/progress_registration_is_not_a_lean_type.rs");
    t.compile_fail("tests/compile_fail/progress_scope_cannot_leave_its_body.rs");
    t.compile_fail("tests/compile_fail/abi_*.rs");
    t.pass("tests/compile_pass/abi_native_container_contracts.rs");
    t.pass("tests/compile_pass/typed_export_path.rs");
}
