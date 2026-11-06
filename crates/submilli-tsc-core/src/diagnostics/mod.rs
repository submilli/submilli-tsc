//! TypeScript diagnostic messages and rendered diagnostic instances. This
//! was the `ts_diagnostics` crate; `catalog.rs` comes from
//! `tools/ts_diagnostics_codegen`.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

mod catalog;
pub mod text;

use std::borrow::Cow;
use std::{error::Error, fmt};

pub use catalog::CATALOG;

/// Go `diagnostics.Category`, an `int32`, of which TypeScript names four
/// values, in this order (they sort as Go's ints do).
// PORT: Go keeps any `int32`, which only a `.tsbuildinfo` could give, and
// panics when such a diagnostic is printed ("Unhandled diagnostic
// category"). DEL-004 deleted the build info, so every category comes from
// a message or a constant here, and an enum rules the other values out
// (SAF-006, D-075).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum Category {
    Warning = 0,
    Error = 1,
    Suggestion = 2,
    Message = 3,
}

impl Category {
    // Go: diagnostics/diagnostics.go:26 (Category).Name
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Suggestion => "suggestion",
            Self::Message => "message",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// A catalog entry from TypeScript's diagnosticMessages.json.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Message {
    code: u32,
    /// One byte (`repr(u8)`): a catalog entry is 40 bytes, not 48.
    category: Category,
    /// The key of a message made with `Message::new`. `None` in a catalog
    /// entry: `key` makes its key from the text.
    key: Option<&'static str>,
    text: &'static str,
    reports_unnecessary: bool,
    elided_in_compatibility_pyramid: bool,
    reports_deprecated: bool,
}

impl Message {
    /// A message made outside the catalog: `ast::NIL_MESSAGE` (code 0, key
    /// ""), the messages that Go removed (`diag.rs`). It keeps its key and
    /// text on every target.
    #[doc(hidden)]
    #[must_use]
    pub const fn new(
        code: u32,
        category: Category,
        key: &'static str,
        text: &'static str,
        reports_unnecessary: bool,
        elided_in_compatibility_pyramid: bool,
        reports_deprecated: bool,
    ) -> Self {
        // `message_by_key` finds a message by the code that ends its key, so
        // a message with a code has a key (test
        // `every_message_made_outside_the_catalog_has_its_key`).
        Self {
            code,
            category,
            key: Some(key),
            text,
            reports_unnecessary,
            elided_in_compatibility_pyramid,
            reports_deprecated,
        }
    }

    /// An entry of the generated `CATALOG`. It drops `key` (159 KB for
    /// all), which the generated source keeps as Go has it: `key` makes the
    /// key from the text.
    #[doc(hidden)]
    #[must_use]
    pub const fn catalog(
        code: u32,
        category: Category,
        key: &'static str,
        text: &'static str,
        reports_unnecessary: bool,
        elided_in_compatibility_pyramid: bool,
        reports_deprecated: bool,
    ) -> Self {
        let _ = key;
        Self {
            code,
            category,
            key: None,
            text,
            reports_unnecessary,
            elided_in_compatibility_pyramid,
            reports_deprecated,
        }
    }

    #[must_use]
    pub const fn code(self) -> u32 {
        self.code
    }

    #[must_use]
    pub const fn category(self) -> Category {
        self.category
    }

    /// The localization key. A catalog entry makes it from its text as
    /// Go's generator does (`message_key`), at each read.
    // PORT: Go stores the key in each message. Most runs read no catalog
    // key: key lookups and the compare of two diagnostics at one place with
    // one code read them. The port cached each made key in a process-wide
    // table, a global that SAF-006 removed (D-075).
    #[must_use]
    pub fn key(self) -> Cow<'static, str> {
        match self.key {
            Some(key) => Cow::Borrowed(key),
            None => Cow::Owned(message_key(self.text, self.code)),
        }
    }

    #[must_use]
    pub const fn text(self) -> &'static str {
        self.text
    }

    #[must_use]
    pub const fn reports_unnecessary(self) -> bool {
        self.reports_unnecessary
    }

    #[must_use]
    pub const fn elided_in_compatibility_pyramid(self) -> bool {
        self.elided_in_compatibility_pyramid
    }

    #[must_use]
    pub const fn reports_deprecated(self) -> bool {
        self.reports_deprecated
    }

    /// Formats numbered placeholders such as {0} and {1}.
    ///
    /// # Errors
    ///
    /// Returns an error if the message references an argument that was not supplied.
    pub fn format(self, arguments: &[String]) -> Result<String, FormatError> {
        let text = self.text();
        if arguments.is_empty() {
            return Ok(text.to_owned());
        }

        let mut output = String::with_capacity(text.len());
        let mut remaining = text;
        while let Some((before, after)) = remaining.split_once('{') {
            output.push_str(before);
            remaining = after;
            let digits = remaining.bytes().take_while(u8::is_ascii_digit).count();
            let placeholder = remaining
                .split_at_checked(digits)
                .and_then(|(index_text, rest)| Some((index_text, rest.strip_prefix('}')?)));
            let Some((index_text, rest)) = placeholder.filter(|_| digits != 0) else {
                output.push('{');
                continue;
            };
            let Ok(index) = index_text.parse::<usize>() else {
                output.push('{');
                continue;
            };
            let Some(argument) = arguments.get(index) else {
                return Err(FormatError {
                    code: self.code,
                    argument_index: index,
                });
            };
            output.push_str(argument);
            remaining = rest;
        }
        output.push_str(remaining);
        Ok(output)
    }
}

