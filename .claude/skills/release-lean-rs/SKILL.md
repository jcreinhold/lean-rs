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

## Prepare

1. Choose one `X.Y.Z` for the five crates. While the crates are 0.x, bump the minor version for breaking changes and the
   patch version otherwise. A packaged README change also needs a release.
2. The first independent release is 0.17.0. Both `lean-rs` and `lean-toolchain` drop their `host-compat` exports.
   Include migration notes in the changelog. Move `lean-rs-sys` to the new minor too. Its `links = "leanshared"`
   prevents combining the old runtime initialization path with the new one in one binary.
3. Update `[workspace.package].version` and the internal path dependency versions in the root `Cargo.toml`. Check the
   version requirements in README examples. Move the release notes in `CHANGELOG.md` under `## [X.Y.Z]`.
4. Refresh and review the workspace, fuzz and example lockfiles from the repository root.

   ```sh
   (
     for manifest in Cargo.toml crates/lean-rs/fuzz/Cargo.toml \
         examples/rust-calls-lean/Cargo.toml examples/lean-calls-rust/Cargo.toml; do
       cargo metadata --manifest-path "$manifest" --format-version 1 >/dev/null || exit 1
     done
   )
   ```

5. Review intentional public API changes and refresh the affected files as described in `AGENTS.md`. The four baselines
   cover the binding crates other than `lean-rs-abi`.
6. Follow `AGENTS.md` and run `scripts/prerelease.sh` on the clean release commit. Verify packaging and rehearse the
   upload order.

   ```sh
   uv run --locked python -B scripts/check_package_docsrs.py
   scripts/publish-workspace.sh --dry-run
   ```

   Check that the packaged bindings run both native examples without a host dependency, and that their docs build
   with `DOCS_RS=1` and no Lean on `PATH`. The dry run covers just these five crates. Both commands create and
   remove a fresh Cargo home under `target/` for package verification, so a second run at the same version
   cannot reuse an earlier unpacked candidate.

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

If the host requires new binding releases, publish the bindings first after the agreed checks pass. The host then
resolves those versions from crates.io and runs its own release checks. Binding-only changes can ship independently.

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
new version. Report the results and restore the `## [Unreleased]` heading.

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
