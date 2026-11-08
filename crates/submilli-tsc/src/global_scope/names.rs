//! Names and literals of rendered declaration source: which names a
//! declaration can bind, how a property name, a string or a number is
//! written so that the pin's scanner reads back the value the declaration
//! holds.

use crate::scanner_util::{is_identifier_part, is_identifier_start};

/// TypeScript's reserved words and the words a declaration cannot bind in a
/// module (strict mode), which the scanner reads as keywords.
const RESERVED: [&str; 47] = [
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "implements",
    "interface",
    "let",
    "package",
    "private",
    "protected",
    "public",
    "static",
    "yield",
    "await",
    "arguments",
];

/// Whether `name` is an identifier name as the pin's scanner reads one
/// (`scanner_util::is_identifier_start` and `is_identifier_part`, its
/// Unicode tables).
pub(super) fn is_identifier_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(is_identifier_start) && chars.all(is_identifier_part)
}

/// Whether a declaration or a parameter can bind `name` in a module.
pub(super) fn is_binding_name(name: &str) -> bool {
    is_identifier_name(name) && !RESERVED.contains(&name) && name != "eval"
}

/// `name` made declarable: each character that cannot be in an identifier
/// replaced by `_`, and `_` in front of a reserved word or a leading digit.
pub(super) fn declarable(name: &str) -> String {
    let out: String = name
        .chars()
        .map(|c| if is_identifier_part(c) { c } else { '_' })
        .collect();
    if is_binding_name(&out) {
        out
    } else {
        format!("_{out}")
    }
}

/// The prefix of every name the renderer makes: no caller's name keeps it
/// ([`binding`]).
pub(crate) const RESERVED_PREFIX: &str = "__submilli_";

/// The prefix of an encoded name ([`binding`]).
const ENCODED: &str = "__submilli_name_";

/// Names a declaration of a caller's must not bind: what the renderer
/// qualifies references with, TypeScript's predefined type names, which no
/// interface, class, alias or type parameter can take, and the type
/// operators the parser reads at the start of a type.
const UNBINDABLE: [&str; 16] = [
    "globalThis",
    "keyof",
    "infer",
    "unique",
    "readonly",
    "any",
    "unknown",
    "never",
    "string",
    "number",
    "boolean",
    "bigint",
    "symbol",
    "object",
    "undefined",
    "intrinsic",
];

/// `name` as a name a declaration can bind: itself when it is one, else an
/// encoding of its UTF-8 bytes, so that a caller's name never reaches the
/// source as anything but one identifier, two names stay two, and none
/// takes a name the renderer reserves ([`RESERVED_PREFIX`], [`UNBINDABLE`]).
pub(super) fn binding(name: &str) -> String {
    if is_binding_name(name) && !name.starts_with(RESERVED_PREFIX) && !UNBINDABLE.contains(&name) {
        return name.to_string();
    }
    let mut out = String::from(ENCODED);
    for byte in name.bytes() {
        use std::fmt::Write as _;
        // Writing to a `String` cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Whether `text` is upstream's text of a bigint literal and one
/// TypeScript reads as written: an optional `-` and decimal digits, with no
/// leading zero but in `0` (`007n` is no bigint literal).
pub(super) fn is_bigint_text(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
}

/// A property name: as written when it is an identifier name, else a string
/// literal (`"0"`, `"my-key"`), which names the same property. `new` is
/// quoted too: `new(...)` in a type is a construct signature.
pub(super) fn property_name(out: &mut String, name: &str) {
    if is_identifier_name(name) && name != "new" {
        out.push_str(name);
    } else {
        literal_string(out, name);
    }
}

/// The name of an export specifier: an identifier name, or a string literal.
pub(super) fn export_name(out: &mut String, name: &str) {
    property_name(out, name);
}

/// A string literal of plain text (a package name).
pub(super) fn string_literal(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        escape_char(out, c, '"');
    }
    out.push('"');
}

/// The string literal of upstream's literal text, whose lone surrogates are
/// escaped as upstream's lexer writes them (`literal_units`): the marker,
/// then the code point naming the surrogate; a genuine marker is doubled.
pub(super) fn literal_string(out: &mut String, text: &str) {
    out.push('"');
    literal_chars(out, text, '"');
    out.push('"');
}

/// The text of a template literal type's part, from upstream's literal
/// text, every `$` escaped.
pub(super) fn template_text(out: &mut String, text: &str) {
    literal_chars(out, text, '`');
}

/// Upstream's literal marker (`literal_units`).
const MARKER: char = '\u{10FFFE}';
/// The code point after [`MARKER`] that names U+D800.
const SURROGATE_BASE: u32 = 0x10_0000;

fn literal_chars(out: &mut String, text: &str, quote: char) {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        // A template's `$` is escaped, so no `${` opens a substitution.
        if quote == '`' && c == '$' {
            out.push_str("\\$");
            continue;
        }
        if c != MARKER {
            escape_char(out, c, quote);
            continue;
        }
        match chars.next() {
            Some(MARKER) => escape_char(out, MARKER, quote),
            Some(named) => match u32::from(named)
                .checked_sub(SURROGATE_BASE)
                .and_then(|offset| offset.checked_add(0xD800))
                .filter(|unit| (0xD800..=0xDFFF).contains(unit))
            {
                Some(unit) => unicode_escape(out, unit),
                // Not upstream's form: the characters as they are.
                None => {
                    escape_char(out, MARKER, quote);
                    escape_char(out, named, quote);
                }
            },
            None => escape_char(out, MARKER, quote),
        }
    }
}

