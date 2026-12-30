//! The types a closure's parameter of no written type is given by its
//! context (`getContextuallyTypedParameterType`), for the covering walk
//! (`covering`): what an error makes of the context, it makes of the
//! parameter.
//!
//! - Of a call that types its closures' parameters by its instance, what
//!   the instance is made of ([`contextual_parameters`], I-533, I-525).
//! - Of any closure, the parameter its contextual signature declares at the
//!   same place, and, where the `any` of its type is one an instance makes
//!   (`CB<ReturnType<typeof f>>` of a generic `CB`), the type written
//!   around the closure ([`context_links`], [`Contexts`], I-548, I-551).
//!
//! What it does not own: what an error decides, and how the marks pass
//! along a link (`covering`'s `Declarations`).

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

use super::covering::{
    holds_any, infers_type_arguments, is_const_assertion, spread_type, value_declaration,
};
use crate::ast::{Ast, skip_parentheses};
use crate::prelude::{
    Checker, Node, SignatureId, SignatureKind, SyntaxKind, TypeData, TypeFlags, TypeId,
};
use crate::type_parts::{HeldWalk, MAX_HELD_TYPES, held_parts};

/// Where the types a value and a `return`'s value are given by their
/// context are written, as the walk of the covering goes down to them.
#[derive(Clone, Copy, Default)]
pub(super) struct Contexts {
    /// The node that writes the contextual type of the node walked, or of a
    /// value it is a part of (an object literal's member, an array
    /// literal's element): a type node, or the declaration of an
    /// assignment's target.
    pub(super) value: Option<Node>,
    /// That of what the function around the node returns.
    pub(super) returned: Option<Node>,
}

impl Contexts {
    /// The contexts of the child `child` of `node`, whose own are `self`
    /// (`getContextualType`): an annotated declaration's initializer is of
    /// its annotation, a cast's or a `satisfies`'s operand of the type
    /// written there, an assignment's value of its target, what a function
    /// returns of its written result or, of a closure's, of its own context;
    /// a part of a value is of the value's. Any other child has none.
    pub(super) fn child(self, ast: &Ast, checker: &Checker<'_>, node: Node, child: Node) -> Self {
        let present = |node: Node| (!node.is_nil()).then_some(node);
        let kind = node.kind(ast);
        let value = match kind {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression => self.value,
            SyntaxKind::ConditionalExpression => {
                self.value.filter(|_| node.condition(ast) != child)
            }
            SyntaxKind::PropertyAssignment => self.value.filter(|_| node.initializer(ast) == child),
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
                if node.initializer(ast) == child =>
            {
                present(node.type_(ast))
            }
            SyntaxKind::SatisfiesExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
                if node.expression(ast) == child =>
            {
                if is_const_assertion(ast, node) {
                    self.value
                } else {
                    present(node.type_(ast))
                }
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                    if node.right(ast) == child =>
                {
                    assigned_declaration(ast, checker, node.left(ast))
                }
                SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => self.value,
                SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => {
                    self.value.filter(|_| node.right(ast) == child)
                }
                _ => None,
            },
            SyntaxKind::ReturnStatement => self.returned,
            SyntaxKind::ArrowFunction if node.body(ast) == child => self
                .of_result(ast, node)
                .filter(|_| child.kind(ast) != SyntaxKind::Block),
            _ => None,
        };
        let returned = if super::covering::is_function_like(ast, node) {
            self.of_result(ast, node)
        } else {
            self.returned
        };
        Contexts { value, returned }
    }

    /// Where the type of what the function `node`, of the contexts `self`,
    /// returns is written: its written result, or, of a closure (an object
    /// literal's method too), its own context.
    fn of_result(self, ast: &Ast, node: Node) -> Option<Node> {
        let written = node.type_(ast);
        if !written.is_nil() {
            return Some(written);
        }
        self.value.filter(|_| {
            matches!(
                node.kind(ast),
                SyntaxKind::ArrowFunction
                    | SyntaxKind::FunctionExpression
                    | SyntaxKind::MethodDeclaration
            )
        })
    }
}

