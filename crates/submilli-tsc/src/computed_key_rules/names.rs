//! The names that a computed name of an object literal may have: by its
//! type, and by the text it is written with, whose start or end a template
//! or a `+` may say (`` `item_${id}` ``, `"digest:" + day`), which
//! TypeScript types as any `string`. And those of the properties that an
//! index signature gives, by the type of its keys.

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
use crate::type_parts::{recorded_type, union_members};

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

/// The names of a key, or of the properties of an index signature.
pub(super) struct KeyNames {
    /// The key's type.
    of: TypeId,
    kinds: Rc<Kinds>,
    /// What is written of each string.
    written: Written,
    /// What the type of an index signature lists beside it.
    beside: Option<Listed>,
}

/// The properties that a type of an index signature lists itself: no name
/// of the signature's.
#[derive(Clone)]
pub(super) struct Listed {
    of: TypeId,
    names: Rc<FxHashSet<Name>>,
}

/// What keys of the same names have alike: their type, what is written of
/// them, and the type that lists others beside them.
pub(super) type NamesKey = (TypeId, Written, Option<TypeId>);

/// How a key may be a member's name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Naming {
    /// Its type lists the name (`"name" | "age"`, `keyof S`).
    Listed,
    /// Its type has names that it does not list (`string`).
    Open,
}

/// What the types of a program say of names, by the type.
#[derive(Default)]
pub(super) struct KindsOfTypes {
    /// Of the keys' types: their names.
    of_keys: FxHashMap<TypeId, Option<Rc<Kinds>>>,
    /// Of the types of an index signature: the properties beside it.
    beside: FxHashMap<TypeId, Rc<FxHashSet<Name>>>,
}

/// The names that a type has.
#[derive(Default)]
struct Kinds {
    /// Those that it lists, each with its literal types.
    listed: FxHashMap<Name, Vec<TypeId>>,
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
    /// The type parameter that the key is of, where it is of one alone.
    parameter: Option<TypeId>,
    /// The conditional types that its type is of, each of which only leaves
    /// names out (`Exclude<keyof T, "id">`).
    filters: Vec<TypeId>,
    /// The parts of the union that those end at, where one of them is such a
    /// conditional type too (`Exclude<keyof T, "id"> | "other"`).
    parts: Vec<TypeId>,
}

/// A `keyof` of a generic type, which lists the members of its bound, and
/// whose values have others.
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
    /// The names that `ty` has; `None` where it has none that is told.
    fn of(&mut self, checker: &mut Checker<'_>, ast: &Ast, ty: TypeId) -> Option<Rc<Kinds>> {
        if let Some(kinds) = self.of_keys.get(&ty) {
            return kinds.clone();
        }
        let kinds = Kinds::of(checker, ast, ty).map(Rc::new);
        self.of_keys.insert(ty, kinds.clone());
        kinds
    }

    /// The properties that a spread of a value of the type `ty` copies by a
    /// name that the type lists.
    pub(super) fn beside(&mut self, checker: &mut Checker<'_>, ty: TypeId) -> Listed {
        let names = self.beside.entry(ty).or_insert_with(|| {
            let properties = checker.get_properties_of_type(ty).to_vec();
            let copied = properties
                .into_iter()
                .filter(|&property| checker.is_spreadable_property(property));
            Rc::new(copied.map(|property| checker.sym(property).name).collect())
        });
        Listed {
            of: ty,
            names: Rc::clone(names),
        }
    }
}

impl Kinds {
    /// [`KindsOfTypes::of`].
    fn of(checker: &mut Checker<'_>, ast: &Ast, ty: TypeId) -> Option<Kinds> {
        let (filters, parts) = filters_of(checker, ast, ty);
        let mut names = Kinds {
            parameter: parameter_of(checker, ty),
            filters,
            parts,
            ..Kinds::default()
        };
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
                let is_of = |part: TypeId, flags| checker.ty(part).flags.intersects(flags);
                let has = |flags| parts.iter().any(|&part| is_of(part, flags));
                let literal = TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE;
                if has(literal) {
                    pending.extend(parts.into_iter().filter(|&part| is_of(part, literal)));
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
                let name = checker.get_property_name_from_type_as_name(ty);
                names.listed.entry(name).or_default().push(ty);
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
        let any = !names.listed.is_empty() || names.number || names.symbol || names.is_text();
        any.then_some(names)
    }

    /// Whether a name that the type does not list may be any text, or one of a
    /// kind.
    fn is_text(&self) -> bool {
        self.string || !self.patterns.is_empty() || !self.keys.is_empty()
    }
}

impl KeyNames {
    /// The names of the computed name `name` of the type `ty`; `None` where
    /// its type has none that is told, or is an `any`, whose error is another's.
    pub(super) fn of(
        checker: &mut Checker<'_>,
        ast: &Ast,
        (name, ty): (Node, TypeId),
        types: &mut KindsOfTypes,
    ) -> Option<KeyNames> {
        let kinds = types.of(checker, ast, ty)?;
        let written = match kinds.string {
            true => written(checker, ast, name.expression(ast)),
            false => Written::default(),
        };
        Some(KeyNames {
            of: ty,
            kinds,
            written,
            beside: None,
        })
    }

