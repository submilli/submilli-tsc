//! The values that may be of another type than TypeScript gives them
//! (PRF-034, D-1021).
//!
//! TypeScript keeps a narrowing past code that may write the place again
//! (rows `narrowing-across-calls`, `path-narrowing-across-calls`), and
//! takes a field declared `x!: T` as assigned (row
//! `definite-assignment-field`). The back end reads such a place again
//! where it is used and follows the value it finds, itself or stored,
//! passed or returned: an operator on it is JavaScript's, and a use that
//! needs the type tests it. What the *lowering* decides by the static type
//! it must therefore hold to: where it converts one operand as the other's
//! type has it (`text + 1`, the `1` by ToString), adds the one of an
//! update, or joins two substitutions of a template, the value is first
//! held to its type, or converted as JavaScript converts it. An operand of
//! `+` that the lowering converts by ToString is held to the primitives,
//! since JavaScript asks an object there for its `valueOf`.
//!
//! A value is held by a `Cast` with no check of the tree's, to what
//! TypeScript says the value is: the back end emits none where the value
//! cannot have changed, and tests it, throwing a `TypeError`, where it may
//! have.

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

use submilli_front_end::narrowing::BindingId;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{BinOp, ExprId, Type, UnOp};

use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step};
use crate::prelude::{Ast, ContextFlags, Node, SymbolFlags, SyntaxKind, TypeFlags, TypeId};

/// What a part of an asked expression takes while it is asked of: its place among
/// those of its value, which a list that grows has twice.
const BYTES_PER_PART: usize = std::mem::size_of::<Node>() * 2;

/// What is asked of the value of an expression (`Lowerer::asks`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Question {
    /// Whether it may be of another type than TypeScript's: a narrowed read
    /// of a place other code may have written since the test (a property
    /// path, a global, a static, or a local a closure reads and some code
    /// assigns), a read of a field declared `x!: T`, a member of such a
    /// value, or a [`Question::LeftOut`].
    Stale,
    /// Whether the back end follows it as a value of any type: a
    /// [`Question::Stale`] that comes through no cast of the lowering's.
    Followed,
    /// Whether it may be a right operand TypeScript leaves out, given where
    /// a read finds no value (`xs[0] ?? null`, typed as an element).
    LeftOut,
    /// Whether the expression's own form leaves open that it is another
    /// value than its type says (of a `true` or `false`, the other boolean):
    /// all but a value it makes itself, the name of a class or a function, and
    /// what passes such a value on (an operator, an assignment, a local
    /// nothing assigns after its initializer). A value narrowed when it was
    /// assigned, returned, passed or stored may have come any other way.
    Unsure,
    /// Whether an operand it may come through, whatever TypeScript's type of
    /// that leaves out, may be the `undefined` of a read that finds no value.
    NoValue,
}

impl Question {
    /// The questions a cast of the value changes the answer to
    /// (`Lowerer::hold_value`).
    const OF_A_CAST: [Self; 4] = [Self::Stale, Self::Followed, Self::LeftOut, Self::NoValue];
}

impl Lowerer<'_, '_> {
    /// Whether the value of the expression `node` may be of another type
    /// than TypeScript's ([`Question::Stale`]). It refuses nothing: a read of
    /// a type of no lowering is that read's own refusal.
    pub(super) fn may_be_stale(&mut self, node: Node) -> bool {
        self.asks(Question::Stale, node)
    }

    /// Whether the back end follows the value of the expression `node` as
    /// one of any type ([`Question::Followed`]).
    pub(super) fn is_followed(&mut self, node: Node) -> bool {
        self.asks(Question::Followed, node)
    }

