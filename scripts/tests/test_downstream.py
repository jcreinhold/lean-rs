"""Exercise archive selection and disposable consumer checks without invoking Cargo."""

import io
import json
import sys
import tarfile
import tomllib
from pathlib import Path

import pytest

from scripts import check_downstream as check

REVISION = "a" * 40
VERSION = "0.18.2"


def _tar(files: dict[str, str]) -> bytes:
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as tar:
        for name, contents in files.items():
            member = tarfile.TarInfo(name)
            member.size = len(contents.encode())
            tar.addfile(member, io.BytesIO(contents.encode()))
    return buffer.getvalue()


def _archives(directory: Path, fault: str = "") -> None:
    for name in check.BINDINGS:
        stem = f"{name}-{VERSION}"
        manifest = f'[package]\nname = "{name}"\nversion = "{VERSION}"\n'
        vcs = json.dumps({"git": {"sha1": REVISION}, "path_in_vcs": f"crates/{name}"})
        if name == "lean-rs":
            if fault == "version":
                manifest = manifest.replace(VERSION, "0.18.0")
            elif fault == "dirty":
                vcs = vcs.replace('"sha1":', '"dirty": true, "sha1":')
            elif fault == "commit":
                vcs = vcs.replace(REVISION, "0" * 40)
            elif fault == "path":
                vcs = vcs.replace("crates/lean-rs", "crates/other")
        (directory / f"{stem}.crate").write_bytes(
            _tar({f"{stem}/Cargo.toml": manifest, f"{stem}/.cargo_vcs_info.json": vcs})
        )


def _entry(name: str) -> str:
    return f'[[package]]\nname = "{name}"\nversion = "0.18.0"\nsource = "registry+test"\nchecksum = "abc"\n'


def _packages(selected: dict[str, Path]) -> list[check._Package]:
    return [
        {
            "name": name,
            "version": VERSION,
            "source": None,
            "manifest_path": str(path / "Cargo.toml"),
            "links": "leanshared" if name == "lean-rs-sys" else None,
        }
        for name, path in selected.items()
    ]


@pytest.mark.parametrize("fault", ["version", "dirty", "commit", "path"])
def test_rejects_mismatched_archive(workspace: Path, fault: str) -> None:
    _archives(workspace, fault)
    with pytest.raises(ValueError, match=r"lean-rs-0\.18\.2\.crate"):
        check._unpack(workspace, workspace / "bindings", VERSION, REVISION)


@pytest.mark.parametrize("fault", ["registry", "path", "version", "duplicate", "missing", "owner"])
def test_rejects_wrong_graph(workspace: Path, fault: str) -> None:
    selected = {name: workspace / name for name in check.BINDINGS}
    packages = _packages(selected)
    runtime = next(p for p in packages if p["name"] == "lean-rs-runtime")
    if fault == "registry":
        runtime["source"] = "registry+test"
    elif fault == "path":
        runtime["manifest_path"] = str(workspace / "other/Cargo.toml")
    elif fault == "version":
        runtime["version"] = "0.18.0"
    elif fault == "duplicate":
        packages.append(runtime)
    elif fault == "missing":
        packages.remove(runtime)
        del selected["lean-rs-runtime"]
    else:
        runtime["links"] = "leanshared"
    with pytest.raises(ValueError, match=r"lean-rs-runtime|duplicate|leanshared"):
        check._check_graph(packages, selected, VERSION)


def test_only_transitive_toolchain_and_abi(workspace: Path) -> None:
    source = workspace / "consumer"
    source.mkdir()
    (source / "Cargo.toml").write_text('[dependencies]\nother = "=0.18.0"\n')
    names = {"lean-toolchain", "lean-rs-abi"}
    (source / "Cargo.lock").write_text("".join(_entry(name) for name in names))
    candidates = {name: workspace / name for name in check.BINDINGS}
    selected = check._select(source, candidates, VERSION)
    assert selected.keys() == names
    assert tomllib.loads((workspace / ".cargo/config.toml").read_text())["patch"]["crates-io"].keys() == names
    check._check_graph(_packages(selected), selected, VERSION)


@pytest.mark.parametrize("change_lock", [False, True])
def test_command_uses_only_disposable_overrides(
    workspace: Path, monkeypatch: pytest.MonkeyPatch, change_lock: bool
) -> None:
    consumer = workspace / "original"
    consumer.mkdir()
    (workspace / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{VERSION}"\n')
    _archives(workspace)
    manifest = '[workspace]\nmembers = ["crates/*"]\n[workspace.dependencies]\nlean-rs = "=0.18.0"\nother = "=0.18.0"\n'
    member = '[dependencies]\nlean-toolchain = { default-features = false, version = "0.18.0" }\n'
    lock = _entry("other") + "".join(_entry(name) for name in check.BINDINGS)
    files = {"Cargo.toml": manifest, "Cargo.lock": lock, "crates/app/Cargo.toml": member}
    for name, contents in files.items():
        (consumer / name).parent.mkdir(parents=True, exist_ok=True)
        (consumer / name).write_text(contents)
    command = ["cargo", "test", "--locked", "--", "--exact", "selected"]
    seen: list[Path] = []

    def output(args: list[str], *, cwd: Path, env: dict[str, str] | None = None) -> bytes:
        if args[0] == "git":
            assert cwd == consumer
            assert args[-2:] == ["archive", "b" * 40]
            return _tar(files)
        assert args == ["cargo", "metadata", "--format-version", "1", "--locked", "--all-features"]
        patches = tomllib.loads((cwd.parent / ".cargo/config.toml").read_text())["patch"]["crates-io"]
        paths = {key: cwd.parent / patch["path"] for key, patch in patches.items()}
        assert all((path / "Cargo.toml").is_file() for path in paths.values())
        seen.append(cwd)
        return json.dumps({"packages": _packages(paths)}).encode()

    def run(args: list[str], *, cwd: Path, env: dict[str, str], check: bool) -> None:
        assert check
        assert args == command
        assert seen == [cwd]
        assert cwd.parent.parent == Path(env["CARGO_TARGET_DIR"])
        assert (cwd / "Cargo.toml").read_text() == manifest.replace("=0.18.0", f"={VERSION}", 1)
        assert (cwd / "crates/app/Cargo.toml").read_text() == member.replace("0.18.0", VERSION)
        trial = (cwd / "Cargo.lock").read_text()
        assert trial.startswith(_entry("other"))
        assert trial.count(VERSION) == 5
        assert trial.count("checksum") == 1
        if change_lock:
            (cwd / "Cargo.lock").write_text("changed")

    monkeypatch.setenv("CARGO_TARGET_DIR", str(workspace / "target"))
    monkeypatch.setattr(check, "ROOT", workspace)
    monkeypatch.setattr(check, "clean_revision", lambda root: REVISION if root == workspace else "b" * 40)
    monkeypatch.setattr(check.subprocess, "check_output", output)
    monkeypatch.setattr(check.subprocess, "run", run)
    monkeypatch.setattr(
        sys, "argv", ["check_downstream.py", "--archives", str(workspace), str(consumer), "--", *command]
    )
    if change_lock:
        with pytest.raises(SystemExit):
            check.main()
    else:
        check.main()
    assert not seen[0].parent.exists()
    assert {name: (consumer / name).read_text() for name in files} == files
