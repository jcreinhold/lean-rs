"""Exercise the native example and compile-fail cases without editing its sources."""

import os
import subprocess
import tempfile
from pathlib import Path


def run(*args: str | Path, reject: tuple[str, ...] = (), **env: str | Path) -> str:
    """Run a command, requiring every expected diagnostic for a negative case."""
    result = subprocess.run(args, env={**os.environ, **env}, text=True, capture_output=True)
    output = result.stdout + result.stderr
    if bool(result.returncode) != bool(reject) or any(part not in output for part in reject):
        raise RuntimeError(f"unexpected result from {args!r}, expected {reject!r}\n{output}")
    return result.stdout


def check_adapters(folder: Path) -> None:
    """Regenerate the example and reject changes that violate its Lean or Rust contract."""
    reader = ("lean", "--run", "../../lake/Generate.lean", "Labels")
    source = Path("Labels.lean").read_text()
    search = run("lake", "env", "printenv", "LEAN_PATH").strip()
    local = os.pathsep.join([str(folder), search])
    interface = folder / "Labels.olean"
    lean_file = folder / "Labels.lean"

    def generate(old: str = "", new: str = "", *reject: str) -> str:
        if old and old not in source:
            raise ValueError(f"missing test input {old!r} in Labels.lean")
        lean_file.write_text(source.replace(old, new, 1))
        run("lean", f"--root={folder}", "-o", interface, lean_file, LEAN_PATH=search)
        return run(*reader, interface, LEAN_PATH=local, reject=reject)

    original = Path(run("lake", "query", "+Labels:olean").strip())
    expected = run(*reader, original, LEAN_PATH=search)
    if generate() != expected:
        raise RuntimeError("regenerating the same interface changed the adapters")
    run(*reader, original, LEAN_PATH=local, reject=("different compiled interface",))
    # All leaves pass through both command elaborators. Check the exact Lean
    # signatures against the declared fields, independently of the renderers.
    generate(
        source,
        """import LeanRs
structure Packet where
  small : UInt8 × UInt16 × UInt32 × UInt64
  signed : Int8 × Int16 × Int32 × Int64
  misc : Bool × Char × Float × Unit × String
  large : ByteArray × Nat × Int
rust_type Packet
abbrev Wire := (UInt8 × UInt16 × UInt32 × UInt64) × (Int8 × Int16 × Int32 × Int64) ×
  (Bool × Char × Float × Unit × String) × (ByteArray × Nat × Int)
def echo (xs : Except (Option Packet) (Array Packet)) := xs
rust_export test_export echo
rust_extern test_import fetch : Except (Option Packet) (Array Packet) → IO (Array Packet)
example : Except (Option Wire) (Array Wire) → Except (Option Wire) (Array Wire) := echo.leanRsWire
example : Except (Option Wire) (Array Wire) → IO (Array Wire) := fetch.leanRsWire
""",
    )
    # Both integers occupy object slots. A hand-written encoder must still
    # agree with the representation derived from the fields.
    generate(
        source,
        """import LeanRs
structure Counter where
  count : Nat
def Counter.leanRsEncode (c : Counter) : Int := c.count
def Counter.leanRsDecode (i : Int) : Counter := ⟨i.toNat⟩
rust_extern test_bump bump : Counter → IO Counter
""",
        "Counter",
        "incompatible encoder representation",
    )
    generate("label : String", "label : @& String", "Labels.normalize", "owned parameter")
    generate("label : String", "label : Array (Option (List Nat))", "Labels.normalize", "parameter", "List")
    generate("label : String", "label : @& (Array String)", "Labels.normalize", "owned parameter")
    generate("label : String", "label : (UInt8 → UInt8)", "Labels.normalize", "unsupported parameter")
    generate("IO String", "IO (Array (IO UInt8))", "Labels.normalize", "result", "IO")
    too_deep = "Option (" * 32 + "String" + ")" * 32
    generate("IO String", f"IO ({too_deep})", "Labels.normalize", "result type nesting exceeds 32")
    generate("IO String", "IO (Fin label.length)", "Labels.normalize", "dependent result")
    generate("IO String", "Except String String", "Labels.normalize", "expected an IO result")
    generate("demo_labels_unwind", "demo_labels_next", "both define demo_labels_next")
    generate("demo_labels_unwind", "bad-name", "Labels.unwind", "invalid or reserved")
    generate("demo_labels_unwind", "lean_inc", "Labels.unwind", "invalid or reserved")
    generate("opaque next", "unsafe opaque next", "Labels.next", "safe, monomorphic")
    generate("opaque next", "opaque «bad-name»", "expected simple ASCII names")
    for name, typ in [
        ("index", "LeanRs.Resource Index"),
        ("query", "String"),
        ("visit", "UInt64 × String → IO Bool"),
    ]:
        generate(f"{name} : {typ}", f"{name} : @& ({typ})", "Labels.search", "owned parameter")
    generate("→ IO Bool", "→ Bool", "Labels.search", "expected an IO result")
    generate("→ IO Bool", "→ IO (List Bool)", "Labels.search", "callback result")
    generate("visit : UInt64", "visit : List UInt64", "Labels.search", "callback parameter")
    # The resource and the visitor each have one position, even when the
    # other is absent. Reject malformed declarations before emitting Rust.
    for signature, position, reason in [
        ("String → LeanRs.Resource Index → IO Bool", 2, "resource must be first"),
        ("LeanRs.Resource Index → LeanRs.Resource Index → IO Bool", 2, "resource must be first"),
        ("(String → IO Bool) → String → IO Bool", 1, "visitor must be last"),
        ("String → (UInt8 → String → IO Bool) → IO Bool", 2, "one callback parameter"),
        ("String → ((@& String) → IO Bool) → IO Bool", 2, "owned parameter"),
        ("String → (@& String) → IO Bool", 2, "owned parameter"),
        ("String → Option (LeanRs.Resource Index) → IO Bool", 2, "unsupported"),
        ("String → List UInt8 → IO Bool", 2, "unsupported"),
        ("String → UInt64 → IO (LeanRs.Resource Index)", 2, "constructor"),
        ("UInt64 → " * 13 + "IO UInt64", 13, "limit of 12"),
    ]:
        generate(
            "end Labels",
            f'@[extern "test_invalid"] opaque invalid : {signature}\nend Labels',
            "Labels.invalid",
            f"parameter {position}",
            reason,
        )
    generate("Resource Index", "Resource (Option Index)", "concrete named resource tag")
    generate(
        "end Labels",
        'structure Other.Index where\n@[extern "other"] opaque other (s : String) : '
        "IO (LeanRs.Resource Other.Index)\nend Labels",
        "both name the same Rust resource",
    )
    generate(
        "end Labels",
        '@[extern "other"] opaque Extra.next (s : String) : IO String\nend Labels',
        "both map to Rust function next",
    )
    generate(source, "def other := 1", "no @[extern]")
    renamed = generate("demo_labels_normalize", "demo_labels_changed")
    if '"demo_labels_changed"' not in renamed or '"demo_labels_normalize"' in renamed:
        raise RuntimeError("generator ignored a changed symbol")

    # The field and constructor are identified before any Rust source is produced.
    for edit, details in [
        ("quantity : List Nat", ("Item.mk.quantity", "List")),
        ("quantity : Fin payloadSize", ("dependent",)),
    ]:
        changed = source.replace("quantity : Nat", edit)
        if "payloadSize" in edit:
            changed = changed.replace("label : String", "payloadSize : Nat")
        lean_file.write_text(changed)
        run("lean", f"--root={folder}", lean_file, LEAN_PATH=search, reject=details)
    lean_file.write_text("import LeanRs\ninductive Tree where | leaf | node (child : Tree)\nrust_type Tree\n")
    run("lean", f"--root={folder}", lean_file, LEAN_PATH=search, reject=("Tree", "nonrecursive"))

    def check_rust(adapters: str, *reject: str) -> None:
        path = folder / "adapters.rs"
        path.write_text(adapters)
        # CI forces color, which inserts escape sequences inside types such as fn(u64).
        run("cargo", "check", "--color=never", "--locked", "--lib", LEAN_RS_ADAPTERS=path, reject=reject)

    check_rust(expected)
    # Exercise the full arity, counting both scoped borrows. Unlike a
    # product, each ordinary argument here occupies its own native slot.
    widest = "LeanRs.Resource Index → " + "UInt64 → " * 10 + "(String → IO Bool) → IO UInt64"
    check_rust(
        generate("end Labels", f'@[extern "test_wide"] opaque wide : {widest}\nend Labels')
        + "fn wide(_: &Index, "
        + "_: u64, " * 10
        + "_: &dyn Fn(String) -> Result<bool, String>) -> Result<u64, String> { Ok(0) }"
    )
    check_rust(
        generate("Item → UInt64 → IO", "Item → Int64 → IO"),
        "Labels.check_row",
        "mismatched types",
    )
    check_rust(generate("label : String", "label : UInt64"), "Labels.normalize", "fn(u64)", "mismatched types")
    check_rust(generate("IO String", "IO UInt64"), "Labels.normalize", "Result<u64", "mismatched types")
    # An Int64 and a UInt64 use the same native slot. So do all arrays.
    check_rust(generate("value : UInt64", "value : Int64"), "Labels.next", "fn(i64)", "mismatched types")
    check_rust(
        generate("rows : Array (UInt64 × Option String)", "rows : Array (UInt64 × Option Int8)"),
        "Labels.normalize_batch",
        "Option<i8>",
        "mismatched types",
    )
    check_rust(
        generate("bytes : ByteArray", "bytes : Array UInt8"), "Labels.reverse_bytes", "Vec<u8>", "mismatched types"
    )
    check_rust(generate("n : Nat", "n : Int"), "Labels.next_nat", "mismatched types")
    check_rust(generate("quantity : Nat", "amount : Nat"), "no field", "quantity")
    check_rust(generate("| clear", "| empty"), "Clear", "Change")
    check_rust(generate("visit : UInt64", "visit : Int64"), "Labels.search", "mismatched types")
    check_rust(generate("→ IO Bool", "→ IO UInt8"), "Labels.search", "mismatched types")

    # Compile the actual handler signatures. Neither form of visitor can
    # outlive the call or run on a Rust worker.
    def reject_escape(name: str, params: str, statement: str, diagnostic: str) -> None:
        check_rust(
            expected.replace(f"super::r#{name};", "super::escape;")
            + f"fn escape({params}) -> Result<u64, String> {{ {statement} Ok(0) }}",
            diagnostic,
        )

    reject_escape("index_size", "index: &Index", "let _: &'static Index = index;", "lifetime may not live long enough")
    visitor = "dyn Fn((u64, String)) -> Result<bool, String>"
    for name, inputs in [("search", "_: &Index, _: String"), ("stream", "_: Vec<String>")]:
        params = f"{inputs}, visit: &{visitor}"
        reject_escape(name, params, f"let _: &'static {visitor} = visit;", "lifetime may not live long enough")
        reject_escape(name, params, "std::thread::scope(|s| { s.spawn(|| visit((0, String::new()))); });", "Sync")
    check_rust(
        expected
        + """
fn thread_local_state() {
    let _entry = lean_rs::entry::resource::create::<(), std::rc::Rc<()>, _>;
}
""",
        "Send",
        "Sync",
    )
    # A handler cannot turn a scoped Lean name into a permanent one.
    check_rust(
        expected
        + """
fn escape() {
    let _entry = lean_rs::entry::io::<lean_rs::LeanName<'static>, (), _>;
}
""",
        "LeanAbi",
        "not general enough",
    )


if __name__ == "__main__":
    os.chdir(Path(__file__).resolve().parent)
    subprocess.run(["lake", "exe", "demo"], check=True)
    subprocess.run(["lake", "exe", "ownership"], check=True)
    subprocess.run(["lake", "exe", "search"], check=True)
    with tempfile.TemporaryDirectory(dir=Path.cwd()) as directory:
        check_adapters(Path(directory))
