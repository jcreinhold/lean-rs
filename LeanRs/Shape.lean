module
public import Lean.Elab.Command
public import Lean.Compiler.ExportAttr
public import Lean.Compiler.ExternAttr
public import Lean.Compiler.BorrowedAnnotation
public import Lean.Util.Path
public import Std.Data.TreeMap.Basic

/-! Read the elaborated types once for both languages. Only explicitly selected
data types have a codec. Lean's native layout never enters this description. -/
public section
namespace LeanRs
open Lean

def identifier (s : String) : Bool :=
  s.toList.head?.any Char.isAlpha && s.toList.all (fun c => c.isAlphanum || c == '_')

def validSymbol (s : String) : Bool :=
  identifier s && !s.startsWith "lean_" && !s.startsWith "initialize_" && !s.startsWith "l_" && s != "main"

def rustName (n : Name) : Except String String := do
  let .str _ s := n | throw s!"expected a simple name, got {n}"
  unless (n.toString.splitOn ".").all identifier && !["self", "Self", "super", "crate"].contains s do
    throw s!"{n}: expected simple ASCII names for Rust"
  return s

-- An associated function can be passed directly to iterator map. A container
-- conversion only needs a closure when nested inside a second container.
inductive RustMap where
  | identity
  | method (path : String)
  | expr (ty : String) (body : String → String)

def RustMap.apply (m : RustMap) (x : String) : String :=
  match m with
  | .identity => x
  | .method path => s!"{path}({x})"
  | .expr _ body => body x

private def RustMap.mapper (m : RustMap) (op := "map") : String :=
  match m with
  | .identity => ""
  | .method path => s!".{op}({path})"
  | .expr ty body => s!".{op}(|v: {ty}| {body "v"})"

/-- The native type and total conversions between it and an application value. -/
structure Value where
  wire : String
  rust : String
  names : List Name := []
  encode : String → String := id
  decode : String → String := id
  packFn : RustMap := .identity
  unpackFn : RustMap := .identity

def Value.pack (v : Value) := v.packFn.apply

def Value.unpack (v : Value) := v.unpackFn.apply

def primitive? (n : Name) : Option String :=
  match n with
  | ``UInt8 => some "u8"
  | ``UInt16 => some "u16"
  | ``UInt32 => some "u32"
  | ``UInt64 => some "u64"
  | ``Int8 => some "i8"
  | ``Int16 => some "i16"
  | ``Int32 => some "i32"
  | ``Int64 => some "i64"
  | ``Bool => some "bool"
  | ``Char => some "char"
  | ``Float => some "f64"
  | ``Unit => some "()"
  | ``String => some "String"
  | ``ByteArray | ``Nat | ``Int => some s!"::lean_rs::abi::{n}"
  | _ => none

private def unary (n : Name) (a : Value) : Value :=
  let leanMap (f : String → String) (x : String) := s!"(_root_.{n}.map (fun v => {f "v"}) {x})"
  let rustMap (f : RustMap) : RustMap :=
    if n == ``Array then
      .expr "Vec<_>" fun x => s!"{x}.into_iter(){f.mapper}.collect::<Vec<_>>()"
    else .expr "Option<_>" fun x => s!"{x}{f.mapper}"
  let v : Value := {
    wire := s!"(_root_.{n} {a.wire})"
    rust := if n == ``Array then s!"Vec<{a.rust}>" else s!"Option<{a.rust}>" }
  if a.names.isEmpty then v else
    { v with
      names := a.names, encode := leanMap a.encode, decode := leanMap a.decode,
      packFn := rustMap a.packFn, unpackFn := rustMap a.unpackFn }

private def binary (n : Name) (a b : Value) : Value :=
  let leanMap (f g : String → String) (x : String) :=
    if n == ``Prod then s!"(_root_.Prod.map (fun l => {f "l"}) (fun r => {g "r"}) {x})"
    else
      let err := if a.names.isEmpty then x else s!"(_root_.Except.mapError (fun e => {f "e"}) {x})"
      if b.names.isEmpty then err else s!"(_root_.Except.map (fun v => {g "v"}) {err})"
  let rustMap (f g : RustMap) : RustMap :=
    if n == ``Prod then
      .expr "(_, _)" fun x => "{ let (l, r) = " ++ x ++ "; (" ++ f.apply "l" ++ ", " ++ g.apply "r" ++ ") }"
    else .expr "Result<_, _>" fun x => s!"{x}{f.mapper "map_err"}{g.mapper}"
  let v : Value := {
    wire := s!"(_root_.{n} {a.wire} {b.wire})"
    rust := if n == ``Prod then s!"({a.rust}, {b.rust})" else s!"Result<{b.rust}, {a.rust}>" }
  let names := a.names ++ b.names
  if names.isEmpty then v else
    { v with
      names, encode := leanMap a.encode b.encode, decode := leanMap a.decode b.decode,
      packFn := rustMap a.packFn b.packFn, unpackFn := rustMap a.unpackFn b.unpackFn }

