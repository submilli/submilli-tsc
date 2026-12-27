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
//!
//! The type the lowering gives an operator must hold too: `!found`, which
//! TypeScript types `true` past the callback that sets `found`, is a boolean,
//! so an operator whose value may be it is of a type that holds one
//! (`Lowerer::operator_value`).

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

/// An operand of an operator whose value may be the operand's
/// (`Lowerer::value_operand`).
pub(super) struct ValueOperand {
    pub(super) node: Node,
    pub(super) value: ExprId,
    pub(super) ty: Type,
    /// How many levels below the operator it was lowered.
    reached: u32,
    /// Whether it may be a value TypeScript's type of it does not hold.
    pub(super) is_wider: bool,
    /// Whether TypeScript types it `never` (`Lowerer::is_untyped`).
    is_untyped: bool,
}

/// An operator, for its operands (`Lowerer::value_operand`).
pub(super) struct Taker<'t> {
    pub(super) node: Node,
    /// The operands its value may be.
    pub(super) operands: [Node; 2],
    /// TypeScript's type of it.
    pub(super) ty: &'t Type,
}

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
    /// Whether its truth may be that of a read that finds no value, itself or
    /// negated.
    Missing,
    /// Whether it may be the `undefined` of a read that finds no value, an
    /// asserted one's too.
    NoValue,
}

impl Question {
    /// The questions a cast of the value changes the answer to
    /// (`Lowerer::hold_value`).
    const OF_A_CAST: [Self; 5] = [
        Self::Stale,
        Self::Followed,
        Self::LeftOut,
        Self::Missing,
        Self::NoValue,
    ];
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
        while let Some(node) = pending.pop() {
            self.narrowing.stale_steps = self.narrowing.stale_steps.saturating_add(1);
            let known = self.narrowing.answers.get(&(question, node)).copied();
            if known.unwrap_or_else(|| self.holds_itself(question, node)) {
                found.push(node);
            } else if known.is_none() {
                for part in self.asked_parts(question, node) {
                    let part = skip_parentheses(self.ast, part);
                    parents.entry(part).or_default().push(node);
                    if asked.insert(part) {
                        pending.push(part);
                    }
                }
            }
        }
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
            (Question::Stale | Question::Followed | Question::LeftOut, _) => {
                self.is_missing_path(node)
            }
            (Question::Missing | Question::NoValue, _) => self.may_hold_missing_read(node),
            (Question::Unsure, SyntaxKind::Identifier) => {
                let symbol = self.symbol_at(node);
                let flags = self.checker.sym(symbol).flags;
                !self.is_undefined(node)
                    && !flags.intersects(SymbolFlags::CLASS | SymbolFlags::FUNCTION)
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
            (Question::Unsure | Question::Missing, SyntaxKind::PrefixUnaryExpression)
                if node.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                vec![node.operand(ast)]
            }
            // (Either operand of `&&`, whatever TypeScript leaves out. `??` and
            // `||` give their left one's value only where it is one.)
            (Question::NoValue, SyntaxKind::BinaryExpression) if is_value_operator(ast, node) => {
                let left = is_and(ast, node).then(|| node.left(ast));
                left.into_iter().chain([node.right(ast)]).collect()
            }
            // (Nothing that is no value comes through a cast, and nothing
            // follows a value through it.)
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
    fn may_give_no_value(&mut self, node: Node) -> bool {
        self.may_hold_missing_read(node) || self.asks(Question::LeftOut, node)
    }

    /// The initializer of the local `node` names, if one is written.
    fn written_initializer(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.symbol_at(node);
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
    /// initializer, takes its value from are ones nothing follows a value
    /// through (`MissingFacts::held_values`), where the lowering has not yet:
    /// a function declared beside the local, or a closure written before it,
    /// is lowered first. Each is decided after those it holds, once in all.
    fn foresee_casts(&mut self, initial: Node) {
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
    /// parts are decided: of an assertion to another type (`casts`'
    /// `cast_value`), of a right operand TypeScript leaves out beside a left
    /// one that is not followed (`conditions`' `value_operands`), or of an
    /// operator that may be a boolean TypeScript does not know of
    /// ([`Self::operator_value`]).
    fn is_cast_foreseen(&mut self, node: Node) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression => {
                let operand = skip_parentheses(ast, node.expression(ast));
                self.foreseen_type(node) != self.foreseen_type(operand)
            }
            SyntaxKind::ConditionalExpression => {
                let branches = [node.when_true(ast), node.when_false(ast)];
                self.tested_foreseen(node, branches).unwrap_or(false)
            }
            SyntaxKind::BinaryExpression
                if is_value_operator(ast, node) && self.sole_left_operand(node).is_none() =>
            {
                let (left, right) = (node.left(ast), node.right(ast));
                self.tested_foreseen(node, [left, right])
                    .unwrap_or_else(|| self.is_right_cast_foreseen(node, left, right))
            }
            _ => false,
        }
    }

