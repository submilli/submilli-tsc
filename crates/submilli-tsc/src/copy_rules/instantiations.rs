//! What the program gives for a type parameter (rows
//! `object-assign-held-instance`, O-582, and `object-assign-parameter-built-in`,
//! O-637): `Object.assign({}, t)` of a `t: T` is typed with all that `T` has,
//! and a call `g(new P())` makes it a `P`, whose methods the copy lacks. Read
//! from the calls the check resolved, and from each place of a function type
//! that a generic function is a value at: `[new P()].map(g)` calls it with
//! what the place's function takes (I-2278, D-1530).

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

use indexmap::IndexSet;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use super::guards::{ReadParameter, Way};
use super::is_made_by_literal;
use crate::ast::{Ast, skip_parentheses};
use crate::generic_conversions::{
    ArgumentPositions, RootConversion, is_generic_function_type, root_conversion,
    sole_generic_signature, value_type_of,
};
use crate::prelude::{
    Checker, InferenceContextId, MapperId, Node, ObjectFlags, SignatureId, SyntaxKind, TypeFlags,
    TypeId,
};
use crate::type_parts::union_members;

/// The mappers of a call, from the declared signature's instantiation out to
/// the call's own.
type Mappers = Rc<[MapperId]>;

/// What is known of the value that a call gives where a type parameter is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Giving {
    /// An object literal makes it: it is no class's instance, whatever its
    /// type is.
    Literal,
    /// It is of the type given, and no literal makes it.
    Held,
    /// Neither: a callback returns it, or a part of an argument is it.
    Untold,
}

impl Giving {
    /// Of a value that is given by `self` where a parameter is given by `next`.
    fn then(self, next: Self) -> Self {
        match (self, next) {
            (Self::Literal, _) | (_, Self::Literal) => Self::Literal,
            (Self::Held, Self::Held) => Self::Held,
            _ => Self::Untold,
        }
    }
}

/// What a call gives for each of some types, and of what the source is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Given {
    pub(super) types: Vec<TypeId>,
    pub(super) giving: Giving,
    /// The way of the source's value, where that is asked: of none, by no read.
    pub(super) way: Way,
}

/// A call that gives a type for a type parameter.
#[derive(Clone)]
struct Call {
    mappers: Mappers,
    giving: Giving,
    /// The call, and the function that it calls; no node where a place calls
    /// a function passed as a value.
    at: (Node, Node),
}

/// By a type parameter, the calls of the caller's sources that give a type
/// for it, in their order: of those that give all the same, the first.
#[derive(Default)]
pub(super) struct Instantiations {
    calls: FxHashMap<TypeId, Vec<Call>>,
    /// The others, which tell only by the tests before them.
    repeated: FxHashMap<TypeId, Vec<Call>>,
    seen: FxHashSet<(SignatureId, Vec<(TypeId, Giving)>)>,
}

/// How a function is called: by a call of the source, or by what it is
/// passed to as a value.
#[derive(Clone, Copy)]
enum Caller {
    Call(Node),
    Place,
}

impl Instantiations {
    /// Those of the sources `roots`.
    pub(super) fn of(checker: &mut Checker<'_>, ast: &Ast, roots: &[Node]) -> Self {
        let mut found = Self::default();
        let mut positions = ArgumentPositions::default();
        for &root in roots {
            let mut nodes = Vec::new();
            // An explicit stack: a source nests as deep as the parser allows.
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
                nodes.push(node);
            }
            nodes.sort_by_key(|node| (node.pos(ast), node.end(ast)));
            for node in nodes {
                if matches!(
                    node.kind(ast),
                    SyntaxKind::CallExpression | SyntaxKind::NewExpression
                ) {
                    let facts = checker.typed_facts().expression(node);
                    if let Some(signature) = facts.and_then(|facts| facts.signature) {
                        found.record(checker, ast, signature, Caller::Call(node));
                    }
                }
                if let Some(signature) = instance_at_place(checker, ast, &mut positions, node) {
                    found.record(checker, ast, signature, Caller::Place);
                }
            }
        }
        found
    }

    /// Records the call by `caller` resolved to `signature` for each type
    /// parameter of the declared signature it instantiates, by way of each one
    /// between them (a method's of an instance of a generic class).
    fn record(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        signature: SignatureId,
        caller: Caller,
    ) {
        let mut mappers = Vec::new();
        let mut declared = signature;
        while checker.sig(declared).target.is_some() {
            mappers.push(checker.sig(declared).mapper);
            declared = checker.sig(declared).target;
        }
        if mappers.is_empty() {
            return;
        }
        mappers.reverse();
        let mappers: Mappers = mappers.into();
        let parameters = checker.sig(declared).type_parameters.to_vec();
        let mut given = Vec::with_capacity(parameters.len());
        for &parameter in &parameters {
            let giving = match caller {
                Caller::Call(call) => given_in(checker, ast, call, declared, parameter),
                Caller::Place => Giving::Held,
            };
            given.push((given_by(checker, &mappers, parameter), giving));
        }
        // (A class's type arguments too tell two calls of its method apart.)
        let is_repeated = mappers.len() == 1 && !self.seen.insert((declared, given.clone()));
        let call = match caller {
            Caller::Call(call) => call,
            Caller::Place => Node::NIL,
        };
        let at = (call, checker.sig(declared).declaration);
        for (parameter, (given, giving)) in parameters.into_iter().zip(given) {
            // (A function that calls itself with its own `T` gives no other
            // type, but another value.)
            let calls = if is_repeated || given == parameter {
                &mut self.repeated
            } else {
                &mut self.calls
            };
            calls.entry(parameter).or_default().push(Call {
                mappers: mappers.clone(),
                giving,
                at,
            });
        }
    }

    /// What each type of `given` is in the calls that give a type for the type
    /// parameter `parameter`: once for the calls in which all are the same.
    pub(super) fn given_for(
        &self,
        checker: &mut Checker<'_>,
        parameter: TypeId,
        given: &Given,
    ) -> IndexSet<Given, FxBuildHasher> {
        let calls = self.calls.get(&parameter).into_iter().flatten();
        calls
            .map(|call| given_in_call(checker, call, given, Way::default()))
            .collect()
    }

    /// [`Self::given_for`], with the way that the source's value comes by
    /// through each call, before which it is that of the parameter `read`.
    pub(super) fn given_by_ways(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        parameter: TypeId,
        given: &Given,
        read: Option<&ReadParameter>,
    ) -> IndexSet<Given, FxBuildHasher> {
        let calls = self.calls.get(&parameter).into_iter().flatten();
        let repeated = self.repeated.get(&parameter).into_iter().flatten();
        calls
            .chain(repeated)
            .map(|call| {
                let way = given.way.through(ast, read, call.at);
                given_in_call(checker, call, given, way)
            })
            .collect()
    }
}

