//! The text of a diagnostic message with its arguments: the default-locale
//! path of Go `diagnostics/diagnostics.go` (`(*Message).Localize`,
//! `Localize`, `Format`).
//!
//! PORT: the messages are English only. DEL-007 deleted the localized
//! catalogs, the locale matcher and the `locale` option (D-045), so the
//! default locale, English, is the only one; a Go caller's `locale.Default`
//! argument has no counterpart here.

use crate::diagnostics::Message;
use crate::gostring::{contains_go_string_marker, go_to_valid_utf8};

// Go: diagnostics/diagnostics.go:67 (*Message).Localize
/// The text of `message` with `args` in its placeholders.
/// PORT: Go takes `...any` and stringifies them (`StringifyArgs`); Rust
/// callers pass the strings.
#[must_use]
pub fn message_text(message: &'static Message, args: &[String]) -> String {
    message_or_key_text(Some(message), "", args)
}

// Go: diagnostics/diagnostics.go:83 Localize
/// The text of `message`, or of the message whose key is `key` when
/// `message` is `None`, with `args` in its placeholders.
/// PORT: Go `message *Message` is an `Option`; `None` looks the message up
/// by `key`.
#[must_use]
pub fn message_or_key_text(
    message: Option<&'static Message>,
    key: &str,
    args: &[String],
) -> String {
    let mut message = message;
    if message.is_none() {
        message = crate::diag::key_to_message(key);
    }
    let Some(message) = message else {
        crate::panic_value::go_panic(format!("Unknown diagnostic message: {key}"));
    };

    format(message.text(), args)
}

// Go: diagnostics/diagnostics.go:127 placeholderRegexp
// Go: diagnostics/diagnostics.go:129 Format
/// PORT: Go replaces `{(\d+)}` with `regexp.ReplaceAllStringFunc`. The loop
/// below finds the same leftmost, non-overlapping matches (`\d` is ASCII in
/// Go regexp).
#[must_use]
pub fn format(text: &str, args: &[String]) -> String {
    if args.is_empty() {
        return text.to_string();
    }

    // Replace invalid UTF-8 with Unicode replacement character
    // PORT: each arg is the port form of a Go string (see
    // `scanner_util::GO_STRING_MARKER`), so only an arg with a marker can
    // hold invalid bytes.
    let valid: Vec<String>;
    let args = if args.iter().any(|arg| contains_go_string_marker(arg)) {
        valid = args
            .iter()
            .map(|arg| go_to_valid_utf8(arg).into_owned())
            .collect();
        &valid[..]
    } else {
        args
    };

    let bytes = text.as_bytes();
    let mut result = String::with_capacity(text.len());
    let mut last = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let digits = bytes[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count();
            if digits > 0 && bytes.get(i + 1 + digits) == Some(&b'}') {
                // Go panics when the index does not parse or has no arg,
                // for example on a `.tsbuildinfo` diagnostic with too few
                // `messageArgs`.
                let Some(arg) = text[i + 1..i + 1 + digits]
                    .parse::<i64>()
                    .ok()
                    .and_then(|index| usize::try_from(index).ok())
                    .and_then(|index| args.get(index))
                else {
                    crate::panic_value::go_panic("Invalid formatting placeholder".to_string());
                };
                result.push_str(&text[last..i]);
                result.push_str(arg);
                i += digits + 2;
                last = i;
                continue;
            }
        }
        i += 1;
    }
    result.push_str(&text[last..]);
    result
}

// Go: diagnostics/diagnostics.go:148 StringifyArgs
// PORT: not ported; Rust callers pass `String` args (see `message_text`).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_text_is_the_english_text() {
        let m = crate::diag::Type_0_is_not_assignable_to_type_1;
        let args = vec!["string".to_string(), "number".to_string()];
        assert_eq!(
            message_text(m, &args),
            "Type 'string' is not assignable to type 'number'."
        );
    }

    #[test]
    fn format_matches_go_regexp() {
        let args = vec!["a".to_string(), "b".to_string()];
        assert_eq!(format("{0}{1}", &args), "ab");
        assert_eq!(format("{{0}} {x} {} {1", &args), "{a} {x} {} {1");
        assert_eq!(format("{0}", &[]), "{0}");
        // Go `strings.ToValidUTF8`: a run of invalid bytes (port form units,
        // see `scanner_util::GO_STRING_MARKER`) becomes one U+FFFD, and a
        // real U+FDD0 stays.
        let args = vec![
            "a\u{FDD0}\u{10F7FE}\u{FDD0}\u{10F7FF}b".to_string(),
            "\u{FDD0}\u{FDD0}".to_string(),
        ];
        assert_eq!(format("{0} {1}", &args), "a\u{FFFD}b \u{FDD0}\u{FDD0}");
    }
}
