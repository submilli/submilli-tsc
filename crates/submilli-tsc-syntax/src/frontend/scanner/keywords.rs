//! Keyword and punctuation tables, and the fast identifier-to-keyword lookup.

use crate::frontend::prelude::*;

// ---------------------------------------------------------------------------
// Keyword and token tables.
// ---------------------------------------------------------------------------

/// Go `textToKeyword` map, in Go source order.
pub(crate) static TEXT_TO_KEYWORD: &[(&str, SyntaxKind)] = &[
    ("abstract", SyntaxKind::AbstractKeyword),
    ("accessor", SyntaxKind::AccessorKeyword),
    ("any", SyntaxKind::AnyKeyword),
    ("as", SyntaxKind::AsKeyword),
    ("asserts", SyntaxKind::AssertsKeyword),
    ("assert", SyntaxKind::AssertKeyword),
    ("bigint", SyntaxKind::BigIntKeyword),
    ("boolean", SyntaxKind::BooleanKeyword),
    ("break", SyntaxKind::BreakKeyword),
    ("case", SyntaxKind::CaseKeyword),
    ("catch", SyntaxKind::CatchKeyword),
    ("class", SyntaxKind::ClassKeyword),
    ("continue", SyntaxKind::ContinueKeyword),
    ("const", SyntaxKind::ConstKeyword),
    ("constructor", SyntaxKind::ConstructorKeyword),
    ("debugger", SyntaxKind::DebuggerKeyword),
    ("declare", SyntaxKind::DeclareKeyword),
    ("default", SyntaxKind::DefaultKeyword),
    ("defer", SyntaxKind::DeferKeyword),
    ("delete", SyntaxKind::DeleteKeyword),
    ("do", SyntaxKind::DoKeyword),
    ("else", SyntaxKind::ElseKeyword),
    ("enum", SyntaxKind::EnumKeyword),
    ("export", SyntaxKind::ExportKeyword),
    ("extends", SyntaxKind::ExtendsKeyword),
    ("false", SyntaxKind::FalseKeyword),
    ("finally", SyntaxKind::FinallyKeyword),
    ("for", SyntaxKind::ForKeyword),
    ("from", SyntaxKind::FromKeyword),
    ("function", SyntaxKind::FunctionKeyword),
    ("get", SyntaxKind::GetKeyword),
    ("if", SyntaxKind::IfKeyword),
    ("immediate", SyntaxKind::ImmediateKeyword),
    ("implements", SyntaxKind::ImplementsKeyword),
    ("import", SyntaxKind::ImportKeyword),
    ("in", SyntaxKind::InKeyword),
    ("infer", SyntaxKind::InferKeyword),
    ("instanceof", SyntaxKind::InstanceOfKeyword),
    ("interface", SyntaxKind::InterfaceKeyword),
    ("intrinsic", SyntaxKind::IntrinsicKeyword),
    ("is", SyntaxKind::IsKeyword),
    ("keyof", SyntaxKind::KeyOfKeyword),
    ("let", SyntaxKind::LetKeyword),
    ("module", SyntaxKind::ModuleKeyword),
    ("namespace", SyntaxKind::NamespaceKeyword),
    ("never", SyntaxKind::NeverKeyword),
    ("new", SyntaxKind::NewKeyword),
    ("null", SyntaxKind::NullKeyword),
    ("number", SyntaxKind::NumberKeyword),
    ("object", SyntaxKind::ObjectKeyword),
    ("package", SyntaxKind::PackageKeyword),
    ("private", SyntaxKind::PrivateKeyword),
    ("protected", SyntaxKind::ProtectedKeyword),
    ("public", SyntaxKind::PublicKeyword),
    ("override", SyntaxKind::OverrideKeyword),
    ("out", SyntaxKind::OutKeyword),
    ("readonly", SyntaxKind::ReadonlyKeyword),
    ("require", SyntaxKind::RequireKeyword),
    ("global", SyntaxKind::GlobalKeyword),
    ("return", SyntaxKind::ReturnKeyword),
    ("satisfies", SyntaxKind::SatisfiesKeyword),
    ("set", SyntaxKind::SetKeyword),
    ("source", SyntaxKind::SourceKeyword),
    ("static", SyntaxKind::StaticKeyword),
    ("string", SyntaxKind::StringKeyword),
    ("super", SyntaxKind::SuperKeyword),
    ("switch", SyntaxKind::SwitchKeyword),
    ("symbol", SyntaxKind::SymbolKeyword),
    ("this", SyntaxKind::ThisKeyword),
    ("throw", SyntaxKind::ThrowKeyword),
    ("true", SyntaxKind::TrueKeyword),
    ("try", SyntaxKind::TryKeyword),
    ("type", SyntaxKind::TypeKeyword),
    ("typeof", SyntaxKind::TypeOfKeyword),
    ("undefined", SyntaxKind::UndefinedKeyword),
    ("unique", SyntaxKind::UniqueKeyword),
    ("unknown", SyntaxKind::UnknownKeyword),
    ("using", SyntaxKind::UsingKeyword),
    ("var", SyntaxKind::VarKeyword),
    ("void", SyntaxKind::VoidKeyword),
    ("while", SyntaxKind::WhileKeyword),
    ("with", SyntaxKind::WithKeyword),
    ("yield", SyntaxKind::YieldKeyword),
    ("async", SyntaxKind::AsyncKeyword),
    ("await", SyntaxKind::AwaitKeyword),
    ("of", SyntaxKind::OfKeyword),
];

