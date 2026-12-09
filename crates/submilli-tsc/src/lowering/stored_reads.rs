//! Row `missing-read-storage` (the operator's O-137, D-278; INT-141,
//! D-779): a read that may find no value (row `missing-value`) stored into
//! a place TypeScript narrows by the store keeps `undefined` there.
//!
//! TypeScript narrows a module-level binding, a parameter (by its written
//! default too), a local a closure captures, and a property or an element
//! it admits as a reference (`isNarrowableReference`) to the stored
//! value's type `T` where the place's declared type names `undefined`. A
//! read that may find no value is typed `T` though JavaScript stores
//! `undefined`, so a later read of the place at `T` would read `undefined`
//! with nothing to test it (upstream's back end keeps no present flag for
//! such a place). As upstream built it (SUB-2148, "As built": "Globals and
//! fields that take a missing read keep `T | undefined` in their flow
//! type. A read at `T` there is a compile error, not a checked read"):
//!
//! - the store takes the missing value as `undefined` (`missing_reads`,
//!   from the stores recorded here, [`Lowerer::is_storage_store`]);
//! - a read of the place the store reaches, which TypeScript narrowed to a
//!   type with no `undefined`, is decided where it is used: at a check of
//!   row `missing-value` (`??`, `||`, `!`, `typeof`, `===`, `!==`, `==`,
//!   `!=`, a test, `&&` in a test, the base of `?.`, a `switch` with a
//!   `default`, a cast to a type that names `undefined`) or going into a
//!   place whose type names `undefined` that TypeScript does not narrow by
//!   it (an argument's parameter, a written result, a contextual literal's
//!   member, a target TypeScript does not narrow), it is retyped `T |
//!   undefined` as a read that may miss is (`missing_reads`); anywhere
//!   else it is this rule's error (STC0041): "expected `T`, got `T |
//!   undefined`", with the repair, check the place before using it. A
//!   read TypeScript narrowed to `never` (`G === undefined` after the
//!   store) is `undefined` there: the rule's error at `T`, a planned
//!   refusal at a check (D-780).
//!
//! Which reads a store reaches is the checker's flow walk read back
//! (`getTypeAtFlowNode`), with its own narrowing primitives asked of
//! `undefined` alone: from each read, back through the flow graph, to an
//! assignment of the same reference (`isMatchingReference`) whose value may
//! hold a read that may find no value, or to the start of the function of a
//! parameter whose written default may; a path ends at another assignment
//! of the reference (or of what holds it), at a condition, a `switch`
//! clause or an assertion that takes `undefined` out (`narrowType` of
//! `undefined` is `never`), at a function's start (a closure's goes on
//! into the function around it as the checker's walk of a name does), and
//! at unreachable code. A `&&=` keeps the old value where it is falsy, so
//! its store goes on to what was stored before it.
//!
//! The rule runs before anything is lowered: its errors join those
//! reported before the lowering, so a rejected read is a placeholder and
//! what holds it is covered by its error (INT-026, one root). It reads the
//! lowering's own criterion of a value that may hold a read that may find
//! no value (`may_hold_missing_read`), which is why it is decided here and
//! not in the layer of rules beside the checker (D-779); it only adds
//! errors, and the checker is the pin's.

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
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::{Diagnostic, Severity};

use super::expressions::skip_parentheses;
use super::script::Lowerer;
use crate::prelude::{
    FlowFlags, FlowNodeId, FlowState, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
    TypePredicateKind, is_type_node_kind,
};

/// The most flow nodes the walks of the reads of one flow container
/// visit: a read in a long function walks back to its start, once per
/// reference, which a function of many references makes quadratic, as the
/// checker's own walks are (whose limit, TS2563, is per function too).
const MAX_FLOW_STEPS: usize = 1 << 22;

/// The source text of a read the rule's message quotes, at most.
const MAX_QUOTED: usize = 64;

/// The rule's state over one program.
#[derive(Default)]
pub(super) struct StoredReads {
    /// The reads a store of a missing value reaches that are checked or go
    /// into a place whose type names `undefined`: the lowering retypes
    /// them as reads that may find no value (`missing_reads`).
    pub(super) checked: FxHashSet<Node>,
    /// The variables a closure reads (by their symbols): a closure's read
    /// of a function's local is the local's capture, which holds no read
    /// (`missing_reads`' `can_hold`).
    captured: FxHashSet<SymbolId>,
    /// The names of `captured`'s variables.
    captured_names: FxHashSet<String>,
    /// Whether each value, as it is written, is a store of the rule
    /// ([`Lowerer::is_storage_store`]).
    stores: FxHashMap<Node, bool>,
    /// The flow nodes the walks of each flow container's reads visited,
    /// of [`MAX_FLOW_STEPS`].
    steps: FxHashMap<Node, usize>,
    /// The value of a store of a missing value into each parameter (its
    /// default, or an assignment), one of them.
    parameter_stores: FxHashMap<SymbolId, Node>,
}

/// A read the rule decides: of a place a store of a missing value may
/// reach, narrowed by TypeScript to a type with no `undefined` (`never`
/// included).
struct Candidate {
    read: Node,
    /// TypeScript's type of the reference before narrowing, which names
    /// `undefined`.
    declared: TypeId,
    /// TypeScript's type of the read.
    narrowed: TypeId,
}

/// One node of a walk's graph: whether it is a store of a missing value,
/// and the nodes after it on the way to the reads.
struct WalkNode {
    /// The value of the store of a missing value the node is, if it is.
    store: Option<Node>,
    successors: Vec<usize>,
}

