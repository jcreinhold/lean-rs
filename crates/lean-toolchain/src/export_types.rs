//! Lean types of a capability's `@[export]` declarations.
//!
//! After Lake builds a library, [`CargoLeanCapability`](crate::CargoLeanCapability)
//! runs [`READER`] in the workspace and records its answer in the capability
//! manifest. `lean-rs` compares a binding's Rust types with these recorded
//! Lean types before it hands out a safe call handle, so the manifest, not the
//! caller, states what each native symbol expects.

use std::collections::HashSet;

mod binding;
mod mapping;

use binding::Binding;

enum Constructor {
    Scalar(&'static str),
    Object(&'static str),
    Unary(fn(&str) -> String),
    Binary(fn(&str, &str) -> String),
}

impl Constructor {
    const fn arity(&self) -> usize {
        match self {
            Self::Scalar(_) | Self::Object(_) => 0,
            Self::Unary(_) => 1,
            Self::Binary(_) => 2,
        }
    }
}

fn render(name: &str, args: &[String]) -> Result<String, String> {
    match (mapping::constructor(name), args) {
        (Some(Constructor::Scalar(s) | Constructor::Object(s)), []) => Ok(s.into()),
        (Some(Constructor::Unary(f)), [a]) => Ok(f(a)),
        (Some(Constructor::Binary(f)), [a, b]) => Ok(f(a, b)),
        _ => Err(format!("unsupported Lean type `{name}` with {} arguments", args.len())),
    }
}

pub(crate) struct RustSignature {
    pub(crate) args: Vec<String>,
    pub(crate) result: String,
    pub(crate) io: bool,
}

/// The Lean program that lists a built library's exports and their types.
///
/// Cargo follows the source link when packaging, so even a standalone
/// library without a Lake dependency on `LeanRs` uses the same shape reader.
pub(crate) const READER: &str = concat!(include_str!("Shape.lean"), "\n", include_str!("export_types.lean"));

/// One `@[export]` declaration and its Lean type, as the build recorded it.
///
/// The type is rendered from the declaration's elaborated type: constants,
/// applications with bracketed arguments, and non-dependent arrows, such as
/// `Array (Prod String UInt64) → IO Unit`. Other forms render as `?(…)`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeanExportType {
    symbol: String,
    declaration: String,
    lean_type: String,
    pub(crate) rust_adapter: bool,
    binding: Option<Binding>,
}

impl LeanExportType {
    /// The C symbol the `@[export]` attribute names.
    #[must_use]
    pub fn symbol(&self) -> &str {
        &self.symbol
    }

    /// The declaration's Lean type, rendered as described on [`LeanExportType`].
    #[must_use]
    pub fn lean_type(&self) -> &str {
        &self.lean_type
    }

    pub(crate) fn declaration(&self) -> &str {
        &self.declaration
    }

    pub(crate) fn to_json(&self) -> serde_json::Value {
        let mut row = serde_json::json!({
            "symbol": &self.symbol,
            "declaration": &self.declaration,
            "lean_type": &self.lean_type,
        });
        if let Some(fields) = row.as_object_mut() {
            if self.rust_adapter {
                fields.insert("rust_adapter".into(), true.into());
            }
            if let Some(binding) = &self.binding {
                fields.insert("binding".into(), serde_json::json!(binding));
            }
        }
        row
    }

    /// Rows with a binding must validate as such. Only its absence selects the legacy grammar.
    pub(crate) fn from_json(value: &serde_json::Value) -> Result<Self, String> {
        let field = |name: &str| {
            value
                .get(name)
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("an export type row lacks the non-empty string field `{name}`"))
        };
        let symbol = field("symbol")?;
        let declaration = field("declaration")?;
        let lean_type = field("lean_type")?;
        let binding = value
            .get("binding")
            .map(|json| Binding::read(json, &lean_type))
            .transpose()
            .map_err(|why| format!("{declaration} ({symbol}): invalid binding: {why}"))?;
        let rust_adapter = match value.get("rust_adapter") {
            None => false,
            Some(serde_json::Value::Bool(marker)) => *marker,
            Some(_) => return Err(format!("{declaration}: invalid rust_adapter marker")),
        };
        Ok(Self {
            symbol,
            declaration,
            lean_type,
            rust_adapter,
            binding,
        })
    }
}

