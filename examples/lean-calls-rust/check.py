"""Exercise the native example and compile-fail cases without editing its sources."""

import os
import subprocess
import tempfile
from pathlib import Path


def run(*args, reject=(), **env):
    result = subprocess.run(args, env={**os.environ, **env}, text=True, capture_output=True)
    output = result.stdout + result.stderr
    if bool(result.returncode) != bool(reject) or any(part not in output for part in reject):
        raise RuntimeError(f"unexpected result from {args!r}, expected {reject!r}\n{output}")
    return result.stdout


def check_adapters(folder):
    source = Path("Labels.lean").read_text()
    interface = folder / "Labels.olean"
    lean_file = folder / "Labels.lean"

    def generate(old="", new="", *reject):
        lean_file.write_text(source.replace(old, new, 1))
        run("lean", f"--root={folder}", "-o", interface, lean_file)
        return run("lean", "--run", "Generate.lean", interface, LEAN_PATH=folder, reject=reject)

    expected = Path(run("lake", "query", "adapters").strip()).read_text()
    if generate() != expected:
        raise RuntimeError("regenerating the same interface changed the adapters")
    original = run("lake", "query", "+Labels:olean").strip()
    run("lean", "--run", "Generate.lean", original, LEAN_PATH=folder, reject=("different compiled interface",))
    generate("label : String", "label : @& String", "Labels.normalize", "owned parameter")
    generate("label : String", "label : Nat", "Labels.normalize", "parameter", "Nat")
    generate("IO String", "IO (Fin label.length)", "Labels.normalize", "dependent result")
    generate("IO String", "Except String String", "Labels.normalize", "expected an IO result")
    generate("demo_labels_unwind", "demo_labels_next", "both define demo_labels_next")
    renamed = generate("demo_labels_normalize", "demo_labels_changed")
    if "demo_labels_changed" not in renamed or "demo_labels_normalize" in renamed:
        raise RuntimeError("generator ignored a changed symbol")

    def check_rust(adapters, *reject):
        path = folder / "adapters.rs"
        path.write_text(adapters)
        run("cargo", "check", "--locked", "--lib", DEMO_LABELS_ADAPTERS=path, reject=reject)

    check_rust(expected)
    check_rust(generate("label : String", "label : UInt64"), "Labels.normalize", "fn(u64)", "mismatched types")
    # A handler cannot turn a scoped Lean name into a permanent one.
    check_rust(expected + """
fn escape() {
    let _entry = lean_rs::entry::io::<lean_rs::LeanName<'static>, (), _>;
}
""", "LeanAbi", "not general enough")


if __name__ == "__main__":
    os.chdir(Path(__file__).resolve().parent)
    subprocess.run(["lake", "exe", "demo"], check=True)
    subprocess.run(["lake", "exe", "ownership"], check=True)
    with tempfile.TemporaryDirectory(dir=Path.cwd()) as directory:
        check_adapters(Path(directory))
