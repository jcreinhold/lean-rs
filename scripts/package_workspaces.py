#!/usr/bin/env python3
"""Package the two workspaces against the exact archives we intend to publish."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
BINDINGS = ["lean-rs-abi", "lean-rs-sys", "lean-toolchain", "lean-rs-runtime", "lean-rs"]
HOST = [
    "lean-rs-host-contract",
    "lean-rs-host-native",
    "lean-rs-host",
    "lean-rs-worker-protocol",
    "lean-rs-worker-parent",
    "lean-rs-worker-child",
]
WORKSPACES = {"Cargo.toml": BINDINGS, "host/Cargo.toml": HOST}
# Compatibility exports interleave the two workspaces until the next breaking release.
ORDER = [
    "lean-rs-abi",
    "lean-rs-sys",
    "lean-rs-host-contract",
    "lean-toolchain",
    "lean-rs-runtime",
    "lean-rs-host-native",
    "lean-rs",
    "lean-rs-host",
    "lean-rs-worker-protocol",
    "lean-rs-worker-parent",
    "lean-rs-worker-child",
]


def metadata(manifest, *, env=None, locked=True, defaults=True):
    return json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--manifest-path", manifest,
        *(["--locked"] if locked else []),
        *([] if defaults else ["--no-default-features"]),
    ], cwd=ROOT, env=env))


def index_entry(registry, pkg, archive, checksum):
    """Write a Cargo v2 local-registry entry from the resolved package metadata."""
    name = pkg["name"].lower()
    if len(name) < 3:
        prefix = str(len(name))
    elif len(name) == 3:
        prefix = f"3/{name[0]}"
    else:
        prefix = f"{name[:2]}/{name[2:4]}"
    entry = registry / "index" / prefix / name
    entry.parent.mkdir(parents=True, exist_ok=True)
    deps = [
        {
            "name": dep["rename"] or dep["name"],
            "package": dep["name"] if dep["rename"] else None,
            "req": dep["req"],
            "kind": dep["kind"] or "normal",
            "target": dep["target"],
            "features": dep["features"],
            "optional": dep["optional"],
            "default_features": dep["uses_default_features"],
        }
        for dep in pkg["dependencies"]
    ]
    record = {
        "name": pkg["name"], "vers": pkg["version"], "deps": deps,
        "cksum": checksum, "links": pkg["links"], "rust_version": pkg["rust_version"],
        "features": {}, "features2": pkg["features"], "v": 2, "yanked": False,
    }
    with entry.open("a") as out:
        print(json.dumps(record), file=out)
    (registry / archive.name).symlink_to(archive.resolve(strict=True))


def prepare_registry(registry, graphs):
    """Mirror only locked third-party releases. Never fall back to an older published SDK."""
    owners = {}
    packages = {}
    for manifest, expected in WORKSPACES.items():
        graph = graphs[manifest]
        lock = tomllib.loads((ROOT / manifest).with_name("Cargo.lock").read_text())
        version = tomllib.loads((ROOT / manifest).read_text())["workspace"]["package"]["version"]
        checksums = {(p["name"], p["version"]): p["checksum"] for p in lock["package"] if "checksum" in p}
        members = {p["name"]: p for p in graph["packages"] if p["id"] in graph["workspace_members"]}
        if set(members) != set(expected) | ({"lean-rs-profiling"} if expected == HOST else set()):
            raise SystemExit(f"Unexpected members of {manifest}: {sorted(members)}")
        if "lean-rs-profiling" in members and members["lean-rs-profiling"]["publish"] != []:
            raise SystemExit("Profiling is a private tool")
        for name in expected:
            pkg = members[name]
            if pkg["publish"] == [] or name in owners or pkg["version"] != version:
                raise SystemExit(f"Expected one publishable owner of {name}")
            owners[name] = manifest
            packages[name] = pkg
        for pkg in graph["packages"]:
            if pkg["source"] is None:
                continue
            if pkg["name"] in BINDINGS + HOST:
                raise SystemExit(f"Unexpected registry fallback: {pkg['id']}")
            # cargo metadata fetched this precise archive into the user's cache.
            src = Path(pkg["manifest_path"]).parents[1]
            archive = src.parents[1] / "cache" / src.name / f"{pkg['name']}-{pkg['version']}.crate"
            if not (registry / archive.name).exists():
                index_entry(registry, pkg, archive, checksums[pkg["name"], pkg["version"]])
    if sorted(ORDER) != sorted(owners) or len({p["version"] for p in packages.values()}) != 1:
        raise SystemExit("Release order or workspace versions disagree")
    return owners, packages


def check_detached(manifest, registry, env):
    """Build and repackage just one workspace with the other supplied by the registry."""
    group = WORKSPACES[manifest]
    files = [manifest, str(Path(manifest).with_name("Cargo.lock")), "lean-toolchain",
             "LICENSE-APACHE", "LICENSE-MIT", *("crates/" + name for name in group)]
    if group == HOST:
        files.append("profiling")
    with tempfile.TemporaryDirectory(dir=registry.parent, prefix="source-") as tmp:
        root = Path(tmp)
        paths = subprocess.check_output(["git", "ls-files", "-z", "--", *files], cwd=ROOT)
        for path in os.fsdecode(paths).split("\0"):
            if path:
                (root / path).parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(ROOT / path, root / path)

        # Cargo keeps the version and removes the development path when publishing.
        # Do the same for cross-workspace dependencies only, before loading any members.
        workspace = root / manifest
        source = workspace.read_text()
        deps = tomllib.loads(source)["workspace"]["dependencies"]
        for name, spec in deps.items():
            if name in ORDER and name not in group:
                source = source.replace(f'path = "{spec["path"]}", ', "")
        if group == BINDINGS:
            # Compatibility packages refer back to the same binding crates.
            source += "\n[patch.crates-io]\n"
            for name in ["lean-rs-runtime", "lean-toolchain", "lean-rs-abi"]:
                source += f'{name} = {{ path = "crates/{name}" }}\n'
        workspace.write_text(source)
        # The path -> registry change adds sources and checksums to this temporary lock.
        graph = metadata(workspace, env=env, locked=False)
        members = set(graph["workspace_members"])
        external = set()
        for pkg in graph["packages"]:
            if pkg["id"] in members:
                if not Path(pkg["manifest_path"]).is_relative_to(root):
                    raise SystemExit(f"Workspace escaped its source tree: {pkg['id']}")
            elif not pkg["source"] or not Path(pkg["manifest_path"]).is_relative_to(Path(env["CARGO_HOME"]) / "registry"):
                raise SystemExit(f"Unexpected dependency outside the registry: {pkg['id']}")
            elif pkg["name"] in ORDER:
                external.add(pkg["name"])
        expected = set(BINDINGS) if group == HOST else {"lean-rs-host-contract", "lean-rs-host-native"}
        if external != expected:
            raise SystemExit(f"Unexpected cross-workspace dependencies in {manifest}: {external}")
        args = ["--manifest-path", str(workspace), "--locked"]
        subprocess.run(["cargo", "build", *args, "--workspace"], cwd=root, env=env, check=True)
        if group == BINDINGS:
            direct = metadata(workspace, env=env, defaults=False)
            if any(p["name"] in HOST for p in direct["packages"]):
                raise SystemExit("Direct bindings pulled in a host package")
            subprocess.run(["cargo", "build", *args, "--workspace", "--no-default-features"],
                           cwd=root, env=env, check=True)
        selected = [arg for name in group for arg in ("-p", name)]
        subprocess.run(["cargo", "package", *args, *selected, "--registry", "crates-io"],
                       cwd=root, env=env, check=True)
        print(f"Built and packaged {manifest} with only {sorted(external)} from the other workspace", flush=True)


def package_workspaces(allow_dirty=False):
    graphs = {manifest: metadata(manifest) for manifest in WORKSPACES}
    targets = {Path(graph["target_directory"]) for graph in graphs.values()}
    if len(targets) != 1:
        raise SystemExit("Use a shared CARGO_TARGET_DIR for both workspaces")
    target = targets.pop()
    target.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="package-registry-") as tmp:
        home = Path(tmp)
        registry = home / "registry-source"
        owners, packages = prepare_registry(registry, graphs)
        (home / "config.toml").write_text(
            '[source.crates-io]\nreplace-with = "candidate"\n'
            f'[source.candidate]\nlocal-registry = {json.dumps(str(registry))}\n'
        )
        env = dict(os.environ, CARGO_HOME=tmp, CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(target))
        for name in ORDER:
            pkg = packages[name]
            command = [
                "cargo", "package", "--registry", "crates-io", "--locked",
                "--manifest-path", owners[name], "-p", name,
            ]
            if allow_dirty:
                command.append("--allow-dirty")
            result = subprocess.run(command, cwd=ROOT, env=env, stderr=subprocess.PIPE, text=True)
            if result.returncode or "warning:" in result.stderr:
                raise SystemExit(result.stderr)
            archive = target / "package" / f"{name}-{pkg['version']}.crate"
            # Each detached package run writes to target/package again.
            immutable = home / archive.name
            shutil.copyfile(archive, immutable)
            index_entry(registry, pkg, immutable, hashlib.sha256(immutable.read_bytes()).hexdigest())
            print(f"Verified {archive.name} from {owners[name]}", flush=True)
        for manifest in WORKSPACES:
            check_detached(manifest, registry, env)
        for name in ORDER:
            archive = f"{name}-{packages[name]['version']}.crate"
            shutil.copyfile(home / archive, target / "package" / archive)
        return target / "package"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--allow-dirty", action="store_true")
    args = parser.parse_args()
    package_workspaces(args.allow_dirty)
