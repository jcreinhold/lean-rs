import Labels

deriving instance BEq for Labels.Item
deriving instance BEq for Labels.Change
deriving instance BEq for Labels.Sample

private def checkConversions : IO Unit := do
  let wide : Nat := 2^200 + 17
  let expected : Labels.Sample := {
    lower := 2^63 - 1
    upper := 2^63
    offsets := #[0, -1, -2^31 - 1, -2^31, 2^31 - 1, 2^31,
                 -2^63 - 1, -2^63, 2^63 - 1, 2^63, -Int.ofNat wide, Int.ofNat wide]
    changes := #[none, some .clear, some (.put ⟨"λ", wide, some (.mk #[0, 128, 255])⟩),
      some (.batch #[⟨"empty", 0, some .empty⟩, ⟨"missing", 2^64 - 1, none⟩, ⟨"next", 2^64, none⟩] 255)]
  }
  let some actual ← Labels.check_sample expected | throw (IO.userError "Rust rejected the Lean sample")
  unless actual == expected do throw (IO.userError "wrong sample from Rust")
  let wrong := { expected with changes := expected.changes.set! 2 (some .clear) }
  unless (← Labels.check_sample wrong).isNone do throw (IO.userError "Rust accepted clear instead of put")

private def expectError (action : IO α) : IO String := do
  match ← action.toBaseIO with
  | .error (.userError message) => return message
  | .error err => throw err
  | .ok _ => throw (IO.userError "expected an IO error")

def main : IO Unit := do
  checkConversions
  unless (← Labels.next 41) == 42 do throw (IO.userError "unexpected scalar")
  unless (← expectError (Labels.next 0xffffffffffffffff)) == "counter overflow" do
    throw (IO.userError "unexpected overflow error")
  for input in ["", "  "] do
    unless (← expectError (Labels.normalize input)) == "empty label" do
      throw (IO.userError "unexpected label error")
  let label ← Labels.normalize "  CAFÉ λ  "
  unless label == "café λ" do throw (IO.userError "unexpected Unicode label")
  let rows : Array (UInt64 × Option String) := #[(7, some "  CAFÉ λ  "), (8, none), (9, some " Rust ")]
  let .ok normalized ← Labels.normalize_batch rows | throw (IO.userError "unexpected invalid row")
  unless normalized == #[(7, some "café λ"), (8, none), (9, some "rust")] do
    throw (IO.userError "lost a row or an optional label")
  let .error id ← Labels.normalize_batch (rows.push (42, some "  "))
    | throw (IO.userError "expected a row error as data")
  unless id == 42 do throw (IO.userError "wrong invalid row")
  let bytes := ByteArray.mk #[0, 128, 255]
  unless (← Labels.reverse_bytes bytes).data == #[255, 128, 0] do
    throw (IO.userError "packed bytes changed")
  unless (← Labels.reverse_bytes ByteArray.empty).isEmpty do
    throw (IO.userError "expected empty bytes")
  let wide : Nat := 2^200 + 17
  for n in [0, 2^63 - 1, 2^63, 2^64 - 1, wide] do
    unless (← Labels.next_nat n) == n + 1 do throw (IO.userError "incorrect successor")
  let offset := -Int.ofNat wide
  for n in [0, -2^31, 2^31, -2^63, 2^63, offset, -offset] do
    unless (← Labels.negate n) == -n do throw (IO.userError "incorrect negation")
  let (payload, count, total) ← Labels.packet (bytes, wide, offset)
  unless payload.data == bytes.data && count == wide && total == 0 do
    throw (IO.userError "nested packet changed")
  let first : Labels.Item := ⟨"λ", wide, some bytes⟩
  let last : Labels.Item := ⟨"end", 0, none⟩
  let .ok checked ← Labels.check_item { first with label := "  Λ  " }
    | throw (IO.userError "rejected valid item")
  unless checked.label == "λ" && checked.quantity == wide do
    throw (IO.userError "wrong normalized item")
  let .error "empty label" ← Labels.check_item { first with label := "" }
    | throw (IO.userError "lost validation error")
  let rowId : UInt64 := 0x100000007
  let .ok item ← Labels.check_row { first with label := "  Λ  " } rowId
    | throw (IO.userError "rejected valid row")
  unless item == first do throw (IO.userError "wrong normalized row")
  let .error invalid ← Labels.check_row { first with label := " " } rowId
    | throw (IO.userError "expected an invalid row ID")
  unless invalid == rowId do throw (IO.userError "lost the row ID")
  let .clear ← Labels.apply_change .clear | throw (IO.userError "lost nullary case")
  let .put row ← Labels.apply_change (.put first) | throw (IO.userError "lost put case")
  unless row.label == "λ" && row.quantity == wide + 1 && row.payload.map (·.data) == some bytes.data do
    throw (IO.userError "wrong updated item")
  let .batch #[a, b] 255 ← Labels.apply_change (.batch #[first, last] 255)
    | throw (IO.userError "wrong batch case")
  unless a.label == "end" && a.quantity == 1 && a.payload.isNone && b.quantity == wide + 1 do
    throw (IO.userError "wrong batch fields")
  let failure ← expectError (Labels.unwind ("probe" ++ String.ofList (List.replicate 2048 'λ')))
  unless failure.contains "CallbackPanic" && failure.contains "probe" && failure.utf8ByteSize ≤ 4096 do
    throw (IO.userError "unexpected panic message")
  for i in [:1000] do
    let input := s!"A\x00Β{i}"
    unless (← Labels.normalize input) == s!"a\x00β{i}" && input.startsWith "A" do
      throw (IO.userError "lost a label or its embedded NUL")
  IO.println s!"{label} — recovered from a Rust error and a panic"