/// Go `textToToken` punctuation entries. Go copies `textToKeyword` into the
/// same map; `string_to_token` and `TOKEN_TO_TEXT` read both tables.
pub(crate) static TEXT_TO_PUNCTUATION: &[(&str, SyntaxKind)] = &[
    ("{", SyntaxKind::OpenBraceToken),
    ("}", SyntaxKind::CloseBraceToken),
    ("(", SyntaxKind::OpenParenToken),
    (")", SyntaxKind::CloseParenToken),
    ("[", SyntaxKind::OpenBracketToken),
    ("]", SyntaxKind::CloseBracketToken),
    (".", SyntaxKind::DotToken),
    ("...", SyntaxKind::DotDotDotToken),
    (";", SyntaxKind::SemicolonToken),
    (",", SyntaxKind::CommaToken),
    ("<", SyntaxKind::LessThanToken),
    (">", SyntaxKind::GreaterThanToken),
    ("<=", SyntaxKind::LessThanEqualsToken),
    (">=", SyntaxKind::GreaterThanEqualsToken),
    ("==", SyntaxKind::EqualsEqualsToken),
    ("!=", SyntaxKind::ExclamationEqualsToken),
    ("===", SyntaxKind::EqualsEqualsEqualsToken),
    ("!==", SyntaxKind::ExclamationEqualsEqualsToken),
    ("=>", SyntaxKind::EqualsGreaterThanToken),
    ("+", SyntaxKind::PlusToken),
    ("-", SyntaxKind::MinusToken),
    ("**", SyntaxKind::AsteriskAsteriskToken),
    ("*", SyntaxKind::AsteriskToken),
    ("/", SyntaxKind::SlashToken),
    ("%", SyntaxKind::PercentToken),
    ("++", SyntaxKind::PlusPlusToken),
    ("--", SyntaxKind::MinusMinusToken),
    ("<<", SyntaxKind::LessThanLessThanToken),
    (">>", SyntaxKind::GreaterThanGreaterThanToken),
    (">>>", SyntaxKind::GreaterThanGreaterThanGreaterThanToken),
    ("&", SyntaxKind::AmpersandToken),
    ("|", SyntaxKind::BarToken),
    ("^", SyntaxKind::CaretToken),
    ("!", SyntaxKind::ExclamationToken),
    ("~", SyntaxKind::TildeToken),
    ("&&", SyntaxKind::AmpersandAmpersandToken),
    ("||", SyntaxKind::BarBarToken),
    ("?", SyntaxKind::QuestionToken),
    ("??", SyntaxKind::QuestionQuestionToken),
    ("?.", SyntaxKind::QuestionDotToken),
    (":", SyntaxKind::ColonToken),
    ("=", SyntaxKind::EqualsToken),
    ("+=", SyntaxKind::PlusEqualsToken),
    ("-=", SyntaxKind::MinusEqualsToken),
    ("*=", SyntaxKind::AsteriskEqualsToken),
    ("**=", SyntaxKind::AsteriskAsteriskEqualsToken),
    ("/=", SyntaxKind::SlashEqualsToken),
    ("%=", SyntaxKind::PercentEqualsToken),
    ("<<=", SyntaxKind::LessThanLessThanEqualsToken),
    (">>=", SyntaxKind::GreaterThanGreaterThanEqualsToken),
    (
        ">>>=",
        SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken,
    ),
    ("&=", SyntaxKind::AmpersandEqualsToken),
    ("|=", SyntaxKind::BarEqualsToken),
    ("^=", SyntaxKind::CaretEqualsToken),
    ("||=", SyntaxKind::BarBarEqualsToken),
    ("&&=", SyntaxKind::AmpersandAmpersandEqualsToken),
    ("??=", SyntaxKind::QuestionQuestionEqualsToken),
    ("@", SyntaxKind::AtToken),
    ("#", SyntaxKind::HashToken),
    ("`", SyntaxKind::BacktickToken),
];