    /// Whether `question` holds of the value of the expression `node`: of
    /// the expression itself, or of one whose value its own may be
    /// ([`Self::asked_parts`]). The answer of every expression the walk goes
    /// through is kept, so each is walked once in all for a question.
    fn asks(&mut self, question: Question, node: Node) -> bool {
        let root = skip_parentheses(self.ast, node);
        let mut pending = vec![root];
        let mut asked = FxHashSet::from_iter([root]);
        let mut parents: FxHashMap<Node, Vec<Node>> = FxHashMap::default();
        let mut found = Vec::new();
        let mut held = 0_usize;
        while let Some(node) = pending.pop() {
            if self.checker.out_of_work() {
                break;
            }
            self.narrowing.stale_steps = self.narrowing.stale_steps.saturating_add(1);
            let known = self.narrowing.answers.get(&(question, node)).copied();
            if known.unwrap_or_else(|| self.holds_itself(question, node)) {
                found.push(node);
            } else if known.is_none() {
                let parts = self.asked_parts(question, node);
                // (Each read of a variable has every value that is assigned to
                // it, anywhere in the file.)
                let bytes = parts.len().saturating_mul(BYTES_PER_PART);
                self.checker.spend(parts.len());
                self.checker.spend_memory(bytes);
                held = held.saturating_add(bytes);
                for part in parts {
                    let part = skip_parentheses(self.ast, part);
                    parents.entry(part).or_default().push(node);
                    if asked.insert(part) {
                        pending.push(part);
                    }
                }
            }
        }
        self.checker.free_memory(held);
        // Those that lead to one of which it holds; then the rest.
        let answers = &mut self.narrowing.answers;
        while let Some(node) = found.pop() {
            if asked.remove(&node) {
                answers.insert((question, node), true);
                self.narrowing.yeses.push((question, node));
                found.extend(parents.remove(&node).unwrap_or_default());
            }
        }
        let holds = !asked.contains(&root);
        answers.extend(asked.into_iter().map(|node| ((question, node), false)));
        holds
    }

    /// Records that nothing follows a value of the expression `node` past the
    /// cast written around it (`MissingFacts::held_values`). An answer kept
    /// before may be of a value that no longer comes through (a closure written
    /// before a local is lowered first, and asks about its initializer): where
    /// `node` had one, every such answer is forgotten. (One of none stays: a cast
    /// only takes from it.)
    pub(super) fn hold_value(&mut self, node: Node) {
        let node = skip_parentheses(self.ast, node);
        if !self.missing_facts.held_values.insert(node) {
            return;
        }
        let answers = &mut self.narrowing.answers;
        let is_answered = self.missing_facts.is_known_missing(node)
            || Question::OF_A_CAST
                .into_iter()
                .any(|question| answers.get(&(question, node)) == Some(&true));
        if is_answered {
            for answer in std::mem::take(&mut self.narrowing.yeses) {
                answers.remove(&answer);
            }
            self.missing_facts.forget_missing_values();
        }
    }

    /// Whether `question` holds of the expression `node` itself.
    fn holds_itself(&mut self, question: Question, node: Node) -> bool {
        let ast = self.ast;
        match (question, node.kind(ast)) {
            // (Tested, it gives what the test lets through.)
            (Question::Followed | Question::LeftOut, _)
                if self.missing_facts.held_values.contains(&node) =>
            {
                false
            }
            (Question::Stale | Question::Followed, SyntaxKind::Identifier) => {
                self.is_variable_stale(node)
            }
            (
                Question::Stale | Question::Followed,
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression,
            ) => self.is_narrowed_access(node) || self.is_assumed_assigned(node),
            (Question::Stale | Question::Followed, _) => {
                self.is_missing_path(node) || self.gives_any_type(node)
            }
            (Question::LeftOut, _) => self.is_missing_path(node),
            (Question::NoValue, _) => self.may_give_no_value(node),
            (Question::Unsure, SyntaxKind::Identifier) => {
                let symbol = self.symbol_at(node);
                let flags = self.checker.sym(symbol).flags;
                !self.is_undefined(node)
                    && !self.checker.is_class_symbol(symbol)
                    && !flags.intersects(SymbolFlags::FUNCTION)
                    && (self.checker.is_symbol_assigned(symbol)
                        || self.initial_value(node).is_none())
            }
            (Question::Unsure, SyntaxKind::PrefixUnaryExpression) => false,
            (Question::Unsure, kind) => {
                !super::conditions::makes_its_value(kind) && self.followed_parts(node).is_empty()
            }
        }
    }

