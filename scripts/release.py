#!/usr/bin/env python3
"""Prepare the next compatible patch for review. Qualification and publication are separate."""

import argparse
import difflib
import json
import os
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path
from typing import TypedDict

if __package__:
    from .package_workspaces import BINDINGS, ROOT
else:
    from package_workspaces import BINDINGS, ROOT


LOCKS = (
    "Cargo.lock",
    "crates/lean-rs/fuzz/Cargo.lock",
    "examples/rust-calls-lean/Cargo.lock",
    "examples/lean-calls-rust/Cargo.lock",
)
GUIDE = "docs/lean-calls-rust.md"
PINS = {
    "README.md": ("from the same {} release", "`v{}` Lake tag"),
    GUIDE: (
        "Lake package and Rust crates to {}",
        'git = "https://github.com/jcreinhold/lean-rs.git"\nrev = "v{}"',
        'lean-rs = {{ version = "={}"',
        'lean-rs-sys = "={}"',
        "Use the {}\nLake package",
    ),
}


def pin(text: str, path: str, template: str, old: str, new: str) -> str:
    """Replace one known pin, refusing missing or ambiguous matches."""
    before = template.format(old)
    if text.count(before) != 1:
        raise ValueError(f"{path}: expected exactly one {before!r}")
    return text.replace(before, template.format(new))


def release_notes(text: str, old: str, new: str) -> str:
    """Promote the pending notes and pin their links without touching earlier releases."""
    headings = list(re.finditer(r"^## \[([^\]\n]+)\].*$", text, re.M))
    versions = [h[1] for h in headings]
    if (
        versions[:2] != ["Unreleased", old]
        or headings[0][0] != "## [Unreleased]"
        or versions.count("Unreleased") != 1
        or versions.count(old) != 1
        or new in versions
    ):
        raise ValueError(f"CHANGELOG.md: expected [Unreleased] followed by [{old}] and no [{new}]")
    notes = text[headings[0].end() : headings[1].start()]
    if not any(line.strip() and not line.startswith("#") for line in notes.splitlines()):
        raise ValueError("CHANGELOG.md: add release notes under [Unreleased] first")
    # The release workflow copies this section verbatim to GitHub.
    url = f"https://github.com/jcreinhold/lean-rs/blob/v{new}/"
    notes = re.sub(r"\]\((?=docs/|examples/|crates/|README\.md)", f"]({url}", notes)
    return text[: headings[0].start()] + f"## [{new}]" + notes + text[headings[1].start() :]


def _workspace_patch(manifest: str, new: str) -> tuple[str, str]:
    """Return the old version and the manifest with all four internal requirements advanced."""
    workspace = tomllib.loads(manifest)["workspace"]
    old: str = workspace["package"]["version"]
    major, minor, patch = map(int, old.split("."))
    expected = f"{major}.{minor}.{patch + 1}"
    if new != expected:
        raise ValueError(f"expected the next patch {expected}, got {new}")
    if sorted(workspace["members"]) != sorted(f"crates/{name}" for name in BINDINGS):
        raise ValueError("Cargo.toml: expected the five binding crates")

    manifest = pin(manifest, "Cargo.toml", '\nversion = "{}"\n', old, new)
    for name in BINDINGS:
        if name == "lean-rs":
            continue
        dep = workspace["dependencies"].get(name)
        if not isinstance(dep, dict) or dep.get("path") != f"crates/{name}" or dep.get("version") != old:
            raise ValueError(f"Cargo.toml: expected {name} from crates/{name} at {old}")
        pattern = f'path = "crates/{name}", version = "{{}}"'
        manifest = pin(manifest, "Cargo.toml", pattern, old, new)
    return old, manifest


