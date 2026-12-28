//! Guarded locals (INT-072, D-453): a local whose use may run before its
//! declaration has run, where JavaScript throws `ReferenceError` (the
//! binding's temporal dead zone), and the tree's scopes cannot say so by
//! themselves:
//!
//! - a name a `switch`'s `case` clause declares (a `let`, a `const`, a
//!   name of a pattern, an enum but a `const enum`) used outside its
//!   clause: JavaScript's case block is one scope, the contract's case
//!   bodies a scope each, so the `switch` lowers in its shared form
//!   (`switches`), every such name declared in a block around it;
//! - a name a `for…of` or `for…in` head declares, read by a closure of the
//!   loop's own iterated value or object (I-283), which JavaScript
//!   evaluates in a scope where the name exists and is never initialized.
//!
//! Such a name is a `let` of its slot (its declared type, with `undefined`
//! where that holds none, `script::uninitialized_slot`) in a block around
//! the construct, beside `let #ready_<n> = false`, which its declaration
//! sets `true` where it runs (an enum's has the flag alone: its members'
//! reads are their values). A use that may run before then tests the flag
//! where JavaScript checks the binding, `if (!#ready_n) { throw new
//! ReferenceError(…) }`: a read before it reads (an update and a compound
//! assignment read first), a write (`=`, a pattern's element) after its
//! value is computed (`PutValue`). A use where the declaration has surely
//! run, after it in its own clause and outside a function the case block
//! declares (which JavaScript creates where the block starts, so any
//! clause may call it), is a plain read or write.
//!
//! Which constructs need it is found once for the script ([`Guards`]'s
//! scan): one walk notes each clause's and each head's names, a second
//! each identifier the checker resolved to one of them.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, StmtId, Type, UnOp};

use super::script::{Lowerer, Step, binding_kind};
use crate::prelude::{Ast, ModifierFlags, Node, SymbolId, SyntaxKind};

/// The role of the `let` that says whether a guarded local's declaration
/// has run, `#ready_<n>`.
pub(super) const READY_TEMPORARY: &str = "ready";

/// The role of the slot of a loop head's guarded name, `#head_<n>`.
const HEAD_TEMPORARY: &str = "head";

/// The guarded locals of one script's walk, and the constructs that need
/// them.
#[derive(Default)]
pub(super) struct Guards {
    /// Each guarded name, while its construct is lowered.
    by_symbol: FxHashMap<SymbolId, Guard>,
    /// How many functions of a case block's shared scope are being lowered
    /// (a use in one is tested wherever it stands: the function may run
    /// anywhere in the block).
    everywhere: u32,
    /// The functions of the case blocks lowered in their shared form,
    /// which their `switch` binds where the block starts.
    pub(super) hoisted_functions: FxHashSet<Node>,
    /// Whether the scan ran.
    scanned: bool,
    /// The names of the case blocks of the shared form being lowered, in
    /// the order they were declared: a `switch` ends its own guards when it
    /// ends (a body lowered again, a static method's copy for each class,
    /// starts from none).
    clause_symbols: Vec<SymbolId>,
    /// The names of the loop heads being lowered that are guarded, each
    /// with its loop: a loop lowered inside another's iterated value ends
    /// its own guards alone.
    head_slots: Vec<(Node, SymbolId)>,
    /// The `switch`es a name of whose clauses is used outside its clause.
    shared_switches: FxHashSet<Node>,
    /// The loops a name of whose head a closure of the iterated value or
    /// the object reads.
    guarded_heads: FxHashSet<Node>,
}

/// A guarded name.
struct Guard {
    /// What a use tests.
    test: GuardTest,
    /// Whose name it is.
    kind: GuardKind,
}

/// Whose name a guard holds.
#[derive(Clone, Copy)]
pub(super) enum GuardKind {
    /// A case block's (`switches`' shared form), whose declaration in its
    /// clause writes its slot and sets its flag: a use in its own clause
    /// after the declaration, from `start` to `end`, needs no test.
    Clause { start: i32, end: i32 },
    /// A loop head's, of a slot of its own name, whose flag nothing sets.
    Head,
}

