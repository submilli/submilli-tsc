//! What the program gives for a type parameter (rows
//! `object-assign-held-instance`, O-582, and `object-assign-parameter-built-in`,
//! O-637): `Object.assign({}, t)` of a `t: T` is typed with all that `T` has,
//! and a call `g(new P())` makes it a `P`, whose methods the copy lacks. Read
//! from the calls the check resolved, and from each place of a function type
//! that a generic function is a value at: `[new P()].map(g)` calls it with
//! what the place's function takes (I-2278, D-1530). TypeScript infers one type
//! of all that a call gives; what a part of an argument, a method's argument and
//! a field's write give of their own ([`super::givings`]) is an error only of a
//! copy that is known to be of it (I-2549, D-1607).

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

use indexmap::IndexMap;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use super::givings::{Giving, Givings, given_in, is_all_of};
use super::guards::{
    Guards, PartOf, ReadParameter, Root, Way, base_of, given_at, mapper_of, may_be_one_part,
};
use super::{const_value, is_made_by_literal};
use crate::ast::{Ast, is_class_like, is_static};
use crate::generic_conversions::{
    ArgumentPositions, RootConversion, is_generic_function_type, root_conversion,
    sole_generic_signature, value_type_of,
};
use crate::prelude::{
    Checker, InferenceContextId, MapperId, Node, SignatureId, SymbolId, SyntaxKind, TypeFlags,
    TypeId,
};
use crate::type_parts::{recorded_type, union_members};

/// The mappers of a call, from the declared signature's instantiation out to
/// the call's own.
type Mappers = Rc<[MapperId]>;

/// What a call gives for each of some types, and of what the source is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Given {
    pub(super) types: Vec<TypeId>,
    pub(super) giving: Giving,
    /// The way of the source's value, where that is asked: of none, by no read.
    pub(super) way: Way,
}

impl Given {
    /// It, by a way that does not say what the source is a part of.
    pub(super) fn without_from(&self) -> Self {
        let mut given = self.clone();
        given.way.set_from(None);
        given
    }
}

/// A call that gives a type for a type parameter.
#[derive(Clone)]
struct Call {
    mappers: Mappers,
    giving: Giving,
    /// The call, and the function that it calls; no node where a place calls
    /// a function passed as a value.
    at: (Node, Node),
    /// The value alone that gives the type, and where it is: a copy of another is
    /// not of it. None where the type is what TypeScript infers of all.
    part: Option<(PartOf<Root>, Node)>,
}

