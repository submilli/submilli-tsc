//! `switch` (INT-055, D-359, D-367): the contract's `Switch`, which the
//! back end runs as JavaScript runs one where no clause runs into the next:
//! the discriminant once, each clause's labels compared with `===` in the
//! order of the source (a `default` among them is taken where none
//! matches), the first match's body, a `break` there ending the `switch`
//! and a `continue` passing it to the loop around it.
//!
//! - **Clauses** that share one body (`case 1: case 2: …`, each but the
//!   last with no statement) are one `TypedSwitchCase` of their labels in
//!   order ([`Group`]). A label spelled as a literal (a string, a number,
//!   a sign and a number, `true`, `false`, `null`, `undefined`, a member of
//!   an enum) is the contract's literal value; any other is an `Expr`
//!   label, compared as `#switch_n === label` with the discriminant held in
//!   a `const` (`#switch_<n>`) before the `switch`, as the back end runs
//!   the comparison, and the label's one value where the checker typed it
//!   a unit type (`literal`).
//! - **A clause that runs into the next** (TypeScript's meaning, D-190; one
//!   whose statements end in no `break`, `continue`, `return` or `throw`,
//!   [`ends_in_jump`], or a `default` that shares a body with a `case`)
//!   cannot be the contract's case, whose body the back end ends with a
//!   jump to the end of the `switch`. Such a `switch` is a dispatch of the
//!   clause's place and a run of the clauses from it ([`Form::RunsOn`]):
//!   `{ let #case_n = <n>; switch (d) { case …: #case_n = i; … default:
//!   #case_n = j; } switch (0) { default: { if (#case_n <= 0) { … } if
//!   (#case_n <= 1) { … } … } } }`, where the second `switch` is the frame
//!   a `break` of a clause ends, as the source's `switch` is.
//! - **Scopes.** JavaScript's case block is one scope; the contract's case
//!   bodies are a scope each, in which the back end binds what a clause
//!   declares. A use of a name one clause declares from another clause,
//!   or from a label, is refused ([`Lowerer::note_clause_scopes`], owner
//!   INT-072): a variable's use may run before its declaration (a jump to
//!   a later clause skips it), and a function, which JavaScript creates
//!   where the case block starts, is bound in its clause alone; a member
//!   of an enum a clause declares read outside it too (I-127, owner
//!   EXT-001, which owns an enum's variable).
//! - **Exhaustiveness** (row `exhaustive-switch`, O-101; the engine's rule
//!   reads it): a `switch` with no `default` whose cases TypeScript finds
//!   match every value (`isExhaustiveSwitchStatement`) puts its
//!   discriminant in `exhaustive_switches`; any other with no `default`
//!   records what its cases leave unmatched ([`Lowerer::unmatched`]).
//!
//! Each clause's narrowing is the checker's, read by read (`narrowing`):
//! no `NarrowRegion` is built.

use submilli_front_end::narrowing::LiteralValue;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{
    BinOp, EnumVariantPayload, ExprId, Ident, Span, StmtId, Type, TypedSwitchCase,
    TypedSwitchValue, UnOp, UnmatchedCases,
};

use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step, Stop};
use super::statements::sibling;
use crate::prelude::{
    Ast, FlowSwitchClauseData, FxHashMap, ModifierFlags, Node, SymbolFlags, SymbolId, SyntaxKind,
    TypeData, TypeFlags, TypeId,
};

/// The role of the `const` that holds a `switch`'s discriminant where a
/// label is compared with it at run time, `#switch_<n>`.
pub(super) const SWITCH_TEMPORARY: &str = "switch";

/// The role of the `let` that holds the place of the clause a `switch`
/// that runs on from clause to clause starts at, `#case_<n>`.
pub(super) const CASE_TEMPORARY: &str = "case";

/// Clauses that share one body: each but the last has no statement.
struct Group {
    /// The clauses before the last, in the order of the source, each of no
    /// statement.
    heads: Vec<Node>,
    /// The last clause, whose statements are the group's body.
    body: Node,
    /// Whether one of them is the `default`.
    has_default: bool,
}

impl Group {
    /// The group's clauses, in order.
    fn clauses(&self) -> impl Iterator<Item = Node> + '_ {
        self.heads.iter().copied().chain(std::iter::once(self.body))
    }

    /// The labels of the group's `case` clauses, in order.
    fn labels(&self, ast: &Ast) -> Vec<Node> {
        self.clauses()
            .filter(|clause| clause.kind(ast) == SyntaxKind::CaseClause)
            .map(|clause| clause.expression(ast))
            .collect()
    }
}

/// The clauses `clauses` grouped by the bodies they share.
fn groups(ast: &Ast, clauses: &[Node]) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut current: Vec<Node> = Vec::new();
    let last = clauses.len().saturating_sub(1);
    for (index, clause) in clauses.iter().enumerate() {
        if clause.statements(ast).is_empty() && index != last {
            current.push(*clause);
            continue;
        }
        let heads = std::mem::take(&mut current);
        let has_default = heads
            .iter()
            .chain(std::iter::once(clause))
            .any(|clause| clause.kind(ast) == SyntaxKind::DefaultClause);
        groups.push(Group {
            heads,
            body: *clause,
            has_default,
        });
    }
    groups
}

