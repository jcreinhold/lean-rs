---
name: bump-toolchain
description: Replace the Lean release in lean-rs's supported toolchain window, covering header digests, symbol and layout checks, the release references in CI and scripts, the SDK worker qualifier's pins, toolchain pins and the evidence to commit. Use for Lean toolchain or supported-window bumps.
---

# Change the supported Lean window

`SUPPORTED_TOOLCHAINS` in `crates/lean-rs-abi/src/supported.rs` lists the supported releases and their `lean.h` digests.
The root binding workspace and the host workspace in `host/Cargo.toml` share this table and the repository's `target/`
directory. Run the commands below from the repository root. The version matrix in `README.md` restates the list for
readers.

Since 0.15.0 the window holds one release, so a bump replaces it. Three parts work only on the listed release: the SDK
worker qualifier in `scripts/qualify_metadata.py`, whose binary pins and output key name one release; the keyed shim
outputs, which only that release gets; and the shipped-crate template's worker, which refuses to start on an unkeyed
release. Listing a second release needs keyed outputs for every release in the library and per-release pins in the
qualifier first.

## Check a candidate

Set `candidate` to the release number and compare its header with the installed supported release.

```sh
current=$(sed 's|^leanprover/lean4:v||' lean-toolchain)
candidate=X.Y.Z
mkdir -p target/tmp
export TMPDIR="$PWD/target/tmp"
elan toolchain install "leanprover/lean4:v$candidate"
prefix=$(scripts/lean-release-prefix.sh "$candidate")
shasum -a 256 "$prefix/include/lean/lean.h"
scripts/check-lean-header.sh "$current" "$candidate"
scripts/check-lean-symbols.sh "$candidate"
```

- The header script diffs the struct declarations that matter; it does not measure sizes, alignment or offsets. Check
  each change against the mirrors in `crates/lean-rs-sys/src/repr.rs` and the layout constants in
  `crates/lean-rs-abi/src/consts.rs`.
- Also review changed inline reference-count helpers and ownership conventions; an unchanged layout is not enough.
- A matching digest means the header did not change, but still run the symbol check against its library. Empty output
  means it found every required symbol.
- Stop on an unexplained change in layout, calling convention or symbols. Do not hide a failure behind version-specific
  wrappers or exceptions: every supported release must export every `REQUIRED_SYMBOLS` entry, and changing that rule
  means changing its callers and tests with it.

## Update the records

1. Once the candidate passes, replace the version in the one `SUPPORTED_TOOLCHAINS` entry, and its digest if the header
   changed. Say beside the entry how the header differs from the old release's.
2. Mirror the version and digest in `crates/lean-rs-sys/digests/manifest.json`.
3. Replace the version in both lists of `jobs.check.strategy.matrix.lean_version` in `.github/workflows/ci.yml`: the
   `full_matrix` list and the fallback, which `scripts/check_ci_default_lean.py` checks.
4. Update the version matrix in `README.md` and the paragraphs after it.

Then move every other reference to the old release:

- the head-gated steps in `ci.yml`;
- `LEAN_VERSION_HEAD` in `release.yml`, `release-recover.yml`, `sanitizer.yml` and `compile-fail.yml`, the release test
  matrix, and `DEFAULT_LEAN_VERSION` in `scripts/prerelease.sh`;
- every tracked `lean-toolchain` file (`git ls-files '*lean-toolchain'`), including both workspaces' shim packages,
  `fixtures/metadata-qualification/lean`, the other fixtures, `examples/lean-calls-rust` and the shipped-crate template;
- the generated-shim slot `lean-<head>`: the version check and directory in each shim `lakefile.lean`, the check in
  `lean_rs_host_contract::shim_output_key` in `crates/lean-rs-host-contract/src/lib.rs`, and the tests that name it;
- the SDK worker qualifier: `GENERATED_OUTPUT_KEY` and the binary pins `DARWIN_ARM64_PINS` and `LINUX_X86_64_PINS` in
  `scripts/qualify_metadata.py`, and the qualification fixture under `fixtures/metadata-qualification/`, which writes
  the head's `lean-toolchain` and output key.

Find what remains with `git grep -nF '<old head>'`, leaving `CHANGELOG.md` and dated history. The search misses the
binary pins, which are digests. Keep the committed pins at the head: the sanitizer and compile-fail workflows install
that release without repinning, so a stale pin mixes headers and library paths. `scripts/prerelease.sh` checks that the
head references agree.

## Validate

Select the new toolchain once for both workspaces. Restore any temporary pin changes after this check.

```sh
LEAN_SYSROOT=$(scripts/lean-release-prefix.sh "$candidate")
export LEAN_SYSROOT
cargo nextest run -p lean-rs-abi -p lean-toolchain -p lean-rs-sys
cargo nextest run --manifest-path host/Cargo.toml -p lean-rs-host-contract
```

`crates/lean-toolchain/tests/version_window.rs` checks the baked fingerprint and the table.
`crates/lean-rs-sys/tests/linkage.rs` is the link-time symbol probe. The host contract tests check the required binding
names and signature hashes. The metadata tests alone neither load `libleanshared` nor prove that a symbol exists.

Commit the changed fixture sources before the worker checks. Follow `AGENTS.md` and run `scripts/prerelease.sh` on the
new release. It qualifies the worker shims, runs the binding and host suites, and uses `scripts/check_package_docsrs.py`
to check both native examples and the detached host with the same runtime. That check also calls
`scripts/package_workspaces.py` to verify the combined packages. Pushes, pull requests and release builds test the one
release on Ubuntu and macOS. While the window holds one release, `full_matrix: true` selects the same list.

For a local sweep, `scripts/test-all-toolchains.sh` takes explicit versions or reads the digest manifest. It runs
`scripts/prerelease.sh --quick` for each installed release, including the worker qualification and both workspaces. The
quick run skips ABI fuzzing and the public API diff. Read the skipped list in the summary before reporting coverage. Run
no concurrent build or clean during either check.

In the commit message, record the candidate's digest, whether the header changed, the header and inline review, the
symbol-check result, and the releases and platforms actually tested.

## Drop the old release

A bump drops the old release. Dropping working support is breaking and bumps the minor version while the crates are 0.x;
correcting a claim that never held is a patch release. Record in `CHANGELOG.md` why the old release left.

## Failures

| Failure | Next step |
| --- | --- |
| A new release fails where the current one passes | Reduce the failure; report a regression upstream or leave the release unsupported. |
| Lake artifact names or initializer symbols changed | Extend the loader or build probe to the new shape, and keep the tests for supported releases. |
| Header layout or ownership and return conventions changed | Settle the ABI design before you change digests or mirrors. |
