use std::env;

/// A required environment variable; missing or empty → `Err(name)` for the provider's `Config` error.
pub(crate) fn required(name: &'static str) -> Result<String, &'static str> {
    optional(name).ok_or(name)
}

/// An optional environment variable; empty counts as missing.
pub(crate) fn optional(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.trim().is_empty())
}