/// Go `textToKeyword[text]`. Returns `SyntaxKind::Unknown` (the Go zero
/// value) on a miss.
// PERF: a match on the length, then on the bytes, so a lookup does not hash
// the text. It holds the same entries as `TEXT_TO_KEYWORD`
// (`tests::text_to_keyword_matches_table` checks this). `crate::scanner_util`
// uses it too.
pub(crate) fn text_to_keyword(text: &str) -> SyntaxKind {
    use crate::astdata::SyntaxKind as K;
    let b = text.as_bytes();
    match b.len() {
        2 => match b {
            b"as" => K::AsKeyword,
            b"do" => K::DoKeyword,
            b"if" => K::IfKeyword,
            b"in" => K::InKeyword,
            b"is" => K::IsKeyword,
            b"of" => K::OfKeyword,
            _ => K::Unknown,
        },
        3 => match b {
            b"any" => K::AnyKeyword,
            b"for" => K::ForKeyword,
            b"get" => K::GetKeyword,
            b"let" => K::LetKeyword,
            b"new" => K::NewKeyword,
            b"out" => K::OutKeyword,
            b"set" => K::SetKeyword,
            b"try" => K::TryKeyword,
            b"var" => K::VarKeyword,
            _ => K::Unknown,
        },
        4 => match b {
            b"case" => K::CaseKeyword,
            b"else" => K::ElseKeyword,
            b"enum" => K::EnumKeyword,
            b"from" => K::FromKeyword,
            b"null" => K::NullKeyword,
            b"this" => K::ThisKeyword,
            b"true" => K::TrueKeyword,
            b"type" => K::TypeKeyword,
            b"void" => K::VoidKeyword,
            b"with" => K::WithKeyword,
            _ => K::Unknown,
        },
        5 => match b {
            b"async" => K::AsyncKeyword,
            b"await" => K::AwaitKeyword,
            b"break" => K::BreakKeyword,
            b"catch" => K::CatchKeyword,
            b"class" => K::ClassKeyword,
            b"const" => K::ConstKeyword,
            b"defer" => K::DeferKeyword,
            b"false" => K::FalseKeyword,
            b"infer" => K::InferKeyword,
            b"keyof" => K::KeyOfKeyword,
            b"never" => K::NeverKeyword,
            b"super" => K::SuperKeyword,
            b"throw" => K::ThrowKeyword,
            b"using" => K::UsingKeyword,
            b"while" => K::WhileKeyword,
            b"yield" => K::YieldKeyword,
            _ => K::Unknown,
        },
        6 => match b {
            b"assert" => K::AssertKeyword,
            b"bigint" => K::BigIntKeyword,
            b"delete" => K::DeleteKeyword,
            b"export" => K::ExportKeyword,
            b"global" => K::GlobalKeyword,
            b"import" => K::ImportKeyword,
            b"module" => K::ModuleKeyword,
            b"number" => K::NumberKeyword,
            b"object" => K::ObjectKeyword,
            b"public" => K::PublicKeyword,
            b"return" => K::ReturnKeyword,
            b"source" => K::SourceKeyword,
            b"static" => K::StaticKeyword,
            b"string" => K::StringKeyword,
            b"switch" => K::SwitchKeyword,
            b"symbol" => K::SymbolKeyword,
            b"typeof" => K::TypeOfKeyword,
            b"unique" => K::UniqueKeyword,
            _ => K::Unknown,
        },
        7 => match b {
            b"asserts" => K::AssertsKeyword,
            b"boolean" => K::BooleanKeyword,
            b"declare" => K::DeclareKeyword,
            b"default" => K::DefaultKeyword,
            b"extends" => K::ExtendsKeyword,
            b"finally" => K::FinallyKeyword,
            b"package" => K::PackageKeyword,
            b"private" => K::PrivateKeyword,
            b"require" => K::RequireKeyword,
            b"unknown" => K::UnknownKeyword,
            _ => K::Unknown,
        },
        8 => match b {
            b"abstract" => K::AbstractKeyword,
            b"accessor" => K::AccessorKeyword,
            b"continue" => K::ContinueKeyword,
            b"debugger" => K::DebuggerKeyword,
            b"function" => K::FunctionKeyword,
            b"override" => K::OverrideKeyword,
            b"readonly" => K::ReadonlyKeyword,
            _ => K::Unknown,
        },
        9 => match b {
            b"immediate" => K::ImmediateKeyword,
            b"interface" => K::InterfaceKeyword,
            b"intrinsic" => K::IntrinsicKeyword,
            b"namespace" => K::NamespaceKeyword,
            b"protected" => K::ProtectedKeyword,
            b"satisfies" => K::SatisfiesKeyword,
            b"undefined" => K::UndefinedKeyword,
            _ => K::Unknown,
        },
        10 => match b {
            b"implements" => K::ImplementsKeyword,
            b"instanceof" => K::InstanceOfKeyword,
            _ => K::Unknown,
        },
        11 => match b {
            b"constructor" => K::ConstructorKeyword,
            _ => K::Unknown,
        },
        _ => K::Unknown,
    }
}

