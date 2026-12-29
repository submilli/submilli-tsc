//! What may leave a value missing that the proof does not follow (PRF-245, D-1567): of
//! a read by a name it is recorded (I-2516, I-2517, I-2520 to I-2528), and of a read by a
//! pattern, or in place in a guard that writes, the read is not told to be there: a
//! getter, a conversion of an object or an iterable of the caller's that is run, a value
//! that its own type says may be missing, stored by a mark or by a wider type, an object
//! that a wider type gives, a hole, a copy of an object's members, what a module declares,
//! and a parameter of a guard that calls itself.
//!
//! What it does not own: what is told of a store (`stored`).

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

use super::bounds::{outermost_of, root_of};
use super::function_around;
use super::parts::part_taken;
use super::stored::{Place, Reading, Store, Stored};
use crate::ast::{
    Ast, get_containing_function, is_access_expression, is_class_like, is_function_like,
    skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::past_casts;
use crate::predicate_rules::throws::Within;
use crate::prelude::{ContextFlags, Node, SignatureKind, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The members that an operator, or a function of the library, runs of an object.
const CONVERSIONS: &[&str] = &["toJSON", "toString", "valueOf"];

/// What the code of a guard, and what it runs, holds that is not followed.
#[derive(Default)]
pub(super) struct Unseen {
    /// Where a value may be stored that is missing by its own type, or a hole left: the
    /// place, the type of the object, and the name that alone holds it.
    lacking: Vec<(Place, Option<TypeId>, Option<SymbolId>)>,
    /// The type of each value that is stored, and what the place where it is may hold.
    held_as: FxHashSet<(Option<TypeId>, Option<TypeId>)>,
    /// The types of the objects whose members are spread.
    spread: Vec<TypeId>,
    /// Whether a call copies the members of one object into another.
    copies: bool,
    /// Whether code is run that no call shows.
    is_hidden: bool,
    /// Of each call that does not tell what it runs, the function whose parameter gives it.
    untold: FxHashSet<Option<Node>>,
    /// Each function that is called, and what it is given.
    calls: Vec<(Node, Vec<Node>)>,
    /// The functions whose parameters are read.
    read_of: FxHashSet<Node>,
    /// The functions whose `this` is read.
    this_of: FxHashSet<Node>,
}

/// [`Unseen`], as the walk of the code finds it.
#[derive(Default)]
pub(super) struct Found {
    pub(super) spread: Vec<Node>,
    /// The members that are deleted.
    pub(super) deleted: Vec<Node>,
    pub(super) copies: bool,
    pub(super) is_hidden: bool,
    pub(super) untold: FxHashSet<Option<Node>>,
    pub(super) calls: Vec<(Node, Vec<Node>)>,
    pub(super) read_of: FxHashSet<Node>,
    pub(super) this_of: FxHashSet<Node>,
}

/// The parameter that `declaration` is, or that its pattern takes apart.
fn parameter_of(ast: &Ast, declaration: Node) -> Option<Node> {
    let mut at = declaration;
    while at.is_some() && at.kind(ast) != SyntaxKind::Parameter {
        if !matches!(
            at.kind(ast),
            SyntaxKind::ArrayBindingPattern
                | SyntaxKind::BindingElement
                | SyntaxKind::ObjectBindingPattern
        ) {
            return None;
        }
        at = at.parent(ast);
    }
    Some(at).filter(|at| at.is_some())
}

/// Whether `node` is a mark, a cast or a parenthesis.
fn is_written_on(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::AsExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
    )
}

/// The function whose `this` the one of `node` is; none of a member of a class.
fn function_of_this(ast: &Ast, node: Node) -> Node {
    let mut at = node.parent(ast);
    while at.is_some() && at.kind(ast) != SyntaxKind::PropertyDeclaration {
        if is_function_like(ast, at) && at.kind(ast) != SyntaxKind::ArrowFunction {
            return at;
        }
        at = at.parent(ast);
    }
    Node::NIL
}

/// Whether the name `node` of a class is written for a member of it that is not called.
fn is_of_static_member(ast: &Ast, node: Node) -> bool {
    let read = node.parent(ast);
    is_access_expression(ast, read) && {
        let around = read.parent(ast);
        around.kind(ast) != SyntaxKind::CallExpression || around.expression(ast) != read
    } || read.kind(ast) == SyntaxKind::VariableDeclaration
}

impl Unseen {
    /// Whether what is read is of `this` of the guard, or of what a function around it is
    /// given: any code may have stored there.
    fn is_read_around(&self, ast: &Ast, within: &Within) -> bool {
        let Some(&(guard, _)) = within.first() else {
            return true;
        };
        if self.this_of.contains(&guard) || self.this_of.contains(&Node::NIL) {
            return true;
        }
        let mut around = get_containing_function(ast, guard);
        while around.is_some() {
            if self.read_of.contains(&around) || self.this_of.contains(&around) {
                return true;
            }
            around = get_containing_function(ast, around);
        }
        false
    }
}

impl Rules<'_, '_, '_> {
    /// What `found` and `stores` hold that the proof does not follow.
    pub(super) fn unseen_of(&mut self, found: Found, stores: &[Store]) -> Unseen {
        let mut lacking = Vec::new();
        for target in found.deleted {
            let of = target.expression(self.ast);
            lacking.push((self.place_read(target), self.type_of(of), None));
        }
        let mut held_as = FxHashSet::default();
        for store in stores {
            self.held_as_at(store, &mut held_as);
        }
        for store in stores {
            if matches!(store.place, Place::Parameter(_)) {
                continue;
            }
            let into = |rules: &Self| {
                store
                    .into
                    .and_then(|into| rules.type_of(past_casts(rules.ast, into)))
            };
            if self.may_lack_by_type(store.stored) {
                lacking.push((store.place, into(self), store.held));
            }
            if self.may_leave_a_hole(store) {
                lacking.push((Place::Element, into(self), store.held));
            }
        }
        Unseen {
            lacking,
            held_as,
            spread: found
                .spread
                .into_iter()
                .filter_map(|of| self.type_of(of))
                .collect(),
            copies: found.copies,
            is_hidden: found.is_hidden || self.has_conversions(),
            untold: found.untold,
            calls: found.calls,
            read_of: found.read_of,
            this_of: found.this_of,
        }
    }

    /// Whether `node` runs code of the program, or of the caller's, that no call shows: a
    /// getter, or an iterable that is no array, text or collection of the prelude's.
    pub(super) fn is_run_unseen(&mut self, node: Node) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.may_run_getter(node)
            }
            SyntaxKind::SpreadAssignment => self.may_have_getter(None),
            SyntaxKind::BindingElement => {
                node.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern
                    && self.may_have_getter(part_taken(ast, node).map(|(name, _)| name))
            }
            SyntaxKind::ForOfStatement | SyntaxKind::SpreadElement => {
                !self.is_plain_iterable(node.expression(ast))
            }
            _ => false,
        }
    }

    /// Adds to `found` where the name or the `this` that `node` is starts from: a parameter,
    /// or what a module declares, but a function, a class and a number or a text that is
    /// written there.
    pub(super) fn find_read(&mut self, node: Node, found: &mut Found) {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::ThisKeyword {
            found.this_of.insert(function_of_this(ast, node));
            return;
        }
        if found.is_hidden
            || node.kind(ast) != SyntaxKind::Identifier
            || self.checker.typed_facts().expression(node).is_none()
        {
            return;
        }
        let symbol = self.held_symbol(node);
        let declaration = self.checker.sym(symbol).value_declaration;
        if let Some(parameter) = parameter_of(ast, declaration) {
            found.read_of.insert(parameter.parent(ast));
            return;
        }
        let is_known = declaration.is_nil()
            || function_around(ast, declaration).is_some()
            || self.is_prelude_symbol(symbol)
            || declaration.kind(ast) == SyntaxKind::EnumDeclaration
            || is_class_like(ast, declaration) && !is_of_static_member(ast, node)
            || self.function_held(symbol).is_some()
            || self.value_of_const(symbol).is_some_and(|value| {
                matches!(
                    value.kind(ast),
                    SyntaxKind::NumericLiteral
                        | SyntaxKind::StringLiteral
                        | SyntaxKind::NoSubstitutionTemplateLiteral
                )
            });
        found.is_hidden = !is_known;
    }

    /// Whether the value `node` may be a function, which what it is given to may run.
    pub(super) fn may_be_called(&mut self, node: Node) -> bool {
        let Some(ty) = self.type_of(node) else {
            return true;
        };
        let untold = TypeFlags::ANY_OR_UNKNOWN.union(TypeFlags::INSTANTIABLE);
        self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
            self.checker.ty(part).flags.intersects(untold)
                || !self
                    .checker
                    .get_signatures_of_type(part, SignatureKind::CALL)
                    .is_empty()
        })
    }

    fn is_plain_iterable(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let node = past_casts(ast, node);
        if self.is_array_value(node) || self.is_string_value(node) {
            return true;
        }
        if node.kind(ast) == SyntaxKind::CallExpression {
            let callee = skip_parentheses(ast, node.expression(ast));
            return self.is_builtin_member(callee);
        }
        self.type_of(node).is_some_and(|ty| {
            self.is_prelude_type(ty, &["Map", "ReadonlyMap", "ReadonlySet", "Set"])
        })
    }

    /// Whether `ty` is one that the prelude declares by one of `names`.
    pub(super) fn is_prelude_type(&mut self, ty: TypeId, names: &[&str]) -> bool {
        let of = self.checker.ty(ty).symbol;
        of != SymbolId::NIL
            && names.contains(&self.ast.names.text(&self.checker.sym(of).name))
            && self.is_prelude_symbol(of)
    }

    /// Whether the program has a setter, or a member that an operator or a function of
    /// the library runs to make an object a primitive.
    fn has_conversions(&mut self) -> bool {
        if let Some(known) = self.writers.has_conversions {
            return known;
        }
        let ast = self.ast;
        let mut stack: Vec<Node> = self.files.roots().collect();
        let mut is_one = false;
        while let Some(node) = stack.pop() {
            is_one |= match node.kind(ast) {
                SyntaxKind::SetAccessor => true,
                SyntaxKind::MethodDeclaration
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::ShorthandPropertyAssignment => {
                    let name = node.name(ast);
                    match name.kind(ast) {
                        SyntaxKind::Identifier | SyntaxKind::StringLiteral => {
                            CONVERSIONS.contains(&name.text(ast))
                        }
                        // (`[Symbol.toPrimitive]`.)
                        SyntaxKind::ComputedPropertyName => {
                            is_access_expression(ast, skip_parentheses(ast, name.expression(ast)))
                        }
                        _ => false,
                    }
                }
                _ => false,
            };
            if is_one {
                break;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        self.writers.has_conversions = Some(is_one);
        is_one
    }

    /// The function whose parameter `node`, or what it is a member of, names.
    pub(super) fn declares_parameter(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let root = root_of(ast, node);
        if root.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(root);
        let declaration = self.checker.sym(symbol).value_declaration;
        (declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::Parameter
            && !self.checker.is_symbol_assigned(symbol))
        .then(|| declaration.parent(ast))
    }

    /// Whether the value `stored` may be missing by its own type, or by that of what a
    /// mark or a cast is written on.
    fn may_lack_by_type(&mut self, stored: Stored) -> bool {
        let ast = self.ast;
        let mut ty = self.type_stored(stored);
        let mut value = match stored {
            Stored::Value(value) => Some(value),
            _ => None,
        };
        loop {
            if ty.is_none_or(|ty| self.may_lack(ty)) {
                return true;
            }
            let Some(inner) = value.filter(|&value| is_written_on(ast, value)) else {
                return false;
            };
            let inner = inner.expression(ast);
            value = Some(inner);
            ty = self.type_of(inner).or(ty);
        }
    }

    /// Whether a value of the type `ty` may be `undefined` or `null`.
    fn may_lack(&mut self, ty: TypeId) -> bool {
        let lacking = TypeFlags::NULLABLE
            .union(TypeFlags::VOID)
            .union(TypeFlags::ANY_OR_UNKNOWN)
            .union(TypeFlags::INSTANTIABLE);
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .any(|part| self.checker.ty(part).flags.intersects(lacking))
    }

    /// Whether `store` may leave an array with a hole: by an index that is told neither to
    /// be within it nor to be its end, or by its length.
    fn may_leave_a_hole(&mut self, store: &Store) -> bool {
        let ast = self.ast;
        let Some(target) = store.target else {
            return false;
        };
        let of = target.expression(ast);
        if !self.is_array_value(of) {
            return false;
        }
        if target.kind(ast) == SyntaxKind::PropertyAccessExpression {
            return target.name(ast).text(ast) == "length";
        }
        let key = skip_parentheses(ast, target.argument_expression(ast));
        let is_end = key.kind(ast) == SyntaxKind::PropertyAccessExpression
            && key.name(ast).text(ast) == "length"
            && self
                .path_read(key.expression(ast))
                .is_some_and(|end| self.path_read(of).as_ref() == Some(&end));
        !is_end && !self.is_within_bounds(target)
    }

    /// Whether what the access `node` reads in place may be missing by what is not
    /// followed: asked where the guard writes, or is not given what it reads.
    pub(in crate::predicate_rules) fn may_lack_in_place(
        &mut self,
        node: Node,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let of = past_casts(ast, node.expression(ast));
        let root = root_of(ast, of);
        if self.is_given_by_caller(root, within)
            && outermost_of(ast, node).is_some_and(|around| {
                let effects = self.effects_of(around);
                !effects.unknown && effects.writes.is_empty()
            })
        {
            return false;
        }
        let place = self.place_read(node);
        let ty = self.type_of(node);
        let reading = self.reading(place, ty, of, within);
        self.may_lack_unseen(reading, Some(of), within)
    }

    /// Whether what `reading` reads, of what `of` starts from, may be missing by what is not
    /// followed.
    pub(super) fn may_lack_unseen(
        &mut self,
        reading: Reading,
        of: Option<Node>,
        within: &Within,
    ) -> bool {
        let root = of.map(|of| root_of(self.ast, of));
        let unseen = self.stores_of(within).unseen;
        if unseen.is_hidden
            || unseen.copies
            || !unseen.untold.is_empty()
            || unseen.is_read_around(self.ast, within)
        {
            return true;
        }
        if root.is_some_and(|root| self.is_given_elsewhere(root, &unseen, within)) {
            return true;
        }
        // (One that its own type says may be missing is tested as such.)
        if reading.ty.is_some_and(|ty| self.may_lack(ty)) {
            return false;
        }
        let may_be_stored = unseen.lacking.iter().any(|&(place, into, held)| {
            place.may_be(reading.place)
                && held == reading.held
                && into
                    .zip(reading.of)
                    .is_none_or(|(into, of)| self.is_of(of, into) || self.is_of(into, of))
        });
        may_be_stored
            || self.may_be_another(reading, of, &unseen)
            || unseen.spread.iter().any(|&of| match reading.place {
                Place::Member(name) => self
                    .member_type(of, name)
                    .is_some_and(|ty| self.may_lack(ty)),
                Place::Element => false,
                Place::Any | Place::Parameter(_) => true,
            })
    }

    /// Whether an object on the way from `of` to what `reading` reads may be one that is
    /// stored there by a type that asks for less (`p.w = {}` of a `p: { w: { r?: string } }`).
    fn may_be_another(&mut self, reading: Reading, of: Option<Node>, unseen: &Unseen) -> bool {
        let ast = self.ast;
        let mut read = vec![reading.of];
        let mut at = of;
        while let Some(node) = at {
            read.push(self.type_of(node));
            read.push(self.type_of(past_casts(ast, node)));
            let inner = past_casts(ast, node);
            at = is_access_expression(ast, inner).then(|| inner.expression(ast));
        }
        read.dedup();
        read.into_iter().any(|read| {
            unseen.held_as.iter().any(|&(stored, held)| {
                let (Some(read), Some(stored)) = (read, stored) else {
                    return true;
                };
                !self.is_of(stored, read) && held.is_none_or(|held| self.is_of(read, held))
            })
        })
    }

    /// Adds to `held_as` the type of what `store` stores, and of what a mark or a cast of it is
    /// written on, each with what the place may hold.
    fn held_as_at(
        &mut self,
        store: &Store,
        held_as: &mut FxHashSet<(Option<TypeId>, Option<TypeId>)>,
    ) {
        let ast = self.ast;
        if matches!(store.place, Place::Parameter(_)) {
            return;
        }
        let held = if let Some(target) = store.target {
            self.declared_at(target).or_else(|| self.type_of(target))
        } else if let Stored::Value(value) = store.stored
            && store.into.is_none_or(|into| {
                into == value.parent(ast) || into == value.parent(ast).parent(ast)
            })
        {
            // (What is made there is of its own type where nothing asks for another.)
            match self.checker.get_contextual_type(value, ContextFlags::NONE) {
                TypeId::NIL => return,
                asked => Some(asked),
            }
        } else {
            store
                .into
                .and_then(|into| self.type_of(into))
                .and_then(|into| self.held_in(into))
        };
        let stored = self.type_stored(store.stored);
        self.held_as_within(stored, held, held_as);
        let Stored::Value(mut value) = store.stored else {
            return;
        };
        while is_written_on(ast, value) {
            value = value.expression(ast);
            let stored = self.type_of(value);
            self.held_as_within(stored, held, held_as);
        }
    }

    /// What the array, or the `Set` or `Map`, that `ty` is holds.
    fn held_in(&mut self, ty: TypeId) -> Option<TypeId> {
        if let Some((_, of_all)) = self.elements_of(ty) {
            return Some(of_all);
        }
        if !self.is_prelude_type(ty, &["Map", "Set"]) {
            return None;
        }
        let held = self.checker.type_arguments_of(ty).to_vec();
        Some(self.checker.get_union_type(&held))
    }

    /// Adds to `held_as` a value of the type `stored` where one of `held` may be, and each
    /// member of it.
    fn held_as_within(
        &mut self,
        stored: Option<TypeId>,
        held: Option<TypeId>,
        held_as: &mut FxHashSet<(Option<TypeId>, Option<TypeId>)>,
    ) {
        let mut stack = vec![(stored, held)];
        while let Some((stored, held)) = stack.pop() {
            let is_same = stored.is_some() && stored == held;
            if is_same || !held_as.insert((stored, held)) {
                continue;
            }
            let (Some(stored), Some(held)) = (stored, held) else {
                continue;
            };
            if !self.pay(1) {
                // (It may be of anything.)
                held_as.insert((None, None));
                return;
            }
            if let (Some((_, stored)), Some((_, held))) =
                (self.elements_of(stored), self.elements_of(held))
            {
                stack.push((Some(stored), Some(held)));
                continue;
            }
            for of in self.parts_of(held, TypeFlags::UNION) {
                if !self.checker.ty(of).flags.intersects(TypeFlags::OBJECT) {
                    continue;
                }
                for member in self.checker.get_properties_of_type(of).to_vec() {
                    let name = self.checker.sym(member).name;
                    if !self.is_prelude_symbol(member)
                        && let Some(stored) = self.member_type(stored, name)
                    {
                        let held = self.checker.get_type_of_symbol(member);
                        stack.push((Some(stored), Some(held)));
                    }
                }
            }
        }
    }

    /// Whether `root`, which a read starts from, is no name of the guard's own: `this`, what
    /// a module declares, or a parameter that the guard gives itself.
    fn is_given_elsewhere(&mut self, root: Node, unseen: &Unseen, within: &Within) -> bool {
        let ast = self.ast;
        match root.kind(ast) {
            SyntaxKind::ThisKeyword => true,
            SyntaxKind::Identifier => {
                let symbol = self.checker.get_resolved_symbol(root);
                let declaration = self.checker.sym(symbol).value_declaration;
                declaration.is_nil()
                    || function_around(ast, declaration).is_nil()
                    || self.is_given_by_itself(declaration, symbol, unseen, within)
            }
            _ => false,
        }
    }

    /// Whether the guard calls itself with another value for `declaration`, its
    /// parameter.
    fn is_given_by_itself(
        &mut self,
        declaration: Node,
        symbol: SymbolId,
        unseen: &Unseen,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let (Some(at), Some(&(guard, _))) = (parameter_of(ast, declaration), within.first()) else {
            return false;
        };
        let mut parameters = guard.parameters(ast).iter();
        let Some(place) = parameters.position(|parameter| parameter == at) else {
            return false;
        };
        // (What the caller gives calls the guard as another caller does.)
        if unseen.untold.iter().any(|&of| of != Some(guard)) {
            return true;
        }
        let mut calls = unseen.calls.iter().filter(|&&(called, _)| called == guard);
        calls.any(|(_, arguments)| {
            let is_spread = arguments
                .iter()
                .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement);
            is_spread
                || arguments.get(place).is_none_or(|&argument| {
                    let argument = skip_parentheses(ast, argument);
                    argument.kind(ast) != SyntaxKind::Identifier
                        || !self.is_name_of(argument, symbol)
                })
        })
    }

    /// Whether the guard calls itself with another value for the parameter that `node`
    /// names.
    pub(super) fn is_parameter_given_by_itself(&mut self, node: Node, within: &Within) -> bool {
        let unseen = self.stores_of(within).unseen;
        let symbol = self.checker.get_resolved_symbol(node);
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some() && self.is_given_by_itself(declaration, symbol, &unseen, within)
    }
}
