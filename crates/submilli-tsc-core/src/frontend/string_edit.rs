//! In-place edits of a `String` that cannot panic, where std's own
//! (`String::truncate`) panics on a length inside a char
//! (`lints/production/clippy.toml`).

/// Shortens `text` to its first `length` bytes. A `length` at or past the
/// end, or inside a char, leaves `text` as it is: callers cut at an ASCII
/// byte they found, so neither happens.
pub fn truncate_string(text: &mut String, length: usize) {
    if !text.is_char_boundary(length) {
        return;
    }
    // Each `pop` removes one char from the end; the loop stops at the
    // boundary `length`.
    while text.len() > length {
        text.pop();
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::truncate_string;

    #[test]
    fn truncates_at_char_boundaries_only() {
        let mut text = "a/\u{e4}/b".to_string();
        truncate_string(&mut text, 5);
        assert_eq!(text, "a/\u{e4}/");
        truncate_string(&mut text, 3);
        assert_eq!(text, "a/\u{e4}/", "inside a char");
        truncate_string(&mut text, 99);
        assert_eq!(text, "a/\u{e4}/", "past the end");
        truncate_string(&mut text, 1);
        assert_eq!(text, "a");
        truncate_string(&mut text, 0);
        assert_eq!(text, "");
    }
}
