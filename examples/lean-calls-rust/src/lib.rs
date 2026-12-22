#![deny(unsafe_code)]

mod labels;
mod search;
pub use labels::*;
pub use search::*;

include!(env!("LEAN_RS_ADAPTERS", "build this library with Lake"));
