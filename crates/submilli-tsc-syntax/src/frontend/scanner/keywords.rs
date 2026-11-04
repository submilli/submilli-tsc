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
/// same map; `text_to_token` checks both tables.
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

/// Go `kind, ok := textToToken[text]`.
pub(crate) fn text_to_token(text: &str) -> Option<SyntaxKind> {
    static MAP: std::sync::OnceLock<FxHashMap<&'static str, SyntaxKind>> =
        std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut m: FxHashMap<&'static str, SyntaxKind> =
            TEXT_TO_PUNCTUATION.iter().copied().collect();
        // Go: maps.Copy(m, textToKeyword)
        m.extend(TEXT_TO_KEYWORD.iter().copied());
        m
    })
    .get(text)
    .copied()
}

/// The bytes that continue an ASCII identifier: letters, digits, `_`, `$`.
/// Bytes >= 0x80 are false, so a scan stops there like `scan_ascii_while`.
pub(in crate::frontend) static ASCII_IDENT_PART: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < 128 {
        let b = i as u8;
        table[i] = b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
        i += 1;
    }
    table
};

/// The bytes that start an ASCII identifier on Go's fast path: letters, `_`,
/// `$`.
pub(in crate::frontend) static ASCII_IDENT_START: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < 128 {
        let b = i as u8;
        table[i] = b.is_ascii_alphabetic() || b == b'_' || b == b'$';
        i += 1;
    }
    table
};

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
    if !(2..=12).contains(&len) || !window[0].is_ascii_lowercase() {
        return SyntaxKind::Identifier;
    }
    let (lo_mask, hi_mask) = KEYWORD_WORD_MASKS[len];
    let word = u128::from_le_bytes(*window);
    let lo = word as u64 & lo_mask;
    let hi = (word >> 64) as u64 & hi_mask;
    let slot = &KEYWORD_SLOTS[keyword_slot(lo)];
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

/// The `KEYWORD_SLOTS` index of the padded first word `lo` of a text.
#[inline(always)]
const fn keyword_slot(lo: u64) -> usize {
    (lo.wrapping_mul(KEYWORD_SLOT_MUL) >> (64 - KEYWORD_SLOT_BITS)) as usize
}

/// The two padded words of `text` (`KeywordSlot`), at most 16 bytes.
const fn keyword_words(text: &[u8]) -> (u64, u64) {
    let (mut lo, mut hi) = (0u64, 0u64);
    let mut i = 0;
    while i < text.len() {
        if i < 8 {
            lo |= (text[i] as u64) << (8 * i);
        } else {
            hi |= (text[i] as u64) << (8 * (i - 8));
        }
        i += 1;
    }
    (lo, hi)
}

/// Go `textToKeyword` as a table with one slot per keyword
/// (`keyword_slot`).
static KEYWORD_SLOTS: [KeywordSlot; 1 << KEYWORD_SLOT_BITS] = {
    let empty = KeywordSlot {
        lo: 0,
        hi: 0,
        kind: SyntaxKind::Identifier,
    };
    let mut slots = [empty; 1 << KEYWORD_SLOT_BITS];
    let mut i = 0;
    while i < TEXT_TO_KEYWORD.len() {
        let (text, kind) = TEXT_TO_KEYWORD[i];
        let bytes = text.as_bytes();
        // `window_identifier_token` looks up names of 2 to 12 bytes that
        // start with a lowercase letter.
        assert!(bytes.len() >= 2 && bytes.len() <= 12 && bytes[0].is_ascii_lowercase());
        let (lo, hi) = keyword_words(bytes);
        let slot = keyword_slot(lo);
        assert!(
            slots[slot].lo == 0,
            "two keywords share a KEYWORD_SLOTS slot"
        );
        slots[slot] = KeywordSlot { lo, hi, kind };
        i += 1;
    }
    slots
};

/// The masks that keep the first `len` bytes of the two window words, by
/// `len` (0 to 16).
static KEYWORD_WORD_MASKS: [(u64, u64); IDENT_WINDOW + 1] = {
    let mut masks = [(0u64, 0u64); IDENT_WINDOW + 1];
    let mut len = 1;
    while len <= IDENT_WINDOW {
        masks[len] = if len < 8 {
            ((1u64 << (8 * len)) - 1, 0)
        } else if len == 8 {
            (u64::MAX, 0)
        } else if len < 16 {
            (u64::MAX, (1u64 << (8 * (len - 8))) - 1)
        } else {
            (u64::MAX, u64::MAX)
        };
        len += 1;
    }
    masks
};