/// Whether the statements of `clause` end in a jump (`break`, `continue`,
/// `return`, `throw`, or a block whose statements do): what no run of the
/// clause leaves by its end. Any other clause may run into the next one,
/// which the lowering then runs after it ([`Form::RunsOn`]); a clause that
/// cannot is run so too, to the same effect.
fn ends_in_jump(ast: &Ast, clause: Node) -> bool {
    let mut last = clause.statements(ast).last();
    while let Some(statement) = last {
        match statement.kind(ast) {
            SyntaxKind::BreakStatement
            | SyntaxKind::ContinueStatement
            | SyntaxKind::ReturnStatement
            | SyntaxKind::ThrowStatement => return true,
            SyntaxKind::Block => last = statement.statements(ast).last(),
            _ => return false,
        }
    }
    false
}

/// How a `switch` is lowered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// The contract's `Switch`: no clause runs into the next.
    Direct,
    /// A dispatch of the place of the clause the `switch` starts at, then
    /// the clauses from it on in a frame of `break`.
    RunsOn,
}

impl Form {
    /// The form of the `switch` of the groups `groups`: the contract's
    /// `Switch` where no group runs into the next, no `default` shares a
    /// body with a `case` and there is one `default` at most (a second is
    /// the pin's error, TS1113, whose program is lowered too, INT-026, and
    /// whose bodies all stay in the tree).
    fn of(ast: &Ast, groups: &[Group]) -> Self {
        let last = groups.len().saturating_sub(1);
        let runs_on = groups.iter().enumerate().any(|(index, group)| {
            let into_next = index < last && !ends_in_jump(ast, group.body);
            into_next || (group.has_default && !group.heads.is_empty())
        });
        let defaults = groups.iter().filter(|group| group.has_default).count();
        if runs_on || defaults > 1 {
            Self::RunsOn
        } else {
            Self::Direct
        }
    }

    /// How many levels the `switch` of the dispatch is below the
    /// statement: one where a block holds it (a held discriminant, or the
    /// form that runs on), none otherwise.
    fn inner(self, held: bool) -> u32 {
        u32::from(held || self == Self::RunsOn)
    }
}

/// The discriminant held in `#switch_<n>`.
struct Held {
    statement: StmtId,
    value: ExprId,
    name: Ident,
    ty: Type,
}

/// A lowered group: its labels' values and its body.
struct Lowered {
    values: Vec<TypedSwitchValue>,
    body: StmtId,
    has_default: bool,
    span: Span,
}

/// The names each `case` clause of the `switch`es lowered so far declares,
/// each with the positions of its clause's statements (from the first's
/// `pos` to the last's `end`): a use of one outside them may run before its
/// declaration (JavaScript's case block is one scope).
#[derive(Default)]
pub(super) struct ClauseScopes {
    declared: FxHashMap<SymbolId, ClauseName>,
}

/// A name a `case` clause declares.
#[derive(Clone, Copy)]
struct ClauseName {
    /// The positions of the clause's statements.
    start: i32,
    end: i32,
    /// Whether it is a function's, which JavaScript creates where the case
    /// block starts (any clause may call it), where a variable's, an
    /// enum's or a class's is in its temporal dead zone until its
    /// declaration runs.
    hoisted: bool,
}

