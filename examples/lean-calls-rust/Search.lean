import Labels

open Labels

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
  let hits ← IO.mkRef #[]
  let count ← search index " Ru " fun hit => do
    hits.modify (·.push hit)
    -- Re-enter the same index and stop the inner search on the first match.
    unless (← search index "rust" fun _ => pure false) == 1 do
      throw (IO.userError "nested search ignored stop")
    return true
  unless count == 3 && (← hits.get) == #[(2, "ruby"), (0, "rust"), (3, "rust")] do
    throw (IO.userError "wrong matches")
  let fail := search index "ru" fun _ => throw (IO.userError "visitor failed")
  let .error err ← fail.toBaseIO | throw (IO.userError "visitor error was lost")
  unless err.toString.contains "visitor failed" do throw err
  checkWorker index
  unless (← search index "absent" fun _ => throw (IO.userError "unexpected hit")) == 0 do
    throw (IO.userError "index unusable after cancellation")
  IO.println (← hits.get)

def main : IO Unit := do
  runSearch
  unless (← index_counts ()) == (1, 1) do
    throw (IO.userError "expected one finalizer after the last reference")
