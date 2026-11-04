//! A site every target compiles, counted once, and one site per platform
//! that only its target compiles.

pub fn common(value: Option<u8>) -> u8 {
    value.unwrap()
}

#[cfg(windows)]
pub fn windows_only(value: Option<u8>) -> u8 {
    value.expect("windows")
}

#[cfg(target_os = "linux")]
pub fn linux_only(items: &[u8]) -> u8 {
    items[0]
}
