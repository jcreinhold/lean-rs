#!/usr/bin/env python3
"""Verify release archives, native applications and docs.rs builds for lean-rs."""

import argparse
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path
from typing import Never, TypedDict

if __package__:
    from .check_binding_contract import check_contract
    from .check_lake_consumer import check_installed, pin_sources, run_relocated
    from .package_workspaces import BINDINGS, ROOT, package_workspaces
    from .package_workspaces import ORDER as CRATES
else:
    from check_binding_contract import check_contract
    from check_lake_consumer import check_installed, pin_sources, run_relocated
    from package_workspaces import BINDINGS, ROOT, package_workspaces
    from package_workspaces import ORDER as CRATES

BASELINE = "v0.18.2"
BASELINE_COMMIT = "4a8b456c790db89271ddf1c632a2e495cf4615b0"
EXAMPLES = ("rust-calls-lean", "lean-calls-rust")


def fail(message: str) -> Never:
    """Report a failed package check and exit with status 1."""
    print(f"package check: {message}", file=sys.stderr)
    raise SystemExit(1)


def check_docs_rs_metadata() -> str:
    """Require single-target docs.rs builds and return the workspace version."""
    with (ROOT / "Cargo.toml").open("rb") as manifest:
        version: str = tomllib.load(manifest)["workspace"]["package"]["version"]

    for crate in CRATES:
        with (ROOT / "crates" / crate / "Cargo.toml").open("rb") as manifest:
            metadata = tomllib.load(manifest)["package"].get("metadata", {})
        docs_rs = metadata.get("docs", {}).get("rs")
        if not docs_rs:
            fail(f"{crate} is missing [package.metadata.docs.rs]")
        if docs_rs.get("default-target") != "x86_64-unknown-linux-gnu":
            fail(f"{crate} must set docs.rs default-target to x86_64-unknown-linux-gnu")
        if docs_rs.get("targets") != []:
            fail(f"{crate} must set docs.rs targets = [] to avoid cross-target doc builds")

    return version


def package_contents(version: str, package_dir: Path) -> None:
    """Check required files and keep host code and duplicate runtimes out of the archives."""
    required = {
        "lean-rs-abi": [
            "Cargo.toml",
            "README.md",
            "src/lib.rs",
            "src/consts.rs",
            "src/signature.rs",
            "src/supported.rs",
        ],
        "lean-rs-sys": [
            "Cargo.toml",
            "README.md",
            "build.rs",
            "src/lib.rs",
            "src/supported.rs",
            "tests/linkage.rs",
        ],
        "lean-toolchain": [
            "Cargo.toml",
            "README.md",
            "build.rs",
            "src/build_helpers.rs",
            "src/bindings.rs",
            "src/Shape.lean",
            "src/export_types.lean",
            "src/export_types/mapping.rs",
            "src/diagnostics.rs",
            "src/fingerprint.rs",
            "src/source_package.rs",
        ],
        "lean-rs-runtime": [
            "Cargo.toml",
            "LICENSE-APACHE",
            "LICENSE-MIT",
            "README.md",
            "build.rs",
            "src/lib.rs",
            "src/entry.rs",
            "src/module/capability.rs",
            "src/module/preflight.rs",
            "src/runtime/init.rs",
        ],
        "lean-rs": [
            "Cargo.toml",
            "README.md",
            "build.rs",
            "src/lib.rs",
            "benches/hot_paths.rs",
            "examples/interop_callback.rs",
            "examples/string_streaming.rs",
        ],
    }

    for crate in CRATES:
        package = package_dir / f"{crate}-{version}.crate"
        if not package.is_file():
            fail(f"missing packaged tarball {package}")
        with tarfile.open(package) as tar:
            names = set(tar.getnames())
        prefix = f"{crate}-{version}/"
        for rel in required[crate]:
            if prefix + rel not in names:
                fail(f"{crate} package is missing {rel}")
        for name in names:
            rel = name.removeprefix(prefix)
            if rel.startswith("src/host_bridge/") or rel in {
                "src/host_bridge.rs",
                "src/host_shim_abi.rs",
                "src/module/trusted.rs",
                "src/module/worker_bindings.rs",
            }:
                fail(f"{crate} still packages host code in {rel}")
            if crate != "lean-rs-runtime" and rel.startswith("src/runtime/"):
                fail(f"{crate} still packages a runtime implementation in {rel}")


