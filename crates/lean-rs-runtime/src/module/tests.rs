//! `cargo test -p lean-rs --lib module::tests`
//!
//! Tests run in the same process as `runtime::tests` / `abi::tests` /
//! `error::tests`, sharing the [`LeanRuntime::init`] cell. The fixture
//! dylib is located statically via `CARGO_MANIFEST_DIR`; on a fresh
//! clone where the fixture has never been built, the path-not-found
//! diagnostic from [`HostStage::Load`] names the file and the recovery
//! command (`cd fixtures/lean && lake build`).

#![allow(clippy::expect_used, clippy::panic)]

use super::capability::check_build_manifest;
use super::initializer::InitializerName;
use super::{
    LeanCapability, LeanCheckedExportError, LeanExportAbiRepr, LeanExportArgAbi, LeanExportOwnership,
    LeanExportResultConvention, LeanExportReturnAbi, LeanExportSignature, LeanExportSymbolKind, LeanLibrary,
    LeanModule,
};
use crate::error::{HostStage, LeanError};
use crate::runtime::LeanRuntime;

fn runtime() -> &'static LeanRuntime {
    LeanRuntime::init().expect("Lean runtime initialisation must succeed")
}

/// The fixture capability with the given C-slot signatures and `(symbol, Lean type)` records.
fn checked_fixture(exports: &[LeanExportSignature], types: &[(&str, &str)]) -> LeanCapability<'static> {
    let image = crate::fixed_test_library();
    let path = image.path().with_extension("test-manifest.json");
    let mut manifest: serde_json::Value = serde_json::from_slice(&fixture_manifest(
        image.path(),
        "lean_rs_fixture",
        "LeanRsFixture",
        exports,
    ))
    .expect("decode test manifest");
    let rows = types
        .iter()
        .map(|(symbol, lean_type)| serde_json::json!({"symbol": symbol, "declaration": symbol, "lean_type": lean_type}))
        .collect();
    manifest
        .as_object_mut()
        .expect("test manifest is an object")
        .insert("export_types".to_owned(), rows);
    let bytes = serde_json::to_vec(&manifest).expect("encode test manifest");
    #[allow(
        unsafe_code,
        reason = "only the retained fixture is named and the dependency array is empty"
    )]
    // SAFETY: the snapshot is built in memory from the actual admitted fixture path,
    // its fixed initializer and no dependencies. The image remains live through exit.
    // Each test records the C slots and Lean types the fixture source declares, except
    // where it records a wrong one to see the lookup refuse it.
    unsafe { LeanCapability::from_manifest_snapshot(runtime(), &path, &bytes) }.expect("fixture capability opens")
}

fn fixture_manifest(image: &std::path::Path, package: &str, module: &str, exports: &[LeanExportSignature]) -> Vec<u8> {
    let manifest = serde_json::json!({
        "schema_version": lean_toolchain::CAPABILITY_MANIFEST_SCHEMA_VERSION,
        "target_name": module,
        "package": package,
        "module": module,
        "primary_dylib": image,
        "exports": exports.iter().map(LeanExportSignature::to_json).collect::<Vec<_>>(),
        "dependencies": [],
        "toolchain_fingerprint": {
            "lean_version": lean_rs_sys::LEAN_VERSION,
            "resolved_version": lean_rs_sys::LEAN_RESOLVED_VERSION,
            "header_sha256": lean_rs_sys::LEAN_HEADER_DIGEST,
        },
    });
    serde_json::to_vec(&manifest).expect("encode test manifest")
}

#[cfg(unix)]
mod initializer_failure;
#[cfg(unix)]
pub(super) mod native_image;
#[cfg(unix)]
mod partial_bundle;

fn arg(repr: LeanExportAbiRepr) -> LeanExportArgAbi {
    LeanExportArgAbi::new(repr, ownership(repr))
}

fn ret(repr: LeanExportAbiRepr) -> LeanExportReturnAbi {
    LeanExportReturnAbi::new(repr, ownership(repr), LeanExportResultConvention::Pure)
}

fn ownership(repr: LeanExportAbiRepr) -> LeanExportOwnership {
    if repr == LeanExportAbiRepr::LeanObject {
        LeanExportOwnership::Owned
    } else {
        LeanExportOwnership::None
    }
}

#[test]
fn open_and_initialize_root_module_succeeds() {
    let library = crate::fixed_test_library();
    let module = library
        .initialize_module("lean_rs_fixture", "LeanRsFixture")
        .expect("root module initializer succeeds");
    assert_eq!(module.module_name(), "lean_rs_fixture::LeanRsFixture");
}

