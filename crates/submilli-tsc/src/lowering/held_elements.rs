//! The elements of an empty array that the array's holder gives another type than TypeScript
//! does (INT-574, I-3986, I-3779; D-2198): `const c = (o = []); const h = w ? c[0]! : "none";` of
//! an `o: (string | number)[]`.
//!
//! TypeScript types `c[0]` `never` and `h` a `string`; the value is what the program puts in `o`.
//! The checker says which values hold such an element and the types that the holders give it
//! ([`crate::prelude::Checker::elements_held_at`]). The tree keeps TypeScript's types, as
//! nearly each use takes the value by what it is; but where the back end reads a value by the
//! type of the tree, this module gives it the holder's:
//!
//! - a read of a record by a key, which it tests to be of the read's type: read at a type that
//!   any value is of, and carried to TypeScript's as the `never` the element is to it. Only where
//!   the checker asks the places that take the read of what the holder gives it: the test is all
//!   there is to say of another (a key that may name any member);
//! - a template's part and a key's name, which it takes for a string: converted by JavaScript's
//!   ToString.
//!
//! - a `?.`, which the lowering leaves out of a value that TypeScript types never nullish: it
//!   tests the element (`chains`).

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
use submilli_front_end::compiler_error::CompilerStage;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Span, StmtId, Type};

use super::chains::Absent;
use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step, Stop, present};
use crate::prelude::{HeldElements, Node, SyntaxKind, TypeFlags, is_optional_chain};

/// The levels that [`Lowerer::carry_held_reads`] puts above a read at most.
const CARRIED_LEVELS: u32 = 4;

/// The reads of the tree that may find an element of an empty array.
#[derive(Default)]
pub(super) struct HeldReads {
    /// Each by its span, with whether the element may be `undefined` where its holder says so.
    found: FxHashMap<Span, bool>,
    /// Those pushed, each with the nodes that carry what it finds.
    pub(super) carried: Vec<(ExprId, Carried)>,
    /// Whether the value that each pattern takes apart has such an element in it, and one that may
    /// be `undefined`.
    sources: FxHashMap<Node, Option<bool>>,
}

/// The nodes around a read that carry what it finds to TypeScript's type of it. They are pushed
/// before the read, which they take the place of: a node comes after those in it.
pub(super) struct Carried {
    /// The read itself, once it has its place.
    read: ExprId,
    /// Whether the element may be `undefined` where its holder says so.
    is_undefined: bool,
    /// What it finds, held in a temporary that holds any value and read at `never`.
    never: TypedExprKind,
    /// That, held again and read at the type of the read.
    typed: TypedExprKind,
    /// The declaration and the read of the second temporary.
    temporary: (StmtId, ExprId),
}

impl Lowerer<'_, '_> {
    /// Whether the value of the expression `node`, a string to TypeScript, may be an element of an
    /// empty array that is none, or the `undefined` of a chain that finds one.
    pub(super) fn may_hold_no_string(&mut self, node: Node) -> bool {
        let node = skip_parentheses(self.ast, node);
        let held = self.checker.elements_held_at(node);
        // (A string has no parts: what is within it is not told apart from it.)
        held.is_within
            || held.types.into_iter().any(|ty| {
                !self
                    .checker
                    .is_type_assignable_to_kind_ex(ty, TypeFlags::STRING_LIKE, true)
            })
            || self.may_end_at_an_element(node)
    }

    /// Whether a `?.` of the chain that ends at `node` may find an element of an empty array that
    /// is nullish where TypeScript says it is not.
    fn may_end_at_an_element(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut step = node;
        // (Down the source: bounded by its depth.)
        while is_optional_chain(ast, step) {
            let value = skip_parentheses(ast, step.expression(ast));
            if step.question_dot_token(ast).is_some() && self.absent_at_a_holder(value).is_some() {
                return true;
            }
            step = value;
        }
        false
    }

