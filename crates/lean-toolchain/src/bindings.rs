//! Generate safe calls from the same export types the loader checks.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use crate::{BuiltLeanCapability, CapabilityManifest, LeanExportType, LinkDiagnostics};

impl BuiltLeanCapability {
    /// Write a Rust module to `OUT_DIR/<module>.rs` for the selected
    /// `(export symbol, Rust method)` pairs. Include it inside a module.
    /// Its `Bindings::bind(&capability)` resolves each checked export once.
    ///
    /// Names must be ASCII identifiers. Methods take owned first-order
    /// arguments and return `LeanResult<T>`. An outer Lean `IO` is decoded by
    /// the call, while `Except E T` remains a `Result<T, E>` value.
    /// For `rust_export` declarations, the Lean package generates the
    /// corresponding structs and enums in the module's `lean_types`.
    ///
    /// # Errors
    ///
    /// Fails for a stale or invalid build, an empty selection, missing,
    /// duplicate or invalid names, unsupported types, or an unavailable
    /// Cargo output directory.
    pub fn generate_bindings(&self, module: &str, exports: &[(&str, &str)]) -> Result<(), LinkDiagnostics> {
        let error = |reason: String| LinkDiagnostics::LakeOutputUnresolved {
            project_root: self.project_root().to_owned(),
            target_name: self.target_name().to_owned(),
            reason,
        };
        if !rust_identifier(module) {
            return Err(error(format!("invalid Rust module name {module:?}")));
        }
        let out = std::env::var_os("OUT_DIR").ok_or_else(|| error("Cargo did not set OUT_DIR".into()))?;
        let path = PathBuf::from(out).join(format!("{module}.rs"));
        let manifest = CapabilityManifest::read(self.manifest_path()).map_err(|check| error(check.message().into()))?;
        if manifest.primary_dylib != self.dylib_path()
            || manifest.package != self.package()
            || manifest.module != self.module()
            || manifest.lean_header_sha256.as_deref() != Some(crate::LEAN_HEADER_DIGEST)
        {
            return Err(error(format!(
                "manifest {} does not match this build",
                self.manifest_path().display()
            )));
        }
        manifest
            .check_dylib_digests()
            .map_err(|check| error(check.message().into()))?;
        let (mut source, adapters) = bindings(&manifest.export_types, exports).map_err(error)?;
        if !adapters.is_empty() {
            source.push_str(&self.workspace().adapter_methods(self.module(), &adapters)?);
        }
        std::fs::write(&path, source).map_err(|err| error(format!("could not write {} ({err})", path.display())))
    }
}

