//! Give this crate's test executables the same Lean runtime search path as other native consumers.

fn main() -> Result<(), lean_toolchain::LinkDiagnostics> {
    println!("cargo:rerun-if-env-changed=DOCS_RS");
    if std::env::var_os("DOCS_RS").is_none() {
        lean_toolchain::emit_lean_link_directives_checked()?;
    }
    Ok(())
}
