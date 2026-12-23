#!/usr/bin/env python3
"""Emit checked test-only fixture selections as KEY=VALUE lines.

Run after the existing Lake builds, with all three roots mode 0700. The caller
owns this checkout and keeps it and the selected toolchain unchanged until its
Rust tests exit. No shell code is emitted. A failed selection emits no environment variables.
"""

import hashlib
import json
import os
import stat
import sys
from pathlib import Path

WORKSPACE = Path(__file__).resolve().parent.parent


def _identity(st: os.stat_result) -> tuple[int, int, int, int, int]:
    return st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns


def _select(relative: str, library: str, *, scalar: bool = False) -> tuple[str, str]:
    """Return the runtime selection and digest only if the image remained stable."""
    root = WORKSPACE / relative
    if root.resolve(strict=True) != root:
        raise SystemExit("fixture root must not be aliased")
    metadata = root.stat()
    if metadata.st_uid != os.getuid() or metadata.st_mode & 0o7777 != 0o700:
        raise SystemExit("fixture must be private to this CI job")
    suffix = "dylib" if sys.platform == "darwin" else "so"
    image = root / ".lake/build/lib" / f"{library}.{suffix}"
    if image.resolve(strict=True) != image:
        raise SystemExit("fixture image must not be aliased")
    selected = image.stat()
    if not stat.S_ISREG(selected.st_mode) or selected.st_size > 1024**3:
        raise SystemExit("fixture must be a regular file of at most 1 GiB")
    with image.open("rb") as source:
        before = os.fstat(source.fileno())
        if (
            not stat.S_ISREG(before.st_mode)
            or before.st_size > 1024**3
            or (before.st_dev, before.st_ino) != (selected.st_dev, selected.st_ino)
        ):
            raise SystemExit("fixture identity changed before reading")
        digest = hashlib.sha256()
        remaining = before.st_size
        while chunk := source.read(65536):
            remaining -= len(chunk)
            if remaining < 0:
                raise SystemExit("fixture grew while selecting")
            digest.update(chunk)
        after = os.fstat(source.fileno())

    if remaining or _identity(before) != _identity(after) or _identity(after) != _identity(image.stat()):
        raise SystemExit("fixture changed while selecting")

    # The scalar consumer resolves its image from the root. Callbacks take the image directly.
    path = root if scalar else image
    return json.dumps([str(path), before.st_dev, before.st_ino]), digest.hexdigest()


def main() -> None:
    """Validate all three fixtures before emitting any part of the job environment."""
    scalar, profile_hash = _select("fixtures/lean", "liblean__rs__fixture_LeanRsFixture", scalar=True)
    interop, interop_hash = _select(
        "crates/lean-rs/shims/lean-rs-interop-shims", "liblean__rs__interop__shims_LeanRsInterop"
    )
    consumer, consumer_hash = _select("fixtures/interop-shims", "liblean__rs__interop__consumer_LeanRsInteropConsumer")
    print("LEAN_RS_TEST_SCALAR_PRIVATE_JOB=1")
    print(f"LEAN_RS_TEST_SCALAR_FIXTURE={scalar}")
    print(f"LEAN_RS_PROFILE_FIXTURE_SHA256={profile_hash}")
    print("LEAN_RS_TEST_CALLBACK_PRIVATE_JOB=1")
    print(f"LEAN_RS_TEST_CALLBACK_INTEROP={interop}")
    print(f"LEAN_RS_INTEROP_IMAGE_SHA256={interop_hash}")
    print(f"LEAN_RS_TEST_CALLBACK_CONSUMER={consumer}")
    print(f"LEAN_RS_CALLBACK_CONSUMER_SHA256={consumer_hash}")


if __name__ == "__main__":
    main()
