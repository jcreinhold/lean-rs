# Changelog

All notable changes to the published `lean-rs` workspace crates are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); each crate version is governed by Cargo's `0.x` semver. Items
inside `pub(crate)` modules are not part of the public API and are excluded from this log.

The README's [version matrix](README.md#version-matrix) lists the Lean releases, Rust version and platforms that the
current release supports. `.claude/skills/release-lean-rs/SKILL.md` describes how to cut a release.

## [Unreleased]

## [0.19.1]

### Fixed

- Builds write compact capability manifests. This reduces the size of messages carrying a manifest with many
  typed exports. Existing indented manifests remain readable. Rebuild the capability to get the smaller file.

## [0.19.0]

### Breaking changes

- Explicit symbols beginning with `lp_`, `meta_initialize_` or `runtime_initialize_` can shadow Lean code
  and are now rejected. Use a generated symbol or rename the entry and its callers. Providers sharing a
  Cargo target directory need distinct library names even on a case-insensitive filesystem.
  [Upgrade all Lean-linked dependencies together](https://github.com/jcreinhold/lean-rs/blob/v0.19.0/README.md#upgrading-from-018).

### Added

- A Rust-backed Lean library can use Lake's shared plugin support for `#eval` and the language server
  in an importing project. Restart the importing file after Rust edits. See the [installation guide](https://github.com/jcreinhold/lean-rs/blob/v0.19.0/docs/lean-calls-rust.md).
- `rust_extern` can derive the native symbol from the package, module and declaration. Explicit names
  remain available. Lake rejects reserved Lean wrapper names, symbol conflicts and duplicate Cargo archive
  paths across providers. Generated code no longer needs a direct `lean-rs-sys`
  dependency in the application.
- Native Lean callers can query a Rust resource without a visitor and stream values to a Lean visitor
  without a resource. Ordinary calls and `rust_extern` now take up to 12 owned arguments. Use the matching
  Lake package and Rust crates when regenerating adapters.
- `rust_type` now proves both inverse laws for each generated Lean record or variant conversion.
  Use `T.leanRsDecode_encode` for an application value and `T.leanRsEncode_decode` for its wire representation.

## [0.18.2]

### Changed

- Cargo now generates checked calls from versioned export signatures. Both generators use the same first-order
  Rust type mapping. Existing 0.18.1 manifests remain readable. Regenerate bindings from a fresh build or probe
  if another build replaces its manifest.

## [0.18.1]

### Fixed

- Both binding generators now reject a record or variant encoder whose declared representation disagrees
  with its constructor fields. The diagnostic names the type before Rust compilation.

## [0.18.0]

### Added

- The `leanRs` Lake package provides `rustStatic` for native Lean libraries implemented in Rust. Select an
  interface module to generate checked entry points and link Cargo's static library into importing executables.
  The generator supports the same first-order values as Rust-to-Lean calls, including nested arrays, options,
  products and `Except`, with one owned argument and an `IO` result.
  See [Call Rust from a native Lean executable](https://github.com/jcreinhold/lean-rs/blob/v0.18.0/docs/lean-calls-rust.md).
- Both generators and checked calls support `lean_rs::abi::{ByteArray, Nat, Int}`, including nested values.
  `ByteArray` stores packed bytes. `Vec<u8>` still maps to `Array UInt8`. `Nat` and `Int` preserve arbitrary
  precision using `num-bigint`.
- Generate Rust structs and enums for concrete Lean records and variants in both directions. The Lake
  package supplies `rust_type`, `rust_export` and `rust_extern`. The Cargo build helper loads the support
  library before initializing a module that imports it.
- Native Lean applications can own a `LeanRs.Resource` and pass a typed Lean visitor to Rust. The
  [search example](https://github.com/jcreinhold/lean-rs/blob/v0.18.0/examples/lean-calls-rust/Search.lean) reuses one index across tasks, calls back into
  Lean for each match and stops on request.

### Fixed

- `abi::nat::try_to_u64` and `try_to_usize` accept heap integers that fit the destination, including
  `2^63` on 64-bit platforms. Both reject overflow.
- Lean's size queries now report the allocation size of external objects created by `lean-rs-sys`.

## [0.17.0]

### Added

- Generate typed Rust calls from a built Lean capability. The standalone Cargo example exercises checked binding and the
  Lake example generates native entry adapters for owned unary calls returning Lean `IO`.
- `lean-rs-sys` exposes Lean 4.37's `lean_inc_ref_huge_n` for increments above the inline limit.

### Fixed

- The reference-count helpers now honor Lean 4.37's frozen counts and avoid writes to read-only literals.

### Changed

- The 0.17 binding release contains five crates and no host dependencies. The public `lean-rs` facade and the host
  adapter share `lean-rs-runtime`. Import prover services and worker tokens directly from their owners in the separate
  host repository. See the
  [0.16 migration table](https://github.com/jcreinhold/lean-rs/blob/v0.17.0/README.md#upgrading-from-016).
- Build scripts now report the selected Lean prefix and docs.rs mode in verbose output. Missing toolchain and platform
  warnings remain visible in normal builds.

## [0.16.0]

### Changed

- lean-rs now requires Lean 4.37.0. It drops 4.36.0 because the worker tests pin one release's binaries and the shipped
  worker needs the matching versioned shims.

### Removed

- Lean 4.37.0 no longer exports `lean_utf8_strlen`, so `lean-rs-sys` drops the binding. Use `lean_utf8_n_strlen` with
  the UTF-8 byte count, excluding the trailing NUL.

### Fixed

- A worker child no longer frees its pooled sessions when the parent stops it. On `Terminate` it answers and returns
  without dropping them, and the kernel reclaims their memory when the process exits. Freeing them was the largest part
  of a stop that the child controls, and on a loaded macOS runner one stop outlasted the parent's 2 s grace period, so
  the parent killed a child that was stopping cleanly.

## [0.15.0]

Breaking: lean-rs supports only Lean 4.36.0, the signed integers change their C representation and lose their
`LeanExportAbiRepr` variants, the raw Lean callback helpers are `unsafe`, and `LeanCapability::exported` refuses an
`unsafe` Lean export.

### Removed

- lean-rs supports only Lean 4.36.0. The build refuses the 4.31.0-rc1 to 4.35.0 headers, and 4.30.0's too. The SDK
  worker qualification, the keyed shim outputs and the shipped-crate template's worker work only on 4.36.0, and 4.30.0
  also lacks the `Plugin` type that the host shims pass to `Lean.importModules`. In 0.14.0 the template's worker already
  refused to start on releases before 4.36.0, and the host shims failed to build on 4.30.0. `SUPPORTED_TOOLCHAINS`, the
  digest manifest, CI and the README version matrix now hold only 4.36.0.

### Changed

- `i8`, `i16`, `i32`, `i64` and `isize` cross the C boundary in the unsigned slot of the same width, as Lean's C code
  declares `Int8`, `Int16`, `Int32`, `Int64` and `ISize`. Their `LeanAbi::CRepr` is now `u8`, `u16`, `u32`, `u64` and
  `usize`, and the signed types no longer implement `LeanCReprAbi`.
- `lean_toolchain::LeanExportAbiRepr` loses `I8`, `I16`, `I32`, `I64` and `ISize`. No Lean export has a signed C slot,
  and no Rust type maps to these variants now, so a manifest that spells one, from `i8` to `isize`, is refused.
- In the interop shims, `call`, `loopCore` and `loop` in `LeanRsInterop.Callback.Tick` and
  `LeanRsInterop.Callback.String` are `unsafe`. They take the trampoline as a `USize`, and the C helper jumps to it, so
  a value that Rust did not supply could run any code. Safe Lean code calls a Rust callback through `Handle.call` or
  `Handle.loop`, which stay safe because Lean code that passed the kernel check and uses no `unsafe`, `sorry`, added
  axiom, `@[implemented_by]` or `@[extern]` cannot build a `Handle` or change one's fields. A library that skips the
  kernel check or uses one of these is responsible for its compiled code: that code must not build a `Handle`, change
  one's fields, or call the raw helpers with numbers Rust did not supply. A Lean export that passes the two `USize`
  values on must be an `unsafe def`, as the host shims' progress exports now are.
- The shims' `Tick.Handle` and `String.Handle` carry a private proof of an opaque `Genuine`, so Lean code can no longer
  build one with the `constructor` tactic or a structure that extends it, which 0.14.0 allowed. Lean erases the proof,
  so the C layout stays two `USize` scalars and Rust code needs no change.
- The type reader that `CargoLeanCapability` runs records no type for an `unsafe` Lean export, so
  `LeanCapability::exported` refuses one with `MissingLeanType`, and only `exported_unchecked` binds it. The type of an
  `unsafe` export does not state all its rules, so a type check cannot make a call to it safe. 0.14.0 let a checked
  binding reach an `unsafe def` export whose argument and result types have Rust counterparts.
- Dropping a `LeanProgressCallback` refuses calls that start afterwards, which return `StaleHandle`, and waits for calls
  still running on other threads before it frees the closure. Lean may therefore keep the handle, and the drop can block
  until those calls return.

### Added

- `LeanType` for `i8` and `i16`, spelled `Int8` and `Int16`, so `LeanCapability::exported` accepts them.
- `LeanProgressCallback::scope`, which runs a closure with a `LeanProgressScope`: a progress callback whose closure
  borrows from the caller, spelled `LeanRsInterop.Callback.Tick.Handle`, which an export bound through
  `LeanCapability::exported` takes. The scope ends the registration however the closure exits. A value from
  `LeanProgressCallback::register` gets no `LeanType`, since `mem::forget` could skip its drop and leave Lean a handle
  to a closure whose borrows have ended.

### Fixed

- A negative `i8` or `i16` crossed in the wrong C slot. Lean's C code takes and returns these types as `uint8_t` and
  `uint16_t`, but lean-rs declared them signed. An argument reached Lean sign-extended, and compiled Lean code may trust
  the caller to have zero-extended it, so an export that widened its `Int8` argument returned `0xFFFF_FFFF` for -1, on
  Apple arm64 and on x86-64 Linux. A result came back zero-extended where rustc expected sign extension, so in optimised
  builds on Apple arm64 a returned -1 widened to 255 and compared unequal to -1. Debug builds read results right.
- The callback registry's id counter no longer wraps. Once it has handed out `usize::MAX - 1` ids, registration fails
  with an internal error, so a stale id that Lean keeps never reaches a later registration, as the docs promise.

## [0.14.0]

Breaking: the typed export call is safe, and `LeanCapability::from_build_manifest` takes a `LeanBuildManifest`. Rebuild
each capability with this release's `lean-toolchain`, so its manifest records export types and dylib hashes.

### Removed

- `lean_rs_host::meta::LeanMetaOptions::namespace_context`. The meta services never read it: each takes an elaborated
  `Expr`, whose constants already carry their full names. Worker meta requests ignore
  `LeanWorkerElabOptions::namespace_context`, which elaboration still uses.

### Changed

- `LeanCapability::exported` and `LeanExported::call` are safe. The build records the Lean type of each `@[export]`
  declaration in the capability manifest, and `exported` returns a handle only when that type is the one the Rust
  signature names and the symbol is the kind that type implies. Otherwise it returns
  `LeanCheckedExportError::LeanTypeMismatch`, which names both types, or `MissingLeanType` when the manifest records no
  type for the symbol. `exported` no longer reads C-slot export signatures, and a lookup that succeeds keeps the
  capability's libraries loaded for the rest of the process. On a thread that is not attached, `call` returns
  `LeanError::Host` with stage `HostStage::RuntimeInit`.
- `LeanCapability::from_build_manifest` is safe and takes a `LeanBuildManifest` in place of a `LeanBuiltCapability`. The
  new `build_manifest!` macro embeds the manifest that the build script named. Before it loads anything,
  `from_build_manifest` checks the toolchain fingerprint, and it refuses a manifest that records no Lean header digest
  or no SHA-256 for a dylib, or whose dylib no longer matches its SHA-256. It keeps the libraries loaded for the rest of
  the process.
- `LeanCapability::from_manifest_snapshot` reads the manifest's export types; its safety contract now covers them.
- `LeanModule::exported_unchecked` returns the new `LeanUncheckedExport`, whose `call` stays `unsafe`.
- `lean_toolchain::CargoLeanCapability` runs a small Lean program after Lake builds a library, to read the Lean type of
  each export, and writes those types and the SHA-256 of each dylib into the manifest. `CapabilityManifest` gains the
  fields `export_types` and `dylib_sha256` and the method `check_dylib_digests`, and `LeanLoaderDiagnosticCode` gains
  `DylibDigestMismatch`.

### Added

- The sealed traits `LeanType` and `LeanTypedArgs`, which name the Lean type of each Rust argument and result type that
  `exported` accepts. Their docs list the pairs.
- A typed export can take `&LeanCallbackHandle<P>`. Rust passes it as the new interop shim structure
  `LeanRsInterop.Callback.Tick.Handle` or `LeanRsInterop.Callback.String.Handle`, so a Lean export takes one `Handle` in
  place of the registration id and trampoline as two `USize` values. The structures' `call` and `loop` methods mirror
  the existing helpers. The export handle's type carries the borrow, so the registration outlives every call.
- `lean_toolchain::LeanExportType`, one export's symbol and recorded Lean type.

## [0.13.0]

Breaking: upgrade the worker parent and worker child together. The worker protocol moves to version 15, and the public
items listed below are gone.

### Removed

- The worker pool and capability builder. `lean-rs-worker-parent` loses `LeanWorkerPool`, `LeanWorkerPoolConfig`,
  `LeanWorkerPoolSnapshot`, `LeanWorkerSessionKey`, `LeanWorkerSessionLease`, `LeanWorkerRestartPolicyClass`,
  `LeanWorkerCapabilityBuilder` and `LeanWorkerCapability`; the errors `WorkerPoolExhausted`,
  `WorkerPoolMemoryBudgetExceeded`, `WorkerPoolQueueTimeout`, `LeaseInvalidated` and `CapabilityMetadataMismatch`; the
  bootstrap codes `CapabilityMetadataMismatch` and `CapabilityPreflight`; and the `LeanWorkerStats` fields
  `last_capability_load_elapsed`, `last_first_command_elapsed`, `last_warm_command_elapsed` and `stream_requests`. Open
  a host session through `LeanWorkerHostHandleBuilder`, as the template does with `shims_only`.
- The JSON and streaming commands: `LeanWorkerJsonCommand`, `LeanWorkerStreamingCommand`,
  `LeanWorkerSession::{run_json_command, run_streaming_command, run_data_stream}`, the sinks `LeanWorkerDataSink`,
  `LeanWorkerTypedDataSink` and `LeanWorkerDiagnosticSink`, the types `LeanWorkerDataRow`, `LeanWorkerTypedDataRow`,
  `LeanWorkerDiagnosticEvent`, `LeanWorkerStreamSummary` and `LeanWorkerTypedStreamSummary`, and the errors
  `StreamCallbackFailed`, `StreamExportFailed`, `StreamRowMalformed`, `DiagnosticSinkPanic`,
  `TypedCommandRequestEncode`, `TypedCommandResponseDecode`, `TypedCommandRowDecode` and `TypedCommandSummaryDecode`.
  The protocol loses `Request::{RunDataStream, JsonCommand}`, `Response::{StreamComplete, StreamExportFailed,
  StreamCallbackFailed, StreamRowMalformed, JsonCommand}`, `StreamSummary` and `DataRowEmitter::per_stream_counts`.
  `lean-rs` loses `TrustedWorkerCapability::bind_stream`, `WorkerStreamBinding` and
  `WorkerExportContract::StringStream`, and the interop shims lose the Lean module `LeanRsInterop.Worker.Stream`.
- `LeanWorker::{restart, terminate}` and `LeanWorkerHostHandle::{restart, terminate}`. Call `cycle` to replace the child
  and `shutdown` to stop it.
- Only the supervisor used `inherit_checked_native_loader_environment`, `LeanWorkerExitObservation` and the
  `LEAN_WORKER_KILL_WAIT_TIMEOUT_DEFAULT`, `LEAN_WORKER_REQUEST_TIMEOUT_DEFAULT`,
  `LEAN_WORKER_REQUEST_TIMEOUT_LONG_RUNNING` and `LEAN_WORKER_SHUTDOWN_TIMEOUT_DEFAULT` constants, so they are now
  crate-private.
- `lean_rs_worker_child::install_worker_authority`. Pass the authority to `run_worker_child_with_authority`.
- `WorkerAuthority::use_generated_project_imports`, the worker's `--lean-rs-ready-host-artifacts-generated` flag and
  version 2 of the host artifact descriptor. See `WorkerAuthority::project_import_roots` under Changed.
- The host session pool: `SessionPool`, `SessionPoolConfig`, `SessionPoolMemoryPolicy`, `PooledSession`, `PoolStats`,
  `SessionPoolKeyMissReason` and the `lean_rs_host::host::pool` module. Open sessions directly, or through a worker,
  which keeps its own pool.
- Declaration search scores: `DeclarationSearchScope`, `DeclarationSearchBias`,
  `DeclarationSearchRequest::scope_biases`, `DeclarationSearchRow::{rank, score}`,
  `DeclarationSearchFacts::after_scope_filter` and `DeclarationSearchTimings::rank_micros`, in `lean-rs`,
  `lean-rs-host`, and as their `LeanWorkerDeclarationSearch*` forms in the protocol and parent crates.
- The code that read Lake's files or computed its output paths. `lean-toolchain` loses `olean_candidate`,
  `LeanModuleDiscoveryDiagnostic`, `SourcePackageManifestPolicy`,
  `SourcePackageMaterializationRequest::manifest_policy`, `build_lake_target`, `build_lake_target_quiet`, the hidden
  `CargoLeanCapability::probe_ready_strict` and `LinkDiagnostics::LakeBuildFailed`. Its build script no longer digests
  the fixture's Lake outputs, so `LAKE_FIXTURE_DIGEST` and `ToolchainFingerprint::fixture_sha256` are gone and artifact
  manifests drop `toolchain_fingerprint.fixture_sha256`.
- Other `lean-toolchain` items with no caller outside the crate: the `inherited_pipe` module,
  `process_group::{MeasuredChild, WaitedChildUsage, current_group_is_singleton}`, `required_symbols`,
  `emit_lean_link_directives` (use `emit_lean_link_directives_checked`), `capability_env_var`,
  `capability_manifest_env_var`, `HOST_TRIPLE` (read `ToolchainFingerprint::current().host_triple`),
  `LOADER_DIAGNOSTIC_TEXT_LIMIT` and `bound_loader_text`.
- `lean-rs` loses `DiagnosticCapture`, `CapturedEvent` and `DIAGNOSTIC_CAPTURE_DEFAULT_CAPACITY`; a test that wants the
  crate's `tracing` events installs its own subscriber. It loses `LeanRuntimePreflight` and its alias
  `LeanCapabilityPreflight`: `LeanCapability` checks its manifest and artifacts before `dlopen`, and
  `lean_toolchain::manifest_validation::check_static` checks a manifest alone. `abi::nat::{from_u64, from_usize}` are
  crate-private; read a Lean `Nat` with `try_to_u64` or `try_to_usize`.
- `lean_rs_host::LEAN_PROOF_SUMMARY_BYTE_LIMIT`. The `ProofSummary` docs state the 4,096-byte cap on each field. The
  `lake_build_helper` example goes too.
- The `lean-rs-interop-shims` crate, which only copied the interop Lean package into a build root. Its last release,
  0.12.0, stays on crates.io. The Lean package stays at `crates/lean-rs/shims/lean-rs-interop-shims`, and `lean-rs-host`
  still bundles a copy.

### Changed

- Worker protocol 14 → 15. Declaration search rows come in the order of how the full name matched the fragment (exact,
  then prefix, then substring), then by name, so a limit keeps the closest names. An exact match compares case; prefix
  and substring ignore ASCII case, as the filter does. Each row carries `name_match: Option<DeclarationNameMatchKind>`
  (`LeanWorkerDeclarationNameMatchKind` in the worker crates), which is `None` when the request had no fragment, and the
  timings report `sort_micros`.
- A declaration with the instance attribute has the kind `"instance"` in search rows, and the kind filter matches that
  label.
- Each `LeanWorkerRestartReason` says through `is_planned` whether the restart policy or a caller asked for it. Only
  abnormal restarts count against the restart window. The supervisor itself replaces a child that exited, aborted or
  lost its session, and reports why with the new reasons `ChildExit`, `RequestFailed`, `SessionMissing` and
  `StartFailed`. A worker that uses up the window refuses work until the window passes, and
  `LeanWorkerError::RestartLimitExceeded::retry_after` says how long that is. `LeanWorkerLifecycleSnapshot` gains
  `abnormal_restarts`, `abnormal_restarts_in_window` and `restart_retry_after`, and `LeanWorkerStats` gains
  `abnormal_restarts`.
- `lean-rs` asks Lake for import roots and library paths instead of reading `lake-manifest.json` or computing paths
  under `.lake`. `LeanHost` asks Lake for a project's roots once; `LeanHost::with_import_roots(self, Vec<PathBuf>)`
  takes roots the caller already has. `LeanHost::project_library_path(&self, lib: &str) -> LeanResult<PathBuf>` takes
  only the library name, asks Lake and never builds. The worker child takes a project's roots from
  `WorkerAuthority::project_import_roots(&self, &Path) -> LeanResult<Option<Vec<PathBuf>>>`, or else runs `lake env`
  once.
- A capability manifest sits beside the library Lake built; a build script that sets no `generated_output_key` writes it
  to `OUT_DIR`. `CargoLeanCapability::probe_ready` runs Lake without building, though Lake may still write its own
  files.
- `LinkDiagnostics::LakeUnavailable` names the `command` in place of the target. `LakeFailed` replaces
  `LakeBuildFailed`. The new `LakeAnswerInvalid` reports Lake output that is not the answer it documents, such as a
  relative path, and `LakeConfigMissing` a directory with neither `lakefile.lean` nor `lakefile.toml`.
- The module-query cache key no longer hashes the fixture digest, so entries written by 0.12 miss once.
- The bundled host shim sources changed, so a worker prepares its host artifacts again after the upgrade.
- `lean-rs` no longer depends on `tracing-subscriber`. It emits `tracing` events and installs no subscriber.
- Documentation moved. `docs/architecture.md` states the goal, the requirements, who owns what, and each invariant with
  the tests that check it; the README covers installation, one example and the version matrix; `AGENTS.md` holds the
  rules for agents working in this repository; and the `release-lean-rs` and `bump-toolchain` skills hold the release
  and toolchain procedures. The mdbook under `docs/`, its CI build, the Pages workflow, `CONTRIBUTING.md` and the host
  examples README are gone.
- Each crate's README and crates.io description now say what the crate does. The READMEs link to the version matrix.
- The `lean-rs-sys` and `lean-toolchain` build scripts no longer cite a removed doc when the active `lean.h` is outside
  the supported window.

### Added

- `lean_toolchain::LakeWorkspace` asks Lake about one workspace: `LakeWorkspace::new(root)`, `root`, `lean_sysroot` and
  `lean_num_threads`, and three questions. Each question has a form that runs Lake and a pair that lets the caller run
  the command under its own time limit and process group: `lean_path`, or `lean_path_command` with `read_lean_path`;
  `shared_library(lib)`, or `shared_library_command` with `read_shared_library`; and `built_shared_library(lib)`, or
  `built_shared_library_command` with `read_built_shared_library`, which returns `None` when Lake would have to build
  the library.
- `lean_rs_worker_protocol::{WORKER_APPLICATION_INPUT_ENV, PREPARED_HOST_ARTIFACTS_ENV, WORKER_PARENT_LIFELINE_ENV}`
  name the environment variables the parent sets for a worker child, so a program that starts other processes can remove
  them.

## [0.12.0]

Breaking: upgrade the worker parent and worker child together.

### Removed

- The cross-process artifact protocol: shared reader locks, writer demand, the native guardian, owner records, capacity
  slots and read custody in the child. One server now owns each Lake checkout and orders its builds and checks in
  memory, so no other process needs these locks.
- The `lean-rs-writer` crate, with its capped build log and `LEAN_RS_WRITER_*` settings. `CargoLeanCapability` runs Lake
  directly; its writer, bootstrap and lock-wait methods are gone, with `LinkDiagnostics::LakeWriterFailure`.
- `lean-toolchain` loses `native_guardian`, `shared_reader`, `shared_writer` and `writer_demand`.
  `lean-rs-worker-parent` loses the native scope, owner-record and guardian types, the `native_guardian`,
  `lifetime_directory`, `lifetime_socket_directory`, `native_capacity_slot`, `shared_artifact_reads` and
  `shared_writer_executable` builders, `release_host_read` and `scope_closed_without_status`.
- The worker child no longer reads `LEAN_RS_WORKER_PARENT_SOCKET`, `LEAN_RS_WORKER_PARENT_NONCE`,
  `LEAN_RS_WORKER_ARTIFACT_IPC_ROOT`, `LEAN_RS_WORKER_SHARED_ARTIFACT_READS`, `LEAN_RS_WORKER_OWNERS_DIRECTORY` or the
  guardian variables.

### Changed

- Worker protocol 13 → 14. `ReleaseHostRead` and `HostReadReleased` are gone, and the host artifact descriptor and
  runtime metadata lose `artifact_roots`, `artifact_read_epochs` and `effective_import_roots`.
- `LeanPreparedHostArtifacts::from_snapshot`, `LoadedHostArtifacts::load` and `LoadedHostArtifacts::matches_snapshot`
  take no artifact roots, and `LeanCapabilities::artifact_roots` is gone.
- `--lean-rs-ready-host-artifacts` takes no argument and `--lean-rs-ready-host-artifacts-generated` takes only `KEY`.
- A Unix worker child holds the read end of a pipe named by `LEAN_RS_WORKER_PARENT_LIFELINE` and exits with status 125
  when its parent dies, even inside a Lean call. Each child runs in its own process group and inherits the descriptors
  its parent leaves open without `FD_CLOEXEC`. `process_group::spawn_inheriting` is now public.
- On Linux the child no longer sets `PR_SET_PDEATHSIG(SIGTERM)`. The lifeline covers parent death on every Unix, and
  Linux sends that signal when the thread that started the child exits, even while the parent process lives.

### Release

The first `v0.12.0` tag, on `1425402`, failed verification, and no crate was published. On Linux, the parent-death
test's worker passed the workspace's 1.5 GiB Lean memory cap during its `#eval`, and once its parent died it stayed a
zombie, which the fixture qualification counted as a live worker. The TTL eviction test's 1 ms TTL could drop a new
cache entry before the next lookup. Fixing these exposed two more faults: on Linux the child's
`PR_SET_PDEATHSIG(SIGTERM)` could kill the worker before its lifeline stopped it (see Changed), and the typed timeout
test's 50 ms deadline could pass before its first row arrived. The tag now points to the commit that fixes all five.

## [0.11.1]

- A warm worker no longer restarts when another reader holds its brief admission gate. One-pass admission,
  `SharedReader::try_acquire_union`, now waits out that gate as whole-domain admission does, and the reader helper waits
  it out even when it reports writer contention. Writer demand still returns at once, so a warm worker never waits
  behind a writer it may exclude. A server that probes the gate on a timer restarted its warm worker whenever a probe
  met a session open.

## [0.11.0]

Breaking: this release removes public items listed below and changes writer settings. Upgrade the worker parent, worker
child, guardian and writer together.

- A guarded worker that exits before it authenticates no longer leaves its owner record in `dispatching`, which fenced
  every later build and kept its capacity. Its parent closes the record once it reaps the child, and a guardian that
  never bound its record exits instead of retrying forever.
- Upgrade a worker parent and its guardian executable together. When a parent from this release closes such a record, a
  0.10 guardian rejects the record's phase and keeps retrying. The guardian handshake still reports protocol 1, so the
  parent cannot refuse the older guardian.
- The module-query file driver elaborates a whole file, header included, as `lean` does. Header-reading elaborators and
  linters now see the file they run in, positions are file positions, and messages Lean marks silent, such as a
  formatter plugin's records, are dropped as `lean` drops them.
- `lean-rs-host` compiles in its shim sources. `prepare_host_artifacts_in(DEST)`, and the worker's
  `--lean-rs-prepare-host-artifacts DEST`, write them into a new directory and build them there, so an installer can
  give a worker its own copy without reading the Cargo source cache or pinning the shim files' hashes.
- The writer reads and sets only its `LEAN_RS_*` settings. The former `LEAN_HOST_MCP_WRITER_EXECUTABLE`,
  `LEAN_HOST_MCP_WRITER_LOCK_LOANS`, `LEAN_HOST_MCP_WRITER_WORKSPACES` and `LEAN_HOST_MCP_CAPTURE_MODULE_SETUP` names
  are gone, with `LEGACY_MODULE_SETUP_CAPTURE_ENV`. `WRITER_HANDOFF_ENV` now holds two names.
- The managed one-shot and warm declaration inspection is gone. `LeanWorkerHostHandle` loses
  `prepare_managed_artifact_read*`, `inspect_admitted_declaration*`, `validate_managed_warm_continuation` and
  `managed_guardian_binding`; `LeanWorkerNativeScopeLease` loses `managed_guardian_binding` and
  `arm_admitted_reader_deadline`; `LeanWorkerChild::managed_warm_idle_seconds`, `ManagedInspectionOutcome` and
  `ManagedWarmInspectionOutcome` are gone. The protocol drops `ManagedInspectionCommand`, the `PrepareHostRead`,
  `PrepareBoundHostRead` and `InspectDeclarationFenced` requests, and the `HostReadPrepared` and
  `DeclarationInspectionFinished` responses. Use `LeanWorkerHostHandle::inspect_declaration_with_imports` or
  `LeanWorkerSession::inspect_declaration`.
- The guardian no longer takes deadlines or read plans; only the managed inspection sent them. It refuses the
  `prepare_hard_deadline`, `arm_*_hard_deadline`, `finish_hard_deadline` and `plan_reads` frames, drains its worker if
  the parent sends anything after the startup ACK, and ignores `LEAN_RS_WORKER_GUARDIAN_WARM_IDLE_SECS`.
  `native_guardian` loses `WARM_IDLE_TIMEOUT_ENV`, `guardian_deadline_ticks`, `validate_managed_guardian_scope`,
  `observe_managed_guardian_binding` and `GuardianHandle::plan_reads`. It still reads the version 4 owner records older
  guardians wrote.
- The writer's storage turns, stage permits, module-setup capture and source handoff are gone; no consumer used them.
  This removes `SharedWriter::{open_with_storage_request, open_with_write_roots_handoff_observed, stage_ready,
  run_permitted}`, `WriterStageReady`, `WriterStagePermit`, `MODULE_SETUP_CAPTURE_ENV`, the
  `native_guardian::writer_storage` module, `lean_rs_writer::{inspect_writer_storage_turn,
  recover_idle_writer_storage_turn}`, and the helper's `--storage-request`, `writer-lock-path --capabilities` and
  `writer-storage` commands.
- A lock record or owner-registry entry left by a 0.10 storage turn now refuses writer admission instead of reading as a
  stopped writer.
- A host binary can serve the writer's helper subcommands itself: flatten `lean_rs_writer::HelperCommand` into its
  command line and call `HelperCommand::run`. `lean_rs_writer::use_helper_executable` names the helper for a process
  that does not serve them, such as a test, and `lean_rs_writer::contract()` reports it.
- A writer stage can send its stdout and stderr to a capped log file instead of the 64 KiB capture, whose overflow stops
  the stage: set `LEAN_RS_WRITER_LOG` (an absolute path) and `LEAN_RS_WRITER_LOG_LIMIT` (bytes) on the command. Past the
  cap the log gets one truncation line and the stage keeps running. `lean_rs_writer::log::CappedLog` adds a caller's own
  lines under the same cap. A stage the helper refuses, such as for bad log settings, now fails as `NotStarted` and
  leaves the writer open.
- The import planner and Lake module discovery are gone; no consumer used them, and Lake owns the module graph.
  `lean-rs-worker-parent` loses `LeanWorkerImportPlanner`, `LeanWorkerImportPlanConfig`,
  `LeanWorkerPlanMetadataExpectation`, `LeanWorkerModuleWork`, `LeanWorkerPlannedBatch`, `LeanWorkerBatchFingerprint`
  and `LeanWorkerImportPlanError`. `lean-toolchain` loses `discover_lake_modules`, `LeanModuleDiscoveryOptions`,
  `LeanLakeProjectModules`, `LeanModuleDescriptor`, `LeanModuleSetFingerprint`, and the `MissingLakeRoot`,
  `MissingModuleRoot` and `UnsupportedToolchain` variants of `LeanModuleDiscoveryDiagnostic`; `olean_candidate` stays.
  Build a worker with `LeanWorkerCapabilityBuilder::new` or `LeanWorkerCapabilityBuilder::from_built_capability`.
  `mathlib_scale_probe` no longer reads `LEAN_RS_MATHLIB_ROOT` or `LEAN_RS_MATHLIB_SCALE_LIMIT`.

## [0.10.17]

- Applications can bind one native owner directory and pass it to cooperating workers, guardians, and writers.
  Standalone SDK callers default to an SDK-owned directory. Workers and writer payloads refuse owner-directory overrides
  that would split custody.
- The standalone writer supports SDK-owned settings and can serve as the worker's guardian. Former settings are accepted
  during the transition. Conflicting values are refused before startup or command dispatch.

## [0.10.16]

- Managed callers can transfer exclusive lock custody to the Ready writer helper before dispatch. The helper exit
  observation retains the original lock identities even when Ready fails, so callers can verify closure separately.

## [0.10.15]

- Managed declaration inspections can reuse the same guarded Lean worker after the exact terminal reply, guardian
  acknowledgement, and durable attempt completion. Warm guardians enforce idle expiry and retain custody until exact
  closure is confirmed.

## [0.10.14]

- Supervised Lean callers can use the admitted module setup and exact source to retrieve a declaration's proof state
  with bounded diagnostics, or try independent tactic candidates without editing the source file.
- Managed writer callers can retain the original helper’s exact exit status after a failed Ready handshake or close
  timeout and use it alongside their existing settlement checks.

## [0.10.13]

- Managed launchers can fence the exact project lock union and native admission while changing the launcher selector.
  The transition requires prior writer custody and registry work to be settled and preserves lock inodes.
- A missing registry admission lock now gives explicit first-use initialization guidance without creating a replacement
  mutex during cutover or rollback.

## [0.10.12]

- Managed hosts can bind one standalone writer stage to the exact helper's Ready identity and the original boot-clock
  deadline. The helper and its blocked exec wrapper check the same expiry, and the caller retains the existing explicit
  close and retirement checks.
- An attempted permitted run seals further execution even if local validation refuses before delivery.
- After a permitted run closes its control pipe, the parent can still confirm cleanup through the exact helper exit
  observed by its original child waiter.
- External managed readers can arm their original boot-clock deadline on the exact guardian scope after it retains read
  descriptors. The existing startup acknowledgment and the guarded payload release remain separate.

## [0.10.11]

- A managed host can cancel the exact already-admitted declaration inspection with its worker cancellation token.
  Cancellation preserves the original hard deadline and reports retirement separately.
- Worker applications can narrow a manifest-approved String export to an exact metadata, doctor, or JSON command payload
  before entering the export. Applications that rely on snapshot-wide approval keep their existing behavior.

## [0.10.10]

- Managed hosts can reserve shared project and shim artifact reads before opening a Lean session. After the original
  guardian acknowledges the hard deadline, the same worker opens the session, verifies its runtime metadata, and
  performs one admitted declaration inspection. The SDK reports the inspection and retirement separately. This route
  requires matching worker parent and child versions.
- The guardian rejects caller-reported progress and enforces the original hard deadline when trusted activity is
  unavailable.
- Owner-record collection preserves the original guardian's closure receipt while the terminal worker's process group
  still exists. A replacement can verify closure for that exact generation before the original broker reaps the worker.

## [0.10.9]

- Managed hosts can inspect a declaration on the guardian receiver named by an already-consumed durable launch grant.
  The SDK binds dispatch to that receiver and the original deadline, and reports the inspection result and worker
  retirement separately.

## [0.10.8]

- Managed standalone writers advertise `lake_module_setup_capture_v1`. The selected Lake setup-file command stages its
  complete stdout as `module-setup.json` in charged scratch on success and returns its SHA-256 digest. Capture is
  limited to the smaller of 16 MiB and the turn's byte budget.
- Managed helpers and Rust `SharedWriter` callers can close and settle after a verified stopped command failure. The
  failed command yields no usable result, and the writer rejects further commands.
- The worker supervisor checks the request deadline again after dequeueing a response, so a late response follows the
  existing timeout recovery path.

## [0.10.7]

- On macOS, matched managed installations can opt into a guardian-owned drain slot with
  `LEAN_RS_WORKER_GUARDIAN_DRAIN_SLOT=1`. The original guardian checks the offer against its exact generation, records
  its decision durably, and retains custody through verified closure.
- Legacy drain requests require an explicit legacy advertisement before taking the registry admission lock. The request
  checks the advertisement again while holding that lock.

## [0.10.6]

- Bounded file diagnostics spend their output budget on errors before warnings and information. Clipped messages
  preserve source positions and report truncation.
- A failed pool replacement retains custody of its native scope. The same pool key can reopen after retirement of that
  scope is confirmed.
- Managed replacements can bind a drain request to the original registry, boot, generation, and process identities with
  `NativeGuardianDrainBinding`. A successful request confirms durable delivery to the original guardian.

## [0.10.5]

- Lean callers can get a bounded declaration outline or file diagnostics from the current source using
  `declarationOutlineWithSetup` and `fileDiagnosticsWithSetup` with Lake's selected `ModuleSetup`.
- Opt-in source-bound writer handoffs require a current registry approval generation. Operators can issue it with
  `writer-storage approve-handoff` and disable new source-bound admissions with `writer-storage revoke-handoff`.
  Revocation disables admission before checking for a drain. Drain launchers that can use older source-bound helpers
  before issuing the first approval, then use matching launchers and helpers.
- Source-bound recovery checks the exact scratch parent and turn directory against the identity recorded on every
  original project lock. Older source-bound turns without that evidence stay charged. The interrupted command's result
  remains unknown.

## [0.10.4]

- `LeanWorkerNativeScope::prepare_with_socket_directory` lets callers place a guarded scope's Unix socket in an
  application-owned private directory. The durable generation and capacity records stay in the configured registry.
- Standalone writers can opt into command-only recovery and stage a SHA-256-bound source handoff of up to 256 KiB under
  the admitted project lock union. The helper binds the handoff to the original turn before dispatch.
- Inspect a retained writer storage turn and explicitly settle eligible scratch, including deep directory trees, after
  verifying durable idle custody across the original lock union. Opportunistic cleanup keeps its depth and entry limits.
  The interrupted command's result remains unknown. Proofs recovery remains disabled.

## [0.10.3]

- Lean callers can use `verifyDeclarationBatchCompactWithSetup` for setup-aware verification with bounded display
  evidence. Compact verification reserves space for later verdicts and reports when diagnostic or axiom output was
  truncated.
- Cooperating writers can opt into storage admission with `SharedWriter::open_with_storage_request` and confirm helper
  exit with `SharedWriter::close`. Retained charges protect the exact project locks and scratch directory across
  restarts. Automatic scratch recovery requires a proven idle command-only turn.
- Managed native requests can arm a hard guardian deadline. Recovery preserves artifact read custody until exact closure
  is confirmed and keeps execution evidence separate from proof results. Worker protocol 13 is unchanged.
- Release verification uses locked Cargo packaging, and CI lints all workflows and their shell scripts.

## [0.10.2]

- `LeanWorkerChild::application_launch_input` sends an application-defined UTF-8 value of up to 4096 bytes to the
  selected child and its replacements. Omitting it clears any inherited value. The application validates the contents.
  Worker protocol 13 is unchanged.
- Lean callers can use `verifyDeclarationBatchWithSetup` in a fresh, supervised process to verify current file contents
  with Lake's selected `ModuleSetup`. The caller enables initializer execution before importing and retains the trusted
  setup and matching native artifacts through verification.

## [0.10.1]

- Ordinary application-owned workers can open explicitly prepared host shims using `LEAN_RS_PREPARED_HOST_ARTIFACTS`. An
  invalid or stale descriptor fails before startup. The application still owns native loading, ordered import admission,
  and custody of the prepared files. Worker protocol 13 is unchanged.
- Install the standalone shared Lake artifact helper with `cargo install --locked lean-rs-writer --version 0.10.1`. Pass
  its absolute path to `writer_executable` or set `LEAN_HOST_MCP_WRITER_EXECUTABLE`. Applications can use the SDK writer
  for shared builds without installing an MCP server.

## [0.10.0]

### lean-rs stack

- Repeated initialization through another handle preserves the first native failure. Trusted worker snapshot loads
  retain images needed by earlier registrations when a later dependency or the main library fails. See
  [native ownership and retention](docs/architecture/loading.md#native-ownership-in-010).
- `LeanWorkerPlannedBatch::capability_builder_with_manifest` uses a prebuilt capability from the same Lake project,
  package, and target without restating the plan's imports, restart policy, or metadata checks. Keep the manifest,
  library, and dependencies unchanged while workers or the pool can use them. Use a new manifest path for a replacement.
- Bind stopped-operation evidence to the actual request and worker generation. Preserve confirmed termination when
  replacement startup fails, and distinguish a stopped check without a result from unresolved execution.
- Add opt-in durable native generation ownership and an independent guardian that retains artifact read custody until
  the owned process group closes. Recover bounded capacity only from confirmed closure; failed observation stays fenced.
- Prepare host artifacts in a runtime-free process. Probe warm artifacts under shared custody, admit the complete
  canonical dependency union before dynamic loading or initialization, and load exact validated manifest snapshots.
- Report actual loaded host-runtime compatibility metadata separately from preparation descriptors. Refuse incompatible
  or missing required capabilities before target dispatch, and do not replay arbitrary Lean IO after a child failure.
- Advance worker protocol to 13 for host metadata and artifact-read lifecycle messages. Install matching parent and
  child builds together. Lean 4.36.0 joins the supported toolchain window.
- The new managed native-reader completion check requires the macOS atomic process-group census. Other platforms fail
  closed for that mode. Linux supports ordinary SDK operations. Managed-reader completion can report unsupported after
  payload execution on Linux, so callers cannot infer that the payload never ran.
- Migrating native callers from 0.9.9 requires explicit unsafe admission for library, bundle and capability loading,
  generic export binding and calls. Custom ABI implementations use `unsafe impl LeanAbi` and unsafe `from_c`. The C
  representation is sealed. Native container elements require `LeanBoxedAbi`. See the
  [safety contract](docs/architecture/safety.md) and the
  [loading guide](docs/architecture/loading.md#native-ownership-in-010).
- Six host examples now build as libraries: `theorem_query`, `proof_check`, `meta_query`, `progress`,
  `process_module_query`, and `import_residue_probe`. Applications supply the admitted session, request, or ordered
  import profiles. See the [migration instructions](crates/lean-rs-host/examples/README.md).

### lean-toolchain

- Exhaustive matches on `LinkDiagnostics` must handle the new `LakeWriterFailure { failure, .. }` variant. It carries
  the shared writer's execution evidence when a build fails.
- Retain source-entry and stable sibling project locks across materialization, owned Lake commands, cache updates and
  capability-manifest publication. Loan close-only descriptions to the configured helper while retaining caller copies.
- Bound cancellation and command delivery, preserve typed stopped versus unknown execution evidence, and reap helpers
  after their callers stop waiting. Keep typed private Cargo bootstrap behavior separate from runtime-owned commands.
- Restrict abandoned materialization cleanup to the entry protected by its lock.
- Resolve bounded flattened Lake dependency domains once for readers and writers; acquire a sorted project-lock union
  and reject missing or unsupported dependency metadata before command launch.

### Removed

- Remove `lean-rs-sys::string::lean_string_push` and `lean_string_data` from the raw public API on every supported Lean
  release. This is a breaking SDK API change. Lean 4.36 replaces the push export with a header inline and
  `lean_string_push_cold`, and removes the data export. Use Lean-authored exported operations when these capabilities
  are needed; the SDK no longer declares either raw entry point. The required-symbol list and linkage probes cover the
  retained curated exports without per-version missing-symbol exceptions.

## [0.9.9]

### Fixed

- Resolve private theorem names after module headers and report their actual kernel axioms. Report unavailable axioms
  when source resolution succeeds but no matching kernel declaration exists; never substitute an empty list.
- Reuse source headers across compatible checks and account for retained header imports per worker generation. Retire
  before another uncached import once the budget is reached; report unavailable accounting explicitly.
- Bound request writes and reads, drain worker logs, and stop interrupted requests without abandoning their child. Track
  owned worker processes until their exit is confirmed, including interrupted startup and failed cleanup.

### Changed

- Concurrent direct-host imports wait up to 30 seconds for the active operation; same-thread recursive calls fail
  immediately rather than deadlock. Separate worker processes remain independent.
- Worker protocol 12 carries source-header import accounting and planned retirement. Install matching parent and worker
  versions together. Lean's supported toolchain range is unchanged.

## [0.9.8]

### Fixed

- Carry effective Lean options through file diagnostics, proof trials, declaration verification, and term elaboration.
  Checks can now use the same `autoImplicit` and other settings as the project's build instead of Lean defaults.
- Invalidate cached results and incremental state when options change. Resolve imported and `weak` options using Lean's
  normal frontend behavior, then apply the host heartbeat budget.

### Changed

- Worker protocol 11 requires a matching parent and child so old workers cannot silently ignore compilation options.
  Install both together. Standalone MetaM rendering still uses its separate `LeanMetaOptions` settings.

## [0.9.7]

### Fixed

- Reuse unchanged module headers across source edits. This avoids repeated imports and preserves incremental
  elaboration. Changes to the session, header, file context or options invalidate reuse, and failed header imports retry
  normally. This does not change worker resource limits or make foreign exceptions recoverable.

## [0.9.6]

This release includes the fixes prepared for v0.9.5, whose hosted macOS test gate failed before any crate upload. The
v0.9.5 tag is retained unchanged; no 0.9.5 crates were published.

### Fixed

- The bounded-backpressure conformance test uses a smaller burst that still overfills the bounded reader buffer, with a
  generous hang backstop for macOS timer coalescing. All row-delivery, buffer-pressure and terminal-outcome assertions
  remain; dedicated request-deadline tests keep their short deadlines.
- Worker cancellation is observed at least every 50 ms while awaiting IPC, including when the child emits no progress.
  Partial responses preserve the original request deadline.
- Failed worker startup performs bounded child cleanup. If replacement cleanup cannot confirm exit, the supervisor
  retains the replacement identity; status and shutdown cannot mistake the previous child's exit for confirmation.

### Changed

- Replaced deprecated Cargo lint spellings and made lint-group priorities explicit without weakening the lint policy.
- Updated installation examples to the current 0.9 crate line and corrected the documented Rust floor to 1.94. The
  public API, worker protocol and Lean 4.30.0–4.35.0 toolchain window are unchanged.

## [0.9.4]

### Added

- **Added Lean 4.35.0 to the supported toolchain window.** The final release ships a `lean.h` byte-identical to
  4.35.0-rc3 and 4.35.0-rc4 and joins that entry. The head of the window (CI matrices, sanitizer/release workflows, and
  committed `lean-toolchain` pins) moves from 4.35.0-rc4 to 4.35.0.

## [0.9.3]

### Added

- **Added Lean 4.35.0-rc4 to the supported toolchain window.** It ships a `lean.h` byte-identical to 4.35.0-rc3 and
  joins that entry. The head of the window (CI matrices, sanitizer/release workflows, and committed `lean-toolchain`
  pins) moves from 4.35.0-rc3 to 4.35.0-rc4.

## [0.9.2]

### Added

- **Added Lean 4.34.1 and 4.35.0-rc3 to the supported toolchain window.** Both ship new `lean.h` digests carrying the
  same refcount-helper patch (`lean_is_unstuck_mt`, `lean_is_never_freed`, `LEAN_RC_STUCK_ST`); the inline refcount
  paths `lean-rs-sys` mirrors behave identically, there is no struct layout change, and all 88 required symbols resolve
  on both. The head of the window (CI matrices, sanitizer/release workflows, and committed `lean-toolchain` pins) moves
  from 4.35.0-rc2 to 4.35.0-rc3.

## [0.9.1]

### Added

- **Added Lean 4.34.0, 4.35.0-rc1, and 4.35.0-rc2 to the supported toolchain window.** 4.34.0 ships a byte-identical
  `lean.h` to 4.34.0-rc2 and joins that entry. 4.35.0-rc1 and 4.35.0-rc2 ship new digests with no struct layout change,
  and all 88 required symbols resolve on both. The head of the window (CI matrices, sanitizer/release workflows, and
  committed `lean-toolchain` pins) moves from 4.34.0-rc2 to 4.35.0-rc2.

### Fixed

- **`lean-rs-sys`: `lean_sarray_elem_size` masks the linearity marker bit.** Lean 4.35.0-rc1 reserves the top bit of
  `m_other` in arrays, scalar arrays, and strings for `Array.markLinear` (`LEAN_LINEAR_MARK_MASK`). The raw read
  reported `0x81` for a linear-marked `ByteArray`, so `lean-rs` would have rejected it as not a `ByteArray`. Masking is
  correct on every supported toolchain because earlier releases never set that bit.

## [0.9.0]

### Added

- The host shim reuses Lean's command-level incremental elaboration across one-shot builds of the same file label: after
  an edit, the module is re-elaborated only from the first changed command, provided the imported environment, heartbeat
  limit, and namespace context are unchanged. The retained `IncrementalState` shares its environment and messages with
  the snapshot and is accounted at 2 KiB per command in the cache byte bound.
- `verify_declaration` and `verify_declaration_batch` attach, on a `not_found` verdict, up to five declarations of the
  module whose short name matches the target ignoring namespace and case, in `facts.candidates`; the proof-attempt edit
  target error names them too.

## [0.8.0]

### Added

- **`lean-rs-worker-parent`: child CPU-time sampling.** `LeanWorkerSupervisor::cumulative_cpu_millis` (plus
  `LeanWorkerHostHandle::cumulative_cpu_millis` and `LeanWorkerCapability::cumulative_cpu_millis` accessors) reports the
  worker child's cumulative CPU time (user + system) in milliseconds, for per-call contention-immune cost deltas around
  worker jobs. Linux reads `/proc/<pid>/stat` (`utime`+`stime`, USER_HZ=100 ABI); macOS calls `proc_pidinfo`
  (`PROC_PIDTASKINFO`, scaled by `mach_timebase_info` — the counters are mach absolute-time ticks, and `proc_pid_rusage`
  returns zeros on current macOS); the crate's `forbid(unsafe_code)` relaxed to `deny` for this one narrowly documented
  FFI call. Other Unix falls back to `ps -o cputime=` at one-second granularity.

## [0.7.3]

### Changed

- **MSRV raised to Rust 1.94.**

### Added

- **Added Lean 4.33.1 and 4.34.0-rc2 to the supported toolchain window.** Both ship new `lean.h` digests with no struct
  layout change: 4.33.1 backports the TSan-instrumented refcount inlines from 4.34.0-rc1, and 4.34.0-rc2 implements the
  sticky-rc band (`LEAN_RC_STICKY`/`LEAN_RC_STICKY_DROP`/`LEAN_RC_INC_MAX`, unsigned wrap-around arithmetic in
  `lean_inc_ref_n`, cold-path `lean_inc_ref_huge_n`) and adds an exported `lean_nat_size_in_bytes`. Every mirrored
  struct is byte-identical in size, alignment, and field offsets, and all 88 required symbols resolve on both. The head
  of the window (CI matrices, sanitizer/release workflows, and committed `lean-toolchain` pins) moves from 4.34.0-rc1 to
  4.34.0-rc2.

## [0.7.2]

### Added

- **Added Lean 4.34.0-rc1 to the supported toolchain window.** The new `lean.h` digest's only change is ThreadSanitizer
  instrumentation (`LEAN_TSAN` guards and `lean_internal_*_rc` static-inline refcount helpers); every mirrored struct is
  byte-identical in size, alignment, and field offsets, and all 88 required symbols resolve. The head of the window (CI
  matrices, sanitizer workflow, and committed `lean-toolchain` pins) moves from 4.33.0 to 4.34.0-rc1.

## [0.7.1]

### Added

- **Added Lean 4.33.0 to the supported toolchain window.** The final release ships a byte-identical `lean.h` to
  4.33.0-rc1/rc2, so it joins that entry; the head of the window (CI matrices, sanitizer, release workflows, and
  committed `lean-toolchain` pins) moves from 4.33.0-rc2 to 4.33.0.

## [0.7.0]

### Added

- **Added Lean 4.32.2 and 4.33.0-rc2 to the supported toolchain window.** Each shares the byte-identical `lean.h` ABI of
  its preceding compatible release and resolves the complete required `libleanshared` symbol surface.

## [0.6.1]

### Removed

- **Dropped Lean 4.27.0–4.29.1 from the supported toolchain window**; the lower bound is now **4.30.0**. `libleanshared`
  in the dropped releases does not export
  `_l___private_Lean_Util_CollectAxioms_0__Lean_CollectAxioms_collectAndGet___boxed`, which the compiled `lean-rs-host`
  shim dylib references through `Lean.collectAxioms` (present in the shims since v0.1.18), so the mandatory host shim
  fails `dlopen` there — the window claimed support the runtime never delivered. Verified by `nm -gU`: 4.29.1 exports
  zero `collectAndGet` symbols, 4.30.0 and later export four. Downstream hosts gating on `WindowVerdict` (e.g.
  lean-host-mcp) now refuse these toolchains at the gate instead of failing the shim load at session open. No API
  changes; the `SUPPORTED_TOOLCHAINS` table, its mirrors, and the CI full matrix lost the five entries.

## [0.6.0]

### Pooled environments are no longer served after a later import registers an environment extension

`Lean.Environment.extensions` is sized exactly once, by `mkInitialExtensionStates` inside `finalizeImport`. Its only
growth path, `EnvExtension.ensureExtensionsArraySize`, runs solely from `finalizePersistentExtensions` for the
environment *being imported*, and both that helper and the `extensions` field are `private` — so an environment that
outlives a `registerEnvExtension` has a permanently short array and **cannot be repaired**. Registration during import
is ordinary rather than exotic: `Lean.initializing` is true for all of `importModules`, which is how every user
`initialize` block and every `register_simp_attr` comes into existence.

Serving a query from such an environment is not a degraded answer, it is a dead child. `ScopedEnvExtension.pushScope` /
`popScope` / `setDelimitsLocal` / `activateScoped` walk the process-global `scopedEnvExtensionsRef` *without* filtering
against the environment they are modifying, so every out-of-range slot reaches
`panic! "invalid environment extension has been accessed"`. Their callers are ordinary elaboration: every `namespace`,
every `section`, every `open … in`. Session pooling — in the worker child and in `SessionPool` alike — made this
reachable by keeping environments alive across later imports.

Both pools now record an extension-registration stamp at import and re-check it before reuse:

- New mandatory host shim export `lean_rs_host_extension_registry_epoch`, summing three public append-only registries
  (`persistentEnvExtensionsRef`, `scopedEnvExtensionsRef`, and `getNumBuiltinAttributes`) — the same signal Lean core
  uses at `Environment.lean:1986`/`:1996`. Mandatory host shims are now 34, optional 13.
- New `LeanSession::extension_registry_epoch` and `LeanSession::live_extension_registry_epoch`. The stamp is opaque and
  monotone; only equality is meaningful.
- The worker child sweeps its held sessions before any reuse decision and again after every import. A stale current
  session falls through to the ordinary import path and reports `HostSessionOpened`, so the parent's import accounting
  stays honest with **no new wire signal** and `PROTOCOL_VERSION` stays at 10.
- `SessionPool` re-checks a matched entry against a live read before rewrapping it, and sweeps the free list with the
  stamp already in hand. New `PoolStats::stale_evictions` and `PoolStats::miss_stale_environment`, and a new
  `SessionPoolKeyMissReason::StaleEnvironment`.

This means a pool can now evict **below capacity**. The direction only ever frees slots and lowers RSS, but "the pool
never evicts" was previously stated as an invariant and is now a statement about capacity only.

An import that registers nothing is untouched, which is the common case for a project whose modules carry no
`initialize` blocks: no eviction, no re-import, no change.

### A staleness eviction no longer disables the worker's reuse hint

`LeanWorker` latches its reuse prediction off for the rest of a generation when it predicts a reuse, gets an import, and
has never seen that child reuse anything — the signature of a pre-reuse worker binary. A staleness eviction produces
exactly that signature on a healthy child, and so would any child whose first two import profiles differ in modules. The
latch now additionally requires that the *immediately preceding* open used the same key, which is the one miss no
eviction can produce: nothing imports between two consecutive identical opens, so the session cannot have gone stale and
the LRU cannot have evicted its own most-recently-used entry. Without this the pool would be dead on arrival for such a
child — every later open is admitted as `import_like`, so `max_imports` counts pool *hits*.

### Import residue can be bounded in bytes instead of in imports

`LeanWorkerRestartPolicy::max_imports` bounds the one quantity a child accumulates without bound, but in the wrong unit.
An import's unreclaimable residue is its *whole closure*, not the delta against what is already loaded: `.olean`
compacted regions are position-dependent and each `importModules` gets a fresh `ImportState`, so only the first import
in a process is memory-mapped and every later one re-materializes even already-mapped modules as private dirty pages.
Measured against real per-file headers from a Mathlib-scale project (five profiles per run, macOS `phys_footprint`), the
first import costs 10–18 MB and each later one 2.0–4.5 GB — and five *near-identical* profiles cost 16.0 GiB where five
unrelated ones cost 9.6 GiB, because overlap is exactly what gets re-copied. The same count of imports, 1.7× the memory.

New `LeanWorkerRestartPolicy::max_import_residue_bytes` (`Option<u64>`, unset by default, so behaviour is unchanged for
anyone who does not set it) accumulates `LeanWorkerImportStats::non_memory_mapped_region_bytes` across a generation and
recycles the child when the running sum reaches the limit. That field was chosen by OLS through the origin against
Δ`phys_footprint` (n = 12, first import of each process excluded): slope **1.091**, **R² = 0.962**.
`compacted_region_bytes` (0.819), `total_imported_extension_entries` (0.822), and module count (0.827) all fail a ≥0.9
bar. It also encodes "the first import is free" without a special case.

- The residue check runs *before* the `max_imports` check, which remains as a pure backstop.
- A single import can never restart before itself: the counter only advances on completed imports and the check runs
  before the request, so a generation always performs at least one import even if that one exceeds the whole budget.
- Only confirmed `HostSessionOpened` responses accumulate; a reuse adds nothing, exactly as with `max_imports`.
- New `LeanWorkerRestartReason::ImportResidue { residue_bytes, limit_bytes }` (`stable_cause()` = `"import_residue"`),
  new `LeanWorkerStats::import_residue_restarts` and `LeanWorkerStats::import_stats_unusable`, and new
  `LeanWorkerLifecycleSnapshot::import_residue_bytes` / `import_residue_limit_bytes`.
- A child that answers with `effective_module_count > 0` but all-zero region bytes advances `import_stats_unusable`, so
  the degradation to the `max_imports` backstop is visible rather than silent.

`LeanWorkerRestartReason` is now `#[non_exhaustive]` — the one breaking change, taken in the same commit as the variant
that forces it. It is constructed only inside lean-rs. `PROTOCOL_VERSION` stays at 10.

### Session pool capacity is a first-class knob, not a mirror of the restart bound

The child's session pool capacity was derived from `max_imports`, which made the child's LRU eviction path **dead
code**: the parent recycled the child exactly one open before the pool would have evicted the cheap way. New
`LeanWorkerConfig::session_pool_capacity` (with builder methods on both worker builders) sets
`LEAN_RS_WORKER_SESSION_POOL_CAPACITY` directly; unset, it still falls back to `max_imports`, so nothing changes for
existing configurations. `reuse_hint_capacity()` follows the resolved capacity, so the parent's reuse prediction and the
child's pool stay the same size by construction. An explicitly supplied child environment still wins over both.

Holding an environment rather than dropping it costs about **70 MiB** — measured as 280 MiB for four extra held
environments over the same workload — against 2.0–4.5 GB for the import it saves.

Enabling the eviction path also enables the `clear_module_snapshot_cache()` call inside it, and Lean's snapshot cache is
process-global and all-or-nothing, so a capacity eviction discards entries belonging to live sessions. This is
self-limiting rather than mitigated: capacity eviction can only bind where `budget / residue-per-import > capacity`,
i.e. where imports are small and the discarded snapshots are correspondingly cheap. At Mathlib scale the budget covers
about four imports against a capacity of eight, so the loop never runs.

### A child abort carries the exit status and the child's message

`LeanWorkerRestartReason::ChildAbort` kept only the `operation` name. The child's stderr is drained exactly once, when
the supervisor reaps the process, and retained nowhere else — so a consumer of the read-only verify/proof-state abort
guard, which converts an abort into a degraded verdict rather than an error, saw `child_abort` and had no way to tell a
Lean out-of-memory abort from a segfault from a protocol bug. The variant now carries `status` and `diagnostics`
(trimmed, and truncated on the same budget as the `Display` rendering, since the reason is cloned onto every lifecycle
snapshot that follows it).

Breaking for exhaustive matchers on `ChildAbort`, which the enum's `#[non_exhaustive]` attribute does not cover for
added *fields*. Nothing else changes; no wire-protocol change.

A consumer that hit this immediately: `lean-host-mcp` traced an unexplained Mathlib-scale worker abort to a Lean heap
ceiling set below its own import-residue budget, using nothing but the newly carried message.

### Documented: the attribute map is import-history dependent

`AttributeExtension.mkInitial` seeds each new environment's attribute map from the process-global `attributeMapRef`,
which only ever grows, so a later environment accepts attribute syntax registered by modules only an earlier import
brought in. It cannot make a proof unsound — the kernel never consults `attributeMapRef` — but it can let an elaboration
succeed in a warm child and fail in the user's editor. It is not fixable at this layer (no unregister; registration is
initialization-only), it predates pooling, and pooling neither amplifies nor relieves it. Recorded in
[`docs/safety/long-session-memory.md`](docs/safety/long-session-memory.md) under "Process-global Lean state that is not
memory", with `max_imports = 1` named as the only lever.

### The worker child reuses a matching host session instead of re-importing

`Request::OpenHostSession` was unconditional: it rebuilt host, capabilities, and session on every open, even when the
live session already described the requested environment. Because each open runs a full `importModules` and
`Environment.freeRegions` is unsound under `loadExts := true`, the imported regions were never reclaimable — a child's
RSS grew with the *number of tool calls* rather than with the workload. Measured on the workspace fixture, eleven
repeated identical opens cost about 2.9 GiB.

The child now compares the request against the live session on `(project_root, mode, imports, import_profile)` — import
order significant — and answers a match with the new `Response::HostSessionReused { import_stats }` without importing,
leaving the retained module-snapshot cache reachable across the reopen. Host and capabilities are leaked once per
distinct `(project_root, mode)` and shared by every session built from them, which bounds the previously per-open anchor
leak to one per key per child process.

On a mismatch, the child looks in a bounded pool of parked sessions before importing (see the next entry).

`PROTOCOL_VERSION` is unchanged at 10 — the new response is an additive variant on a `#[non_exhaustive]` enum, and
bumping the version would fail the handshake for every already installed worker binary. An older child never sends the
new variant and keeps today's behaviour.

Parent-side, `LeanWorker` predicts whether the next open will import and skips the `max_imports` admission check when it
expects a reuse; without that, a `max_imports` user would restart the child immediately before the open that would not
have imported. The prediction is only a hint — the child's answer decides what is counted, so `stats.imports`,
`imports_since_restart`, and `last_session_open_import_elapsed` still measure imports rather than round trips, and a
child that re-imports anyway is detected on its first disagreement and never predicted for again.

**Behaviour change for existing callers:** the module-query cache key gains `project_root` and `import_profile`
(`MODULE_QUERY_CACHE_API_VERSION` bumped to `…v2`): under reuse the same import names in a different project or profile
resolve to different `.olean` files, and the previous clear-on-every-open hid their absence from the key.

### The worker child pools imported sessions instead of dropping the outgoing one

Reuse above removed the child's growth with call count; it did not stop the child re-importing on every *switch* of
import profile, and it dropped the old environment first so that two would never coexist. That ordering turns out to buy
nothing. Under `loadExts := true` an import's compacted regions survive the environment that owns them, so dropping
reclaims essentially nothing — which the capacity-0 series in `docs/safety/long-session-memory.md` had already recorded
without the consequence being drawn. Measured in fresh processes at a fixed import count by the new `pooled-distinct`
arms of `examples/long_session_memory.rs`, holding N environments live costs 30–50 MB more than holding one and dropping
N−1, against 0.8–1.0 GiB per import — 4–6% of a single import. At N=2 the same alternating workload falls from 8.82 GB
and 8 imports to 1.68 GB and 2.

The child now parks the outgoing session, MRU-ordered, and answers a later open for that key with
`Response::HostSessionReused` and no import. Capacity is `LEAN_RS_WORKER_SESSION_POOL_CAPACITY`, which
`LeanWorker::spawn` derives from `restart_policy.max_imports` unless the embedder sets it — so the parent cycles the
child exactly where the pool would begin evicting, and one public knob governs both.
`LEAN_RS_WORKER_SESSION_POOL_CAPACITY=1` reproduces the pre-pool child exactly. A failed open still leaves the child
sessionless, but now leaves the pool intact, so the caller's retry on `worker_session_missing` may land on a key the
pool still holds.

`HostSessionMode` joins the module-query cache key (`MODULE_QUERY_CACHE_API_VERSION` bumped to `…v3`). The
clear-on-every-mismatch that the pool removes is what previously hid its absence: with several live sessions, a
`ShimsOnly` and a `Capability{..}` session over the same root, imports, and profile would otherwise answer from each
other's environment. The snapshot cache is now cleared exactly when a session is *dropped* and never when one is merely
parked.

Parent-side, the reuse hint becomes a bounded MRU of session keys rather than a single key — with one key an alternating
workload mispredicts every switch, and `max_imports` would restart the child immediately before the open that would not
have imported. A mispredicted reuse is now ordinary pool staleness rather than proof that the child does not reuse, so
the hint is only disabled permanently for a child that has never demonstrated reuse; a confirmed import that crosses
`max_imports` while the check was skipped defers the restart to the next open, bounding the overshoot to exactly one
import. Fixes a latent bug reachable today: `expect_reuse` was computed before `prepare_request`, so a restart for
`max_requests`/`idle`/`max_rss_kib` made the following open necessarily import, which the parent read as "this child
does not reuse sessions" and used to disable the hint for the rest of the generation.

### Builders open a validation session only when they were told what to import

`LeanWorkerHostHandleBuilder::open` and `LeanWorkerCapabilityBuilder::open` opened a session during startup purely to
prove one could open. For a caller that names its imports per call — passing the builder an empty set and using
`open_session_with_imports` — that session is never reused, so the open cost a full `importModules` whose unreclaimable
regions, one pooled session slot, and one of `max_imports` stayed spent for the life of the child. A builder given no
imports now opens none; a builder given imports still opens eagerly, because then the session it prepares is the one the
caller's commands go on to reuse, and a broken import set still fails at `open` as before.

`check()` opens a session unconditionally, so the deployment validation is unchanged for any caller that runs it.
Without it, an unopenable session surfaces at the caller's first session instead of at `open`.
`LeanWorkerStats::last_session_open_import_elapsed` is now first populated by that first real session, which is the more
representative sample: it carries the caller's imports rather than the builder's placeholder set.

## [0.5.0] - 2026-07-24

### Attempt envelopes carry the pre-candidate entry state

`ProofAttemptEnvelope` (lean-rs-host) gains `entry_goals` and `locals`: the goal state and local hypotheses at the
resolved proof position *before* any candidate was spliced, rendered once per batch with the existing
`renderGoals`/`collectGoalLocals` machinery instead of being discarded by `resolveEditTarget`. A client's trial loop no
longer needs a separate proof-state query per step. Degraded or unresolvable entry state yields empty arrays, never
errors. The Lean-side constructor appends both fields (positional decode order preserved; decode bumped to 4 fields),
and `resolveEditTarget` now also returns the resolved `TacticCandidate`.

`LeanWorkerProofAttemptEnvelope` (lean-rs-worker-protocol) gains the matching `entry_goals` and `locals` wire fields
with `#[serde(default)]`, so older frames decode with empty arrays; the worker child maps them through with no
frame-codec or parent-side change.

Both are additive struct fields and therefore semver-breaking for struct-literal constructors; that is what this minor
bump carries.

### Declaration-candidate scan: four syntax forms no longer dropped

The host shim's declaration-candidate scan — shared by the declaration outline, by-name `declarationTarget`,
surrounding-declaration, proof-state-in-declaration, and by-name verification — catalogued only
`theorem`/`definition`/`abbrev`/`opaque`/`instance` with `declValSimple` bodies, so it returned `not_found` for
declarations the kernel knows. It now also catalogs `«structure»` (which the toolchain parser shares with `class`),
accepts `declValEqns` bodies (multi-clause equation `def`s **and** theorems) and `whereStructInst` bodies
(`where`-structure defs) with the whole node as the body span, and resolves anonymous `instance`s under their generated
`inst…` names: on the supported toolchain `declRangeExt` records the generated name's selection range on the `instance`
keyword itself, so the scan matches by that span and drops the candidate only when no unique name resolves.

Two latent defects in the name resolver are fixed at the root: a newness filter that could never fire (command-level
`ContextInfo` carries the post-command environment in both fields), and a span comparison that mixed 0-based
`declRangeExt` columns with the shim's 1-based columns. `private` declarations now report the resolved mangled name the
outline always documented, instead of the namespace-plus-short-name fallback. No wire-shape change; outline and target
results only gain rows.

## [0.4.0] - 2026-07-19

### Supported Lean toolchain window: add 4.33.0-rc1

Lean 4.33.0-rc1 joins `SUPPORTED_TOOLCHAINS` as the new head of the window (now 4.27.0 through 4.33.0-rc1). It ships a
*new* `lean.h` digest, but the only change is two C11 `_Atomic(...)` field qualifiers—`m_canceled` (a `uint8_t` inside
the opaque `lean_task_imp`) and `m_imp` (a pointer in `lean_task_object`)—that Lean added to document atomic access.
`_Atomic(T)` for a lock-free scalar/pointer keeps `T`'s size and alignment, so a layout probe against both headers
reports byte-identical size, alignment, and field offsets for all ten mirrored structs; `lean-rs-sys/src/repr.rs` is
unchanged. All 88 `REQUIRED_SYMBOLS` resolve and `missing_symbols` stays empty. No public API change.

### Bundled Lean shim/fixture sources: portable kernel-add call

4.33.0-rc1 inserted a second `USize` parameter into `Environment.addDeclCore`, breaking a positional call in two
package-owned Lean sources bundled with the crates. Both are repointed to the version-stable kernel entry point, which
keeps its signature across the whole window: `lean-rs-host`'s host shim (`hostCheckEvidence`) re-checks evidence via
`Kernel.Environment.addDecl` on `Environment.toKernelEnv`, and the `lean-rs` test fixture uses the standard `addDecl`
`CoreM` helper. The change is byte-layout- and behavior-preserving on the existing window (local sweep: 4.33.0-rc1 and
4.32.0 each 710 tests passing).

### Supported Lean toolchain window: drop 4.26.0

The window's lower bound moves from 4.26.0 to **4.27.0**. A full-matrix CI sweep surfaced that 4.26.0 no longer builds
the bundled `lean-rs-host` shim on either platform: it lacks `Lean.Elab.ContextInfo.cmdEnv?` and `String.trimAscii`, and
rejects an `Environment` add-declaration call on a type mismatch the current shim sources rely on. Rather than
reintroduce version-conditional shim code for the oldest release, 4.26.0 is removed from `SUPPORTED_TOOLCHAINS`. The
`lean-rs` C-ABI surface is unchanged; the dylib/initializer loader still probes the legacy `≤ 4.26` Lake naming shape,
so out-of-window 4.26 toolchains keep loading even though they are no longer part of the tested window. Every remaining
entry (4.27.0 through 4.33.0-rc1) passed the full `{ubuntu, macos}` matrix.

## [0.3.1] - 2026-07-14

### Typed thread and memory caps for Lean subprocesses

Worker and build capabilities gain opt-in resource caps. `LeanWorkerCapabilityBuilder` and `LeanWorkerHostHandleBuilder`
add `num_threads(u32)` and `lean_max_memory_kib(u64)`, which pass a task-manager thread count and a Lean runtime memory
ceiling to the spawned worker child (via `LEAN_RS_LEAN_MAX_MEMORY_KIB`). `lean_toolchain::CargoLeanCapability` adds
`lean_num_threads(u32)`, which caps `lake build` parallelism and each spawned `lean`'s task-manager threads through
`LEAN_NUM_THREADS`. All three are additive builder methods; leaving them unset preserves the previous default behavior.

### Supported Lean toolchain window: add 4.32.0

The final Lean 4.32.0 release ships a `lean.h` byte-identical to 4.32.0-rc1, so it joins that entry's ABI-equivalence
class in `SUPPORTED_TOOLCHAINS` rather than opening a new row, and becomes the new head of the supported window (now
4.26.0 through 4.32.0). The digest matched an existing entry, so no layout or symbol re-probe was required; all 88
`REQUIRED_SYMBOLS` remain resolved and `missing_symbols` stays empty. No public API change.

## [0.3.0] - 2026-06-19

### Batch declaration verification across the host and worker stacks

`lean-rs-host` gains `LeanSession::verify_declaration_batch`, which verifies several declarations against one source
snapshot in a single elaboration pass instead of one round trip per declaration. The request
(`DeclarationVerificationBatchRequest`) carries the shared `source`, an ordered list of
`DeclarationVerificationBatchItem { id, target }`, a `SorryPolicy`, a `report_axioms` flag, and output budgets; the
header-aware `DeclarationVerificationBatchOutcome` returns `Ok` / `MissingImports` (each with the per-declaration
`DeclarationVerificationBatchRow`s elaborated so far), `HeaderParseFailed`, or `Unsupported`, so a bad import header or
a partial batch still surfaces the rows that did resolve rather than collapsing to one opaque error.

The same shape crosses the process boundary. `lean-rs-worker-protocol` adds the wire types
(`LeanWorkerDeclarationVerificationBatch{Request,Item,Result,Row}`) and the `Request::VerifyDeclarationBatch` /
`Response::DeclarationVerificationBatch` variants, and `lean-rs-worker-parent` exposes
`LeanWorkerSession::verify_declaration_batch` and `LeanWorkerHostHandle::verify_declaration_batch_with_imports`, both
accepting a cancellation token and an optional progress sink for streamed per-row outcomes. The new protocol variants
land on the `#[non_exhaustive]` `Request`/`Response` enums (source-compatible for downstream matchers), but the worker
wire protocol is still version-coupled: rebuild the parent and child from the same `0.x` line.

### Worker shutdown contract

`lean-rs-worker-parent` gains an explicit, observable shutdown path. `LeanWorker`, `LeanWorkerCapability`, and
`LeanWorkerHostHandle` now expose `shutdown(self)`, returning a `LeanWorkerShutdownReport` that records how the child
reached a terminal state (`LeanWorkerShutdownOutcome`: `AlreadyExited`, `Graceful`, `GracefulTimedOutKilled`,
`GracefulProtocolFailedKilled`, or `KillOnly`), the final exit, and the graceful / kill / wait timings. The graceful
deadline is configurable through `shutdown_timeout(...)` on the config, host-handle, and capability builders, with
`LEAN_WORKER_SHUTDOWN_TIMEOUT_DEFAULT` and `LEAN_WORKER_KILL_WAIT_TIMEOUT_DEFAULT` as the defaults;
`LeanWorkerRestartPolicy::max_restarts_per_window` bounds restart storms and `LeanWorkerSessionLease::release` lets a
caller return a lease explicitly. Internally the child now exits on parent loss and restart-generation loops are
bounded.

**Breaking:** `LeanWorkerError` (which is not `#[non_exhaustive]`) gains `Kill`, `ShutdownInProgress`, and `WaitTimeout`
variants, so exhaustive matches on it must add arms.

### Proof-boundary and diagnostic coordinate metadata

Diagnostics now carry the coordinate space they were reported in. `lean-rs-worker-protocol` adds
`LeanWorkerSourceCoordinateSpace` (`OriginalSource`, `SyntheticBuffer`, `Unknown`) and the original source range to
`LeanWorkerDiagnostic`, so a caller can tell a position in the user's text apart from one in a synthetic elaboration
buffer. Proof-state information gains proof-boundary candidates — the valid proof-state boundaries a selector can target
— exposed as `ProofBoundaryCandidate` in `lean-rs-host` and `LeanWorkerProofBoundaryCandidate` on the wire.

### Module declaration outline selector

`lean-rs-host` adds a declaration-outline query: `ModuleQuerySelector::DeclarationOutline` returns a bounded
`DeclarationOutlineResult { declarations, truncated }` listing a module's declarations without elaborating each one,
with `LeanWorkerDeclarationOutlineResult` as the wire mirror. Output is bounded by `DeclarationInspectionBudgets` and
`ModuleQueryOutputBudgets`, whose `new` / `per_field_bytes` / `total_bytes` builders cap per-field and total response
bytes.

### Supported Lean toolchain window: add 4.31.0 and 4.32.0-rc1

The final Lean 4.31.0 release ships a different `lean.h` than its 4.31.0-rc1/-rc2 release candidates, so it joins
`SUPPORTED_TOOLCHAINS` as its own ABI-equivalence entry rather than the rc entry. Lean 4.32.0-rc1 is added under the
same layout-probe + symbol-probe gate and becomes the new head of the supported window (now 4.26.0 through 4.32.0-rc1).
The relevant `repr.rs` struct block is byte-identical across both new headers and all 88 `REQUIRED_SYMBOLS` resolve in
each, so the entries carry an empty `missing_symbols` list. No public API change.

### `lean-toolchain` stamps capability manifests from the selected build toolchain

`CargoLeanCapability` now records the Lean identity of the toolchain used to build the capability dylib, including when
callers pass an explicit sysroot. Previously the manifest fingerprint came from the `lean-toolchain` Rust crate's own
build-time environment, so a downstream crate could build a capability under one header-identical Lean release while
stamping the manifest with another ambient release. Loader preflight now treats the manifest header digest as the
compatibility authority and uses the exact resolved version only for legacy manifests without a digest. No public API
change.

### `lean-rs-worker-parent` documents that worker-child provisioning is the caller's job

`LeanWorkerChild`'s docs now state explicitly that the locator only *finds* a worker child and never installs one, and
that the build-from-source fallback for the default `lean-rs-worker-child` name is an `lean-rs`-source-tree-only
developer convenience (keyed to the crate's own `CARGO_MANIFEST_DIR`) that is inert for downstream consumers.
Downstreams must ship the binary beside their host, point at it explicitly, or supply it via an env override.
Documentation only — no API or behavior change.

## [0.2.4] - 2026-06-10

### `lean-rs-host` honors `subDir` for git dependencies when building the `.olean` search path

`LakeProject::olean_search_paths` enumerates each `lake-manifest.json` package into a `.lake/build/lib/lean` search-path
entry. It honored the `dir` field of `path` dependencies but ignored the `subDir` field that Lake records for a git
dependency declared with the subdirectory form (`require «pkg» from git "url" @ "tag" / "sub"`). Lake checks such a
package out to `<packagesDir>/<name>/<subDir>`, so dropping `subDir` pointed the search path at the repo root instead of
the package and the package's modules became unreachable (`unknown module prefix '...'` at import time). The enumeration
now appends `subDir` when present, so git-subdirectory dependencies resolve. This also fixes the same import failure
when the search path is built for an out-of-process worker, since the worker child resolves imports through the same
`LakeProject` enumeration.

## [0.2.3] - 2026-06-10

### `lean-rs-abi` is purely static; toolchain probing moves to the crates that link or discover Lean

`lean-rs-abi` no longer has a build script. Previously its `build.rs` probed an installed Lean toolchain (hashing
`lean.h`, reading the version) and panicked when none was found, so a crate documented as "link-free metadata" could not
be built by any pure-Rust consumer without a Lean toolchain on `PATH` (or `DOCS_RS=1`) — which kept downstream Rust-only
CI red. The crate is now purely static: the `SUPPORTED_TOOLCHAINS` window, `REQUIRED_SYMBOLS`, and the `lean.h` layout
literals, with no probe.

The live toolchain identity it used to bake (`LEAN_VERSION`, `LEAN_RESOLVED_VERSION`, `LEAN_HEADER_PATH`,
`LEAN_HEADER_DIGEST`) moves to the crates that legitimately have a toolchain at build time:

- `lean-rs-sys` (which links `libleanshared`) now bakes these from its own build script and exposes them at the same
  paths (`lean_rs_sys::LEAN_VERSION`, `lean_rs_sys::consts::*`).
- `lean-toolchain` (the discovery crate) now bakes them in its own `build.rs` and re-exports them at the same paths
  (`lean_toolchain::LEAN_VERSION`, …). Its probe **degrades** to the latest supported window entry when no toolchain is
  present instead of failing, so link-free downstream crates (and `docs.rs`) build with no Lean installed. It still
  fails the build when an *installed* toolchain's `lean.h` is outside the supported window.

`lean_rs_abi::LEAN_VERSION`, `LEAN_RESOLVED_VERSION`, `LEAN_HEADER_PATH`, and `LEAN_HEADER_DIGEST` are removed; consume
them from `lean-rs-sys` or `lean-toolchain` instead. No other public API or layout change.

## [0.2.2] - 2026-06-10

### Supported Lean toolchain window: add 4.31.0-rc2

Lean 4.31.0-rc2 ships a byte-identical `lean.h` to 4.31.0-rc1, so it joins the same ABI-equivalence entry in
`SUPPORTED_TOOLCHAINS` and becomes the new head of the supported window (now 4.26.0 through 4.31.0-rc2). No public API
or layout change; the workspace test suite passes against rc2 on the local toolchain sweep.

### Release recovery covers all publishable crates

The `release-recover.yml` recovery workflow now walks every publishable crate in dependency order, so a partial publish
that stalls on any crate—not just the tail—can be completed without burning a version.

## [0.2.1] - 2026-06-09

### `lean-toolchain`: explicit capability manifest dependencies

`CargoLeanCapability` can now record caller-provided `LeanLibraryDependency` entries in the capability artifact
manifest. Downstream build scripts that build a primary Lake shared library against another packaged Lean shared library
can describe that dependency before the manifest is written, instead of editing JSON after `build_quiet()` returns. This
is domain-neutral: source ownership, package names, module names, and export metadata still live in the downstream
package that owns the Lean payload.

### `lean-toolchain`: shared source-package materialization

`lean-toolchain` now exposes a domain-neutral source-package materializer for crates that ship Lean source payloads and
need to build them under a caller-selected toolchain. The helper owns the repeated cache mechanics: digest-keyed cache
entries, per-entry file locks, atomic temp-directory installation, generated `lean-toolchain` files, provenance
sidecars, generated-file validation, and explicit Lake manifest policy. It hides the copy/cache protocol behind one
request type so downstream crates do not hand-roll sibling-checkout discovery or racy `.lake` reuse.

### `lean-rs-interop-shims`: release-shaped package surface

The package-owned `lean-rs-interop-shims` crate now uses the shared materializer, ships its license texts explicitly,
and has a package-list regression proving the Lean/C/Lake runtime payload and licenses are present while Rust crate
scaffolding is not copied into materialized Lake roots. `lean-rs-host`'s parity guard now compares the runtime payload
only, so the canonical package can carry Rust packaging files without forcing the host's bundled Lean payload copy to
mirror them.

## [0.2.0]

This is a breaking release (pre-1.0, so a minor bump). The worker wire protocol moved from `PROTOCOL_VERSION` 8 to 10,
several `LeanWorkerError` variants gained fields and boxed an existing one, and `Request::OpenHostSession` /
`Response::HostSessionOpened` gained fields — a parent and child built from different `0.x` lines will refuse to
handshake. Rebuild the whole worker stack from one version. `lean-toolchain`'s `DiscoverOptions` also gains a field
(`allow_lean_sysroot_env`, see below). The headline theme is bounded, observable imports: every host session now reports
what it loaded and how much memory that cost, the pool can refuse imports that would breach an RSS budget, and resource
exhaustion surfaces as structured facts instead of an opaque failure.

### New crate: `lean-rs-abi` (link-free Lean ABI and toolchain metadata)

The link-free Lean 4 ABI constants and toolchain-fingerprint metadata that previously lived in `lean-rs-sys` now live in
a new published crate, `lean-rs-abi`, which carries no link dependency on `liblean`. `lean-rs-sys` glob-re-exports
`lean_rs_abi::consts::*` and `lean_rs_abi::supported::*`, so existing paths such as `lean_rs_sys::consts::LEAN_ARRAY`,
`lean_rs_sys::SUPPORTED_TOOLCHAINS`, and `lean_rs_sys::SupportedToolchain` keep resolving unchanged; the items are
simply defined one crate deeper. Build tooling that needs the digest window or ABI tags without linking Lean can now
depend on `lean-rs-abi` directly. (`cargo public-api` cannot enumerate a cross-crate glob, so the `lean-rs-sys` baseline
now renders these as `pub use …::<<lean_rs_abi::…::*>>` rather than item-by-item; the public surface is unchanged.)

### `lean-toolchain`: an explicit sysroot no longer leaks ambient `LEAN_SYSROOT`

`DiscoverOptions` gains an `allow_lean_sysroot_env` flag, completing the per-probe gating set. Previously the
`LEAN_SYSROOT` environment probe ran unconditionally, so passing an explicit (or deliberately invalid) sysroot still
fell back to an ambient `LEAN_SYSROOT` — contradicting `explicit_sysroot`'s documented "probed first, ambient disabled"
contract. The build helpers now clear this flag whenever an explicit sysroot is set, so an explicit sysroot is the only
source. `Default` leaves it enabled, preserving the previous discovery order for callers that do not narrow the probe
set. This is the field that surfaced as a CI-only failure (CI exports `LEAN_SYSROOT`); local runs without it were
unaffected.

### `lean-rs-host`: session import profiles bound what a session loads

New `LeanSessionImportProfile` (`Private`, `Server`, `ExportedPublic`, `FullPrivateCompat`) and the lower-level
`LeanImportLevel` / `LeanImportProfileMode` let a caller pick how much of a module's import closure a session pulls in,
instead of always importing everything. `LeanCapabilities::session_with_profile(...)` and
`SessionPool::acquire_with_profile(...)` open a session under a chosen profile; the existing `session(...)` /
`acquire(...)` keep the full-import behavior. On the wire this adds `import_profile` to `Request::OpenHostSession` (part
of the `PROTOCOL_VERSION` bump). Profiles default to the full-compatibility behavior, so an unset profile imports as
before.

### `lean-rs-host`: import statistics and compact-region memory attribution

Every opened session now records a `LeanImportStats` (`LeanSession::import_stats()`), reporting effective module count,
imported byte and constant counts, extension counts, and per-region memory attribution split into memory-mapped,
non-memory-mapped, and compacted-region bytes/counts. `LeanImportStats::memory_diagnostic()` renders a human-readable
summary. `LeanCapabilities::profiling_session(...)` plus `LeanImportProfilerOptions` (`profiler`, `trace_profiler`,
`trace_profiler_output`) opt into Lean's import profiler for a one-off measured open. The stats ride the protocol as
`import_stats` on `Response::HostSessionOpened` and on the bracketed-import result (below), and are mirrored by
`lean-rs-worker-protocol`'s `LeanWorkerImportStats`.

### `lean-rs-host`: session-pool memory policy bounds import admission

`SessionPoolMemoryPolicy` lets a pool refuse work that would breach a memory ceiling: `max_rss_kib(...)` caps process
RSS and `max_fresh_imports(...)` caps how many fresh import-bearing sessions may be admitted, with `disabled()` for the
previous unbounded behavior. `SessionPoolConfig` (and `SessionPool::with_config` / `with_memory_policy`) thread the
policy in, and `SessionPool::memory_policy()` reads it back. When the policy refuses admission the caller gets a
resource-exhausted error (below) rather than an OOM abort.

### Resource exhaustion is now a structured, honest diagnostic

Memory- and admission-pressure failures surface as facts instead of an opaque error. `lean-rs` gains
`ResourceExhaustedFacts` (cause, current/limit RSS, import counts and limits, whether work entered Lean, last import
stats), reachable via `HostFailure::resource_exhausted_facts()`, plus a `HostStage::Resource` stage and a
`LeanDiagnosticCode::ResourceExhausted` code. `lean-rs-worker-protocol` carries the richer
`LeanWorkerResourceExhaustedFacts` (adding operation, queue-wait and duration timing, worker generation, cold-open and
import-like admission counters, and restart reason). **Breaking:** several `LeanWorkerError` variants (`Timeout`,
`Cancelled`, `RssHardLimitExceeded`, `WorkerPoolExhausted`, `WorkerPoolMemoryBudgetExceeded`, `WorkerPoolQueueTimeout`)
gained a boxed `resource` field, and the existing `last_import_stats` field on the RSS/budget variants is now boxed
(`Option<Box<LeanWorkerImportStats>>`); read them through the new `LeanWorkerError::resource_exhausted_facts()`
accessor.

### `lean-rs-worker-parent`: session-reuse key diagnostics

`LeanWorkerPoolSnapshot` gains counters that make warm-session reuse auditable: `key_hits`, `key_misses`,
`distinct_keys_seen`, `last_key_miss_reason`, `import_like_requests`, and the cold-open accounting
(`cold_open_attempts`, `cold_open_admitted`, `cold_open_refusals`, `concurrent_cold_opens_observed`,
`fresh_cold_opens_avoided`). The host side exposes the same classification as `SessionPoolKeyMissReason`. These make it
possible to tell whether a workload is fragmenting the session-reuse key and paying for avoidable cold opens.

### `lean-rs-worker-parent`: worker-replacement latency is measured

`LeanWorkerReplacementTiming` plus the `last_replacement_timing`, `last_capability_load_elapsed`,
`last_first_command_elapsed`, and `last_replacement_skipped_reason` fields on the pool snapshot record how long it takes
to stand up a replacement child (capability dylib load and first command) so replacement cost shows up in diagnostics
instead of as unexplained latency.

### Bracketed lightweight import queries and batched warm module queries

The host gains a bracketed import path (`LeanBracketedImportResult`, carrying its own `import_stats`) for lightweight
module queries that do not need a full session, and the worker exposes
`LeanWorkerSessionLease::process_module_query_batch(...)` (`LeanWorkerModuleQuerySelector` →
`LeanWorkerModuleQueryBatchOutcome`) so a warm child can answer a batch of module queries in one round trip instead of
one command each.

### Derived-work observability (`LeanWorkerDerivedWorkFacts`)

Declaration inspection and proof-search results now attach `LeanWorkerDerivedWorkFacts`, counting the derived work a
query triggered: parser/elaborator runs, pretty-prints, raw type renderings, docstring lookups, source-range lookups,
simp-extension lookups, module-snapshot builds, proof-search fact collections, and whether lazy discrimination-tree
import initialization was observed. Proof-search facts are gated by a new `proof_search` inspection field and report
`computed` / `unavailable_reason`, so a caller can tell eager from skipped derived work and avoid paying for it
needlessly.

### `lean-rs-worker-parent`: capability sessions can import an external Lake workspace

`LeanWorkerCapabilityBuilder::import_workspace_root(...)` lets a manifest-backed worker capability load its dylib from
the capability project while opening the host session against a separate audited Lake workspace. The import root is one
Lake project and its manifest-declared dependency closure; it is not merged with the capability project's search path,
so capability dependencies cannot shadow the audited workspace's dependencies. The unset path keeps the previous
behavior (`project_root` is also the import root). Consumers whose capability project and target workspace differ must
set this override explicitly.

Capability exports that import modules must rely on the host-installed search path. They must not call
`Lean.initSearchPath` or reconstruct the search path from `LEAN_PATH`, because that would reset Lean's search path and
discard the selected import workspace root.

The worker-pool session key now includes the canonical effective import workspace root, so repeated audits of the same
workspace reuse the warm child session while different audited workspaces do not alias. The integration fixture records
the external-root workload, platform, module counts, cold first-lease cost, warm second-lease cost, worker count, warm
lease count, and import counter; warm same-workspace commands attach to the already-open child session instead of
reopening imports. This is parent-side only: `OpenHostSession.project_root` already existed on the wire, so
`lean-rs-worker-protocol`, `lean-rs-worker-child`, `lean-rs-host`, the Lean shims, and `PROTOCOL_VERSION` are unchanged.
The pool intentionally keeps one worker entry per compatible capability/import-workspace session for now; reusing one
loaded capability child across many target workspaces is deferred until a named workload measures dylib reload or worker
churn as the bottleneck.

## [0.1.20]

### Pristine-entry proof position (`ProofPositionSelector::Entry`)

- **New `Entry` proof-position selector — the goal state before any tactic runs.** `proof_state` already exposed the
  pristine entry goal as the `goals_before` of the first position, but `try_proof_step` could only splice a candidate
  *after* the first tactic, so a from-scratch tactic block (e.g. `intro …; exact …`) read from `goals_before` ran with
  the first binder already introduced and failed. `Entry` anchors on the first tactic's pre-state and splices the
  candidate *before* the first tactic (aligned to its column, never dedented to a top-level command), so a from-scratch
  block elaborates against the untouched goal and the original tactics' downstream errors are reported as downstream,
  not candidate-local. For `proof_state`, `Entry` renders `goals_before == goals_after`. The variant is additive on the
  `#[non_exhaustive]` `LeanWorkerProofPositionSelector` (wire) and `ProofPositionSelector` (host); `Index { index }`
  keeps its existing "index-th tactic state" meaning. See
  [`docs/architecture/module-queries.md`](docs/architecture/module-queries.md).

### Worker robustness: no verify crash, honest degraded verdict, pretty proof-state locals

A heavy `verify_declaration` / `proof_state` workload run against a RED module while the worker thrashed against its RSS
cap surfaced three defects in the read-only query path; all three are fixed.

- **`verify_declaration` no longer aborts the child on a proof state degraded by memory pressure.** The
  `Lean.MetavarContext.getDecl … unknown metavariable` panic on the proof-state walk is an uncatchable `abort()` under
  the child's `LEAN_ABORT_ON_PANIC=1`, so it is contained at two layers. The shim screens a captured proof state for
  dangling metavariables with the *total* `MetavarContext.findDecl?` (never the pure-`panic!` `getDecl`) before any
  renderer dereferences it, rendering a degraded goal as `<goal unavailable: elaboration degraded under resource
  pressure>` and routing the verdict to `BudgetExceeded` with `axioms_available = false`. As an authoritative backstop
  for any residual transitive-mvar abort, the supervisor maps a `ChildPanicOrAbort` during a verify / query-batch
  request to a synthesized degraded verdict (verify → `BudgetExceeded` with unavailable facts; batch → per-selector
  `BudgetExceeded`) and records a `child_abort` restart, so the caller always gets a verdict and the next call is served
  by a fresh child.
- **`verify_declaration` no longer returns `NotFound` for a valid lemma degraded by memory pressure.** The Lean shim
  reclassifies a `notFound` whose diagnostics carry a resource marker (deep recursion, interrupted, out of memory) to
  `timeout` / `BudgetExceeded`, and the worker child taints a non-positive verdict (never `Accepted`) to
  `BudgetExceeded` when its post-job RSS is at or above an internal, default-off ceiling. A clean name-absent query on a
  healthy worker still returns `NotFound`.
- **`proof_state.locals` now render pretty and notation-aware**, through the same delaborator as `goals_before` /
  `goals_after`, instead of raw `Expr.toString` (`_uniq.NNNN`, ~6 KB/decl — the proximate RSS-spike trigger). A new
  additive `locals_raw: bool` field on the `ProofStateInDeclaration` selector (`#[serde(default)]`, default `false`)
  restores the raw form on request. The verify path and the try-proof-step goals path, which read only `goals_after`,
  now render no locals at all.

No new verification-status variant or protocol version bump: `BudgetExceeded` is reused for the degraded case and
`locals_raw` is backward compatible via `#[serde(default)]`. The internal env var `LEAN_RS_VERIFY_RSS_TAINT_KIB`
(plumbed from the pool's per-worker RSS ceiling) gates the child-side taint and defaults to off. See
[`docs/architecture/module-queries.md`](docs/architecture/module-queries.md) for the degraded-verdict semantics and
locals rendering modes, and [`docs/architecture/worker-processes.md`](docs/architecture/worker-processes.md) for the
supervisor verdict-on-abort contract.

## [0.1.19] - 2026-05-31

### Bounded module-query cost on an incomplete import closure

A module query (`verify_declaration`, `proof_state`, `find_references`, batched selectors) against a file whose import
closure is incomplete (`MissingImports`) no longer elaborates the body. With the imports absent the environment lacks
the file's symbols, so a full elaboration only produced unknown-symbol errors whose projection the caller already
discards as a `needs_build` / `files_skipped` degrade. The Lean shim now short-circuits to an empty projection with
`elaboration_micros = 0`, bounding each per-file query in a project-scope scan to header parsing instead of a full
failing elaboration. No protocol or API change; the `MissingImports` outcome and `missing` list are unchanged. The
remaining cross-query cost on a large scan — cold header re-import after an RSS-driven worker cycle — is documented in
[`docs/architecture/module-queries.md`](docs/architecture/module-queries.md) with its mitigations (`limit`, or build the
project first).

### Worker robustness: read-only resolution queries inside the panic boundary

A field re-evaluation recorded a one-off child abort (`Lean.MetavarContext.getDecl … unknown metavariable` → `SIGABRT`)
during a genuine-ambiguity `verify_declaration`. A faithful deterministic reproduction on the same toolchain (two `open`
namespaces exporting the same short name, a bare reference forcing Lean's ambiguous-overload error, the offending
message rendered) does not abort the child: the verdict resolves with both candidates and the supervisor performs no
restart. The abort was therefore incidental metavar churn, not a defect of the resolution path. A regression test pins
the no-restart invariant, and [`docs/architecture/worker-processes.md`](docs/architecture/worker-processes.md) records
why a read-only query is still inside the process panic boundary (a Lean `panic!` under `LEAN_ABORT_ON_PANIC=1` is
uncatchable across the FFI, and relaxing it would let a defaulted value masquerade as a real verdict).

## [0.1.18] - 2026-05-31

### Honest resolution verdicts on the worker query surface (protocol 7 → 8)

The worker's source-snapshot query path (`verify_declaration`, `proof_state`) now reports *why* a name failed to resolve
as a typed verdict instead of an infrastructure-flavoured string. `LeanWorkerProofStateResult` gains
`Ambiguous { candidates }` and `NeedsBuild { missing }`; `Unavailable { message }` is retained only for genuine
non-resolution failures (no proof position matched the selector, snapshot inconsistency), which are not resolution
verdicts. `LeanWorkerDeclarationVerificationStatus` gains `NeedsBuild` (its outcome is the existing
`MissingImports { missing }`, which already names the absent modules — no new field). These replace the previous
behaviour where an unresolved name in an incomplete environment surfaced as `Unavailable { "declaration name is
ambiguous in the module" }` or as `Ambiguous` with no candidates. The verdict is classified once in the Lean shim at the
source-resolution boundary and mapped onto each result, so the rule the consumer applies is purely structural:
`≥ 2 candidates ⇒ ambiguous`, else `needs_build`. Env-based resolution (`inspect_declaration`, `find_references`,
search) is unique by construction and keeps no ambiguity variant.

### Structural candidates for genuine ambiguity

`LeanWorkerDeclarationVerificationFacts` gains `candidates: Vec<LeanWorkerDeclarationTargetInfo>` (`#[serde(default)]`),
populated only when the status is `Ambiguous` (`target` stays `None` then). A candidate carries `namespace_name` as the
disambiguator; no `module` field is added because source-snapshot candidates have no loaded module (it would be `None`
everywhere). Behind this, the Lean shim deduplicates resolution candidates by declaration name before the arity
decision, so a once-defined declaration in a `module` / `@[expose] public section` file resolves cleanly instead of
spuriously reporting `Ambiguous` against identical copies of itself.

### Real axiom collection with a typed availability flag

`verify_declaration` with `report_axioms: true` now runs an actual `Lean.collectAxioms` walk over the resolved
declaration in the elaborated environment (heartbeat- and byte-bounded), replacing the previous textual heuristic that
returned `["sorryAx"]` iff the source mentioned `sorry`/`admit` and otherwise `[]`.
`LeanWorkerDeclarationVerificationFacts` gains `axioms_available: bool` (`#[serde(default)]`): `true` with `axioms: []`
means the walk ran and found no nontrivial axioms; `false` means the walk could not run (target unresolved, budget
exhausted). This defines the misleading empty list — which conflated "checked, none" with "never checked" — out of
existence.

### Pretty, notation-aware inspection statements

`LeanWorkerDeclarationInspectionFields` gains `rendering: LeanWorkerRendering` (default `Pretty`), and
`LeanWorkerDeclarationInspection` reports the path actually used via `statement_rendering: Option<LeanWorkerRendering>`.
Under `Pretty` the statement is rendered with `Lean.PrettyPrinter.ppExpr` (notation on, `pp.universes false`) instead of
the raw fully-elaborated `Expr.toString`; on exception or heartbeat exhaustion it falls back to the raw form and reports
`Raw`. The rendering knob is confined to inspection — it is not added to the shared `LeanWorkerRenderedInfo`, which
would over-expose every consumer (goals, type-at) for a knob only inspection uses.

## [0.1.17] - 2026-05-30

### Version-range `cfg` flags for per-toolchain gating

`lean-rs-sys`'s build script now emits a monotone lower-bound `cfg` family alongside the existing exact-version
`lean_v_<token>` flag: `lean_at_least_<major>_<minor>` is set for every supported-window minor at or below the resolved
toolchain (release candidates count as their target minor, so `4.31.0-rc1` ⇒ `lean_at_least_4_31`). Downstream code can
gate a symbol introduced in a given release with `#[cfg(lean_at_least_4_31)]` and the older path with
`#[cfg(not(lean_at_least_4_31))]`, rather than OR-ing exact-version tokens. The script also emits `rustc-check-cfg` for
every version token and minor boundary the window spans, so gating on a non-active version stays lint-clean under
`-D warnings`; only boundaries within the window `[floor ..= head]` are registered.

### Re-export the supported-window query API from `lean-toolchain`

`lean-toolchain` now re-exports `SUPPORTED_TOOLCHAINS`, `SupportedToolchain`, `supported_for`, and `supported_by_digest`
from `lean-rs-sys`, alongside the existing `LEAN_VERSION` / `LEAN_HEADER_DIGEST` / `required_symbols()` surface. This
lets a consumer answer "is this pin inside the supported window?" and "does this `lean.h` digest match a known
toolchain?" through the non-FFI facade, without a direct `lean-rs-sys` dependency (which carries link directives).

### Guarded the bundled interop shim copy against drift

`lean-rs-host`'s bundled `lean-rs-interop-shims` is now a verbatim copy of the canonical package under
`crates/lean-rs/shims/lean-rs-interop-shims`. The host copy had silently drifted — it was missing
`LeanRsInterop.Worker.Stream` (the worker row-streaming helpers), which had been added to the canonical copy alone. The
host copy is meant to be the full generic package, not a host-trimmed subset (it already carried `Callback.String`,
which the host policy shims also do not import), so the missing module was negligent drift, not design. `Worker.Stream`
is added to the host copy, and a new `interop_shims_parity` test asserts the two copies are byte-identical so they
cannot diverge again. The duplication itself is structural — a published crate's `Cargo.toml` `include` cannot reach
into another crate's directory, so each crate vendors its own self-contained copy.

### Removed the obsolete `lake/` shim package mirror

Deleted `lake/lean-rs-host-shims` and `lake/lean-rs-interop-shims`. These were the standalone Lake packages from the
original hybrid layout (v0.1.0), back when downstream consumers `require` d the host shims over git. Once the shim
packages were bundled into the `lean-rs` and `lean-rs-host` crates — shipped via each crate's `Cargo.toml` `include` and
built on demand by the Rust loader — the `lake/` copies became an unreferenced mirror that had drifted stale (they never
received the string-callback C path). Nothing in the build, tests, fixtures, or current docs referenced them. The
authoritative copies remain under `crates/lean-rs/shims/lean-rs-interop-shims`,
`crates/lean-rs-host/shims/lean-rs-interop-shims`, and `crates/lean-rs-host/shims/lean-rs-host-shims`.

### Lean 4.31.0-rc1 added to the supported window

`leanprover/lean4:v4.31.0-rc1` is now a supported and CI-tested toolchain (new `lean.h` digest; layout and
`REQUIRED_SYMBOLS` probes both clean, no missing symbols), and is promoted to the CI/release/sanitizer head. The
supported window is now 4.26.0 through 4.31.0-rc1.

Adopting rc1 also fixed a latent bug in the host "attempt proof" shim, surfaced by Lean 4.31's stricter tactic-block
indentation enforcement. When a candidate tactic was spliced into an existing proof, the bare `by` keyword atom could be
selected as the insertion position and the candidate indented from an unrelated line, emitting it at column 0 — accepted
leniently by Lean ≤ 4.30 but rejected as a parse error by Lean ≥ 4.31. The shim now models a selected proof position as
a type that, by construction, is a real tactic at a positive source column, and derives the candidate's indentation from
that tactic's own column, so insertion aligns with a sibling tactic the parser already accepted. This makes the host's
bounded proof-attempt path behave identically across the supported window.

### Structured worker declaration search

`lean-rs-worker-protocol` replaces the 0.1.16 declaration-search request/row shape with a structured bounded search
surface: name contains/suffix matching, kind filters, required-constant filters, conclusion-head filters, namespace or
module scope biasing, deterministic scores/ranks, compact declaration flags, and fanout/timing facts. Search remains
metadata-only from the caller's perspective and does not render declaration type text; use the existing single-name
declaration-type query for explicit bounded rendering.

## [0.1.16] - 2026-05-27

### Checked export signatures and host boundary tightening

Breaking pre-1.0 change: direct Lean export lookup is now split into a safe checked capability path and an explicit
unsafe unchecked module path. `LeanCapability::exported` validates the requested Rust ABI shape against trusted manifest
signature metadata before dispatch, while arbitrary raw symbol lookup moves to `unsafe LeanModule::exported_unchecked`.
The low-level function-address constructors and raw library symbol resolvers are no longer public API.

`CargoLeanCapability` manifests now use schema version 2 and can record export signatures. The workspace also exposes
the public signature-description types (`LeanExportSignature`, `LeanExportAbiRepr`, ownership/result-convention
metadata, and related values) so downstream build scripts and capability loaders can describe the checked boundary
without duplicating Lean ABI knowledge.

Worker capability dispatch now uses those checked signatures for the closed operation shapes shared by parent, child,
and harness. `lean-rs-worker-parent` re-exports the newer module-query, declaration-search, proof-state, cache, and
budget result types, and the parent/protocol crates now forbid unsafe code.

### Worker module snapshots and declaration lookup

Worker module processing gains a module snapshot cache and bounded declaration lookup surfaces for repeated query
workloads. The new query/result types expose cache status, timings, declaration summaries, target-info results, and
output-budget controls while preserving bounded responses for large modules.

### Lean object decoding and progress callbacks

`lean-rs` adds safe Lean object view helpers for scalar/sum/constructor decoding and a dedicated `LeanProgressCallback`
wrapper for progress callback ABI plumbing. Host-side decoders were migrated onto these safe views, and `lean-rs-host`
no longer contains unsafe code.

## [0.1.15] - 2026-05-26

### Bounded module-query projections

Breaking pre-1.0 change: worker module-processing projections are now bounded by query shape. Diagnostics, cursor type
lookup, cursor goal lookup, and name-reference lookup no longer serialize whole-file raw expression/type strings. Large
module-syntax files that previously killed the worker with `worker protocol frame too large` now return bounded
structured results or explicit truncation.

## [0.1.14]—2026-05-26

### Module-system headers in info-tree processing

`process_module_with_info_tree` now handles Lean 4's module-system headers: the `module` keyword, `public import`,
ordinary private-scope imports, and `import all`. Files using `import all` now resolve the named module instead of
surfacing `unknown module prefix 'all'`, and `userImports` / `missingImports` report the bare module names just as the
legacy header path does.

## [0.1.13]—2026-05-26

### Lake-manifest transitive search paths in shims-only sessions

`lean-rs-host` session imports now add `.olean` search paths for packages listed in the project's `lake-manifest.json`.
Shims-only sessions opened with `LeanHost::load_shims_only()` can import modules from mathlib, batteries, aesop, and
other transitive Lake dependencies without requiring a user `:shared` dylib.

## [0.1.12]—2026-05-26

### Shims-only host sessions

`lean-rs-host` now exposes `LeanHost::load_shims_only()`, a public bootstrap path for hosts that only need the bundled
Meta, elaboration, kernel, declaration, source-range, and info-tree services. It loads the bundled interop and
`LeanRsHostShims` dylibs, resolves the existing session symbols from the shim library, and deliberately skips opening
the user's `:shared` dylib. Sessions still import modules from the project's `.olean` search path; ad-hoc
`LeanSession::call_capability_unchecked` calls return `lean_rs.unsupported` because no user library is attached.

### Worker boundary: shims-only host handle

`lean-rs-worker-parent` now has `LeanWorkerHostHandleBuilder::shims_only(...)` and `LeanWorkerHostHandle` for worker
sessions backed only by bundled host shims. This keeps the existing `LeanWorkerCapabilityBuilder` contract strict for
user `@[export]` dylibs while giving downstream tools a path that does not run `lake build <lib>:shared` before opening
a session. The worker protocol adds `HostSessionMode::{Capability, ShimsOnly}` so the child can route shims-only opens
to `LeanHost::load_shims_only()`.

## [0.1.11]—2026-05-25

### `lean-toolchain`: worker bootstrap accepts `lakefile.toml`

`build_lake_target_with_runner` and its companion helpers (`target_declared_in_lakefile`, `package_name_from_lakefile`)
hardcoded `lakefile.lean`, so any TOML-only Lake project failed worker bootstrap with
`could not read .../lakefile.lean (No such file or directory)`. The bootstrap path now picks the existing lakefile up
front and dispatches declaration and package-name checks on the file extension, so both `lakefile.lean` and
`lakefile.toml` projects bootstrap. TOML parsing consolidates onto the `toml` crate via a new
`lean_toolchain::lakefile_toml` module; the hand-rolled state-machine TOML parser in `modules.rs` is gone.

### `lean-rs-worker-parent`: `Display` now surfaces child stderr on fatal exits

`impl Display for LeanWorkerError` previously rendered `ChildExited` / `ChildPanicOrAbort` as the exit status alone
(`"worker exited fatally with exit status: 1"`). The captured child stderr on `LeanWorkerExit.diagnostics`—populated by
`wait_with_stderr` for exactly this purpose since 0.1.10—was unreachable through the `Display` surface, forcing every
downstream that logs `tracing::error!("{err}")` or stores `err.to_string()` to pattern-match the variants and read the
field by hand.

The `Display` rendering now appends the trimmed stderr tail when non-empty:

```text
worker exited fatally with exit status: 1: could not dlopen X.dylib: image not found
```

Capped at 4 KiB so a runaway Lake / `elan` trace cannot blow up the formatted string; the full text is still available
on `LeanWorkerExit.diagnostics`. The cut respects UTF-8 char boundaries and never lands inside an unterminated ANSI CSI
escape (Lake colourises its trace output). When `diagnostics` is empty, the format collapses back to the original terse
string.

No public-API change: the new helpers are private and the `Display` trait signature is unchanged.

## [0.1.10]—2026-05-25

Re-tagging of 0.1.9. The tag-push release workflow failed in the public-API diff step because the CI's
`cargo-public-api` upgraded from v0.51.0 (which includes parameter names in function signatures) to v0.52.0 (which omits
them); locally regenerated baselines were on v0.51.0 and drifted against the CI run. No crates were published. This
release regenerates every baseline with v0.52.0 and bumps the patch per `docs/release.md` step 7. Functionality
identical to 0.1.9.

## [0.1.9]—2026-05-25

### Worker boundary: configurable per-capability frame cap

`MAX_FRAME_BYTES` is no longer a hard-coded codec ceiling. The parent negotiates a per-connection cap with the child at
handshake time, immediately after the existing `Handshake` frame:

- `Message::ConfigureFrameLimit { max_frame_bytes: u32 }`—new wire variant the parent sends after reading the child's
  `Handshake`; the child installs it on its codec state for the lifetime of the connection.
- `LeanWorkerConfig::max_frame_bytes(n: u32)` and the parallel `LeanWorkerCapabilityBuilder::max_frame_bytes(n: u32)`—
  the supervisor and capability-builder setters. Values are clamped at the public boundary into
  `[MIN_FRAME_BYTES, MAX_FRAME_BYTES_HARD_CAP]` (64 KiB / 256 MiB), so the child only ever sees a sanitised value.
- `MIN_FRAME_BYTES` and `MAX_FRAME_BYTES_HARD_CAP`—new public constants describing the clamp bounds. `MAX_FRAME_BYTES`
  (1 MiB) keeps its name and value, role changes from "hard limit baked into the codec" to "default cap the supervisor
  applies when no caller overrides".
- `protocol::write_frame` / `protocol::read_frame` gain a `max_frame_bytes: u32` parameter; the codec trusts whatever
  cap the caller (supervisor or child) passes. There is no caller-facing change for callers who do not override the cap.
- `PROTOCOL_VERSION` bumps from 3 to 4—the existing handshake mismatch check is the structural guard against an old↔new
  pairing slipping into the `ConfigureFrameLimit` step.

This makes tools whose single logical result is a frame—outlines of large modules, full-file diagnostics, future "render
the whole info tree" cap shapes—opt into a larger envelope without forking the protocol crate. Existing tools see the
same 1 MiB default.

### `lean-toolchain`: delete `lake_target_declared`, expose `declared_lean_libs`

`lake_target_declared` did a substring scan that only recognised `lakefile.lean` syntax and returned `Ok(false)` for
every `lakefile.toml` project. Its single caller in `lean-rs-worker-parent` already had the answer because
`discover_lake_modules` parses both lakefile formats. The format-aware helper was a parallel implementation of a check
the surrounding code could satisfy from existing state, so it is removed and the planner inlines the lookup against a
new `LeanLakeProjectModules::declared_lean_libs: Vec<String>` field. The field preserves the "explicitly declared by the
lakefile" semantics that motivated the old helper—top-level-fallback projects produce an empty `declared_lean_libs`, so
a loose `Demo.lean` at project root without a matching `lean_lib` is still rejected by the worker bootstrap.

- Added: `LeanLakeProjectModules::declared_lean_libs: Vec<String>`.
- Removed: `lean_toolchain::lake_target_declared` and its unit test.

### `lean-rs-worker-parent`: bind toolchain identity to `LeanWorkerChild`

A worker child binary is built against one Lean toolchain—its rpath points at one `libleanshared`, and `LEAN_SYSROOT` at
spawn time must point at the matching stdlib oleans. The locator now carries both:

- `LeanWorkerChild::for_toolchain(path, sysroot)`—name-and-toolchain constructor.
- `LeanWorkerChild::lean_sysroot(sysroot)`—explicit sysroot setter on an existing locator.

The supervisor sets `LEAN_SYSROOT` from the locator (falling back to `lean_toolchain::discover_toolchain` when no
explicit sysroot is bound) before `Command::spawn`. A single parent process can now host workers for multiple toolchains
by giving each `LeanWorkerCapability` its own `LeanWorkerChild::for_toolchain` locator; downstream consumers
(`lean-host-mcp`) drop their "one server per toolchain" workaround.

`LeanWorkerCapabilityBuilder` deliberately does **not** grow a general `env(key, value)` passthrough—each env var the
worker child needs gets a typed builder method whose name describes the invariant it enforces. The rustdoc on
`LeanWorkerChild` documents this discipline as a load-bearing API contract.

### `lean-rs-worker-parent`: route handshake-error path through `wait_with_stderr`

`LeanWorkerError::Handshake { message }` used to drop the worker child's stderr when the child died mid-bootstrap (e.g.
a bad `LEAN_SYSROOT` aborted the loader before the handshake frame landed). The supervisor's existing `wait_with_stderr`
helper already populates `LeanWorkerExit.diagnostics` with the captured stderr for any post-handshake child crash; the
handshake error path now goes through the same helper. Bootstrap failures surface as `ChildPanicOrAbort { exit }` whose
`exit.diagnostics` carries the underlying loader message, in the same shape as runtime crashes. `Handshake { message }`
survives for the legitimate case where the child completes the handshake but sends a malformed or wrong-version frame.

## [0.1.8]—2026-05-25

### Worker boundary: split into three sibling crates

`lean-rs-worker` is replaced by three crates that separate concerns at the link-graph boundary:

- **`lean-rs-worker-protocol`**—wire types and frame codec. Depends only on `serde` / `serde_json`. Does not link
  `libleanshared`. The `harness` Cargo feature exposes the in-memory frame exerciser and fake-worker test affordances.
  Every public `enum` and field-bearing `struct` is `#[non_exhaustive]` so additive variants do not require a major
  bump.
- **`lean-rs-worker-parent`**—parent-side supervisor, pool, planning, capability, and session. Depends on
  `lean-rs-worker-protocol` and `lean-toolchain`. **Does not link `libleanshared`.** A parent binary that only depends
  on `lean-rs-worker-parent` is free to dispatch to per-toolchain worker children at runtime without being rpath-pinned
  at link time. The crate re-exports the wire types that appear in its public signatures so the common path is a single
  dependency.
- **`lean-rs-worker-child`**—child runtime and the `lean-rs-worker-child` binary. Depends on `lean-rs-worker-protocol`,
  `lean-rs`, `lean-rs-host`, and `lean-toolchain`. The only worker crate that links `libleanshared`. The integration
  tests, examples, and benchmarks that drive a real Lean runtime live here.

The old `lean-rs-worker` crate is removed. There is no shim and no compile_error stub; consumers swap
`lean-rs-worker = "0.1.7"` for `lean-rs-worker-parent = "0.1.8"` (parent process) and `lean-rs-worker-child = "0.1.8"`
(worker binary). Import paths shift from `lean_rs_worker::` to either `lean_rs_worker_parent::` or
`lean_rs_worker_protocol::` depending on whether the type is part of the parent surface or the wire surface. The wire
format and protocol version are unchanged; a 0.1.7 child speaks the same frames as a 0.1.8 parent.

The `lean-rs-worker-child` binary name and on-disk layout are unchanged, so existing
`LeanWorkerChild::sibling("lean-rs-worker-child")` lookups keep working.

### Type promotion to `lean-toolchain`

`LeanBuiltCapability`, `LeanLibraryDependency`, `LeanLoaderDiagnosticCode`, the `LeanCapabilityPreflightReport` /
`LeanCapabilityPreflightCheck` data shapes, and the `LEAN_HEARTBEAT_LIMIT_DEFAULT` /
`LEAN_DIAGNOSTIC_BYTE_LIMIT_DEFAULT` constants now live in `lean-toolchain`. `lean-rs` re-exports them at their existing
paths for workspace source compatibility. This removes the worker boundary's need to mirror host types and the parity
test that gated drift.

### Preflight split

`LeanCapabilityPreflight::check()` is split into two layers. Static manifest validation (file exists, JSON parses,
schema and fingerprint checks) now lives in `lean_toolchain::static_manifest_validation` and runs client-side from
`lean-rs-worker-parent` before any child fork. The heavyweight runtime symbol-table inspection (Mach-O / ELF allowlist
check) stays in `lean-rs` and runs from the child on first command. The wire-visible `LeanCapabilityPreflightReport`
shape is unchanged.

### Workspace

- All published crates bump to `0.1.8`.
- Workspace `Cargo.toml` registers `lean-rs-worker-protocol`, `lean-rs-worker-parent`, and `lean-rs-worker-child`.
- `docs/api-review/` baselines are added for the three new crates; the old `lean-rs-worker-public.txt` is removed.
- The release workflow publishes `lean-rs-worker-protocol` → `lean-rs-worker-parent` → `lean-rs-worker-child` in
  dependency order in place of the old single `lean-rs-worker` publish.

### Migration

```toml
# Cargo.toml—parent process (the common case)
- lean-rs-worker = "0.1.7"
+ lean-rs-worker-parent = "0.1.8"

# Cargo.toml—separate worker binary
+ lean-rs-worker-child = "0.1.8"
```

```rust
// imports—parent surface
- use lean_rs_worker::{LeanWorkerCapability, LeanWorkerCapabilityBuilder, LeanWorkerChild, LeanWorkerPool};
+ use lean_rs_worker_parent::{LeanWorkerCapability, LeanWorkerCapabilityBuilder, LeanWorkerChild, LeanWorkerPool};

// imports—wire types (only when working with the protocol directly)
- use lean_rs_worker::{Request, Response, LeanWorkerElabOptions};
+ use lean_rs_worker_protocol::{Request, Response, LeanWorkerElabOptions};
```

Test-only helpers move from `lean_rs_worker::__test_support` to `lean_rs_worker_protocol::harness` and require the
`harness` feature on `lean-rs-worker-protocol`.

## [0.1.7]—2026-05-24

### `lean-rs-worker` 0.1.7

Two information-loss regressions reported by the first downstream consumer migrating from in-process `LeanSession` to
the worker IPC boundary. Both restore behaviour that the host already implements; the worker now transports it.

- `LeanWorkerKernelResult` now carries `summary: Option<LeanWorkerKernelSummary>`, populated from
  `LeanSession::summarize_evidence` on the `Checked` arm. The `Some iff Checked` invariant is part of the documented
  contract. Restores the proof-summary surface in-process callers relied on before the worker boundary.
- `LeanWorkerSession::infer_type` and `whnf` now attempt notation-aware rendering via the optional `meta_pp_expr` shim
  (`Lean.PrettyPrinter.ppExpr`) and fall back to `Expr.toString` when the shim is absent or reports `Unsupported`. Both
  return `LeanWorkerMetaResult<LeanWorkerRendered>` so callers can see which path was taken via the `rendering`
  (`LeanWorkerRendering::Pretty | Raw`) field. Heartbeat budget is shared with the primary meta call—a slow pretty-print
  on a deeply nested term can in principle starve the meta op (acceptable in practice; `pp_expr` is cheap relative to
  inference).
- A failed `pp_expr` pass (`Failed` / `TimeoutOrHeartbeat`) propagates as the meta call's failure rather than falling
  back to raw. Matches the in-process behaviour the downstream MCP tool already implements.
- Bumped the worker IPC `PROTOCOL_VERSION` from `2` to `3`. The added `summary` field on `LeanWorkerKernelResult` and
  the changed `MetaExpr` payload (`LeanWorkerMetaResult<LeanWorkerRendered>` instead of `<String>`) are
  wire-incompatible with 0.1.6—a mismatched parent/child pair now fails the handshake with a clear
  `LeanWorkerError::Handshake` rather than a cryptic deserialize error on the first request.

Pre-1.0; the changed return types on `infer_type` / `whnf` and the added field on `LeanWorkerKernelResult` break 0.1.6
callers at the call-site. No other crate in the workspace changes.

### Docs

- Removed the stale post-publish step in `docs/release.md` referencing nonexistent `lean-rs-downstream` and
  `lean-rs-host-downstream` proof repos. No such repositories exist under the project; the line was aspirational.

## [0.1.6]—2026-05-24

### `lean-rs-worker` 0.1.6

This release adds eight typed methods on `LeanWorkerSession` for the host meta and projection surface, collapses the
worker's public-type layering from three representations per shape to one, streams `list_declarations_strings` so
unbounded Lean environments enumerate without hitting the protocol frame cap, and centralizes the worker's
session-invalidation and IPC round-trip dispatch policies into two private helpers so each typed method delegates to a
single source of truth.

Pre-1.0; the type-surface change is a breaking change against 0.1.5 callers. There are no external consumers of this
crate, so the diff is deliberate.

#### Eight new typed methods on `LeanWorkerSession`

- Added `infer_type`, `whnf`, `is_def_eq`, `describe`, `list_declarations_strings`, `describe_bulk`, `process_file`, and
  `process_module`. Each follows the established `elaborate` / `kernel_check` template—`ensure_open` → typed `Request` →
  typed `Response` projection—and invalidates the session on `Cancelled` / `Timeout`.
- The methods compose existing `LeanSession::*` primitives in the child: `infer_type` / `whnf` run a bounded `MetaM`
  call and render the result `LeanExpr` through `LeanSession::expr_to_string_raw` (deterministic, no second MetaM
  round-trip, same shape `ProcessedFile.TermInfo.expr_str` already uses). `describe` composes three primitives—
  `declaration_kind`, `declaration_type`, `declaration_source_range`—into one IPC round-trip.
- No changes to `lean-rs-sys`, `lean-rs`, `lean-rs-host`, `lean-rs-host-shims`, or the JSON command protocol.

#### Type-surface refactor: one representation per shape

The crate previously held three representations of every value shape: a host type, a `pub(crate)` serde-derived wire
type in `protocol.rs`, and a public `LeanWorker*` mirror in `session.rs` with a hand-written `From` impl. Twenty-one
shapes followed this pattern; for ten of them the public mirror was a pure field-by-field rename with no methods or
validation.

The new layout collapses to one representation:

- New `lean_rs_worker::types` module holds the public, serde-derived `LeanWorker*` types directly. `protocol.rs` keeps
  `Request` / `Response` / framing crate-private and references the public types in its enum variants without an
  intermediate wire layer.
- Conversion from opaque host types (`LeanExpr`, `LeanName`, `LeanElabFailure`, …) into worker value types remains in
  `child.rs` next to the Lean calls that produce them. No `lean_rs_host` type appears in `lean-rs-worker`'s public API.
- Enums in `crate::types` are exhaustive. The worker owns these shapes; their variants are part of the public contract,
  not a host-evolution defence. Generic `LeanWorkerMetaResult<T>` keeps its four variants (`Ok { value }`,
  `Failed { failure }`, `TimeoutOrHeartbeat { failure }`, `Unsupported { failure }`); the variant shape is named-fields
  throughout, matching the wire format.
- Breaking against 0.1.5: pattern matches on `LeanWorkerMetaResult` and `LeanWorkerProcessFileOutcome` now use
  struct-variant syntax (`Ok { value }` / `Processed { file }`) instead of tuple-variant syntax. All other type names
  are preserved.

Net effect: ~21 type definitions and ~21 `From` impls removed (~550 LOC), one named concept per shape, and the worker's
public API decouples from host's internal representation by construction rather than by a translation layer.

#### Streaming `list_declarations_strings`

The public signature is unchanged: `list_declarations_strings(filter, cancellation, progress) -> Result<Vec<String>,
_>`. The implementation now emits one `Message::DataRow` per name from the child and collects them on the parent side,
terminated by `Response::RowsComplete { count }`. The 1 MiB protocol frame cap binds per-row (any individual Lean name
fits well under that) instead of per-response; total environment size is unbounded by framing.

The 0.1.6 work added a doc warning about the per-response cap as a known leak; that warning is gone in this release.
`tests/typed_session.rs` exercises the streaming path against the full Lean stdlib through the fixture environment.

#### Centralized session-invalidation and IPC round-trip policies

Two repeated dispatch policies inside `lean-rs-worker` now live in one place each. The session-invalidation rule
(`Cancelled` / `Timeout` → `LeanWorkerSession::open = false`) is captured in a single private
`LeanWorkerSession::with_session` helper; the 16 typed `LeanWorkerSession` methods (`elaborate`, `kernel_check`,
`infer_type`, `whnf`, `is_def_eq`, `describe`, `list_declarations_strings`, `describe_bulk`, `process_file`,
`process_module`, `run_data_stream`, `run_data_stream_raw`, `capability_metadata`, `capability_doctor`,
`run_json_command`, `run_streaming_command`) each delegate through it instead of inlining the policy. The Worker IPC
round-trip (cancel-check → send → record → read → variant-extract) is captured in a single private
`LeanWorker::round_trip` helper; the 14 simple `worker_*` methods on `LeanWorker` each delegate through it with a small
extract closure, replacing what was a 22-variant exhaustive `Response` wildcard arm per method with a uniform
`unexpected_response` branch. No public API change; no behaviour change.

### Workspace-wide: enums and structs are exhaustive

`#[non_exhaustive]` has been removed from every public enum and struct it was attached to across `lean-rs`,
`lean-rs-host`, `lean-rs-worker`, and `lean-toolchain`—17 attributes in total (`LeanError`, `HostStage`,
`LeanDiagnosticCode`, `LeanExceptionKind`, `LeanLoaderDiagnosticCode`, `LeanLoaderSeverity`, `EvidenceStatus`,
`LeanKernelOutcome`, `MetaCallStatus`, `LeanMetaResponse`, `LeanMetaTransparency`, `LeanSeverity`, `ProcessFileOutcome`,
`ProcessModuleOutcome`, `LinkDiagnostics`, `LeanModuleDiscoveryDiagnostic`, `ToolchainInfo`, plus the worker's
pre-existing six). Pre-1.0, no external consumers, and host versions are pinned to the workspace, so the forward-compat
insurance these annotations bought wasn't doing meaningful work. Callers that exhaustively matched these enums can now
rely on the variant set being closed; the worker's `child.rs` defensive wildcard arms over host enums
(`LeanMetaResponse`, `LeanKernelOutcome`, `ProcessFileOutcome`, `ProcessModuleOutcome`, `LeanSeverity`) are gone for the
same reason.

## [0.1.5]—2026-05-23

### `lean-rs-worker` 0.1.5

#### Per-call imports on `LeanWorkerCapability`

- Added `LeanWorkerCapability::open_session_with_imports(imports, cancellation, progress)` alongside the existing
  `open_session`. The new method opens a worker session with a caller-supplied import set, overriding the imports the
  capability was built with; `project_root` / `package` / `lib_name` remain those of the capability. Lifecycle and error
  contract are identical to `open_session`.
- Motivated by parent-side per-imports session caching in downstream MCP hosts that vary `imports` across requests:
  before this method, switching import sets required tearing down the capability (and its worker child). The wire
  protocol already carried `OpenHostSession.imports` per message and the child already opened a fresh `LeanSession` per
  request, so this is a Rust-side ergonomic gap closing, not a new capability.
- Existing `open_session` is unchanged. No removals; additive on the public API.

## [0.1.4]—2026-05-23

### `lean-rs-host` 0.1.4

#### Header-aware info-tree projection

- Added `LeanSession::process_module_with_info_tree` and the optional shim `lean_rs_host_process_module_with_info_tree`.
  The new entry point parses a file's header with `Lean.Parser.parseHeader` first, then resumes `IO.processCommands`
  from the parser state—so positions in the returned `ProcessedFile` land in the original file's line/column system with
  no Rust-side offset arithmetic. The previous `process_with_info_tree` shim is still the right call for body-only
  snippets and stays untouched.
- Returns a new outcome enum `ProcessModuleOutcome` with four arms—`Ok { file, imports }`,
  `MissingImports { file, imports, missing }`, `HeaderParseFailed { diagnostics }`, and `Unsupported`. Missing imports
  is a soft failure: the body still elaborates against whatever the env carries, and the partial projection is returned
  for downstream consumers to use.
- Capability contract: mandatory count unchanged (28); optional count 6 → 7. Capability dylibs built against the 0.1.3
  shim set continue to load—the new symbol degrades to `ProcessModuleOutcome::Unsupported`.

### `lean-rs` 0.1.4

#### Runtime initialization

- `LeanRuntime::init` now calls `lean_io_mark_end_initialization()` after the core-runtime + built-in bootstrap. Without
  this call, Lean's `IO.initializing` flag stayed `true` for the process lifetime and any Lean API gated on it (most
  notably `Lean.mkEmptyEnvironment`, transitively used by `Lean.Parser.parseHeader`) threw
  `"environment objects cannot be created during initialization"`. The omission was documented as already-fixed in
  `crates/lean-rs/examples/cold_probe.rs:62` but was missing from the runtime init body. No public API change;
  downstream module initializers loaded via `LeanLibrary::initialize_module` continue to run normally because
  Lake-emitted initializers do not check the flag.

## [0.1.3]—2026-05-23

Adds string projections for opaque `LeanName` and `LeanExpr` handles and a new info-tree projection over processed Lean
sources. Concentrated in `lean-rs-host`; the other four crates have only the toolchain-window extension. The supported
Lean window now covers **4.26.0 through 4.29.1 plus the 4.30.0-rc2 release candidate**.

### `lean-rs-host` 0.1.3

#### `LeanName` rendering

- Added `LeanSession::name_to_string`, `name_to_string_bulk`, and `list_declarations_strings` for projecting opaque
  `LeanName` handles into Rust `String`s. Backed by the new mandatory shim `lean_rs_host_name_to_string`. The handle
  stays opaque—no `Display`, `Eq`, or `From<String>`—so the FFI cost is visible at the call site and the diagnostic-only
  semantics are not papered over.

#### `LeanExpr` rendering

- Added two complementary projections so callers pick the cost tier without a flag.
  - `LeanSession::expr_to_string_raw` walks `Expr.toString` through the new mandatory shim
    `lean_rs_host_env_expr_to_string_raw`. No `MetaM`, no notation, ugly but deterministic—suitable for indexing,
    logging, and search keys.
  - `LeanSession::pp_expr` runs `Lean.PrettyPrinter.ppExpr` as a new optional meta service, heartbeat-bounded by
    `LeanMetaOptions`. Capability dylibs that predate the service still load; `run_meta` returns `Unsupported` so
    callers can fall back to the raw path.

#### Info-tree projection

- Added `LeanSession::process_with_info_tree`. The session projects a Lean source into a `ProcessedFile`: command, term,
  and tactic nodes plus name references, each carrying source ranges and diagnostics. The method returns
  `ProcessFileOutcome::Processed` or `ProcessFileOutcome::Unsupported`, so capability dylibs without the new optional
  shim `lean_rs_host_process_with_info_tree` still load.

#### Capability contract

- Mandatory shim count: 26 → 28. Optional shim count: 3 → 6. Capability dylibs built against the 0.1.2 shim set **must
  be rebuilt** before they will pass 0.1.3 capability preflight—the two new mandatory entries
  (`lean_rs_host_name_to_string`, `lean_rs_host_env_expr_to_string_raw`) have no fallback path. The new optional entries
  degrade cleanly: missing `pp_expr` and `process_with_info_tree` surface as `Unsupported` rather than load failure.

### Lean toolchain window

- Added 4.30.0-rc2 to `SUPPORTED_TOOLCHAINS` (header digest
  `790b121ce52942086a360a91f6db5f0f738043bc87b669daffa3fb8bc01e6dd3`). Layout-probe + symbol-probe gates both clean
  against 4.29.1. RCs are now in scope as supported rows; promotion to the stable row happens when upstream tags
  `4.30.0`.
- Fixed `lean-rs-sys`'s build script: the `lean_v_X_Y_Z` cfg-token converter now sanitizes any non-identifier character
  (hyphens in `-rcN` suffixes specifically), preventing `invalid --cfg argument` build failures on RC toolchains.

### CI

- Bumped the CI / sanitizer / release head pin from 4.29.1 to 4.30.0-rc2 and extended the workflow-dispatch full matrix
  to cover every entry in the table.
- Narrowed the sanitizer job to Linux ASan Rust-only; the previous matrix is documented in
  [`docs/safety/unsafe-inventory.md`](docs/safety/unsafe-inventory.md).
- Gated the fuzz workflow inside the release pipeline so tag pushes run it without making it a default-branch gate.

### Internal

- Repointed `scripts/test-all-toolchains.sh` to the bundled shim packages under `crates/lean-rs/shims/` and
  `crates/lean-rs-host/shims/` (was top-level `lake/`), added the `templates/shipped-lean-crate/lean/` pin, and brought
  the script up to shellcheck/shfmt clean (real bug fix on a `[ ... =~ ... ]` test).

## [0.1.2]—2026-05-21

### Shipping Lean code

- Added the canonical build-time shipping path for downstream crates with `lean_toolchain::CargoLeanCapability`,
  `lean_rs::LeanCapability`, `lean_rs_worker::LeanWorkerChild`, and the `ship-crate-with-lean` recipe/template.

### Documentation builds

- Fixed docs.rs builds by making `lean-rs-sys` emit documentation-only toolchain metadata when `DOCS_RS=1`, instead of
  probing for a Lean installation that docs.rs does not provide.
- Added explicit docs.rs metadata for each public crate so docs.rs builds only the default Linux target instead of
  relying on service defaults.
- Added a `DOCS_RS=1` workspace documentation gate to CI and the release workflow, plus a packaged-tarball docs.rs
  simulation that hides Lean/elan/lake from `PATH` before building docs from normalized crate contents.
- Included `lean-rs-worker` benchmark sources in the crate package so declared bench targets do not produce packaging
  warnings.

### Loader and deployment hardening

- Added the manifest-backed `LeanCapability` bundle-loader path, loader preflight diagnostics, cross-platform loader
  regressions, and worker bootstrap checks as the patch-release contract for shipped Lean capabilities.
- Made the intended hierarchy explicit in docs and examples: `CargoLeanCapability` manifest → `LeanCapability` bundle
  loader → optional `LeanWorkerCapabilityBuilder` / `LeanWorkerPool`. Lower-level `LeanLibrary` calls, raw link helpers,
  and low-level worker APIs remain advanced escape hatches.
- Added CI/release gates for packaged-tarball docs.rs simulation, loader regressions, workflow validation, package
  creation, and public-API baseline drift.

## [0.1.1]—2026-05-20

Hardening release for the Lean/Rust interop stack and the first publish of **`lean-rs-worker`**, the worker-process
boundary around `lean-rs-host`. After this release crates.io has all five workspace crates at 0.1.1. The Lean toolchain
window stays at **4.26.0 through 4.29.1**.

### `lean-rs-sys` 0.1.1

- Added the internal `metadata-only` feature so `lean-toolchain` can depend on build-time Lean metadata without linking
  downstream `build.rs` binaries to `libleanshared`.

### `lean-toolchain` 0.1.1

- Added `build_lake_target(project_root, target_name)` and `build_lake_target_quiet(project_root, target_name)` for Lake
  shared-library targets. The helpers hide Lake output naming, cache hits, cache misses, and Cargo rerun directives
  behind typed `LinkDiagnostics`.
- Added `emit_lean_link_directives_checked()` for callers that want typed link diagnostics rather than warning-only
  output.

### `lean-rs` 0.1.1

- Added the L1 callback registry: `LeanCallbackHandle<P: LeanCallbackPayload>`, `LeanProgressTick`, `LeanStringEvent`,
  `LeanCallbackFlow`, and `LeanCallbackStatus`. Lean can call Rust through opaque handles and crate-owned trampolines
  without exposing public raw callback pointers. Callback payloads are a sealed family; downstream crates can use the
  supported tick and string payloads but cannot add arbitrary payload ABI shapes.
- Bundled the generic `lean-rs-interop-shims` Lake package under the crate so downstream L1 consumers do not depend on
  in-tree development paths.
- Added the downstream interop example and recipe covering Rust-to-Lean exported calls plus Lean-to-Rust callbacks
  without `lean-rs-host`.
- Added the string streaming callback example and recipe, showing Lean-to-Rust JSONL-like row streaming through
  `LeanCallbackHandle<LeanStringEvent>` without making `lean-rs` own the row schema.

### `lean-rs-host` 0.1.1

- Added cooperative cancellation (`LeanCancellationToken`) and structured progress (`LeanProgressSink`,
  `LeanProgressEvent`) to long-running host-session operations.
- Added source-range lookup, filtered declaration listing, `is_def_eq`, and the three bulk declaration-property methods.
- Bundled the host and generic shim packages under the crate. Consumers no longer add `lean_rs_host_shims` or
  `lean_rs_interop_shims` to their own `lakefile.lean`; the host loader builds and opens the bundled shims on demand.
- Added release-contract docs, sanitizer coverage for callbacks/progress, and Criterion guard commands for the
  no-callback/no-progress fast paths.

### `lean-rs-worker` 0.1.1

- Added the worker-process boundary around `lean-rs-host`: `LeanWorker`, `LeanWorkerConfig`, typed child-exit errors,
  explicit restart, clean shutdown, and worker statistics. The worker hides process spawning, pipes, frame decoding,
  fatal-child-exit classification, and cleanup from callers.
- Added process-cycling policy for Lean process-global memory retention: explicit cycling, max-request and
  max-import-like thresholds, idle cycling, best-effort RSS ceilings, and restart reasons that distinguish policy
  cycling from child crashes and request timeouts.
- Added the narrow worker session adapter for copied host-session results, then the generic worker capability layer:
  live bounded row forwarding, `LeanWorkerDataRow`, `LeanWorkerDataSink`, diagnostics, terminal summaries, request
  watchdogs, capability metadata, doctor checks, `LeanWorkerCapabilityBuilder`, typed JSON commands, and typed streaming
  commands.
- Added worker examples and recipes for process-boundary use, memory cycling, arbitrary downstream-owned rows,
  capability startup, typed commands, timeouts, and performance probes.
- Added the production-scale worker contract docs for the local `LeanWorkerPool` foundation: planner → pool → session
  lease → typed command → live rows → terminal summary → pool stats. The contract records remote workers, byte
  callbacks, object callbacks, and downstream schemas as non-goals for the current scale release.

## [0.1.0]—2026-05-18

First public release of **four** crates. Crate-publish order is load-bearing: `lean-rs-sys` → `lean-toolchain` →
`lean-rs` → `lean-rs-host`. The publish is mediated by [`.github/workflows/release.yml`](.github/workflows/release.yml):
pushing the `v0.1.0` tag runs the pre-flight gates, the public-API diff, the workspace publish dry-run, and the live
four-crate publish under a single `CARGO_REGISTRY_TOKEN`, then creates the GitHub Release whose body is this section.
See [`docs/release.md`](docs/release.md) for the procedure (CI-mediated form, with a local fallback for when the
workflow is unavailable).

The opinionated theorem-prover-host stack (`LeanHost` / `LeanCapabilities` / `LeanSession` and their elaboration /
evidence / meta / pool surfaces) ships as the sibling crate **`lean-rs-host`** rather than living inside `lean-rs`. L1
consumers that just want the typed FFI surface depend on `lean-rs` and write their own `@[export]` Lean shims; consumers
that want the curated theorem-prover-host capability stack add `lean-rs-host`. This matches the standard two-crate shape
of mainstream Rust bindings (a raw `*-sys` plus a safe front door).

The supported Lean toolchain window for v0.1.0 is **4.26.0 through 4.29.1** (six releases), CI-tested in full on
`{ubuntu-latest, macos-latest}`. The lower bound was set empirically: a multi-toolchain sweep showed releases ≤ 4.25.x
crash inside `lean_dec_ref_cold` from the L2 host stack: a refcount divergence between 4.25 and 4.26 the Rust mirrors
don't cover. See [`docs/version-matrix.md`](docs/version-matrix.md) and
[`docs/bump-toolchain.md`](docs/bump-toolchain.md) for the bump procedure.

### `lean-rs-sys` 0.1.0

Initial release. Raw FFI bindings for the Lean 4 C ABI.

- Opaque public types. `lean_object` is `[u8; 0]` plus phantom markers (`!Send + !Sync + !Unpin`); the layout struct
  `LeanObjectRepr` is `pub(crate)`. Downstream code reaches refcount, tag, and payload state only through this crate's
  `pub unsafe fn` helpers; reading struct fields is not available.
- `# Safety` discipline. Every `pub unsafe fn` (99 of them across `array`, `closure`, `ctor`, `external`, `io`,
  `object`, `refcount`, `scalar`, `string`) carries a `# Safety` section naming the precondition. Every `unsafe { ... }`
  block carries a `// SAFETY:` comment restating the specific invariant. The lint at
  `crates/lean-rs-sys/tests/safety_grep.rs` enforces presence.
- Pure-Rust mirrors of `lean.h`'s `static inline` refcount helpers, alongside the extern declarations for the matching
  category (refcount, string, array, …).
- `REQUIRED_SYMBOLS` allowlist: 87 `LEAN_EXPORT`'d symbol names this crate's `extern "C"` blocks declare;
  `tests/linkage.rs` resolves every entry against `libleanshared` at link time.
- `SUPPORTED_TOOLCHAINS` window table: every Lean release in the supported window with its `lean.h` SHA-256 and
  `missing_symbols` set. `build.rs` accepts any matching digest and emits `cargo:rustc-cfg=lean_v_X_Y_Z` for the matched
  entry; a non-match fails the build with the discovered digest and the full window. As of v0.1.0 the window is 4.26.0
  through 4.29.1 (six entries). Lower bound 4.26.0 was set empirically: a multi-toolchain sweep showed releases ≤ 4.25.x
  crash inside `lean_dec_ref_cold` from the L2 host stack: a refcount divergence between 4.25 and 4.26 the current
  mirrors don't cover.
- Features: `dynamic` + `mimalloc` (default), `static` (opt-in; selecting it requires extending the link set beyond what
  `lean.h` alone demands; see `build.rs`).

Known gaps:

- Lean's header layout (`LeanObjectRepr` field order) is intentionally **not** part of this crate's public semver.
  Layout-tracking updates to track a new Lean point release are minor bumps; the opaque public types are unchanged.
- Windows is unsupported (`docs/architecture/compatibility.md`).

### `lean-toolchain` 0.1.0

Initial release. Lean 4 toolchain discovery, fingerprint, fixture digest, link diagnostics, and reusable `build.rs`
helpers for downstream embedders.

- Typed `ToolchainFingerprint` carrying the active Lean version, header path, and header digest, plus the
  `LAKE_FIXTURE_DIGEST` constant covering the in-tree fixture package.
- Pass-through re-exports for `LEAN_HEADER_DIGEST`, `LEAN_HEADER_PATH`, `LEAN_VERSION` from `lean-rs-sys`, so a
  downstream `build.rs` can read the toolchain pins without taking a direct `lean-rs-sys` dependency.
- `required_symbols()` returns `lean_rs_sys::REQUIRED_SYMBOLS` directly, keeping the allowlist in one place.
- Layered link diagnostics that locate the active `libleanshared` and emit bounded error messages when a required symbol
  is missing or the header digest does not match.

### `lean-rs` 0.1.0

Initial release. The L1 FFI primitive: the minimum every embedder needs to call any `@[export]` Lean function from Rust.
`lean-rs` is the typed-FFI surface plus the four core semantic handle types and the error boundary; the opinionated
theorem-prover-host stack lives in the sibling `lean-rs-host` crate.

- Single `'lean` lifetime cascade. `LeanRuntime::init` returns a token whose borrow guards every downstream handle
  (`LeanLibrary`, `LeanModule`, `LeanExported`, the four semantic handles). Compile-fail tests under
  `tests/compile_fail/` pin the invariants: handles cannot outlive their runtime borrow; runtime and handles are
  `!Send + !Sync`.
- Curated public surface: three publicly visible modules (`module`, `host`, `error`) plus two `pub(crate)`
  infrastructure modules (`runtime`, `abi`). Boundaries are policed by `pub(crate)` rather than crate splits, so they
  can be reorganized without semver breakage. Per-crate baselines under `docs/api-review/`.
- Runtime version probe. After `LeanRuntime::init` succeeds, the runtime cross-checks the active `LEAN_VERSION_STRING`
  against `lean_rs_sys::SUPPORTED_TOOLCHAINS` and returns `LeanError::runtime_init_unsupported_toolchain` when the
  loaded `libleanshared` drifted out of the window (e.g., production rolled forward while the binary did not rebuild).
- Typed exported function calls. `LeanExported<'lean, 'lib, Args, R>` is one generic over a sealed `LeanArgs` trait, an
  `R: DecodeCallResult` return type, and a `LeanAbi` per-type C-ABI representation. `LeanIo<T>` expresses the pure-vs-IO
  return-shape distinction at the type level.
- Two-variant `LeanError`: `Lean(LeanException)` for Lean-side exceptions and `Host(HostFailure { stage: HostStage })`
  for host-side setup failures. Structural message bounding keeps diagnostics fixed-size. A `LeanDiagnosticCode`
  projection layered on top gives callers a stable caller-facing taxonomy.
- Structured diagnostics: every error-bearing public type projects to `LeanDiagnosticCode` via `.code()`. The crate
  emits `tracing` spans against the `lean_rs` target; in-process tests can capture them via `DiagnosticCapture`. No
  subscriber is installed by the crate; downstream consumers attach their own. See `docs/diagnostics.md`.
- `LEAN_RS_NUM_THREADS` environment variable: when set to a positive integer before the first `LeanRuntime::init` call,
  pins the Lean task manager worker count for the lifetime of the process. Unset or invalid values fall back to Lean's
  compiled-in default (typically one worker per core) with a `tracing::warn!` for invalid values. Set this when several
  Lean-using processes run side by side to avoid oversubscribing cores.

Known gaps:

- Windows is unsupported (`docs/architecture/compatibility.md`).
- The `fuzzing` feature opens a narrow set of `pub(crate)` ABI decoders as `pub fn` entry points for the in-tree `fuzz/`
  crate (cargo-fuzz, nightly-only). It is **not** semver-stable and is intentionally invisible in the published docs.

### `lean-rs-host` 0.1.0

Initial release. The L2 theorem-prover-host stack: the curated session + kernel-check evidence + bounded `MetaM` +
session-pool surface built on top of `lean-rs`. Consumers add `lean-rs-host = "0.1"` alongside the `lean-rs-host-shims`
Lake package; capability dylibs that load through `LeanCapabilities::load_capabilities` get a full `LeanSession`
cascade.

- `LeanHost` / `LeanCapabilities` / `LeanSession` trio. `LeanHost` is the per-runtime entry point; `LeanCapabilities` is
  the two-dylib loader (consumer dylib + shim dylib, opened in the correct order with `RTLD_GLOBAL` so the consumer's
  transitive references to the shim's `initialize_*` symbols resolve); `LeanSession` is the per-call execution context
  with bulk and pool methods.
- Kernel-checked `LeanEvidence` and `ProofSummary`: typed handles for kernel-validated theorems with structural
  diagnostics on elaboration failures (`LeanElabFailure` chain).
- Bounded `MetaM` service registry: `LeanMetaService`, `LeanMetaResponse`, `LeanMetaOptions`, and the three pinned
  constructors `infer_type` / `whnf` / `heartbeat_burn`.
- `SessionPool` / `PooledSession` for fixed-cardinality session reuse; `BATCHING-SESSION-REUSE` policy is the initial
  cut. Cardinality-limit policy and back-pressure shapes may evolve in subsequent `0.x` minors.
- 13 mandatory + 3 optional `lean_rs_host_*` `@[export]` Lean shim contract: shipped as the in-repo
  `lake/lean-rs-host-shims` package. Consumers `require` it from
  `git "https://github.com/jcreinhold/lean-rs" @ "v0.1.0" / "lake/lean-rs-host-shims"`; the shim package's source is
  part of this release's tagged commit, not a separate publish.
- Hybrid two-dylib layout: the consumer dylib loads against the shim dylib at runtime via `LeanCapabilities`. Both Lake
  naming conventions (Lean ≤ 4.26 vs Lean ≥ 4.27) are probed by the loader; consumers don't have to care which
  convention their Lake version emits.

Known gaps:

- Windows is unsupported (matches the workspace-wide constraint).
- Same caveats as the `BATCHING-SESSION-REUSE` policy noted above.
- See `docs/lean-rs-host-capability-contract.md` for the full 13+3 shim contract and the `LeanDiagnosticCode` taxonomy
  that surfaces capability-loading failures.

[0.1.2]: https://github.com/jcreinhold/lean-rs/releases/tag/v0.1.2
[0.1.1]: https://github.com/jcreinhold/lean-rs/releases/tag/v0.1.1
[0.1.0]: https://github.com/jcreinhold/lean-rs/releases/tag/v0.1.0
