//! The names that a computed name of an object literal may have: by its
//! type, and by the text it is written with, whose start or end a template
//! or a `+` may say (`` `item_${id}` ``, `"digest:" + day`), which
//! TypeScript types as any `string`.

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_tsc_core::byte_text::UNIT_MARKER;

use crate::ast::{Ast, skip_parentheses};
use crate::copy_rules::const_value;
use crate::jsnum::Number;
use crate::prelude::{
    Checker, Name, Node, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId, is_numeric_literal_name,
};
use crate::sources::text_of;
use crate::type_parts::recorded_type;

/// Most conditional types that a key's type is followed through to what it is
/// of: a recursive one has another at each step, with no end. Past them the
/// key has no name that is told.
const MOST_CONDITIONALS: usize = 16;
/// Most expressions that the text of a key is followed through. Past them
/// nothing of it is known.
const MOST_EXPRESSIONS: usize = 100;
/// The longest text of a key that is kept whole, in bytes: of a longer one
/// half as many at its start and its end, which do not overlap.
const LONGEST_TEXT: usize = 256;
const LONGEST_END: usize = LONGEST_TEXT / 2;

/// The names of a key that is of no literal type.
pub(super) struct KeyNames {
    /// The key's type.
    of: TypeId,
    kinds: Rc<Kinds>,
    /// What is written of each string.
    written: Written,
}

/// What the types of the keys of a program list, by the type.
#[derive(Default)]
pub(super) struct KindsOfTypes(FxHashMap<TypeId, Option<Rc<Kinds>>>);

/// The names that a type has beside those that it lists.
#[derive(Default)]
struct Kinds {
    /// Any string.
    string: bool,
    /// Any number.
    number: bool,
    /// Any symbol.
    symbol: bool,
    /// Those of the template types.
    patterns: Vec<TypeId>,
    /// Those of the values of generic types (`keyof T`).
    keys: Vec<KeysOf>,
}

/// A `keyof` of a generic type, whose values have members that it does not
/// list.
struct KeysOf {
    of: TypeId,
    /// Whether a symbol may be one.
    symbol: bool,
}

/// What the text of a key says of the strings it gives.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Written {
    /// The one that it is.
    Whole(String),
    /// What each begins and ends with, which do not overlap.
    Around { start: String, end: String },
    /// A number's (`` `${i}` ``).
    Number,
}

impl Default for Written {
    fn default() -> Self {
        Written::Around {
            start: String::new(),
            end: String::new(),
        }
    }
}

impl Written {
    fn may_be(&self, name: &str) -> bool {
        match self {
            Written::Whole(text) => text == name,
            Written::Around { start, end } => {
                name.len() >= start.len().saturating_add(end.len())
                    && name.starts_with(start.as_str())
                    && name.ends_with(end.as_str())
            }
            Written::Number => is_numeric_literal_name(name),
        }
    }
}

/// An end of a string.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Start,
    End,
}

impl KindsOfTypes {
    /// The names that `ty` has beside those that it lists; `None` where it has
    /// none.
    fn of(&mut self, checker: &mut Checker<'_>, ty: TypeId) -> Option<Rc<Kinds>> {
        if let Some(kinds) = self.0.get(&ty) {
            return kinds.clone();
        }
        let kinds = Kinds::of(checker, ty).map(Rc::new);
        self.0.insert(ty, kinds.clone());
        kinds
    }
}

