# Architecture

## Goal

A Rust application can call a compiled Lean library. Lean executables and importing modules in the interpreter
and language server can call Rust. The application that starts
Lean owns its runtime. The binding owns object lifetimes, conversions, module loading and checked calls. Lean decides
what a term means. Prover sessions, application permissions and worker supervision belong above the binding.

Public API needs a concrete caller. The [standalone packages](../README.md#example) are callers and serve as the binding
guide.

| Requirement | Meaning | Checked by |
| --- | --- | --- |
| Supported toolchains | A build accepts only a toolchain whose `lean.h` digest is in the window, and every required symbol resolves on each supported release | `version_window.rs` and `linkage.rs`, in every CI run |
| Faithful ABI | Rust's mirrors match `lean.h`, reference counts balance, and each conversion round-trips | `repr.rs`, `refcount.rs` and the ABI round-trip tests |
| Memory safety | Safe callers never manage Lean reference counts or pointer validity | `safety_grep.rs`, the compile-fail suites and [independent review of new unsafe code](#native-safety-contract), including raw and generated code |
| Lake-native | Lake decides what to build, where outputs live and whether they are current; outside a listed set of workflows, scripts, fixtures and tests, nothing reads Lake's files or builds their paths | the CI step "Ask Lake, never read its files", which gives each exception its reason |
| Deliberate API | The public API changes only on purpose, and each crate packages and builds its docs without Lean | the public-API diff and `scripts/check_package_docsrs.py` |

Only process exit resets Lean. Cross-process build scheduling and search ranking stay with applications. The
[version matrix](../README.md#version-matrix) lists the supported platforms and Lean releases.

## Who owns what

| Crate | Owns | Never holds |
| --- | --- | --- |
| `lean-rs-abi` | The supported window, the required symbols, `lean.h` layouts and static signature types | A build script, an `extern`, a link directive, a probe of an installed toolchain |
| `lean-toolchain` | Finding a toolchain and its identity; asking Lake and reading its answers; artifact manifests, with each export's Lean type; link diagnostics; process groups; source packages | Lake's files or output layout; locks between processes, except one per source-package cache entry |
| `lean-rs-sys` | Raw `lean_*` declarations, inline mirrors of `lean.h`, the header check and link directives | Safe wrappers; public layout fields |
| `lean-rs` | Public imports for direct bindings | A second runtime or native bridge |
| `lean-rs-runtime` | Runtime and thread handles, ownership, ABI conversions, typed handles, loading, initializers, checked exports, native entry, callbacks and errors | Prover imports, shim contracts or worker permissions |

### Dependency direction

The five crates above are the entire Cargo release. The [Lake package](../lakefile.lean) ships as source in the
same repository. Only `lean-rs-sys` declares the native link. The runtime owns one
initialization cell and one callback registry. The separate host repository consumes these crates through Cargo's
registry. It owns trust decisions, import transactions, shim signatures, sessions and workers. Even optional dependencies
on the host or workers would prevent publishing the binding first. The package check rejects them.

Breaking releases change the minor version of every binding package together. The incompatible versions of
`lean-rs-sys` both declare `links = "leanshared"`, so Cargo rejects mixing the old and new runtime implementations in
one binary. See the [upgrade guide](../README.md#upgrading-from-018).

`scripts/package_workspaces.py` checks workspace membership and dependency order and runs Cargo's workspace packaging
in a fresh Cargo home. `scripts/publish-workspace.sh` uses the same order and skips published versions only after a checksum match.
CI and prerelease run [the script checks](../scripts/check-scripts.sh) before building fixtures.
The [toolchain tests](../scripts/tests/test_lean_release_prefix.py) check that only an absent release can be skipped.

### Binding checks

- **Packaging.** `scripts/check_package_docsrs.py` unpacks the five binding crates without a host package and checks the
  locked Cargo graph for each example. It runs both native applications without loader overrides.
  `run_relocated` also copies each native consumer executable to an empty directory and runs it there.
  The Lean installation and any libraries named in the Cargo build manifest stay at their original paths.
  A separate Lake package imports `Labels` by path and gets its static library through the library's link objects.
  `check_fresh_extension` builds the [guide](lean-calls-rust.md) against a local Git revision containing only the
  Lake sources, toolchain pin and licenses. It substitutes the five candidate crates for the guide's Cargo Git
  source and verifies one runtime and one native link owner. It checks Rust edits, explicit symbols and rejection
  of a borrowed parameter after a successful build. `check_record_change` renames a field in the packaged Cargo example and
  checks that the Rust caller fails to compile even though its wire type stayed the same.
  The same package check reads both previous-release applications from a pinned Git tag and commit.
  Only their disposable copies can refresh dependency resolution. Each build must select the unpacked
  candidate crates and the candidate Lake package. Identical application inputs need only one run.
  Otherwise Cargo gives the previous version a private build directory under the shared target so the
  current caller cannot reuse bindings generated by the previous build script.
  [Package tests](../scripts/tests/test_package_docsrs.py) cover missing or moved tags, registry fallback,
  changed applications and CI selection for an edit to the executable guide.
  The docs.rs simulation checks that the graph resolves exactly one runtime
  and one owner of the native link.
- **Rust calls Lean.** `CargoLeanCapability::interop(false)` skips callback discovery. The host requires that library
  with `interop(true)`. Existing build scripts retain discovery. `interop_selection_controls_both_build_and_probe`
  checks both choices. Generated methods borrow their capability and go through `exported`. The Cargo example checks
  nested IO, signed boundaries, errors and a mismatch between two pointer-shaped results.
- **Lean calls Rust.** The `rustStatic` module facet takes the interface from Lake's `olean` job. The
  [generator](../lake/Generate.lean) verifies the resolved path and reads only the selected module's own
  `@[extern]` declarations. Each must be a safe, monomorphic opaque function with explicit owned arguments and
  an `IO` result. Both directions use [the same parameter checks](../LeanRs/Shape.lean) for ownership,
  independence and the 12-argument limit. A native entry needs at least one parameter. A resource constructor
  takes one value. Every other entry can have a leading resource, ordinary values and a trailing synchronous
  visitor. Either borrow can be absent. Neither can occur inside a value. The final name component selects
  a Rust function. The external symbol names the native entry.
  Both must be unique in the module. `rust_extern` can derive a symbol during elaboration from the package ID,
  module and qualified declaration. Each part is mangled by Lean and length-prefixed. The generator reads the
  actual `@[extern]` attribute in either case. It derives boxed slots from `Obj`'s `LeanAbi::CRepr` so applications
  need no direct sys dependency. Explicit symbols remain the library author's contract with other native code.
  [`check.py`](../examples/lean-calls-rust/check.py) checks regeneration, stale interfaces, ownership annotations,
  names, unsupported types, excessive nesting, misplaced borrows and signature mismatches. It compiles a
  12-argument handler with both borrows and verifies rejection at parameter 13.
- **Installed libraries.** The [Lake facet](../lakefile.lean) reserves Rust entries and visible Lean exports
  in a synchronized table scoped to the build. Native and shared links may request the same owner repeatedly.
  Lean wrapper and initializer prefixes are reserved. Before invoking Cargo to build, the facet uses Cargo
  metadata to reserve the static library name in the resolved target directory. Folding ASCII letter
  case prevents another provider from overwriting the archive on case-insensitive filesystems.
  [The installed consumer](../scripts/check_lake_consumer.py) pins the guide package in a second project and
  imports two independent implementations of `normalize`. It checks separate results and rejects conflicting
  explicit names, reserved names and shared archive paths before evaluation.
  Lake links the archive into the executable and, with `precompileModules`,
  the provider's shared library. File setup selects that plugin for outside importers. On macOS only Cargo's
  subprocess drops Lean's LLVM directory from the dynamic library path so rustc can load its own LLVM.
  The [language-server check](../scripts/check_editor.py) repeats the same query after closing and reopening
  the file in one server. It checks versioned diagnostics for the original and rebuilt implementations.
  Separate sessions check missing-handler errors at file setup and recovery after repair.
- **First-order values.** Both generators accept [the same value types](lean-calls-rust.md#first-order-values)
  up to depth 32. An outer `IO` uses one level. The Lake generator inspects each type constructor, then checks
  the full Rust signature at compile time. `LeanAbi::CRepr` supplies the argument slot in both directions.
  A scoped runtime borrow in `entry::run` lets each adapter consume its owned inputs. An outer Rust error or
  unwinding panic becomes a bounded Lean IO error. An inner `Result<T, E>` represents an `Except E T` value.
  `check_first_order` in the package check exercises direct scalar slots, boxed results and both branches of a
  nested `Except`. `Main.lean` and `Ownership.lean` check repeated calls, Unicode, embedded NULs, recovery and
  release of arrays, shared strings, packed bytes and heap integers in the native example.
  Both examples compute on 201-bit values and pass `ByteArray × Nat × Int` as a nested result.
  `check.py` and the Cargo example reject mismatched integer and byte array signatures before dispatch.
- **Boundary types.** [Shape](../LeanRs/Shape.lean) reads elaborated types into a tree of primitives and
  containers. Application trees can also refer to a named adapter. Its representation is a tree with
  no named leaves. An external signature must already have that first-order form. The generators compare
  these trees before rendering source, including the error and success arms of `Except` in Lean order.
  Field and constructor names remain Lean names. [Shared rendering](../LeanRs/Render.lean) validates identifiers
  and spells tuples. The [Lean commands](../LeanRs.lean) and [export reader](../crates/lean-toolchain/src/export_types.lean)
  traverse the same constructors in Lean order. Cargo packages the linked copy of `Shape.lean` and embeds it
  in the reader, so plain exports need no Lake dependency on the binding.
- **Export metadata.** A new `export_types` row keeps the symbol, declaration, `lean_type` and optional adapter
  marker readable by 0.18.1. Its `binding` object records version 1, the defining module, direction and signature.
  Argument order and count come from the owned argument list. A pure result and an outer IO result are distinct.
  Unsupported declarations carry a reason and fail only when selected. The manifest still identifies the
  toolchain and shared libraries. Generation checks the manifest snapshot from the build or probe and every
  library digest. The runtime independently checks the recorded Lean spelling and native symbol kind.
  The [reader](../crates/lean-toolchain/src/export_types/binding.rs) validates the tree and spells it back
  out to detect disagreement. Only a wholly unversioned set of rows uses the
  [legacy grammar](../crates/lean-toolchain/src/export_types/binding/legacy.rs).
  Checked by `structured_rows_never_fall_back_to_a_valid_display_type` and the
  [packaged fixture](../fixtures/bindings/build.rs), which also checks stale handles and legacy generation.
- **Rust type mapping.** Both directions use the [Lean renderer](../LeanRs/Rust.lean). For standalone Cargo
  callers, [GenerateMapping](../lake/GenerateMapping.lean) applies it to each primitive and to containers
  with placeholder arguments. This is where Cargo gets the reversed parameters of Rust `Result`.
  After a mapping change, run `lake build LeanRs` and
  `lake env lean --run lake/GenerateMapping.lean > crates/lean-toolchain/src/export_types/mapping.rs`.
  The package check compares the generated table byte for byte with the unpacked crate.
- **Generator compatibility.** [The fixed caller](../fixtures/bindings/src/lib.rs) compiles against both
  generators independently of the examples. [Package verification](../scripts/check_binding_contract.py)
  requires deterministic output and checks both directions after changing an argument, result or field
  without changing its native slot. Swapping the error and success arms of a direct export and a native entry
  must also break the fixed callers. Rust must reject both callers before dispatch. Lean must reject a borrow
  on either command. [The native example](../examples/lean-calls-rust/check.py) also rejects an encoder
  whose integer type disagrees with its field.
- **Records and variants.** [The Lean commands](../LeanRs.lean) generate total conversions for each
  `rust_type` and first-order wrappers for `rust_export` and `rust_extern`. Only Lean matches and constructs
  application values. Empty payloads use `Unit`, single fields pass through directly and multiple fields
  form right-nested products. Each variant except the last occupies the error arm of a nested `Except`.
  The last case occupies the remaining payload. Each possible value therefore identifies one valid case.
  Both generators check each encoder against the representation derived from its constructor fields and
  each first-order wrapper against the original function. A checked export handle still binds the actual
  first-order signature. Entry conversions run inside the existing panic boundary. No new raw ABI is needed.
  Both native examples check all cases, nested fields and errors as data. `Ownership.lean` checks shared fields.
  `check.py` rejects renamed fields and variants, dependent fields, unsupported fields and recursion.
- **Lean inverse laws.** `rust_type` proves `T.leanRsDecode_encode` and `T.leanRsEncode_decode` for all
  application values and all values of the generated wire type. It matches the same constructor and tagged
  tuple patterns as the definitions. [Container lemmas](../LeanRs/RoundTrip.lean) lift previously proved laws
  through arrays, options, products and either arm of `Except`. Unchanged fields reduce by reflexivity.
  [An importing application](../fixtures/bindings/Consumer.lean) fixes both wire types independently, checks
  `Item`, `Change` and nested combinations, and permits only `propext` and `Quot.sound` from the array proofs.
  [The generator check](../scripts/check_binding_contract.py) swaps two `Nat` fields in a disposable decoder
  and requires both proofs to fail. Inverse laws alone cannot detect a matching permutation on both sides.
- **Agreement with Rust.** Both independent applications construct a `Sample` in each language. Each
  callee compares the input before returning its own expected value. Each caller checks the reply. This
  exercises every `Change` case in an array of options, distinct `Nat` fields, tagged and heap integer
  boundaries, and absent, empty and nonempty packed bytes. [The Rust caller](../examples/rust-calls-lean/src/main.rs)
  also swaps the two bounds and requires rejection. [The Lean caller](../examples/lean-calls-rust/Main.lean)
  replaces a `put` with `clear` and requires rejection. The packaged examples run both checks on Linux and macOS.
- **Resources and visitors.** The [native safety contract](#native-safety-contract) covers allocation,
  transfer of owned inputs, synchronous calls back into Lean and finalization on any thread.
- **Adapter dependency.** The export reader reports an import of the Lean adapter package. Lake names its
  shared library. The build records its digest, symbol visibility and initializer before the importing module.
  The read-only probe asks Lake with `--no-build` and rechecks the digest. Only selected adapted exports
  invoke the Rust renderer in that Lake workspace. The manifest holds names and types, never Rust source.
  Checked by `adapter_import_records_and_rechecks_the_initializer_dependency`, the ordinary build without
  the package in `a_build_writes_the_manifest_for_the_library_lake_names` and the packaged Cargo example.
- **Native archive.** Select one interface module per Rust static library. Lake checks the adapter on every
  build and writes it only when it changes. Cargo tracks the included file and implementation under `--locked`
  with Lake's `LEAN_SYSROOT`. The facet selects the static library reported for that package's manifest and
  traces its contents. Lake owns the final link. Compiling the interface requires no Rust output.

Put new code in the lowest crate that owns its inputs. When one Lake command answers the question, ask Lake. A crate
never names a caller.

The source-package cache in `lean-toolchain` is the one lock between processes. It holds a kernel file lock on a cache
entry while it writes that entry the first time, so two processes never write one entry at once. The kernel releases the
lock when its holder exits.

Rejected designs:

- **A safe-looking wrapper over all of `lean.h`.** It hands ownership, initialization and layout duties to callers. Add
  safe operations that discharge those duties, and keep raw access in `lean-rs-sys`.
- **Lean semantics in Rust.** A Rust model of `Expr`, universes or environments would compete with Lean's. Rust handles
  wrap Lean values; Lean computes what they mean.
- **Recycling Lean in one process.** Lean has no contract to finalize and start again that would void every old object,
  symbol, task and initializer. A new process is the reset.
- **A crate per internal module.** A crate needs its own caller and its own compatibility boundary.
- **An outside raw binding.** The opaque types, the digest window, the symbol list and the mirrors are the contract; a
  wrapper over a binding without them does not provide it.
- **Safe calls checked by C slot.** A C slot says how a value crosses, not what it is: `String` and `Array UInt8` both
  cross as `lean_object*`. A safe call compares the Lean type the build read from Lean with the one its Rust signature
  names. The runtime makes that comparison without consulting the generator's mapping.

## Invariants

Each invariant names the tests that check it. Paths start at `crates/` unless they name another top-level directory. A
test marked "run by name" is ignored in routine runs; `AGENTS.md` says how to run it.

### Native safety contract

- **Allocation.** [The build check](../crates/lean-rs-sys/allocator_config.c) requires 64-bit mimalloc,
  an eight-byte header and eight-byte alignment. Lean 4.37's inline `lean_alloc_small_object` records the
  aligned byte count in `m_cs_sz`. The exported `lean_alloc_object` does not do this for us.
  [`lean_alloc_ctor`](../crates/lean-rs-sys/src/ctor.rs) writes the size and clears rounding bytes so
  scalar reads cannot see uninitialized padding. `constructor_rounding_padding_is_initialized` exercises
  tails of one through seven bytes. [`lean_alloc_external`](../crates/lean-rs-sys/src/external.rs) writes
  the size of the header and two pointers. Freeing the object can succeed with a zero size because Lean
  reuses that field during deletion. In [the resource tests](../crates/lean-rs-runtime/src/entry/resource/tests.rs),
  `resource_reports_its_native_allocation_size` calls `lean_object_byte_size` and `lean_object_data_byte_size`
  on a live owner. Both must return 24.
- **Reference transfer.** In `lean-rs-runtime`, `Obj::into_raw` gives up one owned reference. Each visible
  object slot in [a constructor](../crates/lean-rs-runtime/src/abi/structure.rs) or
  [an array](../crates/lean-rs-runtime/src/abi/array.rs) receives one, even for repeated pointers.
  A decoder retains each child before releasing its parent. Missing a retain can free a shared child early.
  An extra retain prevents the caller from regaining exclusive ownership. Checked by
  `take_ctor_objects_preserves_field_ownership` and [Ownership.lean](../examples/lean-calls-rust/Ownership.lean)
  with shared fields, packed bytes and heap integers. Dynamic strings must regain exclusive ownership
  after success, error and panic.
- **Native signatures.** [Lake's generator](../lake/Generate.lean) rejects borrowed inputs and selects
  `LeanAbi::CRepr` for each ordinary argument. A native `IO` entry omits the world token and returns an owned
  boxed result. [`check_first_order`](../scripts/check_package_docsrs.py) checks scalar values on both
  sides. In the other direction, [Cargo's generator](../crates/lean-toolchain/src/bindings.rs) binds via
  `LeanCapability::exported`. Identical pointer slots can hide incompatible types such as `ByteArray` and
  `Array UInt8`. [`check_contract`](../scripts/check_binding_contract.py) changes types under fixed callers
  in both directions. `typed_export_lookup_refuses_a_mismatched_lean_type` checks rejection at lookup.
- **Owned arguments.** [`entry::call`](../crates/lean-rs-runtime/src/entry.rs) is internal to the generated
  adapter. Before the first fallible conversion it [claims the entire input](../crates/lean-rs-runtime/src/entry/arguments.rs).
  The sealed native representation keeps each scalar as a scalar and each boxed reference in an `Obj`.
  Rust pairs group native slots without allocating a Lean pair. A Lean product still takes one slot.
  Decoding transfers the reference once. An early return or unwind drops every unconsumed slot.
  `failed_first_decode_releases_later_inputs` checks both references after a conversion failure.
  `entry::io` and `entry::resource::visit` remain available to older adapters.
- **Rust resources.** [`entry::resource`](../crates/lean-rs-runtime/src/entry/resource.rs) checks the heap
  tag and private class before dereferencing data, then downcasts to the Rust type named by `Tag`.
  `resource_checks_class_before_payload_and_checks_rust_type` includes a foreign class with null data.
  The payload is a `Send + Sync + 'static` Rust leaf with no Lean children for `foreach`. Lean can share
  it across tasks. On final release, `finalize` recovers the box once on whichever thread releases it.
  `final_reference_contains_a_panicking_destructor_once` checks against premature or double destruction
  and unwinding into Lean. Persistent or sticky references can prevent final release.
- **Lean visitors.** The [visitor](../crates/lean-rs-runtime/src/entry/visitor.rs) borrows the closure slot
  independently of any resource. Standalone streaming and indexed search use the same application path.
  Calling a boxed `P → IO D` consumes a fresh closure reference, a boxed input and a scalar world token
  through `lean_apply_2`. `LeanIo<D>` consumes the result. Reusing the same reference could free the
  closure during reentry. `Ownership.lean` runs 256 pairs of calls for each of early stop and visitor
  error, then checks exclusivity and finalizer counts. `unwind_after_visitor_releases_inputs_and_returns_an_io_error`
  checks all three inputs after a handler panic. No binding lock spans the synchronous call.
  [Search.lean](../examples/lean-calls-rust/Search.lean) checks exact membership, stream ordering, early
  stop, callback exceptions, panic recovery, reentry, concurrent use during worker cancellation and reuse.
  [`check.py`](../examples/lean-calls-rust/check.py) rejects escaping borrows,
  cross-thread visitor calls, thread-local state and signature mismatches.
- **Registered Rust callbacks.** [The registry](../crates/lean-rs-runtime/src/callback.rs) rejects stale
  handles and mismatched tags before payload access. `dropping_a_scoped_callback_waits_for_running_calls`
  checks that borrowed state survives concurrent teardown. A callback panic returns a status, as checked
  by `callback_panic_is_contained_at_registry_trampoline`. See [callbacks and shims](#callbacks-and-shims).

**Trusted inputs.** The build and loader must use matching Lean interfaces, libraries and compiler output.
Digests detect changes to recorded artifacts. They cannot establish the behavior of native code. The
application must reserve symbols across the final link and keep the runtime and callback code live.
Native callers must use an attached thread and supply initialized values of the declared types with the
promised ownership. Only the resource adapter may wrap data with its private class. A closure tag alone
cannot establish arity or result type. On a Lean upgrade, compare the allocator with `lean.h` and check
both the direct entry and boxed visitor against Lean's generated C.
Panic containment covers Rust unwinding. An abort still ends the process.

**Independent review.** A separate Codex reviewer signed off on the unsafe changes in
[PR #7](https://github.com/jcreinhold/lean-rs/pull/7) from `4b9834d` through `a337432` after catching
the zero size. [The correction](https://github.com/jcreinhold/lean-rs/commit/be68e1c3f647f0ac37d9fac73622e03771a39fe8)
records both queries changing from 0 to 24 and four resource tests passing under ASan.
The independent follow-up through `e2092d5` found no new unsafe operations in either generator.
The v0.18.1 to `e2092d5` changes preserve argument ownership, scalar slots and boxed `IO` results.
For [phase 7B](https://github.com/jcreinhold/lean-rs/issues/9), an independent reviewer compared all
18 example entries with Lean 4.37.0's generated C and checked reference transfer, visitor lifetimes,
reentry, finalization and the earlier entry points.

### Toolchain window

- **One table.** `SUPPORTED_TOOLCHAINS` in `lean-rs-abi/src/supported.rs` is the only list of supported releases; it is
  in version order, and no digest or release appears twice. Checked by
  `window_is_non_empty_and_ordered_by_first_version`, `every_entry_lists_at_least_one_version`, `digests_are_distinct`,
  `versions_are_distinct_across_entries`, `digests_are_64_lowercase_hex` and `lookups_round_trip` in
  `lean-rs-abi/src/supported.rs`.
- **Digest gate.** A build accepts the active `lean.h` only when its digest is in the table, and an unknown release is
  unsupported even if it builds. Checked by `baked_toolchain_is_in_the_supported_window`,
  `resolved_version_aliases_into_the_matched_entry` and `unknown_versions_are_not_supported` in
  `lean-toolchain/tests/version_window.rs`; `synthetic_unknown_version_is_not_supported` in
  `lean-toolchain/src/fingerprint.rs`; `resolved_version_is_in_supported_window` and
  `discovered_version_matches_resolved_or_aliases_it` in `lean-rs-sys/tests/layout.rs`.
- **Every symbol on every release.** No supported entry lists a missing symbol, and the link step resolves each of
  `REQUIRED_SYMBOLS`. Checked by `required_symbols_are_present_across_the_window` in `lean-rs-abi/src/lib.rs` and
  `lean-toolchain/tests/version_window.rs`, and `all_required_symbols_resolve_at_link_time` in
  `lean-rs-sys/tests/linkage.rs`.
- **Explicit sysroot.** An explicit `LEAN_SYSROOT` wins over every other probe, and a build never falls back to another
  toolchain. Checked by `explicit_sysroot_wins_over_every_other_probe` in `lean-toolchain/tests/discover.rs` and
  `an_explicit_sysroot_never_falls_back_to_ambient_discovery` in `lean-toolchain/src/build_helpers.rs`.
- **One-line failure.** A missing Lean gives a diagnostic on one line. Checked by
  `missing_lean_diagnostic_displays_on_one_line` in `lean-toolchain/tests/discover.rs`.

### Raw FFI

- **Opaque objects.** `lean_object` is zero-sized, nothing outside `lean-rs-sys` can build one, and code outside the
  crate cannot name its layout type. Checked by `opaque_lean_object_is_zero_sized` in `lean-rs-sys/tests/layout.rs` and
  `opacity_invariants_are_enforced_by_the_type_system` in `lean-rs-sys/tests/compile_fail_surface.rs`.
- **Mirrors match the header.** The private header mirror matches `lean.h`. Checked by `header_repr_matches_lean_h` in
  `lean-rs-sys/src/repr.rs`.
- **Reference counts.** The inline helpers balance increments and decrements on one thread and on many, add `n` in
  place, and leave scalar pointers alone. Checked by `single_threaded_inc_dec_round_trips`,
  `multi_threaded_inc_decrements_negated_count`, `inc_ref_n_adds_in_place` and `scalar_pointers_are_left_untouched` in
  `lean-rs-sys/src/refcount.rs`.
- **Shared and persistent objects.** The header uses an atomic count with checked size and alignment. A relaxed
  four-byte read suffices for read-only literals on both supported targets. String readers address immutable fields
  directly. `persistent_literal_needs_only_read_access`, `increment_respects_sticky_boundary_and_single_thread_overflow`
  and `huge_increment_uses_runtime_without_narrowing` check the 4.37 rules. The native example checks that a dynamic
  string regains exclusive ownership after success, error and panic.
- **Panic cleanup.** `catch_callback_panic_contains_panicking_payload_drop` checks that a second unwind during payload
  destruction stays inside Rust. In that exceptional case the second payload is leaked to avoid recursive destructor
  failures.
- **Scalar arrays.** The element size ignores the array linearity marker. Checked by
  `sarray_elem_size_ignores_linearity_marker` in `lean-rs-sys/src/ctor.rs`.
- **Unsafe says why.** Each `unsafe fn` in `lean-rs-sys` has a `# Safety` section, each `unsafe` block has a
  `// SAFETY:` comment, and each public function outside `extern` blocks is `unsafe` unless it reads only static
  metadata. Checked by `every_unsafe_fn_has_safety_section`, `every_unsafe_block_has_safety_comment` and
  `no_safe_public_functions_in_public_surface` in `lean-rs-sys/tests/safety_grep.rs`.
- **Rust-only helpers under Miri.** The pure-Rust helpers in `lean-rs-sys` run under Miri with tree borrows. Checked by
  the Miri job in `.github/workflows/sanitizer.yml`.

### Runtime, objects and threads

- **Memory limit.** The child selects its limit before startup. Only the initializer writes Lean’s non-atomic
  process-wide limit, before starting any tasks. Ordinary initialization reuses the result. A conflicting request fails.
  Checked by `running_runtime_refuses_a_new_memory_limit` in `lean-rs-runtime/src/runtime/tests.rs`.

- **One start.** For Rust-owned execution, `LeanRuntime::init` starts Lean once per process and returns the same anchor
  on later calls. Checked by `init_is_idempotent_across_repeated_calls` in `lean-rs-runtime/src/runtime/tests.rs`.
- **Attached threads.** A thread attaches with `LeanThreadGuard` before it touches Lean and detaches when the guard
  drops; nested guards balance. Checked by `worker_thread_can_attach_and_finalize` and
  `nested_attach_guards_balance_depth` in `lean-rs-runtime/src/runtime/tests.rs`.
- **Owned and borrowed.** `Obj` owns one reference: `Clone` adds one and `Drop` releases it. `ObjRef` borrows without
  touching the count, and a panic inside a clone scope leaks nothing. Checked by `clone_increments_heap_refcount`,
  `borrow_does_not_adjust_refcount` and `panic_inside_clone_scope_does_not_leak_refcount` in
  `lean-rs-runtime/src/runtime/obj.rs`.
- **Compile-time rules.** No public Lean-derived handle is `Send` or `Sync` or outlives its runtime. Raw decoding,
  unchecked binding and calls, and accepting an untrusted manifest require `unsafe`. The C representation trait is
  sealed. The typed path from a build manifest through `LeanCapability::exported` to `LeanExported::call` compiles
  under `#![forbid(unsafe_code)]`. Checked by `lean-rs/tests/compile_fail_surface.rs` and its positive and negative
  fixtures.
- **Curated root.** The curated surface is reachable from the `lean_rs` crate root. Checked by
  `l1_curated_surface_is_reachable_from_crate_root` in `lean-rs/tests/curated_surface.rs`.

### ABI conversion

- **Round trips.** Each first-order type, nested containers included, converts to Lean and back unchanged, with its
  owned references. Checked by the round-trip tests in `lean-rs-runtime/src/abi/tests.rs`, and
  `nested_native_containers_preserve_values_and_owned_references` and
  `boxed_float_decoding_preserves_initialized_bit_patterns` in `lean-rs/tests/abi_native_roundtrips.rs`.
- **Packed bytes.** `abi::ByteArray` owns a Rust byte buffer. Its decoder checks for a scalar array with
  one-byte elements before copying the initialized payload. `Vec<u8>` keeps the boxed `Array UInt8` layout.
  Checked by the `bytearray_round_trips_*` tests, `bytearray_rejects_a_wider_scalar_array_even_when_empty`
  and `byte_arrays_and_integers_reject_incompatible_payloads`.
- **Lossless integers.** `abi::Nat` and `abi::Int` use `num-bigint`. Each crosses in a Lean object slot.
  Machine-sized inputs use Lean's integer constructors. Larger inputs use canonical decimal numerals.
  Decoding distinguishes tagged scalars from heap integers and uses Lean arithmetic to read the magnitude
  in base `2^24` without depending on the MPZ layout. Checked narrowing rejects overflow before decoding the
  magnitude. Some scalar encodings overlap, so only the declared type can distinguish a `Nat` from an `Int`.
  Checked by `machine_bounds_and_heap_integers_preserve_every_bit`, `nat_succ_of_max_small_decodes_the_first_heap_value`
  and `byte_arrays_and_integers_reject_incompatible_payloads`.
- **Wrong shapes are errors.** A constructor of the wrong shape, or one without scalar storage, is an error and never a
  panic, and taking fields keeps their ownership. Checked by `malformed_object_shape_errors_without_panicking` and
  `take_ctor_objects_preserves_field_ownership` in `lean-rs-runtime/src/abi/structure.rs`, and
  `scalar_decoders_reject_a_valid_constructor_without_scalar_storage` in `lean-rs/tests/abi_native_roundtrips.rs`.
- **Scalar C slots.** An unboxed scalar crosses in the C type that Lean's C code declares for it. Signed integers use
  the unsigned type of the same width, so C widens a narrow one as compiled Lean code expects. Checked by
  `signed_scalar_arguments_cross_in_the_unsigned_slot` and `signed_scalar_results_keep_their_sign` in
  `lean-rs-runtime/src/abi/tests.rs`, and `typed_export_lookup_passes_signed_scalars_through_the_unsigned_slot` and
  `typed_export_lookup_boxes_negative_int8_and_int16` in `lean-rs-runtime/src/module/tests.rs`.
- **Fuzzed decoding.** The `abi_decode` target checks decoder errors under AddressSanitizer. It also round-trips
  integers from arbitrary byte strings and compares `Nat` narrowing with Rust's checked conversion.
  Checked by the "ABI fuzz smoke" step in `.github/workflows/ci.yml` for Linux release candidates.

### Loading and exports

- **Typed exports.** `LeanCapability::exported` binds an export only when the Lean type the build recorded is the one
  the Rust signature names and the symbol is the kind that type implies, a function or a global; otherwise the error
  names both. The build reads each type from Lean after Lake builds the library. It records no type for an `unsafe`
  export, whose type does not state all its rules, so only an unchecked binding reaches one. Checked by
  `typed_export_lookup_calls_a_matching_export_without_unsafe`, `typed_export_lookup_refuses_a_mismatched_lean_type`,
  `typed_export_lookup_requires_a_recorded_lean_type` and `typed_export_lookup_refuses_a_kind_the_type_does_not_imply`
  in `lean-rs-runtime/src/module/tests.rs`, `signatures_match_the_reader_spelling` in
  `lean-rs-runtime/src/module/exported.rs`, `checked_export_refuses_an_unsafe_lean_export` in
  `lean-rs/tests/callback_registry.rs` and `a_build_writes_the_manifest_for_the_library_lake_names` in
  `lean-toolchain/src/build_helpers.rs`, and `the_reader_skips_unsafe_exports` in `lean-toolchain/src/export_types.rs`.
- **Build manifests.** `LeanCapability::from_build_manifest` loads a manifest only when it records this process's Lean
  header digest and the SHA-256 the build saw for every dylib it names, and keeps those libraries loaded for the
  process. Checked by the `build_manifest_check_*` tests in `lean-rs-runtime/src/module/tests.rs` and
  `every_dylib_needs_a_recorded_digest_that_still_matches` in `lean-toolchain/src/manifest_validation.rs`.
- **C-slot exports.** The low-level loader binds an export only when the manifest's C-slot signature
  matches the requested argument and return shapes and the library holds the symbol. Checked by
  `checked_export_lookup_succeeds_with_matching_manifest_signature`,
  `checked_export_lookup_rejects_wrong_argument_shape`, `checked_export_lookup_rejects_wrong_return_shape`,
  `checked_export_lookup_reports_missing_signature_metadata` and
  `checked_export_lookup_reports_manifest_symbol_missing_from_dylib` in `lean-rs-runtime/src/module/tests.rs`.
- **Refused before Lean runs.** A missing, malformed or stale manifest, an unsupported schema or toolchain, and a
  missing library, dependency, symbol or initializer each fail with their own stable code before any native code runs.
  Checked by the `*_reports_stable_code` tests in `lean-rs-runtime/src/module/preflight.rs`.
- **Initializers.** A failed initializer stays failed for every later handle, and a library's finalizer survives a
  failed initializer, a failed dependency lookup and the drop of a worker bundle. Checked by
  `failed_initializer_stays_failed_across_handles` in `lean-rs-runtime/src/module/tests/initializer_failure.rs`, and
  `finalizer_survives_primary_initializer_failure`, `finalizer_survives_later_dependency_lookup_failure` and
  `finalizer_survives_successful_worker_bundle_drop` in `lean-rs-runtime/src/module/tests/partial_bundle.rs`.
- **Images stay mapped.** Reopening a pinned image adds no wrapper; a value outliving a pinned capability keeps its
  image; a capability bundle keeps its transitive dependency after its opener returns. Checked by
  `reopening_pinned_image_does_not_retain_additional_wrappers` and `pinned_capability_keeps_image_for_escaping_value` in
  `lean-rs-runtime/src/module/library.rs`, and
  `public_capability_bundle_keeps_transitive_dependency_after_opener_returns` in
  `lean-rs/tests/loader_regressions.rs`.

### Callbacks and shims

- **Registered callbacks.** A registered callback runs through a typed Lean export, a scoped callback may borrow stack
  data, and a callback can stop a Lean loop. Checked by `registered_callback_runs_through_typed_lean_export`,
  `scoped_progress_callback_can_borrow_stack_context` and `callback_can_stop_lean_loop_cleanly` in
  `lean-rs/tests/callback_registry.rs`.
- **Callback handles in safe calls.** A checked export takes `&LeanCallbackHandle` or `LeanProgressScope` as the interop
  shim's `Handle` structure, whose Lean type names the payload, so a handle for another payload is refused. Checked by
  `checked_export_passes_a_tick_handle_to_lean`, `checked_export_passes_a_scoped_callback_to_lean`,
  `checked_export_passes_a_string_handle_to_lean` and `checked_export_refuses_a_handle_for_another_payload` in
  `lean-rs/tests/callback_registry.rs`.
- **Scoped callbacks end with their owner.** Dropping a `LeanProgressCallback` refuses calls that start afterwards with
  `StaleHandle` and waits for running calls before it frees the borrowed closure. A checked export takes only the
  `LeanProgressScope` that `LeanProgressCallback::scope` lends, and the scope ends the registration however its body
  exits, so `mem::forget` cannot leave Lean a `Handle` to a closure whose borrows have ended. Checked by
  `dropping_a_scoped_callback_waits_for_running_calls`, `a_progress_scope_ends_its_registration_on_every_exit` and
  `stale_registration_ids_are_rejected_before_dispatch` in `lean-rs-runtime/src/callback.rs`, and by the compile-fail
  tests `progress_registration_is_not_a_lean_type` and `progress_scope_cannot_leave_its_body` in
  `lean-rs/tests/compile_fail/`.
- **Raw callback calls are unsafe.** Lean code that passed the kernel check and uses no `unsafe`, `sorry`, added axiom,
  `@[implemented_by]` or `@[extern]` reaches a Rust trampoline only through a `Handle`, and it cannot build one or
  change one's fields: a `Handle` carries a private proof of the shim's opaque `Genuine`, which such code cannot prove
  and Lean erases. `@[implemented_by]` and `@[extern]` let compiled code differ from what the kernel checked, so a
  library that skips the kernel check or uses one of these is responsible for its compiled code: that code must not
  build a `Handle`, change one's fields, or call the raw helpers with numbers Rust did not supply. The raw `call` and
  `loop` helpers, and each shim that passes their two `USize` values on, are `unsafe`. Checked by the `#guard_msgs` and
  `fail_if_success` blocks in `fixtures/interop-shims/LeanRsInteropConsumer/Callback.lean`, which fail the fixture
  build.
- **No unwind into Lean.** A panic in a Rust callback stops at the trampoline and returns a status.
  Checked by `callback_panic_is_contained_at_registry_trampoline` in `lean-rs/tests/callback_registry.rs` and
  `rust_callback_panic_is_caught_before_returning_to_lean` in `lean-rs/tests/callback_trampoline.rs`.
- **Checked dispatch.** A stale registration id or a wrong payload tag is refused before the payload is read. Checked by
  `stale_registration_ids_are_rejected_before_dispatch`, `mismatched_tags_are_rejected_before_payload_access` and
  `status_bytes_round_trip` in `lean-rs-runtime/src/callback.rs`, and `wrong_payload_returns_status_without_panic` in
  `lean-rs/tests/string_callback_abi.rs`.

### Errors

- **Stable codes.** Each diagnostic code has its own stable id. Checked by `diagnostic_code_as_str_is_stable` in
  `lean-rs-runtime/src/error/tests.rs`.
- **Bounded messages.** Host messages, Lean exception text and panic payloads stop at `LEAN_ERROR_MESSAGE_LIMIT`, 4 KiB.
  Checked by `host_constructor_bounds_oversize_message`, `lean_exception_constructor_bounds_oversize_message` and
  `catch_callback_panic_bounds_oversize_panic_payload` in `lean-rs-runtime/src/error/tests.rs`.

### Lake

- **Ask Lake.** Code reads no Lake file and builds no path in Lake's layout. The exceptions are the files the CI step
  lists, each with its reason: workflows and release scripts that put Lake's library directories on the Linux loader
  path, the qualification harness, fixtures and tests that pin a library or write a small workspace by hand, and sources
  that ship a committed `lake-manifest.json` without parsing it. Checked by the step "Ask Lake, never read its files" in
  `.github/workflows/ci.yml`.
- **Import roots.** `lake env` gives the search path. lean-rs keeps Lake's order, drops Lake's own library directory,
  and refuses an answer it cannot check. Checked by `lean_path_keeps_lakes_order_and_drops_lakes_own_directory` and
  `lean_path_refuses_an_answer_lean_toolchain_cannot_check` in `lean-toolchain/src/lake.rs`.
- **Shared libraries.** `lake query <lib>:shared` builds the library and prints its path. With `--no-build`, Lake exits
  3 when it would have to build, and a probe is ready only for a built library with the same manifest. Checked by
  `a_query_returns_the_one_file_lake_prints` in `lean-toolchain/src/lake.rs` and
  `a_probe_is_ready_only_for_built_libraries_and_the_same_manifest` in `lean-toolchain/src/build_helpers.rs`.
- **The caller may run Lake.** Each question comes as a command and a reader, so a caller that runs its own processes
  runs the command and hands back the output. Checked by `a_caller_runs_the_command_and_hands_back_its_output` in
  `lean-toolchain/src/lake.rs`.
- **Lake's errors pass through.** A missing library or target keeps Lake's message, failure detail is one bounded line,
  and a root without a lakefile runs no Lake. Checked by `lakes_messages_for_a_missing_library_name_it`,
  `failure_detail_is_one_bounded_line` and `a_root_without_a_lakefile_runs_no_lake` in `lean-toolchain/src/lake.rs`, and
  `lakes_report_of_a_missing_target_passes_through` in `lean-toolchain/src/build_helpers.rs`.
- **Versioned shim output.** With a generated-output key, every library Lake reports must lie below the key's directory
  and be a regular file with one hard link. When one lies elsewhere, the build has Lake read its lakefiles again once,
  and a probe reports it not ready. The interop library comes first among dependencies. Checked by
  `a_keyed_build_has_lake_read_its_lakefiles_again_once`, `keyed_libraries_must_not_be_aliased` and
  `the_interop_library_comes_first_among_dependencies` in `lean-toolchain/src/build_helpers.rs`.
- **Rerun triggers.** Cargo reruns a build script when a top-level file or a Lean source changes. Checked by
  `source_triggers_cover_top_level_files_and_lean_sources` in `lean-toolchain/src/build_helpers.rs`.
- **Manifests.** Builds write compact JSON so callers can transport the original bytes in bounded messages.
  Probes accept indented JSON too. A handle pins the exact bytes it read. Checked by
  `a_build_writes_the_manifest_for_the_library_lake_names` and the [packaged fixture](../fixtures/bindings/build.rs).
  A manifest with an old schema, or with a header digest that differs from the toolchain's, is refused.
  Checked by `old_manifest_schema_is_rejected` and `fingerprint_rejects_mismatched_header_digest` in
  `lean-toolchain/src/manifest_validation.rs`.

### Process groups and source packages

- **Owned groups.** `OwnedCommandGroup` runs a command in its own process group and signals only that group. When it
  cannot observe the group, cleanup stays pending and sends no signal; after `ECHILD` it never signals again, even if
  the pid comes back. Checked by `echild_permanently_revokes_signaling_even_if_pid_could_be_reused`,
  `observation_failure_keeps_cleanup_pending_without_signaling` and
  `stopping_one_group_leaves_an_unrelated_private_group_running` in `lean-toolchain/src/process_group/tests.rs`.
- **Source-package cache.** Concurrent first writes of one cache entry take turns on the entry's file lock; the wait is
  bounded and stops on cancellation. Checked by `concurrent_first_materialization_serializes_same_entry` and
  `a_held_entry_lock_bounds_the_wait_and_cancellation_stops_it` in `lean-toolchain/src/source_package.rs`.

### Packaging and API

- **Release identity.** [Qualification](../scripts/qualification.py) accepts the successful CI push on main for
  the same commit, Rust toolchain, Lean pin and five archive hashes. Both platform jobs and the API, package
  and fuzz checks must have passed on the same attempt. [Tests](../scripts/tests/test_qualification.py) check
  that missing or stale evidence sends the release and recovery workflows through the full CI matrix.
  Both paths compare fresh archives again before uploading. The repository's CI workflow and GitHub's run
  and artifact records are trusted.
- **Deliberate API.** The API of each published crate except `lean-rs-abi` matches its baseline in `docs/api-review/`,
  and a change updates the baseline in the same commit. Checked by the "Public-API diff vs committed baselines" step in
  `.github/workflows/ci.yml`, and by `scripts/prerelease.sh`.
- **Packages build without Lean.** Each crate's package holds the files it needs, and its docs build from the tarball
  with `DOCS_RS=1` and no Lean on `PATH`. Checked by `scripts/check_package_docsrs.py`.

## Known limits

Lean's process-wide imports, initializers and allocator state survive the last handle. Only process exit resets Lean.

- **Sanitizers.** [Routine CI](../.github/workflows/sanitizer.yml) runs ASan on `lean-toolchain` and Miri
  on Rust-only `lean-rs-sys` helpers. Linux CI fuzzes ABI decoding for release candidates. The focused resource
  ASan run above was separate. Lean's shared runtime remains uninstrumented.
