//! What a value of a type parameter may be: what each call of the generic function that declares
//! it gives for it (PRF-301, D-1737). `x!` of an `x: T` hides what `T` is at the call, of which the
//! function's own text says nothing: an element of an `xs: T[]`, a member of a `q: { r: T }`, what a
//! class `Box<T>` holds, and which member `q[k]` writes.
//!
//! What it does not own: what a parameter is given, which is asked of each argument (`lacks`).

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

use rustc_hash::FxHashSet;

use super::NAMES;
use super::lacks::Lacks;
use super::least::is_plain_parameter;
use super::stored::Store;
use crate::ast::{Ast, get_containing_function, is_class_like, is_node_descendant_of};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::past_casts;
use crate::predicate_rules::throws::Within;
use crate::prelude::{MapperId, Node, SyntaxKind, TypeFlags, TypeId};

/// The generic functions, each called by the one before it, that a type is followed through.
const GENERICS: usize = 8;

/// The types at a call that are asked of for one question: past them, any may be given.
const GIVEN: usize = 256;

/// A function, or a class that is constructed, that a guard runs, and with what.
#[derive(Clone)]
pub(in crate::predicate_rules) struct Invocation {
    pub(super) function: Node,
    pub(super) arguments: Rc<[Node]>,
    /// The call that names it; `NIL` where a method of the prelude runs it.
    pub(super) call: Node,
}

/// The function around `node` that type parameters are declared for, by it or by its class.
fn generic_around(ast: &Ast, node: Node) -> Option<Node> {
    let mut function = get_containing_function(ast, node);
    while function.is_some() {
        let class = function.parent(ast);
        let is_generic = function.type_parameters(ast).iter().next().is_some()
            || is_class_like(ast, class) && class.type_parameters(ast).iter().next().is_some();
        if is_generic {
            return Some(function);
        }
        function = get_containing_function(ast, function);
    }
    None
}

/// Whether `run` runs `function`: a class runs its constructor.
fn is_run_of(ast: &Ast, run: &Invocation, function: Node) -> bool {
    run.function == function
        || function.kind(ast) == SyntaxKind::Constructor && run.function == function.parent(ast)
}

