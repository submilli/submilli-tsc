//! What a type an operator or a generic builds keeps of the types written
//! in it, for the covering walk (`covering`, I-548): `Array<new () => X>`
//! is of its argument, so a shape of no lowering written there refuses it
//! whatever an error makes of `X`, where `ReturnType<(x: symbol) =>
//! number>` keeps nothing of its. Asked of the checker's types: a part
//! written in a type is kept where the type built holds it.
//!
//! What it does not own: which parts refuse a type (`covering`, `script`).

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::alias_operators::skip_parenthesized_types;
use super::contextual::is_of_script;
use super::covering::{holds_any, holds_any_or_banned};
use crate::ast::{Ast, is_type_node};
use crate::prelude::{
    Checker, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeData,
    TypeFlags, TypeId,
};
use crate::type_parts::{HeldWalk, MAX_HELD_TYPES, held_parts, holds_part};

/// The outermost type that builds its own of the nodes walked under it, or
/// a call that writes type arguments.
#[derive(Clone, Copy)]
pub(super) struct Builder {
    pub(super) node: Node,
    /// Whether a conditional type is between: which of its branches the
    /// fixed program takes is not known beside an error (a check of `any`
    /// takes both), so nothing under it is told kept.
    pub(super) conditional: bool,
}

impl Builder {
    /// The value `node`, of the types written for it.
    pub(super) fn of(node: Node) -> Self {
        Builder {
            node,
            conditional: false,
        }
    }
}

/// The types a type holds (`type_parts`' walk), itself among them.
struct Held {
    types: FxHashSet<TypeId>,
    /// Whether one is a tuple of no lowering ([`is_rest_tuple`]).
    rest_tuple: bool,
}

/// The answers of [`BuiltTypes::keeps`], kept for one walk: each type is
/// walked once, at most [`MAX_HELD_TYPES`] parts.
#[derive(Default)]
pub(super) struct BuiltTypes {
    /// `None` past the bound.
    held: FxHashMap<TypeId, Option<Held>>,
    /// Whether an alias, by its declared type, is written of a conditional
    /// type.
    conditional: FxHashMap<TypeId, bool>,
    /// The answers of [`Self::is_made`], by the type.
    made: FxHashMap<TypeId, bool>,
    /// The answers of [`Self::decides`], by the builder's node.
    decided: FxHashMap<Node, bool>,
    /// Those of [`Self::is_opaque`], by the type's node.
    opaque: FxHashMap<Node, bool>,
    /// Those of [`selected_part`], by the builder's node.
    selected: FxHashMap<Node, Node>,
    /// The names an alias's body and its defaults write, by its declaration
    /// ([`Self::is_unnamed_argument`]), and those a conditional's true branch
    /// does, by that branch ([`Self::is_taken_where_assignable`]).
    named: FxHashMap<Node, FxHashSet<String>>,
    /// Those of [`Self::is_asked_of_made`], by the conditional type's node.
    asked: FxHashMap<Node, bool>,
    /// Those of [`Self::is_branch_of_made`] of a conditional type, by its node
    /// and the type it is written in: each is climbed past once.
    branches: FxHashMap<(Node, Node), bool>,
}

impl BuiltTypes {
    /// The builder of what is under `node`, a node that builds a type,
    /// itself under `around`.
    pub(super) fn builder(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        node: Node,
        around: Option<Builder>,
    ) -> Builder {
        let conditional = node.kind(ast) == SyntaxKind::ConditionalType
            || self.is_conditional_alias(ast, checker, node);
        match around {
            Some(around) => Builder {
                node: around.node,
                conditional: around.conditional || conditional,
            },
            None => Builder { node, conditional },
        }
    }

    /// Whether the type of `node`, a type or an expression, holds an `any`,
    /// which an error may have made: another error's type (`Array<string>` of
    /// a `string` no constraint takes) is as it is written.
    pub(super) fn is_made(&mut self, ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
        let ty = if is_type_node(ast, node) {
            Some(checker.get_type_from_type_node(node))
        } else {
            checker.typed_facts().expression(node).map(|facts| facts.ty)
        };
        ty.is_some_and(|ty| {
            *self
                .made
                .entry(ty)
                .or_insert_with(|| holds_any(checker, ty) != Some(false))
        })
    }