impl<'l> Lowerer<'l, '_> {
    /// `switch` (the module's comment): each part lowered whatever another
    /// gives, so a refusal in one hides none in another.
    pub(super) fn lower_switch(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let clauses: Vec<Node> = statement.case_block(ast).clauses(ast).nodes(ast).to_vec();
        let groups = groups(ast, &clauses);
        // A name of a clause used outside it: the shared form, every name
        // of the case block declared in a block around the `switch`
        // (`guarded`), after the held discriminant, which reads the names
        // around the `switch`.
        let shared = self.is_shared_switch(statement);
        if !shared {
            self.note_clause_scopes(&groups);
        }
        let needs_hold = shared
            || groups
                .iter()
                .flat_map(|group| group.labels(ast))
                .any(|label| !self.is_literal_label(label));
        let form = Form::of(ast, &groups);
        let inner = form.inner(needs_hold);
        let discriminant_node = statement.expression(ast);
        // A level below the `switch` of the dispatch, or below the hold's
        // `const` (`lower_expression` enters its node's level).
        let discriminant = self.sibling_unit(discriminant_node, |lowerer| {
            lowerer.below(statement, inner, |lowerer| {
                lowerer.lower_expression(discriminant_node)
            })
        })?;
        let held = match (needs_hold, &discriminant) {
            (true, Some((value, ty))) => {
                let (value, ty) = (*value, ty.clone());
                Some(self.below(statement, 1, |lowerer| {
                    lowerer.hold_discriminant(discriminant_node, value, ty)
                })?)
            }
            _ => None,
        };
        // The case block's names, in a scope of the block around the
        // `switch` that holds them, then the labels and bodies, in the
        // order of the source.
        let guards = self.clause_guards_mark();
        if shared {
            self.enter_scope();
        }
        let hoisted = if shared {
            sibling(self.below(statement, 1, |lowerer| lowerer.hoist_case_block(&groups)))
        } else {
            Ok(Some(Vec::new()))
        };
        let lowered = self.lower_groups(statement, &groups, (form, inner), held.as_ref());
        if shared {
            self.leave_scope();
            self.end_clause_guards(guards);
        }
        let (Some((discriminant, discriminant_ty)), Some(lowered), Some(hoisted)) =
            (discriminant, lowered?, hoisted?)
        else {
            return Err(Stop::Refused);
        };
        // A held discriminant is read where the `switch` reads it.
        let discriminant = match &held {
            Some(held) => self.below(statement, inner.saturating_add(1), |lowerer| {
                lowerer.read_held_discriminant(discriminant_node, held)
            })?,
            None => discriminant,
        };
        let held_value = held.as_ref().map(|held| held.value);
        let parts = Parts {
            statement,
            discriminant,
            discriminant_ty,
            held,
            hoisted,
        };
        let switch = match form {
            Form::Direct => self.direct_switch(parts, lowered),
            Form::RunsOn => self.switch_that_runs_on(parts, lowered),
        }?;
        if let Some(value) = held_value
            && !self.typed_ast.exhaustive_switches.contains(&discriminant)
        {
            self.missing_facts.checked_discriminants.insert(value);
        }
        Ok(switch)
    }

    /// Each group's labels, then its body, of a `switch` of the form
    /// `form` whose dispatch is `inner` levels below its statement: `None`
    /// where one is refused (the rest are still lowered).
    fn lower_groups(
        &mut self,
        statement: Node,
        groups: &[Group],
        (form, inner): (Form, u32),
        held: Option<&Held>,
    ) -> Step<Option<Vec<Lowered>>> {
        let ast = self.ast;
        let mut lowered = Some(Vec::with_capacity(groups.len()));
        // A body's block is a level below the `switch` that holds it, or,
        // where the clauses run on, under its `if` of the frame's block.
        let body_levels = match form {
            Form::Direct => inner.saturating_add(1),
            Form::RunsOn => 4,
        };
        for group in groups {
            let mut values = Some(Vec::new());
            for label in group.labels(ast) {
                match sibling(self.lower_label(statement, label, inner, held))? {
                    Some(value) => {
                        if let Some(values) = &mut values {
                            values.push(value);
                        }
                    }
                    None => values = None,
                }
            }
            let clause = group.body;
            let body = sibling(self.below(statement, body_levels, |lowerer| {
                lowerer.lower_block(clause)
            }))?;
            let span = self.group_span(group)?;
            match (values, body, lowered.as_mut()) {
                (Some(values), Some(body), Some(lowered)) => lowered.push(Lowered {
                    values,
                    body,
                    has_default: group.has_default,
                    span,
                }),
                _ => lowered = None,
            }
        }
        Ok(lowered)
    }

    /// The span of a group, from its first clause to its last.
    fn group_span(&self, group: &Group) -> Step<Span> {
        let first = group.heads.first().copied().unwrap_or(group.body);
        let start = self.span(first)?;
        let end = self.span(group.body)?;
        Ok(Span {
            end: end.end,
            ..start
        })
    }

    /// `const #switch_n = d;` at the current level, `d` a level below.
    fn hold_discriminant(&mut self, node: Node, value: ExprId, ty: Type) -> Step<Held> {
        let span = self.span(node)?;
        let name = self.temporary(SWITCH_TEMPORARY, span);
        let statement = self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: ty.clone(),
                value,
                doc: None,
            },
            span,
        )?;
        Ok(Held {
            statement,
            value,
            name,
            ty,
        })
    }

    /// A read of the held discriminant, at the discriminant's span.
    fn read_held_discriminant(&mut self, node: Node, held: &Held) -> Step<ExprId> {
        let span = self.span(node)?;
        self.push_expr(
            TypedExprKind::LocalRef {
                ident: held.name.clone(),
                boxed: false,
            },
            span,
            held.ty.clone(),
        )
    }

    /// Whether the label `label` is spelled as a literal, which the
    /// contract's literal values hold: a string, a number or a sign and a
    /// number, `true`, `false`, `null`, `undefined`, or a member of an
    /// enum.
    fn is_literal_label(&self, label: Node) -> bool {
        let ast = self.ast;
        let label = skip_parentheses(ast, label);
        match label.kind(ast) {
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword => true,
            SyntaxKind::PrefixUnaryExpression => {
                label.operator(ast) == SyntaxKind::MinusToken
                    && label.operand(ast).kind(ast) == SyntaxKind::NumericLiteral
            }
            SyntaxKind::Identifier => self.is_undefined(label),
            // (A member of an enum of a case block of the shared form is
            // read after the test of the enum's flag, `guarded`: an `Expr`
            // label.)
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => self
                .expression_facts(label)
                .and_then(|facts| facts.symbol)
                .is_some_and(|symbol| {
                    let data = self.checker.sym(symbol);
                    data.flags.intersects(SymbolFlags::ENUM_MEMBER)
                        && self.guard_at(label, data.parent).is_none()
                }),
            _ => false,
        }
    }

    /// The value of the label `label`, of a `switch` `inner` levels below
    /// its statement: a literal value ([`Self::is_literal_label`]), or an
    /// `Expr` label compared with the held discriminant `held`.
    fn lower_label(
        &mut self,
        statement: Node,
        label: Node,
        inner: u32,
        held: Option<&Held>,
    ) -> Step<TypedSwitchValue> {
        let span = self.span(label)?;
        // A literal label is a value of the `switch`'s, which the tree holds
        // no node of: lowered a level below the `switch`, no deeper than a
        // case's body (`lower_expression` enters its node's level).
        if self.is_literal_label(label) {
            let (value, _) =
                self.below(statement, inner, |lowerer| lowerer.lower_expression(label))?;
            return self.literal_value(label, value, span);
        }
        // Any other is two levels below the `switch`: its comparison holds
        // it.
        let (value, _) = self.below(statement, inner.saturating_add(1), |lowerer| {
            lowerer.lower_expression(label)
        })?;
        // A discriminant is held wherever a label is no literal, unless it
        // was refused or covered: that error is the root.
        let Some(held) = held else {
            return Err(Stop::Refused);
        };
        let read = self.below(statement, inner.saturating_add(2), |lowerer| {
            lowerer.read_held_discriminant(statement.expression(lowerer.ast), held)
        })?;
        let comparison = self.below(statement, inner.saturating_add(1), |lowerer| {
            lowerer.push_expr(
                TypedExprKind::Binary {
                    op: BinOp::Eq,
                    lhs: read,
                    rhs: value,
                },
                span,
                Type::Boolean,
            )
        })?;
        Ok(TypedSwitchValue::Expr {
            label: value,
            comparison,
            literal: self.unit_value(label),
            span,
        })
    }

    /// The contract's literal value of the literal label `label`, lowered
    /// as `value`.
    fn literal_value(&mut self, label: Node, value: ExprId, span: Span) -> Step<TypedSwitchValue> {
        let kind = self.expression(value)?.kind.clone();
        Ok(match &kind {
            TypedExprKind::String(value) => TypedSwitchValue::String {
                value: value.clone(),
                span,
            },
            TypedExprKind::Number(value) => TypedSwitchValue::Number {
                value: *value,
                span,
            },
            TypedExprKind::Unary {
                op: UnOp::Neg,
                operand,
            } => match self.expression(*operand)?.kind {
                TypedExprKind::Number(value) => TypedSwitchValue::Number {
                    value: -value,
                    span,
                },
                _ => return Err(self.refuse_kind(label)),
            },
            TypedExprKind::Boolean(value) => TypedSwitchValue::Boolean {
                value: *value,
                span,
            },
            TypedExprKind::Null => TypedSwitchValue::Null { span },
            TypedExprKind::Undefined => TypedSwitchValue::Undefined { span },
            TypedExprKind::NumberEnumMember {
                enum_mangled,
                variant,
                value,
            } => TypedSwitchValue::Enum {
                enum_name: enum_mangled.clone(),
                member: variant.clone(),
                value: EnumVariantPayload::Number(*value),
                span,
            },
            TypedExprKind::StringEnumMember {
                enum_mangled,
                variant,
                value,
            } => TypedSwitchValue::Enum {
                enum_name: enum_mangled.clone(),
                member: variant.clone(),
                value: EnumVariantPayload::String(value.clone()),
                span,
            },
            // A defence: a literal's lowering is one of these.
            _ => return Err(self.refuse_kind(label)),
        })
    }

    /// The one value the checker's type of the label `label` holds, where
    /// it is a unit type (TypeScript's `isUnitType`): what an `Expr`
    /// label's `literal` is.
    fn unit_value(&mut self, label: Node) -> Option<LiteralValue> {
        let t = self.recorded_checker_type(skip_parentheses(self.ast, label))?;
        self.checker.begin_query();
        let t = self.checker.get_regular_type_of_literal_type(t);
        if !self.checker.is_unit_type(t) {
            return None;
        }
        let checker = &*self.checker;
        let flags = checker.ty(t).flags;
        if flags.intersects(TypeFlags::NULL) {
            return Some(LiteralValue::Null);
        }
        if flags.intersects(TypeFlags::UNDEFINED) {
            return Some(LiteralValue::Undefined);
        }
        if t == checker.true_type || t == checker.regular_true_type {
            return Some(LiteralValue::Boolean(true));
        }
        if t == checker.false_type || t == checker.regular_false_type {
            return Some(LiteralValue::Boolean(false));
        }
        match &checker.ty(t).data {
            TypeData::Literal(literal) => match literal.value.as_ref()? {
                crate::prelude::LiteralValue::Number(number) => {
                    Some(LiteralValue::Number(LiteralF64(number.0)))
                }
                crate::prelude::LiteralValue::String(text) => {
                    Some(LiteralValue::String(crate::sources::literal_text(text)))
                }
                crate::prelude::LiteralValue::PseudoBigInt(value) => {
                    Some(LiteralValue::BigInt(value.to_string()))
                }
                crate::prelude::LiteralValue::Bool(value) => Some(LiteralValue::Boolean(*value)),
            },
            _ => None,
        }
    }
}

