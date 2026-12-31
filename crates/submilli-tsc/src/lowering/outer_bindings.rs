//! The outer binding of a class (I-425, INT-121).
//!
//! JavaScript gives a class declaration two bindings of its name: the
//! inner one, which its body reads, initialized as its definition starts,
//! and the outer one, which the rest of the script reads, initialized once
//! the definition has ended, after its static fields' initializers and its
//! static blocks. A use of the outer binding before then throws
//! `ReferenceError: Cannot access 'D' before initialization`: a function
//! that a static initializer calls, which reads `D.t`, calls `D.m()`,
//! writes `D.t`, constructs `new D()` or tests `x instanceof D`, throws
//! there, even though `D.t` is initialized by then.
//!
//! The tree's statics are globals and functions, which the back end
//! guards from where the class's declaration stands (`init_guard`): it has
//! the inner binding alone. So a class of the top level whose static
//! initialization may run code (a static block, or a static initializer
//! that is not inert, [`initializes_by_code`]) gets one more global of its
//! statics, `D.#<defined>`, the outer binding's state: declared `true`
//! after its last static initializer, so that the back end guards it, and
//! read before each use of the class's name that may run while the class
//! is defined: one outside the class's body, in a function, a method, an
//! accessor or an instance field's initializer (code at the top level runs
//! before or after the class's definition, which its order decides). The
//! read is first where the name is first in what JavaScript evaluates
//! (the head of a member access, a call, a `new`, an assignment, an
//! operator's left operand, [`Lowerer::use_head`]): the whole of it is
//! `EffectThen` of the read and the use, or a statement's `Block` of the
//! read and the statement; the right operand of `instanceof` is read after
//! its left (`Ternary` of the test, each arm the read and the test's
//! answer). The back end's message names the class, as JavaScript's does.
//!
//! A class whose static initialization runs no code needs the global only
//! where the back end's guard of the static comes too late: a write of its
//! static in code that a statement above the class may call, `D.x = v()`,
//! whose right side runs before the static's global is written, where
//! JavaScript reads `D` first (I-3152, [`OuterUses::is_guarded`]).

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

use rustc_hash::FxHashMap;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, MangledName, Span, StmtId, Type};

use super::script::{Lowerer, Step};
use crate::ast::Ast;
use crate::prelude::{ModifierFlags, Node, SymbolFlags, SyntaxKind};

/// A use of a class's outer binding that may run while the class is
/// defined: the class's name (the identifier), its guard global and the
/// name the global's reads carry.
pub(super) struct OuterUse {
    ident: Node,
    guard: MangledName,
    label: String,
}

/// Whether the static initialization of the class `declaration` may run
/// code: a static block, or a static initializer that is not inert
/// ([`is_inert`]).
fn initializes_by_code(ast: &Ast, declaration: Node) -> bool {
    declaration
        .members(ast)
        .iter()
        .any(|member| match member.kind(ast) {
            SyntaxKind::ClassStaticBlockDeclaration => true,
            SyntaxKind::PropertyDeclaration => {
                let initializer = member.initializer(ast);
                member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
                    && !initializer.is_nil()
                    && !is_inert(ast, initializer)
            }
            _ => false,
        })
}

/// What code run when called ([`runs_when_called`]) uses by name, of which
/// the classes that need the global of whether they are defined are told.
pub(super) struct OuterUses {
    /// The identifiers of such code, by their text.
    named: FxHashMap<String, Vec<Node>>,
    /// Where the first top-level statement that may run code starts, by its
    /// source file. A class above it is defined before anything is called.
    first_run: FxHashMap<Node, i32>,
}