    /// The names of each part of the union that the key's type is, where one of
    /// them leaves names out: each `None` where it has none that is told.
    pub(super) fn parts(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        types: &mut KindsOfTypes,
    ) -> Vec<Option<KeyNames>> {
        let parts = self.kinds.parts.iter();
        let names = parts.map(|&of| {
            Some(KeyNames {
                of,
                kinds: types.of(checker, ast, of)?,
                written: self.written.clone(),
                beside: self.beside.clone(),
            })
        });
        names.collect()
    }

    /// The names of the properties that an index signature of keys of the type
    /// `of` gives, where the type has the properties `beside` besides.
    pub(super) fn of_signature(
        checker: &mut Checker<'_>,
        ast: &Ast,
        of: TypeId,
        beside: Listed,
        types: &mut KindsOfTypes,
    ) -> Option<KeyNames> {
        Some(KeyNames {
            of,
            kinds: types.of(checker, ast, of)?,
            written: Written::default(),
            beside: Some(beside),
        })
    }

    /// The key's type.
    pub(super) fn ty(&self) -> TypeId {
        self.of
    }

    /// [`NamesKey`] of them.
    pub(super) fn told_by(&self) -> NamesKey {
        let beside = self.beside.as_ref().map(|beside| beside.of);
        (self.of, self.written.clone(), beside)
    }

    /// The type parameter that the key is of, where it is of one alone.
    pub(super) fn parameter(&self) -> Option<TypeId> {
        self.kinds.parameter
    }

    /// The literal type that the key's type lists for the name `name`.
    pub(super) fn listed(&self, name: Name) -> Option<TypeId> {
        self.kinds.listed.get(&name)?.first().copied()
    }

    /// The conditional types that the key's type is of and that only leave
    /// names out.
    pub(super) fn filters(&self) -> &[TypeId] {
        &self.kinds.filters
    }

    /// Whether the key's type, or a part of it, is of one.
    pub(super) fn has_filters(&self) -> bool {
        !self.kinds.filters.is_empty() || !self.kinds.parts.is_empty()
    }