def release_docs_exist() -> None:
    """Require the architecture guide and each published API baseline."""
    baselines = [f"docs/api-review/{crate}-public.txt" for crate in CRATES if crate != "lean-rs-abi"]
    for rel in ["docs/architecture.md", *baselines]:
        if not (ROOT / rel).is_file():
            fail(f"release documentation is missing {rel}")


def stage_lake_package(root: Path) -> str:
    """Pin only the distributable Lake sources. No checkout or demo is visible at this revision."""
    files = [
        "lakefile.lean",
        "lake-manifest.json",
        "lake/Generate.lean",
        "lake/GenerateMapping.lean",
        "lean-toolchain",
        "LeanRs.lean",
        "LeanRs/RoundTrip.lean",
        "LeanRs/Shape.lean",
        "LeanRs/Render.lean",
        "LeanRs/Rust.lean",
        "LICENSE-MIT",
        "LICENSE-APACHE",
    ]
    for name in files:
        (root / name).parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(ROOT / name, root / name)

    return pin_sources(root, files)


def check_first_order(app: Path, env: dict[str, str]) -> None:
    """Exercise every scalar slot and boxed IO result in the disposable guide package."""
    interface = []
    rust = ["#![deny(unsafe_code)]", 'include!(env!("LEAN_RS_ADAPTERS"));']
    main = ["import TextAPI", "def main : IO Unit := do"]
    for lean_type, rust_type, value in [
        ("UInt8", "u8", "255"),
        ("UInt16", "u16", "65535"),
        ("UInt32", "u32", "4294967295"),
        ("UInt64", "u64", "18446744073709551615"),
        ("Int8", "i8", "-128"),
        ("Int16", "i16", "-32768"),
        ("Int32", "i32", "-2147483648"),
        ("Int64", "i64", "-9223372036854775808"),
        ("Bool", "bool", "true"),
        ("Char", "char", "'𝄞'"),
        ("Float", "f64", "-0.25"),
        ("Unit", "()", "()"),
    ]:
        name = f"roundtrip_{lean_type.lower()}"
        interface.append(f'@[extern "words_{name}"] opaque {name} (x : {lean_type}) : IO {lean_type}')
        # Check the value on both sides. Two inverse conversion mistakes can cancel.
        rust.append(f"pub fn {name}(x: {rust_type}) -> Result<{rust_type}, String> {{ assert_eq!(x, {value}); Ok(x) }}")
        main.append(f'  unless (← {name} ({value})) == ({value}) do throw (IO.userError "{lean_type}")')

    # Both branches of an Except are ordinary data inside an IO success.
    ty = "Except Int8 (Array (Option (Char × Float)))"
    interface.append(f'@[extern "words_echo"] opaque echo (x : {ty}) : IO ({ty})')
    rust.extend(
        [
            "type Payload = Result<Vec<Option<(char, f64)>>, i8>;",
            "pub fn echo(x: Payload) -> Result<Payload, String> { Ok(x) }",
        ]
    )
    main.extend(
        [
            "  let values : Array (Option (Char × Float)) := #[none, some ('λ', -0.25)]",
            '  let .ok xs ← echo (.ok values) | throw (IO.userError "lost success")',
            '  unless xs == values do throw (IO.userError "changed nested value")',
            '  let .error code ← echo (.error (-128)) | throw (IO.userError "lost error")',
            '  unless code == -128 do throw (IO.userError "changed error")',
        ]
    )
    for name, lines in [("TextAPI.lean", interface), ("src/lib.rs", rust), ("Main.lean", main)]:
        (app / name).write_text("\n".join(lines) + "\n", encoding="utf-8")
    subprocess.run(["lake", "exe", "words"], cwd=app, env=env, check=True)