    /// The `null` and the `undefined` that the value of the expression `node` may be where it is
    /// an element of an empty array, by the holders of the array; `None` where it is neither.
    pub(super) fn absent_at_a_holder(&mut self, node: Node) -> Option<Absent> {
        let node = skip_parentheses(self.ast, node);
        let types = self.checker.elements_held_at(node).types;
        let absent = Absent {
            undefined: types.iter().any(|&ty| self.checker.may_be_undefined(ty)),
            null: types.iter().any(|&ty| {
                self.checker
                    .maybe_type_of_kind(ty, TypeFlags::NULL | TypeFlags::ANY_OR_UNKNOWN)
            }),
        };
        (absent.undefined || absent.null).then_some(absent)
    }

    /// The plain read of the member or the element that the expression `node` names, which `read`
    /// builds: noted before, where it may find an element of an empty array.
    pub(super) fn read_noted(
        &mut self,
        node: Node,
        read: impl FnOnce(&mut Self) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let found = self.found_by(node);
        let is_held = self.note_held(node, found)?;
        let (read, reached) = self.reach(read)?;
        if is_held && self.is_tested_read(&read.0) {
            self.sink(node, reached, CARRIED_LEVELS)?;
        }
        Ok(read)
    }

    /// Whether the read `node` of a member may find an element of an empty array, by what the
    /// checker asks of each place that takes the read; where it may, whether that may be
    /// `undefined`. (Of a key that may name any member it asks nothing: the back end's test of
    /// what the read finds stays.)
    fn found_by(&mut self, node: Node) -> Option<bool> {
        let held = self.checker.elements_held_at(node);
        (!held.is_none()).then(|| self.may_be_undefined(&held))
    }

    /// Whether one of the elements `held` may be `undefined`.
    fn may_be_undefined(&self, held: &HeldElements) -> bool {
        held.types
            .iter()
            .any(|&ty| self.checker.may_be_undefined(ty))
    }

    /// Notes the read of the element `element` of an object pattern, by the name of a member,
    /// where it may find an element of an empty array, and whether it may.
    pub(super) fn note_held_pattern(&mut self, element: Node) -> Step<bool> {
        let ast = self.ast;
        // (A nested pattern declares no name, nor does an assignment's.)
        let is_declared = element.kind(ast) == SyntaxKind::BindingElement
            && element.name(ast).kind(ast) == SyntaxKind::Identifier;
        let found = if is_declared {
            let held = self.checker.elements_held_by(element);
            (!held.is_none()).then(|| self.may_be_undefined(&held))
        } else {
            self.held_within_source(element)
        };
        self.note_held(element, found)
    }

    /// Counts the levels that carry what the read of the pattern's element `element` finds,
    /// `reached` levels deep.
    pub(super) fn sink_carried(&mut self, element: Node, reached: u32) -> Step<()> {
        self.sink(element, reached, CARRIED_LEVELS)
    }

    /// Whether the value that the pattern of `element` takes apart, with those around it, has an
    /// element of an empty array in it; where it has, whether that may be `undefined`.
    fn held_within_source(&mut self, element: Node) -> Option<bool> {
        let ast = self.ast;
        let mut node = element;
        // (Up the source: bounded by its depth.)
        let source = loop {
            let around = node.parent(ast);
            match around.kind(ast) {
                SyntaxKind::VariableDeclaration => break present(around.initializer(ast)),
                SyntaxKind::BinaryExpression if around.left(ast) == node => {
                    break present(around.right(ast));
                }
                SyntaxKind::BindingElement
                | SyntaxKind::ObjectBindingPattern
                | SyntaxKind::ArrayBindingPattern
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::ParenthesizedExpression => node = around,
                _ => break None,
            }
        };
        let source = source?;
        if let Some(&known) = self.held_reads.sources.get(&source) {
            return known;
        }
        let value = skip_parentheses(ast, source);
        let found = self.checker.is_undefined_held_within(value);
        self.held_reads.sources.insert(source, found);
        found
    }

    /// Notes the read written at `node` where it may find such an element, `found` that it may be
    /// `undefined`, and whether it may.
    fn note_held(&mut self, node: Node, found: Option<bool>) -> Step<bool> {
        let Some(is_undefined) = found else {
            return Ok(false);
        };
        let span = self.span(node)?;
        self.held_reads.found.insert(span, is_undefined);
        Ok(true)
    }