def edits(root: Path, new: str) -> dict[str, str]:
    """Compute all release file contents before writing anything."""

    def read(name: str) -> str:
        path = root / name
        if path.is_symlink():
            raise ValueError(f"{name}: expected a regular file")
        return path.read_text(encoding="utf-8")

    old, manifest = _workspace_patch(read("Cargo.toml"), new)
    files = {"Cargo.toml": manifest, "CHANGELOG.md": release_notes(read("CHANGELOG.md"), old, new)}
    for path, pins in PINS.items():
        contents = read(path)
        for template in pins:
            contents = pin(contents, path, template, old, new)
        files[path] = contents
    for path in LOCKS:
        contents = read(path)
        for name in BINDINGS:
            pattern = f'[[package]]\nname = "{name}"\nversion = "{{}}"'
            contents = pin(contents, path, pattern, old, new)
        files[path] = contents
    return files


class _LockedPackage(TypedDict):
    name: str
    version: str
    source: str | None
    manifest_path: str


def _cargo(candidate: Path, *args: str) -> bytes:
    """Keep Cargo output in the shared target directory containing the source copy."""
    return subprocess.check_output(
        ["cargo", *args],
        cwd=candidate,
        env={**os.environ, "CARGO_TARGET_DIR": str(candidate.parent), "CARGO_INCREMENTAL": "0"},
    )


def check_candidate(candidate: Path, version: str) -> None:
    """Check the locked graphs and compare generated APIs with the reviewed snapshots."""
    for lock in LOCKS:
        manifest = Path(lock).with_name("Cargo.toml")
        metadata = _cargo(candidate, "metadata", "--locked", "--format-version", "1", "--manifest-path", str(manifest))
        packages: list[_LockedPackage] = json.loads(metadata)["packages"]
        bindings = [p for p in packages if p["name"] in BINDINGS]
        if sorted(p["name"] for p in bindings) != sorted(BINDINGS):
            raise ValueError(f"{lock}: expected one copy of each binding crate")
        for package in bindings:
            name = package["name"]
            local = candidate / "crates" / name / "Cargo.toml"
            if package["source"] or package["version"] != version or Path(package["manifest_path"]) != local:
                raise ValueError(f"{lock}: expected local {name} {version}")

    # Match the pinned public API check in scripts/prerelease.sh. Never refresh baselines here.
    nightly = "+nightly-2026-06-18"
    if _cargo(candidate, nightly, "public-api", "--version").split()[1:2] != [b"0.52.0"]:
        raise ValueError("expected cargo-public-api 0.52.0")
    for name in BINDINGS:
        if name == "lean-rs-abi":
            continue
        baseline = candidate / "docs/api-review" / f"{name}-public.txt"
        if baseline.read_bytes() != _cargo(candidate, nightly, "public-api", "--simplified", "-p", name):
            raise ValueError(f"public API drift for {name}: review the change before preparing a patch")


def clean_revision(root: Path) -> str:
    """Identify the source revision only when tracked and untracked files are clean."""
    if subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=all"], cwd=root):
        raise ValueError("release preparation needs a clean checkout, including untracked files")
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()


def prepare(root: Path, version: str) -> None:
    """Check a disposable source copy, then apply one patch to the unchanged checkout."""
    revision = clean_revision(root)
    target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target")).resolve()
    target.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="release-") as tmp:
        candidate = Path(tmp)
        subprocess.run(["git", "checkout-index", "--all", f"--prefix={tmp}/"], cwd=root, check=True)
        patch: list[str] = []
        for name, contents in edits(candidate, version).items():
            path = candidate / name
            original = path.read_text(encoding="utf-8")
            patch.extend(
                difflib.unified_diff(original.splitlines(True), contents.splitlines(True), f"a/{name}", f"b/{name}")
            )
            path.write_text(contents, encoding="utf-8")
        check_candidate(candidate, version)

    # Apply one patch only after every check succeeds. Never reset someone else's edits.
    if clean_revision(root) != revision:
        raise ValueError("HEAD changed during release preparation")
    subprocess.run(["git", "apply", "-"], cwd=root, input="".join(patch), text=True, check=True)


def main() -> None:
    """Parse the prepare command and report failures without a traceback."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["prepare"])
    parser.add_argument("version", metavar="X.Y.Z")
    args = parser.parse_args()
    try:
        prepare(ROOT, args.version)
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"release preparation failed: {error}\n")
    print(f"Prepared {args.version} for review. Run git diff, then qualify the release separately.")


if __name__ == "__main__":
    main()
