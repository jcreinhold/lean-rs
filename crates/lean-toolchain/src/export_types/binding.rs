//! The additive v1 description of a native export. A plain Lean name and its
//! ordered arguments describe a value. Only the compiled mapping emits Rust.

use serde::{Deserialize, Serialize};

use super::{Constructor, RustSignature, mapping::constructor};

mod legacy;

impl super::LeanExportType {
    pub(crate) fn rust_signature(&self) -> Result<RustSignature, String> {
        match &self.binding {
            Some(binding) => binding.signature.rust(),
            None => legacy::parse(&self.lean_type)?.rust(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    version: u64,
    module: String,
    direction: Direction,
    signature: Signature,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    RustToLean,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Signature {
    Call {
        args: Vec<Argument>,
        effect: Effect,
        result: Value,
    },
    Unsupported {
        reason: String,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Argument {
    ownership: Ownership,
    #[serde(rename = "type")]
    value: Value,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Ownership {
    Owned,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Effect {
    Pure,
    Io,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Value {
    name: String,
    args: Vec<Self>,
}

impl Binding {
    pub(super) fn read(json: &serde_json::Value, lean_type: &str) -> Result<Self, String> {
        let binding = Self::deserialize(json).map_err(|error| error.to_string())?;
        if binding.version != 1 {
            return Err(format!("unsupported binding version {}", binding.version));
        }
        if binding.module.trim().is_empty() {
            return Err("missing defining module".into());
        }
        match &binding.signature {
            Signature::Unsupported { reason } if reason.is_empty() => return Err("missing rejection reason".into()),
            Signature::Unsupported { .. } => {}
            Signature::Call { args, effect, result } => {
                if args.len() > 12 {
                    return Err("checked calls take at most 12 arguments".into());
                }
                // Render outwards from the tree. The runtime still checks lean_type
                // independently, so a new reader must reject disagreeing descriptions.
                let mut spelling = String::new();
                for arg in args {
                    arg.value.write_lean(&mut spelling, 0)?;
                    spelling.push_str(" → ");
                }
                let io = *effect == Effect::Io;
                if io {
                    spelling.push_str("IO ");
                }
                result.write_lean(&mut spelling, u8::from(io))?;
                if spelling != lean_type {
                    return Err(format!(
                        "binding describes `{spelling}`, recorded Lean type is `{lean_type}`"
                    ));
                }
            }
        }
        // Serde also accepts positional arrays for structs. The wire format
        // has named fields only, and its unit variants must be strings.
        if serde_json::json!(binding) != *json {
            return Err("noncanonical binding fields".into());
        }
        Ok(binding)
    }
}

impl Signature {
    fn rust(&self) -> Result<RustSignature, String> {
        match self {
            Self::Unsupported { reason } => Err(reason.clone()),
            Self::Call { args, effect, result } => {
                let io = *effect == Effect::Io;
                if args.is_empty() && !io && matches!(constructor(&result.name), Some(Constructor::Scalar(_))) {
                    return Err("checked calls cannot read a scalar global".into());
                }
                Ok(RustSignature {
                    args: args.iter().map(|arg| arg.value.rust()).collect::<Result<_, _>>()?,
                    result: result.rust()?,
                    io,
                })
            }
        }
    }
}

impl Value {
    fn write_lean(&self, out: &mut String, depth: u8) -> Result<(), String> {
        if depth > 32 {
            return Err("type nesting exceeds 32".into());
        }
        let entry = constructor(&self.name).ok_or_else(|| format!("unsupported Lean type `{}`", self.name))?;
        if self.args.len() != entry.arity() {
            return Err(format!("expected {} arguments to {}", entry.arity(), self.name));
        }
        let wrap = depth > 0 && !self.args.is_empty();
        if wrap {
            out.push('(');
        }
        out.push_str(&self.name);
        for arg in &self.args {
            out.push(' ');
            arg.write_lean(out, depth.saturating_add(1))?;
        }
        if wrap {
            out.push(')');
        }
        Ok(())
    }

    fn rust(&self) -> Result<String, String> {
        let args = self.args.iter().map(Self::rust).collect::<Result<Vec<_>, _>>()?;
        super::render(&self.name, &args)
    }
}
