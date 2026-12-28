//! The canonical text of a type, so that the type `tsc` prints and the
//! `Display` of the contract's `Type` compare equal where they spell one
//! type two ways: copied from upstream's TypeScript conformance runner
//! (`crates/conformance/tests/typescript.rs` of submilli-runtime at
//! `4df3e80e`, `same_type` and `normalize_type` with their readers), with
//! `exactOptionalPropertyTypes` taken out (`submilli` mode's options never
//! set it).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A literal written in the source. `tsc` gives each one its own literal type
/// (`1`, `"a"`, `true`) and widens it where it is bound; we widen at the literal
/// itself. Only the bound type is observable, and that is compared at the
/// binding, so the literal's own entry is skipped.
pub(super) fn is_literal(text: &str) -> bool {
    matches!(text, "true" | "false" | "null")
        || is_signed_number_literal(text)
        || is_string_literal(text)
}

/// A numeric literal with an optional sign, which `tsc` may print spaced from it:
/// `-1`, `+1`, `- 10`.
fn is_signed_number_literal(text: &str) -> bool {
    is_number_literal(text.strip_prefix(['-', '+']).map_or(text, str::trim_start))
}

/// One numeric literal token: `1`, `1.5`, `.5`, `1e-3`, `0x10`, `1_000`, `10n`.
/// Not `NaN` or `Infinity`, which are names, and not `1.5.toFixed`.
fn is_number_literal(text: &str) -> bool {
    // `_` separates digits but can't lead, or `_1` would read as a number.
    if !text
        .strip_prefix('.')
        .unwrap_or(text)
        .starts_with(|c: char| c.is_ascii_digit())
    {
        return false;
    }
    let rest = text.strip_suffix('n').unwrap_or(text);
    for prefix in ["0x", "0X", "0o", "0O", "0b", "0B"] {
        if let Some(body) = rest.strip_prefix(prefix) {
            let radix = match prefix.as_bytes()[1].to_ascii_lowercase() {
                b'x' => 16,
                b'o' => 8,
                _ => 2,
            };
            let (len, after) = digits(body, radix);
            return len > 0 && after.is_empty();
        }
    }
    let (whole, rest) = digits(rest, 10);
    let (fraction, rest) = match rest.strip_prefix('.') {
        Some(after_dot) => digits(after_dot, 10),
        None => (0, rest),
    };
    if whole + fraction == 0 {
        return false;
    }
    let Some(exponent) = rest.strip_prefix(['e', 'E']) else {
        return rest.is_empty();
    };
    let (len, after) = digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent), 10);
    len > 0 && after.is_empty()
}

/// How many leading digits of `radix` (or `_` separators) `s` has, and what follows.
fn digits(s: &str, radix: u32) -> (usize, &str) {
    let end = s
        .find(|c: char| !(c.is_digit(radix) || c == '_'))
        .unwrap_or(s.len());
    (end, &s[end..])
}

/// One quoted string with nothing after its closing quote, so `"a" + "b"` is not
/// one; a template only when it has no `${}`.
fn is_string_literal(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(quote @ ('"' | '\'' | '`')) = chars.next() else {
        return false;
    };
    let body = chars.as_str();
    let Some(close) = closing_quote(body, quote) else {
        return false;
    };
    close + quote.len_utf8() == body.len() && !(quote == '`' && body.contains("${"))
}

/// The byte offset in `body` of the first unescaped `quote`.
fn closing_quote(body: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in body.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if c == quote => return Some(i),
            _ => {}
        }
    }
    None
}

pub(super) fn is_identifier(text: &str) -> bool {
    text.starts_with(|c: char| c.is_alphabetic() || matches!(c, '_' | '$'))
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
}

/// Whether `tsc`'s and our types for the expression `text` are the same type.
///
/// `tsc` types `this` in an instance member as the polymorphic `this` type, where
/// we give it the enclosing class. Submilli can't write `: this`, so nothing can
/// tell the two apart; the type text alone doesn't name the class, hence a rule
/// on the expression. Ours must still be a class's name: `unknown`, a union or
/// an error there is a real difference.
pub(super) fn same_type(text: &str, tsc_ty: &str, our_ty: &str) -> bool {
    if text == "this" && tsc_ty == "this" && names_a_class(our_ty) {
        return true;
    }
    let ours = normalize_side(our_ty, true);
    let tsc_ty = &unqualified(tsc_ty, our_ty);
    // (Ours.) `tsc`'s type as it prints it too, not only with its
    // `NonNullable`s expanded: a `NonNullable<T>` we print by that name is
    // the same type.
    normalize_side(tsc_ty, false) == ours
        || normalize_side(&expand_non_nullable(tsc_ty), false) == ours
}

/// (Ours.) `tsc_ty` with each qualified name spelled as `our_ty` spells it.
/// `tsc` prints a declaration of another module as the file it prints for
/// reaches it (`import("./b").Named`, `types.A`, `keys.E1.A`), and the
/// contract's printer prints its own name (`Named`, `A`, `E1.A`). Only a
/// name that `our_ty` holds takes the place of a longer one, the longest
/// such, so an enum's member keeps its enum. Two names of `tsc`'s that would
/// both become one of ours (`a.A | b.A`) stay as written: they may be two
/// declarations, of which our text may have lost one. What our text cannot
/// tell is not compared: that a lone `A` of ours is the declaration that
/// `a.A` names, and not another module's, or no enum's member `A`.
fn unqualified(tsc_ty: &str, our_ty: &str) -> String {
    let ours: BTreeSet<&str> = pieces(our_ty).iter().filter_map(Piece::name).collect();
    let parts = pieces(tsc_ty);
    let mut written: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for name in parts.iter().filter_map(Piece::name) {
        written
            .entry(name_among(&ours, name))
            .or_default()
            .insert(name);
    }
    parts
        .iter()
        .map(|part| match part {
            Piece::Other(text) => text,
            Piece::Name(name) => {
                let short = name_among(&ours, name);
                match written.get(short) {
                    Some(names) if names.len() == 1 => short,
                    _ => name,
                }
            }
        })
        .collect()
}

/// (Ours.) The longest end of the qualified name `name` that is one of
/// `ours`, or `name`.
fn name_among<'a>(ours: &BTreeSet<&str>, name: &'a str) -> &'a str {
    // (After its `import("…")`, whose specifier may hold a `.`.)
    let path = match name.rfind(')') {
        Some(close) => name[close + 1..].trim_start_matches('.'),
        None => name,
    };
    std::iter::successors(Some(path), |path| {
        path.split_once('.').map(|(_, rest)| rest)
    })
    .find(|path| ours.contains(path))
    .unwrap_or(name)
}

/// (Ours.) A part of a type's text: a name with its qualifiers
/// (`import("./b").N.A`, `N.A`, `A`), or the text between two (a string
/// literal's whole text among it).
enum Piece<'a> {
    Name(&'a str),
    Other(&'a str),
}

impl<'a> Piece<'a> {
    fn name(&self) -> Option<&'a str> {
        match self {
            Piece::Name(name) => Some(name),
            Piece::Other(_) => None,
        }
    }
}