    /// Whether an error in what is written under `builder` may decide the
    /// type it builds: that type holds an `any` or the banned `Function`, or
    /// an operator in it may have made another type of one
    /// ([`Self::is_opaque`]). (Else it decides nothing of it: `symbol`, of a
    /// `ReturnType<(z: X) => symbol>`.)
    pub(super) fn decides(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        builder: Builder,
    ) -> bool {
        if !is_type_node(ast, builder.node) {
            return true;
        }
        if let Some(answer) = self.decided.get(&builder.node) {
            return *answer;
        }
        let answer = self.is_opaque(ast, checker, builder.node) || {
            let built = checker.get_type_from_type_node(builder.node);
            holds_any_or_banned(checker, built) != Some(false)
        };
        self.decided.insert(builder.node, answer);
        answer
    }

    /// Whether the type `written`, or one written in it or in the script's
    /// declaration of a name in it, is of an operator that may make of an
    /// `any` a type of none: `keyof`, a conditional, a mapped, an indexed or
    /// a template type, or an alias that may write one. Each node is asked
    /// once in a walk (a declaration that names itself, as one of none).
    fn is_opaque(&mut self, ast: &Ast, checker: &mut Checker<'_>, written: Node) -> bool {
        // (A node, then its answer once what it is of has its own.)
        let mut pending = vec![(written, None)];
        while let Some((node, asked)) = pending.pop() {
            let Some(parts) = asked else {
                if self.opaque.contains_key(&node) {
                    continue;
                }
                self.opaque.insert(node, false);
                let mut parts: Vec<Node> = Vec::new();
                node.for_each_child(ast, |child| {
                    parts.push(child);
                    false
                });
                parts.extend(named_declaration(ast, checker, node));
                let below: Vec<Node> = parts.clone();
                pending.push((node, Some(parts)));
                pending.extend(below.into_iter().map(|part| (part, None)));
                continue;
            };
            let own = match node.kind(ast) {
                SyntaxKind::TypeOperator => node.operator(ast) == SyntaxKind::KeyOfKeyword,
                SyntaxKind::ConditionalType
                | SyntaxKind::MappedType
                | SyntaxKind::IndexedAccessType
                | SyntaxKind::TemplateLiteralType => true,
                SyntaxKind::TypeReference => self.is_conditional_alias(ast, checker, node),
                _ => false,
            };
            let answer = own
                || parts
                    .iter()
                    .any(|part| self.opaque.get(part).copied().unwrap_or(false));
            self.opaque.insert(node, answer);
        }
        self.opaque.get(&written).copied().unwrap_or(true)
    }

    /// Whether `node` refers to an alias whose declared type is written of a
    /// conditional type (`Exclude<A, B>`), whose branches its arguments
    /// decide. But of the prelude's of one argument (`Parameters<F>`,
    /// `NonNullable<T>`): each takes a part of it, whatever an error makes of
    /// the rest, which the type it builds tells.
    fn is_conditional_alias(&mut self, ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
        if node.kind(ast) != SyntaxKind::TypeReference {
            return false;
        }
        let Some(symbol) = referred_alias(checker, node) else {
            return false;
        };
        let of_script = is_script_alias(ast, checker, node);
        if !of_script && node.type_arguments(ast).len() < 2 {
            return false;
        }
        let declared = checker.get_declared_type_of_symbol(symbol);
        if let Some(answer) = self.conditional.get(&declared) {
            return *answer;
        }
        let answer = holds_conditional(checker, declared);
        self.conditional.insert(declared, answer);
        answer
    }

    /// Whether the type `builder` builds keeps the type of `node`, a type
    /// node or a declaration of a type's member or parameter written in it:
    /// it holds that type, or, of a tuple or an object of members alone,
    /// which a homomorphic mapped type builds again (`Readonly<[…]>`), each
    /// type that one is made of. But not of a part an operator leaves out:
    /// what an error makes of it may be the type of one it takes (`any`,
    /// `any[]`).
    pub(super) fn keeps(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        builder: Builder,
        node: Node,
    ) -> bool {
        // (A conditional's that may take another part of the same type, `any`;
        // not of a type its own node declares, `Exclude<(new () => X) | 1, 1>`,
        // but where an `any` in it may be why the conditional takes it, or one in
        // what a written conditional asks why it takes the branch it is in.)
        if builder.conditional
            && (!declares_type(ast, node)
                || self.is_taken_where_assignable(ast, checker, node, builder.node)
                    && self.is_made(ast, checker, node)
                || self.is_branch_of_made(ast, checker, node, builder.node))
        {
            return false;
        }
        if self.holds(ast, checker, builder, node) {
            return !self.leaves_out(ast, checker, builder.node, node);
        }
        // (A member of a union the error's `any` takes in, `[symbol | X, 1][0]`:
        // of the part an operator takes alone.)
        let union = union_of_any(ast, checker, node);
        union != node
            && self.holds(ast, checker, builder, union)
            && !self.leaves_out(ast, checker, builder.node, node)
            && self
                .selected
                .get(&builder.node)
                .is_some_and(|selected| *selected != builder.node)
    }

