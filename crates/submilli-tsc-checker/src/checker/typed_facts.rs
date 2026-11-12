//! The facts the checker records for the lowering to the runtime's typed
//! AST (INT-004, D-156): one named recording point, at the end of
//! `checkExpression`, that copies what the check of an expression computed
//! into a table the checker owns. The lowering reads the table after the
//! check; it never checks an expression again.
//!
//! The table is filled in `submilli` mode only. In `pin` mode the recording
//! point returns at once: it computes, allocates and changes nothing, so the
//! pin's results stay as they were.
//!
//! What it does not own: the facts themselves are the checker's (types,
//! symbols, signatures, links). The table holds their ids, which mean
//! nothing without this checker.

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

use crate::prelude::*;

/// What the check of one expression node computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpressionFacts {
    /// The type `checkExpression` returned: for a reference, its narrowed
    /// type at this read.
    pub ty: TypeId,
    /// The type the expression was checked against
    /// (`checkExpressionWithContextualType`), when it was.
    pub contextual: Option<TypeId>,
    /// For an identifier, the symbol it resolved to; for a property access
    /// (`a.b`), the member it resolved to (none for a read through an
    /// index signature).
    pub symbol: Option<SymbolId>,
    /// For an identifier that names a variable or parameter, that symbol's
    /// declared type, the one before narrowing: `ty` differs from it where
    /// the read is narrowed.
    pub declared: Option<TypeId>,
    /// For a call, the signature it resolved to.
    pub signature: Option<SignatureId>,
}

/// The recorded facts by expression node (D-156).
#[derive(Debug, Default)]
pub struct TypedFacts {
    /// Whether the checker records: in `submilli` mode only.
    recording: bool,
    expressions: FxHashMap<Node, ExpressionFacts>,
}

impl TypedFacts {
    /// A table that records when `recording` is set.
    #[must_use]
    pub fn new(recording: bool) -> Self {
        TypedFacts {
            recording,
            expressions: FxHashMap::default(),
        }
    }

    /// The facts of the expression `node`, when its check recorded any.
    #[must_use]
    pub fn expression(&self, node: Node) -> Option<&ExpressionFacts> {
        self.expressions.get(&node)
    }

    /// The number of recorded expressions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.expressions.len()
    }

    /// Whether nothing is recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.expressions.is_empty()
    }
}

/// The check modes whose types are provisional: an inferential pass, or one
/// that skips context-sensitive arguments or generic functions. A check in
/// one of them records nothing; the check that settles the node does. (The
/// settling check comes after such a pass wherever the pin's resolution
/// runs one, so today the skip only keeps a provisional record from ever
/// replacing a settled one.)
const PROVISIONAL_MODES: CheckMode = CheckMode::INFERENTIAL
    .union(CheckMode::SKIP_CONTEXT_SENSITIVE)
    .union(CheckMode::SKIP_GENERIC_FUNCTIONS);

