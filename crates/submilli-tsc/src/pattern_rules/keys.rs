//! A circular read as a computed key of an object literal's member or a
//! class's (INT-095, I-461): `checkComputedPropertyName` (TS2464), and, of
//! an object literal's, the member the key names at its resolved type, a
//! duplicate of another's or a spread's property; a class's is not decided
//! past TS2464 (I-496, D-584).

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

use rustc_hash::FxHashMap;

use crate::ast::{Ast, skip_parentheses, try_get_text_of_property_name};
use crate::prelude::{
    AssignmentKind, Checker, Node, SymbolFlags, SyntaxKind, TypeFlags, TypeId,
    get_assignment_target_kind,
};

use super::{Rejection, Step, recorded};

/// The key, of `value`, of the computed name `name` of an object literal's
/// member, by TypeScript's criterion (`checkComputedPropertyName`): a key
/// of a string, a number or a symbol (TS2464). The check made the
/// literal's type with the key `any`, which gives it a numeric index
/// signature of the member's value (`checkObjectLiteral`): a type true of
/// the literal whatever the key's value, but where the key, of one
/// literal's name, names a property the literal's type has, which
/// TypeScript types by the member that writes it last: a member written
/// before this one (or a spread) whose type the value here does not fit
/// does not take it. Another member's computed name (of a class, a
/// pattern) is not decided here (I-496).
pub(super) fn computed_key_step(
    checker: &mut Checker<'_>,
    ast: &Ast,
    name: Node,
    value: TypeId,
    literals: &mut Literals,
) -> Step {
    let member = name.parent(ast);
    let container = member.parent(ast);
    if member.name(ast) != name {
        return Step::Undecided;
    }
    let class = matches!(
        container.kind(ast),
        SyntaxKind::ClassExpression | SyntaxKind::ClassDeclaration
    );
    // (A pattern's computed key, `({ [s]: q } = o)`, reads the source at the
    // key: not decided here, I-496.)
    if !class
        && (container.kind(ast) != SyntaxKind::ObjectLiteralExpression
            || get_assignment_target_kind(ast, container) != AssignmentKind::NONE)
    {
        return Step::Undecided;
    }
    let keys = checker.string_number_symbol_type;
    checker.begin_query();
    if checker.ty(value).flags.intersects(TypeFlags::NULLABLE)
        || (!checker.is_type_assignable_to_kind(
            value,
            TypeFlags::STRING_LIKE | TypeFlags::NUMBER_LIKE | TypeFlags::ES_SYMBOL_LIKE,
        ) && !checker.is_type_assignable_to(value, keys))
    {
        return Step::Decided(false);
    }
    // A class's member of a computed key, once of a string, a number or a
    // symbol: not decided here (I-496), as at the base, the class's members
    // and its bases' of the resolved name asked by kind and type
    // (`checkKindsOfPropertyMemberOverrides`, TS2416, TS2300, a property
    // declaration's TS1166) when classes in such defaults lower; the class
    // expression is refused for itself.
    if class {
        return Step::Undecided;
    }
    if !checker.is_type_usable_as_property_name(value) {
        return Step::Decided(true);
    }
    let key = checker.get_property_name_from_type(value);
    let literal = container;
    // Another member of the literal of the name, before or after it: the
    // pin's grammar check rejects the duplicate (TS1117, TS2300, TS1119);
    // a spread written after it of a property of the name that is not
    // optional overwrites it (TS2783).
    let at = member.pos(ast);
    let Some(members) = literals.of(checker, ast, literal) else {
        return Step::Undecided;
    };
    // (A getter and a setter of a name are one accessor, no duplicate.)
    let kind = member.kind(ast);
    if members.named.get(&key).is_some_and(|others| {
        others
            .iter()
            .any(|(position, other)| *position != at && !is_accessor_pair(kind, *other))
    }) {
        return Step::Rejected(Rejection::Duplicate);
    }
    if literals.overwrites_after(checker, literal, &members, &key, at) {
        return Step::Rejected(Rejection::Duplicate);
    }
    // A property a spread gave (written before it, or after it of an
    // optional property, which may leave the member's value): the
    // literal's type, made of the read `any`, has the spread's, which the
    // member's value must fit.
    let Some(literal_ty) = recorded(checker, ast, literal) else {
        return Step::Undecided;
    };
    let property = checker.get_property_of_type_exported(literal_ty, &key);
    if property.is_nil() {
        return Step::Decided(true);
    }
    let Some(written) = written_type(checker, ast, member) else {
        return Step::Undecided;
    };
    let declared = checker.get_type_of_symbol(property);
    checker.begin_query();
    Step::Decided(checker.is_type_assignable_to(written, declared))
}

/// The type of the member `member` of an object literal: a
/// property's, its initializer's as the check recorded it (asking its
/// symbol's type would check the initializer again); a method's or an
/// accessor's, its symbol's (a function type of its signature, no check
/// of its body).
fn written_type(checker: &mut Checker<'_>, ast: &Ast, member: Node) -> Option<TypeId> {
    if member.kind(ast) == SyntaxKind::PropertyAssignment {
        return recorded(checker, ast, member.initializer(ast));
    }
    let symbol = checker.get_symbol_of_declaration(member);
    (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol))
}

