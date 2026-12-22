//! Packed Lean bytes. `Vec<u8>` continues to represent the boxed `Array UInt8`.

use core::{ptr, slice};

use lean_rs_sys::array::{lean_alloc_sarray, lean_sarray_cptr, lean_sarray_elem_size, lean_sarray_size};
use lean_rs_sys::object::{lean_is_sarray, lean_is_scalar, lean_obj_tag};

use super::traits::{IntoLean, TryFromLean, conversion_error};
use crate::{LeanResult, LeanRuntime, Obj, ObjRef};

/// Owned bytes for Lean's packed `ByteArray`.
///
/// Use `ByteArray::from(bytes)` and `Vec::from(array)` to move a Rust buffer
/// without copying. Crossing the Lean boundary copies the payload once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ByteArray(Vec<u8>);

impl From<Vec<u8>> for ByteArray {
    fn from(value: Vec<u8>) -> Self {
        Self(value)
    }
}

impl From<ByteArray> for Vec<u8> {
    fn from(value: ByteArray) -> Self {
        value.0
    }
}

impl AsRef<[u8]> for ByteArray {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl<'lean> IntoLean<'lean> for ByteArray {
    fn into_lean(self, runtime: &'lean LeanRuntime) -> Obj<'lean> {
        from_bytes(runtime, &self.0)
    }
}

impl<'lean> TryFromLean<'lean> for ByteArray {
    fn try_from_lean(obj: Obj<'lean>) -> LeanResult<Self> {
        to_vec(obj).map(Self)
    }
}

/// Build a Lean `ByteArray` from a borrowed Rust `&[u8]`.
///
/// One Lean-side allocation plus a single `memcpy`-equivalent copy. Works
/// for any input including empty slices and bytes containing NUL.
#[allow(
    unsafe_code,
    reason = "initialize the entire newly allocated scalar array before publishing it"
)]
#[must_use]
pub(crate) fn from_bytes<'lean>(runtime: &'lean LeanRuntime, bytes: &[u8]) -> Obj<'lean> {
    // SAFETY: `lean_alloc_sarray(1, len, len)` returns an owned
    // scalar-array with `elem_size = 1`, size and capacity both `len`,
    // payload bytes uninitialised. We immediately fill the payload before
    // the object escapes.
    unsafe {
        let raw = lean_alloc_sarray(1, bytes.len(), bytes.len());
        if !bytes.is_empty() {
            ptr::copy_nonoverlapping(bytes.as_ptr(), lean_sarray_cptr(raw), bytes.len());
        }
        Obj::from_owned_raw(runtime, raw)
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "consume the incoming reference on every path"
)]
pub(crate) fn to_vec(obj: Obj<'_>) -> LeanResult<Vec<u8>> {
    let owned = borrow_bytes(&obj.borrow())?.to_vec();
    tracing::trace!(target: "lean_rs", shape = "bytes", len = owned.len(), "lean_rs.abi.decode");
    Ok(owned)
}

/// Borrow the initialized payload only while the source object is live.
#[allow(
    unsafe_code,
    reason = "verify the tag and element width before borrowing the payload"
)]
pub(crate) fn borrow_bytes<'a>(obj: &'a ObjRef<'_, '_>) -> LeanResult<&'a [u8]> {
    let raw = obj.as_raw_borrowed();
    // SAFETY: the scalar check reads pointer bits only.
    if unsafe { lean_is_scalar(raw) } {
        return Err(conversion_error("expected Lean ByteArray, found scalar-tagged object"));
    }
    // SAFETY: raw is a live heap object. Only a scalar array has an element width.
    unsafe {
        if !lean_is_sarray(raw) || lean_sarray_elem_size(raw) != 1 {
            return Err(conversion_error(format!(
                "expected Lean ByteArray, found object with tag {}",
                lean_obj_tag(raw)
            )));
        }
        // The initialized payload spans exactly size bytes and obj bounds the borrow.
        Ok(slice::from_raw_parts(lean_sarray_cptr(raw), lean_sarray_size(raw)))
    }
}
