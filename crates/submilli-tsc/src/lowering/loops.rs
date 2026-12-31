//! The loops (INT-022, D-359, D-360): `while`, `do`…`while`, `for`,
//! `for…of` and `for…in`, each the contract's statement of its kind
//! (`While`, and `DoWhile`, `For` and `ForOf`, which the back end's
//! `desugar` turns into `while` loops), with `break` and `continue` in
//! their bodies (`statements`). Each part of a loop is lowered whatever
//! another gives, so a refusal in one hides none in another.
//!
//! A `for` is a scope of its own (`binder.go`'s, JavaScript's): the
//! locals its head declares are read in its condition, its update and
//! its body, and nowhere after it. The back end gives a `let` of the head
//! that a closure captures a binding of its own each pass (ECMA-262's
//! CreatePerIterationEnvironment, its `ReboxLocal`).
//!
//! A `for…of` binds its loop variable, of TypeScript's type of it (the
//! iterated type, `checkRightHandSideOfForOf`), in a scope around its
//! body. Its `ForOfKind` is how the back end iterates the value, which
//! its lowered type decides ([`for_of_kind`], upstream's
//! `classify_for_of_source`): an array, a tuple or a union of them by
//! index, any other value TypeScript iterates by its iterator. A value of
//! a type parameter (or of another type the contract keeps in the erased
//! slot) is viewed through its bound, as a member of it is read
//! (`calls::refined_by_bound`), and an intersection (or a bound that is
//! one) as its one part that is no object type (D-361). A head that names
//! a variable declared outside the loop (`for (x of xs)`) binds a fresh
//! `const` (`#element_<n>`) that the body's first statement writes to the
//! variable, after the next value is taken, as JavaScript evaluates such
//! a head on each pass; one that names a property or an element
//! (`for (o.p of xs)`) does so too, the target's receiver and key
//! evaluated after the value is taken, each pass, as `=` writes it
//! (`member_writes`' operands, INT-059). A head that is a pattern, a
//! declaration's or an assignment's (`for ([a, b] of pairs)`), binds a
//! fresh `const` too, which the body's first statements take apart
//! (`patterns`, INT-057, D-373; `assignment_patterns`, INT-059, D-378).
//!
//! A `for…in` is as upstream's parser lowers it since `00868ded` (row
//! `for-in`, the operator's O-57): the object held once in a `let`
//! (`#for_in_<n>`), and a `for…of` over `#for_in_n === undefined ||
//! #for_in_n === null ? [] : Object.keys(#for_in_n)`, the keys
//! JavaScript's `for…in` visits of an object of no enumerable inherited
//! property, in the runtime's key order, and none of a nullish value
//! (`Object.keys` takes an `unknown`); the keys are those the loop starts
//! with, so one the body deletes before it is reached is still visited
//! (row `for-in`, D-361). Each key is a string; where
//! TypeScript's type of the loop variable is narrower
//! (`getTypeForVariableLikeDeclaration`'s `for…in` branch:
//! `Extract<keyof T, string>` of a generic object), a declared variable is
//! of it, and the loop is over the keys viewed as an array of it (I-611).

use submilli_front_end::typed_ast::{GlobalKind, TypedExprKind, TypedStmtKind};
use submilli_front_end::{
    BinOp, BindingKind, ExprId, ForOfKind, Ident, MemberKey, Span, StmtId, Type, TypeKind,
    ValueKind,
};

use super::assignments::{TargetForm, target_form};
use super::calls::Method;
use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step, Stop, binding_kind, present};
use super::statements::sibling;
use crate::prelude::{IterationUse, Node, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId};

/// The role of the fresh `const` a `for…of` or a `for…in` binds where its
/// head names a variable declared outside the loop, `#element_<n>` (the
/// validator tells it by it).
pub(super) const ELEMENT_TEMPORARY: &str = "element";

/// The role of the `let` that holds a `for…in`'s object, `#for_in_<n>`.
pub(super) const FOR_IN_OBJECT_TEMPORARY: &str = "for_in";

/// What a `for…of`'s or a `for…in`'s head binds.
enum Head {
    /// A `let` or `const` of one name, `declaration`.
    Declared {
        kind: BindingKind,
        declaration: Node,
    },
    /// A variable declared outside the loop, or a property or an element,
    /// `target`, which each pass writes.
    Outside { target: Node },
    /// An assignment pattern, `target`, which each pass takes apart
    /// (INT-059).
    AssignedPattern { target: Node },
    /// A `let` or `const` of a pattern (`for (const [k, v] of …)`), the
    /// declaration `declaration`, whose names each pass binds (INT-057).
    Pattern {
        kind: BindingKind,
        declaration: Node,
    },
}