/// The parts of a lowered `switch` its forms build from.
struct Parts {
    statement: Node,
    discriminant: ExprId,
    discriminant_ty: Type,
    held: Option<Held>,
    /// The declarations of the case block's names of the shared form,
    /// after the held discriminant.
    hoisted: Vec<StmtId>,
}

impl Lowerer<'_, '_> {
    /// [`Form::Direct`]: the contract's `Switch`, in a block after the held
    /// discriminant where one is held.
    fn direct_switch(&mut self, parts: Parts, lowered: Vec<Lowered>) -> Step<StmtId> {
        let statement = parts.statement;
        let span = self.span(statement)?;
        let mut cases = Vec::with_capacity(lowered.len());
        // (One `default` at most: `Form::of`.)
        let mut default = None;
        for group in lowered {
            if group.has_default {
                default = Some(group.body);
            } else {
                cases.push(TypedSwitchCase {
                    values: group.values,
                    body: group.body,
                    span: group.span,
                });
            }
        }
        let inner = u32::from(parts.held.is_some());
        let switch = self.below(statement, inner, |lowerer| {
            lowerer.switch_statement(
                statement,
                (parts.discriminant, parts.discriminant_ty),
                cases,
                default,
            )
        })?;
        match parts.held {
            Some(held) => {
                let mut block = vec![held.statement];
                block.extend(parts.hoisted);
                block.push(switch);
                self.push_stmt(TypedStmtKind::Block(block), span)
            }
            // (The shared form holds its discriminant.)
            None => Ok(switch),
        }
    }

