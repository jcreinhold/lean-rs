"""Rehearse release edits in a disposable Git index, simulating only Cargo and the clean revision."""

import json
import re
import subprocess
import tomllib
from pathlib import Path

import pytest

from scripts import release

LOCKS = {
    "Cargo.lock",
    "crates/lean-rs/fuzz/Cargo.lock",
    "examples/lean-calls-rust/Cargo.lock",
    "examples/rust-calls-lean/Cargo.lock",
}
GUIDE = "docs/lean-calls-rust.md"
FILES = LOCKS | {"Cargo.toml", "README.md", GUIDE, "CHANGELOG.md"}


def _git(root: Path, *args: str) -> list[str]:
    return subprocess.check_output(["git", *args], cwd=root, text=True).splitlines()


@pytest.fixture(scope="module")
def current() -> str:
    manifest = tomllib.loads((release.ROOT / "Cargo.toml").read_text())
    return manifest["workspace"]["package"]["version"]


@pytest.fixture(scope="module")
def version(current: str) -> str:
    prefix, patch = current.rsplit(".", 1)
    return f"{prefix}.{int(patch) + 1}"


@pytest.fixture(scope="module")
def inputs(current: str) -> dict[str, str]:
    """Include other occurrences of the same version that must survive preparation."""
    files = {name: (release.ROOT / name).read_text() for name in FILES - {"CHANGELOG.md"}}
    files["CHANGELOG.md"] = (
        "# Changelog\n\n## [Unreleased]\n\n### Fixed\n\n- [Demo](examples/demo).\n\n"
        f"## [{current}]\n\n- [Old example](examples/previous).\n"
    )
    for name in LOCKS:
        files[name] += f'\n[[package]]\nname = "unrelated"\nversion = "{current}"\n'
    for name in release.BINDINGS:
        if name != "lean-rs-abi":
            files[f"docs/api-review/{name}-public.txt"] = f"pub mod {name}\n"
    return files


@pytest.fixture
def checkout(workspace: Path, inputs: dict[str, str], monkeypatch: pytest.MonkeyPatch) -> Path:
    """Write release inputs in a Git repository isolated from the developer's index."""
    monkeypatch.setenv("CARGO_TARGET_DIR", str(workspace / "target"))
    for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"):
        monkeypatch.delenv(key, raising=False)
    _git(workspace, "init", "-q")
    for name, text in inputs.items():
        path = workspace / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return workspace


def _rehearse(
    checkout: Path, version: str, monkeypatch: pytest.MonkeyPatch, failure: str | None = None
) -> tuple[list[str], list[str]]:
    """Use the staged fixture as a clean revision and inspect what Cargo would check."""
    checked: list[str] = []
    apis: list[str] = []

    def cargo(candidate: Path, *args: str) -> bytes:
        assert candidate.parent == checkout / "target"
        if args[0] == "metadata":
            assert args[1:-1] == ("--locked", "--format-version", "1", "--manifest-path")
            lock = str(Path(args[-1]).with_name("Cargo.lock"))
            checked.append(lock)
            packages = [
                {**p, "source": None, "manifest_path": str(candidate / "crates" / p["name"] / "Cargo.toml")}
                for p in tomllib.loads((candidate / lock).read_text())["package"]
                if p["name"] in release.BINDINGS
            ]
            if failure == "registry":
                packages[0]["source"] = "registry"
            return json.dumps({"packages": packages}).encode()
        assert args[:2] == ("+nightly-2026-06-18", "public-api")
        if args[2:] == ("--version",):
            return b"cargo-public-api 0.52.0\n"
        assert args[2:-1] == ("--simplified", "-p")
        name = args[-1]
        apis.append(name)
        if name == "lean-rs":
            if failure == "api":
                return b"pub fn unexpected()\n"
            if failure == "cargo":
                raise subprocess.CalledProcessError(1, ["cargo", *args])
        return f"pub mod {name}\n".encode()

    _git(checkout, "add", "--", ".")
    revisions = iter(("same", "changed" if failure == "revision" else "same"))
    monkeypatch.setattr(release, "clean_revision", lambda _: next(revisions))
    monkeypatch.setattr(release, "_cargo", cargo)
    release.prepare(checkout, version)
    return checked, apis


def test_patch_changes_only_release_inputs(
    checkout: Path, current: str, version: str, inputs: dict[str, str], monkeypatch: pytest.MonkeyPatch
) -> None:
    checked, apis = _rehearse(checkout, version, monkeypatch)
    assert set(_git(checkout, "diff", "--name-only")) == FILES
    assert sorted(checked) == sorted(LOCKS)
    assert sorted(apis) == ["lean-rs", "lean-rs-runtime", "lean-rs-sys", "lean-toolchain"]
    for name in FILES - {"CHANGELOG.md"}:
        old, sep, unrelated = inputs[name].partition('name = "unrelated"')
        assert (checkout / name).read_text() == old.replace(current, version) + sep + unrelated
    notes = (checkout / "CHANGELOG.md").read_text()
    assert f"## [{version}]\n\n### Fixed" in notes
    assert f"/blob/v{version}/examples/demo" in notes
    assert "[Unreleased]" not in notes
    assert notes.endswith(f"## [{current}]\n\n- [Old example](examples/previous).\n")


@pytest.mark.parametrize("staged", [False, True], ids=["untracked", "staged"])
def test_dirty_checkout_is_refused(checkout: Path, version: str, staged: bool, inputs: dict[str, str]) -> None:
    if staged:
        _git(checkout, "add", "--", ".")
    with pytest.raises(ValueError, match="clean checkout"):
        release.prepare(checkout, version)
    assert (checkout / GUIDE).read_text() == inputs[GUIDE]


def test_only_next_patch_is_accepted(checkout: Path, current: str, version: str) -> None:
    for invalid in (current, version + "-rc1", "1.0.0"):
        with pytest.raises(ValueError, match="next patch"):
            release.edits(checkout, invalid)


@pytest.mark.parametrize("name", sorted(FILES))
def test_rejects_drift_before_cargo(checkout: Path, current: str, version: str, name: str) -> None:
    path = checkout / name
    prefix = {"Cargo.toml": ', version = "', GUIDE: "lean-rs/blob/v"}.get(name, "")
    path.write_text(path.read_text().replace(prefix + current, prefix + "9.9.9", 1))
    with pytest.raises(ValueError, match=re.escape(name)):
        release.edits(checkout, version)


def test_requires_release_notes(checkout: Path, current: str, version: str) -> None:
    (checkout / "CHANGELOG.md").write_text(f"## [Unreleased]\n\n## [{current}]\n")
    with pytest.raises(ValueError, match="add release notes"):
        release.edits(checkout, version)


@pytest.mark.parametrize(
    ("failure", "error", "message"),
    [
        ("registry", ValueError, "expected local"),
        ("api", ValueError, "public API drift"),
        ("cargo", subprocess.CalledProcessError, "public-api"),
        ("revision", ValueError, "HEAD changed"),
    ],
)
def test_failed_checks_leave_all_inputs_alone(
    checkout: Path, version: str, monkeypatch: pytest.MonkeyPatch, failure: str, error: type[Exception], message: str
) -> None:
    with pytest.raises(error, match=message):
        _rehearse(checkout, version, monkeypatch, failure)
    assert not _git(checkout, "diff", "--name-only")
    assert not list((checkout / "target").iterdir())
