#!/usr/bin/env python3
"""Run a consumer command against the five binding archives from this clean commit."""

import argparse
import hashlib
import io
import json
import os
import re
import shlex
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path
from typing import TypedDict

if __package__:
    from .package_workspaces import BINDINGS, ROOT
    from .release import clean_revision
else:
    from package_workspaces import BINDINGS, ROOT
    from release import clean_revision


def _unpack(archives: Path, destination: Path, version: str, revision: str) -> dict[str, Path]:
    """Validate every archive, including crates a particular consumer does not use."""
    candidates = {}
    for name in BINDINGS:
        stem = f"{name}-{version}"
        data = (archives / f"{stem}.crate").read_bytes()
        with tarfile.open(fileobj=io.BytesIO(data)) as tar:
            tar.extractall(destination / name, filter="data")
        crate = destination / name / stem
        package = tomllib.loads((crate / "Cargo.toml").read_text())["package"]
        vcs = json.loads((crate / ".cargo_vcs_info.json").read_bytes())
        if (package["name"], package["version"]) != (name, version):
            raise ValueError(f"{stem}.crate: wrong package name or version")
        if vcs["git"]["sha1"] != revision or vcs["git"].get("dirty") or vcs["path_in_vcs"] != f"crates/{name}":
            raise ValueError(f"{stem}.crate: expected clean crates/{name} at {revision}")
        candidates[name] = crate
        print(f"{stem}.crate sha256 {hashlib.sha256(data).hexdigest()}", flush=True)
    return candidates


def _pin_lock(path: Path, version: str) -> dict[str, str]:
    """Convert only locked binding entries to path packages, keeping all dependency edges."""
    text = path.read_text()
    previous = {}
    for package in tomllib.loads(text)["package"]:
        name = package["name"]
        if name not in BINDINGS:
            continue
        if name in previous or not package.get("source", "").startswith("registry+"):
            raise ValueError(f"expected one registry entry for {name} in Cargo.lock")
        previous[name] = package["version"]
        header = f'[[package]]\nname = "{name}"\n'
        old = (
            header + f'version = "{package["version"]}"\n'
            f'source = "{package["source"]}"\nchecksum = "{package["checksum"]}"\n'
        )
        if text.count(old) != 1:
            raise ValueError(f"unexpected Cargo.lock entry for {name}")
        text = text.replace(old, header + f'version = "{version}"\n')
    if not previous:
        raise ValueError("no binding dependencies in Cargo.lock")
    path.write_text(text)
    return previous


def _pin_manifest(path: Path, previous: dict[str, str], version: str) -> None:
    """Change simple and inline version pins only in Cargo dependency tables."""
    original = text = path.read_text()
    manifest = tomllib.loads(text)
    for table in (manifest, manifest.get("workspace", {}), *manifest.get("target", {}).values()):
        for kind in ("dependencies", "build-dependencies", "dev-dependencies"):
            deps = table.get(kind, {})
            for key, dep in deps.items():
                name = dep.get("package", key) if isinstance(dep, dict) else key
                if name not in previous:
                    continue
                pin = dep.get("version") if isinstance(dep, dict) else dep
                if pin not in (previous[name], "=" + previous[name]):
                    continue
                new = f"={version}" if pin.startswith("=") else version
                if isinstance(dep, dict):
                    dep["version"] = new
                else:
                    deps[key] = new
                # Preserve Cargo formatting. Reparse below to rule out edits elsewhere.
                prefix = rf"""^([ \t]*{re.escape(key)}[ \t]*=[ \t]*(?:\{{[^}}\n]*?\bversion[ \t]*=[ \t]*)?["'])"""
                text = re.sub(prefix + re.escape(pin) + r"""(?=["'])""", rf"\g<1>{new}", text, flags=re.M)
    if tomllib.loads(text) != manifest:
        raise ValueError(f"{path}: could not isolate the binding pins")
    if text != original:
        path.write_text(text)


class _Package(TypedDict):
    name: str
    version: str
    source: str | None
    manifest_path: str
    links: str | None