    /// [`Form::RunsOn`]: the place of the clause the `switch` starts at,
    /// dispatched into `#case_n`, then the clauses from it on in the frame
    /// a `break` ends.
    fn switch_that_runs_on(&mut self, parts: Parts, lowered: Vec<Lowered>) -> Step<StmtId> {
        let statement = parts.statement;
        let span = self.span(statement)?;
        let count = lowered.len();
        let place_name = self.temporary(CASE_TEMPORARY, span);
        // `let #case_n = <count>`: no clause, where none matches.
        let start = self.below(statement, 1, |lowerer| {
            let none = lowerer.below(statement, 1, |lowerer| {
                lowerer.push_expr(TypedExprKind::Number(place(count)), span, Type::Number)
            })?;
            lowerer.push_stmt(
                TypedStmtKind::Let {
                    name: place_name.clone(),
                    ty: Type::Number,
                    value: none,
                    boxed: false,
                    doc: None,
                },
                span,
            )
        })?;
        // The dispatch: each group's labels set its place.
        let mut cases = Vec::with_capacity(count);
        let mut default = None;
        let mut runs = Vec::with_capacity(count);
        for (index, group) in lowered.into_iter().enumerate() {
            // (A group of the `default` and of `case`s sets its place from
            // either.)
            // (The first `default` is the one JavaScript would take; a
            // second is the pin's error, TS1113.)
            if group.has_default && default.is_none() {
                default = Some(self.set_place(statement, &place_name, index, group.span)?);
            }
            if !group.values.is_empty() || !group.has_default {
                let set = self.set_place(statement, &place_name, index, group.span)?;
                cases.push(TypedSwitchCase {
                    values: group.values,
                    body: set,
                    span: group.span,
                });
            }
            runs.push((index, group.body, group.span));
        }
        let dispatch = self.below(statement, 1, |lowerer| {
            lowerer.switch_statement(
                statement,
                (parts.discriminant, parts.discriminant_ty),
                cases,
                default,
            )
        })?;
        // The frame: `if (#case_n <= i) { <the clause's body> }` each.
        let frame = self.below(statement, 1, |lowerer| {
            lowerer.frame_of_runs(statement, &place_name, runs)
        })?;
        let mut block = vec![start];
        block.extend(parts.held.map(|held| held.statement));
        block.extend(parts.hoisted);
        block.extend([dispatch, frame]);
        self.push_stmt(TypedStmtKind::Block(block), span)
    }

    /// `{ #case_n = index; }`, the body of a dispatch's case, two levels
    /// below the `switch` statement.
    fn set_place(
        &mut self,
        statement: Node,
        place_name: &Ident,
        index: usize,
        span: Span,
    ) -> Step<StmtId> {
        self.below(statement, 2, |lowerer| {
            let write = lowerer.below(statement, 1, |lowerer| {
                let value = lowerer.below(statement, 1, |lowerer| {
                    lowerer.push_expr(TypedExprKind::Number(place(index)), span, Type::Number)
                })?;
                lowerer.push_stmt(
                    TypedStmtKind::AssignLocal {
                        ident: place_name.clone(),
                        target_ty: Type::Number,
                        value,
                        boxed: false,
                        narrowed_shadow_ty: None,
                    },
                    span,
                )
            })?;
            lowerer.push_stmt(TypedStmtKind::Block(vec![write]), span)
        })
    }