/// The declaration of the variable or the member the assignment target
/// `target` names, if it names one.
fn assigned_declaration(ast: &Ast, checker: &Checker<'_>, target: Node) -> Option<Node> {
    let symbol = checker
        .typed_facts()
        .expression(skip_parentheses(ast, target))?
        .symbol?;
    let declaration = value_declaration(ast, checker, symbol);
    (!declaration.is_nil()).then_some(declaration)
}

/// What gives a closure's parameter of no written type its type
/// ([`context_links`]).
pub(super) struct ContextLink {
    pub(super) parameter: Node,
    pub(super) sources: Vec<Node>,
    /// Whether a part of its own of the sources (a `symbol` beside the
    /// error) is the parameter's too ([`super::covering::Mixed`]): where its
    /// type is theirs, or, of a part of it, holds such a shape itself.
    pub(super) mixes: bool,
}

/// The links of the parameters of no written type of the function
/// `closure`, whose context is written at `context`, to what types them
/// (I-548, I-551): the parameter the contextual signature
/// (`getContextualSignature`; of a union's, each member's) declares at its
/// place, and `context` where that one's declared type makes no `any` of
/// its own but the instance does. An element of a declared rest parameter is
/// a part of its type, so linked only where its own type holds an `any`.
/// Of a signature the closure itself declares (a type parameter inferred from
/// it), which the call's own links decide ([`contextual_parameters`]), what is
/// written at `context` ([`written_context_links`]). Linear in the parameters and the union's
/// members.
pub(super) fn context_links(
    ast: &Ast,
    checker: &mut Checker<'_>,
    memo: &mut InstanceMemo,
    closure: Node,
    context: Option<Node>,
) -> Vec<ContextLink> {
    let own = value_parameters(ast, closure);
    if own.iter().all(|parameter| !parameter.type_(ast).is_nil()) {
        return Vec::new();
    }
    let contextual = checker.get_contextual_signature_for_function_like_declaration(closure);
    if contextual.is_nil() {
        return Vec::new();
    }
    let members = match &checker.sig(contextual).composite {
        Some(composite) if composite.is_union => composite.signatures.clone(),
        _ => vec![contextual],
    };
    let mut links = Vec::new();
    for member in members {
        let declared = declared_signature(checker, member);
        let declaration = checker.sig(declared).declaration;
        if declaration == closure {
            links.extend(written_context_links(ast, checker, memo, (&own, context)));
            continue;
        }
        let written = if declaration.is_nil() {
            Vec::new()
        } else {
            value_parameters(ast, declaration)
        };
        let rest = written
            .iter()
            .rposition(|parameter| parameter.dot_dot_dot_token(ast).is_some());
        for (index, parameter) in own.iter().copied().enumerate() {
            if !parameter.type_(ast).is_nil() {
                continue;
            }
            // (Of a rest parameter of the closure, every one from its place.)
            let whole = parameter.dot_dot_dot_token(ast).is_some();
            let element = !whole && rest.is_some_and(|rest| index >= rest);
            let at = rest.map_or(index, |rest| rest.min(index));
            let sources: Vec<Node> = written
                .iter()
                .skip(at)
                .take(if whole { usize::MAX } else { 1 })
                .copied()
                .collect();
            let symbol = checker.get_symbol_of_declaration(parameter);
            if symbol.is_nil() {
                continue;
            }
            let ty = checker.get_type_of_symbol(symbol);
            // (Of `keyof` an `any` too, `string | number | symbol`.)
            let holds_any = memo.holds_any(checker, ty) == Some(true)
                || ty == checker.string_number_symbol_type;
            if !sources.is_empty() && (holds_any || !element) {
                links.push(ContextLink {
                    parameter,
                    sources,
                    mixes: !element || memo.holds_refused_shape(checker, ty),
                });
            }
            let instance_made = declared_type_at(checker, declared, index)
                .is_none_or(|declared| memo.is_instance_made(ast, checker, declared));
            if let Some(context) = context.filter(|_| holds_any && instance_made) {
                links.push(ContextLink {
                    parameter,
                    sources: vec![context],
                    mixes: memo.holds_refused_shape(checker, ty),
                });
            }
        }
    }
    links
}

