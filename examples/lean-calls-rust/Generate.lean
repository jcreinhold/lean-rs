import Lean.Compiler.BorrowedAnnotation
import Lean.Compiler.ExternAttr
import Lean.Util.Path

open Lean

-- Pair selected Lean declarations with ordinary functions in src/labels.rs.
private def bindings : List (Name × String) :=
  [(`Labels.next, "next"), (`Labels.normalize, "normalize"), (`Labels.unwind, "unwind")]

private inductive Value where
  | uint64
  | string

private def Value.rust : Value → String
  | .uint64 => "u64"
  | .string => "String"

private def Value.slot : Value → String
  | .uint64 => "u64"
  | .string => "*mut lean_rs_sys::lean_object"

private def value (decl : Name) (part : String) (type : Expr) : IO Value := do
  match type with
  | .const ``UInt64 [] => return .uint64
  | .const ``String [] => return .string
  | _ => throw (IO.userError s!"{decl}: expected UInt64 or String for {part}, got {type}")

-- Only owned unary functions returning IO are supported. Never erase a
-- borrow annotation or infer a Lean type from the width of its native slot.
private structure Entry where
  decl : Name
  symbol : String
  implementation : String
  argument : Value
  result : Value

private def readEntry (env : Environment) (decl : Name) (implementation : String) : IO Entry := do
  let some (.opaqueInfo info) := env.find? decl
    | throw (IO.userError s!"{decl}: expected an opaque declaration")
  unless env.getModuleIdxFor? decl == env.getModuleIdx? `Labels && !info.isUnsafe &&
      info.levelParams.isEmpty do
    throw (IO.userError s!"{decl}: expected a safe, monomorphic declaration in Labels")
  let some ⟨[.standard `all symbol]⟩ := getExternAttrData? env decl
    | throw (IO.userError s!"{decl}: expected @[extern \"demo_labels_…\"]")
  unless symbol.startsWith "demo_labels_" && symbol.toList.all (fun c => c.isAlphanum || c == '_') do
    throw (IO.userError s!"{decl}: invalid native symbol {symbol}, expected demo_labels_…")
  let .forallE _ domain body .default := info.type
    | throw (IO.userError s!"{decl}: expected one explicit parameter, got {info.type}")
  if isMarkedBorrowed domain then
    throw (IO.userError s!"{decl}: expected an owned parameter, got @&")
  if body.hasLooseBVars then
    throw (IO.userError s!"{decl}: dependent result is unsupported: {body}")
  let .app (.const ``IO []) result := body
    | throw (IO.userError s!"{decl}: expected an IO result, got {body}")
  return ⟨decl, symbol, implementation, ← value decl "parameter" domain, ← value decl "result" result⟩

private def Entry.render (entry : Entry) : String :=
  let signature := s!"fn({entry.argument.rust}) -> Result<{entry.result.rust}, String>"
  "\n".intercalate [
    s!"// SAFETY: {entry.decl} uses this unique symbol in the demo_labels_ namespace.",
    "#[unsafe(no_mangle)]",
    s!"unsafe extern \"C\" fn {entry.symbol}(arg: {entry.argument.slot}) -> *mut lean_rs_sys::lean_object " ++ "{",
    s!"    /* {entry.decl} */ let implementation: {signature} = crate::labels::{entry.implementation};",
    "    // SAFETY: Lean supplies the checked owned argument on its initialized thread.",
    "    unsafe { lean_rs::entry::io(arg, implementation) }",
    "}\n"]

def main (args : List String) : IO Unit := do
  let [interface] := args | throw (IO.userError "expected the compiled Labels interface")
  let some root := (← IO.appDir).parent | throw (IO.userError "cannot find the Lean sysroot")
  initSearchPath root
  unless (← IO.FS.realPath (← findOLean `Labels)) == (← IO.FS.realPath interface) do
    throw (IO.userError "Labels resolved to a different compiled interface")
  let env ← importModules #[{ module := `Labels }] {}
  let some idx := env.getModuleIdx? `Labels | throw (IO.userError "missing Labels")
  let some data := env.header.moduleData[idx]? | throw (IO.userError "missing Labels declarations")
  let mut entries := #[]
  for (decl, implementation) in bindings do
    let entry ← readEntry env decl implementation
    if entries.any (fun e : Entry => e.decl == decl) then
      throw (IO.userError s!"{decl} selected twice")
    -- Even an unselected extern could call our symbol with a different ABI.
    for name in data.constNames do
      if name != decl && getExternNameFor env `c name == some entry.symbol then
        throw (IO.userError s!"{decl} and {name} both define {entry.symbol}")
    entries := entries.push entry
  IO.print ("\n".intercalate (entries.toList.map Entry.render))
