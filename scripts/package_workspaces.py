#!/usr/bin/env python3
"""Verify this repository's complete release using Cargo's workspace registry."""

import argparse
import json
import os
import subprocess
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BINDINGS = ["lean-rs-abi", "lean-rs-sys", "lean-toolchain", "lean-rs-runtime", "lean-rs"]
ORDER = BINDINGS


def _check_workspace(version: str) -> Path:
    """Validate the dependency order and native package boundary before staging."""
    graph = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT))
    members = {p["name"]: p for p in graph["packages"] if p["id"] in graph["workspace_members"]}
    if {name for name, p in members.items() if p["publish"] != []} != set(ORDER):
        raise SystemExit("Release order must cover exactly the publishable workspace members")
    seen = set()
    for name in ORDER:
        pkg = members[name]
        if pkg["version"] != version:
            raise SystemExit(f"Unexpected release version for {name}")
        for dep in pkg["dependencies"]:
            if dep["name"] in ORDER and dep["name"] not in seen and dep["kind"] != "dev":
                raise SystemExit(f"Publish {dep['name']} before {name}")
            if dep["name"].startswith(("lean-rs-host", "lean-rs-worker")):
                raise SystemExit(f"Host dependency in {name}: {dep['name']}")
        seen.add(name)
    for pkg in graph["packages"]:
        if pkg["id"] not in graph["workspace_members"] and not pkg["source"]:
            raise SystemExit(f"Path dependency outside the workspace: {pkg['id']}")

    return Path(graph["target_directory"])


def package_workspaces(allow_dirty: bool = False, *, verify: bool = True) -> Path:
    """Package all archives together. Only the release input comparison skips compiling them."""
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    target = _check_workspace(version)
    target.mkdir(exist_ok=True, parents=True)
    # Never reuse previously unpacked candidates with this version. Share only
    # the crates.io download cache, or inherit the rehearsal's local registry.
    with tempfile.TemporaryDirectory(dir=target, prefix="package-home-") as tmp:
        home = Path(tmp)
        original = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
        (home / "registry").mkdir()
        for name in ("cache", "index"):
            source = original / "registry" / name
            if source.is_dir():
                (home / "registry" / name).symlink_to(source)
        command = ["cargo", "package", "--registry", "crates-io", "--locked", "--workspace"]
        if not verify:
            command.append("--no-verify")
        if allow_dirty:
            command.append("--allow-dirty")
        result = subprocess.run(
            command, cwd=ROOT, env=dict(os.environ, CARGO_HOME=tmp), stderr=subprocess.PIPE, text=True
        )
        if result.returncode or "warning:" in result.stderr:
            raise SystemExit(result.stderr)
    for name in ORDER:
        archive = target / "package" / f"{name}-{version}.crate"
        if not archive.is_file():
            raise SystemExit(f"Missing package: {archive}")
        print(f"Verified {archive.name}", flush=True)
    return target / "package"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--allow-dirty", action="store_true")
    args = parser.parse_args()
    package_workspaces(args.allow_dirty)
