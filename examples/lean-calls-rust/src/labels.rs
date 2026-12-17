#![forbid(unsafe_code)]

pub fn next(value: u64) -> Result<u64, String> {
    value.checked_add(1).ok_or_else(|| "counter overflow".into())
}

pub fn normalize(label: String) -> Result<String, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("empty label".into());
    }
    Ok(trimmed.to_lowercase())
}

// Exercise panic recovery without running the process-wide panic hook.
pub fn unwind(message: String) -> Result<String, String> {
    std::panic::resume_unwind(Box::new(message))
}
