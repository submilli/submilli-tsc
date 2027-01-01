//! What an object literal writes, in the order that the run does: its own
//! members, those its spreads copy, its computed names and the index
//! signatures of what its spreads copy, with those of the literals that its
//! spreads copy, each in a way of its own.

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

use rustc_hash::FxHashSet;

use super::names::{KeyNames, KindsOfTypes};
use crate::ast::{Ast, is_const_assertion, skip_parentheses, try_get_property_name_text};
use crate::prelude::{CheckFlags, Checker, Name, Node, SymbolFlags, SyntaxKind, TypeFlags, TypeId};
use crate::type_parts::{recorded_type, union_members};

/// A member that a literal writes by a name that is known.
#[derive(Clone, Copy)]
pub(super) struct Member {
    pub(super) name: Name,
    /// Whether the run surely writes it where it comes to it.
    pub(super) sure: bool,
    /// The member of the literal, or the spread, that writes it.
    pub(super) at: Node,
    /// The type of what it surely writes.
    pub(super) written: Option<TypeId>,
}

/// What writes a member of a name that is not known: a computed name of more
/// names than one, or the index signature of a value that a spread copies.
pub(super) struct Key {
    pub(super) by: By,
    pub(super) names: KeyNames,
    /// The type of its value.
    pub(super) ty: TypeId,
}

/// What a [`Key`] is.
#[derive(Clone, Copy)]
pub(super) enum By {
    Name {
        /// The computed name.
        name: Node,
        /// The expression of its value, of no method or accessor.
        value: Option<Node>,
    },
    /// The expression of the value that the spread copies.
    Record(Node),
}

impl By {
    /// Where it is written.
    pub(super) fn node(self) -> Node {
        match self {
            By::Name { name, .. } => name,
            By::Record(value) => value,
        }
    }
}

/// A step of the run through a literal.
pub(super) enum Step {
    /// To a member or a spread that surely writes the names. What a spread
    /// copies is written by then in the literals it copies: no key in them
    /// has it written again after it.
    Reach(Vec<Name>),
    /// Past it: the members that the literal has of it.
    Members(Vec<Member>),
    Key(Key),
    /// Into a literal that a spread may copy, of its number among them (the
    /// literal itself is the first).
    Enter(usize),
    /// Out of it.
    Leave,
}

/// What a literal writes.
pub(super) struct Writes {
    pub(super) steps: Vec<Step>,
    /// The names that each literal surely writes, by its number.
    pub(super) sure: Vec<Vec<Name>>,
    /// The members that the literals themselves write, by a name that is known.
    pub(super) own: FxHashSet<Node>,
}

/// What is still to be read of a literal.
enum Task {
    Property(Node),
    /// Past a spread, which copies the members.
    Copied(Vec<Member>),
    Enter(Node),
    Leave,
    /// A value that is no literal, and that a spread may copy.
    Value(Node),
}

/// What the object literal `literal` writes; `None` where it writes no member
/// of a name that is not known. Adds to `copied` the literals that its
/// spreads copy.
pub(super) fn of_literal(
    checker: &mut Checker<'_>,
    ast: &Ast,
    literal: Node,
    copied: &mut FxHashSet<Node>,
    types: &mut KindsOfTypes,
) -> Option<Writes> {
    if !may_have_key(checker, ast, literal, copied) {
        return None;
    }
    let mut writes = Writes {
        steps: Vec::new(),
        sure: vec![Vec::new()],
        own: FxHashSet::default(),
    };
    let mut has_key = false;
    // The numbers of the literals around what is read.
    let mut around = vec![0_usize];
    // An explicit stack: a literal nests as deep as the parser allows.
    let mut pending: Vec<Task> = properties(ast, literal);
    while let Some(task) = pending.pop() {
        let members = match task {
            Task::Property(property) if property.kind(ast) == SyntaxKind::SpreadAssignment => {
                let members = copied_members(checker, ast, property);
                reach(&mut writes, &around, &members);
                pending.push(Task::Copied(members));
                let ways = ways_of(ast, property.expression(ast));
                pending.extend(ways.into_iter().rev().map(|way| match way {
                    Way::Literal(literal) => Task::Enter(literal),
                    Way::Value(value) => Task::Value(value),
                }));
                continue;
            }
            Task::Property(property) => match own(checker, ast, property, types) {
                Some(Own::Member(member)) => {
                    writes.own.insert(member.at);
                    reach(&mut writes, &around, &[member]);
                    vec![member]
                }
                Some(Own::Key(key)) => {
                    has_key = true;
                    writes.steps.push(Step::Key(key));
                    continue;
                }
                None => continue,
            },
            Task::Copied(members) => members,
            Task::Value(value) => {
                let keys = signatures(checker, ast, value, types);
                has_key |= !keys.is_empty();
                writes.steps.extend(keys.into_iter().map(Step::Key));
                continue;
            }
            Task::Enter(literal) => {
                around.push(writes.sure.len());
                writes.steps.push(Step::Enter(writes.sure.len()));
                writes.sure.push(Vec::new());
                pending.push(Task::Leave);
                pending.extend(properties(ast, literal));
                continue;
            }
            Task::Leave => {
                around.pop();
                writes.steps.push(Step::Leave);
                continue;
            }
        };
        writes.steps.push(Step::Members(members));
    }
    has_key.then_some(writes)
}

