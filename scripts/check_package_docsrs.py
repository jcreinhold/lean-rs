#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]
BINDINGS = [
    "lean-rs-abi",
    "lean-rs-sys",
    "lean-toolchain",
    "lean-rs-runtime",
    "lean-rs",
]
HOST = [
    "lean-rs-host-contract",
    "lean-rs-host-native",
    "lean-rs-host",
    "lean-rs-worker-protocol",
    "lean-rs-worker-parent",
    "lean-rs-worker-child",
]
CRATES = BINDINGS + HOST
COMPAT = {"lean-rs-host-contract", "lean-rs-host-native"}


def crate_manifest(crate: str) -> pathlib.Path:
    return ROOT / "crates" / crate / "Cargo.toml"


def fail(message: str) -> None:
    print(f"package check: {message}", file=sys.stderr)
    raise SystemExit(1)


def run(
    command: list[str], *, env: dict[str, str] | None = None, capture: bool = False
) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            command,
            cwd=ROOT,
            env=env,
            text=True,
            stdout=subprocess.PIPE if capture else None,
            stderr=subprocess.PIPE if capture else None,
            check=True,
        )
    except subprocess.CalledProcessError as error:
        if error.stdout:
            sys.stdout.write(error.stdout)
        if error.stderr:
            sys.stderr.write(error.stderr)
        raise


def read_toml(path: pathlib.Path) -> dict:
    with path.open("rb") as fh:
        return tomllib.load(fh)


def package_workspace(allow_dirty: bool) -> str:
    command = ["cargo", "package", "--workspace", "--no-verify"]
    if allow_dirty:
        command.append("--allow-dirty")
    result = run(command, capture=True)
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    return result.stdout + result.stderr


def check_docs_rs_metadata() -> str:
    root_manifest = read_toml(ROOT / "Cargo.toml")
    version = root_manifest["workspace"]["package"]["version"]

    for crate in CRATES:
        manifest = read_toml(crate_manifest(crate))
        metadata = manifest["package"].get("metadata", {})
        docs_rs = metadata.get("docs", {}).get("rs")
        if not docs_rs:
            fail(f"{crate} is missing [package.metadata.docs.rs]")
        if docs_rs.get("default-target") != "x86_64-unknown-linux-gnu":
            fail(f"{crate} must set docs.rs default-target to x86_64-unknown-linux-gnu")
        if docs_rs.get("targets") != []:
            fail(
                f"{crate} must set docs.rs targets = [] to avoid cross-target doc builds"
            )

    return version