    /// The expressions that decide `question` of `node` with it.
    fn asked_parts(&mut self, question: Question, node: Node) -> Vec<Node> {
        let ast = self.ast;
        match (question, node.kind(ast)) {
            // (A member of an object that may be another.)
            (
                Question::Stale | Question::Followed,
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression,
            ) => vec![node.expression(ast)],
            (Question::Unsure, SyntaxKind::PrefixUnaryExpression)
                if node.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                vec![node.operand(ast)]
            }
            (Question::NoValue, SyntaxKind::BinaryExpression) if is_value_operator(ast, node) => {
                vec![node.left(ast), node.right(ast)]
            }
            (Question::NoValue, SyntaxKind::Identifier) => {
                let symbol = self.symbol_at(node);
                let declaration = self.checker.sym(symbol).value_declaration;
                let assigned = if declaration.is_some() {
                    self.values_assigned_to(declaration)
                } else {
                    Vec::new()
                };
                self.initial_value(node)
                    .into_iter()
                    .chain(assigned)
                    .collect()
            }
            // (Nothing follows a value through a cast.)
            (Question::Followed | Question::LeftOut, _)
                if self.missing_facts.held_values.contains(&node) =>
            {
                Vec::new()
            }
            _ => self.followed_parts(node),
        }
    }

    /// The expressions whose value that of `node` may be, by TypeScript's
    /// type of it: the value an assignment stores, an operand of an operator (one folded away is in no tree,
    /// and one it leaves out is taken only where the left operand's value is
    /// of another type than its own), the value an assertion is of, the
    /// initializer of a local.
    fn followed_parts(&mut self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::Identifier => self.initial_value(node).into_iter().collect(),
            SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression => vec![node.expression(ast)],
            SyntaxKind::ConditionalExpression => vec![node.when_true(ast), node.when_false(ast)],
            SyntaxKind::BinaryExpression if is_value_operator(ast, node) => {
                let (left, right) = (node.left(ast), node.right(ast));
                if self.sole_left_operand(node).is_some() || self.is_left_out(right) {
                    vec![left]
                } else {
                    vec![left, right]
                }
            }
            SyntaxKind::BinaryExpression
                if matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::CommaToken | SyntaxKind::EqualsToken
                ) =>
            {
                vec![node.right(ast)]
            }
            _ => Vec::new(),
        }
    }

    /// Whether the operator `node` gives, where the read its left operand
    /// holds finds no value, a right operand that TypeScript leaves out of
    /// its type (`xs[0] ?? null`, typed as an element: row `missing-value`).
    fn is_missing_path(&mut self, node: Node) -> bool {
        if node.kind(self.ast) != SyntaxKind::BinaryExpression || !is_value_operator(self.ast, node)
        {
            return false;
        }
        let (left, right) = (node.left(self.ast), node.right(self.ast));
        self.may_hold_missing_read(left) && self.is_left_out(right)
    }

    /// Whether the value of the expression `node` may be the `undefined` of a
    /// read that finds none, or the operand an operator gives in its place.
    pub(super) fn may_give_no_value(&mut self, node: Node) -> bool {
        self.may_hold_missing_read(node) || self.asks(Question::LeftOut, node)
    }

    /// [`Question::NoValue`] of the expression `node`.
    pub(super) fn may_come_of_no_value(&mut self, node: Node) -> bool {
        self.asks(Question::NoValue, node)
    }

    /// The initializer of the local `node` names, if one is written.
    fn written_initializer(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.symbol_at(node);
        // (A name that nothing declares, whose error stops the program.)
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        let is_variable = !declaration.is_nil()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
        is_variable
            .then(|| declaration.initializer(ast))
            .filter(|initial| initial.is_some())
    }

    /// The initializer of the local `node` names, if one is written, its
    /// casts decided ([`Self::foresee_casts`]).
    fn initial_value(&mut self, node: Node) -> Option<Node> {
        let initial = self.written_initializer(node)?;
        self.foresee_casts(initial);
        Some(initial)
    }

    /// Decides which of the operators and assertions `initial`, a local's
    /// initializer or an operand, takes its value from are ones nothing follows a value
    /// through (`MissingFacts::held_values`), where the lowering has not yet:
    /// a function declared beside the local, or a closure written before it,
    /// is lowered first. Each is decided after those it holds, once in all.
    pub(super) fn foresee_casts(&mut self, initial: Node) {
        let mut pending = vec![(initial, false)];
        while let Some((node, has_parts)) = pending.pop() {
            let node = skip_parentheses(self.ast, node);
            if has_parts {
                if self.is_cast_foreseen(node) {
                    self.hold_value(node);
                }
            } else if self.missing_facts.decided_casts.insert(node) {
                self.narrowing.stale_steps = self.narrowing.stale_steps.saturating_add(1);
                pending.push((node, true));
                let parts = self.foreseen_parts(node);
                pending.extend(parts.into_iter().map(|part| (part, false)));
            }
        }
    }

    /// The expressions the value of `node` is asked about with
    /// ([`Self::asked_parts`], of any question).
    fn foreseen_parts(&mut self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::BinaryExpression => vec![node.left(ast), node.right(ast)],
            SyntaxKind::PrefixUnaryExpression => vec![node.operand(ast)],
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                vec![node.expression(ast)]
            }
            // (Not `initial_value`, which decides them: of locals each of the
            // next, a call within a call.)
            SyntaxKind::Identifier => self.written_initializer(node).into_iter().collect(),
            _ => self.followed_parts(node),
        }
    }

    /// Whether the lowering will write a cast of the value of `node`, whose
    /// parts are decided: of an assertion to another type (`casts`' `cast_value`).
    fn is_cast_foreseen(&mut self, node: Node) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression => {
                let operand = skip_parentheses(ast, node.expression(ast));
                self.foreseen_type(node) != self.foreseen_type(operand)
            }
            _ => false,
        }
    }

    /// Whether the operator `node` may give a right operand that TypeScript leaves
    /// out of its type, past a left one that is not of that one's, where nothing
    /// tests it: a value of any type (`conditions`' `left_out_operand`).
    fn gives_any_type(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression
            || !is_value_operator(ast, node)
            || self.sole_left_operand(node).is_some()
        {
            return false;
        }
        let (left, right) = (node.left(ast), node.right(ast));
        self.is_left_out(right)
            && !is_tested(ast, node)
            && !self.may_hold_missing_read(left)
            && self.foreseen_type(right) != self.foreseen_type(node)
    }

    /// The contract's type of the expression `node`, if it has one.
    fn foreseen_type(&mut self, node: Node) -> Option<Type> {
        let node = skip_parentheses(self.ast, node);
        let ty = self.expression_facts(node)?.ty;
        self.lower_type(ty).ok().flatten()
    }

    /// Whether the read `node` of a property or an element is one TypeScript
    /// narrows to another type of the contract's (`narrowing`'s
    /// `access_narrowing`).
    fn is_narrowed_access(&mut self, node: Node) -> bool {
        let Some(facts) = self.expression_facts(node) else {
            return false;
        };
        let Some(before) = self.narrowed_from(node) else {
            return false;
        };
        match (self.lower_type(before), self.lower_type(facts.ty)) {
            (Ok(before), Ok(narrowed)) => before != narrowed,
            _ => false,
        }
    }

    /// The type of the read `node` of a property or an element before its
    /// narrowing, if TypeScript narrows it.
    fn narrowed_from(&mut self, node: Node) -> Option<TypeId> {
        let facts = self.expression_facts(node)?;
        match (facts.narrowed_inside, facts.symbol) {
            (true, Some(member)) => Some(self.member_read_type(node, member)),
            (true, None) => self.unnarrowed_indexed_access(node),
            (false, _) => facts.declared.filter(|declared| *declared != facts.ty),
        }
    }

    /// [`Self::may_be_stale`] of the read `node` of a name.
    fn is_variable_stale(&mut self, node: Node) -> bool {
        let Some(facts) = self.expression_facts(node) else {
            return false;
        };
        // (A slot that holds `undefined` until it is assigned is read at its
        // declared type: `narrowed_to`.)
        let narrowed = facts.declared.is_some_and(|declared| {
            declared != facts.ty
                || facts
                    .symbol
                    .is_some_and(|symbol| self.widened_slots.contains(&symbol))
        });
        if !narrowed {
            return false;
        }
        match self.binding_id(node) {
            Some(BindingId::Global(_)) => true,
            Some(BindingId::Local { .. }) => {
                let symbol = self.symbol_at(node);
                self.is_captured(symbol) && self.checker.is_symbol_assigned(symbol)
            }
            Some(BindingId::This) | None => false,
        }
    }

    /// Whether the access `node` reads a field its class declares `x!: T`,
    /// which TypeScript takes as assigned (row `definite-assignment-field`).
    fn is_assumed_assigned(&mut self, node: Node) -> bool {
        let Some(member) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return false;
        };
        let declaration = self.checker.sym(member).value_declaration;
        if declaration.is_nil() || declaration.kind(self.ast) != SyntaxKind::PropertyDeclaration {
            return false;
        }
        let mark = declaration.postfix_token(self.ast);
        mark.is_some() && mark.kind(self.ast) == SyntaxKind::ExclamationToken
    }

    /// Whether the expression `node`, which TypeScript reads as a string,
    /// is one whatever its operands hold: a literal, a template, a
    /// `typeof`, an enum's member, or a `+` with an operand that is one or that the lowering
    /// converts (the other is then held to its type, `strings`). The walk
    /// goes into no `+` of a converted operand, so the ones nested on their
    /// left are walked once in all.
    pub(super) fn is_surely_string(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(node) = pending.pop() {
            let node = skip_parentheses(ast, node);
            match node.kind(ast) {
                SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::TemplateExpression
                | SyntaxKind::TypeOfExpression => return true,
                SyntaxKind::BinaryExpression
                    if node.operator_token(ast).kind(ast) == SyntaxKind::PlusToken =>
                {
                    let (left, right) = (node.left(ast), node.right(ast));
                    if self.is_converted_beside_string(left)
                        || self.is_converted_beside_string(right)
                    {
                        return true;
                    }
                    pending.extend([left, right]);
                }
                _ if self.names_a_constant(node) => return true,
                _ => {}
            }
        }
        false
    }

    /// The operand `node` of an operator that takes it by its static type (a
    /// type parameter's value viewed through its bound), held to that type
    /// (see the module documentation), a level below the current one, the
    /// operand a level deeper; with the type the operator reads the operand
    /// as. An operand whose lowered type is no primitive's ([`held_type`]: a
    /// key of a type parameter, `keyof T`, a deferred type, an error's
    /// placeholder), which the back end could not test as one, is itself.
    pub(super) fn lower_held_to_type(&mut self, node: Node) -> Step<(ExprId, Type)> {
        self.enter(node)?;
        let value = self.lower_viewed_operand(node);
        self.leave();
        let (value, read) = value?;
        Ok((self.held_value(node, value, held_type)?, read))
    }

    /// The operand `node` of `+` beside a string, of a type that holds no
    /// object, converted by ToString a level above it, a level below the
    /// current one: held to the primitives first, since JavaScript's `+`
    /// converts an object by its `valueOf`. (A read that may find no value
    /// is held to its own type, with no room for `undefined`: row
    /// `missing-value`.)
    pub(super) fn lower_converted_operand(&mut self, node: Node) -> Step<ExprId> {
        if makes_a_primitive(self.ast, node) || self.names_a_constant(node) {
            return self.lower_converted_to_string(node);
        }
        self.enter(node)?;
        let held = self.lower_held_primitive(node);
        self.leave();
        self.convert_to_string(node, held?)
    }

    /// Whether the expression `node` names an enum's member or `undefined`,
    /// which nothing writes.
    pub(super) fn names_a_constant(&mut self, node: Node) -> bool {
        let node = skip_parentheses(self.ast, node);
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol);
        self.is_undefined(node)
            || symbol.is_some_and(|symbol| {
                let flags = self.checker.sym(symbol).flags;
                flags.intersects(SymbolFlags::ENUM_MEMBER)
            })
    }

    fn lower_held_primitive(&mut self, node: Node) -> Step<ExprId> {
        self.enter(node)?;
        let value = self.lower_viewed_operand(node);
        self.leave();
        let (value, _) = value?;
        if self.may_hold_missing_read(node) {
            self.held_value(node, value, held_type)
        } else {
            self.held_value(node, value, |ty| held_type(ty).map(|_| any_primitive()))
        }
    }

    /// `value`, the operand `node`, held to what `base` gives of its type, a
    /// level above it: itself where that is none, or where the program's use
    /// takes a missing value as `undefined` (`stored_reads`' `taken`).
    pub(super) fn held_value(
        &mut self,
        node: Node,
        value: ExprId,
        base: impl Fn(&Type) -> Option<Type>,
    ) -> Step<ExprId> {
        let base = self
            .typed_ast
            .try_expr(value)
            .ok()
            .and_then(|value| base(&value.ty));
        match base {
            Some(base) if !self.missing_facts.taken.contains(&value) => {
                self.hold_to_type(node, value, base)
            }
            _ => Ok(value),
        }
    }

    /// `value`, of the expression `node`, held to `base`, its [`held_type`],
    /// a level above it.
    fn hold_to_type(&mut self, node: Node, value: ExprId, base: Type) -> Step<ExprId> {
        let span = self.span(node)?;
        let held = self.push_expr(
            TypedExprKind::Cast {
                value,
                check: None,
                target_ty: base.clone(),
            },
            span,
            base,
        )?;
        self.externals.held_types.insert(held);
        Ok(held)
    }

    /// Whether the value of the expression `node` may be another than its type
    /// says ([`Question::Unsure`]).
    pub(super) fn may_be_another(&mut self, node: Node) -> bool {
        self.asks(Question::Unsure, node)
    }

    /// Whether the read `node`, typed `true` or `false`, may be the other, and
    /// the back end does not follow it: not of a place that may have been
    /// written since, nor one that may find no value.
    pub(super) fn is_unproven_boolean(&mut self, node: Node) -> bool {
        let is_reread =
            is_reference(node.kind(self.ast)) && self.holds_itself(Question::Stale, node);
        !is_reread
            && !is_value_operator(self.ast, node)
            && !self.may_give_no_value(node)
            && self.may_be_another(node)
    }

    /// The read of `target` that the update `node` of the type `ty` (of one
    /// kind) steps by `op`, a level below the current one: converted as
    /// JavaScript converts it (ToNumeric) where the step is an addition,
    /// which would join a string, or where the value holds more than a number
    /// there (`held_updates`).
    pub(super) fn lower_stepped(
        &mut self,
        node: Node,
        target: Node,
        op: BinOp,
        ty: &Type,
    ) -> Step<ExprId> {
        if op == BinOp::Add || self.holds_what_an_operator_converts(target) {
            return Ok(self.lower_numeric(node, target, ty)?.0);
        }
        // A type parameter's value through its bound (I-193).
        let (read, read_ty) = self.lower_viewed_operand(target)?;
        self.refuse_step_of(node, target, read_ty, ty)?;
        Ok(read)
    }

    /// The read of `target` that a postfix update `node` of the type `ty`
    /// gives and steps, a level below the current one: JavaScript's is
    /// converted. One that may be a number or a bigint is held as it is,
    /// its step decided by its value (`assignments`' `mixed_step`).
    pub(super) fn lower_updated(
        &mut self,
        node: Node,
        target: Node,
        ty: &Type,
    ) -> Step<(ExprId, Type)> {
        if super::assignments::is_mixed_update(ty) {
            return self.lower_expression(target);
        }
        self.lower_numeric(node, target, ty)
    }

    /// The read of `target`, the operand of the update `node` of the type
    /// `ty` (of one kind), converted by ToNumeric, a level below the current
    /// one: `+x` of a number; a bigint, which has no operator that keeps it,
    /// held to its type.
    pub(super) fn lower_numeric(
        &mut self,
        node: Node,
        target: Node,
        ty: &Type,
    ) -> Step<(ExprId, Type)> {
        if matches!(ty, Type::BigInt) {
            let (held, read) = self.lower_held_to_type(target)?;
            self.refuse_step_of(node, target, read, ty)?;
            return Ok((held, Type::BigInt));
        }
        let span = self.span(target)?;
        self.enter(target)?;
        let read = self.lower_expression(target);
        self.leave();
        let (operand, own) = read?;
        // (`+` takes a type parameter's value as it is, which the update
        // reads as its bound.)
        let read = match self.generic_operand(target) {
            Some(parameter)
                if super::validate::is_generic_value(&own)
                    || super::pattern_reads::is_generic(&own) =>
            {
                self.refined_by_bound(target, parameter, own)?
            }
            _ => own,
        };
        self.refuse_step_of(node, target, read, ty)?;
        let number = self.push_expr(
            TypedExprKind::Unary {
                op: UnOp::Pos,
                operand,
            },
            span,
            Type::Number,
        )?;
        Ok((number, Type::Number))
    }

    /// The left operand of the `??` or `||` `node`. An element TypeScript
    /// narrows is read at its type before the narrowing where the operator
    /// takes either: the test was of a value the array may no longer hold
    /// (`q[0] === "x"`, then `q.pop()`), and the operator takes its right
    /// operand where the read finds none (row `missing-value`), as of an
    /// element nothing tested.
    pub(super) fn lower_fallback_left(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let left = node.left(self.ast);
        let read = skip_parentheses(self.ast, left);
        let plain = read.kind(self.ast) == SyntaxKind::ElementAccessExpression
            && self.may_find_no_value(read)
            && self.takes_unnarrowed(node, read)?;
        let around = std::mem::replace(&mut self.narrowing.plain_read, plain.then_some(read));
        let lowered = self.lower_expression(left);
        self.narrowing.plain_read = around;
        lowered
    }

    /// Whether what the element `read` holds beside `null` and `undefined`,
    /// with no narrowing, is of the type of the operator `node`.
    fn takes_unnarrowed(&mut self, node: Node, read: Node) -> Step<bool> {
        let Some(declared) = self.type_before_narrowing(read)? else {
            return Ok(false);
        };
        let Some(result) = self.expression_facts(node).map(|facts| facts.ty) else {
            return Ok(false);
        };
        // (The primitive of a literal the test found: `q[0]` is no `"x"` any
        // more, a string still.)
        let result = self.checker.get_base_type_of_literal_type(result);
        let held = self.checker.get_non_nullable_type(declared);
        self.checker.begin_query();
        Ok(self.checker.is_type_assignable_to(held, result))
    }
}

