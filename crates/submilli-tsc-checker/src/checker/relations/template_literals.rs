//! Template literal types: matching, and inference from their literal parts.

use crate::prelude::*;
use smallvec::SmallVec;
use std::borrow::Cow;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:2355 templateLiteralTypesDefinitelyUnrelated
    pub fn template_literal_types_definitely_unrelated(
        &self,
        source: &TemplateLiteralType,
        target: &TemplateLiteralType,
    ) -> bool {
        // Two template literal types with differences in their starting or ending text spans are definitely unrelated.
        // PORT: Go slices strings by byte, so this compares the Go bytes of
        // the port forms (see `scanner_util::GO_STRING_MARKER`).
        let source_start = go_bytes_of(&source.texts[0], source.go_plain);
        let target_start = go_bytes_of(&target.texts[0], target.go_plain);
        let source_end = go_bytes_of(&source.texts[source.texts.len() - 1], source.go_plain);
        let target_end = go_bytes_of(&target.texts[target.texts.len() - 1], target.go_plain);
        let start_len = source_start.len().min(target_start.len());
        let end_len = source_end.len().min(target_end.len());
        source_start[..start_len] != target_start[..start_len]
            || source_end[source_end.len() - end_len..] != target_end[target_end.len() - end_len..]
    }

    // PORT: perf (chkmid1), no Go function. True when the string literal
    // `source` fails the start and end text test of Go
    // `inferFromLiteralPartsToTemplateLiteral` against the template literal
    // type `target`, so `is_type_matched_by_template_literal_type` is false.
    // Most pairs fail there and Go makes no type before the test, so a
    // caller tests it first and clones the template only when it passes.
    pub fn string_literal_misses_template_literal_ends(
        &self,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        let target = self.ty(target).as_template_literal_type();
        let value = go_bytes_of(
            self.get_string_literal_value_ref(source),
            self.string_literal_go_plain(source),
        );
        !literal_part_ends_match(
            &value,
            &value,
            true,
            &go_bytes_of(&target.texts[0], target.go_plain),
            &go_bytes_of(&target.texts[target.texts.len() - 1], target.go_plain),
        )
    }

    // PORT: perf (perffu1), no Go function. True when Go
    // `inferTypesFromTemplateLiteralType(source, target)` returns nil before
    // it makes a type: `source` is not a string or template literal type, or
    // it fails the start and end text test of
    // `inferFromLiteralPartsToTemplateLiteral`. Then
    // `is_type_matched_by_template_literal_type` is false, so a caller tests
    // this before it clones the template literal type `target`.
    pub fn template_literal_match_fails_early(&self, source: TypeId, target: TypeId) -> bool {
        let flags = self.ty(source).flags;
        if flags.intersects(TypeFlags::STRING_LITERAL) {
            return self.string_literal_misses_template_literal_ends(source, target);
        }
        if !flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            return true;
        }
        let source = self.ty(source).as_template_literal_type();
        let target = self.ty(target).as_template_literal_type();
        if source.texts == target.texts {
            return false;
        }
        !literal_part_ends_match(
            &go_bytes_of(&source.texts[0], source.go_plain),
            &go_bytes_of(&source.texts[source.texts.len() - 1], source.go_plain),
            source.texts.len() == 1,
            &go_bytes_of(&target.texts[0], target.go_plain),
            &go_bytes_of(&target.texts[target.texts.len() - 1], target.go_plain),
        )
    }

    /// Pushes onto `out`, in list order, each type of `templates` that the
    /// string literal `source` can match: every string mapping, and every
    /// template literal whose start and end text test it passes (the
    /// opposite of `string_literal_misses_template_literal_ends`). `ends`
    /// holds the end texts of `templates`.
    pub(crate) fn template_candidates_of_string_literal(
        &self,
        source: TypeId,
        templates: &[TypeId],
        ends: &TemplateLiteralEnds,
        out: &mut SmallVec<[TypeId; 4]>,
    ) {
        let value = go_bytes_of(
            self.get_string_literal_value_ref(source),
            self.string_literal_go_plain(source),
        );
        for (&template, span) in templates.iter().zip(&ends.spans) {
            let Some((offset, start_len, end_len)) = *span else {
                out.push(template);
                continue;
            };
            let start = &ends.bytes[offset..offset + start_len];
            let end = &ends.bytes[offset + start_len..offset + start_len + end_len];
            // The first byte of each text rejects most pairs without a
            // `memcmp` call. The length test comes first, so `value` has
            // those bytes when a text is not empty.
            if value.len() >= start_len + end_len
                && start.first().is_none_or(|b| value[0] == *b)
                && end.last().is_none_or(|b| value[value.len() - 1] == *b)
                && literal_part_ends_match(&value, &value, true, start, end)
            {
                out.push(template);
            }
        }
    }

    // Go: checker/relater.go:2366 isTypeMatchedByTemplateLiteralType
    pub fn is_type_matched_by_template_literal_type(
        &mut self,
        source: TypeId,
        target: &TemplateLiteralType,
        compare_types: &mut dyn FnMut(&mut Checker, TypeId, TypeId, bool) -> Ternary,
    ) -> bool {
        let inferences =
            self.infer_types_from_template_literal_type(source, target, &mut *compare_types);
        // PORT: Go checks `inferences != nil`. A non-nil result is never empty, so
        // an empty Vec stands for nil.
        if !inferences.is_empty() {
            for (i, &inference) in inferences.iter().enumerate() {
                if !self.is_valid_type_for_template_literal_placeholder(
                    inference,
                    target.types[i],
                    &mut *compare_types,
                ) {
                    return false;
                }
            }
            return true;
        }
        false
    }

    // Go: checker/relater.go:2379 inferTypesFromTemplateLiteralType
    // PORT: returns an empty list where Go returns nil. Go never returns a
    // non-nil empty slice here (a match always records at least one type).
    pub fn infer_types_from_template_literal_type(
        &mut self,
        source: TypeId,
        target: &TemplateLiteralType,
        compare_types: &mut dyn FnMut(&mut Checker, TypeId, TypeId, bool) -> Ternary,
    ) -> TemplateLiteralInferences {
        let flags = self.ty(source).flags;
        if flags.intersects(TypeFlags::STRING_LITERAL) {
            // PORT: perf. Go passes `[]string{getStringLiteralValue(source)}`.
            // Here the text is matched in place and read again from the type
            // for each match, so the literal is not cloned. The types are
            // made in the same order as Go `addMatch` makes them.
            // The texts are matched on their Go bytes (see
            // `infer_from_literal_parts_to_template_literal`).
            // PERF: when the value and the target texts have no marker
            // (`go_plain`), they are their own Go bytes and are not converted.
            let source_plain = self.string_literal_go_plain(source);
            let mut spans = LiteralPartMatches::new();
            let source_bytes = [go_bytes_of(
                self.get_string_literal_value_ref(source),
                source_plain,
            )];
            let matched = if target.go_plain {
                match_literal_parts_to_template_literal(&source_bytes, &target.texts, &mut spans)
            } else {
                match_literal_parts_to_template_literal(
                    &source_bytes,
                    &go_string_bytes_list(&target.texts),
                    &mut spans,
                )
            };
            let mut result = TemplateLiteralInferences::with_capacity(spans.len());
            for m in &spans {
                // A string literal is one text part, so every match is inside it.
                debug_assert!(m.seg == 0 && m.s == 0);
                let text = combine_surrogate_pairs(&go_value_from_bytes(
                    &go_bytes_of(self.get_string_literal_value_ref(source), source_plain)
                        [m.pos..m.p],
                ));
                result.push(self.get_string_literal_type(&text));
            }
            if !matched {
                return TemplateLiteralInferences::new();
            }
            return result;
        }
        if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            let (source_texts, source_types, source_plain) = {
                let tl = self.ty(source).as_template_literal_type();
                (tl.texts.clone(), tl.types.clone(), tl.go_plain)
            };
            if source_texts == target.texts {
                let mut result = TemplateLiteralInferences::with_capacity(source_types.len());
                for (i, &s) in source_types.iter().enumerate() {
                    let source_constraint = self.get_base_constraint_or_type(s);
                    let target_constraint = self.get_base_constraint_or_type(target.types[i]);
                    if compare_types(
                        self,
                        source_constraint,
                        target_constraint,
                        false, /*partialMatch*/
                    ) != Ternary::FALSE
                    {
                        result.push(s);
                    } else {
                        result.push(self.get_string_like_type_for_type(s));
                    }
                }
                return result;
            }
            return self.infer_from_literal_parts_to_template_literal(
                &source_texts,
                &source_types,
                source_plain,
                target,
            );
        }
        TemplateLiteralInferences::new()
    }

    // This function infers from the text parts and type parts of a source literal to a target template literal. The number
    // of text parts is always one more than the number of type parts, and a source string literal is treated as a source
    // with one text part and zero type parts. The function returns an array of inferred string or template literal types
    // corresponding to the placeholders in the target template literal, or undefined if the source doesn't match the target.
    //
    // We first check that the starting source text part matches the starting target text part, and that the ending source
    // text part ends matches the ending target text part. We then iterate through the remaining target text parts, finding
    // a match for each in the source and inferring string or template literal types created from the segments of the source
    // that occur between the matches. During this iteration, seg holds the index of the current text part in the sourceTexts
    // array and pos holds the current character position in the current text part.
    //
    // Consider inference from type `<<${string}>.<${number}-${number}>>` to type `<${string}.${string}>`, i.e.
    //
    //	sourceTexts = ['<<', '>.<', '-', '>>']
    //	sourceTypes = [string, number, number]
    //	target.texts = ['<', '.', '>']
    //
    // We first match '<' in the target to the start of '<<' in the source and '>' in the target to the end of '>>' in
    // the source. The first match for the '.' in target occurs at character 1 in the source text part at index 1, and thus
    // the first inference is the template literal type `<${string}>`. The remainder of the source makes up the second
    // inference, the template literal type `<${number}-${number}>`.
    // Go: checker/relater.go:2419 inferFromLiteralPartsToTemplateLiteral
    // PORT: returns an empty list where Go returns nil (a match is never
    // empty). `match_literal_parts_to_template_literal` does the text
    // matching first, then the types are made in Go `addMatch` order. The
    // matching makes no types, so the order of type creation is the same.
    // Go matches and slices the bytes of the texts. The texts are port forms
    // (see `scanner_util::GO_STRING_MARKER`), so this works on their Go
    // bytes, and each match is the value form of its bytes
    // (`go_value_from_bytes`). A text without a marker is its own bytes.
    //
    // PORT: perf. `source_plain` is the source's `go_plain`: with it and the
    // target's, the texts are their own Go bytes and are not converted.
    pub fn infer_from_literal_parts_to_template_literal(
        &mut self,
        source_texts: &[String],
        source_types: &[TypeId],
        source_plain: bool,
        target: &TemplateLiteralType,
    ) -> TemplateLiteralInferences {
        let source_bytes: SmallVec<[Cow<'_, [u8]>; 4]> = if source_plain {
            source_texts
                .iter()
                .map(|text| Cow::Borrowed(text.as_bytes()))
                .collect()
        } else {
            go_string_bytes_list(source_texts)
        };
        let mut spans = LiteralPartMatches::new();
        let matched = if target.go_plain {
            match_literal_parts_to_template_literal(&source_bytes, &target.texts, &mut spans)
        } else {
            match_literal_parts_to_template_literal(
                &source_bytes,
                &go_string_bytes_list(&target.texts),
                &mut spans,
            )
        };
        let mut result = TemplateLiteralInferences::with_capacity(spans.len());
        for m in &spans {
            // Go reads `getSourceText(s)`. That text is a prefix of
            // `sourceTexts[s]` and `p` is inside it, so the slices are equal.
            let match_type = if m.s == m.seg {
                self.get_string_literal_type(&combine_surrogate_pairs(&go_value_from_bytes(
                    &source_bytes[m.s][m.pos..m.p],
                )))
            } else {
                let mut match_texts: Vec<String> = Vec::with_capacity(m.s - m.seg + 1);
                match_texts.push(go_value_from_bytes(&source_bytes[m.seg][m.pos..]).into_owned());
                match_texts.extend(source_texts[m.seg + 1..m.s].iter().cloned());
                match_texts.push(go_value_from_bytes(&source_bytes[m.s][..m.p]).into_owned());
                self.get_template_literal_type(&match_texts, &source_types[m.seg..m.s])
            };
            result.push(match_type);
        }
        if !matched {
            return TemplateLiteralInferences::new();
        }
        result
    }

    // Go: checker/relater.go:2503 getStringLikeTypeForType
    pub fn get_string_like_type_for_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::ANY | TypeFlags::STRING_LIKE)
        {
            return t;
        }
        self.get_template_literal_type(&[String::new(), String::new()], &[t])
    }

    // Go: checker/relater.go:2510 isValidTypeForTemplateLiteralPlaceholder
    pub fn is_valid_type_for_template_literal_placeholder(
        &mut self,
        source: TypeId,
        target: TypeId,
        compare_types: &mut dyn FnMut(&mut Checker, TypeId, TypeId, bool) -> Ternary,
    ) -> bool {
        let target_flags = self.ty(target).flags;
        let source_flags = self.ty(source).flags;
        if target_flags.intersects(TypeFlags::INTERSECTION) {
            let types = self.ty(target).types_list();
            for t in types {
                if !(t == self.empty_type_literal_type
                    || self.is_valid_type_for_template_literal_placeholder(
                        source,
                        t,
                        &mut *compare_types,
                    ))
                {
                    return false;
                }
            }
            return true;
        }
        if target_flags.intersects(TypeFlags::STRING)
            || compare_types(self, source, target, false) != Ternary::FALSE
        {
            return true;
        }
        if source_flags.intersects(TypeFlags::STRING_LITERAL) {
            let value = self.get_string_literal_value(source);
            return target_flags.intersects(TypeFlags::NUMBER)
                && is_valid_number_string(&value, false /*roundTripOnly*/)
                || target_flags.intersects(TypeFlags::BIG_INT)
                    && is_valid_big_int_string(self.ast, &value, false /*roundTripOnly*/)
                || target_flags.intersects(TypeFlags::BOOLEAN_LITERAL | TypeFlags::NULLABLE)
                    && value == self.ty(target).as_intrinsic_type().intrinsic_name
                || target_flags.intersects(TypeFlags::STRING_MAPPING)
                    && self.is_member_of_string_mapping(source, target)
                || target_flags.intersects(TypeFlags::TEMPLATE_LITERAL)
                    && !self.string_literal_misses_template_literal_ends(source, target)
                    && {
                        let template = self.ty(target).as_template_literal_type().clone();
                        self.is_type_matched_by_template_literal_type(
                            source,
                            &template,
                            &mut *compare_types,
                        )
                    };
        }
        if source_flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            let (texts_match, first_type) = {
                let tl = self.ty(source).as_template_literal_type();
                (
                    tl.texts.len() == 2 && tl.texts[0].is_empty() && tl.texts[1].is_empty(),
                    tl.types.first().copied(),
                )
            };
            return texts_match
                && compare_types(self, first_type.unwrap_or_default(), target, false)
                    != Ternary::FALSE;
        }
        false
    }

    // Go: checker/relater.go:2532 isMemberOfStringMapping
    pub fn is_member_of_string_mapping(&mut self, source: TypeId, target: TypeId) -> bool {
        let target_flags = self.ty(target).flags;
        if target_flags.intersects(TypeFlags::ANY) {
            return true;
        }
        if target_flags.intersects(TypeFlags::STRING | TypeFlags::TEMPLATE_LITERAL) {
            return self.is_type_assignable_to(source, target);
        }
        if target_flags.intersects(TypeFlags::STRING_MAPPING) {
            // We need to see whether applying the same mappings of the target
            // onto the source would produce an identical type *and* that
            // it's compatible with the inner-most non-string-mapped type.
            //
            // The intuition here is that if same mappings don't affect the source at all,
            // and the source is compatible with the unmapped target, then they must
            // still reside in the same domain.
            let (mapped, inner) = self.apply_target_string_mapping_to_source(source, target);
            return mapped == source && self.is_member_of_string_mapping(source, inner);
        }
        false
    }

    // Go: checker/relater.go:2552 applyTargetStringMappingToSource
    pub fn apply_target_string_mapping_to_source(
        &mut self,
        source: TypeId,
        target: TypeId,
    ) -> (TypeId, TypeId) {
        let mut source = source;
        let mut inner = self.ty(target).as_string_mapping_type().target;
        if self.ty(inner).flags.intersects(TypeFlags::STRING_MAPPING) {
            (source, inner) = self.apply_target_string_mapping_to_source(source, inner);
        }
        let symbol = self.ty(target).symbol;
        (self.get_string_mapping_type(symbol, source), inner)
    }
}