/// What the call `call` gives for each type of `given`, by `way`.
fn given_in_call(checker: &mut Checker<'_>, call: &Call, given: &Given, way: Way) -> Given {
    let types = given.types.iter();
    Given {
        types: types
            .map(|&ty| given_by(checker, &call.mappers, ty))
            .collect(),
        giving: given.giving.then(call.giving),
        way,
    }
}

/// The type `ty` of a generic function's declaration in the call of the
/// mappers `mappers`.
fn given_by(checker: &mut Checker<'_>, mappers: &[MapperId], ty: TypeId) -> TypeId {
    checker.begin_query();
    mappers
        .iter()
        .fold(ty, |given, &mapper| checker.instantiate_type(given, mapper))
}

/// The instance of the generic function that is the value of `node`, if one
/// is, at the function type of the place it flows to.
fn instance_at_place(
    checker: &mut Checker<'_>,
    ast: &Ast,
    positions: &mut ArgumentPositions,
    node: Node,
) -> Option<SignatureId> {
    // (The expression in parentheses is asked.)
    if node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        return None;
    }
    let own = value_type_of(checker, ast, node)?;
    if !is_generic_function_type(checker, own) {
        return None;
    }
    let source = sole_generic_signature(checker, own)?;
    let place = match root_conversion(checker, ast, positions, node) {
        RootConversion::Instantiate { signature, .. } => signature,
        RootConversion::Same { member } => sole_generic_signature(checker, member)?,
        RootConversion::None
        | RootConversion::Rejected(_)
        | RootConversion::Ambiguous { .. }
        | RootConversion::Unrelated { .. } => return None,
    };
    (place != source).then(|| {
        checker.instantiate_signature_in_context_of(source, place, InferenceContextId::NIL, None)
    })
}

/// What the arguments of `call`, resolved to an instance of `declared`, give
/// where the parameters are of the type parameter `parameter`.
fn given_in(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: Node,
    declared: SignatureId,
    parameter: TypeId,
) -> Giving {
    let mut found = None;
    for (position, argument) in (0_i32..).zip(call.arguments(ast).iter()) {
        if argument.kind(ast) == SyntaxKind::SpreadElement {
            // (Its elements are at no position that the text tells.)
            return Giving::Untold;
        }
        if position >= checker.get_parameter_count(declared)
            && !checker.signature_has_rest_parameter(declared)
        {
            break;
        }
        let ty = checker.get_type_at_position(declared, position);
        let mut values = Vec::new();
        for part in union_members(checker, ty) {
            if is_all_of(checker, part, parameter) {
                values.push(argument);
            } else if checker.is_array_type(part) {
                let element = checker.get_type_arguments(part).first().copied();
                if element.is_some_and(|element| is_all_of(checker, element, parameter)) {
                    let array = skip_parentheses(ast, argument);
                    if array.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                        values.extend(array.elements(ast).iter());
                    } else {
                        values.push(array);
                    }
                }
            }
        }
        for value in values {
            if !is_made_by_literal(checker, ast, value) {
                return Giving::Held;
            }
            found = Some(Giving::Literal);
        }
    }
    found.unwrap_or(Giving::Untold)
}

/// Whether a value of the type `ty` is one of the type parameter `parameter`:
/// it is a part of the type, or a mapped type of each member (`Readonly<T>`).
fn is_all_of(checker: &mut Checker<'_>, ty: TypeId, parameter: TypeId) -> bool {
    let data = checker.ty(ty);
    if data.flags.intersects(TypeFlags::INTERSECTION) {
        return data.types().contains(&parameter);
    }
    ty == parameter
        || data.object_flags.intersects(ObjectFlags::MAPPED)
            && checker.get_homomorphic_type_variable(ty) == parameter
}
