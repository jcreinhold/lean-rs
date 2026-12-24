"""Compile unchanged Rust callers against both generators in a disposable package."""

import subprocess
from pathlib import Path


def check_swapped_decoder(root: Path, env: dict[str, str]) -> None:
    """Compile a private copy of the generator with a type-correct but incorrect decoder."""
    source = (root / "LeanRs.lean").read_text()
    if source.count("{ctor unpacked}") != 1:
        raise ValueError("expected one decoder constructor in the generator")
    broken = root / "Swapped.lean"
    broken.write_text(source.replace("{ctor unpacked}", "{ctor unpacked.reverse}"))
    lean = ["lake", "env", "lean"]
    subprocess.run([*lean, "-o", "Swapped.olean", broken.name], cwd=root, env=env, check=True)
    result = subprocess.run(
        [*lean, "--stdin"],
        input="import Swapped\nstructure Pair where\n  first : Nat\n  second : Nat\nrust_type Pair\n",
        cwd=root,
        env={**env, "LEAN_PATH": str(root)},
        text=True,
        capture_output=True,
    )
    output = result.stdout + result.stderr
    if not result.returncode or output.count("Pair.leanRsDecode") != 2 or output.count("Type mismatch") != 2:
        raise RuntimeError(f"expected both inverse proofs to reject the swapped decoder\n{output}")


def check_contract(app: Path, env: dict[str, str]) -> None:
    """Use real Cargo exports and Lake entries. Never execute an incompatible binding."""
    lean = app / "lean"
    contract = lean / "Contract.lean"
    entries = lean / "Entries.lean"
    original = contract.read_text()
    handlers = entries.read_text()
    adapters = app / "entries.rs"

    def generate() -> bytes:
        interface = subprocess.check_output(["lake", "query", "+Entries:olean"], cwd=lean, env=env, text=True)
        return subprocess.check_output(
            ["lake", "env", "lean", "--run", "../../../lake/Generate.lean", "Entries", interface.strip()],
            cwd=lean,
            env=env,
        )

    def compile_pair(*reject: str) -> None:
        adapters.write_bytes(generate())
        cargo_env = {**env, "LEAN_RS_ADAPTERS": str(adapters)}
        if not reject:
            cargo_env["CHECK_BINDING_METADATA"] = "1"
        result = subprocess.run(
            ["cargo", "check", "--locked", "--color=never", "--lib"],
            cwd=app,
            env=cargo_env,
            capture_output=True,
            text=True,
        )
        if bool(result.returncode) != bool(reject) or any(part not in result.stderr for part in reject):
            raise RuntimeError(f"expected {reject!r} from both generators\n{result.stderr}")

    compile_pair()
    if generate() != adapters.read_bytes():
        raise RuntimeError("repeated entry generation changed the adapter source")

    expected = subprocess.check_output(
        ["lake", "env", "lean", "--run", "../../../lake/GenerateMapping.lean"], cwd=lean, env=env
    )
    mapping = app.parents[1] / "crates/lean-toolchain/src/export_types/mapping.rs"
    if expected != mapping.read_bytes():
        raise RuntimeError(f"stale Cargo type mapping, regenerate {mapping.name} with lake/GenerateMapping.lean")

    check_swapped_decoder(app.parents[1], env)

    # Each change preserves the native slot. Require errors from the unchanged
    # Rust client and the generated check of the original Rust handler.
    contract.write_text(original.replace("_value : UInt64", "_value : Int64"))
    entries.write_text(handlers.replace("UInt64 →", "Int64 →"))
    compile_pair("calls.send(0_u64)", "receive", "fn(i64)", "mismatched types")

    contract.write_text(original.replace("IO Nat", "IO Int"))
    entries.write_text(handlers.replace("IO Nat", "IO Int"))
    compile_pair("calls.send(0_u64)", "receive", "mismatched types")

    contract.write_text(original.replace("large : ByteArray", "large : Array UInt8"))
    entries.write_text(handlers)
    compile_pair("input.large.0", "output.large.0", "ByteArray", "Vec<u8>")

    # Swapping the two arms must break both callers even if both generators
    # make the same mistake. The direct export bypasses the data adapters.
    result_type = "Except Int8 (Array UInt8)"
    swapped = "Except (Array UInt8) Int8"
    contract.write_text(
        original.replace(result_type, swapped).replace(
            ".error code else .ok packed.data", ".ok code else .error packed.data"
        )
    )
    entries.write_text(handlers.replace(result_type, swapped))
    compile_pair("calls.split(-1_i8, data)", "classify", "mismatched types")

    # Check both commands in the same elaboration so one failure cannot mask the other.
    borrow = original.replace("_value : UInt64", "_value : @& UInt64")
    borrow += handlers.removeprefix("import Contract").replace("UInt64 →", "(@& UInt64) →")
    contract.write_text(borrow)
    result = subprocess.run(["lake", "env", "lean", contract.name], cwd=lean, env=env, text=True, capture_output=True)
    output = result.stdout + result.stderr
    if not result.returncode or any(
        f"{name}: expected an owned parameter" not in output for name in ("send", "receive")
    ):
        raise RuntimeError(f"expected both generators to reject a borrowed argument\n{output}")