impl Rules<'_, '_, '_> {
    /// Whether a part of `ty` is a type parameter's, or is made of one.
    pub(super) fn is_of_parameter(&self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .flat_map(|part| self.parts_of(part, TypeFlags::INTERSECTION))
            .any(|part| {
                self.checker
                    .ty(part)
                    .flags
                    .intersects(TypeFlags::INSTANTIABLE)
            })
    }

    /// What `types`, of what is written at `at`, are at each of `calls` that runs the function
    /// around it, followed out of each generic function; none where one is not told.
    fn types_at_calls(
        &mut self,
        types: Vec<TypeId>,
        at: Node,
        calls: &[Invocation],
    ) -> Option<Vec<Vec<TypeId>>> {
        let ast = self.ast;
        let mut found = Vec::new();
        let mut met: FxHashSet<(Vec<TypeId>, Node)> = FxHashSet::default();
        let mut left = vec![(types, at, GENERICS)];
        while let Some((types, at, deep)) = left.pop() {
            let is_told = !types.iter().any(|&ty| self.is_of_parameter(ty));
            let Some(function) = generic_around(ast, at).filter(|_| !is_told) else {
                found.push(types);
                continue;
            };
            if !met.insert((types.clone(), at)) {
                continue;
            }
            (met.len() <= GIVEN).then_some(())?;
            let deep = deep.checked_sub(1)?;
            self.pay(calls.len() / 16).then_some(())?;
            for run in calls.iter().filter(|run| is_run_of(ast, run, function)) {
                (run.call.is_some() && self.pay(1)).then_some(())?;
                let signature = self.checker.get_resolved_signature_exported(run.call);
                let mapper = self.checker.sig(signature).mapper;
                let given = if mapper == MapperId::NIL {
                    types.clone()
                } else {
                    let types = types.iter();
                    types
                        .map(|&ty| self.checker.instantiate_type(ty, mapper))
                        .collect()
                };
                // (A call within the function itself says no more of what is around it.)
                if given != types || !is_node_descendant_of(ast, run.call, function) {
                    left.push((given, run.call, deep));
                }
            }
        }
        Some(found)
    }

    /// What a value of the type `ty`, read at `at`, may be by what each call gives for the type
    /// parameters that it is of.
    pub(super) fn lacks_at_calls(&mut self, ty: TypeId, at: Node, within: &Within) -> Lacks {
        if !self.is_of_parameter(ty) {
            return Lacks::NONE;
        }
        let calls = self.stores_of(within).calls;
        let Some(types) = self.types_at_calls(vec![ty], at, &calls) else {
            return Lacks::EITHER;
        };
        let given = types.into_iter().flatten();
        given
            .map(|given| self.lacks_typed(given))
            .collect::<Lacks>()
            .without(self.lacks_typed(ty))
    }

    /// [`Self::lacks_at_calls`], of the value of `node`, which a mark is written on: not of one that
    /// is what a parameter is given, which its argument tells.
    pub(super) fn lacks_of_generic(&mut self, node: Node, within: &Within) -> Lacks {
        let ast = self.ast;
        let mut lacks = Lacks::NONE;
        let mut left = vec![node];
        while let Some(node) = left.pop() {
            let node = past_casts(ast, node);
            match node.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    left.extend([node.when_true(ast), node.when_false(ast)]);
                }
                // (Of the left, only what is there is the value.)
                SyntaxKind::BinaryExpression => left.push(node.right(ast)),
                _ => lacks = lacks | self.lacks_of_generic_one(node, within),
            }
        }
        lacks
    }

    fn lacks_of_generic_one(&mut self, node: Node, within: &Within) -> Lacks {
        let ast = self.ast;
        let mut of = node;
        for _ in 0..NAMES {
            let Some(symbol) = self.symbol_named(of) else {
                break;
            };
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_some()
                && declaration.kind(ast) == SyntaxKind::Parameter
                && is_plain_parameter(ast, declaration)
            {
                return Lacks::NONE;
            }
            let Some(value) = self.value_of_const(symbol) else {
                break;
            };
            of = past_casts(ast, value);
        }
        self.type_of(of)
            .map_or(Lacks::NONE, |ty| self.lacks_at_calls(ty, of, within))
    }

    /// Whether `store`, by a key that is not told into an object of any type (`q[k] = x` of a `q: T`),
    /// writes the length of an array, or a place in one, at one of `calls`.
    pub(super) fn may_be_into_a_list(&mut self, store: &Store, calls: &[Invocation]) -> bool {
        let ast = self.ast;
        let Some(target) = store
            .target
            .filter(|target| target.kind(ast) == SyntaxKind::ElementAccessExpression)
        else {
            return false;
        };
        let into = self.type_of(target.expression(ast));
        let key = self.type_of(target.argument_expression(ast));
        let Some((into, key)) = into
            .zip(key)
            .filter(|&(into, _)| self.is_of_parameter(into))
        else {
            return false;
        };
        let Some(types) = self.types_at_calls(vec![into, key], target, calls) else {
            return true;
        };
        types.into_iter().any(|types| {
            let &[into, key] = types.as_slice() else {
                return true;
            };
            let is_list = self
                .parts_of(into, TypeFlags::UNION)
                .into_iter()
                .any(|part| self.checker.is_array_or_tuple_type(part));
            is_list && self.may_name_a_length(key)
        })
    }

    /// Whether a key of the type `key` may be a number, or `length`.
    fn may_name_a_length(&mut self, key: TypeId) -> bool {
        self.parts_of(key, TypeFlags::UNION)
            .into_iter()
            .any(|part| {
                let flags = self.checker.ty(part).flags;
                if flags.intersects(TypeFlags::STRING_LITERAL) {
                    return self.checker.get_property_name_from_type(part) == "length";
                }
                !flags.intersects(TypeFlags::ES_SYMBOL_LIKE)
            })
    }
}
