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

/-- Only these leaves have native conversions. The type of a C slot alone cannot identify one. -/
inductive Primitive where
  | uint8 | uint16 | uint32 | uint64
  | int8 | int16 | int32 | int64
  | bool | char | float | unit | string | bytes | nat | int
  deriving BEq

def Primitive.leanName : Primitive → Name
  | .uint8 => ``UInt8
  | .uint16 => ``UInt16
  | .uint32 => ``UInt32
  | .uint64 => ``UInt64
  | .int8 => ``Int8
  | .int16 => ``Int16
  | .int32 => ``Int32
  | .int64 => ``Int64
  | .bool => ``Bool
  | .char => ``Char
  | .float => ``Float
  | .unit => ``Unit
  | .string => ``String
  | .bytes => ``ByteArray
  | .nat => ``Nat
  | .int => ``Int

def Primitive.all : List Primitive :=
  [.uint8, .uint16, .uint32, .uint64, .int8, .int16, .int32, .int64,
   .bool, .char, .float, .unit, .string, .bytes, .nat, .int]

private def primitive? (name : Name) : Option Primitive :=
  Primitive.all.find? (·.leanName == name)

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

/-- Interpret the constructors in Lean argument order, including the error arm first. -/
def Shape.fold {α β : Type} (named : α → β) (app : Name → List β → β) : Shape α → β
  | .primitive p => app p.leanName []
  | .named d => named d
  | .array a => app ``Array [a.fold named app]
  | .option a => app ``Option [a.fold named app]
  | .prod a b => app ``Prod [a.fold named app, b.fold named app]
  | .except e a => app ``Except [e.fold named app, a.fold named app]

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

/-- A native slot has no application-defined names, even when used as a Value. -/
def readFirstOrder {α : Type} : Expr → Nat → Except String (Shape α) :=
  readShape fun n _ => throw s!"unsupported type {n} (use rust_type for a record or variant)"

def readBoundary := readFirstOrder (α := Empty)

