import LeanRsInterop

/-! Downstream-style consumer of `lean-rs-interop-shims`.

    This fixture intentionally does not import `LeanRsHostShims`. It proves
    that a capability package can use the generic callback helper without
    depending on theorem-prover host policy.
 -/

namespace LeanRsInteropConsumer.Callback

@[export lean_rs_interop_consumer_add]
def add (a b : UInt64) : UInt64 :=
  a + b

/-- `add` as an `unsafe` export. Rust has types for its arguments and result, so only the
    `unsafe` keeps a checked Rust binding from reaching it: the type reader records no type for
    an `unsafe` export. -/
@[export lean_rs_interop_consumer_unsafe_add]
unsafe def unsafeAdd (a b : UInt64) : UInt64 :=
  a + b

/-! The raw exports below take the registration id and trampoline as two `USize` values, so
    they are `unsafe`. The type reader records no type for them, so only an unchecked Rust
    binding can call them. -/

@[export lean_rs_interop_consumer_callback_loop]
unsafe def callbackLoop (handle trampoline : USize) (total : UInt64) : IO UInt8 :=
  LeanRsInterop.Callback.Tick.loop handle trampoline total

@[export lean_rs_interop_consumer_string_callback_loop]
unsafe def stringCallbackLoop (handle trampoline : USize) (payloads : Array String) : IO UInt8 :=
  LeanRsInterop.Callback.String.loop handle trampoline payloads

def jsonlRows : Array String :=
  #[
    "{\"kind\":\"module\",\"name\":\"LeanRsInteropConsumer\"}",
    "{\"kind\":\"declaration\",\"name\":\"lean_rs_interop_consumer_add\"}",
    "{\"kind\":\"done\",\"count\":2}"
  ]

@[export lean_rs_interop_consumer_jsonl_stream]
unsafe def jsonlStream (handle trampoline : USize) : IO UInt8 :=
  LeanRsInterop.Callback.String.loop handle trampoline jsonlRows

/-! Lean code that passed the kernel check and uses no `unsafe`, `sorry`, added axiom,
    `@[implemented_by]` or `@[extern]` reaches a trampoline only through a `Handle`, and it
    cannot build one or change one's fields, since it has no proof of the shim's opaque
    `Genuine`. A library that skips the kernel check or uses one of these is responsible for its
    compiled code: that code must not build a `Handle`, change one's fields, or call the raw
    helpers with numbers Rust did not supply. The fixture build fails if safe code can call the
    raw helpers or build a `Handle` with the anonymous constructor, the `constructor` tactic, or a
    structure that extends `Handle`. Each check is an `example`, which compiles to no code. A
    `def` that fails keeps a `sorry` body, and a `def` without arguments runs that body when the
    module loads. -/

/--
error: (kernel) invalid declaration, it uses unsafe declaration 'LeanRsInterop.Callback.Tick.call'
-/
#guard_msgs in
example (handle trampoline : USize) : BaseIO UInt8 :=
  LeanRsInterop.Callback.Tick.call handle trampoline 0 1

/--
error: (kernel) invalid declaration, it uses unsafe declaration 'LeanRsInterop.Callback.String.call'
-/
#guard_msgs in
example (handle trampoline : USize) : BaseIO UInt8 :=
  LeanRsInterop.Callback.String.call handle trampoline ""

/--
error: Invalid `⟨...⟩` notation: Constructor for `LeanRsInterop.Callback.Tick.Handle` is marked as private
-/
#guard_msgs in
example : LeanRsInterop.Callback.Tick.Handle := ⟨0, 0⟩

example : True := by
  fail_if_success
    have : LeanRsInterop.Callback.Tick.Handle := by constructor <;> first | exact 0 | trivial
  trivial

example : True := by
  fail_if_success
    have : LeanRsInterop.Callback.String.Handle := by constructor <;> first | exact 0 | trivial
  trivial

/-- A child structure, whose instances could fill the parent's fields without its constructor. -/
structure TickHandleChild extends LeanRsInterop.Callback.Tick.Handle where
  tag : Nat

example : True := by
  fail_if_success
    have : TickHandleChild := { id := 0, trampoline := 0, tag := 0 }
  trivial

/-- A child structure, whose instances could fill the parent's fields without its constructor. -/
structure StringHandleChild extends LeanRsInterop.Callback.String.Handle where
  tag : Nat

example : True := by
  fail_if_success
    have : StringHandleChild := { id := 0, trampoline := 0, tag := 0 }
  trivial

/-! The exports below take callback `Handle`s, so checked Rust bindings can call them. -/

@[export lean_rs_interop_consumer_tick_handle_loop]
def tickHandleLoop (callback : LeanRsInterop.Callback.Tick.Handle) (total : UInt64) : IO UInt8 :=
  callback.loop total

@[export lean_rs_interop_consumer_jsonl_handle_stream]
def jsonlHandleStream (callback : LeanRsInterop.Callback.String.Handle) : IO UInt8 :=
  callback.loop jsonlRows

@[export lean_rs_interop_consumer_worker_metadata]
def workerMetadata (_requestJson : String) : IO String :=
  pure "{\"commands\":[{\"name\":\"version\",\"version\":\"fixture-1\"},{\"name\":\"scan\",\"version\":\"fixture-2\"}],\"capabilities\":[{\"name\":\"rows.json\",\"version\":\"fixture-1\"},{\"name\":\"diagnostics\",\"version\":\"fixture-1\"}],\"lean_version\":\"fixture-lean-4\",\"extra\":{\"fixture\":true}}"

@[export lean_rs_interop_consumer_worker_metadata_malformed]
def workerMetadataMalformed (_requestJson : String) : IO String :=
  pure "{not-json"

@[export lean_rs_interop_consumer_worker_doctor]
def workerDoctor (_requestJson : String) : IO String :=
  pure "{\"diagnostics\":[{\"severity\":\"pass\",\"code\":\"fixture.ok\",\"message\":\"fixture ready\",\"details\":{\"check\":\"load\"}},{\"severity\":\"warning\",\"code\":\"fixture.warning\",\"message\":\"optional fixture warning\",\"details\":{\"optional\":true}},{\"severity\":\"error\",\"code\":\"fixture.error\",\"message\":\"fixture error example\",\"details\":{\"recoverable\":false}}],\"metadata\":{\"fixture\":\"doctor\"}}"

@[export lean_rs_interop_consumer_worker_doctor_malformed]
def workerDoctorMalformed (_requestJson : String) : IO String :=
  pure "{\"diagnostics\":[{\"severity\":\"bogus\",\"code\":\"fixture.bad\",\"message\":\"bad severity\"}]}"

end LeanRsInteropConsumer.Callback
