//! Two calls of `first_of!`: two sites, both in this file.

pub fn both(left: Option<u8>, right: Option<u8>) -> (u8, u8) {
    (crate::first_of!(left), crate::first_of!(right))
}
