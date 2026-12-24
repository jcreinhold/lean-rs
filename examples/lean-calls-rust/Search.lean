import Labels

open Labels

private def expectFailure (message : String) (action : IO UInt64) : IO Unit := do
  let .error err ← action.toBaseIO | throw (IO.userError s!"expected visitor error containing {message}")
  unless err.toString.contains message do throw err

private def checkStream : IO Unit := do
  expectFailure "stream failed" <| stream #["row"] fun _ => throw (IO.userError "stream failed")
  expectFailure "CallbackPanic" <| stream #["panic"] fun hit => do
    let _ ← unwind hit.2
    return true
  -- Re-enter after both failures. Stopping on row 1 must skip the invalid final label.
  let seen ← IO.mkRef #[]
  let count ← stream #[" Rust ", " LEAN ", ""] fun hit => do
    seen.modify (·.push hit)
    if hit.1 == 1 then return false
    let inner ← stream #[" NESTED "] fun row => do
      seen.modify (·.push row)
      return true
    unless inner == 1 do throw (IO.userError "wrong nested stream count")
    return true
  unless count == 2 && (← seen.get) == #[(0, "rust"), (0, "nested"), (1, "lean")] do
    throw (IO.userError "wrong stream order or count")

-- Wait until Rust has called back on the worker before cancelling its task.
-- The same index must remain usable on the caller while the worker holds it.
private def checkWorker (index : LeanRs.Resource Index) : IO Unit := do
  let caller ← IO.getTID
  let started ← IO.Promise.new (α := UInt64)
  let worker ← IO.asTask (prio := .dedicated) <| search index "ru" fun _ => do
    started.resolve (← IO.getTID)
    for _ in [:5000] do
      if ← IO.checkCanceled then return false
      IO.sleep 1
    throw (IO.userError "worker missed cancellation")
  for _ in [:5000] do
    if ← IO.hasFinished started.result? then break
    IO.sleep 1
  unless ← IO.hasFinished started.result? do
    throw (IO.userError "worker never called back")
  let some tid := started.result?.get | throw (IO.userError "missing worker ID")
  unless tid != caller && (← search index "lean" fun _ => pure true) == 1 do
    throw (IO.userError "index unavailable across threads")
  IO.cancel worker
  unless (← IO.ofExcept worker.get) == 1 do
    throw (IO.userError "search continued after cancellation")

@[noinline] private def runSearch : IO Unit := do
  let index ← build_index #["Rust", " Lean ", " Ruby", "RUST"]
  unless (← index_size index) == 4 do throw (IO.userError "wrong index size")
  unless ← contains index " RuSt " do throw (IO.userError "missing normalized label")
  if ← contains index "ru" then throw (IO.userError "prefix counted as an exact match")
  let hits ← IO.mkRef #[]
  let count ← search index " Ru " fun hit => do
    hits.modify (·.push hit)
    -- Re-enter the same index and stop the inner search on the first match.
    unless (← search index "rust" fun _ => pure false) == 1 do
      throw (IO.userError "nested search ignored stop")
    return true
  unless count == 3 && (← hits.get) == #[(2, "ruby"), (0, "rust"), (3, "rust")] do
    throw (IO.userError "wrong matches")
  expectFailure "visitor failed" <| search index "ru" fun _ => throw (IO.userError "visitor failed")
  checkWorker index
  unless (← search index "absent" fun _ => throw (IO.userError "unexpected hit")) == 0 do
    throw (IO.userError "index unusable after cancellation")
  IO.println (← hits.get)

def main : IO Unit := do
  checkStream
  runSearch
  unless (← index_counts ()) == (1, 1) do
    throw (IO.userError "expected one finalizer after the last reference")
