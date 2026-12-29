//! Assignment patterns (INT-059, D-377, D-378): an assignment whose target
//! is an object or an array literal (`[a, b] = [b, a]`, `({ a, b: o.p } =
//! v)`), as a statement, as a value and as a `for…of`'s head, each element
//! written to its target (a name, a property, an element, or a nested
//! pattern taken apart in turn).
//!
//! The contract has no pattern (upstream's parser lowers them before
//! inference), so a pattern is the statements that take the value apart,
//! as `patterns` builds a binding pattern's, and as JavaScript runs them:
//!
//! - the value is held once (`#pattern_<n>`, of TypeScript's type of the
//!   right operand, which the pattern takes apart, `checkDestructuringAssignment`);
//! - each element, in order, reads its property or its element of the held
//!   value as a binding pattern's element does (`patterns`' reads, one
//!   group of `dispatch`'s groups, a computed key and a read the value
//!   decides `pattern_reads`', an array pattern of another iterable a
//!   step at a time where something runs between its steps
//!   `pattern_steps`'; what those refuse is their recorded owners'), a
//!   default where the read is `undefined`;
//! - a target that is a property or an element has its receiver and key
//!   held before the read (`member_writes`' operands: JavaScript evaluates
//!   the target's reference before it takes the element, and before its
//!   iterator's step, `pattern_steps`), and is written
//!   as `=` writes it (`elements`' route, on the held operands);
//! - a name is written (`AssignLocal`, `AssignGlobal`) at its declared
//!   type, the value TypeScript's type of what the element writes: the
//!   read, viewed (`Narrowed`) as its flow type where the flow walk
//!   narrowed the element (`getFlowTypeOfDestructuring`), less `undefined`
//!   where a default replaces it;
//! - a nested pattern holds the value it takes apart: the read viewed as
//!   that type, or, with a default, the read less `undefined` or the
//!   default, of the union of their types.
//!
//! As a statement the assignment is a block of those statements; as a
//! value, a `Sequence` of the held value and the block, whose result is
//! the held value (JavaScript's value of the assignment is its right
//! operand, which TypeScript types the assignment by). The statements are
//! of the assignment's own level: a pattern nested deeper makes no deeper
//! tree, and its recursion takes a level of the tree's bound at each
//! pattern (`enter`).

use submilli_front_end::typed_ast::{GlobalKind, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Span, StmtId, Type};

use super::assignments::{TargetForm, target_form};
use super::dispatch::Temporary;
use super::expressions::{Assigned, skip_parentheses};
use super::patterns::{Declared, Held, PatternElement, Read, is_assignment_pattern};
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Checker, IterationUse, Node, SyntaxKind, TypeFacts, TypeFlags, TypeId};

impl Lowerer<'_, '_> {
    /// The assignment `node` whose target is a pattern, as a statement at
    /// `span`, at the current level: the block of the value held and the
    /// pattern's statements, a level below it.
    pub(super) fn lower_pattern_assignment(&mut self, node: Node, span: Span) -> Step<StmtId> {
        let statements = self.below(node, 1, |lowerer| {
            let mut statements = Vec::new();
            let mut into = Declared::Locals {
                kind: GlobalKind::Const,
                statements: &mut statements,
            };
            let held = lowerer.hold_assigned_value(node, &mut into)?;
            lowerer.destructure_assigned(node, &held, &mut into)?;
            Ok(statements)
        })?;
        self.push_stmt(TypedStmtKind::Block(statements), span)
    }