/// Whether an expression of the kind `kind` may read a place.
fn is_reference(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
    )
}

/// The type a value is tested as where an operator typed `ty` gives it:
/// `ty`, with any boolean for a `true` or a `false` (a `!x` typed so by the
/// narrowing of a stale `x` may be the other).
pub(super) fn tested_as(ty: &Type) -> Type {
    let any = |ty: &Type| match ty {
        Type::BooleanLiteral(_) => Type::Boolean,
        tested => tested.clone(),
    };
    match ty {
        Type::Union(members) => Type::union(members.iter().map(any).collect()),
        one => any(one),
    }
}

/// The expression whose value that of `node` is, past its parentheses and
/// the left operands of a comma.
pub(super) fn comma_result(ast: &Ast, node: Node) -> Node {
    let mut node = skip_parentheses(ast, node);
    while node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
    {
        node = skip_parentheses(ast, node.right(ast));
    }
    node
}

/// Whether the expression `node` (in parentheses or not) is a conditional,
/// a `&&`, a `||` or a `??`.
pub(super) fn is_value_operator(ast: &Ast, node: Node) -> bool {
    let node = skip_parentheses(ast, node);
    match node.kind(ast) {
        SyntaxKind::ConditionalExpression => true,
        SyntaxKind::BinaryExpression => matches!(
            node.operator_token(ast).kind(ast),
            SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
        ),
        _ => false,
    }
}