    /// Whether the right operand of the operator `node` will be cast beside a
    /// left one that is not followed (`conditions`' `value_operands`).
    fn is_right_cast_foreseen(&mut self, node: Node, left: Node, right: Node) -> bool {
        if !self.is_left_out(right) || self.may_hold_missing_read(left) || self.is_followed(left) {
            return false;
        }
        let Some(result) = self.foreseen_type(node) else {
            return false;
        };
        let target = self.left_out_type(left, result);
        self.foreseen_type(right) != Some(target)
    }

    /// Whether the value of the operator `node` of `operands`, one of which
    /// will be held to a boolean ([`Self::value_operand`]), will be cast to its
    /// type, tested ([`Self::operator_value`]); `None` where none will be.
    fn tested_foreseen(&mut self, node: Node, operands: [Node; 2]) -> Option<bool> {
        let ty = self.foreseen_type(node)?;
        let operator = Taker {
            node,
            operands,
            ty: &ty,
        };
        let mut members = vec![ty.clone()];
        let mut is_wider = false;
        for operand in operands {
            let own = self.foreseen_type(operand)?;
            if matches!(own.peel(), Type::BooleanLiteral(_))
                && self.may_be_other_boolean(comma_result(self.ast, operand))
                && !self.is_taken_as_it_is(operand, &operator)
            {
                if self.tested_apart(operand, Some(own), &operator).is_some() {
                    self.hold_value(operand);
                    continue;
                }
                is_wider = true;
                members.push(Type::Boolean);
            } else if self.is_ruled_out_foreseen(operand, &operator) {
                match self.ruled_out_apart(&operator).ok().flatten() {
                    Some(tested) => {
                        self.hold_value(operand);
                        if tested == Type::Boolean {
                            is_wider = true;
                            members.push(tested);
                        }
                    }
                    // (An operator typed `never` is ruled out with it.)
                    None if ty == Type::Never => {
                        self.narrowing.ruled_out.insert(node);
                    }
                    None => {}
                }
            } else if self.is_left_out(operand) {
                members.push(own);
            }
        }
        if !is_wider {
            return None;
        }
        if self.gives_no_value(operands) {
            return Some(false);
        }
        self.narrowing.unknown_booleans.insert(node);
        let all = Type::union(members);
        Some(all != ty && all != tested_as(&ty) && self.untested_part(&ty).is_none())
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
    fn names_a_constant(&mut self, node: Node) -> bool {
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

    /// Whether the value of the expression `node`, typed `true` or `false`,
    /// may be the other and is to be held: not the read of a place that may
    /// have been written since, one that may find no value, nor an operator
    /// of such operands alone, which the back end follows as they are.
    fn may_be_other_boolean(&mut self, node: Node) -> bool {
        if is_value_operator(self.ast, node) {
            return self.narrowing.unknown_booleans.contains(&node);
        }
        let is_reread =
            is_reference(node.kind(self.ast)) && self.holds_itself(Question::Stale, node);
        !is_reread && !self.may_give_no_value(node) && self.asks(Question::Unsure, node)
    }

    /// Whether one of `operands`, those of an operator, may be no value.
    fn gives_no_value(&mut self, operands: [Node; 2]) -> bool {
        operands
            .into_iter()
            .any(|operand| self.may_give_no_value(operand))
    }

    /// Whether `operator` takes the operand `node`, a boolean TypeScript may
    /// not know of, as it is, where more than its truth is used: one it
    /// leaves out of its type, which is no boolean, where the other may be no
    /// value: the back end follows that through the operator to where it is
    /// checked.
    fn is_taken_as_it_is(&mut self, node: Node, operator: &Taker) -> bool {
        !is_boolean(operator.ty)
            && !is_tested(self.ast, operator.node)
            && self.is_left_out(node)
            && self.gives_no_value(operator.operands)
    }

    /// Whether the operand `node`, lowered as a value of the type `ty`, is one
    /// that the type of `operator`, with no string, has no room for: a
    /// template TypeScript types `never` (`strings`' `lower_template`), or an
    /// operator of one.
    fn is_untyped(&mut self, node: Node, ty: &Type, operator: &Taker) -> Step<bool> {
        let has_room = match operator.ty.peel() {
            Type::Union(members) => members.iter().any(Type::is_string_shaped),
            one => *one == Type::Unknown || one.is_string_shaped(),
        };
        Ok(!has_room && has_member(ty, &Type::String) && self.recorded_type(node)? == Type::Never)
    }

    /// Whether the operand `node`, lowered as `value`, is one TypeScript
    /// types `never` that may have a value all the same: a local
    /// past `if (last)` that it types `false` and that holds a `true`, by a
    /// missing value an assertion hid (`const last = (xs[0] as P) &&
    /// !xs[1]`), or an operator of one. The back end takes it by its value, as
    /// an `unknown`; by its type, it would take the operator as never made, or
    /// an `&&` as never true. (With no assertion it follows the value by
    /// itself; the right operand of a `never` typed `&&` is of no type of the
    /// operator's whatever the left one is.)
    fn is_ruled_out(&mut self, node: Node, value: ExprId, operator: &Taker) -> bool {
        match self.typed_ast.try_expr(value).map(|value| &value.ty) {
            Ok(Type::Never) => self.is_ruled_out_local(node, operator),
            Ok(Type::Unknown) => self.is_typed_never(node),
            _ => false,
        }
    }

    /// [`Self::is_ruled_out`] of an operand whose read is typed `never`.
    fn is_ruled_out_local(&mut self, node: Node, operator: &Taker) -> bool {
        let is_never = *operator.ty == Type::Never;
        let is_unmade = is_never && is_and(self.ast, operator.node);
        let is_absent = matches!(operator.ty.peel(), Type::Null | Type::Undefined);
        (is_never || is_absent || !is_looked_at(self.ast, operator.node))
            && self.is_boolean_local(node)
            && (is_unmade || self.asks(Question::NoValue, node))
            && !self.may_hold_missing_read(node)
            && !self.is_followed(node)
    }

    /// Whether the operand `node` of `operator` will be ruled out
    /// ([`Self::is_ruled_out`]), an operator's own operands decided before.
    fn is_ruled_out_foreseen(&mut self, node: Node, operator: &Taker) -> bool {
        let inner = comma_result(self.ast, node);
        self.is_typed_never(node)
            && match is_value_operator(self.ast, inner) {
                true => self.narrowing.ruled_out.contains(&inner),
                false => self.is_ruled_out_local(node, operator),
            }
    }

    /// Whether `node` names a local that TypeScript declares of a type with a
    /// `true` or a `false`, or is an assertion of one to its `never`.
    pub(super) fn is_boolean_local(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut node = comma_result(ast, node);
        while matches!(
            node.kind(ast),
            SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::TypeAssertionExpression
        ) && self.is_typed_never(node)
        {
            node = comma_result(ast, node.expression(ast));
        }
        let declared = (node.kind(ast) == SyntaxKind::Identifier)
            .then(|| self.expression_facts(node))
            .flatten()
            .and_then(|facts| facts.declared);
        declared.is_some_and(|declared| {
            self.checker
                .maybe_type_of_kind(declared, TypeFlags::BOOLEAN_LIKE)
        })
    }

    /// The value `node` that a `throw` gives, at the current level: tested at
    /// `never` where TypeScript types it so, as no such value is thrown. One that
    /// may be made all the same ([`Self::is_ruled_out`]) throws a `TypeError`.
    pub(super) fn lower_thrown(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let (lowered, reached) = self.reach(|lowerer| lowerer.lower_expression(node))?;
        let is_untested = self.is_typed_never(node)
            && matches!(
                self.expression_type(lowered.0)?,
                Type::Never | Type::Unknown
            );
        if !is_untested {
            return Ok(lowered);
        }
        let tested = self.test_operand(node, lowered.0, Type::Never, reached)?;
        Ok((tested.value, tested.ty))
    }

    /// The operand `node` of a cast to a type the back end does not test, at the
    /// current level: tested at `never` where it is a boolean TypeScript rules
    /// out, or an operator of one ([`Self::is_ruled_out`]). (Not any other value
    /// typed `never`: a missing element past a test of it, `first as F`, is
    /// followed as it is.) `target` is the cast's type: where it names
    /// `undefined`, a missing element's is let through.
    pub(super) fn lower_ruled_out(&mut self, node: Node, target: &Type) -> Step<(ExprId, Type)> {
        let (lowered, reached) = self.reach(|lowerer| lowerer.lower_expression(node))?;
        let is_ruled_out = self.is_typed_never(node)
            && match self.expression_type(lowered.0)? {
                Type::Never => self.is_boolean_local(node),
                own => own == Type::Unknown,
            };
        if !is_ruled_out {
            return Ok(lowered);
        }
        // (The local of `ready && xs[0]` may be of a missing element too.)
        let tested = match target.names_undefined() {
            true => Type::Undefined,
            false => Type::Never,
        };
        let tested = self.test_operand(node, lowered.0, tested, reached)?;
        Ok((tested.value, tested.ty))
    }

    /// The argument `node`, at the current level. A local TypeScript rules out
    /// ([`Self::is_ruled_out`]) is tested as the parameter where that is
    /// optional: the back end takes a `never` for a value of its slot.
    pub(super) fn lower_argument_value(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let ((value, ty), reached) = self.reach(|lowerer| lowerer.lower_expression(node))?;
        let is_local = self.is_typed_never(node)
            && self.expression_type(value)? == Type::Never
            && self.is_boolean_local(node);
        if !is_local {
            return Ok((value, ty));
        }
        let place = match self.taken_as(node)? {
            Some(place) if place != Type::Unknown && place.holds_undefined() => place,
            _ => return Ok((value, ty)),
        };
        let tested = self.tested_place(&place);
        let tested = self.test_operand(node, value, tested, reached)?;
        Ok((tested.value, tested.ty))
    }

    /// What a value TypeScript rules out is tested as in a place of the type
    /// `place`: that, or `never` where no cast tests it.
    fn tested_place(&mut self, place: &Type) -> Type {
        match self.untested_part(place) {
            Some(_) => Type::Never,
            None => tested_as(place),
        }
    }

    /// The type the place of the expression `node` takes, where something else
    /// than the value gives one; `never` where it takes none, or one the back
    /// end does not have; `None` where the place is of the value's own type (an
    /// unannotated local's, a literal's member), or reads the value itself (a
    /// `typeof`, a condition, a binary operator, `Self::lower_made_operand`).
    fn taken_as(&mut self, node: Node) -> Step<Option<Type>> {
        // (The type of a `satisfies` around it is no place's.)
        let (value, holder) = outside_value(self.ast, node);
        let place = self
            .checker
            .get_contextual_type_exported(value, ContextFlags::NONE);
        if place.is_nil() {
            let is_of_the_value = matches!(
                holder.kind(self.ast),
                SyntaxKind::VariableDeclaration
                    | SyntaxKind::Parameter
                    | SyntaxKind::ReturnStatement
                    | SyntaxKind::ArrowFunction
                    | SyntaxKind::PropertyAssignment
                    | SyntaxKind::ArrayLiteralExpression
                    | SyntaxKind::TemplateSpan
                    | SyntaxKind::TypeOfExpression
                    | SyntaxKind::PrefixUnaryExpression
                    | SyntaxKind::BinaryExpression
                    | SyntaxKind::ConditionalExpression
                    | SyntaxKind::IfStatement
                    | SyntaxKind::WhileStatement
                    | SyntaxKind::DoStatement
                    | SyntaxKind::ForStatement
                    | SyntaxKind::ExpressionStatement
                    | SyntaxKind::VoidExpression
                    | SyntaxKind::AsExpression
                    | SyntaxKind::TypeAssertionExpression
                    | SyntaxKind::SwitchStatement
                    | SyntaxKind::CaseClause
            );
            return Ok((!is_of_the_value).then_some(Type::Never));
        }
        // (An unannotated `let v;`, whose slot is of what the program stores
        // in it by its types.)
        if self.checker.ty(place).flags.intersects(TypeFlags::ANY) {
            return Ok(Some(Type::Never));
        }
        let place = self.lower_type(place).ok().flatten();
        Ok(Some(place.unwrap_or(Type::Never)))
    }

    /// The operator `node`, `kind`, typed `never`, whose value may be an
    /// operand's that TypeScript ruled out ([`Self::is_ruled_out`]), of the
    /// type `all`: tested at the type its place takes, where something else
    /// than the value gives one, as nothing else tests a `never` there.
    fn ruled_out_operator(
        &mut self,
        node: Node,
        kind: TypedExprKind,
        all: Type,
        operands: [&ValueOperand; 2],
    ) -> Step<(TypedExprKind, Type)> {
        let (value, holder) = outside_value(self.ast, node);
        // (An operator around it is tested itself.)
        let is_condition = holder.kind(self.ast) == SyntaxKind::ConditionalExpression
            && holder.condition(self.ast) == value;
        if is_value_operator(self.ast, holder) && !is_condition {
            return Ok((kind, all));
        }
        let Some(place) = self.taken_as(value)? else {
            return Ok((kind, all));
        };
        if place == Type::Unknown {
            return Ok((kind, all));
        }
        let tested = self.tested_place(&place);
        for operand in operands {
            self.sink(operand.node, operand.reached, 1)?;
        }
        let span = self.span(node)?;
        let value = self.push_expr(kind, span, all)?;
        self.externals.wider_operators.insert(value);
        self.missing_facts.wider_operators.insert(value);
        self.hold_value(node);
        Ok((
            TypedExprKind::Cast {
                value,
                check: Some(Box::new(tested.clone())),
                target_ty: tested.clone(),
            },
            tested,
        ))
    }

    /// The operand `node` of an operator whose value may be an operand's (a
    /// `&&`, `||` or `??`, a branch of a conditional), lowered at the
    /// current level as `value`, `reached` levels deep. One TypeScript types
    /// `true` or `false` alone that may be the other
    /// ([`Self::may_be_other_boolean`]) is held to a boolean, unless the
    /// `operator` takes it as it is ([`Self::is_taken_as_it_is`]). (Any other
    /// read that may be stale is followed by the back end as it is, with the
    /// operator's value.)
    pub(super) fn value_operand(
        &mut self,
        node: Node,
        (value, ty): (ExprId, Type),
        reached: u32,
        operator: &Taker,
    ) -> Step<ValueOperand> {
        // (Before any question of them: of a local not lowered yet, too.)
        for operand in operator.operands {
            self.foresee_casts(operand);
        }
        // (An error's placeholder is of no type.)
        let is_literal_type = matches!(
            self.typed_ast.try_expr(value).map(|value| value.ty.peel()),
            Ok(Type::BooleanLiteral(_))
        );
        if is_literal_type
            && self.may_be_other_boolean(comma_result(self.ast, node))
            && !self.is_taken_as_it_is(node, operator)
        {
            let own = self.expression_type(value)?;
            if let Some(tested) = self.tested_apart(node, Some(own), operator) {
                let held = self.hold_to_type(node, value, Type::Boolean)?;
                return self.test_operand(node, held, tested, reached);
            }
            self.sink(node, reached, 1)?;
            return Ok(ValueOperand {
                node,
                value: self.hold_to_type(node, value, Type::Boolean)?,
                ty: Type::Boolean,
                reached: reached.saturating_add(1),
                is_wider: true,
                is_untyped: false,
            });
        }
        // (Such an operator itself, of another type than TypeScript's:
        // `operator_value`'s, where only its truth is used, or of a `never`.)
        let is_wider = is_value_operator(self.ast, comma_result(self.ast, node))
            && match &ty {
                Type::Unknown | Type::Boolean => self.recorded_type(node)? != ty,
                ty => has_member(ty, &Type::Boolean) && self.recorded_type(node)? == Type::Never,
            };
        let is_ruled_out = self.is_ruled_out(node, value, operator);
        let ty = if is_ruled_out { Type::Unknown } else { ty };
        let is_untyped = is_ruled_out || self.is_untyped(node, &ty, operator)?;
        if is_ruled_out && let Some(tested) = self.ruled_out_apart(operator)? {
            let is_wider = tested == Type::Boolean;
            let operand = self.test_operand(node, value, tested, reached)?;
            return Ok(ValueOperand {
                is_wider,
                ..operand
            });
        }
        let tested = (is_untyped && !is_ruled_out)
            .then(|| self.tested_apart(node, None, operator))
            .flatten();
        if let Some(tested) = tested {
            return self.test_operand(node, value, tested, reached);
        }
        Ok(ValueOperand {
            node,
            value,
            ty,
            reached,
            is_wider: is_wider || is_untyped,
            is_untyped,
        })
    }

    /// What an operand of `operator` that TypeScript rules out
    /// ([`Self::is_ruled_out`]) is tested as by itself: where the operator is
    /// of another type and its place takes no value of any, a boolean if that
    /// type has one, else `never`. (It is the operator's value where it is
    /// reached, as a left operand it is not: an operator of one is typed
    /// `never`. A test of the operator would throw for a missing value of the
    /// other operand.)
    fn ruled_out_apart(&mut self, operator: &Taker) -> Step<Option<Type>> {
        if matches!(operator.ty, Type::Never | Type::Unknown)
            || is_tested(self.ast, operator.node)
            || self.taken_as(operator.node)? == Some(Type::Unknown)
        {
            return Ok(None);
        }
        let has_boolean = match operator.ty.peel() {
            Type::Union(members) => members.iter().any(is_boolean),
            one => is_boolean(one),
        };
        Ok(Some(if has_boolean {
            Type::Boolean
        } else {
            Type::Never
        }))
    }

    /// The type the operand `node` of `operator` is tested as by itself, if it
    /// is: where the operator's type has a part the back end does not test (a
    /// function's), so that a cast of the operator's value would let another
    /// value pass, a `false` as an object that is always truthy. It is `known`,
    /// the operand's own type, or `never`, which no value is of, where the
    /// operator's type has no room for the operand.
    fn tested_apart(&mut self, node: Node, known: Option<Type>, operator: &Taker) -> Option<Type> {
        let has_room = known.is_some() && has_member(operator.ty, &Type::Boolean);
        if has_room
            || is_tested(self.ast, operator.node)
            || self.untested_part(operator.ty).is_none()
        {
            return None;
        }
        let known = known.filter(|_| !self.is_left_out(node));
        Some(known.unwrap_or(Type::Never))
    }

    /// The operand `node`, `value`, cast to `tested`, which it is tested as.
    fn test_operand(
        &mut self,
        node: Node,
        value: ExprId,
        tested: Type,
        reached: u32,
    ) -> Step<ValueOperand> {
        self.sink(node, reached, 2)?;
        let span = self.span(node)?;
        let value = self.push_expr(
            TypedExprKind::Cast {
                value,
                check: Some(Box::new(tested.clone())),
                target_ty: tested.clone(),
            },
            span,
            tested.clone(),
        )?;
        self.externals.casts.insert(value);
        self.hold_value(node);
        Ok(ValueOperand {
            node,
            value,
            ty: tested,
            reached: reached.saturating_add(2),
            is_wider: false,
            is_untyped: false,
        })
    }

    /// The operator `node`, `kind`, at the current level, whose value is one
    /// of `operands`, of the type `ty` TypeScript gives it. Where an operand
    /// may be a boolean TypeScript does not know of
    /// ([`Self::value_operand`]), and `ty` does not hold what the operands
    /// may be (`!found && name()`, a `string`; `!found || items.length`, a
    /// `true`), it is an `unknown` where only its truth is used; any other use
    /// takes it, of the union of all, cast to `ty`, which throws a `TypeError`
    /// for another value.
    pub(super) fn operator_value(
        &mut self,
        node: Node,
        kind: TypedExprKind,
        ty: Type,
        operands: [&ValueOperand; 2],
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        if operands.iter().all(|operand| !operand.is_wider) {
            return Ok((kind, ty));
        }
        let follows = self.gives_no_value(operands.map(|operand| operand.node));
        if !follows {
            self.narrowing.unknown_booleans.insert(node);
        }
        let mut members = vec![ty.clone()];
        for operand in operands {
            if operand.is_wider || self.is_left_out(operand.node) {
                members.push(operand.ty.clone());
            }
        }
        let tested = tested_as(&ty);
        let all = Type::union(members);
        // (An error's placeholder is of no type.)
        if all == ty || all == Type::Error {
            return Ok((kind, ty));
        }
        if is_tested(ast, node) {
            if all == tested {
                // (Typed `false`, one that takes a missing value as
                // `undefined` would have no room for a `true`.)
                let is_missing = self.asks(Question::Missing, node);
                return Ok((kind, if is_missing { tested } else { ty }));
            }
            let parts = operands.map(|operand| operand.value);
            self.missing_facts.tested_parts.extend(parts);
            return Ok((kind, Type::Unknown));
        }
        let is_untyped = operands.iter().any(|operand| operand.is_untyped);
        if is_untyped && ty == Type::Never {
            return if all == Type::Unknown {
                self.ruled_out_operator(node, kind, all, operands)
            } else {
                Ok((kind, all))
            };
        }
        if (follows && !is_untyped) || all == tested {
            return Ok((kind, ty));
        }
        // (A place that takes any value: nothing to test it as.)
        if all == Type::Unknown && self.taken_as(node)? == Some(Type::Unknown) {
            return Ok((kind, all));
        }
        for operand in operands {
            self.sink(operand.node, operand.reached, 1)?;
        }
        let span = self.span(node)?;
        let value = self.push_expr(kind, span, all)?;
        self.externals.wider_operators.insert(value);
        self.missing_facts.wider_operators.insert(value);
        let check = self.untested_part(&ty).is_none().then(|| Box::new(tested));
        if check.is_some() {
            self.hold_value(node);
        }
        let kind = TypedExprKind::Cast {
            value,
            check,
            target_ty: ty.clone(),
        };
        Ok((kind, ty))
    }

    /// The read of `target` that the update `node` of the type `ty` (of one
    /// kind) steps by `op`, a level below the current one: converted as
    /// JavaScript converts it (ToNumeric) where the step is an addition,
    /// which would join a string.
    pub(super) fn lower_stepped(
        &mut self,
        node: Node,
        target: Node,
        op: BinOp,
        ty: &Type,
    ) -> Step<ExprId> {
        if op == BinOp::Add {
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
    fn lower_numeric(&mut self, node: Node, target: Node, ty: &Type) -> Step<(ExprId, Type)> {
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
    match ty {
        Type::BooleanLiteral(_) => Type::Boolean,
        tested => tested.clone(),
    }
}

/// Whether `ty` is `true`, `false` or a boolean.
fn is_boolean(ty: &Type) -> bool {
    tested_as(ty.peel()) == Type::Boolean
}

/// Whether `ty` is `part` or a union with that member.
pub(super) fn has_member(ty: &Type, part: &Type) -> bool {
    match ty.peel() {
        Type::Union(members) => members.iter().any(|member| member.peel() == part),
        one => one == part,
    }
}

/// The expression whose value that of `node` is, past its parentheses and
/// the left operands of a comma.
fn comma_result(ast: &Ast, node: Node) -> Node {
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
fn is_value_operator(ast: &Ast, node: Node) -> bool {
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

/// Whether the expression `node` is a `&&`.
fn is_and(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandToken
}

/// The expression `node` with the parentheses, `!` and `satisfies` around it,
/// each of the same value, and what holds that.
fn outside_value(ast: &Ast, node: Node) -> (Node, Node) {
    let mut child = node;
    let mut holder = node.parent(ast);
    while matches!(
        holder.kind(ast),
        SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
    ) {
        child = holder;
        holder = holder.parent(ast);
    }
    (child, holder)
}

/// Whether the value of the expression `node` goes into no slot, and is taken by
/// what it is, whatever its type: the operand of an operator that gives a value
/// of its own (`+`, `===`, `typeof`), or a template's.
fn is_looked_at(ast: &Ast, node: Node) -> bool {
    let (_, holder) = outside_value(ast, node);
    match holder.kind(ast) {
        SyntaxKind::TemplateSpan | SyntaxKind::TypeOfExpression => true,
        SyntaxKind::BinaryExpression => {
            let token = holder.operator_token(ast).kind(ast);
            super::expressions::makes_a_primitive(token)
                || (token.is_assignment_operator()
                    && !matches!(
                        token,
                        SyntaxKind::EqualsToken
                            | SyntaxKind::AmpersandAmpersandEqualsToken
                            | SyntaxKind::BarBarEqualsToken
                            | SyntaxKind::QuestionQuestionEqualsToken
                    ))
        }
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
