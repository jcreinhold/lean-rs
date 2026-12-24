"""Check a Rust-backed dependency from a separate, Lean-only application."""

import json
import subprocess
from pathlib import Path

if __package__:
    from .check_editor import evaluate
else:
    from check_editor import evaluate


def pin_sources(root: Path, files: list[str]) -> str:
    """Create a local Git dependency containing only the listed source files."""

    def git(*args: str) -> str:
        return subprocess.check_output(["git", "-c", "core.hooksPath=/dev/null", *args], cwd=root, text=True).strip()

    git("init", "-q")
    git("add", "--", *files)
    git(
        "-c",
        "user.name=Package check",
        "-c",
        "user.email=check@example.invalid",
        "commit",
        "--no-gpg-sign",
        "-qm",
        "Lake package candidate",
    )
    return git("rev-parse", "HEAD")


_CLIENT = """import TextAPI
import PeerAPI

def main : IO Unit := do
  unless (← (Words.normalize "   ").toBaseIO) matches .error (.userError "empty label") do
    throw (IO.userError "missing rejection")
  let left ← Words.normalize "  Café λ  "
  let right ← Peer.normalize "  Café λ  "
  IO.println s!"{left}/{right}"

#eval main
"""


def _peer(root: Path, files: dict[str, str], env: dict[str, str]) -> Path:
    """A second provider has its own package and module but the same Rust handler name."""
    peer = root / "peer"
    (peer / "src").mkdir(parents=True)
    (peer / "lakefile.toml").write_text(files["lakefile.toml"].replace("words", "peer").replace("TextAPI", "PeerAPI"))
    (peer / "Cargo.toml").write_text(files["Cargo.toml"].replace("word-functions", "peer-functions"))
    (peer / "PeerAPI.lean").write_text(files["TextAPI.lean"].replace("Words", "Peer"))
    (peer / "src/lib.rs").write_text(files["src/lib.rs"].replace("trimmed.to_lowercase()", 'format!("peer-{trimmed}")'))
    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=peer, env=env, check=True)
    subprocess.run(["lake", "update"], cwd=peer, env=env, check=True)
    return peer / "PeerAPI.lean"


def _reject(app: Path, env: dict[str, str], *details: str) -> None:
    """Require Lake to diagnose the invalid interface before evaluation."""
    result = subprocess.run(["lake", "setup-file", "Main.lean"], cwd=app, env=env, capture_output=True, text=True)
    output = result.stdout + result.stderr
    if not result.returncode or any(detail not in output for detail in details):
        raise RuntimeError(f"expected setup rejection containing {details!r}\n{output}")


def _check_conflicts(app: Path, env: dict[str, str], interface: Path, peer: Path) -> None:
    """Break the disposable installation only after successful calls in all three modes."""
    manifest = peer.parent / "Cargo.toml"
    cargo = manifest.read_text()
    for name in ("word_functions", "Word_functions"):
        manifest.write_text(cargo.replace("[lib]", f'[lib]\nname = "{name}"'))
        _reject(app, env, "PeerAPI", "TextAPI", "both define Cargo static library word_functions")
    manifest.write_text(cargo)

    def with_symbol(source: str, symbol: str) -> str:
        return source.replace("rust_extern normalize", f"rust_extern {symbol} normalize")

    original, second = interface.read_text(), peer.read_text()
    peer.write_text(with_symbol(second, "lp_words_Words_normalize"))
    _reject(app, env, "invalid or reserved native symbol lp_words_Words_normalize")
    peer.write_text(with_symbol(second, "clash"))
    interface.write_text(original + "\ndef nativeEcho (s : String) := s\nrust_export clash nativeEcho\n")
    _reject(app, env, "Lean export", "PeerAPI", "both define native symbol clash")
    interface.write_text(with_symbol(original, "clash"))
    _reject(app, env, "PeerAPI", "TextAPI", "both define native symbol clash")
    interface.write_text(with_symbol(original, "lean_inc"))
    _reject(app, env, "invalid or reserved native symbol lean_inc")


def check_installed(provider: Path, revision: str, files: dict[str, str], env: dict[str, str]) -> None:
    """Exercise Lake setup, the interpreter, the language server and native linking independently."""
    peer = _peer(provider.parent, files, env)
    app = provider.parent / "reader"
    app.mkdir()
    (app / "lakefile.toml").write_text(
        f'name = "reader"\n[[require]]\nname = "words"\ngit = "{provider.as_uri()}"\nrev = "{revision}"\n'
        '[[require]]\nname = "peer"\npath = "../peer"\n[[lean_exe]]\nname = "reader"\nroot = "Main"\n'
    )
    (app / "Main.lean").write_text(_CLIENT)

    def lake(*args: str) -> str:
        return subprocess.check_output(["lake", *args], cwd=app, env=env, text=True).strip()

    lake("update")
    interface = Path(lake("query", "+TextAPI:lean")).resolve()
    if interface.parent == provider or interface.read_text() != files["TextAPI.lean"]:
        raise RuntimeError("expected an independent installation of the guide")
    setup = json.loads(lake("setup-file", "Main.lean"))
    shared = Path(lake("query", "TextAPI:shared")).resolve(strict=True)
    if "TextAPI" not in setup["importArts"] or shared not in {Path(p["path"]).resolve() for p in setup["plugins"]}:
        raise RuntimeError(f"missing TextAPI import or shared library in {setup}")

    def check_commands(expected: str) -> None:
        for mode in [("lean", "Main.lean"), ("exe", "reader")]:
            result = lake(*mode)
            if result != expected:
                raise RuntimeError(f"lake {mode} expected {expected!r}, got {result!r}")

    implementation = interface.parent / "src/lib.rs"
    edited = files["src/lib.rs"].replace("to_lowercase", "to_uppercase")
    before = "café λ/peer-Café λ"
    after = "CAFÉ Λ/peer-Café λ"

    def edit() -> tuple[str, str]:
        implementation.write_text(edited)
        # Force a new evaluation without changing the import header. The
        # existing worker still has the original implementation loaded.
        return _CLIENT.replace("#eval main", '#eval Words.normalize " FrEsH "'), '"fresh"'

    check_commands(before)
    evaluate(app, env, _CLIENT, before, edit=edit)
    # A fresh editor must pick up the edit without a preceding CLI build.
    evaluate(app, env, _CLIENT, after)
    check_commands(after)
    implementation.write_text(edited.replace("fn normalize", "fn missing"))
    try:
        evaluate(app, env, _CLIENT, after)
    except RuntimeError as exc:
        if not all(detail in str(exc) for detail in ("setup-file", "normalize", "E0425")):
            raise
    else:
        raise RuntimeError("editor accepted a missing implementation")
    implementation.write_text(edited)
    evaluate(app, env, _CLIENT, after)

    _check_conflicts(app, env, interface, peer)
    print("package check: installed native, interpreter, editor and symbol checks passed", flush=True)