/// One Go `addMatch(s, p)` call of `inferFromLiteralPartsToTemplateLiteral`:
/// the source text from part `seg` at byte `pos` to part `s` at byte `p`.
/// The byte offsets are in the Go bytes of the texts.
#[derive(Clone, Copy)]
struct LiteralPartMatch {
    seg: usize,
    pos: usize,
    s: usize,
    p: usize,
}

type LiteralPartMatches = SmallVec<[LiteralPartMatch; 4]>;

/// The placeholder types that `infer_types_from_template_literal_type` infers.
pub type TemplateLiteralInferences = SmallVec<[TypeId; 4]>;

/// The Go bytes of each port form text (see `scanner_util::GO_STRING_MARKER`).
/// A text without a marker is borrowed.
fn go_string_bytes_list(texts: &[String]) -> SmallVec<[Cow<'_, [u8]>; 4]> {
    texts.iter().map(|text| go_string_bytes(text)).collect()
}

/// PERF: the Go bytes of a port form text whose `go_plain` flag is known.
/// A plain text is its own Go bytes, so it is not scanned.
fn go_bytes_of(text: &str, plain: bool) -> Cow<'_, [u8]> {
    if plain {
        Cow::Borrowed(text.as_bytes())
    } else {
        go_string_bytes(text)
    }
}

