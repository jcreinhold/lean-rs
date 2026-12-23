//! Only rows predating structured bindings use the v0.18.1 spelling grammar.

use super::{Argument, Effect, Ownership, Signature, Value, constructor};

pub(super) fn parse(mut ty: &str) -> Result<Signature, String> {
    let mut args = Vec::new();
    while let Some((arg, tail)) = ty.split_once(" → ") {
        if args.len() == 12 {
            return Err("checked calls take at most 12 arguments".into());
        }
        let value = value(arg, false).map_err(|why| format!("argument `{arg}`: {why}"))?;
        args.push(Argument {
            ownership: Ownership::Owned,
            value,
        });
        ty = tail;
    }
    let payload = ty.strip_prefix("IO ");
    let result = value(payload.unwrap_or(ty), payload.is_some()).map_err(|why| format!("result `{ty}`: {why}"))?;
    Ok(Signature::Call {
        args,
        effect: if payload.is_some() { Effect::Io } else { Effect::Pure },
        result,
    })
}

fn value(mut ty: &str, nested: bool) -> Result<Value, String> {
    let value = read_value(&mut ty, u8::from(nested))?;
    if !ty.is_empty() {
        return Err(format!("unexpected suffix {ty:?}"));
    }
    Ok(value)
}

// In export_types.lean only an application used as an argument has
// parentheses. Accept exactly that spelling, including inside IO.
fn read_value(input: &mut &str, depth: u8) -> Result<Value, String> {
    if depth > 32 {
        return Err("type nesting exceeds 32".into());
    }
    let wrapped = input.starts_with('(');
    let text = input.strip_prefix('(').unwrap_or(input);
    let (head, tail) = text.split_at(text.find([' ', ')']).unwrap_or(text.len()));
    *input = tail;
    let entry = constructor(head).ok_or_else(|| format!("unsupported Lean type `{head}`"))?;
    let application = entry.arity() != 0;
    if wrapped != (application && depth > 0) {
        return Err(format!("invalid parentheses around `{head}`"));
    }
    let mut args = Vec::new();
    for _ in 0..entry.arity() {
        *input = input
            .strip_prefix(' ')
            .ok_or_else(|| format!("missing argument to `{head}`"))?;
        args.push(read_value(input, depth.saturating_add(1))?);
    }
    if wrapped {
        *input = input
            .strip_prefix(')')
            .ok_or_else(|| format!("expected ')' after `{head}`"))?;
    }
    Ok(Value {
        name: head.to_owned(),
        args,
    })
}