    /// `switch (0) { default: { if (#case_n <= i) { … } … } }` at the
    /// current level, of the group bodies `runs`.
    fn frame_of_runs(
        &mut self,
        statement: Node,
        place_name: &Ident,
        runs: Vec<(usize, StmtId, Span)>,
    ) -> Step<StmtId> {
        let span = self.span(statement)?;
        let body = self.below(statement, 1, |lowerer| {
            let mut tests = Vec::with_capacity(runs.len());
            for (index, body, group_span) in runs {
                let test = lowerer.below(statement, 1, |lowerer| {
                    let condition = lowerer.below(statement, 1, |lowerer| {
                        let (place_read, bound) = lowerer.below(statement, 1, |lowerer| {
                            let read = lowerer.push_expr(
                                TypedExprKind::LocalRef {
                                    ident: place_name.clone(),
                                    boxed: false,
                                },
                                group_span,
                                Type::Number,
                            )?;
                            let bound = lowerer.push_expr(
                                TypedExprKind::Number(place(index)),
                                group_span,
                                Type::Number,
                            )?;
                            Ok((read, bound))
                        })?;
                        lowerer.push_expr(
                            TypedExprKind::Binary {
                                op: BinOp::Le,
                                lhs: place_read,
                                rhs: bound,
                            },
                            group_span,
                            Type::Boolean,
                        )
                    })?;
                    lowerer.push_stmt(
                        TypedStmtKind::If {
                            condition,
                            then_block: body,
                            else_block: None,
                        },
                        group_span,
                    )
                })?;
                tests.push(test);
            }
            lowerer.push_stmt(TypedStmtKind::Block(tests), span)
        })?;
        let discriminant = self.below(statement, 1, |lowerer| {
            lowerer.push_expr(TypedExprKind::Number(0.0), span, Type::Number)
        })?;
        self.push_stmt(
            TypedStmtKind::Switch {
                discriminant,
                discriminant_ty: Type::Number,
                cases: Vec::new(),
                default: Some(body),
                unmatched: None,
            },
            span,
        )
    }

    /// The `Switch` of the source's `switch` `statement` at the current
    /// level: with no `default`, what its cases leave unmatched, or its
    /// discriminant among the exhaustive ones.
    fn switch_statement(
        &mut self,
        statement: Node,
        (discriminant, discriminant_ty): (ExprId, Type),
        cases: Vec<TypedSwitchCase>,
        default: Option<StmtId>,
    ) -> Step<StmtId> {
        let span = self.span(statement)?;
        let unmatched = match default {
            Some(_) => None,
            None => self.unmatched(statement, &discriminant_ty)?,
        };
        let is_exhaustive = default.is_none() && unmatched.is_none();
        let default = if is_exhaustive && self.may_match_no_clause(statement.expression(self.ast)) {
            // (A value TypeScript rules out matches none of the cases of all it
            // knows of, and a function that ends there gives none.)
            let end = if self.ends_without_a_result(statement) {
                vec![self.return_of_nothing(statement, span)?]
            } else {
                Vec::new()
            };
            Some(self.push_stmt(TypedStmtKind::Block(end), span)?)
        } else {
            if is_exhaustive {
                self.keep_exhaustive_switch(discriminant);
            }
            default
        };
        self.push_stmt(
            TypedStmtKind::Switch {
                discriminant,
                discriminant_ty,
                cases,
                default,
                unmatched,
            },
            span,
        )
    }

    /// The `return` of the `undefined` that a function gives past the `switch`
    /// `statement`, by a value TypeScript rules out: of any type, as that one is.
    fn return_of_nothing(&mut self, statement: Node, span: Span) -> Step<StmtId> {
        self.enter(statement)?;
        let value = self.below(statement, 2, |lowerer| {
            lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
        });
        let value = value.and_then(|value| self.value_of_any_type(statement, value));
        self.leave();
        self.push_stmt(TypedStmtKind::Return(Some(value?)), span)
    }