/// The start and end texts (Go bytes) of the template literals in a list of
/// template and string mapping types, read once, so that each string
/// literal of a union is tested against them without reading each template
/// again (`template_candidates_of_string_literal`).
// PERF (sortmisc1): no Go type. Go `removeStringLiteralsMatchedByTemplateLiterals`
// tests every (string literal, template) pair, and almost every pair fails
// this test (immich: 22.3 M pairs, none passed).
pub(crate) struct TemplateLiteralEnds {
    /// The start text and then the end text of each template literal.
    bytes: Vec<u8>,
    /// For each type of the list: the offset of its start text in `bytes`
    /// and the lengths of its start and end texts, or `None` for a string
    /// mapping.
    spans: Vec<Option<(usize, usize, usize)>>,
}

impl TemplateLiteralEnds {
    pub(crate) fn new(c: &Checker, templates: &[TypeId]) -> Self {
        let mut bytes = Vec::new();
        let spans = templates
            .iter()
            .map(|&template| {
                if !c.ty(template).flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
                    return None;
                }
                let target = c.ty(template).as_template_literal_type();
                let start = go_bytes_of(&target.texts[0], target.go_plain);
                let end = go_bytes_of(&target.texts[target.texts.len() - 1], target.go_plain);
                let offset = bytes.len();
                bytes.extend_from_slice(&start);
                bytes.extend_from_slice(&end);
                Some((offset, start.len(), end.len()))
            })
            .collect();
        TemplateLiteralEnds { bytes, spans }
    }
}

