"""Exercise release selection and guide checks without building either application."""

import io
import json
import sys
import tarfile
from fnmatch import fnmatchcase
from pathlib import Path

import pytest

from scripts import check_package_docsrs as check
from scripts.check_ci_default_lean import named_block


def test_missing_cargo_stops_before_unpacking(
    workspace: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setenv("PATH", str(workspace))
    with pytest.raises(SystemExit) as failure:
        check.check_workspaces("version", workspace / "package", skip_docs=True)
    assert failure.value.code == 1
    assert "could not locate cargo for packaged workspace checks" in capsys.readouterr().err


def test_print_baseline_tag_before_fetch(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(sys, "argv", ["check_package_docsrs.py", "--print-baseline-tag"])
    monkeypatch.setattr(check, "BASELINE", "not-yet-fetched")
    check.main()
    assert capsys.readouterr().out == "not-yet-fetched\n"


@pytest.mark.parametrize(("key", "value"), [("BASELINE", "missing-release"), ("BASELINE_COMMIT", "0" * 40)])
def test_missing_or_moved_tag_fails(key: str, value: str, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(check, key, value)
    with pytest.raises(SystemExit):
        check.baseline_examples()


def test_reuse_requires_identical_inputs_per_application(workspace: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    baseline = check.baseline_examples()
    checkout = workspace / "checkout"
    with tarfile.open(fileobj=io.BytesIO(baseline)) as tar:
        tar.extractall(checkout / "examples", filter="data")
    script = checkout / "examples/rust-calls-lean/build.rs"
    original = script.read_bytes()
    script.write_bytes(original.replace(b"demo_update", b"demo_rename"))
    runs: list[tuple[str, bool]] = []
    target = str(workspace / "target")

    def record_run(app: Path, env: dict[str, str], *, previous: bool) -> None:
        runs.append((app.relative_to(workspace).as_posix(), previous))
        assert env["CARGO_TARGET_DIR"] == target
        if previous:
            assert env["CARGO_BUILD_BUILD_DIR"] == str(workspace / "baseline-build")
        else:
            assert "CARGO_BUILD_BUILD_DIR" not in env

    monkeypatch.setattr(check, "ROOT", checkout)
    monkeypatch.setattr(check, "check_example", record_run)
    check.check_examples(workspace, {"CARGO_TARGET_DIR": target}, baseline, baseline_only=False)
    assert runs == [
        (f"{check.BASELINE}/rust-calls-lean", True),
        ("examples/rust-calls-lean", False),
        ("examples/lean-calls-rust", False),
    ]
    assert (workspace / check.BASELINE / "rust-calls-lean/build.rs").read_bytes() == original


def test_baseline_rejects_registry_fallback_before_build(
    workspace: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    baseline = check.baseline_examples()
    packages = [
        {
            "name": name,
            "manifest_path": str(workspace / "crates" / name / "Cargo.toml"),
            "source": "registry+https://example.invalid" if name == "lean-rs-runtime" else None,
        }
        for name in check.BINDINGS
    ]

    def metadata(command: list[str], *, cwd: Path, env: dict[str, str]) -> bytes:
        assert command == ["cargo", "metadata", "--format-version", "1"]
        assert cwd == workspace / check.BASELINE / "rust-calls-lean"
        return json.dumps({"packages": packages}).encode()

    monkeypatch.setattr(check.subprocess, "check_output", metadata)
    with pytest.raises(SystemExit):
        check.check_examples(workspace, {}, baseline, baseline_only=True)
    error = capsys.readouterr().err
    assert "wrong candidate packages" in error
    assert "registry+https://example.invalid" in error


def test_broken_guide_fails_before_build(
    workspace: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    guide = Path("docs/lean-calls-rust.md")
    (workspace / "docs").mkdir()
    (workspace / guide).write_text((check.ROOT / guide).read_text().replace("### `Main.lean`", ""))
    monkeypatch.setattr(check, "ROOT", workspace)
    with pytest.raises(SystemExit):
        check.check_fresh_extension(workspace, "rev", "version", {})
    assert "five example files" in capsys.readouterr().err


@pytest.mark.parametrize("event", ["push", "pull_request"])
@pytest.mark.parametrize(("path", "expected"), [("docs/lean-calls-rust.md", True), ("docs/architecture.md", False)])
def test_guide_alone_selects_ci_but_prose_does_not(event: str, path: str, expected: bool) -> None:
    workflow = (check.ROOT / ".github/workflows/ci.yml").read_text().splitlines()
    _, triggers = named_block(workflow, 0, "on")
    _, trigger = named_block(triggers, 2, event)
    _, paths = named_block(trigger, 4, "paths")
    selected = False
    for line in paths:
        pattern: str = json.loads(line.strip().removeprefix("- "))
        if fnmatchcase(path, pattern.removeprefix("!")):
            selected = not pattern.startswith("!")
    assert selected is expected