    /// What the cases of the `switch` `statement`, which has no `default`,
    /// leave unmatched, by TypeScript's criteria: `None` where its cases
    /// match every value (`isExhaustiveSwitchStatement`); otherwise the
    /// values the discriminant holds where no case matched (the implicit
    /// `default`'s narrowing, `narrowTypeBySwitchOnDiscriminant` of the
    /// discriminant's type), or, for a discriminant property of a union
    /// read off no reference (`f().kind`), the union's members it leaves
    /// (`narrowTypeBySwitchOnDiscriminantProperty`); the property's name
    /// (`[i]` for an element) where it is a discriminant of a union read
    /// off a reference (`isDiscriminantProperty`, `isNarrowableReference`);
    /// and whether the discriminant is a `typeof` value (the expression,
    /// or a name declared of its type, the checker's `typeofType`).
    fn unmatched(
        &mut self,
        statement: Node,
        discriminant_ty: &Type,
    ) -> Step<Option<UnmatchedCases>> {
        let ast = self.ast;
        self.checker.begin_query();
        let discriminant = skip_parentheses(ast, statement.expression(ast));
        if self.checker.is_exhaustive_switch_statement(statement) {
            return Ok(None);
        }
        // (TypeScript's type of one it rules values of out, `ruled_out`: the
        // program is told of its missing cases by that.)
        let Some(checked) = self.typescript_type(discriminant) else {
            return Err(self.refuse_kind(discriminant));
        };
        // The binder's flow of the implicit `default` (`binder.go`'s
        // `createFlowSwitchClause(preSwitchCaseFlow, node, 0, 0)`): an
        // empty clause range, which the narrowing takes as the `default`.
        let data = FlowSwitchClauseData {
            switch_statement: statement,
            clause_start: 0,
            clause_end: 0,
        };
        let (values, discriminant_key) = match self.discriminant_property(discriminant) {
            Some(DiscriminantProperty {
                key,
                read_off: ReadOff::Reference,
                ..
            }) => {
                let values = self
                    .checker
                    .narrow_type_by_switch_on_discriminant(checked, &data);
                (values, Some(key))
            }
            Some(DiscriminantProperty {
                receiver,
                read_off: ReadOff::Value,
                ..
            }) => {
                let values = self.checker.narrow_type_by_switch_on_discriminant_property(
                    None,
                    receiver,
                    discriminant,
                    &data,
                );
                (values, None)
            }
            None => (
                self.checker
                    .narrow_type_by_switch_on_discriminant(checked, &data),
                None,
            ),
        };
        let is_none_left = self.checker.ty(values).flags.intersects(TypeFlags::NEVER);
        if is_none_left && self.ruled_out_type(discriminant).is_some() {
            return Ok(None);
        }
        let values = self.lower_type_at(values, discriminant)?;
        let reads_typeof = self.reads_typeof(discriminant);
        Ok(Some(UnmatchedCases {
            values,
            discriminant_key,
            discriminant_ty: discriminant_ty.clone(),
            reads_typeof,
        }))
    }

    /// Where the discriminant `discriminant` reads a discriminant property
    /// of a union (TypeScript's `isDiscriminantProperty` of the receiver's
    /// type): the receiver's type, the key (a property's name, or `[i]` for
    /// an element at a number), and whether the receiver is a reference
    /// (`isNarrowableReference`).
    fn discriminant_property(&mut self, discriminant: Node) -> Option<DiscriminantProperty> {
        let ast = self.ast;
        if !matches!(
            discriminant.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return None;
        }
        let receiver = discriminant.expression(ast);
        let receiver_ty = self.recorded_checker_type(skip_parentheses(ast, receiver))?;
        self.checker.begin_query();
        if !self
            .checker
            .ty(receiver_ty)
            .flags
            .intersects(TypeFlags::UNION)
        {
            return None;
        }
        let (name, named) = self.checker.get_accessed_property_name(discriminant);
        if !named || !self.checker.is_discriminant_property(receiver_ty, &name) {
            return None;
        }
        let text = crate::sources::literal_text(ast.names.text(&name));
        let key = if discriminant.kind(ast) == SyntaxKind::ElementAccessExpression
            && crate::prelude::is_numeric_literal_name(&text)
        {
            format!("[{text}]")
        } else {
            text
        };
        let read_off = if crate::prelude::is_narrowable_reference(ast, receiver) {
            ReadOff::Reference
        } else {
            ReadOff::Value
        };
        Some(DiscriminantProperty {
            receiver: receiver_ty,
            key,
            read_off,
        })
    }

    /// Whether the discriminant `discriminant` is a `typeof` value: the
    /// expression, or a name of a variable declared of its type.
    fn reads_typeof(&mut self, discriminant: Node) -> bool {
        let ast = self.ast;
        if discriminant.kind(ast) == SyntaxKind::TypeOfExpression {
            return true;
        }
        if discriminant.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let Some(symbol) = self
            .expression_facts(discriminant)
            .and_then(|facts| facts.symbol)
        else {
            return false;
        };
        if !self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::VARIABLE)
        {
            return false;
        }
        self.checker.begin_query();
        let declared = self.checker.get_type_of_symbol(symbol);
        declared == self.checker.typeof_type
    }
}

/// A discriminant that reads a discriminant property of a union.
struct DiscriminantProperty {
    /// The receiver's type, the union.
    receiver: TypeId,
    /// The property's name, or `[i]` for an element at a number.
    key: String,
    read_off: ReadOff,
}

/// What a discriminant property is read off.
enum ReadOff {
    /// A reference (`isNarrowableReference`), which TypeScript narrows.
    Reference,
    /// Any other value (`f().kind`).
    Value,
}

/// The place of the group `index`, as a number of the tree.
fn place(index: usize) -> f64 {
    u32::try_from(index).map_or(f64::from(u32::MAX), f64::from)
}

// ----------------------------------------------------------------------
// The scope of a clause's names
// ----------------------------------------------------------------------

