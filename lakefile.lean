import Lake
open Lake DSL System Lean

package leanRs

lean_lib LeanRs

-- All rustStatic jobs in one Lake build share this target. The table
-- expires with the build, including after a failed or cancelled job.
private abbrev Owners := Std.Mutex (Std.HashMap String String)

target rustLinkOwners : Owners := do
  return Job.pure (← Std.Mutex.new {})

private def reserve (owners : Owners) (claims : Array (String × String)) : JobM Unit := do
  owners.atomically fun ref => do
    for (key, owner) in claims do
      if let some other := (← ref.get)[key]? then
        -- A shared library and an executable can request the same interface.
        if other != owner then error s!"{owner} and {other} both define {key}"
      ref.modify (·.insert key owner)

-- Cargo promotes static libraries to a shared output name. Detect a
-- conflicting producer *before* it can overwrite the first archive.
private def staticOutput? (manifest : FilePath) (metadata : String) : Option (FilePath × String) := do
  let row ← (Json.parse metadata).toOption
  let dir ← (row.getObjValAs? String "target_directory").toOption
  let packages ← (row.getObjValAs? (Array Json) "packages").toOption
  let some pkg := packages.find? fun p =>
    (p.getObjValAs? String "manifest_path").toOption == some manifest.toString | none
  let targets ← (pkg.getObjValAs? (Array Json) "targets").toOption
  let some lib := targets.find? fun t =>
    ((t.getObjValAs? (Array String) "crate_types").toOption.getD #[]).contains "staticlib" | none
  return (dir, ← (lib.getObjValAs? String "name").toOption)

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

-- Under lake serve, dyld can resolve rustc's @rpath/libLLVM.dylib to
-- Lean's incompatible LLVM. Keep Lean's runtime and other search paths.
private def cargoEnv (sysroot file : FilePath) : IO (Array (String × Option String)) := do
  let env := #[("LEAN_SYSROOT", some sysroot.toString), ("LEAN_RS_ADAPTERS", some file.toString)]
  unless Platform.isOSX do return env
  let some path ← IO.getEnv sharedLibPathEnvVar | return env
  let keep := (SearchPath.parse path).filter (· != sysroot / "lib")
  return env.push (sharedLibPathEnvVar, if keep.isEmpty then none else some keep.toString)

/-- Compile the owned externs of this interface into the package's Rust static library. -/
module_facet rustStatic mod : FilePath := do
  let some support ← findPackageByName? `leanRs | error "missing leanRs dependency"
  let generator := support.dir / "lake" / "Generate.lean"
  let some renderer ← findModule? `LeanRs.Rust | error "missing LeanRs.Rust module"
  let owners ← (← rustLinkOwners.fetch).await
  let ready := (← mod.olean.fetch).add (← renderer.olean.fetch)
  ready.mapM fun interface => do
    let out ← captureProc' {
      cmd := (← getLean).toString
      args := #["--run", generator.toString, "--lake", mod.name.toString, interface.toString]
      env := #[("LEAN_PATH", some (← getLeanPath).toString)]
    }
    let .ok (source, symbols) := Json.parse out.stdout >>= fromJson? (α := String × Array (String × String))
      | error s!"{mod.name}: invalid lean-rs generator output"
    reserve owners (symbols.map fun (symbol, owner) => (s!"native symbol {symbol}", owner))
    -- Revalidate before every build. Preserve the timestamp if Cargo
    -- already has the exact source this interface requires.
    let file := mod.pkg.buildDir / "lean-rs" / s!"{mod.name}.rs"
    createParentDirs file
    let previous ← if ← file.pathExists then IO.FS.readFile file else pure ""
    unless previous == source do
      IO.FS.writeFile file source
    let dir ← IO.FS.realPath mod.pkg.dir
    let manifest := dir / "Cargo.toml"
    let env ← cargoEnv (← getLeanSysroot) (← IO.FS.realPath file)
    let metadata ← captureProc' {
      cmd := "cargo"
      args := #["metadata", "--locked", "--no-deps", "--format-version=1", "--manifest-path", manifest.toString]
      cwd := some dir
      env
    }
    let some (targetDir, lib) := staticOutput? manifest metadata.stdout
      | error s!"{manifest}: expected a [lib] with crate-type = [\"staticlib\"]"
    IO.FS.createDirAll targetDir
    -- Use one portable key even when the destination folds filename case.
    let output := s!"Cargo static library {lib.toLower} in {← IO.FS.realPath targetDir}"
    reserve owners #[(output, s!"{mod.pkg.prettyName}/{mod.name}")]
    let build ← rawProc {
      cmd := "cargo"
      args := #["build", "--locked", "--lib", "--manifest-path", manifest.toString,
                "--message-format=json-render-diagnostics"]
      cwd := some dir
      env
    }
    unless build.exitCode == 0 do error build.stderr
    let some archive := (build.stdout.splitOn "\n").findSome? (archive? manifest)
      | error s!"{manifest}: expected a [lib] with crate-type = [\"staticlib\"]"
    setTrace (← computeTrace archive)
    return archive
