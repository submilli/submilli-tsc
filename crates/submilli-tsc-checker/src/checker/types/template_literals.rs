//! Template literal and string mapping types.

use crate::prelude::*;
use smallvec::SmallVec;
use std::borrow::Cow;

// Go: checker/checker.go:29773 maxTemplateLiteralTypeLength, maxTemplateLiteralTypeSpans
// Limits on the size of a template literal type produced by getTemplateLiteralType. Recursive instantiations
// such as `Recur<any, `${S}_${S}`>` double the text (or the number of placeholders) on every iteration and
// exhaust memory long before the tail recursion limit in getConditionalType is reached (see #63271).
const MAX_TEMPLATE_LITERAL_TYPE_LENGTH: usize = 50_000_000;
const MAX_TEMPLATE_LITERAL_TYPE_SPANS: usize = 100_000;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:29777 getTemplateLiteralType
    pub fn get_template_literal_type(&mut self, texts: &[String], types: &[TypeId]) -> TypeId {
        // (Each member of a union's product makes a text of its own.)
        if self.out_of_work() {
            return self.error_type;
        }
        let union_index = types
            .iter()
            .position(|&t| {
                self.ty(t)
                    .flags
                    .intersects(TypeFlags::NEVER | TypeFlags::UNION)
            })
            .map_or(-1, |i| i as i32);
        if union_index >= 0 {
            if !self.check_cross_product_union(types) {
                return self.error_type;
            }
            let union_index = union_index as usize;
            let texts_owned = texts.to_vec();
            let types_owned = types.to_vec();
            return self.map_type(types[union_index], &mut |c: &mut Checker, t: TypeId| {
                // Go: core.ReplaceElement(types, unionIndex, t)
                let mut replaced = types_owned.clone();
                replaced[union_index] = t;
                c.get_template_literal_type(&texts_owned, &replaced)
            });
        }
        if types.contains(&self.wildcard_type) {
            return self.wildcard_type;
        }
        // PERF: Go keeps `sb` and a `newTexts` slice of strings. Here all new
        // texts sit back to back in `buf`, and text `k` ends at `ends[k]`.
        // `sb` is the tail of `buf` after the last end. Literal values are
        // written straight into `buf`, and owned texts are made only for a
        // new type. The texts, the key and the created type are the same.
        let mut new_types: SmallVec<[TypeId; 4]> = SmallVec::new();
        let mut ends: SmallVec<[usize; 5]> = SmallVec::new();
        // PERF (tcsplit1): reserve the texts and the direct string literal
        // spans once, so a long joined text is not copied as it grows. The
        // reserve stops at the length limit: past it the type is an error.
        // PERF (perffu1): a span type with one of these flags is not a
        // literal, a template, a generic index type or a placeholder, so
        // `add_spans` returns `string` there. Then only the first text,
        // which is written before the spans, is reserved.
        const STRING_SPAN: TypeFlags = TypeFlags(
            TypeFlags::OBJECT.bits()
                | TypeFlags::UNKNOWN.bits()
                | TypeFlags::ES_SYMBOL_LIKE.bits()
                | TypeFlags::VOID.bits()
                | TypeFlags::NON_PRIMITIVE.bits(),
        );
        let mut capacity: usize = texts.iter().map(String::len).sum();
        for &t in types {
            let ty = self.ty(t);
            if ty.flags.intersects(STRING_SPAN) {
                capacity = texts[0].len();
                break;
            }
            if ty.flags.intersects(TypeFlags::STRING_LITERAL)
                && let Some(LiteralValue::String(s)) = &ty.as_literal_type().value
            {
                capacity += s.len();
            }
        }
        let mut buf = String::with_capacity(capacity.min(MAX_TEMPLATE_LITERAL_TYPE_LENGTH + 1));
        buf.push_str(&texts[0]);
        let mut text_length = 0usize; // combined length of the segments already moved into newTexts
        let mut too_large = false;
        // PORT: Go uses a recursive closure `addSpans` that captures `sb`,
        // `newTypes`, `newTexts`, `textLength` and `tooLarge`. Here the
        // captured state is passed explicitly. `text_length` is in Go bytes.
        #[allow(clippy::too_many_arguments)]
        fn add_spans(
            c: &mut Checker,
            texts: &[String],
            types: &[TypeId],
            buf: &mut String,
            ends: &mut SmallVec<[usize; 5]>,
            new_types: &mut SmallVec<[TypeId; 4]>,
            text_length: &mut usize,
            too_large: &mut bool,
        ) -> bool {
            for (i, &t) in types.iter().enumerate() {
                let flags = c.ty(t).flags;
                if flags.intersects(TypeFlags::LITERAL | TypeFlags::NULL | TypeFlags::UNDEFINED) {
                    c.get_template_string_for_type(t, buf);
                    buf.push_str(&texts[i + 1]);
                } else if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
                    let (inner_texts, inner_types) = {
                        let tl = c.ty(t).as_template_literal_type();
                        (tl.texts.clone(), tl.types.clone())
                    };
                    buf.push_str(&inner_texts[0]);
                    if !add_spans(
                        c,
                        &inner_texts,
                        &inner_types,
                        buf,
                        ends,
                        new_types,
                        text_length,
                        too_large,
                    ) {
                        return false;
                    }
                    buf.push_str(&texts[i + 1]);
                } else if c.is_generic_index_type(t) || c.is_pattern_literal_placeholder_type(t) {
                    new_types.push(t);
                    // Go: `textLength += sb.Len()`, the Go bytes of the segment
                    // before `CombineSurrogatePairs`.
                    let sb_start = ends.last().copied().unwrap_or(0);
                    *text_length += byte_len(&buf[sb_start..]);
                    end_template_text(buf, ends);
                    buf.push_str(&texts[i + 1]);
                } else {
                    return false;
                }
                // PORT: Go `sb.Len()` is the Go bytes of the tail of `buf`. The
                // port form is never shorter than its Go bytes, so the exact
                // count is only needed when the port form is over the limit.
                let sb_start = ends.last().copied().unwrap_or(0);
                if (*text_length + (buf.len() - sb_start) > MAX_TEMPLATE_LITERAL_TYPE_LENGTH
                    && *text_length + byte_len(&buf[sb_start..]) > MAX_TEMPLATE_LITERAL_TYPE_LENGTH)
                    || new_types.len() > MAX_TEMPLATE_LITERAL_TYPE_SPANS
                {
                    *too_large = true;
                    return false;
                }
            }
            true
        }
        if !add_spans(
            self,
            texts,
            types,
            &mut buf,
            &mut ends,
            &mut new_types,
            &mut text_length,
            &mut too_large,
        ) {
            if too_large {
                let current_node = self.current_node;
                self.error(
                    current_node,
                    diag::Type_instantiation_is_excessively_deep_and_possibly_infinite,
                    args![],
                );
                return self.error_type;
            }
            return self.string_type;
        }
        // PORT: Go joins the texts by bytes. `value_form` gives the port form
        // of the joined Go bytes (see `scanner_util::UNIT_MARKER`).
        if new_types.is_empty() {
            // PERF (tcsplit1): without a marker, `value_form` and
            // `combine_surrogate_pairs_cow` return `buf` as is, so one scan
            // is enough and `buf` moves into the type.
            if !crate::scanner_util::contains_unit_marker(&buf) {
                return self.get_string_literal_type_owned(buf);
            }
            let value = value_form(&buf);
            let s = combine_surrogate_pairs_cow(&value);
            return self.get_string_literal_type(&s);
        }
        end_template_text(&mut buf, &mut ends);
        // Every new text is empty exactly when `buf` is.
        if buf.is_empty() {
            if new_types
                .iter()
                .all(|&t| self.ty(t).flags.intersects(TypeFlags::STRING))
            {
                return self.string_type;
            }
            // Normalize `${Mapping<xxx>}` into Mapping<xxx>
            if new_types.len() == 1 && self.is_pattern_literal_type(new_types[0]) {
                return new_types[0];
            }
        }
        let key = get_template_type_key_of_buffer(&buf, &ends, &new_types);
        let mut t = self
            .template_literal_types
            .get(&key)
            .copied()
            .unwrap_or_default();
        if t.is_nil() {
            let mut start = 0;
            let new_texts: Vec<String> = ends
                .iter()
                .map(|&end| {
                    let text = buf[start..end].to_string();
                    start = end;
                    text
                })
                .collect();
            debug_assert_eq!(key, get_template_type_key(&new_texts, &new_types));
            t = self.new_template_literal_type(&new_texts, &new_types);
            self.template_literal_types.insert(key, t);
        }
        t
    }

    // Go: checker/checker.go:29856 getTemplateStringForType
    // PORT: appends the string to `out` instead of returning it, so
    // `get_template_literal_type` writes straight into its buffer. A string
    // literal is copied as is, which is what `any_to_string` returns for it.
    pub fn get_template_string_for_type(&self, t: TypeId, out: &mut String) {
        let flags = self.ty(t).flags;
        if flags.intersects(
            TypeFlags::STRING_LITERAL
                | TypeFlags::NUMBER_LITERAL
                | TypeFlags::BOOLEAN_LITERAL
                | TypeFlags::BIG_INT_LITERAL,
        ) {
            // PORT: Go `evaluator.AnyToString(value)`; literal types of these kinds always carry a value.
            let value = self
                .ty(t)
                .as_literal_type()
                .value
                .as_ref()
                .expect("literal type without value");
            match value {
                LiteralValue::String(s) => out.push_str(s),
                _ => out.push_str(&any_to_string(value)),
            }
            return;
        }
        if flags.intersects(TypeFlags::NULLABLE) {
            out.push_str(&self.ty(t).as_intrinsic_type().intrinsic_name);
        }
    }

    // Go: checker/checker.go:29866 getStringMappingType
    pub fn get_string_mapping_type(&mut self, symbol: SymbolId, t: TypeId) -> TypeId {
        if self.out_of_work() {
            return self.error_type;
        }
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::UNION | TypeFlags::NEVER) {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_string_mapping_type(symbol, t)
            });
        }
        if flags.intersects(TypeFlags::STRING_LITERAL) {
            let value = self.get_string_literal_value(t);
            let mapped = self.apply_string_mapping(symbol, &value);
            return self.get_string_literal_type(&mapped);
        }
        if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            let texts = self.ty(t).as_template_literal_type().texts.clone();
            let types = self.ty(t).as_template_literal_type().types.clone();
            let (new_texts, new_types) = self.apply_template_string_mapping(symbol, &texts, &types);
            return self.get_template_literal_type(&new_texts, &new_types);
        }
        if flags.intersects(TypeFlags::STRING_MAPPING) && symbol == self.ty(t).symbol {
            return t;
        }
        if flags.intersects(TypeFlags::ANY | TypeFlags::STRING | TypeFlags::STRING_MAPPING)
            || self.is_generic_index_type(t)
        {
            return self.get_string_mapping_type_for_generic_type(symbol, t);
        }
        if self.is_pattern_literal_placeholder_type(t) {
            let template = self.get_template_literal_type(&[String::new(), String::new()], &[t]);
            return self.get_string_mapping_type_for_generic_type(symbol, template);
        }
        t
    }

    // Go: checker/checker.go:29885 applyStringMapping
    // PORT: Go package function; it reads the symbol name, so it is a `Checker` method.
    pub fn apply_string_mapping(&self, symbol: SymbolId, str: &str) -> String {
        let kind = INTRINSIC_TYPE_KINDS
            .get(self.ast.names.text(&self.sym(symbol).name))
            .copied()
            .unwrap_or(IntrinsicTypeKind::UNKNOWN);
        match kind {
            IntrinsicTypeKind::UPPERCASE => to_upper_js(str),
            IntrinsicTypeKind::LOWERCASE => to_lower_js(str),
            IntrinsicTypeKind::CAPITALIZE => {
                let (_, size) = decode_js_string_rune(str);
                let size = size as usize;
                to_upper_js(&str[..size]) + &str[size..]
            }
            IntrinsicTypeKind::UNCAPITALIZE => {
                let (_, size) = decode_js_string_rune(str);
                let size = size as usize;
                to_lower_js(&str[..size]) + &str[size..]
            }
            _ => str.to_string(),
        }
    }

    // Go: checker/checker.go:29901 applyTemplateStringMapping
    pub fn apply_template_string_mapping(
        &mut self,
        symbol: SymbolId,
        texts: &[String],
        types: &[TypeId],
    ) -> (Vec<String>, Vec<TypeId>) {
        let kind = INTRINSIC_TYPE_KINDS
            .get(self.ast.names.text(&self.sym(symbol).name))
            .copied()
            .unwrap_or(IntrinsicTypeKind::UNKNOWN);
        match kind {
            IntrinsicTypeKind::UPPERCASE | IntrinsicTypeKind::LOWERCASE => {
                let new_texts: Vec<String> = texts
                    .iter()
                    .map(|t| self.apply_string_mapping(symbol, t))
                    .collect();
                let mut new_types = Vec::with_capacity(types.len());
                for &t in types {
                    new_types.push(self.get_string_mapping_type(symbol, t));
                }
                (new_texts, new_types)
            }
            IntrinsicTypeKind::CAPITALIZE | IntrinsicTypeKind::UNCAPITALIZE => {
                if !texts[0].is_empty() {
                    let mut new_texts = texts.to_vec();
                    let first = self.apply_string_mapping(symbol, &new_texts[0]);
                    new_texts[0] = first;
                    return (new_texts, types.to_vec());
                }
                let mut new_types = types.to_vec();
                let first = self.get_string_mapping_type(symbol, new_types[0]);
                new_types[0] = first;
                (texts.to_vec(), new_types)
            }
            _ => (texts.to_vec(), types.to_vec()),
        }
    }

    // Go: checker/checker.go:29919 getStringMappingTypeForGenericType
    pub fn get_string_mapping_type_for_generic_type(
        &mut self,
        symbol: SymbolId,
        t: TypeId,
    ) -> TypeId {
        let key = StringMappingKey { s: symbol, t };
        let mut result = self
            .string_mapping_types
            .get(&key)
            .copied()
            .unwrap_or_default();
        if result.is_nil() {
            result = self.new_string_mapping_type(symbol, t);
            self.string_mapping_types.insert(key, result);
        }
        result
    }
}

