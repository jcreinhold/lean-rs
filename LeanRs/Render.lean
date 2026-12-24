module
public import LeanRs.Shape

/-! Shared spelling rules for the Lean and Rust generators. Check names before
interpolating them. Both languages use the same right-nested tuple syntax. -/
public section
namespace LeanRs
open Lean

def identifier (s : String) : Bool :=
  s.toList.head?.any Char.isAlpha && s.toList.all (fun c => c.isAlphanum || c == '_')

def validSymbol (s : String) : Bool :=
  identifier s && s != "main" &&
    !["lean_", "initialize_", "meta_initialize_", "runtime_initialize_", "l_", "lp_"].any (s.startsWith ·)

def rustName (n : Name) : Except String String := do
  let .str _ s := n | throw s!"expected a simple name, got {n}"
  unless (n.toString.splitOn ".").all identifier && !["self", "Self", "super", "crate"].contains s do
    throw s!"{n}: expected simple ASCII names for Rust"
  return s

def checkedSignature (env : Environment) (decl : Name) (ty : Expr) :
    Except String (Signature Adapter) := do
  let sig ← signature env decl ty
  for n in sig.names do discard (rustName n)
  return sig

def checkDataNames (data : Data) : Except String Unit := do
  let _ ← rustName data.name
  for c in data.cases do
    let _ ← rustName c.ctor
    for f in c.fields do
      if data.record then discard (rustName f.name)
      for name in f.val.names do discard (rustName name)

def tuple (xs : List String) : String :=
  product "()" (fun a b => s!"({a}, {b})") xs

end LeanRs