impl Lowerer<'_, '_> {
    /// The declarations of the shared form's case block, at the current
    /// level (a block's statements around the `switch`): each name of a
    /// clause's `let` or `const` guarded, of its slot and its flag, each
    /// enum's flag (`guarded`), a use in its own clause after its
    /// declaration untested; then each function of a clause bound and
    /// its closure created, as JavaScript creates it where the case block
    /// starts, its uses of the case block's names tested wherever they
    /// stand (`closures`' `open_case_block`).
    fn hoist_case_block(&mut self, groups: &[Group]) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let mut statements = Vec::new();
        let mut functions = Vec::new();
        for clause in groups.iter().map(|group| group.body) {
            let clause_statements = clause.statements(ast);
            let Some(last) = clause_statements.last() else {
                continue;
            };
            let end = last.end(ast);
            for statement in clause_statements.iter() {
                // A `var` is refused with its names (row `var`), as
                // `note_clause_scopes` has it.
                if statement.kind(ast) == SyntaxKind::VariableStatement
                    && super::script::binding_kind(ast, statement.declaration_list(ast)).is_none()
                {
                    self.refuse_declarations(statement);
                }
                let kind = super::guarded::GuardKind::Clause {
                    start: statement.end(ast),
                    end,
                };
                for declaration in super::guarded::clause_declarations(ast, statement) {
                    let symbol = self.checker.get_symbol_of_declaration(declaration);
                    if !symbol.is_some() {
                        continue;
                    }
                    match declaration.kind(ast) {
                        SyntaxKind::FunctionDeclaration => functions.push(declaration),
                        // (A merged enum's later part sets the flag its
                        // first declares.)
                        SyntaxKind::EnumDeclaration if self.is_hoisted(symbol) => {}
                        SyntaxKind::EnumDeclaration => {
                            let name =
                                crate::sources::literal_text(declaration.name(ast).text(ast));
                            self.declare_ready(
                                symbol,
                                declaration,
                                (name, None),
                                kind,
                                &mut statements,
                            )?;
                        }
                        _ => {
                            self.declare_guarded(symbol, declaration, kind, &mut statements)?;
                        }
                    }
                }
            }
        }
        self.open_case_block(&functions, &mut statements)?;
        Ok(statements)
    }

    /// Notes the names each group's body clause declares (its `let` and
    /// `const` names, its functions, its enums but a `const enum`, whose
    /// members are their values anywhere, and its classes), with the text
    /// of its statements.
    fn note_clause_scopes(&mut self, groups: &[Group]) {
        let ast = self.ast;
        for clause in groups.iter().map(|group| group.body) {
            let statements = clause.statements(ast);
            let (Some(first), Some(last)) = (statements.first(), statements.last()) else {
                continue;
            };
            let (start, end) = (first.pos(ast), last.end(ast));
            for statement in statements.iter() {
                // A `let` or `const` the lowering refuses for its syntax
                // (`var`) is refused with its names from the
                // start, as a block's are for its closures (`closures`'
                // `note_pending`): a use from an earlier clause is that
                // error's.
                if statement.kind(ast) == SyntaxKind::VariableStatement
                    && super::script::binding_kind(ast, statement.declaration_list(ast)).is_none()
                {
                    self.refuse_declarations(statement);
                }
                let declarations: Vec<Node> = match statement.kind(ast) {
                    // (Each name of a pattern too, `patterns`.)
                    SyntaxKind::VariableStatement => {
                        super::patterns::named_declarations(ast, statement.declaration_list(ast))
                    }
                    SyntaxKind::EnumDeclaration
                        if statement
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::CONST) =>
                    {
                        Vec::new()
                    }
                    SyntaxKind::FunctionDeclaration
                    | SyntaxKind::EnumDeclaration
                    | SyntaxKind::ClassDeclaration => vec![statement],
                    _ => Vec::new(),
                };
                for declaration in declarations {
                    let symbol = self.checker.get_symbol_of_declaration(declaration);
                    if symbol.is_some() {
                        let hoisted = declaration.kind(ast) == SyntaxKind::FunctionDeclaration;
                        let name = ClauseName {
                            start,
                            end,
                            hoisted,
                        };
                        self.clause_scopes.declared.insert(symbol, name);
                    }
                }
            }
        }
    }

    /// Where `node` uses `symbol`, a name a `case` clause declares, from
    /// outside the clause's statements: the refusal (owner INT-072), which
    /// for a member of an enum `member` names (I-127) is EXT-001's, the
    /// owner of an enum's variable.
    pub(super) fn check_clause_scope(
        &mut self,
        node: Node,
        symbol: SymbolId,
        (named, member): (Node, Option<&str>),
    ) -> Step<()> {
        let ast = self.ast;
        let Some(declared) = self.clause_scopes.declared.get(&symbol).copied() else {
            return Ok(());
        };
        if declared.start <= node.pos(ast) && node.end(ast) <= declared.end {
            return Ok(());
        }
        let name = crate::sources::literal_text(named.text(ast));
        let construct = match member {
            Some(member) => format!(
                "the enum member `{name}.{member}` read outside the `case` clause that declares the enum"
            ),
            None => format!("a use of `{name}` outside the `case` clause that declares it"),
        };
        let note = if declared.hoisted {
            format!(
                "the clauses of a `switch` share one scope, where JavaScript creates the function `{name}` when the `switch` starts, and the lowering binds it in its own clause; declare `{name}` before the `switch`"
            )
        } else {
            format!(
                "the clauses of a `switch` share one scope, and a jump to another clause skips the declaration of `{name}`, so this use may run before it; declare `{name}` before the `switch`"
            )
        };
        Err(self.refuse_with_note(node, &construct, note))
    }
}
