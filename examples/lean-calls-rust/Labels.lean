import LeanRs

namespace Labels

@[extern "demo_labels_next"]
opaque next (value : UInt64) : IO UInt64

@[extern "demo_labels_normalize"]
opaque normalize (label : String) : IO String

-- Preserve missing labels. An empty label returns its row ID as data.
@[extern "demo_labels_normalize_batch"]
opaque normalize_batch (rows : Array (UInt64 × Option String)) :
    IO (Except UInt64 (Array (UInt64 × Option String)))

@[extern "demo_labels_unwind"]
opaque unwind (message : String) : IO String

@[extern "demo_labels_reverse_bytes"]
opaque reverse_bytes (bytes : ByteArray) : IO ByteArray

@[extern "demo_labels_next_nat"]
opaque next_nat (n : Nat) : IO Nat

@[extern "demo_labels_negate"]
opaque negate (n : Int) : IO Int

@[extern "demo_labels_packet"]
opaque packet (input : ByteArray × Nat × Int) : IO (ByteArray × Nat × Int)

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

rust_extern demo_labels_check check_item : Item → IO (Except String Item)
rust_extern demo_labels_check_row check_row : Item → UInt64 → IO (Except UInt64 Item)
rust_extern demo_labels_apply apply_change : Change → IO Change

structure Sample where
  lower : Nat
  upper : Nat
  offsets : Array Int
  changes : Array (Option Change)

rust_type Sample
rust_extern demo_labels_sample check_sample : Sample → IO (Option Sample)

-- The tag names the Rust type. Only Rust builds the sorted index.
structure Index where

@[extern "demo_labels_build_index"]
opaque build_index (labels : Array String) : IO (LeanRs.Resource Index)

@[extern "demo_labels_search"]
opaque search (index : LeanRs.Resource Index) (query : String)
    (visit : UInt64 × String → IO Bool) : IO UInt64

@[extern "demo_labels_index_size"]
opaque index_size (index : LeanRs.Resource Index) : IO UInt64

@[extern "demo_labels_contains"]
opaque contains (index : LeanRs.Resource Index) (query : String) : IO Bool

@[extern "demo_labels_stream"]
opaque stream (labels : Array String) (visit : UInt64 × String → IO Bool) : IO UInt64

@[extern "demo_labels_index_counts"]
opaque index_counts (_ : Unit) : IO (UInt64 × UInt64)

end Labels