/// The first test of Go `inferFromLiteralPartsToTemplateLiteral`: the source
/// starts with the target start text and ends with the target end text, and
/// a single source text is long enough for both. False is Go's early `nil`.
fn literal_part_ends_match(
    source_start_text: &[u8],
    source_end_text: &[u8],
    single_source_text: bool,
    target_start_text: &[u8],
    target_end_text: &[u8],
) -> bool {
    !(single_source_text
        && source_start_text.len() < target_start_text.len() + target_end_text.len())
        && source_start_text.starts_with(target_start_text)
        && source_end_text.ends_with(target_end_text)
}

// PORT: perf. The text matching of Go `inferFromLiteralPartsToTemplateLiteral`
// without the type creation. It records each `addMatch` call in `matches`, so
// the caller can keep the source text borrowed from the checker while it
// matches and make the types after. It returns false where Go returns nil.
// The matches recorded before a failure stay in `matches`, because Go has
// already made their types at that point. Go matches the bytes of the
// strings, so the texts are the Go bytes of the port forms.
fn match_literal_parts_to_template_literal<S: AsRef<[u8]>, T: AsRef<[u8]>>(
    source_texts: &[S],
    target_texts: &[T],
    matches: &mut LiteralPartMatches,
) -> bool {
    let last_source_index = source_texts.len() - 1;
    let source_start_text = source_texts[0].as_ref();
    let source_end_text = source_texts[last_source_index].as_ref();
    let last_target_index = target_texts.len() - 1;
    let target_start_text = target_texts[0].as_ref();
    let target_end_text = target_texts[last_target_index].as_ref();
    if !literal_part_ends_match(
        source_start_text,
        source_end_text,
        last_source_index == 0,
        target_start_text,
        target_end_text,
    ) {
        return false;
    }
    let remaining_end_text = &source_end_text[..source_end_text.len() - target_end_text.len()];
    let mut seg: usize = 0;
    let mut pos: usize = target_start_text.len();
    // Go closure `getSourceText`.
    fn source_text_at<'a, S: AsRef<[u8]>>(
        source_texts: &'a [S],
        remaining_end_text: &'a [u8],
        last_source_index: usize,
        index: usize,
    ) -> &'a [u8] {
        if index < last_source_index {
            return source_texts[index].as_ref();
        }
        remaining_end_text
    }
    let get_source_text =
        |index: usize| source_text_at(source_texts, remaining_end_text, last_source_index, index);
    // Go closure `addMatch`, without the type creation. `seg` and `pos` are
    // passed explicitly so the loop below can read them.
    let mut add_match = |seg: &mut usize, pos: &mut usize, s: usize, p: usize| {
        matches.push(LiteralPartMatch {
            seg: *seg,
            pos: *pos,
            s,
            p,
        });
        *seg = s;
        *pos = p;
    };
    for i in 1..last_target_index {
        let delim = target_texts[i].as_ref();
        if !delim.is_empty() {
            let mut s = seg;
            let mut p = pos;
            loop {
                if let Some(d) = memchr::memmem::find(&get_source_text(s)[p..], delim) {
                    p += d;
                    break;
                }
                s += 1;
                if s == source_texts.len() {
                    return false;
                }
                p = 0;
            }
            add_match(&mut seg, &mut pos, s, p);
            pos += delim.len();
        } else if pos < get_source_text(seg).len() {
            let source_text = get_source_text(seg);
            // Consume one code point at a time, matching the string iterator
            // (`[x, ..._] = s`) rather than UTF-16 code-unit indexing (`s[0]`).
            // DecodeJSStringRune is required rather than utf8.DecodeRuneInString
            // because a lone surrogate is stored as an invalid-UTF-8 sentinel;
            // utf8 would treat that as an error and advance a single byte,
            // breaking the sentinel into stray bytes, whereas DecodeJSStringRune
            // pulls the whole sentinel off as one code point.
            //
            // This intentionally diverges from Strada, which advances one UTF-16
            // code unit at a time (`s[0]` semantics) and therefore splits a
            // supplementary code point such as an emoji into its surrogate
            // halves. If we ever need to match that, expand sourceTexts and
            // targetTexts into code-unit space up front with a SplitSurrogatePairs
            // helper (the inverse of CombineSurrogatePairs) and decode by code
            // unit here; the CombineSurrogatePairs call in addMatch already
            // recombines captured halves back into canonical form.
            let (_, size) = go_decode_js_string_rune_bytes(&source_text[pos..]);
            let (s0, p0) = (seg, pos + size);
            add_match(&mut seg, &mut pos, s0, p0);
        } else if seg < last_source_index {
            let s0 = seg + 1;
            add_match(&mut seg, &mut pos, s0, 0);
        } else {
            return false;
        }
    }
    let end = get_source_text(last_source_index).len();
    add_match(&mut seg, &mut pos, last_source_index, end);
    true
}

