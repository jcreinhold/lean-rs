import Lake
open Lake DSL System Lean

package leanRs

lean_lib LeanRs

-- Match the package Cargo built, even when another dependency also
-- produced a static library or the root has a custom [lib] name.
private def archive? (manifest : FilePath) (line : String) : Option FilePath := do
  let row ← (Json.parse line).toOption
  guard ((row.getObjValAs? String "reason").toOption == some "compiler-artifact")
  guard ((row.getObjValAs? String "manifest_path").toOption == some manifest.toString)
  let artifact ← (row.getObjVal? "target").toOption
  let types ← (artifact.getObjValAs? (Array String) "crate_types").toOption
  guard (types.contains "staticlib")
  let files ← (row.getObjValAs? (Array String) "filenames").toOption
  return FilePath.mk (← files.find? (·.endsWith ".a"))

/-- Compile the owned externs of this interface into the package's Rust static library. -/
module_facet rustStatic mod : FilePath := do
  let some support ← findPackageByName? `leanRs | error "missing leanRs dependency"
  let generator := support.dir / "lake" / "Generate.lean"
  let some renderer ← findModule? `LeanRs.Rust | error "missing LeanRs.Rust module"
  let ready := (← mod.olean.fetch).add (← renderer.olean.fetch)
  ready.mapM fun interface => do
    let out ← captureProc' {
      cmd := (← getLean).toString
      args := #["--run", generator.toString, mod.name.toString, interface.toString]
      env := #[("LEAN_PATH", some (← getLeanPath).toString)]
    }
    -- Revalidate before every build. Preserve the timestamp if Cargo
    -- already has the exact source this interface requires.
    let file := mod.pkg.buildDir / "lean-rs" / s!"{mod.name}.rs"
    createParentDirs file
    let previous ← if ← file.pathExists then IO.FS.readFile file else pure ""
    unless previous == out.stdout do
      IO.FS.writeFile file out.stdout
    let dir ← IO.FS.realPath mod.pkg.dir
    let manifest := dir / "Cargo.toml"
    let build ← rawProc {
      cmd := "cargo"
      args := #["build", "--locked", "--lib", "--manifest-path", manifest.toString,
                "--message-format=json-render-diagnostics"]
      cwd := some dir
      env := #[("LEAN_SYSROOT", some (← getLeanSysroot).toString),
               ("LEAN_RS_ADAPTERS", some (← IO.FS.realPath file).toString)]
    }
    unless build.exitCode == 0 do error build.stderr
    let some archive := (build.stdout.splitOn "\n").findSome? (archive? manifest)
      | error s!"{manifest}: expected a [lib] with crate-type = [\"staticlib\"]"
    setTrace (← computeTrace archive)
    return archive
