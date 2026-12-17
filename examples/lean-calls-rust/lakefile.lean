import Lake
open Lake DSL System Lean

package demo

target adapters pkg : FilePath := do
  let some labels := pkg.findModule? `Labels | error "missing Labels module"
  let file := pkg.buildDir / "adapters.rs"
  let generator := pkg.dir / "Generate.lean"
  (← labels.olean.fetch).mapM fun interface => do
    let out ← captureProc' {
      cmd := (← getLean).toString
      args := #["--run", generator.toString, interface.toString]
      env := #[("LEAN_PATH", some pkg.leanLibDir.toString)]
    }
    -- Recheck the adapter itself before compiling unsafe Rust. Keep its
    -- timestamp stable for Cargo when it still matches the interface.
    let previous ← if ← file.pathExists then IO.FS.readFile file else pure ""
    unless previous == out.stdout do IO.FS.writeFile file out.stdout
    setTrace (← computeTrace file)
    return file

private def archive? (line : String) : Option FilePath := do
  let row ← (Json.parse line).toOption
  guard ((row.getObjValAs? String "reason").toOption == some "compiler-artifact")
  let artifact ← (row.getObjVal? "target").toOption
  guard ((artifact.getObjValAs? String "name").toOption == some "demo_labels")
  let files ← (row.getObjValAs? (Array String) "filenames").toOption
  return FilePath.mk (← files.find? (·.endsWith ".a"))

target rustLabels pkg : FilePath := do
  (← adapters.fetch).mapM fun source => do
    -- Let Cargo decide what to rebuild, including local Rust dependencies.
    let out ← rawProc {
      cmd := "cargo"
      args := #["build", "--locked", "--lib", "--message-format=json-render-diagnostics"]
      cwd := some pkg.dir
      env := #[("LEAN_SYSROOT", some (← getLeanSysroot).toString),
               ("DEMO_LABELS_ADAPTERS", some (← IO.FS.realPath source).toString)]
    }
    unless out.exitCode == 0 do error out.stderr
    let some archive := (out.stdout.splitOn "\n").findSome? archive?
      | error "Cargo did not report the demo_labels static library"
    setTrace (← computeTrace archive)
    return archive

-- Importing Labels brings the archive into any native executable.
lean_lib Labels where
  moreLinkObjs := #[rustLabels]

@[default_target]
lean_exe demo where
  root := `Main

lean_exe ownership where
  root := `Ownership
