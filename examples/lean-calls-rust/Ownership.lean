import Labels

-- Runtime-only check. Observing sharing can distinguish definitionally
-- equal terms, so keep this out of the application and its interface.
private unsafe def checkInput (call : String → IO String) (input : String) : IO Unit := do
  let _ ← (call input).toBaseIO
  unless isExclusiveUnsafe input do
    throw (IO.userError "Rust retained an input reference")

unsafe def main (args : List String) : IO Unit := do
  -- Dynamic inputs have an ordinary reference count, unlike literals.
  checkInput Labels.normalize s!"label{args.length}"
  checkInput Labels.normalize (String.ofList (List.replicate (args.length + 1) ' '))
  checkInput Labels.unwind s!"panic{args.length}"
