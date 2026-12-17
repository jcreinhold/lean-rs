# lean-rs-worker-child

The Lean-linked worker process that [`lean-rs-worker-parent`](https://docs.rs/lean-rs-worker-parent) starts. It hosts a
`lean-rs` runtime, serves typed requests over stdin and stdout one at a time, and exits when its parent dies. It is the
only crate in the worker stack that links `libleanshared`.

```text
lean-rs-worker-child         (this crate; links libleanshared)
├── lean-rs-worker-protocol  (wire types; no Lean link)
├── lean-rs                  (runtime and objects)
├── lean-rs-host             (sessions, elaboration, kernel checks)
├── lean-rs-host-contract    (shim signatures and limits)
└── lean-toolchain           (manifest checks, capability descriptors)
```

The supported Lean releases are in the [version matrix](https://github.com/jcreinhold/lean-rs#version-matrix).

## Host example

The
[fixture worker](https://github.com/jcreinhold/lean-rs/blob/main/fixtures/metadata-qualification/app/src/bin/metadata-worker.rs)
installs its own `WorkerAuthority` at startup. For this example, `MetadataApp` checks the prepared shims, project
library, import paths and requested source against a fixed deployment of `fixtures/lean`.

```rust
let app = MetadataApp(OnceLock::new());
Ok(lean_rs_worker_child::run_worker_child_with_authority(app)?)
```

The [parent test](https://github.com/jcreinhold/lean-rs/blob/main/crates/lean-rs-worker-child/tests/session_adapter.rs)
`elaboration_and_kernel_adapter_match_status_shape` opens a session with `LeanRsHostShims.Elaboration` and asks Lean to
elaborate `(1 + 1 : Nat)`. Lean accepts it and returns diagnostics for the incomplete term `1 +`. Switching only the
import to `LeanRsFixture.Handles` triggers a refusal from the application before Lean imports the module.

The bundled binary calls `run_worker_child_stdio` without an authority. It completes the handshake but refuses even the
first session, as `worker_without_authority_refuses_elaboration_session` checks.

Run `scripts/prerelease.sh` from the repository root to build the fixtures and run both tests. The first test needs the
worker and artifact selection that the script prepares.

## License

Dual-licensed under MIT or Apache-2.0 at your option.
