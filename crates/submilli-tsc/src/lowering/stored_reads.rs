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
    AccessFlags, FlowFlags, FlowNodeId, FlowState, Node, SymbolFlags, SymbolId, SyntaxKind,
    TypeFlags, TypeId, TypePredicateKind, is_type_node_kind,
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
    /// Whether each value, as it is written, is a store of the rule
    /// ([`Lowerer::is_storage_store`]).
    stores: FxHashMap<Node, bool>,
    /// The flow nodes the walks of each flow container's reads visited,
    /// of [`MAX_FLOW_STEPS`].
    steps: FxHashMap<Node, usize>,
    /// The value of a store of a missing value into each parameter (its
    /// default, or an assignment), one of them.
    parameter_stores: FxHashMap<SymbolId, Node>,
    /// The object and array literals that are an assignment's pattern
    /// (`[G] = xs`, a pattern nested in one), each with TypeScript's type
    /// of the value it takes apart where the rule knows it: the right
    /// operand's, the element's read of it a nested pattern takes apart
    /// (none past a default, or of a `for…of`'s head).
    patterns: FxHashMap<Node, Option<TypeId>>,
    /// The elements of those patterns (no rest, no default) whose read may
    /// find no value: no value of the type the pattern takes apart has
    /// the property they read (an array's element, a tuple's past its
    /// fixed elements, a key read through an index signature).
    missing_elements: FxHashSet<Node>,
    /// Whether each such element is a store of the rule
    /// ([`Lowerer::is_pattern_store`]).
    pattern_stores: FxHashMap<Node, bool>,
    /// The reads of each function's own local no closure reads, by the
    /// local and their flow container ([`Lowerer::note_local_reads`]), and
    /// the group of each read.
    local_groups: Vec<LocalGroup>,
    local_group_of: FxHashMap<Node, usize>,
    /// Of each read of a walked group, whether a value that may hold a
    /// read that may find no value, stored into its local, reaches it with
    /// no check of it on the way ([`Lowerer::local_read_reached`]).
    local_reads: FxHashMap<Node, bool>,
    /// The flow nodes the local walks of each flow container visited, of
    /// their own [`MAX_FLOW_STEPS`].
    local_steps: FxHashMap<Node, usize>,
    /// The local walks running inside one another.
    local_depth: usize,
}

/// The reads of one function's own local in one flow container.
struct LocalGroup {
    symbol: SymbolId,
    container: Node,
    reads: Vec<Node>,
    /// Whether its walk was taken (or is running).
    walked: bool,
}

/// The local walks that may run inside one another
/// ([`Lowerer::local_read_reached`]): each store's value asks of the
/// locals it reads, as deep as the source chains them.
const MAX_LOCAL_WALK_DEPTH: usize = 8;

/// What a walk of [`Lowerer::reached_reads`] takes as a store
/// ([`Lowerer::assignment_stores`]): of a place of the rule, or of a
/// function's own local.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walked {
    Place,
    Local,
}

/// The stacks of `finally` blocks' reduce labels a walk takes one flow node
/// below, at most: past them it walks the node below none, whose
/// antecedents are all its own (a superset of each stack's, fail-safe).
/// Labeled jumps out of nested `finally` blocks would otherwise enter a
/// node below each subset of the reduce labels around it.
const MAX_STACKS_PER_FLOW_NODE: usize = 4;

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

/// The stacks of `finally` blocks' reduce labels a flow walk is below, as
/// the checker's `FlowState::reduce_labels` (`getTypeAtFlowReduceLabel`
/// replaces its target's antecedents while it walks the reduce label's
/// antecedent): each stack by its index, 0 for none, as its innermost
/// reduce label and the index of the stack around it (`class_rules`'
/// `reduce_stacks`, the same walk).
struct ReduceStacks {
    stacks: Vec<(FlowNodeId, usize)>,
}

impl Default for ReduceStacks {
    fn default() -> Self {
        Self {
            stacks: vec![(FlowNodeId::NIL, 0)],
        }
    }
}

impl ReduceStacks {
    /// The stack of `reduce` on the stack `below`, a new one: the walk
    /// pushes at a reduce label's node below a stack, each such node of
    /// its graph once (`reached_reads` queues a node when first met), so
    /// no stack is pushed twice.
    fn push(&mut self, below: usize, reduce: FlowNodeId) -> usize {
        let index = self.stacks.len();
        self.stacks.push((reduce, below));
        index
    }