/// Whether no more than the truth of the expression `node`'s value is used:
/// it is a condition, the operand of a `!`, a value that goes nowhere (an
/// expression statement, `void`'s operand, a comma's left one, a `for`'s
/// initializer or incrementor), or an operand of an operator, a branch or a
/// comma's right operand of which that holds.
pub(super) fn is_tested(ast: &Ast, node: Node) -> bool {
    let mut at = node;
    loop {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression => {}
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken => {}
                SyntaxKind::CommaToken if parent.left(ast) == at => return true,
                SyntaxKind::CommaToken => {}
                _ => return false,
            },
            SyntaxKind::PrefixUnaryExpression => {
                return parent.operator(ast) == SyntaxKind::ExclamationToken;
            }
            SyntaxKind::ExpressionStatement | SyntaxKind::VoidExpression => return true,
            SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                return parent.expression(ast) == at;
            }
            SyntaxKind::ConditionalExpression if parent.condition(ast) != at => {}
            SyntaxKind::ConditionalExpression | SyntaxKind::ForStatement => return true,
            _ => return false,
        }
        at = parent;
    }
}

/// Whether the expression `node` makes a primitive whatever its operands
/// hold: a literal, or an operator that converts them.
fn makes_a_primitive(ast: &Ast, node: Node) -> bool {
    let node = skip_parentheses(ast, node);
    match node.kind(ast) {
        SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::TrueKeyword
        | SyntaxKind::FalseKeyword
        | SyntaxKind::NullKeyword
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::VoidExpression => true,
        SyntaxKind::BinaryExpression => {
            super::expressions::makes_a_primitive(node.operator_token(ast).kind(ast))
        }
        _ => false,
    }
}