fn identifier(name: &str) -> bool {
    matches!(name.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z' | b'_', ..])
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn rust_identifier(name: &str) -> bool {
    const KEYWORDS: &str = "_ as break const continue crate else enum extern false fn for if impl in let loop match \
        mod move mut pub ref return self Self static struct super trait true type unsafe use where while async await \
        dyn abstract become box do final gen macro override priv try typeof unsized virtual yield";
    identifier(name) && !KEYWORDS.split_ascii_whitespace().any(|word| word == name)
}

fn bindings(rows: &[LeanExportType], exports: &[(&str, &str)]) -> Result<(String, Vec<String>), String> {
    if exports.is_empty() {
        return Err("select at least one Lean export".into());
    }
    let mut symbols = HashSet::new();
    let mut methods = BTreeMap::new();
    for &(symbol, method) in exports {
        if !identifier(symbol) || !symbols.insert(symbol) {
            return Err(format!("invalid or duplicate Lean export symbol {symbol:?}"));
        }
        if !rust_identifier(method) || method == "bind" || methods.contains_key(method) {
            return Err(format!("invalid or duplicate Rust method {method:?} for {symbol:?}"));
        }
        let row = rows
            .iter()
            .find(|row| row.symbol() == symbol)
            .ok_or_else(|| format!("no checked Lean type for export {symbol:?}"))?;
        let signature = signature(row.lean_type()).map_err(|why| {
            let declaration = row.declaration();
            format!(
                "cannot bind {declaration} ({symbol}) of type `{}`: {why}",
                row.lean_type()
            )
        })?;
        methods.insert(method, (row, signature));
    }

    let mut source = String::from(
        "#[allow(clippy::type_complexity, reason = \"checked handles carry the full Lean signature\")]\n\
         pub struct Bindings<'lean, 'lib> {\n",
    );
    for (method, (_, sig)) in &methods {
        let args = sig.args.join(", ");
        let comma = if sig.args.len() == 1 { "," } else { "" };
        let decoder = if sig.io {
            format!("::lean_rs::LeanIo<{}>", sig.result)
        } else {
            sig.result.clone()
        };
        let _ = writeln!(
            source,
            "    {method}: ::lean_rs::LeanExported<'lean, 'lib, ({args}{comma}), {decoder}>,"
        );
    }
    source.push_str("}\nimpl<'lean, 'lib> Bindings<'lean, 'lib> {\n");
    source.push_str("    pub fn bind(cap: &'lib ::lean_rs::LeanCapability<'lean>)\n");
    source.push_str("        -> ::std::result::Result<Self, ::lean_rs::LeanCheckedExportError> {\n        Ok(Self {\n");
    for (method, (row, _)) in &methods {
        let symbol = row.symbol();
        let _ = writeln!(source, "            {method}: cap.exported({symbol:?})?,");
    }
    source.push_str("        })\n    }\n");
    let mut adapters = Vec::new();
    for (method, (row, sig)) in &methods {
        // Only the method surface changes. The handle above always checks
        // the actual first-order export, including its IO convention.
        let decl = row.declaration();
        if row.rust_adapter {
            if !decl.split('.').all(identifier) {
                return Err(format!("invalid adapter name {decl:?}"));
            }
            adapters.push(format!("{}:{decl}:{method}", row.symbol()));
            continue;
        }
        let _ = write!(source, "    pub fn {method}(&self");
        for (i, ty) in sig.args.iter().enumerate() {
            let _ = write!(source, ", arg{i}: {ty}");
        }
        let _ = writeln!(source, ") -> ::lean_rs::LeanResult<{}> {{", sig.result);
        let args = (0..sig.args.len()).map(|i| format!("arg{i}")).collect::<Vec<_>>();
        let _ = writeln!(source, "        self.{method}.call({})\n    }}", args.join(", "));
    }
    source.push_str("}\n");
    Ok((source, adapters))
}

struct Signature {
    args: Vec<String>,
    result: String,
    io: bool,
}

fn signature(mut ty: &str) -> Result<Signature, String> {
    let mut args = Vec::new();
    while let Some((arg, tail)) = ty.split_once(" → ") {
        if args.len() == 12 {
            return Err("checked calls take at most 12 arguments".into());
        }
        args.push(value(arg, false).map_err(|why| format!("argument `{arg}`: {why}"))?);
        ty = tail;
    }
    if args.is_empty() && scalar(ty).is_some() {
        return Err("checked calls cannot read a scalar global".into());
    }
    let payload = ty.strip_prefix("IO ");
    let result = value(payload.unwrap_or(ty), payload.is_some()).map_err(|why| format!("result `{ty}`: {why}"))?;
    Ok(Signature {
        args,
        result,
        io: payload.is_some(),
    })
}

fn scalar(name: &str) -> Option<&'static str> {
    Some(match name {
        "UInt8" => "u8",
        "UInt16" => "u16",
        "UInt32" => "u32",
        "UInt64" => "u64",
        "Int8" => "i8",
        "Int16" => "i16",
        "Int32" => "i32",
        "Int64" => "i64",
        "Bool" => "bool",
        "Char" => "char",
        "Float" => "f64",
        _ => return None,
    })
}

fn value(mut ty: &str, nested: bool) -> Result<String, String> {
    let rust = read_value(&mut ty, u8::from(nested))?;
    if !ty.is_empty() {
        return Err(format!("unexpected suffix {ty:?}"));
    }
    Ok(rust)
}

// In export_types.lean only an application used as an argument has
// parentheses. Accept exactly that spelling, including inside IO.
fn read_value(input: &mut &str, depth: u8) -> Result<String, String> {
    if depth > 32 {
        return Err("type nesting exceeds 32".into());
    }
    let wrapped = input.starts_with('(');
    let text = input.strip_prefix('(').unwrap_or(input);
    let (head, tail) = text.split_at(text.find([' ', ')']).unwrap_or(text.len()));
    *input = tail;
    let application = matches!(head, "Array" | "Option" | "Prod" | "Except");
    if wrapped != (application && depth > 0) {
        return Err(format!("invalid parentheses around `{head}`"));
    }
    let mut arg = || {
        *input = input
            .strip_prefix(' ')
            .ok_or_else(|| format!("missing argument to `{head}`"))?;
        read_value(input, depth.saturating_add(1))
    };
    let rust = match head {
        "Unit" => "()".into(),
        "String" => "::std::string::String".into(),
        "ByteArray" | "Nat" | "Int" => format!("::lean_rs::abi::{head}"),
        "Array" => format!("::std::vec::Vec<{}>", arg()?),
        "Option" => format!("::std::option::Option<{}>", arg()?),
        "Prod" => format!("({}, {})", arg()?, arg()?),
        "Except" => {
            let error = arg()?;
            format!("::std::result::Result<{}, {error}>", arg()?)
        }
        _ => scalar(head)
            .ok_or_else(|| format!("unsupported Lean type `{head}`"))?
            .into(),
    };
    if wrapped {
        *input = input
            .strip_prefix(')')
            .ok_or_else(|| format!("expected ')' after `{head}`"))?;
    }
    Ok(rust)
}

#[cfg(test)]
mod tests {
    use super::{LeanExportType, bindings, signature};
    use crate::export_types::rows_from_json;

    fn rows(ty: &str) -> Result<Vec<LeanExportType>, String> {
        rows_from_json(&serde_json::json!([
            {"symbol": "demo_f", "declaration": "Demo.f", "lean_type": ty},
            {"symbol": "demo_g", "declaration": "Demo.g", "lean_type": "IO Unit"},
            {"symbol": "other", "declaration": "Demo.other", "lean_type": "?(dependent)"}
        ]))
    }

    #[test]
    fn bindings_depend_only_on_selected_signatures_and_names() -> Result<(), String> {
        let mut original = rows("String → Array UInt8")?;
        let selection = [("demo_g", "run"), ("demo_f", "bytes")];
        let source = bindings(&original, &selection)?;
        original.reverse();
        assert_eq!(source, bindings(&original, &[selection[1], selection[0]])?);
        assert!(!source.0.contains("other"));
        for changed in [
            "Array UInt8 → Array UInt8",
            "String → String",
            "String → IO (Array UInt8)",
        ] {
            assert_ne!(source, bindings(&rows(changed)?, &selection)?);
        }
        Ok(())
    }

    #[test]
    fn invalid_or_ambiguous_selections_fail() -> Result<(), String> {
        let rows = rows("String")?;
        for method in ["", "_", "0f", "fn", "gen", "bind", "r#self", "a);", "a/b"] {
            assert!(bindings(&rows, &[("demo_f", method)]).is_err_and(|why| why.contains("method")));
        }
        for (selection, reason) in [
            (&[][..], "at least one"),
            (&[("missing", "read")], "no checked Lean type"),
            (&[("bad\0name", "read")], "symbol"),
            (&[("demo_f", "read"), ("demo_g", "read")], "duplicate Rust method"),
            (&[("demo_f", "read"), ("demo_f", "again")], "duplicate Lean export"),
        ] {
            assert!(bindings(&rows, selection).is_err_and(|why| why.contains(reason)));
        }
        Ok(())
    }

    #[test]
    fn unsupported_types_identify_the_export_and_offending_part() -> Result<(), String> {
        for (ty, reason) in [
            ("?(dependent)", "unsupported"),
            ("Fin 5 → UInt64", "argument"),
            ("String → List UInt8", "result"),
            ("IO Unit → Unit", "argument"),
            ("IO (Array (IO String))", "result"),
            ("String → Array (Option UInt8", "expected ')'"),
            ("Array Option UInt8", "parentheses"),
            ("Array UInt8 String", "suffix"),
            ("Prod String", "missing argument"),
            ("UInt64", "scalar global"),
        ] {
            let Err(error) = bindings(&rows(ty)?, &[("demo_f", "read")]) else {
                return Err(format!("unexpectedly generated {ty}"));
            };
            for detail in ["Demo.f", "demo_f", ty, reason] {
                assert!(error.contains(detail), "missing {detail} in {error}");
            }
        }
        Ok(())
    }

    #[test]
    fn checked_call_arity_and_result_conventions() -> Result<(), String> {
        let args = "UInt32 → ".repeat(12);
        let ty = format!("{args}IO (Except String (Prod Int8 Int16))");
        let sig = signature(&ty)?;
        assert_eq!(sig.args, ["u32"; 12]);
        assert!(sig.io);
        assert_eq!(sig.result, "::std::result::Result<(i8, i16), ::std::string::String>");
        assert!(signature(&format!("UInt32 → {ty}")).is_err_and(|why| why.contains("12")));
        Ok(())
    }
}