    /// Whether the type written at `built` leaves out what is written at
    /// `node` in it: an operator takes another part ([`selected_part`]), or an
    /// alias leaves that one out ([`is_left_out`],
    /// [`Self::is_unnamed_argument`]).
    pub(super) fn leaves_out(
        &mut self,
        ast: &Ast,
        checker: &Checker<'_>,
        built: Node,
        node: Node,
    ) -> bool {
        let selected = *self
            .selected
            .entry(built)
            .or_insert_with(|| selected_part(ast, checker, built));
        !(is_within(ast, node, selected) || is_within(ast, selected, node))
            || is_left_out(ast, checker, node, built)
            || is_asked_by_conditional(ast, node, built)
            || self.is_unnamed_argument(ast, checker, node, built)
    }

    /// Whether `node`, written in the type `built`, is in an argument of an
    /// alias of the script whose body does not name that type parameter
    /// (`typeof v` in `J<typeof v>` of a `type J<O> = { a: number }`): the
    /// alias's type is the same whatever the argument is.
    fn is_unnamed_argument(
        &mut self,
        ast: &Ast,
        checker: &Checker<'_>,
        node: Node,
        built: Node,
    ) -> bool {
        let mut part = node;
        while part != built {
            let around = part.parent(ast);
            if around.is_nil() {
                return false;
            }
            if around.kind(ast) == SyntaxKind::TypeReference
                && let Some(index) = around
                    .type_arguments(ast)
                    .iter()
                    .position(|argument| argument == part)
                && let Some(alias) = script_alias(ast, checker, around)
                && let Some(parameter) = alias.type_parameters(ast).iter().nth(index)
            {
                let named = self
                    .named
                    .entry(alias)
                    .or_insert_with(|| names_of_alias(ast, alias));
                if !named.contains(&*parameter.name(ast).text(ast)) {
                    return true;
                }
            }
            part = around;
        }
        false
    }

    /// Whether `node`, written in the type `built`, is in an argument of an alias
    /// that takes it where it is assignable (`T extends U ? T : never`,
    /// `Extract`): an error's `any` in it is assignable to what the fixed program's
    /// type may not be. (What an alias takes where it is not, `Exclude`'s, it
    /// takes whatever the error's type is.)
    fn is_taken_where_assignable(
        &mut self,
        ast: &Ast,
        checker: &Checker<'_>,
        node: Node,
        built: Node,
    ) -> bool {
        let mut part = node;
        while part != built {
            let around = part.parent(ast);
            if around.is_nil() {
                return false;
            }
            if around.kind(ast) == SyntaxKind::TypeReference
                && let Some(index) = around
                    .type_arguments(ast)
                    .iter()
                    .position(|argument| argument == part)
                && let Some(symbol) = referred_alias(checker, around)
                && let Some(alias) = checker
                    .sym(symbol)
                    .declarations
                    .iter()
                    .copied()
                    .find(|declaration| declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration)
                && let Some(parameter) = alias.type_parameters(ast).iter().nth(index)
            {
                let body = skip_parenthesized_types(ast, alias.type_(ast));
                if body.kind(ast) == SyntaxKind::ConditionalType {
                    let taken = body.true_type(ast);
                    let named = self
                        .named
                        .entry(taken)
                        .or_insert_with(|| names_in(ast, vec![taken]));
                    if named.contains(&*parameter.name(ast).text(ast)) {
                        return true;
                    }
                }
            }
            part = around;
        }
        false
    }