impl OuterUses {
    /// The uses of the source files `roots`: one walk of each. (Nothing
    /// calls a file's functions before its own statements run: row
    /// `import-cycles`.)
    pub(super) fn of(ast: &Ast, roots: impl IntoIterator<Item = Node>) -> Self {
        let roots: Vec<Node> = roots.into_iter().collect();
        let mut first_run = FxHashMap::default();
        for &root in &roots {
            let first = root
                .statements(ast)
                .iter()
                .find(|&statement| runs_code(ast, statement));
            if let Some(first) = first {
                first_run.insert(root, first.pos(ast));
            }
        }
        let mut named: FxHashMap<String, Vec<Node>> = FxHashMap::default();
        let mut pending: Vec<(Node, bool)> = roots.into_iter().map(|root| (root, false)).collect();
        while let Some((node, called)) = pending.pop() {
            if called && node.kind(ast) == SyntaxKind::Identifier {
                named
                    .entry(node.text(ast).to_string())
                    .or_default()
                    .push(node);
            }
            let below = called || is_called_code(ast, node);
            node.for_each_child(ast, |child| {
                pending.push((child, below));
                false
            });
        }
        Self { named, first_run }
    }

    /// Whether the class `declaration` has the global of whether it is
    /// defined: a class of the top level that code run when called names
    /// outside its body, where its static initialization may run that code
    /// ([`initializes_by_code`]), or where the code writes a static of it
    /// with a value that runs code ([`is_written_by_code`]) and a statement
    /// above the class may call it.
    pub(super) fn is_guarded(&self, ast: &Ast, declaration: Node) -> bool {
        let root = declaration.parent(ast);
        if declaration.kind(ast) != SyntaxKind::ClassDeclaration
            || root.kind(ast) != SyntaxKind::SourceFile
            || declaration.name(ast).is_nil()
        {
            return false;
        }
        let Some(uses) = self.named.get(declaration.name(ast).text(ast)) else {
            return false;
        };
        let mut outside = uses
            .iter()
            .filter(|&&ident| !crate::ast::is_node_descendant_of(ast, ident, declaration));
        if initializes_by_code(ast, declaration) {
            return outside.next().is_some();
        }
        self.first_run
            .get(&root)
            .is_some_and(|&first| first <= declaration.pos(ast))
            && outside.any(|&ident| is_written_by_code(ast, ident))
    }
}

/// Whether the top-level statement `statement` may call a function of the
/// script: any but a declaration, a class whose definition runs no code
/// and variables of inert initializers ([`is_inert`]).
fn runs_code(ast: &Ast, statement: Node) -> bool {
    match statement.kind(ast) {
        SyntaxKind::FunctionDeclaration
        | SyntaxKind::InterfaceDeclaration
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::ImportDeclaration
        | SyntaxKind::ExportDeclaration
        | SyntaxKind::EmptyStatement => false,
        SyntaxKind::ClassDeclaration => {
            initializes_by_code(ast, statement)
                || statement.members(ast).iter().any(|member| {
                    let name = member.name(ast);
                    !name.is_nil() && name.kind(ast) == SyntaxKind::ComputedPropertyName
                })
                || crate::ast::get_extends_heritage_clause_elements(ast, statement)
                    .iter()
                    .any(|base| base.expression(ast).kind(ast) != SyntaxKind::Identifier)
        }
        SyntaxKind::VariableStatement => statement
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .iter()
            .any(|declaration| {
                let initializer = declaration.initializer(ast);
                declaration.name(ast).kind(ast) != SyntaxKind::Identifier
                    || !initializer.is_nil() && !is_inert(ast, initializer)
            }),
        _ => true,
    }
}

/// Whether the class name `ident` is the class of a member the code
/// writes, `D.x = v()` or `D[k()] = 1`, with a value or a key that runs
/// code ([`is_inert`]).
fn is_written_by_code(ast: &Ast, ident: Node) -> bool {
    let receiver = outside_wrappers(ast, ident);
    let member = receiver.parent(ast);
    let key_runs = match member.kind(ast) {
        SyntaxKind::PropertyAccessExpression => false,
        SyntaxKind::ElementAccessExpression => !is_quiet(ast, member.argument_expression(ast)),
        _ => return false,
    };
    if member.expression(ast) != receiver {
        return false;
    }
    let target = outside_wrappers(ast, member);
    let write = target.parent(ast);
    write.kind(ast) == SyntaxKind::BinaryExpression
        && write.left(ast) == target
        && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && (key_runs || !is_quiet(ast, write.right(ast)))
}