    /// The assignment `node` whose target is a pattern, used as a value,
    /// at the current level: `Sequence { const #pattern_n = value; { the
    /// pattern's statements } } #pattern_n`, its statements a level below
    /// it.
    pub(super) fn lower_pattern_assignment_value(
        &mut self,
        node: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.pattern_assignment_sequence(node, span);
        self.leave();
        let (stmts, result, ty) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The statements, the value and the type of
    /// [`Self::lower_pattern_assignment_value`], at its statements' level.
    fn pattern_assignment_sequence(
        &mut self,
        node: Node,
        span: Span,
    ) -> Step<(Vec<StmtId>, ExprId, Type)> {
        let mut stmts = Vec::with_capacity(2);
        let held = {
            let mut into = Declared::Locals {
                kind: GlobalKind::Const,
                statements: &mut stmts,
            };
            self.hold_assigned_value(node, &mut into)?
        };
        let writes = self.below(node, 1, |lowerer| {
            let mut writes = Vec::new();
            let mut into = Declared::Locals {
                kind: GlobalKind::Const,
                statements: &mut writes,
            };
            lowerer.destructure_assigned(node, &held, &mut into)?;
            Ok(writes)
        })?;
        stmts.push(self.push_stmt(TypedStmtKind::Block(writes), span)?);
        let result = self.read_pattern_value(node, &held)?;
        Ok((stmts, result, held.ty))
    }

    /// The right operand of the assignment `node` whose target is a
    /// pattern, held in `#pattern_<n>` (declared in `into`, its value a
    /// level below the current one), of TypeScript's type of it, which the
    /// pattern takes apart: a placeholder where the checker rejected the
    /// assignment (an error in the pattern, INT-026), which covers the
    /// pattern.
    fn hold_assigned_value(&mut self, node: Node, into: &mut Declared<'_>) -> Step<Held> {
        let ast = self.ast;
        let right = node.right(ast);
        let pattern = node.left(ast);
        let rejected = self.is_rejected_value(node, right)?;
        let mark = self.part_mark();
        let lowered = if rejected {
            self.rejected_placeholder(right)
        } else {
            self.lower_expression(right)
        };
        // A refused value hides nothing the pattern refuses for its
        // syntax: the pattern is searched (its defaults too).
        let (value, ty) = match lowered {
            Err(Stop::Refused) => {
                if self.is_rooted_since(mark)
                    && let Some(checked) = self.recorded_checker_type(skip_parentheses(ast, right))
                {
                    self.refuse_method_reads(pattern, checked)?;
                }
                self.report_unlowered_in_pattern(pattern)?;
                return Err(Stop::Refused);
            }
            lowered => lowered?,
        };
        let checked = match self.recorded_checker_type(skip_parentheses(ast, right)) {
            Some(checked) => checked,
            None if rejected => self.checker.error_type,
            // A defence: every lowered value has its record.
            None => return Err(self.refuse_kind(right)),
        };
        // A narrowed `this` is read as the subclass's instance it is
        // narrowed to (`receivers`), as a narrowed variable is.
        let viewed = self.narrowed_this_part(right);
        let checked = viewed.unwrap_or(checked);
        // A `this` narrowed to what is no subclass (`"y" in this`, twice,
        // I-450) is held at TypeScript's type of it, as a declaration's
        // pattern holds it (`patterns`): its class's fields read off it by
        // name, and the parts' (`generic_classes`' `refined_class`); one
        // viewed (a subclass's, an unreached part's) at its view, under a
        // `!` too (review round 2).
        let ty = match super::narrowed_this::this_through_commas(ast, right) {
            Some(operand)
                if viewed.is_some() || self.this_narrowed_to_no_subclass(operand)?.is_some() =>
            {
                self.lower_type_at(checked, operand)?
            }
            _ => ty,
        };
        let held = self.hold(node, value, ty, checked, into)?;
        self.note_unreached_held(right, &held);
        Ok(held)
    }

    /// The statements of the pattern of the assignment `node` that take
    /// apart the value `held`, each in `into`, at the current level.
    fn destructure_assigned(
        &mut self,
        node: Node,
        held: &Held,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let pattern = node.left(self.ast);
        self.enter(pattern)?;
        let destructured = self.destructure(pattern, held, into);
        self.leave();
        destructured
    }

    /// The statements of the assignment pattern `pattern` of a `for…of`'s
    /// head that take apart each value, held in `held` (the loop's fresh
    /// binding), into `into`, at the current level.
    pub(super) fn destructure_head(
        &mut self,
        pattern: Node,
        held: &Held,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        self.enter(pattern)?;
        let destructured = self.destructure(pattern, held, into);
        self.leave();
        destructured
    }

    /// Writes the read `read` of the assignment pattern's element
    /// `element` (its parts below the current level, unpushed) to its
    /// target, after its default where it has one, in `into`: a name, a
    /// property or an element, or a nested pattern taken apart.
    pub(super) fn write_read(
        &mut self,
        element: &PatternElement,
        read: Read,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let ast = self.ast;
        let target = element.target;
        if is_assignment_pattern(ast, target) {
            return self.write_nested(element, read, into);
        }
        // (A static field of a class named through the class is written as
        // its global, a name's: `write_form`.)
        match self.write_form(target) {
            TargetForm::Name => self.write_name(element, read, into),
            TargetForm::Member => self.write_member_target(element, read, into),
            // The pin's errors (TS2364, TS2701, TS1312): a pattern in
            // parentheses, any other expression.
            TargetForm::Pattern | TargetForm::Other => Err(self.refuse_target(target)),
        }
    }

    /// The element `element`'s write of `read` to a name: `target = value`
    /// (`AssignLocal`, `AssignGlobal`) at the name's declared type.
    fn write_name(
        &mut self,
        element: &PatternElement,
        read: Read,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let target = super::assignments::written_reference(self.ast, element.target);
        // (Read before an iterator's step where the operands are held.)
        if !element.operands_held {
            let Declared::Locals { statements, .. } = into else {
                return Err(self.refuse_kind(target));
            };
            self.guard_outer_target(target, statements)?;
        }
        let (assigned, ident) = self.assignment_target(target)?;
        let declared_ty = match &assigned {
            Assigned::Local(ty) | Assigned::Global(_, ty) | Assigned::Guarded(ty, _) => ty.clone(),
        };
        // The target's record: its declared type, which the checker does
        // not narrow at a write (`checkIdentifier` of an assignment target).
        let Some(declared) = self.recorded_checker_type(target) else {
            return Err(self.refuse_kind(target));
        };
        let (value, reached) = self.reach(|lowerer| {
            lowerer.written_value(element, read, (&declared_ty, declared), into)
        })?;
        self.note_pattern_store(element, value);
        let span = self.span(element.node)?;
        let statement =
            self.write_statement(element.node, assigned, ident, (value, reached), span)?;
        // (An assignment pattern's statements are locals'.)
        let Declared::Locals { statements, .. } = into else {
            return Err(self.refuse_kind(target));
        };
        statements.push(statement);
        Ok(())
    }

    /// The element `element`'s write of `read` to a property or an
    /// element: its receiver and key held first (JavaScript evaluates the
    /// target's reference before it takes the element, `member_writes`),
    /// then the value held and written as `=` writes it (`elements`'
    /// route, on the held operands).
    fn write_member_target(
        &mut self,
        element: &PatternElement,
        read: Read,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let target = super::assignments::written_reference(self.ast, element.target);
        let span = self.span(target)?;
        let mark = self.held_operands.len();
        let written = self.write_member_target_held(element, target, read, span, into);
        self.held_operands.truncate(mark);
        written
    }

    /// [`Self::write_member_target`] with its operands held until the
    /// write is lowered.
    fn write_member_target_held(
        &mut self,
        element: &PatternElement,
        target: Node,
        read: Read,
        span: Span,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let Declared::Locals { statements, .. } = into else {
            return Err(self.refuse_kind(target));
        };
        // (Held already where they run before an iterator's step.)
        if !element.operands_held {
            self.hold_operands(target, statements)?;
        }
        // The target's record: the type a write of it is checked against.
        let Some(declared) = self.recorded_checker_type(target) else {
            return Err(self.refuse_kind(target));
        };
        let declared_ty = self.lower_type_at(declared, target)?;
        // (A generic part's member of an unreached `this`, viewed at its
        // constraints: the value written and the default must be of it,
        // I-475.)
        if self.is_unreached_retyped(target) {
            let written = self.element_written_type(element, read.checked);
            self.check_unreached_write(target, written)?;
            if let Some(default) = element.default
                && let Some(default) =
                    self.recorded_checker_type(skip_parentheses(self.ast, default))
            {
                self.check_unreached_write(target, default)?;
            }
        }
        let read_checked = read.checked;
        let value = self.written_value(element, read, (&declared_ty, declared), into)?;
        self.note_pattern_store(element, value);
        let ty = self.expression_type(value)?;
        let held = self.hold(element.node, value, ty, declared, into)?;
        let temporary = Temporary {
            name: held.name,
            ty: held.slot,
        };
        let Declared::Locals { statements, .. } = into else {
            return Err(self.refuse_kind(target));
        };
        // (The value's type a redeclared static's write is checked by,
        // `static_copies`.)
        self.pattern_targets
            .insert(target, (*element, read_checked));
        let written = self.write_member(target, &temporary, span, statements);
        self.pattern_targets.remove(&target);
        written
    }

    /// Notes the value `value` the element `element` writes as a store of
    /// row `missing-read-storage` where the rule decided it is one
    /// (`stored_reads`' `is_pattern_store`), or one into a reference
    /// TypeScript narrows nothing of (`is_unnarrowed_pattern_store`): the
    /// post-pass takes its missing value as `undefined`, as a plain
    /// store's. (An element with a default or a rest is neither: the
    /// rule notes no such element as one whose read may find no value.)
    fn note_pattern_store(&mut self, element: &PatternElement, value: ExprId) {
        if self.is_pattern_store(element.node) || self.is_unnarrowed_pattern_store(element.node) {
            self.missing_facts.storage_stores.insert(value);
        }
    }

    /// The value the element `element` writes to a target of the type
    /// `target` (the checker's `target_checked`), pushed at the value's
    /// level: its default where the read is `undefined`
    /// (`patterns`' `defaulted`), else the read; the read as it is where
    /// it is a value of the target (less `undefined`, past a default),
    /// else viewed as TypeScript's type of what the element writes
    /// ([`Self::element_written_type`], its flow type), which is one.
    /// (The flow type is asked only there: each query walks the flow
    /// graph again, as the check did.)
    fn written_value(
        &mut self,
        element: &PatternElement,
        read: Read,
        (target, target_checked): (&Type, TypeId),
        into: &mut Declared<'_>,
    ) -> Step<ExprId> {
        let at = element.node;
        if let Some(default) = element.default {
            self.checker.begin_query();
            let present = self.checker.get_non_undefined_type(read.checked);
            let present = if self.checker.is_type_assignable_to(present, target_checked) {
                present
            } else {
                self.element_written_type(element, read.checked)
            };
            // The read past its default is written at the target's type,
            // which converts no generic function (D-339's fail-safe).
            let present_ty = self.lower_type_at(present, at)?;
            self.refuse_generic_flow(at, (&present_ty, present), (target, target_checked))?;
            // The choice into a function's own local is of the type
            // TypeScript narrows it to, where the read and the default
            // cannot be `undefined`: a missing read in the default reaches
            // a place of no `undefined`, and the local holds it, as `q =
            // xs[5]`'s does (I-705).
            if let Some(narrowed) =
                self.narrowed_by_default(element.target, present, default, target_checked)
            {
                let narrowed_ty = self.lower_type_at(narrowed, at)?;
                return self.defaulted(
                    at,
                    read,
                    default,
                    (&narrowed_ty, narrowed),
                    Some(present),
                    into,
                );
            }
            return self.defaulted(
                at,
                read,
                default,
                (target, target_checked),
                Some(present),
                into,
            );
        }
        if self.is_value_of(at, (&read.ty, read.checked), (target, target_checked))? {
            let span = self.span(at)?;
            return self.below(at, 1, |lowerer| lowerer.push_expr(read.kind, span, read.ty));
        }
        let written = self.element_written_type(element, read.checked);
        let written_ty = self.lower_type_at(written, at)?;
        // The pin's error (TS2322) where it is no value of the target,
        // which covers the element.
        if !self.is_value_of(at, (&written_ty, written), (target, target_checked))? {
            return Err(self.refuse_kind(at));
        }
        self.viewed(at, read, (&written_ty, written), into)
    }

    /// The element `element`'s nested pattern, which takes apart its read
    /// `read`, after its default where it has one: the value held, of
    /// TypeScript's type of what the element writes, or, with a default,
    /// of the union of that and the default's type (the value is one or
    /// the other), then taken apart.
    fn write_nested(
        &mut self,
        element: &PatternElement,
        read: Read,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let at = element.node;
        let written = self.element_written_type(element, read.checked);
        let (value, checked) = match element.default {
            None => {
                let written_ty = self.lower_type_at(written, at)?;
                let value = self.viewed(at, read, (&written_ty, written), into)?;
                (value, written)
            }
            Some(default) => {
                let Some(default_checked) =
                    self.recorded_checker_type(skip_parentheses(self.ast, default))
                else {
                    return Err(self.refuse_kind(default));
                };
                self.checker.begin_query();
                let union = self.checker.get_union_type(&[written, default_checked]);
                let union_ty = self.lower_type_at(union, at)?;
                let value =
                    self.defaulted(at, read, default, (&union_ty, union), Some(written), into)?;
                (value, union)
            }
        };
        let ty = self.expression_type(value)?;
        let held = self.hold(at, value, ty, checked, into)?;
        let pattern = element.target;
        self.enter(pattern)?;
        let destructured = self.destructure(pattern, &held, into);
        self.leave();
        destructured
    }

    /// The type of an element's choice between its present read, of the
    /// type `present`, and its default `default`, written to `written`, a
    /// function's own local that holds a read itself
    /// (`is_holding_local_target`), where its type `target` names
    /// `undefined` and neither the read nor the default can be
    /// `undefined`: the target's less `undefined`, the type TypeScript
    /// narrows the local to by the assignment (`getAssignedType`'s
    /// `getTypeWithDefault`, reduced by `getAssignmentReducedType`); else
    /// none (the target's own is the choice's: a place of the rule, or a
    /// reference TypeScript narrows nothing of, takes a missing default as
    /// `undefined`).
    fn narrowed_by_default(
        &mut self,
        written: Node,
        present: TypeId,
        default: Node,
        target: TypeId,
    ) -> Option<TypeId> {
        if !self.is_holding_local_target(written) {
            return None;
        }
        let default_checked = self.recorded_checker_type(skip_parentheses(self.ast, default))?;
        // (A read or a default that may be `undefined` is not assignable to
        // the target less `undefined`, below. An `any` or `unknown`
        // default is TypeScript's own reading, no narrowing: the choice
        // `getTypeWithDefault` makes of it is `any`, or `unknown`, not the
        // target less `undefined`.)
        let open = TypeFlags::ANY | TypeFlags::UNKNOWN;
        if !self.checker_names_undefined(target)
            || self.checker.ty(default_checked).flags.intersects(open)
        {
            return None;
        }
        self.checker.begin_query();
        let narrowed = self.checker.get_non_undefined_type(target);
        (self.checker.is_type_assignable_to(present, narrowed)
            && self
                .checker
                .is_type_assignable_to(default_checked, narrowed))
        .then_some(narrowed)
    }

    /// TypeScript's type of what the assignment pattern's element
    /// `element` writes, from its read's type `read`: an array's element's
    /// flow type of the destructuring (`getFlowTypeOfDestructuring`) of the
    /// read less `undefined` where it has a default
    /// (`checkArrayLiteralDestructuringElementAssignment`); a property's
    /// flow type less `undefined` where a default replaces it
    /// (`checkObjectLiteralDestructuringPropertyAssignment`,
    /// `checkDestructuringAssignment`: a shorthand's default only where it
    /// cannot be `undefined`); a rest's, the read's.
    pub(super) fn element_written_type(
        &mut self,
        element: &PatternElement,
        read: TypeId,
    ) -> TypeId {
        let ast = self.ast;
        if element.rest {
            return read;
        }
        self.checker.begin_query();
        let strict = self.checker.strict_null_checks;
        let array = element.node.parent(ast).kind(ast) == SyntaxKind::ArrayLiteralExpression;
        if array {
            let assigned = if element.default.is_some() {
                self.checker
                    .get_type_with_facts(read, TypeFacts::NE_UNDEFINED)
            } else {
                read
            };
            return self
                .checker
                .get_flow_type_of_destructuring(element.node, assigned);
        }
        let flow = self
            .checker
            .get_flow_type_of_destructuring(element.node, read);
        let Some(default) = element.default else {
            return flow;
        };
        if !strict {
            return flow;
        }
        let removes = element.node.kind(ast) != SyntaxKind::ShorthandPropertyAssignment
            || self
                .recorded_checker_type(skip_parentheses(ast, default))
                .is_some_and(|default| {
                    !self
                        .checker
                        .has_type_facts(default, TypeFacts::IS_UNDEFINED)
                });
        if removes {
            self.checker
                .get_type_with_facts(flow, TypeFacts::NE_UNDEFINED)
        } else {
            flow
        }
    }

    /// TypeScript's type of the assignment pattern's rest element
    /// `element`, at `index` of a pattern of `held`: an object rest's, the
    /// value's properties less those the pattern names (`getRestType`); an
    /// array rest's, the tuples' remaining elements where every value is a
    /// tuple, else an array of the iterated type
    /// (`checkArrayLiteralDestructuringElementAssignment`).
    pub(super) fn assigned_rest_type(
        &mut self,
        element: &PatternElement,
        held: &Held,
        index: usize,
    ) -> Step<TypeId> {
        let ast = self.ast;
        let pattern = element.node.parent(ast);
        self.checker.begin_query();
        if pattern.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            let names: Vec<Node> = pattern
                .properties(ast)
                .iter()
                .filter(|property| property.kind(ast) != SyntaxKind::SpreadAssignment)
                .map(|property| property.name(ast))
                .collect();
            let symbol = self.checker.ty(held.checked).symbol;
            let rest = self.checker.get_rest_type(held.checked, &names, symbol);
            return Ok(rest);
        }
        let position = i32::try_from(index).map_err(|_| self.refuse_kind(element.node))?;
        let source = held.checked;
        if self
            .checker
            .every_type(source, &mut |checker: &mut Checker, t: TypeId| {
                checker.is_tuple_type(t)
            })
        {
            return Ok(self
                .checker
                .map_type(source, &mut |checker: &mut Checker, t: TypeId| {
                    checker.slice_tuple_type(t, position, 0)
                }));
        }
        let undefined = self.checker.undefined_type;
        let iterated = self.checker.get_iterated_type_or_element_type(
            IterationUse::DESTRUCTURING,
            source,
            undefined,
            Node::NIL,
            false,
        );
        // A defence: TypeScript iterates what an array pattern takes apart
        // (TS2488 otherwise).
        if iterated.is_nil() {
            return Err(self.refuse_kind(element.node));
        }
        Ok(self.checker.create_array_type(iterated))
    }
}
