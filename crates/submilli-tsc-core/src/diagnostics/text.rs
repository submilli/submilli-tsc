//! The text of a diagnostic message with its arguments: the default-locale
//! path of Go `diagnostics/diagnostics.go` (`(*Message).Localize`,
//! `Localize`, `Format`).
//!
//! PORT: the messages are English only. DEL-007 deleted the localized
//! catalogs, the locale matcher and the `locale` option (D-045), so the
//! default locale, English, is the only one; a Go caller's `locale.Default`
//! argument has no counterpart here.

use crate::byte_text::{bytes_to_valid_utf8, contains_unit_marker};
use crate::diagnostics::Message;
use crate::failure::InternalError;

// Go: diagnostics/diagnostics.go:67 (*Message).Localize
/// The text of `message` with `args` in its placeholders.
/// PORT: Go takes `...any` and stringifies them (`StringifyArgs`); Rust
/// callers pass the strings.
///
/// # Errors
///
/// A placeholder past `args`, where Go panics (`format`).
pub fn message_text(message: &'static Message, args: &[String]) -> Result<String, InternalError> {
    message_or_key_text(Some(message), "", args)
}

// Go: diagnostics/diagnostics.go:83 Localize
/// The text of `message`, or of the message whose key is `key` when
/// `message` is `None`, with `args` in its placeholders.
/// PORT: Go `message *Message` is an `Option`; `None` looks the message up
/// by `key`.
///
/// # Errors
///
/// No message for `key` ("Unknown diagnostic message", a Go panic that only
/// a diagnostic read from a `.tsbuildinfo` could reach before DEL-004, I-004),
/// or a placeholder past `args` (`format`).
pub fn message_or_key_text(
    message: Option<&'static Message>,
    key: &str,
    args: &[String],
) -> Result<String, InternalError> {
    let mut message = message;
    if message.is_none() {
        message = crate::diag::key_to_message(key);
    }
    let Some(message) = message else {
        return Err(InternalError::new(format!(
            "diagnostics::text::message_or_key_text: unknown diagnostic message {key:?}"
        )));
    };

    format(message.text(), args)
}

// Go: diagnostics/diagnostics.go:127 placeholderRegexp
// Go: diagnostics/diagnostics.go:129 Format
/// PORT: Go replaces `{(\d+)}` with `regexp.ReplaceAllStringFunc`. The loop
/// below finds the same leftmost, non-overlapping matches (`\d` is ASCII in
/// Go regexp).
///
/// # Errors
///
/// A placeholder whose index does not parse or names no argument, where Go
/// panics ("Invalid formatting placeholder").
pub fn format(text: &str, args: &[String]) -> Result<String, InternalError> {
    if args.is_empty() {
        return Ok(text.to_string());
    }

    // Replace invalid UTF-8 with Unicode replacement character
    // PORT: each arg is the port form of a Go string (see
    // `scanner_util::UNIT_MARKER`), so only an arg with a marker can
    // hold invalid bytes.
    let valid: Vec<String>;
    let args = if args.iter().any(|arg| contains_unit_marker(arg)) {
        valid = args
            .iter()
            .map(|arg| bytes_to_valid_utf8(arg).into_owned())
            .collect();
        &valid[..]
    } else {
        args
    };

    let mut result = String::with_capacity(text.len());
    let mut remaining = text;
    while let Some((before, after)) = remaining.split_once('{') {
        result.push_str(before);
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let placeholder = after
            .split_at_checked(digits)
            .and_then(|(index_text, rest)| Some((index_text, rest.strip_prefix('}')?)))
            .filter(|_| digits > 0);
        let Some((index_text, rest)) = placeholder else {
            // Not a placeholder: the `{` stays, and the scan goes on after it.
            result.push('{');
            remaining = after;
            continue;
        };
        // Go panics when the index does not parse or has no arg, for example
        // on a diagnostic with too few `messageArgs`.
        let Some(arg) = index_text
            .parse::<i64>()
            .ok()
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| args.get(index))
        else {
            return Err(InternalError::new(format!(
                "diagnostics::text::format: invalid formatting placeholder {{{index_text}}} for {} arguments",
                args.len()
            )));
        };
        result.push_str(arg);
        remaining = rest;
    }
    result.push_str(remaining);
    Ok(result)
}

// Go: diagnostics/diagnostics.go:148 StringifyArgs
// PORT: not ported; Rust callers pass `String` args (see `message_text`).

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
    use super::*;

    #[test]
    fn message_text_is_the_english_text() {
        let m = crate::diag::Type_0_is_not_assignable_to_type_1;
        let args = vec!["string".to_string(), "number".to_string()];
        assert_eq!(
            message_text(m, &args).unwrap(),
            "Type 'string' is not assignable to type 'number'."
        );
    }

    /// Go panics on a placeholder past the arguments and on an unknown key;
    /// here each is an internal error.
    #[test]
    fn a_bad_placeholder_or_key_is_an_internal_error() {
        let args = vec!["a".to_string()];
        assert!(format("{0} {1}", &args).is_err());
        assert!(format("{99999999999999999999}", &args).is_err());
        assert!(message_or_key_text(None, "Not_a_message_0", &args).is_err());
        assert!(message_or_key_text(None, "", &[]).is_err());
        assert_eq!(
            message_or_key_text(None, "Identifier_expected_1003", &[]).unwrap(),
            "Identifier expected."
        );
    }

    #[test]
    fn format_matches_go_regexp() {
        let args = vec!["a".to_string(), "b".to_string()];
        assert_eq!(format("{0}{1}", &args).unwrap(), "ab");
        assert_eq!(format("{{0}} {x} {} {1", &args).unwrap(), "{a} {x} {} {1");
        assert_eq!(format("{0}", &[]).unwrap(), "{0}");
        assert_eq!(format("{0x}{1}{", &args).unwrap(), "{0x}b{");
        // Go `strings.ToValidUTF8`: a run of invalid bytes (port form units,
        // see `scanner_util::UNIT_MARKER`) becomes one U+FFFD, and a
        // real U+FDD0 stays.
        let args = vec![
            "a\u{FDD0}\u{10F7FE}\u{FDD0}\u{10F7FF}b".to_string(),
            "\u{FDD0}\u{FDD0}".to_string(),
        ];
        assert_eq!(
            format("{0} {1}", &args).unwrap(),
            "a\u{FFFD}b \u{FDD0}\u{FDD0}"
        );
    }
}
