# lean-rs

[![CI](https://github.com/jcreinhold/lean-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/ci.yml)
[![Sanitizer](https://github.com/jcreinhold/lean-rs/actions/workflows/sanitizer.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/sanitizer.yml)
[![Release](https://github.com/jcreinhold/lean-rs/actions/workflows/release.yml/badge.svg)](https://github.com/jcreinhold/lean-rs/actions/workflows/release.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-blue.svg)](#license)

Use Rust to call a compiled Lean library, or use Lean to call Rust from a native executable. The prover host and
supervised workers are separate services for applications that need to import, elaborate or check Lean code.

You need [elan](https://github.com/leanprover/elan), Lean and Rust from the [version matrix](#version-matrix). The
examples build from this checkout. Generation and Lean-owned entry are unreleased.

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

### Prover sessions

Use [the host example](crates/lean-rs-worker-child/README.md#host-example) for elaboration in a supervised process. The
application installs a `WorkerAuthority` to authorize each deployment. A worker started with `run_worker_child_stdio`
alone refuses native sessions.

## Crates

The binding examples set `default-features = false` on `lean-rs` and `lean-toolchain`. Their default `host-compat`
features keep existing 0.16 imports working while the host moves. All crates currently share one release.

| Crate | What it does |
| --- | --- |
| [`lean-rs`](crates/lean-rs/README.md) | Public binding API and compatibility imports |
| [`lean-rs-runtime`](crates/lean-rs-runtime/README.md) | Runtime, ownership, conversions, checked calls, native entry and callbacks |
| [`lean-toolchain`](crates/lean-toolchain/README.md) | Toolchain discovery, Lake builds, manifests and binding generation |
| [`lean-rs-sys`](crates/lean-rs-sys/README.md) | Raw `lean.h` bindings |
| [`lean-rs-abi`](crates/lean-rs-abi/README.md) | Static ABI metadata and export signatures |
| [`lean-rs-host-contract`](crates/lean-rs-host-contract/README.md) | Link-free prover shim signatures, fingerprints and limits |
| [`lean-rs-host-native`](crates/lean-rs-host-native/README.md) | Attested imports, native shim dispatch, worker contracts and one import lock |
| [`lean-rs-host`](crates/lean-rs-host/README.md) | Imports, elaboration, kernel checks and queries in one process |
| [`lean-rs-worker-protocol`](crates/lean-rs-worker-protocol/README.md) | Messages between parent and worker |
| [`lean-rs-worker-parent`](crates/lean-rs-worker-parent/README.md) | Supervision with no Lean link |
| [`lean-rs-worker-child`](crates/lean-rs-worker-child/README.md) | Lean-linked worker |

See the [architecture](docs/architecture.md) for current guarantees and the [migration plan](docs/bindings-plan.md) for
the remaining work.

## Building from source

The [binding workspace](Cargo.toml) contains the first five crates above. The [host workspace](host/Cargo.toml) contains
the other six and the private profiler. Both keep their sources under the existing paths. From the repository root,
build the direct binding, check the default compatibility imports or build the host with its workers.

```sh
cargo build --locked --workspace --no-default-features
cargo build --locked --workspace
cargo build --locked --workspace --manifest-path host/Cargo.toml
```

Run `python3 -B scripts/package_workspaces.py` on a clean checkout to verify both sets of packages. It builds and
packages each workspace with the other's dependencies supplied by a temporary local registry. This works before the new
crates are published. Use `--allow-dirty` to check local edits to tracked files. See the
[workspace boundaries](docs/architecture.md#cargo-workspaces) for the compatibility dependencies.

## Version matrix

| Setting | Supported |
| --- | --- |
| Lean | 4.37.0 |
| Rust | Stable, 1.94 or later |
| Platforms | `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin` |

A Lean release not in the list is unsupported even if it builds. The build checks the active `lean.h` against
[`SUPPORTED_TOOLCHAINS`](crates/lean-rs-abi/src/supported.rs), which lists one header, and 4.37.0 exports all 91 symbols
lean-rs requires.

The window holds one release. The SDK worker tests pin its binaries, the shims build into a directory named for that
release, and the shipped template's worker requires those shims.

Pushes, pull requests and release builds test 4.37.0, the whole window, on `ubuntu-latest` and `macos-latest`.

## License

Dual-licensed under [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
