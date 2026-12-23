# lean-rs

lean-rs connects Rust and Lean in both directions. The binding owns runtime entry, loading, conversions, checked calls
and packaging. The prover host owns sessions and the worker stack owns supervision. Lean owns elaboration, kernel
checks, proof objects, universes and `MetaM`.

Read [docs/architecture.md](docs/architecture.md) before you change code. It says who owns what and names the tests
behind each invariant; change an invariant, its tests and its entry together. The `release-lean-rs` and `bump-toolchain`
skills in `.claude/skills/` hold the release and toolchain procedures.

## Boundaries

- Raw `lean_*` declarations belong only in `lean-rs-sys`. Add a symbol to the matching
  `crates/lean-rs-sys/src/<category>.rs`, to `REQUIRED_SYMBOLS` in `crates/lean-rs-abi/src/symbols.rs`, and to the
  probes in `crates/lean-rs-sys/tests/linkage.rs`.
- `lean-rs-abi` is static metadata that links nothing: no build script, `extern` declarations, linker directives or
  probes of an installed toolchain. `lean-toolchain` finds the live toolchain and reports its identity.
- `lean-rs` exposes the binding. `lean-rs-runtime` owns the shared runtime, conversions, loading and callbacks.
- Public FFI types stay opaque. Never expose `LeanObjectRepr` outside `lean-rs-sys` or give an FFI type public fields.
  Safe layers do not re-export raw symbols; a caller that needs raw FFI depends on `lean-rs-sys` itself.
- Keep the `lean_rs::*` re-exports curated. Add a trait when a second concrete type needs it.
- Add public API only for a real caller. An independently built example counts. Write binding guides around runnable
  examples. Keep application policy out of the binding and name no downstream project in code or docs.
- Keep all five crates, including optional features and examples, free of host and worker dependencies. The separate
  lean-rs-host repository owns prover sessions, native host operations, shim contracts and workers.

## Checks

Install uv (CI uses 0.14.0), jq, ShellCheck and shfmt. Use `uv run --locked` for the pinned Python and tools.
`scripts/check-scripts.sh` runs Ruff, ty, pytest and both shell checks during prerelease.
Fix with `uv run --locked ruff check --fix`, `uv run --locked ruff format` and `shfmt -w <files>`.

Run these before each commit. The full prerelease script builds and selects private Lake test fixtures for nextest.
Do not run other builds or cleans while it owns them.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
scripts/prerelease.sh
cargo test --doc --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
uv run --locked python -B scripts/check_rust_line_width.py HEAD
```

- Use `cargo xtest` for the workspace with the selected fixtures. It runs each test in a separate process because Lean
  retains global state. Install nextest with `cargo install cargo-nextest --locked`. CI retries failures once.
- Mark new Rust files with `git add -N` so the line-width check sees them.
- For private docs, add `--document-private-items` to the documentation check.
- For callbacks, also run the `interop_callback` and `string_streaming` examples with the selected fixtures.
- For performance changes, compare Criterion against a saved baseline using the same workload, machine and toolchain.
  Record the command, revision and results in the commit message.

### Memory

Nextest runs two processes. Cargo sets one build job, one test thread and one Lean task-manager thread per process.
Set `NEXTEST_TEST_THREADS=1` on a small machine. Shell variables override the defaults in `.cargo/config.toml`.

### Linux in Docker

`scripts/test_linux_docker.sh` runs the ABI tests without Lean on Docker Desktop. It needs GNU timeout and 30 GiB
free. Use `--platform linux/arm64` when x86-64 emulation is unavailable. Check that a test filter selected cases.

## Public API

`docs/api-review/<crate>-public.txt` holds the `cargo public-api` output for four crates; `lean-rs-abi` has none. CI
fails when a crate's API differs from its file. An intended change updates the file in the same commit; never regenerate
one to hide a change you did not intend. Use the pinned pair below, which `ci.yml`, `release.yml` and
`scripts/prerelease.sh` also use; when a pin moves, change all three and regenerate every file.

```sh
cargo install cargo-public-api@0.52.0 --locked
rustup toolchain install nightly-2026-06-18 --profile minimal
mkdir -p target/tmp
for crate in lean-rs-sys lean-toolchain lean-rs-runtime lean-rs; do
  cargo +nightly-2026-06-18 public-api --simplified -p "$crate" > target/tmp/public.txt &&
    mv target/tmp/public.txt "docs/api-review/$crate-public.txt" || break
done
```

Before you add public API, check that it owns one clear job, hides ABI and lifetime details, and makes callers pay only
for the work they ask for. Avoid pass-through wrappers, traits with one implementor, broad crate-root re-exports, and
error variants for internal stages of one failure. Each fallible public function documents its errors, and each public
unsafe function states concrete preconditions; "see lean.h" is not one.

## Unsafe code

- The workspace denies `unsafe_code`; only `lean-rs-sys` opts out for the whole crate. Elsewhere, allow unsafe code on
  the smallest scope and say why in the commit message.
- Each `unsafe` block has a `// SAFETY:` comment that names its invariant; each public unsafe function has a `# Safety`
  section.
- Test new or reshaped unsafe code against the ways it could fail: focused tests, reference-count stress, Miri,
  sanitizers or fuzzing, as fits.
- A reviewer other than the author signs off on new unsafe code. Do not merge your own.
- Safe callers never take on Lean reference counts or pointer validity.

## Compatibility and releases

- `SUPPORTED_TOOLCHAINS` in `crates/lean-rs-abi/src/supported.rs` lists the supported Lean releases; the
  `bump-toolchain` skill changes it. Decide how to stay compatible before you change Lean object layout, ownership or
  the initializer protocol, and update docs/architecture.md to match.
- Do not push or tag a change that spans repositories until the agreed checks pass on matched local sources, and do not
  publish an SDK version only to test a downstream crate. The `release-lean-rs` skill tests matched sources and ships
  one batch in dependency order.
- `uv run --locked python -B scripts/package_workspaces.py` verifies all five binding archives. Use `--allow-dirty` for
  local edits. The script creates and removes a fresh Cargo home for each run.
- When rehearsing `cargo package` at a previously tested version, use a fresh `CARGO_HOME` under `target/` for the
  temporary registry. Cargo can reuse the sources it unpacked for an earlier candidate with the same version. Keep the
  normal registry cache intact.

## Storage

- Keep no local evidence or work output by default. If a release or maintainer decision needs a lasting record, commit
  one short note to Git; keep no local archive beside it.
- Never store repository work or evidence in `~/Documents/Codex`, `/private/tmp` or `/tmp`. Put nothing but Git's data
  under `.git`, and do not use another path, an archive, compression, an alias or split files to get around a storage
  limit.
- Use the installed Elan toolchain and one Cargo target directory. Do not copy a Lean release, a toolchain or a target
  directory to keep or reuse.
- Before a command that can write a lot of data, state its output path, its largest size, when it expires and how you
  will remove it, and start only if that fits. Remove transient output when the command ends or the work stops.

## Completion

- Non-test `unwrap()`, `expect()` and `panic!` need a comment that proves they cannot fail. Leave no `TODO`, `todo!()`
  or `unimplemented!()`.
- Fix a cause in the module that owns it. When the design changes, update docs/architecture.md in the same commit, and
  fix stale guidance here.
- Keep each commit to one logical change, and say why it is needed and what checked it. Do not amend a shared commit.
- Report a bug with the Lean version, OS, Rust version and the exact failing command.
