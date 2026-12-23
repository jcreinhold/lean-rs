"""Disposable workspaces for script tests."""

import tempfile
from collections.abc import Iterator
from pathlib import Path

import pytest


@pytest.fixture
def workspace(pytestconfig: pytest.Config) -> Iterator[Path]:
    """Keep fixtures under target/ and delete them even when a test fails."""
    target = pytestconfig.rootpath / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="script-test-") as directory:
        yield Path(directory)
