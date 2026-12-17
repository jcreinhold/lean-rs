---
name: bump-toolchain
description: Replace the Lean release in lean-rs's supported toolchain window, covering header digests, symbol and layout checks, the release references in CI and scripts, the SDK worker qualifier's pins, toolchain pins and the evidence to commit. Use for Lean toolchain or supported-window bumps.
---

# Change the supported Lean window

`SUPPORTED_TOOLCHAINS` in `crates/lean-rs-abi/src/supported.rs` lists the supported releases and their `lean.h` digests.
The version matrix in `README.md` restates the list for readers.

Since 0.15.0 the window holds one release, so a bump replaces it. Three parts work only on the listed release: the SDK
worker qualifier in `scripts/qualify_metadata.py`, whose binary pins and output key name one release; the keyed shim
outputs, which only that release gets; and the shipped-crate template's worker, which refuses to start on an unkeyed
release. Listing a second release needs keyed outputs for every release in the library and per-release pins in the
qualifier first.

## Check a candidate

Install the candidate and compare its header with the supported release:

```sh
elan toolchain install leanprover/lean4:vX.Y.Z
shasum -a 256 ~/.elan/toolchains/leanprover--lean4---vX.Y.Z/include/lean/lean.h
scripts/check-lean-header.sh <supported-version> X.Y.Z
scripts/check-lean-symbols.sh X.Y.Z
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
- every tracked `lean-toolchain` file (`git ls-files '*lean-toolchain'`), including the shim packages, fixtures,
  `examples/lean-calls-rust` and the shipped-crate template;
- the generated-shim slot `lean-<head>`: the version check and directory in each shim `lakefile.lean`, the check in
  `crates/lean-rs-host-contract/src/lib.rs`, and the tests that name it;
- the SDK worker qualifier: `GENERATED_OUTPUT_KEY` and the binary pins `DARWIN_ARM64_PINS` and `LINUX_X86_64_PINS` in
  `scripts/qualify_metadata.py`, and the qualification fixture under `fixtures/metadata-qualification/`, which writes
  the head's `lean-toolchain` and output key.

Find what remains with `git grep -nF '<old head>'`, leaving `CHANGELOG.md` and dated history. The search misses the
binary pins, which are digests. Keep the committed pins at the head: the sanitizer and compile-fail workflows install
that release without repinning, so a stale pin mixes headers and library paths. `scripts/prerelease.sh` checks that the
head references agree.

## Validate

Select the new toolchain in the current checkout and restore any temporary pin changes after this check.

```sh
cargo nextest run -p lean-rs-abi -p lean-toolchain -p lean-rs-sys
```

`crates/lean-toolchain/tests/version_window.rs` checks the baked fingerprint and the table;
`crates/lean-rs-sys/tests/linkage.rs` is the link-time symbol probe. The metadata tests alone neither load
`libleanshared` nor prove that a symbol exists.

Then run the checks in `AGENTS.md` on the new release. Run `scripts/check_package_docsrs.py` to check both native
examples and the detached host with the same runtime. Pushes, pull requests and release builds test the one release on
Ubuntu and macOS. While the window holds one release, `full_matrix: true` selects the same list.

For a local sweep, `scripts/test-all-toolchains.sh` takes explicit versions or reads the digest manifest. It repins
every tracked `lean-toolchain`, deletes Cargo and Lake outputs, rebuilds the fixtures, runs workspace nextest and
restores the pins; it keeps a snapshot to recover from an interrupted run. It **skips toolchains that are not
installed**, so read its summary: a clean exit does not prove the whole window ran. Install the versions first and use a
throwaway checkout. It does not run the SDK worker qualification that CI and `scripts/prerelease.sh` run.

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
