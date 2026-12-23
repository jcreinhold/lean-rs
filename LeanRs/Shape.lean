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

/-- Only these leaves have native conversions. The type of a C slot alone cannot identify one. -/
inductive Primitive where
  | uint8 | uint16 | uint32 | uint64
  | int8 | int16 | int32 | int64
  | bool | char | float | unit | string | bytes | nat | int
  deriving BEq

private def primitive? : Name → Option Primitive
  | ``UInt8 => some .uint8
  | ``UInt16 => some .uint16
  | ``UInt32 => some .uint32
  | ``UInt64 => some .uint64
  | ``Int8 => some .int8
  | ``Int16 => some .int16
  | ``Int32 => some .int32
  | ``Int64 => some .int64
  | ``Bool => some .bool
  | ``Char => some .char
  | ``Float => some .float
  | ``Unit => some .unit
  | ``String => some .string
  | ``ByteArray => some .bytes
  | ``Nat => some .nat
  | ``Int => some .int
  | _ => none

/-- Both sides have the same containers. An application can also name an adapted type.
At the native boundary the payload of `named` is empty, so that case is impossible. -/
inductive Shape (α : Type) where
  | primitive (p : Primitive)
  | named (data : α)
  | array (element : Shape α)
  | option (element : Shape α)
  | prod (first second : Shape α)
  | except (error result : Shape α)
  deriving BEq

abbrev BoundaryType := Shape Empty

structure Adapter where
  name : Name
  wire : BoundaryType

abbrev Value := Shape Adapter

def Shape.wire : Value → BoundaryType
  | .primitive p => .primitive p
  | .named d => d.wire
  | .array a => .array a.wire
  | .option a => .option a.wire
  | .prod a b => .prod a.wire b.wire
  | .except a b => .except a.wire b.wire

def Shape.names : Value → List Name
  | .primitive _ => []
  | .named d => [d.name]
  | .array a | .option a => a.names
  | .prod a b | .except a b => a.names ++ b.names

private def readShape {α : Type} (adapter : Name → Nat → Except String α)
    (type : Expr) : Nat → Except String (Shape α)
  | 0 => throw "type nesting exceeds 32"
  | fuel + 1 => do
    match type with
    | .const n [] =>
      if let some p := primitive? n then return .primitive p
      return .named (← adapter n fuel)
    | .app (.const ``Array _) a => return .array (← readShape adapter a fuel)
    | .app (.const ``Option _) a => return .option (← readShape adapter a fuel)
    | .app (.app (.const ``Prod _) a) b =>
      return .prod (← readShape adapter a fuel) (← readShape adapter b fuel)
    | .app (.app (.const ``Except _) a) b =>
      return .except (← readShape adapter a fuel) (← readShape adapter b fuel)
    | _ => throw s!"unsupported type {type}"

def readBoundary : Expr → Nat → Except String BoundaryType :=
  readShape fun n _ => throw s!"unsupported type {n} (use rust_type for a record or variant)"

private def readAdapter (env : Environment) (n : Name) (fuel : Nat) : Except String Adapter := do
  let some info := env.find? (n ++ `leanRsEncode)
    | throw s!"unsupported type {n} (use rust_type for a record or variant)"
  let .forallE _ (.const input []) output .default := info.type
    | throw s!"invalid adapter for {n}"
  unless input == n do throw s!"invalid adapter for {n}"
  let wire ← readBoundary output fuel
  let _ ← rustName n
  return ⟨n, wire⟩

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
      let val ← (readShape (readAdapter env) domain 33).mapError (fun e => s!"{ctor}.{label}: {e}")
      fields := fields.push { name := label, val }
      ty := body
    cases := cases.push { ctor, fields := fields.toList }
  return { name, record, cases := cases.toList }

/-- Singleton payloads need no wrapper. Empty payloads use Unit. -/
private def product {α : Type} (empty : α) (pair : α → α → α) : List α → α
  | [] => empty
  | [x] => x
  | x :: xs => pair x (product empty pair xs)

/-- Constructor payloads are right-nested pairs. Each case except the last uses the error arm. -/
def Data.wire (data : Data) : BoundaryType :=
  let unit : BoundaryType := .primitive .unit
  let payloads := data.cases.map fun c => product unit .prod (c.fields.map (·.val.wire))
  product unit .except payloads

def tuple (xs : List String) : String :=
  product "()" (fun a b => s!"({a}, {b})") xs

/-- Each branch except the last uses the error arm of an Except. -/
def branch (left right : String → String) (index total : Nat) (payload : String) : String :=
  Nat.repeat right index (if index + 1 == total then payload else left payload)

structure Signature (α : Type := Adapter) where
  args : List (Shape α)
  result : Shape α
  effect : Bool

private def readSignature {α : Type} (read : Expr → Nat → Except String (Shape α))
    (decl : Name) (type : Expr) : Except String (Signature α) := do
  let mut ty := type
  let mut args := #[]
  while let .forallE _ domain body bi := ty do
    if isMarkedBorrowed domain then throw s!"{decl}: expected an owned parameter"
    unless bi == .default && !body.hasLooseBVars do
      throw s!"{decl}: expected explicit, nondependent arguments"
    args := args.push (← (read domain 33).mapError (fun e => s!"{decl} argument: {e}"))
    ty := body
  let io := ty.isAppOfArity ``IO 1
  let result ← (read (if io then ty.appArg! else ty) (if io then 32 else 33)).mapError
    (fun e => s!"{decl} result: {e}")
  unless 0 < args.size && args.size ≤ 12 do throw s!"{decl}: expected 1 to 12 arguments"
  return ⟨args.toList, result, io⟩

def signature (env : Environment) := readSignature (readShape (readAdapter env))

def boundarySignature := readSignature readBoundary

end LeanRs