impl<'a> Lowerer<'_, 'a> {
    /// The rule's errors, one per read a store of a missing value reaches
    /// that is neither checked nor going into a place whose type names
    /// `undefined`; the reads it reaches that are, kept for the lowering
    /// (`StoredReads::checked`). A read an error reported before the
    /// lowering covers is that error's.
    ///
    /// # Errors
    ///
    /// A limit failure past [`MAX_FLOW_STEPS`], an internal failure for a
    /// node whose range does not fit its file.
    pub(super) fn decide_stored_reads(&mut self) -> Result<Vec<Diagnostic>, CompilerFailure> {
        let ast = self.ast;
        let roots: Vec<Node> = self.modules.roots().collect();
        // One walk of the syntax, which keeps each node's function (or
        // class member's initializer): the references of each variable
        // from a closure, the stored places' roots, the candidate reads.
        let mut nodes = Vec::new();
        let mut containers: FxHashMap<Node, Node> = FxHashMap::default();
        let mut stack: Vec<(Node, Node)> = roots
            .into_iter()
            .map(|root| (root, local_container(ast, root)))
            .collect();
        while let Some((node, container)) = stack.pop() {
            // (A type, `typeof G` included, reads nothing at run time; a
            // class's `extends` expression does.)
            let kind = node.kind(ast);
            if is_type_node_kind(kind) && kind != SyntaxKind::ExpressionWithTypeArguments {
                continue;
            }
            let inner = if is_local_container(ast, node) {
                node
            } else {
                container
            };
            node.for_each_child(ast, |child| {
                stack.push((child, inner));
                false
            });
            containers.insert(node, container);
            nodes.push(node);
        }
        for node in &nodes {
            self.note_capture(*node, &containers);
        }
        let mut stored_roots: FxHashSet<String> = FxHashSet::default();
        for node in &nodes {
            if let Some((target, value)) = self.store_target(*node)
                && let Some(root) = reference_root(ast, target)
            {
                stored_roots.insert(root);
                // A parameter's store, which a closure's read of it may
                // be reached from anywhere (`outer_parameter_store`).
                let name = skip_outer(ast, target);
                if name.kind(ast) == SyntaxKind::Identifier {
                    let symbol = self.variable_of(name);
                    if self
                        .variable_declaration(symbol)
                        .is_some_and(|declaration| declaration.kind(ast) == SyntaxKind::Parameter)
                    {
                        self.stored_reads
                            .parameter_stores
                            .entry(symbol)
                            .or_insert(value);
                    }
                }
            }
        }
        if stored_roots.is_empty() {
            self.missing_facts.forget_values();
            return Ok(Vec::new());
        }
        // The candidates by their flow container and reference, in source
        // order (`nodes` is in the reverse of it within each parent).
        // (Each group: its representative read, the reference's declared
        // type, its reads.)
        let mut groups: Vec<(Node, TypeId, Vec<Candidate>)> = Vec::new();
        let mut by_key: FxHashMap<(Node, String, SymbolId), Vec<usize>> = FxHashMap::default();
        for node in nodes.iter().rev() {
            let Some(candidate) = self.candidate(*node) else {
                continue;
            };
            let Some(root) = reference_root(ast, *node) else {
                continue;
            };
            if !stored_roots.contains(&root) {
                continue;
            }
            let container = self.flow_container_of(*node);
            // (By the names TypeScript matches and the root's variable:
            // references a bucket holds match but for an unusual form,
            // and each comparison is charged as a step of the walks.)
            let key = self.group_key(*node);
            let root = self.root_variable(*node);
            let candidates = by_key.entry((container, key, root)).or_default();
            let mut placed = None;
            for group in candidates.iter().copied() {
                self.charge_step(container, *node)?;
                if let Some((rep, _, _)) = groups.get(group)
                    && self.checker.is_matching_reference(*rep, *node)
                {
                    placed = Some(group);
                    break;
                }
            }
            match placed.and_then(|group| groups.get_mut(group)) {
                Some((_, _, members)) => members.push(candidate),
                None => {
                    candidates.push(groups.len());
                    groups.push((*node, candidate.declared, vec![candidate]));
                }
            }
        }
        let mut diagnostics = Vec::new();
        for (rep, declared, members) in groups {
            let container = self.flow_container_of(rep);
            let starts: Vec<FlowNodeId> = members
                .iter()
                .map(|member| member.read.flow_node(ast))
                .collect();
            let reached = self.reached_reads(rep, container, declared, &starts)?;
            for (member, reached) in members.iter().zip(reached) {
                let Some(store) = reached else {
                    continue;
                };
                let span = self.node_span(member.read)?;
                if self.covering().is_within(span) {
                    continue;
                }
                // A read TypeScript narrowed to `never` (`G === undefined`
                // after the store, whose type TypeScript gives as `T`) is
                // `undefined` there under the row: no check retypes it
                // yet, and at `T` it is the rule's error.
                let never = self.is_never_type(member.narrowed);
                let checked = self.is_checked_read(member.read);
                if checked && !never {
                    self.stored_reads.checked.insert(member.read);
                } else if checked || self.takes_undefined_where_used(member) {
                    // TypeScript takes the value as `T | undefined` there
                    // (row `missing-read-storage`'s type of the place), a
                    // use the post-pass does not retype yet: a planned
                    // refusal (INT-144, I-693, I-704).
                    let shown = self.shown_type(member);
                    let construct = format!(
                        "{}, which may hold the missing value of a read stored into it, where it is taken as `{} | undefined`",
                        self.quoted_read(member.read),
                        self.type_text(shown)
                    );
                    diagnostics.push(super::not_lowered(
                        self.files,
                        member.read,
                        &construct,
                        self.checked(),
                    )?);
                } else {
                    diagnostics.push(self.stored_read_error(member, span, store)?);
                }
            }
        }
        // (The answers of `may_hold_missing_read` given before the checked
        // reads were known, which are such values, and before the lowering
        // declared the locals whose values it follows.)
        self.missing_facts.forget_values();
        Ok(diagnostics)
    }

    /// Notes the variable `node` reads, where it is a name read in another
    /// function (or class member's initializer) than its declaration's.
    fn note_capture(&mut self, node: Node, containers: &FxHashMap<Node, Node>) {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return;
        }
        let Some(symbol) = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
        else {
            return;
        };
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        if self.stored_reads.captured.contains(&symbol) {
            return;
        }
        let Some(declaration) = self.variable_declaration(symbol) else {
            return;
        };
        // (A declaration outside the walk's files, a library's, is in
        // another container than any read of the program.)
        if containers.get(&node) != containers.get(&declaration) {
            self.stored_reads.captured.insert(symbol);
            self.stored_reads
                .captured_names
                .insert(node.text(ast).to_string());
        }
    }

    /// Whether the reference `reference` (a read or a store's target, in
    /// parentheses or not) is a place of the rule: a module-level binding,
    /// a parameter, a local a closure reads, or a property or an element
    /// TypeScript narrows by a store (`isNarrowableReference`). A
    /// function's own local no closure reads holds a read itself
    /// (`missing_reads`, row `missing-value`).
    pub(super) fn is_storage_place(&mut self, reference: Node) -> bool {
        let ast = self.ast;
        let reference = skip_outer(ast, reference);
        match reference.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.variable_of(reference);
                self.is_storage_variable(symbol)
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                crate::prelude::is_narrowable_reference(ast, reference)
                    && self.accesses_are_named(reference)
            }
            _ => false,
        }
    }

    /// Whether each element access of the reference `reference` is by a
    /// key `isMatchingReference` matches, so that TypeScript narrows it by
    /// a store: a key it names (`getAccessedPropertyName`: a literal, or a
    /// name of a literal-typed constant), or a name of a constant, or of a
    /// parameter or mutable local never assigned. `ys[i]` of a `let i`
    /// assigned somewhere is no place TypeScript narrows. Down the
    /// reference: as deep as the source nests.
    fn accesses_are_named(&mut self, reference: Node) -> bool {
        let ast = self.ast;
        let mut node = reference;
        loop {
            node = skip_outer(ast, node);
            match node.kind(ast) {
                SyntaxKind::ElementAccessExpression => {
                    if !self.is_matched_key(node.argument_expression(ast)) {
                        return false;
                    }
                    node = node.expression(ast);
                }
                SyntaxKind::PropertyAccessExpression => node = node.expression(ast),
                _ => return true,
            }
        }
    }

    /// Whether `isMatchingReference` matches element accesses by the key
    /// `key` (of the access `key`'s parent).
    fn is_matched_key(&mut self, key: Node) -> bool {
        let ast = self.ast;
        if self
            .checker
            .try_get_element_access_expression_name(key.parent(ast))
            .1
        {
            return true;
        }
        if key.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(key);
        !symbol.is_nil()
            && (self.checker.is_constant_variable(symbol)
                || (self.checker.is_parameter_or_mutable_local_variable(symbol)
                    && !self.checker.is_symbol_assigned(symbol)))
    }

    /// The variable the name `name` reads or writes: the checker's recorded
    /// symbol of the read (a shorthand member's name reads the variable, not
    /// the member), else the symbol at the name.
    fn variable_of(&mut self, name: Node) -> SymbolId {
        let symbol = if let Some(symbol) = self
            .checker
            .typed_facts()
            .expression(name)
            .and_then(|facts| facts.symbol)
        {
            symbol
        } else if name.parent(self.ast).kind(self.ast) == SyntaxKind::ShorthandPropertyAssignment {
            self.checker
                .get_shorthand_assignment_value_symbol(name.parent(self.ast))
        } else {
            self.checker.get_symbol_at_location(name, true)
        };
        if symbol.is_nil() {
            return symbol;
        }
        // (An exported variable's local symbol has no declaration: the
        // export's, as the binder's `declareModuleMember` makes it.)
        self.checker
            .get_export_symbol_of_value_symbol_if_exported(symbol)
    }

    /// The variable at the root of the reference `reference` (`o` of
    /// `o.a[0]`); none for `this` and `super`. Down the reference: as deep
    /// as the source nests.
    fn root_variable(&mut self, reference: Node) -> SymbolId {
        let ast = self.ast;
        let mut node = reference;
        loop {
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression => node = node.expression(ast),
                SyntaxKind::Identifier => return self.variable_of(node),
                _ => return SymbolId::NIL,
            }
        }
    }

    /// The declaration of the variable `symbol`, if it has one.
    fn variable_declaration(&self, symbol: SymbolId) -> Option<Node> {
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        (!declaration.is_nil()).then_some(declaration)
    }

    /// Whether the variable `symbol` is a place of the rule
    /// ([`Self::is_storage_place`]).
    fn is_storage_variable(&mut self, symbol: SymbolId) -> bool {
        // (`symbol` is `variable_of`'s: the export's, where exported.)
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::VARIABLE)
        {
            return false;
        }
        let Some(declaration) = self.variable_declaration(symbol) else {
            return false;
        };
        match declaration.kind(self.ast) {
            SyntaxKind::Parameter => true,
            SyntaxKind::VariableDeclaration => {
                is_module_level(self.ast, declaration)
                    || self.stored_reads.captured.contains(&symbol)
            }
            _ => false,
        }
    }

    /// The target of the store `node` is, where it stores a value of the
    /// rule ([`Self::is_storage_store`]): an assignment's (`=`, `??=`,
    /// `||=`, `&&=`) target, a variable's name, a parameter's name.
    fn store_target(&mut self, node: Node) -> Option<(Node, Node)> {
        let ast = self.ast;
        let (target, value) = match node.kind(ast) {
            SyntaxKind::BinaryExpression if is_storing_operator(ast, node) => {
                (node.left(ast), node.right(ast))
            }
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter => {
                (node.name(ast), node.initializer(ast))
            }
            _ => return None,
        };
        (value.is_some() && self.is_storage_store(value)).then_some((target, value))
    }

    /// Whether the value `value` (as written, in parentheses or not) is
    /// stored into a place of the rule whose declared type names
    /// `undefined`, and may hold a read that may find no value
    /// (`may_hold_missing_read`): the store takes it as `undefined`
    /// (`missing_reads`), and the rule decides the reads it reaches. Of an
    /// assignment's value (`=`, `??=`, `||=`, `&&=`; the right operand of a
    /// logical one), a module-level or captured variable's initializer, a
    /// parameter's written default. Decided once per value.
    pub(super) fn is_storage_store(&mut self, value: Node) -> bool {
        if let Some(stores) = self.stored_reads.stores.get(&value) {
            return *stores;
        }
        let stores = self.decide_storage_store(value);
        self.stored_reads.stores.insert(value, stores);
        stores
    }

    fn decide_storage_store(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let parent = value.parent(ast);
        let declared = match parent.kind(ast) {
            SyntaxKind::BinaryExpression
                if parent.right(ast) == value && is_storing_operator(ast, parent) =>
            {
                let target = parent.left(ast);
                if !self.is_storage_place(target) {
                    return false;
                }
                let reference = skip_outer(ast, target);
                self.checker.begin_query();
                if reference == target {
                    crate::generic_conversions::slot_type(self.checker, ast, value)
                } else {
                    // A target through `!` (`G! = xs[5]`) is checked as
                    // `T` less `undefined`, but writes the reference, of
                    // its declared type (`checkReferenceExpression`).
                    Some(self.checker.get_type_of_expression(reference))
                }
            }
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                if parent.initializer(ast) == value =>
            {
                let name = parent.name(ast);
                if name.kind(ast) != SyntaxKind::Identifier
                    || (parent.kind(ast) == SyntaxKind::VariableDeclaration
                        && !self.is_storage_place(name))
                    || !parent.type_(ast).is_some()
                {
                    return false;
                }
                let symbol = self.checker.get_symbol_of_declaration(parent);
                if symbol.is_nil() {
                    return false;
                }
                Some(self.checker.get_type_of_symbol(symbol))
            }
            _ => return false,
        };
        declared.is_some_and(|declared| self.checker_names_undefined(declared))
            && self.may_hold_missing_read(value)
    }

    /// The read `node`, where the rule decides it: a reference TypeScript
    /// narrowed to a type with no `undefined` of a place whose declared
    /// type names `undefined`.
    fn candidate(&mut self, node: Node) -> Option<Candidate> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
        ) {
            return None;
        }
        // (The pin records a declared type of a read only, a compound
        // assignment's or an update's target included, not of the target
        // of `=` or of a logical assignment.)
        let facts = *self.checker.typed_facts().expression(node)?;
        let declared = if facts.narrowed_inside {
            match facts.symbol {
                Some(member) => self.checker.get_type_of_symbol(member),
                // A key of a union of literals (`o[k]`, `k: "a" | "b"`):
                // the receiver's type indexed by the key's, as the walk
                // was asked with a part of it (`access_narrowing`).
                None => self.unnarrowed_indexed_access(node)?,
            }
        } else {
            facts.declared?
        };
        if declared == facts.ty
            || !self.checker_names_undefined(declared)
            || self.may_hold_undefined(facts.ty)
            || self
                .checker
                .ty(facts.ty)
                .flags
                .intersects(TypeFlags::ANY | TypeFlags::UNKNOWN)
            || self.checker.is_error_type(facts.ty)
            || !self.is_storage_place(node)
        {
            return None;
        }
        Some(Candidate {
            read: node,
            declared,
            narrowed: facts.ty,
        })
    }

    /// Whether a value of the checker's type `ty` may be `undefined`: a
    /// member of it is `undefined` or `void`.
    fn may_hold_undefined(&self, ty: TypeId) -> bool {
        let undefined = TypeFlags::UNDEFINED | TypeFlags::VOID;
        match &self.checker.ty(ty).data {
            crate::prelude::TypeData::Union(union) => union
                .union_or_intersection
                .types
                .iter()
                .any(|member| self.checker.ty(*member).flags.intersects(undefined)),
            _ => self.checker.ty(ty).flags.intersects(undefined),
        }
    }

    /// The function at whose start the checker's walk of the read `read`
    /// begins (`checkIdentifier`'s `flowContainer`): its own; of a name read
    /// in a closure (a function expression, an arrow, an object literal's
    /// or a class expression's method or accessor) of a constant (not an
    /// evolving array) or of a parameter or a mutable local past its last
    /// assignment, the functions around it up to its declaration's.
    fn flow_container_of(&mut self, read: Node) -> Node {
        let ast = self.ast;
        let mut container = self.checker.get_control_flow_container(read);
        if read.kind(ast) != SyntaxKind::Identifier {
            return container;
        }
        let Some((Some(symbol), declared)) = self
            .checker
            .typed_facts()
            .expression(read)
            .map(|facts| (facts.symbol, facts.declared))
        else {
            return container;
        };
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        let Some(declaration) = self.variable_declaration(symbol) else {
            return container;
        };
        let declaration_container = self.checker.get_control_flow_container(declaration);
        let evolving_array = declared == Some(self.checker.auto_array_type);
        // (Each step is one function out: as deep as the source nests.)
        while container != declaration_container
            && (crate::ast::is_function_expression_or_arrow_function(ast, container)
                || crate::ast::is_object_literal_or_class_expression_method_or_accessor(
                    ast, container,
                ))
            && (self.checker.is_constant_variable(symbol) && !evolving_array
                || self.checker.is_parameter_or_mutable_local_variable(symbol)
                    && self.checker.is_past_last_assignment(symbol, read))
        {
            container = self.checker.get_control_flow_container(container);
        }
        container
    }

    /// Whether a store of a missing value reaches each of the reads of the
    /// reference `rep` (a matching reference of each, `isMatchingReference`)
    /// at the flow nodes `starts`, whose walks begin at `container`, with
    /// `undefined` in the reference's type all the way
    /// ([`WalkNode`]): the graph back from the reads is built once, then
    /// what the stores reach is found forward. Linear in the graph.
    ///
    /// # Errors
    ///
    /// A limit failure past [`MAX_FLOW_STEPS`].
    fn reached_reads(
        &mut self,
        rep: Node,
        container: Node,
        declared: TypeId,
        starts: &[FlowNodeId],
    ) -> Result<Vec<Option<Node>>, CompilerFailure> {
        let ast = self.ast;
        let member = matches!(
            rep.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        );
        let mut flow = FlowState {
            reference: rep,
            reference_kind: rep.kind(ast),
            declared_type: declared,
            initial_type: declared,
            flow_container: container,
            ..FlowState::default()
        };
        let mut index: FxHashMap<FlowNodeId, usize> = FxHashMap::default();
        let mut nodes: Vec<WalkNode> = Vec::new();
        let mut pending: Vec<FlowNodeId> = Vec::new();
        let mut of = |at: FlowNodeId, nodes: &mut Vec<WalkNode>, pending: &mut Vec<FlowNodeId>| {
            *index.entry(at).or_insert_with(|| {
                nodes.push(WalkNode {
                    store: None,
                    successors: Vec::new(),
                });
                pending.push(at);
                nodes.len().saturating_sub(1)
            })
        };
        let reads: Vec<Option<usize>> = starts
            .iter()
            .map(|start| (!start.is_nil()).then(|| of(*start, &mut nodes, &mut pending)))
            .collect();
        let mut next: Vec<FlowNodeId> = Vec::new();
        while let Some(at_flow) = pending.pop() {
            self.charge_step(container, rep)?;
            let at = of(at_flow, &mut nodes, &mut pending);
            let data = at_flow.get_flow(ast);
            let flags = data.flags;
            let mut store = None;
            next.clear();
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                let target = data.node;
                if target.is_nil() {
                    next.push(data.antecedent);
                } else if self.checker.is_matching_reference(rep, target) {
                    let (stores, keeps_old) = self.assignment_stores(target);
                    store = stores;
                    if keeps_old {
                        next.push(data.antecedent);
                    }
                } else if !self.checker.contains_matching_reference(rep, target) {
                    next.push(data.antecedent);
                }
            } else if flags.intersects(FlowFlags::CONDITION) {
                let assume = flags.intersects(FlowFlags::TRUE_CONDITION);
                let undefined = self.checker.undefined_type;
                let narrowed = self
                    .checker
                    .narrow_type(&mut flow, undefined, data.node, assume);
                if !self.is_never_type(narrowed) {
                    next.push(data.antecedent);
                }
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                if self.clause_keeps_undefined(&mut flow, at_flow) {
                    next.push(data.antecedent);
                }
            } else if flags.intersects(FlowFlags::CALL) {
                if self.call_keeps_undefined(&mut flow, data.node) {
                    next.push(data.antecedent);
                }
            } else if flags.intersects(FlowFlags::LABEL) {
                next.extend(data.antecedents.iter().copied());
            } else if flags.intersects(FlowFlags::ARRAY_MUTATION | FlowFlags::REDUCE_LABEL) {
                next.push(data.antecedent);
            } else if flags.intersects(FlowFlags::START) {
                let start = data.node;
                if !start.is_nil() && start != container && !member {
                    next.push(start.flow_node(ast));
                } else {
                    store = self
                        .default_stores(rep, container)
                        .or_else(|| self.outer_parameter_store(rep, container));
                }
            }
            for antecedent in next.iter().copied() {
                if antecedent.is_nil() {
                    continue;
                }
                let before = of(antecedent, &mut nodes, &mut pending);
                if let Some(node) = nodes.get_mut(before) {
                    node.successors.push(at);
                }
            }
            if let Some(node) = nodes.get_mut(at) {
                node.store = store;
            }
        }
        // Forward from the stores, each node with the first store found to
        // reach it.
        let mut reached: Vec<Option<Node>> = vec![None; nodes.len()];
        let mut work: Vec<usize> = Vec::new();
        for (at, node) in nodes.iter().enumerate() {
            if let Some(store) = node.store
                && let Some(slot) = reached.get_mut(at)
            {
                *slot = Some(store);
                work.push(at);
            }
        }
        while let Some(at) = work.pop() {
            let (Some(node), Some(Some(store))) = (nodes.get(at), reached.get(at).copied()) else {
                continue;
            };
            for successor in &node.successors {
                if let Some(slot) = reached.get_mut(*successor)
                    && slot.is_none()
                {
                    *slot = Some(store);
                    work.push(*successor);
                }
            }
        }
        Ok(reads
            .into_iter()
            .map(|read| read.and_then(|at| reached.get(at).copied().flatten()))
            .collect())
    }

    /// Whether the assignment of a matching reference whose flow node names
    /// `target` (its target, or a variable's declaration) stores a missing
    /// value ([`Self::is_storage_store`]), and whether the value before it
    /// may stay (a `&&=`, which keeps a falsy one).
    fn assignment_stores(&mut self, target: Node) -> (Option<Node>, bool) {
        let ast = self.ast;
        if target.kind(ast) == SyntaxKind::VariableDeclaration {
            let value = target.initializer(ast);
            return (
                (value.is_some() && self.is_storage_store(value)).then_some(value),
                false,
            );
        }
        let mut child = target;
        let mut parent = target.parent(ast);
        while matches!(
            parent.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            child = parent;
            parent = parent.parent(ast);
        }
        if parent.kind(ast) != SyntaxKind::BinaryExpression
            || parent.left(ast) != child
            || !is_storing_operator(ast, parent)
        {
            // (A pattern's element, a `for…of` or `for…in` variable, an
            // update or a compound assignment: no value of the rule.)
            return (None, false);
        }
        let keeps_old =
            parent.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandEqualsToken;
        let value = parent.right(ast);
        (self.is_storage_store(value).then_some(value), keeps_old)
    }

    /// Whether the walk of the read `rep` that reaches the start of its flow
    /// container `container` reaches a store of a missing value there: the
    /// written default of a parameter of `container` that `rep` names.
    fn default_stores(&mut self, rep: Node, container: Node) -> Option<Node> {
        let ast = self.ast;
        if rep.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        // (A shorthand member's name reads the parameter, `variable_of`.)
        let symbol = self.variable_of(rep);
        let declaration = self.variable_declaration(symbol)?;
        if declaration.kind(ast) != SyntaxKind::Parameter || declaration.parent(ast) != container {
            return None;
        }
        let value = declaration.initializer(ast);
        (value.is_some() && self.is_storage_store(value)).then_some(value)
    }

    /// The store of a missing value into the parameter of a function
    /// around `container` that `rep` names, where the walk of a read in
    /// `container` reaches its start: TypeScript types the read there as
    /// the parameter's declared type less `undefined` where it has a
    /// default (`checkIdentifier`'s `removeOptionalityFromDeclaredType`,
    /// the flow container being `container`, as the parameter is assigned
    /// after it), whichever value it holds when the closure runs: any store
    /// of a missing value into it, the default or an assignment, may reach
    /// the read.
    fn outer_parameter_store(&mut self, rep: Node, container: Node) -> Option<Node> {
        let ast = self.ast;
        if rep.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.variable_of(rep);
        let declaration = self.variable_declaration(symbol)?;
        if declaration.kind(ast) != SyntaxKind::Parameter
            || declaration.parent(ast) == container
            || !declaration.initializer(ast).is_some()
        {
            return None;
        }
        self.stored_reads.parameter_stores.get(&symbol).copied()
    }

    /// Whether `undefined` stays in the reference's type through the
    /// `switch` clause flow node `at` (`getTypeAtSwitchClause` of
    /// `undefined`).
    fn clause_keeps_undefined(&mut self, flow: &mut FlowState<'a>, at: FlowNodeId) -> bool {
        let ast = self.ast;
        let data = at.get_flow(ast).as_flow_switch_clause_data(ast);
        let expr = skip_parentheses(ast, data.switch_statement.expression(ast));
        let mut t = self.checker.undefined_type;
        if self.checker.is_matching_flow_reference(flow, expr) {
            t = self.checker.narrow_type_by_switch_on_discriminant(t, &data);
        } else if expr.kind(ast) == SyntaxKind::TypeOfExpression
            && self
                .checker
                .is_matching_flow_reference(flow, expr.expression(ast))
        {
            t = self.checker.narrow_type_by_switch_on_type_of(t, &data);
        } else if expr.kind(ast) == SyntaxKind::TrueKeyword {
            t = self.checker.narrow_type_by_switch_on_true(flow, t, &data);
        } else {
            let reference = flow.reference;
            if self
                .checker
                .optional_chain_contains_reference(expr, reference)
            {
                t = self
                    .checker
                    .narrow_type_by_switch_optional_chain_containment(t, &data, &mut |c, t| {
                        !c.ty(t)
                            .flags
                            .intersects(TypeFlags::UNDEFINED | TypeFlags::NEVER)
                    });
            } else if expr.kind(ast) == SyntaxKind::TypeOfExpression
                && self
                    .checker
                    .optional_chain_contains_reference(expr.expression(ast), reference)
            {
                t = self
                    .checker
                    .narrow_type_by_switch_optional_chain_containment(t, &data, &mut |c, t| {
                        !(c.ty(t).flags.intersects(TypeFlags::NEVER)
                            || c.ty(t).flags.intersects(TypeFlags::STRING_LITERAL)
                                && c.get_string_literal_value_ref(t) == "undefined")
                    });
            }
            let access = self.checker.get_discriminant_property_access(flow, expr, t);
            if access.is_some() {
                t = self
                    .checker
                    .narrow_type_by_switch_on_discriminant_property(t, access, &data);
            }
        }
        !self.is_never_type(t)
    }

    /// Whether `undefined` stays in the reference's type through the call
    /// `call`'s flow node (`getTypeAtFlowCall` of `undefined`): an
    /// assertion narrows it, a call that returns `never` ends the path.
    fn call_keeps_undefined(&mut self, flow: &mut FlowState<'a>, call: Node) -> bool {
        let signature = self.checker.get_effects_signature(call);
        if signature.is_nil() {
            return true;
        }
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate.is_some() {
            let (kind, asserted, parameter_index) = {
                let predicate = self.checker.pred(predicate);
                (predicate.kind, predicate.t, predicate.parameter_index)
            };
            if kind == TypePredicateKind::ASSERTS_THIS
                || kind == TypePredicateKind::ASSERTS_IDENTIFIER
            {
                let undefined = self.checker.undefined_type;
                let narrowed = if asserted.is_some() {
                    self.checker
                        .narrow_type_by_type_predicate(flow, undefined, predicate, call, true)
                } else {
                    let arguments = call.arguments(self.ast);
                    match usize::try_from(parameter_index).ok().filter(|index| {
                        kind == TypePredicateKind::ASSERTS_IDENTIFIER && *index < arguments.len()
                    }) {
                        Some(index) => {
                            let argument = arguments.get(index);
                            self.checker
                                .narrow_type_by_assertion(flow, undefined, argument)
                        }
                        None => undefined,
                    }
                };
                return !self.is_never_type(narrowed);
            }
        }
        let returned = self.checker.get_return_type_of_signature(signature);
        !self.is_never_type(returned)
    }

    fn is_never_type(&self, ty: TypeId) -> bool {
        self.checker.ty(ty).flags.intersects(TypeFlags::NEVER)
    }

    /// Whether the read `read` is checked, or goes into a place whose type
    /// names `undefined` that TypeScript does not narrow by it, where row
    /// `missing-value` takes a read that may find no value as `undefined`
    /// (`missing_reads`).
    fn is_checked_read(&mut self, read: Node) -> bool {
        // (A branch of `?:` and a `satisfies` go where their value goes.)
        let (child, parent) = value_use(self.ast, read);
        self.is_at_check(read)
            || self.goes_into_undefined_place(child)
            || self.goes_into_holding_local(child, parent)
    }

    /// Whether the value of `node` (in parentheses or not) is checked
    /// where it is, a check of row `missing-value` taking a missing value
    /// as `undefined`: the left operand of `??` or `||`, an operand of
    /// `===`, `!==`, `==` or `!=`, of `!`, of `typeof`, a test (`&&` and
    /// `||` in one), a `switch`'s discriminant with a `default`, the base
    /// of `?.`, the operand of a cast to a type that names `undefined`.
    pub(super) fn is_at_check(&mut self, node: Node) -> bool {
        let ast = self.ast;
        // A branch of `?:` and a `satisfies` are checked where their value
        // is (`(c ? G : 0) ?? 1`).
        let (child, parent) = value_use(ast, node);
        match parent.kind(ast) {
            SyntaxKind::BinaryExpression => {
                let operator = parent.operator_token(ast).kind(ast);
                let left = parent.left(ast) == child;
                match operator {
                    SyntaxKind::QuestionQuestionToken => left,
                    SyntaxKind::BarBarToken => left || self.is_in_test(parent),
                    SyntaxKind::AmpersandAmpersandToken => self.is_in_test(parent),
                    SyntaxKind::EqualsEqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsEqualsToken
                    | SyntaxKind::EqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsToken => true,
                    _ => false,
                }
            }
            SyntaxKind::PrefixUnaryExpression => {
                parent.operator(ast) == SyntaxKind::ExclamationToken
            }
            SyntaxKind::TypeOfExpression => true,
            SyntaxKind::IfStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::ConditionalExpression => is_test_of(ast, parent, child),
            SyntaxKind::ForStatement => parent.condition(ast) == child,
            // (A `switch` without a `default` may cover every value, where
            // the row reads its discriminant as it is.)
            SyntaxKind::SwitchStatement => {
                parent.expression(ast) == child
                    && parent
                        .case_block(ast)
                        .clauses(ast)
                        .nodes(ast)
                        .iter()
                        .any(|clause| clause.kind(ast) == SyntaxKind::DefaultClause)
            }
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::CallExpression => {
                parent.expression(ast) == child && parent.question_dot_token(ast).is_some()
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                self.checker.begin_query();
                let ty = self.checker.get_type_from_type_node(parent.type_(ast));
                self.checker_names_undefined(ty)
            }
            _ => false,
        }
    }

    /// Whether the read `child` (out of its parentheses) of `parent` is
    /// stored into a function's own `let` or `const` no closure reads,
    /// which holds a read that may find no value (`missing_reads`, row
    /// `missing-value`): as its initializer, or as the value an assignment
    /// (`=`, `??=`, `||=`, `&&=`) stores where its type names `undefined`.
    fn goes_into_holding_local(&mut self, child: Node, parent: Node) -> bool {
        let ast = self.ast;
        let (name, assigned) = match parent.kind(ast) {
            SyntaxKind::VariableDeclaration if parent.initializer(ast) == child => {
                if !is_local_statement_list(ast, parent.parent(ast)) {
                    return false;
                }
                (parent.name(ast), false)
            }
            SyntaxKind::BinaryExpression
                if parent.right(ast) == child && is_storing_operator(ast, parent) =>
            {
                (skip_parentheses(ast, parent.left(ast)), true)
            }
            _ => return false,
        };
        if name.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.variable_of(name);
        let Some(declaration) = self.variable_declaration(symbol) else {
            return false;
        };
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || is_module_level(ast, declaration)
            || self.stored_reads.captured.contains(&symbol)
        {
            return false;
        }
        // (The post-pass takes a local of a name some root reads free, a
        // class member's read of a local around its class, as captured:
        // `missing_reads`' `free_names`. A name a closure reads somewhere
        // covers it.)
        if !is_local_statement_list(ast, declaration.parent(ast))
            || self.stored_reads.captured_names.contains(name.text(ast))
        {
            return false;
        }
        // An unannotated local holds the read as it is; an annotated one,
        // and one assigned, only where its type names `undefined`
        // (`missing_reads`' `local`, `assign_local`).
        (!assigned && !declaration.type_(ast).is_some()) || {
            let declared = self.checker.get_type_of_symbol(symbol);
            self.checker_names_undefined(declared)
        }
    }

    /// Whether the value of `node` is tested where it is: the condition of
    /// an `if`, a loop or a `?:`, or (through `&&`, `||` and `!`) a part of
    /// one, or the left operand of `||`.
    fn is_in_test(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut node = node;
        // (Each step is one parent out: as deep as the source nests.)
        loop {
            let (child, parent) = outside_parentheses(ast, node);
            match parent.kind(ast) {
                SyntaxKind::IfStatement
                | SyntaxKind::WhileStatement
                | SyntaxKind::DoStatement
                | SyntaxKind::ConditionalExpression => return is_test_of(ast, parent, child),
                SyntaxKind::ForStatement => return parent.condition(ast) == child,
                SyntaxKind::PrefixUnaryExpression
                    if parent.operator(ast) == SyntaxKind::ExclamationToken =>
                {
                    return true;
                }
                SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                    SyntaxKind::BarBarToken if parent.left(ast) == child => return true,
                    SyntaxKind::BarBarToken | SyntaxKind::AmpersandAmpersandToken => {
                        node = parent;
                    }
                    _ => return false,
                },
                _ => return false,
            }
        }
    }

    /// The rule's error at the read `candidate`, at `span`.
    fn stored_read_error(
        &mut self,
        candidate: &Candidate,
        span: submilli_front_end::Span,
        store: Node,
    ) -> Result<Diagnostic, CompilerFailure> {
        let shown = self.shown_type(candidate);
        let narrowed = self.type_text(shown);
        let quoted = self.quoted_read(candidate.read);
        let stored = self.node_span(store)?;
        Ok(Diagnostic {
            severity: Severity::Error,
            span,
            message: format!(
                "expected `{narrowed}`, got `{narrowed} | undefined`: {quoted} may hold the missing value of a read stored into it"
            ),
            help: vec![format!(
                "a read that may find no value (an index past the end, a key that is not there) stores `undefined` where it finds none; check {quoted} before using it here (`?? …`, or `!== undefined` first), or store a value that is always there"
            )],
            notes: vec![(
                stored,
                "stored here: a value that may be a read that found no value".to_string(),
            )],
        })
    }

    /// The type a message names of the read `candidate`: TypeScript's, or
    /// where TypeScript narrowed it to `never`, the place's declared type
    /// less `undefined` (the type of the value the store may hold).
    fn shown_type(&mut self, candidate: &Candidate) -> TypeId {
        if self.is_never_type(candidate.narrowed) {
            self.checker.get_non_nullable_type(candidate.declared)
        } else {
            candidate.narrowed
        }
    }

    /// The read `read` as a message names it: its text, or "the place"
    /// where that is long or of more than one line.
    fn quoted_read(&self, read: Node) -> String {
        let text = self.source_text(read);
        if text.len() <= MAX_QUOTED && !text.contains('\n') {
            format!("`{text}`")
        } else {
            "the place".to_string()
        }
    }

    /// Whether TypeScript would take the reached read `candidate` where it
    /// is used, had it the type with `undefined` the row gives the place
    /// (O-137): an operand of `+` beside a string, a template's span, or
    /// a value going into a slot (an argument, an assignment's or an
    /// initializer's target, a result) whose type it is assignable to
    /// (`unknown`, `any`, a union with `undefined`). A branch of `?:` and
    /// a `satisfies` go where their value goes.
    fn takes_undefined_where_used(&mut self, candidate: &Candidate) -> bool {
        let ast = self.ast;
        let (child, parent) = value_use(ast, candidate.read);
        match parent.kind(ast) {
            SyntaxKind::TemplateSpan => return parent.expression(ast) == child,
            SyntaxKind::BinaryExpression
                if matches!(
                    parent.operator_token(ast).kind(ast),
                    SyntaxKind::PlusToken | SyntaxKind::PlusEqualsToken
                ) =>
            {
                let other = if parent.left(ast) == child {
                    parent.right(ast)
                } else {
                    parent.left(ast)
                };
                let Some(other) = self
                    .checker
                    .typed_facts()
                    .expression(skip_parentheses(ast, other))
                    .map(|facts| facts.ty)
                else {
                    return false;
                };
                return self
                    .checker
                    .ty(other)
                    .flags
                    .intersects(TypeFlags::STRING_LIKE);
            }
            _ => {}
        }
        self.checker.begin_query();
        let Some(slot) = crate::generic_conversions::slot_type(self.checker, ast, child) else {
            return false;
        };
        let undefined = self.checker.undefined_type;
        let widened = self
            .checker
            .get_union_type(&[candidate.narrowed, undefined]);
        self.checker.is_type_assignable_to(widened, slot)
    }

    /// One step of the rule's work in the flow container `container`, for
    /// the read `read`: past [`MAX_FLOW_STEPS`] a limit failure.
    fn charge_step(&mut self, container: Node, read: Node) -> Result<(), CompilerFailure> {
        let steps = self.stored_reads.steps.entry(container).or_insert(0);
        *steps = steps.saturating_add(1);
        if *steps > MAX_FLOW_STEPS {
            return Err(self.flow_limit(read));
        }
        Ok(())
    }

    /// The text that buckets the reference `reference` with those it may
    /// match (`isMatchingReference`): each member's name, an element's by
    /// the name TypeScript gives its key (`tryGetElementAccessExpression
    /// Name`, an enum member's or a constant's included), or by its key
    /// name's variable.
    fn group_key(&mut self, reference: Node) -> String {
        let ast = self.ast;
        let mut key = String::new();
        let mut node = reference;
        // (Each step is one member in: as deep as the source nests.)
        loop {
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {}
                SyntaxKind::PropertyAccessExpression => {
                    key.push_str(node.name(ast).text(ast));
                }
                SyntaxKind::ElementAccessExpression => {
                    let (name, named) = self.checker.try_get_element_access_expression_name(node);
                    if named {
                        key.push_str(&name);
                    } else {
                        let argument = node.argument_expression(ast);
                        if argument.kind(ast) == SyntaxKind::Identifier {
                            let symbol = self.checker.get_resolved_symbol(argument);
                            key.push('#');
                            key.push_str(&symbol.0.to_string());
                        }
                    }
                }
                _ => return key,
            }
            key.push('.');
            node = node.expression(ast);
        }
    }

    /// The limit failure of a walk of the rule past [`MAX_FLOW_STEPS`], at
    /// the read `read`.
    fn flow_limit(&self, read: Node) -> CompilerFailure {
        CompilerFailure::Limit {
            stage: CompilerStage::Infer,
            span: self.node_span(read).ok(),
            message: format!(
                "the reads of stored places that may hold a missing value in one function take more than {MAX_FLOW_STEPS} steps of the control flow to decide"
            ),
            help: vec![
                "split the function, or check a read that may find no value before storing it"
                    .into(),
            ],
        }
    }
}