/// Whether `b` continues an ASCII identifier: a letter, a digit, `_` or
/// `$`. Bytes >= 0x80 are false, so a scan stops there like
/// `scan_ascii_while`.
#[inline(always)]
pub(in crate::frontend) const fn is_ascii_ident_part(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

/// Whether `b` starts an ASCII identifier on Go's fast path: a letter, `_`
/// or `$`.
#[inline(always)]
pub(in crate::frontend) const fn is_ascii_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

/// The bytes that `Scanner::scan_ascii_identifier` reads in one window.
pub(in crate::frontend) const IDENT_WINDOW: usize = 16;

/// Go `GetIdentifierToken` of the ASCII identifier of `len` bytes at the
/// start of `window` (`len` is at least 1, and more than 16 only when the
/// name runs past the window).
// PERF: scanintern1 C2. One probe of `KEYWORD_SLOTS` with the name's bytes
// as two zero-padded words, in place of the `text_to_keyword` compare chain
// (26 instructions per call on the VS Code load).
#[inline(always)]
pub(in crate::frontend) fn window_identifier_token(
    window: &[u8; IDENT_WINDOW],
    len: usize,
) -> SyntaxKind {
    // Go: `len(str) >= 2 && len(str) <= 12 && str[0] >= 'a' && str[0] <= 'z'`,
    // then `textToKeyword[str]`.
    if !(2..=12).contains(&len) || !window.first().is_some_and(u8::is_ascii_lowercase) {
        return SyntaxKind::Identifier;
    }
    let Some(&(lo_mask, hi_mask)) = KEYWORD_WORD_MASKS.get(len) else {
        return SyntaxKind::Identifier;
    };
    let (lo, hi) = window_words(window);
    let (lo, hi) = (lo & lo_mask, hi & hi_mask);
    let Some(slot) = KEYWORD_SLOTS.get(keyword_slot(lo)) else {
        return SyntaxKind::Identifier;
    };
    // A name has no zero byte, so equal padded words mean an equal text.
    if slot.lo == lo && slot.hi == hi {
        slot.kind
    } else {
        SyntaxKind::Identifier
    }
}

/// A `KEYWORD_SLOTS` entry: the keyword's bytes as two zero-padded
/// little-endian words (bytes 0 to 7, bytes 8 to 15) and its kind. An empty
/// slot has `lo` 0, which no name of 2 or more bytes has.
#[derive(Clone, Copy)]
struct KeywordSlot {
    lo: u64,
    hi: u64,
    kind: SyntaxKind,
}

/// `log2` of the `KEYWORD_SLOTS` length.
const KEYWORD_SLOT_BITS: u32 = 8;

/// The multiplier of `keyword_slot`. A search found that it gives each of
/// the 86 keywords its own slot. The build of `KEYWORD_SLOTS` checks this,
/// so a new keyword that shares a slot stops the compile (search again).
const KEYWORD_SLOT_MUL: u64 = 0x686a_c588_6dd9_fa39;

/// The `KEYWORD_SLOTS` index of the padded first word `lo` of a text: its
/// top `KEYWORD_SLOT_BITS` bits after the multiply, which is its top byte.
#[inline(always)]
const fn keyword_slot(lo: u64) -> usize {
    let [.., top] = lo.wrapping_mul(KEYWORD_SLOT_MUL).to_le_bytes();
    top as usize
}

// `keyword_slot` takes the top byte: the slots are indexed by 8 bits.
#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(KEYWORD_SLOT_BITS == 8);

/// The two little-endian words of a window: bytes 0 to 7 and 8 to 15.
#[inline(always)]
const fn window_words(window: &[u8; IDENT_WINDOW]) -> (u64, u64) {
    let [
        a0,
        a1,
        a2,
        a3,
        a4,
        a5,
        a6,
        a7,
        b0,
        b1,
        b2,
        b3,
        b4,
        b5,
        b6,
        b7,
    ] = *window;
    (
        u64::from_le_bytes([a0, a1, a2, a3, a4, a5, a6, a7]),
        u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]),
    )
}

