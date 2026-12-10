//! The statements of the subset (D-154): blocks, `let` and `const` of a
//! function's body, of a closure's or of a block at the top level
//! (locals), a `let` without an initializer among them (INT-022),
//! expression statements and assignments, `if`, the loops (`loops`),
//! `switch` (`switches`, INT-055), `throw` and `try` (`exceptions`,
//! INT-056), `break`, `continue` and `return`, and labels (`labels`,
//! INT-058). A statement's span is its node's, from its first token to its end. A
//! function a block declares is `closures`' (INT-021): bound when its
//! block opens, its closure assigned where `closures` says.

use submilli_front_end::typed_ast::{GlobalKind, TypedStmtKind};
use submilli_front_end::{ExprId, Span, StmtId};

use super::assignments::TargetForm;
use super::elements::WriteRoute;
use super::patterns::{Declared, is_pattern};
use super::script::{Lowerer, Step, Stop, binding_kind, present};
use crate::prelude::{Node, SymbolId, SyntaxKind};

impl Lowerer<'_, '_> {
    /// The statement `statement`: one, or one per declarator of a `let` or
    /// `const` (the contract's `Let` and `Const` declare one name each),
    /// as its labels and jumps need it (`labels`).
    pub(super) fn lower_statement(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        self.enter(statement)?;
        let lowered = self.lower_labeled_or_plain(statement);
        self.leave();
        lowered
    }

    /// The statement `statement` of no label at the current level: one, or
    /// one per declarator of a `let` or `const`.
    pub(super) fn lower_statement_kind(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let one = |id| Ok(vec![id]);
        match statement.kind(ast) {
            SyntaxKind::Block => one(self.lower_block(statement)?),
            // A `let` or `const` of a block: a local (of the top level's
            // frame for a block there, INT-021), or of a `case` clause, a
            // block of the contract's (`switches`, INT-055).
            SyntaxKind::VariableStatement
                if matches!(
                    statement.parent(ast).kind(ast),
                    SyntaxKind::Block | SyntaxKind::CaseClause | SyntaxKind::DefaultClause
                ) =>
            {
                self.lower_locals(statement)
            }
            // One that is a statement's body (`while (c) const x = 1;`,
            // the pin's error, TS1156) has no block to be a local of: it
            // is refused, and its names' reads with it.
            SyntaxKind::VariableStatement => {
                self.refuse_declarations(statement);
                Err(self.refuse_syntax_kind(statement))
            }
            SyntaxKind::ExpressionStatement => one(self.lower_expression_statement(statement)?),
            // A type declared in a block runs nothing: it is lifted to the
            // script's types (`declarations`).
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => {
                self.lower_type_declaration(statement)?;
                // An enum of a case block of the shared form sets its flag
                // where it is declared; a later part of a merged one tests
                // it, as TypeScript's `E || (E = {})` reads it (`guarded`).
                if statement.kind(ast) == SyntaxKind::EnumDeclaration {
                    let symbol = self.checker.get_symbol_of_declaration(statement);
                    return Ok(self
                        .enum_declaration_guard(symbol, statement)?
                        .into_iter()
                        .collect());
                }
                Ok(Vec::new())
            }
            // A class below the top level: row `nested-classes`, a Cargo
            // feature EXT-001 proposes the form of (O-68); its names are
            // refused with it.
            SyntaxKind::ClassDeclaration => {
                self.class_expressions_walked.insert(statement);
                self.refuse_declarations(statement);
                let construct = super::classes::nested_class_construct(ast, statement);
                Err(self.refuse(statement, &construct))
            }
            // `;` runs nothing.
            SyntaxKind::EmptyStatement => Ok(Vec::new()),
            SyntaxKind::IfStatement => one(self.lower_if(statement)?),
            // The loops (`loops`, INT-022).
            SyntaxKind::WhileStatement => one(self.lower_while(statement)?),
            SyntaxKind::DoStatement => one(self.lower_do(statement)?),
            SyntaxKind::ForStatement => one(self.lower_for(statement)?),
            SyntaxKind::ForOfStatement => {
                one(self.lower_loop_with_head(statement, Self::lower_for_of)?)
            }
            SyntaxKind::ForInStatement => {
                one(self.lower_loop_with_head(statement, Self::lower_for_in)?)
            }
            SyntaxKind::SwitchStatement => one(self.lower_switch(statement)?),
            // `throw` and `try` (`exceptions`, INT-056).
            SyntaxKind::ThrowStatement => one(self.lower_throw(statement)?),
            SyntaxKind::TryStatement => one(self.lower_try(statement)?),
            // A defence: a top-level `return` is the pin's error (TS1108).
            // (A constructor's `return` of a value gives that value from
            // `new`, `classes`.)
            SyntaxKind::ReturnStatement
                if self.in_constructor && statement.expression(ast).is_some() =>
            {
                Err(self.refuse_constructor_return(statement))
            }
            SyntaxKind::ReturnStatement if self.in_function => {
                let expression = statement.expression(ast);
                let value = if expression.is_nil() {
                    None
                } else if self.is_rejected_value(statement, expression)? {
                    Some(self.rejected_placeholder(expression)?.0)
                } else {
                    Some(self.lower_expression(expression)?.0)
                };
                let span = self.span(statement)?;
                one(self.push_stmt(TypedStmtKind::Return(value), span)?)
            }
            // `break` and `continue`, with a label or without (`labels`,
            // INT-058).
            SyntaxKind::BreakStatement | SyntaxKind::ContinueStatement => {
                one(self.lower_jump(statement)?)
            }
            _ => Err(self.refuse_syntax_kind(statement)),
        }
    }