#[test]
fn initialize_module_is_idempotent() {
    let library = crate::fixed_test_library();
    let first = library
        .initialize_module("lean_rs_fixture", "LeanRsFixture.Scalars")
        .expect("first initializer call succeeds");
    let second = library
        .initialize_module("lean_rs_fixture", "LeanRsFixture.Scalars")
        .expect("second initializer call succeeds (Lean _G_initialized short-circuit)");
    assert_eq!(first.module_name(), second.module_name());
}

#[test]
fn missing_symbol_is_link_error() {
    let library = crate::fixed_test_library();
    let err = library
        .initialize_module("lean_rs_fixture", "NoSuchModule")
        .expect_err("missing initializer must surface a link error");
    match err {
        LeanError::Host(failure) => {
            assert_eq!(failure.stage(), HostStage::Link);
            let message = failure.message();
            // The diagnostic enumerates both candidates (modern + legacy)
            // so the operator can see which symbol shapes the loader
            // looked for. Pin only the modern form to avoid coupling
            // tests to the exact phrasing of the error.
            assert!(
                message.contains("initialize_lean__rs__fixture_NoSuchModule"),
                "diagnostic must name the modern initializer symbol, got: {message:?}",
            );
        }
        LeanError::LeanException(exc) => panic!("expected Host(Link) failure, got LeanException {exc:?}"),
        LeanError::Cancelled(cancelled) => panic!("unexpected cancellation: {cancelled:?}"),
    }
}

#[test]
fn missing_library_is_load_error() {
    let runtime = runtime();
    let library = crate::fixed_test_library();
    let missing = library.path().with_file_name("liblean__rs__fixture_missing.dylib");
    assert!(!missing.exists());
    #[allow(unsafe_code, reason = "absent pathname in the fixture directory this test job owns")]
    // SAFETY: the test job owns the fixture directory and creates no image at this path.
    let err = unsafe { LeanLibrary::open(runtime, missing) }.expect_err("opening a nonexistent path must fail");
    match err {
        LeanError::Host(failure) => {
            assert_eq!(failure.stage(), HostStage::Load);
            assert!(
                failure.message().contains("liblean__rs__fixture_missing"),
                "diagnostic must name the requested path, got: {:?}",
                failure.message(),
            );
        }
        LeanError::LeanException(exc) => panic!("expected Host(Load) failure, got LeanException {exc:?}"),
        LeanError::Cancelled(cancelled) => panic!("unexpected cancellation: {cancelled:?}"),
    }
}

#[test]
fn invalid_module_name_is_link_error() {
    let library = crate::fixed_test_library();
    let err = library
        .initialize_module("lean_rs_fixture", "Has..Empty.Component")
        .expect_err("empty module component must fail validation");
    match err {
        LeanError::Host(failure) => {
            assert_eq!(failure.stage(), HostStage::Link);
            assert!(
                failure.message().contains("empty component"),
                "diagnostic must mention the empty component, got: {:?}",
                failure.message(),
            );
        }
        LeanError::LeanException(exc) => panic!("expected Host(Link) failure, got LeanException {exc:?}"),
        LeanError::Cancelled(cancelled) => panic!("unexpected cancellation: {cancelled:?}"),
    }
}

#[test]
fn invalid_package_name_is_link_error() {
    let library = crate::fixed_test_library();
    let err = library
        .initialize_module("9bad-package", "LeanRsFixture")
        .expect_err("non-identifier package must fail validation");
    match err {
        LeanError::Host(failure) => assert_eq!(failure.stage(), HostStage::Link),
        LeanError::LeanException(exc) => panic!("expected Host(Link) failure, got LeanException {exc:?}"),
        LeanError::Cancelled(cancelled) => panic!("unexpected cancellation: {cancelled:?}"),
    }
}

#[test]
fn symbol_table_walk_classifies_functions_and_globals() {
    let library = crate::fixed_test_library();
    assert!(library.has_symbol("lean_rs_fixture_option_nat_none"));
    assert!(library.has_symbol("lean_rs_fixture_string_identity"));
    assert!(!library.has_symbol("lean_rs_fixture_no_such_export"));
    let globals = library.globals();
    assert!(
        globals.contains("lean_rs_fixture_option_nat_none"),
        "Lean nullary-constant `optionNatNone` must be classified as a data-section global; \
         globals contained: {globals:?}",
    );
    assert!(
        !globals.contains("lean_rs_fixture_string_identity"),
        "the function export `lean_rs_fixture_string_identity` must NOT be in the globals set; \
         globals contained: {globals:?}",
    );
    assert!(
        !globals.contains("lean_rs_fixture_u8_identity"),
        "scalar identity exports are functions, not globals; globals contained: {globals:?}",
    );
}

