"""Match a clean release candidate to the exact successful main-branch CI attempt."""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path
from typing import Any

if __package__:
    from .package_workspaces import ORDER, ROOT, package_workspaces
else:
    from package_workspaces import ORDER, ROOT, package_workspaces


def fingerprint(directory: Path, version: str, revision: str, lean: str, rust: str) -> str:
    """Bind the workflow and all tracked inputs through HEAD, plus the compiler and actual archives."""
    packages = {}
    for name in ORDER:
        archive = directory / f"{name}-{version}.crate"
        packages[archive.name] = hashlib.sha256(archive.read_bytes()).hexdigest()
    inputs = [revision, lean, rust, packages]
    return hashlib.sha256(json.dumps(inputs, sort_keys=True).encode()).hexdigest()


def _api(path: str) -> dict[str, Any]:
    response = subprocess.check_output(["gh", "api", path], timeout=30)
    return json.loads(response)


def _passed(result: dict[str, Any]) -> bool:
    return result["status"] == "completed" and result["conclusion"] == "success"


def _checked(job: dict[str, Any], lean: str, platform: str) -> bool:
    if job["name"] != f"{platform}-latest / Lean {lean}" or not _passed(job):
        return False
    passed = {step["name"] for step in job["steps"] if _passed(step)}
    required = {
        "cargo fmt --check",
        "cargo clippy --all-targets -- -D warnings",
        "cargo xtest-ci",
        "cargo test --doc",
        "cargo doc --no-deps",
    }
    if platform == "ubuntu":
        required.update(
            {
                "Run current and previous binding examples and build docs.rs from tarballs",
                "Public-API diff vs committed baselines",
                "Check workflows and scripts",
                "docs.rs compatibility doc build",
                "ABI fuzz smoke",
                "Record candidate",
            }
        )
    else:
        required.add("Run current and previous binding examples from tarballs")
    return required <= passed


def _match(repo: str, revision: str, lean: str, digest: str) -> int | None:
    root = f"repos/{repo}/actions"
    runs = _api(f"{root}/workflows/ci.yml/runs?head_sha={revision}&event=push&branch=main&per_page=1")
    if not runs["workflow_runs"]:
        return None
    run = runs["workflow_runs"][0]
    if not (
        _passed(run)
        and run["event"] == "push"
        and run["path"] == ".github/workflows/ci.yml"
        and run["repository"]["full_name"] == run["head_repository"]["full_name"] == repo
        and run["head_branch"] == "main"
        and run["head_sha"] == revision
    ):
        return None
    run_id, attempt = int(run["id"]), int(run["run_attempt"])
    url = f"{root}/runs/{run_id}"
    jobs = _api(f"{url}/attempts/{attempt}/jobs?per_page=100")["jobs"]
    if not all(
        job["run_id"] == run_id and job["run_attempt"] == attempt and job["head_sha"] == revision and _passed(job)
        for job in jobs
    ):
        return None
    for platform in ("ubuntu", "macos"):
        if sum(_checked(job, lean, platform) for job in jobs) != 1:
            return None
    artifacts = _api(f"{url}/artifacts?per_page=100")["artifacts"]
    if any(a["name"] == f"qualification-{attempt}-{digest}" and a["expired"] is False for a in artifacts):
        return run_id
    return None


def verified_run(repo: str, revision: str, lean: str, digest: str) -> int | None:
    """Only reuse affirmative evidence. Unavailable or incomplete results require the full matrix."""
    try:
        return _match(repo, revision, lean, digest)
    except (OSError, subprocess.SubprocessError, KeyError, IndexError, TypeError, ValueError) as error:
        print(f"CI evidence unavailable: {error}", file=sys.stderr)
        return None


def main() -> None:
    """Choose the verification path, record a Linux result, or enforce it before upload."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["select", "record", "require"])
    mode = parser.parse_args().mode
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    if revision != os.environ["GITHUB_SHA"] or subprocess.check_output(["git", "status", "--porcelain"]):
        parser.error("expected a clean checkout at the workflow commit")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    lean = (ROOT / "lean-toolchain").read_text().strip().removeprefix("leanprover/lean4:v")
    rust = "".join(subprocess.check_output([tool, "-Vv"], text=True) for tool in ("cargo", "rustc"))
    directory = package_workspaces(verify=False) if mode == "select" else ROOT / "target/package"
    digest = fingerprint(directory, version, revision, lean, rust)
    print(f"Candidate {version} at {revision} with Lean {lean}: {digest}")
    if mode == "require":
        if digest != os.environ["EXPECTED_DIGEST"]:
            parser.error("candidate differs from the release inputs")
        return
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as output:
        print(f"digest={digest}", file=output)
        if mode == "record":
            (ROOT / "target/qualification.txt").write_text(f"{revision} {digest}\n")
        else:
            run_id = None
            if os.environ.get("FORCE_FULL") != "true":
                run_id = verified_run(os.environ["GITHUB_REPOSITORY"], revision, lean, digest)
            print(f"reuse={str(run_id is not None).lower()}", file=output)
            print(f"Reusing CI run {run_id}" if run_id else "Running full qualification")


if __name__ == "__main__":
    main()