    /// A block: its statements in order. A statement the subset cannot
    /// express is reported, and the block's other statements are still
    /// lowered, so each is reported; its place is a placeholder, as is a
    /// statement an error covers (INT-026).
    ///
    /// The functions the block declares are bound from its start, as
    /// JavaScript's are, and their closures created as `closures` says
    /// (INT-021): none stands where its declaration is.
    pub(super) fn lower_block(&mut self, block: Node) -> Step<StmtId> {
        self.enter_scope();
        let lowered = self.lower_block_statements(block);
        self.leave_scope();
        lowered
    }

    fn lower_block_statements(&mut self, block: Node) -> Step<StmtId> {
        let ast = self.ast;
        let mut statements = Vec::new();
        let nested = self.open_block(block, &mut statements)?;
        for (index, statement) in block.statements(ast).iter().enumerate() {
            if statement.kind(ast) == SyntaxKind::FunctionDeclaration {
                statements.extend(nested.in_place_of(index));
                continue;
            }
            let mark = self.kept_mark();
            let uses = self.rooted_search.uses_mark();
            match self.lower_statement(statement) {
                Ok(lowered) => {
                    self.rooted_search.forget_uses(uses);
                    statements.extend(lowered);
                }
                Err(stop @ (Stop::Refused | Stop::Covered)) => {
                    // One stopped at a use rooted at a refused alias is
                    // searched past it, as one an error covers is: the
                    // fixed program lowers the rest (I-534).
                    let rooted = self.is_stopped_at_rooted(&stop, uses, statement);
                    self.refuse_declarations(statement);
                    if matches!(stop, Stop::Covered) || rooted {
                        let searched = self.refusal_mark();
                        self.report_unlowered_in(statement)?;
                        if rooted {
                            self.note_rooted_declarators(statement, searched)?;
                        }
                    }
                    statements.extend(self.statement_placeholder(statement, mark)?);
                    statements.extend(self.declare_read_ahead(statement)?);
                }
                Err(failure) => return Err(failure),
            }
            // The nested functions that waited for the enum the statement
            // declares.
            statements.extend(self.release_declared_by(statement));
        }
        let span = self.span(block)?;
        self.push_stmt(TypedStmtKind::Block(statements), span)
    }

    /// The body of an `if` branch or a loop, which the contract has as a
    /// block: a statement that is none is wrapped in a block of its span.
    pub(super) fn lower_body(&mut self, body: Node) -> Step<StmtId> {
        self.enter(body)?;
        let lowered = if body.kind(self.ast) == SyntaxKind::Block {
            self.lower_block(body)
        } else {
            self.lower_statement(body).and_then(|statements| {
                let span = self.span(body)?;
                self.push_stmt(TypedStmtKind::Block(statements), span)
            })
        };
        self.leave();
        lowered
    }