/// Adds to `writes` the step to what writes `members`, in the last of the
/// literals `around` it.
fn reach(writes: &mut Writes, around: &[usize], members: &[Member]) {
    let names: Vec<Name> = members
        .iter()
        .filter(|member| member.sure)
        .map(|member| member.name)
        .collect();
    if let Some(sure) = around.last().and_then(|way| writes.sure.get_mut(*way)) {
        sure.extend(&names);
    }
    writes.steps.push(Step::Reach(names));
}

/// The properties of `literal`, the first one last.
fn properties(ast: &Ast, literal: Node) -> Vec<Task> {
    let properties = literal.properties(ast).iter();
    let mut tasks: Vec<Task> = properties.map(Task::Property).collect();
    tasks.reverse();
    tasks
}

/// Whether `literal`, or one that its spreads copy, has a computed name or a
/// spread of a value of an index signature. Adds those to `copied`.
fn may_have_key(
    checker: &mut Checker<'_>,
    ast: &Ast,
    literal: Node,
    copied: &mut FxHashSet<Node>,
) -> bool {
    let mut pending = vec![literal];
    let mut found = false;
    while let Some(literal) = pending.pop() {
        for property in literal.properties(ast).iter() {
            if property.kind(ast) != SyntaxKind::SpreadAssignment {
                let name = property.name(ast);
                found |= !name.is_nil() && name.kind(ast) == SyntaxKind::ComputedPropertyName;
                continue;
            }
            for way in ways_of(ast, property.expression(ast)) {
                match way {
                    Way::Literal(literal) => {
                        copied.insert(literal);
                        pending.push(literal);
                    }
                    Way::Value(value) => {
                        found = found || has_signature(checker, value);
                    }
                }
            }
        }
    }
    found
}

/// Whether the type of `value`, or a member of its union, has an index
/// signature.
fn has_signature(checker: &mut Checker<'_>, value: Node) -> bool {
    recorded_type(checker, value).is_some_and(|ty| {
        let mut parts = union_members(checker, ty).into_iter();
        parts.any(|part| !checker.get_index_infos_of_type(part).is_empty())
    })
}

/// What the index signatures of `value`, which a spread copies, write: of each
/// member of a union by itself.
fn signatures(
    checker: &mut Checker<'_>,
    ast: &Ast,
    value: Node,
    types: &mut KindsOfTypes,
) -> Vec<Key> {
    let Some(ty) = recorded_type(checker, value) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    for part in union_members(checker, ty) {
        let infos = checker.get_index_infos_of_type(part).to_vec();
        // (The spread of an array is an error of its own: row `spread-built-in`.)
        if infos.is_empty() || checker.is_array_or_tuple_type(part) {
            continue;
        }
        let beside = types.beside(checker, part);
        for info in infos {
            let (key, ty) = {
                let info = checker.index_info(info);
                (info.key_type, info.value_type)
            };
            let names = KeyNames::of_signature(checker, ast, key, beside.clone(), types);
            keys.extend(names.map(|names| Key {
                by: By::Record(value),
                names,
                ty,
            }));
        }
    }
    keys
}

/// An expression whose value a spread may copy.
enum Way {
    /// An object literal: what it writes is read of it.
    Literal(Node),
    /// Another, whose type says what it has.
    Value(Node),
}

