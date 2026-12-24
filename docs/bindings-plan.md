# A bidirectional Rust and Lean binding

## Where we are

Track current work and acceptance checks in [the type model](https://github.com/jcreinhold/lean-rs/issues/8),
[resources and visitors](https://github.com/jcreinhold/lean-rs/issues/9),
[conversion laws and native invariants](https://github.com/jcreinhold/lean-rs/issues/10),
[package integration](https://github.com/jcreinhold/lean-rs/issues/11) and
[release engineering](https://github.com/jcreinhold/lean-rs/issues/12).
[Milestones](https://github.com/jcreinhold/lean-rs/milestones) give provisional release targets.

The [architecture](architecture.md) describes the current boundaries. The [upgrade guide](../README.md#upgrading-from-016)
covers the move from 0.16. The design notes below preserve the decisions behind that migration.

| Phase | Status at 0.17.0 |
| --- | --- |
| 1–4 | Released. Five binding crates live here. The separate [host repository](https://github.com/jcreinhold/lean-rs-host) owns the contract, native host bridge, sessions and three worker crates. Both workspaces published independently. |
| 5 | Released. Native Lean can call Rust through `lean_rs::entry::io`. The application owns the runtime. |
| 6 | Rust callers can generate checked methods from Lean exports. In 0.17 the reverse generator and Cargo build live in one example. |
| 7 | Both examples run against packaged crates. A second Lake application can import the example. Creating a different Rust-backed library still needs bespoke build code in 0.17. |
| 8 | The initial split and downstream migration shipped. Keep the release checks for later changes. |

## Binding milestones for 0.18 and 0.19

The [Lake package](../lakefile.lean) now supplies the build step for one selected interface module. The
[guide](lean-calls-rust.md) implements `rust_extern normalize : String → IO String`
with an ordinary Rust function. After the initial lockfile setup, `lake build` generates the adapter, checks the
implementation with Cargo and links a native executable. A second application needs only a Lake dependency and
an import. Pin the binding and the Lake generator to the same revision.

Run `uv run --locked python -B scripts/check_package_docsrs.py` on both platforms before releasing. It builds
the guide with a pinned Lake dependency, exercises changes in both languages and runs the Rust-to-Lean package
against the same five candidate crates. Obtain independent review of the generated unsafe entry points.

The 0.18 line introduced the [phase 7](#7-expand-the-type-vocabulary-and-ship-both-package-shapes)
conversions and the shared generator model. The 0.19 line adds inverse proofs, composable arguments
and interactive package support. Both directions accept [the same first-order values](lean-calls-rust.md#first-order-values) and use
`LeanAbi` for each native argument slot. Lean-to-Rust entries take 1 to 12 owned arguments and return `IO`.
The [batch example](../examples/lean-calls-rust/Main.lean) distinguishes a typed `Except` error from an IO error.

Both generators now support [packed bytes and arbitrary-precision integers](lean-calls-rust.md#packed-bytes-and-arbitrary-precision-integers).
Both native examples use [generated record and variant adapters](lean-calls-rust.md#records-and-variants).
Lean owns constructor matching and reconstruction. The generated Rust interface exposes structs and enums.
The [search application](../examples/lean-calls-rust/Search.lean) uses a Lean-owned Rust index and a typed
[visitor scoped to one call](lean-calls-rust.md#rust-resources-and-lean-visitors). Use the matching runtime
from this checkout. Size and membership queries borrow only the index. Streaming needs only a visitor.
Search combines both. The application exercises reentry, concurrent queries, task cancellation and final release.
The [installed application](../scripts/check_lake_consumer.py) checks native execution, interpreter use and
editor loading separately. Lake builds and loads the shared library. Reopening the importing file picks up Rust edits.

## Original migration design

The following design starts from the 0.16 workspace at `b394082`. Phases 1–5 and the first release in phase 8
are historical. One ownership decision changed during implementation. `lean-rs-runtime` owns runtime entry,
conversions, loading and callbacks, while `lean-rs` exposes the public binding.

## What a user should be able to do

A Rust application should be able to call a compiled Lean library. A Lean application should be able to import a library
implemented in Rust. In both cases the author writes ordinary typed functions, uses the build system of the application,
and gets a useful error at the declaration that cannot cross the boundary.

Start with two small, independently buildable packages. Keep them as the examples people read and the consumers CI runs.
The [Rust application](#1-make-the-starting-point-reproducible) exercises an existing checked path. The
[Lean application](#5-prove-lean-can-own-the-application) requires new runtime and build support.

| Application | Author writes | First demonstration | Acceptance |
| --- | --- | --- | --- |
| Rust | A Lake library with `@[export]` definitions and a Cargo build script | `sum_as_string(5, 20)` returns `"25"`, then a nested `IO` result crosses intact | `cargo run` from the package root, with `#![forbid(unsafe_code)]` in application code |
| Lean | A Lean interface, a normal Rust function and a Lake dependency | A Lean executable calls Rust on Unicode text, handles a Rust error and calls again | `lake build` and `lake exe demo` from the package root, with no Rust main or prior callback registration |

Each package must work outside the workspace using only its declared dependencies and the supported toolchains. Neither
should need a prover session, a worker binary, fixture selection variables, handwritten C, raw pointers or
reference-count operations. Run the examples against the packages intended for distribution. A successful test inside
the monorepo alone would miss packaging and dependency mistakes.

## Two repositories, after the code separates

Keep **lean-rs** as the home of language interoperability. Move the theorem-prover host and all three worker crates
together to a **lean-rs-host** repository. Preserve the existing Cargo package names. Give each repository one Cargo
workspace, its own Lean packages, compatibility table, release process and entry page.

| Choice | What it buys | What it costs | Decision |
| --- | --- | --- | --- |
| One repository and workspace | Atomic changes, one lockfile | One release currently ties even simple bindings to worker fixtures and the host's Lean pin | Use while removing cross-layer dependencies |
| Two workspaces in one repository | Separate graphs, locks, packages and test runs while changes remain atomic | Shared issue queue and checkout still allow paths across the boundary | Rehearse the split here. Retain this layout if the package boundary fails |
| Two repositories | Clear audiences, independent releases and a real consumer of the published binding | Coordinated changes need compatible releases and matched-source testing | Target once both workspaces pass independently |
| Separate repositories for host, protocol, supervisor and child | Independent ownership of each | One new prover operation frequently changes the shim, result, wire message and both endpoints together | Keep these changes atomic in the host repository |

Keep `lean-toolchain` with the binding. Its knowledge of Lake builds, export metadata and the runtime version changes
with the binding. Preserve its independent use without a Lean link. Keep the generator and Lean build support here too.
Consider a separate packaging tool only when multiple applications need distribution work beyond Cargo and Lake.

### Ownership after the move

| Owner | Owns | Boundary to enforce |
| --- | --- | --- |
| `lean-rs-abi` | Static header identities, layouts, required symbols | No probes or linking |
| `lean-rs-sys` | Raw Lean symbols, header checks, reference-count primitives and native linking | One owner of raw Lean declarations |
| `lean-toolchain` | Discovery, Lake queries, Cargo integration, portable build metadata, source packages and process groups | No host function table, session policy or worker version |
| `lean-rs` | Runtime, threads, objects, conversions, library loading, checked calls, callbacks and Rust entry from Lean | No knowledge of prover requests, shim names for prover services or worker permissions |
| Lean support in the binding repository | Callback helpers, interface extraction and Lake targets for Rust implementations | One versioned source for each helper, usable without the host |
| `lean-rs-host` | Sessions, elaboration, kernel checks, evidence, queries, bounded metaprogramming and their Lean implementations | Keep `#![forbid(unsafe_code)]` |
| `lean-rs-worker-protocol` and `lean-rs-worker-parent` | Wire format, owned replies, supervision, budgets, cycling and shutdown | Neither links Lean or depends on the native host |
| `lean-rs-worker-child` | Native request execution, import reuse, caches and parent lifeline | Application chooses which artifacts and operations it trusts |

Two smaller units belong in the host workspace. They solve specific dependency problems exposed by the move.

* **`lean-rs-host-contract`** holds the shared function table, fingerprint and host defaults without linking Lean. Build
  scripts and the protocol need these facts without loading a runtime. The native bindings consume the same table.
* **`lean-rs-host-native`** contains the reviewed unsafe implementations of the fixed shim and worker contracts. The
  safe host and the child need them. Keep its constructors restricted and expose only operations these callers use.

Putting the table in the worker protocol would make the in-process host depend on transport. Moving unsafe calls into
the safe host would break its strongest existing check. These are the reasons for proposing two internal dependencies.
If published crates depend on them, they must also be packaged and versioned. Keep them out of the introductory API.

The following arrows show selected build and runtime dependencies. A process boundary separates the two worker
endpoints. The parent never depends on the child as a Rust library.

```text
Binding workspace
  lean-rs ──┬──► lean-rs-sys ─────┐
            └──► lean-toolchain ──┴──► lean-rs-abi

Host workspace
  lean-rs-worker-parent ──► lean-rs-worker-protocol ──► lean-rs-host-contract ──► lean-toolchain
  lean-rs-worker-child ──┬──► lean-rs-worker-protocol
                         └──► lean-rs-host ──► lean-rs-host-native ──┬──► lean-rs
                                                                     └──► lean-rs-host-contract
```

## Order of work

Start with **1**. Then run **2–4** (host extraction) and **5–7** (language bindings) independently. Start **5** as soon
as the direct example passes. If only one person is available, prove Lean-owned execution before spending time on the
repository move. Coordinate edits to the runtime and loader. Apply **8** whenever a workspace ships.

### 1. Make the starting point reproducible

* Update the goal in [the architecture](architecture.md) and the audience rules in [AGENTS.md](../AGENTS.md). Permit
  public binding guides and use an independently built example as a real caller. Keep the rule against speculative
  public API. Keep application-specific policy out of the binding.
* Put the Rust application above in a standalone Cargo package. Use `CargoLeanCapability`, `build_manifest!`,
  `LeanCapability::from_build_manifest` and `exported` directly. Exercise a pure call, an `IO (Array (Option String))`
  result, and rejection of `String` bound as `Array UInt8`. Make the README show this checked path. Correct the
  [crate README](../crates/lean-rs/README.md) about when `unsafe` is required.
* Keep a separate host example. The [current worker example](../README.md#example) calls `run_worker_child_stdio` and
  fails before the first import. Serve native requests with an application-owned
  [WorkerAuthority](../crates/lean-rs-worker-child/src/authority.rs) via `run_worker_child_with_authority`. Use the
  [qualification fixture's policy](../fixtures/metadata-qualification/app/src/bin/metadata-worker.rs) for one fixed test
  project and exercise an actual elaboration. Keep the worker without a policy as the refusal case.

**Exit check.** Run the direct example with the host and worker sources absent from its build inputs. Run the host
example with an approved import and an unapproved one. These are the controls for both the extraction and future
releases. The existing worker template only opens a session, so it cannot establish the positive elaboration result.

### 2. Move host metadata and policy out of the build helper

Start inside the existing workspace. The first consumer of the extracted contract should be the host's shim builder.

| Current location | Change | Check before deleting the old definition |
| --- | --- | --- |
| `lean-toolchain/src/host_shim_abi.rs` | Move the export table and binding fingerprint to `lean-rs-host-contract`. Switch the host, child, build scripts and checks together | Same mandatory and optional signatures and fingerprint for the same inputs. An absent optional operation still reports unsupported |
| `lean-toolchain/src/build_helpers.rs` | Move the host's release-specific shim selection to the host. Retain general Lake build and artifact checks. Make interop support an explicit dependency of packages that use callbacks | Plain builds work without `LeanRsInterop`. Callback and host builds load matching dependencies in order and reject stale output |
| The two copies of `lean-rs-interop-shims` | Make the binding's Lean package authoritative. Deliver its exact versioned sources to both source builds and the packaged host | Build from an unpacked distribution without a sibling checkout or a network fetch during compilation |

Moving the table first would create a cycle if the toolchain re-exported it while the contract used the toolchain's
signature types. Change import sites in the matched candidate. Leave the released 0.16 packages intact. For the copied
helpers, keep the existing byte-parity check until packaging a single pinned source has replaced it. The binding's
versioned Lake package should own the sources. Generate the host's packaged copy from that pinned input when preparing
its release and verify its digest, so a host build can run offline after dependency resolution.

Leave `lean-toolchain/src/limits.rs` in place until step 3. Both `host_bridge/declaration_requests.rs` and
`host_bridge/module_requests.rs` still read its maximum diagnostic size. Moving it now would give the binding a
dependency on the host.

**Exit check.** The link-free parent, protocol and host build scripts resolve without `lean-rs-sys`. A standalone
toolchain consumer can still discover Lean, invoke Lake, materialize sources and manage process groups.

### 3. Extract native host operations without weakening the FFI

This is the hardest part of the split. The host currently depends on code inside `lean-rs` that can use private loader
methods and reconstruct opaque objects. Moving files alone would either break the host or expose too much authority.

1. **Move one operation end to end.** Use a declaration lookup returning an optional opaque declaration. In
   `lean-rs-host-native`, bind the fixed shim, move the environment wrapper and preserve its import identity. Compare
   successful, missing and wrong-environment results with the existing path before porting further calls.
2. **Keep native mechanics in the binding.** Reuse the existing checked export API wherever it expresses the full
   contract. For fixed host shims that need more, isolate the minimum reviewed operations behind an explicit unsafe
   contract. The private [loader](../crates/lean-rs/src/module/capability.rs) verifies ABI slots and symbol kind, and
   can retain images through failure. Prove the pilot using a process-retained snapshot load and a checked ABI lookup
   returning an unchecked call handle. Preserve image retention before the first initializer. Never turn a matching C
   slot into permission to decode an arbitrary object as an environment or proof.
3. **Move the domain types.** Move `host_bridge.rs`, `host_bridge/`, the host and worker tokens in `module/trusted.rs`
   and `module/worker_bindings.rs` to the native host package. Carry the fixed operation lists, source permissions,
   import transaction and evidence constructors with them. Keep one process-wide import lock throughout the transition.
   Move all import entry points together. Keep worker dispatch policy in the child. When both request modules leave
   core, move `limits.rs` into the link-free host contract. Update the host, protocol and application imports together.
   Compare default options, clamping and wire values. Leave generic Lean option encoding in the toolchain.
4. **Retire private cross-crate shortcuts.** Replace uses of `__host_internals` individually. Host failures and
   cancellation belong with host requests. Runtime memory limits, owned string construction and callback completion need
   narrow runtime operations where existing public ones fall short. Keep error codes stable at the wire boundary. Do not
   promote the entire hidden module or expose raw symbol lookup.
5. **Preserve useful value bindings.** Keep the opaque `Name`, `Level`, `Expr` and `Declaration` handles while direct
   exports can use them. Keep all inspection, proof evidence and environment-dependent operations in the host. Retain
   checked callback handles and scoped lifetimes in core. The host chooses which session events to report.

Do not unseal the checked type mapping to make the port convenient. Use the existing unsafe conversion contracts for
host-owned types inside the reviewed package. Require an independent review of changed unsafe code and its lifetime
arguments. Keep safe code unable to mint an import grant, substitute another library or outlive a borrowed callback.

**Exit check.** Port the existing compile-fail cases and loader failure tests with their owners. Exercise failed and
partial initialization, surviving objects, a mismatched shim, wrong import roots, late extension registration and
callback cancellation. Run real elaboration, kernel acceptance and rejection, proof attempts, a module query, session
reuse and worker replacement. Compare results and diagnostic codes with step 1. Verify the parent binary has no Lean
link using the platform's binary inspection tools.

### 4. Rehearse and then move the host

Create a second Cargo workspace in a subdirectory excluded by the root workspace. Move the host packages together, give
them explicit dependency versions and their own lockfile, and test them against packaged core artifacts. The only
permanent dependency direction is host to binding. A compatibility re-export from core to host would create a cycle.

| Binding repository keeps | Host repository takes |
| --- | --- |
| ABI probes, conversion and lifetime tests, callback examples, fuzzing, direct loading and extension fixtures | Host shims, application policy fixtures, metadata qualification, session and worker tests |
| The small Cargo consumer and the Lean-owned extension package | Deployment and worker parts of `templates/shipped-lean-crate`, including the clean-loader test |
| Conversion and call benchmarks, toolchain checks and binding API baselines | Import and worker profiling, leak checks, worker memory policy and host API baselines |

Split mixed fixtures by who uses the exported function. Move the relevant checks in `scripts/prerelease.sh`,
`scripts/qualify_metadata.py`, package verification, release and recovery workflows, nextest settings and toolchain
update instructions in the same change as their inputs. Keep each invariant, its tests and its description together.

**Repository move gate.** Each workspace must build and package from its tracked sources alone, with the binding
supplied to the host through a registry. Verify the extracted host against a temporary registry before publishing
anything. Check Cargo metadata, normal and build dependencies, and package contents for references back into the other
checkout. Rebuild the actual consuming application against the candidate and exercise its installed worker.

Once that succeeds, preserve host history in the new repository, transfer the issue and release instructions, update
repository metadata and leave migration links at the old paths. Give each package exactly one publishing workflow.
Enable the new publisher only after the old one no longer includes those packages. If the rehearsal fails, keep both
workspaces together and repair the specific dependency before moving them.

### 5. Prove Lean can own the application

Start this work after step 1, independently of the repository split. The first release risk is runtime ownership. The
[current initializer](../crates/lean-rs/src/runtime/init.rs) assumes Rust starts Lean. A Lean executable has already
started it by the time a Rust function runs.

1. Build one native Lean executable calling a Rust-backed `UInt64 → IO UInt64` function. Use a small hand-checked
   adapter in the implementation fixture to establish the actual symbol, calling convention and link order. Compare with
   the C emitted by the pinned Lean compiler. Keep handwritten ABI code out of the user package.
2. Add a scoped entry operation for an already initialized Lean thread. Only the reviewed adapter may establish this
   condition. Borrow the runtime for the call. Never initialize, finalize or detach the caller's runtime or thread.
   Prevent handles from escaping the scope or crossing threads. Keep Rust-owned initialization unchanged.
3. Replace the scalar probe with a useful `String → IO String` operation implemented by an ordinary Rust function
   returning `Result`. Start with owned arguments. Release each input exactly once on success, error and panic. Return a
   correctly owned Lean result. Test empty text, embedded NULs, Unicode, repeated calls and a failing call followed by
   success. Treat borrowed `@&` arguments as a separate ABI case with scoped access.
4. Catch unwinding Rust panics inside the adapter. Convert recoverable failures to bounded Lean errors. Document process
   termination for aborting failures. Start with `IO` for fallible, stateful or unverified Rust operations. Do not
   generate axioms or claim a theorem about a Lean specification proves the native implementation equivalent.

**Linking decision.** Let Lake own the final link. Start with one Rust `staticlib` linked into the native target via a
Lake build target. Use the active Lean toolchain's runtime exactly once. Inspect the executable and loaded images on
Linux and macOS, including the unwinder used when Rust panics. A Rust archive must not embed a second Lean runtime. If
the normal embedding link directives conflict, separate entry support from startup at the package boundary. Avoid
mutually exclusive Cargo features that a larger dependency graph could combine.

**Exit check.** One Lean-owned process calls Rust successfully without `LeanRuntime::init`, loads two exported functions
without a symbol collision, handles an error and calls again. A compile-fail case prevents a borrowed Lean object from
escaping. The Rust-owned example and both callback examples still work. Require these results before choosing macro
syntax or promising interpreter support.

### 6. Generate bindings from one interface

Use Lean declarations as the first source of truth in both directions. Lean already knows the elaborated types, and its
compiler decides how they cross the ABI. Start with existing `@[export]` and `@[extern]` declarations and an explicit
list of selected entry points. Avoid scanning unrelated imports or guessing Rust types from C slots.

For example, the Lean interface for the first text operation could be

```lean
@[extern "demo_labels_normalize"]
opaque normalize (label : String) : IO String
```

The Rust author supplies just the implementation

```rust
pub fn normalize(label: String) -> Result<String, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("empty label".into());
    }
    Ok(trimmed.to_lowercase())
}
```

The package selects this Rust function for the Lean declaration. The generated adapter owns the external symbol,
argument conversion and error handling. Here `Err` raises an `IO` error because the interface explicitly selects that
convention. A declaration returning `Except String String` would return an ordinary sum value instead. Preserve that
distinction in the generated description and tests.

* Extend the [export reader](../crates/lean-toolchain/src/export_types.lean) to emit a versioned, structured description
  for selected functions. Record module and declaration identities, native symbol, direction, arity, type applications,
  ownership, effect and result convention. Record the toolchain and the artifacts the description belongs to. Preserve
  the existing manifest checks. Treat unknown forms as errors at the selected declaration.
* **Rust calls Lean.** Have `CargoLeanCapability` generate a Rust module in Cargo's output directory. Bind checked
  symbols once when opening the library. Callers use a normal typed method such as `math.sum_as_string(5, 20)?`. Keep
  the current manual checked API for dynamic selection. Make generated methods use the same loader and codecs. Have the
  generated binding borrow the loaded capability so the export handles never outlive it.
* **Lean calls Rust.** Elaborate an interface-only Lean module first, without loading the implementation. Generate a
  Rust adapter that type-checks the named Rust function against that interface and implements the exact external symbol.
  Compile the adapter and implementation together, then link the final Lean target. Keep the interface independent of
  that target to avoid a Lake → Cargo → Lake cycle. Give generated symbols a package and module namespace and diagnose
  collisions before linking.
* Keep generated unsafe code in a separately reviewed adapter, with the user's ordinary Rust function in a safe module
  or crate. Restrict public Rust entry points so safe callers cannot forge Lean objects or the runtime witness. A
  procedural macro can come later if it removes real duplicate work for Rust authors. It must use the same contract.

**Exit check.** Regenerate twice with identical inputs and compare the output. Changing a parameter, ownership
annotation, result or selected symbol forces a rebuild or a clear failure. Exercise stale artifacts, a wrong Rust
implementation, unsupported dependent arguments and duplicate names. For a type mismatch, show the declaration, expected
signature and offending part. Keep runtime type, symbol-kind and image checks after generation.

### 7. Expand the type vocabulary and ship both package shapes

Expand from working applications in this order. Every new conversion needs a positive round trip and a failure case that
protects its actual ownership, representation or range invariant.

| Priority | Deliverable | Evidence required |
| --- | --- | --- |
| Existing first-order values | One mapping shared by the generator and checked calls for fixed-width scalars, strings, arrays, options, products, `Except` and `IO` | Signed narrow integers, nested containers, error paths and callbacks keep their current behavior |
| Bytes and integers | A distinct byte-array type and explicit `Nat` and `Int` representations. Offer checked narrowing and a lossless arbitrary-precision path | Distinguish `ByteArray` from `Array UInt8`, and `Nat` from `UInt64`. Test beyond 64 bits and at the small-object boundary |
| Records and variants | Generate Lean adapters between ordinary application types and supported boundary values | Round-trip a record and tagged sum with nested values. Report incompatible field changes during generation |
| Richer callbacks and opaque Rust state | Add a typed closure or resource handle only for an application that needs it | Prove disposal, cancellation, reentry and thread behavior with an actual caller before exposing the API |

The `abi/nat.rs` readers check the destination range for scalar and heap integers. The two examples exercise
lossless integer conversions and keep `ByteArray` distinct from `Array UInt8`. Prefer a Lean adapter over
reproducing the compiler's constructor packing, proof erasure or dependent layouts in Rust. Keep
polymorphic or dependent APIs behind a concrete exported specialization until a representation is justified.

**Packaging has two owners.** Cargo builds a Rust application with bundled Lean sources. Lake builds a Lean package with
a pinned Rust implementation. Each asks the other build tool for its actual artifact, tracks source and lockfile changes
and chooses one toolchain. The first distribution promise is reproducible source builds with Lean and Rust installed.
Include all required sources and licenses. Verify package contents, build outside the checkout, relocate the consumer
and run with loader overrides removed. State explicitly which runtime libraries must remain installed.

**Interpreter support is a separate result.** Build the shared artifact needed by the Lean interpreter, then import the
package from a second module and run `#eval` there. Check editor loading separately. A linked executable only
establishes native execution. Defer prebuilt binaries and a packaging CLI until runtime distribution and platform
compatibility have their own verified solution.

**Exit check.** A fresh Rust consumer uses generated bindings from a packaged dependency. A fresh Lake project requires
the candidate source package at a pinned revision and runs a Rust-backed function. Neither needs a checkout of the
binding repository, a manual library copy or a deployment policy. Run on both supported platforms. Publish the exact
support matrix for native executables, interpreter use and editor use.

### 8. Release independently and keep the boundary intact

The repository move and the bidirectional feature can ship separately. Apply these release rules at the first cut of
each workspace. Reserve the bidirectional claim for the two successful package installs in step 7.

1. **Version by compatibility.** Keep 0.16 usable as a matched set. Give moved or removed public paths a breaking 0.x
   minor release and a migration table. Map `lean_rs::host_bridge` and host trust types to the host workspace, worker
   contracts to its native adapter and `lean_toolchain::host_shim_abi` and limits to its contract package. Retain
   existing checked calls. Update API baselines for reviewed changes only.
2. **Keep independent version numbers.** Track the binding release, supported Lean releases, generator format, host
   release, shim contract and worker protocol separately. Moving Rust files requires no wire change. Pin a tested host,
   parent and child set together. The host advertises only the subset of binding toolchains on which it passes its own
   qualification. Start on Lean 4.37.0, x86-64 Linux and Apple Silicon macOS. Widen the core window only after ABI
   probes and both calling directions pass for every added release.
3. **Verify matched sources before a cross-repository push.** Use temporary Cargo overrides and inspect resolved package
   paths, versions and native link ownership. Exercise the affected operations in the real consumer. Keep trial
   overrides and lockfiles out of commits. Rehearse package resolution without overrides in a temporary registry. Do not
   publish a version just to find out whether the next package builds.
4. **Cut over in dependency order.** Release the binding packages upstream first. Resolve the host against the published
   versions, rerun qualification and publish the host workspace. Resolve the consuming application against that set and
   check installation, elaboration, verification and shutdown. Keep release approval, dry runs, recovery, public API
   checks and package documentation checks in each repository.
5. **Recover as a set.** If a candidate fails before publication, keep the previous release and publisher active. After
   a partial publication, resume only missing artifacts from the reviewed revision or issue a corrective release. Keep
   deployments on their last working lockfile, matching Lean toolchain, shims and worker binary until the new set
   passes. Never mix old and new runtime-linked crates in one executable.

### Checks that protect the split

| Change | Required evidence |
| --- | --- |
| Binding or build change | The direct and reverse packages run. The binding dependency graph and source packages contain no prover or worker code, including test and build dependencies |
| Native conversion, callback or generated entry | ABI and reference-count cases, compile-fail lifetime checks, both callback examples, panic and error paths, relevant fuzz or sanitizer checks, independent unsafe review |
| Host shim, session or worker change | The broken-import control, typed metadata qualification, real host operations, session reuse, failure containment and clean shutdown pass with the selected binding |
| Toolchain or distribution change | Rebuild from packaged inputs on each claimed platform and Lean release. Run the relevant pre-release and API checks, including the no-Lean parent link check |

Run the existing repository checks until their replacements cover the same invariants. Move the worker qualifier and its
fixture rules with the host. The binding repository's CI must stand on its own. The host repository runs against a
released binding by default and can explicitly select a matched candidate.

**The migration is complete when** a developer can follow either introductory example from a clean package, a host-only
change can ship without a binding release, and a binding-only change can be built and tested without a prover workspace.
Keep runtime safety, Lean's authority over semantics and the worker's refusal of unapproved requests intact.

## Design references

Use the [Lean FFI reference](https://lean-lang.org/doc/reference/latest/Run-Time-Code/Foreign-Function-Interface/) for
ownership and initialization and the
[Lake reference](https://lean-lang.org/doc/reference/latest/Build-Tools-and-Distribution/Lake/) for native targets and
interpreter loading. Check the installed release's emitted C before adding a calling convention. The
[Rust linkage reference](https://doc.rust-lang.org/reference/linkage.html) describes the contents of a static archive.
[Cargo's native library rules](https://doc.rust-lang.org/cargo/reference/build-scripts.html#the-links-manifest-key)
explain why the dependency graph must agree on a single owner for `links = "leanshared"`.
