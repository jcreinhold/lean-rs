"""Publication needs the same commit, inputs, archives and completed platform checks."""

import subprocess
from pathlib import Path
from typing import Any

import pytest

from scripts import qualification as q

REPO = "owner/bindings"
SHA = "1" * 40
DIGEST = "2" * 64
LEAN = (q.ROOT / "lean-toolchain").read_text().strip().split(":v")[1]
OK = {"status": "completed", "conclusion": "success"}


def test_fingerprint_covers_all_inputs(tmp_path: Path) -> None:
    paths = [tmp_path / f"{name}-1.crate" for name in q.ORDER]
    for path in paths:
        path.write_bytes(b"original")
    expected = q.fingerprint(tmp_path, "1", SHA, LEAN, "rust")
    assert expected != q.fingerprint(tmp_path, "1", "3" * 40, LEAN, "rust")
    assert expected != q.fingerprint(tmp_path, "1", SHA, "other", "rust")
    assert expected != q.fingerprint(tmp_path, "1", SHA, LEAN, "other")
    for path in paths:
        path.write_bytes(b"different")
        assert expected != q.fingerprint(tmp_path, "1", SHA, LEAN, "rust")
        path.write_bytes(b"original")
    paths[-1].unlink()
    with pytest.raises(FileNotFoundError):
        q.fingerprint(tmp_path, "1", SHA, LEAN, "rust")


@pytest.fixture
def evidence(monkeypatch: pytest.MonkeyPatch) -> dict[str, Any]:
    run = {
        **OK,
        "id": 7,
        "run_attempt": 2,
        "head_sha": SHA,
        "event": "push",
        "path": ".github/workflows/ci.yml",
        "head_branch": "main",
        "repository": {"full_name": REPO},
        "head_repository": {"full_name": REPO},
    }
    common = [
        "cargo fmt --check",
        "cargo clippy --all-targets -- -D warnings",
        "cargo xtest-ci",
        "cargo test --doc",
        "cargo doc --no-deps",
    ]
    jobs = []
    for platform, steps in {
        "ubuntu": [
            "Run current and previous binding examples and build docs.rs from tarballs",
            "Public-API diff vs committed baselines",
            "Check workflows and scripts",
            "docs.rs compatibility doc build",
            "ABI fuzz smoke",
            "Record candidate",
        ],
        "macos": ["Run current and previous binding examples from tarballs"],
    }.items():
        jobs.append(
            {
                **OK,
                "run_id": 7,
                "run_attempt": 2,
                "head_sha": SHA,
                "name": f"{platform}-latest / Lean {LEAN}",
                "steps": [{**OK, "name": name} for name in common + steps],
            }
        )
    data = {
        "workflow_runs": [run],
        "jobs": jobs,
        "artifacts": [{"name": f"qualification-2-{DIGEST}", "expired": False}],
    }

    def query(path: str) -> dict[str, Any]:
        assert path.startswith(f"repos/{REPO}/actions/")
        if "workflows" in path:
            assert "ci.yml/runs?" in path
            return {"workflow_runs": data["workflow_runs"]}
        if "/jobs?" in path:
            assert "/runs/7/attempts/2/jobs?" in path
            return {"jobs": data["jobs"]}
        assert "/runs/7/artifacts?" in path
        return {"artifacts": data["artifacts"]}

    monkeypatch.setattr(q, "_api", query)
    return data


def test_matching_attempt(evidence: dict[str, Any]) -> None:
    assert q.verified_run(REPO, SHA, LEAN, DIGEST) == 7
    assert q.verified_run(REPO, SHA, LEAN, "4" * 64) is None
    assert q.verified_run(REPO, SHA, "other", DIGEST) is None


@pytest.mark.parametrize(
    ("section", "change"),
    [
        ("workflow_runs", {"event": "pull_request"}),
        ("workflow_runs", {"head_sha": "another"}),
        ("workflow_runs", {"head_branch": "other"}),
        ("workflow_runs", {"path": ".github/workflows/other.yml"}),
        ("workflow_runs", {"head_repository": {"full_name": "fork/bindings"}}),
        ("workflow_runs", {"status": "in_progress"}),
        ("jobs", {"run_attempt": 1}),
        ("jobs", {"conclusion": "skipped"}),
        ("jobs", {"head_sha": "another"}),
        ("artifacts", {"expired": True}),
        ("artifacts", {"name": f"qualification-1-{DIGEST}"}),
    ],
)
def test_ineligible_result(evidence: dict[str, Any], section: str, change: dict[str, Any]) -> None:
    evidence[section][0].update(change)
    assert q.verified_run(REPO, SHA, LEAN, DIGEST) is None


@pytest.mark.parametrize("section", ["workflow_runs", "jobs", "artifacts"])
def test_missing_result(evidence: dict[str, Any], section: str) -> None:
    evidence[section].pop()
    assert q.verified_run(REPO, SHA, LEAN, DIGEST) is None


def test_skipped_steps(evidence: dict[str, Any]) -> None:
    for job in evidence["jobs"]:
        for step in job["steps"]:
            step["conclusion"] = "skipped"
            assert q.verified_run(REPO, SHA, LEAN, DIGEST) is None
            step.update(OK)


def test_unavailable_service(monkeypatch: pytest.MonkeyPatch) -> None:
    def offline(path: str) -> None:
        raise subprocess.TimeoutExpired(path, 30)

    monkeypatch.setattr(q, "_api", offline)
    assert q.verified_run(REPO, SHA, LEAN, DIGEST) is None
