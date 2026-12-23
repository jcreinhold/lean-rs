module
public import LeanRs
public section

structure Packet where
  small : UInt8 × UInt16 × UInt32 × UInt64
  signed : Int8 × Int16 × Int32 × Int64
  misc : Bool × Char × Float × Unit × String
  large : ByteArray × Nat × Int

rust_type Packet

inductive Message where
  | clear
  | batch (packets : Array Packet)

rust_type Message

def send (_value : UInt64) : IO Nat := pure 0
rust_export contract_send send

def echo (xs : Except (Option Packet) (Array Message)) : IO (Except (Option Packet) (Array Message)) :=
  pure xs
rust_export contract_echo echo

-- This direct export has no generated method from Lean to mask Cargo mapping errors.
@[export contract_split]
def split (code : Int8) (packed : ByteArray) : IO (Except Int8 (Array UInt8)) :=
  pure (if code < 0 then .error code else .ok packed.data)

@[export contract_other]
def other (xs : List Nat) : List Nat := xs