def check_fresh_extension(root: Path, rev: str, version: str, env: dict[str, str]) -> None:
    """Build a new library using just a pinned Lake dependency and the packaged bindings."""
    # Use the guide itself as the new package. Substitute only the dependency
    # sources and isolate the project from the enclosing Cargo workspace.
    guide = (ROOT / "docs/lean-calls-rust.md").read_text(encoding="utf-8")
    files = dict(re.findall(r"^### `([^`]+)`\n\n```\w+\n(.*?)^```$", guide, re.M | re.S))
    if set(files) != {"TextAPI.lean", "Main.lean", "lakefile.toml", "Cargo.toml", "src/lib.rs"}:
        fail("expected the five example files in docs/lean-calls-rust.md")
    url = "https://github.com/jcreinhold/lean-rs.git"
    files["lakefile.toml"] = files["lakefile.toml"].replace(
        f'git = "{url}"\nrev = "REVISION"', f'git = "{root.as_uri()}"\nrev = "{rev}"'
    )
    if tomllib.loads(files["lakefile.toml"])["require"][0].get("rev") != rev:
        fail("the guide must build with the pinned Lake package")
    files["Cargo.toml"] = files["Cargo.toml"].replace(f'git = "{url}", rev = "REVISION"', f'version = "={version}"')
    dependencies = tomllib.loads(files["Cargo.toml"])["dependencies"]
    if dependencies != {"lean-rs": {"version": f"={version}", "default-features": False}}:
        fail("the guide must pin only lean-rs at the same revision as Lake")
    files["Cargo.toml"] += "\n[workspace]\n\n[patch.crates-io]\n" + "".join(
        f'{crate} = {{ path = "{root / "crates" / crate}" }}\n' for crate in BINDINGS
    )
    app = root / "words"
    (app / "src").mkdir(parents=True)
    shutil.copyfile(root / "lean-toolchain", app / "lean-toolchain")
    for name, contents in files.items():
        (app / name).write_text(contents, encoding="utf-8")
    graph = _cargo_graph(app, env, "--offline")
    check_resolution("fresh extension", graph, {crate: root / "crates" / crate for crate in BINDINGS})

    def check(expected: str) -> None:
        subprocess.run(["lake", "build"], cwd=app, env=env, check=True)
        result = subprocess.check_output(["lake", "exe", "words"], cwd=app, env=env, text=True)
        if result.strip() != expected:
            fail(f"expected {expected!r} after building the extension, got {result!r}")

    check("café λ")
    installed = pin_sources(app, [*files, "Cargo.lock", "lean-toolchain", "lake-manifest.json"])
    check_installed(app, installed, files, env)
    (app / "src/lib.rs").write_text(files["src/lib.rs"].replace("to_lowercase", "to_uppercase"))
    check("CAFÉ Λ")
    interface = app / "TextAPI.lean"
    declaration = files["TextAPI.lean"]
    interface.write_text(declaration.replace("rust_extern normalize", "rust_extern words_normalize normalize"))
    check("CAFÉ Λ")
    interface.write_text(declaration.replace("String → IO", "(@& String) → IO"))
    rejected = subprocess.run(["lake", "build"], cwd=app, env=env, capture_output=True, text=True)
    output = rejected.stdout + rejected.stderr
    if not rejected.returncode or "normalize: expected an owned parameter" not in output:
        fail(f"expected rejection of a borrowed parameter\n{output}")
    check_first_order(app, env)


def check_lake_import(root: Path, env: dict[str, str]) -> None:
    """The importing application needs neither a Cargo manifest nor linker flags."""
    app = root / "consumer"
    app.mkdir()
    (app / "lakefile.toml").write_text(
        'name = "consumer"\n'
        '[[require]]\nname = "demo"\npath = "../examples/lean-calls-rust"\n'
        '[[lean_exe]]\nname = "consumer"\nroot = "Main"\n',
        encoding="utf-8",
    )
    shutil.copyfile(ROOT / "fixtures/bindings/Consumer.lean", app / "Main.lean")
    subprocess.run(["lake", "exe", "consumer"], cwd=app, env=env, check=True)


def native_environment(target: Path) -> dict[str, str]:
    """Run native consumers without test fixtures or loader overrides."""
    # The extension deliberately panics. As in the native test suite, avoid
    # walking the Lean stack in the default Rust panic hook on Linux.
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), RUST_BACKTRACE="0")
    for key in list(env):
        if key.startswith(("LEAN_RS_TEST_", "DYLD_")) or key in {
            "LD_LIBRARY_PATH",
            "LD_PRELOAD",
            "LEAN_PATH",
            "LEAN_SRC_PATH",
            "DOCS_RS",
        }:
            del env[key]
    return env


class _Package(TypedDict):
    id: str
    name: str
    manifest_path: str
    source: str | None
    links: str | None


class _Dependency(TypedDict):
    pkg: str
    dep_kinds: list[dict[str, str | None]]


