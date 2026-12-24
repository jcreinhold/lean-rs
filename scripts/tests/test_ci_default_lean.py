"""Exercises the named CI matrix's default Lean pin."""

import pytest

from scripts.check_ci_default_lean import check_default

WORKFLOW = """\
jobs:
  check:
    strategy:
      matrix:
        lean_version: >-
          ${{ fromJSON(inputs.full_matrix &&
            '["4.35.0", "4.37.0"]' || '["4.37.0"]') }}
"""


def test_matching_default() -> None:
    check_default(WORKFLOW.replace('"4.35.0", ', ""), "4.37.0")


def test_extra_full_matrix_entry_fails() -> None:
    with pytest.raises(ValueError, match="full Lean matrix"):
        check_default(WORKFLOW, "4.37.0")


def test_stale_fallback_fails_even_when_full_matrix_contains_head() -> None:
    stale = WORKFLOW.replace("|| '[\"4.37.0\"]'", "|| '[\"4.35.0\"]'")
    with pytest.raises(ValueError, match=r"default Lean matrix is .*4\.35\.0.*expected .*4\.37\.0"):
        check_default(stale, "4.37.0")


def test_unrelated_job_does_not_supply_the_default() -> None:
    other_job = WORKFLOW.removeprefix("jobs:\n").replace("  check:", "  other:")
    wrong_expression = WORKFLOW.replace("inputs.full_matrix", "inputs.other_matrix")
    with pytest.raises(ValueError, match="expected a folded fromJSON"):
        check_default(wrong_expression + other_job, "4.37.0")


def test_ambiguous_matrix_entry_fails() -> None:
    duplicate = WORKFLOW + WORKFLOW[WORKFLOW.index("        lean_version:") :]
    with pytest.raises(ValueError, match="exactly one 'lean_version' key"):
        check_default(duplicate, "4.37.0")
