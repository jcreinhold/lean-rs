/-! Tick callback ABI helper.

    Rust supplies an opaque handle and a trampoline value. Lean treats both as
    `USize` tokens and calls the linked C helper with two `UInt64` counters.
    The helper invokes the Rust trampoline on the same thread and returns a
    `UInt8` status byte.

    `Handle` carries the same two tokens as one value. Rust's checked export
    calls build it from a live `LeanCallbackHandle<LeanProgressTick>`, so an
    export that takes a `Handle` instead of two `USize` values can be called
    from safe Rust. Rust writes this exact layout: rename the structure if its
    fields change.
 -/

namespace LeanRsInterop.Callback.Tick

@[extern "lean_rs_interop_tick_callback_call"]
opaque call (handle : USize) (trampoline : USize) (current total : UInt64) : BaseIO UInt8

partial def loopCore (handle trampoline : USize) (current total : UInt64) : IO UInt8 := do
  if current < total then
    let status ← call handle trampoline current total
    if status == 0 then
      loopCore handle trampoline (current + 1) total
    else
      pure status
  else
    pure 0

def loop (handle trampoline : USize) (total : UInt64) : IO UInt8 :=
  loopCore handle trampoline 0 total

/-- A Rust tick callback registration, as Rust passes it to Lean. Only Rust
    builds one. -/
structure Handle where
  private mk ::
  /-- The registration's id in the Rust callback registry. -/
  id : USize
  /-- The address of the Rust tick trampoline. -/
  trampoline : USize

/-- Report one tick to the registration and return its status byte. -/
def Handle.call (callback : Handle) (current total : UInt64) : BaseIO UInt8 :=
  Tick.call callback.id callback.trampoline current total

/-- Report ticks `0` to `total - 1`, stopping at the first nonzero status. -/
def Handle.loop (callback : Handle) (total : UInt64) : IO UInt8 :=
  Tick.loop callback.id callback.trampoline total

end LeanRsInterop.Callback.Tick
