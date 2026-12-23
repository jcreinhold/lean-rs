import Contract

rust_extern contract_receive receive : UInt64 → IO Nat
rust_extern contract_relay relay :
  Except (Option Packet) (Array Message) → IO (Except (Option Packet) (Array Message))

@[extern "contract_classify"]
opaque classify (arg : Int8 × ByteArray) : IO (Except Int8 (Array UInt8))