    /// Where the label `label` is the target of the innermost reduce label
    /// of the stack `below`, the antecedents it takes and the stack the walk
    /// is below past it. (An outer reduce label's target met below an inner
    /// one takes its own antecedents: a superset, as `class_rules` does.)
    fn replaced<'f>(
        &self,
        ast: &'f crate::ast::Ast,
        below: usize,
        label: FlowNodeId,
    ) -> Option<(&'f [FlowNodeId], usize)> {
        if below == 0 {
            return None;
        }
        let &(reduce, around) = self.stacks.get(below)?;
        reduce
            .get_flow(ast)
            .antecedents
            .split_first()
            .filter(|(target, _)| **target == label)
            .map(|(_, replaced)| (replaced, around))
    }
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
            // (A node's parent is popped before it: a pattern is known
            // before its elements.)
            self.note_pattern(node);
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
        self.note_local_reads(&nodes);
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
                self.charge_step(container, *node, Walked::Place)?;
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
            let reached = self.reached_reads(rep, container, declared, &starts, Walked::Place)?;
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
                    // refusal (INT-145, I-693, I-704; D-801).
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

    /// Notes the assignment patterns `node` makes known (the rule's walk
    /// pops a node before its children): an `=`'s left operand that is an
    /// object or an array literal, of TypeScript's type of the right
    /// operand, or a `for…of` head, of its iterated type; and, of a
    /// pattern, the patterns its elements nest (of their read's type, with
    /// a default's), and the elements whose read may find no value
    /// ([`Self::element_may_miss`]).
    fn note_pattern(&mut self, node: Node) {
        let ast = self.ast;
        // A declarator's binding pattern (`const [a] = xs`), of its written
        // type or its initializer's: a function's own local it binds may
        // hold its element's read (I-694, `may_hold_missing_read`).
        if node.kind(ast) == SyntaxKind::VariableDeclaration
            && super::patterns::is_pattern(ast, node.name(ast))
        {
            let source = if node.type_(ast).is_some() {
                self.checker.begin_query();
                Some(self.checker.get_type_from_type_node(node.type_(ast)))
            } else if node.initializer(ast).is_some() {
                self.recorded_checker_type(skip_parentheses(ast, node.initializer(ast)))
            } else {
                None
            };
            self.stored_reads.patterns.insert(node.name(ast), source);
            return;
        }
        if node.kind(ast) == SyntaxKind::BinaryExpression
            && node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            && super::patterns::is_assignment_pattern(ast, node.left(ast))
        {
            // (A pattern nested with a default, `[[G] = d] = xs`, is noted
            // by the pattern around it, first.)
            let source = self.recorded_checker_type(skip_parentheses(ast, node.right(ast)));
            self.stored_reads
                .patterns
                .entry(node.left(ast))
                .or_insert(source);
            return;
        }
        // A `for…of` head's assignment pattern (`for ([G] of xss)`), of
        // TypeScript's iterated type.
        if node.kind(ast) == SyntaxKind::ForOfStatement
            && super::patterns::is_assignment_pattern(ast, node.initializer(ast))
        {
            let source = self.iterated_checked(node);
            self.stored_reads
                .patterns
                .insert(node.initializer(ast), source);
            return;
        }
        let Some(source) = self.stored_reads.patterns.get(&node).copied() else {
            return;
        };
        // (The error type is an `any`, filtered with it.)
        let source = source.filter(|source| {
            !self
                .checker
                .ty(*source)
                .flags
                .intersects(TypeFlags::ANY | TypeFlags::UNKNOWN)
        });
        for (index, element) in super::patterns::pattern_elements(ast, node)
            .into_iter()
            .enumerate()
        {
            let Some(element) = element.filter(|element| !element.rest) else {
                continue;
            };
            if super::patterns::is_assignment_pattern(ast, element.target)
                || super::patterns::is_pattern(ast, element.target)
            {
                let nested = source
                    .and_then(|source| self.element_read_type(source, &element, index))
                    .and_then(|read| match element.default {
                        None => Some(read),
                        Some(default) => self.with_default(read, default),
                    });
                self.stored_reads
                    .patterns
                    .entry(element.target)
                    .or_insert(nested);
            } else if element.default.is_none()
                && source.is_some_and(|source| self.element_may_miss(source, &element, index))
            {
                self.stored_reads.missing_elements.insert(element.node);
            }
        }
    }

    /// Whether the element `element` of a pattern (an assignment's, a
    /// declarator's), with no default and no rest, reads what may find no
    /// value ([`Self::element_may_miss`]): known for each pattern the
    /// rule's walk met.
    pub(super) fn is_missing_element(&self, element: Node) -> bool {
        self.stored_reads.missing_elements.contains(&element)
    }

    /// TypeScript's type of the read of the pattern element `element`, at
    /// `index` of its pattern, of a value of the type `source`
    /// (`getIndexedAccessType` of its index or its key's literal type, a
    /// computed key's own type); none where the source has no such
    /// property.
    fn element_read_type(
        &mut self,
        source: TypeId,
        element: &super::patterns::PatternElement,
        index: usize,
    ) -> Option<TypeId> {
        self.checker.begin_query();
        let key = match element.key {
            None => {
                let position = u32::try_from(index).ok()?;
                self.checker
                    .get_number_literal_type(crate::jsnum::Number(f64::from(position)))
            }
            // (A computed key of no literal type, `[k]` of a `string`,
            // reads by its type, as `checkObjectLiteralDestructuringPropertyAssignment`
            // types the nested pattern's value.)
            Some(key) => self.checker.get_literal_type_from_property_name(key),
        };
        let read = self.checker.get_indexed_access_type_or_undefined(
            source,
            key,
            AccessFlags::EXPRESSION_POSITION,
            Node::NIL,
            None,
        );
        (!read.is_nil()).then_some(read)
    }

    /// TypeScript's type of the value a nested pattern with the default
    /// `default` takes apart, whose element reads a value of the type
    /// `read`: the read less `undefined`, or the default (as the lowering
    /// holds it, `write_nested`); none where the default has no recorded
    /// type.
    fn with_default(&mut self, read: TypeId, default: Node) -> Option<TypeId> {
        let default = self.recorded_checker_type(skip_parentheses(self.ast, default))?;
        self.checker.begin_query();
        let present = self.checker.get_non_undefined_type(read);
        Some(self.checker.get_union_type(&[present, default]))
    }

    /// Whether the read of the pattern element `element`, at `index` of its
    /// pattern, of a value of the type `source` may find no value, as row
    /// `missing-value` reads it: a value of a member of `source` has no
    /// property it reads (an array's element, a string's, a tuple's past
    /// its fixed elements, a key an index signature reads), or its key has
    /// no name.
    fn element_may_miss(
        &mut self,
        source: TypeId,
        element: &super::patterns::PatternElement,
        index: usize,
    ) -> bool {
        let name = match element.key {
            None => index.to_string(),
            Some(_) => match self.key_text(element) {
                Some(name) => name,
                None => return true,
            },
        };
        let name = crate::sources::port_text(&name);
        self.union_members(source).into_iter().any(|member| {
            let apparent = self.checker.get_apparent_type_exported(member);
            self.checker
                .get_type_of_property_of_type_exported(apparent, &name)
                .is_nil()
        })
    }

    /// Whether the assignment pattern's element `element` (no rest, no
    /// default) is a store of the rule: its read may find no value
    /// ([`Self::element_may_miss`]), and its target is a place of the rule
    /// whose declared type names `undefined`. Decided once per element.
    pub(super) fn is_pattern_store(&mut self, element: Node) -> bool {
        // (Asked of every node, `store_target`: no entry kept for a node
        // that is no missing element.)
        if !self.stored_reads.missing_elements.contains(&element) {
            return false;
        }
        if let Some(stores) = self.stored_reads.pattern_stores.get(&element) {
            return *stores;
        }
        let stores = self.decide_pattern_store(element);
        self.stored_reads.pattern_stores.insert(element, stores);
        stores
    }

    fn decide_pattern_store(&mut self, element: Node) -> bool {
        let target = self.pattern_target(element);
        self.is_storage_place(target) && self.target_names_undefined(target)
    }

    /// Whether the assignment pattern's element `element` (no rest, no
    /// default) whose read may find no value writes a property or an
    /// element TypeScript narrows nothing of (`a[i]` of a key that is no
    /// constant, `get().v`), whose type names `undefined`: the write takes
    /// the missing value as `undefined`, as `a[i] = xs[5]` does (row
    /// `missing-value`), and no read of the rule follows it. (Its one
    /// caller takes it beside [`Self::is_pattern_store`], a storage
    /// place's; the place test keeps the two apart by name only.)
    pub(super) fn is_unnarrowed_pattern_store(&mut self, element: Node) -> bool {
        if !self.stored_reads.missing_elements.contains(&element) {
            return false;
        }
        let target = self.pattern_target(element);
        matches!(
            skip_outer(self.ast, target).kind(self.ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && !self.is_storage_place(target)
            && self.target_names_undefined(target)
    }

    /// The target the pattern's element `element` writes (as written): a
    /// property's value, a shorthand member's name, a binding element's
    /// name, or the element itself.
    fn pattern_target(&self, element: Node) -> Node {
        let ast = self.ast;
        match element.kind(ast) {
            SyntaxKind::PropertyAssignment => element.initializer(ast),
            SyntaxKind::ShorthandPropertyAssignment | SyntaxKind::BindingElement => {
                element.name(ast)
            }
            _ => element,
        }
    }

    /// Whether the declared type of the target `target` (as written) names
    /// `undefined`.
    fn target_names_undefined(&mut self, target: Node) -> bool {
        let ast = self.ast;
        let reference = skip_outer(ast, target);
        let declared = if reference.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.variable_of(reference);
            self.checker.get_type_of_symbol(symbol)
        } else {
            match self.recorded_checker_type(reference) {
                Some(declared) => declared,
                None => return false,
            }
        };
        self.checker_names_undefined(declared)
    }

    /// The pattern element whose target the assignment's flow node names
    /// (`target`, in parentheses or under `!`, as written), where it is an
    /// element of an assignment pattern the rule noted: an array's element,
    /// a property's value, a shorthand member's name; and a shorthand
    /// member of a default in any pattern.
    fn pattern_element_of(&self, target: Node) -> Option<Node> {
        let ast = self.ast;
        let (child, parent) = outside_wrappers(ast, target);
        let (element, pattern) = match parent.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => (child, parent),
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == child => {
                (parent, parent.parent(ast))
            }
            // (A shorthand member's default is a store by its value, in
            // whatever pattern holds it, as `store_target` takes it: under a
            // rest too, `[...[{ G = xs[5] }]] = os`, I-718.)
            SyntaxKind::ShorthandPropertyAssignment
                if parent.object_assignment_initializer(ast).is_some() =>
            {
                return Some(parent);
            }
            SyntaxKind::ShorthandPropertyAssignment => (parent, parent.parent(ast)),
            _ => return None,
        };
        self.stored_reads
            .patterns
            .contains_key(&pattern)
            .then_some(element)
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
            // The post-pass knows a local (a `let` or `const` statement's,
            // a pattern's element of one) by its name's span (I-699). (A
            // library's declaration, whose span is in no file of the
            // lowering, declares no local.)
            if matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
            ) && let name = declaration.name(ast)
                && name.kind(ast) == SyntaxKind::Identifier
                && let Ok(span) = self.node_span(name)
            {
                self.missing_facts.captured.insert(span);
            }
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

    /// Whether a closure reads the local `symbol` (which then holds no
    /// read that may find no value: its store throws, `missing_reads`'
    /// `can_hold`).
    pub(super) fn is_captured(&self, symbol: SymbolId) -> bool {
        self.stored_reads.captured.contains(&symbol)
    }

    /// Whether the target `target` (in parentheses or under `!`, as
    /// written) is a function's own local no closure reads, which holds a
    /// read stored into it itself (`missing_reads`' `can_hold`) rather
    /// than being a place of the rule.
    pub(super) fn is_holding_local_target(&mut self, target: Node) -> bool {
        let ast = self.ast;
        let reference = skip_outer(ast, target);
        if reference.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.variable_of(reference);
        !self.stored_reads.captured.contains(&symbol)
            && self
                .variable_declaration(symbol)
                .is_some_and(|declaration| is_function_local(ast, declaration))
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
        // (A binding element is its declarator's or its parameter's kind of
        // place, I-698: `function f({ a }: { a?: number })`'s `a` is a
        // parameter.)
        let root = binding_root(self.ast, declaration);
        match root.kind(self.ast) {
            SyntaxKind::Parameter => true,
            SyntaxKind::VariableDeclaration => {
                is_module_level(self.ast, root) || self.stored_reads.captured.contains(&symbol)
            }
            _ => false,
        }
    }

    /// The target of the store `node` is, and the value (or the pattern
    /// element) it stores, where it stores a value of the rule
    /// ([`Self::is_storage_store`], [`Self::is_pattern_store`]): an
    /// assignment's (`=`, `??=`, `||=`, `&&=`) target, a variable's name, a
    /// parameter's name, a shorthand member's name in a pattern by its
    /// default, a pattern element's target by its read.
    fn store_target(&mut self, node: Node) -> Option<(Node, Node)> {
        let ast = self.ast;
        let (target, value) = match node.kind(ast) {
            SyntaxKind::BinaryExpression if is_storing_operator(ast, node) => {
                (node.left(ast), node.right(ast))
            }
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter => {
                (node.name(ast), node.initializer(ast))
            }
            SyntaxKind::ShorthandPropertyAssignment
                if node.object_assignment_initializer(ast).is_some() =>
            {
                (node.name(ast), node.object_assignment_initializer(ast))
            }
            _ => {
                return self
                    .is_pattern_store(node)
                    .then(|| (self.pattern_target(node), node));
            }
        };
        (value.is_some() && self.is_storage_store(value)).then_some((target, value))
    }

    /// Whether the value `value` (as written, in parentheses or not) is
    /// stored into a place of the rule whose declared type names
    /// `undefined`, and may hold a read that may find no value
    /// (`may_hold_missing_read`): the store takes it as `undefined`
    /// (`missing_reads`), and the rule decides the reads it reaches. Of an
    /// assignment's value (`=`, `??=`, `||=`, `&&=`; the right operand of a
    /// logical one), a module-level or captured variable's initializer
    /// (written with a type), a parameter's default (its type written or
    /// contextual), a shorthand member's default in a pattern. Decided once
    /// per value.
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
            // A shorthand member's default in an assignment pattern (`({ G
            // = xs[5] } = o)`), stored into the name where the read is
            // `undefined`. (In a literal that is no pattern, `{ p = xs[5]
            // }`, the pin's TS1312, it stores nothing.)
            SyntaxKind::ShorthandPropertyAssignment
                if parent.object_assignment_initializer(ast) == value =>
            {
                let name = parent.name(ast);
                if !crate::ast::is_assignment_target(ast, name) || !self.is_storage_place(name) {
                    return false;
                }
                let symbol = self.variable_of(name);
                Some(self.checker.get_type_of_symbol(symbol))
            }
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                if parent.initializer(ast) == value =>
            {
                let name = parent.name(ast);
                // (A local's declared type is its initializer's but where it
                // is written; a parameter's is its symbol's, written or
                // contextual, I-707: `(p = arr[5]) => …` at `(p?: number)
                // => number`.)
                if name.kind(ast) != SyntaxKind::Identifier
                    || (parent.kind(ast) == SyntaxKind::VariableDeclaration
                        && (!self.is_storage_place(name) || !parent.type_(ast).is_some()))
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
        walked: Walked,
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
        // Each graph node is a flow node with the stack of `finally`
        // blocks' reduce labels it is walked below ([`ReduceStacks`]).
        let mut index: FxHashMap<(FlowNodeId, usize), usize> = FxHashMap::default();
        let mut stacks_at: FxHashMap<FlowNodeId, usize> = FxHashMap::default();
        let mut nodes: Vec<WalkNode> = Vec::new();
        let mut pending: Vec<(FlowNodeId, usize)> = Vec::new();
        let mut of = |at: (FlowNodeId, usize),
                      nodes: &mut Vec<WalkNode>,
                      pending: &mut Vec<(FlowNodeId, usize)>| {
            // (Past [`MAX_STACKS_PER_FLOW_NODE`] stacks at a flow node, the
            // node below none.)
            let (flow, below) = at;
            let at = if below != 0
                && !index.contains_key(&at)
                && stacks_at.get(&flow).copied().unwrap_or(0) >= MAX_STACKS_PER_FLOW_NODE
            {
                (flow, 0)
            } else {
                at
            };
            *index.entry(at).or_insert_with(|| {
                if at.1 != 0 {
                    let count = stacks_at.entry(flow).or_insert(0);
                    *count = count.saturating_add(1);
                }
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
            .map(|start| (!start.is_nil()).then(|| of((*start, 0), &mut nodes, &mut pending)))
            .collect();
        let mut stacks = ReduceStacks::default();
        let mut next: Vec<FlowNodeId> = Vec::new();
        while let Some((at_flow, below)) = pending.pop() {
            self.charge_step(container, rep, walked)?;
            let at = of((at_flow, below), &mut nodes, &mut pending);
            let data = at_flow.get_flow(ast);
            let flags = data.flags;
            let mut store = None;
            let mut next_below = below;
            next.clear();
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                let target = data.node;
                if target.is_nil() {
                    next.push(data.antecedent);
                } else if self.checker.is_matching_reference(rep, target) {
                    let (stores, keeps_old) = self.assignment_stores(target, walked);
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
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                // A `finally` block's normal completion: its start label
                // takes the antecedents of the `try`'s normal completion
                // only, as `getTypeAtFlowReduceLabel` walks it (I-700).
                next_below = stacks.push(below, at_flow);
                next.push(data.antecedent);
            } else if flags.intersects(FlowFlags::LABEL) {
                match stacks.replaced(ast, below, at_flow) {
                    Some((replaced, around)) => {
                        next_below = around;
                        next.extend(replaced.iter().copied());
                    }
                    None => next.extend(data.antecedents.iter().copied()),
                }
            } else if flags.intersects(FlowFlags::ARRAY_MUTATION) {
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
                let before = of((antecedent, next_below), &mut nodes, &mut pending);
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
    /// value, and whether the value before it may stay (a `&&=`, which
    /// keeps a falsy one). Of a place of the rule ([`Walked::Place`]): a
    /// store of the rule ([`Self::is_storage_store`],
    /// [`Self::is_pattern_store`]). Of a function's own local
    /// ([`Walked::Local`]): a value that may hold a read that may find no
    /// value (`missing_reads`' `value_holds`), an element of a pattern
    /// whose read may, a binding element's (with its default) too.
    fn assignment_stores(&mut self, target: Node, walked: Walked) -> (Option<Node>, bool) {
        let ast = self.ast;
        match target.kind(ast) {
            SyntaxKind::VariableDeclaration => {
                let value = target.initializer(ast);
                return (
                    (value.is_some() && self.stores_value(value, walked)).then_some(value),
                    false,
                );
            }
            // A binding element's read or default, of a place (a module-level
            // or captured local's, a parameter's: I-698) or of a function's
            // own local. (A place's default is no store of the rule: the
            // element's declared type drops `undefined` by it, so its
            // missing value throws at the store, row `missing-value`.)
            SyntaxKind::BindingElement => {
                let default = target.initializer(ast);
                let stores = if default.is_some() {
                    self.stores_value(default, walked).then_some(default)
                } else {
                    match walked {
                        Walked::Place => self.is_pattern_store(target),
                        Walked::Local => self.stored_reads.missing_elements.contains(&target),
                    }
                    .then_some(target)
                };
                return (stores, false);
            }
            _ => {}
        }
        // A pattern element's read (`[G] = xs`) or a shorthand member's
        // default (`({ G = xs[5] } = o)`).
        if let Some(element) = self.pattern_element_of(target) {
            let default = (element.kind(ast) == SyntaxKind::ShorthandPropertyAssignment)
                .then(|| element.object_assignment_initializer(ast))
                .filter(|default| default.is_some());
            let stores = match default {
                Some(default) => self.stores_value(default, walked).then_some(default),
                None => match walked {
                    Walked::Place => self.is_pattern_store(element),
                    Walked::Local => self.stored_reads.missing_elements.contains(&element),
                }
                .then_some(element),
            };
            return (stores, false);
        }
        let (child, parent) = outside_wrappers(ast, target);
        if parent.kind(ast) != SyntaxKind::BinaryExpression
            || parent.left(ast) != child
            || !is_storing_operator(ast, parent)
        {
            // (A binding pattern's element of a place, a `for…of` or
            // `for…in` variable, an update or a compound assignment: no
            // value of the rule.)
            return (None, false);
        }
        let keeps_old =
            parent.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandEqualsToken;
        let value = parent.right(ast);
        (self.stores_value(value, walked).then_some(value), keeps_old)
    }

    /// Whether the value `value` an assignment writes stores a missing
    /// value, of the walk's kind ([`Self::assignment_stores`]).
    fn stores_value(&mut self, value: Node, walked: Walked) -> bool {
        match walked {
            Walked::Place => self.is_storage_store(value),
            Walked::Local => self.value_holds(value),
        }
    }

    /// Notes the reads of each function's own local no closure reads, by
    /// the local and their flow container, in source order, for
    /// [`Self::local_read_reached`] (I-694): each group is walked when
    /// the rule first asks of one of its reads. A read inside the local's
    /// own declaration (a sibling element's default, `{ a = xs[5], b = a
    /// }`) is no group's: the binder assigns a pattern's elements after
    /// all its defaults (`bindInitializedVariableFlow`), so no store would
    /// reach it, and it is decided by the local's values.
    fn note_local_reads(&mut self, nodes: &[Node]) {
        let ast = self.ast;
        let mut by_key: FxHashMap<(SymbolId, Node), usize> = FxHashMap::default();
        // (Each declaration's root once: a pattern nests as deep as the
        // source, and each read would climb it.)
        let mut roots: FxHashMap<Node, Node> = FxHashMap::default();
        for node in nodes.iter().rev() {
            if node.kind(ast) != SyntaxKind::Identifier || node.flow_node(ast).is_nil() {
                continue;
            }
            let Some(symbol) = self
                .checker
                .typed_facts()
                .expression(*node)
                .and_then(|facts| facts.symbol)
            else {
                continue;
            };
            // (A local a closure reads takes no walk: `value_sources` asks
            // `is_captured` first; skipped here only to keep no group.)
            if self.stored_reads.captured.contains(&symbol)
                || !self
                    .variable_declaration(symbol)
                    .is_some_and(|declaration| {
                        let root = *roots
                            .entry(declaration)
                            .or_insert_with(|| binding_root(ast, declaration));
                        is_function_local_root(ast, root) && !is_inside(ast, *node, root)
                    })
            {
                continue;
            }
            let container = self.flow_container_of(*node);
            let groups = &mut self.stored_reads.local_groups;
            let group = *by_key.entry((symbol, container)).or_insert_with(|| {
                groups.push(LocalGroup {
                    symbol,
                    container,
                    reads: Vec::new(),
                    walked: false,
                });
                groups.len().saturating_sub(1)
            });
            if let Some(LocalGroup { reads, .. }) = groups.get_mut(group) {
                reads.push(*node);
            }
            self.stored_reads.local_group_of.insert(*node, group);
        }
    }

    /// Whether a value that may hold a read that may find no value, stored
    /// into a function's own local, reaches its read `read` with no check
    /// of it on the way, as TypeScript's flow narrows it (I-694, D-806):
    /// one walk of the local's reads in the read's flow container
    /// ([`Walked::Local`]), from the stores into it, when first asked (a
    /// local that may hold no such read by its values reaches none). None
    /// where the walk is not taken: a read of no such local, one asked
    /// while its local's walk runs or past [`MAX_LOCAL_WALK_DEPTH`] walks
    /// inside one another (each store's value asks of the locals it
    /// reads), or one whose walk went past its budget (the local walks'
    /// own [`MAX_FLOW_STEPS`] per container): the caller then decides by
    /// the local's values alone, fail-safe.
    pub(super) fn local_read_reached(&mut self, read: Node) -> Option<bool> {
        if let Some(reached) = self.stored_reads.local_reads.get(&read) {
            return Some(*reached);
        }
        let index = *self.stored_reads.local_group_of.get(&read)?;
        let group = self.stored_reads.local_groups.get_mut(index)?;
        if group.walked || self.stored_reads.local_depth >= MAX_LOCAL_WALK_DEPTH {
            return None;
        }
        group.walked = true;
        let (symbol, container, reads) = (group.symbol, group.container, group.reads.clone());
        self.stored_reads.local_depth = self.stored_reads.local_depth.saturating_add(1);
        let reached = self.walk_local(symbol, container, &reads);
        self.stored_reads.local_depth = self.stored_reads.local_depth.saturating_sub(1);
        self.stored_reads
            .local_reads
            .extend(reads.into_iter().zip(reached?));
        self.stored_reads.local_reads.get(&read).copied()
    }

    /// The walk of [`Self::local_read_reached`] of the reads `reads` of the
    /// local `symbol` in the flow container `container`: whether a store
    /// reaches each; none past the walk's budget.
    fn walk_local(
        &mut self,
        symbol: SymbolId,
        container: Node,
        reads: &[Node],
    ) -> Option<Vec<bool>> {
        let ast = self.ast;
        let declaration = self.variable_declaration(symbol)?;
        let rep = *reads.first()?;
        let may_hold = match declaration.kind(ast) {
            SyntaxKind::BindingElement => {
                let default = declaration.initializer(ast);
                self.stored_reads.missing_elements.contains(&declaration)
                    || (default.is_some() && self.value_holds(default))
            }
            SyntaxKind::VariableDeclaration => self.declaration_holds(declaration),
            _ => false,
        };
        if !may_hold {
            return Some(vec![false; reads.len()]);
        }
        let declared = self.checker.get_type_of_symbol(symbol);
        let starts: Vec<FlowNodeId> = reads.iter().map(|read| read.flow_node(ast)).collect();
        let reached = self
            .reached_reads(rep, container, declared, &starts, Walked::Local)
            .ok()?;
        Some(reached.into_iter().map(|store| store.is_some()).collect())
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
        // (A branch of `?:`, a `satisfies`, a comma's right operand and
        // the operands a `??`, `||` or `&&` gives go where their value
        // goes.)
        let (child, parent) = self.value_use(read);
        self.is_at_check(read)
            || is_discarded(self.ast, child, parent)
            || self.goes_into_undefined_place(child)
            || self.goes_into_holding_local(child, parent)
    }

    /// Whether the value of `node` (in parentheses or not) is checked
    /// where it is, a check of row `missing-value` taking a missing value
    /// as `undefined`: the left operand of `??` or `||`, an operand of
    /// `===`, `!==`, `==` or `!=`, of `!`, of `typeof`, a test (`&&` and
    /// `||` in one), a `switch`'s discriminant with a `default`, the base
    /// of `?.`, the operand of a cast to a type that names `undefined`, the
    /// left operand of `instanceof`, the operand of `!` as a non-null
    /// assertion (which the runtime checks, O-42).
    pub(super) fn is_at_check(&mut self, node: Node) -> bool {
        let ast = self.ast;
        // A branch of `?:`, a `satisfies`, a comma's right operand and the
        // operands a `??`, `||` or `&&` gives are checked where their value
        // is (`(c ? G : 0) ?? 1`, `G ?? G ?? 1`, I-692).
        let (child, parent) = self.value_use(node);
        match parent.kind(ast) {
            SyntaxKind::BinaryExpression => {
                let operator = parent.operator_token(ast).kind(ast);
                let left = parent.left(ast) == child;
                match operator {
                    // (`value_use` climbs `??`'s and `||`'s right operand
                    // and both of `&&`'s, which go where the operator's
                    // value goes.)
                    SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken => left,
                    SyntaxKind::EqualsEqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsEqualsToken
                    | SyntaxKind::EqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsToken => true,
                    SyntaxKind::InstanceOfKeyword => left,
                    _ => false,
                }
            }
            SyntaxKind::PrefixUnaryExpression => {
                parent.operator(ast) == SyntaxKind::ExclamationToken
            }
            SyntaxKind::NonNullExpression => true,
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
            // A cast to a type that names `undefined`, or to `unknown` or
            // `any`, which holds it (I-695).
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                self.checker.begin_query();
                let ty = self.checker.get_type_from_type_node(parent.type_(ast));
                self.checker_names_undefined(ty)
                    || self
                        .checker
                        .ty(ty)
                        .flags
                        .intersects(TypeFlags::UNKNOWN | TypeFlags::ANY)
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
            || !is_local_statement_list(ast, declaration.parent(ast))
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

    /// Where the value of `node` is used: `node` out of its parentheses,
    /// the branches of `?:`, the `satisfies`, the casts that carry it
    /// ([`Self::is_widening_cast`], I-702), the commas it is the right
    /// operand of, the `??`s and `||`s it is the right operand of and the
    /// `&&`s it is an operand of, which give their value where they are,
    /// and what holds it there. Each step is one node up: as deep as the
    /// source nests.
    fn value_use(&mut self, node: Node) -> (Node, Node) {
        let ast = self.ast;
        let mut node = node;
        loop {
            let (child, parent) = outside_parentheses(ast, node);
            let carries = match parent.kind(ast) {
                SyntaxKind::ConditionalExpression => parent.condition(ast) != child,
                SyntaxKind::SatisfiesExpression => true,
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                    self.is_widening_cast(parent)
                }
                SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                    SyntaxKind::CommaToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::BarBarToken => parent.right(ast) == child,
                    SyntaxKind::AmpersandAmpersandToken => true,
                    _ => false,
                },
                _ => false,
            };
            if !carries {
                return (child, parent);
            }
            node = parent;
        }
    }

    /// Whether the cast `cast` gives its operand's value where it is, a
    /// missing one included, as the post-pass carries it (`missing_reads`,
    /// I-690): TypeScript's assignability proves it, so it tests nothing
    /// at run time (`casts`, the same question), and its type holds no
    /// `undefined` (a cast to one that does is a check, [`Self::is_at_check`]).
    fn is_widening_cast(&mut self, cast: Node) -> bool {
        let ast = self.ast;
        if super::covering::is_const_assertion(ast, cast) {
            return false;
        }
        let source = self.recorded_checker_type(skip_parentheses(ast, cast.expression(ast)));
        let target = self.recorded_checker_type(cast);
        let (Some(source), Some(target)) = (source, target) else {
            return false;
        };
        if self.may_hold_undefined(target)
            || self
                .checker
                .ty(target)
                .flags
                .intersects(TypeFlags::UNKNOWN | TypeFlags::ANY)
        {
            return false;
        }
        self.checker.begin_query();
        self.checker.is_type_assignable_to(source, target)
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
        let (child, parent) = self.value_use(candidate.read);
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
    /// (The local walks have a budget of their own: past it, a local is
    /// decided by its values, [`Self::local_read_reached`].)
    fn charge_step(
        &mut self,
        container: Node,
        read: Node,
        walked: Walked,
    ) -> Result<(), CompilerFailure> {
        let steps = match walked {
            Walked::Place => &mut self.stored_reads.steps,
            Walked::Local => &mut self.stored_reads.local_steps,
        };
        let steps = steps.entry(container).or_insert(0);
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

/// `node` out of its parentheses and `!`s, and what holds it there: a
/// write's target as the flow node names it, in its place.
fn outside_wrappers(ast: &crate::ast::Ast, node: Node) -> (Node, Node) {
    let mut child = node;
    let mut parent = node.parent(ast);
    // (Each step is one wrapper out: as deep as the source nests.)
    while matches!(
        parent.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        child = parent;
        parent = parent.parent(ast);
    }
    (child, parent)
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

/// Whether the value `child` (out of its parentheses) of `parent` goes
/// nowhere: an expression statement's, a `for`'s expression initializer
/// or incrementor, `void`'s operand, a comma's left operand (I-692); or
/// is no read: `delete`'s operand (I-702).
fn is_discarded(ast: &crate::ast::Ast, child: Node, parent: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::ExpressionStatement
        | SyntaxKind::VoidExpression
        | SyntaxKind::DeleteExpression => true,
        // (A `for`'s expression initializer and incrementor are effect
        // statements, `loops`' `lower_for_effect`.)
        SyntaxKind::ForStatement => {
            parent.initializer(ast) == child || parent.incrementor(ast) == child
        }
        SyntaxKind::BinaryExpression => {
            parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && parent.left(ast) == child
        }
        _ => false,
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

/// Whether the declaration `declaration` (a declarator, a binding element
/// of one) declares a local of a function, not a module-level binding.
pub(super) fn is_function_local(ast: &crate::ast::Ast, declaration: Node) -> bool {
    is_function_local_root(ast, binding_root(ast, declaration))
}

/// Whether the declarator or parameter `root` ([`binding_root`]) declares
/// a function's own local: a declarator not of the module level.
fn is_function_local_root(ast: &crate::ast::Ast, root: Node) -> bool {
    root.kind(ast) == SyntaxKind::VariableDeclaration && !is_module_level(ast, root)
}

/// Whether the node `node` lies inside the node `outer` of the same file.
fn is_inside(ast: &crate::ast::Ast, node: Node, outer: Node) -> bool {
    outer.pos(ast) <= node.pos(ast) && node.end(ast) <= outer.end(ast)
}

/// The declarator or the parameter that declares the binding element
/// `declaration` (through the patterns it nests in), or `declaration`
/// itself where it is no binding element. Each step is one pattern out: as
/// deep as the source nests.
fn binding_root(ast: &crate::ast::Ast, declaration: Node) -> Node {
    let mut node = declaration;
    while node.kind(ast) == SyntaxKind::BindingElement {
        // (A binding element's parent is its pattern, whose parent is the
        // declarator, the parameter or the binding element it names.)
        node = node.parent(ast).parent(ast);
    }
    node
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