/-- The wire reader accepts only the closed, first-order vocabulary. -/
def value (env : Environment) (type : Expr) (allowData := true) : Nat → Except String Value
  | 0 => throw "type nesting exceeds 32"
  | fuel + 1 => do
    match type with
    | .const n [] =>
      if let some rust := primitive? n then return { wire := s!"_root_.{n}", rust }
      if allowData then
        if let some info := env.find? (n ++ `leanRsEncode) then
          let .forallE _ (.const input []) output .default := info.type
            | throw s!"invalid adapter for {n}"
          unless input == n do throw s!"invalid adapter for {n}"
          let wire ← value env output false fuel
          let rust := "lean_types::r#" ++ (← rustName n)
          return { wire with
            rust, names := [n],
            encode := fun x => s!"(_root_.{n}.leanRsEncode {x})"
            decode := fun x => s!"(_root_.{n}.leanRsDecode {x})"
            packFn := .method s!"{rust}::into_wire"
            unpackFn := .method s!"{rust}::from_wire" }
      throw s!"unsupported type {type} (use rust_type for a record or variant)"
    | .app (.const n _) a =>
      unless n == ``Array || n == ``Option do throw s!"unsupported type {type}"
      return unary n (← value env a allowData fuel)
    | .app (.app (.const n _) a) b =>
      unless n == ``Prod || n == ``Except do throw s!"unsupported type {type}"
      return binary n (← value env a allowData fuel) (← value env b allowData fuel)
    | _ => throw s!"unsupported type {type}"

structure Field where
  name : String
  val : Value

structure Case where
  ctor : Name
  fields : List Field

structure Data where
  name : Name
  record : Bool
  cases : List Case

def readData (env : Environment) (name : Name) : Except String Data := do
  let _ ← rustName name
  let some (.inductInfo info) := env.find? name | throw s!"{name}: expected a structure or inductive"
  unless info.levelParams.isEmpty && info.numParams == 0 && info.numIndices == 0 &&
      info.type == .sort .one && !info.isRec && !info.isUnsafe && !info.ctors.isEmpty do
    throw s!"{name}: expected a nonrecursive, monomorphic data type in Type with at least one constructor"
  let record := isStructure env name
  let mut cases := #[]
  for ctor in info.ctors do
    let _ ← rustName ctor
    let some (.ctorInfo c) := env.find? ctor | throw s!"{name}: missing constructor {ctor}"
    let mut fields := #[]
    let mut ty := c.type
    for i in [:c.numFields] do
      let .forallE field domain body .default := ty | throw s!"{ctor}: field {i+1} must be explicit"
      if domain.hasLooseBVars then throw s!"{ctor}.{field}: dependent fields are unsupported"
      let label ← if record then rustName field else pure (toString (i+1))
      let val ← (value env domain true 33).mapError (fun e => s!"{ctor}.{label}: {e}")
      fields := fields.push { name := label, val }
      ty := body
    cases := cases.push { ctor, fields := fields.toList }
  return { name, record, cases := cases.toList }

/-- Singleton payloads need no wrapper. Empty payloads use Unit. -/
def product (empty : String) (pair : String → String → String) : List String → String
  | [] => empty
  | [x] => x
  | x :: xs => pair x (product empty pair xs)

def tuple (xs : List String) : String :=
  product "()" (fun a b => s!"({a}, {b})") xs

/-- Each branch except the last uses the error arm of an Except. -/
def branch (left right : String → String) (index total : Nat) (payload : String) : String :=
  Nat.repeat right index (if index + 1 == total then payload else left payload)

structure Signature where
  args : List Value
  result : Value
  effect : Bool

def signature (env : Environment) (decl : Name) (type : Expr) : Except String Signature := do
  let mut ty := type
  let mut args := #[]
  while let .forallE _ domain body bi := ty do
    if isMarkedBorrowed domain then throw s!"{decl}: expected an owned parameter"
    unless bi == .default && !body.hasLooseBVars do
      throw s!"{decl}: expected explicit, nondependent arguments"
    args := args.push (← (value env domain true 33).mapError (fun e => s!"{decl} argument: {e}"))
    ty := body
  let io := ty.isAppOfArity ``IO 1
  let result ← (value env (if io then ty.appArg! else ty) true (if io then 32 else 33)).mapError
    (fun e => s!"{decl} result: {e}")
  unless 0 < args.size && args.size ≤ 12 do throw s!"{decl}: expected 1 to 12 arguments"
  return ⟨args.toList, result, io⟩

end LeanRs