impl Kinds {
    /// [`KindsOfTypes::of`].
    fn of(checker: &mut Checker<'_>, ty: TypeId) -> Option<Kinds> {
        let mut names = Kinds::default();
        let mut conditionals = 0_usize;
        let mut seen = FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if ty.is_nil() || !seen.insert(ty) {
                continue;
            }
            let flags = checker.ty(ty).flags;
            if let TypeData::Union(union) = &checker.ty(ty).data {
                pending.extend(union.union_or_intersection.types.iter().copied());
            } else if let TypeData::Intersection(intersection) = &checker.ty(ty).data {
                // (`string & { brand }` is any string, and `keyof T & string`
                // one of the names of a `T`.)
                let parts = intersection.union_or_intersection.types.to_vec();
                let has = |flags| {
                    parts
                        .iter()
                        .any(|&part| checker.ty(part).flags.intersects(flags))
                };
                if has(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE) {
                    continue;
                }
                let symbol = !has(TypeFlags::STRING_LIKE | TypeFlags::NUMBER_LIKE);
                let keys: Vec<KeysOf> = parts
                    .iter()
                    .filter_map(|&part| keys_of(checker, part, symbol))
                    .collect();
                if keys.is_empty() {
                    pending.extend(parts);
                } else {
                    names.keys.extend(keys);
                }
            } else if let Some(keys) = keys_of(checker, ty, true) {
                names.keys.push(keys);
            } else if flags.intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE) {
                // (One of the names that its type lists.)
            } else if flags.intersects(TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING) {
                names.patterns.push(ty);
            } else if flags.intersects(TypeFlags::CONDITIONAL) {
                // (`Extract<keyof T, string>` is a `keyof T & string`.)
                conditionals = conditionals.saturating_add(1);
                if conditionals > MOST_CONDITIONALS {
                    return None;
                }
                pending.push(checker.get_default_constraint_of_conditional_type(ty));
            } else if flags.intersects(TypeFlags::INSTANTIABLE) {
                pending.push(checker.get_constraint_of_type(ty));
            } else {
                names.string |= flags.intersects(TypeFlags::STRING_LIKE);
                names.number |= flags.intersects(TypeFlags::NUMBER_LIKE);
                names.symbol |= flags.intersects(TypeFlags::ES_SYMBOL_LIKE);
            }
        }
        let any = names.string
            || names.number
            || names.symbol
            || !names.patterns.is_empty()
            || !names.keys.is_empty();
        any.then_some(names)
    }
}

impl KeyNames {
    /// The names of the computed name `name` of the type `ty`; `None` where
    /// its type is a literal's, or a union's of literals, or an `any`, whose
    /// error is another's.
    pub(super) fn of(
        checker: &mut Checker<'_>,
        ast: &Ast,
        (name, ty): (Node, TypeId),
        types: &mut KindsOfTypes,
    ) -> Option<KeyNames> {
        let kinds = types.of(checker, ty)?;
        let written = match kinds.string {
            true => written(checker, ast, name.expression(ast)),
            false => Written::default(),
        };
        Some(KeyNames {
            of: ty,
            kinds,
            written,
        })
    }

    /// What keys of the same names have alike.
    pub(super) fn told_by(&self) -> (TypeId, Written) {
        (self.of, self.written.clone())
    }

    /// The work of [`KeyNames::may_name`].
    pub(super) fn weight(&self) -> usize {
        let types = self
            .kinds
            .patterns
            .len()
            .saturating_add(self.kinds.keys.len());
        types.saturating_mul(10).saturating_add(1)
    }

    /// Whether a name of the key is written as a number's alone.
    pub(super) fn is_a_number(&self) -> bool {
        let kinds = &self.kinds;
        kinds.number && !kinds.string && kinds.patterns.is_empty() && kinds.keys.is_empty()
    }

    /// The literal types of the key where its name is `name`: a string's, and a
    /// number's where that is one.
    pub(super) fn types_of(&self, checker: &mut Checker<'_>, ast: &Ast, name: Name) -> Vec<TypeId> {
        let name = ast.names.text(&name);
        let mut types = Vec::new();
        if !self.is_a_number() {
            types.push(checker.get_string_literal_type(name));
        }
        if self.kinds.number && is_numeric_literal_name(name) {
            types.push(checker.get_number_literal_type(Number::from_string(name)));
        }
        types
    }

    /// Whether the key may name the property `property`, which its type does
    /// not list (`keyof T` lists the members of `T`'s bound).
    pub(super) fn may_name(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        property: SymbolId,
    ) -> bool {
        let is_symbol = checker.is_known_symbol(property);
        let name = checker.sym(property).name;
        for keys in &self.kinds.keys {
            let bound = checker.get_base_constraint_or_type(keys.of);
            if (keys.symbol || !is_symbol) && checker.get_property_of_type(bound, &name).is_nil() {
                return true;
            }
        }
        if is_symbol {
            return self.kinds.symbol;
        }
        let name = ast.names.text(&name);
        if self.kinds.string && self.written.may_be(&text_of(name)) {
            return true;
        }
        if self.kinds.number && is_numeric_literal_name(name) {
            return true;
        }
        if self.kinds.patterns.is_empty() {
            return false;
        }
        let name = checker.get_string_literal_type(name);
        self.kinds
            .patterns
            .iter()
            .any(|&pattern| checker.is_type_assignable_to(name, pattern))
    }
}

/// The `keyof` that the type `ty` is of a generic type; `symbol`: whether a
/// symbol may be one of its values.
fn keys_of(checker: &Checker<'_>, ty: TypeId, symbol: bool) -> Option<KeysOf> {
    match &checker.ty(ty).data {
        TypeData::Index(index) => Some(KeysOf {
            of: index.target,
            symbol,
        }),
        _ => None,
    }
}