def _check_graph(packages: list[_Package], selected: dict[str, Path], version: str) -> None:
    """Require every selected package exactly once, with the expected native link owner."""
    bindings = [p for p in packages if p["name"] in BINDINGS]
    if sorted(p["name"] for p in bindings) != sorted(selected):
        raise ValueError("missing, duplicate or unexpected binding in Cargo metadata")
    for package in bindings:
        name = package["name"]
        manifest = selected[name] / "Cargo.toml"
        if package["source"] is not None or package["version"] != version or Path(package["manifest_path"]) != manifest:
            actual = package["source"] or package["manifest_path"]
            raise ValueError(f"expected {name} {version} from {manifest}, got {package['version']} from {actual}")
    if "lean-rs" in selected and "lean-rs-runtime" not in selected:
        raise ValueError("lean-rs requires one lean-rs-runtime")
    owners = [p["name"] for p in packages if p["links"] == "leanshared"]
    native = "lean-rs-runtime" in selected or "lean-rs-sys" in selected
    if owners != (["lean-rs-sys"] if native else []):
        raise ValueError(f"unexpected leanshared owners: {owners}")


def _select(source: Path, candidates: dict[str, Path], version: str) -> dict[str, Path]:
    """Keep overrides above the snapshot so its own Cargo configuration remains intact."""
    previous = _pin_lock(source / "Cargo.lock", version)
    manifest = source / "Cargo.toml"
    members = tomllib.loads(manifest.read_text()).get("workspace", {}).get("members", [])
    _pin_manifest(manifest, previous, version)
    for member in members:
        for path in source.glob(f"{member}/Cargo.toml"):
            if not path.resolve().is_relative_to(source):
                raise ValueError(f"workspace member outside the consumer: {member}")
            _pin_manifest(path, previous, version)

    selected = {name: candidates[name] for name in previous}
    root = source.parent
    (root / ".cargo").mkdir()
    (root / ".cargo/config.toml").write_text(
        "[patch.crates-io]\n"
        + "".join(f'{name} = {{ path = "{path.relative_to(root)}" }}\n' for name, path in selected.items())
    )
    return selected


def qualify(consumer: Path, archives: Path, command: list[str]) -> None:
    """Check one clean consumer in a disposable copy and run its own acceptance command."""
    revision = clean_revision(ROOT)
    consumer_revision = clean_revision(consumer)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    staging = ROOT / "target"
    staging.mkdir(exist_ok=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR", staging)).resolve()
    print(f"Bindings {version} at {revision}, consumer {consumer} at {consumer_revision}", flush=True)
    with tempfile.TemporaryDirectory(dir=staging, prefix="downstream-") as tmp:
        root = Path(tmp)
        candidates = _unpack(archives, root / "bindings", version, revision)
        source = root / "consumer"
        snapshot = subprocess.check_output(["git", "--no-replace-objects", "archive", consumer_revision], cwd=consumer)
        with tarfile.open(fileobj=io.BytesIO(snapshot)) as tar:
            tar.extractall(source, filter="data")
        selected = _select(source, candidates, version)
        lock = source / "Cargo.lock"
        locked = lock.read_bytes()
        env = {**os.environ, "CARGO_TARGET_DIR": str(target), "GIT_CEILING_DIRECTORIES": tmp}
        metadata = ["cargo", "metadata", "--format-version", "1", "--locked", "--all-features"]
        graph = json.loads(subprocess.check_output(metadata, cwd=source, env=env))
        _check_graph(graph["packages"], selected, version)
        print(f"Verified {', '.join(sorted(selected))}. Running {shlex.join(command)}", flush=True)
        subprocess.run(command, cwd=source, env=env, check=True)
        if lock.read_bytes() != locked:
            raise ValueError("consumer command modified Cargo.lock")
    if clean_revision(ROOT) != revision or clean_revision(consumer) != consumer_revision:
        raise ValueError("a checkout changed during qualification")


def main() -> None:
    """Forward the consumer command and its arguments without a shell."""
    parser = argparse.ArgumentParser(description=__doc__)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    parser.add_argument("--archives", type=Path, default=target / "package", help="directory of verified .crate files")
    parser.add_argument("consumer", type=Path)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if not args.command:
        parser.error("provide a command after the consumer checkout")
    try:
        qualify(args.consumer.resolve(), args.archives.resolve(), args.command)
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError, tarfile.TarError) as error:
        parser.exit(1, f"downstream qualification failed: {error}\n")


if __name__ == "__main__":
    main()