/// [`context_links`] of the parameters `own` of a closure whose context is a
/// type parameter a call infers of the context written at `context` (`id((k) =>
/// …)` of an `h: (k: keyof X) => void`): the parameter that one's written
/// function type declares at its place, else what is written there.
fn written_context_links(
    ast: &Ast,
    checker: &mut Checker<'_>,
    memo: &mut InstanceMemo,
    (own, context): (&[Node], Option<Node>),
) -> Vec<ContextLink> {
    let Some(context) = context else {
        return Vec::new();
    };
    let annotation = if crate::ast::is_type_node(ast, context) {
        context
    } else {
        context.type_(ast)
    };
    let annotation = super::alias_operators::skip_parenthesized_types(ast, annotation);
    let written = if !annotation.is_nil() && annotation.kind(ast) == SyntaxKind::FunctionType {
        value_parameters(ast, annotation)
    } else {
        Vec::new()
    };
    let mut links = Vec::new();
    for (index, parameter) in own.iter().copied().enumerate() {
        let symbol = checker.get_symbol_of_declaration(parameter);
        if !parameter.type_(ast).is_nil() || symbol.is_nil() {
            continue;
        }
        let ty = checker.get_type_of_symbol(symbol);
        if memo.holds_any(checker, ty) == Some(true) || ty == checker.string_number_symbol_type {
            links.push(ContextLink {
                parameter,
                sources: vec![written.get(index).copied().unwrap_or(context)],
                mixes: memo.holds_refused_shape(checker, ty),
            });
        }
    }
    links
}

/// The arguments of the call or `new` `node`, each with the parameter the
/// declaration of its resolved signature has for it, whose written type
/// types the argument (`getContextualTypeForArgument`); of one the call
/// returns ([`returns_argument`]), where the call's own context, `context`,
/// is written, if anywhere.
pub(super) fn declared_arguments(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    context: Option<Node>,
) -> Vec<(Node, Node)> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::NewExpression
    ) || node.arguments(ast).is_empty()
    {
        return Vec::new();
    }
    let Some(signature) = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.signature)
    else {
        return Vec::new();
    };
    let declaration = checker.sig(signature).declaration;
    if declaration.is_nil() {
        return Vec::new();
    }
    let parameters = value_parameters(ast, declaration);
    let rest = parameters
        .iter()
        .rposition(|parameter| parameter.dot_dot_dot_token(ast).is_some());
    let mut found = Vec::new();
    let mut position = 0_usize;
    for argument in node.arguments(ast).iter() {
        let at = rest.map_or(position, |rest| rest.min(position));
        if let Some(parameter) = parameters.get(at) {
            let of_call =
                context.filter(|_| returns_argument(ast, checker, node, signature, position));
            found.push((argument, of_call.unwrap_or(*parameter)));
        }
        position = position.saturating_add(argument_count(ast, checker, argument));
    }
    found
}

/// Whether the call `call`, of the signature `signature`, infers its type
/// arguments and returns what it takes as its argument at `position`
/// (`id<T>(x: T): T`): the argument is of the call's own context then
/// (`inferTypeArguments`' return type inference).
pub(super) fn returns_argument(
    ast: &Ast,
    checker: &mut Checker<'_>,
    call: Node,
    signature: SignatureId,
    position: usize,
) -> bool {
    if !call.type_arguments(ast).is_empty() {
        return false;
    }
    let declared = declared_signature(checker, signature);
    let Some(taken) = declared_type_at(checker, declared, position) else {
        return false;
    };
    checker
        .ty(taken)
        .flags
        .intersects(TypeFlags::TYPE_PARAMETER)
        && checker.get_return_type_of_signature(declared) == taken
}

