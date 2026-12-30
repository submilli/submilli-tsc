//! The facts the checker records for the lowering to the runtime's typed
//! AST (INT-004, D-156): one named recording point, at the end of
//! `checkExpression`, that copies what the check of an expression computed
//! into a table the checker owns. The lowering reads the table after the
//! check; it never checks an expression again.
//!
//! SUBMILLI INTERVENTION (D-230): this module is Submilli's (INT-004,
//! D-156), with no counterpart in the pin. INT-006 changed how a record
//! is made, so that a node and its operands are of one check: the table
//! follows the checks in progress (`Recorded`, `Standing`, `Frame`,
//! `Operands` and the functions of `TypedFacts` over them;
//! `Checker::enter_expression`, `parent_expressions`, `expression_of`,
//! `record_expression` and `pinning`). The three that the
//! pin's code calls are marked below. It changes no type and no
//! diagnostic of the checker, and nothing in `pin` mode; Go:
//! checker.go:checkExpressionEx (the recording point is its end).
//!
//! A node and its operands are of one check (INT-006, D-230). The pin
//! checks an expression more than once: a call checks an argument to
//! infer and again to see that it applies, and the flow walk, a contextual
//! type and some diagnostics check a sub-expression again after the
//! statement that holds it was checked, while a loop's flow analysis is
//! unfinished or after it finished, with another answer. A node typed by
//! one check over an operand recorded by another is no tree. So the table
//! follows the checks in progress ([`Frame`]): a check of an expression
//! under the check of its parent is part of that check, and the records
//! of one check reach the table together, when its outermost expression's
//! check ends; and a check of an expression from outside its parent's
//! check, of a node that a check of its parent recorded, records
//! nothing, with all under it. So an operand's record is of the check
//! that made its parent's record. What waits is a record a node of the
//! expression being checked, however often the pin checks a node again
//! within one check (a call checks its arguments once for each overload
//! it tries). (A call whose signature the pin kept
//! is typed from it by a later pass that checks its callee and arguments
//! no more: their records are those of the pass that resolved it, a
//! provisional one too, as a provisional pass records what is under
//! it.)
//!
//! Once the program's check is over ([`Checker::settle_typed_facts`],
//! D-392), a question asked after it (the lowering's, the rules') may
//! check an expression again, from outside its parent's check, and get
//! another answer than the check's (a pattern's default checked again for
//! the pattern's implied type reads a binding of the pattern as circular,
//! I-290): such a check, from outside its parent's, of a node with any
//! record records nothing, and nothing under it, so the table keeps the
//! program's check; one of a node no check recorded records as before. So
//! is a check of a pattern's default for the pattern's implied type,
//! before the program's check is over too ([`Checker::implying`], D-1056),
//! and one of a pattern's initializer for the type of its rest element,
//! which does not read a generic value at its constraint, as the
//! initializer's own check does (D-1178).
//!
//! A part of a default that the pin checked only while the pattern's names
//! were `any` (an argument of a call whose signature it kept) can be
//! checked again once they have their types ([`Checker::check_anew`],
//! D-1656): that check records apart, over the table, and its records
//! replace the table's only where they are kept
//! ([`Checker::keep_checked_anew`]).
//!
//! The property is audited in tests ([`TypedFacts::mixed_record`], with the
//! crate's `test-support`): each record keeps the types its check got
//! from the node's operands, and the lowering fails where one is not the
//! type of that operand's record. Without `test-support` nothing is kept.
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
    /// (`a.b`), the member it resolved to, and for an element access
    /// (`a["b"]`) the property its key named (none for a read through an
    /// index signature, INT-019).
    pub symbol: Option<SymbolId>,
    /// For an identifier that names a variable or parameter, that symbol's
    /// declared type, the one before narrowing: `ty` differs from it where
    /// the read is narrowed. For a property or element access whose check
    /// asked the flow walk about it (`getFlowTypeOfAccessExpression`), the
    /// member's or element's type it asked with (INT-019): of a read, and
    /// of a compound assignment's or an update's target, which the write
    /// reads first (D-277); not of the target of `=` or of a logical
    /// assignment, which the pin does not narrow.
    pub declared: Option<TypeId>,
    /// For an element access whose key names a property, whether the flow
    /// walk narrowed the property's read inside the indexed access
    /// (TypeScript narrows there, `getPropertyTypeForIndexType`), where
    /// `declared` is then the narrowed type already (INT-019).
    pub narrowed_inside: bool,
    /// For a call, the signature it resolved to.
    pub signature: Option<SignatureId>,
}

/// The records of an outermost check in progress, not in the table yet.
#[derive(Debug, Default)]
struct Pending {
    /// The last record of each node checked as part of it.
    records: FxHashMap<Node, Recorded>,
    // SUBMILLI INTERVENTION (I-820): an elaboration's check that met a
    // record; Go: checker/relater.go:elaborateError
    /// Whether it is an error's elaboration's check that met a node with a
    /// record: its records then reach no table, as they would replace or
    /// sit above a record of another check.
    spoiled: bool,
}

// SUBMILLI INTERVENTION (I-820): the state of an error's elaboration in
// progress; Go: checker/relater.go:elaborateError
/// Where an error's elaboration began ([`Checker::elaborating_quietly`]).
#[derive(Clone, Copy, Debug)]
struct Elaboration {
    /// How many checks were in progress.
    frames: usize,
    /// How many outermost checks in progress recorded.
    pending: usize,
}

// SUBMILLI INTERVENTION (D-1656): what `Checker::check_anew` gives; Go: none
/// What a check of a part of the program again gave
/// ([`Checker::check_anew`]).
#[derive(Debug)]
pub struct CheckedAnew {
    /// The errors of the check, those the program's check reported among
    /// them.
    pub errors: Vec<Diagnostic>,
    /// The records it made.
    records: FxHashMap<Node, Recorded>,
}

