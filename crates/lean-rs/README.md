# lean-rs

Safe Rust bindings to the Lean 4 runtime: runtime start-up and thread attachment, owned and borrowed object handles,
typed conversion of first-order values, module loading and exported functions, handles for names, levels, expressions
and declarations, Lean-to-Rust callbacks, and one error type with stable diagnostic codes. It ships no Lean shims.
[`lean-rs-host`](https://docs.rs/lean-rs-host) adds sessions, elaboration, kernel checks and `MetaM` on top, and
[`lean-rs-sys`](https://docs.rs/lean-rs-sys) holds the raw bindings beneath.

Use `LeanCapability::from_build_manifest` with `build_manifest!` and `exported` for a safe call to a compiled
`@[export]`. The loader checks the recorded Lean type, library identity and symbol kind. An unchecked binding or custom
native conversion needs `unsafe` and a complete representation and ownership contract. Callbacks stay in one process.

The binding has no host dependencies. See the
[examples](https://github.com/jcreinhold/lean-rs#example) for both directions.

The supported Lean releases are in the [version matrix](https://github.com/jcreinhold/lean-rs#version-matrix).

## License

Dual-licensed under MIT or Apache-2.0 at your option.