/// The expressions that the spread's `expression` may give the value of, as they
/// are written.
fn ways_of(ast: &Ast, expression: Node) -> Vec<Way> {
    let mut found = Vec::new();
    let mut pending = vec![expression];
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => found.push(Way::Literal(node)),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => {
                pending.push(node.expression(ast));
            }
            // (Another cast says what is read, and the run tests it.)
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if is_const_assertion(ast, node) =>
            {
                pending.push(node.expression(ast));
            }
            SyntaxKind::ConditionalExpression => {
                pending.push(node.when_false(ast));
                pending.push(node.when_true(ast));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken => {
                    pending.push(node.right(ast));
                    pending.push(node.left(ast));
                }
                // (The left of an `&&` that is its value has no member.)
                SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => {
                    pending.push(node.right(ast));
                }
                _ => found.push(Way::Value(node)),
            },
            _ => found.push(Way::Value(node)),
        }
    }
    found
}

/// What a member of a literal that is no spread writes.
enum Own {
    Member(Member),
    Key(Key),
}

/// What the member `property` writes; `None` of a key whose type tells no name.
fn own(
    checker: &mut Checker<'_>,
    ast: &Ast,
    property: Node,
    types: &mut KindsOfTypes,
) -> Option<Own> {
    let name = property.name(ast);
    if name.is_nil() {
        return None;
    }
    let value = (property.kind(ast) == SyntaxKind::PropertyAssignment)
        .then(|| property.initializer(ast))
        .filter(|value| !value.is_nil());
    let known = if name.kind(ast) == SyntaxKind::ComputedPropertyName {
        let key = checker.get_literal_type_from_property_name(name);
        let flags = checker.ty(key).flags;
        if !flags.intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE) {
            let key = type_of_key(checker, ast, name, key);
            let names = KeyNames::of(checker, ast, (name, key), types)?;
            let ty = match value {
                Some(value) => recorded_type(checker, value)?,
                None => {
                    let symbol = checker.get_symbol_of_declaration(property);
                    checker.get_type_of_symbol(symbol)
                }
            };
            return Some(Own::Key(Key {
                by: By::Name { name, value },
                names,
                ty,
            }));
        }
        checker.get_property_name_from_type_as_name(key)
    } else {
        ast.names.intern(&try_get_property_name_text(ast, name)?)
    };
    Some(Own::Member(Member {
        name: known,
        sure: true,
        at: property,
        written: value
            .and_then(|value| recorded_type(checker, value))
            .map(|ty| checker.get_widened_literal_type(ty)),
    }))
}

/// The type of the computed name `name`, of which the check had `found`: an
/// `any` where a default reads a name of its own pattern
/// (`{ s, t = { [s]: 1 } }`), before that had its type.
fn type_of_key(checker: &mut Checker<'_>, ast: &Ast, name: Node, found: TypeId) -> TypeId {
    let read = skip_parentheses(ast, name.expression(ast));
    if !checker.ty(found).flags.intersects(TypeFlags::ANY)
        || read.kind(ast) != SyntaxKind::Identifier
    {
        return found;
    }
    let symbol = checker.get_resolved_symbol(read);
    if symbol.is_nil() {
        return found;
    }
    checker.get_type_of_symbol(symbol)
}

/// The members that the spread `spread` copies, by the type of its value:
/// those of each member of a union, of which the run surely writes the ones
/// that all have and that none has as optional.
fn copied_members(checker: &mut Checker<'_>, ast: &Ast, spread: Node) -> Vec<Member> {
    let Some(ty) = recorded_type(checker, spread.expression(ast)) else {
        return Vec::new();
    };
    let parts = union_members(checker, ty);
    let mut found: Vec<Member> = Vec::new();
    let mut seen = FxHashSet::default();
    for &part in &parts {
        for property in checker.get_properties_of_type(part).to_vec() {
            let name = checker.sym(property).name;
            if !checker.is_spreadable_property(property) || !seen.insert(name) {
                continue;
            }
            let mut sure = true;
            for &part in &parts {
                let of = checker.get_property_of_type(part, &name);
                sure &= !of.is_nil() && {
                    let symbol = checker.sym(of);
                    !symbol.flags.intersects(SymbolFlags::OPTIONAL)
                        && !symbol.check_flags.intersects(CheckFlags::PARTIAL)
                };
            }
            found.push(Member {
                name,
                sure,
                at: spread,
                written: (sure && parts.len() == 1).then(|| checker.get_type_of_symbol(property)),
            });
        }
    }
    found
}
