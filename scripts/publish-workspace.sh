#!/usr/bin/env bash
# Publish both workspaces' crates to crates.io, idempotently, in
# dependency order. Shared by `release.yml` (tag-driven) and `release-recover.yml`
# (manual gap-fill) so the publish algorithm lives here. package_workspaces.py owns
# the verification and upload order.
#
# Why not `cargo publish --workspace`? Its scheduler imposes a single global
# deadline on index propagation: when one crate's upload has not appeared in the
# index within the wait window, the whole plan aborts ("no packages ready to
# publish but N packages remain in plan ... 1 awaiting confirmation"), stranding
# every crate that had not started yet. Re-running then fails outright, because
# the crates that DID upload now collide ("crate <name>@<ver> already exists").
# That all-or-nothing behaviour is why a partial release used to need a separate
# recovery workflow on every run.
#
# This loop has no global deadline. Each crate is published with its own
# `cargo publish -p`, which waits only for ITS OWN upload to land in the index
# before returning; a crate already on crates.io is skipped. So a partial run
# completes cleanly when the job is re-run — no version is burned, no separate
# recovery is required.
#
# Usage: scripts/publish-workspace.sh [--dry-run]
#   Run from the repository root. Every publishable crate must have the same version. crates.io
#   versions are immutable, so this only ever fills gaps, never overwrites.
# Cargo verifies all publishable tarballs together in a temporary registry.
# Unpublished workspace dependencies resolve there. --dry-run stops after
# verification and never needs a publish token.
set -euo pipefail

dry_run=false
case "$#:${1:-}" in
1:--dry-run) dry_run=true ;;
0:) ;;
*)
	echo "usage: $0 [--dry-run]" >&2
	exit 2
	;;
esac

# Rehearse the exact upload order against a private local registry first.
python3 -B scripts/package_workspaces.py
if "$dry_run"; then
	exit 0
fi

version=$(python3 -B -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
publishable=$(PYTHONPATH=scripts python3 -B - <<'PY'
from package_workspaces import ORDER, WORKSPACES
for name in ORDER:
    manifest, = [path for path, members in WORKSPACES.items() if name in members]
    print(name, manifest)
PY
)

echo "Publishing both workspaces at version $version"
published=0
skipped=0
# Keep the remaining upload list out of the commands' standard input.
while read -r c manifest <&3; do
	status=$(curl --silent --show-error --retry 2 --max-time 30 --output /dev/null --write-out '%{http_code}' \
		-H "User-Agent: lean-rs-release (github.com/jcreinhold/lean-rs)" \
		"https://crates.io/api/v1/crates/$c/$version") || {
		echo "Could not check $c@$version on crates.io; no upload attempted for that crate." >&2
		exit 1
	}
	case "$status" in
	200)
		echo "$c@$version is already published; skipping"
		skipped=$((skipped + 1))
		continue
		;;
	404) ;;
	*)
		echo "Unexpected crates.io response HTTP $status for $c@$version; no upload attempted for that crate." >&2
		exit 1
		;;
	esac
	cargo publish --manifest-path "$manifest" --registry crates-io --locked -p "$c"
	published=$((published + 1))
done 3<<<"$publishable"
echo "Publish summary: published=$published skipped=$skipped"
if [ "$published" = "0" ]; then
	echo "Nothing to publish — $version was already complete on crates.io."
fi