    /// The types of no one name that the key may be of where its name is
    /// `name`: a type parameter bounded by one may be it
    /// (`K extends string`), and it has the name whatever leaves out the
    /// literal (`Exclude<string, "id">`).
    pub(super) fn open_types_of(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        name: Name,
    ) -> Vec<TypeId> {
        let mut types = Vec::new();
        let name = ast.names.text(&name);
        if self.kinds.string {
            types.push(checker.string_type);
        }
        if self.kinds.number && is_numeric_literal_name(name) {
            types.push(checker.number_type);
        }
        if !self.kinds.patterns.is_empty() {
            let name = checker.get_string_literal_type(name);
            for &pattern in &self.kinds.patterns {
                if checker.is_type_assignable_to(name, pattern) {
                    types.push(pattern);
                }
            }
        }
        types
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

    /// Whether a name of the key that its type does not list is a number's.
    pub(super) fn is_a_number(&self) -> bool {
        self.kinds.number && !self.kinds.is_text()
    }

    /// The literal types of the key where its name is `name`: those that its
    /// type lists, a string's, and a number's where that may be one (a member
    /// `1` of a generic value has the key `1`, and `"1"` names it too).
    pub(super) fn types_of(&self, checker: &mut Checker<'_>, ast: &Ast, name: Name) -> Vec<TypeId> {
        let mut types = self.kinds.listed.get(&name).cloned().unwrap_or_default();
        let name = ast.names.text(&name);
        if self.kinds.is_text() {
            types.push(checker.get_string_literal_type(name));
        }
        let has_numbers = self.kinds.number || !self.kinds.keys.is_empty();
        if has_numbers && is_numeric_literal_name(name) {
            types.push(checker.get_number_literal_type(Number::from_string(name)));
        }
        types
    }

    /// How the key may name the property `property`; `None` where it cannot.
    pub(super) fn may_name(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        property: SymbolId,
    ) -> Option<Naming> {
        let is_symbol = checker.is_known_symbol(property);
        let name = checker.sym(property).name;
        let beside = self.beside.as_ref();
        if beside.is_some_and(|beside| beside.names.contains(&name)) {
            return None;
        }
        if self.kinds.listed.contains_key(&name) {
            return Some(Naming::Listed);
        }
        let mut is_in_a_bound = false;
        for keys in &self.kinds.keys {
            if is_symbol && !keys.symbol {
                continue;
            }
            let bound = checker.get_base_constraint_or_type(keys.of);
            if checker.get_property_of_type(bound, &name).is_nil() {
                return Some(Naming::Open);
            }
            is_in_a_bound = true;
        }
        if self.is_open(checker, ast, (name, is_symbol)) {
            return Some(Naming::Open);
        }
        is_in_a_bound.then_some(Naming::Listed)
    }

    /// Whether `name`, a symbol's or a text, is of the kinds of names that the
    /// key's type does not list.
    fn is_open(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (name, is_symbol): (Name, bool),
    ) -> bool {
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

/// The type parameter that the key type `ty` is, or is narrowed from
/// (`K & "name"`).
fn parameter_of(checker: &Checker<'_>, ty: TypeId) -> Option<TypeId> {
    let is_one = |ty: TypeId| {
        checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            .then_some(ty)
    };
    match &checker.ty(ty).data {
        TypeData::Intersection(intersection) => {
            let parts = &intersection.union_or_intersection.types;
            parts.iter().copied().find_map(is_one)
        }
        _ => is_one(ty),
    }
}

/// [`Kinds::filters`] and [`Kinds::parts`] of the key type `ty`.
fn filters_of(checker: &mut Checker<'_>, ast: &Ast, ty: TypeId) -> (Vec<TypeId>, Vec<TypeId>) {
    let mut filters = Vec::new();
    let mut at = ty;
    for _ in 0..MOST_CONDITIONALS {
        let flags = checker.ty(at).flags;
        at = if flags.intersects(TypeFlags::CONDITIONAL) {
            if is_filter(checker, ast, at) {
                filters.push(at);
            }
            checker.get_default_constraint_of_conditional_type(at)
        } else if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            checker.get_constraint_of_type(at)
        } else {
            break;
        };
        if at.is_nil() {
            return (filters, Vec::new());
        }
    }
    let mut parts = Vec::new();
    if checker.ty(at).flags.intersects(TypeFlags::UNION) {
        parts = union_members(checker, at);
        let is_conditional = |&part: &TypeId| {
            let flags = checker.ty(part).flags;
            flags.intersects(TypeFlags::CONDITIONAL | TypeFlags::TYPE_PARAMETER)
        };
        if !parts.iter().any(is_conditional) {
            parts.clear();
        }
    }
    (filters, parts)
}

/// Whether the conditional type `ty` gives each part of what it asks of, or
/// `never`: `T extends U ? never : T`.
fn is_filter(checker: &mut Checker<'_>, ast: &Ast, ty: TypeId) -> bool {
    let (node, check_type, is_distributive) = {
        let Ok(root) = checker.ty(ty).as_conditional_type().root.try_borrow() else {
            return false;
        };
        (root.node, root.check_type, root.is_distributive)
    };
    is_distributive
        && [node.true_type(ast), node.false_type(ast)]
            .into_iter()
            .all(|way| {
                let way = checker.get_type_from_type_node(way);
                let way = match &checker.ty(way).data {
                    // (The way where `T` is a `U`.)
                    TypeData::Substitution(substitution) => substitution.base_type,
                    _ => way,
                };
                way == check_type || checker.ty(way).flags.intersects(TypeFlags::NEVER)
            })
}

/// Whether the conditional type `filter`, one of [`KeyNames::filters`], leaves
/// out the literal type `name`.
pub(super) fn leaves_out(checker: &mut Checker<'_>, filter: TypeId, name: TypeId) -> bool {
    let (of, mapper) = {
        let conditional = checker.ty(filter).as_conditional_type();
        let Ok(root) = conditional.root.try_borrow() else {
            return false;
        };
        (root.check_type, conditional.mapper)
    };
    let mapper = checker.prepend_type_mapping(of, name, mapper);
    let left = checker.get_conditional_type_instantiation(filter, mapper, false, None);
    checker.ty(left).flags.intersects(TypeFlags::NEVER)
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