/// (Ours.) The parts of `ty`, whose texts joined are `ty`.
fn pieces(ty: &str) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut rest = ty;
    while let Some(first) = rest.chars().next() {
        let (piece, end) = if is_name_start(first) {
            let end = qualified_name_len(rest);
            (Piece::Name(&rest[..end]), end)
        } else {
            // A number's letters (`1e5`, `0x1F`, `10n`) are no name.
            let end = if matches!(first, '"' | '\'' | '`') {
                closing_quote(&rest[1..], first).map_or(rest.len(), |close| close + 2)
            } else if first.is_ascii_digit() {
                name_len(rest)
            } else {
                first.len_utf8()
            };
            (Piece::Other(&rest[..end]), end)
        };
        found.push(piece);
        rest = &rest[end..];
    }
    found
}

fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || matches!(c, '_' | '$')
}

/// (Ours.) How long the letters and digits at the start of `text` are.
fn name_len(text: &str) -> usize {
    text.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')))
        .unwrap_or(text.len())
}

/// (Ours.) How long the name at the start of `text` is with its qualifiers.
fn qualified_name_len(text: &str) -> usize {
    const IMPORT: &str = "import(\"";
    let mut end = match text.strip_prefix(IMPORT) {
        // (Past the specifier's closing quote and the `)`.)
        Some(after) => match closing_quote(after, '"') {
            Some(close) if after[close + 1..].starts_with(')') => IMPORT.len() + close + 2,
            _ => name_len(text),
        },
        None => name_len(text),
    };
    while let Some(member) = text[end..].strip_prefix('.')
        && member.starts_with(is_name_start)
    {
        end += 1 + name_len(member);
    }
    end
}