#[test]
fn mangling_matches_fixture_symbols() {
    let root =
        InitializerName::from_lake_names("lean_rs_fixture", "LeanRsFixture").expect("root module name validates");
    assert_eq!(root.symbol_bytes(), b"initialize_lean__rs__fixture_LeanRsFixture\0",);

    let scalars = InitializerName::from_lake_names("lean_rs_fixture", "LeanRsFixture.Scalars")
        .expect("Scalars module name validates");
    assert_eq!(
        scalars.symbol_bytes(),
        b"initialize_lean__rs__fixture_LeanRsFixture_Scalars\0",
    );
    assert_eq!(scalars.display(), "lean_rs_fixture::LeanRsFixture.Scalars");
}

#[test]
fn checked_export_lookup_succeeds_with_matching_manifest_signature() {
    let capability = checked_fixture(
        &[LeanExportSignature::function(
            "lean_rs_fixture_u8_identity",
            vec![arg(LeanExportAbiRepr::U8)],
            ret(LeanExportAbiRepr::U8),
        )],
        &[],
    );

    #[allow(unsafe_code, reason = "fixed UInt8 identity from the retained fixture")]
    // SAFETY: the fixture exports owned scalar UInt8 -> UInt8, and 17 fits that representation.
    let result = unsafe {
        capability
            .exported_by_abi::<(u8,), u8>("lean_rs_fixture_u8_identity")
            .expect("checked lookup succeeds")
            .call(17)
    };
    assert_eq!(result.expect("checked call succeeds"), 17);
}

#[test]
fn typed_export_lookup_calls_a_matching_export_without_unsafe() {
    let capability = checked_fixture(&[], &[("lean_rs_fixture_u8_identity", "UInt8 → UInt8")]);
    let identity = capability
        .exported::<(u8,), u8>("lean_rs_fixture_u8_identity")
        .expect("recorded type matches");
    assert_eq!(identity.call(17).expect("checked call succeeds"), 17);
}

#[test]
fn typed_export_lookup_passes_signed_scalars_through_the_unsigned_slot() {
    let capability = checked_fixture(
        &[],
        &[
            ("lean_rs_fixture_i8_bits", "Int8 → UInt32"),
            ("lean_rs_fixture_i16_neg", "Int16 → Int16"),
        ],
    );
    let i8_bits = capability
        .exported::<(i8,), u32>("lean_rs_fixture_i8_bits")
        .expect("recorded type matches");
    assert_eq!(i8_bits.call(-1).expect("checked call succeeds"), 0xFF);
    let i16_neg = capability
        .exported::<(i16,), i16>("lean_rs_fixture_i16_neg")
        .expect("recorded type matches");
    assert_eq!(i16_neg.call(i16::MIN).expect("checked call succeeds"), i16::MIN);
    assert_eq!(i16_neg.call(-300).expect("checked call succeeds"), 300);
}

/// In an `Array`, `Option` or `Prod`, Lean boxes `Int8` and `Int16` with
/// `lean_box` of the unsigned bits. Each export negates, so Lean must read the
/// negative values Rust boxes, and Rust must read the ones Lean boxes.
#[test]
fn typed_export_lookup_boxes_negative_int8_and_int16() {
    let capability = checked_fixture(
        &[],
        &[
            ("lean_rs_fixture_i8_array_neg", "Array Int8 → Array Int8"),
            ("lean_rs_fixture_i16_option_neg", "Option Int16 → Option Int16"),
            ("lean_rs_fixture_i8_i16_pair_neg", "Prod Int8 Int16 → Prod Int8 Int16"),
        ],
    );
    let array_neg = capability
        .exported::<(Vec<i8>,), Vec<i8>>("lean_rs_fixture_i8_array_neg")
        .expect("recorded type matches");
    assert_eq!(
        array_neg
            .call(vec![-1, 1, i8::MIN, i8::MAX, 0])
            .expect("checked call succeeds"),
        [1, -1, i8::MIN, -i8::MAX, 0]
    );
    let option_neg = capability
        .exported::<(Option<i16>,), Option<i16>>("lean_rs_fixture_i16_option_neg")
        .expect("recorded type matches");
    for (value, negated) in [
        (Some(-300), Some(300)),
        (Some(300), Some(-300)),
        (Some(i16::MIN), Some(i16::MIN)),
        (None, None),
    ] {
        assert_eq!(
            option_neg.call(value).expect("checked call succeeds"),
            negated,
            "{value:?}"
        );
    }
    let pair_neg = capability
        .exported::<((i8, i16),), (i8, i16)>("lean_rs_fixture_i8_i16_pair_neg")
        .expect("recorded type matches");
    assert_eq!(pair_neg.call((-1, 1)).expect("checked call succeeds"), (1, -1));
    assert_eq!(pair_neg.call((5, -300)).expect("checked call succeeds"), (-5, 300));
}

