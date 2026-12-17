---
name: bump-toolchain
description: Change the binding crates' supported Lean release. Review the ABI, symbols, pins and examples.
---

# Change the Lean release supported by lean-rs

`SUPPORTED_TOOLCHAINS` in `crates/lean-rs-abi/src/supported.rs` lists the supported releases and their `lean.h` digests.
The list has one entry, so a bump replaces the current release. Work from this repository's root. The binding checks
stand alone. The prover host qualifies its own shims and worker binaries separately.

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

- The header script compares struct declarations. Check sizes, alignment and offsets separately against the mirrors in
  `crates/lean-rs-sys/src/repr.rs` and the layout constants in `crates/lean-rs-abi/src/consts.rs`.
- Also review changed inline reference-count helpers and ownership conventions even if the layout stayed the same.
- A matching digest means the header did not change, but still run the symbol check against its library. Empty output
  means it found every required symbol.
- Stop on an unexplained change in layout, calling convention or symbols. Each supported release must export every
  `REQUIRED_SYMBOLS` entry. Do not hide a failure behind version-specific wrappers or exceptions.

## Update the records

1. Replace the version in `SUPPORTED_TOOLCHAINS` after the ABI review. Update the digest if the header changed. Describe
   any header changes beside the entry. Mirror the version and digest in `crates/lean-rs-sys/digests/manifest.json`.
2. List tracked pins with `git ls-files '*lean-toolchain'`. Move the root, bundled interop shim, fixtures and
   `examples/lean-calls-rust` to the same named release. Check the version test and generated output directory in
   `crates/lean-rs/shims/lean-rs-interop-shims/lakefile.lean`. Update the related keyed output tests in
   `crates/lean-toolchain/src/build_helpers.rs`.
3. Update both lists in `jobs.check.strategy.matrix.lean_version` and the version conditions in
   `.github/workflows/ci.yml`. Update the release test matrix and `LEAN_VERSION_HEAD` in `release.yml`,
   `release-recover.yml`, `sanitizer.yml` and `compile-fail.yml`. Check the default in `scripts/prerelease.sh`, its
   Docker image and the examples in `scripts/test-all-toolchains.sh`.
4. Update the version matrix in `README.md` and review remaining references with `git grep -nF "$current"`. Keep dated
   history and earlier changelog entries intact. Explain in `CHANGELOG.md` why the old release left. Dropping working
   support requires a new minor version while the crates are 0.x. Correcting a claim that never held is a patch change.

## Validate

Select the installed candidate and run the ABI checks from the binding root.

```sh
LEAN_SYSROOT=$(scripts/lean-release-prefix.sh "$candidate")
export LEAN_SYSROOT
cargo nextest run -p lean-rs-abi -p lean-toolchain -p lean-rs-sys
```

`crates/lean-toolchain/tests/version_window.rs` checks the baked fingerprint against the table.
`crates/lean-rs-sys/tests/linkage.rs` checks that the symbols resolve when linking against Lean. Inspect failures in
layout, calling convention or symbol availability before accepting a new digest.

Run the checks in `AGENTS.md` and `scripts/prerelease.sh` on the candidate. Confirm that
`python3 -B scripts/check_package_docsrs.py` exercises both native examples from the binding archives. The Rust program
loads a Lean library. The Lean program calls Rust from a native executable. Test the release on Linux x86-64 and macOS
arm64.

For a local sweep, `scripts/test-all-toolchains.sh` takes explicit versions or reads the digest manifest. It runs
`scripts/prerelease.sh --quick` for installed releases. Check the skipped list before reporting coverage. Run no
concurrent build or clean during either check.

If a change spans the host and binding repositories, follow the matched-source procedure in `release-lean-rs` before
either push. The host owns its release decision. Record the header digest, header and inline review, symbol result and
tested versions and platforms in the commit message.

## Failures

| Failure | Next step |
| --- | --- |
| A new release fails where the current one passes | Reduce the failure; report a regression upstream or leave the release unsupported. |
| Lake artifact names or initializer symbols changed | Extend the loader or build probe to the new shape, and keep the tests for supported releases. |
| Header layout or ownership and return conventions changed | Settle the ABI design before you change digests or mirrors. |