/// By a type parameter, the calls of the caller's sources that give a type
/// for it, in their order: of those that give all the same, the first.
#[derive(Default)]
pub(super) struct Instantiations {
    calls: FxHashMap<TypeId, Vec<Call>>,
    /// The others, which tell only by the tests before them.
    repeated: FxHashMap<TypeId, Vec<Call>>,
    seen: FxHashSet<(SignatureId, Vec<(TypeId, Giving)>)>,
    givings: Givings,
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
                found.record_write(checker, ast, node);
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
        let declaration = checker.sig(declared).declaration;
        let parameters = checker.sig(declared).type_parameters.to_vec();
        let mut given = Vec::with_capacity(parameters.len());
        // (By what is `never` past the tests of it: its type before them.)
        let mut before = Vec::new();
        for &parameter in &parameters {
            let giving = match caller {
                Caller::Call(call) => given_in(checker, ast, call, declared, parameter),
                Caller::Place => Giving::Held,
            };
            let mut ty = given_by(checker, &mappers, parameter);
            if checker.ty(ty).flags.intersects(TypeFlags::NEVER)
                && let Caller::Call(call) = caller
                && let Some(tested) =
                    self.type_before_tests(checker, ast, (call, declared), parameter)
            {
                ty = tested;
                before.push((parameter, tested));
            }
            given.push((ty, giving));
        }
        let mappers = with_types_before(checker, mappers, &before);
        // (A class's type arguments too tell two calls of its method apart.)
        let is_repeated = mappers.len() == 1 && !self.seen.insert((declared, given.clone()));
        let call = match caller {
            Caller::Call(call) => call,
            Caller::Place => Node::NIL,
        };
        let at = (call, declaration);
        // (Of a method, its class's type parameters too.)
        let mut asked = Vec::new();
        for (parameter, (given, giving)) in parameters.into_iter().zip(given) {
            asked.push((parameter, given, giving == Giving::Literal));
            let call = Call {
                mappers: Rc::clone(&mappers),
                giving,
                at,
                part: None,
            };
            self.push((parameter, given), call, is_repeated);
        }
        let Caller::Call(call) = caller else {
            return;
        };
        for parameter in parameters_of_method(checker, ast, declaration) {
            asked.push((parameter, given_by(checker, &mappers, parameter), true));
        }
        for (position, argument) in call.arguments(ast).iter().enumerate() {
            let at_position = i32::try_from(position).unwrap_or(i32::MAX);
            if argument.kind(ast) == SyntaxKind::SpreadElement
                || at_position >= checker.get_parameter_count(declared)
            {
                break;
            }
            let ty = checker.get_type_at_position(declared, at_position);
            let root = Root::Parameter(ReadParameter {
                function: declaration,
                position,
            });
            for &asked in &asked {
                self.push_parts(checker, ast, (root, ty, argument), asked, (&mappers, at));
            }
        }
    }

    /// Records what the values that `value`, at the place `root` of the type
    /// `ty`, is made of give for a type parameter ([`Givings::held_by`]), by the
    /// call or the write of the mappers `mappers`.
    fn push_parts(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        place: (Root, TypeId, Node),
        asked: (TypeId, TypeId, bool),
        (mappers, at): (&Mappers, (Node, Node)),
    ) {
        let parameter = asked.0;
        for held in self.givings.held_by(checker, ast, place, asked) {
            let mappers = with_types_before(checker, Rc::clone(mappers), &[(parameter, held.own)]);
            let call = Call {
                mappers,
                giving: held.giving,
                at,
                part: Some((held.place, held.value)),
            };
            self.push((parameter, held.own), call, false);
        }
    }

    /// Records the call `call`, which gives the first of the types the second.
    fn push(&mut self, (parameter, given): (TypeId, TypeId), call: Call, is_repeated: bool) {
        // (A function that calls itself with its own `T` gives no other type,
        // but another value.)
        let calls = if is_repeated || given == parameter {
            &mut self.repeated
        } else {
            &mut self.calls
        };
        calls.entry(parameter).or_default().push(call);
    }

    /// Records the write `node`, where it is one of a field, of a generic
    /// class's instance, whose type is of a type parameter of the class.
    fn record_write(&mut self, checker: &mut Checker<'_>, ast: &Ast, node: Node) {
        if node.kind(ast) != SyntaxKind::BinaryExpression
            || node.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
        {
            return;
        }
        let target = node.left(ast);
        if target.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return;
        }
        let facts = checker.typed_facts();
        let field = facts.expression(target).and_then(|facts| facts.symbol);
        let object = facts
            .expression(target.expression(ast))
            .map(|facts| facts.ty);
        let (Some(field), Some(object)) = (field, object) else {
            return;
        };
        let field = checker.get_target_symbol_exported(field);
        let declaration = checker.sym(field).value_declaration;
        let Some((class, parameters)) = class_of_member(checker, ast, declaration) else {
            return;
        };
        if parameters.is_empty() {
            return;
        }
        let class = checker.get_declared_type_of_symbol(class);
        for object in union_members(checker, object) {
            let object = checker.get_base_constraint_or_type(object);
            let mapper =
                base_of(checker, object, class).and_then(|reference| mapper_of(checker, reference));
            let Some(mapper) = mapper else {
                continue;
            };
            let mappers: Mappers = vec![mapper].into();
            let place = (
                Root::Field(field),
                checker.get_type_of_symbol(field),
                node.right(ast),
            );
            for &parameter in &parameters {
                let asked = (parameter, given_by(checker, &mappers, parameter), true);
                let at = (Node::NIL, Node::NIL);
                self.push_parts(checker, ast, place, asked, (&mappers, at));
            }
        }
    }

    /// The type, before the tests of it, of an argument of the call `call` that
    /// gives `parameter`, where TypeScript narrows its name to `never`.
    fn type_before_tests(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (call, declared): (Node, SignatureId),
        parameter: TypeId,
    ) -> Option<TypeId> {
        let arguments = call.arguments(ast).iter();
        let arguments =
            arguments.take_while(|argument| argument.kind(ast) != SyntaxKind::SpreadElement);
        for (position, argument) in (0_i32..).zip(arguments) {
            if position >= checker.get_parameter_count(declared) {
                break;
            }
            let ty = checker.get_type_at_position(declared, position);
            let is_given = union_members(checker, ty)
                .into_iter()
                .any(|part| is_all_of(checker, part, parameter));
            let before = is_given
                .then(|| type_before_tests(checker, ast, argument))
                .flatten();
            // (A function that calls itself gives no other type.)
            if let Some(before) = before
                && !self.givings.names(checker, before, parameter)
            {
                return Some(before);
            }
        }
        None
    }

    /// What each type of `given` is in the calls that give a type for the type
    /// parameter `parameter`: once for the calls in which all are the same, and
    /// whether one gives the type that TypeScript infers of all.
    pub(super) fn given_for(
        &self,
        checker: &mut Checker<'_>,
        parameter: TypeId,
        given: &Given,
    ) -> IndexMap<Given, bool, FxBuildHasher> {
        let mut found = IndexMap::default();
        for call in self.calls.get(&parameter).into_iter().flatten() {
            let given = given_in_call(checker, call, given, Way::default());
            *found.entry(given).or_default() |= call.part.is_none();
        }
        found
    }

    /// Whether a call of the program, or a place, gives a type for `parameter`.
    pub(super) fn gives(&self, parameter: TypeId) -> bool {
        self.calls.contains_key(&parameter) || self.repeated.contains_key(&parameter)
    }

    /// [`Self::given_for`], with the way that the source's value comes by
    /// through each call. Of a value that a call gives beside what TypeScript
    /// infers of all, only where the source is known to be it.
    pub(super) fn given_by_ways(
        &self,
        checker: &mut Checker<'_>,
        sources: (&Ast, &[Node]),
        guards: &mut Guards,
        (parameter, given): (TypeId, &Given),
    ) -> IndexMap<Given, bool, FxBuildHasher> {
        let ast = sources.0;
        let read = guards.parameter_of(checker, sources, &given.way);
        let mut found = IndexMap::default();
        let calls = self.calls.get(&parameter).into_iter().flatten();
        let repeated = self.repeated.get(&parameter).into_iter().flatten();
        for call in calls.chain(repeated) {
            let (value, part) = match &call.part {
                Some((place, value)) => {
                    if !is_given_at(given.way.from(), place) {
                        continue;
                    }
                    (Some(*value), Some(PartOf::all(*value)))
                }
                None => (
                    read.and_then(|read| read.argument(ast, call.at)),
                    given
                        .way
                        .from()
                        .and_then(|from| part_given(ast, from, call.at)),
                ),
            };
            let from = part.and_then(|part| guards.part_of(checker, sources, &part));
            let way = given.way.by(ast, value, from);
            let mut given = given_in_call(checker, call, given, way);
            if value.is_some_and(|value| is_made_by_literal(checker, ast, value)) {
                given.giving = Giving::Literal;
            }
            *found.entry(given).or_default() |= call.part.is_none();
        }
        found
    }
}

