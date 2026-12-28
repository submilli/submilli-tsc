//! The arguments of a call that a static member and its copies share
//! (INT-132, I-1585).
//!
//! A static member that reads `this` has a copy in each class below its own
//! (`static_copies`), whose nodes have the member's spans. The tree keeps the
//! written arguments of a call that leaves a parameter out, packs a rest
//! parameter or spreads (`authored_arguments`) by the call's span, so that one
//! list is the call's in every body; and the back end evaluates the list,
//! not the bound arguments, for a method it finds by its name on the object,
//! a call signature and a function's value. An argument that reads `this` or
//! `super` is another static in each body.
//!
//! So each body binds such an argument, before the call, to a closure of a
//! name that the argument's place gives, one in every body:
//!
//! ```text
//! o.join(this.k(), "x")
//! Sequence { const #argument_<place> = () => A.k(); } o.join(#argument_<place>(), "x")
//! ```
//!
//! and the list calls it (`#argument_<place>()`): it says the same in every
//! body and means each body's own. A closure's making has no effect, and it
//! holds a local that is written by its cell, so the receiver, the other
//! arguments and this one run in the order written, and no more often. (An
//! `await` or a `yield`, which no closure could hold, does not lower.)
//!
//! No closures hold (I-1585): the arguments of a call one of which reads
//! `this` and a local that may hold a missing value, which no local of a
//! closure does (`missing_reads`), or a stored read that may find none
//! (`this.F`, `stored_reads`); of calls nested past [`NESTED_CALLS`] or
//! near the tree's height; and of a member of more than
//! [`CALLS_OF_A_MEMBER`] calls. A program that has such a call is lowered
//! again with nothing shared, the last body's list in every body as before
//! INT-132; or, where it uses a static that a class inherits from a
//! built-in's constructor, which did not lower before, with the call refused
//! ([`Rule`], D-1253).
//!
//! A call of a function or a static by its name passes the bound arguments,
//! and needs none of this: a copy keeps no list for it
//! ([`Lowerer::forget_copied_list`]).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use rustc_hash::FxHashMap;
use submilli_front_end::typed_ast::{ClosureBody, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, GenericParameters, Ident, StmtId, Type};

use super::script::{Lowerer, Step};
use crate::ast::Ast;
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

/// The construct of the refusal of a call by [`Rule::Refused`].
const UNHELD_ARGUMENTS: &str = "a call, in a static method that subclasses inherit, whose arguments read `this` and a value that may be missing (bind the part that reads `this` to a `const` before it),";

/// The role of the closure that holds an argument, `#argument_<place>`.
const ARGUMENT: &str = "argument";

/// The most calls in one another whose arguments are bound so: each binds its
/// own a few levels deeper, of the few a tree may have
/// (`MAX_TYPED_HEIGHT`).
const NESTED_CALLS: usize = 32;

/// The levels the closures of [`NESTED_CALLS`] calls in one another take.
const CLOSURE_LEVELS: u32 = 96;

/// The most levels of the tree that a level of the source is taken to give,
/// where the height of a call is asked before it is lowered.
const LEVELS_OF_A_NODE: u32 = 4;

/// The most calls of a static member whose arguments are bound so: each
/// closure is a local, of the many a function of the back end may have.
const CALLS_OF_A_MEMBER: usize = 2048;

/// How the bodies of a copied static member share the list of a call's
/// written arguments, of a whole program (D-1253).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Rule {
    /// The first body's list stays, which calls the closures each body binds.
    #[default]
    Closures,
    /// The last body's list stays and no closure is bound: of a program that
    /// has a call whose arguments no closures hold.
    LastBody,
    /// As [`Rule::Closures`], a call whose arguments no closures hold
    /// refused: of a program that also uses a static that a class inherits
    /// from a built-in's constructor.
    Refused,
}

/// What the walk knows of the arguments the bodies of copied static members
/// share.
#[derive(Default)]
pub(super) struct Sharing {
    rule: Rule,
    /// The closures of the arguments of the calls the walk is in.
    closures: FxHashMap<Node, SharedArgument>,
    /// Whether the walk met a call whose arguments no closures hold.
    met_unheld: bool,
    /// Whether it met a static that a class inherits from a built-in's
    /// constructor (`host_statics`).
    met_host_static: bool,
    /// Whether each static member asked about has more calls than
    /// [`CALLS_OF_A_MEMBER`].
    large: FxHashMap<Node, bool>,
}

impl Sharing {
    /// The sharing of a program by `rule`.
    pub(super) fn of(rule: Rule) -> Self {
        Sharing {
            rule,
            ..Sharing::default()
        }
    }

