# Qualify consumers before release

Run this outside binding CI, before pushing or tagging a change that affects a consumer. Start from
clean commits in both repositories. From the binding root, build the five archives once and pass
the path to a consumer checkout and its own command. Choose a test that exercises the changed operation.

```sh
uv run --locked python -B scripts/package_workspaces.py
uv run --locked python -B scripts/check_downstream.py "$consumer" -- cargo test --locked --workspace
```

The helper reads `package/` in the Cargo target directory. Use `--archives DIR` before the checkout
path to select another verified batch. It prints both commits and the SHA-256 of each archive.
Every archive must identify the expected crate, version and source directory at the clean binding commit.

The helper copies the consumer's tracked files into `target/`. It adjusts binding pins and the root
`Cargo.lock` in that copy and supplies path overrides for just the bindings in the lockfile.
`cargo metadata --locked --all-features` must resolve each binding once from its archive. Native
applications must have one runtime and only `lean-rs-sys` may own `leanshared`. Toolchain-only
consumers need neither. Unrelated dependency updates fail the locked check. The temporary copy is
removed on success or failure. The command shares the Cargo target directory.

For the full set, pass all consumer checkout paths as positional arguments to a shell function.
Run any additional consumer-specific tests with the same helper and archive batch.

```sh
qualify_consumers() {
    for consumer in "$@"; do
        uv run --locked python -B scripts/check_downstream.py "$consumer" -- cargo test --locked --workspace || return 1
    done
}
qualify_consumers "$first_checkout" "$second_checkout"
```

Keep consumer-specific fixture and shim checks in their own release procedures. Consumers can
adopt a published version on their own schedule after qualification.