/// One diagnostic occurrence with formatting arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub message: &'static Message,
    pub arguments: Vec<String>,
    pub details: Vec<String>,
}

impl Diagnostic {
    #[must_use]
    pub const fn new(message: &'static Message) -> Self {
        Self {
            message,
            arguments: Vec::new(),
            details: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_arguments(
        message: &'static Message,
        arguments: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            message,
            arguments: arguments.into_iter().map(Into::into).collect(),
            details: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_details(mut self, details: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.details = details.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub const fn code(&self) -> u32 {
        self.message.code()
    }

    #[must_use]
    pub const fn category(&self) -> Category {
        self.message.category()
    }

    /// Renders the diagnostic's English text.
    ///
    /// # Errors
    ///
    /// Returns an error when a required formatting argument is absent.
    pub fn render(&self) -> Result<String, FormatError> {
        let mut rendered = self.message.format(&self.arguments)?;
        for detail in &self.details {
            rendered.push('\n');
            rendered.push_str(detail);
        }
        Ok(rendered)
    }
}

/// A missing numbered diagnostic formatting argument.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormatError {
    pub code: u32,
    pub argument_index: usize,
}

impl fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "diagnostic TS{} requires formatting argument {}",
            self.code, self.argument_index
        )
    }
}

impl Error for FormatError {}

/// The entry of `CATALOG` at `index`: the generated statics of `diag.rs`
/// name their message by its index, as `&CATALOG[index]` did, without an
/// indexing that could panic. The generator gives only indices of entries;
/// an index past the catalog gives a message of code 0, which no entry has.
#[must_use]
pub const fn catalog_entry(index: usize) -> &'static Message {
    const NO_ENTRY: Message = Message::catalog(0, Category::Error, "", "", false, false, false);
    match CATALOG.split_at_checked(index) {
        Some((_, [entry, ..])) => entry,
        _ => &NO_ENTRY,
    }
}

/// Looks up a diagnostic message by its stable TypeScript code.
#[must_use]
pub fn message_by_code(code: u32) -> Option<&'static Message> {
    CATALOG
        .binary_search_by_key(&code, |message| message.code())
        .ok()
        .and_then(|index| CATALOG.get(index))
}

// Go: diagnostics/diagnostics.go keyToMessage
/// Looks up a diagnostic message by its generated localization key.
// PORT: Go builds a map of every key (`messagesByKey`) on the first lookup;
// a later entry replaces an earlier one. Every key ends with `_<code>` and
// the keys are unique (tests `catalog_keys_are_unique` and
// `lookup_by_key_finds_every_message`), so the message of that code, if its
// key is `key`, is the one the map gives. A lookup makes only that key.
#[must_use]
pub fn message_by_key(key: &str) -> Option<&'static Message> {
    let (_, code) = key.rsplit_once('_')?;
    message_by_code(code.parse().ok()?).filter(|message| message.key() == key)
}

