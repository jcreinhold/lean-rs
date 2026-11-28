/-! String callback ABI helper.

    Rust supplies an opaque handle and a trampoline value. Lean treats both as
    `USize` tokens and calls the linked C helper with a borrowed Lean
    `String`. The Rust trampoline copies the string before user code runs.

    `Handle` carries the same two tokens as one value. Rust's checked export
    calls build it from a live `LeanCallbackHandle<LeanStringEvent>`, so an
    export that takes a `Handle` instead of two `USize` values can be called
    from safe Rust. Rust writes this exact layout: rename the structure if its
    fields change.
 -/

namespace LeanRsInterop.Callback.String

@[extern "lean_rs_interop_string_callback_call"]
opaque call (handle : USize) (trampoline : USize) (payload : @& String) : BaseIO UInt8

partial def loopCore (handle trampoline : USize) (payloads : Array String) (idx : Nat) : IO UInt8 := do
  if h : idx < payloads.size then
    let status ← call handle trampoline payloads[idx]
    if status == 0 then
      loopCore handle trampoline payloads (idx + 1)
    else
      pure status
  else
    pure 0

def loop (handle trampoline : USize) (payloads : Array String) : IO UInt8 :=
  loopCore handle trampoline payloads 0

/-- A Rust string callback registration, as Rust passes it to Lean. Only Rust
    builds one. -/
structure Handle where
  private mk ::
  /-- The registration's id in the Rust callback registry. -/
  id : USize
  /-- The address of the Rust string trampoline. -/
  trampoline : USize

/-- Send one string to the registration and return its status byte. -/
def Handle.call (callback : Handle) (payload : String) : BaseIO UInt8 :=
  String.call callback.id callback.trampoline payload

/-- Send each string in order, stopping at the first nonzero status. -/
def Handle.loop (callback : Handle) (payloads : Array String) : IO UInt8 :=
  String.loop callback.id callback.trampoline payloads

end LeanRsInterop.Callback.String