    /// Whether `node`, written in the type `built`, is in a branch of a
    /// conditional type the checker decided on a type that holds an `any`
    /// (`string extends X ? { a: symbol } : 1`): the fixed program's may take the
    /// other one. (One it keeps undecided holds both.)
    fn is_branch_of_made(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        node: Node,
        built: Node,
    ) -> bool {
        let mut passed = Vec::new();
        let mut part = node;
        let mut is_branch = false;
        while part != built {
            let around = part.parent(ast);
            if around.is_nil() {
                break;
            }
            if around.kind(ast) == SyntaxKind::ConditionalType {
                if (around.true_type(ast) == part || around.false_type(ast) == part)
                    && !super::covering::is_of_flags(checker, around, TypeFlags::CONDITIONAL)
                    && self.is_asked_of_made(ast, checker, around)
                {
                    is_branch = true;
                    break;
                }
                if let Some(known) = self.branches.get(&(around, built)) {
                    is_branch = *known;
                    break;
                }
                passed.push(around);
            }
            part = around;
        }
        for conditional in passed {
            self.branches.insert((conditional, built), is_branch);
        }
        is_branch
    }

    /// Whether an `any` may decide the conditional type `node`: what it asks, or
    /// what it asks it of, is one, or both are objects and one holds one (a class
    /// extends no `number`, whatever its type arguments are).
    fn is_asked_of_made(&mut self, ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
        if let Some(asked) = self.asked.get(&node) {
            return *asked;
        }
        let asked = [node.check_type(ast), node.extends_type(ast)];
        let types = asked.map(|part| checker.get_type_from_type_node(part));
        let are =
            |checker: &Checker<'_>, flags| types.map(|ty| checker.ty(ty).flags.intersects(flags));
        let is_asked = are(checker, TypeFlags::ANY).contains(&true)
            || !are(checker, TypeFlags::OBJECT).contains(&false)
                && asked.iter().any(|part| self.is_made(ast, checker, *part));
        self.asked.insert(node, is_asked);
        is_asked
    }

    /// Whether the type `builder` builds holds the type of `node`, or each
    /// type that one is made of ([`Self::keeps`]).
    fn holds(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        builder: Builder,
        node: Node,
    ) -> bool {
        let built = if is_type_node(ast, builder.node) {
            Some(checker.get_type_from_type_node(builder.node))
        } else {
            crate::type_parts::recorded_type(checker, builder.node)
        };
        let written = if is_type_node(ast, node) {
            Some(checker.get_type_from_type_node(node))
        } else {
            let symbol = checker.get_symbol_of_declaration(node);
            (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol))
        };
        let (Some(built), Some(written)) = (built, written) else {
            return false;
        };
        let held = self
            .held
            .entry(built)
            .or_insert_with(|| held_types(checker, built));
        let Some(held) = held else {
            return false;
        };
        if held.types.contains(&written) {
            return true;
        }
        let rest = is_rest_tuple(checker, written);
        if rest && !held.rest_tuple {
            return false;
        }
        let plain = checker.ty(written).flags.intersects(TypeFlags::OBJECT)
            && (checker.is_tuple_type(written)
                || (checker
                    .ty(written)
                    .object_flags
                    .intersects(ObjectFlags::ANONYMOUS)
                    && [SignatureKind::CALL, SignatureKind::CONSTRUCT]
                        .into_iter()
                        .all(|kind| checker.get_signatures_of_type(written, kind).is_empty())));
        if !plain {
            return false;
        }
        let mut walk = HeldWalk {
            pending: Vec::new(),
            reached: 0,
        };
        held_parts(checker, written, &mut walk).is_some()
            && !walk.pending.is_empty()
            && walk.pending.iter().all(|part| held.types.contains(part))
    }
}

/// The alias the type reference `node` refers to, if to one.
fn referred_alias(checker: &Checker<'_>, node: Node) -> Option<SymbolId> {
    checker
        .symbol_node_links
        .try_get(node)
        .map(|links| links.resolved_symbol)
        .filter(|symbol| {
            !symbol.is_nil()
                && checker
                    .sym(*symbol)
                    .flags
                    .intersects(SymbolFlags::TYPE_ALIAS)
        })
}

/// Whether the type reference `node` refers to an alias of the script.
fn is_script_alias(ast: &Ast, checker: &Checker<'_>, node: Node) -> bool {
    script_alias(ast, checker, node).is_some()
}