impl<'l> Lowerer<'l, '_> {
    /// `while`: its condition, then its body.
    pub(super) fn lower_while(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let expression = statement.expression(ast);
        let condition =
            self.sibling_unit(expression, |lowerer| lowerer.lower_condition(expression))?;
        let body = sibling(self.lower_body(statement.statement(ast)))?;
        let (Some(condition), Some(body)) = (condition, body) else {
            return Err(Stop::Refused);
        };
        let span = self.span(statement)?;
        self.push_stmt(TypedStmtKind::While { condition, body }, span)
    }

    /// `do`…`while`: its body, then its condition, as the source has them.
    pub(super) fn lower_do(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let body = sibling(self.lower_body(statement.statement(ast)))?;
        let expression = statement.expression(ast);
        let condition =
            self.sibling_unit(expression, |lowerer| lowerer.lower_condition(expression))?;
        let (Some(body), Some(condition)) = (body, condition) else {
            return Err(Stop::Refused);
        };
        let span = self.span(statement)?;
        self.push_stmt(TypedStmtKind::DoWhile { body, condition }, span)
    }

    /// `for`: its head's declarations or expression, its condition, its
    /// update and its body, in the scope of the `for`.
    pub(super) fn lower_for(&mut self, statement: Node) -> Step<StmtId> {
        self.enter_scope();
        let lowered = self.lower_for_in_its_scope(statement);
        self.leave_scope();
        lowered
    }

    fn lower_for_in_its_scope(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let init = sibling(self.lower_for_initializer(statement.initializer(ast)))?;
        let condition = match present(statement.condition(ast)) {
            Some(condition) => self
                .sibling_unit(condition, |lowerer| lowerer.lower_condition(condition))?
                .map(Some),
            None => Some(None),
        };
        let update = match present(statement.incrementor(ast)) {
            Some(update) => self
                .sibling_unit(update, |lowerer| lowerer.lower_for_effect(update))?
                .map(Some),
            None => Some(None),
        };
        let body = sibling(self.lower_body(statement.statement(ast)))?;
        let (Some(init), Some(condition), Some(update), Some(body)) =
            (init, condition, update, body)
        else {
            return Err(Stop::Refused);
        };
        let span = self.span(statement)?;
        self.push_stmt(
            TypedStmtKind::For {
                init,
                condition,
                update,
                body,
            },
            span,
        )
    }

    /// A `for`'s initializer: a `let` or `const` per declarator (the
    /// contract's `init` holds one statement each), an expression
    /// evaluated for its effect, or nothing. Each statement is a level
    /// below the `for`. Where a declarator is refused, the names the list
    /// declares are noted refused: a read of one is that error's.
    fn lower_for_initializer(&mut self, initializer: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let Some(initializer) = present(initializer) else {
            return Ok(Vec::new());
        };
        if initializer.kind(ast) != SyntaxKind::VariableDeclarationList {
            return Ok(vec![self.lower_for_effect(initializer)?]);
        }
        let lowered = self.lower_for_declarations(initializer);
        if lowered.is_err() {
            self.refuse_declarations(initializer);
        }
        lowered
    }

    fn lower_for_declarations(&mut self, list: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        // `var` (row `var`, PRF-001) and `using` are refused as their
        // statements are.
        let kind = binding_kind(ast, list).ok_or_else(|| self.refuse_syntax_kind(list))?;
        // A closure of one declarator may read a later one.
        self.note_pending_head(list);
        let declarations = list.declarations(ast).nodes(ast);
        let mut lowered = Vec::with_capacity(declarations.len());
        for declaration in declarations.iter() {
            lowered.extend(self.below(declaration, 1, |lowerer| {
                lowerer.lower_declared_locals(kind, declaration)
            })?);
        }
        Ok(lowered)
    }

    /// A `for`'s initializer or update that is an expression: the
    /// statement of its effect, a level below the `for`.
    fn lower_for_effect(&mut self, expression: Node) -> Step<StmtId> {
        let span = self.span(expression)?;
        self.below(expression, 1, |lowerer| {
            lowerer.lower_effect(expression, span)
        })
    }

    /// A `for…of` or `for…in` whose head's names a closure of the iterated
    /// value or the object reads (I-283): the loop in a block after the
    /// names' guarded declarations (`guarded`), whose flags nothing sets,
    /// as JavaScript's scope of the iterated value never initializes them.
    /// Any other loop is `lower`'s alone.
    pub(super) fn lower_loop_with_head(
        &mut self,
        statement: Node,
        lower: fn(&mut Self, Node) -> Step<StmtId>,
    ) -> Step<StmtId> {
        if !self.is_guarded_head(statement) {
            return lower(self, statement);
        }
        let span = self.span(statement)?;
        let statements = self.below(statement, 1, |lowerer| {
            let mut statements = lowerer.declare_head_guards(statement)?;
            let lowered = lower(lowerer, statement);
            // (A refused iterated value leaves them guarded.)
            lowerer.end_head_guards(statement);
            statements.push(lowered?);
            Ok(statements)
        })?;
        self.push_stmt(TypedStmtKind::Block(statements), span)
    }

    /// `for…of`: the iterated value, then the loop variable bound in a
    /// scope around the body.
    pub(super) fn lower_for_of(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        // `for await` iterates an async iterable, of an async function
        // (rows `async` and `generators`, PRF-001).
        let modifier = statement.await_modifier(ast);
        if modifier.is_some() {
            return Err(self.refuse_syntax_kind(modifier));
        }
        // A head of no declarator (`for (var of xs)`) is the pin's error at
        // it (TS1123), which covers the loop: the checker checks nothing of
        // it.
        let head = statement.initializer(ast);
        if head.kind(ast) == SyntaxKind::VariableDeclarationList
            && head.declarations(ast).nodes(ast).is_empty()
        {
            return Err(self.refuse_kind(head));
        }
        // The head's binding first: one whose type is the checker's error
        // recovery covers the loop, which is left out whole (INT-026).
        let mark = self.part_mark();
        let mut rooted = false;
        let binding = match self.loop_head(statement) {
            Ok(head) => match self.for_of_binding(statement, &head) {
                Ok(binding) => Some(binding),
                Err(Stop::Covered) => {
                    self.refuse_declarations(statement.initializer(ast));
                    return Err(Stop::Covered);
                }
                Err(Stop::Refused) => {
                    rooted = self.is_rooted_since(mark);
                    None
                }
                Err(failure) => return Err(failure),
            },
            Err(Stop::Refused | Stop::Covered) => None,
            Err(failure) => return Err(failure),
        };
        // A read of a name the head declares is the head's error; of one
        // whose type is rooted at a refused alias alone, which the fixed
        // program lowers, a rooted use, as of a parameter so stopped
        // (I-546).
        if rooted {
            self.refuse_stopped_declarations(statement.initializer(ast));
        } else if binding.is_none() {
            self.refuse_declarations(statement.initializer(ast));
        }
        let expression = statement.expression(ast);
        let iterated = self.sibling_unit(expression, |lowerer| lowerer.lower_iterated(expression));
        // The head's names are the loop's from here on.
        self.end_head_guards(statement);
        let iterated = iterated?;
        self.enter_scope();
        let lowered = self.lower_for_of_in_its_scope(statement, binding, iterated);
        self.leave_scope();
        lowered
    }

    fn lower_for_of_in_its_scope(
        &mut self,
        statement: Node,
        binding: Option<LoopBinding>,
        iterated: Option<(ExprId, Type)>,
    ) -> Step<StmtId> {
        if let Some(LoopBinding {
            variable: LoopVariable::Declared(symbol),
            ty,
            ..
        }) = &binding
        {
            self.bind_local(*symbol, ty.clone());
        }
        let body = sibling(self.lower_head_and_body(statement, binding.as_ref()))?;
        let (Some((iter, iter_ty)), Some(binding), Some(body)) = (iterated, binding, body) else {
            return Err(Stop::Refused);
        };
        let kind = for_of_kind(&iter_ty);
        let span = self.span(statement)?;
        self.push_stmt(
            TypedStmtKind::ForOf {
                binding_kind: binding.kind,
                name: binding.name,
                element_ty: binding.ty,
                iter,
                body,
                kind,
            },
            span,
        )
    }

    /// What the head of the `for…of` or `for…in` `statement` binds, by its
    /// syntax.
    fn loop_head(&mut self, statement: Node) -> Step<Head> {
        let ast = self.ast;
        let initializer = statement.initializer(ast);
        if initializer.kind(ast) == SyntaxKind::VariableDeclarationList {
            let Some(kind) = binding_kind(ast, initializer) else {
                // `var` (row `var`, PRF-001) and `using`.
                self.refuse_declarations(initializer);
                return Err(self.refuse_syntax_kind(initializer));
            };
            // The pin's grammar has one declarator, of no initializer
            // (TS1188, TS1189, TS1190): a defence.
            let declarations = initializer.declarations(ast).nodes(ast);
            let (Some(declaration), 1) = (declarations.first(), declarations.len()) else {
                self.refuse_declarations(initializer);
                return Err(self.refuse_kind(initializer));
            };
            // A `for…in`'s pattern is the pin's error at it (TS2491),
            // which covers it.
            let pattern = super::patterns::is_pattern(ast, declaration.name(ast));
            if pattern && statement.kind(ast) == SyntaxKind::ForInStatement {
                self.refuse_declarations(initializer);
                return Err(self.refuse_kind(declaration));
            }
            if declaration.initializer(ast).is_some() || declaration.type_(ast).is_some() {
                self.refuse_declarations(initializer);
                return Err(self.refuse_kind(declaration));
            }
            let kind = match kind {
                GlobalKind::Let => BindingKind::Let,
                GlobalKind::Const => BindingKind::Const,
            };
            // A pattern (row `nested-destructuring`, INT-057).
            if pattern {
                return Ok(Head::Pattern { kind, declaration });
            }
            return Ok(Head::Declared { kind, declaration });
        }
        match target_form(ast, initializer) {
            // A variable, a property or an element written each pass.
            // (Under `!` too, which writes what it asserts, I-195.)
            TargetForm::Name | TargetForm::Member => Ok(Head::Outside {
                target: super::assignments::written_reference(ast, initializer),
            }),
            // A `for…in`'s pattern is the pin's error at it (TS2491),
            // which covers it.
            TargetForm::Pattern if statement.kind(ast) == SyntaxKind::ForInStatement => {
                Err(self.refuse_kind(initializer))
            }
            TargetForm::Pattern => Ok(Head::AssignedPattern {
                target: initializer,
            }),
            TargetForm::Other => Err(self.refuse_target(initializer)),
        }
    }

    /// The iterated value `expression` of a `for…of`, and its type: a
    /// generic value (of a type parameter's type, or of one built from one:
    /// `T & { tag?: 1 }`, `T[K]`, a conditional type's) viewed through its
    /// bound ([`Self::iteration_bound`]); then an intersection, or a union
    /// that holds one, viewed as the parts TypeScript iterates it by
    /// ([`iterated_parts`]: `number[] & { tag?: 1 }` as its array), an
    /// intersection of more than one such part, or a value whose bound
    /// the contract keeps in the erased slot too, iterated as it is, by its
    /// own iterator (INT-072, D-455).
    fn lower_iterated(&mut self, expression: Node) -> Step<(ExprId, Type)> {
        let ((mut value, mut value_ty), mut reached) =
            self.reach(|lowerer| lowerer.lower_expression(expression))?;
        let Some(checked) = self.recorded_checker_type(expression) else {
            return Err(self.refuse_kind(expression));
        };
        if is_viewed_through_bound(&value_ty) {
            super::calls::covered_view(&value_ty)?;
            // A bound the contract still keeps in the erased slot: the value
            // iterated by its own iterator (INT-072, D-455).
            let Some(refined) = self.iteration_bound(expression, checked, value_ty.clone())? else {
                return Ok((value, value_ty));
            };
            value = self.view_iterated(expression, value, &refined, reached)?;
            value_ty = refined;
            reached = reached.saturating_add(1);
        }
        match iterated_parts(&value_ty) {
            Parts::Whole => Ok((value, value_ty)),
            Parts::View(parts) => {
                let viewed = Type::Refined {
                    original: Box::new(value_ty),
                    ty: Box::new(parts),
                };
                let view = self.view_iterated(expression, value, &viewed, reached)?;
                Ok((view, viewed))
            }
            // More than one part TypeScript iterates by (`number[] &
            // string[]`): the value is one object, iterated by its own
            // iterator (`for_of_kind`'s `Iterable`), as JavaScript iterates
            // it (INT-072, D-455).
            Parts::Several => Ok((value, value_ty)),
        }
    }

    /// TypeScript's bound of the generic iterated value `expression`, of
    /// the checker's type `checked` and the lowered type `value_ty`, as the
    /// refinement of `value_ty` its view casts to: the base constraint, or,
    /// where that is none or a type parameter, the apparent type
    /// (`getApparentType`: a generic mapped type's `Readonly<T>` of a `T
    /// extends number[]` is a `readonly number[]`); a generic mapped type
    /// the bound is or holds as a union member is taken as its apparent
    /// type too (D-364). None where the contract still keeps the bound in
    /// the erased slot: the value is iterated as it is (INT-072, D-455).
    fn iteration_bound(
        &mut self,
        expression: Node,
        checked: TypeId,
        value_ty: Type,
    ) -> Step<Option<Type>> {
        self.checker.begin_query();
        let constraint = self.checker.get_base_constraint_of_type(checked);
        let bound = if constraint.is_some()
            && !self
                .checker
                .ty(constraint)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        {
            constraint
        } else {
            self.checker.get_apparent_type(checked)
        };
        let bound = self.apparent_generic_members(bound);
        let lowered = self.lower_type_at(bound, expression)?;
        if is_viewed_through_bound(&lowered) {
            return Ok(None);
        }
        let refined = Type::Refined {
            original: Box::new(value_ty),
            ty: Box::new(lowered),
        };
        if let Err(exceeded) = submilli_front_end::type_size::check(&refined) {
            let span = self.span(expression)?;
            return Err(Stop::Failed(
                super::types::TypeLimit::from(exceeded).into_failure(Some(span)),
            ));
        }
        Ok(Some(refined))
    }

    /// The bound `bound`, or the union of its members, with each that is
    /// still generic (a generic mapped type a base constraint keeps)
    /// taken as its apparent type, which TypeScript iterates it by.
    fn apparent_generic_members(&mut self, bound: TypeId) -> TypeId {
        let members = match &self.checker.ty(bound).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => return self.apparent_if_generic(bound),
        };
        let apparent: Vec<TypeId> = members
            .iter()
            .map(|member| self.apparent_if_generic(*member))
            .collect();
        if apparent == members {
            bound
        } else {
            self.checker.get_union_type(&apparent)
        }
    }

    /// `t`'s apparent type where `t` is generic, else `t` (a primitive's
    /// apparent type is its wrapper interface, which no value iterates by).
    fn apparent_if_generic(&mut self, t: TypeId) -> TypeId {
        let generic = self.checker.ty(t).flags.intersects(TypeFlags::INSTANTIABLE)
            || self.checker.is_generic_object_type(t);
        if generic {
            self.checker.get_apparent_type(t)
        } else {
            t
        }
    }

    /// The view `viewed` of the iterated value `value`, built at the
    /// current level and entered `reached` levels below it: a `Cast` with
    /// no check at the value's level, the value a level below it.
    fn view_iterated(
        &mut self,
        expression: Node,
        value: ExprId,
        viewed: &Type,
        reached: u32,
    ) -> Step<ExprId> {
        let span = self.span(expression)?;
        self.sink(expression, reached, 1)?;
        self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: viewed.clone(),
                check: None,
            },
            span,
            viewed.clone(),
        )
    }

    /// The binding of the head `head` of the `for…of` `statement`: the
    /// declared name at TypeScript's type of it, which the loop's scope
    /// binds, or the fresh `const` that takes each value for the variable
    /// outside the loop, at the iterated type.
    fn for_of_binding(&mut self, statement: Node, head: &Head) -> Step<LoopBinding> {
        match *head {
            Head::Declared { kind, declaration } => {
                let ast = self.ast;
                let symbol = self.checker.get_symbol_of_declaration(declaration);
                let declared = self.checker.get_type_of_symbol(symbol);
                let name = declaration.name(ast);
                let ty = self.lower_head_type(statement, declared, name)?;
                Ok(LoopBinding {
                    kind,
                    name: self.ident(name)?,
                    ty,
                    variable: LoopVariable::Declared(symbol),
                })
            }
            Head::Outside { target } => {
                let iterated = self.iterated_type(statement)?;
                let ty = self.lower_head_type(statement, iterated, target)?;
                // Each value flows into the variable's slot, which the
                // write does not convert a generic function for: where the
                // slot is of another type than the values and they may
                // hold one, refused (D-339, I-278, INT-047).
                // (A property's or an element's record is of the type a
                // write of it is checked against.)
                let declared = self.expression_facts(target).map(|facts| {
                    match target_form(self.ast, target) {
                        TargetForm::Name => facts.declared,
                        _ => Some(facts.ty),
                    }
                });
                let declared = declared.flatten();
                let same = declared.is_some_and(|declared| {
                    declared == iterated || self.checker.is_type_identical_to(iterated, declared)
                });
                if !same && self.value_may_hold_generic(&ty, iterated) {
                    let name = self.source_text(target);
                    let construct = format!(
                        "a value of the type `{}`, which may hold a generic function, flowing into {}",
                        self.type_text(iterated),
                        super::kind_phrase(SyntaxKind::ForOfStatement),
                    );
                    let note = format!(
                        "each value is written to `{name}` with no conversion of a generic function at its type; declare the loop variable in the head (`for (const v of …)`) and assign `{name} = v` in the body"
                    );
                    return Err(self.refuse_with_note(target, &construct, note));
                }
                // (A generic part's member of an unreached `this`, viewed at
                // its constraints: each value must be one of it, I-475.)
                self.check_unreached_write(target, iterated)?;
                self.fresh_loop_binding(target, ty)
            }
            // The fresh `const` (`#element_<n>`) of the iterated type, which
            // the body's first statements take apart (INT-059).
            Head::AssignedPattern { target } => {
                let iterated = self.iterated_type(statement)?;
                let ty = self.lower_head_type(statement, iterated, target)?;
                let span = self.span(target)?;
                Ok(LoopBinding {
                    kind: BindingKind::Const,
                    name: self.temporary(ELEMENT_TEMPORARY, span),
                    ty,
                    variable: LoopVariable::AssignedPattern {
                        target,
                        checked: iterated,
                    },
                })
            }
            // The fresh `const` (`#element_<n>`) of TypeScript's type of
            // the declaration (the iterated type), which the body's first
            // statements take apart.
            Head::Pattern { kind, declaration } => {
                self.checker.begin_query();
                let checked = self.checker.get_type_for_binding_element_parent(
                    declaration,
                    crate::prelude::CheckMode::NORMAL,
                );
                if checked.is_nil() {
                    return Err(self.refuse_kind(declaration));
                }
                let ast = self.ast;
                let ty = self.lower_head_type(statement, checked, declaration.name(ast))?;
                let span = self.span(declaration.name(ast))?;
                let name = self.temporary(ELEMENT_TEMPORARY, span);
                Ok(LoopBinding {
                    kind: BindingKind::Const,
                    name,
                    ty,
                    variable: LoopVariable::Pattern {
                        kind,
                        declaration,
                        checked,
                    },
                })
            }
        }
    }

    /// The lowered type `t` of the head of the `for…of` `statement`, at
    /// `at`: where it has no lowering, the head is covered where the iterated
    /// value is, whose type an error made (INT-026), and refused where that
    /// one is for a part of its own (INT-117).
    fn lower_head_type(&mut self, statement: Node, t: TypeId, at: Node) -> Step<Type> {
        match self.lower_type(t) {
            Ok(Some(ty)) => {
                self.refuse_hidden_error_type(t, at)?;
                if self.is_value_decided(at, t) {
                    return Err(self.refuse_decided_value(at, t));
                }
                Ok(ty)
            }
            Ok(None) => {
                let iterated = statement.expression(self.ast);
                if self.is_mixed_node(iterated)? {
                    return Err(self.refuse_type_uncovered(at, t));
                }
                let covered = self.covering().is_within(self.span(iterated)?)
                    || match self.recorded_checker_type(iterated) {
                        Some(of) => self.covers_type_refusal(iterated, of)?,
                        None => false,
                    };
                if covered {
                    Err(Stop::Covered)
                } else {
                    Err(self.refuse_type(at, t))
                }
            }
            Err(exceeded) => {
                let span = self.span(at)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// The fresh `const` (`#element_<n>`) of a head that names a variable
    /// declared outside the loop, `target`, of the type `ty`.
    fn fresh_loop_binding(&mut self, target: Node, ty: Type) -> Step<LoopBinding> {
        let span = self.span(target)?;
        let name = self.temporary(ELEMENT_TEMPORARY, span);
        Ok(LoopBinding {
            kind: BindingKind::Const,
            name,
            ty,
            variable: LoopVariable::Outside(target),
        })
    }

    /// TypeScript's iterated type of the `for…of` `statement`, which its
    /// head's variable is assigned each pass (`checkRightHandSideOfForOf`,
    /// of the type the check recorded for the iterated value: no check
    /// again, and none of its errors).
    pub(super) fn iterated_type(&mut self, statement: Node) -> Step<TypeId> {
        // A value TypeScript iterates no type of: the pin's error (TS2488),
        // which covers the refusal.
        match self.iterated_checked(statement) {
            Some(iterated) => Ok(iterated),
            None => Err(self.refuse_kind(statement)),
        }
    }

    /// TypeScript's type of the values the `for…of` `statement` iterates,
    /// where it has one.
    pub(super) fn iterated_checked(&mut self, statement: Node) -> Option<TypeId> {
        let checked = self.recorded_checker_type(statement.expression(self.ast))?;
        self.checker.begin_query();
        let checked = self.checker.get_non_nullable_type(checked);
        let undefined = self.checker.undefined_type;
        let iterated = self.checker.get_iterated_type_or_element_type(
            IterationUse::FOR_OF,
            checked,
            undefined,
            Node::NIL,
            false,
        );
        (!iterated.is_nil()).then_some(iterated)
    }

    /// The body of a `for…of` or a `for…in` whose loop binds `binding`: the
    /// statement's body, or, where the head names a variable declared
    /// outside the loop, a block of the variable's write of the binding
    /// and the body. The body is lowered where the head is refused too
    /// (`binding` `None`).
    fn lower_head_and_body(
        &mut self,
        statement: Node,
        binding: Option<&LoopBinding>,
    ) -> Step<StmtId> {
        let ast = self.ast;
        let body = statement.statement(ast);
        if let Some(
            pattern @ LoopBinding {
                variable:
                    LoopVariable::Pattern {
                        kind,
                        declaration,
                        checked,
                    },
                ..
            },
        ) = binding
        {
            return self.lower_pattern_head_and_body(
                body,
                pattern,
                (*kind, *declaration, *checked),
            );
        }
        if let Some(
            pattern @ LoopBinding {
                variable: LoopVariable::AssignedPattern { target, checked },
                ..
            },
        ) = binding
        {
            return self.lower_assigned_pattern_head_and_body(body, pattern, (*target, *checked));
        }
        let Some((target, binding)) = binding.and_then(|binding| match binding.variable {
            LoopVariable::Outside(target) => Some((target, binding)),
            LoopVariable::Declared(_)
            | LoopVariable::Pattern { .. }
            | LoopVariable::AssignedPattern { .. } => None,
        }) else {
            return self.lower_body(body);
        };
        let span = self.span(body)?;
        self.below(body, 1, |lowerer| {
            let write = sibling(lowerer.below(target, 1, |lowerer| {
                lowerer.write_loop_binding(target, binding)
            }))?;
            let body = sibling(lowerer.lower_body(body))?;
            let (Some(write), Some(body)) = (write, body) else {
                return Err(Stop::Refused);
            };
            lowerer.push_stmt(TypedStmtKind::Block(vec![write, body]), span)
        })
    }

    /// The body `body` of a `for…of` whose head is a pattern, `declaration`
    /// of `kind`, of TypeScript's type `checked`: a block of the pattern's
    /// statements, which take apart the fresh binding `binding` and bind
    /// the names in the loop's scope, each pass (`patterns`), then the
    /// body.
    fn lower_pattern_head_and_body(
        &mut self,
        body: Node,
        binding: &LoopBinding,
        (kind, declaration, checked): (BindingKind, Node, TypeId),
    ) -> Step<StmtId> {
        let ast = self.ast;
        let span = self.span(body)?;
        let pattern = declaration.name(ast);
        let held = super::patterns::Held {
            name: binding.name.clone(),
            slot: binding.ty.clone(),
            ty: binding.ty.clone(),
            checked,
            global: None,
            scope: self.current_scope(),
        };
        let kind = match kind {
            BindingKind::Let => GlobalKind::Let,
            BindingKind::Const => GlobalKind::Const,
        };
        // A closure of one element's default may read a later name.
        self.note_pending_pattern(pattern);
        self.below(body, 1, |lowerer| {
            let mut statements = Vec::new();
            let destructured = lowerer.below(declaration, 1, |lowerer| {
                let mut into = super::patterns::Declared::Locals {
                    kind,
                    statements: &mut statements,
                };
                lowerer.destructure(pattern, &held, &mut into)
            });
            // A read of a name the pattern declares is its error.
            if destructured.is_err() {
                lowerer.refuse_declarations(declaration);
            }
            let destructured = sibling(destructured)?;
            let body = sibling(lowerer.lower_body(body))?;
            let (Some(()), Some(body)) = (destructured, body) else {
                return Err(Stop::Refused);
            };
            statements.push(body);
            lowerer.push_stmt(TypedStmtKind::Block(statements), span)
        })
    }

    /// The body `body` of a `for…of` whose head is an assignment pattern,
    /// `target`, of the iterated type `checked`: a block of the pattern's
    /// statements, which take apart the fresh binding `binding` and write
    /// its targets, each pass (`assignment_patterns`), then the body.
    fn lower_assigned_pattern_head_and_body(
        &mut self,
        body: Node,
        binding: &LoopBinding,
        (target, checked): (Node, TypeId),
    ) -> Step<StmtId> {
        let span = self.span(body)?;
        let held = super::patterns::Held {
            name: binding.name.clone(),
            slot: binding.ty.clone(),
            ty: binding.ty.clone(),
            checked,
            global: None,
            scope: self.current_scope(),
        };
        self.below(body, 1, |lowerer| {
            let mut statements = Vec::new();
            let destructured = lowerer.below(target, 1, |lowerer| {
                let mut into = super::patterns::Declared::Locals {
                    kind: GlobalKind::Const,
                    statements: &mut statements,
                };
                lowerer.destructure_head(target, &held, &mut into)
            });
            let destructured = sibling(destructured)?;
            let body = sibling(lowerer.lower_body(body))?;
            let (Some(()), Some(body)) = (destructured, body) else {
                return Err(Stop::Refused);
            };
            statements.push(body);
            lowerer.push_stmt(TypedStmtKind::Block(statements), span)
        })
    }

    /// The write of the fresh binding `binding` to the variable, the
    /// property or the element `target` the head names, at the current
    /// level, its value a level below: a name's assignment; a property's
    /// or an element's receiver and key held, then the write of the
    /// binding as `=` writes it (`member_writes`), a block.
    fn write_loop_binding(&mut self, target: Node, binding: &LoopBinding) -> Step<StmtId> {
        // (A static field of a class named through the class is written as
        // its global, a name's: `write_form`.)
        if self.write_form(target) == TargetForm::Member {
            return self.write_loop_member(target, binding);
        }
        let span = self.span(target)?;
        // (A static of a class named outside its body: its guard read
        // first, `outer_bindings`.)
        if let Some(used) = self.outer_use(target) {
            return self.guard_outer_effect(target, used, span, |lowerer| {
                lowerer.write_loop_name(target, binding, span)
            });
        }
        self.write_loop_name(target, binding, span)
    }

    /// [`Self::write_loop_binding`] of a name `target` at `span`.
    fn write_loop_name(&mut self, target: Node, binding: &LoopBinding, span: Span) -> Step<StmtId> {
        let (assigned, ident) = self.assignment_target(target)?;
        let value = self.below(target, 1, |lowerer| {
            lowerer.push_expr(
                TypedExprKind::LocalRef {
                    ident: binding.name.clone(),
                    boxed: false,
                },
                span,
                binding.ty.clone(),
            )
        })?;
        self.write_statement(target, assigned, ident, (value, 1), span)
    }

    /// [`Self::write_loop_binding`] of a property or an element `target`:
    /// `{ const #object_n = o; [const #property_n = k;] o.p = #element_n }`,
    /// at the current level, its statements a level below.
    fn write_loop_member(&mut self, target: Node, binding: &LoopBinding) -> Step<StmtId> {
        let span = self.span(target)?;
        let mark = self.held_operands.len();
        let written = self.below(target, 1, |lowerer| {
            let mut statements = Vec::new();
            lowerer.hold_operands(target, &mut statements)?;
            let temporary = super::dispatch::Temporary {
                name: binding.name.clone(),
                ty: binding.ty.clone(),
            };
            lowerer.write_member(target, &temporary, span, &mut statements)?;
            Ok(statements)
        });
        self.held_operands.truncate(mark);
        self.push_stmt(TypedStmtKind::Block(written?), span)
    }

    /// `for…in` (row `for-in`): the block of its object held in a `let`
    /// and a `for…of` over the object's keys.
    pub(super) fn lower_for_in(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let head = self.loop_head(statement);
        let object = statement.expression(ast);
        let held = self.sibling_unit(object, |lowerer| {
            lowerer.below(statement, 1, |lowerer| lowerer.hold_object(object))
        });
        // The head's names are the loop's from here on.
        self.end_head_guards(statement);
        let held = held?;
        self.enter_scope();
        let lowered = self.below(statement, 1, |lowerer| {
            lowerer.lower_for_in_keys(statement, head, held.as_ref())
        });
        self.leave_scope();
        let for_of = lowered?;
        let Some(held) = held else {
            return Err(Stop::Refused);
        };
        let span = self.span(statement)?;
        self.push_stmt(TypedStmtKind::Block(vec![held.statement, for_of]), span)
    }

    /// `let #for_in_n = object;`, at the current level, the object a level
    /// below: it is evaluated once, before the keys are read.
    fn hold_object(&mut self, object: Node) -> Step<HeldObject> {
        let (value, value_ty) = self.lower_expression(object)?;
        super::calls::covered_view(&value_ty)?;
        let Some(checked) = self.recorded_checker_type(object) else {
            return Err(self.refuse_kind(object));
        };
        let span = self.span(object)?;
        let name = self.temporary(FOR_IN_OBJECT_TEMPORARY, span);
        let statement = self.push_stmt(
            TypedStmtKind::Let {
                name: name.clone(),
                ty: value_ty.clone(),
                value,
                boxed: false,
                doc: None,
            },
            span,
        )?;
        Ok(HeldObject {
            node: object,
            name,
            ty: value_ty,
            checked,
            span,
            statement,
        })
    }

    /// The `for…of` of a `for…in` over the keys of its held object
    /// `held`, at the current level.
    fn lower_for_in_keys(
        &mut self,
        statement: Node,
        head: Step<Head>,
        held: Option<&HeldObject>,
    ) -> Step<StmtId> {
        let head = sibling(head)?;
        let key_ty = match held {
            Some(held) => sibling(self.key_type(statement, held))?,
            None => None,
        };
        let binding = match (&head, key_ty) {
            (Some(head), Some(key_ty)) => Some(self.bind_for_in_head(head, key_ty)?),
            _ => None,
        };
        // A read of a name the head declares is the error of the head or
        // of the object.
        if binding.is_none() {
            self.refuse_declarations(statement.initializer(self.ast));
        }
        let body = sibling(self.lower_head_and_body(statement, binding.as_ref()))?;
        let (Some(held), Some(binding), Some(body)) = (held, binding, body) else {
            return Err(Stop::Refused);
        };
        let iter = self.below(statement, 1, |lowerer| lowerer.loop_keys(held, &binding))?;
        let span = self.span(statement)?;
        self.push_stmt(
            TypedStmtKind::ForOf {
                binding_kind: binding.kind,
                name: binding.name,
                element_ty: binding.ty,
                iter,
                body,
                kind: ForOfKind::Array,
            },
            span,
        )
    }

    /// TypeScript's type of a `for…in`'s key, of the object `held`
    /// (`getTypeForVariableLikeDeclaration`'s `for…in` branch, of the type
    /// the check recorded for the object), lowered: `Extract<keyof T,
    /// string>` of an object whose keys are generic, else `string`.
    fn key_type(&mut self, statement: Node, held: &HeldObject) -> Step<Type> {
        self.checker.begin_query();
        let object = self.checker.get_non_nullable_type_if_needed(held.checked);
        let index = self.checker.get_index_type(object);
        let key = if self
            .checker
            .ty(index)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER | TypeFlags::INDEX)
        {
            self.checker.get_extract_string_type(index)
        } else {
            self.checker.string_type
        };
        self.lower_type_at(key, statement.initializer(self.ast))
    }

    /// The binding of the head `head` of a `for…in`, whose declared name
    /// TypeScript types `key_ty`.
    fn bind_for_in_head(&mut self, head: &Head, key_ty: Type) -> Step<LoopBinding> {
        match *head {
            Head::Declared { kind, declaration } => {
                let ast = self.ast;
                let symbol = self.checker.get_symbol_of_declaration(declaration);
                let name = declaration.name(ast);
                self.bind_local(symbol, key_ty.clone());
                Ok(LoopBinding {
                    kind,
                    name: self.ident(name)?,
                    ty: key_ty,
                    variable: LoopVariable::Declared(symbol),
                })
            }
            Head::Outside { target } => {
                // (A generic part's member of an unreached `this`, viewed at
                // its constraints, I-475.)
                let string = self.checker.string_type;
                self.check_unreached_write(target, string)?;
                self.fresh_loop_binding(target, Type::String)
            }
            // A defence: a `for…in`'s pattern is refused at its head
            // (TS2491).
            Head::Pattern { declaration, .. } => Err(self.refuse_kind(declaration)),
            Head::AssignedPattern { target } => Err(self.refuse_kind(target)),
        }
    }

    /// The keys the loop of `binding` iterates, at the current level: those
    /// of the object `held` ([`Self::object_keys`]), viewed as an array of
    /// the binding's type where TypeScript types a declared key of a generic
    /// object `Extract<keyof T, string>` (I-611): it is that string, so the
    /// view checks nothing.
    fn loop_keys(&mut self, held: &HeldObject, binding: &LoopBinding) -> Step<ExprId> {
        if binding.ty == Type::String {
            return self.object_keys(held);
        }
        let keys = self.below(held.node, 1, |lowerer| lowerer.object_keys(held))?;
        self.externals.loop_keys.insert(keys);
        let viewed = Type::Array(Box::new(binding.ty.clone()));
        self.push_expr(
            TypedExprKind::Cast {
                value: keys,
                target_ty: viewed.clone(),
                check: None,
            },
            held.span,
            viewed,
        )
    }

    /// `#for_in_n === undefined || #for_in_n === null ? [] :
    /// Object.keys(#for_in_n)`, at the current level: the keys of the
    /// object `held`, none of a nullish value.
    fn object_keys(&mut self, held: &HeldObject) -> Step<ExprId> {
        let span = held.span;
        let strings = Type::Array(Box::new(Type::String));
        let test = self.below(held.node, 1, |lowerer| lowerer.nullish_test(held))?;
        let none = self.below(held.node, 1, |lowerer| {
            lowerer.push_expr(
                TypedExprKind::ArrayLiteral {
                    elements: Vec::new(),
                    element_ty: Type::String,
                },
                span,
                strings.clone(),
            )
        })?;
        let keys = self.below(held.node, 1, |lowerer| lowerer.keys_call(held))?;
        self.push_expr(
            TypedExprKind::Ternary {
                cond: test,
                then_: none,
                else_: keys,
            },
            span,
            strings,
        )
    }

    /// `#for_in_n === undefined || #for_in_n === null`, at the current
    /// level.
    fn nullish_test(&mut self, held: &HeldObject) -> Step<ExprId> {
        let span = held.span;
        let is_undefined = self.below(held.node, 1, |lowerer| {
            lowerer.held_equals(held, TypedExprKind::Undefined, Type::Undefined)
        })?;
        let is_null = self.below(held.node, 1, |lowerer| {
            lowerer.held_equals(held, TypedExprKind::Null, Type::Null)
        })?;
        self.push_expr(
            TypedExprKind::Binary {
                op: BinOp::Or,
                lhs: is_undefined,
                rhs: is_null,
            },
            span,
            Type::Boolean,
        )
    }

    /// `#for_in_n === <other>`, at the current level, its operands a level
    /// below.
    fn held_equals(&mut self, held: &HeldObject, other: TypedExprKind, ty: Type) -> Step<ExprId> {
        let span = held.span;
        let (object, other) = self.below(held.node, 1, |lowerer| {
            let object = lowerer.read_held_object(held, held.ty.clone())?;
            Ok((object, lowerer.push_expr(other, span, ty)?))
        })?;
        self.push_expr(
            TypedExprKind::Binary {
                op: BinOp::Eq,
                lhs: object,
                rhs: other,
            },
            span,
            Type::Boolean,
        )
    }

    /// `Object.keys(#for_in_n)`, at the current level, its receiver and
    /// argument a level below: the prelude's `ObjectConstructor#keys` on
    /// the global `Object`, called as a call of it in the source is
    /// (`calls::method_call`).
    fn keys_call(&mut self, held: &HeldObject) -> Step<ExprId> {
        let span = held.span;
        let (Some(owner), Some(object)) = (
            self.library.prelude_type("ObjectConstructor"),
            self.library.prelude_value("Object"),
        ) else {
            return Err(self.missing_object_keys(held));
        };
        let TypeKind::Interface { methods, .. } = &owner.kind else {
            return Err(self.missing_object_keys(held));
        };
        let Some(sig) = methods.get("keys") else {
            return Err(self.missing_object_keys(held));
        };
        let (ValueKind::Let { ty: object_ty, .. } | ValueKind::Const { ty: object_ty, .. }) =
            &object.kind
        else {
            return Err(self.missing_object_keys(held));
        };
        let (receiver, argument) = self.below(held.node, 1, |lowerer| {
            let name = Ident {
                name: "Object".to_string(),
                span,
            };
            let (read, ty) = lowerer.global_reference(object, name, object_ty.clone())?;
            let receiver = lowerer.push_expr(read, span, ty)?;
            let argument = lowerer.read_held_object(held, held.ty.clone())?;
            Ok((receiver, argument))
        })?;
        let facts = self.parameter_facts(&sig.params);
        let method = Method {
            owner,
            key: MemberKey::Named("keys"),
            sig,
            overload: None,
            at: held.node,
        };
        let kind = self.method_call(
            held.node,
            &method,
            None,
            receiver,
            vec![argument],
            &facts,
            (Vec::new(), sig.ret.clone()),
        )?;
        self.push_expr(kind, span, sig.ret.clone())
    }

    /// A read of the held object, at the current level.
    fn read_held_object(&mut self, held: &HeldObject, ty: Type) -> Step<ExprId> {
        self.push_expr(
            TypedExprKind::LocalRef {
                ident: held.name.clone(),
                boxed: false,
            },
            held.span,
            ty,
        )
    }

    /// A defence: the prelude declares `Object.keys`, which a `for…in`
    /// reads its keys by.
    fn missing_object_keys(&mut self, held: &HeldObject) -> Stop {
        self.refuse_syntax(
            held.node,
            "a `for…in` with no `Object.keys` in the global scope",
        )
    }
}

/// What a `for…of` binds each pass.
struct LoopBinding {
    kind: BindingKind,
    name: Ident,
    ty: Type,
    variable: LoopVariable,
}

/// The variable a `for…of`'s binding is.
enum LoopVariable {
    /// The loop variable its head declares, of this symbol, which the
    /// loop's scope binds.
    Declared(SymbolId),
    /// A fresh `const` that each pass writes to this variable declared
    /// outside the loop.
    Outside(Node),
    /// A fresh `const` that each pass's first statements take apart, the
    /// pattern of the declaration `declaration` of `kind`, of TypeScript's
    /// type `checked` (INT-057).
    Pattern {
        kind: BindingKind,
        declaration: Node,
        checked: TypeId,
    },
    /// A fresh `const` that each pass's first statements take apart, the
    /// assignment pattern `target`, of the iterated type `checked`
    /// (INT-059).
    AssignedPattern { target: Node, checked: TypeId },
}

/// A `for…in`'s object, `node`, held in a `let`.
struct HeldObject {
    node: Node,
    name: Ident,
    /// The held value's lowered type, and the checker's.
    ty: Type,
    checked: TypeId,
    span: Span,
    statement: StmtId,
}

/// Whether a `for…of` views a value of the lowered type `iterated`
/// through its bound (D-361 to D-365, shared with the validator): it is,
/// or holds as a member of a union or a part of an intersection (at any
/// depth), a generic value (`validate::is_generic_value`) or one the
/// contract keeps in the erased slot that is no intersection (`T[K]`, a
/// conditional type's, a generic mapped type's, a string mapping's): `T |
/// string[]` and `O[K] & { t?: 1 }` alike, whose base constraint
/// TypeScript takes member by member and part by part. A view through the
/// bound (`Type::Refined`) is of its bound. A value for which it holds
/// nowhere has parts of no generic type ([`iterated_parts`]).
pub(super) fn is_viewed_through_bound(iterated: &Type) -> bool {
    let mut pending = vec![iterated];
    while let Some(ty) = pending.pop() {
        if super::validate::is_generic_value(ty)
            || ty.lowers_to_erased_slot() && !matches!(ty.peel(), Type::Intersection(_))
        {
            return true;
        }
        match ty.peel() {
            Type::Union(members) | Type::Intersection(members) => pending.extend(members.iter()),
            _ => {}
        }
    }
    false
}

/// The parts TypeScript iterates a value of the lowered type `iterated`
/// by, where they are not the value's own type (D-361): of an
/// intersection, its one part that is no object type (a plain object type,
/// or an interface or a class of the script or of a caller's package,
/// none of which declares an iterator); of a union that holds
/// intersections, the union of each member's (`(number[] & { a?: 1 }) |
/// string[]` as `number[] | string[]`). The lowering views the value as
/// them and the validator holds a view to them.
pub(super) fn iterated_parts(iterated: &Type) -> Parts {
    match iterated.peel() {
        Type::Intersection(parts) => one_iterated_part(parts).map_or(Parts::Several, Parts::View),
        Type::Union(members)
            if members
                .iter()
                .any(|member| matches!(member.peel(), Type::Intersection(_))) =>
        {
            let mut viewed = Vec::with_capacity(members.len());
            for member in members {
                match member.peel() {
                    Type::Intersection(parts) => match one_iterated_part(parts) {
                        Some(part) => viewed.push(part),
                        None => return Parts::Several,
                    },
                    _ => viewed.push(member.clone()),
                }
            }
            Parts::View(Type::union(viewed))
        }
        _ => Parts::Whole,
    }
}

/// [`iterated_parts`] of a value.
pub(super) enum Parts {
    /// The value's own type is what it iterates by.
    Whole,
    /// These parts are.
    View(Type),
    /// An intersection has more than one part that is no object type.
    Several,
}

/// The one part of the intersection of `parts` that is no object type.
fn one_iterated_part(parts: &[Type]) -> Option<Type> {
    let mut iterated = parts.iter().filter(|part| !is_object_part(part));
    match (iterated.next(), iterated.next()) {
        (Some(part), None) => Some(part.clone()),
        _ => None,
    }
}

/// Whether the intersection's part `part` is an object type of no
/// iterator: a plain object type, `object`, or an interface or a class
/// of the script or of a caller's package (none can declare `[Symbol.iterator]`,
/// whose `Symbol` is the checker's alone, row `absent-globals`).
fn is_object_part(part: &Type) -> bool {
    match part.peel() {
        Type::Object { .. } | Type::NonPrimitive => true,
        Type::InterfaceRef { mangled, .. } | Type::ClassRef { mangled, .. } => {
            !submilli_front_end::mangle::is_builtin(mangled)
        }
        _ => false,
    }
}

/// How the back end iterates a `for…of` over a value of the lowered type
/// `iterated` (upstream's `classify_for_of_source`, which its `desugar`
/// reads): an array, a tuple, a regular expression's match array and a
/// union of arrays and tuples by index (`Array`); an `Iterator` by its
/// `next` (`Iterator`); any other value TypeScript iterates (a string, a
/// `Uint8Array`, a `Map`, a `Set`, a union of strings and arrays, another
/// iterable) by its iterator (`Iterable`).
pub(super) fn for_of_kind(iterated: &Type) -> ForOfKind {
    let peeled = iterated.peel();
    if iterated.is_regexp_match_array()
        || matches!(peeled, Type::Array(_) | Type::Tuple(_))
        || iterated.array_like_union_element().is_some()
    {
        return ForOfKind::Array;
    }
    if is_iterator(peeled) {
        return ForOfKind::Iterator;
    }
    // A union of iterators is iterated by its members' `next()`, as
    // upstream's `classify_for_of_source` iterates it; one that mixes them
    // with other iterables is the checker's TS2488 in `submilli` mode
    // (the named protocol's `hook_mixed_iteration_protocols`).
    // (An empty union is classed above, as an array-like one.)
    if let Type::Union(members) = peeled
        && members.iter().all(|member| is_iterator(member.peel()))
    {
        return ForOfKind::Iterator;
    }
    ForOfKind::Iterable
}

/// Whether `ty` is the prelude's `Iterator<T>` (upstream's exact-name arm
/// of `classify_for_of_source`).
fn is_iterator(ty: &Type) -> bool {
    matches!(ty, Type::InterfaceRef { name, args, .. } if name == "Iterator" && args.len() == 1)
}
