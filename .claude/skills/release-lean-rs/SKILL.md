---
name: release-lean-rs
description: Prepare, verify, publish or recover a release of the five lean-rs binding crates.
---

# Release lean-rs

Release the five binding crates from this repository. The host has its own repository, version, tag and release
workflow. The binding build and CI must work without a host checkout.

| Package | Release responsibility |
| --- | --- |
| `lean-rs-abi` | Supported headers, symbols and static metadata |
| `lean-rs-sys` | Raw bindings and the single `leanshared` link |
| `lean-toolchain` | Discovery, Lake and binding generation |
| `lean-rs-runtime` | Shared runtime, conversions and loading |
| `lean-rs` | Public bindings |

Use CI to publish. Keep release checks on clean sources. Never use `--allow-dirty` to release or publish a version just
to test a consumer. Use the fallback under **Recover a partial upload** only if CI is down.

## Choose the version

Give all five crates and the Lake tag one version. While the crates are 0.x, use a patch if existing supported
callers can rebuild with the matching packages, regenerate bindings and run unchanged. A packaged README change
also needs a release. A break in either direction requires a new minor for all five crates, including
`lean-rs-sys`. Its `links = "leanshared"` prevents mixing incompatible runtimes in one executable.

| Contract | Compatible patch | Breaking minor |
| --- | --- | --- |
| Rust API | Add an opt-in helper | Remove a public path or require another trait method |
| Lean declarations | Accept another input shape | Reject a supported declaration or change its meaning |
| Generated code | Improve diagnostics while emitting the same interface | Rename a generated field or change a handler signature or symbol |
| Ownership | Fix a leak while preserving lifetimes | Change an owned parameter to a borrow or move a visitor to another thread |
| Toolchains | Qualify an additional Lean release | Drop a supported Lean release or raise the minimum Rust version |
| Metadata | Add a field that old readers ignore and new readers can read as absent | Require a new field or reinterpret an existing one |