private def readAdapter (env : Environment) (n : Name) (fuel : Nat) : Except String Adapter := do
  let some info := env.find? (n ++ `leanRsEncode)
    | throw s!"unsupported type {n} (use rust_type for a record or variant)"
  let .forallE _ (.const input []) output .default := info.type
    | throw s!"invalid adapter for {n}"
  unless input == n do throw s!"invalid adapter for {n}"
  let wire ← readBoundary output fuel
  return ⟨n, wire⟩

structure Field where
  name : Name
  val : Value

structure Case where
  ctor : Name
  fields : List Field

structure Data where
  name : Name
  record : Bool
  cases : List Case

def readData (env : Environment) (name : Name) : Except String Data := do
  let some (.inductInfo info) := env.find? name | throw s!"{name}: expected a structure or inductive"
  unless info.levelParams.isEmpty && info.numParams == 0 && info.numIndices == 0 &&
      info.type == .sort .one && !info.isRec && !info.isUnsafe && !info.ctors.isEmpty do
    throw s!"{name}: expected a nonrecursive, monomorphic data type in Type with at least one constructor"
  let record := isStructure env name
  let mut cases := #[]
  for ctor in info.ctors do
    let some (.ctorInfo c) := env.find? ctor | throw s!"{name}: missing constructor {ctor}"
    let mut fields := #[]
    let mut ty := c.type
    for i in [:c.numFields] do
      let .forallE field domain body .default := ty | throw s!"{ctor}: field {i+1} must be explicit"
      if domain.hasLooseBVars then throw s!"{ctor}.{field}: dependent fields are unsupported"
      let label := if record then field.toString else toString (i+1)
      let val ← (readShape (readAdapter env) domain 33).mapError (fun e => s!"{ctor}.{label}: {e}")
      fields := fields.push { name := field, val }
      ty := body
    cases := cases.push { ctor, fields := fields.toList }
  return { name, record, cases := cases.toList }

/-- Singleton payloads need no wrapper. Empty payloads use Unit. -/
def product {α : Type} (empty : α) (pair : α → α → α) : List α → α
  | [] => empty
  | [x] => x
  | x :: xs => pair x (product empty pair xs)

/-- Constructor payloads are right-nested pairs. Each case except the last uses the error arm. -/
def Data.wire (data : Data) : BoundaryType :=
  let unit : BoundaryType := .primitive .unit
  let payloads := data.cases.map fun c => product unit .prod (c.fields.map (·.val.wire))
  product unit .except payloads

/-- Each branch except the last uses the error arm of an Except. -/
def branch {α : Type} (left right : α → α) (index total : Nat) (payload : α) : α :=
  Nat.repeat right index (if index + 1 == total then payload else left payload)

structure Signature (α : Type := Adapter) where
  args : List (Shape α)
  result : Shape α
  effect : Bool

/-- Check ownership and the argument limit before classifying the parameters.
Only native exports may be nullary. A callback has its own parameter list. -/
def parameters (decl : Name) (type : Expr) (allowNullary := false) (context := "") :
    Except String (List Expr × Expr) := do
  let mut ty := type
  let mut args := #[]
  while let .forallE _ domain body bi := ty do
    let pos := s!"{context}parameter {args.size + 1}"
    if isMarkedBorrowed domain then throw s!"{decl}: expected an owned parameter at {pos}, got @&"
    unless bi == .default do throw s!"{decl}: expected explicit arguments at {pos}"
    if body.hasLooseBVars then throw s!"{decl}: dependent result or argument after {pos} is unsupported"
    if args.size == 12 then throw s!"{decl}: {pos} exceeds the limit of 12 arguments"
    args := args.push domain
    ty := body
  if !allowNullary && args.isEmpty then throw s!"{decl}: expected an explicit {context}parameter 1"
  return (args.toList, ty)

private def readSignature {α : Type} (read : Expr → Nat → Except String (Shape α))
    (allowNullary : Bool) (decl : Name) (type : Expr) : Except String (Signature α) := do
  let (domains, ty) ← parameters decl type allowNullary
  let args ← domains.zipIdx.mapM fun (domain, i) =>
    (read domain 33).mapError (fun e => s!"{decl} parameter {i+1}: {e}")
  let io := ty.isAppOfArity ``IO 1
  let result ← (read (if io then ty.appArg! else ty) (if io then 32 else 33)).mapError
    (fun e => s!"{decl} result: {e}")
  return ⟨args, result, io⟩

def signature (env : Environment) := readSignature (readShape (readAdapter env)) false

def boundarySignature := readSignature readBoundary false

/-- A native export may also be an object global or a nullary IO action.
Lean compiles exports with owned parameters even when a borrow annotation was ignored. -/
def exportSignature (decl : Name) (type : Expr) : Except String (Signature Empty) :=
  readSignature readBoundary true decl (type.replace fun e =>
    if e.isMData then some e.consumeMData else none)

/-- Both generators must use the representation determined by the constructor fields. -/
def readAdapterData (env : Environment) (name : Name) : Except String Data := do
  let data ← readData env name
  let encoder ← readAdapter env name 33
  unless encoder.wire == data.wire do throw s!"{name}: incompatible encoder representation"
  return data

def Signature.names (sig : Signature Adapter) : List Name :=
  (sig.result :: sig.args).flatMap (·.names)

def original (env : Environment) (wire : Name) : Except String (Signature Adapter) := do
  let name := wire.getPrefix
  let some info := env.find? name | throw s!"{wire}: missing original definition {name}"
  unless info.isDefinition && !info.isUnsafe && info.levelParams.isEmpty do
    throw s!"{name}: expected a safe monomorphic definition"
  let sig ← signature env name info.type
  let some bound := env.find? wire | throw s!"missing adapter {wire}"
  let actual ← boundarySignature wire bound.type
  unless sig.effect == actual.effect && sig.args.map (·.wire) == actual.args &&
      sig.result.wire == actual.result do
    throw s!"{name}: incompatible adapter signature"
  return sig

end LeanRs
