//! Lone surrogates in compile-time string text.
//!
//! JavaScript strings are UTF-16 code units, and a literal such as `"\ud800"`
//! holds an unpaired surrogate. The compiler keeps literal text in Rust
//! `String`s, which can't, so the lexer escapes it: a lone surrogate is
//! [`MARKER`] followed by a code point in Supplementary Private Use Area-B
//! that names it, and a genuine [`MARKER`] is written twice. Codegen turns the
//! text back into code units with [`literal_units`].

/// A noncharacter, so real text rarely holds it.
const MARKER: char = '\u{10FFFE}';
/// The code point after [`MARKER`] that names U+D800; U+DFFF is 0x7FF above.
const SURROGATE_BASE: u32 = 0x10_0000;
const SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDFFF;
/// The UTF-16 code units that literal text stands for.
pub(crate) fn literal_units(text: &str) -> Vec<u16> {
    let mut units = Vec::with_capacity(text.len());
    extend_literal_units(&mut units, text);
    units
}

/// Appends the UTF-16 units of `c` (`char::encode_utf16` without its
/// buffer, which the production lints forbid, and without an allocation).
fn extend_utf16(units: &mut Vec<u16>, c: char) {
    let code = u32::from(c);
    match code.checked_sub(0x1_0000) {
        // A scalar value of the basic plane is its one unit.
        None => units.extend(u16::try_from(code).ok()),
        // Otherwise below 2^20: the high ten bits, then the low ten.
        Some(offset) => {
            let high = offset.checked_shr(10).unwrap_or_default();
            units.extend(u16::try_from(0xD800 | high).ok());
            units.extend(u16::try_from(0xDC00 | (offset & 0x3FF)).ok());
        }
    }
}

fn extend_literal_units(units: &mut Vec<u16>, text: &str) {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != MARKER {
            extend_utf16(units, c);
            continue;
        }
        let next = chars.next();
        if let Some(unit) = next.and_then(named_surrogate) {
            units.push(unit);
            continue;
        }
        // Doubled, or not followed by a named surrogate, the marker stands for
        // itself.
        extend_utf16(units, MARKER);
        if let Some(c) = next.filter(|c| *c != MARKER) {
            extend_utf16(units, c);
        }
    }
}

/// The characters literal text stands for, with each lone surrogate as `Err`
/// of its code unit, for printing the text back as source.
pub(crate) fn literal_chars(text: &str) -> impl Iterator<Item = Result<char, u16>> {
    char::decode_utf16(literal_units(text)).map(|c| c.map_err(|lone| lone.unpaired_surrogate()))
}

/// The surrogate a code point after [`MARKER`] names, if it names one.
fn named_surrogate(named: char) -> Option<u16> {
    let offset = u32::from(named).checked_sub(SURROGATE_BASE)?;
    let unit = offset.checked_add(0xD800)?;
    SURROGATES
        .contains(&unit)
        .then(|| u16::try_from(unit).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_units_are_the_standard_encoding() {
        for c in [
            '\0',
            'a',
            '\u{7F}',
            '\u{800}',
            '\u{D7FF}',
            '\u{E000}',
            '\u{FDD0}',
            '\u{FFFF}',
            '\u{10000}',
            '\u{1F600}',
            '\u{10FFFE}',
            '\u{10FFFF}',
        ] {
            let mut units = Vec::new();
            extend_utf16(&mut units, c);
            assert_eq!(
                units,
                c.to_string().encode_utf16().collect::<Vec<_>>(),
                "{c:?}"
            );
        }
    }
}