#[test]
fn typed_export_lookup_refuses_a_mismatched_lean_type() {
    let capability = checked_fixture(&[], &[("lean_rs_fixture_u8_identity", "UInt8 → UInt8")]);
    let err = capability
        .exported::<(u16,), u8>("lean_rs_fixture_u8_identity")
        .expect_err("UInt16 → UInt8 is not the recorded type");
    let LeanCheckedExportError::LeanTypeMismatch {
        symbol,
        expected,
        recorded,
    } = &err
    else {
        panic!("expected a Lean type mismatch, got {err:?}");
    };
    assert_eq!(symbol, "lean_rs_fixture_u8_identity");
    assert_eq!(expected, "UInt16 → UInt8");
    assert_eq!(recorded, "UInt8 → UInt8");
    let message = err.to_string();
    assert!(message.contains("`UInt8 → UInt8`") && message.contains("`UInt16 → UInt8`"));
}

#[test]
fn typed_export_lookup_requires_a_recorded_lean_type() {
    let capability = checked_fixture(&[], &[]);
    let err = capability
        .exported::<(u8,), u8>("lean_rs_fixture_u8_identity")
        .expect_err("no recorded type");
    assert!(matches!(
        err,
        LeanCheckedExportError::MissingLeanType { symbol } if symbol == "lean_rs_fixture_u8_identity"
    ));
}

#[test]
fn typed_export_lookup_refuses_a_kind_the_type_does_not_imply() {
    // A wrong record cannot turn a global into a function or the reverse.
    let capability = checked_fixture(
        &[],
        &[
            ("lean_rs_fixture_u8_identity", "UInt8"),
            ("lean_rs_fixture_evidence_carrier", "UInt8 → UInt8"),
        ],
    );
    assert!(matches!(
        capability.exported::<(), u8>("lean_rs_fixture_u8_identity"),
        Err(LeanCheckedExportError::SymbolKindMismatch {
            manifest: LeanExportSymbolKind::Global,
            actual: LeanExportSymbolKind::Function,
            ..
        })
    ));
    assert!(matches!(
        capability.exported::<(u8,), u8>("lean_rs_fixture_evidence_carrier"),
        Err(LeanCheckedExportError::SymbolKindMismatch {
            manifest: LeanExportSymbolKind::Function,
            actual: LeanExportSymbolKind::Global,
            ..
        })
    ));
}

