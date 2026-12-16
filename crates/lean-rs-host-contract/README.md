# lean-rs-host-contract

The prover host, its worker and its build scripts share this table of native signatures, receipt fingerprints and
request limits. This crate can compute the expected contract without discovering or linking Lean. A matching fingerprint
identifies an ABI. The application still has to approve the code it loads.

Dual-licensed under MIT or Apache-2.0 at your option.