/// Whether the source, which is or is a part of `from`, is known to be what is
/// given at `place`: that part of an argument, or of what a field is given. (A
/// field that a method gives its argument is given it by the write there.)
fn is_given_at(from: Option<&PartOf<Root>>, place: &PartOf<Root>) -> bool {
    from.is_some_and(|from| from.whole == place.whole && may_be_one_part(&from.path, &place.path))
}

/// What the call `at` gives where a value is, or is a part of, `from`.
fn part_given(ast: &Ast, from: &PartOf<Root>, at: (Node, Node)) -> Option<PartOf<Node>> {
    let (call, function) = at;
    let Root::Parameter(parameter) = from.whole else {
        return None;
    };
    if call.is_nil() || parameter.function != function {
        return None;
    }
    let given = given_at(ast, call, parameter.position)?;
    let path = given.path.iter().chain(from.path.iter()).cloned();
    Some(PartOf {
        whole: given.whole,
        path: path.collect(),
    })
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

/// The mappers `mappers`, before which each type parameter of `before` is the
/// type beside it.
fn with_types_before(
    checker: &mut Checker<'_>,
    mappers: Mappers,
    before: &[(TypeId, TypeId)],
) -> Mappers {
    if before.is_empty() {
        return mappers;
    }
    let (parameters, types): (Vec<TypeId>, Vec<TypeId>) = before.iter().copied().unzip();
    let first = checker.new_type_mapper(&parameters, &types);
    std::iter::once(first)
        .chain(mappers.iter().copied())
        .collect::<Vec<_>>()
        .into()
}

/// The names within one another that [`type_before_tests`] follows at most.
const MAX_NAMES: usize = 64;

/// The type of the variable, the member or the element that `value` reads,
/// before the tests of it, where TypeScript narrows it to `never`: a value may
/// be there that they let through, whose class only has the members of the one
/// tested (I-2551). A `const` that such a read initializes has the same.
pub(super) fn type_before_tests(
    checker: &mut Checker<'_>,
    ast: &Ast,
    value: Node,
) -> Option<TypeId> {
    let mut value = value;
    for _ in 0..MAX_NAMES {
        let read = super::guards::read_of(ast, value)?;
        let facts = checker.typed_facts().expression(read)?;
        let (narrowed, member) = (facts.ty, facts.symbol);
        if !checker.ty(narrowed).flags.intersects(TypeFlags::NEVER) {
            return None;
        }
        let declared = if read.kind(ast) == SyntaxKind::Identifier {
            let symbol = checker.get_resolved_symbol(read);
            symbol
                .is_some()
                .then(|| checker.get_type_of_symbol(symbol))?
        } else if let Some(member) = member {
            checker.get_type_of_symbol(member)
        } else {
            let elements = recorded_type(checker, read.expression(ast))?;
            let number = checker.number_type;
            checker.get_index_type_of_type(elements, number)
        };
        if declared.is_nil() {
            return None;
        }
        if !checker.ty(declared).flags.intersects(TypeFlags::NEVER) {
            // (Of a type that no call gives, each member of it is told by its own
            // tests: past them all there is no value, `switch (s.kind)`.)
            return checker
                .could_contain_type_variables(declared)
                .then_some(declared);
        }
        (_, value) = const_value(checker, ast, read)?;
    }
    None
}

/// The class that `declaration` declares a member of, no static one, a
/// constructor's parameter's property too, with its type parameters.
fn class_of_member(
    checker: &mut Checker<'_>,
    ast: &Ast,
    declaration: Node,
) -> Option<(SymbolId, Vec<TypeId>)> {
    if declaration.is_nil() || is_static(ast, declaration) {
        return None;
    }
    let mut class = declaration.parent(ast);
    if declaration.kind(ast) == SyntaxKind::Parameter && class.is_some() {
        class = class.parent(ast);
    }
    if class.is_nil() || !is_class_like(ast, class) {
        return None;
    }
    let class = checker.get_symbol_of_declaration(class);
    class.is_some().then(|| {
        let parameters =
            checker.get_local_type_parameters_of_class_or_interface_or_type_alias(class);
        (class, parameters)
    })
}

/// The type parameters of the class that `declaration` declares a method of;
/// none of another's.
fn parameters_of_method(checker: &mut Checker<'_>, ast: &Ast, declaration: Node) -> Vec<TypeId> {
    if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::MethodDeclaration {
        return Vec::new();
    }
    class_of_member(checker, ast, declaration)
        .map(|(_, parameters)| parameters)
        .unwrap_or_default()
}
