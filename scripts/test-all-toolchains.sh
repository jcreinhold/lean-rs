#!/usr/bin/env bash
# Run the quick prerelease checks for each installed release in the
# supported window, or just the versions named on the command line.
#
# Usage:
#   scripts/test-all-toolchains.sh
#   scripts/test-all-toolchains.sh 4.37.0
#   scripts/test-all-toolchains.sh -h
#
# The prerelease script owns the pins, fixtures and worker qualification.
# Its workspace-tests step selects Cargo.toml and host/Cargo.toml in turn.
# Run from a checkout with committed fixture sources and no concurrent
# builds or cleans. The exit code counts failed versions. Missing releases
# are listed separately and skipped.

set -euo pipefail

case "${1:-}" in
-h | --help)
	sed -n '2,/^$/p' "$0" | sed 's/^# \{0,1\}//'
	exit 0
	;;
esac

cd "$(dirname "${BASH_SOURCE[0]}")/.."
manifest=crates/lean-rs-sys/digests/manifest.json

list_manifest_versions() {
	if command -v jq >/dev/null 2>&1; then
		jq -r '.entries[].versions[]' "$manifest"
	else
		python3 -B - "$manifest" <<'PY'
import json, sys
with open(sys.argv[1]) as f:
    for entry in json.load(f)["entries"]:
        for version in entry["versions"]:
            print(version)
PY
	fi
}

if [[ $# == 0 ]]; then
	versions=$(list_manifest_versions)
	while IFS= read -r version; do
		[[ -z "$version" ]] || set -- "$@" "$version"
	done <<<"$versions"
	if [[ $# == 0 ]]; then
		echo "No Lean releases in $manifest" >&2
		exit 1
	fi
fi

trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

failed=()
passed=()
skipped=()
for version in "$@"; do
	printf '\n=== Lean %s ===\n' "$version"
	if scripts/lean-release-prefix.sh "$version" >/dev/null; then
		if scripts/prerelease.sh --quick --lean-version "$version"; then
			passed+=("$version")
		else
			failed+=("$version")
		fi
	elif [[ $? == 3 ]]; then
		printf 'SKIPPED (install with: elan toolchain install leanprover/lean4:v%s)\n' "$version"
		skipped+=("$version")
	else
		failed+=("$version")
	fi
done

echo
echo '====== Summary ======'
printf 'passed: %s\n' "${passed[*]:-<none>}"
printf 'skipped: %s\n' "${skipped[*]:-<none>}"
printf 'failed: %s\n' "${failed[*]:-<none>}"

exit "${#failed[@]}"
