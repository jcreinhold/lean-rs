# lean-rs

[![CI](https://github.com/jcreinhold/lean-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/ci.yml)
[![Sanitizer](https://github.com/jcreinhold/lean-rs/actions/workflows/sanitizer.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/sanitizer.yml)
[![Release](https://github.com/jcreinhold/lean-rs/actions/workflows/release.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/release.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-blue.svg)](#license)

Use Rust to call a compiled Lean library, or call Rust from Lean executables, `#eval` and editors.
Prover sessions and supervised workers live in the separate [host repository](https://github.com/jcreinhold/lean-rs-host).

You need [elan](https://github.com/leanprover/elan), Lean and Rust from the [version matrix](#version-matrix). The
examples build from this checkout. For a new package, use the [Lake dependency and Rust crates](docs/lean-calls-rust.md)
from the same 0.18.2 release.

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
an `Array UInt8` result for the string function fails before dispatch. It appends a byte to a packed
`lean_rs::abi::ByteArray` and computes with 201-bit `Nat` and `Int` values.

### Lean calls Rust

The [Lake application](examples/lean-calls-rust) calls ordinary [Rust functions](examples/lean-calls-rust/src/labels.rs)
from Lean. Run from the repository root.

```sh
export CARGO_TARGET_DIR="$PWD/target"
cd examples/lean-calls-rust
lake build
lake exe demo
lake exe search
```

To build your own library, follow the [five-file example](docs/lean-calls-rust.md). Declare
`rust_extern normalize : String → IO String` in Lean and implement
`fn normalize(label: String) -> Result<String, String>` in Rust.

The [demo configuration](examples/lean-calls-rust/lakefile.toml) selects `+Labels:rustStatic`. The
[`leanRs` Lake dependency](lakefile.lean) checks [the compiled interface](examples/lean-calls-rust/Labels.lean),
generates the Rust entry points and asks Cargo to build the archive. A native executable gets the archive by
importing `Labels`. Lean owns the runtime.

Ordinary entries take 1 to 12 owned arguments and return an `IO` result. Use the Lake package and Rust crates
from this checkout for multiple arguments. Each argument and the result can carry
[first-order values](docs/lean-calls-rust.md#first-order-values), including nested arrays, options, pairs and `Except`.
The demo normalizes a batch of optional labels, returns an invalid row ID as data and passes a
`ByteArray × Nat × Int` through Rust. It recovers from a Rust error and an unwinding panic. A process abort is fatal.

For [`#eval` and editor use](docs/lean-calls-rust.md#import-from-another-project), enable
`precompileModules = true` on the provider library. Import it from a second project and run
`lake lean Main.lean` or open that project with Lean's language server. After a Rust edit, restart the
importing file in the editor. Neither native direction nor command-line `#eval` needs a language server.
The [installation guide](docs/lean-calls-rust.md) uses only `lean-rs` as a direct Rust dependency
and lets `rust_extern` generate package-specific symbols.

The [search example](examples/lean-calls-rust/Search.lean) builds a [Rust index](examples/lean-calls-rust/src/search.rs)
once. Lean can ask for its size or membership, or visit matches from multiple tasks. A separate stream
visits labels in input order without building an index.
See [Rust resources and Lean visitors](docs/lean-calls-rust.md#rust-resources-and-lean-visitors) for the
generated signatures and ownership rules.

### Records and variants

Use [the Lean commands](docs/lean-calls-rust.md#records-and-variants) to share an ordinary Lean `structure`
or `inductive` type with Rust. Mark each type with `rust_type`, then use `rust_export` to call a Lean function
from Rust or `rust_extern` to implement a Lean function in Rust. Both generate Rust structs and enums in
`lean_types`. Lean handles the native representation of its constructors.

Both examples update an `Item` with a large quantity and optional packed bytes and handle all three cases of
`Change`. Compare the [Lean implementation](examples/rust-calls-lean/lean/Demo.lean) with the
[Rust implementation](examples/lean-calls-rust/src/labels.rs).

## Crates

| Crate | What it does |
| --- | --- |
| [`lean-rs`](crates/lean-rs/README.md) | Public binding API |
| [`lean-rs-runtime`](crates/lean-rs-runtime/README.md) | Runtime, ownership, conversions, checked calls, native entry and callbacks |
| [`lean-toolchain`](crates/lean-toolchain/README.md) | Toolchain discovery, Lake builds, manifests and binding generation |
| [`lean-rs-sys`](crates/lean-rs-sys/README.md) | Raw `lean.h` bindings |
| [`lean-rs-abi`](crates/lean-rs-abi/README.md) | Static ABI metadata and export signatures |

## Building from source

Run from the repository root. The package check uses uv to fetch the pinned Python and tools.
No host checkout or preinstalled binding crate is required.

```sh
cargo build --locked --workspace
uv run --locked python -B scripts/check_package_docsrs.py
```

The second command packages the five crates, runs both examples from the archives, builds the guide against a
pinned Lake dependency and checks the crate docs without Lean on the search path. Use `--allow-dirty` to check
edits before committing. See the [architecture](docs/architecture.md) for the guarantees and their tests.

For script changes, run `scripts/check-scripts.sh` with uv, jq, ShellCheck and shfmt installed.
A shallow checkout also needs the release tag printed by
`uv run --locked python -B scripts/check_package_docsrs.py --print-baseline-tag`.

## Running a built application

We distribute sources. Build on the destination system with the [supported toolchains](#version-matrix).
You can move the native executable and run it from another directory on the same system. Keep the Lean
installation in place, including `libleanshared` and its companion libraries. Rust applications that load
a Lean library through a build manifest also need the compiled libraries at their recorded paths.
If those paths or the toolchain move, rebuild from source. Editor and interpreter use requires the Lake project.

## Upgrading from 0.18

Update the Lake revision and all Lean-linked Rust dependencies together. Run `lake update`, refresh
`Cargo.lock` and rebuild to regenerate the adapters. Cargo can link only one version of `lean-rs-sys`
in a binary. If another dependency requires the 0.18 runtime, stay on 0.18 until it supports the new line.

Most declarations carry over. To protect Lean-generated code, the generator now rejects explicit names
starting with `lp_`, `meta_initialize_` or `runtime_initialize_`. For example, replace
`rust_extern lp_custom normalize : String → IO String` with `rust_extern normalize : String → IO String`.
If another native caller needs a stable symbol, choose an unused name such as `words_normalize` and update
that caller too. Give providers sharing a Cargo target directory distinct `[lib]` names, ignoring ASCII case.

## Upgrading from 0.17

Use the `v0.18.2` Lake tag and update all Lean-linked Rust dependencies together. Cargo permits only one
`lean-rs-sys` with `links = "leanshared"` in a build. Applications that depend on a host or worker pinned
to 0.17 can stay on 0.17 until those dependencies support the same binding version.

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
