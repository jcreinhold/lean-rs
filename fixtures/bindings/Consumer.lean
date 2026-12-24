import Labels
import Lean.Util.CollectAxioms

/-! A separate application using the example as a library. Name the wire
types independently of the generator, including the ordering of branches. -/

open Labels

abbrev ItemWire := String × Nat × Option ByteArray
abbrev ChangeWire := Except Unit (Except ItemWire (Array ItemWire × UInt8))

example (x : Item) : Item.leanRsDecode (Item.leanRsEncode x) = x :=
  Item.leanRsDecode_encode x

example (w : ItemWire) : Item.leanRsEncode (Item.leanRsDecode w) = w :=
  Item.leanRsEncode_decode w

example (x : Change) : Change.leanRsDecode (Change.leanRsEncode x) = x :=
  Change.leanRsDecode_encode x

example (w : ChangeWire) : Change.leanRsEncode (Change.leanRsDecode w) = w :=
  Change.leanRsEncode_decode w

-- Check composition across the module boundary, including one-sided maps.
structure Envelope where
  changes : Array (Option (Item × Except Change Item))
  before : Except (Item × UInt8) String
  after : Except String (UInt8 × Change)

rust_type Envelope

run_cmd
  for name in [``Item.leanRsDecode_encode, ``Item.leanRsEncode_decode,
      ``Change.leanRsDecode_encode, ``Change.leanRsEncode_decode,
      ``Envelope.leanRsDecode_encode, ``Envelope.leanRsEncode_decode] do
    for ax in ← Lean.collectAxioms name do
      unless ax == ``propext || ax == ``Quot.sound do
        throwError "{name} depends on unexpected axiom {ax}"

def main : IO Unit := do
  unless (← Labels.normalize "  CAFÉ λ  ") == "café λ" do
    throw (IO.userError "unexpected Rust result")