/// What a use of a guarded name tests: its flag, and its name for the
/// error's message.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GuardTest {
    /// The `let` that says whether its declaration has run.
    pub(super) ready: Ident,
    /// The name.
    pub(super) name: String,
    /// The name of its slot where that is not its own (a loop head's).
    pub(super) slot: Option<String>,
    /// Whether the slot holds a read assigned to it that may find no value
    /// (`missing_reads::is_auto_typed`).
    pub(super) holds_reads: bool,
}

impl GuardTest {
    /// The name a use at `use_` reads or writes: its slot's.
    pub(super) fn slot_ident(&self, use_: Ident) -> Ident {
        match &self.slot {
            Some(name) => Ident {
                name: name.clone(),
                span: use_.span,
            },
            None => use_,
        }
    }
}

/// Where a construct the scan notes declares a name.
#[derive(Clone, Copy)]
enum Declared {
    /// A `case` clause of the `switch`, its statements' positions: a use
    /// outside them needs the shared scope.
    Clause { switch: Node, start: i32, end: i32 },
    /// A loop's head, the iterated value's (or the object's) positions: a
    /// use inside them is a closure's read before the name exists.
    Head { loop_: Node, start: i32, end: i32 },
}

/// Whether the declaration `declaration` is nothing but the name it declares.
fn name_is_its_declaration(ast: &Ast, declaration: Node) -> bool {
    match declaration.kind(ast) {
        SyntaxKind::VariableDeclaration => {
            declaration.type_(ast).is_nil()
                && declaration.initializer(ast).is_nil()
                && declaration.exclamation_token(ast).is_nil()
        }
        SyntaxKind::BindingElement => {
            declaration.property_name(ast).is_nil()
                && declaration.initializer(ast).is_nil()
                && declaration.dot_dot_dot_token(ast).is_nil()
        }
        _ => false,
    }
}

impl Lowerer<'_, '_> {
    // ------------------------------------------------------------------
    // The scan
    // ------------------------------------------------------------------