/// Whether the binary expression `node` stores its right operand into its
/// left: `=`, `??=`, `||=` or `&&=`.
fn is_storing_operator(ast: &crate::ast::Ast, node: Node) -> bool {
    matches!(
        node.operator_token(ast).kind(ast),
        SyntaxKind::EqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
    )
}

/// `node` out of its parentheses and `!`s (`G! = …` stores into `G`, as
/// TypeScript's `isMatchingReference` reads it).
fn skip_outer(ast: &crate::ast::Ast, node: Node) -> Node {
    let mut node = node;
    // (Each step is one wrapper in: as deep as the source nests.)
    while matches!(
        node.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        node = node.expression(ast);
    }
    node
}

/// Whether `list` is the declaration list of a variable statement or of a
/// `for` loop's initializer, whose locals the post-pass decides as locals
/// that hold a read (`missing_reads`' `local`).
fn is_local_statement_list(ast: &crate::ast::Ast, list: Node) -> bool {
    let holder = list.parent(ast);
    list.kind(ast) == SyntaxKind::VariableDeclarationList
        && (holder.kind(ast) == SyntaxKind::VariableStatement
            || (holder.kind(ast) == SyntaxKind::ForStatement && holder.initializer(ast) == list))
}

/// Where the value of `node` is used: `node` out of its parentheses, the
/// branches of `?:` and the `satisfies` it is in, which give their value
/// where they are, and what holds it there. Each step is one node up: as
/// deep as the source nests.
fn value_use(ast: &crate::ast::Ast, node: Node) -> (Node, Node) {
    let mut node = node;
    loop {
        let (child, parent) = outside_parentheses(ast, node);
        let carries = match parent.kind(ast) {
            SyntaxKind::ConditionalExpression => parent.condition(ast) != child,
            SyntaxKind::SatisfiesExpression => true,
            _ => false,
        };
        if !carries {
            return (child, parent);
        }
        node = parent;
    }
}