fn escape_char(out: &mut String, c: char, quote: char) {
    match c {
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        c if c == quote => {
            out.push('\\');
            out.push(c);
        }
        c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => {
            unicode_escape(out, u32::from(c));
        }
        c => out.push(c),
    }
}

fn unicode_escape(out: &mut String, unit: u32) {
    use std::fmt::Write as _;
    // Writing to a `String` cannot fail.
    let _ = write!(out, "\\u{{{unit:X}}}");
}

/// A number literal type: the value as JavaScript prints it, with its sign;
/// a value no literal type can hold (NaN, an infinity) widens to `number`.
pub(super) fn number_literal_type(out: &mut String, value: f64) {
    if value.is_finite() {
        out.push_str(&js_number(value));
    } else {
        out.push_str("number");
    }
}

/// A constant expression of `value` for an enum member.
pub(super) fn number_expression(out: &mut String, value: f64) {
    if value.is_nan() {
        out.push_str("0 / 0");
    } else if value.is_infinite() {
        out.push_str(if value > 0.0 { "1 / 0" } else { "-1 / 0" });
    } else {
        out.push_str(&js_number(value));
    }
}

/// A finite `value` as the pin reads it back: Rust's shortest round-trip
/// form, which is a valid JavaScript numeric literal of the same value.
fn js_number(value: f64) -> String {
    if value == 0.0 && value.is_sign_negative() {
        return "-0".to_string();
    }
    format!("{value}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn binding_names_exclude_reserved_words_and_non_identifiers() {
        for name in ["read", "$x", "_y", "café", "Temporal"] {
            assert!(is_binding_name(name), "{name}");
        }
        for name in ["delete", "default", "1a", "a-b", "", "eval", "arguments"] {
            assert!(!is_binding_name(name), "{name}");
        }
        assert_eq!(declarable("delete"), "_delete");
        assert_eq!(declarable("a-b"), "a_b");
        assert_eq!(declarable("1a"), "_1a");
        assert_eq!(binding("T"), "T");
        assert_eq!(
            binding("T>(): void"),
            "__submilli_name_543e28293a20766f6964"
        );
        assert_ne!(binding("a-b"), binding("a+b"));
        assert_ne!(binding("a-b"), binding(&binding("a-b")));
        assert!(binding("__submilli_unresolved_0").starts_with(ENCODED));
        assert!(binding("globalThis").starts_with(ENCODED));
        assert!(binding("string").starts_with(ENCODED));
        assert!(is_bigint_text("-12") && is_bigint_text("0") && is_bigint_text("-0"));
        assert!(!is_bigint_text("007") && !is_bigint_text("-007") && !is_bigint_text("00"));
        assert!(!is_bigint_text("1; x") && !is_bigint_text("-") && !is_bigint_text(""));
    }

    #[test]
    fn literals_escape_what_the_scanner_would_read_otherwise() {
        let mut out = String::new();
        literal_string(&mut out, "a\"b\\c\nd\u{2028}");
        assert_eq!(out, "\"a\\\"b\\\\c\\nd\\u{2028}\"");
        let mut lone = String::new();
        literal_string(&mut lone, "\u{10FFFE}\u{100000}x\u{10FFFE}\u{10FFFE}");
        assert_eq!(lone, "\"\\u{D800}x\u{10FFFE}\"");
        let mut template = String::new();
        template_text(&mut template, "a`${b}\\${");
        assert_eq!(template, "a\\`\\${b}\\\\\\${");
        let mut name = String::new();
        property_name(&mut name, "0");
        property_name(&mut name, "ok");
        property_name(&mut name, "new");
        assert_eq!(name, "\"0\"ok\"new\"");
    }

    #[test]
    fn numbers_print_as_javascript_reads_them() {
        let mut out = String::new();
        for value in [1.0, -2.5, 0.1, 1e21, -0.0] {
            number_literal_type(&mut out, value);
            out.push(' ');
        }
        number_literal_type(&mut out, f64::NAN);
        assert_eq!(out, "1 -2.5 0.1 1000000000000000000000 -0 number");
        let mut expression = String::new();
        number_expression(&mut expression, f64::NEG_INFINITY);
        assert_eq!(expression, "-1 / 0");
    }
}
