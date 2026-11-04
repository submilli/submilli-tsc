//! A child of a graduated module: covered by its parent's deny.

pub fn third(value: Option<u8>) -> u8 {
    value.unwrap_or(3)
}