/// The two padded words of `text` (`KeywordSlot`): its first 16 bytes,
/// zero-padded.
const fn keyword_words(text: &[u8]) -> (u64, u64) {
    let mut window = [0u8; IDENT_WINDOW];
    let mut from = text;
    let mut to: &mut [u8] = &mut window;
    while let ([byte, rest_from @ ..], [slot, rest_to @ ..]) = (from, to) {
        *slot = *byte;
        from = rest_from;
        to = rest_to;
    }
    window_words(&window)
}

/// Whether `window_identifier_token` can look `text` up: 2 to 12 bytes that
/// start with a lowercase letter.
const fn is_window_keyword(text: &[u8]) -> bool {
    match text {
        [first, ..] => text.len() >= 2 && text.len() <= 12 && first.is_ascii_lowercase(),
        [] => false,
    }
}

/// Whether each keyword can be looked up and has its own `KEYWORD_SLOTS`
/// slot, which the build of the table relies on.
const fn keyword_slots_are_distinct() -> bool {
    let mut seen = [false; 1 << KEYWORD_SLOT_BITS];
    let mut keywords = TEXT_TO_KEYWORD;
    while let [(text, _), rest @ ..] = keywords {
        if !is_window_keyword(text.as_bytes()) {
            return false;
        }
        let (lo, _) = keyword_words(text.as_bytes());
        let Some((_, [taken, ..])) = seen.split_at_mut_checked(keyword_slot(lo)) else {
            return false;
        };
        if *taken {
            return false;
        }
        *taken = true;
        keywords = rest;
    }
    true
}

// A new keyword that shares a slot with another stops the compile: search
// `KEYWORD_SLOT_MUL` again.
#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(keyword_slots_are_distinct());

/// Go `textToKeyword` as a table with one slot per keyword
/// (`keyword_slot`; `keyword_slots_are_distinct`).
static KEYWORD_SLOTS: [KeywordSlot; 1 << KEYWORD_SLOT_BITS] = {
    let empty = KeywordSlot {
        lo: 0,
        hi: 0,
        kind: SyntaxKind::Identifier,
    };
    let mut slots = [empty; 1 << KEYWORD_SLOT_BITS];
    let mut keywords = TEXT_TO_KEYWORD;
    while let [(text, kind), rest @ ..] = keywords {
        let (lo, hi) = keyword_words(text.as_bytes());
        if let Some((_, [slot, ..])) = slots.split_at_mut_checked(keyword_slot(lo)) {
            *slot = KeywordSlot {
                lo,
                hi,
                kind: *kind,
            };
        }
        keywords = rest;
    }
    slots
};

/// The mask of the low `bytes` bytes of a word: all of it from 8 bytes on.
const fn low_bytes_mask(bytes: u32) -> u64 {
    match u64::MAX.checked_shr(64u32.saturating_sub(bytes.saturating_mul(8))) {
        Some(mask) => mask,
        None => 0,
    }
}

/// The masks that keep the first `len` bytes of the two window words, by
/// `len` (0 to 16).
static KEYWORD_WORD_MASKS: [(u64, u64); IDENT_WINDOW + 1] = {
    const fn masks(len: u32) -> (u64, u64) {
        (low_bytes_mask(len), low_bytes_mask(len.saturating_sub(8)))
    }
    [
        masks(0),
        masks(1),
        masks(2),
        masks(3),
        masks(4),
        masks(5),
        masks(6),
        masks(7),
        masks(8),
        masks(9),
        masks(10),
        masks(11),
        masks(12),
        masks(13),
        masks(14),
        masks(15),
        masks(16),
    ]
};