/// The recorded facts by expression node (D-156).
#[derive(Debug, Default)]
pub struct TypedFacts {
    /// Whether the checker records: in `submilli` mode only.
    recording: bool,
    expressions: FxHashMap<Node, Recorded>,
    // SUBMILLI INTERVENTION (D-1656): the program's records while an
    // expression is checked again; Go: none
    /// The table while [`Checker::check_anew`] runs, whose own records
    /// are in `expressions` meanwhile and are read first; empty otherwise.
    beneath: FxHashMap<Node, Recorded>,
    // SUBMILLI INTERVENTION (D-230): the three fields below, by which the
    // table follows the checks in progress; Go: checker.go:checkExpressionEx
    /// The checks of expressions in progress, innermost last.
    frames: Vec<Frame>,
    /// The records of the checks in progress that are not in the table
    /// yet: for each outermost check in progress that records, innermost
    /// last, the last record of each node checked as part of it.
    pending: Vec<Pending>,
    /// The expression whose check, when it comes, is pinned
    /// ([`Checker::pinning`]).
    to_pin: Option<Node>,
    // SUBMILLI INTERVENTION (D-1056): the default whose check is for its
    // pattern's implied type (`Checker::implying`); Go:
    // checker.go:getTypeFromBindingElement
    /// The default of a pattern's element whose check, when it comes, is
    /// for the type its pattern implies ([`Checker::implying`]), or a
    /// pattern's initializer whose check is for its rest element's type: it
    /// replaces no record.
    to_imply: Option<Node>,
    // SUBMILLI INTERVENTION (D-392): whether the program's check is over
    // (`Checker::settle_typed_facts`); Go: checker.go:checkExpressionEx
    /// Whether the check of the program is over: a check a question after
    /// it runs (the lowering's, the rules') records only what nothing
    /// recorded, and replaces no record of the program's check.
    pub(super) check_over: bool,
    // SUBMILLI INTERVENTION (I-820): whether an error is being elaborated
    // (`Checker::elaborating_quietly`); Go: checker.go:checkExpressionEx
    /// Where an error's elaboration runs, how many checks were in progress
    /// and how many outermost checks recorded as it began: its checks of
    /// the value's parts again, in the target's context, are checks from
    /// outside (none is part of a check that began before it), and one
    /// that meets a node with a record records nothing.
    elaborating: Option<Elaboration>,
    // SUBMILLI INTERVENTION (D-907): the instantiation limit a question
    // after the check reached (`Checker::note_instantiation_limit`);
    // Go: checker.go:instantiateTypeWithAlias
    /// The code and text of the error the checker reported where a
    /// question asked after the check (the lowering's) first reached its
    /// instantiation depth or count (TS2589 and its circular forms, I-108):
    /// that error is reported after the program's diagnostics were
    /// collected, so the lowering reports it where it meets the error type
    /// that limit gave.
    limit_after_check: Option<(i32, String)>,
    // SUBMILLI INTERVENTION (D-1486): the part of a type that says
    // how a key reads the value of `Object.assign`; Go: none
    /// The parts of a type that say how a key reads the value of
    /// `Object.assign`, once a call has one: until then no recorded type is
    /// asked for them.
    pub(super) object_assign: ReadByKeys,
}

/// A node's record, and how its check stood to the node's parent.
#[derive(Debug)]
struct Recorded {
    facts: ExpressionFacts,
    standing: Standing,
    /// What its check got from the node's operands (the audit's).
    operands: Operands,
}

/// The types a check got from the checks of the node's operands that were
/// part of it, the last of each: kept for the audit of the table's
/// property ([`TypedFacts::mixed_record`]), and so with `test-support`
/// only. Without it this is nothing.
#[derive(Debug, Default)]
struct Operands {
    #[cfg(any(test, feature = "test-support"))]
    seen: FxHashMap<Node, TypeId>,
}

impl Operands {
    /// A check of `operand`, part of this check, gave `ty`.
    #[inline]
    fn saw(&mut self, operand: Node, ty: TypeId) {
        #[cfg(any(test, feature = "test-support"))]
        self.seen.insert(operand, ty);
        #[cfg(not(any(test, feature = "test-support")))]
        let _ = (operand, ty);
    }

    // SUBMILLI INTERVENTION (D-1656): new; Go: none
    /// The operands of this check that keep the records they had are of
    /// the types `kept` gives them ([`Checker::keep_checked_anew`]).
    fn see_kept(&mut self, kept: impl Fn(Node) -> Option<TypeId>) {
        #[cfg(any(test, feature = "test-support"))]
        for (operand, seen) in &mut self.seen {
            if let Some(ty) = kept(*operand) {
                *seen = ty;
            }
        }
        #[cfg(not(any(test, feature = "test-support")))]
        let _ = kept;
    }

    // SUBMILLI INTERVENTION (D-1656): new; Go: none
    /// `operand`, where this check saw it, is of `ty` now
    /// ([`Checker::keep_checked_anew`]).
    fn now_sees(&mut self, operand: Node, ty: TypeId) {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(seen) = self.seen.get_mut(&operand) {
            *seen = ty;
        }
        #[cfg(not(any(test, feature = "test-support")))]
        let _ = (operand, ty);
    }
}

/// A record that is of another check than an operand's (the audit,
/// [`TypedFacts::mixed_record`]): the check that made the record of `node`
/// got the type `seen` from `operand`, whose record has `recorded`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MixedRecord {
    pub node: Node,
    pub operand: Node,
    pub seen: TypeId,
    pub recorded: TypeId,
}

/// What may replace a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// Any later check: the record of a check started from outside a
    /// check of the node's parent (the top of an expression; a
    /// sub-expression something asked about before its parent was
    /// checked).
    Open,
    /// Only a check that is part of a check of the node's parent: the
    /// record of such a check, which made the parent's record from it.
    Held,
    /// Nothing: the check gave a type that something outside the tree was
    /// typed from ([`Checker::pinning`]).
    Pinned,
}

/// The check of an expression in progress.
#[derive(Debug)]
struct Frame {
    node: Node,
    /// Whether the check is part of the check below it, of the node's
    /// parent.
    under_parent: bool,
    /// Whether the check records nothing: on its own account, or as a
    /// part of a check that records nothing.
    discarded: bool,
    /// Whether the check's record is pinned.
    pinned: bool,
    /// How many outermost checks that record were in progress once it
    /// started, its own counted.
    outermost: usize,
    /// What it got from the node's operands so far (the audit's).
    operands: Operands,
    /// The type of what it reads before the flow walk: for a property or
    /// element access, of the member or element
    /// ([`Checker::note_access_declared`]); for an identifier, of the
    /// variable or parameter it names
    /// ([`Checker::note_reference_declared`]).
    declared: Option<TypeId>,
    /// For an element access, whether the flow walk narrowed the property
    /// its key names ([`Checker::note_access_narrowed`]).
    access_narrowed: bool,
    /// For a call resolved as the flow of a loop is analyzed, the signature,
    /// which the links do not keep ([`Checker::note_loop_signature`]).
    signature: Option<SignatureId>,
}

impl TypedFacts {
    /// A table that records when `recording` is set.
    #[must_use]
    pub fn new(recording: bool) -> Self {
        TypedFacts {
            recording,
            expressions: FxHashMap::default(),
            beneath: FxHashMap::default(),
            frames: Vec::new(),
            pending: Vec::new(),
            to_pin: None,
            to_imply: None,
            check_over: false,
            elaborating: None,
            object_assign: ReadByKeys::default(),
            limit_after_check: None,
        }
    }

    /// The facts of the expression `node`, when its check recorded any.
    #[must_use]
    pub fn expression(&self, node: Node) -> Option<&ExpressionFacts> {
        self.expressions
            .get(&node)
            .or_else(|| self.beneath.get(&node))
            .map(|recorded| &recorded.facts)
    }

    // SUBMILLI INTERVENTION (D-1526): new; read by the check of a write by a
    // key onto the value of `Object.assign` (`Checker::hook_written_back`); Go: none
    /// The facts of the last check of the expression `node` that recorded any:
    /// of a part of the expression in progress too, whose record waits for its
    /// end.
    pub(super) fn last_checked(&self, node: Node) -> Option<&ExpressionFacts> {
        let waits = self.pending.iter().rev();
        waits
            .filter_map(|pending| pending.records.get(&node))
            .chain(self.expressions.get(&node))
            .chain(self.beneath.get(&node))
            .map(|recorded| &recorded.facts)
            .next()
    }