/// `node` with the parentheses, assertions and `!` around it.
fn outside_wrappers(ast: &Ast, node: Node) -> Node {
    let mut current = node;
    loop {
        let parent = current.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::NonNullExpression => current = parent,
            _ => return current,
        }
    }
}

/// Whether evaluating the expression `node` runs no code of the script: a
/// literal, a name, `this`, a function, an arrow function, a negated
/// numeral, or an array or object literal of such values (no spread, no
/// computed key).
fn is_inert(ast: &Ast, node: Node) -> bool {
    runs_nothing(ast, node, Checks::Allowed)
}

/// [`is_inert`], and nothing in `node` may throw: no assertion and no `!`,
/// which are checked where they run.
fn is_quiet(ast: &Ast, node: Node) -> bool {
    runs_nothing(ast, node, Checks::Counted)
}

/// Whether an assertion or a `!`, whose check may throw, counts as code.
#[derive(Clone, Copy, PartialEq)]
enum Checks {
    Allowed,
    Counted,
}

/// The walk of [`is_inert`] and [`is_quiet`]. Iterative.
fn runs_nothing(ast: &Ast, node: Node, checks: Checks) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::Identifier
            | SyntaxKind::ThisKeyword
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::OmittedExpression => {}
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::NonNullExpression
                if checks == Checks::Counted =>
            {
                return false;
            }
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::NonNullExpression => pending.push(node.expression(ast)),
            SyntaxKind::PrefixUnaryExpression
                if matches!(
                    node.operand(ast).kind(ast),
                    SyntaxKind::NumericLiteral | SyntaxKind::BigIntLiteral
                ) => {}
            SyntaxKind::ArrayLiteralExpression => pending.extend(node.elements(ast).iter()),
            SyntaxKind::ObjectLiteralExpression => {
                for property in node.properties(ast).iter() {
                    // (A spread reads its operand's getters.)
                    let named = matches!(
                        property.kind(ast),
                        SyntaxKind::PropertyAssignment
                            | SyntaxKind::ShorthandPropertyAssignment
                            | SyntaxKind::MethodDeclaration
                            | SyntaxKind::GetAccessor
                            | SyntaxKind::SetAccessor
                    );
                    if !named || property.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName {
                        return false;
                    }
                    if property.kind(ast) == SyntaxKind::PropertyAssignment {
                        pending.push(property.initializer(ast));
                    }
                }
            }
            _ => return false,
        }
    }
    true
}

/// Whether the code at `node` runs where a function is called (a
/// function's, a method's, an accessor's or a constructor's, or an
/// instance field's initializer, which the constructor runs), not where
/// the top level's statements run.
fn runs_when_called(ast: &Ast, node: Node) -> bool {
    let mut current = node.parent(ast);
    while !current.is_nil() {
        if is_called_code(ast, current) {
            return true;
        }
        current = current.parent(ast);
    }
    false
}

