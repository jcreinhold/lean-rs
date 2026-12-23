/-
List the `@[export]` declarations a built Lean library defines, with their Lean types.

`lean-toolchain` prepends LeanRs.Shape and runs this file as `lake env lean --stdin --run - <root module> <library dir>`
after Lake builds a capability. It imports the root module, keeps the modules whose `.olean`
lies under the library's build directory, which drops dependency packages, and prints one JSON
array of export rows with an additive, versioned binding description. When the root imports LeanRs, wrap the
rows so the builder also loads that package before running the root initializer.

An `unsafe` export gets no row. Its type does not state all the rules a caller must keep, so
a type check cannot make a call to it safe: Rust reaches it only through an unchecked binding.

A type renders as constants, applications and non-dependent arrows, for example
`Array (Prod String UInt64) → IO Unit`. Any other form renders as `?(<expr>)`, which no Rust
type names, so a binding to it fails its type check.

Metadata is dropped, including a `@&` mark. Lean refuses `@&` on an `@[export]` parameter, and
under `compiler.ignoreBorrowAnnotation` it keeps the mark in the type but compiles the
parameter as owned, so the mark never describes the native symbol.
-/
open Lean LeanRs

private def valueJson : BoundaryType → Json :=
  Shape.fold Empty.elim fun name args =>
    Json.mkObj [("name", toJson name.toString), ("args", toJson args)]

-- Keep unsupported declarations inspectable. Only selecting one for generation fails.
private def binding (mod decl : Name) (type : Expr) : Json :=
  let signature := match exportSignature decl type with
    | .error reason => Json.mkObj [("kind", toJson "unsupported"), ("reason", toJson reason)]
    | .ok sig =>
      let args := sig.args.map fun a =>
        Json.mkObj [("ownership", toJson "owned"), ("type", valueJson a)]
      Json.mkObj [("kind", toJson "call"), ("args", toJson args),
        ("effect", toJson (if sig.effect then "io" else "pure")), ("result", valueJson sig.result)]
  Json.mkObj [("version", toJson 1), ("module", toJson mod.toString),
    ("direction", toJson "rust_to_lean"), ("signature", signature)]

/-- Render `e`, adding brackets when it is not atomic and `atom` asks for an atom. -/
partial def render (e : Expr) (atom : Bool) : String :=
  match e with
  | .mdata _ body => render body atom
  | .forallE _ domain body info =>
    if info == .default && !body.hasLooseBVars then
      paren s!"{render domain domain.consumeMData.isForall} → {render body false}"
    else
      unsupported
  | _ =>
    match e.getAppFn with
    | .const name _ =>
      let args := e.getAppArgs
      if args.isEmpty then name.toString
      else paren (" ".intercalate (name.toString :: args.toList.map (render · true)))
    | _ => unsupported
where
  paren (s : String) : String := if atom then s!"({s})" else s
  unsupported : String := s!"?({e})"

def main (args : List String) : IO UInt32 := do
  let [root, libraryDir] := args
    | IO.eprintln "usage: lean --stdin --run - <root module> <library dir>"; return 2
  -- The running `lean` names its own prefix; `findSysroot` would ask the `lean` on PATH.
  let some sysroot := (← IO.appDir).parent
    | IO.eprintln "cannot find the prefix of the running lean"; return 2
  initSearchPath sysroot
  let env ← importModules #[{ module := root.toName }] {} (trustLevel := 1024)
  let libraryDir := (← IO.FS.realPath libraryDir).toString ++ System.FilePath.pathSeparator.toString
  let usesAdapters := (env.getModuleIdx? `LeanRs).isSome && (env.getModuleIdx? `LeanRs.Shape).isSome
  let mut rows : Array Json := #[]
  for h : i in [0:env.header.moduleNames.size] do
    let module := env.header.moduleNames[i]
    let olean ← IO.FS.realPath (← findOLean module)
    unless olean.toString.startsWith libraryDir do continue
    let some data := env.header.moduleData[i]? | continue
    for name in data.constNames do
      let some symbol := getExportNameFor? env name | continue
      let some info := env.find? name | continue
      if info.isUnsafe then continue
      let adapter := usesAdapters && (`leanRsWire).isSuffixOf name && env.contains name.getPrefix
      rows := rows.push <| Json.mkObj <| [
        ("symbol", toJson symbol.toString),
        ("declaration", toJson name.toString),
        ("binding", binding module name info.type),
        ("lean_type", toJson (render info.type false))] ++
        (if adapter then [("rust_adapter", toJson true)] else [])
  let output := if usesAdapters then Json.mkObj [("lean_rs_exports", .arr rows)] else .arr rows
  IO.println output.compress
  return 0
