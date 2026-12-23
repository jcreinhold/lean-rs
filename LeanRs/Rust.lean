module
public import LeanRs.Shape

/-! Both native entry points and checked Rust calls use the same Rust values.
Only the checked wire types are used to bind symbols. -/
public section
namespace LeanRs
open Lean

private def Primitive.rust : Primitive → String
  | .uint8 => "u8"
  | .uint16 => "u16"
  | .uint32 => "u32"
  | .uint64 => "u64"
  | .int8 => "i8"
  | .int16 => "i16"
  | .int32 => "i32"
  | .int64 => "i64"
  | .bool => "bool"
  | .char => "char"
  | .float => "f64"
  | .unit => "()"
  | .string => "String"
  | .bytes => "::lean_rs::abi::ByteArray"
  | .nat => "::lean_rs::abi::Nat"
  | .int => "::lean_rs::abi::Int"

private def Adapter.rust (d : Adapter) := "lean_types::r#" ++ d.name.getString!

private def renderType {α : Type} (named : α → String) : Shape α → String
  | .primitive p => p.rust
  | .named d => named d
  | .array a => s!"Vec<{renderType named a}>"
  | .option a => s!"Option<{renderType named a}>"
  | .prod a b => s!"({renderType named a}, {renderType named b})"
  | .except e a => s!"Result<{renderType named a}, {renderType named e}>"

def Shape.rust : Value → String := renderType Adapter.rust

def Shape.nativeRust : BoundaryType → String := renderType Empty.elim

-- Nested conversions use closures. A direct method can be passed to map as-is.
private inductive RustMap where
  | identity
  | method (path : String)
  | expr (ty : String) (body : String → String)

private def RustMap.apply (m : RustMap) (x : String) : String :=
  match m with
  | .identity => x
  | .method path => s!"{path}({x})"
  | .expr _ body => body x

private def RustMap.mapper (m : RustMap) (op := "map") : String :=
  match m with
  | .identity => ""
  | .method path => s!".{op}({path})"
  | .expr ty body => s!".{op}(|v: {ty}| {body "v"})"

private def conversion (method : String) : Value → RustMap
  | .primitive _ => .identity
  | .named d => .method s!"{d.rust}::{method}"
  | .array a =>
    match conversion method a with
    | .identity => .identity
    | f => .expr "Vec<_>" fun x => s!"{x}.into_iter(){f.mapper}.collect::<Vec<_>>()"
  | .option a =>
    match conversion method a with
    | .identity => .identity
    | f => .expr "Option<_>" fun x => s!"{x}{f.mapper}"
  | .prod a b =>
    match conversion method a, conversion method b with
    | .identity, .identity => .identity
    | f, g => .expr "(_, _)" fun x =>
      "{ let (l, r) = " ++ x ++ "; (" ++ f.apply "l" ++ ", " ++ g.apply "r" ++ ") }"
  | .except a b =>
    match conversion method a, conversion method b with
    | .identity, .identity => .identity
    | f, g => .expr "Result<_, _>" fun x => s!"{x}{f.mapper "map_err"}{g.mapper}"

def Shape.pack (v : Value) := (conversion "into_wire" v).apply

def Shape.unpack (v : Value) := (conversion "from_wire" v).apply

private def caseName (c : Case) := c.ctor.getString!.capitalize

private def nativeCtor (record : Bool) (c : Case) (values : List String) : String :=
  if record then
    let fields := List.zipWith (fun f v => s!"r#{f.name}: {v}") c.fields values
    "Self { " ++ ", ".intercalate fields ++ " }"
  else
    let args := if values.isEmpty then "" else "(" ++ ", ".intercalate values ++ ")"
    s!"Self::r#{caseName c}{args}"

