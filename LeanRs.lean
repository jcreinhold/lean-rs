module
public import LeanRs.RoundTrip
public meta import LeanRs.Render
meta import LeanRs.Rust
public meta import Lean.Compiler.ModPkgExt
public meta import Lean.Compiler.NameMangling

/-! Lean constructs and matches records and variants through first-order
adapters. A native resource carries opaque Rust state between calls. -/
public section
namespace LeanRs
open Lean Elab Command

/-- A shareable Rust value owned by Lean. The tag names its Rust type.
Only generated native entries construct or inspect the payload. -/
opaque Resource (tag : Type) : Type := Unit

private meta def checked {α} (x : Except String α) : CommandElabM α :=
  match x with
  | .ok a => pure a
  | .error e => throwError e

-- All interpolated identifiers come from checked constants or local counters.
private meta def emit (text : String) : CommandElabM Unit := do
  let cmd ← checked (Parser.runParserCategory (← getEnv) `command text)
  elabCommand cmd

private meta def Shape.leanType : BoundaryType → String :=
  Shape.fold Empty.elim fun name args =>
    if args.isEmpty then s!"_root_.{name}" else s!"(_root_.{name} {" ".intercalate args})"

-- Only traverse containers that hold application data.
private meta def convert (method : Name) (v : Value) (x : String) : String :=
  if v.names.isEmpty then x else
  match v with
  | .primitive _ => x
  | .named d => s!"(_root_.{d.name}.{method} {x})"
  | .array a => s!"(_root_.Array.map (fun v => {convert method a "v"}) {x})"
  | .option a => s!"(_root_.Option.map (fun v => {convert method a "v"}) {x})"
  | .prod a b =>
    s!"(_root_.Prod.map (fun l => {convert method a "l"}) (fun r => {convert method b "r"}) {x})"
  | .except a b =>
    let err := if a.names.isEmpty then x else s!"(_root_.Except.mapError (fun e => {convert method a "e"}) {x})"
    if b.names.isEmpty then err else s!"(_root_.Except.map (fun v => {convert method b "v"}) {err})"

private meta def Shape.encode := convert `leanRsEncode
private meta def Shape.decode := convert `leanRsDecode

-- Each leaf uses the corresponding law of a previously adapted type.
private meta def inverse (law : Name) (v : Value) : String :=
  if v.names.isEmpty then "_root_.LeanRs.RoundTrip.unchanged" else
  match v with
  | .primitive _ => "_root_.LeanRs.RoundTrip.unchanged"
  | .named d => s!"_root_.{d.name}.{law}"
  | .array a => s!"(_root_.LeanRs.RoundTrip.array {inverse law a})"
  | .option a => s!"(_root_.LeanRs.RoundTrip.option {inverse law a})"
  | .prod a b => s!"(_root_.LeanRs.RoundTrip.prod {inverse law a} {inverse law b})"
  | .except a b =>
    if a.names.isEmpty then s!"(_root_.LeanRs.RoundTrip.ok {inverse law b})"
    else if b.names.isEmpty then s!"(_root_.LeanRs.RoundTrip.error {inverse law a})"
    else s!"(_root_.LeanRs.RoundTrip.except {inverse law a} {inverse law b})"

-- Only the converted fields need a proof. Congruence puts their equalities
-- back under the constructor or its tagged tuple of fields.
private meta def inverseEquation (law : Name) (pattern : String) (fields : List (Field × String)) : String := Id.run do
  let mapped := fields.filter fun (f, _) => !f.val.names.isEmpty
  let mut proof := "rfl"
  if !mapped.isEmpty then
    let vars := " ".intercalate (mapped.map Prod.snd)
    proof := s!"(_root_.Eq.refl (fun {vars} => {pattern}))"
    for (f, x) in mapped do
      proof := s!"(_root_.congr {proof} ({inverse law f.val} {x}))"
  return s!"\n  | {pattern} => {proof}"

private meta def dataCommands (data : Data) : CommandElabM Unit := do
  let ty := s!"_root_.{data.name}"
  let wire := data.wire.leanType
  let mut enc := s!"def {ty}.leanRsEncode : {ty} → {wire}"
  let mut dec := s!"def {ty}.leanRsDecode : {wire} → {ty}"
  let mut left := s!"theorem {ty}.leanRsDecode_encode : " ++
    s!"_root_.Function.LeftInverse {ty}.leanRsDecode {ty}.leanRsEncode"
  let mut right := s!"theorem {ty}.leanRsEncode_decode : " ++
    s!"_root_.Function.LeftInverse {ty}.leanRsEncode {ty}.leanRsDecode"
  for c in data.cases, i in [:data.cases.length] do
    let names := c.fields.zipIdx.map fun (_, j) => s!"x{j}"
    let tag := branch (fun x => s!"(_root_.Except.error {x})") (fun x => s!"(_root_.Except.ok {x})")
      i data.cases.length
    let ctor := fun xs => "(" ++ " ".intercalate (s!"_root_.{c.ctor}" :: xs) ++ ")"
    let fields := c.fields.zip names
    let packed := fields.map fun (f, x) => f.val.encode x
    let unpacked := fields.map fun (f, x) => f.val.decode x
    let input := ctor names
    let output := tag (tuple names)
    enc := enc ++ s!"\n  | {input} => {tag (tuple packed)}"
    dec := dec ++ s!"\n  | {output} => {ctor unpacked}"
    left := left ++ inverseEquation `leanRsDecode_encode input fields
    right := right ++ inverseEquation `leanRsEncode_decode output fields
  emit enc
  emit dec
  emit left
  emit right

/-- Generate total conversions for a concrete record or inductive type and
prove `leanRsDecode_encode` and `leanRsEncode_decode` on all Lean values. -/
elab "rust_type " id:ident : command => do
  let name ← resolveGlobalConstNoOverload id
  let data ← checked (readData (← getEnv) name)
  checked (checkDataNames data)
  dataCommands data

private meta def symbolName (id : Ident) : CommandElabM String := do
  let s := id.getId.toString
  unless validSymbol s do
    throwErrorAt id "invalid or reserved native symbol {s}"
  return s

/-- Export a Lean function through a generated first-order adapter. -/
elab "rust_export " symbol:ident fn:ident : command => do
  let name ← resolveGlobalConstNoOverload fn
  let _ ← checked (rustName name)
  let info ← getConstInfo name
  unless info.isDefinition && !info.isUnsafe && info.levelParams.isEmpty do
    throwErrorAt fn "{name}: expected a safe monomorphic definition"
  let sig ← checked (checkedSignature (← getEnv) name info.type)
  let params := sig.args.zipIdx.map fun (a, i) => s!"(x{i} : {a.wire.leanType})"
  let args := sig.args.zipIdx.map fun (a, i) => a.decode s!"x{i}"
  let call := s!"(_root_.{name} {" ".intercalate args})"
  let result := if sig.effect then s!"_root_.IO {sig.result.wire.leanType}" else sig.result.wire.leanType
  let body := if sig.effect then s!"(do let v ← {call}; pure {sig.result.encode "v"})"
              else sig.result.encode call
  emit s!"@[export {← symbolName symbol}] def _root_.{name}.leanRsWire {" ".intercalate params} : {result} := {body}"

-- Lean mangles each name. Lengths keep the three boundaries unambiguous
-- even when a module or namespace contains underscores.
private meta def entrySymbol (name : Name) : CommandElabM String := do
  let some pkg := (← getEnv).getModulePackage?
    | throwError "{name}: use Lake for a package identity or specify an explicit rust_extern symbol"
  let parts := [Name.mkSimple pkg, ← getMainModule, name]
  return "leanrs_" ++ String.join (parts.map fun n =>
    let s := n.mangle ""
    s!"{s.length}_{s}")

/-- Declare a Rust implementation. An optional first identifier pins the external symbol. -/
elab "rust_extern " first:ident second:(ident)? " : " type:term : command => do
  let fn := second.getD first
  let name := (← getCurrNamespace) ++ fn.getId
  let _ ← checked (rustName name)
  let symbol ← if second.isSome then symbolName first else entrySymbol name
  let ty ← liftTermElabM do
    let ty ← Term.elabType type
    Term.synthesizeSyntheticMVarsNoPostponing
    instantiateMVars ty
  let sig ← checked (checkedSignature (← getEnv) name ty)
  unless sig.effect do throwErrorAt fn "{name}: expected an IO result"
  let wire := s!"_root_.{name}.leanRsWire"
  let params := sig.args.zipIdx.map fun (_, i) => s!"x{i}"
  let args := (sig.args.zip params).map fun (a, x) => a.encode x
  let domains := " → ".intercalate (sig.args.map (·.wire.leanType))
  emit s!"@[extern \"{symbol}\"] opaque {wire} : {domains} → _root_.IO {sig.result.wire.leanType}"
  let body := s!"(fun {" ".intercalate params} => do let v ← {wire} {" ".intercalate args}; pure {sig.result.decode "v"})"
  let term ← checked (Parser.runParserCategory (← getEnv) `term body)
  elabCommand (← `(def $fn : $type := $(⟨term⟩)))

end LeanRs
