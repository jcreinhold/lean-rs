/-! ABI category: unboxed fixed-width scalars and boxed primitive scalars.
    Each `_identity` export round-trips one ABI type. Arithmetic exports cover
    the case where Rust must marshal arguments and inspect the returned value. -/

namespace LeanRsFixture.Scalars

/-! ## Fixed-width unsigned integers (unboxed at the C boundary). -/

@[export lean_rs_fixture_u8_identity]
def u8Identity (x : UInt8) : UInt8 := x

@[export lean_rs_fixture_u16_identity]
def u16Identity (x : UInt16) : UInt16 := x

@[export lean_rs_fixture_u32_identity]
def u32Identity (x : UInt32) : UInt32 := x

@[export lean_rs_fixture_u64_identity]
def u64Identity (x : UInt64) : UInt64 := x

@[export lean_rs_fixture_usize_identity]
def usizeIdentity (x : USize) : USize := x

/-- Exercises argument marshaling for two unboxed `UInt32` parameters. -/
@[export lean_rs_fixture_u32_add]
def u32Add (a b : UInt32) : UInt32 := a + b

/-- Exercises wider-than-pointer return on 32-bit targets. -/
@[export lean_rs_fixture_u64_mul]
def u64Mul (a b : UInt64) : UInt64 := a * b

/-! ## Fixed-width signed integers (unboxed at the C boundary).

Lean's C code takes and returns `IntN` in the unsigned slot `uintN_t`. -/

/-- The bits of `x` as a `UInt32`. The C compiler may widen the `uint8_t` argument without
    masking it, so `-1` returns `0xFF` only if the caller zero-extended the argument. -/
@[export lean_rs_fixture_i8_bits]
def i8Bits (x : Int8) : UInt32 := x.toUInt8.toUInt32

/-- The bits of `x` as a `UInt32`; `-1` returns `0xFFFF`, as for `i8Bits`. -/
@[export lean_rs_fixture_i16_bits]
def i16Bits (x : Int16) : UInt32 := x.toUInt16.toUInt32

@[export lean_rs_fixture_i8_neg]
def i8Neg (x : Int8) : Int8 := -x

@[export lean_rs_fixture_i16_neg]
def i16Neg (x : Int16) : Int16 := -x

@[export lean_rs_fixture_i32_neg]
def i32Neg (x : Int32) : Int32 := -x

@[export lean_rs_fixture_i64_neg]
def i64Neg (x : Int64) : Int64 := -x

@[export lean_rs_fixture_isize_neg]
def isizeNeg (x : ISize) : ISize := -x

/-! ## Narrow signed integers in boxed positions.

In an `Array`, `Option` or `Prod`, Lean boxes `Int8` and `Int16` with `lean_box` of the
`uint8_t` or `uint16_t` value, so a negative one is a small boxed scalar. -/

@[export lean_rs_fixture_i8_array_neg]
def i8ArrayNeg (xs : Array Int8) : Array Int8 := xs.map (- ·)

@[export lean_rs_fixture_i16_option_neg]
def i16OptionNeg (x : Option Int16) : Option Int16 := x.map (- ·)

@[export lean_rs_fixture_i8_i16_pair_neg]
def i8I16PairNeg (p : Int8 × Int16) : Int8 × Int16 := (-p.1, -p.2)

/-! ## `Nat` and `Int` — boxed via `lean_object*`, but small values fit a tagged scalar. -/

@[export lean_rs_fixture_nat_identity]
def natIdentity (n : Nat) : Nat := n

/-- Returns `n+1`; small inputs stay in the tagged-scalar encoding, large ones force a bignum. -/
@[export lean_rs_fixture_nat_succ]
def natSucc (n : Nat) : Nat := n + 1

@[export lean_rs_fixture_int_identity]
def intIdentity (n : Int) : Int := n

@[export lean_rs_fixture_int_neg]
def intNeg (n : Int) : Int := -n

/-! ## `Bool`, `Unit`, `Char`, `Float`. -/

/-- `Bool` is a two-constructor inductive; both constructors are boxed as `lean_box(0)`/`lean_box(1)`. -/
@[export lean_rs_fixture_bool_not]
def boolNot (b : Bool) : Bool := !b

/-- `Unit` is `lean_box(0)`. -/
@[export lean_rs_fixture_unit_id]
def unitId (u : Unit) : Unit := u

/-- `Char` is an unboxed `uint32_t` carrying a Unicode scalar value. -/
@[export lean_rs_fixture_char_identity]
def charIdentity (c : Char) : Char := c

/-- `Float` is an unboxed C `double`. -/
@[export lean_rs_fixture_float_identity]
def floatIdentity (x : Float) : Float := x

@[export lean_rs_fixture_float_add]
def floatAdd (a b : Float) : Float := a + b

end LeanRsFixture.Scalars
