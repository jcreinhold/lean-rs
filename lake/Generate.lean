import Lean.Compiler.ModPkgExt
import LeanRs.Rust

open Lean LeanRs

private structure Tag where
  name : Name
  rust : String

private structure Visitor where
  payload : BoundaryType
  decision : BoundaryType

-- Neither borrow is part of the first-order value language. Only a
-- constructor produces a resource, and it cannot receive a scoped borrow.
private inductive Operation where
  | create (tag : Tag) (input : BoundaryType)
  | invoke (state : Option Tag) (args : List Value) (visitor : Option Visitor) (result : Value)

private structure Entry where
  decl : Name
  symbol : String
  implementation : String
  operation : Operation

private def Operation.names : Operation → List Name
  | .invoke _ args _ result => (result :: args).flatMap (·.names)
  | .create .. => []

private def Operation.tag? : Operation → Option Tag
  | .create tag _ => some tag
  | .invoke tag .. => tag

private def wireType {α : Type} (decl : Name) (part : String) (type : Expr) (fuel : Nat) :
    Except String (Shape α) :=
  (readFirstOrder type fuel).mapError fun
    | "type nesting exceeds 32" => s!"{decl}: {part} type nesting exceeds 32"
    | _ => s!"{decl}: unsupported {part} type {type}"