private def renderData (data : Data) (wire : String) : Except String String := do
  let name := "r#" ++ (← rustName data.name)
  let mut rows := #[]
  let mut pack := #[]
  let mut unpack := #[]
  let arm (input pat body : String) :=
    if data.cases.length == 1 then s!"        let {pat} = {input};\n        {body}"
    else s!"            {pat} => {body},"
  let convert (input : String) (arms : Array String) :=
    let body := "\n".intercalate arms.toList
    if arms.size == 1 then body else s!"        match {input} " ++ "{\n" ++ body ++ "\n        }"
  unless (data.cases.map caseName).Nodup do
    throw s!"{data.name}: duplicate Rust variant names after capitalization"
  for c in data.cases, i in [:data.cases.length] do
    if data.record then
      for f in c.fields do rows := rows.push s!"pub r#{f.name}: {f.val.rust},"
    else
      let args := if c.fields.isEmpty then ""
                  else "(" ++ ", ".intercalate (c.fields.map (·.val.rust)) ++ ")"
      rows := rows.push s!"r#{caseName c}{args},"
    let names := c.fields.zipIdx.map fun (_, j) => s!"x{j}"
    let tag := branch (fun x => s!"Err({x})") (fun x => s!"Ok({x})") i data.cases.length
    let ctor := nativeCtor data.record c
    let packed := List.zipWith (fun f v => f.val.pack v) c.fields names
    let unpacked := List.zipWith (fun f v => f.val.unpack v) c.fields names
    pack := pack.push (arm "self" (ctor names) (tag (tuple packed)))
    unpack := unpack.push (arm "x" (tag (tuple names)) (ctor unpacked))
  let kind := if data.record then "struct" else "enum"
  return "\n".intercalate [
    "#[derive(Clone, Debug, PartialEq)]",
    s!"pub {kind} {name} " ++ "{", "\n".intercalate rows.toList, "}",
    s!"impl {name} " ++ "{",
    s!"    pub(super) fn into_wire(self) -> {wire} " ++ "{",
    convert "self" pack, "    }",
    s!"    pub(super) fn from_wire(x: {wire}) -> Self " ++ "{",
    convert "x" unpack, "    }", "}"]

/-- Emit each reachable definition once. Reject collisions before writing Rust. -/
def rustTypes (env : Environment) (roots : List Name) : Except String String := do
  if roots.isEmpty then return ""
  let mut pending := roots
  let mut seen : Std.TreeMap String Name := {}
  let mut defs := #[]
  while let name :: rest := pending do
    pending := rest
    let short ← rustName name
    if let some other := seen.get? short then
      unless other == name do throw s!"{name} and {other} both map to Rust type {short}"
      continue
    if ["String", "Vec", "Option", "Result", "Ok", "Err", "lean_types"].contains short then
      throw s!"{name}: reserved Rust type name {short}"
    seen := seen.insert short name
    let data ← readData env name
    for c in data.cases do
      for f in c.fields do pending := f.val.names ++ pending
    let some info := env.find? (name ++ `leanRsEncode) | throw s!"{name}: missing encoder"
    let .forallE _ _ ty _ := info.type | throw s!"{name}: malformed encoder"
    let wire ← readBoundary ty 33
    unless wire == data.wire do throw s!"{name}: incompatible encoder representation"
    defs := defs.push (← renderData data wire.nativeRust)
  return "\n".intercalate [
    "#[allow(non_snake_case, non_camel_case_types, dead_code, clippy::type_complexity)]",
    "pub mod lean_types {", "    #[allow(unused_imports)] use super::lean_types;",
    "\n".intercalate defs.toList, "}\n"]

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

private def methodSource (method : String) (sig : Signature Adapter) : String :=
  let params := sig.args.zipIdx.map fun (a, i) => s!"x{i}: {a.rust}"
  let args := sig.args.zipIdx.map fun (a, i) => a.pack s!"x{i}"
  "\n".intercalate [
    s!"    pub fn {method}(&self, {", ".intercalate params}) -> ::lean_rs::LeanResult<{sig.result.rust}> " ++ "{",
    s!"        let v = self.{method}.call({", ".intercalate args})?;",
    s!"        Ok({sig.result.unpack "v"})", "    }"]

/-- Called in the selected Lake workspace for adapted exports only. The build
passes the symbol, declaration and validated Rust method for each selected export. -/
def exportMethods (args : List String) : IO Unit := do
  let mod :: requests := args | throw (IO.userError "expected module and exports")
  let some root := (← IO.appDir).parent | throw (IO.userError "missing sysroot")
  initSearchPath root
  let env ← importModules #[{ module := mod.toName }] {}
  let mut names := []
  let mut methods := #[]
  for request in requests do
    let [symbol, decl, method] := request.splitOn ":" | throw (IO.userError "invalid export selection")
    let wire := decl.toName
    unless (`leanRsWire).isSuffixOf wire && getExportNameFor? env wire == some symbol.toName do
      throw (IO.userError s!"{decl}: expected export {symbol}")
    let sig ← IO.ofExcept (original env wire)
    names := sig.names ++ names
    methods := methods.push (methodSource method sig)
  IO.println (← IO.ofExcept (rustTypes env names))
  IO.println "impl<'lean, 'lib> Bindings<'lean, 'lib> {"
  IO.println ("\n".intercalate methods.toList)
  IO.println "}"

end LeanRs
