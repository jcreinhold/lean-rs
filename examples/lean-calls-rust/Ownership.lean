import Labels

-- Runtime-only check. Observing sharing can distinguish definitionally
-- equal terms, so keep this out of the application and its interface.
private unsafe def checkInput (call : String → IO String) (input : String) : IO Unit := do
  let _ ← (call input).toBaseIO
  unless isExclusiveUnsafe input do
    throw (IO.userError "Rust retained an input reference")

private unsafe def checkBatch (input : String) : IO Unit := do
  let rows : Array (UInt64 × Option String) := #[(1, some input), (2, some input)]
  let _ ← Labels.normalize_batch rows
  unless isExclusiveUnsafe rows do
    throw (IO.userError "Rust retained an array reference")
  -- The last use of rows above releases its references to input.
  unless isExclusiveUnsafe input do
    throw (IO.userError "Rust retained a nested string reference")

private unsafe def checkPacket (bytes : ByteArray) (count : Nat) (offset : Int) : IO Unit := do
  let _ ← Labels.packet (bytes, count, offset)
  unless isExclusiveUnsafe bytes && isExclusiveUnsafe count && isExclusiveUnsafe offset do
    throw (IO.userError "Rust retained packed bytes or a heap integer")

private unsafe def checkChange (label : String) : IO Unit := do
  let _ ← Labels.apply_change (.batch #[⟨label, 1, none⟩, ⟨label, 2, none⟩] 0)
  unless isExclusiveUnsafe label do
    throw (IO.userError "Rust retained a shared field of a variant")

private unsafe def checkSearch (index : LeanRs.Resource Labels.Index)
    (visit : UInt64 × String → IO Bool) : IO Unit := do
  for _ in [:256] do
    let _ ← Labels.index_size index
    let _ ← Labels.contains index "row"
    let _ ← (Labels.contains index "").toBaseIO
    let _ ← (Labels.search index "row" visit).toBaseIO
    let _ ← (Labels.search index "" visit).toBaseIO
    let _ ← (Labels.stream #["row", "row"] visit).toBaseIO
    let _ ← (Labels.stream #[""] visit).toBaseIO
  unless isExclusiveUnsafe index && isExclusiveUnsafe visit do
    throw (IO.userError "Rust retained the resource or visitor")

unsafe def main (args : List String) : IO Unit := do
  -- Dynamic inputs have an ordinary reference count, unlike literals.
  checkInput Labels.normalize s!"label{args.length}"
  checkInput Labels.normalize (String.ofList (List.replicate (args.length + 1) ' '))
  checkBatch s!"row{args.length}"
  checkBatch (String.ofList (List.replicate (args.length + 1) '\t'))
  let count := 2^200 + args.length
  checkPacket (ByteArray.mk #[args.length.toUInt8, 0, 255]) count (-Int.ofNat (count + 1))
  checkChange s!"change{args.length}"
  for stop in [false, true] do
    let visited ← IO.mkRef 0
    checkSearch (← Labels.build_index #["row", "row"]) fun _ => do
      visited.modify (· + 1)
      if stop then return false
      throw (IO.userError "visitor error")
    -- Both search and stream visit exactly the first valid row per iteration.
    unless (← visited.get) == 2 * 256 do throw (IO.userError "unexpected callback count")
  unless (← Labels.index_counts ()) == (2, 2) do throw (IO.userError "index leaked")
  checkInput Labels.unwind s!"panic{args.length}"
