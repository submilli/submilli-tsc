//! The production gate forbids the workspace deny set and the disallowed
//! methods and types, so a local `allow` of one of them, or of a lint group
//! containing one, is a hard error rather than a silent exemption.

// gate: allow(clippy::unwrap_used) incompatible with previous forbid
#[allow(clippy::unwrap_used)]
pub fn suppressed_deny_lint(value: Option<u8>) -> u8 {
    value.unwrap()
}

// gate: allow(clippy::disallowed_methods) incompatible with previous forbid
#[allow(clippy::disallowed_methods)]
pub fn suppressed_method(items: &mut Vec<u8>) -> u8 {
    items.remove(3)
}

// gate: allow(clippy::disallowed_types) incompatible with previous forbid
#[allow(clippy::disallowed_types)]
pub fn suppressed_type(lock: &std::sync::Mutex<u8>) -> bool {
    lock.is_poisoned()
}

// gate: allow(clippy::style) incompatible with previous forbid
#[allow(clippy::style)]
pub fn suppressed_group(items: &mut Vec<u8>) -> u8 {
    items.remove(3)
}
