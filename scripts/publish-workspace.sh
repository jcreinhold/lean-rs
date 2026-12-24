#!/usr/bin/env bash
# Publish this workspace's crates to crates.io, idempotently, in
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
uv run --locked --no-dev --inexact python -B scripts/package_workspaces.py
if [[ ${GITHUB_ACTIONS:-} == true || -n ${EXPECTED_DIGEST:-} ]]; then
	uv run --locked --no-dev --inexact python -B scripts/qualification.py require
fi
if "$dry_run"; then
	exit 0
fi

version=$(cargo metadata --locked --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "lean-rs").version')
publishable=$(uv run --locked --no-dev --inexact python -B -c 'from scripts.package_workspaces import ORDER; print(*ORDER, sep="\n")')

echo "Publishing workspace at version $version"
published=0
skipped=0
# Keep the remaining upload list out of the commands' standard input.
while read -r c <&3; do
	response=$(curl --silent --show-error --retry 2 --max-time 30 --write-out '%{http_code}' \
		-H "User-Agent: lean-rs-release (github.com/jcreinhold/lean-rs)" \
		"https://crates.io/api/v1/crates/$c/$version") || {
		echo "Could not check $c@$version on crates.io; no upload attempted for that crate." >&2
		exit 1
	}
	status=${response: -3}
	case "$status" in
	200)
		checksum=$(jq -er '.version.checksum' <<<"${response%???}")
		if [[ "$checksum" != "$(shasum -a 256 "target/package/$c-$version.crate" | cut -d ' ' -f1)" ]]; then
			echo "$c@$version on crates.io differs from the verified package" >&2
			exit 1
		fi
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
	cargo publish --registry crates-io --locked -p "$c"
	published=$((published + 1))
done 3<<<"$publishable"
echo "Publish summary: published=$published skipped=$skipped"
if [ "$published" = "0" ]; then
	echo "Nothing to publish — $version was already complete on crates.io."
fi