/// The default the type parameter `parameter` of the script writes, if it
/// writes one.
fn written_default(ast: &Ast, checker: &Checker<'_>, parameter: TypeId) -> Option<Node> {
    let symbol = checker.ty(parameter).symbol;
    if symbol.is_nil() {
        return None;
    }
    checker
        .sym(symbol)
        .declarations
        .iter()
        .filter(|declaration| declaration.kind(ast) == SyntaxKind::TypeParameter)
        .map(|declaration| declaration.default_type(ast))
        .find(|default| !default.is_nil() && is_of_script(ast, *default))
}

/// Whether a script writes `node`, not a package's or the prelude's
/// declarations.
pub(super) fn is_of_script(ast: &Ast, node: Node) -> bool {
    let file = crate::ast::get_source_file_of_node(ast, node);
    !file.is_nil() && !crate::ast::with_source_file_info(ast, file, |info| info.is_declaration_file)
}

/// The parameters of `function` that take an argument (not `this`).
fn value_parameters(ast: &Ast, function: Node) -> Vec<Node> {
    function
        .parameters(ast)
        .iter()
        .filter(|parameter| !crate::ast::is_this_parameter(ast, *parameter))
        .collect()
}

/// How many arguments the checker counts the argument `argument` for
/// (`getEffectiveCallArguments`): a spread of a tuple, one for each of its
/// elements; any other, one.
pub(super) fn argument_count(ast: &Ast, checker: &Checker<'_>, argument: Node) -> usize {
    if argument.kind(ast) != SyntaxKind::SpreadElement {
        return 1;
    }
    let Some(spread) = spread_type(ast, checker, argument.expression(ast)) else {
        return 1;
    };
    let TypeData::TypeReference(reference) = &checker.ty(spread).data else {
        return 1;
    };
    match &checker.ty(reference.object.target).data {
        TypeData::Tuple(tuple) => tuple.element_infos.len(),
        _ => 1,
    }
}

/// The values and the closures' parameters of a call that types the
/// parameters from its context ([`contextual_parameters`]).
pub(super) struct Contextual {
    /// What the context is made of before any closure is checked: the
    /// callee (its signature, its receiver's type arguments), the type
    /// arguments it is written with, and, where it infers its type
    /// arguments, the arguments' values that no context types (the leaves
    /// of [`contextual_parameters`]' descent).
    pub(super) sources: Vec<Node>,
    /// The context-sensitive closures among the arguments (through object
    /// and array literals, parentheses and a conditional's branches), in
    /// order, each with its parameters of an `any` the instance makes.
    pub(super) closures: Vec<(Node, Vec<Node>)>,
    /// Whether the call infers its type arguments, so that each closure is
    /// typed by the ones before it too.
    pub(super) chained: bool,
    /// The defaults its signature's type parameters write that hold an
    /// `any`: a parameter's, where nothing is inferred.
    pub(super) defaults: Vec<Node>,
}

