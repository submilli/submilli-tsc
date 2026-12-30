//! What is done with an object that a guard reads (PRF-301, D-1738): each use of it, of a name that
//! holds it, and of what holds it, up to where nothing keeps it; none where a function of the
//! guard's caller, or one that nothing tells, may get it.
//!
//! What it does not own: where an object is made, and what one is made of (`reach`).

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

use super::bounds::{GIVES_ONE, method_of};
use super::reach::{Came, Mode, Walk, into_call, out_of_call};
use super::search::given_back;
use super::through::{NEW_COPIES, SAME};
use crate::ast::{
    get_containing_function, is_access_expression, is_assignment_target, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::write_of;
use crate::predicate_rules::writers::RETURNS_ITSELF;
use crate::prelude::{Node, SignatureKind, SymbolId, SyntaxKind};

/// The methods of a list, a `Map` or a `Set` that put what they are given in it.
const PUTS: &[&str] = &["add", "fill", "push", "set", "splice", "unshift"];

/// Those that take an element from a list.
const TAKES: &[&str] = &["pop", "shift", "splice"];

/// Those that give nothing of a list but by their callback.
const BY_CALLBACK: &[&str] = &["flatMap", "map", "reduce", "reduceRight"];

/// Those that keep nothing that they are given.
const ASKS: &[&str] = &["delete", "has", "includes", "indexOf", "lastIndexOf"];

impl Rules<'_, '_, '_> {
    /// Adds to `walk` what is done with the value that `node` gives; none where it is given away.
    pub(super) fn follow(
        &mut self,
        node: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        if self.holds_nothing(node) {
            return Some(());
        }
        (!self.may_be_function_with_members(node)).then_some(())?;
        let mode = self.mode_there(node, mode);
        let around = node.parent(ast);
        let holder = mode.of_holder();
        let holds = mode != Mode::Itself;
        match around.kind(ast) {
            SyntaxKind::AsExpression
            | SyntaxKind::AwaitExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression => {
                // (`o as never`, which says nothing of what goes on.)
                (!self.holds_nothing(around)).then_some(())?;
                walk.flow(ast, around, mode, came);
            }
            // (Nothing keeps it.)
            SyntaxKind::CaseClause
            | SyntaxKind::DeleteExpression
            | SyntaxKind::DoStatement
            | SyntaxKind::ExpressionStatement
            | SyntaxKind::ForInStatement
            | SyntaxKind::ForStatement
            | SyntaxKind::IfStatement
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::SwitchStatement
            | SyntaxKind::TemplateSpan
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::TypeQuery
            | SyntaxKind::TypeReference
            | SyntaxKind::VoidExpression
            | SyntaxKind::WhileStatement => {}
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                if around.expression(ast) == node {
                    self.follow_access(around, mode, came, walk)?;
                }
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                (around.expression(ast) != node).then_some(())?;
                self.follow_argument(around, node, mode, came, walk)?;
            }
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => {
                let into = around.parent(ast);
                if holds {
                    let is_literal = matches!(
                        into.kind(ast),
                        SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
                    );
                    if is_literal {
                        walk.flow(ast, into, mode, came);
                    } else {
                        self.follow_argument(into, around, mode, came, walk)?;
                    }
                }
            }
            SyntaxKind::ArrayLiteralExpression => walk.flow(ast, around, holder, came),
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                let into = around.parent(ast);
                (!is_assignment_target(ast, into)).then_some(())?;
                walk.flow(ast, into, holder, came);
            }
            SyntaxKind::VariableDeclaration => {
                self.follow_into(around.name(ast), mode, came, walk)?;
            }
            // (A default.)
            SyntaxKind::BindingElement | SyntaxKind::Parameter => {
                self.follow_into(around.name(ast), mode, came, walk)?;
            }
            SyntaxKind::PropertyDeclaration => match out_of_call(came, around) {
                Some((made, before)) => walk.flow(ast, made, holder, &before),
                None => walk.slot(self.slot_declared(around)?, mode),
            },
            SyntaxKind::BinaryExpression => self.follow_operand(around, node, mode, came, walk)?,
            SyntaxKind::ConditionalExpression => {
                if around.condition(ast) != node {
                    walk.flow(ast, around, mode, came);
                }
            }
            SyntaxKind::ForOfStatement => {
                if holds {
                    // (A `Map` gives pairs that hold it.)
                    let mode = if self.is_array_value(node) {
                        mode.of_read()
                    } else {
                        mode
                    };
                    let list = around.initializer(ast);
                    (list.kind(ast) == SyntaxKind::VariableDeclarationList).then_some(())?;
                    for declaration in list.declarations(ast).nodes(ast).iter() {
                        self.follow_into(declaration.name(ast), mode, came, walk)?;
                    }
                }
            }
            SyntaxKind::ArrowFunction => self.follow_return(around, mode, came, walk)?,
            SyntaxKind::ReturnStatement => {
                let function = get_containing_function(ast, around);
                self.follow_return(function, mode, came, walk)?;
            }
            _ => return None,
        }
        Some(())
    }

    /// Adds to `walk` what is done with what the name or the pattern `name` is given.
    fn follow_into(&mut self, name: Node, mode: Mode, came: &Came, walk: &mut Walk) -> Option<()> {
        let ast = self.ast;
        // (`[, x]`.)
        if name.is_nil() {
            return Some(());
        }
        if name.kind(ast) == SyntaxKind::Identifier {
            let symbol = name.parent(ast).symbol(ast);
            (symbol != SymbolId::NIL).then_some(())?;
            walk.name(symbol, mode, came);
            return Some(());
        }
        // (A pattern takes what it holds.)
        for part in name.elements(ast).iter() {
            if part.kind(ast) == SyntaxKind::BindingElement {
                // (A getter may give the object itself.)
                (!self.is_part_of_accessor(part)).then_some(())?;
                if mode != Mode::Itself {
                    // (A rest is a copy of what is left.)
                    let is_rest = part.dot_dot_dot_token(ast).is_some();
                    let mode = if is_rest { mode } else { mode.of_read() };
                    self.follow_into(part.name(ast), mode, came, walk)?;
                }
            }
        }
        Some(())
    }

    /// Adds to `walk` what is done with what the name `symbol` holds.
    pub(super) fn follow_name(
        &mut self,
        symbol: SymbolId,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some().then_some(())?;
        // (Another call of the function that it is declared around reads it too.)
        let came = &super::reach::around(ast, came, declaration);
        walk.is_shared |= get_containing_function(ast, declaration).is_nil();
        for used in self.uses_told(symbol, declaration)? {
            let around = used.parent(ast);
            (around.kind(ast) != SyntaxKind::ExportSpecifier).then_some(())?;
            let is_made =
                around.kind(ast) == SyntaxKind::NewExpression && around.expression(ast) == used;
            if !is_assignment_target(ast, used) && !is_made {
                walk.flow(ast, used, mode, came);
            }
        }
        Some(())
    }

    /// [`Self::follow`], of what the access `read` is of.
    fn follow_access(
        &mut self,
        read: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        let mut whole = read;
        while matches!(
            whole.parent(ast).kind(ast),
            SyntaxKind::NonNullExpression | SyntaxKind::ParenthesizedExpression
        ) {
            whole = whole.parent(ast);
        }
        let around = whole.parent(ast);
        // (It may give, or be given, the object itself.)
        (!self.is_of_accessor(read)).then_some(())?;
        if around.kind(ast) == SyntaxKind::CallExpression && around.expression(ast) == whole {
            return self.follow_method(around, read, mode, came, walk);
        }
        if is_assignment_target(ast, read) {
            if is_length(self.ast, read) {
                walk.takes.push(read);
            }
            if mode == Mode::Deep && !self.holds_nothing(read) {
                let write = write_of(ast, read)?;
                (write.kind(ast) == SyntaxKind::BinaryExpression).then_some(())?;
                walk.value(ast, write.right(ast), mode, came);
            }
        } else if mode != Mode::Itself {
            walk.flow(ast, read, mode.of_read(), came);
        }
        Some(())
    }

    /// [`Self::follow`], of what the method `callee` that `call` calls is of.
    fn follow_method(
        &mut self,
        call: Node,
        callee: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        if !self.is_builtin_member(callee) {
            for function in self.functions_followed(callee)? {
                let within = into_call(came, function, call);
                for &used in self.uses_of_this(function)?.iter() {
                    walk.flow(ast, used, mode, &within);
                }
            }
            return Some(());
        }
        (callee.kind(ast) == SyntaxKind::PropertyAccessExpression).then_some(())?;
        let method = callee.name(ast).text(ast);
        let holds = mode != Mode::Itself;
        if TAKES.contains(&method) {
            walk.takes.push(call);
        }
        let gives_one = GIVES_ONE.contains(&method) || method == "get";
        let gives_held = gives_one
            || NEW_COPIES.contains(&method)
            || SAME.contains(&method)
            || matches!(method, "entries" | "flat" | "toArray");
        if RETURNS_ITSELF.contains(&method) || gives_held && holds {
            let given = match method {
                _ if gives_one => mode.of_read(),
                // (Pairs that hold it.)
                "entries" => mode.of_holder(),
                _ => mode,
            };
            walk.flow(ast, call, given, came);
        } else if !gives_held && method != "keys" && !BY_CALLBACK.contains(&method) {
            self.holds_nothing(call).then_some(())?;
        }
        let arguments = call.arguments(ast).iter();
        for argument in arguments {
            if self.may_be_called(argument) {
                self.follow_callback(argument, method, mode, came, walk)?;
            } else if PUTS.contains(&method) && mode == Mode::Deep && !self.holds_nothing(argument)
            {
                (argument.kind(ast) != SyntaxKind::SpreadElement).then_some(())?;
                walk.value(ast, argument, mode, came);
            }
        }
        Some(())
    }

    /// Adds to `walk` what the function `by`, given to `method` of a list, does with that: it is
    /// given each element, and the list.
    fn follow_callback(
        &mut self,
        by: Node,
        method: &str,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        let is_reduce = matches!(method, "reduce" | "reduceRight");
        let Some(functions) = self.functions_given(by) else {
            let given = if is_reduce { 3 } else { 2 };
            return (mode == Mode::Itself && self.takes_at_most(by, given)).then_some(());
        };
        for function in functions {
            for (at, parameter) in function.parameters(ast).iter().enumerate() {
                let is_list = at >= 2;
                let is_rest = parameter.dot_dot_dot_token(ast).is_some();
                if is_rest {
                    self.follow_into(parameter.name(ast), mode.of_holder(), came, walk)?;
                } else if is_list {
                    self.follow_into(parameter.name(ast), mode, came, walk)?;
                } else if mode != Mode::Itself {
                    self.follow_into(parameter.name(ast), mode.of_read(), came, walk)?;
                }
            }
        }
        Some(())
    }

    /// Whether the function that `by` gives takes `most` arguments at most.
    pub(super) fn takes_at_most(&mut self, by: Node, most: usize) -> bool {
        self.type_of(by).is_some_and(|ty| {
            let signatures = self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .to_vec();
            !signatures.is_empty()
                && signatures.into_iter().all(|signature| {
                    let signature = self.checker.sig(signature);
                    signature.parameters.len() <= most && !signature.has_rest_parameter()
                })
        })
    }

    /// [`Self::follow`], of the argument `argument` (or what is spread as it) of `call`.
    fn follow_argument(
        &mut self,
        call: Node,
        argument: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        let arguments = call.arguments(ast);
        let place = arguments.iter().position(|one| one == argument)?;
        let is_told = arguments
            .iter()
            .take(place.saturating_add(1))
            .all(|one| one.kind(ast) != SyntaxKind::SpreadElement);
        let callee = skip_parentheses(ast, call.expression(ast));
        let is_new = call.kind(ast) == SyntaxKind::NewExpression;
        if !is_new && self.is_builtin_member(callee) {
            return self.follow_builtin_argument(
                (call, callee),
                (argument, place),
                mode,
                came,
                walk,
            );
        }
        is_told.then_some(())?;
        let functions = if is_new {
            let Some(class) = self.class_named(callee)? else {
                self.is_collection(call).then_some(())?;
                if mode != Mode::Itself {
                    walk.flow(ast, call, mode, came);
                }
                return Some(());
            };
            vec![self.constructor_run(class)?]
        } else if matches!(
            callee.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) {
            vec![callee]
        } else {
            self.functions_followed(callee)?
        };
        for function in functions {
            let within = into_call(came, function, call);
            for (at, parameter) in function.parameters(ast).iter().enumerate() {
                if parameter.dot_dot_dot_token(ast).is_some() && at <= place {
                    self.follow_into(parameter.name(ast), mode.of_holder(), &within, walk)?;
                } else if at == place {
                    self.follow_into(parameter.name(ast), mode, &within, walk)?;
                    if crate::ast::is_parameter_property_declaration(ast, parameter, function) {
                        walk.flow(ast, call, mode.of_holder(), came);
                    }
                }
            }
        }
        Some(())
    }

    /// The constructor that a `new` of `class` runs, its own or that of a base.
    fn constructor_run(&mut self, class: Node) -> Option<Node> {
        let ast = self.ast;
        let mut class = class;
        for _ in 0..super::search::NESTED {
            let own = class.members(ast).iter().find(|member| {
                member.kind(ast) == SyntaxKind::Constructor && member.body(ast).is_some()
            });
            if own.is_some() {
                return own;
            }
            class = self.base_of(class)?;
        }
        None
    }

    /// [`Self::follow_argument`], of a method of the prelude's.
    fn follow_builtin_argument(
        &mut self,
        (call, callee): (Node, Node),
        (argument, place): (Node, usize),
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        (callee.kind(ast) == SyntaxKind::PropertyAccessExpression).then_some(())?;
        let of = callee.expression(ast);
        let method = callee.name(ast).text(ast);
        let is_spread = argument.kind(ast) == SyntaxKind::SpreadElement;
        let holds = mode != Mode::Itself;
        if !self.is_global(skip_parentheses(ast, of)) {
            if PUTS.contains(&method) {
                walk.value(ast, of, mode.of_holder(), came);
            } else if matches!(method, "toSpliced" | "with") || method == "concat" && holds {
                walk.flow(ast, call, mode.of_holder(), came);
            } else {
                let is_kept_out =
                    ASKS.contains(&method) || method == "concat" && self.is_array_value(argument);
                is_kept_out.then_some(())?;
            }
            return Some(());
        }
        match method {
            "assign" => {
                (!is_spread && !self.implicit().has_setters()).then_some(())?;
                if place == 0 {
                    walk.flow(ast, call, mode, came);
                    for source in call.arguments(ast).iter().skip(1) {
                        walk.is_hiding |= self.may_copy_untold(source, argument, &[]);
                        walk.copied.push(source);
                        if mode == Mode::Deep {
                            (source.kind(ast) != SyntaxKind::SpreadElement).then_some(())?;
                            walk.value(ast, source, mode, came);
                        }
                    }
                } else if holds {
                    let into = call.arguments(ast).first()?;
                    // (A function holds it then, whose type says nothing of that.)
                    (!self.holds_nothing(into)).then_some(())?;
                    walk.value(ast, into, mode, came);
                }
            }
            "of" => walk.flow(ast, call, mode.of_holder(), came),
            "entries" | "from" | "fromEntries" | "values" => {
                let by = call.arguments(ast).iter().nth(1);
                let given = if method == "entries" {
                    mode.of_holder()
                } else {
                    mode
                };
                match by {
                    Some(by) if holds => self.follow_callback(by, method, mode, came, walk)?,
                    None if holds => walk.flow(ast, call, given, came),
                    _ => {}
                }
            }
            _ => {
                // (What gives nothing, and is given no function, keeps nothing.)
                let is_run = call
                    .arguments(ast)
                    .iter()
                    .any(|argument| self.may_be_called(argument));
                (!is_run && (method == "keys" || self.holds_nothing(call))).then_some(())?;
            }
        }
        Some(())
    }

    /// [`Self::follow`], of an operand of the operator `around`.
    fn follow_operand(
        &mut self,
        around: Node,
        node: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        let is_left = around.left(ast) == node;
        match around.operator_token(ast).kind(ast) {
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => {
                if !is_left {
                    walk.flow(ast, around, mode, came);
                }
            }
            SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                walk.flow(ast, around, mode, came);
            }
            SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::EqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => {
                if is_left {
                    return Some(());
                }
                walk.flow(ast, around, mode, came);
                let target = super::past_casts(ast, around.left(ast));
                if target.kind(ast) == SyntaxKind::Identifier {
                    let symbol = self.symbol_named(target)?;
                    walk.name(symbol, mode, came);
                } else if is_access_expression(ast, target) {
                    // (A function's type may say nothing of what it holds.)
                    let of = target.expression(ast);
                    (!self.is_of_accessor(target) && !self.holds_nothing(of)).then_some(())?;
                    match self.slot_read(target) {
                        Some(member) => walk.slot(member, mode),
                        None => {
                            walk.value(ast, target.expression(ast), mode.of_holder(), came);
                        }
                    }
                } else {
                    (mode == Mode::Itself && !self.may_be_accessor(None)).then_some(())?;
                }
            }
            // (An operator makes a number, a text or a condition of it.)
            _ => {}
        }
        Some(())
    }

    /// `member`, where only its class may write it.
    fn slot_declared(&self, member: Node) -> Option<Node> {
        let ast = self.ast;
        let is_private = member.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
            || crate::ast::has_syntactic_modifier(
                ast,
                member,
                crate::prelude::ModifierFlags::PRIVATE,
            );
        is_private.then_some(member)
    }

    /// Adds to `walk` what is done with what `function` gives back: by the call that the walk came
    /// to it by, by the method that it is given to, or by each call of it.
    fn follow_return(
        &mut self,
        function: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        function.is_some().then_some(())?;
        if let Some((call, before)) = out_of_call(came, function) {
            // (An accessor, or a method that no call shows, gives it where the object goes.)
            walk.flow(ast, call, mode, &before);
            return Some(());
        }
        if let Some(call) = self.call_in_place(function) {
            let is_called = skip_parentheses(ast, call.expression(ast)) == function;
            let method = method_of(ast, call).filter(|_| !is_called);
            match method {
                None => walk.flow(ast, call, mode, came),
                Some("from" | "map") => walk.flow(ast, call, mode.of_holder(), came),
                Some("flatMap") => {
                    let is_list = given_back(ast, function)
                        .into_iter()
                        .all(|value| self.is_array_value(value));
                    if mode != Mode::Itself || !is_list {
                        walk.flow(ast, call, mode.of_holder(), came);
                    }
                }
                Some("reduce" | "reduceRight") => {
                    walk.flow(ast, call, mode, came);
                    if let Some(first) = function.parameters(ast).first() {
                        self.follow_into(first.name(ast), mode, came, walk)?;
                    }
                }
                Some(_) => {}
            }
            return Some(());
        }
        for &call in self.calls_or_none_of(function)?.iter() {
            walk.flow(ast, call, mode, came);
        }
        Some(())
    }
}

/// Whether the access `node` is of a list's `length`.
fn is_length(ast: &crate::ast::Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::PropertyAccessExpression && node.name(ast).text(ast) == "length"
}
