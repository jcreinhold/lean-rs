namespace Labels

@[extern "demo_labels_next"]
opaque next (value : UInt64) : IO UInt64

@[extern "demo_labels_normalize"]
opaque normalize (label : String) : IO String

@[extern "demo_labels_unwind"]
opaque unwind (message : String) : IO String

end Labels