/// Ends the current text of `get_template_literal_type`: the tail of `buf`
/// after the last end in `ends`. Applies `value_form` and then
/// `combine_surrogate_pairs` to it in place (a copy only when it has a
/// sentinel) and records its end.
fn end_template_text(buf: &mut String, ends: &mut SmallVec<[usize; 5]>) {
    let start = ends.last().copied().unwrap_or(0);
    let value = value_form(&buf[start..]);
    let changed = match combine_surrogate_pairs_cow(&value) {
        Cow::Owned(combined) => Some(combined),
        Cow::Borrowed(_) => None,
    };
    let changed = changed.or(match value {
        Cow::Owned(value) => Some(value),
        Cow::Borrowed(_) => None,
    });
    if let Some(text) = changed {
        buf.truncate(start);
        buf.push_str(&text);
    }
    ends.push(buf.len());
}

/// `get_template_type_key` for texts kept back to back in `buf`, where text
/// `k` ends at `ends[k]`. The key hasher reads one byte stream, so one write
/// of `buf` equals one write per text, and the key is the same.
fn get_template_type_key_of_buffer(buf: &str, ends: &[usize], types: &[TypeId]) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_types(types);
    b.write_byte(b'|');
    let mut start = 0;
    for &end in ends {
        b.write_int((end - start) as i32);
        start = end;
    }
    b.write_byte(b'|');
    b.write_string(buf);
    b.hash()
}