    /// The nodes that carry what the read `read` at `span`, of the type `ty` and not yet pushed,
    /// finds, where it may find an element of an empty array.
    pub(super) fn carrying(
        &mut self,
        read: &TypedExprKind,
        (span, ty): (Span, &Type),
    ) -> Step<Option<Carried>> {
        let Some(&is_undefined) = self.held_reads.found.get(&span) else {
            return Ok(None);
        };
        let is_carried = self.is_tested_read(read)
            // (An array of no element's type is of the array, whatever it holds.)
            && !matches!(ty.peel(), Type::Array(element) if **element == Type::Never);
        if !is_carried {
            return Ok(None);
        }
        // (A name's span is the read's too in `{ a }`, and the back end knows a local that may be
        // missing by it: these temporaries are of no such span.)
        let at = Span {
            end: span.start,
            ..span
        };
        let read = self.push_expr(TypedExprKind::Undefined, span, Type::Unknown)?;
        let (_, never) = self.held_in_any(read, (span, at), (&Type::Unknown, &Type::Never))?;
        let value = self.push_expr(never.clone(), span, Type::Never)?;
        let (temporary, typed) = self.held_in_any(value, (span, at), (ty, ty))?;
        Ok(Some(Carried {
            read,
            is_undefined,
            never,
            typed,
            temporary,
        }))
    }

    /// Carries what each such read finds to TypeScript's type of it, once the tree is lowered and
    /// each read that may find no value is decided at that type.
    pub(super) fn carry_held_reads(&mut self) -> Step<()> {
        if self.covering().has_errors() {
            return Ok(());
        }
        for (id, carried) in std::mem::take(&mut self.held_reads.carried) {
            self.carry(id, carried)?;
        }
        Ok(())
    }

    /// Puts `carried` in the place of the read `id`.
    fn carry(&mut self, id: ExprId, carried: Carried) -> Step<()> {
        let TypedExpr { kind, ty, span } = self.typed_ast.try_expr(id).map_err(arena)?.clone();
        // (A missing key of a record of `never` is `undefined` to the back end, as in JavaScript;
        // of any other, it is one where the read takes it.)
        let is_any = ty == Type::Never || carried.is_undefined || ty.holds_undefined();
        let at = if is_any {
            Type::Unknown
        } else {
            Type::union(vec![Type::empty_object(), Type::Null])
        };
        self.record_runtime_type_test(&at, span)?;
        self.collect_shapes(&at);
        if self.typed_ast.missing_reads_undefined.remove(&id) {
            self.typed_ast.missing_reads_undefined.insert(carried.read);
        }
        let read = self.typed_ast.try_expr_mut(carried.read).map_err(arena)?;
        (read.kind, read.ty) = (kind, at);
        let (declared, temporary) = carried.temporary;
        let kind = if ty == Type::Never {
            carried.never
        } else {
            // (Decided since to have room for `undefined`.)
            self.typed_ast.try_expr_mut(temporary).map_err(arena)?.ty = ty.clone();
            if let TypedStmtKind::Const { ty: held, .. } =
                &mut self.typed_ast.try_stmt_mut(declared).map_err(arena)?.kind
            {
                *held = ty;
            }
            carried.typed
        };
        self.typed_ast.try_expr_mut(id).map_err(arena)?.kind = kind;
        Ok(())
    }

    /// Whether the back end tests what the read `read` finds to be of the type of the read: one of
    /// a record by a key, or of a member that no field of the receiver's type declares.
    fn is_tested_read(&self, read: &TypedExprKind) -> bool {
        let of = |receiver: &ExprId| self.typed_ast.try_expr(*receiver).map(|read| &read.ty);
        match read {
            TypedExprKind::IndexAccess { receiver, .. } => of(receiver).is_ok_and(|ty| {
                !super::patterns::is_read_by_element(ty)
                    && !ty.is_string_shaped()
                    && !matches!(ty.peel(), Type::Uint8Array)
            }),
            TypedExprKind::FieldAccess { receiver, .. } => {
                of(receiver).is_ok_and(|ty| !matches!(ty.peel(), Type::Object { index: None, .. }))
            }
            _ => false,
        }
    }
}

fn arena(error: submilli_front_end::arena::ArenaError) -> Stop {
    Stop::Failed(error.into_compiler_failure(CompilerStage::Infer))
}