/// `tsc_ty` with each `NonNullable<T>` of a type parameter spelled as what the
/// library alias means, `T & {}`, which is how we print it.
fn expand_non_nullable(tsc_ty: &str) -> String {
    const ALIAS: &str = "NonNullable<";
    let mut out = String::new();
    let mut rest = tsc_ty;
    while let Some(start) = rest.find(ALIAS) {
        let after = &rest[start + ALIAS.len()..];
        let Some(end) = after.find('>').filter(|&end| is_identifier(&after[..end])) else {
            out.push_str(&rest[..start + ALIAS.len()]);
            rest = after;
            continue;
        };
        out.push_str(&rest[..start]);
        let _ = write!(out, "({} & {{}})", &after[..end]);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    // We print a top-level refinement bare (`T & {}`), so a whole-type
    // `NonNullable<T>` loses the parentheses it needs only inside a union.
    match out
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
    {
        Some(inner) if !inner.contains(['(', ')']) => inner.to_string(),
        _ => out,
    }
}

/// Whether `ty` is a single named type, `Name` or `Name<…>`, that isn't a
/// built-in one: what we print for a class. `A<B> | C<D>` is two types.
fn names_a_class(ty: &str) -> bool {
    let (name, arguments_close) = match ty.split_once('<') {
        Some((name, arguments)) => (name, closes_at_end(arguments)),
        None => (ty, true),
    };
    let is_builtin = matches!(
        name,
        "unknown"
            | "never"
            | "null"
            | "undefined"
            | "void"
            | "any"
            | "object"
            | "symbol"
            | "this"
            | "number"
            | "string"
            | "boolean"
            | "bigint"
    );
    is_identifier(name) && !is_builtin && arguments_close
}

/// Whether the type arguments after a generic's `<` close exactly at the end of
/// the text, so nothing (`| C<D>`, `[]`) follows them. The `>` of a function
/// type's `=>` closes nothing.
fn closes_at_end(arguments: &str) -> bool {
    let mut depth = 1usize;
    let mut previous = None;
    for (i, c) in arguments.char_indices() {
        let is_arrow = previous == Some('=');
        previous = Some(c);
        match c {
            '<' => depth += 1,
            '>' if !is_arrow => {
                depth -= 1;
                if depth == 0 {
                    return i + 1 == arguments.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// A type's text in a canonical form, so that two spellings of the same type
/// compare equal: union members and object fields sorted, parameter names and
/// binding patterns dropped (`tsc` prints the declared name, we print `arg0`),
/// method signatures read as function-typed fields, and no `;` before an
/// object's `}`. A few spellings only `tsc` uses read as ours; each is noted
/// where it is read (`canonical_generic`, `drop_literals_beside_their_base`,
/// `optional_type`).
/// Text the reader does not understand is compared as written, and so is
/// (ours) text nested deeper than `MAX_NESTING`, which the reader's
/// recursion would take too deep a stack for (`TypeText::bounded`).
#[cfg(test)]
fn normalize_type(ty: &str) -> String {
    normalize_side(ty, true)
}

/// [`normalize_type`] of one side's type: (ours) `renamed` for the
/// contract's printer, which renames a shadowed type parameter (`T_1`).
fn normalize_side(ty: &str, renamed: bool) -> String {
    let text = collapse_whitespace(ty);
    let mut reader = TypeText {
        text: &text,
        pos: 0,
        renamed,
        depth: 0,
        canonical: false,
    };
    match reader.union() {
        Some(canonical) if reader.pos == text.len() => canonical.text,
        _ => text,
    }
}

/// How many reads of `union` and `postfix` `normalize_type` keeps open at
/// once: a level of a type is one or two of each, some frames a read, on
/// the runner's 2 MiB worker threads.
const MAX_NESTING: usize = 512;

/// A recursive-descent reader over the type syntax both printers produce. Each
/// method returns the canonical text of what it read.
struct TypeText<'a> {
    text: &'a str,
    pos: usize,
    /// Whether the text is our printer's, whose `T_1` is a renamed `T`
    /// (`canonical_name`).
    renamed: bool,
    /// (Ours.) How many `union` and `postfix` reads are open, bounded by
    /// `MAX_NESTING` (`bounded`).
    depth: usize,
    /// (Ours.) Whether the text is a canonical text the reader made, whose
    /// optional tuple slots hold no redundant `undefined` already
    /// (`canonical_optional_type`).
    canonical: bool,
}

/// A type as `TypeText` reads it, in canonical text. A function type and an
/// intersection are marked, because as a union member they need parentheses:
/// `(() => A) | B` is not `() => A | B`.
struct CanonicalType {
    text: String,
    needs_union_parens: bool,
}

impl CanonicalType {
    fn plain(text: String) -> Self {
        CanonicalType {
            text,
            needs_union_parens: false,
        }
    }
}

impl TypeText<'_> {
    /// A type: (ours) a conditional type, `C extends E ? T : F`, by its
    /// parts, or a union.
    fn union(&mut self) -> Option<CanonicalType> {
        self.bounded(Self::union_unbounded)
    }

    /// (Ours.) `read`, unless `MAX_NESTING` reads are open. Every recursion
    /// of the reader goes through `union` or `postfix` (a bracket, a
    /// function's return type, a conditional's branch, a prefix operator),
    /// so past the bound the reader gives up and the text is compared as
    /// written.
    fn bounded(
        &mut self,
        read: impl FnOnce(&mut Self) -> Option<CanonicalType>,
    ) -> Option<CanonicalType> {
        if self.depth >= MAX_NESTING {
            return None;
        }
        self.depth += 1;
        let ty = read(self);
        self.depth -= 1;
        ty
    }

    fn union_unbounded(&mut self) -> Option<CanonicalType> {
        let check = self.plain_union()?;
        if !self.eat(" extends ") {
            return Some(check);
        }
        let extends = self.plain_union()?;
        if !self.eat(" ? ") {
            return None;
        }
        let when_true = self.union_text()?;
        if !self.eat(" : ") {
            return None;
        }
        let when_false = self.union_text()?;
        Some(CanonicalType {
            text: format!(
                "{} extends {} ? {when_true} : {when_false}",
                Self::grouped(check),
                Self::grouped(extends)
            ),
            needs_union_parens: true,
        })
    }

    /// A member's text, parenthesized when it needs to be as a union's.
    fn grouped(ty: CanonicalType) -> String {
        if ty.needs_union_parens {
            format!("({})", ty.text)
        } else {
            ty.text
        }
    }

    fn plain_union(&mut self) -> Option<CanonicalType> {
        let mut members = vec![self.intersection()?];
        while self.eat(" | ") {
            members.push(self.intersection()?);
        }
        Self::join_members(members)
    }

    /// `A & B`, its operands in canonical order, as both printers may order
    /// them differently.
    fn intersection(&mut self) -> Option<CanonicalType> {
        let first_start = self.pos;
        let first = self.postfix()?;
        if !self.rest().starts_with(" & ") {
            return Some(first);
        }
        let mut operands = vec![self.operand_text(first, first_start)];
        while self.eat(" & ") {
            let start = self.pos;
            let operand = self.postfix()?;
            operands.push(self.operand_text(operand, start));
        }
        operands.sort();
        operands.dedup();
        // (Ours.) An intersection of object literal types is the object
        // type of all their members, as our printer folds it, where no two
        // declare one name.
        if let Some(merged) = merge_object_operands(&operands) {
            return Some(CanonicalType::plain(merged));
        }
        Some(CanonicalType {
            text: operands.join(" & "),
            needs_union_parens: true,
        })
    }

    /// An intersection operand's text, parenthesized where it was written in
    /// parentheses: a grouped union or function type binds looser than `&`.
    /// Text that already starts with `(`, such as `(A | B)[]` or a function
    /// type, is left as is; both printers' text normalizes the same way, so the
    /// comparison stays exact.
    fn operand_text(&self, operand: CanonicalType, start: usize) -> String {
        if self.text[start..].starts_with('(') && !operand.text.starts_with('(') {
            format!("({})", operand.text)
        } else {
            operand.text
        }
    }

    /// An optional field's type, without the `undefined` its `?` already implies:
    /// `a?: T | undefined` is `a?: T` without `exactOptionalPropertyTypes`.
    fn optional_type(&mut self, strip_undefined: bool) -> Option<String> {
        if !strip_undefined {
            return self.union_text();
        }
        let mut members = Vec::new();
        loop {
            if !self.eat_word("undefined") {
                members.push(self.postfix()?);
            }
            if !self.eat(" | ") {
                break;
            }
        }
        // (Ours.) An optional member of `never` holds `undefined` only, as
        // one of `undefined`: `tsc` prints `a?: never`, we print
        // `a?: undefined`.
        members.retain(|member| member.text != "never");
        if members.is_empty() {
            return Some("undefined".to_string());
        }
        Some(Self::join_members(members)?.text)
    }

    fn join_members(mut members: Vec<CanonicalType>) -> Option<CanonicalType> {
        if members.len() == 1 {
            return members.pop();
        }
        // (Ours.) Members of one canonical text are one member: `tsc`
        // prints two function types it keeps apart alike,
        // `(() => void) | (() => void)`, where we print one.
        members.sort_by(|a, b| a.text.cmp(&b.text));
        members.dedup_by(|a, b| a.text == b.text);
        if members.len() == 1 {
            return members.pop();
        }
        let mut texts: Vec<String> = members
            .into_iter()
            .map(|m| {
                if m.needs_union_parens {
                    format!("({})", m.text)
                } else {
                    m.text
                }
            })
            .collect();
        texts.sort();
        texts.dedup();
        drop_literals_beside_their_base(&mut texts);
        // (Ours.) `never` adds nothing to a union, which one printer may
        // reduce and the other not: an uninitialized `let x: never` is the
        // slot `never | undefined`.
        if texts.len() > 1 {
            texts.retain(|text| text != "never");
        }
        Some(CanonicalType::plain(texts.join(" | ")))
    }

    fn union_text(&mut self) -> Option<String> {
        self.union().map(|ty| ty.text)
    }

    fn postfix(&mut self) -> Option<CanonicalType> {
        self.bounded(Self::postfix_unbounded)
    }

    fn postfix_unbounded(&mut self) -> Option<CanonicalType> {
        // `readonly` applies to the whole postfix type after it: `readonly T[][]`;
        // (ours) so do `keyof`, `unique` and `infer`.
        for operator in ["readonly ", "keyof ", "unique ", "infer "] {
            if self.eat(operator) {
                let operand = self.postfix()?;
                return Some(CanonicalType::plain(format!("{operator}{}", operand.text)));
            }
        }
        let mut ty = self.primary()?;
        loop {
            if self.eat("[]") {
                ty = CanonicalType::plain(format!("({})[]", ty.text));
            } else if self.eat("[") {
                // (Ours.) An indexed access, `T[K]`.
                let index = self.union_text()?;
                if !self.eat("]") {
                    return None;
                }
                ty = CanonicalType::plain(format!("({})[{index}]", ty.text));
            } else {
                return Some(ty);
            }
        }
    }

    /// An optional tuple slot drops a redundant `| undefined` the way an
    /// optional property does (the options have no
    /// `exactOptionalPropertyTypes`): `text`, the slot's canonical type,
    /// read again as an optional one. (Ours.) The second read keeps this
    /// one's open reads (`MAX_NESTING` bounds both), and reads a slot it
    /// holds as written, which its own read already did, so that each
    /// level is read again once, not once per slot around it.
    fn canonical_optional_type(&self, text: &str) -> Option<String> {
        if self.canonical {
            return Some(text.to_string());
        }
        let mut reader = TypeText {
            text,
            pos: 0,
            renamed: self.renamed,
            depth: self.depth,
            canonical: true,
        };
        let canonical = reader.optional_type(true)?;
        (reader.pos == text.len()).then_some(canonical)
    }

    /// A tuple element. Its label is dropped, like a parameter name: `tsc` prints
    /// `[x: number]`, we print `[number]`, and labels do not change the type.
    fn tuple_element(&mut self) -> Option<String> {
        let start = self.pos;
        let optional = match self.word() {
            Some(_) if self.eat("?: ") => "?",
            Some(_) if self.eat(": ") => "",
            _ => {
                self.pos = start;
                ""
            }
        };
        let ty = self.union_text()?;
        let optional = if self.eat("?") { "?" } else { optional };
        let ty = if optional.is_empty() {
            ty
        } else {
            self.canonical_optional_type(&ty)?
        };
        Some(format!("{ty}{optional}"))
    }

    fn primary(&mut self) -> Option<CanonicalType> {
        if self.rest().starts_with('(') {
            return self.function_or_group();
        }
        if self.eat("{") {
            return self.object().map(CanonicalType::plain);
        }
        if self.eat("[") {
            let elements = self.list("]", Self::tuple_element)?;
            return Some(CanonicalType::plain(format!("[{}]", elements.join(", "))));
        }
        if self.rest().starts_with(['"', '\'']) {
            return self.string_literal().map(CanonicalType::plain);
        }
        if let Some(literal) = self.no_substitution_template() {
            return Some(CanonicalType::plain(literal));
        }
        if self.eat("<") {
            return self.generic_signature();
        }
        let name = canonical_name(&self.word()?, self.renamed);
        if self.eat("<") {
            let args = self.list(">", Self::union_text)?;
            return Some(CanonicalType::plain(canonical_generic(&name, &args)));
        }
        Some(CanonicalType::plain(name))
    }

    /// `(a: T, b?: U) => R` reads as `(T, U?) => R`; anything else in
    /// parentheses is a grouped type, read as what it groups.
    fn function_or_group(&mut self) -> Option<CanonicalType> {
        let start = self.pos;
        self.eat("(");
        if let Some(params) = self.list(")", Self::parameter)
            && self.eat(" => ")
        {
            let params = spread_tuple_rest(params);
            let ret = self.return_type()?;
            return Some(CanonicalType {
                text: format!("({}) => {ret}", params.join(", ")),
                needs_union_parens: true,
            });
        }
        self.pos = start + 1;
        let inner = self.union()?;
        self.eat(")").then_some(inner)
    }

    /// A function type's return type. (Ours.) A type predicate is the
    /// `boolean` the function returns, and an assertion its `void`: the text
    /// of a `TypedAst` function type leaves its predicate out (its
    /// `predicate` holds it, and a call).
    fn return_type(&mut self) -> Option<String> {
        let start = self.pos;
        if self.eat("asserts ") && self.word().is_some() {
            if self.eat(" is ") {
                self.union_text()?;
            }
            return Some("void".to_string());
        }
        self.pos = start;
        if self.word().is_some() && self.eat(" is ") {
            self.union_text()?;
            return Some("boolean".to_string());
        }
        self.pos = start;
        self.union_text()
    }

    /// (Ours.) `<T extends C = D>(a: T) => R`, after its `<`: the type
    /// parameters, each by its canonical name, constraint and default, then
    /// the function type.
    fn generic_signature(&mut self) -> Option<CanonicalType> {
        let parameters = self.list(">", Self::type_parameter)?;
        if !self.rest().starts_with('(') {
            return None;
        }
        let function = self.function_or_group()?;
        function.needs_union_parens.then(|| CanonicalType {
            text: format!("<{}>{}", parameters.join(", "), function.text),
            needs_union_parens: true,
        })
    }

    /// A type parameter by its canonical name and constraint. (Ours.) Its
    /// `const` modifier and its default are inference's, which the tree's
    /// type has no part in: a function type of the tree has neither.
    fn type_parameter(&mut self) -> Option<String> {
        self.eat("const ");
        let mut text = canonical_name(&self.word()?, self.renamed);
        if self.eat(" extends ") {
            text = format!("{text} extends {}", self.union_text()?);
        }
        if self.eat(" = ") {
            self.union_text()?;
        }
        Some(text)
    }

    fn parameter(&mut self) -> Option<String> {
        let rest = if self.eat("...") { "..." } else { "" };
        // `tsc` prints a destructured parameter by its pattern, `([a, b]: T) => R`;
        // like a name, the pattern doesn't change the parameter's type.
        if !self.eat_binding_pattern() {
            self.word()?;
        }
        let optional = if self.eat("?") { "?" } else { "" };
        if !self.eat(": ") {
            return None;
        }
        let ty = self.optional_type(!optional.is_empty())?;
        Some(format!("{rest}{ty}{optional}"))
    }

    fn object(&mut self) -> Option<String> {
        let mut fields = Vec::new();
        self.eat(" ");
        while !self.eat("}") {
            let readonly = ["readonly ", "+readonly ", "-readonly "]
                .into_iter()
                .find(|modifier| self.eat(modifier))
                .map_or("", |modifier| modifier.trim_start_matches('+'));
            let name = self.object_member_name()?;
            let optional = ["?", "+?", "-?"]
                .into_iter()
                .find(|modifier| self.eat(modifier))
                .map_or("", |modifier| modifier.trim_start_matches('+'));
            let ty = self.field_type(!optional.is_empty())?;
            fields.push(format!("{readonly}{name}{optional}: {ty}"));
            let separated = self.eat(";") || self.eat(",");
            self.eat(" ");
            if !separated && !self.rest().starts_with('}') {
                return None;
            }
        }
        fields.sort();
        Some(if fields.is_empty() {
            "{}".to_string()
        } else {
            format!("{{ {} }}", fields.join("; "))
        })
    }

    /// A member's type after its name: `: T`, or a method signature's `(a: T): R`,
    /// which is the field `m: (a: T) => R`.
    fn field_type(&mut self, is_optional: bool) -> Option<String> {
        // (Ours.) A generic method, `m<T>(a: T): R`, is the field
        // `m: <T>(a: T) => R`.
        let type_parameters = if self.eat("<") {
            let parameters = self.list(">", Self::type_parameter)?;
            if !self.rest().starts_with('(') {
                return None;
            }
            format!("<{}>", parameters.join(", "))
        } else {
            String::new()
        };
        if self.eat("(") {
            let params = self.list(")", Self::parameter)?;
            if !self.eat(": ") {
                return None;
            }
            let ret = self.return_type()?;
            return Some(format!("{type_parameters}({}) => {ret}", params.join(", ")));
        }
        if !type_parameters.is_empty() {
            return None;
        }
        if !self.eat(": ") {
            return None;
        }
        if is_optional {
            return self.optional_type(true);
        }
        self.union_text()
    }

    /// Index parameter names are labels; their key types remain significant. A
    /// name that isn't an identifier is quoted, as both printers write `"a b"`.
    /// (Ours.) A quoted name that is an identifier or a number is the bare
    /// name: `tsc` prints `{ 1: T }` and `{ "new"(): T }`, we print
    /// `{ "1": T }` and `{ new: () => T }`. A mapped type's key, `[P in K]`
    /// (`as N`), is the member name `[P in K]` by its key's canonical name.
    fn object_member_name(&mut self) -> Option<String> {
        if self.rest().starts_with(['"', '\'']) {
            let quoted = self.string_literal()?;
            let name = &quoted[1..quoted.len() - 1];
            let bare = !name.contains('\\') && (is_identifier(name) || is_number_literal(name));
            return Some(if bare { name.to_string() } else { quoted });
        }
        if !self.eat("[") {
            return self.word();
        }
        let key = self.word()?;
        if self.eat(" in ") {
            let mut text = format!(
                "[{} in {}",
                canonical_name(&key, self.renamed),
                self.union_text()?
            );
            if self.eat(" as ") {
                text = format!("{text} as {}", self.union_text()?);
            }
            return self.eat("]").then(|| format!("{text}]"));
        }
        if !self.eat(": ") {
            return None;
        }
        let key = self.union_text()?;
        self.eat("]").then(|| format!("[key: {key}]"))
    }

    /// Items read by `item`, separated by `, `, through the closing `close`.
    fn list(
        &mut self,
        close: &str,
        mut item: impl FnMut(&mut Self) -> Option<String>,
    ) -> Option<Vec<String>> {
        let mut items = Vec::new();
        if self.eat(close) {
            return Some(items);
        }
        loop {
            items.push(item(self)?);
            if self.eat(close) {
                return Some(items);
            }
            if !self.eat(", ") {
                return None;
            }
        }
    }

    /// A quoted string, double-quoted: (ours) `tsc` prints a literal type
    /// in the quotes its source wrote, `'a'`, where we print `"a"`.
    fn string_literal(&mut self) -> Option<String> {
        let rest = self.rest();
        let quote = rest.chars().next()?;
        let end = 1 + closing_quote(&rest[1..], quote)? + 1;
        let literal = if quote == '"' {
            rest[..end].to_string()
        } else {
            let body = rest[1..end - 1].replace("\\'", "'").replace('"', "\\\"");
            format!("\"{body}\"")
        };
        self.pos += end;
        Some(literal)
    }

    /// (Ours.) A template literal type of no substitution, `` `a` ``, is the
    /// string literal `"a"`, as which we print it; `tsc` prints the spelling
    /// its source wrote.
    fn no_substitution_template(&mut self) -> Option<String> {
        let body = self.rest().strip_prefix('`')?;
        let end = body.find(['`', '\\', '$'])?;
        if !body[end..].starts_with('`') {
            return None;
        }
        let literal = format!("\"{}\"", body[..end].replace('"', "\\\""));
        self.pos += end + 2;
        Some(literal)
    }

    /// A name, keyword, or number: everything up to the next delimiter.
    fn word(&mut self) -> Option<String> {
        let rest = self.rest();
        let len = rest.find(|c| !is_word_char(c)).unwrap_or(rest.len());
        if len == 0 {
            return None;
        }
        let word = rest[..len].to_string();
        self.pos += len;
        Some(word)
    }

    /// A balanced `[…]` or `{…}` binding pattern, skipped whole.
    fn eat_binding_pattern(&mut self) -> bool {
        let rest = self.rest();
        if !rest.starts_with(['[', '{']) {
            return false;
        }
        let mut depth = 0usize;
        for (i, c) in rest.char_indices() {
            match c {
                '[' | '{' => depth += 1,
                ']' | '}' => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += i + 1;
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// `word` as a whole type: not the start of a longer name, an array (`[]`)
    /// or a generic (`<`).
    fn eat_word(&mut self, word: &str) -> bool {
        let rest = self.rest();
        let whole = rest.strip_prefix(word).is_some_and(|after| {
            !after.starts_with(|c: char| is_word_char(c) || matches!(c, '[' | '<'))
        });
        if whole {
            self.pos += word.len();
        }
        whole
    }

    fn eat(&mut self, token: &str) -> bool {
        let matched = self.rest().starts_with(token);
        if matched {
            self.pos += token.len();
        }
        matched
    }

    fn rest(&self) -> &str {
        &self.text[self.pos..]
    }
}

/// (Ours.) The parameters of a function type, its last one a rest of a
/// tuple type spread into one parameter per element: `tsc` prints
/// `(a: A, b?: B) => R` where we print `(...arg0: [A, B?]) => R`.
fn spread_tuple_rest(mut params: Vec<String>) -> Vec<String> {
    let Some(elements) = params
        .last()
        .and_then(|last| last.strip_prefix("...["))
        .and_then(|rest| rest.strip_suffix(']'))
        .map(str::to_string)
    else {
        return params;
    };
    let Some(elements) = split_top_level(&elements, ", ") else {
        return params;
    };
    params.pop();
    params.extend(
        elements
            .into_iter()
            .map(str::to_string)
            .filter(|e| !e.is_empty()),
    );
    params
}

/// `text` split at each `separator` outside brackets and quotes.
fn split_top_level<'t>(text: &'t str, separator: &str) -> Option<Vec<&'t str>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let mut quoted = None;
    for (i, c) in text.char_indices() {
        match (quoted, c) {
            (Some(q), _) if c == q => quoted = None,
            (Some(_), _) => {}
            (None, '"' | '`') => quoted = Some(c),
            (None, '(' | '[' | '{' | '<') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            (None, '>') if !text[..i].ends_with('=') => depth -= 1,
            _ if depth == 0
                && quoted.is_none()
                && text[i..].starts_with(separator)
                && i >= start =>
            {
                parts.push(&text[start..i]);
                start = i + separator.len();
            }
            _ => {}
        }
    }
    (depth == 0 && quoted.is_none()).then(|| {
        parts.push(&text[start..]);
        parts
    })
}

/// The object type of the members of `operands`, canonical object types
/// each (`{ a: T; b: U }`, sorted), when every operand is one and no member
/// name repeats.
fn merge_object_operands(operands: &[String]) -> Option<String> {
    let mut members: Vec<&str> = Vec::new();
    for operand in operands {
        if operand == "{}" {
            continue;
        }
        let body = operand.strip_prefix("{ ")?.strip_suffix(" }")?;
        members.extend(split_members(body)?);
    }
    let mut names: Vec<&str> = members.iter().map(|member| member_name(member)).collect();
    names.sort_unstable();
    let count = names.len();
    names.dedup();
    if names.len() != count || names.iter().any(|name| name.starts_with('[')) {
        return None;
    }
    members.sort_unstable();
    Some(if members.is_empty() {
        "{}".to_string()
    } else {
        format!("{{ {} }}", members.join("; "))
    })
}

/// The members of a canonical object type's body, split at its top-level
/// `; `.
fn split_members(body: &str) -> Option<Vec<&str>> {
    split_top_level(body, "; ")
}

/// A canonical member's name: before its `?: ` or `: `, without `readonly `.
fn member_name(member: &str) -> &str {
    let member = member.strip_prefix("readonly ").unwrap_or(member);
    let end = member.find([':', '?']).unwrap_or(member.len());
    &member[..end]
}

/// A generic type's canonical text. Three spellings only `tsc` uses read as ours:
/// - `Uint8Array<ArrayBuffer>`: `tsc` names the buffer behind it, which ours has
///   no choice of;
/// - `Record<string, V>` / `Record<number, V>`: the index signatures we print;
/// - `ArrayIterator<T>`: `tsc`'s name for an array's iterator, which is our
///   `Iterator<T>`.
fn canonical_generic(name: &str, args: &[String]) -> String {
    match (name, args) {
        ("Uint8Array", [buffer]) if buffer == "ArrayBuffer" || buffer == "ArrayBufferLike" => {
            name.to_string()
        }
        ("Record", [key, value]) if matches!(key.as_str(), "string" | "number") => {
            format!("{{ [key: {key}]: {value} }}")
        }
        ("ArrayIterator", _) => format!("Iterator<{}>", args.join(", ")),
        // (Ours.) `Record<K, V>` is the mapped type it is an alias of, as
        // our printer writes it, and `NoInfer<T>`, a mark for inference, is
        // `T`.
        ("Record", [key, value]) => format!("{{ [P in {key}]: {value} }}"),
        ("NoInfer", [ty]) => ty.clone(),
        _ => format!("{name}<{}>", args.join(", ")),
    }
}

/// (Ours.) A type's name: of our printer's (`renamed`), without the `_<n>`
/// it gives a type parameter that another of its name shadows (`T_1`), and
/// that `tsc` names by its own name, `T`: both name the same parameter. A
/// name `tsc` prints keeps its suffix, as a type the source names `T_1`.
fn canonical_name(name: &str, renamed: bool) -> String {
    // `tsc` qualifies a global's name that a local one shadows,
    // `globalThis.Map`: the name of the global scope's type.
    let name = name.strip_prefix("globalThis.").unwrap_or(name);
    match name.rsplit_once('_') {
        Some((base, number))
            if renamed
                && is_identifier(base)
                && !number.is_empty()
                && number.chars().all(|c| c.is_ascii_digit()) =>
        {
            base.to_string()
        }
        _ => name.to_string(),
    }
}

/// Drops each union member that is a literal of a base type the union also has:
/// `string | "a"` is `string`. `tsc` prints the reduced union; ours may not
/// reduce it. A bigint literal (`1n`) is not a `number`.
fn drop_literals_beside_their_base(members: &mut Vec<String>) {
    let has = |base: &str| members.iter().any(|m| m == base);
    let (has_string, has_number, has_bigint, has_boolean) =
        (has("string"), has("number"), has("bigint"), has("boolean"));
    members.retain(|m| {
        let is_numeric = is_signed_number_literal(m);
        let is_bigint = is_numeric && m.ends_with('n');
        // `tsc` prints a string literal type double-quoted.
        let absorbed = has_string && m.starts_with('"') && is_string_literal(m)
            || has_number && is_numeric && !is_bigint
            || has_bigint && is_bigint
            || has_boolean && matches!(m.as_str(), "true" | "false");
        !absorbed
    });
}

/// A character of a name, keyword or number as the type reader reads one.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '-')
}

pub(super) fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizing_keeps_a_function_union_member_distinct() {
        assert_ne!(
            normalize_type("(() => number) | string"),
            normalize_type("() => number | string")
        );
    }

    #[test]
    fn a_name_tsc_qualifies_is_the_name_we_print() {
        for (tsc, ours) in [
            ("import(\"./b\").Named", "Named"),
            ("import(\"./a.b\").N.A | undefined", "A | undefined"),
            ("types.A", "A"),
            // An enum's member keeps its enum.
            ("keys.E1.A", "E1.A"),
            ("import(\"./keys\").E1.A", "E1.A"),
            (
                "(p: things.A, q: import(\"./b\").B<things.A>) => C",
                "(arg0: A, arg1: B<A>) => C",
            ),
            ("{ [k: string]: a.b.C[]; }", "{ [key: string]: C[] }"),
            ("\"a.B\" | n.B", "B | \"a.B\""),
            ("import(\"./b\").\u{e9}t\u{e9}", "\u{e9}t\u{e9}"),
        ] {
            assert!(same_type("x", tsc, ours), "{tsc} / {ours}");
        }
    }

    #[test]
    fn a_bare_name_of_ours_does_not_say_whose_it_is() {
        // The limit of `unqualified` (D-1219): our printer writes `A` of
        // each of these.
        assert!(same_type("x", "{ x: a.A; y: a.A; }", "{ x: A; y: A }"));
        assert!(same_type("x", "E.A", "A"));
        // Two names of `tsc`'s stay a difference to be explained.
        assert!(!same_type("x", "{ x: a.A; y: b.A; }", "{ x: A; y: A }"));
    }

    #[test]
    fn a_name_tsc_qualifies_is_no_other_name() {
        for (tsc, ours) in [
            ("import(\"./b\").Named", "Other"),
            ("types.A", "types"),
            ("keys.E1.A", "E1.B"),
            ("keys.E1.A", "E2.A"),
            // Only `tsc` qualifies a name.
            ("A", "types.A"),
            // Two names that would both be ours may be two declarations.
            ("import(\"./a\").A | import(\"./b\").A", "A"),
            ("a.A & b.A", "A"),
            ("A | b.A", "A"),
            // A string is no name.
            ("\"n.B\"", "\"B\""),
            ("n.B", "\"B\""),
            // A module's own type is no name it holds.
            ("import(\"./b\")", "b"),
            ("import(\"./b", "b"),
        ] {
            assert!(!same_type("x", tsc, ours), "{tsc} / {ours}");
        }
    }

    #[test]
    fn the_pieces_of_a_type_join_to_its_text() {
        for ty in [
            "import(\"./b\").N.A<1e5, 0x1F, 10n> | \"a.B\\\"\" | `n.${x.Y}`",
            "a. b",
            "...x.y",
            "\"open",
            "import(\"open",
            "import(\"./b\"",
            "",
        ] {
            let joined: String = pieces(ty)
                .into_iter()
                .map(|piece| match piece {
                    Piece::Name(text) | Piece::Other(text) => text,
                })
                .collect();
            assert_eq!(joined, ty);
        }
    }

    #[test]
    fn normalizing_equates_equivalent_spellings() {
        assert_eq!(
            normalize_type("(T & object) | (T & null)"),
            normalize_type("(T & null) | (object & T)")
        );
        assert_ne!(
            normalize_type("T & ({} | null)"),
            normalize_type("(T & {}) | null")
        );
        assert_eq!(
            normalize_type("string | (() => number)"),
            normalize_type("(() => number) | string")
        );
        assert_eq!(
            normalize_type("(value: number) => string | null"),
            normalize_type("(arg0: number) => null | string")
        );
        assert_eq!(
            normalize_type("{ p: string; m(): number; }"),
            normalize_type("{ m: () => number; p: string }")
        );
        assert_eq!(
            normalize_type(r#"{ "a b": number; readonly x: string; }"#),
            normalize_type(r#"{ readonly x: string; "a b": number }"#)
        );
        assert_eq!(
            normalize_type(r#""a\"b" | "c""#),
            normalize_type(r#""c" | "a\"b""#)
        );
        assert_eq!(
            normalize_type("[first: number, second: string]"),
            normalize_type("[number, string]")
        );
        assert_eq!(
            normalize_type("string | readonly (number | null)[]"),
            normalize_type("readonly (null | number)[] | string")
        );
    }

    #[test]
    fn normalizing_index_signatures_ignores_only_parameter_names() {
        assert_eq!(
            normalize_type("{ readonly [name: string]: number | null; x: number; }"),
            normalize_type("{ x: number; readonly [key: string]: null | number }")
        );
        for distinct in [
            "{ [key: number]: number }",
            "{ readonly [key: string]: number }",
            "{ [key: string]: string }",
            "{ key: number }",
        ] {
            assert_ne!(
                normalize_type("{ [name: string]: number }"),
                normalize_type(distinct)
            );
        }
    }

    /// `(rule, tsc's text, ours)`, asserted equal after normalizing.
    const TSC_ONLY_SPELLINGS: &[(&str, &str, &str)] = &[
        (
            "Record<string, V>",
            "Record<string, number | null>",
            "{ [key: string]: null | number }",
        ),
        ("ArrayIterator", "ArrayIterator<number>", "Iterator<number>"),
        (
            "optional undefined",
            "{ sn?: string | number | undefined; }",
            "{ sn?: number | string }",
        ),
        (
            "binding pattern",
            "([a, { b }, ...c]: number[]) => void",
            "(arg0: number[]) => void",
        ),
        (
            "literal beside its base",
            r#"string | "bar" | number | 1 | -2 | 1_000 | .5 | boolean | true | bigint | -1n"#,
            "bigint | boolean | number | string",
        ),
    ];

    /// `(rule, tsc's text, ours)`, which must stay different after normalizing.
    const DISTINCT_SPELLINGS: &[(&str, &str, &str)] = &[
        ("null and undefined", "null", "undefined"),
        (
            "nullable and optional values",
            "number | null",
            "number | undefined",
        ),
        ("undefined-only optional field", "{ a?: undefined }", "{}"),
        (
            "readonly undefined-only field",
            "{ readonly a?: undefined }",
            "{}",
        ),
        (
            "Record with a different key domain",
            "Record<number, string>",
            "{ [key: string]: string }",
        ),
        (
            "Record with three arguments",
            "Record<string, string, number>",
            "{ [key: string]: string }",
        ),
        (
            "optional null",
            "{ sn?: number | string }",
            "{ sn?: null | number | string }",
        ),
        (
            "required field",
            "{ sn: number | string }",
            "{ sn?: number | string }",
        ),
        (
            "our null for tsc's undefined field",
            "{ b?: undefined }",
            "{ b?: null }",
        ),
        ("undefined array", "{ a?: undefined[] }", "{}"),
        ("a bigint literal isn't a number", "number | 1n", "number"),
        (
            "a string literal isn't a number",
            r#"number | "1""#,
            "number",
        ),
        (
            "a string literal isn't a boolean",
            r#"boolean | "true""#,
            "boolean",
        ),
        ("a literal without its base", r#""bar" | number"#, "number"),
        (
            "a negative bigint literal isn't a number",
            "number | -1n",
            "number",
        ),
        (
            "a hex bigint literal isn't a number",
            "number | 0x1n",
            "number",
        ),
        (
            "a grouped union isn't a literal",
            r#"string | ("a" | number)"#,
            "string",
        ),
        ("a longer name isn't undefined", "{ a?: undefinedX }", "{}"),
    ];

    #[test]
    fn normalizing_reads_tsc_only_spellings_as_ours() {
        for (rule, tsc, ours) in TSC_ONLY_SPELLINGS {
            assert!(same_type("x", tsc, ours), "{rule}");
        }
    }

    #[test]
    fn normalizing_keeps_distinct_types_distinct() {
        for (rule, tsc, ours) in DISTINCT_SPELLINGS {
            assert!(!same_type("x", tsc, ours), "{rule}");
        }
    }

    #[test]
    fn only_this_as_this_counts_as_its_class() {
        assert!(same_type("this", "this", "Base2<T>"));
        assert!(same_type("this", "this", "Derived"));
        assert!(same_type("this", "this", "Box<Map<K, V>>"));
        assert!(same_type("this", "this", "Box<() => void>"));
        assert!(!same_type("x", "this", "Base2<T>"));
        for not_a_class in [
            "<error>",
            "unknown",
            "any",
            "number",
            "A | B",
            "A<B> | C<D>",
            "A<B> & C<D>",
            "A<B>[]",
            "{ x: number }",
            "() => void",
        ] {
            assert!(!same_type("this", "this", not_a_class), "{not_a_class}");
        }
    }

    #[test]
    fn normalizing_keeps_readonly_distinct() {
        assert_ne!(
            normalize_type("readonly number[]"),
            normalize_type("number[]")
        );
        assert_ne!(
            normalize_type("readonly number[][]"),
            normalize_type("(readonly number[])[]")
        );
    }

    #[test]
    fn normalizing_drops_only_the_buffer_of_a_uint8array() {
        for buffer in ["ArrayBuffer", "ArrayBufferLike"] {
            assert_eq!(
                normalize_type(&format!("string | Uint8Array<{buffer}>")),
                normalize_type("Uint8Array | string")
            );
        }
        assert_ne!(
            normalize_type("Map<string, ArrayBuffer>"),
            normalize_type("Map")
        );
    }

    #[test]
    fn only_a_single_literal_is_skipped() {
        for literal in [
            "+1",
            "1e-5",
            "-1E+5",
            "- 10000000000000",
            "1",
            "-1",
            "1.5",
            ".5",
            "0x10",
            "10n",
            "'a'",
            r#""a\"b""#,
            "`t`",
            "true",
            "null",
        ] {
            assert!(is_literal(literal), "{literal}");
        }
        for expression in [
            "_",
            "_1",
            "-_1",
            "_e1",
            "0xe-1",
            "1.5.toFixed",
            "1e3.toFixed",
            "1e",
            ".",
            r#""a" + "b""#,
            "'a' == 'b'",
            "`a${b}`",
            "NaN",
            "Infinity",
            "x",
            "- x",
            "-(1)",
            "- 1 + 2",
        ] {
            assert!(!is_literal(expression), "{expression}");
        }
    }

    #[test]
    fn optional_parameters_normalize_redundant_undefined_without_losing_requiredness() {
        assert_eq!(
            normalize_type("(x?: number | undefined) => void"),
            normalize_type("(arg0?: number) => void")
        );
        assert_ne!(
            normalize_type("(x: number | undefined) => void"),
            normalize_type("(arg0?: number) => void")
        );
        assert_eq!(
            normalize_type("[x?: number, y?: string]"),
            normalize_type("[number?, string?]")
        );
        assert_eq!(
            normalize_type("[x: number, y?: string]"),
            normalize_type("[number, (string | undefined)?]")
        );
        assert_ne!(
            normalize_type("[number, string | undefined]"),
            normalize_type("[number, string?]")
        );
        assert_eq!(
            normalize_type("{ m?(x: number): string }"),
            normalize_type("{ m?: (arg0: number) => string }")
        );
    }

    #[test]
    fn non_nullable_of_a_type_parameter_is_its_intersection_with_empty_object() {
        assert!(same_type("x", "NonNullable<T>", "T & {}"));
        assert!(same_type("x", "U | NonNullable<T>", "U | (T & {})"));
        assert!(same_type(
            "x",
            "NonNullable<A | B> | NonNullable<T>",
            "NonNullable<A | B> | (T & {})"
        ));
        assert!(!same_type("x", "NonNullable<T>", "T"));
    }

    /// Each rule of the normalizer with a type `tsc` spells and ours.
    const SPELLINGS: &[(&str, &str, &str)] = &[
        (
            "single quotes",
            "(x?: 'hello') => void",
            "(arg0?: \"hello\") => void",
        ),
        ("a quote in single quotes", r#"'a"b'"#, r#""a\"b""#),
        ("a numeric name", "{ 1: number; }", r#"{ "1": number }"#),
        (
            "a keyword name",
            "{ \"new\"(x: number): number; }",
            "{ new: (arg0: number) => number }",
        ),
        ("a shadowed type parameter", "<T>() => T", "<T_1>() => T_1"),
        (
            "a constrained generic signature",
            "<P extends Params>(params: P) => Omit<P, \"a\">",
            "<P_1 extends Params>(arg0: P_1) => Omit<P_1, \"a\">",
        ),
        (
            "a mapped type",
            "{ [P in keyof T]: T[P]; }",
            "{ [P_1 in keyof T]: T[P_1] }",
        ),
        (
            "a mapped type's modifiers",
            "{ +readonly [P in K]+?: T; }",
            "{ readonly [P in K]?: T }",
        ),
        ("never in a union", "never | undefined", "undefined"),
        (
            "a type predicate",
            "(x: unknown) => x is string",
            "(arg0: unknown) => boolean",
        ),
        ("this predicate", "() => this is A", "() => boolean"),
        (
            "an assertion",
            "(x: unknown) => asserts x is string",
            "(arg0: unknown) => void",
        ),
        (
            "a plain assertion",
            "(x: unknown) => asserts x",
            "(arg0: unknown) => void",
        ),
        ("a record", "Record<K, T>", "{ [P_1 in K]: T }"),
        (
            "one function type twice",
            "(() => void) | (() => void)",
            "() => void",
        ),
        (
            "a global's qualified name",
            "globalThis.Map<unknown, unknown>",
            "Map<unknown, unknown>",
        ),
        (
            "a const type parameter",
            "<const U>(cb: () => U) => U[]",
            "<U_1>(arg0: () => U_1) => U_1[]",
        ),
        (
            "a type parameter's default",
            "<A = {}>() => A",
            "<A_1>() => A_1",
        ),
        (
            "a rest of a tuple",
            "(s: string, n?: number) => void",
            "(...arg0: [string, number?]) => void",
        ),
        (
            "a rest of a tuple after a parameter",
            "(a: A, b: B) => void",
            "(arg0: A, ...arg1: [B]) => void",
        ),
        (
            "an optional never",
            "{ readonly value?: never; }",
            "{ readonly value?: undefined }",
        ),
        (
            "a conditional type",
            "<K extends T>() => null extends T ? K | null : K",
            "<K_2 extends T>() => null extends T ? K_2 | null : K_2",
        ),
        (
            "a conditional type of mapped types",
            "string extends keyof P ? { [K in keyof P]: P[K]; } : P",
            "string extends keyof P ? { [K_1 in keyof P]: P[K_1] } : P",
        ),
        (
            "an inferred type",
            "T extends Array<infer U> ? U : never",
            "T extends Array<infer U_1> ? U_1 : never",
        ),
        ("no inference", "(a: NoInfer<A>) => B", "(arg0: A) => B"),
        (
            "a template of no substitution",
            "{ readonly a: `⚠️`; }",
            "{ readonly a: \"⚠️\" }",
        ),
        (
            "generic methods",
            "{ foo<T>(value: T): T; bar<M extends string>(): void; }",
            "{ bar: <M_2 extends string>() => void; foo: <T_1>(arg0: T_1) => T_1 }",
        ),
        (
            "objects intersected",
            "{ bar: number; } & { foo: number; }",
            "{ bar: number; foo: number }",
        ),
        (
            "objects of functions intersected",
            "{ a: (x: { y: 1; }) => void; } & { b?: string; }",
            "{ a: (arg0: { y: 1 }) => void; b?: string }",
        ),
    ];

    #[test]
    fn normalizing_reads_the_spellings_of_our_printer_as_tsc_s() {
        for &(rule, tsc, ours) in SPELLINGS {
            assert!(same_type("x", tsc, ours), "{rule}");
        }
    }

    #[test]
    fn a_type_nested_too_deep_is_compared_as_written() {
        // Each form nests one more level of the reader per `level`: brackets,
        // return types, members, prefix operators and conditional branches.
        let forms: [(&str, &str); 6] = [
            ("[", "]"),
            ("() => ", ""),
            ("[() => ", "]"),
            ("{ a: () => ", " }"),
            ("keyof ", ""),
            ("A extends B ? C : ", ""),
        ];
        let nested = |(open, close): (&str, &str), levels: usize, inner: &str| {
            format!("{}{inner}{}", open.repeat(levels), close.repeat(levels))
        };
        // On a thread of the runner's stack: within the bound the reader
        // reads each form (`'a'` is `"a"`); beyond it, the text is compared
        // as written, with no overflow, and the two spellings are no longer
        // one.
        let results = std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || {
                forms.map(|form| {
                    // A level of these forms is at most four reads.
                    let within = nested(form, MAX_NESTING / 4 - 1, "'a'");
                    let within = same_type("x", &within, &within.replace('\'', "\""));
                    let deep = nested(form, 4 * MAX_NESTING + 2000, "'a'");
                    let written = normalize_type(&deep) == collapse_whitespace(&deep);
                    let beyond = same_type("x", &deep, &deep.replace('\'', "\""));
                    (form.0, within, written, beyond)
                })
            })
            .unwrap()
            .join()
            .unwrap();
        for (form, within, written, beyond) in results {
            assert!(within, "{form}");
            assert!(written, "{form}");
            assert!(!beyond, "{form}");
        }
        // An optional tuple slot's type is read again as an optional one,
        // within the same bound (on the runner's stack), and once a level:
        // 40 levels of nested optional slots read in linear time, where a
        // read per slot around it would take 2^40.
        let slots = std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(|| {
                let deep = format!(
                    "{}'a'{}?]{}",
                    "[".repeat(100),
                    "[]".repeat(250),
                    "]".repeat(100)
                );
                let deep = normalize_type(&deep) == collapse_whitespace(&deep);
                let nested = |inner: &str| format!("{}{inner}{}", "[".repeat(40), "?]".repeat(40));
                let started = std::time::Instant::now();
                let read = same_type("x", &nested("'a' | undefined"), &nested("\"a\""));
                (deep, read, started.elapsed())
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(slots.0, "past the bound, as written");
        assert!(slots.1, "an optional slot drops `undefined` at each level");
        assert!(slots.2 < std::time::Duration::from_secs(1), "{:?}", slots.2);
        // The bound is the reader's, not a measure of the text: a type wide
        // but shallow is read.
        let wide = format!("{{ {}}}", "a: () => 'a'; ".repeat(4 * MAX_NESTING));
        assert_ne!(normalize_type(&wide), collapse_whitespace(&wide));
    }

    #[test]
    fn normalizing_keeps_two_types_apart() {
        for (rule, a, b) in [
            (
                "a name that needs its quotes",
                r#"{ "a b": number }"#,
                "{ a: number }",
            ),
            ("a type named with a suffix", "T_x", "T"),
            ("a type tsc names with a number", "Foo_2", "Foo"),
            ("never alone", "never", "undefined"),
            (
                "a predicate is no void",
                "(x: unknown) => x is string",
                "(arg0: unknown) => void",
            ),
            ("a type named is", "() => is", "() => boolean"),
            (
                "objects of one name intersected",
                "{ a: 1; } & { a: number; }",
                "{ a: 1 }",
            ),
            (
                "an object and a name intersected",
                "{ a: 1; } & B",
                "{ a: 1; b: 2 }",
            ),
            ("a template of a substitution", "`a${string}`", "\"a\""),
            ("a record of other keys", "Record<K, T>", "{ [P in J]: T }"),
            (
                "a conditional type's branches",
                "T extends U ? A : B",
                "T extends U ? B : A",
            ),
            (
                "a required never",
                "{ value: never; }",
                "{ value: undefined }",
            ),
            (
                "a rest of a tuple's length",
                "(s: string) => void",
                "(...arg0: [string, string]) => void",
            ),
            ("a mapped type's key", "{ [P in K]: T }", "{ [P in J]: T }"),
            (
                "removed optionality",
                "{ [P in K]-?: T }",
                "{ [P in K]?: T }",
            ),
            ("an indexed access's index", "T[P]", "T[K]"),
            ("an array of an indexed access", "T[P][]", "T[P]"),
            ("keyof", "keyof T", "T"),
        ] {
            assert!(!same_type("x", a, b), "{rule}");
        }
    }
}