/// The parameters of the closures among the arguments of the call or `new`
/// `node` that the checker types from the call's signature
/// (`getContextuallyTypedParameterType`), and the values that signature's
/// instance is made of (I-533, I-525): where one is of a type an error made
/// (`[f(1)]`'s `any[]`, the receiver of `a.map((e) => 1)`), so is a
/// parameter's `any`. The instance is made of its callee (a member's
/// receiver, a value of an instantiated signature), its written type
/// arguments, and, where it infers them (`inferTypeArguments`), of its
/// arguments: the values no context types first, then the context-sensitive
/// closures (`isContextSensitive`) in order, each typed by what is inferred
/// before it and inferred from in turn. A closure's parameter is taken only
/// where the `any` its type holds is one the instance makes
/// ([`InstanceMemo::is_instance_made`]): its declared contextual type, in the signature
/// the instance is of, holds none (a written `any`, through an alias too, is
/// the declaration's), and no type parameter there defaults to one (whose
/// `any` is the default's where nothing is inferred). A closure directly an
/// argument is asked of its parameter's declared type; one inside an
/// argument (a literal's member) of the argument's whole. `None` for a call
/// that types no such parameter. Each argument node is visited once: linear
/// in the arguments.
pub(super) fn contextual_parameters(
    ast: &Ast,
    checker: &mut Checker<'_>,
    memo: &mut InstanceMemo,
    node: Node,
) -> Option<Contextual> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::NewExpression
    ) {
        return None;
    }
    let signature = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.signature)?;
    let declared = declared_signature(checker, signature);
    let chained = infers_type_arguments(ast, checker, node);
    let mut sources = vec![node.expression(ast)];
    sources.extend(node.type_arguments(ast).iter());
    let mut closures = Vec::new();
    let mut typed = false;
    // (Each argument with its position in the declared signature, past a
    // spread as the checker counts it, `getEffectiveCallArguments`.)
    let mut position = 0_usize;
    for argument in node.arguments(ast).iter() {
        let at = declared_type_at(checker, declared, position);
        position = position.saturating_add(argument_count(ast, checker, argument));
        let mut pending = vec![argument];
        while let Some(value) = pending.pop() {
            match value.kind(ast) {
                SyntaxKind::ParenthesizedExpression => pending.push(value.expression(ast)),
                SyntaxKind::ConditionalExpression => {
                    pending.push(value.when_false(ast));
                    pending.push(value.when_true(ast));
                }
                SyntaxKind::ArrayLiteralExpression => {
                    pending.extend(value.elements(ast).iter().rev());
                }
                SyntaxKind::ObjectLiteralExpression => {
                    for property in value.properties(ast).iter().rev() {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                pending.push(property.initializer(ast));
                            }
                            SyntaxKind::MethodDeclaration => pending.push(property),
                            _ if chained => sources.push(property),
                            _ => {}
                        }
                    }
                }
                SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration
                    if checker.is_context_sensitive(value) =>
                {
                    let direct = value == skip_parentheses(ast, argument);
                    let parameters =
                        instance_made_parameters(ast, checker, memo, value, at, direct);
                    typed |= !parameters.is_empty();
                    closures.push((value, parameters));
                }
                _ if chained => sources.push(value),
                _ => {}
            }
        }
    }
    let defaults = if typed {
        let parameters = checker.sig(declared).type_parameters.clone();
        parameters
            .into_iter()
            .filter_map(|parameter| written_default(ast, checker, parameter))
            .collect()
    } else {
        Vec::new()
    };
    typed.then_some(Contextual {
        sources,
        closures,
        chained,
        defaults,
    })
}

/// The parameters of the context-sensitive closure `closure` whose type
/// holds an `any` the call's instance makes ([`contextual_parameters`]):
/// asked of each parameter's declared contextual type where the closure is
/// `direct`ly an argument whose declared type `at` has one call signature,
/// else of `at` whole; none where `at` is unknown.
fn instance_made_parameters(
    ast: &Ast,
    checker: &mut Checker<'_>,
    memo: &mut InstanceMemo,
    closure: Node,
    at: Option<TypeId>,
    direct: bool,
) -> Vec<Node> {
    let Some(at) = at else {
        return Vec::new();
    };
    let contextual = if direct {
        let signatures = checker.get_signatures_of_type(at, SignatureKind::CALL);
        let mut iter = signatures.iter();
        match (iter.next(), iter.next()) {
            (Some(&one), None) => Some(one),
            _ => None,
        }
    } else {
        None
    };
    let mut parameters = Vec::new();
    let mut index = 0_usize;
    for parameter in closure.parameters(ast).iter() {
        if crate::ast::is_this_parameter(ast, parameter) {
            continue;
        }
        let position = index;
        index = index.saturating_add(1);
        // (A defence: a parameter declares a symbol.)
        let symbol = checker.get_symbol_of_declaration(parameter);
        if symbol.is_nil() {
            continue;
        }
        let ty = checker.get_type_of_symbol(symbol);
        if memo.holds_any(checker, ty) != Some(true) {
            continue;
        }
        let declared = match contextual {
            Some(signature) => declared_type_at(checker, signature, position),
            None => Some(at),
        };
        if declared.is_some_and(|declared| memo.is_instance_made(ast, checker, declared)) {
            parameters.push(parameter);
        }
    }
    parameters
}