/// Read a JSON array of rows, refusing a symbol that appears twice.
pub(crate) fn rows_from_json(value: &serde_json::Value) -> Result<Vec<LeanExportType>, String> {
    let rows = value
        .as_array()
        .ok_or_else(|| "the export types are not a JSON array".to_owned())?;
    let structured = rows.iter().any(|row| row.get("binding").is_some());
    let mut seen = HashSet::new();
    rows.iter()
        .map(|row| {
            let row = LeanExportType::from_json(row)?;
            if structured && row.binding.is_none() {
                return Err(format!("missing binding metadata for {}", row.symbol()));
            }
            if seen.insert(row.symbol.clone()) {
                Ok(row)
            } else {
                Err(format!("the export types name the symbol `{}` twice", row.symbol))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{READER, rows_from_json};

    /// Runs the reader as Lake runs it, on a module the discovered `lean`
    /// compiles. The reader keeps the safe export and skips the `unsafe` one,
    /// whose type does not state all its rules.
    #[test]
    fn the_reader_skips_unsafe_exports() -> Result<(), String> {
        use std::io::Write as _;
        use std::process::{Command, Stdio};

        let options = crate::DiscoverOptions {
            allow_lake_env: false,
            ..crate::DiscoverOptions::default()
        };
        let lean = crate::discover_toolchain(&options)
            .map_err(|error| error.to_string())?
            .lean_binary
            .ok_or("the Lean prefix has no bin/lean")?;
        let dir = crate::test_dir::temp_dir("export-types-reader")?;
        let source = "@[export probe_safe_add] def safeAdd (a b : UInt64) : UInt64 := a + b\n\
                      @[export probe_unsafe_add] unsafe def unsafeAdd (a b : UInt64) : UInt64 := a + b\n";
        std::fs::write(dir.path().join("Probe.lean"), source).map_err(|error| error.to_string())?;
        let compiled = Command::new(&lean)
            .args(["-o", "Probe.olean", "Probe.lean"])
            .current_dir(dir.path())
            .env_remove("LEAN_PATH")
            .output()
            .map_err(|error| error.to_string())?;
        if !compiled.status.success() {
            return Err(format!(
                "lean did not compile the probe: {}",
                String::from_utf8_lossy(&compiled.stderr)
            ));
        }
        let mut reader = Command::new(&lean)
            .args(["--stdin", "--run", "-", "Probe"])
            .arg(dir.path())
            .env("LEAN_PATH", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        reader
            .stdin
            .take()
            .ok_or("the reader has no stdin")?
            .write_all(READER.as_bytes())
            .map_err(|error| error.to_string())?;
        let output = reader.wait_with_output().map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "the reader failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let value = serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
        let rows = rows_from_json(&value)?;
        let rows: Vec<_> = rows
            .iter()
            .map(|row| (row.symbol(), row.declaration.as_str(), row.lean_type()))
            .collect();
        assert_eq!(rows, [("probe_safe_add", "safeAdd", "UInt64 → UInt64 → UInt64")]);
        Ok(())
    }

    #[test]
    fn rows_round_trip_through_json() -> Result<(), String> {
        let value = serde_json::json!([
            {"symbol": "f", "declaration": "Pkg.f", "lean_type": "UInt64 → UInt64"},
            {"symbol": "g", "declaration": "Pkg.g", "lean_type": "IO Unit"},
        ]);
        let rows = rows_from_json(&value)?;
        let [first, second] = rows.as_slice() else {
            return Err(format!("expected two rows, read {rows:?}"));
        };
        assert_eq!((first.symbol(), first.lean_type()), ("f", "UInt64 → UInt64"));
        assert_eq!((second.symbol(), second.lean_type()), ("g", "IO Unit"));
        let again = serde_json::Value::Array(rows.iter().map(super::LeanExportType::to_json).collect());
        assert_eq!(again, value);
        Ok(())
    }

    #[test]
    fn structured_rows_never_fall_back_to_a_valid_display_type() -> Result<(), String> {
        use serde_json::json;

        let value = json!({"name":"UInt64", "args":[]});
        let row = json!({
            "symbol":"probe", "declaration":"Probe.f", "lean_type":"UInt64 → IO UInt64",
            "binding":{
                "version":1, "module":"Probe", "direction":"rust_to_lean",
                "signature":{
                    "kind":"call", "args":[{"type":value, "ownership":"owned"}], "effect":"io", "result":value
                }
            }
        });
        let parsed = super::LeanExportType::from_json(&row)?;
        assert_eq!(parsed.to_json(), row);
        assert_eq!(parsed.rust_signature()?.args, ["u64"]);
        for (pointer, replacement) in [
            ("/binding", json!(null)),
            ("/binding/version", json!(2)),
            ("/binding/module", json!("")),
            ("/binding/direction", json!("lean_to_rust")),
            ("/binding/signature/kind", json!("future")),
            ("/binding/signature/effect", json!("pure")),
            ("/binding/signature/effect", json!("async")),
            ("/binding/signature/args/0/ownership", json!("borrowed")),
            ("/binding/signature/args/0/type/name", json!("Int64")),
            ("/binding/signature/result/name", json!("Array")),
            ("/binding/signature/result/name", json!("Unknown")),
            ("/binding/signature/result", json!(["UInt64", []])),
        ] {
            let mut bad = row.clone();
            *bad.pointer_mut(pointer).ok_or("invalid test pointer")? = replacement;
            let Err(error) = super::LeanExportType::from_json(&bad) else {
                return Err(format!("accepted malformed field {pointer}"));
            };
            assert!(error.contains("Probe.f (probe)"), "{error}");
        }
        let old = json!({"symbol":"old", "declaration":"Probe.old", "lean_type":"String"});
        assert!(rows_from_json(&json!([row, old])).is_err_and(|e| e.contains("missing binding")));
        Ok(())
    }

    #[test]
    fn a_repeated_symbol_or_a_missing_field_is_refused() {
        let repeated = serde_json::json!([
            {"symbol": "f", "declaration": "A.f", "lean_type": "Unit"},
            {"symbol": "f", "declaration": "B.f", "lean_type": "Unit"},
        ]);
        assert!(rows_from_json(&repeated).is_err_and(|error| error.contains("twice")));
        let missing = serde_json::json!([{"symbol": "f", "declaration": "A.f"}]);
        assert!(rows_from_json(&missing).is_err_and(|error| error.contains("lean_type")));
        assert!(rows_from_json(&serde_json::json!({})).is_err());
    }
}