    /// Whether the last body's list stays.
    pub(super) fn keeps_the_last(&self) -> bool {
        self.rule == Rule::LastBody
    }

    /// Notes a static that a class inherits from a built-in's constructor.
    pub(super) fn note_host_static(&mut self) {
        self.met_host_static = true;
    }

    /// The rule by which the program is lowered again after its walk by
    /// [`Rule::Closures`] met a call whose arguments no closures hold: a list
    /// that is one body's beside the lists all share would mean that body's
    /// `this` where another runs.
    pub(super) fn lowered_again_by(&self) -> Option<Rule> {
        if self.rule != Rule::Closures || !self.met_unheld {
            return None;
        }
        Some(if self.met_host_static {
            Rule::Refused
        } else {
            Rule::LastBody
        })
    }
}

/// The closure an argument is bound to.
pub(super) struct SharedArgument {
    /// The closure's name.
    name: Ident,
    /// The type of the argument's value.
    ty: Type,
}

impl SharedArgument {
    /// The closure's type.
    fn closure_type(&self) -> Type {
        Type::Function {
            generics: GenericParameters::default(),
            params: Vec::new(),
            optional: 0,
            ret: Box::new(self.ty.clone()),
            predicate: None,
            has_rest: false,
        }
    }
}

/// The nodes of the expression `node` outside the body of any function in
/// it.
fn nodes_in(ast: &Ast, node: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        found.push(node);
        if crate::ast::is_function_like(ast, node) {
            continue;
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    found
}

/// Whether more than [`NESTED_CALLS`] calls are in one another in `node`, or
/// it nests so deep that their closures could pass the height a tree may
/// have, of which it has `levels` left.
fn nests_too_deep(ast: &Ast, node: Node, levels: u32) -> bool {
    let most = levels.saturating_sub(CLOSURE_LEVELS) / LEVELS_OF_A_NODE;
    let mut pending = vec![(node, 0usize, 0u32)];
    while let Some((node, around, depth)) = pending.pop() {
        let calls = match node.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => around.saturating_add(1),
            _ => around,
        };
        if calls > NESTED_CALLS || depth > most {
            return true;
        }
        node.for_each_child(ast, |child| {
            pending.push((child, calls, depth.saturating_add(1)));
            false
        });
    }
    false
}