/// The signature the checker's `signature` is an instance of, through every
/// instantiation (a type argument's, a receiver's, an instantiated value's:
/// `sig.target`), at most [`MAX_HELD_TYPES`] steps.
fn declared_signature(checker: &Checker<'_>, signature: SignatureId) -> SignatureId {
    let mut declared = signature;
    for _ in 0..MAX_HELD_TYPES {
        let target = checker.sig(declared).target;
        if target.is_nil() || target == declared {
            break;
        }
        declared = target;
    }
    declared
}

/// The declared type of the parameter at `index` of the signature
/// `declared`, if it has one there (an index past `i32`, none).
fn declared_type_at(
    checker: &mut Checker<'_>,
    declared: SignatureId,
    index: usize,
) -> Option<TypeId> {
    let pos = i32::try_from(index).ok()?;
    let ty = checker.try_get_type_at_position(declared, pos);
    (!ty.is_nil()).then_some(ty)
}

/// The answers [`contextual_parameters`] asks of the checker's types, kept
/// for one walk of [`Covering::add_recovered`]: each type is asked once
/// however many closures, parameters and calls ask it, so the walk's work
/// on them is bounded by the types it meets, each at most
/// [`MAX_HELD_TYPES`] parts.
#[derive(Default)]
pub(super) struct InstanceMemo {
    /// [`holds_any`] of a type.
    held: FxHashMap<TypeId, Option<bool>>,
    /// [`InstanceMemo::is_instance_made`] of a type.
    made: FxHashMap<TypeId, bool>,
    /// [`InstanceMemo::holds_refused_shape`] of a type.
    shapes: FxHashMap<TypeId, bool>,
}

impl InstanceMemo {
    /// [`holds_any`] of `ty`, asked once.
    fn holds_any(&mut self, checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
        if let Some(answer) = self.held.get(&ty) {
            return *answer;
        }
        let answer = holds_any(checker, ty);
        self.held.insert(ty, answer);
        answer
    }

    /// Whether `ty` holds a shape of no lowering
    /// ([`super::built_types::holds_refused_shape`]), asked once.
    fn holds_refused_shape(&mut self, checker: &mut Checker<'_>, ty: TypeId) -> bool {
        if let Some(answer) = self.shapes.get(&ty) {
            return *answer;
        }
        let answer = super::built_types::holds_refused_shape(checker, ty) == Some(true);
        self.shapes.insert(ty, answer);
        answer
    }

    /// Whether an `any` in the instance of the declared type `ty` is the
    /// instance's ([`contextual_parameters`]): `ty` holds none of its own
    /// and no type parameter of a default that holds one, unless a script
    /// writes it, which is an error there and a source of the call's own
    /// ([`Contextual::defaults`]). Past [`MAX_HELD_TYPES`] parts, not. Asked
    /// once per type.
    fn is_instance_made(&mut self, ast: &Ast, checker: &mut Checker<'_>, ty: TypeId) -> bool {
        if let Some(answer) = self.made.get(&ty) {
            return *answer;
        }
        let answer = self.ask_instance_made(ast, checker, ty);
        self.made.insert(ty, answer);
        answer
    }

    /// [`InstanceMemo::is_instance_made`] of `ty`, not asked before.
    fn ask_instance_made(&mut self, ast: &Ast, checker: &mut Checker<'_>, ty: TypeId) -> bool {
        if self.holds_any(checker, ty) != Some(false) {
            return false;
        }
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut walk = HeldWalk {
            pending: vec![ty],
            reached: 1,
        };
        while let Some(t) = walk.pending.pop() {
            if !seen.insert(t) {
                continue;
            }
            if checker.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
                let default = checker.get_default_from_type_parameter(t);
                if !default.is_nil()
                    && self.holds_any(checker, default) != Some(false)
                    && written_default(ast, checker, t).is_none()
                {
                    return false;
                }
            }
            if held_parts(checker, t, &mut walk).is_none() {
                return false;
            }
        }
        true
    }
}