    /// Starts the check of the expression `node`, which is part of the
    /// check in progress if that is of one of `parents`
    /// ([`Checker::parent_expressions`]), and gives how many checks were
    /// in progress before it: the token its end is told by
    /// ([`Self::leave`]).
    fn enter(&mut self, node: Node, parents: [Node; 2]) -> usize {
        let depth = self.frames.len();
        // (In an error's elaboration, I-820, a check is part of no check
        // that began before the elaboration.)
        let parent = self
            .frames
            .last()
            .filter(|below| parents.contains(&below.node))
            .filter(|_| self.elaborating.is_none_or(|start| depth > start.frames));
        let standing = self
            .expressions
            .get(&node)
            .map(|recorded| recorded.standing);
        let pinned = self.to_pin == Some(node);
        // (An elaboration's check of a node with a record records nothing,
        // and neither does the outermost check of the elaboration it is
        // part of, I-820: its records would replace the program's, or hold
        // a node above a record of another check.)
        if let Some(elaboration) = self.elaborating
            && standing.is_some()
        {
            if self.pending.len() > elaboration.pending
                && let Some(pending) = self.pending.last_mut()
            {
                pending.spoiled = true;
            }
        }
        let meets_record = self.elaborating.is_some() && standing.is_some();
        let discarded = meets_record
            || match parent {
                // Part of its parent's check, and nothing if that records
                // nothing: on its own account only where its record is
                // pinned.
                Some(parent) => parent.discarded || standing == Some(Standing::Pinned),
                // A check from outside its parent's: of a node whose record
                // is held or pinned it records nothing, unless it is the
                // check to pin; nor, once the program's check is over
                // (D-392), for a pattern's implied type (D-1056) or for its
                // rest element's (D-1178), of a node with any record.
                None => {
                    !pinned
                        && (matches!(standing, Some(Standing::Held | Standing::Pinned))
                            || ((self.check_over || self.to_imply == Some(node))
                                && standing.is_some()))
                }
            };
        let under_parent = parent.is_some();
        if !under_parent && !discarded {
            self.pending.push(Pending::default());
        }
        self.frames.push(Frame {
            node,
            under_parent,
            discarded,
            pinned,
            outermost: self.pending.len(),
            operands: Operands::default(),
            declared: None,
            access_narrowed: false,
            signature: None,
        });
        depth
    }

    /// Ends the check that started when `depth` checks were in progress:
    /// its frame. (The checks nest, so it is the last; frames above it
    /// would be of checks that never ended, and go with it and what they
    /// recorded: a defence.)
    fn leave(&mut self, depth: usize) -> Option<Frame> {
        self.frames.truncate(depth.saturating_add(1));
        let frame = self.frames.pop()?;
        self.pending.truncate(frame.outermost);
        Some(frame)
    }

    /// The check of `frame`, which records and has ended, gave `ty`: the
    /// check in progress that it was part of got that type from it (the
    /// audit's).
    #[inline]
    fn saw(&mut self, frame: &Frame, ty: TypeId) {
        if frame.under_parent
            && let Some(parent) = self.frames.last_mut()
        {
            parent.operands.saw(frame.node, ty);
        }
    }

    /// Ends the check of `frame`, which records, with `facts` for its
    /// node, or with none where the check was a provisional pass: the
    /// record waits with those under it, in place of an earlier one of
    /// the node, for the outermost check of its expression to end, and
    /// reaches the table then.
    fn record(&mut self, frame: Frame, facts: Option<ExpressionFacts>) {
        let standing = if frame.pinned {
            Standing::Pinned
        } else if frame.under_parent {
            Standing::Held
        } else {
            Standing::Open
        };
        if let (Some(facts), Some(pending)) = (facts, self.pending.last_mut()) {
            pending.records.insert(
                frame.node,
                Recorded {
                    facts,
                    standing,
                    operands: frame.operands,
                },
            );
        }
        if !frame.under_parent
            && let Some(pending) = self.pending.pop()
            && !pending.spoiled
        {
            self.expressions.extend(pending.records);
        }
    }

