/-! String callback ABI helper.

    Rust supplies an opaque handle and a trampoline value. Lean treats both as
    `USize` tokens and calls the linked C helper with a borrowed Lean
    `String`. The Rust trampoline copies the string before user code runs.
    The raw `call` and `loop` are `unsafe`: the helper jumps to the
    trampoline value as code, so only the value Rust supplied may reach it.

    `Handle` carries the same two tokens as one value, with a proof of the
    opaque `Genuine` for them. Lean code that passed the kernel check and uses
    no `unsafe`, `sorry`, added axiom, `@[implemented_by]` or `@[extern]` has
    no such proof, so it cannot build a `Handle` or change one's fields.
    `@[implemented_by]` and `@[extern]` let compiled code differ from what the
    kernel checked. A library that skips the kernel check or uses one of these
    is responsible for its compiled code: that code must not build a `Handle`,
    change one's fields, or call the raw helpers with numbers Rust did not
    supply. Rust builds each `Handle` from a live registration, so an export
    that takes a `Handle` instead of two `USize` values can be called from
    safe Rust, and `Handle.call` is safe. Lean erases the proof, so the object
    holds just the two `USize` scalars. Rust writes this exact layout: rename
    the structure if the layout changes.
 -/

namespace LeanRsInterop.Callback.String

/-- Send `payload` to registration `handle` through the trampoline at
    `trampoline`. Unsafe: the helper jumps to `trampoline`, which must be the
    address Rust supplied with `handle`. -/
@[extern "lean_rs_interop_string_callback_call"]
unsafe opaque call (handle : USize) (trampoline : USize) (payload : @& String) : BaseIO UInt8

unsafe def loopCore (handle trampoline : USize) (payloads : Array String) (idx : Nat) : IO UInt8 := do
  if h : idx < payloads.size then
    let status ← call handle trampoline payloads[idx]
    if status == 0 then
      loopCore handle trampoline payloads (idx + 1)
    else
      pure status
  else
    pure 0

unsafe def loop (handle trampoline : USize) (payloads : Array String) : IO UInt8 :=
  loopCore handle trampoline payloads 0

/-- Holds of the id and trampoline of each `Handle` Rust builds. It is opaque
    and no axiom mentions it, so Lean code has no proof of it. -/
private opaque Genuine (id trampoline : USize) : Prop

/-- A Rust string callback registration, as Rust passes it to Lean. Lean code
    that passed the kernel check and uses no `unsafe`, `sorry`, added axiom,
    `@[implemented_by]` or `@[extern]` cannot build one or change its fields:
    it has no proof of `Genuine`. A library that skips the kernel check or
    uses one of these is responsible for its compiled code: that code must not
    build a `Handle`, change one's fields, or call the raw helpers with numbers
    Rust did not supply. -/
structure Handle where
  private mk ::
  /-- The registration's id in the Rust callback registry. -/
  id : USize
  /-- The address of the Rust string trampoline. -/
  trampoline : USize
  /-- Marks the pair as one Rust built. Lean erases it. -/
  private genuine : Genuine id trampoline

private unsafe def Handle.callImpl (callback : Handle) (payload : String) : BaseIO UInt8 :=
  String.call callback.id callback.trampoline payload

/-- Send one string to the registration and return its status byte. Safe
    for Lean code that passed the kernel check and uses no `unsafe`, `sorry`,
    added axiom, `@[implemented_by]` or `@[extern]`: such code cannot build a
    `Handle` or change one's fields, so each one comes from Rust, with Rust's
    own trampoline and registration. A library that skips the kernel check or
    uses one of these is responsible for its compiled code: that code must not
    build a `Handle`, change one's fields, or call the raw helpers with numbers
    Rust did not supply. A registration Rust has dropped returns the
    stale-handle status. -/
@[implemented_by Handle.callImpl]
opaque Handle.call (callback : Handle) (payload : String) : BaseIO UInt8

private partial def Handle.loopFrom (callback : Handle) (payloads : Array String) (idx : Nat) : IO UInt8 := do
  if h : idx < payloads.size then
    let status ← callback.call payloads[idx]
    if status == 0 then
      callback.loopFrom payloads (idx + 1)
    else
      pure status
  else
    pure 0

/-- Send each string in order, stopping at the first nonzero status. -/
def Handle.loop (callback : Handle) (payloads : Array String) : IO UInt8 :=
  callback.loopFrom payloads 0

end LeanRsInterop.Callback.String