/// Whether the code inside `node` runs where it is called: a function, a
/// method, an accessor, a constructor, or an instance field (whose
/// initializer the constructor runs).
fn is_called_code(ast: &Ast, node: Node) -> bool {
    super::covering::is_function_like(ast, node)
        || (node.kind(ast) == SyntaxKind::PropertyDeclaration
            && matches!(
                node.parent(ast).kind(ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
            && !node.modifier_flags(ast).intersects(ModifierFlags::STATIC))
}

impl Lowerer<'_, '_> {
    /// The identifier JavaScript evaluates first in the expression `node`
    /// (the head of its member accesses, calls, `new`s, tags, assertions
    /// and parentheses, an assignment's target, an operator's left operand,
    /// a conditional's test), where it is one. Each node met is noted, so
    /// that a chain's levels, each lowered in turn, cost one walk in all.
    fn use_head(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut path = Vec::new();
        let mut current = node;
        let head = loop {
            if let Some(&known) = self.use_heads.get(&current) {
                break known;
            }
            path.push(current);
            current = match current.kind(ast) {
                SyntaxKind::Identifier => break Some(current),
                SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::ExpressionWithTypeArguments
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::DeleteExpression
                | SyntaxKind::VoidExpression
                // (No `Promise` in the prelude yet, so no `await` lowers:
                // its step is kept for when one does.)
                | SyntaxKind::AwaitExpression => current.expression(ast),
                SyntaxKind::TaggedTemplateExpression => current.tag(ast),
                SyntaxKind::BinaryExpression => current.left(ast),
                SyntaxKind::ConditionalExpression => current.condition(ast),
                SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                    current.operand(ast)
                }
                _ => break None,
            };
            if current.is_nil() {
                break None;
            }
        };
        for node in path {
            self.use_heads.insert(node, head);
        }
        head
    }

    /// The use of a class's outer binding that the expression `node`
    /// starts with, where it may run while the class is defined and no
    /// read around it is its guard already ([`Self::outer_use_at`]).
    pub(super) fn outer_use(&mut self, node: Node) -> Option<OuterUse> {
        if !self.outer_guarded {
            return None;
        }
        let head = self.use_head(node)?;
        self.outer_use_at(head)
    }

    /// The use of a class's outer binding the name `ident` is, where the
    /// class has the global of whether it is defined, the name is outside
    /// its body, the code runs when called, and no read around it is its
    /// guard already.
    pub(super) fn outer_use_at(&mut self, ident: Node) -> Option<OuterUse> {
        let ast = self.ast;
        if !self.outer_guarded
            || ident.kind(ast) != SyntaxKind::Identifier
            || self.guarding.contains(&ident)
        {
            return None;
        }
        let mut symbol = self.expression_facts(ident)?.symbol?;
        if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            symbol = self.checker.resolve_alias(symbol);
        }
        let script_type = self.library.script()?.of_symbol(symbol)?;
        let guard = script_type.outer_guard()?;
        if script_type.is_refused()
            || script_type.built().is_none()
            || crate::ast::is_node_descendant_of(ast, ident, script_type.declaration)
            || !runs_when_called(ast, ident)
        {
            return None;
        }
        Some(OuterUse {
            ident,
            guard: guard.clone(),
            label: super::static_names::label(
                &format!("{}.", script_type.name()),
                super::static_names::DEFINED,
            ),
        })
    }

    /// The read of the guard of `used` at `span`.
    fn outer_guard_read(&mut self, used: &OuterUse, span: Span) -> Step<ExprId> {
        self.push_expr(
            TypedExprKind::GlobalRef {
                mangled: used.guard.clone(),
                name: Ident {
                    name: used.label.clone(),
                    span,
                },
            },
            span,
            Type::Boolean,
        )
    }

    /// The expression `node`, which starts with the use `used` of a
    /// class's outer binding, lowered by `lower` with the use's guard read
    /// first (`EffectThen`, a level above the use's).
    pub(super) fn guard_outer_use(
        &mut self,
        node: Node,
        used: OuterUse,
        lower: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<(ExprId, Type)> {
        let span = self.span(node)?;
        self.guarding.insert(used.ident);
        let lowered = self.enter(node).and_then(|()| {
            let lowered = lower(self);
            self.leave();
            lowered
        });
        self.guarding.remove(&used.ident);
        let (result, ty) = lowered?;
        let effect = self.outer_guard_read(&used, span)?;
        let id = self.push_expr(
            TypedExprKind::EffectThen { effect, result },
            span,
            ty.clone(),
        )?;
        Ok((id, ty))
    }

    /// The statement `lower` writes of the expression `node` evaluated for
    /// its effect, which starts with the use `used` of a class's outer
    /// binding, with the use's guard read first: a `Block` of the read and
    /// the statement, a level below the block.
    pub(super) fn guard_outer_effect(
        &mut self,
        node: Node,
        used: OuterUse,
        span: Span,
        lower: impl FnOnce(&mut Self) -> Step<StmtId>,
    ) -> Step<StmtId> {
        let at = self.span(node)?;
        self.guarding.insert(used.ident);
        // (The statement a level below its block.)
        let lowered = self.enter(node).and_then(|()| {
            let lowered = lower(self);
            self.leave();
            lowered
        });
        self.guarding.remove(&used.ident);
        let statement = lowered?;
        let read = self.outer_guard_read(&used, at)?;
        let read = self.push_stmt(TypedStmtKind::Expr(read), at)?;
        self.push_stmt(TypedStmtKind::Block(vec![read, statement]), span)
    }

    /// The read of the guard of the class's outer binding that the write
    /// target `target` starts with, where it is one, pushed after `stmts`:
    /// JavaScript evaluates a target's reference (the class's name first)
    /// before the value it is given, in a pattern's element and a loop's
    /// head as well.
    pub(super) fn guard_outer_target(&mut self, target: Node, stmts: &mut Vec<StmtId>) -> Step<()> {
        let Some(used) = self.outer_use(target) else {
            return Ok(());
        };
        let span = self.span(target)?;
        let read = self.outer_guard_read(&used, span)?;
        let read = self.push_stmt(TypedStmtKind::Expr(read), span)?;
        stmts.push(read);
        Ok(())
    }

    /// `x instanceof C` (`node`, its test lowered as `test`), whose right
    /// operand is the use `used` of `C`'s outer binding: the guard read
    /// after the left operand, as JavaScript evaluates the class there
    /// (`Ternary` of the test, each arm the read then the test's answer).
    pub(super) fn guard_outer_instance_of(
        &mut self,
        node: Node,
        used: &OuterUse,
        test: ExprId,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        let then_ = self.guarded_answer(used, span, true)?;
        let else_ = self.guarded_answer(used, span, false)?;
        Ok((
            TypedExprKind::Ternary {
                cond: test,
                then_,
                else_,
            },
            Type::Boolean,
        ))
    }

    /// The guard of `used` read at `span`, then `answer` (`EffectThen`).
    fn guarded_answer(&mut self, used: &OuterUse, span: Span, answer: bool) -> Step<ExprId> {
        let effect = self.outer_guard_read(used, span)?;
        let result = self.push_expr(TypedExprKind::Boolean(answer), span, Type::Boolean)?;
        self.push_expr(
            TypedExprKind::EffectThen { effect, result },
            span,
            Type::Boolean,
        )
    }

    /// The global of whether the class `statement` (`class_name`) is
    /// defined, `guard`, declared `true` where its static initialization
    /// has ended.
    pub(super) fn define_outer_binding(
        &mut self,
        statement: Node,
        class_name: &str,
        guard: &MangledName,
    ) -> Step<()> {
        let ast = self.ast;
        let span = self.span(statement.name(ast))?;
        let ident = Ident {
            name: super::static_names::label(
                &format!("{class_name}."),
                super::static_names::DEFINED,
            ),
            span,
        };
        let yes = self.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)?;
        let assignment = self.push_stmt(
            TypedStmtKind::AssignGlobal {
                ident: ident.clone(),
                mangled: guard.clone(),
                target_ty: Type::Boolean,
                value: yes,
            },
            span,
        )?;
        self.typed_ast
            .globals
            .push(submilli_front_end::typed_ast::TypedGlobal {
                name: ident,
                mangled_name: guard.clone(),
                ty: Type::Boolean,
                kind: submilli_front_end::typed_ast::GlobalKind::Const,
                doc: None,
                span,
            });
        self.typed_ast.top_level_statements.push(assignment);
        Ok(())
    }
}