def package_contents(version: str, package_dir: pathlib.Path) -> None:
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
        "lean-rs-host-contract": [
            "Cargo.toml",
            "README.md",
            "src/lib.rs",
            "src/host_shim_abi.rs",
        ],
        "lean-toolchain": [
            "Cargo.toml",
            "README.md",
            "build.rs",
            "src/build_helpers.rs",
            "src/bindings.rs",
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
        "lean-rs-host-native": [
            "Cargo.toml",
            "LICENSE-APACHE",
            "LICENSE-MIT",
            "README.md",
            "build.rs",
            "src/lib.rs",
            "src/host_bridge.rs",
            "src/host_bridge/import_transaction.rs",
            "src/module/trusted.rs",
            "src/module/worker_bindings.rs",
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
        "lean-rs-host": [
            "Cargo.toml",
            "README.md",
            "build.rs",
            "benches/session.rs",
            "examples/tour.rs",
            "shims/lean-rs-host-shims/LeanRsHostShims.lean",
            "shims/lean-rs-host-shims/lakefile.lean",
            "shims/lean-rs-interop-shims/LeanRsInterop.lean",
            "src/host/mod.rs",
            "tests/progress.rs",
        ],
        "lean-rs-worker-protocol": [
            "Cargo.toml",
            "README.md",
            "src/lib.rs",
            "src/protocol.rs",
            "src/types.rs",
        ],
        "lean-rs-worker-parent": [
            "Cargo.toml",
            "README.md",
            "src/capability.rs",
            "src/lib.rs",
        ],
        "lean-rs-worker-child": [
            "Cargo.toml",
            "README.md",
            "build.rs",
            "examples/memory_cycling.rs",
            "src/bin/lean-rs-worker-child.rs",
            "src/child.rs",
            "src/lib.rs",
            "tests/host_handle.rs",
            "tests/loader_regressions.rs",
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
        if crate in BINDINGS:
            for name in names:
                rel = name.removeprefix(prefix)
                if rel.startswith("src/host_bridge/") or rel in {
                    "src/host_bridge.rs", "src/host_shim_abi.rs",
                    "src/module/trusted.rs", "src/module/worker_bindings.rs",
                }:
                    fail(f"{crate} still packages host code in {rel}")
                if crate != "lean-rs-runtime" and rel.startswith("src/runtime/"):
                    fail(f"{crate} still packages a runtime implementation in {rel}")


def template_package_contents() -> None:
    result = run(
        [
            "cargo",
            "package",
            "--manifest-path",
            "templates/shipped-lean-crate/Cargo.toml",
            "--allow-dirty",
            "--list",
        ],
        capture=True,
    )
    sys.stdout.write(result.stderr)
    template_files = set(result.stdout.splitlines())
    for rel in [
        "build.rs",
        "examples/worker.rs",
        "lean/ShipLeanDemo.lean",
        "lean/lakefile.lean",
        "lean/lean-toolchain",
        "lean/lake-manifest.json",
        "src/bin/shipped_lean_crate_worker.rs",
        "src/main.rs",
    ]:
        if rel not in template_files:
            fail(f"shipped-lean-crate package list is missing {rel}")


def release_docs_exist() -> None:
    baselines = [f"docs/api-review/{crate}-public.txt" for crate in CRATES if crate != "lean-rs-abi"]
    for rel in ["docs/architecture.md", *baselines]:
        if not (ROOT / rel).is_file():
            fail(f"release documentation is missing {rel}")


def check_lake_import(root: pathlib.Path, env: dict[str, str]) -> None:
    """The importing application needs neither a Cargo manifest nor linker flags."""
    app = root / "consumer"
    app.mkdir()
    (app / "lakefile.toml").write_text(
        'name = "consumer"\n'
        '[[require]]\nname = "demo"\npath = "../examples/lean-calls-rust"\n'
        '[[lean_exe]]\nname = "consumer"\nroot = "Main"\n',
        encoding="utf-8",
    )
    (app / "Main.lean").write_text(
        'import Labels\n\n'
        'def main : IO Unit := do\n'
        '  unless (← Labels.normalize "  CAFÉ λ  ") == "café λ" do\n'
        '    throw (IO.userError "unexpected Rust result")\n',
        encoding="utf-8",
    )
    subprocess.run(["lake", "exe", "consumer"], cwd=app, env=env, check=True)


def native_environment(target: pathlib.Path) -> dict[str, str]:
    # The extension deliberately panics. As in the native test suite, avoid
    # walking the Lean stack in the default Rust panic hook on Linux.
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), RUST_BACKTRACE="0")
    for key in list(env):
        if key.startswith(("LEAN_RS_TEST_", "DYLD_")) or key in {
            "LD_LIBRARY_PATH", "LD_PRELOAD", "LEAN_PATH", "LEAN_SRC_PATH", "DOCS_RS"
        }:
            del env[key]
    return env


def check_resolution(
    label: str, graph: dict, expected: dict[str, pathlib.Path], *, compatibility: bool = False
) -> None:
    """Reject registry fallbacks, duplicate runtime packages and extra native link owners."""
    actual = sorted(
        (pkg["name"], pathlib.Path(pkg["manifest_path"]).parent)
        for pkg in graph["packages"]
        if pkg["name"].startswith("lean-rs") or pkg["name"] == "lean-toolchain"
    )
    if actual != sorted(expected.items()):
        fail(f"{label} selected the wrong candidate packages: {actual}")
    links = [pkg["name"] for pkg in graph["packages"] if pkg["links"] == "leanshared"]
    if links != ["lean-rs-sys"]:
        fail(f"{label} has unexpected leanshared link owners: {links}")
    # Use package IDs so renamed dependencies still identify their real owner.
    names = {pkg["id"]: pkg["name"] for pkg in graph["packages"]}
    required = {
        "lean-rs": {"lean-rs-runtime"},
        "lean-rs-runtime": {"lean-rs-sys"},
        "lean-rs-host-native": {"lean-rs-runtime", "lean-rs-host-contract"},
        "lean-rs-host": {"lean-rs-host-native"},
        "lean-rs-worker-child": {"lean-rs-host-native"},
    }
    if compatibility:
        required["lean-rs"].add("lean-rs-host-native")
    for node in graph["resolve"]["nodes"]:
        crate = names[node["id"]]
        if crate in {"lean-rs", "lean-toolchain"} and ("host-compat" in node["features"]) != compatibility:
            fail(f"{label} selected unexpected features for {crate}: {node['features']}")
        if crate in required:
            direct = {
                names[dep["pkg"]] for dep in node["deps"]
                if any(kind["kind"] is None for kind in dep["dep_kinds"])
            }
            if missing := required[crate] - direct:
                fail(f"{label}: {crate} lacks direct dependencies {sorted(missing)}")


def build_binary(workspace: pathlib.Path, env: dict[str, str], name: str) -> pathlib.Path:
    """Use the selected build's executable even when Cargo has a target triple configured."""
    output = subprocess.check_output(
        ["cargo", "build", "--locked", "-p", name, "--bin", name, "--message-format=json-render-diagnostics"],
        cwd=workspace, env=env,
    )
    binaries = [
        pathlib.Path(row["executable"])
        for row in map(json.loads, output.splitlines())
        if row["reason"] == "compiler-artifact" and row["target"]["name"] == name and row["executable"]
    ]
    if len(binaries) != 1 or not binaries[0].is_file():
        fail(f"expected one built executable for {name}, got {binaries}")
    return binaries[0]


def check_binding_packages(version: str, package_dir: pathlib.Path) -> None:
    """Build two independent consumers from the five unmodified binding tarballs."""
    target = package_dir.parent.resolve()
    env = native_environment(target)

    with tempfile.TemporaryDirectory(dir=target, prefix="binding-packages-") as tmp:
        root = pathlib.Path(tmp)
        crates = root / "crates"
        for name in BINDINGS:
            with tarfile.open(package_dir / f"{name}-{version}.crate") as tar:
                tar.extractall(crates, filter="data")
            (crates / f"{name}-{version}").rename(crates / name)

        shutil.copyfile(ROOT / "lean-toolchain", root / "lean-toolchain")
        for name in ("rust-calls-lean", "lean-calls-rust"):
            app = root / "examples" / name
            shutil.copytree(
                ROOT / "examples" / name,
                app,
                ignore=shutil.ignore_patterns(".lake", "target", "__pycache__"),
            )
            # Cargo normalizes path dependencies in published manifests.
            # Resolve those dependencies to this same unpacked candidate.
            with (app / "Cargo.toml").open("a", encoding="utf-8") as out:
                print("\n[patch.crates-io]", file=out)
                for crate in BINDINGS:
                    print(f'{crate} = {{ path = "../../crates/{crate}" }}', file=out)
            graph = json.loads(subprocess.check_output(
                ["cargo", "metadata", "--format-version", "1", "--locked"],
                cwd=app, env=env,
            ))
            check_resolution(name, graph, {crate: crates / crate for crate in BINDINGS})
            if name == "rust-calls-lean":
                subprocess.run([build_binary(app, env, name)], cwd=app, env=env, check=True)
            else:
                check_lake_import(root, env)
                subprocess.run(["lake", "build"], cwd=app, env=env, check=True)
                subprocess.run([sys.executable, "-B", "check.py"], cwd=app, env=env, check=True)


def unpack_workspaces(
    root: pathlib.Path, version: str, package_dir: pathlib.Path
) -> dict[str, pathlib.Path]:
    """Rehearse separate Cargo workspaces using only distribution inputs."""
    groups = {"bindings": BINDINGS, "host": HOST}
    owners = {crate: root / group for group, crates in groups.items() for crate in crates}
    # Default feature builds need the two compatibility dependencies.
    # Neither of them is present in the direct example builds.
    for group, crates in groups.items():
        workspace = root / group
        workspace.mkdir()
        patches = "\n".join(
            f'{crate} = {{ path = "../{owner.name}/{crate}-{version}" }}'
            for crate, owner in owners.items()
            if group == "host" or crate in BINDINGS or crate in COMPAT
        )
        for crate in crates:
            package = package_dir / f"{crate}-{version}.crate"
            with tarfile.open(package) as tar:
                tar.extractall(workspace, filter="data")
        members = ",\n  ".join(f'"{crate}-{version}"' for crate in crates)
        (workspace / "Cargo.toml").write_text(
            f"""[workspace]
resolver = "3"
members = [
  {members},
]

[patch.crates-io]
{patches}
""",
            encoding="utf-8",
        )
    return owners


def check_link_free(graph: dict) -> None:
    packages = {pkg["id"]: pkg for pkg in graph["packages"]}
    # Follow both build and normal edges. A feature enabled only by the
    # child must never pull in the native link on the parent side.
    nodes = {node["id"]: node for node in graph["resolve"]["nodes"]}
    native = {"lean-rs", "lean-rs-runtime", "lean-rs-sys", "lean-rs-host-native", "lean-rs-host"}
    link_free = {"lean-rs-worker-parent", "lean-rs-worker-protocol", "lean-rs-host-contract"}
    pending = {key for key in graph["workspace_members"] if packages[key]["name"] in link_free}
    if len(pending) != len(link_free):
        fail("missing a link-free member of the host workspace")
    seen = set()
    while pending:
        key = pending.pop()
        seen.add(key)
        if packages[key]["links"] == "leanshared" or packages[key]["name"] in native:
            fail(f"native dependency in parent, protocol or contract: {key}")
        for dep in nodes[key]["deps"]:
            if dep["pkg"] not in seen and any(k["kind"] != "dev" for k in dep["dep_kinds"]):
                pending.add(dep["pkg"])


def check_workspaces(version: str, package_dir: pathlib.Path, *, skip_docs: bool) -> None:
    with tempfile.TemporaryDirectory(dir=package_dir.parent, prefix="package-docsrs-") as tmp:
        owners = unpack_workspaces(pathlib.Path(tmp), version, package_dir)
        cargo_path = shutil.which("cargo")
        if not cargo_path:
            fail("could not locate cargo for packaged workspace checks")
        cargo = pathlib.Path(cargo_path)
        native = native_environment(package_dir.parent)
        paths = {crate: owner / f"{crate}-{version}" for crate, owner in owners.items()}
        metadata = [str(cargo), "metadata", "--format-version", "1"]
        bindings = owners["lean-rs"]
        graph = json.loads(subprocess.check_output(metadata, cwd=bindings, env=native))
        expected = {name: paths[name] for name in [*BINDINGS, *COMPAT]}
        check_resolution("default bindings", graph, expected, compatibility=True)

        host = owners["lean-rs-worker-child"]
        graph = json.loads(subprocess.check_output(metadata, cwd=host, env=native))
        check_resolution("detached host", graph, paths)
        check_link_free(graph)
        build_binary(host, native, "lean-rs-worker-child")
        print("package check: detached host and worker built against one runtime")
        if skip_docs:
            return

        cargo_bin = str(cargo.parent)
        safe_path = os.pathsep.join([cargo_bin, "/usr/bin", "/bin"])
        env = {
            "CARGO_HOME": os.environ.get(
                "CARGO_HOME", str(pathlib.Path.home() / ".cargo")
            ),
            "RUSTUP_HOME": os.environ.get(
                "RUSTUP_HOME", str(pathlib.Path.home() / ".rustup")
            ),
            "HOME": os.environ.get("HOME", str(pathlib.Path.home())),
            "PATH": safe_path,
            "DOCS_RS": "1",
            "CARGO_TARGET_DIR": str(package_dir.parent),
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

        for crate, workspace in owners.items():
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
    parser = argparse.ArgumentParser(
        description="Check lean-rs package contents and docs.rs-mode docs from tarballs."
    )
    parser.add_argument(
        "--allow-dirty",
        action="store_true",
        help="pass --allow-dirty to cargo package; intended for local verification before committing",
    )
    parser.add_argument("--bindings-only", action="store_true", help="run just the native binding consumers")
    parser.add_argument("--skip-docs", action="store_true", help="check both workspaces without building docs")
    args = parser.parse_args()

    version = check_docs_rs_metadata()
    package_log = package_workspace(args.allow_dirty)
    if "warning:" in package_log:
        fail("cargo package emitted an unexpected warning")
    metadata = run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], capture=True
    )
    package_dir = (
        pathlib.Path(json.loads(metadata.stdout)["target_directory"]) / "package"
    )
    package_contents(version, package_dir)
    template_package_contents()
    release_docs_exist()
    check_binding_packages(version, package_dir)
    print("package check: native consumers passed")
    if args.bindings_only:
        return
    check_workspaces(version, package_dir, skip_docs=args.skip_docs)
    if not args.skip_docs:
        print("package check: docs.rs tarball simulation passed")


if __name__ == "__main__":
    main()