class _Node(TypedDict):
    id: str
    deps: list[_Dependency]


class _Resolution(TypedDict):
    nodes: list[_Node]


class _CargoGraph(TypedDict):
    packages: list[_Package]
    resolve: _Resolution


def _cargo_graph(workspace: Path, env: dict[str, str], *flags: str, cargo: str = "cargo") -> _CargoGraph:
    """Read the graph with the same working directory and environment as the consumer."""
    command = [cargo, "metadata", "--format-version", "1", *flags]
    return json.loads(subprocess.check_output(command, cwd=workspace, env=env))


def check_resolution(label: str, graph: _CargoGraph, expected: dict[str, Path]) -> None:
    """Reject registry fallbacks, duplicate runtime packages and extra native link owners."""
    actual = sorted(
        (pkg["name"], pkg["source"] or str(Path(pkg["manifest_path"]).parent))
        for pkg in graph["packages"]
        if pkg["name"].startswith("lean-rs") or pkg["name"] == "lean-toolchain"
    )
    if actual != sorted((name, str(path)) for name, path in expected.items()):
        fail(f"{label} selected the wrong candidate packages: {actual}")
    links = [pkg["name"] for pkg in graph["packages"] if pkg["links"] == "leanshared"]
    if links != ["lean-rs-sys"]:
        fail(f"{label} has unexpected leanshared link owners: {links}")
    # Use package IDs so renamed dependencies still identify their real owner.
    names = {pkg["id"]: pkg["name"] for pkg in graph["packages"]}
    required = {
        "lean-rs": {"lean-rs-runtime"},
        "lean-rs-runtime": {"lean-rs-sys"},
    }
    for node in graph["resolve"]["nodes"]:
        crate = names[node["id"]]
        if crate in required:
            direct = {
                names[dep["pkg"]] for dep in node["deps"] if any(kind["kind"] is None for kind in dep["dep_kinds"])
            }
            if missing := required[crate] - direct:
                fail(f"{label}: {crate} lacks direct dependencies {sorted(missing)}")


def build_binary(workspace: Path, env: dict[str, str], name: str) -> Path:
    """Use the selected build's executable even when Cargo has a target triple configured."""
    output = subprocess.check_output(
        ["cargo", "build", "--locked", "-p", name, "--bin", name, "--message-format=json-render-diagnostics"],
        cwd=workspace,
        env=env,
    )
    binaries = [
        Path(row["executable"])
        for row in map(json.loads, output.splitlines())
        if row["reason"] == "compiler-artifact" and row["target"]["name"] == name and row["executable"]
    ]
    if len(binaries) != 1 or not binaries[0].is_file():
        fail(f"expected one built executable for {name}, got {binaries}")
    return binaries[0]


def check_record_change(app: Path, env: dict[str, str]) -> None:
    """A rename preserves the wire type but must invalidate a Rust caller using the old field."""
    module = app / "lean" / "Demo.lean"
    module.write_text(module.read_text(encoding="utf-8").replace("quantity", "amount"), encoding="utf-8")
    changed = subprocess.run(
        ["cargo", "build", "--locked"],
        cwd=app,
        env=env,
        capture_output=True,
        text=True,
    )
    if not changed.returncode or not all(part in changed.stderr for part in ("no field", "quantity", "Item")):
        fail(f"expected a Rust field error after changing Item.quantity\n{changed.stderr}")


