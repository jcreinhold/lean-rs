"""Only an absent Lean release may be skipped by the toolchain sweep."""

import json
import os
import subprocess
from pathlib import Path

import pytest


@pytest.mark.parametrize(
    ("installed", "status"),
    [
        pytest.param([], 3, id="absent"),
        pytest.param([{"resolved_name": "leanprover/lean4:v1.2.3"}], 1, id="missing-path"),
        pytest.param([{"resolved_name": "leanprover/lean4:v1.2.3", "path": ""}], 1, id="empty-path"),
        pytest.param([{}], 1, id="malformed-entry"),
    ],
)
def test_offline_inventory(workspace: Path, installed: list[dict[str, str]], status: int) -> None:
    elan = workspace / "elan"
    elan.write_text('#!/bin/sh\n[ "$*" = "dump-state --no-net" ] || exit 42\nprintf "%s\\n" "$INVENTORY"\n')
    elan.chmod(0o700)
    result = subprocess.run(
        [Path(__file__).parents[1] / "lean-release-prefix.sh", "1.2.3"],
        env={
            **os.environ,
            "PATH": os.pathsep.join([str(workspace), os.environ["PATH"]]),
            "INVENTORY": json.dumps({"toolchains": {"installed": installed}}),
        },
        capture_output=True,
        text=True,
    )
    assert result.returncode == status, result.stderr
    assert not result.stdout
