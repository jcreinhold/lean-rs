import LeanRs.Rust

open Lean LeanRs

-- Never erase a borrow annotation or infer a Lean type from a native slot.
private structure Tag where
  name : Name
  rust : String

private inductive Operation where
  | unary (result : BoundaryType) (adapter : Option (Value × Value))
  | create (tag : Tag)
  | visit (tag : Tag) (payload decision result : BoundaryType)

private structure Entry where
  decl : Name
  symbol : String
  implementation : String
  argument : BoundaryType
  operation : Operation

private def Operation.names : Operation → List Name
  | .unary _ (some (input, result)) => input.names ++ result.names
  | _ => []

private def Operation.tag? : Operation → Option Tag
  | .create tag | .visit tag .. => some tag
  | _ => none

private def wireType (decl : Name) (part : String) (type : Expr) (fuel : Nat) :
    IO BoundaryType := do
  match readBoundary type fuel with
  | .ok v => return v
  | .error "type nesting exceeds 32" => throw (IO.userError s!"{decl}: {part} type nesting exceeds 32")
  | .error _ => throw (IO.userError s!"{decl}: unsupported {part} type {type}")

private def resource? (env : Environment) (decl : Name) (type : Expr) : IO (Option Tag) := do
  let .app (.const `LeanRs.Resource []) tag := type | return none
  let some owner := env.getModuleIdx? `LeanRs
    | throw (IO.userError s!"{decl}: import LeanRs for Resource")
  unless env.getModuleIdxFor? `LeanRs.Resource == some owner do
    throw (IO.userError s!"{decl}: expected LeanRs.Resource from LeanRs")
  let .const name [] := tag
    | throw (IO.userError s!"{decl}: expected a concrete named resource tag")
  return some ⟨name, ← IO.ofExcept (rustName name)⟩

private def owned (decl : Name) (type : Expr) : IO (Expr × Expr) := do
  let .forallE _ domain body .default := type
    | throw (IO.userError s!"{decl}: expected an explicit parameter, got {type}")
  if isMarkedBorrowed domain then
    throw (IO.userError s!"{decl}: expected an owned parameter, got @&")
  if body.hasLooseBVars then
    throw (IO.userError s!"{decl}: dependent result is unsupported: {body}")
  return (domain, body)

private def ioResult (decl : Name) (body : Expr) : IO Expr := do
  let .app (.const ``IO []) result := body
    | throw (IO.userError s!"{decl}: expected an IO result, got {body}")
  return result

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
  let (domain, body) ← owned decl info.type
  if let some tag ← resource? env decl domain then
    let (input, rest) ← owned decl body
    let (visitor, output) ← owned decl rest
    let (hit, response) ← owned decl visitor
    let arg ← wireType decl "parameter" input 33
    let payload ← wireType decl "callback parameter" hit 33
    let decision ← wireType decl "callback result" (← ioResult decl response) 32
    let result ← wireType decl "result" (← ioResult decl output) 32
    return ⟨decl, symbol, implementation, arg, .visit tag payload decision result⟩
  let result ← ioResult decl body
  let arg ← wireType decl "parameter" domain 33
  if let some tag ← resource? env decl result then
    return ⟨decl, symbol, implementation, arg, .create tag⟩
  let payload ← wireType decl "result" result 32
  if adapted then
    let sig ← IO.ofExcept (original env decl)
    let [input] := sig.args | throw (IO.userError s!"{decl}: expected one argument")
    return ⟨decl, symbol, implementation, arg, .unary payload (some (input, sig.result))⟩
  return ⟨decl, symbol, implementation, arg, .unary payload none⟩

private def Entry.render (entry : Entry) : String :=
  let handler := s!"r#{entry.implementation}"
  let ptr := "*mut ::lean_rs_sys::lean_object"
  let argument := entry.argument.nativeRust
  let arg := s!"        arg: <{argument} as ::lean_rs::LeanAbi<'static>>::CRepr,"
  let bind := fun (ty : String) => [
    s!"        type Handler = {ty};",
    s!"        let f: Handler = /* {entry.decl} */ super::{handler};"]
  let (params, code, call) := match entry.operation with
    | .unary result adapter =>
      let wire := s!"fn({argument}) -> Result<{result.nativeRust}, String>"
      let (signature, unpacked, packed) := match adapter with
        | none => (wire, "input", "output")
        | some (input, output) =>
          (s!"fn({input.rust}) -> Result<{output.rust}, String>", input.unpack "input", output.pack "output")
      let code := [s!"        let implementation: {wire} = |input| " ++ "{"] ++
        (bind signature).map ("    " ++ ·) ++ [
        s!"            let output = f({unpacked})?;",
        s!"            Ok({packed})",
        "        };"]
      ([arg], code, "io(arg, implementation)")
    | .create tag =>
      let signature := s!"fn({argument}) -> Result<super::r#{tag.rust}, String>"
      ([arg], bind signature, "resource::create(arg, f)")
    | .visit tag payload decision result =>
      let visitor := s!"&dyn Fn({payload.nativeRust}) -> Result<{decision.nativeRust}, String>"
      let signature := s!"fn(&super::r#{tag.rust}, {argument}, {visitor}) -> Result<{result.nativeRust}, String>"
      ([s!"        state: {ptr},", arg, s!"        callback: {ptr},"], bind signature,
        "resource::visit(state, arg, callback, f)")
  "\n".intercalate ([
    s!"    // SAFETY: only {entry.decl} uses this symbol here. The library reserves it at link time.",
    s!"    #[unsafe(export_name = \"{entry.symbol}\")]",
    s!"    unsafe extern \"C\" fn {handler}("] ++ params ++ [
    "    ) -> " ++ ptr ++ " {"] ++ code ++ [
    "        // SAFETY: Lean supplies the checked owned arguments on its initialized thread.",
    "        unsafe { ::lean_rs::entry::" ++ call ++ " }",
    "    }\n"])

def main (args : List String) : IO Unit := do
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
  unless roots.isEmpty do IO.println (← IO.ofExcept (rustTypes env roots))
  IO.println "#[allow(unsafe_code, reason = \"generated native entries for a checked Lean interface\")]"
  IO.println "#[allow(clippy::type_complexity, reason = \"wire types mirror the compiled Lean signatures\")]"
  IO.println "mod lean_rs_adapters {"
  unless roots.isEmpty do IO.println "    use super::lean_types;"
  IO.println ("\n".intercalate (entries.toList.map Entry.render))
  IO.println "}"