#[cfg(test)]
mod template_ends_tests {
    use super::*;
    use crate::checker::union_sort_tests::with_alias_types;

    /// String literals and template literal types whose start and end texts
    /// share bytes, are empty, are longer than the string, or are not ASCII,
    /// and a string mapping type.
    const SOURCE: &str = r#"
type S1 = "a.b";
type S2 = "x";
type S3 = "abc";
type S4 = "";
type S5 = "é.z";
type S6 = "aXz";
type S7 = "123.b";
type S8 = "ab";
type T1 = `${number}.b`;
type T2 = `a.${string}`;
type T3 = `${string}z`;
type T4 = `a${string}b${string}c`;
type T5 = `${string}`;
type T6 = `é${string}`;
type T7 = `ab${string}ab`;
type T8 = `${string}.${string}`;
type T9 = Uppercase<string>;
"#;

    /// `template_candidates_of_string_literal` gives, in list order, every
    /// string mapping and every template literal that
    /// `string_literal_misses_template_literal_ends` does not reject, and so
    /// every template that matches the string.
    #[test]
    fn template_candidates_are_the_templates_that_pass_the_end_test() {
        with_alias_types(SOURCE, |c, types| {
            let strings: Vec<TypeId> = types
                .iter()
                .copied()
                .filter(|&t| c.ty(t).flags.intersects(TypeFlags::STRING_LITERAL))
                .collect();
            let templates: Vec<TypeId> = types
                .iter()
                .copied()
                .filter(|&t| {
                    c.is_pattern_literal_type(t)
                        || c.ty(t).flags.intersects(TypeFlags::STRING_MAPPING)
                })
                .collect();
            // `${string}` is `string`, not a template.
            assert_eq!((strings.len(), templates.len()), (8, 8));
            let ends = TemplateLiteralEnds::new(c, &templates);
            let (mut kept, mut matched) = (0, 0);
            for &s in &strings {
                let mut candidates = SmallVec::new();
                c.template_candidates_of_string_literal(s, &templates, &ends, &mut candidates);
                let want: Vec<TypeId> = templates
                    .iter()
                    .copied()
                    .filter(|&t| {
                        !c.ty(t).flags.intersects(TypeFlags::TEMPLATE_LITERAL)
                            || !c.string_literal_misses_template_literal_ends(s, t)
                    })
                    .collect();
                assert_eq!(
                    &candidates[..],
                    &want[..],
                    "{:?}",
                    c.get_string_literal_value_ref(s)
                );
                kept += candidates.len();
                for &t in &templates {
                    if c.is_type_matched_by_template_literal_or_string_mapping(s, t) {
                        matched += 1;
                        assert!(
                            candidates.contains(&t),
                            "{:?}",
                            c.get_string_literal_value_ref(s)
                        );
                    }
                }
            }
            assert!(
                kept > matched && matched > 5 && kept < strings.len() * templates.len(),
                "{kept} {matched}"
            );
        });
    }
}
