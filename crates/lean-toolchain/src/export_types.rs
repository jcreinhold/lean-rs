//! Lean types of a capability's `@[export]` declarations.
//!
//! After Lake builds a library, [`CargoLeanCapability`](crate::CargoLeanCapability)
//! runs [`READER`] in the workspace and records its answer in the capability
//! manifest. `lean-rs` compares a binding's Rust types with these recorded
//! Lean types before it hands out a safe call handle, so the manifest, not the
//! caller, states what each native symbol expects.

use std::collections::HashSet;

/// The Lean program that lists a built library's exports and their types.
///
/// It runs as `lake env lean --stdin --run - <root module> <library dir>`.
pub(crate) const READER: &str = include_str!("export_types.lean");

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

    pub(crate) fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "symbol": &self.symbol,
            "declaration": &self.declaration,
            "lean_type": &self.lean_type,
        })
    }

    /// Read one row; `Err` names the first missing or empty field.
    pub(crate) fn from_json(value: &serde_json::Value) -> Result<Self, String> {
        let field = |name: &str| {
            value
                .get(name)
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("an export type row lacks the non-empty string field `{name}`"))
        };
        Ok(Self {
            symbol: field("symbol")?,
            declaration: field("declaration")?,
            lean_type: field("lean_type")?,
        })
    }
}

/// Read a JSON array of rows, refusing a symbol that appears twice.
pub(crate) fn rows_from_json(value: &serde_json::Value) -> Result<Vec<LeanExportType>, String> {
    let rows = value
        .as_array()
        .ok_or_else(|| "the export types are not a JSON array".to_owned())?;
    let mut seen = HashSet::new();
    rows.iter()
        .map(|row| {
            let row = LeanExportType::from_json(row)?;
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
    use super::rows_from_json;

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