    /// `if`: its `else` a block, or the `if` of an `else if`. The
    /// condition and the branches are each lowered, so a construct refused
    /// in one hides none in another.
    fn lower_if(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let expression = statement.expression(ast);
        let condition =
            self.sibling_unit(expression, |lowerer| lowerer.lower_condition(expression))?;
        let then_block = sibling(self.lower_body(statement.then_statement(ast)))?;
        let otherwise = statement.else_statement(ast);
        let else_block = if otherwise.is_nil() {
            Some(None)
        } else if otherwise.kind(ast) == SyntaxKind::IfStatement {
            self.enter(otherwise)?;
            let lowered = self.lower_if(otherwise);
            self.leave();
            sibling(lowered)?.map(Some)
        } else {
            sibling(self.lower_body(otherwise))?.map(Some)
        };
        let (Some(condition), Some(then_block), Some(else_block)) =
            (condition, then_block, else_block)
        else {
            return Err(Stop::Refused);
        };
        let span = self.span(statement)?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block,
            },
            span,
        )
    }

    /// The condition of an `if` or a loop: a value of any type, whose
    /// truth is JavaScript's (`ToBoolean`), which the back end decides by
    /// the value's type.
    pub(super) fn lower_condition(&mut self, condition: Node) -> Step<ExprId> {
        Ok(self.lower_expression(condition)?.0)
    }

    /// A function-local `let` or `const` statement: one `Let` or `Const`
    /// per declarator, each a local from here on.
    fn lower_locals(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let list = statement.declaration_list(ast);
        let kind = binding_kind(ast, list).ok_or_else(|| self.refuse_syntax_kind(statement))?;
        // A modifier of a local is the pin's error (TS1184), which a
        // directive may hide: `export` in a block is no JavaScript.
        if !statement.modifiers(ast).nodes(ast).is_empty() {
            return Err(self.refuse_syntax_kind(statement));
        }
        let declarations = list.declarations(ast).nodes(ast);
        let mut lowered = Vec::with_capacity(declarations.len());
        for declaration in declarations.iter() {
            lowered.extend(self.lower_declared_locals(kind, declaration)?);
        }
        Ok(lowered)
    }

    /// The statements of the declarator `declaration` of a `let` or
    /// `const` (`kind`): the local it declares, or, of a pattern, the
    /// statements that take its value apart (`patterns`), each name bound
    /// from there on.
    pub(super) fn lower_declared_locals(
        &mut self,
        kind: GlobalKind,
        declaration: Node,
    ) -> Step<Vec<StmtId>> {
        if is_pattern(self.ast, declaration.name(self.ast)) {
            let mut statements = Vec::new();
            let mut into = Declared::Locals {
                kind,
                statements: &mut statements,
            };
            self.lower_pattern_declaration(declaration, &mut into)?;
            return Ok(statements);
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        if self.is_hoisted(symbol) {
            return self.lower_hoisted_local(declaration);
        }
        Ok(vec![self.lower_local(kind, declaration)?])
    }

    /// The declarator `declaration` of a name a case block of the shared
    /// form declares (`switches`, `guarded`): the write of its value to
    /// the name's slot, declared around the `switch`, then its flag set.
    fn lower_hoisted_local(&mut self, declaration: Node) -> Step<Vec<StmtId>> {
        let (name, symbol, _, value) = self.lower_declarator(declaration)?;
        // A defence: a hoisted name is bound where its `switch` starts.
        let Some(super::script::Binding::Local(slot, _)) = self.binding(symbol).cloned() else {
            return Err(self.refuse_kind(declaration));
        };
        let span = self.span(declaration)?;
        let write = self.push_stmt(
            TypedStmtKind::AssignLocal {
                ident: name,
                target_ty: slot,
                value,
                boxed: false,
                narrowed_shadow_ty: None,
            },
            span,
        )?;
        let mut statements = vec![write];
        statements.extend(self.set_ready(symbol, declaration)?);
        Ok(statements)
    }

    /// The declaration of the local the declarator `declaration` of a
    /// `let` or `const` (`kind`) declares, bound from here on.
    pub(super) fn lower_local(&mut self, kind: GlobalKind, declaration: Node) -> Step<StmtId> {
        let (name, symbol, ty, value) = self.lower_declarator(declaration)?;
        let span = self.span(declaration)?;
        let doc = self.binding_doc(declaration)?;
        // A local with a written type takes a read that may find no value
        // by its type (`missing_reads`).
        if declaration.type_(self.ast).is_some() {
            self.missing_facts.annotated.insert(name.span);
        } else if super::missing_reads::is_auto_typed(self.ast, declaration) {
            // A `let` of no written type and no initializer, whose slot
            // holds what is assigned to it (`unknown`, INT-119): it holds a
            // read assigned to it (I-693), by the rule's criterion.
            self.missing_facts.auto_typed.insert(name.span);
        }
        let local = match kind {
            GlobalKind::Let => TypedStmtKind::Let {
                name,
                ty: ty.clone(),
                value,
                boxed: false,
                doc,
            },
            GlobalKind::Const => TypedStmtKind::Const {
                name,
                ty: ty.clone(),
                value,
                doc,
            },
        };
        let local = self.push_stmt(local, span)?;
        self.bind_local(symbol, ty);
        Ok(local)
    }

    /// An expression statement: a write of a local or a global
    /// (`AssignLocal`, `AssignGlobal`) by `=`, a compound or a logical
    /// assignment operator, or `++x` and `--x` (`assignments`, INT-020),
    /// an assignment `=` to a field or an element (`AssignField`,
    /// `AssignIndex`, INT-019), or an expression evaluated for its effect
    /// (`Expr`; `x++` there is the update's `PostfixUnary`, and any other
    /// write of a property or an element, or `=` by a key whose values may
    /// name a member, the `Sequence` of `member_writes`, INT-034).
    fn lower_expression_statement(&mut self, statement: Node) -> Step<StmtId> {
        let span = self.span(statement)?;
        self.lower_effect(statement.expression(self.ast), span)
    }

    /// The expression `expression` evaluated for its effect, as a
    /// statement at `span`: an expression statement's, or a `for`'s
    /// initializer or update (`loops`).
    pub(super) fn lower_effect(&mut self, expression: Node, span: Span) -> Step<StmtId> {
        // One that starts with a use of a class's outer binding that may
        // run while the class is defined: its guard read first
        // (`outer_bindings`, I-425).
        if let Some(used) =
            self.outer_use(super::expressions::skip_parentheses(self.ast, expression))
        {
            return self.guard_outer_effect(expression, used, span, |lowerer| {
                lowerer.lower_effect(expression, span)
            });
        }
        let ast = self.ast;
        // A use of a `this` in a branch no value reaches that no
        // candidate's view types (a write, a call, a read): the checked
        // view (`receivers`, I-449).
        let inner = super::expressions::skip_parentheses(ast, expression);
        if super::receivers::UnreachedThis::is_checked(self.unreached_this.get(&inner)) {
            let (value, _) = self.lower_expression(expression)?;
            return self.push_stmt(TypedStmtKind::Expr(value), span);
        }
        if let Some(write) = self.name_write(inner) {
            return self.lower_write_statement(write, span);
        }
        // A comma whose value is dropped drops its operands' values
        // (`v ??= 1, v ??= 2;`, `lower_dropped`).
        if inner.kind(ast) == SyntaxKind::BinaryExpression
            && inner.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
        {
            let (value, _) = self.lower_dropped(inner)?;
            return self.push_stmt(TypedStmtKind::Expr(value), span);
        }
        // An assignment pattern (`[a, b] = [b, a]`, `({ a } = o)`, in
        // parentheses as an object literal's must be): a block of its
        // statements (`assignment_patterns`, INT-059).
        let inner = super::expressions::skip_parentheses(ast, expression);
        if inner.kind(ast) == SyntaxKind::BinaryExpression
            && inner.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            && super::assignments::target_form(ast, inner.left(ast)) == TargetForm::Pattern
        {
            return self.lower_pattern_assignment(inner, span);
        }
        let operator = (expression.kind(ast) == SyntaxKind::BinaryExpression)
            .then(|| expression.operator_token(ast).kind(ast))
            .filter(|token| super::assignments::is_assignment(*token));
        let Some(token) = operator else {
            let (value, _) = self.lower_expression(expression)?;
            return self.push_stmt(TypedStmtKind::Expr(value), span);
        };
        let target = expression.left(ast);
        match super::assignments::target_form(ast, target) {
            TargetForm::Member if token == SyntaxKind::EqualsToken => {
                // A target in parentheses is the target (`(o.a) = 2`), and
                // so is one under `!` (`o.a! = 2`, I-195); its receiver
                // (and key) run before the value.
                let target = super::assignments::written_reference(ast, target);
                // A static that is no global named by its name (a static
                // accessor's property, a static field by a key that is no
                // literal) is written with its value held (`classes`).
                if self.is_static_written(target) {
                    let (value, _) = self.lower_expression(expression)?;
                    return self.push_stmt(TypedStmtKind::Expr(value), span);
                }
                let written = match sibling(self.lower_written_member(target))? {
                    Some(WriteRoute::Store(written)) => Some(written),
                    // A key whose values may name a member, or a
                    // receiver whose values are told apart by kind,
                    // chooses the write at run time, which needs the
                    // value held: the write as a value (`member_writes`).
                    Some(
                        WriteRoute::ByKeyName(_)
                        | WriteRoute::ByClassKey(_)
                        | WriteRoute::ByClass(_)
                        | WriteRoute::ByElement(_),
                    ) => {
                        let (value, _) = self.lower_expression(expression)?;
                        return self.push_stmt(TypedStmtKind::Expr(value), span);
                    }
                    None => None,
                };
                let right = expression.right(ast);
                let value = if self.is_rejected_value(expression, right)? {
                    sibling(self.rejected_placeholder(right))?
                } else {
                    sibling(self.lower_expression(right))?
                };
                let (Some(written), Some((value, _))) = (written, value) else {
                    return Err(Stop::Refused);
                };
                // A defence: a static is written above.
                let Some(statement) = written.statement(value) else {
                    return Err(self.refuse_kind(target));
                };
                self.push_stmt(statement, span)
            }
            // A compound or a logical assignment (`member_writes`; one whose
            // right operand TypeScript leaves out of its type is the
            // target's read, `lower_expression`).
            TargetForm::Member => {
                let (value, _) = self.lower_expression(expression)?;
                self.push_stmt(TypedStmtKind::Expr(value), span)
            }
            // A defence: a name's write and a pattern's `=` are lowered
            // above; a pattern's compound or logical assignment is the
            // pin's error (TS2364).
            TargetForm::Name | TargetForm::Pattern => Err(self.refuse_kind(expression)),
            TargetForm::Other => Err(self.refuse_target(target)),
        }
    }
}