/// Whether the function `member` has more calls than [`CALLS_OF_A_MEMBER`].
fn has_many_calls(ast: &Ast, member: Node) -> bool {
    let mut calls = 0usize;
    let mut pending = vec![member];
    while let Some(node) = pending.pop() {
        if matches!(
            node.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            calls = calls.saturating_add(1);
            if calls > CALLS_OF_A_MEMBER {
                return true;
            }
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    false
}

/// The operand of the written argument `argument`, out of its spread and its
/// parentheses.
fn operand(ast: &Ast, argument: Node) -> Node {
    let argument = match argument.kind(ast) {
        SyntaxKind::SpreadElement => argument.expression(ast),
        _ => argument,
    };
    super::expressions::skip_parentheses(ast, argument)
}

/// What the lowering of a call gives.
type Lowered = Step<(TypedExprKind, Type)>;

/// How a call is lowered below its closures.
///
/// (No function pointer: a function whose address is taken makes no tail
/// call, and the frame of every call in another would stay.)
#[derive(Clone, Copy)]
pub(super) enum Route {
    /// A call ([`Lowerer::lower_call`]).
    Call,
    /// A `new` ([`Lowerer::lower_new`]).
    New,
}

impl Lowerer<'_, '_> {
    /// The call `node` lowered by `route`, below the closures of the
    /// arguments its copies share with it (see the module documentation);
    /// `route`'s alone where it has none.
    ///
    /// (Every call in another takes this frame, so what only a copied static
    /// member needs is in frames of its own, which no compiler puts here.)
    pub(super) fn sharing_arguments(&mut self, node: Node, route: Route) -> Lowered {
        if self.sharing.keeps_the_last() || self.copied_declarations.is_empty() {
            return self.lower_routed(node, route);
        }
        let shared = self.arguments_held(node)?;
        if shared.is_empty() {
            return self.lower_routed(node, route);
        }
        self.lower_below_closures(node, shared, route)
    }

    /// The call `node` by `route`, below what holds its arguments.
    fn lower_routed(&mut self, node: Node, route: Route) -> Lowered {
        match route {
            Route::Call => self.lower_call_itself(node),
            Route::New => self.lower_new(node),
        }
    }

    /// The arguments of the call `node` that closures are to hold: none
    /// outside a static member that has copies, nor where they cannot.
    #[inline(never)]
    fn arguments_held(&mut self, node: Node) -> Step<Vec<Node>> {
        let member = crate::ast::get_this_container(self.ast, node, false, false);
        if !self.copied_declarations.contains(&member) {
            return Ok(Vec::new());
        }
        let shared = self.arguments_to_share(node);
        if shared.is_empty() || !self.may_not_be_held(node, member, &shared) {
            return Ok(shared);
        }
        if self.sharing.rule == Rule::Refused {
            return Err(self.refuse(node, UNHELD_ARGUMENTS));
        }
        // (The program is lowered again: `lowered_again_by`.)
        self.sharing.met_unheld = true;
        Ok(Vec::new())
    }

    /// The call `node` lowered by `route` below the closures of its arguments
    /// `shared`.
    #[inline(never)]
    fn lower_below_closures(&mut self, node: Node, shared: Vec<Node>, route: Route) -> Lowered {
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.sharing_in(node, &shared, route);
        self.leave();
        for argument in shared {
            self.sharing.closures.remove(&argument);
        }
        let (stmts, (kind, ty)) = built?;
        let result = self.push_expr(kind, span, ty.clone())?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The closures of the arguments `shared` and `route`'s call `node`, at the
    /// closures' level.
    fn sharing_in(
        &mut self,
        node: Node,
        shared: &[Node],
        route: Route,
    ) -> Step<(Vec<StmtId>, (TypedExprKind, Type))> {
        let mut stmts = Vec::with_capacity(shared.len());
        for &argument in shared {
            let (stmt, bound) = self.bind_shared_argument(argument)?;
            stmts.push(stmt);
            self.sharing.closures.insert(argument, bound);
        }
        Ok((stmts, self.lower_routed(node, route)?))
    }

    /// The arguments of the call `node` (a spread's operand) that read the
    /// `this` or `super` of a static member that has copies, where the tree
    /// keeps a list of them that the back end may evaluate.
    fn arguments_to_share(&mut self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let shared: Vec<Node> = self
            .written_arguments(node)
            .into_iter()
            .map(|argument| operand(ast, argument))
            .filter(|&argument| crate::class_rules::reads_own_this(ast, argument))
            .collect();
        if shared.is_empty()
            // (Held already: the call of a member through a cast, lowered
            // below its own.)
            || shared
                .iter()
                .any(|argument| self.sharing.closures.contains_key(argument))
            || !self.leaves_a_list(node)
            || self.is_called_by_name(node)
        {
            return Vec::new();
        }
        shared
    }

    /// The written arguments of the call `node`.
    fn written_arguments(&self, node: Node) -> Vec<Node> {
        self.call_arguments(node)
            .into_iter()
            .filter_map(super::templates::Argument::written)
            .collect()
    }

    /// Whether closures cannot hold the arguments `shared` of the call
    /// `node` in the static member `member`, or its tree would be too deep
    /// or the member's locals too many. A local that may hold a read
    /// that found no value (row `missing-value`) holds none where a closure
    /// reads it: the declaration would throw. And a stored read that may find
    /// none (row `missing-read-storage`, `this.F`) is decided by the place it
    /// goes to, the parameter's, which a closure's result is not.
    fn may_not_be_held(&mut self, node: Node, member: Node, shared: &[Node]) -> bool {
        let ast = self.ast;
        if self.sharing.closures.is_empty() {
            let large = *self
                .sharing
                .large
                .entry(member)
                .or_insert_with(|| has_many_calls(ast, member));
            let levels = super::script::MAX_TYPED_HEIGHT.saturating_sub(self.level());
            if large || nests_too_deep(ast, node, levels) {
                return true;
            }
        }
        shared
            .iter()
            .flat_map(|&argument| nodes_in(ast, argument))
            .any(|part| {
                self.stored_reads.checked.contains(&part)
                    || part.kind(ast) == SyntaxKind::Identifier && self.may_hold_missing_read(part)
            })
    }

    /// Whether the call `node` leaves a parameter out, packs a rest parameter
    /// or spreads: the tree keeps a list of its written arguments.
    fn leaves_a_list(&mut self, node: Node) -> bool {
        let Some(signature) = self.resolved_signature(node) else {
            return false;
        };
        let written = self.written_arguments(node);
        !written.is_empty()
            && (written.len() < self.checker.sig(signature).parameters.len()
                || self.checker.has_effective_rest_parameter(signature)
                || written
                    .iter()
                    .any(|argument| argument.kind(self.ast) == SyntaxKind::SpreadElement))
    }

    /// Whether the call `node` is of a function, a constructor or a static by
    /// its name, a built-in's too: the back end passes it the bound arguments.
    fn is_called_by_name(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let declaration = self
            .resolved_signature(node)
            .map(|signature| self.checker.sig(signature).declaration);
        let Some(declaration) = declaration.filter(|declaration| !declaration.is_nil()) else {
            return false;
        };
        match declaration.kind(ast) {
            SyntaxKind::FunctionDeclaration | SyntaxKind::Constructor => true,
            SyntaxKind::MethodDeclaration => declaration
                .modifier_flags(ast)
                .intersects(ModifierFlags::STATIC),
            SyntaxKind::MethodSignature => {
                let symbol = self
                    .expression_facts(self.callee_of(node))
                    .and_then(|facts| facts.symbol);
                !crate::ast::is_optional_chain(ast, node)
                    && symbol
                        .and_then(|symbol| self.interface_member(symbol))
                        .is_some_and(|member| {
                            super::members::PropertyRead::of(member.owner)
                                == Some(super::members::PropertyRead::Constant)
                        })
            }
            _ => false,
        }
    }

    /// The closure of the argument `node`, declared at the current level: the
    /// closure a level below the declaration, its body two.
    fn bind_shared_argument(&mut self, node: Node) -> Step<(StmtId, SharedArgument)> {
        let span = self.span(node)?;
        let (body, ty) = self.below(node, 2, |lowerer| lowerer.lower_expression(node))?;
        let argument = SharedArgument {
            name: Ident {
                name: format!("#{ARGUMENT}_{}_{}", span.start, span.end),
                span,
            },
            ty,
        };
        let closure = TypedExprKind::Closure {
            generics: GenericParameters::default(),
            runtime_generics: self.enclosing_type_parameters(),
            params: Vec::new(),
            return_type: argument.ty.clone(),
            body: ClosureBody::Expr(body),
            captured: Vec::new(),
        };
        let closure = self.push_expr(closure, span, argument.closure_type())?;
        let stmt = self.push_stmt(
            TypedStmtKind::Const {
                name: argument.name.clone(),
                ty: argument.closure_type(),
                value: closure,
                doc: None,
            },
            span,
        )?;
        Ok((stmt, argument))
    }

    /// The value of the expression `node` (out of its parentheses) where a
    /// closure holds it: the closure's call, at the current level, its read a
    /// level below.
    ///
    /// (Every expression in another asks for it, so it has a frame of its own.)
    #[inline(never)]
    pub(super) fn shared_argument_read(&mut self, node: Node) -> Option<Step<(ExprId, Type)>> {
        let argument = self.sharing.closures.get(&node)?;
        let read = TypedExprKind::LocalRef {
            ident: argument.name.clone(),
            boxed: false,
        };
        let (closure_ty, ty) = (argument.closure_type(), argument.ty.clone());
        Some(self.span(node).and_then(|written| {
            // (At the argument's start: a call of no argument evaluates the
            // list its span has, which is another call's where the argument is
            // one.)
            let span = submilli_front_end::Span {
                end: written.start,
                ..written
            };
            let callee =
                self.below(node, 2, |lowerer| lowerer.push_expr(read, span, closure_ty))?;
            let call = TypedExprKind::CallClosure {
                callee,
                receiver: None,
                args: Vec::new(),
                type_args: Vec::new(),
            };
            let call = self.below(node, 1, |lowerer| lowerer.push_expr(call, span, ty.clone()))?;
            Ok((call, ty))
        }))
    }

    /// Whether every argument of the call `node` that reads the `this` or
    /// `super` of the member it is in is held by a closure.
    pub(super) fn arguments_say_the_same(&self, node: Node) -> bool {
        let ast = self.ast;
        self.written_arguments(node).into_iter().all(|argument| {
            let argument = operand(ast, argument);
            self.sharing.closures.contains_key(&argument)
                || !crate::class_rules::reads_own_this(ast, argument)
        })
    }

    /// Takes back the list of written arguments that the walk since `mark`
    /// kept for the call `node`, in a copy of a static member, of a function
    /// or a static by its name: the back end passes it the bound arguments,
    /// and evaluates none of the list, which in a copy would only stand in the
    /// member's own body, whose span it has, for the names a closure captures
    /// (D-1252). Not where it binds none, `args`: the back end evaluates the
    /// list of a call of no parameter. Nor where no body before kept a list:
    /// only this one's call packs a rest parameter then (a `new this(…)` of a
    /// subclass's constructor), by which list the validator knows its array.
    pub(super) fn forget_copied_list(
        &mut self,
        node: Node,
        mark: usize,
        args: &[ExprId],
    ) -> Step<()> {
        if self.sharing.keeps_the_last() || !self.in_static_copy() || args.is_empty() {
            return Ok(());
        }
        let span = self.span(node)?;
        if matches!(self.authored_arguments_before(mark, span), Some(Some(_))) {
            self.drop_authored_arguments_since(mark, span);
        }
        Ok(())
    }
}
