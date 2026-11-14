//! Narrowed reads (INT-006, D-227, D-228): a read of a name whose type at
//! the read the checker narrowed, by a condition, an assignment, an
//! initializer or a branch that ends.
//!
//! The checker decides every narrowing: the flow walk is the pin's, and the
//! lowering reads what it recorded for the reference (`typed_facts`, the
//! read's type beside the variable's declared one). A narrowed read is the
//! contract's `Narrowed` around the plain read: its `source` is the read
//! at the declared type, its `inner` a `LocalNarrowRef` of a binding of
//! its own (`#narrow_<n>`) at the narrowed type, and its `cast_info` the
//! cast between the two (`cast_info_for`). The back end evaluates the
//! source, casts it and reads the binding; the scope of the binding is
//! that one read. No `NarrowRegion` is built: a region would state where
//! a narrowing holds, which is the flow walk's to say, read by read.
//!
//! The read has the type TypeScript gives it, whatever narrowed it. Where
//! TypeScript's narrowing does not hold at run time (a call between the
//! check and the read assigns the variable; the false branch of a `??`
//! condition), the tree still says what the checker says, and the back
//! end, which trusts the tree's types, may run the program unlike
//! JavaScript: the `Proposed` rows of `docs/divergences.md` §7
//! (`narrowing-across-calls`, `coalesce-condition-narrowing` and the
//! others), for the operator, who decides what such programs become. The
//! lowering has no rule of its own about them.
//!
//! What this module does not own: a narrowed property or element (a
//! `ReferencePath` with a chain), which comes with the reads of fields and
//! elements (INT-019).

use submilli_front_end::narrowing::{BindingId, ReferencePath, ScopeId, cast_info_for};
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{Ident, Type};

use super::script::{Lowerer, Step};
use crate::prelude::{Node, TypeId};

/// The state of the narrowed reads of one script.
#[derive(Default)]
pub(super) struct Narrowing {
    /// How many bindings of narrowed reads the tree has (`#narrow_<n>`).
    bindings: u32,
    /// The scopes around the node being lowered, innermost last, and how
    /// many scopes the walk entered.
    scopes: Vec<ScopeId>,
    entered: u32,
}

impl Lowerer<'_, '_> {
    /// Enters a scope of locals: a function's parameters, or a block.
    pub(super) fn enter_scope(&mut self) {
        let narrowing = &mut self.narrowing;
        narrowing.entered = narrowing.entered.saturating_add(1);
        narrowing.scopes.push(ScopeId(narrowing.entered));
    }

    pub(super) fn leave_scope(&mut self) {
        self.narrowing.scopes.pop();
    }

    /// The scope a local declared here is declared in. (The top level
    /// declares globals: a defence.)
    pub(super) fn current_scope(&self) -> ScopeId {
        self.narrowing.scopes.last().copied().unwrap_or(ScopeId(0))
    }

    /// The type the checker narrowed the read `node` of a variable to,
    /// when it did: the type it recorded for the read is not the
    /// variable's declared one. (Two types of the checker may be one of
    /// the contract's: [`Self::narrowed_read`] tells.) A read with no
    /// declared type recorded is refused: a defence, as the check of
    /// every variable read records it.
    pub(super) fn narrowed_to(&mut self, node: Node) -> Step<Option<TypeId>> {
        let Some(facts) = self.checker.typed_facts().expression(node).copied() else {
            return Err(self.refuse_kind(node));
        };
        match facts.declared {
            Some(declared) if declared == facts.ty => Ok(None),
            Some(_) => Ok(Some(facts.ty)),
            None => {
                let name = self.source_text(node);
                let note = format!("the type checker recorded no declared type for `{name}` here");
                Err(self.refuse_with_note(node, &format!("the narrowing of `{name}`"), note))
            }
        }
    }

    /// The read `read` of the name `node`, of the declared type `declared`
    /// in the tree, which names the binding `root`: itself, or, where the
    /// checker narrowed the read to `narrowed`, the `Narrowed` around it
    /// (see the module documentation).
    pub(super) fn narrowed_read(
        &mut self,
        node: Node,
        read: TypedExprKind,
        declared: Type,
        narrowed: Option<TypeId>,
        root: BindingId,
    ) -> Step<(TypedExprKind, Type)> {
        let Some(narrowed) = narrowed else {
            return Ok((read, declared));
        };
        let narrowed_ty = self.lower_type_at(narrowed, node)?;
        // Two types of the checker that are one type of the contract (a
        // place declared `NoInfer<T>` holds a `T`: the mark is no
        // narrowing): the read is the plain one.
        if narrowed_ty == declared {
            return Ok((read, declared));
        }
        let span = self.span(node)?;
        let binding = Ident {
            name: format!("#narrow_{}", self.narrowing.bindings),
            span,
        };
        self.narrowing.bindings = self.narrowing.bindings.saturating_add(1);
        let path = ReferencePath::root(root);
        // The source and the binding's read are a level below the node.
        self.enter(node)?;
        let source = self.push_expr(read, span, declared.clone());
        let inner = self.push_expr(
            TypedExprKind::LocalNarrowRef {
                binding: binding.clone(),
                path: path.clone(),
            },
            span,
            narrowed_ty.clone(),
        );
        self.leave();
        Ok((
            TypedExprKind::Narrowed {
                path,
                source: source?,
                binding,
                cast_info: cast_info_for(declared, narrowed_ty.clone()),
                inner: inner?,
            },
            narrowed_ty,
        ))
    }
}
