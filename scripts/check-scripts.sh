#!/usr/bin/env bash
# Run the same script checks locally, in CI and before a release.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

uv run --locked ruff format --check
uv run --locked ruff check
uv run --locked ty check
uv run --locked pytest -q

# Include hidden hooks and new scripts in the checkout, excluding build output.
scripts=()
while IFS= read -r -d '' path; do
	[[ -f $path ]] && scripts+=("$path")
done < <(git ls-files --cached --others --exclude-standard -z -- '*.sh')
shellcheck "${scripts[@]}"
shfmt -d "${scripts[@]}"
