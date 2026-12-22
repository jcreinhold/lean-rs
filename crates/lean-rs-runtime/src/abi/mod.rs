//! Typed first-order ABI conversions for `lean-rs`.
//!
//! [`LeanAbi`](traits::LeanAbi) and [`LeanBoxedAbi`](traits::LeanBoxedAbi)
//! require unsafe implementations for native conversions. Actual C slot types
//! are sealed; native calls still require an explicit value/layout contract.
//!
//! [`traits::IntoLean`], [`traits::TryFromLean`], [`nat`], and [`structure`]
//! provide safe owned-data construction and checked inspection. They do not
//! establish native signatures or permit arbitrary objects to become semantic
//! handles. Native adapters must supply that contract.

pub(crate) mod array;
pub(crate) mod bytearray;
pub use bytearray::ByteArray;
/// Arbitrary-precision signed and nonnegative Lean integers.
pub use num_bigint::{BigInt as Int, BigUint as Nat};
pub(crate) mod except;
pub(crate) mod int;
pub mod nat;
mod native;
pub(crate) mod option;
pub(crate) mod scalar;
pub(crate) mod string;
pub use string::from_str as string_from_str;
pub mod structure;
pub mod traits;
pub(crate) mod tuple;

#[cfg(test)]
mod tests;