Record user-visible effects in `CHANGELOG.md` under `## [Unreleased]` and keep the README and
[guide](../../../docs/lean-calls-rust.md) consistent. For a break, show old and new usage, the affected
versions and how to migrate. Update the Lake revision and all Lean-linked Rust dependencies together. Run
`lake update`, refresh `Cargo.lock`, regenerate bindings and rebuild. Show the migrated caller working and
how the old input fails. The
[0.16 migration table](../../../README.md#upgrading-from-016) covers the removal of `host-compat` in 0.17.

## Prepare

Review intentional Rust API changes and update only the affected baselines in the source change as described in
`AGENTS.md`. The four baselines cover the crates other than `lean-rs-abi`. Start from a clean commit containing
the release notes. For a compatible patch, replace `X.Y.Z` with the next patch number and run from the repository root.

```sh
uv run --locked python -B scripts/release.py prepare X.Y.Z
git diff
```

The command checks all four graphs with `cargo metadata --locked` in a temporary source copy under the Cargo
target directory. It compares the pinned public API output against the committed files. Review the
eight changed files. Expect the workspace version and four internal requirements in `Cargo.toml`, README and
guide pins, the release section in `CHANGELOG.md` and the workspace, fuzz and two example lockfiles. The
examples keep their local dependencies and their own package versions. No other dependency should move.
Preparation does not commit, qualify, tag or publish. Run `uv run --locked pytest -q scripts/tests/test_release.py`
to rehearse the edits with simulated Cargo output.

For a breaking minor, make the same edits manually, including the migration notes and exact guide pins.
Move the release notes under `## [X.Y.Z]`. Refresh and review all four lockfiles.

```sh
(
  for manifest in Cargo.toml crates/lean-rs/fuzz/Cargo.toml \
      examples/rust-calls-lean/Cargo.toml examples/lean-calls-rust/Cargo.toml; do
    cargo metadata --manifest-path "$manifest" --format-version 1 >/dev/null || exit 1
  done
)
```

## Qualify the release commit

Follow `AGENTS.md` before committing. Run `scripts/prerelease.sh` on the clean release commit. Verify packaging
and rehearse the upload order.

```sh
uv run --locked python -B scripts/check_package_docsrs.py
scripts/publish-workspace.sh --dry-run
```

For a patch, run the previous release's unchanged applications against the candidate as well as the current
examples and the pinned guide. Require both native directions on each supported platform without a host dependency.
Check ownership changes with lifetime, reference-count and failure cases. Check old and new readers and writers
for metadata changes. For toolchain changes, follow `bump-toolchain` and verify the ABI and both callers on every
claimed release.
Require independent review of new unsafe code.

Check that the packaged docs build with `DOCS_RS=1` and no Lean on `PATH`. The dry run covers just these five
crates. Both commands create and remove a fresh Cargo home under `target/` for package verification, so a second
run at the same version cannot reuse an earlier unpacked candidate.

## Changes that span repositories

When a change affects a consumer, exercise the changed operation against the exact local candidates before pushing or
tagging either change. For the host, run the following from the **host checkout** with this binding checkout at
`../lean-rs`.

```sh
python3 -B scripts/with_bindings.py ../lean-rs -- cargo build --locked
```

Use the same prefix on the affected host checks. The helper compares the bundled interop shims in both repositories and
supplies the candidate archives through a temporary registry while leaving dependencies versioned. Keep the host's
rehearsal outside binding CI. Check that the resolved runtime is unique and `lean-rs-sys` is the only owner of
`leanshared`.

For another consumer, apply `--config "patch.crates-io.lean-rs.path='$sdk/crates/lean-rs'"` to Cargo from that
consumer's checkout, with `sdk` set to this repository's absolute path. Repeat for each affected crate. Check the
resolved sources with `cargo metadata` and exercise the changed operation. Keep local paths and trial lockfiles out of
commits.

Schedule binding publication, consumer adoption and deployment independently. If the host needs the change,
publish the bindings first after matched checks pass. The host can adopt them later by resolving the published
versions from crates.io and running its own release checks. Keep deployments on the last qualified lockfiles,
Lean toolchain, shims and worker until the new set passes together.

## Tag and watch

Use this repository's Release workflow with `dry_run: true` on the proposed release commit. Check the API diff, package
verification and results on both platforms. A dry run uploads nothing. Keep the scoped `CARGO_REGISTRY_TOKEN` in the
repository's Actions secrets.

Report the repository, proposed tag, commit and gate results. Get explicit human confirmation before pushing the tag.
With the checked commit on `main`, verify that `HEAD` names that commit. Replace `X.Y.Z` with the release version.

```sh
git tag -s vX.Y.Z -m "lean-rs vX.Y.Z"
git push origin vX.Y.Z
gh run list --workflow release.yml
```

Use `git tag -a` where signing is unavailable. Follow the matching run with `gh run watch "$run_id"`. The tag must match
the workspace version and the heading in `CHANGELOG.md`. Check that the workflow publishes every crate and creates the
GitHub Release. Check each version on crates.io and docs.rs. A docs.rs failure that requires changed contents needs a
new version. Report the results and restore the `## [Unreleased]` heading. At the same time, advance
`BASELINE` and `BASELINE_COMMIT` in `scripts/check_package_docsrs.py` to the verified tag and its full commit
ID. Both workflows read the tag there. Keep the previous baseline through publication so the patch is
tested against the applications it replaces.

## Recover a partial upload

Check crates.io after an index timeout. The upload may have succeeded. Retry the failed job on the same commit.
`scripts/publish-workspace.sh` skips crate versions already published and resumes in dependency order.

For a publish-only recovery, use the workflow on the original tag. Check the dry run before setting `dry_run=false`.
Recovery relies on the original verification results.

```sh
gh workflow run release-recover.yml --ref vX.Y.Z -f version=X.Y.Z -f dry_run=true
```

If any crate reached crates.io, keep the tag and release commit fixed. Ship changed contents under a new version. If
every upload failed and the GitHub Release is absent, correct the cause and repeat the dry run and both platform checks.
Get confirmation before replacing an unpublished tag. Record both commits and the passing run.

If CI is down, the fallback after the same checks pass locally is `scripts/publish-workspace.sh` from a clean checkout
of the approved commit with a token configured by `cargo login`. It creates no tag or GitHub Release. Record the checks
and upload results before creating the release.