/// The name the member `member` of an object literal writes where it is
/// known before the run: a written name's text, a computed key's of one
/// literal's name (at the resolved type, [`resolved_key`]); `None` for a
/// spread or another computed key.
fn declared_name(checker: &mut Checker<'_>, ast: &Ast, member: Node) -> Option<String> {
    if member.kind(ast) == SyntaxKind::SpreadAssignment {
        return None;
    }
    let name = member.name(ast);
    if name.kind(ast) == SyntaxKind::ComputedPropertyName {
        let key = resolved_key(checker, ast, name.expression(ast))?;
        return checker
            .is_type_usable_as_property_name(key)
            .then(|| checker.get_property_name_from_type(key));
    }
    let (text, known) = try_get_text_of_property_name(ast, name);
    known.then_some(text)
}

/// The type of the computed key `key` at the resolved type: a circular
/// read's (recorded `any` with no declared type), its variable's resolved
/// type, as another circular key of the literal names it; another's, as the
/// check recorded it.
fn resolved_key(checker: &mut Checker<'_>, ast: &Ast, key: Node) -> Option<TypeId> {
    let key = skip_parentheses(ast, key);
    let facts = checker.typed_facts().expression(key).copied()?;
    Some(match (key.kind(ast), facts.declared, facts.symbol) {
        (SyntaxKind::Identifier, None, Some(symbol))
            if checker.ty(facts.ty).flags.intersects(TypeFlags::ANY) =>
        {
            checker.get_type_of_symbol(symbol)
        }
        _ => facts.ty,
    })
}

/// Whether members of the kinds `one` and `other` of a name are a getter
/// and a setter, one accessor (`checkGrammarObjectLiteralExpression`).
fn is_accessor_pair(one: SyntaxKind, other: SyntaxKind) -> bool {
    matches!(
        (one, other),
        (SyntaxKind::GetAccessor, SyntaxKind::SetAccessor)
            | (SyntaxKind::SetAccessor, SyntaxKind::GetAccessor)
    )
}

/// The members of the object literals computed keys' places asked of, each
/// found once: a literal of many members and many circular keys is read
/// once.
#[derive(Default)]
pub(super) struct Literals {
    literals: FxHashMap<Node, Option<Rc<Members>>>,
    /// Of each literal and name asked, the last position of a spread of a
    /// property of the name that is not optional.
    overwriting: FxHashMap<(Node, String), Option<i32>>,
}

/// An object literal's members: the positions and kinds of those of each
/// name known before the run ([`declared_name`]), and its spreads, each with its
/// position and the recorded type of its value.
struct Members {
    named: FxHashMap<String, Vec<(i32, SyntaxKind)>>,
    spreads: Vec<(i32, TypeId)>,
}

impl Literals {
    /// The members of the object literal `literal`; `None` where a
    /// spread's value has no recorded type.
    fn of(&mut self, checker: &mut Checker<'_>, ast: &Ast, literal: Node) -> Option<Rc<Members>> {
        if let Some(members) = self.literals.get(&literal) {
            return members.clone();
        }
        let members = Members::of(checker, ast, literal).map(Rc::new);
        self.literals.insert(literal, members.clone());
        members
    }
}

impl Members {
    fn of(checker: &mut Checker<'_>, ast: &Ast, literal: Node) -> Option<Self> {
        let mut named: FxHashMap<String, Vec<(i32, SyntaxKind)>> = FxHashMap::default();
        let mut spreads = Vec::new();
        for member in literal.properties(ast).iter() {
            if member.kind(ast) == SyntaxKind::SpreadAssignment {
                spreads.push((
                    member.pos(ast),
                    recorded(checker, ast, member.expression(ast))?,
                ));
            } else if let Some(name) = declared_name(checker, ast, member) {
                named
                    .entry(name)
                    .or_default()
                    .push((member.pos(ast), member.kind(ast)));
            }
        }
        Some(Self { named, spreads })
    }
}

impl Literals {
    /// Whether a spread of `members`, the literal `literal`'s, written after
    /// `at` has a property `key` that is not optional (once per name).
    fn overwrites_after(
        &mut self,
        checker: &mut Checker<'_>,
        literal: Node,
        members: &Members,
        key: &str,
        at: i32,
    ) -> bool {
        if let Some(last) = self.overwriting.get(&(literal, key.to_string())) {
            return last.is_some_and(|last| last > at);
        }
        let mut last = None;
        for (position, spread) in &members.spreads {
            let apparent = checker.get_apparent_type_exported(*spread);
            let property = checker.get_property_of_type_exported(apparent, key);
            if !property.is_nil()
                && !checker
                    .sym(property)
                    .flags
                    .intersects(SymbolFlags::OPTIONAL)
            {
                last = Some(*position);
            }
        }
        self.overwriting.insert((literal, key.to_string()), last);
        last.is_some_and(|last| last > at)
    }
}
