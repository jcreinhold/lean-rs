# lean-rs

[![CI](https://github.com/jcreinhold/lean-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/ci.yml)
[![Sanitizer](https://github.com/jcreinhold/lean-rs/actions/workflows/sanitizer.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/sanitizer.yml)
[![Release](https://github.com/jcreinhold/lean-rs/actions/workflows/release.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/release.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-blue.svg)](#license)

Use Rust to call a compiled Lean library, or use Lean to call Rust from a native executable. The prover host and
supervised workers are separate services for applications that need to import, elaborate or check Lean code.

You need [elan](https://github.com/leanprover/elan), Lean and Rust from the [version matrix](#version-matrix). The
examples build from this checkout. Binding generation and Lean-owned entry require lean-rs 0.17 or later.

## Example

### Rust calls Lean

Run the [Cargo application](examples/rust-calls-lean) from the repository root.

```sh
export CARGO_TARGET_DIR="$PWD/target"
cargo run --locked --manifest-path examples/rust-calls-lean/Cargo.toml
```

The [Lean library](examples/rust-calls-lean/lean/Demo.lean) exports an ordinary function.

```lean
@[export demo_sum_as_string]
def sumAsString (a b : UInt64) : String := toString (a + b)
```

The [build script](examples/rust-calls-lean/build.rs) uses `CargoLeanCapability` to build it with Lake and record the
elaborated export types. You can select a checked export directly.

```rust
let runtime = lean_rs::LeanRuntime::init()?;
let capability = lean_rs::LeanCapability::from_build_manifest(
    runtime,
    lean_rs::build_manifest!("LEAN_RS_CAPABILITY_DEMO_MANIFEST"),
)?;
let sum = capability.exported::<(u64, u64), String>("demo_sum_as_string")?;
assert_eq!(sum.call(5, 20)?, "25");
```

The [application](examples/rust-calls-lean/src/main.rs) uses generated bindings for the same call.
`demo::Bindings::bind(&capability)?` resolves the selected exports once. Then `demo.sum_as_string(5, 20)?` returns
`"25"`. The example also reverses an `Array (Option String)` in Lean `IO`, handles `Except` and verifies that requesting
an `Array UInt8` result for the string function fails before dispatch.

### Lean calls Rust

The [Lake application](examples/lean-calls-rust) calls ordinary [Rust functions](examples/lean-calls-rust/src/labels.rs)
from Lean. Run from the repository root.

```sh
export CARGO_TARGET_DIR="$PWD/target"
cd examples/lean-calls-rust
lake build
lake exe demo
```

Lake compiles [the interface](examples/lean-calls-rust/Labels.lean) first. Its generator checks owned, unary `UInt64`
and `String` arguments and `IO` results. Cargo builds a static library. The `Labels` library supplies it to Lake when a
native executable imports `Labels`. Lean owns the runtime. The demo normalizes Unicode text and calls Rust again after a
returned error and an unwinding panic. A process abort is fatal. This example covers native executables only.
Interpreter and editor loading remain untested.

## Crates

| Crate | What it does |
| --- | --- |
| [`lean-rs`](crates/lean-rs/README.md) | Public binding API |
| [`lean-rs-runtime`](crates/lean-rs-runtime/README.md) | Runtime, ownership, conversions, checked calls, native entry and callbacks |
| [`lean-toolchain`](crates/lean-toolchain/README.md) | Toolchain discovery, Lake builds, manifests and binding generation |
| [`lean-rs-sys`](crates/lean-rs-sys/README.md) | Raw `lean.h` bindings |
| [`lean-rs-abi`](crates/lean-rs-abi/README.md) | Static ABI metadata and export signatures |

## Building from source

Run these commands from the repository root. No host checkout or preinstalled binding crate is required.

```sh
cargo build --locked --workspace
python3 -B scripts/check_package_docsrs.py
```

The second command packages the five crates, runs both examples from the archives and checks their docs without Lean
on the search path. Use `--allow-dirty` to check edits before committing. See the [architecture](docs/architecture.md)
for the guarantees and their tests.

## Upgrading from 0.16

The 0.17 binding has no host dependencies. Existing 0.16 applications can keep their current pins. Upgrade all
Lean-linked dependencies together because only one crate can own the native Lean link. Direct binding callers can
keep their existing imports and remove any explicit `host-compat` feature selection.

For prover sessions, use `lean-rs-host` from the separate host repository. Worker clients still use the
`lean-rs-worker-*` crates. Applications that used lower-level host APIs must declare their owners directly.

| Old import | 0.17 import |
| --- | --- |
| `lean_rs::host_bridge` | `lean_rs_host_native::host_bridge` |
| Trusted host and worker tokens in `lean_rs::module` | `lean_rs_host_native::module` |
| `lean_toolchain::host_shim_abi`, `host_shim_exports!` and heartbeat or diagnostic limits | Same names in `lean_rs_host_contract` |
| `lean_toolchain::generated_output_key_for_sysroot(sysroot)?` | `lean_rs_host_contract::shim_output_key(&lean_toolchain::checked_sysroot_version(sysroot)?)` |

Keep general library and initializer types in `lean_rs::module`. The hidden `__host_internals` re-export is gone.
The host adapter owns its support code.

## Version matrix

| Setting | Supported |
| --- | --- |
| Lean | 4.37.0 |
| Rust | Stable, 1.94 or later |
| Platforms | `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin` |

A Lean release not in the list is unsupported even if it builds. The build checks the active `lean.h` against
[`SUPPORTED_TOOLCHAINS`](crates/lean-rs-abi/src/supported.rs), which lists one header, and 4.37.0 exports all 91 symbols
lean-rs requires.

Pushes, pull requests and release builds test 4.37.0, the whole window, on `ubuntu-latest` and `macos-latest`.

## License

Dual-licensed under [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
