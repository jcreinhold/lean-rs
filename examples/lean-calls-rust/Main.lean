import Labels

private def expectError (action : IO α) : IO String := do
  match ← action.toBaseIO with
  | .error (.userError message) => return message
  | .error err => throw err
  | .ok _ => throw (IO.userError "expected an IO error")

def main : IO Unit := do
  unless (← Labels.next 41) == 42 do throw (IO.userError "unexpected scalar")
  unless (← expectError (Labels.next 0xffffffffffffffff)) == "counter overflow" do
    throw (IO.userError "unexpected overflow error")
  for input in ["", "  "] do
    unless (← expectError (Labels.normalize input)) == "empty label" do
      throw (IO.userError "unexpected label error")
  let label ← Labels.normalize "  CAFÉ λ  "
  unless label == "café λ" do throw (IO.userError "unexpected Unicode label")
  let failure ← expectError (Labels.unwind ("probe" ++ String.ofList (List.replicate 2048 'λ')))
  unless failure.contains "CallbackPanic" && failure.contains "probe" && failure.utf8ByteSize ≤ 4096 do
    throw (IO.userError "unexpected panic message")
  for i in [:1000] do
    let input := s!"A\x00Β{i}"
    unless (← Labels.normalize input) == s!"a\x00β{i}" && input.startsWith "A" do
      throw (IO.userError "lost a label or its embedded NUL")
  IO.println s!"{label} — recovered from a Rust error and a panic"