impl Checker<'_> {
    /// The facts the checker recorded for the lowering.
    #[must_use]
    pub fn typed_facts(&self) -> &TypedFacts {
        &self.typed_facts
    }

    /// The recording point (D-156): `checkExpression` of `node` in
    /// `check_mode` gave `ty`. Records it with the contextual type the node
    /// was checked against and the symbol, declared type and signature its
    /// check left in the links. A later check of the node replaces the
    /// record.
    #[inline]
    pub(crate) fn record_expression(&mut self, node: Node, ty: TypeId, check_mode: CheckMode) {
        if !self.typed_facts.recording || check_mode.intersects(PROVISIONAL_MODES) {
            return;
        }
        self.record_expression_facts(node, ty);
    }

    #[inline(never)]
    fn record_expression_facts(&mut self, node: Node, ty: TypeId) {
        // `checkExpressionWithContextualType` pushes the node's contextual
        // type and checks it: at the check's end that entry is the top. (An
        // object or array literal's own cached entry is popped before its
        // check ends; one that were not would be no contextual type.)
        let contextual = self
            .contextual_infos
            .last()
            .filter(|info| info.node == node && !info.is_cache && info.t.is_some())
            .map(|info| info.t);
        let (symbol, declared) = match node.kind(self.ast) {
            SyntaxKind::Identifier => self.recorded_reference(node),
            SyntaxKind::PropertyAccessExpression => (self.recorded_member(node), None),
            _ => (None, None),
        };
        let signature = if is_call_like_expression(self.ast, node) {
            self.signature_links
                .try_get(node)
                .map(|links| links.resolved_signature)
                // The resolving marker is back to the result once the call's
                // check ends; a marker would be no signature.
                .filter(|signature| signature.is_some() && *signature != self.resolving_signature)
        } else {
            None
        };
        self.typed_facts.expressions.insert(
            node,
            ExpressionFacts {
                ty,
                contextual,
                symbol,
                declared,
                signature,
            },
        );
    }

    /// The type arguments the call signature `signature` was resolved
    /// with, one per type parameter of the generic signature it
    /// instantiates, in their order: the targets of its mapper, which the
    /// check made from that signature's type parameters
    /// (`getSignatureInstantiation`). They are read from the mapper:
    /// nothing is instantiated, so a read costs no search of the mapper
    /// and none of the checker's instantiation count. `None` for a
    /// signature that instantiates none (it has no target and no mapper).
    /// The mapper's shape is a defence: the check makes one of a single
    /// pair for one type parameter and of two lists for more
    /// (`newTypeMapper`), over the target's own type parameters.
    pub fn resolved_type_arguments(&self, signature: SignatureId) -> Option<SharedList<TypeId>> {
        let resolved = self.sig(signature);
        if resolved.target.is_nil() || resolved.mapper.is_nil() {
            return None;
        }
        let type_parameters = &self.sig(resolved.target).type_parameters;
        match self.mapper(resolved.mapper) {
            TypeMapper::Simple(simple) => (type_parameters.len() == 1
                && type_parameters.first() == Some(&simple.source))
            .then(|| SharedList::from(&[simple.target][..])),
            TypeMapper::Array(array, _) => (array.sources.len() == type_parameters.len()
                && array.targets.len() == type_parameters.len()
                && array.sources.first() == type_parameters.first())
            .then(|| array.targets.clone()),
            TypeMapper::Base(_)
            | TypeMapper::ArrayToSingle(_)
            | TypeMapper::Deferred(_)
            | TypeMapper::Function(_)
            | TypeMapper::Merged(_)
            | TypeMapper::Composite(_)
            | TypeMapper::Inference(_) => None,
        }
    }

    /// Starts a question the lowering asks after the check (a member's
    /// type in an instantiation, a relation between two types): the count
    /// of instantiations starts again, as the check starts it again at
    /// each statement (`checkSourceElement`). The count stops a runaway
    /// instantiation within one statement; what the check left of its
    /// last statement's is no part of a later question, which would
    /// otherwise meet the limit by the sum of unrelated work and read
    /// the error type.
    pub fn begin_query(&mut self) {
        self.instantiation_count = 0;
    }

    /// The member the property access `node` resolved to, as
    /// `check_property_access_expression_or_qualified_name` left it in the
    /// links (no lookup runs here). A node's links may exist and hold no
    /// symbol (a read through an index signature): the nil id is no
    /// member, so that no reader of the facts meets one.
    fn recorded_member(&self, node: Node) -> Option<SymbolId> {
        self.symbol_node_links
            .try_get(node)
            .map(|links| links.resolved_symbol)
            .filter(|symbol| symbol.is_some())
    }

    /// The symbol the identifier `node` resolved to, and the declared type
    /// of the variable or parameter it names, as `check_identifier` left
    /// them in the links (no lookup runs here: an identifier whose check
    /// resolved nothing records none).
    fn recorded_reference(&self, node: Node) -> (Option<SymbolId>, Option<TypeId>) {
        let Some(symbol) = self
            .symbol_node_links
            .try_get(node)
            .map(|links| links.resolved_symbol)
            .filter(|symbol| symbol.is_some())
        else {
            return (None, None);
        };
        // `check_identifier` narrows the type of the export symbol of an
        // exported variable (Go `getExportSymbolOfValueSymbolIfExported`).
        let local_or_export = self.get_export_symbol_of_value_symbol_if_exported(symbol);
        let declared = if self
            .sym(local_or_export)
            .flags
            .intersects(SymbolFlags::VARIABLE)
        {
            self.value_symbol_links
                .try_get_without_id(local_or_export)
                .map(|links| links.resolved_type)
                .filter(|declared| declared.is_some())
        } else {
            None
        };
        (Some(symbol), declared)
    }
}
