"""Exercise the package checker without building the applications."""

from pathlib import Path

import pytest

from scripts import check_package_docsrs as check


def test_missing_cargo_stops_before_unpacking(
    workspace: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setenv("PATH", str(workspace))
    with pytest.raises(SystemExit) as failure:
        check.check_workspaces("version", workspace / "package", skip_docs=True)
    assert failure.value.code == 1
    assert "could not locate cargo for packaged workspace checks" in capsys.readouterr().err
