module
public meta import LeanRs.Shape
meta import LeanRs.Rust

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

private meta def dataCommands (data : Data) : CommandElabM Unit := do
  let ty := s!"_root_.{data.name}"
  let payloads := data.cases.map fun c =>
    product "_root_.Unit" (fun a b => s!"(_root_.Prod {a} {b})") (c.fields.map (·.val.wire))
  let wire := product "_root_.Unit" (fun a b => s!"(_root_.Except {a} {b})") payloads
  let mut enc := s!"def {ty}.leanRsEncode : {ty} → {wire}"
  let mut dec := s!"def {ty}.leanRsDecode : {wire} → {ty}"
  for c in data.cases, i in [:data.cases.length] do
    let names := c.fields.zipIdx.map fun (_, j) => s!"x{j}"
    let tag := branch (fun x => s!"(_root_.Except.error {x})") (fun x => s!"(_root_.Except.ok {x})")
      i data.cases.length
    let ctor := fun xs => "(" ++ " ".intercalate (s!"_root_.{c.ctor}" :: xs) ++ ")"
    let packed := List.zipWith (fun f v => f.val.encode v) c.fields names
    let unpacked := List.zipWith (fun f v => f.val.decode v) c.fields names
    enc := enc ++ s!"\n  | {ctor names} => {tag (tuple packed)}"
    dec := dec ++ s!"\n  | {tag (tuple names)} => {ctor unpacked}"
  emit enc
  emit dec

/-- Generate total conversions for a concrete Lean record or inductive type. -/
elab "rust_type " id:ident : command => do
  let name ← resolveGlobalConstNoOverload id
  let data ← checked (readData (← getEnv) name)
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
  let sig ← checked (signature (← getEnv) name info.type)
  let params := sig.args.zipIdx.map fun (a, i) => s!"(x{i} : {a.wire})"
  let args := sig.args.zipIdx.map fun (a, i) => a.decode s!"x{i}"
  let call := s!"(_root_.{name} {" ".intercalate args})"
  let result := if sig.effect then s!"_root_.IO {sig.result.wire}" else sig.result.wire
  let body := if sig.effect then s!"(do let v ← {call}; pure {sig.result.encode "v"})"
              else sig.result.encode call
  emit s!"@[export {← symbolName symbol}] def _root_.{name}.leanRsWire {" ".intercalate params} : {result} := {body}"

/-- Declare a unary Rust implementation while keeping the application types in Lean. -/
elab "rust_extern " symbol:ident fn:ident " : " type:term : command => do
  let name := (← getCurrNamespace) ++ fn.getId
  let _ ← checked (rustName name)
  let ty ← liftTermElabM do
    let ty ← Term.elabType type
    Term.synthesizeSyntheticMVarsNoPostponing
    instantiateMVars ty
  let sig ← checked (signature (← getEnv) name ty)
  let [arg] := sig.args | throwErrorAt fn "{name}: expected one owned argument"
  unless sig.effect do throwErrorAt fn "{name}: expected an IO result"
  let wire := s!"_root_.{name}.leanRsWire"
  emit s!"@[extern \"{← symbolName symbol}\"] opaque {wire} : {arg.wire} → _root_.IO {sig.result.wire}"
  let body := s!"(fun x => do let v ← {wire} {arg.encode "x"}; pure {sig.result.decode "v"})"
  let term ← checked (Parser.runParserCategory (← getEnv) `term body)
  elabCommand (← `(def $fn : $type := $(⟨term⟩)))

end LeanRs
