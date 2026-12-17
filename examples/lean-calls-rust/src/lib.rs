#![deny(unsafe_code)]

mod labels;

#[allow(
    unsafe_code,
    reason = "generated native entry points for the checked Labels interface"
)]
mod adapters {
    include!(env!("DEMO_LABELS_ADAPTERS", "build this library with Lake"));
}