/// The key of a message with `text` and `code`: Go's
/// `internal/diagnostics/generate.go` `convertPropertyName`. Each `*`,
/// `/` and `:` becomes a word, each other character that is not a letter
/// or digit becomes `_`; runs of `_` become one; leading `_` before a
/// non-digit and one trailing `_` go; the result is cut to 100 bytes and
/// gets `_<code>`.
// PORT: Go runs it in its generator and stores each key. `Message::key`
// runs it for a catalog entry, in one pass into one string. Go tests
// `unicode.IsLetter` and `unicode.IsDigit`; on the ASCII catalog texts
// (test `message_key_makes_every_generated_key` makes every key) that is
// `is_ascii_alphanumeric`, which needs no Unicode tables in the binary. A
// byte of a non-ASCII character becomes `_`, and the run joins into one.
fn message_key(text: &str, code: u32) -> String {
    let mut key = String::with_capacity(text.len().saturating_add(16));
    for &byte in text.as_bytes() {
        let word = match byte {
            b'*' => "_Asterisk",
            b'/' => "_Slash",
            b':' => "_Colon",
            byte if byte.is_ascii_alphanumeric() => {
                key.push(char::from(byte));
                continue;
            }
            _ => "_",
        };
        // `_+` -> `_`: each word starts with the `_` that joins a `_` before it.
        let joined = if key.ends_with('_') {
            word.strip_prefix('_').unwrap_or(word)
        } else {
            word
        };
        key.push_str(joined);
    }
    // `^_+(\D)` -> `$1` (after the join there is at most one `_`)
    if let Some(rest) = key.strip_prefix('_')
        && rest.starts_with(|c: char| !c.is_ascii_digit())
    {
        key = rest.to_owned();
    }
    // `_$` -> ``
    if key.ends_with('_') {
        key.pop();
    }
    // Cut to 100 bytes; the key is ASCII, so they end on a char boundary.
    if let Some(head) = key.get(..100) {
        key = head.to_owned();
    }
    key.push('_');
    key.push_str(&code.to_string());
    key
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
    use super::{
        CATALOG, Category, Diagnostic, catalog_entry, message_by_code, message_by_key, message_key,
    };

    /// The statics of `diag.rs` name their message by its index; the index
    /// gives that entry, and an index past the catalog the message of code 0.
    #[test]
    fn catalog_entries_are_the_catalog_messages() {
        for (index, message) in CATALOG.iter().enumerate() {
            assert!(std::ptr::eq(catalog_entry(index), message));
        }
        assert_eq!(catalog_entry(CATALOG.len()).code(), 0);
        assert_eq!(catalog_entry(usize::MAX).code(), 0);
        assert_eq!(crate::diag::Identifier_expected, &CATALOG[1]);
        assert_eq!(crate::diag::JSDoc_comment, &CATALOG[2_228]);
    }

    /// `&CATALOG[i]` in a static was checked when the static was built; a
    /// `catalog_entry(i)` past the catalog gives the code-0 message instead,
    /// so every index the generated `diag.rs` names is checked here: each is
    /// an entry, and no two statics name one.
    #[test]
    fn every_generated_static_names_a_catalog_entry() {
        let source = include_str!("../diag.rs");
        let mut indices: Vec<usize> = source
            .split("catalog_entry(")
            .skip(1)
            .filter_map(|rest| rest.split(')').next()?.trim().parse().ok())
            .collect();
        // The import line names the function without an index.
        assert_eq!(indices.len(), CATALOG.len());
        assert!(indices.iter().all(|&index| index < CATALOG.len()));
        indices.sort_unstable();
        indices.dedup();
        assert_eq!(indices.len(), CATALOG.len());
    }

    /// `Message::new` no longer checks its key: every message made outside
    /// the catalog (the removed messages of `diag.rs`) has a key that ends
    /// with its code, so `message_by_key` and `key_to_message` find it.
    #[test]
    fn every_message_made_outside_the_catalog_has_its_key() {
        let source = include_str!("../diag.rs");
        let mut lines = source.lines();
        let mut count = 0;
        while let Some(line) = lines.next() {
            if !line.trim_end().ends_with("&Message::new(") {
                continue;
            }
            let code: u32 = lines
                .next()
                .unwrap()
                .trim()
                .trim_end_matches(',')
                .replace('_', "")
                .parse()
                .unwrap();
            let _category = lines.next();
            let key = lines
                .next()
                .unwrap()
                .trim()
                .trim_end_matches(',')
                .trim_matches('"');
            assert!(key.ends_with(&format!("_{code}")), "{key}");
            let message = crate::diag::key_to_message(key).unwrap();
            assert_eq!(message.code(), code);
            assert_eq!(message.key(), key);
            count += 1;
        }
        assert!(count > 0);
    }

    /// The key of a long text is cut to 100 bytes before its code.
    #[test]
    fn message_key_cuts_at_one_hundred_bytes() {
        let key = message_key(&"a".repeat(150), 7);
        assert_eq!(key, format!("{}_7", "a".repeat(100)));
        assert_eq!(message_key("_x y", 1), "x_y_1");
        assert_eq!(message_key("_1 *", 2), "_1_Asterisk_2");
    }

    /// A catalog entry makes its key from its text (`message_key`); it must
    /// give the generated key of every message: the key argument of its
    /// `Message::catalog(` call, which is Go's key.
    #[test]
    fn message_key_makes_every_generated_key() {
        let mut keys = Vec::new();
        let mut lines = include_str!("catalog.rs").lines();
        while let Some(line) = lines.next() {
            if line.trim() == "Message::catalog(" {
                let key = lines
                    .nth(2)
                    .and_then(|line| line.trim().strip_prefix('"')?.strip_suffix("\","))
                    .expect("a catalog key is a string literal");
                assert!(!key.contains('\\'), "{key}");
                keys.push(key);
            }
        }
        assert_eq!(keys.len(), CATALOG.len());
        for (message, key) in CATALOG.iter().zip(keys) {
            assert!(message.key.is_none(), "{}", message.code());
            assert_eq!(message.key(), key, "{}", message.code());
            assert_eq!(message_key(message.text(), message.code()), key);
        }
    }

    #[test]
    fn generated_catalog_is_complete_and_sorted() {
        assert_eq!(CATALOG.len(), 2_229);
        assert!(
            CATALOG
                .windows(2)
                .all(|pair| pair[0].code() < pair[1].code())
        );
    }

    #[test]
    fn representative_catalog_entries_match_typescript() {
        let unterminated = message_by_code(1002).unwrap();
        assert_eq!(unterminated.category(), Category::Error);
        assert_eq!(unterminated.text(), "Unterminated string literal.");
        assert_eq!(unterminated.key(), "Unterminated_string_literal_1002");

        let unused = message_by_code(6133).unwrap();
        assert_eq!(
            unused.text(),
            "'{0}' is declared but its value is never read."
        );
        assert!(unused.reports_unnecessary());

        let deprecated = message_by_code(6385).unwrap();
        assert_eq!(deprecated.category(), Category::Suggestion);
        assert!(deprecated.reports_deprecated());

        // Go #63987 moved the native-only messages from 100000 to TS codes.
        let native = message_by_code(6933).unwrap();
        assert_eq!(native.category(), Category::Message);
        assert_eq!(native.text(), "Do not print diagnostics.");
        assert!(message_by_code(100_000).is_none());
    }

    #[test]
    fn newly_exposed_checker_and_option_diagnostics_match_typescript() {
        let cases: &[(u32, &[&str], &str)] = &[
            (2349, &[], "This expression is not callable."),
            (
                5052,
                &["checkJs", "allowJs"],
                "Option 'checkJs' cannot be specified without specifying option 'allowJs'.",
            ),
            (
                6504,
                &["src/caf\u{00e9}.js"],
                "File 'src/caf\u{00e9}.js' is a JavaScript file. Did you mean to enable the 'allowJs' option?",
            ),
            (
                2874,
                &["React"],
                "This JSX tag requires 'React' to be in scope, but it could not be found.",
            ),
            (
                2875,
                &["react/jsx-runtime"],
                "This JSX tag requires the module path 'react/jsx-runtime' to exist, but none could be found. Make sure you have types for the appropriate package installed.",
            ),
        ];

        for &(code, arguments, expected) in cases {
            let message = message_by_code(code).expect("diagnostic exists in the pinned catalog");
            assert_eq!(message.category(), Category::Error);
            let diagnostic = Diagnostic::with_arguments(message, arguments.iter().copied());
            assert_eq!(diagnostic.render().unwrap(), expected, "TS{code}");
        }
    }

    #[test]
    fn ambient_declaration_diagnostics_match_pinned_typescript_records() {
        let cases: &[(u32, &str, &[&str], &str)] = &[
            (
                1039,
                "Initializers_are_not_allowed_in_ambient_contexts_1039",
                &[],
                "Initializers are not allowed in ambient contexts.",
            ),
            (
                1046,
                "Top_level_declarations_in_d_ts_files_must_start_with_either_a_declare_or_export_modifier_1046",
                &[],
                "Top-level declarations in .d.ts files must start with either a 'declare' or 'export' modifier.",
            ),
            (
                7010,
                "_0_which_lacks_return_type_annotation_implicitly_has_an_1_return_type_7010",
                &["foo", "any"],
                "'foo', which lacks return-type annotation, implicitly has an 'any' return type.",
            ),
        ];

        for &(code, key, arguments, expected) in cases {
            let message = message_by_code(code).expect("ambient diagnostic is in the catalog");
            assert_eq!(message.key(), key, "TS{code}");
            assert_eq!(message.category(), Category::Error, "TS{code}");
            assert_eq!(
                Diagnostic::with_arguments(message, arguments.iter().copied())
                    .render()
                    .unwrap(),
                expected,
                "TS{code}"
            );
        }
    }

    #[test]
    fn directive_and_related_diagnostics_keep_upstream_categories_and_flags() {
        let unused_directive = message_by_code(2578).unwrap();
        assert_eq!(unused_directive.category(), Category::Error);
        assert_eq!(
            unused_directive.text(),
            "Unused '@ts-expect-error' directive."
        );
        assert!(!unused_directive.reports_unnecessary());
        assert!(!unused_directive.reports_deprecated());

        let missing_argument = message_by_code(6210).unwrap();
        assert_eq!(missing_argument.category(), Category::Message);
        assert_eq!(
            Diagnostic::with_arguments(missing_argument, ["right"])
                .render()
                .unwrap(),
            "An argument for 'right' was not provided."
        );

        let property_origin = message_by_code(6500).unwrap();
        assert_eq!(property_origin.category(), Category::Message);
        assert_eq!(
            Diagnostic::with_arguments(property_origin, ["value", "Target"])
                .render()
                .unwrap(),
            "The expected type comes from property 'value' which is declared here on type 'Target'"
        );

        let elided = message_by_code(2202).unwrap();
        assert!(elided.elided_in_compatibility_pyramid());
        assert!(!missing_argument.elided_in_compatibility_pyramid());
    }

    #[test]
    fn diagnostics_render_numbered_arguments() {
        let message = message_by_code(1007).unwrap();
        let diagnostic = Diagnostic::with_arguments(message, ["{", "}"]);
        assert_eq!(
            diagnostic.render().unwrap(),
            "The parser expected to find a '}' to match the '{' token here."
        );
        assert_eq!(diagnostic.code(), 1007);
    }

    #[test]
    fn diagnostics_render_placeholders_inside_literal_braces() {
        let diagnostic =
            Diagnostic::with_arguments(message_by_code(2613).unwrap(), ["./module", "namedExport"]);
        assert_eq!(
            diagnostic.render().unwrap(),
            "Module './module' has no default export. Did you mean to use 'import { namedExport } from ./module' instead?"
        );
    }

    #[test]
    fn diagnostics_report_missing_numbered_arguments() {
        let diagnostic = Diagnostic::with_arguments(message_by_code(1007).unwrap(), ["{"]);
        let error = diagnostic.render().unwrap_err();
        assert_eq!(error.code, 1007);
        assert_eq!(error.argument_index, 1);
    }

    #[test]
    fn diagnostics_render_indented_message_details() {
        let message = message_by_code(2322).unwrap();
        let diagnostic = Diagnostic::with_arguments(message, ["source", "target"])
            .with_details(["  Types of parameters are incompatible."]);
        assert_eq!(
            diagnostic.render().unwrap(),
            concat!(
                "Type 'source' is not assignable to type 'target'.\n",
                "  Types of parameters are incompatible.",
            )
        );
    }

    #[test]
    fn lookup_by_key_uses_generated_key() {
        assert_eq!(
            message_by_key("Identifier_expected_1003").unwrap().code(),
            1003
        );
        assert!(message_by_code(u32::MAX).is_none());
    }

    /// `message_by_key` keeps the first message of a key; with unique keys
    /// that is the message Go's `messagesByKey` gives.
    #[test]
    fn catalog_keys_are_unique() {
        let mut seen = rustc_hash::FxHashSet::default();
        for message in CATALOG.iter() {
            assert!(
                seen.insert(message.key()),
                "duplicate key {}",
                message.key()
            );
        }
    }

    #[test]
    fn lookup_by_key_finds_every_message() {
        for message in CATALOG.iter() {
            assert!(std::ptr::eq(
                message_by_key(&message.key()).unwrap(),
                message
            ));
        }
        assert!(message_by_key("").is_none());
        assert!(message_by_key("Not_a_message_0").is_none());
    }
}
