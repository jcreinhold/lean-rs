# Call Rust from Lean

This guide follows the development branch. Start in an empty directory with the
[supported toolchains](../README.md#version-matrix). Run
`git ls-remote https://github.com/jcreinhold/lean-rs.git refs/heads/main` and replace
both occurrences of `REVISION` with the same commit hash. The application needs one Rust dependency.

For a published release, use the [guide at the release tag](https://github.com/jcreinhold/lean-rs/blob/v0.18.2/docs/lean-calls-rust.md).
Where it asks for a revision, use the tag's commit instead of the tip of `main`. Older generators require
an explicit symbol and a direct `lean-rs-sys` dependency.

### `TextAPI.lean`

```lean
import LeanRs

namespace Words
rust_extern normalize : String → IO String
end Words
```

### `Main.lean`

```lean
import TextAPI
open Words

def main : IO Unit := do
  unless (← (normalize "  ").toBaseIO) matches .error (.userError "empty label") do
    throw (IO.userError "expected a Rust error")
  IO.println (← normalize "  Café λ  ")
```

### `lakefile.toml`

```toml
name = "words"
defaultTargets = ["words"]

[[require]]
name = "leanRs"
git = "https://github.com/jcreinhold/lean-rs.git"
rev = "REVISION"

[[lean_lib]]
name = "TextAPI"
precompileModules = true
moreLinkObjs = ["+TextAPI:rustStatic"]

[[lean_exe]]
name = "words"
root = "Main"
```

The `rustStatic` facet reads the compiled `TextAPI` interface, generates Rust entry points and asks Cargo
for the archive. Lake links it into native executables. With `precompileModules = true`, Lake also builds
the library's shared plugin for importing modules. Omit that setting for a native-only package.

### `Cargo.toml`

```toml
[package]
name = "word-functions"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["staticlib"]

[dependencies]
lean-rs = { git = "https://github.com/jcreinhold/lean-rs.git", rev = "REVISION", default-features = false }
```

### `src/lib.rs`

```rust
#![deny(unsafe_code)]
include!(env!("LEAN_RS_ADAPTERS", "build this library with Lake"));

pub fn normalize(label: String) -> Result<String, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("empty label".into());
    }
    Ok(trimmed.to_lowercase())
}
```

The generated module derives object slots from the binding. To forbid unsafe code in the implementation,
put the functions in a [separate Rust module](../examples/lean-calls-rust/src/labels.rs) and re-export them from
[the crate root](../examples/lean-calls-rust/src/lib.rs).

## Build and run

```sh
echo 'leanprover/lean4:v4.37.0' > lean-toolchain
cargo generate-lockfile
lake build
lake exe words
```

Expect `café λ`. Commit `Cargo.lock`, `lean-toolchain` and `lake-manifest.json`. After setup, run `lake build`
for changes in either language. Lake sets `LEAN_RS_ADAPTERS` and calls Cargo with `--locked`. When upgrading,
change both revisions together. Run `lake update` and refresh the Cargo lockfile.

## Import from another project

Create a sibling directory with the same `lean-toolchain` and the following `lakefile.toml`.
This assumes the provider directory is named `words`. For distribution, replace the path with
the provider's Git URL and pinned revision. Only use trusted dependencies. Opening the file can
build and load their native code.

```toml
name = "reader"

[[require]]
name = "words"
path = "../words"

[[lean_exe]]
name = "reader"
root = "Main"
```

Create `Main.lean` in the new directory and run `lake update`. The reader needs no Cargo manifest,
linker options or manual library copy.

```lean
import TextAPI

def main : IO Unit := do
  IO.println (← Words.normalize "  Café λ  ")

#eval main
```

The following modes are checked on Linux and macOS with Lean 4.37.0.

| Mode | Check | Expected result |
| --- | --- | --- |
| Native | `lake exe reader` | The executable prints `café λ`. |
| File setup | `lake setup-file Main.lean` | The setup includes the `TextAPI` import and its shared plugin. |
| Interpreter | `lake lean Main.lean` | `#eval` prints `café λ` in a fresh process. |
| Editor | Open the reader project using Lean's language server through `lake serve`. | The diagnostic at `#eval` shows `café λ`. |

Change `to_lowercase` to `to_uppercase` in the provider. Rerun the command to get `CAFÉ Λ`.
Neither the executable nor `lake lean` needs an editor or language server.

In an editor, use **Restart File** on the importing file or close and reopen it. A worker with
the previous native library loaded can still call the old Rust code after you edit a `#eval`.
Opening the file again runs Lake's file setup and lets a new worker load the rebuilt library.
The server can stay running. If setup reports a missing Rust handler, fix it and restart the file again.

Use a separate importing module outside the provider library. These checks cover Lake's file setup,
including its plugin list. A bare `lean` invocation or a `#eval` inside the defining module lacks that setup.

## First-order values

The pinned example takes one owned argument. With the Lake package and Rust crates from this
checkout, ordinary functions take 1 to 12 owned arguments and return an outer `IO`. The generators
use the same Rust types for each argument and the value inside `IO`.

| Lean | Rust |
| --- | --- |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | `u8`, `u16`, `u32`, `u64` |
| `Int8`, `Int16`, `Int32`, `Int64` | `i8`, `i16`, `i32`, `i64` |
| `Bool`, `Char`, `Float`, `Unit`, `String` | `bool`, `char`, `f64`, `()`, `String` |
| `ByteArray` | `lean_rs::abi::ByteArray` |
| `Nat`, `Int` | `lean_rs::abi::Nat`, `lean_rs::abi::Int` |
| `Array T` | `Vec<T>` |
| `Option T` | `Option<T>` |
| `Prod A B` or `A × B` | `(A, B)` |
| `Except E T` | `Result<T, E>` |

A Rust handler for `A → IO B` returns `Result<B, String>`. An outer `Err` raises `IO.Error.userError`.
An unwinding panic becomes an IO error. A process abort is fatal.

The [batch example](../examples/lean-calls-rust/Labels.lean) takes an array of row IDs and optional labels.
Its [Rust implementation](../examples/lean-calls-rust/src/labels.rs) uses `Vec<(u64, Option<String>)>`.
It preserves missing labels. If the label at row 42 is blank, the handler returns `Ok(Err(42))`.
The [Lean caller](../examples/lean-calls-rust/Main.lean) receives `Except.error 42` as an ordinary value
and can continue without catching an IO exception.

Products and containers nest up to 32 levels, counting the outer `IO` on the result side.
Write concrete types in the declaration. The generator rejects borrowed arguments, dependent types,
nested `IO` and function values other than a [final visitor](#rust-resources-and-lean-visitors).

### Packed bytes and arbitrary-precision integers

Import `lean_rs::abi::{ByteArray, Nat, Int}` with the dependencies above.

Use `ByteArray::from(vec![0, 255])` for a packed Lean byte buffer. Read it with `bytes.as_ref()` or recover
the Rust vector with `Vec::from(bytes)`. Each crossing copies the packed bytes once. A plain `Vec<u8>`
continues to represent Lean's boxed `Array UInt8`.

`Nat` and `Int` are the `BigUint` and `BigInt` types from `num-bigint` 0.4. Arithmetic preserves the full
value. Use `u64::try_from(&count)` or `i64::try_from(&offset)` when a caller needs a checked machine integer.
The fixed-width types `u64` and `i64` still bind to Lean `UInt64` and `Int64`.

The [Lean demo](../examples/lean-calls-rust/Main.lean) sends a packed buffer, a 201-bit count and its
negative to [Rust](../examples/lean-calls-rust/src/labels.rs) as `ByteArray × Nat × Int`. Rust adds the
count to the signed offset. Lean checks that the sum is zero and that the other fields are unchanged.
The [Cargo demo](../examples/rust-calls-lean/src/main.rs) calls Lean with the same three types.

## Records and variants

The commands below work with the same
`leanRs` Lake dependency as the string example. Import `LeanRs` in the module containing the declarations.
Define the inner types first and put `rust_type` after each one.

```lean
import LeanRs

structure Item where
  label : String
  quantity : Nat
  payload : Option ByteArray

rust_type Item

inductive Change where
  | clear
  | put (item : Item)
  | batch (items : Array Item) (priority : UInt8)

rust_type Change
```

Both directions generate a Rust `Item` struct with named fields and a `Change` enum with
`Clear`, `Put(Item)` and `Batch(Vec<Item>, u8)`. The compiler checks field names, field types and
exhaustive matches against the current Lean declarations. No handwritten layout or tag numbers are needed.

**Inverse laws.** The development version of `rust_type` also proves both directions of the conversion.
For example, the wire representation of `Change` uses one branch for each constructor.

```lean
abbrev ItemWire := String × Nat × Option ByteArray
abbrev ChangeWire := Except Unit (Except ItemWire (Array ItemWire × UInt8))

example (x : Change) : Change.leanRsDecode (Change.leanRsEncode x) = x :=
  Change.leanRsDecode_encode x

example (w : ChangeWire) : Change.leanRsEncode (Change.leanRsDecode w) = w :=
  Change.leanRsEncode_decode w
```

These equalities hold for every Lean value of the indicated type, including nested adapted fields.
They cover the pure Lean conversions. Rust field order, native calls and ownership need separate checks.

**Lean calling Rust.** Declare the native symbol, the implementation name and the ordinary Lean signature.

```lean
rust_extern demo_labels_check check_item : Item → IO (Except String Item)
rust_extern demo_labels_apply apply_change : Change → IO Change
```

The [handlers](../examples/lean-calls-rust/src/labels.rs) import `crate::lean_types::{Change, Item}`.
`apply_change` takes a `Change` and returns `Result<Change, String>`. For `check_item`, returning
`Ok(Err(message))` gives the [caller](../examples/lean-calls-rust/Main.lean) an ordinary validation error.
Returning `Err(message)` raises an IO error. The same `rustStatic` facet builds both implementations.

**Rust calling Lean.** Define a Lean function with these types and select it with `rust_export`.
For example, the [Lean library](../examples/rust-calls-lean/lean/Demo.lean) defines
`update : Change → Nat → Change` and writes `rust_export demo_update update`.
Add `("demo_update", "apply_change")` to [the build script's selection](../examples/rust-calls-lean/build.rs).
The [caller](../examples/rust-calls-lean/src/main.rs) imports `demo::lean_types::{Change, Item}` and
calls `demo.apply_change(change, delta)?`. The build helper asks Lake for the imported support library
and records it as an initializer dependency, including when callback support is disabled.

**Limits.** Use concrete, nonrecursive types in `Type` with at least one constructor. Fields must be
explicit, independent of each other and supported by the generators. This excludes proofs, functions,
type parameters and indexed families. Marked types can occur inside arrays, options, pairs and `Except`.
The expanded first-order signature must fit the nesting limit. Use simple ASCII names and distinct final
type names across namespaces. Variant names capitalize the first letter of the constructor.
Rust-to-Lean functions take 1 to 12 arguments and can return a pure value or an outer `IO`.
`rust_extern` takes 1 to 12 owned values and returns an outer `IO`. For example, the
[row validator](../examples/lean-calls-rust/src/labels.rs) accepts a record and a row ID separately.

```lean
rust_extern demo_labels_check_row check_row : Item → UInt64 → IO (Except UInt64 Item)
```

The handler takes `(item: Item, id: u64)` and returns `Result<Result<Item, u64>, String>`.
An invalid label returns `Ok(Err(id))`. The [caller](../examples/lean-calls-rust/Main.lean) gets the
original row ID and can continue. Use an outer `Err` for a failure of the operation itself.

## Rust resources and Lean visitors

Run `lake exe search` in [the example package](../examples/lean-calls-rust). Use the Lake package
and Rust crates from this checkout together for the new standalone queries and stream.

The [Rust index](../examples/lean-calls-rust/src/search.rs) normalizes and sorts labels once. The
[Lean caller](../examples/lean-calls-rust/Search.lean) can query it repeatedly without copying the index
back to Lean. It collects all the matches for `" Ru "` and stops a nested search after the first match.
The output keeps the original zero-based row numbers in sorted label order.

```text
#[(2, ruby), (0, rust), (3, rust)]
```

The [interface](../examples/lean-calls-rust/Labels.lean) imports `LeanRs` and declares an empty
`structure Index where` as a tag. The final name component selects the Rust type at the crate root.
Use a distinct name for each resource. Declare a constructor with one ordinary argument. For other
`@[extern]` calls, put the resource first if needed and the visitor last if needed. Ordinary values
go between them. Count all parameters toward the limit of 12.

| Native Lean declaration | Rust handler |
| --- | --- |
| `A → IO (LeanRs.Resource Index)` | `fn(A) -> Result<Index, String>` |
| `LeanRs.Resource Index → IO UInt64` | `fn(&Index) -> Result<u64, String>` |
| `LeanRs.Resource Index → String → IO Bool` | `fn(&Index, String) -> Result<bool, String>` |
| `A → (P → IO D) → IO R` | `fn(A, &dyn Fn(P) -> Result<D, String>) -> Result<R, String>` |
| `LeanRs.Resource Index → A → (P → IO D) → IO R` | `fn(&Index, A, &dyn Fn(P) -> Result<D, String>) -> Result<R, String>` |

Use [first-order values](#first-order-values) for `A`, `P`, `D` and `R`. Use `index_size` or `contains`
for a single answer. Use `stream` to visit normalized labels in input order without creating an index.
Use `search` for repeated prefix queries on the sorted index. The search takes a `String`
query, delivers each hit as `UInt64 × String`, and counts the delivered hits as a `UInt64`. The visitor
returns `Bool`. Rust stops on `false`, including that hit in the count. Other handlers can give the
response a different meaning. The resource and visitor occupy the positions shown above. They cannot be
nested inside containers or used as fields with `rust_type`.

- **Lifetime.** Lean owns the resource. The Rust type must be `Send + Sync + 'static`. Lean tasks can
  share the same value. The final reference release runs Rust's destructor once, possibly on a worker.
  Store Rust data only. Keep fallible work out of `Drop`, which has no error channel.
- **Reentry.** The visitor runs synchronously on the calling Lean thread. It can call Rust again with
  the same resource. Release application locks before calling it. Safe Rust cannot retain the borrowed
  index or visitor or move the visitor to a new thread.
- **Cancellation.** This is cooperative. In `checkWorker`, the visitor checks `IO.checkCanceled` and
  returns `false` after `IO.cancel`. The Rust loop observes the return value before delivering another hit.
- **Errors.** A Lean visitor exception becomes a bounded diagnostic in Rust's `Err(String)`. The search
  propagates it with `?`, which returns a Lean `IO.Error.userError`. The original exception constructor is
  lost. The caller can query the same index again.

## Interface rules

- Select one interface module for the package's Rust static library. The generator selects every `@[extern]`
  declared in that module. Imported declarations stay with their own libraries.
- Give providers sharing a Cargo target directory distinct library names. Set `name` under `[lib]`
  if needed. Lake rejects names that match even after changing ASCII letter case.
- Use a safe, monomorphic `opaque` with 1 to 12 explicit, independent, owned parameters and an `IO` result.
  A Lean `@&` annotation is invalid even when the Rust handler receives a shared borrow. The runtime
  needs its own reference for the duration of the call.
- The last part of the Lean name identifies the Rust function. For example, `Labels.normalize` maps to
  `normalize` at the crate root. Use ASCII letters followed by letters, digits or underscores for each part
  and for the external symbol. The generator rejects duplicate functions and symbols within the module.
- `rust_extern normalize : String → IO String` derives a symbol from the Lake package, module and
  qualified Lean name. Use separate namespaces for equal short names in different libraries.
  Keep explicit contracts with `rust_extern words_normalize normalize : String → IO String` or
  `@[extern "words_normalize"]`. Avoid `main` and the reserved prefixes `lean_`, `l_`, `lp_`,
  `initialize_`, `meta_initialize_` and `runtime_initialize_`. Within a Lake build, the facet
  checks for conflicts between Rust entries and with Lean exports visible to the interfaces.
  The library author still reserves explicit names across other native code.