/// `node` out of its parentheses, and what holds it there.
fn outside_parentheses(ast: &crate::ast::Ast, node: Node) -> (Node, Node) {
    let mut child = node;
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        child = parent;
        parent = parent.parent(ast);
    }
    (child, parent)
}

/// Whether `child` is the condition of the `if`, loop or `?:` `parent`.
fn is_test_of(ast: &crate::ast::Ast, parent: Node, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::ConditionalExpression => parent.condition(ast) == child,
        _ => parent.expression(ast) == child,
    }
}

/// The name a reference's walk starts from: its root name, `this` or
/// `super`, through its members, elements, parentheses and `!`.
fn reference_root(ast: &crate::ast::Ast, node: Node) -> Option<String> {
    let mut node = node;
    // (Each step is one member in: as deep as the source nests.)
    loop {
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => node = node.expression(ast),
            SyntaxKind::Identifier => return Some(node.text(ast).to_string()),
            SyntaxKind::ThisKeyword => return Some("this".to_string()),
            SyntaxKind::SuperKeyword => return Some("super".to_string()),
            _ => return None,
        }
    }
}

/// Whether the variable declaration `declaration` is a module-level
/// binding: of a `let` or `const` statement of a file's top level, a
/// global of the tree (`script`'s `lower_globals`).
fn is_module_level(ast: &crate::ast::Ast, declaration: Node) -> bool {
    let list = declaration.parent(ast);
    let statement = list.parent(ast);
    list.kind(ast) == SyntaxKind::VariableDeclarationList
        && statement.kind(ast) == SyntaxKind::VariableStatement
        && matches!(
            statement.parent(ast).kind(ast),
            SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
        )
}

/// The function (or class member's initializer, or static block, or
/// file) whose locals `node` reads or declares in: a variable read in
/// another than its declaration's is a closure's capture.
fn local_container(ast: &crate::ast::Ast, node: Node) -> Node {
    let mut node = node.parent(ast);
    // (Each step is one parent out: as deep as the source nests.)
    while node.is_some() {
        if is_local_container(ast, node) {
            return node;
        }
        node = node.parent(ast);
    }
    node
}

/// Whether `node` is a function, a class member's initializer or a file:
/// what holds a local of its own.
fn is_local_container(ast: &crate::ast::Ast, node: Node) -> bool {
    super::covering::is_function_like(ast, node)
        || matches!(
            node.kind(ast),
            SyntaxKind::PropertyDeclaration
                | SyntaxKind::ClassStaticBlockDeclaration
                | SyntaxKind::SourceFile
        )
}