/// The declaration in the script of the alias the type reference `node`
/// refers to.
fn script_alias(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Node> {
    let declared = checker.sym(referred_alias(checker, node)?);
    declared.declarations.iter().copied().find(|declaration| {
        declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration && is_of_script(ast, *declaration)
    })
}

/// The names written in the body of the alias `alias` and in the defaults of
/// its type parameters, which a reference that leaves one out takes.
pub(super) fn names_of_alias(ast: &Ast, alias: Node) -> FxHashSet<String> {
    let defaults = alias.type_parameters(ast).iter();
    let mut pending: Vec<Node> = defaults
        .map(|parameter| parameter.default_type(ast))
        .filter(|default| !default.is_nil())
        .collect();
    pending.push(alias.type_(ast));
    names_in(ast, pending)
}

/// The identifiers written in the nodes `pending`.
fn names_in(ast: &Ast, mut pending: Vec<Node>) -> FxHashSet<String> {
    let mut names = FxHashSet::default();
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::Identifier {
            names.insert(node.text(ast).to_string());
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    names
}

/// Whether the type `node` refers to the prelude's alias `name`.
pub(super) fn is_prelude_alias(ast: &Ast, checker: &Checker<'_>, node: Node, name: &str) -> bool {
    node.kind(ast) == SyntaxKind::TypeReference
        && referred_alias(checker, node)
            .is_some_and(|alias| ast.names.text(&checker.sym(alias).name) == name)
        && !is_script_alias(ast, checker, node)
}

/// The part written in the type `built` that is all of it, where it takes
/// one of a type written there: a member or an element by its literal key
/// (`{ a: A; b: B }["a"]`, `[A, B][0]`, `Parameters<(a: A) => B>[0]`) or a
/// result (`ReturnType<(a: A) => B>`); the last such part where that one takes
/// one of a type written elsewhere.
fn selected_part(ast: &Ast, checker: &Checker<'_>, built: Node) -> Node {
    let mut part = skip_parenthesized_types(ast, built);
    let mut taken = part;
    let mut keys = Vec::new();
    loop {
        if keys.is_empty() {
            taken = part;
        }
        let result = is_prelude_alias(ast, checker, part, "ReturnType")
            .then(|| written_function(ast, part))
            .flatten();
        let selected = if let Some(function) = result {
            function.type_(ast)
        } else if part.kind(ast) == SyntaxKind::IndexedAccessType {
            let key = skip_parenthesized_types(ast, part.index_type(ast));
            if key.kind(ast) != SyntaxKind::LiteralType {
                return taken;
            }
            keys.push(key.literal(ast));
            part.object_type(ast)
        } else if let Some(key) = keys.pop() {
            let Some(member) = member_at(ast, checker, part, key) else {
                return taken;
            };
            member
        } else {
            return part;
        };
        part = skip_parenthesized_types(ast, selected);
    }
}

/// Whether `node`, written in the type `built`, is in a part a prelude alias
/// between leaves out of the function type it is of: the result, of
/// `Parameters<(a: A) => B>`, or a parameter, of `ReturnType`.
fn is_left_out(ast: &Ast, checker: &Checker<'_>, node: Node, built: Node) -> bool {
    let mut part = node;
    while part != built {
        let around = part.parent(ast);
        if around.is_nil() {
            return false;
        }
        if around.kind(ast) == SyntaxKind::FunctionType {
            let left_by = if around.type_(ast) == part {
                "Parameters"
            } else {
                "ReturnType"
            };
            let mut holder = around.parent(ast);
            while holder.kind(ast) == SyntaxKind::ParenthesizedType {
                holder = holder.parent(ast);
            }
            if is_prelude_alias(ast, checker, holder, left_by) {
                return true;
            }
        }
        part = around;
    }
    false
}

/// Whether `node`, written in the type `built`, is in what a conditional type
/// in it asks of (`{ p: symbol }` of a `1 extends { p: symbol } ? 1 : 2`): the
/// branch it takes is its type, not what it asks.
fn is_asked_by_conditional(ast: &Ast, node: Node, built: Node) -> bool {
    let mut part = node;
    while part != built {
        let around = part.parent(ast);
        if around.is_nil() {
            return false;
        }
        if around.kind(ast) == SyntaxKind::ConditionalType
            && (around.check_type(ast) == part || around.extends_type(ast) == part)
        {
            return true;
        }
        part = around;
    }
    false
}

/// The function type written as the argument of the alias `node` refers to.
fn written_function(ast: &Ast, node: Node) -> Option<Node> {
    node.type_arguments(ast)
        .iter()
        .next()
        .map(|argument| skip_parenthesized_types(ast, argument))
        .filter(|argument| argument.kind(ast) == SyntaxKind::FunctionType)
}

/// The type written in the type `holder` for its member of the literal key
/// `key`: a type literal's property, a tuple's element, a parameter of the
/// prelude's `Parameters`.
fn member_at(ast: &Ast, checker: &Checker<'_>, holder: Node, key: Node) -> Option<Node> {
    let index = || key.text(ast).parse::<usize>().ok();
    match holder.kind(ast) {
        SyntaxKind::TypeLiteral => holder
            .members(ast)
            .iter()
            .find(|member| {
                member.kind(ast) == SyntaxKind::PropertySignature
                    && *member.name(ast).text(ast) == *key.text(ast)
            })
            .map(|member| member.type_(ast)),
        SyntaxKind::TupleType => holder.elements(ast).iter().nth(index()?),
        SyntaxKind::TypeReference if is_prelude_alias(ast, checker, holder, "Parameters") => {
            written_function(ast, holder)?
                .parameters(ast)
                .iter()
                .nth(index()?)
                .map(|parameter| parameter.type_(ast))
        }
        _ => None,
    }
    .filter(|written| !written.is_nil())
}

/// Whether `node` is `holder` or in it.
fn is_within(ast: &Ast, node: Node, holder: Node) -> bool {
    holder.pos(ast) <= node.pos(ast) && node.end(ast) <= holder.end(ast)
}

/// The declaration in the script of the name the type `node` refers to or
/// queries (`I`, `typeof g`), if any.
fn named_declaration(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Node> {
    let symbol = match node.kind(ast) {
        SyntaxKind::TypeReference => checker
            .symbol_node_links
            .try_get(node)
            .map(|links| links.resolved_symbol)?,
        SyntaxKind::TypeQuery => {
            checker
                .typed_facts()
                .expression(node.expr_name(ast))?
                .symbol?
        }
        _ => return None,
    };
    if symbol.is_nil() {
        return None;
    }
    let declared = checker.sym(symbol);
    std::iter::once(declared.value_declaration)
        .chain(declared.declarations.iter().copied())
        .find(|declaration| !declaration.is_nil())
        .filter(|declaration| is_of_script(ast, *declaration))
}

/// The types `ty` holds, at most [`MAX_HELD_TYPES`]; `None` past them.
fn held_types(checker: &mut Checker<'_>, ty: TypeId) -> Option<Held> {
    let mut held = Held {
        types: FxHashSet::default(),
        rest_tuple: false,
    };
    let mut walk = HeldWalk {
        pending: vec![ty],
        reached: 1,
    };
    while let Some(part) = walk.pending.pop() {
        if !held.types.insert(part) {
            continue;
        }
        held.rest_tuple |= is_rest_tuple(checker, part);
        held_parts(checker, part, &mut walk)?;
    }
    Some(held)
}

/// Whether `ty` holds a conditional type, through a generic mapped type's
/// template too; past [`MAX_HELD_TYPES`] parts, as one that does.
fn holds_conditional(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut walk = HeldWalk {
        pending: vec![ty],
        reached: 1,
    };
    while let Some(part) = walk.pending.pop() {
        if !seen.insert(part) {
            continue;
        }
        if checker.ty(part).flags.intersects(TypeFlags::CONDITIONAL) {
            return true;
        }
        if checker
            .ty(part)
            .object_flags
            .intersects(ObjectFlags::MAPPED)
        {
            let template = checker.get_template_type_from_mapped_type(part);
            walk.pending.push(template);
        }
        if held_parts(checker, part, &mut walk).is_none() {
            return true;
        }
    }
    false
}

/// Whether `ty` is a tuple the lowering has none for whatever its parts are
/// (`structures`): of a rest element, of two variadic elements, or of an
/// optional element after one (CD-034). One variadic element with required
/// ones alone after it lowers (`[...T, U]`, CD-032).
pub(super) fn is_rest_tuple(checker: &Checker<'_>, ty: TypeId) -> bool {
    use crate::prelude::ElementFlags;
    let TypeData::TypeReference(reference) = &checker.ty(ty).data else {
        return false;
    };
    let TypeData::Tuple(tuple) = &checker.ty(reference.object.target).data else {
        return false;
    };
    let mut variadic = false;
    for info in &tuple.element_infos {
        let after = info
            .flags
            .intersects(ElementFlags::VARIADIC | ElementFlags::OPTIONAL);
        if info.flags.intersects(ElementFlags::REST) || (variadic && after) {
            return true;
        }
        variadic |= info.flags.intersects(ElementFlags::VARIADIC);
    }
    false
}

/// Whether the type node `node` declares a type of its own, that no other
/// node's is: an object, a function's or a constructor's.
fn declares_type(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::TypeLiteral | SyntaxKind::FunctionType | SyntaxKind::ConstructorType
    )
}

/// The outermost union around the type `node`, a member of it, that the
/// checker types `any`: `node` where there is none.
pub(super) fn union_of_any(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Node {
    let mut outermost = node;
    let mut around = node.parent(ast);
    while matches!(
        around.kind(ast),
        SyntaxKind::UnionType | SyntaxKind::ParenthesizedType
    ) {
        let ty = checker.get_type_from_type_node(around);
        if checker.ty(ty).flags.intersects(TypeFlags::ANY) {
            outermost = around;
        }
        around = around.parent(ast);
    }
    outermost
}

/// Whether the type `ty` of a use holds a part of a shape the lowering has
/// no form for whatever its parts are: a `symbol`, a tuple of a rest
/// element, a constructor (a class's value), a callable of more than one
/// signature, of other members or of a `this` parameter. `None` past
/// [`MAX_HELD_TYPES`].
pub(super) fn holds_refused_shape(checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut walk = HeldWalk {
        pending: vec![ty],
        reached: 1,
    };
    while let Some(part) = walk.pending.pop() {
        if !seen.insert(part) {
            continue;
        }
        if is_refused_shape_type(checker, part) {
            return Some(true);
        }
        held_parts(checker, part, &mut walk)?;
    }
    Some(false)
}

/// Whether the type `ty`, which an error decides, is of such a shape
/// whatever the error's `any` is once fixed: it holds one, and no `keyof` of
/// an `any`, whose `symbol` the error made.
pub(super) fn keeps_refused_shape(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let keys = checker.string_number_symbol_type;
    holds_part(checker, ty, |_, part| part == keys) == Some(false)
        && holds_refused_shape(checker, ty) == Some(true)
}

/// Whether `ty` is an intersection of an object of such a shape, or a union of
/// such alone: what a type predicate leaves of the object, whatever its type is
/// (an object has no part in common with a primitive that is `never`, as a
/// `symbol` has).
pub(super) fn is_of_refused_objects(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let members = match &checker.ty(ty).data {
        TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
        _ => vec![ty],
    };
    members.into_iter().all(|member| {
        let TypeData::Intersection(intersection) = &checker.ty(member).data else {
            return false;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        parts.into_iter().any(|part| {
            checker.ty(part).flags.intersects(TypeFlags::OBJECT)
                && is_refused_shape_type(checker, part)
        })
    })
}

/// Whether the type `ty` holds a class's own value (`typeof Map`), or more
/// parts than the walk takes.
pub(super) fn holds_class_value(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    holds_part(checker, ty, is_class_value) != Some(false)
}

/// Whether the type `ty` is a class's own value's (`typeof Map`).
pub(super) fn is_class_value(checker: &Checker<'_>, ty: TypeId) -> bool {
    let object = checker.ty(ty);
    object.object_flags.intersects(ObjectFlags::ANONYMOUS)
        && !object.symbol.is_nil()
        && checker
            .sym(object.symbol)
            .flags
            .intersects(SymbolFlags::CLASS)
}

/// Whether `ty` itself is of such a shape ([`holds_refused_shape`]).
pub(super) fn is_refused_shape_type(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    if checker.ty(ty).flags.intersects(TypeFlags::ES_SYMBOL_LIKE) || is_rest_tuple(checker, ty) {
        return true;
    }
    if !checker
        .ty(ty)
        .object_flags
        .intersects(ObjectFlags::ANONYMOUS)
    {
        return false;
    }
    let calls = checker.get_signatures_of_type(ty, SignatureKind::CALL);
    let of_this = calls
        .iter()
        .any(|signature| !checker.sig(*signature).this_parameter.is_nil());
    of_this
        || calls.len() > 1
        || !checker
            .get_signatures_of_type(ty, SignatureKind::CONSTRUCT)
            .is_empty()
        || (!calls.is_empty() && !checker.get_properties_of_type(ty).is_empty())
}