def baseline_examples() -> bytes:
    """Read only the released applications, never the old binding or Lake package."""
    git = ["git", "--no-replace-objects"]
    tag = subprocess.run(
        [*git, "rev-parse", "--verify", "--quiet", f"refs/tags/{BASELINE}^{{commit}}"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if tag.returncode or tag.stdout.strip() != BASELINE_COMMIT:
        fail(f"expected {BASELINE} at {BASELINE_COMMIT}, got {tag.stdout.strip() or 'no tag'}")
    return subprocess.check_output(
        [*git, "archive", f"{BASELINE_COMMIT}:examples", "--", *EXAMPLES],
        cwd=ROOT,
    )


def example_inputs(app: Path) -> dict[Path, tuple[int, bytes]]:
    """Compare applications by relative file name, executable bits and contents."""
    return {
        path.relative_to(app): (path.stat().st_mode & 0o111, path.read_bytes())
        for path in app.rglob("*")
        if path.is_file()
    }


def check_example(app: Path, env: dict[str, str], *, previous: bool) -> None:
    """Verify the dependency graph and run the native applications for one example."""
    root = app.parents[1]
    label = f"{app.parent.name}/{app.name}"
    print(f"package check: running {label}", flush=True)
    # Only the disposable release copy may need to resolve a new binding
    # version. Current examples and all subsequent Cargo builds stay locked.
    flags = () if previous else ("--locked",)
    graph = _cargo_graph(app, env, *flags)
    check_resolution(label, graph, {crate: root / "crates" / crate for crate in BINDINGS})
    if app.name == "rust-calls-lean":
        binary = build_binary(app, env, app.name)
        subprocess.run([binary], cwd=app, env=env, check=True)
        if not previous:
            run_relocated(binary, env)
            check_record_change(app, env)
    elif previous:
        # Run the released executables independently of the old diagnostic tests.
        for executable in ("demo", "ownership", "search"):
            subprocess.run(["lake", "exe", executable], cwd=app, env=env, check=True)
    else:
        check_lake_import(root, env)
        subprocess.run(["lake", "build"], cwd=app, env=env, check=True)
        subprocess.run([sys.executable, "-B", "check.py"], cwd=app, env=env, check=True)


def check_examples(
    root: Path,
    env: dict[str, str],
    baseline: bytes,
    *,
    baseline_only: bool,
) -> None:
    """Stage both releases together and share a run only for identical examples."""
    # Both sets of examples resolve their relative Lake dependency to root.
    # Patch the archives' registry dependencies without editing either manifest.
    (root / ".cargo").mkdir()
    (root / ".cargo/config.toml").write_text(
        "[patch.crates-io]\n" + "".join(f'{name} = {{ path = "crates/{name}" }}\n' for name in BINDINGS),
        encoding="utf-8",
    )
    with tarfile.open(fileobj=io.BytesIO(baseline)) as tar:
        tar.extractall(root / BASELINE, filter="data")
    # Same-named packages can reuse a build script and its generated bindings
    # across checkouts. Give the baseline private intermediates in this run.
    previous_env = {**env, "CARGO_BUILD_BUILD_DIR": str(root / "baseline-build")}
    for name in EXAMPLES:
        previous = root / BASELINE / name
        current = root / "examples" / name
        if baseline_only:
            check_example(previous, previous_env, previous=True)
            continue
        shutil.copytree(
            ROOT / "examples" / name,
            current,
            ignore=shutil.ignore_patterns(".lake", "target", "__pycache__"),
        )
        if example_inputs(previous) == example_inputs(current):
            print(f"package check: {BASELINE}/{name} matches the current example, running once", flush=True)
        else:
            check_example(previous, previous_env, previous=True)
        check_example(current, env, previous=False)


def check_binding_packages(
    version: str,
    package_dir: Path,
    baseline: bytes,
    *,
    baseline_only: bool,
) -> None:
    """Build independent consumers from the five unmodified binding tarballs."""
    target = package_dir.parent.resolve()
    env = native_environment(target)

    with tempfile.TemporaryDirectory(dir=target, prefix="binding-packages-") as tmp:
        root = Path(tmp)
        crates = root / "crates"
        for name in BINDINGS:
            with tarfile.open(package_dir / f"{name}-{version}.crate") as tar:
                tar.extractall(crates, filter="data")
            (crates / f"{name}-{version}").rename(crates / name)

        revision = stage_lake_package(root)
        if not baseline_only:
            check_fresh_extension(root, revision, version, env)
        check_examples(root, env, baseline, baseline_only=baseline_only)
        if not baseline_only:
            check_generator_contract(root, env)


def check_generator_contract(root: Path, env: dict[str, str]) -> None:
    """Compile the fixed generator contract against the same staged crates as the examples."""
    fixture = Path("fixtures/bindings")
    app = root / fixture
    shutil.copytree(ROOT / fixture, app, ignore=shutil.ignore_patterns(".lake", "target", "__pycache__"))
    graph = _cargo_graph(app, env, "--offline")
    check_resolution("binding contract", graph, {name: root / "crates" / name for name in BINDINGS})
    check_contract(app, env)
    print("package check: generator compatibility passed", flush=True)


def unpack_workspace(root: Path, version: str, package_dir: Path) -> None:
    """Assemble a Cargo workspace that resolves all binding dependencies to the archives."""
    patches = []
    for crate in CRATES:
        with tarfile.open(package_dir / f"{crate}-{version}.crate") as tar:
            tar.extractall(root, filter="data")
        patches.append(f'{crate} = {{ path = "{crate}-{version}" }}')
    members = json.dumps([f"{name}-{version}" for name in CRATES])
    (root / "Cargo.toml").write_text(
        f'[workspace]\nresolver = "3"\nmembers = {members}\n\n[patch.crates-io]\n' + "\n".join(patches) + "\n"
    )


def docs_environment(target: Path, cargo: Path) -> dict[str, str]:
    """Emulate docs.rs with Cargo and system tools on PATH and no Lean environment."""
    home = Path.home()
    cargo_bin = str(cargo.parent)
    safe_path = os.pathsep.join([cargo_bin, "/usr/bin", "/bin"])
    env = {
        "CARGO_HOME": os.environ.get("CARGO_HOME", str(home / ".cargo")),
        "RUSTUP_HOME": os.environ.get("RUSTUP_HOME", str(home / ".rustup")),
        "HOME": os.environ.get("HOME", str(home)),
        "PATH": safe_path,
        "DOCS_RS": "1",
        "CARGO_TARGET_DIR": str(target),
        "RUSTDOCFLAGS": "-D warnings",
        "CARGO_TERM_COLOR": os.environ.get("CARGO_TERM_COLOR", "always"),
    }

    # Keep registry access on machines that need a proxy, without inheriting
    # Lean paths or loader settings that would invalidate this check.
    for name in (
        "CARGO_BUILD_JOBS",
        "CARGO_NET_OFFLINE",
        "TMPDIR",
        "CARGO_HTTP_PROXY",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "no_proxy",
    ):
        if name in os.environ:
            env[name] = os.environ[name]
    return env


def check_workspaces(version: str, package_dir: Path, *, skip_docs: bool) -> None:
    """Check the packaged dependency graph before any optional docs.rs builds."""
    cargo_path = shutil.which("cargo")
    if cargo_path is None:
        fail("could not locate cargo for packaged workspace checks")
    cargo = Path(cargo_path)
    target = package_dir.parent
    with tempfile.TemporaryDirectory(dir=target, prefix="package-docsrs-") as tmp:
        workspace = Path(tmp)
        unpack_workspace(workspace, version, package_dir)
        paths = {crate: workspace / f"{crate}-{version}" for crate in CRATES}
        graph = _cargo_graph(workspace, native_environment(target), cargo=str(cargo))
        check_resolution("packaged bindings", graph, paths)
        if skip_docs:
            return

        env = docs_environment(target, cargo)
        for crate in CRATES:
            subprocess.run(
                [
                    str(cargo),
                    "doc",
                    "--locked",
                    "--manifest-path",
                    str(workspace / "Cargo.toml"),
                    "--no-deps",
                    "-p",
                    crate,
                ],
                env=env,
                check=True,
            )


def main() -> None:
    """Select the requested checks and package the workspace once."""
    parser = argparse.ArgumentParser(description="Check lean-rs package contents and docs.rs-mode docs from tarballs.")
    parser.add_argument(
        "--allow-dirty",
        action="store_true",
        help="pass --allow-dirty to cargo package; intended for local verification before committing",
    )
    parser.add_argument("--bindings-only", action="store_true", help="run just the native binding consumers")
    parser.add_argument(
        "--print-baseline-tag", action="store_true", help="print the release tag needed by a shallow checkout and exit"
    )
    parser.add_argument("--baseline-only", action="store_true", help=f"run only the unchanged {BASELINE} applications")
    parser.add_argument("--skip-docs", action="store_true", help="check the workspace without building docs")
    args = parser.parse_args()
    if args.print_baseline_tag:
        print(BASELINE)
        return

    baseline = baseline_examples()
    version = check_docs_rs_metadata()
    package_dir = package_workspaces(args.allow_dirty)
    package_contents(version, package_dir)
    release_docs_exist()
    check_binding_packages(version, package_dir, baseline, baseline_only=args.baseline_only)
    print("package check: native consumers passed")
    if args.bindings_only or args.baseline_only:
        return
    check_workspaces(version, package_dir, skip_docs=args.skip_docs)
    if not args.skip_docs:
        print("package check: docs.rs tarball simulation passed")


if __name__ == "__main__":
    main()