    /// Whether no check of an expression is in progress and no record
    /// waits: so it is once the check of the program is over.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.frames.is_empty() && self.pending.is_empty()
    }

    /// The audit of the table's property, that a node and its operands
    /// are of one check: a record whose check got from an operand a type
    /// that is not the type of the operand's record, the first by node;
    /// none where the table holds the property. A pinned operand is left
    /// out: its record is of the check its function's type came from, and
    /// what is over it (the parentheses of a returned expression) is read
    /// by nothing. With `test-support` only: without it nothing was kept
    /// and this is `None`.
    #[must_use]
    pub fn mixed_record(&self) -> Option<MixedRecord> {
        self.mixed_records().into_iter().next()
    }

    // SUBMILLI INTERVENTION (D-235): new; the audit's every mixed record,
    // test-support only, so that the lowering of a program with errors
    // holds to the property the records it reads; no type, diagnostic or
    // record changes; Go: checker.go:checkExpressionEx
    /// Every record [`mixed_record`](Self::mixed_record) would find, by
    /// node and operand: in a program with errors, the lowering holds to
    /// the property only the records it reads (INT-026). With
    /// `test-support` only: without it nothing was kept and this is empty.
    #[must_use]
    pub fn mixed_records(&self) -> Vec<MixedRecord> {
        #[cfg(any(test, feature = "test-support"))]
        {
            let mut mixed: Vec<MixedRecord> = Vec::new();
            for (&node, recorded) in &self.expressions {
                for (&operand, &seen) in &recorded.operands.seen {
                    let Some(of_operand) = self.expressions.get(&operand) else {
                        continue;
                    };
                    if of_operand.standing == Standing::Pinned || seen == of_operand.facts.ty {
                        continue;
                    }
                    mixed.push(MixedRecord {
                        node,
                        operand,
                        seen,
                        recorded: of_operand.facts.ty,
                    });
                }
            }
            mixed.sort_unstable_by_key(|record| (record.node, record.operand));
            mixed
        }
        #[cfg(not(any(test, feature = "test-support")))]
        {
            Vec::new()
        }
    }

    /// The type that the check which made the record of `node` got from
    /// `operand` (the audit's; with `test-support` only).
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn seen_from(&self, node: Node, operand: Node) -> Option<TypeId> {
        self.expressions
            .get(&node)
            .and_then(|recorded| recorded.operands.seen.get(&operand).copied())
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
/// replacing a settled one. A worker that checks an operand without
/// passing its mode on, an `x` under `x!`, records it in such a pass too;
/// the settling pass checks the operand again with its parent.)
const PROVISIONAL_MODES: CheckMode = CheckMode::INFERENTIAL
    .union(CheckMode::SKIP_CONTEXT_SENSITIVE)
    .union(CheckMode::SKIP_GENERIC_FUNCTIONS);

impl Checker<'_> {
    /// The facts the checker recorded for the lowering.
    #[must_use]
    pub fn typed_facts(&self) -> &TypedFacts {
        &self.typed_facts
    }

    // SUBMILLI INTERVENTION (D-230): new; the start of a check of an
    // expression, told to the table; Go: checker.go:checkExpressionEx
    /// The check of the expression `node` starts: the token its end is
    /// told by. In `pin` mode nothing follows the checks.
    #[inline]
    pub(crate) fn enter_expression(&mut self, node: Node) -> usize {
        if !self.typed_facts.recording {
            return 0;
        }
        let parents = self.parent_expressions(node);
        self.typed_facts.enter(node, parents)
    }

    /// The expressions whose check checks `node` as a part of it: the
    /// expression `node` is directly under, and, for the operand of a
    /// spread (`...node`), the literal or call the spread is in too, as
    /// the pin checks the operand from either.
    fn parent_expressions(&self, node: Node) -> [Node; 2] {
        let parent = self.expression_of(node.parent(self.ast));
        let outer = if parent.kind(self.ast) == SyntaxKind::SpreadElement {
            self.expression_of(parent.parent(self.ast))
        } else {
            parent
        };
        [parent, outer]
    }

    /// `node`, or, where it is no expression but a part of one's syntax
    /// (a property of an object literal, written out, in shorthand or as
    /// a spread; a span of a template), the expression that is of. (A
    /// computed key is not seen through: the
    /// pin checks it once and keeps its type, `checkComputedPropertyName`,
    /// so its record is of that check wherever it stood.)
    fn expression_of(&self, node: Node) -> Node {
        if matches!(
            node.kind(self.ast),
            SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::SpreadAssignment
                | SyntaxKind::TemplateSpan
        ) {
            node.parent(self.ast)
        } else {
            node
        }
    }

    // SUBMILLI INTERVENTION (D-230): the recording point takes the token
    // of the check's start and ends that check in the table, which
    // decides whether and when the record is made (before: a later check
    // of the node replaced the record), after the strict check kept the
    // type of a part of a value it checks again (`keep_checked`, D-1006;
    // nothing in `pin` mode); Go: checker.go:checkExpressionEx
    /// The recording point (D-156): `checkExpression` of `node` in
    /// `check_mode` gave `ty`, and `entered` is the token of its start
    /// ([`Self::enter_expression`]). Records it with the contextual type
    /// the node was checked against and the symbol, declared type and
    /// signature its check left in the links, unless the check records
    /// nothing (see the module documentation).
    #[inline]
    pub(crate) fn record_expression(
        &mut self,
        node: Node,
        ty: TypeId,
        check_mode: CheckMode,
        entered: usize,
    ) {
        self.keep_checked(node, ty, check_mode);
        if !self.typed_facts.recording {
            return;
        }
        let Some(frame) = self.typed_facts.leave(entered) else {
            return;
        };
        if frame.discarded {
            return;
        }
        // SUBMILLI INTERVENTION (D-1486): the part that says how a key reads
        // the value of `Object.assign` is the check's alone, here and of the
        // declared type below; so is what a key writes there where the value
        // holds more (D-1526), and what a test left of a read by a key is noted
        // (D-1585); Go: none
        let ty = self.type_held_at(node).unwrap_or(ty);
        let ty = self.type_without_mark(ty);
        self.typed_facts.saw(&frame, ty);
        if let Some(declared) = frame.declared {
            self.hook_left_of_a_read(ty, declared);
        }
        let facts = (!check_mode.intersects(PROVISIONAL_MODES))
            .then(|| self.expression_facts(node, ty, &frame));
        self.typed_facts.record(frame, facts);
    }

    // SUBMILLI INTERVENTION (D-243): new; called where the check of a
    // property or element access asks the flow walk about it; Go:
    // checker/checker.go:getFlowTypeOfAccessExpression
    /// The check of the property or element access `node` asks the flow
    /// walk about it with `declared`, the type of the member or element
    /// it reads: its record keeps that type, so the lowering tells a read
    /// the walk narrowed from one it did not (INT-019). Kept by the check
    /// in progress, which is the node's own (the receiver's check has
    /// ended); in `pin` mode nothing is kept.
    #[inline]
    pub(crate) fn note_access_declared(&mut self, node: Node, declared: TypeId) {
        self.note_declared(node, declared);
    }

    // SUBMILLI INTERVENTION (D-313): new; called where the check of an
    // identifier reads the type of the symbol it names, before narrowing
    // it; Go: checker/checker.go:getNarrowedTypeOfSymbol
    /// The check of the identifier `node` read `declared`, the type of the
    /// symbol it names (`getTypeOfSymbol`), before narrowing it. The links
    /// of a parameter of a context-sensitive function keep no type, as its
    /// contextual type may fix another one later
    /// (`getTypeOfVariableOrParameterOrProperty`), and the contextual type
    /// fixes none of one declared with a type
    /// (`assignContextualParameterTypes`): such a parameter's type is in
    /// no links, and its record gives the type its check read (INT-046;
    /// [`Self::recorded_reference`] says where). Kept by the check in
    /// progress, the node's own; in `pin` mode nothing is kept.
    #[inline]
    pub(crate) fn note_reference_declared(&mut self, node: Node, declared: TypeId) {
        self.note_declared(node, declared);
    }

    /// Keeps `declared` in the check in progress, where that check is of
    /// `node`; nothing in `pin` mode.
    fn note_declared(&mut self, node: Node, declared: TypeId) {
        if !self.typed_facts.recording {
            return;
        }
        if let Some(frame) = self.typed_facts.frames.last_mut()
            && frame.node == node
        {
            frame.declared = Some(declared);
        }
    }

    // SUBMILLI INTERVENTION (D-243): new; called where the check of an
    // element access reads the property its key names through the flow
    // walk; Go: checker/checker.go:getPropertyTypeForIndexType
    /// The check of the element access `node` read the property its key
    /// names through the flow walk, which narrowed it: its record says so,
    /// as its `declared` is the narrowed type already (INT-019). Kept by
    /// the check in progress, the node's own; in `pin` mode nothing is
    /// kept.
    #[inline]
    pub(crate) fn note_access_narrowed(&mut self, node: Node) {
        if !self.typed_facts.recording {
            return;
        }
        if let Some(frame) = self.typed_facts.frames.last_mut()
            && frame.node == node
        {
            frame.access_narrowed = true;
        }
    }

    // SUBMILLI INTERVENTION (D-1364): new; called where the resolution of a
    // call keeps no signature in the links, as the flow of a loop is
    // analyzed; Go: checker/checker.go:getResolvedSignature
    /// The check of the call `node` resolved it to `signature`, which the
    /// links do not keep (it may be of a type the loop's analysis has not
    /// ended with): the record of that check has it, as it has the type
    /// (`ok = ok && v.some((e) => isText(e))` in a loop infers the callback's
    /// return type so, whose expression no later check records). Kept by the
    /// check in progress, the node's own; in `pin` mode nothing is kept.
    #[inline]
    pub(crate) fn note_loop_signature(&mut self, node: Node, signature: SignatureId) {
        if !self.typed_facts.recording {
            return;
        }
        if let Some(frame) = self.typed_facts.frames.last_mut()
            && frame.node == node
        {
            frame.signature = Some(signature);
        }
    }

    // SUBMILLI INTERVENTION (D-230): new; called where a function's
    // return type is inferred from a returned expression; Go:
    // checker.go:checkAndAggregateReturnExpressionTypes

    /// Runs `check`, which checks the expression `node` and keeps its type
    /// for something outside the tree: a function's return type, inferred
    /// from a returned expression. The record of that check, if `check`
    /// makes one, is pinned: the expression has it whatever checked it
    /// before or checks it later (the `return` checks a parenthesized
    /// expression whole, and inference keeps the type of the expression
    /// inside the parentheses, each at its own time). In `pin` mode it
    /// only runs `check`.
    pub(crate) fn pinning<T>(&mut self, node: Node, check: impl FnOnce(&mut Self) -> T) -> T {
        if !self.typed_facts.recording {
            return check(self);
        }
        let saved = self.typed_facts.to_pin.replace(node);
        let result = check(self);
        self.typed_facts.to_pin = saved;
        result
    }

    // SUBMILLI INTERVENTION (D-1056): new; called where the type a pattern
    // implies takes an element's default, and (D-1178) where a rest
    // element's type takes the pattern's initializer; Go:
    // checker.go:getTypeFromBindingElement, getTypeForBindingElementParent
    /// Runs `check`, which checks `default`, a default of a destructuring
    /// pattern, for the type the pattern implies, the contextual type of
    /// the pattern's initializer: a check that reads the pattern's own
    /// names as `any` (`checkIdentifier`, `isSameScopedBindingElement`),
    /// which the pin runs whenever something asks for that type, before the
    /// default's own check and after it. It replaces no record of the
    /// default, so the table keeps the default's own check, where the
    /// names have their types (`const { a, b = a } = { a: 1 }`). In `pin`
    /// mode it only runs `check`.
    pub(crate) fn implying<T>(&mut self, default: Node, check: impl FnOnce(&mut Self) -> T) -> T {
        if !self.typed_facts.recording {
            return check(self);
        }
        // SUBMILLI INTERVENTION (D-1656): while a part of a default is
        // checked again, this check tells nothing of the part: neither
        // record nor error of it is kept; Go: checker.go:getTypeFromBindingElement
        if !self.typed_facts.beneath.is_empty() {
            self.typed_facts.recording = false;
            let errors = std::mem::take(&mut self.diagnostics);
            let result = check(self);
            self.diagnostics = errors;
            self.typed_facts.recording = true;
            return result;
        }
        let saved = self.typed_facts.to_imply.replace(default);
        let result = check(self);
        self.typed_facts.to_imply = saved;
        result
    }

    #[inline(never)]
    fn expression_facts(&mut self, node: Node, ty: TypeId, frame: &Frame) -> ExpressionFacts {
        let (declared, narrowed_inside) = (frame.declared, frame.access_narrowed);
        // (Of an update's target too, what the value holds: I-2404, D-1588.)
        let declared = declared.map(|declared| {
            let declared = self.type_held_at(node).unwrap_or(declared);
            self.type_without_mark(declared)
        });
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
            SyntaxKind::Identifier => self.recorded_reference(node, declared),
            SyntaxKind::PropertyAccessExpression => (self.recorded_member(node), declared),
            SyntaxKind::ElementAccessExpression => (self.recorded_member(node), declared),
            _ => (None, None),
        };
        let signature = if is_call_like_expression(self.ast, node) {
            self.recorded_signature(node).or(frame.signature)
        } else {
            None
        };
        ExpressionFacts {
            ty,
            contextual,
            symbol,
            declared,
            signature,
            narrowed_inside,
        }
    }

    /// The signature that the call `node` was resolved to, as the links of its
    /// check have it.
    pub(super) fn recorded_signature(&self, node: Node) -> Option<SignatureId> {
        let links = self.signature_links.try_get(node)?;
        // The resolving marker is back to the result once the call's check
        // ends; a marker would be no signature.
        Some(links.resolved_signature)
            .filter(|signature| signature.is_some() && *signature != self.resolving_signature)
    }

    /// Whether the call `node` is being resolved.
    pub(super) fn is_being_resolved(&self, node: Node) -> bool {
        let links = self.signature_links.try_get(node);
        links.is_some_and(|links| links.resolved_signature == self.resolving_signature)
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

    // SUBMILLI INTERVENTION (D-392): new; called once the program's check
    // is over, before the questions after it; Go: checker.go:checkExpressionEx
    /// The check of the program is over: a question asked after it (the
    /// lowering's, the rules' after the check) may check an expression
    /// again (`getTypeForBindingElementParent` checks a pattern's
    /// defaults again for the pattern's implied type, with a binding read
    /// circular there, I-290), and such a check records only nodes no
    /// check recorded, so the table keeps the program's check. In `pin`
    /// mode nothing is recorded anyway.
    pub fn settle_typed_facts(&mut self) {
        self.typed_facts.check_over = true;
    }

    // SUBMILLI INTERVENTION (D-1656): new; asked after the check by the
    // rule of row `circular-pattern-read` (`pattern_rules`); Go: none
    /// Runs `check`, a check of a part of the program again after the
    /// program's, as the pin checks it now, with what it kept of the calls
    /// in it (their signatures): a part of a pattern's default that the pin
    /// checked only while the pattern's names were `any` is so checked with
    /// their types. What the pin kept of the nodes `stale` alone (the type
    /// of an expression, the type and the name of a computed one, the
    /// resolution of an `instanceof`) is found again; but a key of an
    /// object literal that names no one member stays the `any` it was kept
    /// as, for what the literal gives was typed by it (`[x: number]`), and
    /// is of the same members.
    ///
    /// The program's records and diagnostics stay as they are: this check's
    /// are given apart, those of the strict check's sites that wait for the
    /// end of a file's check among them (`checkSourceFile`; D-907, D-924), and
    /// of a property that does not exist, which the pin tells once for each
    /// name (`reportNonexistentProperty`).
    pub fn check_anew<T>(
        &mut self,
        stale: &[Node],
        check: impl FnOnce(&mut Self) -> T,
    ) -> (T, CheckedAnew) {
        self.begin_query();
        let ast = self.ast;
        let mut keys: Vec<(Node, TypeId)> = Vec::new();
        for node in stale {
            let links = self.type_node_links.get(*node);
            let kept = std::mem::replace(&mut links.resolved_type, TypeId::NIL);
            match node.kind(ast) {
                SyntaxKind::PropertyAccessExpression => {
                    self.node_links.get(node.name(ast)).flags &= !NodeCheckFlags::TYPE_CHECKED;
                }
                SyntaxKind::BinaryExpression => {
                    self.signature_links.get(*node).resolved_signature = SignatureId::NIL;
                }
                SyntaxKind::ComputedPropertyName => {
                    self.computed_name_links.get(*node).has_name = None;
                    if self.is_key_of_value(*node) {
                        keys.push((*node, kept));
                    }
                }
                _ => {}
            }
        }
        let of_program = std::mem::take(&mut self.typed_facts.expressions);
        let beneath = std::mem::replace(&mut self.typed_facts.beneath, of_program);
        let check_over = std::mem::replace(&mut self.typed_facts.check_over, false);
        let program_errors = std::mem::take(&mut self.diagnostics);
        let suggestions = std::mem::take(&mut self.suggestion_diagnostics);
        let deferred = std::mem::take(&mut self.deferred_diagnostic_callbacks);
        let missing = std::mem::take(&mut self.non_existent_properties);
        let sites = self.strict_check.set_sites_aside();
        // (The pin turns it off for the rest of a function that is past its
        // limit alone, `checkBlock`.)
        let unanalyzed = std::mem::replace(&mut self.flow_analysis_disabled, false);
        for (name, kept) in keys {
            let ty = self.check_computed_property_name(name);
            if self.is_type_any(kept) && !self.is_type_usable_as_property_name(ty) {
                self.type_node_links.get(name).resolved_type = kept;
            }
        }
        let result = check(self);
        self.produce_deferred_diagnostics();
        if let Some(node) = stale.first() {
            self.strict_check_absorbed(get_source_file_of_node(ast, *node));
        }
        self.check_deferred_sites();
        // (Those that a site's check left.)
        self.produce_deferred_diagnostics();
        self.flow_analysis_disabled = unanalyzed;
        self.strict_check.put_sites_back(sites);
        self.non_existent_properties = missing;
        self.deferred_diagnostic_callbacks = deferred;
        let found = std::mem::replace(&mut self.diagnostics, program_errors);
        self.suggestion_diagnostics = suggestions;
        self.typed_facts.check_over = check_over;
        let of_program = std::mem::replace(&mut self.typed_facts.beneath, beneath);
        let records = std::mem::replace(&mut self.typed_facts.expressions, of_program);
        let errors = found.get_diagnostics(ast);
        (result, CheckedAnew { errors, records })
    }

    // SUBMILLI INTERVENTION (D-1656): new; Go: none
    /// Whether the computed name `name` is of a member of an object literal
    /// that is a value, no pattern of an assignment.
    fn is_key_of_value(&self, name: Node) -> bool {
        let literal = name.parent(self.ast).parent(self.ast);
        literal.kind(self.ast) == SyntaxKind::ObjectLiteralExpression
            && !is_assignment_target(self.ast, literal)
    }

    // SUBMILLI INTERVENTION (D-1656): new; Go: none
    /// Keeps the records of a check again ([`Checker::check_anew`]) in the
    /// program's table, but those of a node `apart` names, in place of the
    /// records of the check that read a pattern's names as `any`: each node
    /// stands as it stood, under the operands' types it has now.
    pub fn keep_checked_anew(&mut self, again: CheckedAnew, apart: impl Fn(Node) -> bool) {
        let mut kept: Vec<(Node, Recorded)> = again
            .records
            .into_iter()
            .filter(|(node, _)| !apart(*node))
            .collect();
        for (node, record) in &mut kept {
            if let Some(before) = self.typed_facts.expressions.get(node) {
                record.standing = before.standing;
            }
            record.operands.see_kept(|operand| {
                let before = self.typed_facts.expressions.get(&operand);
                before
                    .filter(|_| apart(operand))
                    .map(|before| before.facts.ty)
            });
        }
        let types: Vec<(Node, TypeId)> = kept
            .iter()
            .map(|(node, record)| (*node, record.facts.ty))
            .collect();
        self.typed_facts.expressions.extend(kept);
        for (node, ty) in types {
            for parent in self.parent_expressions(node) {
                if let Some(parent) = self.typed_facts.expressions.get_mut(&parent) {
                    parent.operands.now_sees(node, ty);
                }
            }
        }
    }

    // SUBMILLI INTERVENTION (D-1656): new; Go: none
    /// Checks the written arguments of the call-like `call` that `asked`
    /// takes against `signature`, the one its resolution chose, as the
    /// resolution checks a candidate's (`hasCorrectArity`,
    /// `isSignatureApplicable`), and reports each that does not fit; past a
    /// spread among them, whose tuple may move those after it, every one.
    /// Gives those whose values [`Checker::check_value_again`] finds to fit;
    /// one of a rest parameter is related with the others of it, as one
    /// tuple, and is none of them.
    pub fn check_arguments_again(
        &mut self,
        call: Node,
        signature: SignatureId,
        asked: impl Fn(Node) -> bool,
    ) -> Vec<Node> {
        let ast = self.ast;
        let args: Vec<Node> = self.get_effective_call_arguments(call).iter().collect();
        if !self.has_correct_arity(call, &args, signature, false) {
            let error = self.get_argument_arity_error(call, &[signature], &args, None);
            self.add_diagnostic(error);
        }
        let head = diag::Argument_of_type_0_is_not_assignable_to_parameter_of_type_1;
        let count = i32::try_from(args.len()).unwrap_or(i32::MAX);
        let rest = self.get_non_array_rest_type(signature);
        let fixed = if rest.is_some() {
            count.min(self.get_parameter_count(signature).saturating_sub(1))
        } else {
            count
        };
        // (Its tuple may make no argument at all.)
        let spread = call
            .arguments(ast)
            .iter()
            .find(|argument| argument.kind(ast) == SyntaxKind::SpreadElement && asked(*argument));
        let mut in_rest = None;
        let mut fitting = Vec::new();
        for (position, argument) in (0i32..).zip(args.iter().copied()) {
            let written = if argument.kind(ast) == SyntaxKind::SyntheticExpression {
                argument.parent(ast)
            } else {
                argument
            };
            let is_moved = spread.is_some_and(|spread| spread.pos(ast) <= written.pos(ast));
            if !(is_moved || asked(written)) || argument.kind(ast) == SyntaxKind::OmittedExpression
            {
                continue;
            }
            if position >= fixed {
                in_rest = in_rest.or(Some(argument));
                continue;
            }
            let parameter = self.get_type_at_position(signature, position);
            let ty = self.check_expression_with_contextual_type(
                argument,
                parameter,
                InferenceContextId::NIL,
                CheckMode::NORMAL,
            );
            let at = self.get_effective_check_node(argument);
            if self.check_value_again(ty, parameter, at, Some(head)) {
                fitting.push(argument);
            }
        }
        if rest.is_some() && (spread.is_some() || in_rest.is_some()) {
            let ty = self.get_spread_argument_type(
                &args,
                fixed,
                count,
                rest,
                InferenceContextId::NIL,
                CheckMode::NORMAL,
            );
            self.check_type_assignable_to(ty, rest, in_rest.unwrap_or(call), Some(head));
        }
        fitting
    }

    // SUBMILLI INTERVENTION (D-1656): new; Go: none
    /// Reports where the value `at`, of the type `ty`, does not fit
    /// `target`; whether it fits. An object literal is related as the value
    /// it is and, where that fits, as one just written: a property `target`
    /// does not name (TS2353) hides no misfit of another. A value that does
    /// not fit may have more misfits than the one reported.
    pub fn check_value_again(
        &mut self,
        ty: TypeId,
        target: TypeId,
        at: Node,
        head: Option<&'static crate::diagnostics::Message>,
    ) -> bool {
        let value = self.get_regular_type_of_object_literal(ty);
        let is_literal = value != ty;
        let fits = is_literal && self.names_none_of(value, target)
            || self.check_type_assignable_to_and_optionally_elaborate(
                value, target, at, at, head, None,
            );
        if fits && is_literal {
            self.check_type_assignable_to_and_optionally_elaborate(ty, target, at, at, head, None);
        }
        fits
    }

    // SUBMILLI INTERVENTION (D-1656): new; Go: none
    /// Whether the object literal of the type `value` has no member of
    /// `target`, or of one type of that union, whose members are all
    /// optional: a value of it that has none of them (TS2559 of a value,
    /// TS2353 of the literal).
    fn names_none_of(&mut self, value: TypeId, target: TypeId) -> bool {
        let members = if self.ty(target).flags.intersects(TypeFlags::UNION) {
            self.ty(target).types().to_vec()
        } else {
            vec![target]
        };
        members
            .into_iter()
            .any(|member| self.is_weak_type(member) && !self.has_common_properties(value, member))
    }

    // SUBMILLI INTERVENTION (I-820): new; called around an error's
    // elaboration (`checkTypeRelatedToAndOptionallyElaborate`'s and the
    // strict check's); Go: checker/relater.go:elaborateError
    /// Runs `elaborate`, an error's elaboration, whose checks of the
    /// value's parts again (`checkExpressionForMutableLocation` in the
    /// target's context, a spread's literal checked whole) are checks from
    /// outside, which replace no record: each record stays its program
    /// check's, one tree with its operands', and the parts no check
    /// recorded (first checked here, as an arrow's body is checked after
    /// its site) are recorded where none of them sits above a record. In
    /// `pin` mode it only runs `elaborate`.
    pub(crate) fn elaborating_quietly<T>(&mut self, elaborate: impl FnOnce(&mut Self) -> T) -> T {
        if !self.typed_facts.recording {
            return elaborate(self);
        }
        // (A nested elaboration keeps the outer one's start.)
        let start = self.typed_facts.elaborating.unwrap_or(Elaboration {
            frames: self.typed_facts.frames.len(),
            pending: self.typed_facts.pending.len(),
        });
        let saved = self.typed_facts.elaborating.replace(start);
        let result = elaborate(self);
        self.typed_facts.elaborating = saved;
        result
    }

    // SUBMILLI INTERVENTION (D-907): new; called where the checker reports
    // its instantiation limit; Go: checker.go:instantiateTypeWithAlias
    /// The checker reported `reported`, its instantiation limit's error: a
    /// question asked after the check (in `submilli` mode) keeps the first
    /// one's code and text ([`Checker::instantiation_limit_after_check`],
    /// I-108). Nothing in `pin` mode, nor during the check, whose error is
    /// among the program's.
    pub(crate) fn note_instantiation_limit(&mut self, reported: &Diagnostic) {
        let facts = &self.typed_facts;
        if facts.recording && facts.check_over && facts.limit_after_check.is_none() {
            let text = reported.formatted_text_or_fail(self.ast);
            self.typed_facts.limit_after_check = Some((reported.code(), text));
        }
    }

    // SUBMILLI INTERVENTION (D-907): new; Go: none
    /// The code and text of the instantiation limit's error that a
    /// question after the check first reached, if one did (I-108): the
    /// checker's error type is then the type that limit gave.
    #[must_use]
    pub fn instantiation_limit_after_check(&self) -> Option<(i32, &str)> {
        self.typed_facts
            .limit_after_check
            .as_ref()
            .map(|(code, text)| (*code, text.as_str()))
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
    pub(super) fn recorded_member(&self, node: Node) -> Option<SymbolId> {
        self.symbol_node_links
            .try_get(node)
            .map(|links| links.resolved_symbol)
            .filter(|symbol| symbol.is_some())
    }

    /// The symbol the identifier `node` resolved to, and the declared type
    /// of the variable or parameter it names, as `check_identifier` left
    /// them in the links. No lookup runs here: an identifier whose check
    /// resolved nothing records none. Where the links hold no type of a
    /// parameter declared with one (a parameter of a context-sensitive
    /// function, INT-046), the declared type is the one its check read,
    /// `noted` ([`Self::note_reference_declared`]), which is its type at
    /// every check. Not of one declared with none, which the links hold
    /// once its contextual type is fixed: a check before then read
    /// another type (a failed call's candidate, I-143), and its record
    /// has no declared type.
    fn recorded_reference(
        &self,
        node: Node,
        noted: Option<TypeId>,
    ) -> (Option<SymbolId>, Option<TypeId>) {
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
                .or_else(|| noted.filter(|_| self.is_declared_with_a_type(local_or_export)))
        } else {
            None
        };
        (Some(symbol), declared)
    }

    /// Whether the variable `symbol` is a parameter declared with a type,
    /// or an element of a binding pattern of one, the declarations
    /// `assignContextualParameterTypes` gives no type.
    fn is_declared_with_a_type(&self, symbol: SymbolId) -> bool {
        let mut declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return false;
        }
        if is_binding_element(self.ast, declaration) {
            declaration = walk_up_binding_elements_and_patterns(self.ast, declaration);
        }
        is_parameter_declaration(self.ast, declaration) && declaration.type_(self.ast).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts_of(ty: u32) -> ExpressionFacts {
        ExpressionFacts {
            ty: TypeId(ty),
            contextual: None,
            symbol: None,
            declared: None,
            signature: None,
            narrowed_inside: false,
        }
    }

    /// A check of `node`, part of a check in progress of `parent`, that
    /// gives the type `ty` after `under` ran: as the recording point ends
    /// one.
    fn check(
        table: &mut TypedFacts,
        node: Node,
        parent: Node,
        ty: u32,
        under: impl FnOnce(&mut TypedFacts),
    ) {
        check_in(table, node, parent, ty, false, under);
    }

    /// [`check`], in a provisional pass if `provisional`: such a check
    /// makes no record of its own node.
    fn check_in(
        table: &mut TypedFacts,
        node: Node,
        parent: Node,
        ty: u32,
        provisional: bool,
        under: impl FnOnce(&mut TypedFacts),
    ) {
        let entered = table.enter(node, [parent, parent]);
        under(table);
        let frame = table.leave(entered);
        assert!(frame.is_some());
        if let Some(frame) = frame.filter(|frame| !frame.discarded) {
            table.saw(&frame, TypeId(ty));
            table.record(frame, (!provisional).then(|| facts_of(ty)));
        }
    }

    fn mixed(table: &TypedFacts) -> Option<MixedRecord> {
        table.mixed_record()
    }

    fn waiting(table: &TypedFacts) -> usize {
        table
            .pending
            .iter()
            .map(|pending| pending.records.len())
            .sum()
    }

    fn recorded_type(table: &TypedFacts, node: Node) -> Option<TypeId> {
        table.expression(node).map(|facts| facts.ty)
    }

    const STATEMENT: Node = Node::NIL;
    const PARENT: Node = Node(1);
    const OPERAND: Node = Node(2);
    const UNDER_OPERAND: Node = Node(3);
    const OTHER: Node = Node(4);

    #[test]
    fn what_waits_is_a_record_a_node_however_often_its_parent_checks_it() {
        // A call checks an argument once for each overload it tries, and
        // nested calls multiply: the records that wait for the outermost
        // check to end are one a node, the last check's.
        let mut table = TypedFacts::new(true);
        check(&mut table, PARENT, STATEMENT, 100, |table| {
            for pass in 0..10_000 {
                check(table, OPERAND, PARENT, pass, |table| {
                    check(table, UNDER_OPERAND, OPERAND, pass, |_| {});
                });
                assert_eq!(waiting(table), 2);
            }
        });
        assert!(table.is_settled());
        assert_eq!(table.len(), 3);
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(9_999)));
        assert_eq!(recorded_type(&table, UNDER_OPERAND), Some(TypeId(9_999)));
    }

    #[test]
    fn once_the_check_is_over_a_check_again_keeps_the_checks_records() {
        // Before: an outermost check of a node recorded again replaces
        // its record (the pin checks a statement's root again after its
        // flow is known).
        let mut table = TypedFacts::new(true);
        check(&mut table, PARENT, STATEMENT, 100, |table| {
            check(table, OPERAND, PARENT, 1, |_| {});
        });
        check(&mut table, PARENT, STATEMENT, 101, |table| {
            check(table, OPERAND, PARENT, 2, |_| {});
        });
        assert_eq!(recorded_type(&table, PARENT), Some(TypeId(101)));
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(2)));
        // After (D-392): a question's check of it records nothing, and
        // nothing under it; a node no check recorded is recorded.
        table.check_over = true;
        check(&mut table, PARENT, STATEMENT, 102, |table| {
            check(table, OPERAND, PARENT, 3, |_| {});
            assert_eq!(waiting(table), 0);
        });
        check(&mut table, OTHER, STATEMENT, 200, |_| {});
        assert!(table.is_settled());
        assert_eq!(recorded_type(&table, PARENT), Some(TypeId(101)));
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(2)));
        assert_eq!(recorded_type(&table, OTHER), Some(TypeId(200)));
    }

    #[test]
    fn a_check_for_a_patterns_implied_type_replaces_no_record() {
        // The first is recorded, as nothing else recorded the default.
        let mut table = TypedFacts::new(true);
        let implied = |table: &mut TypedFacts, ty| {
            table.to_imply = Some(PARENT);
            check(table, PARENT, STATEMENT, ty, |table| {
                check(table, OPERAND, PARENT, ty, |_| {});
            });
            table.to_imply = None;
        };
        implied(&mut table, 1);
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(1)));
        // The default's own check replaces it, and a later one for the
        // implied type replaces neither the default nor what is under it.
        check(&mut table, PARENT, STATEMENT, 2, |table| {
            check(table, OPERAND, PARENT, 2, |_| {});
        });
        implied(&mut table, 3);
        assert!(table.is_settled());
        assert_eq!(recorded_type(&table, PARENT), Some(TypeId(2)));
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(2)));
        assert_eq!(mixed(&table), None);
    }

    #[test]
    fn a_check_under_one_that_records_nothing_keeps_nothing() {
        let mut table = TypedFacts::new(true);
        check(&mut table, PARENT, STATEMENT, 100, |table| {
            check(table, OPERAND, PARENT, 1, |table| {
                check(table, UNDER_OPERAND, OPERAND, 1, |_| {});
            });
        });
        // A check of the operand from outside its parent's, while
        // another expression is checked (as the flow walk makes one),
        // records nothing, and neither does what it checks as a part of
        // it, however often: nothing waits, in the other expression's
        // records either.
        check(&mut table, OTHER, STATEMENT, 200, |table| {
            check(table, OPERAND, PARENT, 2, |table| {
                for pass in 0..1_000 {
                    check(table, UNDER_OPERAND, OPERAND, pass, |_| {});
                    assert_eq!(waiting(table), 0);
                }
            });
        });
        assert!(table.is_settled());
        assert_eq!(table.len(), 4);
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(1)));
        assert_eq!(recorded_type(&table, UNDER_OPERAND), Some(TypeId(1)));
        assert_eq!(recorded_type(&table, OTHER), Some(TypeId(200)));
    }

    #[test]
    fn a_pinned_record_is_replaced_by_no_check() {
        // The `return` of a function declared before its caller checks
        // the parenthesized expression, whole.
        let mut table = TypedFacts::new(true);
        check(&mut table, PARENT, STATEMENT, 300, |table| {
            check(table, OPERAND, PARENT, 3, |table| {
                check(table, UNDER_OPERAND, OPERAND, 3, |_| {});
            });
        });
        // Then the function's return type is inferred from a check of
        // the expression inside the parentheses, which is pinned: it
        // replaces the record the parentheses' check made.
        table.to_pin = Some(OPERAND);
        check(&mut table, OPERAND, STATEMENT, 1, |table| {
            check(table, UNDER_OPERAND, OPERAND, 1, |_| {});
        });
        table.to_pin = None;
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(1)));
        assert_eq!(recorded_type(&table, UNDER_OPERAND), Some(TypeId(1)));
        // The parentheses' record is of the earlier check, and nothing
        // reads it: a pinned operand is no finding of the audit.
        assert_eq!(mixed(&table), None);
        // A later check from outside the parentheses', and one that is
        // part of a check of them: neither records the expression or
        // what is under it.
        check(&mut table, OPERAND, STATEMENT, 2, |table| {
            check(table, UNDER_OPERAND, OPERAND, 2, |_| {});
        });
        check(&mut table, PARENT, STATEMENT, 301, |table| {
            check(table, OPERAND, PARENT, 4, |table| {
                check(table, UNDER_OPERAND, OPERAND, 4, |_| {});
            });
        });
        assert!(table.is_settled());
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(1)));
        assert_eq!(recorded_type(&table, UNDER_OPERAND), Some(TypeId(1)));
        assert_eq!(recorded_type(&table, PARENT), Some(TypeId(301)));
        assert_eq!(mixed(&table), None);
    }

    #[test]
    fn the_audit_finds_a_record_of_another_check_than_its_operands() {
        let mut table = TypedFacts::new(true);
        check(&mut table, PARENT, STATEMENT, 100, |table| {
            // Checked twice by its parent: the last is what the parent
            // got.
            check(table, OPERAND, PARENT, 0, |_| {});
            check(table, OPERAND, PARENT, 1, |table| {
                check(table, UNDER_OPERAND, OPERAND, 10, |_| {});
            });
        });
        // A check from outside, of the operand and then of what is under
        // it, replaces no record: the table holds the property.
        check(&mut table, OPERAND, STATEMENT, 2, |_| {});
        check(&mut table, UNDER_OPERAND, STATEMENT, 20, |_| {});
        assert_eq!(mixed(&table), None);
        // The one way the table has to break it: a provisional pass that
        // is no part of another check makes no record of its own node and
        // records what is under it (the pin runs none over an expression
        // the lowering reads: a settling check of the node follows).
        check_in(&mut table, PARENT, STATEMENT, 100, true, |table| {
            check(table, OPERAND, PARENT, 3, |_| {});
        });
        assert_eq!(recorded_type(&table, PARENT), Some(TypeId(100)));
        assert_eq!(recorded_type(&table, OPERAND), Some(TypeId(3)));
        assert_eq!(
            mixed(&table),
            Some(MixedRecord {
                node: PARENT,
                operand: OPERAND,
                seen: TypeId(1),
                recorded: TypeId(3),
            })
        );
        // The settling check that follows puts it right.
        check(&mut table, PARENT, STATEMENT, 101, |table| {
            check(table, OPERAND, PARENT, 4, |_| {});
        });
        assert_eq!(mixed(&table), None);
    }

    #[test]
    fn a_check_that_never_ended_goes_with_the_one_it_was_under() {
        // The checks nest and each ends; if one did not, the end of the
        // check under it takes its frame and its records.
        let mut table = TypedFacts::new(true);
        let entered = table.enter(PARENT, [STATEMENT, STATEMENT]);
        // A check from outside the parent's, of another expression.
        let _never_ended = table.enter(UNDER_OPERAND, [OPERAND, OPERAND]);
        let frame = table.leave(entered);
        assert!(frame.as_ref().is_some_and(|frame| frame.node == PARENT));
        if let Some(frame) = frame {
            table.record(frame, Some(facts_of(7)));
        }
        assert!(table.is_settled());
        assert_eq!(table.len(), 1);
        assert_eq!(recorded_type(&table, PARENT), Some(TypeId(7)));
    }
}
