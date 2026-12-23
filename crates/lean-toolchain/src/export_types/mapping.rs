use super::Constructor;

pub(super) fn constructor(name: &str) -> Option<Constructor> {
    Some(match name {
        "UInt8" => Constructor::Scalar("u8"),
        "UInt16" => Constructor::Scalar("u16"),
        "UInt32" => Constructor::Scalar("u32"),
        "UInt64" => Constructor::Scalar("u64"),
        "Int8" => Constructor::Scalar("i8"),
        "Int16" => Constructor::Scalar("i16"),
        "Int32" => Constructor::Scalar("i32"),
        "Int64" => Constructor::Scalar("i64"),
        "Bool" => Constructor::Scalar("bool"),
        "Char" => Constructor::Scalar("char"),
        "Float" => Constructor::Scalar("f64"),
        "Unit" => Constructor::Object("()"),
        "String" => Constructor::Object("::std::string::String"),
        "ByteArray" => Constructor::Object("::lean_rs::abi::ByteArray"),
        "Nat" => Constructor::Object("::lean_rs::abi::Nat"),
        "Int" => Constructor::Object("::lean_rs::abi::Int"),
        "Array" => Constructor::Unary(|a| format!("::std::vec::Vec<{a}>")),
        "Option" => Constructor::Unary(|a| format!("::std::option::Option<{a}>")),
        "Prod" => Constructor::Binary(|a, b| format!("({a}, {b})")),
        "Except" => Constructor::Binary(|a, b| format!("::std::result::Result<{b}, {a}>")),
        _ => return None,
    })
}