/// The fixture manifest as a lean-rs build writes it, with the primary dylib's
/// SHA-256, after `edit` changes it.
fn build_manifest(edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) -> (std::path::PathBuf, Vec<u8>) {
    use sha2::Digest as _;
    use std::fmt::Write as _;

    let image = crate::fixed_test_library();
    let path = image.path().with_extension("build-manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fixture_manifest(image.path(), "lean_rs_fixture", "LeanRsFixture", &[]))
            .expect("decode test manifest");
    let digest = sha2::Sha256::digest(std::fs::read(image.path()).expect("read the fixture dylib"));
    let mut hex = String::new();
    for byte in digest {
        write!(hex, "{byte:02x}").expect("write to a String");
    }
    let object = manifest.as_object_mut().expect("test manifest is an object");
    object.insert("primary_dylib_sha256".to_owned(), serde_json::Value::String(hex));
    edit(object);
    (path, serde_json::to_vec(&manifest).expect("encode test manifest"))
}

fn build_manifest_error(edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) -> String {
    let (path, bytes) = build_manifest(edit);
    match check_build_manifest(&path, &bytes) {
        Ok(_) => panic!("the edited build manifest must be refused"),
        Err(err) => err.to_string(),
    }
}

#[test]
fn build_manifest_check_accepts_the_hashes_the_build_recorded() {
    let (path, bytes) = build_manifest(|_| {});
    let manifest = check_build_manifest(&path, &bytes).expect("an unchanged build manifest passes");
    assert_eq!(manifest.module, "LeanRsFixture");
}

#[test]
fn build_manifest_check_refuses_a_manifest_with_no_header_digest() {
    let message = build_manifest_error(|manifest| {
        manifest
            .get_mut("toolchain_fingerprint")
            .and_then(serde_json::Value::as_object_mut)
            .expect("test manifest has a toolchain fingerprint")
            .remove("header_sha256");
    });
    assert!(message.contains("records no Lean header digest"), "{message}");
}

#[test]
fn build_manifest_check_refuses_a_dylib_whose_hash_changed() {
    let message = build_manifest_error(|manifest| {
        manifest.insert(
            "primary_dylib_sha256".to_owned(),
            serde_json::Value::String("0".repeat(64)),
        );
    });
    assert!(message.contains("but the manifest records"), "{message}");
}

#[test]
fn build_manifest_check_refuses_a_dylib_with_no_recorded_hash() {
    let message = build_manifest_error(|manifest| {
        manifest.remove("primary_dylib_sha256");
    });
    assert!(message.contains("records no SHA-256"), "{message}");
}

#[test]
fn checked_export_lookup_reports_missing_signature_metadata() {
    let capability = checked_fixture(&[], &[]);

    let err = capability
        .check_export_shape::<(u8,), u8>("lean_rs_fixture_u8_identity")
        .expect_err("safe lookup requires manifest metadata");

    assert!(matches!(
        err,
        LeanCheckedExportError::MissingSignatureMetadata { symbol }
            if symbol == "lean_rs_fixture_u8_identity"
    ));
}

#[test]
fn checked_export_lookup_rejects_wrong_argument_shape() {
    let capability = checked_fixture(
        &[LeanExportSignature::function(
            "lean_rs_fixture_u8_identity",
            vec![arg(LeanExportAbiRepr::U8)],
            ret(LeanExportAbiRepr::U8),
        )],
        &[],
    );

    let err = capability
        .check_export_shape::<(u16,), u8>("lean_rs_fixture_u8_identity")
        .expect_err("argument ABI mismatch must fail before dispatch");

    assert!(matches!(err, LeanCheckedExportError::SignatureMismatch { .. }));
}

#[test]
fn checked_export_lookup_rejects_wrong_return_shape() {
    let capability = checked_fixture(
        &[LeanExportSignature::function(
            "lean_rs_fixture_u8_identity",
            vec![arg(LeanExportAbiRepr::U8)],
            ret(LeanExportAbiRepr::U8),
        )],
        &[],
    );

    let err = capability
        .check_export_shape::<(u8,), u16>("lean_rs_fixture_u8_identity")
        .expect_err("return ABI mismatch must fail before dispatch");

    assert!(matches!(err, LeanCheckedExportError::SignatureMismatch { .. }));
}

#[test]
fn checked_export_lookup_reports_manifest_symbol_missing_from_dylib() {
    let capability = checked_fixture(
        &[LeanExportSignature::function(
            "lean_rs_fixture_no_such_export",
            vec![arg(LeanExportAbiRepr::U8)],
            ret(LeanExportAbiRepr::U8),
        )],
        &[],
    );

    capability
        .check_export_shape::<(u8,), u8>("lean_rs_fixture_no_such_export")
        .expect("metadata matches");
    let err = capability
        .library()
        .resolve_function_symbol("lean_rs_fixture_no_such_export")
        .expect_err("metadata cannot invent a symbol");
    assert!(err.to_string().contains("lean_rs_fixture_no_such_export"));
}

/// `LeanLibrary<'_>` and `LeanModule<'_, '_>` must be `!Send` and
/// `!Sync`. Uses the canonical `AmbiguousIfSend` / `AmbiguousIfSync`
/// trick from `runtime::obj::tests::not_send_not_sync`: the tests below
/// fail to type-check (E0283) if either auto-trait is ever implemented.
mod not_send_not_sync {
    use super::{LeanLibrary, LeanModule};

    trait AmbiguousIfSend<A> {
        fn check() {}
    }
    impl<T: ?Sized> AmbiguousIfSend<()> for T {}
    struct Invalid;
    impl<T: ?Sized + Send> AmbiguousIfSend<Invalid> for T {}

    trait AmbiguousIfSync<A> {
        fn check() {}
    }
    impl<T: ?Sized> AmbiguousIfSync<()> for T {}
    struct InvalidSync;
    impl<T: ?Sized + Sync> AmbiguousIfSync<InvalidSync> for T {}

    #[test]
    fn library_is_not_send() {
        <LeanLibrary<'static> as AmbiguousIfSend<_>>::check();
    }
    #[test]
    fn library_is_not_sync() {
        <LeanLibrary<'static> as AmbiguousIfSync<_>>::check();
    }
    #[test]
    fn module_is_not_send() {
        <LeanModule<'static, 'static> as AmbiguousIfSend<_>>::check();
    }
    #[test]
    fn module_is_not_sync() {
        <LeanModule<'static, 'static> as AmbiguousIfSync<_>>::check();
    }
}