private def resource? (env : Environment) (decl : Name) (part : String) (type : Expr) :
    Except String (Option Tag) := do
  let .app (.const `LeanRs.Resource []) tag := type | return none
  let some owner := env.getModuleIdx? `LeanRs
    | throw s!"{decl}: {part}: import LeanRs for Resource"
  unless env.getModuleIdxFor? `LeanRs.Resource == some owner do
    throw s!"{decl}: {part}: expected LeanRs.Resource from LeanRs"
  let .const name [] := tag
    | throw s!"{decl}: {part}: expected a concrete named resource tag"
  return some ⟨name, ← (rustName name).mapError (fun e => s!"{decl}: {part}: {e}")⟩

private def ioResult (decl : Name) (part : String) (body : Expr) : Except String Expr := do
  let .app (.const ``IO []) result := body
    | throw s!"{decl}: {part}: expected an IO result, got {body}"
  return result

private def readVisitor (decl : Name) (part : String) (type : Expr) : Except String Visitor := do
  let (args, body) ← parameters decl type false s!"{part} callback "
  let [arg] := args | throw s!"{decl}: {part}: expected one callback parameter"
  let result ← ioResult decl s!"unsupported {part} callback result" body
  return ⟨← wireType decl s!"{part} callback parameter" arg 33,
          ← wireType decl s!"{part} callback result" result 32⟩

private def readOperation (env : Environment) (decl : Name) (type : Expr) (adapted : Bool) :
    Except String Operation := do
  if adapted then
    let sig ← original env decl
    unless sig.effect do throw s!"{decl}: expected an IO result"
    return .invoke none sig.args none sig.result
  let (domains, body) ← parameters decl type
  let output ← ioResult decl "result" body
  if let some tag ← resource? env decl "result" output then
    let [input] := domains | throw s!"{decl}: parameter 2: a resource constructor takes one value"
    return .create tag (← wireType decl "parameter 1" input 33)
  let mut state := none
  let mut args := #[]
  let mut visitor := none
  for domain in domains, i in [:domains.length] do
    let part := s!"parameter {i+1}"
    if let some tag ← resource? env decl part domain then
      unless i == 0 do throw s!"{decl}: {part}: a resource must be first"
      state := some tag
    else if domain.isForall then
      unless i + 1 == domains.length do throw s!"{decl}: {part}: a visitor must be last"
      visitor := some (← readVisitor decl part domain)
    else
      args := args.push (← wireType decl part domain 33)
  return .invoke state args.toList visitor (← wireType decl "result" output 32)

private def readEntry (env : Environment) (decl : Name) : IO Entry := do
  let some (.opaqueInfo info) := env.find? decl
    | throw (IO.userError s!"{decl}: expected an opaque declaration")
  unless !info.isUnsafe && info.levelParams.isEmpty do
    throw (IO.userError s!"{decl}: expected a safe, monomorphic declaration")
  let adapted := (`leanRsWire).isSuffixOf decl && env.contains decl.getPrefix
  let implementation ← IO.ofExcept (rustName (if adapted then decl.getPrefix else decl))
  let some ⟨[.standard `all symbol]⟩ := getExternAttrData? env decl
    | throw (IO.userError s!"{decl}: expected one named @[extern] symbol")
  unless validSymbol symbol do
    throw (IO.userError s!"{decl}: invalid or reserved native symbol {symbol}")
  return ⟨decl, symbol, implementation, ← IO.ofExcept (readOperation env decl info.type adapted)⟩

private def ptr := "ObjectPtr"
private def slot (v : BoundaryType) := s!"<{v.nativeRust} as ::lean_rs::LeanAbi<'static>>::CRepr"

-- Keep the native declaration, Rust handler type and decoding in the same order.
private structure Parameter where
  name : String
  native : String
  rust : String
  decode : String

private def stateParam (tag : Tag) : Parameter :=
  ⟨"state", ptr, s!"&super::r#{tag.rust}", "state.resource()?"⟩

private def valueParam (v : Value) (i : Nat) : Parameter :=
  let name := s!"arg{i}"
  ⟨name, slot v.wire, v.rust, v.unpack s!"{name}.decode::<{v.wire.nativeRust}>()?"⟩

private def visitorParam (v : Visitor) : Parameter :=
  let p := v.payload.nativeRust
  let d := v.decision.nativeRust
  ⟨"callback", ptr, s!"&dyn Fn({p}) -> Result<{d}, String>", s!"&callback.visitor::<{p}, {d}>()?"⟩

private def Entry.render (entry : Entry) : String :=
  let handler := s!"r#{entry.implementation}"
  let (params, inputs, output, call) := match entry.operation with
    | .create tag input =>
      ([s!"        arg: {slot input},"], input.nativeRust, s!"super::r#{tag.rust}", "resource::create(arg, f)")
    | .invoke state args visitor result =>
      let ps : List Parameter := state.toList.map stateParam ++ args.zipIdx.map (fun (v, i) => valueParam v i) ++
        visitor.toList.map visitorParam
      let params := ps.map fun (p : Parameter) => s!"        {p.name}: {p.native},"
      let names := tuple (ps.map Parameter.name)
      let invoke := s!"f({", ".intercalate (ps.map Parameter.decode)})"
      let body := if result.names.isEmpty then invoke else s!"{invoke}.map(|output| {result.pack "output"})"
      (params, ", ".intercalate (ps.map Parameter.rust), result.rust, s!"call({names}, |{names}| Ok({body}))")
  "\n".intercalate ([
    s!"    // SAFETY: only {entry.decl} uses this symbol here. The library reserves it at link time.",
    s!"    #[unsafe(export_name = \"{entry.symbol}\")]",
    s!"    unsafe extern \"C\" fn {handler}("] ++ params ++ [
    "    ) -> " ++ ptr ++ " {",
    s!"        type Handler = fn({inputs}) -> Result<{output}, String>;",
    s!"        let f: Handler = /* {entry.decl} */ super::{handler};",
    "        // SAFETY: the checked declaration fixes every owned slot, visitor and IO result.",
    "        // Lean calls on an attached thread and keeps its runtime live throughout.",
    "        unsafe { ::lean_rs::entry::" ++ call ++ " }",
    "    }\n"])

-- Native linkers can resolve an extern to a Lean export before searching
-- the Rust archive. Attribute entries include exports from imported modules.
private def symbols (env : Environment) (mod : ModuleIdx) (entries : Array Entry) :
    Array (String × String) := Id.run do
  let mut claims := #[]
  for name in env.header.moduleNames do
    let some idx := env.getModuleIdx? name | continue
    let origin := match env.getModulePackageByIdx? idx with
      | some pkg => s!"{pkg}/{name}"
      | none => toString name
    if idx == mod then
      for e in entries do
        claims := claims.push (e.symbol, s!"{origin} ({e.decl})")
    for (decl, symbol) in exportAttr.ext.getModuleEntries env idx do
      if validSymbol symbol.toString then
        claims := claims.push (symbol.toString, s!"Lean export {origin} ({decl})")
  return claims

def main (args : List String) : IO Unit := do
  let (lake, args) := if args.head? == some "--lake" then (true, args.drop 1) else (false, args)
  let [name, interface] := args | throw (IO.userError "expected a module name and its compiled interface")
  let mod := name.toName
  let some root := (← IO.appDir).parent | throw (IO.userError "cannot find the Lean sysroot")
  initSearchPath root
  unless (← IO.FS.realPath (← findOLean mod)) == (← IO.FS.realPath interface) do
    throw (IO.userError s!"{mod} resolved to a different compiled interface")
  let env ← importModules #[{ module := mod }] {}
  let some idx := env.getModuleIdx? mod | throw (IO.userError s!"missing {mod}")
  let some data := env.header.moduleData[idx]? | throw (IO.userError s!"missing {mod} declarations")
  let mut entries : Array Entry := #[]
  for decl in data.constNames do
    if (getExternAttrData? env decl).isNone then continue
    let entry ← readEntry env decl
    for other in entries do
      if let some tag := entry.operation.tag? then
        if let some prev := other.operation.tag? then
          if tag.name != prev.name && tag.rust == prev.rust then
            throw (IO.userError s!"{tag.name} and {prev.name} both name the same Rust resource")
      if entry.symbol == other.symbol then
        throw (IO.userError s!"{other.decl} and {decl} both define {entry.symbol}")
      if entry.implementation == other.implementation then
        throw (IO.userError s!"{other.decl} and {decl} both map to Rust function {entry.implementation}")
    entries := entries.push entry
  if entries.isEmpty then
    throw (IO.userError s!"{mod}: no @[extern] declarations in this module")
  let roots := entries.toList.flatMap fun e => e.operation.names
  let types ← if roots.isEmpty then pure "" else IO.ofExcept (rustTypes env roots)
  let source := "\n".intercalate [
    types,
    "#[allow(unsafe_code, reason = \"generated native entries for a checked Lean interface\")]",
    "#[allow(clippy::type_complexity, reason = \"wire types mirror the compiled Lean signatures\")]",
    "mod lean_rs_adapters {",
    if roots.isEmpty then "" else "    use super::lean_types;",
    "    type ObjectPtr = <::lean_rs::Obj<'static> as ::lean_rs::LeanAbi<'static>>::CRepr;",
    "\n".intercalate (entries.toList.map Entry.render),
    "}"]
  if lake then
    IO.println (toJson (source, symbols env idx entries)).compress
  else
    IO.println source