    /// Finds, once for the script, the `switch`es that need their shared
    /// scope and the loops whose head's names need a guard. Two walks of
    /// the script, each a work list: the names, then their uses.
    pub(super) fn scan_guarded_scopes(&mut self) {
        if self.guards.scanned {
            return;
        }
        self.guards.scanned = true;
        let ast = self.ast;
        let mut declared: FxHashMap<SymbolId, Declared> = FxHashMap::default();
        let mut identifiers = Vec::new();
        let mut pending: Vec<Node> = self.modules.roots().collect();
        while let Some(node) = pending.pop() {
            match node.kind(ast) {
                SyntaxKind::SwitchStatement => {
                    for clause in node.case_block(ast).clauses(ast).nodes(ast).iter() {
                        let statements = clause.statements(ast);
                        let (Some(first), Some(last)) = (statements.first(), statements.last())
                        else {
                            continue;
                        };
                        let place = Declared::Clause {
                            switch: node,
                            start: first.pos(ast),
                            end: last.end(ast),
                        };
                        for statement in statements.iter() {
                            for declaration in clause_declarations(ast, statement) {
                                let symbol = self.checker.get_symbol_of_declaration(declaration);
                                if !symbol.is_some() {
                                    continue;
                                }
                                // A later part of a merged enum in another
                                // clause reads the enum where its first
                                // declaration may not have run (TypeScript's
                                // `E || (E = {})`): a use outside the first's
                                // clause. The first's clause is the name's.
                                // (A name of no enum declared again is the
                                // pin's error, TS2451, which covers it:
                                // I-143.)
                                let enum_part =
                                    declaration.kind(ast) == SyntaxKind::EnumDeclaration;
                                match declared.get(&symbol) {
                                    Some(Declared::Clause { switch, start, .. }) if enum_part => {
                                        if *switch == node && *start != first.pos(ast) {
                                            self.guards.shared_switches.insert(node);
                                        }
                                    }
                                    _ => {
                                        declared.insert(symbol, place);
                                    }
                                }
                            }
                        }
                    }
                }
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => {
                    let head = node.initializer(ast);
                    let iterated = node.expression(ast);
                    if head.kind(ast) == SyntaxKind::VariableDeclarationList
                        && binding_kind(ast, head).is_some()
                        && iterated.is_some()
                    {
                        let place = Declared::Head {
                            loop_: node,
                            start: iterated.pos(ast),
                            end: iterated.end(ast),
                        };
                        for declaration in super::patterns::named_declarations(ast, head) {
                            let symbol = self.checker.get_symbol_of_declaration(declaration);
                            if symbol.is_some() {
                                declared.insert(symbol, place);
                            }
                        }
                    }
                }
                SyntaxKind::Identifier => identifiers.push(node),
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        if declared.is_empty() {
            return;
        }
        for identifier in identifiers {
            let Some(symbol) = self
                .expression_facts(identifier)
                .and_then(|facts| facts.symbol)
            else {
                continue;
            };
            let Some(place) = declared.get(&symbol).copied() else {
                continue;
            };
            let within =
                |start: i32, end: i32| start <= identifier.pos(ast) && identifier.end(ast) <= end;
            match place {
                Declared::Clause { switch, start, end } if !within(start, end) => {
                    self.guards.shared_switches.insert(switch);
                }
                Declared::Head { loop_, start, end } if within(start, end) => {
                    self.guards.guarded_heads.insert(loop_);
                }
                Declared::Clause { .. } | Declared::Head { .. } => {}
            }
        }
    }

    /// Whether the `switch` `statement` lowers in its shared form: a name
    /// one of its clauses declares is used outside the clause.
    pub(super) fn is_shared_switch(&mut self, statement: Node) -> bool {
        self.scan_guarded_scopes();
        self.guards.shared_switches.contains(&statement)
    }

    /// Whether a closure of the iterated value (or the object) of the loop
    /// `statement` reads a name its head declares.
    pub(super) fn is_guarded_head(&mut self, statement: Node) -> bool {
        self.scan_guarded_scopes();
        self.guards.guarded_heads.contains(&statement)
    }

    // ------------------------------------------------------------------
    // Declarations
    // ------------------------------------------------------------------

    /// Declares the variable `declaration` (a declarator or a pattern's
    /// name, `symbol`) guarded, at the current level, into `statements`:
    /// `let <name>: <slot> = undefined; let #ready_n = false;`, the name
    /// bound in the current scope; a use in `safe` needs no test. A name
    /// whose type has no lowering is not declared: it is refused, its
    /// declaration's own error the root (`false`).
    pub(super) fn declare_guarded(
        &mut self,
        symbol: SymbolId,
        declaration: Node,
        kind: GuardKind,
        statements: &mut Vec<StmtId>,
    ) -> Step<bool> {
        let ast = self.ast;
        let declared = self.slot_type(symbol);
        // `let x;` of no annotation is TypeScript's evolving type, of an
        // `unknown` slot, as `script::lower_uninitialized` has it.
        let slot = if declared == self.checker.auto_type {
            Type::Unknown
        } else {
            let lowered = match self.lower_type(declared) {
                Ok(lowered) => lowered,
                Err(exceeded) => {
                    let span = self.span(declaration)?;
                    return Err(super::script::Stop::Failed(
                        exceeded.into_failure(Some(span)),
                    ));
                }
            };
            let Some(ty) = lowered else {
                self.refuse_symbol(symbol);
                return Ok(false);
            };
            self.uninitialized_slot(symbol, ty)
        };
        let name_node = declaration.name(ast);
        let source = self.ident(name_node)?;
        let span = source.span;
        // A loop head's slot has a name of its own: the loop's binding of
        // the source name is in scope where the iterated value is
        // evaluated, in the back end, which then reads that binding (a
        // module that does not load).
        // (A case block's name is declared here, with its doc.)
        let (name, doc) = match kind {
            GuardKind::Head => (self.temporary(HEAD_TEMPORARY, span), None),
            GuardKind::Clause { .. } => (source.clone(), self.binding_doc(declaration)?),
        };
        if super::missing_reads::is_auto_typed(ast, declaration) {
            // (It holds a read assigned to it, as `lower_local`'s does, I-728.)
            self.missing_facts.auto_typed.insert(span);
        }
        let value = self.below(declaration, 1, |lowerer| {
            lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
        })?;
        statements.push(self.push_stmt(
            TypedStmtKind::Let {
                name: name.clone(),
                ty: slot.clone(),
                value,
                boxed: false,
                doc,
            },
            span,
        )?);
        self.bind_local(symbol, slot);
        let slot = (name.name != source.name).then_some(name.name);
        self.declare_ready(symbol, declaration, (source.name, slot), kind, statements)?;
        Ok(true)
    }

    /// Declares the flag of the guarded name `symbol` (named `name`, its
    /// slot named `slot` where that is not its own, at `at`) at the current
    /// level, into `statements`: `let #ready_n = false;`.
    pub(super) fn declare_ready(
        &mut self,
        symbol: SymbolId,
        at: Node,
        (name, slot): (String, Option<String>),
        kind: GuardKind,
        statements: &mut Vec<StmtId>,
    ) -> Step<()> {
        let span = self.span(at)?;
        // (A declarator that is its name alone, `let v`, has that name's span,
        // which the back end knows a local that holds a read by: the flag's
        // name has that of the list around it, I-728.)
        let ready_span = if name_is_its_declaration(self.ast, at) {
            self.span(at.parent(self.ast))?
        } else {
            span
        };
        let ready = self.temporary(READY_TEMPORARY, ready_span);
        let value = self.below(at, 1, |lowerer| {
            lowerer.push_expr(TypedExprKind::Boolean(false), span, Type::Boolean)
        })?;
        statements.push(self.push_stmt(
            TypedStmtKind::Let {
                name: ready.clone(),
                ty: Type::Boolean,
                value,
                boxed: false,
                doc: None,
            },
            span,
        )?);
        let test = GuardTest {
            ready,
            name,
            slot,
            holds_reads: super::missing_reads::is_auto_typed(self.ast, at),
        };
        if matches!(kind, GuardKind::Clause { .. }) {
            self.guards.clause_symbols.push(symbol);
        }
        self.guards.by_symbol.insert(symbol, Guard { test, kind });
        Ok(())
    }

    /// The name of the slot of the guarded `symbol` where that is not its
    /// own (a loop head's).
    pub(super) fn guarded_slot_name(&self, symbol: SymbolId) -> Option<String> {
        self.guards.by_symbol.get(&symbol)?.test.slot.clone()
    }

    /// How many case blocks' names are guarded: the mark a `switch` of the
    /// shared form ends its own guards at ([`Self::end_clause_guards`]).
    pub(super) fn clause_guards_mark(&self) -> usize {
        self.guards.clause_symbols.len()
    }

    /// Stops guarding the names a case block declared since `mark`, once
    /// its `switch` is lowered.
    pub(super) fn end_clause_guards(&mut self, mark: usize) {
        let ended = self
            .guards
            .clause_symbols
            .get(mark..)
            .map(<[SymbolId]>::to_vec)
            .unwrap_or_default();
        self.guards.clause_symbols.truncate(mark);
        for symbol in ended {
            self.guards.by_symbol.remove(&symbol);
        }
    }

    /// Whether `symbol` is a name a case block's shared scope declares
    /// (its declaration writes the slot and the flag).
    pub(super) fn is_hoisted(&self, symbol: SymbolId) -> bool {
        self.guards
            .by_symbol
            .get(&symbol)
            .is_some_and(|guard| matches!(guard.kind, GuardKind::Clause { .. }))
    }

    /// Declares the names the head of the loop `statement` declares
    /// guarded, at the current level (a block's statements around the
    /// loop), of no declaration that sets their flags: a closure of the
    /// iterated value or the object reads a scope where they are never
    /// initialized (I-283).
    pub(super) fn declare_head_guards(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let mut statements = Vec::new();
        let head = statement.initializer(ast);
        for declaration in super::patterns::named_declarations(ast, head) {
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            if symbol.is_some()
                && self.declare_guarded(symbol, declaration, GuardKind::Head, &mut statements)?
            {
                self.guards.head_slots.push((statement, symbol));
            }
        }
        Ok(statements)
    }

    /// Stops guarding the names of the head of the loop `statement`, once
    /// its iterated value or object is lowered: the loop binds each again,
    /// and its slot's view (`widened_slots`) is the guard's alone (nothing
    /// widens a head's name before its loop is lowered). A loop of no
    /// guarded head, or one lowered inside another's iterated value, ends
    /// no other loop's.
    pub(super) fn end_head_guards(&mut self, statement: Node) {
        let mut ended = Vec::new();
        self.guards.head_slots.retain(|(loop_, symbol)| {
            let own = *loop_ == statement;
            if own {
                ended.push(*symbol);
            }
            !own
        });
        for symbol in ended {
            self.guards.by_symbol.remove(&symbol);
            self.widened_slots.remove(&symbol);
        }
    }

    /// `#ready_n = true;` of the guarded name `symbol`, at the current
    /// level, at `at`; none for a name no guard holds.
    pub(super) fn set_ready(&mut self, symbol: SymbolId, at: Node) -> Step<Option<StmtId>> {
        let Some(guard) = self.guards.by_symbol.get(&symbol) else {
            return Ok(None);
        };
        let ready = guard.test.ready.clone();
        let span = self.span(at)?;
        let value = self.below(at, 1, |lowerer| {
            lowerer.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)
        })?;
        Ok(Some(self.push_stmt(
            TypedStmtKind::AssignLocal {
                ident: ready,
                target_ty: Type::Boolean,
                value,
                boxed: false,
                narrowed_shadow_ty: None,
            },
            span,
        )?))
    }

    /// What the declaration `statement` of the enum `symbol` runs in a
    /// case block of the shared form: its first declaration sets the flag;
    /// a later part of a merged enum tests it, as TypeScript's emit of the
    /// part (`(function (E) { … })(E || (E = {}))`) reads the enum's `let`;
    /// none for an enum no guard holds.
    pub(super) fn enum_declaration_guard(
        &mut self,
        symbol: SymbolId,
        statement: Node,
    ) -> Step<Option<StmtId>> {
        let Some(test) = self
            .guards
            .by_symbol
            .get(&symbol)
            .map(|guard| guard.test.clone())
        else {
            return Ok(None);
        };
        let later = self
            .library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .is_some_and(|script_type| script_type.declaration != statement);
        if later {
            return Ok(Some(self.guard_statement(statement, &test)?));
        }
        self.set_ready(symbol, statement)
    }

    /// Runs `step` with every use of a guarded name tested: the closure of
    /// a function a case block declares, which may run anywhere in it.
    pub(super) fn guarding_everywhere<T>(
        &mut self,
        step: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Step<T> {
        self.guards.everywhere = self.guards.everywhere.saturating_add(1);
        let result = step(self);
        self.guards.everywhere = self.guards.everywhere.saturating_sub(1);
        result
    }

    // ------------------------------------------------------------------
    // Uses
    // ------------------------------------------------------------------

    /// What the use `node` of `symbol` tests, where it may run before
    /// the declaration: none for a name no guard holds, or a use after
    /// the declaration in its own clause outside a function of the case
    /// block.
    pub(super) fn guard_at(&self, node: Node, symbol: SymbolId) -> Option<GuardTest> {
        let guard = self.guards.by_symbol.get(&symbol)?;
        let ast = self.ast;
        let safe = match guard.kind {
            GuardKind::Clause { start, end } => {
                self.guards.everywhere == 0 && start <= node.pos(ast) && node.end(ast) <= end
            }
            GuardKind::Head => false,
        };
        (!safe).then(|| guard.test.clone())
    }

    /// The test `test` of a use at `node`, at the current
    /// level: `if (!#ready_n) { throw new ReferenceError(…) }`, its
    /// condition a level below and the flag's read two; the block, the
    /// `throw`, the call and its arguments below it (`throw_error`).
    pub(super) fn guard_statement(&mut self, node: Node, test: &GuardTest) -> Step<StmtId> {
        let span = self.span(node)?;
        let ready = &test.ready;
        let condition = self.below(node, 1, |lowerer| {
            let read = lowerer.below(node, 1, |lowerer| {
                lowerer.push_expr(
                    TypedExprKind::LocalRef {
                        ident: ready.clone(),
                        boxed: false,
                    },
                    span,
                    Type::Boolean,
                )
            })?;
            lowerer.push_expr(
                TypedExprKind::Unary {
                    op: UnOp::Not,
                    operand: read,
                },
                span,
                Type::Boolean,
            )
        })?;
        let message = format!("Cannot access '{}' before initialization", test.name);
        let then_block = self.below(node, 1, |lowerer| {
            lowerer.throw_error(node, "ReferenceError", message)
        })?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: None,
            },
            span,
        )
    }

