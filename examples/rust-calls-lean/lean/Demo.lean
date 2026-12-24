module
import LeanRs
public section

@[export demo_sum_as_string]
def sumAsString (a b : UInt64) : String := toString (a + b)

@[export demo_reverse]
def reverseLabels (labels : Array (Option String)) : IO (Array (Option String)) :=
  pure labels.reverse

@[export demo_bounds]
def bounds (lo : Int8) (hi : Int16) : Except String (Int8 × Int16) :=
  if lo.toInt ≤ hi.toInt then .ok (lo, hi) else .error "reversed bounds"

@[export demo_bytes]
def appendMarker (bytes : ByteArray) : ByteArray := bytes.push 0xff

@[export demo_next_nat]
def nextNat (n : Nat) : Nat := n + 1

@[export demo_negate]
def negate (n : Int) : Int := -n

@[export demo_packet]
def packet (bytes : ByteArray) (offset : Int) : IO (ByteArray × Nat × Int) :=
  pure (bytes, bytes.size, offset + bytes.size)

structure Item where
  label : String
  quantity : Nat
  payload : Option ByteArray

rust_type Item

inductive Change where
  | clear
  | put (item : Item)
  | batch (items : Array Item) (priority : UInt8)

rust_type Change

def update (change : Change) (delta : Nat) : Change :=
  let bump := fun (item : Item) => { item with quantity := item.quantity + delta }
  match change with
  | .clear => .clear
  | .put item => .put (bump item)
  | .batch items priority => .batch (items.reverse.map bump) priority

rust_export demo_update update

def firstItem (items : Array Item) : IO (Except String Item) :=
  pure <| match items[0]? with
  | some item => .ok item
  | none => .error "empty"

rust_export demo_first firstItem

structure Sample where
  lower : Nat
  upper : Nat
  offsets : Array Int
  changes : Array (Option Change)

rust_type Sample

deriving instance BEq for Item
deriving instance BEq for Change
deriving instance BEq for Sample

-- Compare before returning Lean's own value. Inverse conversion bugs could cancel on an echo.
def checkSample (input : Sample) : Option Sample :=
  let wide : Nat := 2^200 + 17
  let expected : Sample := {
    lower := 2^63 - 1
    upper := 2^63
    offsets := #[0, -1, -2^31 - 1, -2^31, 2^31 - 1, 2^31,
                 -2^63 - 1, -2^63, 2^63 - 1, 2^63, -Int.ofNat wide, Int.ofNat wide]
    changes := #[none, some .clear, some (.put ⟨"λ", wide, some (.mk #[0, 128, 255])⟩),
      some (.batch #[⟨"empty", 0, some .empty⟩, ⟨"missing", 2^64 - 1, none⟩, ⟨"next", 2^64, none⟩] 255)]
  }
  if input == expected then some expected else none

rust_export demo_sample checkSample