impl Lowerer<'_, '_> {
    /// Reports what in the statement `statement`, left out as covered with
    /// nothing of it in the tree, the walk would refuse for its syntax: the
    /// search of an expression placeholder (`report_unlowered_under`) over
    /// its expressions, and a statement of a kind the lowering does not
    /// take. A work list over the statements it holds.
    pub(super) fn report_unlowered_in(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let mut pending = vec![statement];
        while let Some(next) = pending.pop() {
            match next.kind(ast) {
                SyntaxKind::Block => pending.extend(next.statements(ast).iter().rev()),
                SyntaxKind::ExpressionStatement => {
                    let expression = next.expression(ast);
                    self.report_unlowered_in_expression_statement(expression)?;
                }
                SyntaxKind::ReturnStatement => {
                    let expression = next.expression(ast);
                    if !expression.is_nil() {
                        // A constructor's, as the walk refuses it.
                        if self.in_constructor {
                            self.report_once(next, |lowerer| {
                                lowerer.refuse_constructor_return(next)
                            })?;
                        }
                        self.report_unlowered_under(expression)?;
                    }
                }
                // The names a statement left out declares are no names
                // of the tree: a read of one in the search is that
                // statement's root error's (INT-022: a loop's body).
                SyntaxKind::VariableStatement => {
                    self.refuse_declarations(next);
                    self.report_unlowered_in_variables(next)?;
                }
                SyntaxKind::IfStatement => {
                    let otherwise = next.else_statement(ast);
                    if !otherwise.is_nil() {
                        pending.push(otherwise);
                    }
                    pending.push(next.then_statement(ast));
                    self.report_unlowered_under(next.expression(ast))?;
                }
                SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                    pending.push(next.statement(ast));
                    self.report_unlowered_under(next.expression(ast))?;
                }
                // The loops (`loops`): a head's syntax, the expressions,
                // then the body.
                SyntaxKind::ForStatement => {
                    pending.push(next.statement(ast));
                    if let Some(head) = present(next.initializer(ast)) {
                        self.refuse_declarations(head);
                    }
                    self.report_unlowered_in_for_head(next)?;
                }
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => {
                    pending.push(next.statement(ast));
                    self.refuse_declarations(next.initializer(ast));
                    self.report_unlowered_in_loop_head(next)?;
                    self.report_unlowered_under(next.expression(ast))?;
                }
                // `switch` (`switches`): its discriminant, then each
                // clause's label and statements.
                SyntaxKind::SwitchStatement => {
                    self.report_unlowered_under(next.expression(ast))?;
                    let clauses = next.case_block(ast).clauses(ast).nodes(ast);
                    for clause in clauses.iter() {
                        if clause.kind(ast) == SyntaxKind::CaseClause {
                            self.report_unlowered_under(clause.expression(ast))?;
                        }
                    }
                    for clause in clauses.iter().rev() {
                        pending.extend(clause.statements(ast).iter().rev());
                    }
                }
                // `throw` and `try` (`exceptions`): the thrown value; the
                // block, the catch clause's variable (whose names are no
                // names of the tree, as a loop head's: a read of one is the
                // root error's) and block, then the `finally`.
                SyntaxKind::ThrowStatement => {
                    if let Some(expression) = present(next.expression(ast)) {
                        self.report_unlowered_under(expression)?;
                    }
                }
                SyntaxKind::TryStatement => {
                    pending.extend(present(next.finally_block(ast)));
                    let clauses = super::exceptions::catch_clauses(ast, next);
                    for clause in &clauses {
                        if let Some(variable) = present(clause.variable_declaration(ast)) {
                            self.refuse_declarations(variable);
                            let name = variable.name(ast);
                            if is_pattern(ast, name) {
                                self.report_unlowered_in_pattern(name)?;
                            }
                        }
                    }
                    pending.extend(clauses.iter().rev().map(|clause| clause.block(ast)));
                    pending.push(next.try_block(ast));
                }
                // A label (`labels`): its statement, or, where that is a
                // declaration (the binder's TS1344), the refusal of the
                // label, with the names the declaration declares.
                SyntaxKind::LabeledStatement => {
                    let construct = super::labels::construct_of(ast, next);
                    if super::labels::is_labeled_declaration(ast, construct) {
                        self.refuse_declarations(construct);
                        let label = construct.parent(ast);
                        self.report_unlowered(label, &super::kind_phrase(label.kind(ast)))?;
                    } else {
                        pending.push(construct);
                    }
                }
                SyntaxKind::InterfaceDeclaration
                | SyntaxKind::TypeAliasDeclaration
                | SyntaxKind::EnumDeclaration
                | SyntaxKind::EmptyStatement
                | SyntaxKind::BreakStatement
                | SyntaxKind::ContinueStatement => {}
                // A nested function (`closures`): its header, then its
                // body.
                SyntaxKind::FunctionDeclaration => self.report_unlowered_in_closure(next)?,
                // An import or a re-export of the top level left out, as an
                // error covers it (the pin's TS2307 at a module no package
                // is, I-384): a specifier and names, nothing to search.
                SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration
                    if self.modules.is_root(next.parent(ast)) => {}
                // A class of the top level left out, as an error covers its
                // declaration (`class A<T, T>`, I-366): no refusal of its
                // own; what its members hold, as a function's body.
                SyntaxKind::ClassDeclaration if self.modules.is_root(next.parent(ast)) => {
                    self.report_unlowered_in_class_members(next)?;
                }
                // A class below the top level, as the walk refuses it.
                SyntaxKind::ClassDeclaration => {
                    self.class_expressions_walked.insert(next);
                    self.refuse_declarations(next);
                    let construct = super::classes::nested_class_construct(ast, next);
                    self.report_unlowered(next, &construct)?;
                }
                kind => self.report_unlowered(next, &super::kind_phrase(kind))?,
            }
        }
        Ok(())
    }

    /// [`report_unlowered_in`](Self::report_unlowered_in) of the members of
    /// the top-level class `class`, left out, searched with no walk (their
    /// parameters bind nothing, as a function's left out): each method's,
    /// accessor's or constructor's parameters' defaults and its body (a
    /// constructor's `return` refused as the walk refuses it), each
    /// property's initializer and each static block, a level down.
    pub(super) fn report_unlowered_in_class_members(&mut self, class: Node) -> Step<()> {
        let ast = self.ast;
        self.enter(class)?;
        let walks = std::mem::replace(&mut self.search_walks, false);
        let searched = class
            .members(ast)
            .iter()
            .try_for_each(|member| match member.kind(ast) {
                SyntaxKind::Constructor
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor => self.report_unlowered_in_class_member(member),
                SyntaxKind::PropertyDeclaration => match present(member.initializer(ast)) {
                    Some(initializer) => self.report_unlowered_under(initializer),
                    None => Ok(()),
                },
                SyntaxKind::ClassStaticBlockDeclaration => {
                    self.report_unlowered_in(member.body(ast))
                }
                _ => Ok(()),
            });
        self.search_walks = walks;
        self.leave();
        searched
    }

    /// [`Self::report_unlowered_in_class_members`] of the function-like
    /// member `member`.
    fn report_unlowered_in_class_member(&mut self, member: Node) -> Step<()> {
        let ast = self.ast;
        self.report_unlowered_in_defaults(member)?;
        let Some(body) = present(member.body(ast)) else {
            return Ok(());
        };
        let constructor = member.kind(ast) == SyntaxKind::Constructor;
        let around = std::mem::replace(&mut self.in_constructor, constructor);
        let searched = self.report_unlowered_in(body);
        self.in_constructor = around;
        searched
    }

    /// [`report_unlowered_in`](Self::report_unlowered_in) of the
    /// expression of an expression statement: an assignment's target and
    /// value as [`Self::lower_expression_statement`] lowers them, or the
    /// expression's search.
    fn report_unlowered_in_expression_statement(&mut self, expression: Node) -> Step<()> {
        let ast = self.ast;
        let token = (expression.kind(ast) == SyntaxKind::BinaryExpression)
            .then(|| expression.operator_token(ast).kind(ast))
            .filter(|token| super::assignments::is_assignment(*token));
        if token.is_none() {
            return self.report_unlowered_under(expression);
        }
        // A logical assignment whose right operand TypeScript leaves out is
        // the target's read, of a name or a member, as the walk lowers it.
        if self.sole_left_operand(expression).is_some() {
            return self.report_unlowered_under(expression);
        }
        let target = expression.left(ast);
        if super::assignments::target_form(ast, target) == TargetForm::Pattern {
            self.report_unlowered_in_pattern(target)?;
            return self.report_unlowered_under(expression.right(ast));
        }
        let target = super::assignments::written_reference(ast, target);
        match super::assignments::target_form(ast, target) {
            // A name's write reads (a compound one) and writes it.
            TargetForm::Name => {}
            // A field's or an element's write (INT-019, INT-034): its
            // receiver and key.
            TargetForm::Member => {
                // (A static's class is named, with no value, by an import
                // too: `classes`.)
                if !self.names_class_searched(target.expression(ast)) {
                    self.report_unlowered_under(target.expression(ast))?;
                }
                if target.kind(ast) == SyntaxKind::ElementAccessExpression {
                    self.report_unlowered_under(target.argument_expression(ast))?;
                }
            }
            // (A pattern is searched above.)
            TargetForm::Pattern | TargetForm::Other => {
                self.report_unlowered_target(expression.left(ast))?;
            }
        }
        self.report_unlowered_under(expression.right(ast))
    }

    /// [`report_unlowered_in`](Self::report_unlowered_in) of a `let` or
    /// `const` statement: what `lower_locals`, `lower_globals` and
    /// `lower_declarator` refuse for its syntax (`var`, a modifier), and
    /// the initializers' and the patterns' searches.
    fn report_unlowered_in_variables(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let list = statement.declaration_list(ast);
        let kind = binding_kind(ast, list);
        // (`export` alone is a top-level statement's module form, which
        // `lower_globals` takes: `only_exported`.)
        if kind.is_some() && !self.only_exported(statement) {
            return self.report_once(statement, |lowerer| lowerer.refuse_modifiers(statement));
        }
        if kind.is_none() {
            return self.report_unlowered(statement, &super::kind_phrase(statement.kind(ast)));
        }
        self.report_unlowered_in_list(list)
    }

    /// [`report_unlowered_in`](Self::report_unlowered_in) of a `for`'s
    /// head: its declarations' syntax and initializers, or its
    /// initializer's expression, its condition and its update.
    fn report_unlowered_in_for_head(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        if let Some(initializer) = present(statement.initializer(ast)) {
            if initializer.kind(ast) == SyntaxKind::VariableDeclarationList {
                self.report_unlowered_in_list(initializer)?;
            } else {
                self.report_unlowered_in_expression_statement(initializer)?;
            }
        }
        if let Some(condition) = present(statement.condition(ast)) {
            self.report_unlowered_under(condition)?;
        }
        if let Some(update) = present(statement.incrementor(ast)) {
            self.report_unlowered_in_expression_statement(update)?;
        }
        Ok(())
    }

    /// [`report_unlowered_in`](Self::report_unlowered_in) of a `for…of`'s
    /// or a `for…in`'s head, as `loops`' `loop_head` refuses it: `for
    /// await`, `var`, a property or an element; a pattern's search.
    fn report_unlowered_in_loop_head(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let modifier = statement.await_modifier(ast);
        if modifier.is_some() {
            return self.report_unlowered(modifier, &super::kind_phrase(modifier.kind(ast)));
        }
        let initializer = statement.initializer(ast);
        if initializer.kind(ast) == SyntaxKind::VariableDeclarationList {
            // (A `for…in`'s pattern is the pin's error, TS2491.)
            let pattern = initializer
                .declarations(ast)
                .nodes(ast)
                .iter()
                .any(|declaration| declaration.name(ast).kind(ast) != SyntaxKind::Identifier);
            if pattern && statement.kind(ast) == SyntaxKind::ForInStatement {
                return Ok(());
            }
            return self.report_unlowered_in_list(initializer);
        }
        match super::assignments::target_form(ast, initializer) {
            TargetForm::Name => Ok(()),
            // A property's or an element's receiver and key, an assignment
            // pattern's targets and defaults (INT-059); a `for…in`'s
            // pattern is the pin's error (TS2491).
            TargetForm::Member => {
                for operand in self.target_operands(initializer)? {
                    self.report_unlowered_under(operand)?;
                }
                Ok(())
            }
            TargetForm::Pattern if statement.kind(ast) == SyntaxKind::ForInStatement => Ok(()),
            TargetForm::Pattern => self.report_unlowered_in_pattern(initializer),
            TargetForm::Other => self.report_unlowered_target(initializer),
        }
    }

    /// What the walk refuses of a declaration list (a `let` or `const`
    /// statement's, a loop head's) for its syntax (`var`, `using`, a
    /// computed key in a pattern), and the initializers' and the patterns'
    /// defaults' searches.
    fn report_unlowered_in_list(&mut self, list: Node) -> Step<()> {
        let ast = self.ast;
        if binding_kind(ast, list).is_none() {
            return self.report_unlowered(list, &super::kind_phrase(list.kind(ast)));
        }
        for declaration in list.declarations(ast).nodes(ast).iter() {
            // Its initializer, then a pattern's defaults (`patterns`).
            if let Some(initializer) = present(declaration.initializer(ast)) {
                self.report_unlowered_under(initializer)?;
            }
            let name = declaration.name(ast);
            if is_pattern(ast, name) {
                self.report_unlowered_in_pattern(name)?;
            }
        }
        Ok(())
    }

    /// Whether the checker rejected `value` as what `holder` assigns (a
    /// declaration's initializer, an assignment's right side, a returned
    /// value): an error is reported inside `holder` but outside `value`,
    /// where the pin reports an assignment it rejects (at the declared
    /// name, the target, the `return`). Such a value is a placeholder
    /// (INT-026).
    pub(super) fn is_rejected_value(&self, holder: Node, value: Node) -> Step<bool> {
        if !self.covering().has_errors() {
            return Ok(false);
        }
        let held = self.span(value)?;
        Ok(self.covering().is_within_but_not(self.span(holder)?, held))
    }
}

/// A step whose siblings are lowered whatever it gives: its value, `None`
/// when it was refused (its error recorded) or covered, or the failure
/// that stops the whole lowering.
pub(super) fn sibling<T>(step: Step<T>) -> Result<Option<T>, Stop> {
    match step {
        Ok(value) => Ok(Some(value)),
        Err(Stop::Refused | Stop::Covered) => Ok(None),
        Err(failure) => Err(failure),
    }
}