/// What is written of the string that `key` gives.
fn written(checker: &mut Checker<'_>, ast: &Ast, key: Node) -> Written {
    if is_a_numbers(checker, ast, key) {
        return Written::Number;
    }
    let (start, is_whole) = written_at(checker, ast, key, Side::Start);
    if is_whole {
        return Written::Whole(start);
    }
    let (end, _) = written_at(checker, ast, key, Side::End);
    Written::Around { start, end }
}

/// What the string that `key` gives begins or ends with, and whether that is
/// all of it.
fn written_at(checker: &mut Checker<'_>, ast: &Ast, key: Node, side: Side) -> (String, bool) {
    let mut key = key;
    let mut is_whole = true;
    // (A `const` may be written of itself.)
    for _ in 0..MOST_EXPRESSIONS {
        key = skip_parentheses(ast, key);
        key = match key.kind(ast) {
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                let text = key.text(ast);
                let is_kept = text.len() <= LONGEST_TEXT;
                return (kept(text, side), is_whole && is_kept);
            }
            SyntaxKind::TemplateExpression => {
                let spans = key.template_spans(ast).nodes(ast);
                let (Some(first), Some(last)) = (spans.first(), spans.last()) else {
                    return (String::new(), false);
                };
                let (text, span) = match side {
                    Side::Start => (key.head(ast), first),
                    Side::End => (last.literal(ast), last),
                };
                let text = text.text(ast);
                if !text.is_empty() {
                    return (kept(text, side), false);
                }
                // (`` `${prefix}${id}` `` begins as `prefix` does, and is
                // another string, but where it is the one of `` `${id}` ``.)
                is_whole &= only_value(ast, key).is_some();
                span.expression(ast)
            }
            SyntaxKind::BinaryExpression if is_joined(checker, ast, key) => {
                is_whole = false;
                match side {
                    Side::Start => key.left(ast),
                    Side::End => key.right(ast),
                }
            }
            SyntaxKind::Identifier => match const_value(checker, ast, key) {
                Some((_, value)) => value,
                None => break,
            },
            _ => break,
        };
    }
    (String::new(), false)
}

/// What is kept of the text `text` at its side `side`.
fn kept(text: &str, side: Side) -> String {
    if text.len() <= LONGEST_TEXT {
        return text_of(text);
    }
    // (A lone surrogate is written in more than one character, and is not to
    // be cut: nothing is known of a text of one.)
    if text.contains(UNIT_MARKER) {
        return String::new();
    }
    let part = match side {
        Side::Start => text.get(..text.floor_char_boundary(LONGEST_END)),
        Side::End => {
            let from = text.len().saturating_sub(LONGEST_END);
            text.get(text.ceil_char_boundary(from)..)
        }
    };
    part.unwrap_or_default().to_string()
}

/// The expression whose string alone the template `template` gives.
fn only_value(ast: &Ast, template: Node) -> Option<Node> {
    let spans = template.template_spans(ast).nodes(ast);
    let span = spans.first().filter(|_| spans.len() == 1)?;
    let is_alone =
        template.head(ast).text(ast).is_empty() && span.literal(ast).text(ast).is_empty();
    is_alone.then(|| span.expression(ast))
}

/// Whether the string that `key` gives is a template's of a number alone.
fn is_a_numbers(checker: &mut Checker<'_>, ast: &Ast, key: Node) -> bool {
    let mut key = skip_parentheses(ast, key);
    for _ in 0..MOST_EXPRESSIONS {
        if key.kind(ast) != SyntaxKind::Identifier {
            break;
        }
        let Some((_, value)) = const_value(checker, ast, key) else {
            break;
        };
        key = skip_parentheses(ast, value);
    }
    key.kind(ast) == SyntaxKind::TemplateExpression
        && only_value(ast, key)
            .and_then(|value| recorded_type(checker, value))
            .is_some_and(|ty| checker.ty(ty).flags.intersects(TypeFlags::NUMBER_LIKE))
}

/// Whether `sum` is a `+` that joins strings.
fn is_joined(checker: &Checker<'_>, ast: &Ast, sum: Node) -> bool {
    sum.operator_token(ast).kind(ast) == SyntaxKind::PlusToken
        && recorded_type(checker, sum)
            .is_some_and(|ty| checker.ty(ty).flags.intersects(TypeFlags::STRING_LIKE))
}