/// The union of the primitives: what an operand converted by ToString is
/// held to (`Lowerer::lower_converted_operand`).
pub(super) fn any_primitive() -> Type {
    Type::union(vec![
        Type::String,
        Type::Number,
        Type::Boolean,
        Type::BigInt,
        Type::Null,
        Type::Undefined,
    ])
}

/// The type an operand of the lowered type `ty` is held to
/// (`Lowerer::lower_held_to_type`, and the validator's rule of the cast): a
/// string, a number, a boolean or a bigint of a literal of one, of a brand
/// or of a type parameter's view; an enum, `null`, `undefined` or a union of
/// these itself; a string for `never`, which TypeScript reads as one. None
/// of any other type.
pub(super) fn held_type(ty: &Type) -> Option<Type> {
    if ty.is_string_shaped() || matches!(ty.peel(), Type::Never) {
        return Some(Type::String);
    }
    let own = ty.peel().widen_literal();
    let primitive = |ty: &Type| {
        matches!(
            ty.peel(),
            Type::Number
                | Type::String
                | Type::Boolean
                | Type::BigInt
                | Type::Null
                | Type::Undefined
                | Type::NumberEnum { .. }
                | Type::StringEnum { .. }
        )
    };
    let held = match &own {
        Type::Union(members) => members.iter().all(primitive),
        one => primitive(one),
    };
    held.then_some(own)
}