    /// A use at `node` that tests `test` first, at the current level:
    /// `Sequence { if (!#ready_n) … } <use>`, the test and the use (what
    /// `step` gives) a level below.
    pub(super) fn guarded_value(
        &mut self,
        node: Node,
        test: &GuardTest,
        step: impl FnOnce(&mut Self) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        let test = self.below(node, 1, |lowerer| lowerer.guard_statement(node, test))?;
        let (result, ty) = self.below(node, 1, |lowerer| {
            let (kind, ty) = step(lowerer)?;
            Ok((lowerer.push_expr(kind, span, ty.clone())?, ty))
        })?;
        Ok((
            TypedExprKind::Sequence {
                stmts: vec![test],
                result,
            },
            ty,
        ))
    }

    /// The write `assign` (an `AssignLocal` of `value`, built a level
    /// below the current one, which it entered `reached` levels below) to
    /// a guarded name, tested after its value is computed, as
    /// JavaScript's `PutValue` is, at the current level: `{ const
    /// #assigned_n = <value>; if (!#ready_n) …; <name> = #assigned_n; }`.
    pub(super) fn guarded_write(
        &mut self,
        node: Node,
        test: &GuardTest,
        (ident, target_ty, value): (Ident, Type, ExprId),
        reached: u32,
    ) -> Step<StmtId> {
        let span = self.span(node)?;
        // (A slot that holds a read that may find none takes it through the
        // temporary, at the value's own type: `missing_reads`' `local` decides
        // none held at a type with `undefined`, I-728.)
        let value_ty = self.expression(value)?.ty.clone();
        let held_ty = if test.holds_reads
            && target_ty.holds_undefined()
            && !value_ty.holds_undefined()
            && !matches!(value_ty.peel(), Type::Never | Type::Error)
        {
            value_ty
        } else {
            target_ty.clone()
        };
        // The value sits a level deeper, in the block's `const`.
        self.sink(node, reached, 1)?;
        let held = self.temporary(super::assignments::ASSIGNED_TEMPORARY, span);
        let statements = self.below(node, 1, |lowerer| {
            let hold = lowerer.push_stmt(
                TypedStmtKind::Const {
                    name: held.clone(),
                    ty: held_ty.clone(),
                    value,
                    doc: None,
                },
                span,
            )?;
            let test = lowerer.guard_statement(node, test)?;
            let read = lowerer.below(node, 1, |lowerer| {
                lowerer.push_expr(
                    TypedExprKind::LocalRef {
                        ident: held.clone(),
                        boxed: false,
                    },
                    span,
                    held_ty,
                )
            })?;
            let write = lowerer.push_stmt(
                TypedStmtKind::AssignLocal {
                    ident,
                    target_ty: target_ty.clone(),
                    value: read,
                    boxed: false,
                    narrowed_shadow_ty: None,
                },
                span,
            )?;
            Ok(vec![hold, test, write])
        })?;
        self.push_stmt(TypedStmtKind::Block(statements), span)
    }
}

/// The declarations the statement `statement` of a `case` clause makes
/// names of the case block by: each name of a `let` or `const` (a `var` is
/// the function's, refused, row `var`), a function, an enum but a `const
/// enum` (whose members are their values anywhere). (A class is refused
/// below the top level, O-68, with its uses.)
pub(super) fn clause_declarations(ast: &crate::ast::Ast, statement: Node) -> Vec<Node> {
    match statement.kind(ast) {
        SyntaxKind::VariableStatement => {
            let list = statement.declaration_list(ast);
            if binding_kind(ast, list).is_none() {
                return Vec::new();
            }
            super::patterns::named_declarations(ast, list)
        }
        SyntaxKind::EnumDeclaration
            if statement
                .modifier_flags(ast)
                .intersects(ModifierFlags::CONST) =>
        {
            Vec::new()
        }
        SyntaxKind::FunctionDeclaration | SyntaxKind::EnumDeclaration => vec![statement],
        _ => Vec::new(),
    }
}
