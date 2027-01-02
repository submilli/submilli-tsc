//! The expressions of the subset (D-154): literals, references, operators
//! on numbers, strings and booleans, and the calls of the script's own
//! functions and function values (`Call`, `CallClosure`). What a name or a
//! member of the global scope is, and a call of one, are `members`' and
//! `calls`' (INT-014).
//!
//! Every expression has the type the checker recorded for it
//! (`checker::typed_facts`, D-156), lowered: a literal's is its literal
//! type, as the pin gives it. A read the checker narrowed (its recorded
//! type is not its declared one) is the read behind a `Narrowed`
//! (`narrowing`, INT-006). `!`, `&&`, `||`, `===` and `!==` take values
//! of any type; `? :`, `??`, `typeof` beside a tag and `x!` are
//! `conditions`'. Since INT-020 (D-274): every operator on the operands
//! TypeScript takes, bigint and regular-expression literals, the comma
//! and `void` (`EffectThen`); a template and `+` typed `string` are
//! `strings`', the writes of a name `assignments`'. Arrow functions and
//! function expressions are `closures`' (INT-021), and a call of an
//! expression that is no name and no member calls the function it holds
//! (`calls`).

use submilli_front_end::narrowing::{BindingId, ScopeId};
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{BinOp, ExprId, GenericParameters, Ident, MangledName, Type, UnOp};

use super::calls::ValueCall;
use super::higher_order::FreeCall;
use super::overload_sets::is_generic_overload_set;
use super::script::{Binding, Lowerer, Step, Stop, present};
use super::shared_arguments::Route;
use crate::prelude::{
    LiteralValue, Node, OuterExpressionKinds, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
};
use crate::scanner_util::token_to_string;
use crate::sources::literal_text;
use rustc_hash::{FxHashMap, FxHashSet};

impl Lowerer<'_, '_> {
    /// The expression `node` with its type, with what the tree cannot
    /// tell of a read in it that may find no value noted
    /// (`missing_reads`).
    pub(super) fn lower_expression(&mut self, node: Node) -> Step<(ExprId, Type)> {
        match self.narrower_place(node) {
            Some(place) => self.lower_at_its_place(node, place),
            None => self.lower_expression_noted(node),
        }
    }

    /// [`Self::lower_expression`] at the type the expression itself is lowered at
    /// (`ruled_out`).
    pub(super) fn lower_expression_noted(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let lowered = self.lower_expression_unnoted(node)?;
        self.note_missing_facts(node, lowered.0)?;
        Ok(lowered)
    }

    /// [`Self::lower_expression`] with nothing noted.
    fn lower_expression_unnoted(&mut self, node: Node) -> Step<(ExprId, Type)> {
        // The contract has no parenthesized expression: the expression
        // inside is the node, with its own span and type (the pin's type of
        // the parentheses).
        // An error the pin reports at a parenthesized operand is at the
        // expression inside (INT-026).
        let mut reported_around = self.is_reported_at_parentheses(node)?;
        let mut node = skip_parentheses(self.ast, node);
        // A use of the `this` or `super` of a class whose bodies are walked
        // past its stop (`classes`' `PastClass`, INT-110): its stop's.
        if self.past_class.is_some()
            && let Some(stop) = self.refuse_past_class_use(node)
        {
            return Err(stop);
        }
        // A use of a `this` in a branch no value reaches that the walk
        // lowers whole as its checked view (`receivers`, I-449): before any
        // step below, which would read into it.
        if super::receivers::UnreachedThis::is_checked(self.unreached_this.get(&node))
            && node.kind(self.ast) != SyntaxKind::ThisKeyword
        {
            // (In a program with errors, one the checker reports at or
            // types by its error recovery, TypeScript's record not the
            // use's: a placeholder, INT-026, as `is_erroneous` takes it.)
            let error_typed = self
                .checker
                .typed_facts()
                .expression(node)
                .is_some_and(|facts| self.checker.is_error_type(facts.ty));
            if self.covering().has_errors()
                && (reported_around || error_typed || self.is_reported_at(node)?)
            {
                return self.unwalked_placeholder(node);
            }
            let (lowered, _) = self.reach(|lowerer| {
                lowerer.enter(node)?;
                let lowered = lowerer.lower_expression_kind(node);
                lowerer.leave();
                lowered
            })?;
            return Ok(lowered);
        }
        // The receiver or the key of a property or an element being
        // written, held before the write (`member_writes`): its read.
        if let Some(held) = self.held_operand(node) {
            let span = self.span(node)?;
            self.enter(node)?;
            let read = self.read_temporary(span, &held);
            self.leave();
            return Ok((read?, held.ty));
        }
        // An argument that a closure of the static member's body holds
        // (`shared_arguments`): its call.
        if let Some(read) = self.shared_argument_read(node) {
            return read;
        }
        // The value an optional chain's `?.` tests, held before the rest of
        // the chain (`chains`): its read, viewed as present.
        if let Some(read) = self.chain_hole_read(node) {
            return read;
        }
        // An `&&`, `||` or `??` whose left operand makes a value that no
        // right one follows is that operand (`conditions`): it is
        // the node, with its own span and type, so that what is kept by a
        // node's span (a call's authored arguments) names the node there
        // is. The tree has no level for such an operator, and the walk
        // counts none: a chain of them is as long as its author made it,
        // and each turn goes one operator down it. (Where the value flows
        // is the operator's: `converted`.)
        //
        // So is a `satisfies` and a cast to the operand's own type
        // (`casts`, INT-023): the operand, in the node's place, stepped
        // through here so that a chain of them is no recursion.
        let converted = node;
        let (inner, reported_at_step) = self.step_to_value(node)?;
        reported_around = reported_around || reported_at_step;
        // (Stepped to, a use of such a `this` as well, `this satisfies C`,
        // I-551.)
        if inner != node
            && self.past_class.is_some()
            && let Some(stop) = self.refuse_past_class_use(inner)
        {
            return Err(stop);
        }
        node = inner;
        // A call whose generic result TypeScript infers from a generic
        // argument, instantiated once where it is used, is lowered at that
        // instance; one whose result is held (with its type arguments free
        // at it) is refused (`higher_order`, INT-051), the error of row
        // `generic-value-conversions` (STC0036): a placeholder, with
        // nothing inside it searched, whose types name those type
        // arguments.
        let higher_order = self.higher_order_call(node);
        // What the checker typed through its error recovery is a
        // placeholder, with nothing under it walked (INT-026).
        if reported_around || self.is_erroneous(node)? {
            if !reported_around && let Some(stop) = self.refuse_rejected_cast_type(node)? {
                return Err(stop);
            }
            if matches!(higher_order, Some(FreeCall::Held)) {
                return self.held_placeholder(node);
            }
            return self.unwalked_placeholder(node);
        }
        if let Some(stop) = self.refuse_silent_error_read(node)? {
            return Err(stop);
        }
        // A use of a class's outer binding that may run while the class is
        // defined: its guard read first (`outer_bindings`, I-425).
        if let Some(used) = self.outer_use(node) {
            return self.guard_outer_use(node, used, |lowerer| {
                lowerer.lower_reached(node, converted, higher_order)
            });
        }
        self.lower_reached(node, converted, higher_order)
    }

    /// The expression `node` past the steps of [`Self::lower_expression`]
    /// (`converted` before its steps to the value, `higher_order` its
    /// call's instance), walked.
    fn lower_reached(
        &mut self,
        node: Node,
        converted: Node,
        higher_order: Option<FreeCall>,
    ) -> Step<(ExprId, Type)> {
        if let Some(stop) = self.refuse_covered_method_value(node) {
            return Err(stop);
        }
        let mark = self.kept_mark();
        let before = self.found_mark();
        let lowered = self.reach(|lowerer| {
            lowerer.enter(node)?;
            let lowered = match &higher_order {
                Some(FreeCall::At(instance)) => {
                    lowerer.lower_at_instance(node, instance, |lowerer| {
                        lowerer.lower_expression_kind(node)
                    })
                }
                Some(FreeCall::Held) => Err(lowerer.refuse_held_higher_order_result(node)),
                None if lowerer.is_viewed(node) => lowerer.lower_viewed(node),
                None => lowerer.lower_expression_kind(node),
            };
            lowerer.leave();
            lowered
        });
        match lowered {
            // (So is a held call an error inside covers.)
            Err(super::script::Stop::Covered) if matches!(higher_order, Some(FreeCall::Held)) => {
                self.discard_since(mark);
                self.held_placeholder(node)
            }
            // A refusal for its facts inside an expression an error covers
            // is no error: the expression is a placeholder, and what its
            // walk kept is taken back.
            Err(super::script::Stop::Covered) => {
                self.discard_since(mark);
                let refusals = self.refusal_mark();
                let placeholder = self.unwalked_placeholder(node)?;
                // (Refused for a part of its own, it stops what it is an
                // operand of, as in the fixed program, I-548.)
                if is_operand_in_turn(self.ast, converted)
                    && self.is_refused_since(node, refusals)?
                {
                    return Err(Stop::Refused);
                }
                // (Nothing is refused in it: a search of what holds it, an
                // operator of a chain, finds it walked.)
                if self.found_mark() == before {
                    self.unlowered_reported.insert(node);
                }
                Ok(placeholder)
            }
            // A value of a generic function type is converted where it
            // flows (`generic_values`, INT-038).
            Ok((lowered, reached)) if lowered.1.is_generic_function() => {
                self.convert_generic_value(converted, lowered, reached, Some(mark))
            }
            // (An overloaded function's with a generic signature too.)
            Ok((lowered, reached)) if is_generic_overload_set(&lowered.1) => {
                self.convert_overload_set(converted, lowered, reached, Some(mark))
            }
            // One whose type holds a generic function type inside it flows
            // as it is, where its slots hold its type parameters there too
            // (INT-049).
            // (Where an operator's type is its left operand's alone, the
            // operand flows to the operator's slot as well: asked too.)
            Ok((lowered, _)) => {
                self.check_nested_generic_flow(converted, &lowered.1)?;
                // (Not a filled `new Array(n)`'s, which holds no value yet.)
                if node != converted
                    && crate::filled_length::length_form_in(self.checker, self.ast, converted)
                        != Some(node)
                {
                    self.check_nested_generic_flow(node, &lowered.1)?;
                }
                Ok(lowered)
            }
            Err(stop) => Err(stop),
        }
    }

    /// The expression whose value `node` (with no parentheses) is, down
    /// the operators the walk steps through ([`Self::lower_expression`]):
    /// an `&&`, `||` or `??` of its left operand's type, a `satisfies` or
    /// a cast to its operand's own type, an instantiated call, an
    /// instantiation expression the checker instantiated nothing of; with
    /// whether an error is reported at one of them (or at parentheses
    /// inside one), which makes what is inside a placeholder.
    fn step_to_value(&mut self, mut node: Node) -> Step<(Node, bool)> {
        let mut reported = false;
        // What stands between a `new Array(n)` and the `.fill(v)` that fills
        // it at once is no node of the tree: a cast's test would read the
        // slots before the `fill` (`filled_length`, INT-154).
        let filled = crate::filled_length::length_form_in(self.checker, self.ast, node);
        // (Not a cast whose written type a refused alias decides beside a
        // part of its own: it is lowered as a cast, and refused, I-536.)
        while let Some(inner) = self
            .sole_left_operand(node)
            .or_else(|| {
                let operand = match filled {
                    Some(form) if form != node => node.expression(self.ast),
                    _ => self.transparent_operand(node)?,
                };
                let decided = matches!(
                    node.kind(self.ast),
                    SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                ) && self.is_decided_by_refused_alias(node.type_(self.ast));
                (!decided).then_some(operand)
            })
            .or_else(|| self.instantiated_call(node))
            .or_else(|| self.uninstantiated_operand(node))
        {
            reported =
                reported || self.is_reported_at(node)? || self.is_reported_at_parentheses(inner)?;
            node = skip_parentheses(self.ast, inner);
        }
        Ok((node, reported))
    }

    /// The placeholder of a held call whose type arguments are free at it,
    /// the error of row `generic-value-conversions` (STC0036): what is
    /// inside it is searched for its syntax alone, as its types name those
    /// type arguments.
    fn held_placeholder(&mut self, node: Node) -> Step<(ExprId, Type)> {
        self.search_syntax_under(node)?;
        self.expression_placeholder(node)
    }

    /// [`Self::search_under`] of `node` for its syntax alone: no operand
    /// walked as a value.
    fn search_syntax_under(&mut self, node: Node) -> Step<()> {
        let walks = std::mem::replace(&mut self.search_walks, false);
        let searched = self.search_under(node, false);
        self.search_walks = walks;
        searched
    }

    /// What the walk has found so far that a search of what holds it asks: the
    /// refusals, the uses rooted at a refused alias, the reads of refused names.
    fn found_mark(&self) -> (usize, usize, usize) {
        (
            self.refusal_mark(),
            self.rooted_search.rooted(),
            self.rooted_search.plain_mark(),
        )
    }

    /// The placeholder of the expression `node`, with the STC0025 errors of
    /// what under it the lowering does not take by its kind: nothing under
    /// a placeholder is lowered, and such a construct stays unlowerable
    /// once the program's errors are fixed, so its error comes beside
    /// theirs (INT-026).
    pub(super) fn unwalked_placeholder(&mut self, node: Node) -> Step<(ExprId, Type)> {
        self.search_under(node, false)?;
        self.expression_placeholder(node)
    }

    /// [`unwalked_placeholder`](Self::unwalked_placeholder) of a value the
    /// checker rejected as what its holder assigns: the error is outside
    /// the value, so the value is walked for its refusals like any
    /// expression under a placeholder no error is in.
    pub(super) fn rejected_placeholder(&mut self, node: Node) -> Step<(ExprId, Type)> {
        self.search_under(node, true)?;
        self.expression_placeholder(node)
    }

    /// Reports the refusals of their own under the expression `node`,
    /// refused for a type rooted at a refused alias (`alias_roots`): what
    /// the fixed program lowers under it, as under a placeholder no error
    /// is in (D-626). A rooted use met while one is searched is searched
    /// after it, from a work list: no search nests in another.
    pub(super) fn search_under_rooted(
        &mut self,
        node: Node,
        walk_root: bool,
    ) -> Result<(), submilli_front_end::compiler_error::CompilerFailure> {
        self.rooted_search.pending.push((node, walk_root));
        if self.rooted_search.searching {
            return Ok(());
        }
        self.rooted_search.searching = true;
        let mut searched = Ok(());
        while let Some((next, walk_root)) = self.rooted_search.pending.pop() {
            if let Err(Stop::Failed(failure)) = self.search_from(next, walk_root, !walk_root) {
                searched = Err(failure);
                break;
            }
        }
        self.rooted_search.pending.clear();
        self.rooted_search.searching = false;
        searched
    }

    /// Reports the refusal of the value `node`, on the way from a use
    /// rooted at a refused alias to the unit it stopped, for its own type:
    /// where that type has no lowering for a reason of its own
    /// (`Outside::Unexpressed`) and is not rooted at the alias itself
    /// (`alias_roots`), as the fixed program, which lowers the use,
    /// refuses it there (I-537). A type past the contract's limits is
    /// reported where it is lowered.
    fn report_type_through(&mut self, node: Node) -> Step<()> {
        // (Once: a unit searched past its rooted use is gone through again
        // by the search of the unit around it, `sibling_unit`.)
        if !self.unlowered_reported.insert(node) {
            return Ok(());
        }
        let Some(facts) = self.expression_facts(node) else {
            return Ok(());
        };
        let ty = facts.ty;
        if !matches!(self.lower_type(ty), Ok(None)) {
            return Ok(());
        }
        let outside = self.outside(ty);
        if self.is_rooted_type(ty, outside, node) {
            return Ok(());
        }
        // (Refused through a declaration of the script refused otherwise:
        // the fixed program stops at it with no error of its own.)
        let elsewhere = match outside {
            super::types::Outside::Unexpressed(_) => {
                self.rooting(node) == super::alias_roots::Rooting::BesideDeclaration
            }
            super::types::Outside::ScriptDeclaration => {
                if self.names_past_class(ty) {
                    return Ok(());
                }
                self.own_application(node) == super::alias_roots::Application::Elsewhere
            }
            _ => return Ok(()),
        };
        if elsewhere {
            self.rooted_search.note_refused(node);
            return Ok(());
        }
        match self.refuse_type_outside(node, ty, outside) {
            Stop::Failed(failure) => Err(Stop::Failed(failure)),
            Stop::Refused | Stop::Covered => Ok(()),
        }
    }

    /// [`report_unlowered_under`](Self::report_unlowered_under) of the
    /// expression `node`, walked as a value where `walk_root` says.
    pub(super) fn report_unlowered_under(&mut self, node: Node) -> Step<()> {
        self.search_under(node, true)
    }

    /// Reports the refusals under `node`, which a placeholder replaces: an
    /// expression no error is in is walked for its refusals alone (its
    /// nodes are no part of the tree); in one an error is in, a construct
    /// the walk would refuse for its syntax (a kind, an operator, a
    /// tagged template in an optional chain) is reported, and the
    /// operands the walk would lower are searched, each once. Every such
    /// refusal under the placeholder is reported, where the walk would
    /// stop at the first; but of a node on the way from a use rooted at a
    /// refused alias, whose operands the walk lowers in turn, none past the
    /// first operand refused, where the fixed program stops (I-549,
    /// [`lowers_each_operand`]). A work list: an expression nests as deep
    /// as the parser allows.
    fn search_under(&mut self, node: Node, walk_root: bool) -> Step<()> {
        self.search_from(node, walk_root, false)
    }

    /// [`Self::search_under`] of `node`, itself a use rooted at a refused
    /// alias where `rooted_root` says.
    fn search_from(&mut self, node: Node, walk_root: bool, rooted_root: bool) -> Step<()> {
        let ast = self.ast;
        // Each with whether it is walked as a value: a callee and a
        // member's receiver are not (the walk reads a name of a function,
        // a namespace or an enum through its declaration), only searched.
        let mut pending = vec![(node, walk_root)];
        // The nodes gone through met: its own type is weighed after its
        // operands, where none of them was refused (the fixed program, an
        // operand of it refused, stops there, I-537).
        let mut gone_through: Vec<GoneThrough> = Vec::new();
        // The rooted uses met here whose operands are searched next, each
        // from this work list.
        let mut rooted: FxHashSet<Node> = FxHashSet::default();
        if rooted_root {
            rooted.insert(skip_parentheses(ast, node));
        }
        loop {
            while let Some(last) = gone_through.last()
                && pending.len() <= last.depth
            {
                let (through, weighed, stopped) = (last.node, last.weighed, last.stopped);
                gone_through.pop();
                let mut stopped = stopped;
                if weighed && !self.rooted_search.refused_under.contains(&through) {
                    self.report_type_through(through)?;
                    stopped = true;
                }
                // (Kept: a later search through it, of the statement around
                // a unit searched first, finds its refusals reported
                // already, I-537.)
                if self.rooted_search.refused_under.contains(&through) {
                    self.note_refused_operand(through, stopped, &mut gone_through, &mut pending)?;
                }
            }
            let Some((written, value)) = pending.pop() else {
                break;
            };
            let next = skip_parentheses(ast, written);
            // A use of a `this` in a branch no value reaches that the walk
            // lowers whole as its checked view (`receivers`, I-449): nothing
            // under it is lowered, nor refused.
            if super::receivers::UnreachedThis::is_checked(self.unreached_this.get(&next)) {
                continue;
            }
            // A call whose type arguments are free at it (a higher-order
            // call, held or at its instance; one held at a generic type) is
            // searched for its syntax alone: a walk of its operands out of
            // the call's instance would meet those type arguments.
            if self.search_walks && self.has_free_type_arguments(next) {
                self.search_syntax_under(next)?;
                continue;
            }
            // An expression no error is in (an error at its parentheses is
            // in it) is walked for its refusals alone, nothing of it kept:
            // what the walk refuses there, for its syntax or its facts, no
            // error covers.
            // (One on the way from a use rooted at a refused alias, whose
            // walk stopped at it, is gone through, as one an error is in:
            // what is beside the use is walked, as in the fixed program,
            // I-534.)
            if value
                && self.search_walks
                && !self.is_error_in_value(written)?
                && !self.rooted_search.is_through(next)
            {
                // (Not a closure walked whole already, whose refusals are
                // reported: a search past a rooted use after it, at each
                // level of closures nested so, would walk it again.)
                if !self.walked_bodies.contains(&next) && self.unlowered_reported.insert(next) {
                    let mark = self.kept_mark();
                    let uses = self.rooted_search.uses_mark();
                    let stops = self.rooted_search.rooted();
                    let lowered = self.lower_expression(next);
                    self.discard_since(mark);
                    match lowered {
                        Ok(_) | Err(Stop::Covered) => {
                            self.mark_through(uses, next);
                        }
                        Err(Stop::Refused) => {
                            let rooted_stop = self
                                .rooted_search
                                .is_rooted_stop(stops, self.refusal_mark());
                            let inside = self.mark_through(uses, next);
                            if inside {
                                pending.push((written, value));
                            }
                            if rooted_stop && !inside {
                                // (A rooted use itself, met in the search
                                // under another: what is under it is
                                // searched here, before what is beside it.)
                                if self.rooted_search.pending.last() == Some(&(next, false)) {
                                    self.rooted_search.pending.pop();
                                    rooted.insert(next);
                                    pending.push((written, false));
                                }
                            } else if !rooted_stop {
                                // (A refusal of its own, here or reported
                                // where a name it reads is declared.)
                                self.rooted_search.refused_under.insert(next);
                            }
                        }
                        Err(Stop::Failed(failure)) => return Err(Stop::Failed(failure)),
                    }
                    self.rooted_search.forget_uses(uses);
                }
                if !self.rooted_search.is_through(next)
                    && self.rooted_search.refused_under.contains(&next)
                {
                    self.note_refused_operand(next, false, &mut gone_through, &mut pending)?;
                }
                continue;
            }
            // (One an error is in, refused where the walk met it, `s ?? 1`
            // whose right operand an error says is unreachable: the node
            // gone through around it is refused too.)
            if !self.rooted_search.is_through(next)
                && self.rooted_search.refused_under.contains(&next)
            {
                self.note_refused_operand(next, false, &mut gone_through, &mut pending)?;
            }
            // (One gone through is refused for its own type where the fixed
            // program, its operands lowered, refuses it: a cast's written
            // type of a part of its own beside the alias, I-537.)
            let weighed = value && self.search_walks && self.rooted_search.is_through(next);
            if (weighed || rooted.remove(&next)) && crate::ast::is_expression_node(ast, next) {
                gone_through.push(GoneThrough {
                    node: next,
                    depth: pending.len(),
                    weighed,
                    stopped: false,
                });
            }
            // A value the walk reaches through operators it steps through,
            // one of which an error is reported at, is the walk's
            // placeholder of what is inside them, which it searches as no
            // value (`lower_expression`, `unwalked_placeholder`): the rule's
            // error at a cast of a generic value is that value's (I-514).
            // (Where none is, the walk's value is what is inside, as the
            // walk steps to it: searched from there, each step once.)
            if value {
                let (inner, reported) = self.step_to_value(next)?;
                if reported {
                    pending.push((inner, false));
                    continue;
                }
                if inner != next {
                    pending.push((inner, true));
                    continue;
                }
            }
            let refusals = self.refusal_mark();
            let refusal = match next.kind(ast) {
                SyntaxKind::NumericLiteral
                | SyntaxKind::StringLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::BigIntLiteral
                | SyntaxKind::RegularExpressionLiteral
                | SyntaxKind::Identifier => None,
                // A private name that is no brand check's, and an `import`
                // that is no call's (`import<T>`): the pin's error at each
                // (TS1451, TS1326), as the walk refuses them.
                SyntaxKind::PrivateIdentifier => {
                    self.report_once(next, |lowerer| lowerer.refuse_kind(next))?;
                    None
                }
                SyntaxKind::ImportKeyword => {
                    let around = next.parent(ast);
                    self.report_once(next, |lowerer| lowerer.refuse_kind(around))?;
                    None
                }
                // `this`, which the walk refuses outside a class's member
                // (`receivers`).
                SyntaxKind::ThisKeyword => {
                    self.report_this(next)?;
                    None
                }
                // `super`, which the walk lowers in a derived class's
                // member (`inheritance`); anywhere else the pin's error is
                // at it (TS2335, TS2660, TS17011: I-321).
                SyntaxKind::SuperKeyword => None,
                SyntaxKind::PrefixUnaryExpression => match next.operator(ast) {
                    SyntaxKind::MinusToken
                    | SyntaxKind::PlusToken
                    | SyntaxKind::TildeToken
                    | SyntaxKind::ExclamationToken => {
                        pending.push((next.operand(ast), true));
                        None
                    }
                    _ => self.update_operand(next, &mut pending)?,
                },
                SyntaxKind::PostfixUnaryExpression => self.update_operand(next, &mut pending)?,
                SyntaxKind::TemplateExpression => {
                    for span in next.template_spans(ast).nodes(ast).iter().rev() {
                        pending.push((span.expression(ast), true));
                    }
                    None
                }
                SyntaxKind::TypeOfExpression | SyntaxKind::VoidExpression => {
                    pending.push((next.expression(ast), true));
                    None
                }
                // A `delete` (`deletes`): its operand's receiver and key,
                // each lowered as a value; any other operand is the pin's
                // TS2703, searched as a value.
                SyntaxKind::DeleteExpression => {
                    let operand = skip_parentheses(ast, next.expression(ast));
                    // (In an optional chain too, INT-062.)
                    match operand.kind(ast) {
                        SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::ElementAccessExpression => {
                            self.member_target_operands(operand, &mut pending);
                        }
                        _ => pending.push((operand, true)),
                    }
                    None
                }
                SyntaxKind::BinaryExpression => self.binary_operands(next, &mut pending)?,
                SyntaxKind::ConditionalExpression => {
                    pending.push((next.when_false(ast), true));
                    pending.push((next.when_true(ast), true));
                    pending.push((next.condition(ast), true));
                    None
                }
                // (A callee under `!` is searched as the callee it is:
                // `o.m!(…)` calls the method, which no read lowers; so is
                // one under an instantiation expression, I-360.)
                SyntaxKind::NonNullExpression | SyntaxKind::ExpressionWithTypeArguments => {
                    pending.push((next.expression(ast), value));
                    None
                }
                SyntaxKind::PropertyAccessExpression => {
                    pending.push((next.expression(ast), false));
                    None
                }
                // (A step of an optional chain is searched as the access it
                // is, INT-062.)
                // (A static's class is named, with no value: `classes`; so
                // is a namespace's object, `Math[k]`, whose member the walk
                // reads by its declaration: INT-080's review, round 1; and
                // `super` is no value, INT-158.)
                SyntaxKind::ElementAccessExpression => {
                    pending.push((next.argument_expression(ast), true));
                    let receiver = next.expression(ast);
                    let namespace = self
                        .expression_facts(skip_parentheses(ast, receiver))
                        .and_then(|facts| facts.symbol)
                        .is_some_and(|symbol| self.is_namespace_object(symbol));
                    let value = receiver.kind(ast) != SyntaxKind::SuperKeyword
                        && !self.names_class_searched(receiver)
                        && !namespace;
                    pending.push((receiver, value));
                    None
                }
                SyntaxKind::ObjectLiteralExpression => {
                    self.object_literal_operands(next, &mut pending)?;
                    None
                }
                SyntaxKind::ArrayLiteralExpression => {
                    for element in next.elements(ast).iter().rev() {
                        match element.kind(ast) {
                            SyntaxKind::SpreadElement => {
                                pending.push((element.expression(ast), true));
                            }
                            SyntaxKind::OmittedExpression => {
                                self.report_unlowered(element, "a hole in an array literal")?;
                            }
                            _ => pending.push((element, true)),
                        }
                    }
                    None
                }
                // (An optional call, and a call in an optional chain, too,
                // INT-062: its callee is searched as a callee is.)
                SyntaxKind::CallExpression => {
                    self.argument_operands(next, &mut pending)?;
                    pending.push((next.expression(ast), false));
                    None
                }
                SyntaxKind::NewExpression => {
                    self.argument_operands(next, &mut pending)?;
                    pending.push((next.expression(ast), false));
                    None
                }
                // A closure an error is in, or of a function left out
                // (`closures`): its header and its body. Under a use rooted
                // at a refused alias, where the search walks, it is walked as
                // the fixed program walks it (an error in its body covers
                // the statement it is in; one in its header is walked past,
                // D-617 (4): I-534), as a value or as the callee it is
                // called as (not as an argument of a call that matched no
                // signature, whose candidate typed it, `argument_operands`;
                // nor under an error's placeholder, whose closures' types
                // the error may make, I-533); then searched for its syntax.
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                    if self.search_walks
                        && self.rooted_search.searching
                        && (value || is_called(ast, written)) =>
                {
                    // (Not one walked already: walked whole or past its
                    // header's stop, `walked_bodies`, or one whose walk
                    // stopped at a rooted use, on its way: each level of
                    // closures nested so would walk the rest again.)
                    if !self.walked_bodies.contains(&next)
                        && !self.rooted_search.is_through(next)
                        && self.unlowered_reported.insert(next)
                    {
                        let mark = self.kept_mark();
                        let lowered = self.lower_expression(next);
                        self.discard_since(mark);
                        if let Err(Stop::Failed(failure)) = lowered {
                            return Err(Stop::Failed(failure));
                        }
                    }
                    self.report_unlowered_in_closure(next)?;
                    None
                }
                SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration => {
                    self.report_unlowered_in_closure(next)?;
                    None
                }
                // A cast and a `satisfies` are of their operand (`casts`);
                // a cast of a generic function value its operand's
                // conversion (`generic_values`, INT-048), and one that does
                // not fit is refused for its facts, which the error covers.
                // A callee's cast that the call steps through to its member
                // (a `satisfies`, a cast to its operand's own type or to a
                // type its member's is assignable to, `lower_call`, I-340)
                // is searched as the callee it is.
                SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => {
                    let callee = !value
                        && (self.transparent_operand(next).is_some()
                            || self.identical_cast_member(next).is_some()
                            || self.cast_call_view(next).is_some());
                    pending.push((next.expression(ast), !callee));
                    None
                }
                // A tagged template is a call of its tag (`templates`):
                // its substitutions are its arguments, its tag the callee.
                // (One in an optional chain is the pin's TS1358.)
                SyntaxKind::TaggedTemplateExpression => {
                    if !self.is_in_optional_chain(next) {
                        self.argument_operands(next, &mut pending)?;
                        pending.push((next.tag(ast), false));
                    } else if self.unlowered_reported.insert(next)
                        && let Some(Stop::Failed(failure)) =
                            self.stop_of_tagged_template_chain(next)?
                    {
                        return Err(Stop::Failed(failure));
                    }
                    None
                }
                // As the walk refuses it (row `nested-classes`).
                SyntaxKind::ClassExpression => Some("a class expression".to_string()),
                // As the walk refuses it, for its facts: an error at it (the
                // pin's TS17013, row `new-target-function`'s) covers it.
                SyntaxKind::MetaProperty if next.keyword_token(ast) == SyntaxKind::NewKeyword => {
                    self.report_once(next, |lowerer| lowerer.refuse(next, "`new.target`"))?;
                    None
                }
                // `import.meta`, with its owner's note (CD-019).
                SyntaxKind::MetaProperty => {
                    self.report_once(next, |lowerer| lowerer.refuse_import_meta(next))?;
                    None
                }
                kind => Some(super::kind_phrase(kind)),
            };
            if let Some(construct) = refusal {
                self.report_unlowered(next, &construct)?;
            }
            // (What a closure's block holds is refused statement by
            // statement, and the closure lowered past it.)
            let of_block = crate::ast::is_function_like(ast, next)
                && present(next.body(ast)).is_some_and(|body| body.kind(ast) == SyntaxKind::Block);
            if self.refusal_mark() > refusals && !of_block {
                self.rooted_search.refused_under.insert(next);
                if gone_through.last().is_none_or(|last| last.node != next) {
                    self.note_refused_operand(next, false, &mut gone_through, &mut pending)?;
                }
            }
        }
        Ok(())
    }

    /// Whether an error is in the value `written`: of an object literal's
    /// method, not at its name, which a later member writes again (TS2783,
    /// TS2300, I-543); of a closure, not at a parameter's name (TS7006), which
    /// the walk goes past to its body (D-617 (4), I-2307); of an array or an
    /// object literal, not where its type is refused for a part of its own
    /// (`[s, nope]` of an `f([s, nope])`), which the walk stops at first.
    fn is_error_in_value(&mut self, written: Node) -> Step<bool> {
        let span = self.span(written)?;
        if !self.covering().is_within(span) {
            return Ok(false);
        }
        let ast = self.ast;
        let value = skip_parentheses(ast, written);
        let names: Vec<Node> = match value.kind(ast) {
            SyntaxKind::MethodDeclaration => vec![value.name(ast)],
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => value
                .parameters(ast)
                .iter()
                .map(|parameter| parameter.name(ast))
                .collect(),
            SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression => {
                // (One at its parentheses is about the whole of it: `([s]) &&
                // f(1)`, always truthy.)
                let mut around = written;
                while around != value {
                    if self.covering().is_at(self.span(around)?) {
                        return Ok(true);
                    }
                    around = around.expression(ast);
                }
                return Ok(!self.is_refused_literal(value)?);
            }
            _ => return Ok(true),
        };
        let mut holes = Vec::with_capacity(names.len());
        for name in names {
            holes.push(self.span(name)?);
        }
        Ok(self.covering().is_within_outside(span, &holes, false))
    }

    /// Whether the array or object literal `literal`, which an error is in, has
    /// a type of no lowering whose refusal no error covers.
    fn is_refused_literal(&mut self, literal: Node) -> Step<bool> {
        let Some(ty) = self.expression_facts(literal).map(|facts| facts.ty) else {
            return Ok(false);
        };
        if self.unlowered_reported.contains(&literal) || !self.is_mixed_node(literal)? {
            return Ok(false);
        }
        // (The error type lowers as the contract's `Error`.)
        let of_error = super::covering::holds_error_type(self.checker, ty) == Some(true);
        match self.lowers(ty) {
            Ok(true) if !of_error => Ok(false),
            Ok(_) => Ok(!self.covers_type_refusal(literal, ty)?),
            Err(limit) => {
                let span = self.span(literal)?;
                Err(Stop::Failed(limit.into_failure(Some(span))))
            }
        }
    }

    /// The arguments of the call or `new` `node`, pushed on `pending` in
    /// reverse, each walked as a value, but a closure that is an argument
    /// of a call that matched no signature: the checker typed its body by
    /// the candidate it picked for the failure (its parameters have no
    /// settled types), so it is searched for its syntax alone. (A call of
    /// a callee the checker could not resolve has no signature to fail:
    /// its arguments are checked as written.)
    fn argument_operands(&mut self, node: Node, pending: &mut Vec<(Node, bool)>) -> Step<()> {
        let ast = self.ast;
        let failed =
            !self.is_error_typed(self.callee_of(node)) && self.matched_no_signature(node)?;
        // (A tagged template's template object has no operand.)
        let arguments = self.call_arguments(node);
        pending.extend(
            arguments
                .iter()
                .rev()
                .filter_map(|argument| argument.written())
                .map(|argument| {
                    // A spread's source is walked as a value (`spreads`).
                    let argument = if argument.kind(ast) == SyntaxKind::SpreadElement {
                        argument.expression(ast)
                    } else {
                        argument
                    };
                    let closure = crate::ast::is_function_expression_or_arrow_function(
                        ast,
                        skip_parentheses(ast, argument),
                    );
                    (argument, !(failed && closure))
                }),
        );
        Ok(())
    }

    /// The operands of the object literal `node` that the walk would lower
    /// (`literals`), pushed on `pending` in reverse: each property's value,
    /// a computed key before its value, a spread's source; or, where
    /// it holds a member of a kind no literal of the lowering holds, the
    /// first reported alone.
    fn object_literal_operands(&mut self, node: Node, pending: &mut Vec<(Node, bool)>) -> Step<()> {
        let ast = self.ast;
        // (The fixed program finds the literal's members before it lowers
        // one, and stops at the first of a form it has none of, I-549: past
        // an error too, `{ set a(v) {}, get a() { return f(1); } }`, I-551.)
        for member in node.properties(ast).iter() {
            if self.is_prototype_property(member) {
                self.report_once(member, |lowerer| lowerer.refuse_prototype_property(member))?;
                // (One the profile reports is no part of the fixed program.)
                if self.is_reported_at_node(member.name(ast))? {
                    continue;
                }
                return Ok(());
            }
            if !matches!(
                member.kind(ast),
                SyntaxKind::PropertyAssignment
                    | SyntaxKind::ShorthandPropertyAssignment
                    | SyntaxKind::SpreadAssignment
                    | SyntaxKind::MethodDeclaration
            ) {
                return self.report_unlowered(member, &super::kind_phrase(member.kind(ast)));
            }
        }
        for member in node.properties(ast).iter().rev() {
            match member.kind(ast) {
                SyntaxKind::PropertyAssignment if self.is_prototype_property(member) => {}
                SyntaxKind::PropertyAssignment => {
                    pending.push((member.initializer(ast), true));
                    let name = member.name(ast);
                    if name.kind(ast) == SyntaxKind::ComputedPropertyName {
                        pending.push((name.expression(ast), true));
                    }
                }
                SyntaxKind::ShorthandPropertyAssignment
                    if member.object_assignment_initializer(ast).is_nil() =>
                {
                    pending.push((member.name(ast), true));
                }
                // With a default (`{ a = 1 }`) it is refused for its facts,
                // which the pin's TS1312 at it covers.
                SyntaxKind::ShorthandPropertyAssignment => {}
                SyntaxKind::SpreadAssignment => pending.push((member.expression(ast), true)),
                // A method is a closure (`closures`), its computed key
                // before it.
                SyntaxKind::MethodDeclaration => {
                    pending.push((member, true));
                    let name = member.name(ast);
                    if name.kind(ast) == SyntaxKind::ComputedPropertyName {
                        pending.push((name.expression(ast), true));
                    }
                }
                // (A form of none, refused above.)
                _ => {}
            }
        }
        Ok(())
    }

    /// Notes that the operand `operand` of the innermost of the nodes
    /// gone through, `gone_through`, is refused for a reason of its own:
    /// that node is so too, and where the walk lowers its operands in turn
    /// those left of it in `pending` are not searched, as the fixed program
    /// stops at the first ([`lowers_each_operand`], I-549). One an error is
    /// in is a placeholder the walk goes past, but where the walk stopped in
    /// it at one of none (`stopped`).
    fn note_refused_operand(
        &mut self,
        operand: Node,
        stopped: bool,
        gone_through: &mut [GoneThrough],
        pending: &mut Vec<(Node, bool)>,
    ) -> Step<()> {
        let ast = self.ast;
        self.rooted_search.refused_under.insert(operand);
        let mut parent = operand.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            parent = parent.parent(ast);
        }
        self.rooted_search.refused_under.insert(parent);
        if let Some(around) = gone_through.last_mut() {
            self.rooted_search.refused_under.insert(around.node);
            if !stopped && self.is_error_in_operand(operand, around.node)? {
                return Ok(());
            }
            around.stopped = true;
            if !lowers_each_operand(ast, around.node) {
                pending.truncate(around.depth);
            }
        }
        Ok(())
    }

    /// Whether an error is in the operand of `around` that `node` is, or is
    /// inside. Each parent on the way is charged to the walks' budget, asked
    /// only where an error is in `around`; past the budget, one is.
    fn is_error_in_operand(&mut self, node: Node, around: Node) -> Step<bool> {
        if !self.covering().is_within(self.span(around)?) {
            return Ok(false);
        }
        let ast = self.ast;
        let mut operand = node;
        while operand.parent(ast).is_some() && operand.parent(ast) != around {
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return Ok(true);
            }
            operand = operand.parent(ast);
        }
        Ok(self.covering().is_within(self.span(operand)?))
    }

    /// Reports `construct` at `node`, which no walk reaches, as its
    /// refusal for syntax, once.
    pub(super) fn report_unlowered(&mut self, node: Node, construct: &str) -> Step<()> {
        self.report_once(node, |lowerer| lowerer.refuse_syntax(node, construct))
    }

    /// Reports the refusal `refuse` makes of `node`, which no walk reaches,
    /// once: a failure stops the search, a refusal or a cover goes on.
    pub(super) fn report_once(
        &mut self,
        node: Node,
        refuse: impl FnOnce(&mut Self) -> Stop,
    ) -> Step<()> {
        if self.unlowered_reported.insert(node) {
            match refuse(self) {
                Stop::Failed(failure) => return Err(Stop::Failed(failure)),
                Stop::Refused | Stop::Covered => {}
            }
        }
        Ok(())
    }

    /// The operands of the binary expression `node` that the walk would
    /// lower ([`Self::lower_expression`], [`Self::lower_binary`]), pushed
    /// on `pending`: the left one alone of an `&&`, `||` or `??` whose
    /// value it surely is (`sole_left_operand`), the
    /// operand of a `typeof` compared with a tag, an assignment's target
    /// that is a name (read by a compound one) and its value; or the
    /// phrase of an operator it does not take (the refusal of a pattern
    /// target reported at the target).
    fn binary_operands(
        &mut self,
        node: Node,
        pending: &mut Vec<(Node, bool)>,
    ) -> Step<Option<String>> {
        let ast = self.ast;
        if let Some(left) = self.sole_left_operand(node) {
            pending.push((left, true));
            return Ok(None);
        }
        if let Some(comparison) = self.typeof_comparison(node) {
            pending.push((comparison.operand, true));
            return Ok(None);
        }
        let token = node.operator_token(ast).kind(ast);
        if super::assignments::is_assignment(token) {
            let target = node.left(ast);
            match super::assignments::target_form(ast, target) {
                super::assignments::TargetForm::Name => {
                    pending.push((node.right(ast), true));
                    pending.push((target, token != SyntaxKind::EqualsToken));
                    return Ok(None);
                }
                // A property's or an element's write (`member_writes`):
                // its receiver and key, held as values, then its value.
                super::assignments::TargetForm::Member => {
                    pending.push((node.right(ast), true));
                    self.member_target_operands(
                        super::assignments::written_reference(ast, target),
                        pending,
                    );
                    return Ok(None);
                }
                // A pattern's targets' operands and defaults
                // (`assignment_patterns`) and its value, each searched
                // (refusals are reported by their spans).
                super::assignments::TargetForm::Pattern => {
                    pending.push((node.right(ast), true));
                    let elements = super::patterns::pattern_elements(ast, target)
                        .into_iter()
                        .flatten()
                        .collect();
                    let operands = self.pattern_operands(elements)?;
                    pending.extend(operands.into_iter().rev().map(|operand| (operand, true)));
                    return Ok(None);
                }
                super::assignments::TargetForm::Other => {
                    self.report_unlowered_target(target)?;
                    return Ok(None);
                }
            }
        }
        // `instanceof` (`classes`): its value, and its class, which is
        // named, searched as a callee is.
        if token == SyntaxKind::InstanceOfKeyword {
            pending.push((node.right(ast), false));
            pending.push((node.left(ast), true));
            return Ok(None);
        }
        if !matches!(
            token,
            SyntaxKind::QuestionQuestionToken | SyntaxKind::InKeyword | SyntaxKind::CommaToken
        ) && binary_op(token).is_none()
        {
            return Ok(Some(format!("the operator `{}`", token_to_string(token))));
        }
        pending.push((node.right(ast), true));
        // (The private name of a brand check, `#x in o`, is no value.)
        if node.left(ast).kind(ast) != SyntaxKind::PrivateIdentifier {
            pending.push((node.left(ast), true));
        }
        Ok(None)
    }

    /// The operand of the update `node` (`++x`, `x--`) that the walk would
    /// lower, pushed on `pending`: a name, which it reads and writes; a
    /// property or an element, whose receiver and key it holds
    /// (`member_writes`); the refusal of another target reported at it.
    fn update_operand(
        &mut self,
        node: Node,
        pending: &mut Vec<(Node, bool)>,
    ) -> Step<Option<String>> {
        let ast = self.ast;
        let operand = node.operand(ast);
        match super::assignments::target_form(ast, operand) {
            super::assignments::TargetForm::Name => {
                pending.push((operand, true));
                Ok(None)
            }
            super::assignments::TargetForm::Member => {
                self.member_target_operands(
                    super::assignments::written_reference(ast, operand),
                    pending,
                );
                Ok(None)
            }
            // (An update of a pattern is the pin's error, TS2357.)
            super::assignments::TargetForm::Pattern | super::assignments::TargetForm::Other => {
                self.report_unlowered_target(operand)?;
                Ok(None)
            }
        }
    }

    /// The operands of the written property or element `target` that a
    /// write of it lowers first (`member_writes`), pushed on `pending`
    /// (the receiver on top): its receiver and its key, each walked as a
    /// value, as the write holds them.
    pub(super) fn member_target_operands(&mut self, target: Node, pending: &mut Vec<(Node, bool)>) {
        let ast = self.ast;
        if target.kind(ast) == SyntaxKind::ElementAccessExpression {
            pending.push((target.argument_expression(ast), true));
        }
        // (A static's class is named, with no value: `classes`; a
        // package's class by its import too.)
        let receiver = target.expression(ast);
        let value = !self.names_class_searched(receiver);
        pending.push((receiver, value));
    }

    /// Whether the expression `node` is what the checker typed through
    /// its error recovery, in a program with an error (INT-026): an
    /// expression it gave its error type (an unresolved name or member, a
    /// call of an unresolved callee, what it typed from them), one an
    /// error is reported at (an argument or a value the checker rejected,
    /// an operand of the wrong type), or a call that matched no signature.
    pub(super) fn is_erroneous(&self, node: Node) -> Step<bool> {
        if !self.covering().has_errors() {
            return Ok(false);
        }
        // (Of the error type with no error of its root reported, an object
        // rest target's, no error's: `covering`'s recovered expressions,
        // I-524.)
        if (self.is_error_typed(node) && self.covering().is_recovered(self.span(node)?))
            || self.is_reported_at(node)?
        {
            return Ok(true);
        }
        if matches!(
            node.kind(self.ast),
            SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression
        ) {
            return self.matched_no_signature(node);
        }
        Ok(false)
    }

    /// The refusal of the cast `node` for the type it writes, where the
    /// pin rejects the cast for its conversion alone (TS2352 at it, no
    /// other error) and the type has no lowering: the cast is of its
    /// written type whatever the conversion is, which stays refused once
    /// the conversion is fixed (`"a" as unknown as symbol`, I-524). `None`
    /// for any other node, or a type that lowers (the cast a placeholder).
    fn refuse_rejected_cast_type(&mut self, node: Node) -> Step<Option<Stop>> {
        if !matches!(
            node.kind(self.ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        ) {
            return Ok(None);
        }
        let span = self.span(node)?;
        if !self.covering().is_at(span)
            || self.covering().is_other_than_conversion_at(span)
            || self.is_error_typed(node)
        {
            return Ok(None);
        }
        let Some(ty) = self.expression_facts(node).map(|facts| facts.ty) else {
            return Ok(None);
        };
        match self.lowers(ty) {
            Ok(false) => Ok(Some(self.refuse_type(node, ty))),
            Ok(true) => Ok(None),
            // (A type past the contract's limits fails at the cast, as its
            // lowering does.)
            Err(limit) => Err(Stop::Failed(limit.into_failure(Some(span)))),
        }
    }

    /// The refusal of the expression `node` that the checker typed with its
    /// error type for no error reported (`covering`'s expressions of no
    /// root: an object rest target's read, `({ ...v } = o)`, which
    /// `getAssignedType` has no case for, or a member of one), in a program
    /// with errors: TypeScript's `any`, refused as in a program of none
    /// (row `any-ban`), where the error type is otherwise the contract's
    /// `Error` (I-524). A name not found is lowered as in a program of
    /// none, where it is refused as a reference (I-532). `None` for any
    /// other node.
    fn refuse_silent_error_read(&mut self, node: Node) -> Step<Option<Stop>> {
        if !self.covering().has_errors() || !self.is_error_typed(node) {
            return Ok(None);
        }
        let unknown = node.kind(self.ast) == SyntaxKind::Identifier
            && self
                .expression_facts(node)
                .and_then(|facts| facts.symbol)
                .is_some_and(|symbol| symbol == self.checker.unknown_symbol);
        let span = self.span(node)?;
        if unknown || self.covering().is_recovered(span) {
            return Ok(None);
        }
        let any = self.checker.any_type;
        Ok(Some(self.refuse_type(node, any)))
    }

    /// Whether the checker typed `node` with its error type.
    fn is_error_typed(&self, node: Node) -> bool {
        self.expression_facts(node)
            .is_some_and(|facts| self.checker.is_error_type(facts.ty))
    }

    /// Whether the call `node` matched no signature: the pin reports the
    /// failure of its resolution at the call (`getErrorNodeForCallNode`:
    /// the callee, or a member callee's name, where an argument is left
    /// out or no overload matches; TS2554, TS2769, TS2349), or at an
    /// argument it rejects (TS2345, or the one argument too many of
    /// TS2554). An error at an argument or a callee the checker typed with
    /// its error type is that expression's own, and the call matched (the
    /// error type is assignable to anything); so is one of a code the
    /// argument's own check reports (a grammar error, I-251). The pin types such a call by
    /// a candidate it picks for the failure
    /// (`getCandidateForOverloadFailure`); also at its type arguments. (Arguments too many, which the
    /// pin reports across them, are a call of another arity: the
    /// lowering's own arity checks refuse it, and the error covers that.)
    fn matched_no_signature(&self, node: Node) -> Step<bool> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, self.callee_of(node));
        let at_callee = if callee.kind(ast) == SyntaxKind::PropertyAccessExpression {
            self.is_reported_at(callee.name(ast))?
        } else {
            false
        };
        // (A callee the checker typed with its error type makes the call
        // one of that type too, `resolveErrorCall`: a placeholder before.)
        if at_callee || self.is_reported_at(callee)? {
            return Ok(true);
        }
        // (A tagged template's template object, which the pin rejects at
        // the template: TS2345.)
        let arguments = self.call_arguments(node);
        for argument in &arguments {
            // (The pin reports it at what the argument's parentheses and
            // `satisfies` hold: `getEffectiveCheckNode`.)
            let at = crate::ast::skip_outer_expressions(
                ast,
                argument.node(),
                OuterExpressionKinds::OEK_PARENTHESES | OuterExpressionKinds::OEK_SATISFIES,
            );
            if self.is_elaborable_at(at)? && !self.is_error_typed(at) {
                return Ok(true);
            }
        }
        // A failure the pin elaborates into an argument (`elaborateError`)
        // is reported within it, not at it. Where the call has a closure
        // argument, which the pin types again by the candidate it picks for
        // the failure (a record of another check than the call's, I-212),
        // or infers its type arguments, which the pin infers again from
        // arguments it checks again for the candidate (an object literal's
        // record of another check than the call's, I-519), such an error
        // makes the call one that matched no signature, its closures
        // searched for their syntax alone: fail-safe, any error within an
        // argument that is not of an expression of the error type nor of
        // a code only the argument's own check reports (D-343, I-251:
        // TS1117, TS18004, TS2352).
        let rechecked = arguments.iter().any(|argument| {
            argument.written().is_some_and(|written| {
                crate::ast::is_function_expression_or_arrow_function(
                    ast,
                    skip_parentheses(ast, written),
                )
            })
        }) || super::covering::infers_type_arguments(ast, self.checker, node);
        if rechecked {
            for argument in &arguments {
                if let Some(written) = argument.written()
                    && self.is_elaborated_into(written)?
                {
                    return Ok(true);
                }
            }
        }
        // Type arguments of another count, reported across them (TS2558),
        // or one that does not satisfy its bound (TS2344).
        let type_arguments = node.type_arguments(ast);
        if let (Some(first), Some(last)) =
            (type_arguments.iter().next(), type_arguments.iter().last())
        {
            let start = self.token_start(first);
            let span = self.span_of_range(first, start, last.end(ast))?;
            if self.covering().is_within(span) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether an error is reported within the argument `argument` where
    /// the pin may elaborate a failed argument into it (`elaborateError`:
    /// a literal's property name, an element, a literal itself, a
    /// conditional's branch, an arrow function's result): fail-safe, at
    /// any node of the argument the checker did not type with its error
    /// type (an unresolved name is an error of its own), of a code no
    /// argument's own check reports ([`Self::is_elaborable_at`]), but in a call or
    /// `new` it holds, whose errors are its own. The walk enters only the
    /// nodes an error lies within, each once.
    fn is_elaborated_into(&self, argument: Node) -> Step<bool> {
        let ast = self.ast;
        let mut pending = vec![argument];
        while let Some(part) = pending.pop() {
            if !self.covering().is_within(self.span(part)?) {
                continue;
            }
            if self.is_elaborable_at(part)? && !self.is_error_typed(part) {
                return Ok(true);
            }
            let nested_call = part != argument
                && matches!(
                    part.kind(ast),
                    SyntaxKind::CallExpression
                        | SyntaxKind::NewExpression
                        | SyntaxKind::TaggedTemplateExpression
                );
            if nested_call {
                continue;
            }
            part.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Ok(false)
    }

    /// Whether an error is reported at exactly `node` of a code no
    /// argument's own check reports (`covering`'s `is_own_error_code`: a
    /// grammar error, a shorthand of no value, a cast's conversion), which
    /// may be the pin's report of a failed argument (I-251).
    fn is_elaborable_at(&self, node: Node) -> Step<bool> {
        Ok(self.covering().has_errors() && self.covering().is_elaborable_at(self.span(node)?))
    }

    /// Whether an error is reported at exactly `node`.
    pub(super) fn is_reported_at(&self, node: Node) -> Step<bool> {
        Ok(self.covering().has_errors() && self.covering().is_at(self.span(node)?))
    }

    /// Whether an error is reported at `node` or a parenthesized
    /// expression inside it, down to the first that is none.
    fn is_reported_at_parentheses(&self, mut node: Node) -> Step<bool> {
        if !self.covering().has_errors() {
            return Ok(false);
        }
        while node.kind(self.ast) == SyntaxKind::ParenthesizedExpression {
            if self.is_reported_at(node)? {
                return Ok(true);
            }
            node = node.expression(self.ast);
        }
        Ok(false)
    }

    pub(super) fn lower_expression_kind(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let ast = self.ast;
        let span = self.span(node)?;
        // A use of a `this` in a branch no value reaches that no
        // candidate's view types: its checked view (`receivers`, I-449,
        // I-471). (`this` itself is `lower_this`'s.)
        if let Some(super::receivers::UnreachedThis::Checked { this, part, place }) =
            self.unreached_this.get(&node).copied()
            && node.kind(ast) != SyntaxKind::ThisKeyword
        {
            let (kind, ty) = self.lower_unreached_checked(node, this, part, place)?;
            let id = self.push_expr(kind, span, ty.clone())?;
            return Ok((id, ty));
        }
        let (kind, ty) = match node.kind(ast) {
            SyntaxKind::NumericLiteral => {
                let value = self.number_value(node)?;
                (TypedExprKind::Number(value), self.recorded_type(node)?)
            }
            SyntaxKind::StringLiteral => {
                let value = literal_text(node.text(ast));
                (TypedExprKind::String(value), self.recorded_type(node)?)
            }
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword => {
                let value = node.kind(ast) == SyntaxKind::TrueKeyword;
                (TypedExprKind::Boolean(value), self.recorded_type(node)?)
            }
            SyntaxKind::NullKeyword => (TypedExprKind::Null, self.recorded_type(node)?),
            // A defence: a spread is an element of the array literal or of
            // the arguments it is in, which bind it (`literals`,
            // `spreads`).
            SyntaxKind::SpreadElement => return Err(self.refuse_kind(node)),
            // `import<T>`, no call: the pin's error at the two (TS1326).
            SyntaxKind::ImportKeyword => return Err(self.refuse_kind(node.parent(ast))),
            // A template without substitutions is its text (INT-020).
            SyntaxKind::NoSubstitutionTemplateLiteral => {
                let value = literal_text(node.text(ast));
                (TypedExprKind::String(value), self.recorded_type(node)?)
            }
            SyntaxKind::BigIntLiteral => {
                let digits = self.bigint_digits(node)?;
                (TypedExprKind::BigInt(digits), self.recorded_type(node)?)
            }
            SyntaxKind::RegularExpressionLiteral => {
                let (source, flags) = regular_expression_parts(node.text(ast));
                (
                    TypedExprKind::Regex { source, flags },
                    self.recorded_type(node)?,
                )
            }
            SyntaxKind::TemplateExpression => self.lower_template(node)?,
            SyntaxKind::TypeOfExpression => self.lower_typeof_value(node)?,
            SyntaxKind::VoidExpression => self.lower_void(node)?,
            SyntaxKind::DeleteExpression => self.lower_delete(node)?,
            SyntaxKind::PostfixUnaryExpression => self.lower_postfix_update(node)?,
            SyntaxKind::Identifier if self.is_undefined(node) => {
                (TypedExprKind::Undefined, self.recorded_type(node)?)
            }
            SyntaxKind::Identifier => self.lower_reference(node)?,
            SyntaxKind::PrefixUnaryExpression => self.lower_prefix_unary(node)?,
            SyntaxKind::BinaryExpression => self.lower_binary(node)?,
            SyntaxKind::ConditionalExpression => self.lower_conditional(node)?,
            // The end of an optional chain (`chains`, INT-062).
            SyntaxKind::NonNullExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
                if self.starts_optional_chain(node) =>
            {
                self.lower_optional_chain(node, super::chains::ChainEnd::Value)?
            }
            SyntaxKind::NonNullExpression => self.lower_non_null(node)?,
            // An instantiation expression read as a value (I-360).
            SyntaxKind::ExpressionWithTypeArguments => self.lower_instantiation_expression(node)?,
            // A member read through `super` and not called (`inheritance`).
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if crate::class_rules::is_super_access(ast, node) =>
            {
                // A base's accessor's property, its getter's call
                // (`inheritance`).
                // (A base's static field read in a static member, the
                // base's property, `inheritance`.)
                match self.super_accessor(node) {
                    None if self.is_absent_super_method(node) => {
                        self.lower_absent_super_method(node)?
                    }
                    None if let Some(name) = self.absent_super_field(node) => {
                        self.lower_absent_super_field(node, name)?
                    }
                    Some(accessor) => self.lower_narrowable_access(node, |lowerer, ty| {
                        lowerer.lower_super_get(node, accessor, ty)
                    })?,
                    None => match self.lower_super_static_read(node)? {
                        Some(read) => read,
                        // (A static of a built-in's constructor read as a
                        // value, `host_statics`.)
                        None if self.is_super_host_static(node) => match node.kind(ast) {
                            SyntaxKind::PropertyAccessExpression => {
                                self.lower_property_access(node)?
                            }
                            _ => self.lower_element_access(node)?,
                        },
                        None => return Err(self.refuse_super_member(node)),
                    },
                }
            }
            // The receiver of a member through `super` that a route other
            // than a read reaches (a write, a pattern's or a loop's
            // target): of a base's field, JavaScript's write of the
            // instance's own property, the instance (`inheritance`); any
            // other refused as its member is.
            SyntaxKind::SuperKeyword
                if crate::class_rules::is_super_access(ast, node.parent(ast))
                    && self.super_write_is_this(node.parent(ast))
                    && let Some(this) = self.super_as_this(node) =>
            {
                this
            }
            SyntaxKind::SuperKeyword
                if crate::class_rules::is_super_access(ast, node.parent(ast)) =>
            {
                // (Of a static of a built-in's constructor, `host_statics`.)
                match self.host_static_receiver(node) {
                    Some(receiver) => self.lower_host_constructor(node, receiver)?,
                    None => return Err(self.refuse_super_member(node.parent(ast))),
                }
            }
            SyntaxKind::CallExpression => self.lower_call(node)?,
            SyntaxKind::NewExpression => self.sharing_arguments(node, Route::New)?,
            SyntaxKind::PropertyAccessExpression => self.lower_property_access(node)?,
            SyntaxKind::ElementAccessExpression => self.lower_element_access(node)?,
            SyntaxKind::ObjectLiteralExpression => self.lower_object_literal(node)?,
            SyntaxKind::ArrayLiteralExpression => self.lower_array_literal(node)?,
            // A closure's side tables are keyed by its expression
            // (`closures`).
            // (An object literal's method is a closure of the literal's,
            // `literals`.)
            SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration => {
                return self.lower_closure_expression(node);
            }
            // A class expression: row `nested-classes`, a Cargo feature
            // EXT-001 proposes the form of (O-68).
            SyntaxKind::ClassExpression => {
                self.class_expressions_walked.insert(node);
                return Err(self.refuse(node, "a class expression"));
            }
            // `this` of a class's member (`classes`); outside a class, which
            // O-60 rejects (`receivers`).
            SyntaxKind::ThisKeyword => self.lower_this(node)?,
            // `new.target` (D-427): of a constructor, the class `new` names,
            // a subclass's where one inherits it (row `class-values`,
            // EXT-001); of a function, `undefined` where TypeScript types
            // the function (row `new-target-function`, whose rule rejects it,
            // O-153, `class_rules`, its error covering this refusal); anywhere
            // else the pin's TS17013, which covers the refusal.
            SyntaxKind::MetaProperty if node.keyword_token(ast) == SyntaxKind::NewKeyword => {
                return Err(self.refuse(node, "`new.target`"));
            }
            // `import.meta`, which has no form in the runtime's typed AST
            // (CD-019, rejected for now, D-358: Submilli has no module URL
            // and the host gives it no property).
            SyntaxKind::MetaProperty => return Err(self.refuse_import_meta(node)),
            // A tagged template is a call of its tag (`templates`).
            SyntaxKind::TaggedTemplateExpression => self.lower_call(node)?,
            // A cast (`casts`, INT-023); of a generic function value, its
            // conversion to the cast's function type (INT-048).
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                return self.lower_cast(node);
            }
            // A defence: `x satisfies T` is its operand, which
            // `lower_expression` steps to (O-67, `casts`).
            SyntaxKind::SatisfiesExpression => return Err(self.refuse_kind(node)),
            _ => return Err(self.refuse_syntax_kind(node)),
        };
        let id = self.push_expr(kind, span, ty.clone())?;
        Ok((id, ty))
    }

    /// The higher-order call `node` instantiates, where `node` is an
    /// instantiation expression of one whose generic result TypeScript
    /// infers from a generic argument (`pipe(id)<number>`, I-360): the
    /// call, lowered at the instance the instantiation fixes
    /// (`higher_order`), is the value in its place. `None` for any other.
    fn instantiated_call(&mut self, node: Node) -> Option<Node> {
        if node.kind(self.ast) != SyntaxKind::ExpressionWithTypeArguments {
            return None;
        }
        let inner = skip_parentheses(self.ast, node.expression(self.ast));
        matches!(self.higher_order_call(inner), Some(FreeCall::At(_))).then_some(inner)
    }

    /// The step `node` of an optional chain, as the plain access it is
    /// (`chains`): its route, at the current level.
    pub(super) fn lower_chain_step(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        match node.kind(self.ast) {
            SyntaxKind::NonNullExpression => self.lower_non_null(node),
            SyntaxKind::CallExpression => self.lower_call(node),
            SyntaxKind::PropertyAccessExpression => self.lower_property_access(node),
            SyntaxKind::ElementAccessExpression => self.lower_element_access(node),
            // A defence: the steps of a chain are of these kinds
            // (`isOptionalChain`).
            _ => Err(self.refuse_kind(node)),
        }
    }

    /// Whether the identifier `node` is the global `undefined`, the
    /// checker's own symbol, which no declaration stands behind: the
    /// value, as `null` is.
    pub(super) fn is_undefined(&self, node: Node) -> bool {
        self.expression_facts(node)
            .and_then(|facts| facts.symbol)
            .is_some_and(|symbol| symbol == self.checker.undefined_symbol)
    }

    /// Whether `symbol`, read at `node`, is a declaration of a module not
    /// lowered yet: one the read's module imports round a circle, whose
    /// error (row `import-cycles`, STC0029) covers the read. Asked where a
    /// value is read that has no binding yet: what an elided import names
    /// (a constant enum's member) is lowered by its value before that.
    pub(super) fn is_of_circular_import(&self, node: Node, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some()
            && self.modules.is_across_a_reported_cycle(
                crate::ast::get_source_file_of_node(ast, declaration),
                crate::ast::get_source_file_of_node(ast, node),
            )
    }

    /// What the identifier `node` names, when the subset can read it there:
    /// a binding it knows. Whether the checker narrowed the read is the
    /// read's to ask ([`Self::narrowed_to`]).
    pub(super) fn reference(&mut self, node: Node) -> Step<Binding> {
        let facts = self.expression_facts(node);
        let Some(symbol) = facts.and_then(|facts| facts.symbol) else {
            return Err(self.refuse_kind(node));
        };
        if self.is_refused(symbol) {
            // The class whose bodies are walked past its stop, read as a
            // value in them: what the fixed program refuses there
            // (`lower_reference`; `classes`' `PastClass`, INT-110).
            // So is one refused for a covered or rooted stop alone (I-542).
            if self.is_past_class(symbol)
                || (self.rooted_search.is_rooted_type_declaration(symbol)
                    && self
                        .checker
                        .sym(symbol)
                        .flags
                        .intersects(crate::prelude::SymbolFlags::CLASS))
            {
                return Err(self.refuse_class_value(node));
            }
            // Its declaration's error is the root; one refused for a use
            // rooted at a refused alias alone makes this read such a use.
            // (So does the name of a value merged with a type declaration so
            // refused, `interface I { s: S }` beside `const I = 1`, whose
            // value stands, I-551.)
            if self.is_rooted_declaration(symbol)?
                || (self.binding(symbol).is_some()
                    && (self.rooted_search.is_rooted_type_declaration(symbol)
                        || self.is_root_declaration(symbol)))
            {
                let refusals = self.refusal_mark();
                self.rooted_search.note_rooted(node, refusals);
            } else {
                self.rooted_search.note_plain_read(node);
            }
            return Err(super::script::Stop::Refused);
        }
        self.rooted_search.note_hiding_read(symbol, node);
        // A name a `case` clause declares, used outside it (`switches`).
        self.check_clause_scope(node, symbol, (node, None))?;
        let Some(binding) = self.binding(symbol).cloned() else {
            // A variable a closure reads before its declaration is
            // lowered (`closures`).
            if let Some(binding) = self.forward_binding(node, symbol)? {
                return Ok(binding);
            }
            if self.is_of_circular_import(node, symbol) {
                return Err(super::script::Stop::Covered);
            }
            if self.is_declared_by_a_rejected_form(symbol) {
                return Err(self.refused_elsewhere());
            }
            // A name of the global scope (INT-014), or a declaration the
            // subset has no binding for.
            let name = crate::sources::literal_text(node.text(self.ast));
            return Err(self.refuse(node, &format!("the reference to `{name}`")));
        };
        self.note_use_of(node, symbol, &binding)?;
        Ok(binding)
    }

    /// The refusal of the object of the enum `name` read as a value at
    /// `node` (EXT-001 proposes its form, D-214): covered where it is the
    /// receiver of an element access (through parentheses) that row
    /// `enum-forms`' rule reported as a reverse mapping (`feature_rules`,
    /// STC0057), whose error, at the access, is the root.
    pub(super) fn refuse_enum_value(&mut self, node: Node, name: &str) -> Stop {
        match self.is_reported_reverse_mapping_receiver(node) {
            Ok(true) => Stop::Covered,
            Ok(false) => self.refuse(node, &format!("the enum `{name}` as a value")),
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// Whether `node`, a read of `symbol` (an enum's object, through its
    /// import too), is the receiver of a reverse mapping row `enum-forms`'
    /// rule reported, whose error is the root of its refusal.
    pub(super) fn is_reported_enum_receiver(
        &mut self,
        node: Node,
        symbol: SymbolId,
    ) -> Result<bool, submilli_front_end::compiler_error::CompilerFailure> {
        let target = if self
            .checker
            .sym(symbol)
            .flags
            .intersects(crate::prelude::SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        };
        if !self
            .checker
            .sym(target)
            .flags
            .intersects(crate::prelude::SymbolFlags::ENUM)
        {
            return Ok(false);
        }
        self.is_reported_reverse_mapping_receiver(node)
    }

    /// Whether `node` is the receiver, through parentheses, of an element
    /// access an error is reported at: of an enum's object, the reverse
    /// mapping row `enum-forms`' rule reported (`feature_rules`, STC0057).
    fn is_reported_reverse_mapping_receiver(
        &mut self,
        node: Node,
    ) -> Result<bool, submilli_front_end::compiler_error::CompilerFailure> {
        let ast = self.ast;
        let mut inner = node;
        let mut outer = node.parent(ast);
        while outer.kind(ast) == SyntaxKind::ParenthesizedExpression {
            inner = outer;
            outer = outer.parent(ast);
        }
        if outer.kind(ast) != SyntaxKind::ElementAccessExpression || outer.expression(ast) != inner
        {
            return Ok(false);
        }
        self.is_reported_at_node(outer)
    }

    /// What the use `node` of a local tests first, where it is a guarded
    /// local's use that may run before its declaration (`guarded`).
    pub(super) fn use_guard(&self, node: Node) -> Option<super::guarded::GuardTest> {
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        self.guard_at(node, symbol)
    }

    /// A read of a local, a global or a function of the script, or of a
    /// value of the global scope.
    pub(super) fn lower_reference(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        // A name a later `case` clause declares has no binding yet: its use
        // outside the clause is that refusal's (`switches`), not one of the
        // global scope's.
        if let Some(symbol) = self.unbound_symbol(node) {
            self.check_clause_scope(node, symbol, (node, None))?;
            if self.is_arguments_object(symbol) {
                return Err(self.refuse_arguments_object(node));
            }
            // An enum's object (`Object.keys(E)`) has no value in the
            // contract (EXT-001 proposes its form, D-214).
            if self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::ENUM)
            {
                let name = crate::sources::literal_text(node.text(self.ast));
                return Err(self.refuse_enum_value(node, &name));
            }
            // A class read as a value (`const K = C`, `typeof C`): row
            // `class-values`, a Cargo feature EXT-001 proposes the form of
            // (O-64); its uses by name (`new C`, `C.x`, `x instanceof C`)
            // are lowered (`classes`).
            if self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::CLASS)
            {
                if self.is_refused(symbol) {
                    return Err(self.refused_elsewhere());
                }
                return self.lower_class_value(node);
            }
            return self.lower_global_reference(node, symbol);
        }
        let binding = self.reference(node)?;
        let ident = self.ident(node)?;
        // A variable's plain read at its declared type, and the binding
        // it names.
        let (read, declared, root) = match binding {
            Binding::Function(mangled) => {
                let ty = self.recorded_type(node)?;
                // A function whose rest parameter is of a tuple's type is a
                // value of its own rest parameter (INT-044, D-315), as a
                // closure of one is.
                let own = self
                    .expression_facts(node)
                    .and_then(|facts| facts.symbol)
                    .and_then(|symbol| self.tuple_rest_function(symbol));
                let ty = match own {
                    Some(own) => {
                        super::parameters::with_tuple_rest(ty, own.params.clone(), own.optional)
                    }
                    None => ty,
                };
                return Ok((
                    TypedExprKind::FunctionRef {
                        mangled,
                        name: ident,
                    },
                    ty,
                ));
            }
            // A guarded local's read after the test of its flag
            // (`guarded`).
            Binding::Local(ty, scope) if let Some(test) = self.use_guard(node) => {
                let ident = test.slot_ident(ident);
                return self.guarded_value(node, &test, |lowerer| {
                    let read = TypedExprKind::LocalRef {
                        ident: ident.clone(),
                        boxed: false,
                    };
                    let root = BindingId::Local {
                        name: ident.name.clone(),
                        decl_scope: scope,
                    };
                    let narrowed = lowerer.narrowed_to(node)?;
                    lowerer.narrowed_read(node, read, Type::clone(&ty), narrowed, root)
                });
            }
            Binding::Local(ty, scope) => local_read(ident, Type::clone(&ty), scope),
            Binding::Global(mangled, ty) => global_read(ident, mangled, ty),
        };
        // Where the checker narrowed the read, the `Narrowed` around it
        // (`narrowing`).
        let narrowed = self.narrowed_to(node)?;
        self.narrowed_read(node, read, declared, narrowed, root)
    }

    /// The STC0025 error of `import.meta` at `node`, which has no form in
    /// the runtime's typed AST (CD-019, rejected for now, D-358: Submilli
    /// has no module URL and the host gives it no property), with the
    /// repair and the owner EXT-001.
    pub(super) fn refuse_import_meta(&mut self, node: Node) -> Stop {
        let note = "a Submilli module has no URL and the host gives `import.meta` no property, \
                    so the runtime's typed AST has no form for it (the operator's decision on \
                    CD-019, owner EXT-001): remove it, or pass what the module needs as a value"
            .to_string();
        self.refuse_with_note(node, "`import.meta`", note)
    }

    /// The `import.meta` that `node` (a member access's receiver, out of
    /// parentheses) is, where it is one: its members are read off it, so
    /// it is refused as itself.
    pub(super) fn import_meta_receiver(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        (node.kind(ast) == SyntaxKind::MetaProperty
            && node.keyword_token(ast) == SyntaxKind::ImportKeyword)
            .then_some(node)
    }

    /// The symbol the identifier `node` resolved to, when the script
    /// neither binds it nor refused its declaration: a name of the global
    /// scope, or of a declaration the subset has no binding for.
    pub(super) fn unbound_symbol(&self, node: Node) -> Option<SymbolId> {
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        (!self.is_refused(symbol) && self.binding(symbol).is_none() && !self.is_read_ahead(symbol))
            .then_some(symbol)
    }

    /// `-`, `~`, `+` and `!` on a value of any type TypeScript takes
    /// (INT-020): `-` and `~` convert it to a number or a bigint
    /// (JavaScript's ToNumeric), `+` to a number (ToNumber; TypeScript
    /// rejects a bigint, TS2736), and its truth is JavaScript's. `++x` and
    /// `--x` are a write of `x` (`assignments`).
    fn lower_prefix_unary(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let op = match node.operator(ast) {
            SyntaxKind::MinusToken => UnOp::Neg,
            SyntaxKind::PlusToken => UnOp::Pos,
            SyntaxKind::TildeToken => UnOp::BitNot,
            SyntaxKind::ExclamationToken => UnOp::Not,
            _ => return self.lower_prefix_update(node),
        };
        let operand_node = node.operand(ast);
        // `-` and `~` of a value whose bound holds bigints, which TypeScript
        // types `number` (`getUnaryResultType` asks `maybeTypeOfKind` of a
        // type parameter itself): row `generic-arithmetic-kind`, as for the
        // binary operators (I-214).
        if matches!(op, UnOp::Neg | UnOp::BitNot) && self.is_bigint_as_number(node, operand_node) {
            let construct = format!(
                "the operator `{}` on a value of type `{}`",
                token_to_string(node.operator(ast)),
                self.recorded_text(operand_node)
            );
            return Err(self.refuse_generic_arithmetic(node, &construct));
        }
        let (operand, _) = self.lower_expression(operand_node)?;
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::Unary { op, operand }, ty))
    }

    /// Whether the checker typed the operator `node` of the operand
    /// `operand` of no bigint kind while the operand may be a bigint (its
    /// type or its base constraint holds one).
    fn is_bigint_as_number(&mut self, node: Node, operand: Node) -> bool {
        let operand = skip_parentheses(self.ast, operand);
        let (Some(result), Some(operand)) = (
            self.expression_facts(node).map(|facts| facts.ty),
            self.expression_facts(operand).map(|facts| facts.ty),
        ) else {
            return false;
        };
        if self.checker.maybe_type_of_kind(result, TypeFlags::ANY) {
            return false;
        }
        // Of either direction: a bigint where TypeScript says `number`, or a
        // number where it says `bigint` (`-x` of a `bigint | T`, `T extends
        // number`, which `getUnaryResultType` types `bigint`).
        let may_be = |lowerer: &mut Self, kind: TypeFlags| {
            lowerer
                .checker
                .maybe_type_of_kind_considering_base_constraint(operand, kind)
                && !lowerer.checker.maybe_type_of_kind(result, kind)
        };
        may_be(self, TypeFlags::BIG_INT_LIKE) || may_be(self, TypeFlags::NUMBER_LIKE)
    }

    /// `++x` or `--x` (row `prefix-update`): the write of a name
    /// (`assignments`), or of a property or an element (`member_writes`).
    fn lower_prefix_update(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        if !matches!(
            node.operator(ast),
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
        ) {
            // A defence: the parser makes no other prefix operator.
            return Err(self.refuse_syntax_kind(node));
        }
        if super::assignments::is_through_satisfies(ast, node.operand(ast)) {
            return Err(self.refuse_update_through_satisfies(node.operand(ast)));
        }
        if let Some(write) = self.name_write(node) {
            return self.lower_write_value_sequence(write);
        }
        if let Some(write) = self.member_write(node) {
            return self.lower_member_write(write);
        }
        Err(self.refuse_target(node.operand(ast)))
    }

    /// `void x`: `undefined` after the operand (`EffectThen`, upstream's
    /// `infer_void`), of the checker's type of it.
    fn lower_void(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let (effect, _) = self.lower_dropped(node.expression(self.ast))?;
        let span = self.span(node)?;
        let ty = self.recorded_type(node)?;
        self.enter(node)?;
        let result = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined);
        self.leave();
        Ok((
            TypedExprKind::EffectThen {
                effect,
                result: result?,
            },
            ty,
        ))
    }

    /// `a, b`: `b` after `a` (`EffectThen`), of `b`'s type, which is
    /// TypeScript's of the comma (row `comma`, the operator's O-53: no
    /// contract row, CD-007).
    fn lower_comma(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        self.lower_comma_of(node, false)
    }

    /// [`Self::lower_comma`], its right operand's value dropped too where
    /// `dropped` says (the comma's own value is: a statement's, `void`'s).
    fn lower_comma_of(&mut self, node: Node, dropped: bool) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.left(ast);
        let effect = self.sibling_unit(left, |lowerer| lowerer.lower_dropped(left))?;
        let right = node.right(ast);
        let result = self.sibling_unit(right, |lowerer| {
            if dropped {
                lowerer.lower_dropped(right)
            } else {
                lowerer.lower_expression(right)
            }
        })?;
        let (Some((effect, _)), Some((result, ty))) = (effect, result) else {
            return Err(super::script::Stop::Refused);
        };
        Ok((TypedExprKind::EffectThen { effect, result }, ty))
    }

    /// The expression `node`, whose value is dropped (a comma's left
    /// operand, `void`'s operand, a statement's expression): a logical
    /// assignment of an evolving variable in it, in parentheses or as a
    /// comma's operand (`v ??= 1, v ??= 2;`, `void (v ??= 1)`), writes
    /// the slot's value as its statement form does
    /// (`lower_write_statement`, I-481, I-524), held at the slot's
    /// `unknown`; any other is lowered as a value. Bounded as the walk: a comma nests as
    /// the walk enters it.
    pub(super) fn lower_dropped(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let ast = self.ast;
        let inner = skip_parentheses(ast, node);
        if inner.kind(ast) == SyntaxKind::BinaryExpression
            && inner.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
        {
            let span = self.span(inner)?;
            self.enter(inner)?;
            let lowered = self.lower_comma_of(inner, true);
            self.leave();
            let (kind, ty) = lowered?;
            let id = self.push_expr(kind, span, ty.clone())?;
            return Ok((id, ty));
        }
        let write = self
            .name_write(inner)
            .filter(|write| self.is_evolving_logical_write(*write));
        let Some(write) = write else {
            return self.lower_expression(node);
        };
        let span = self.span(inner)?;
        let (kind, ty) = self.lower_dropped_write_sequence(write)?;
        let id = self.push_expr(kind, span, ty.clone())?;
        Ok((id, ty))
    }

    /// The decimal digits of the bigint literal `node`, from the literal
    /// type the checker gave it (a literal of another base is its value's
    /// decimal digits; the contract's `BigInt` has no sign).
    fn bigint_digits(&mut self, node: Node) -> Step<String> {
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        match &self.checker.ty(facts.ty).data {
            TypeData::Literal(literal) => match &literal.value {
                // The checker keeps zero's as no digits.
                Some(LiteralValue::PseudoBigInt(value)) if !value.negative => {
                    Ok(if value.base10_value.is_empty() {
                        "0".to_string()
                    } else {
                        value.base10_value.clone()
                    })
                }
                _ => Err(self.refuse_kind(node)),
            },
            _ => Err(self.refuse_kind(node)),
        }
    }

    /// The type TypeScript reads the operand `node` as, whose expression
    /// has the type `ty` in the tree, for an operator's or a condition's
    /// check: a value that its declaration keeps as a reference to an
    /// alias ([`Self::value_type`]) has the alias's type, an alias's label
    /// is the type it names, and an enum is the primitive its members are
    /// (TypeScript's `number` for a numeric enum, `string` for a string
    /// one). An operator is TypeScript's on what the operand is, not on
    /// how the tree spells it or the back end keeps it.
    pub(super) fn read_type(&mut self, node: Node, ty: Type) -> Step<Type> {
        let ty = match ty {
            Type::AliasRef { .. } => self.recorded_type(node)?,
            // A placeholder (INT-026): the type the checker gave the
            // expression, through its error recovery where it has one (a
            // failed call's candidate), which is what the pin's operator
            // read; where it has no lowering, `Error`. An operator's
            // refusal is then the error's only where the error made it.
            Type::Error => self.recovered_type(node)?,
            other => other,
        };
        Ok(operand_reading(&ty))
    }

    /// The checker's type of the expression `node` lowered without a
    /// refusal of its own: `Error` where it has no lowering.
    fn recovered_type(&mut self, node: Node) -> Step<Type> {
        let node = skip_parentheses(self.ast, node);
        let Some(facts) = self.expression_facts(node) else {
            return Ok(Type::Error);
        };
        match self.lower_type(facts.ty) {
            Ok(Some(ty)) => Ok(ty),
            Ok(None) => Ok(Type::Error),
            Err(exceeded) => {
                let span = self.span(node)?;
                Err(super::script::Stop::Failed(
                    exceeded.into_failure(Some(span)),
                ))
            }
        }
    }

    /// The operators of the subset: arithmetic and bitwise ones on
    /// numbers and on bigints, comparisons on numbers, bigints and
    /// strings, the comma, an assignment of a name used as a value
    /// (`assignments`), and, on values of any type, `===`, `!==`, `&&`,
    /// `||` and `??` (`conditions`; one of the last three whose left operand
    /// is surely its value is that operand, and never reaches here:
    /// [`Self::lower_expression`]). `+` that TypeScript types `string` is a
    /// concatenation (`strings`); `==` and `!=` are `===` and `!==` (row
    /// `loose-eq-as-strict`, PRF-003). `%` is the runtime's remainder,
    /// which differs from JavaScript's at edge values (row
    /// `remainder-operator`, a §12 `runtime` row, D-172).
    fn lower_binary(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let token = node.operator_token(ast).kind(ast);
        if token == SyntaxKind::QuestionQuestionToken {
            return self.lower_nullish_coalesce(node);
        }
        if let Some(comparison) = self.typeof_comparison(node) {
            return self.lower_typeof_comparison(node, comparison);
        }
        if token == SyntaxKind::InKeyword {
            return self.lower_in(node);
        }
        if token == SyntaxKind::InstanceOfKeyword {
            return self.lower_instance_of(node);
        }
        if token == SyntaxKind::CommaToken {
            return self.lower_comma(node);
        }
        if super::assignments::is_assignment(token) {
            return self.lower_assignment_value(node);
        }
        if token == SyntaxKind::PlusToken && self.is_concatenation(node) {
            return self.lower_concatenation(node);
        }
        let Some((op, operands)) = binary_op(token) else {
            // An operator the lowering does not take, whatever its
            // operands: refused for its syntax.
            let construct = format!("the operator `{}`", token_to_string(token));
            return Err(self.refuse_syntax(node, &construct));
        };
        let (left, right) = (node.left(ast), node.right(ast));
        // A relational comparison reads a type parameter's value through
        // its bound too (`t < 2` of a `T extends number`, I-193).
        let relational = matches!(op, BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge);
        // (How deep the right operand of a `||` or `&&` was lowered.)
        let mut reached = 0;
        let ((lhs, left_ty), (rhs, right_ty)) = match operands {
            Operands::Any if relational => (
                self.lower_viewed_operand(left)?,
                self.lower_viewed_operand(right)?,
            ),
            Operands::Numbers => (
                self.lower_viewed_operand(left)?,
                self.lower_viewed_operand(right)?,
            ),
            Operands::Any => {
                let lowered = if op == BinOp::Or {
                    self.lower_fallback_left(node)?
                } else {
                    self.lower_expression(left)?
                };
                let left_ty = self.read_type(left, lowered.1)?;
                let (right, levels) = self.reach(|lowerer| lowerer.lower_expression(right))?;
                reached = levels;
                let right_ty = self.read_type(node.right(ast), right.1)?;
                ((lowered.0, left_ty), (right.0, right_ty))
            }
        };
        let both = |base: &Type| is_operand_of(&left_ty, base) && is_operand_of(&right_ty, base);
        let admitted = match operands {
            // A `+` the checker did not type `string` with a string operand
            // is one beside the pin's silent `never` (an unfinished loop
            // analysis), which types the operator `never`: the operator on
            // the operands TypeScript reads, as on numbers.
            Operands::Numbers => {
                both(&Type::Number)
                    || both(&Type::BigInt)
                    || (op == BinOp::Add && both(&Type::String))
            }
            // A value of any type has a truth; the pin checks that the two
            // sides of an equality, and of a comparison, are comparable (a
            // comparison of any two values TypeScript compares is
            // JavaScript's, which converts them as it compares; INT-020).
            Operands::Any => true,
        };
        let ty = if admitted {
            self.recorded_type(node)?
        } else {
            Type::Error
        };
        // An arithmetic operator TypeScript types `number` of an operand that
        // may hold a bigint (a type parameter's value whose bound holds
        // bigints, `a * b` of a `T extends number | bigint` or of a `T
        // extends bigint`, I-214): no tree is both TypeScript's type and
        // JavaScript's bigint (row `generic-arithmetic-kind`, O-175). Its rule
        // (`operator_rules`, STC0071) rejects it first; this refusal stays
        // as the guard of the tree.
        let bigint_as_number = operands == Operands::Numbers
            && !relational
            && (may_be_bigint(&left_ty) || may_be_bigint(&right_ty))
            && (!admitted || !is_operand_of(&ty, &Type::BigInt))
            && !(op == BinOp::Add && both(&Type::String));
        if bigint_as_number {
            let construct = format!(
                "the operator `{}` on `{}` and `{}`",
                token_to_string(token),
                self.recorded_text(left),
                self.recorded_text(right)
            );
            return Err(self.refuse_generic_arithmetic(node, &construct));
        }
        if !admitted {
            let construct = format!(
                "the operator `{}` on `{}` and `{}`",
                token_to_string(token),
                self.recorded_text(left),
                self.recorded_text(right)
            );
            return Err(self.refuse(node, &construct));
        }
        // A `||` or `&&` of a generic and a plain function, which the
        // checker's union reduces, holds its operands as `?:` and `??` do
        // (INT-050's review, round 8).
        let construct = match op {
            BinOp::Or => "the operator `||`",
            BinOp::And => "the operator `&&`",
            _ => return Ok((TypedExprKind::Binary { op, lhs, rhs }, ty)),
        };
        let right = (rhs, right_ty);
        let (rhs, ty) = self.value_operands(node, lhs, right, reached, ty, construct)?;
        Ok((TypedExprKind::Binary { op, lhs, rhs }, ty))
    }

    /// The STC0025 error at `node`, the arithmetic operator `construct`
    /// that TypeScript types `number` of an operand that may hold a bigint
    /// (I-214), with the note of row `generic-arithmetic-kind`.
    pub(super) fn refuse_generic_arithmetic(&mut self, node: Node, construct: &str) -> Stop {
        let note = "TypeScript types this operator by the kind of a type parameter itself, \
                    which holds no bigint (`number`, or `bigint` beside a bigint member), where \
                    JavaScript gives the value's kind (and throws for one of each): no tree is \
                    both (row `generic-arithmetic-kind`, O-175: rejected in this language \
                    profile, STC0071); read the value at its primitive type first (`const x: \
                    bigint = a`; of a bound that holds both, `const x: number | bigint = a`, \
                    then test `typeof x === \"bigint\"`, which narrows `x` where it does not \
                    narrow a type parameter's value)"
            .to_string();
        self.refuse_with_note(node, construct, note)
    }

    /// An operand `node` of an arithmetic, bitwise or relational operator
    /// or of a concatenation, lowered, with the type the operator reads it
    /// as: a value of a type parameter
    /// (or of a generic intersection whose values are a primitive's) is
    /// viewed through its bound, as TypeScript reads such an operand by
    /// its constraint (`checkBinaryLikeExpression`; I-193, INT-042), and
    /// read as the bound; any other is read as its type.
    pub(super) fn lower_viewed_operand(&mut self, node: Node) -> Step<(ExprId, Type)> {
        // (The checker records the parentheses' type as their operand's,
        // and `lower_receiver` skips them.)
        if let Some(generic) = self.generic_operand(node) {
            // (Read as the bound: `operand_reading` peels the refinement.)
            let (viewed, viewed_ty) = if self.is_union(generic) {
                // A union that holds such a value is viewed through its
                // base constraint, each member through its own (`x * 2` of
                // an `x: number | T`, I-216), a level above the value.
                let receiver = skip_parentheses(self.ast, node);
                self.enter(receiver)?;
                let viewed = self.lower_bound_view(receiver, generic);
                self.leave();
                viewed?
            } else {
                self.lower_receiver(node)?
            };
            // (A value the tree holds as a primitive already, `o.length` of
            // a `Readonly<T>` that `Array.isArray` narrowed, a `T["length"] &
            // number`, is no generic value to view.)
            let held = match &self.expression(viewed)?.kind {
                TypedExprKind::Cast {
                    value, check: None, ..
                } => Some(*value),
                _ => None,
            };
            if let Some(value) = held {
                let ty = self.expression_type(value)?;
                if matches!(
                    ty,
                    Type::Number | Type::String | Type::Boolean | Type::BigInt
                ) {
                    return Ok((value, self.read_type(node, ty)?));
                }
            }
            return Ok((viewed, self.read_type(node, viewed_ty)?));
        }
        let (value, ty) = self.lower_expression(node)?;
        Ok((value, self.read_type(node, ty)?))
    }

    /// The checker's type of `operand` where it is a type parameter's
    /// value, or a generic intersection's whose values are a primitive's,
    /// with a bound that is no type parameter: what an operator reads
    /// through its bound. (A value of no bound has nothing to read: the
    /// pin rejects the operator on it, TS2362, and the lowering refuses it
    /// by the operator.)
    pub(super) fn generic_operand(&mut self, operand: Node) -> Option<crate::prelude::TypeId> {
        let operand = skip_parentheses(self.ast, operand);
        let recorded = self.expression_facts(operand).map(|facts| facts.ty)?;
        // A union that holds such a value (`number | T`, `5 | P[K]`, `T |
        // "x"`; I-216, I-402) is read through its base constraint, the
        // union of its members' (TypeScript's operand check reads it so,
        // `getBaseConstraintOrType`): only where every such member has a
        // bound, which the base constraint would leave out otherwise.
        if let TypeData::Union(union) = &self.checker.ty(recorded).data {
            let members = union.union_or_intersection.types.to_vec();
            let mut generic = false;
            for member in members {
                if self.is_generic_operand_type(member) {
                    if !self.is_bounded(member) {
                        return None;
                    }
                    generic = true;
                }
            }
            return (generic && self.is_bounded(recorded)).then_some(recorded);
        }
        (self.is_generic_operand_type(recorded) && self.is_bounded(recorded)).then_some(recorded)
    }

    /// Whether a value of the checker's type `ty` is one an operator reads
    /// through its bound ([`Self::generic_operand`]): a type parameter's, a
    /// generic intersection's whose values are a primitive's (`T & { b?: 1
    /// }`, `t!` of a `T extends string | undefined`, I-217), or a generic
    /// indexed access's (`this[k] + 10` of a `K extends "x"`, whose
    /// constraint is `number`: I-364).
    fn is_generic_operand_type(&mut self, ty: crate::prelude::TypeId) -> bool {
        self.checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            || self.is_primitive_generic_intersection_type(ty)
            || self.is_bounded_indexed_access(ty)
    }

    /// Whether `ty` has a base constraint that is no type parameter.
    fn is_bounded(&mut self, ty: crate::prelude::TypeId) -> bool {
        let bound = self.checker.get_base_constraint_of_type(ty);
        !bound.is_nil()
            && !self
                .checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
    }

    /// Whether `operand` is of a union an operator reads through its base
    /// constraint ([`Self::generic_operand`]).
    pub(super) fn is_generic_union_operand(&mut self, operand: Node) -> bool {
        self.generic_operand(operand)
            .is_some_and(|generic| self.is_union(generic))
    }

    /// Whether the checker's type `ty` is a union.
    fn is_union(&self, ty: crate::prelude::TypeId) -> bool {
        matches!(self.checker.ty(ty).data, TypeData::Union(_))
    }

    /// `k in o` (INT-030): whether the value `o` has the property the key
    /// `k` names: the key as that property's name (a number by
    /// JavaScript's ToPropertyKey, [`Self::lower_property_key`]), the value
    /// as it is, of the checker's type of the test (`boolean`). (A private
    /// name, `#x in o`, is a class's, refused at its declaration, INT-130.)
    fn lower_in(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.left(ast);
        // A brand check (`#x in o`, `private_names`).
        if left.kind(ast) == SyntaxKind::PrivateIdentifier {
            return self.lower_private_in(node);
        }
        let lhs = self.lower_property_key(left)?;
        // A key the checker typed through its error recovery (a
        // placeholder, INT-026) names no property: its error covers the
        // `in`.
        if self
            .typed_ast
            .try_expr(lhs)
            .is_ok_and(|key| key.ty == Type::Error)
        {
            return Err(super::script::Stop::Covered);
        }
        let (rhs, _) = self.lower_expression(node.right(ast))?;
        let ty = self.recorded_type(node)?;
        Ok((
            TypedExprKind::Binary {
                op: BinOp::In,
                lhs,
                rhs,
            },
            ty,
        ))
    }

    /// The call `node` through the cast of a member `view` (`(C.m as () =>
    /// unknown)()`, I-340): the member's own call, bound by its signature
    /// and of its result (`expression_facts` reads the call so while it is
    /// lowered), a level below the `Cast` of that result to the checker's
    /// type of the call, the cast's signature's result, which TypeScript's
    /// assignability of the member's type to the cast's proves (no
    /// `check`); the member's call itself where the two lower alike.
    /// JavaScript passes every argument: the member's binding takes the
    /// call's arguments as JavaScript binds them where their count is
    /// not the member's (`calls`' `bind_packing`, I-395).
    ///
    /// Out of line, for the stack of a deep nesting of calls, few of which
    /// have a cast's callee.
    #[inline(never)]
    fn lower_cast_viewed_call(
        &mut self,
        node: Node,
        view: super::casts::CastCallView,
    ) -> Step<(TypedExprKind, Type)> {
        // (With the `undefined` of the `?.` the call's dispatch tests, I-612.)
        let target = self.recorded_type(node)?;
        let target = self.chains.with_absence(node, &target);
        let own = self.lower_type_at(view.ret, node)?;
        let own = self.chains.with_absence(node, &own);
        self.cast_calls.insert(node, view);
        if own == target {
            let call = self.lower_call(node);
            self.cast_calls.remove(&node);
            return call;
        }
        let span = self.span(node)?;
        let call = self.below(node, 1, |lowerer| {
            let (kind, ty) = lowerer.lower_call(node)?;
            lowerer.push_expr(kind, span, ty)
        });
        self.cast_calls.remove(&node);
        let call = call?;
        self.externals.cast_calls.insert(call);
        Ok((
            TypedExprKind::Cast {
                value: call,
                target_ty: target.clone(),
                check: None,
            },
            target,
        ))
    }

    /// The cast under the non-null assertion `node` (in parentheses and
    /// under more `!`s too)
    /// where the cast's call is its member's (`casts`' view) and the cast's
    /// type, or the member's own, holds no `null` or `undefined`, so the
    /// assertion holds of the value the call calls; `None` otherwise.
    fn unasserting_cast(&mut self, node: Node) -> Option<Node> {
        let cast = self.cast_under_assertions(node)?;
        let view = self.cast_call_view(cast)?;
        // (Or of a member whose own value holds neither: a method, present,
        // so the assertion holds, `((C.n as F | undefined)!)(1)`.)
        let ty = self.expression_facts(cast)?.ty;
        let own = self.expression_facts(view.operand)?.ty;
        let tested = [ty, own]
            .iter()
            .all(|ty| self.checker.get_non_nullable_type(*ty) != *ty);
        (!tested).then_some(cast)
    }

    /// The cast under the non-null assertion `node`, through every `!` and
    /// parenthesis below it (`(c.n as F)!!`); `None` where none is. Down the
    /// source: bounded by its size.
    fn cast_under_assertions(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut cast = skip_parentheses(ast, node.expression(ast));
        while cast.kind(ast) == SyntaxKind::NonNullExpression {
            cast = skip_parentheses(ast, cast.expression(ast));
        }
        matches!(
            cast.kind(ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        )
        .then_some(cast)
    }

    /// A call: of a script's function (`Call`, or `GenericCall` for a
    /// generic one) or of a function value (`CallClosure`), with one
    /// argument per parameter; or of a name or member of the global scope
    /// (`calls`). A tagged template is the call of its tag (`templates`).
    fn lower_call(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        self.sharing_arguments(node, Route::Call)
    }

    /// [`Self::lower_call`] below what its arguments are held by
    /// (`shared_arguments`).
    pub(super) fn lower_call_itself(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A method of a circular read no criterion decides is that read's
        // refusal (`refuse_circular_receiver`).
        let callee = skip_parentheses(ast, self.callee_of(node));
        if matches!(
            callee.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            self.refuse_circular_receiver(callee.expression(ast))?;
        }
        self.refuse_own_argument_of_rooted(node, callee)?;
        // A callee in parentheses is the callee (`(f)(1)`, `(o.m)(1)`:
        // JavaScript calls what the parentheses hold, with its receiver),
        // and so is one under a `satisfies` or a cast to its own type,
        // which name what their operand names (`casts`; `(xs.push
        // satisfies unknown)(4)`, I-309).
        let written = skip_parentheses(ast, self.callee_of(node));
        let mut callee = written;
        // Down the source: bounded by its size. (So is a member under a
        // cast to a type identical to its own, which JavaScript calls on
        // its receiver: `(C.m as () => number)()`; and one under a cast to
        // a type its own is assignable to, whose call is the member's, its
        // result viewed as the cast's, `(C.m as () => unknown)()`:
        // [`Self::lower_cast_viewed_call`], I-340.)
        loop {
            // An instantiation expression (`(C.m<number>)(1)`, `(id<number>)(2)`,
            // I-360) is its expression, called at those type arguments: the
            // call resolves to the signature it instantiated.
            if callee.kind(ast) == SyntaxKind::ExpressionWithTypeArguments {
                callee = skip_parentheses(ast, callee.expression(ast));
                continue;
            }
            // A `!` around a cast whose call is its member's, of a type that
            // holds no `null` or `undefined`, asserts nothing (`((C.n as
            // F)!)(1)`): the cast (I-395).
            if callee.kind(ast) == SyntaxKind::NonNullExpression
                && let Some(cast) = self.unasserting_cast(callee)
            {
                callee = cast;
                continue;
            }
            // A `!` around a cast of a method whose call is not its member's
            // (`(c.m as F)!()` of an optional method, a cast the types do
            // not prove): the cast's refusal, as of the plain call, before
            // the operand's read refuses the method as a value (I-439).
            if callee.kind(ast) == SyntaxKind::NonNullExpression
                && let Some(cast) = self.cast_under_assertions(callee)
                && let Some(stop) = self.refuse_cast_method_callee(cast)
            {
                return Err(stop);
            }
            // (The cast of the call being lowered as its member's.)
            let viewing = self
                .cast_calls
                .get(&node)
                .map(|view| (view.cast, view.operand));
            if let Some((cast, operand)) = viewing {
                if cast == callee {
                    callee = skip_parentheses(ast, operand);
                    continue;
                }
            } else if let Some(view) = self.cast_call_view(callee) {
                return self.lower_cast_viewed_call(node, view);
            }
            let operand = match self.transparent_operand(callee) {
                Some(operand) => operand,
                None => match self.identical_cast_member(callee) {
                    Some(member) => member,
                    None => match self.refuse_cast_method_callee(callee) {
                        Some(stop) => return Err(stop),
                        None => break,
                    },
                },
            };
            callee = skip_parentheses(ast, operand);
        }
        if node.kind(ast) == SyntaxKind::TaggedTemplateExpression
            && let Some(stop) = self.stop_of_tagged_template_chain(node)?
        {
            return Err(stop);
        }
        // An optional call that tests its callee calls the value the
        // chain holds (`chains`): of a member (`o.m?.()`), the function the
        // member reads. One whose callee TypeScript types as never nullish
        // is the plain call.
        // Of a member, it passes the receiver the chain held as `this`
        // (`chains`' `call_receiver`; CD-020 (b)).
        // (The chain holds the callee as written, `(o.m satisfies F)?.()`.)
        // (Under an instantiation expression, its expression, I-395.)
        // (Of a member under a cast whose call is the member's, the member,
        // which the chain tests and holds: `(a.m as F | undefined)?.(3)`,
        // I-415.)
        let held = super::chains::skip_instantiations(ast, written);
        let held = if self.is_chain_hole(held) || !self.is_chain_hole(callee) {
            held
        } else {
            callee
        };
        if node.question_dot_token(ast).is_some() && self.is_chain_hole(held) {
            let receiver = self.chain_hole_receiver(held);
            return self.lower_value_call_passing(node, held, receiver.as_ref());
        }
        // A member its receiver's values read as its property's value,
        // called through `?.` or `!` (`own_calls`, I-375, I-387).
        if let Some(member) = self.own_call_member(node, callee)? {
            return self.lower_own_property_call(node, member);
        }
        // `super(…)` and a member called through `super` (`inheritance`).
        if callee.kind(ast) == SyntaxKind::SuperKeyword {
            return self.lower_super_call(node);
        }
        // In parentheses or through `!` too (`super.m!()`), which keep
        // the call's `this` in JavaScript.
        let inner = super::classes::skip_parentheses_and_assertions(ast, callee);
        if crate::class_rules::is_super_access(ast, inner) {
            return self.lower_super_method_call(node, inner);
        }
        // A method by a key of several names (`keyed_calls`, I-401).
        if callee.kind(ast) == SyntaxKind::ElementAccessExpression
            && self.calls_by_key_names(node, callee)
        {
            return self.lower_call_by_key_names(node, callee);
        }
        // A method of a class by a key that is no string literal
        // (`classes`).
        if callee.kind(ast) == SyntaxKind::ElementAccessExpression
            && let Some(call) = self.lower_class_keyed_call(node, callee)
        {
            return call;
        }
        match callee.kind(ast) {
            SyntaxKind::Identifier => {}
            // A member of an own module's namespace import is the name it
            // names (`m.add(1)`, INT-007).
            SyntaxKind::PropertyAccessExpression if self.is_own_namespace_member(callee) => {}
            SyntaxKind::PropertyAccessExpression => return self.lower_member_call(node, callee),
            // A member named by a literal key is called as its property
            // access is (`s["toUpperCase"]()`, INT-042).
            SyntaxKind::ElementAccessExpression if self.names_member_by_key(callee) => {
                return self.lower_member_call(node, callee);
            }
            // So is a method, or a member of a name of the global scope,
            // named by a key of one literal type that is no literal
            // (`xs[k](4)` of a `k: "push"`, `Math[k](-2)`, I-270), the key
            // run after the receiver.
            SyntaxKind::ElementAccessExpression if self.names_member_by_key_name(callee) => {
                return self.lower_keyed_member_call(node, callee);
            }
            SyntaxKind::ElementAccessExpression if self.calls_class_method_by_index(callee) => {
                return self.lower_member_call_by_index(node, callee);
            }
            // A method under non-null assertions is the method (`o.m!()`,
            // an optional method TypeScript is told is present):
            // JavaScript calls it with its receiver, and the call of an
            // absent one throws the `TypeError` the assertion would
            // (O-42). So are the methods a receiver's values decide, each
            // of which its values have (`v.toString!()` of a `string |
            // number`, INT-042), and those whose values call it as a method
            // or as a field's function (`x.toFixed!(1)` of a `number | {
            // toFixed?: … }`, I-211, INT-052), the field asserted present
            // where it is read, before the arguments (O-42, `dispatch`).
            // Any other value under one is called as it is read.
            SyntaxKind::NonNullExpression => {
                let mut member = callee;
                while member.kind(ast) == SyntaxKind::NonNullExpression {
                    member = skip_parentheses(ast, member.expression(ast));
                }
                // A method by a key of several names (`c[k]!()`,
                // `keyed_calls`): the assertion keeps the call's receiver.
                if member.kind(ast) == SyntaxKind::ElementAccessExpression
                    && self.calls_by_key_names(node, member)
                {
                    return self.lower_call_by_key_names(node, member);
                }
                // A class's method by a key that is no string literal
                // (`c[k]!()`, `classes`).
                if member.kind(ast) == SyntaxKind::ElementAccessExpression
                    && let Some(call) = self.lower_class_keyed_call(node, member)
                {
                    return call;
                }
                if member.kind(ast) == SyntaxKind::ElementAccessExpression
                    && self.calls_class_method_by_index(member)
                {
                    return self.lower_member_call_by_index(node, member);
                }
                let named = member.kind(ast) == SyntaxKind::PropertyAccessExpression
                    || (member.kind(ast) == SyntaxKind::ElementAccessExpression
                        && self.names_member_by_key(member));
                // (By a key of one literal type that is no literal too,
                // `xs[k]!(4)`, I-270: the key run after the receiver.)
                let keyed = member.kind(ast) == SyntaxKind::ElementAccessExpression
                    && self.names_member_by_key_name(member);
                if (named || keyed)
                    && (self.names_interface_method(member)
                        || self.is_class_method(member)
                        || self.groups_call_methods(member)
                        || self.groups_call_methods_and_fields(member))
                {
                    return if keyed {
                        self.lower_keyed_member_call(node, member)
                    } else {
                        self.lower_member_call(node, member)
                    };
                }
                return self.lower_value_call(node, callee);
            }
            _ => return self.lower_value_call(node, callee),
        }
        if let Some(symbol) = self.unbound_symbol(callee) {
            return self.lower_named_call(node, callee, symbol);
        }
        let generic = self
            .expression_facts(callee)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| self.generic_function(symbol));
        if let Some(signature) = generic {
            return match self.reference(callee)? {
                Binding::Function(mangled) => self.lower_generic_call(node, mangled, &signature),
                // A defence: a generic function's binding is a function.
                _ => Err(self.refuse_kind(node)),
            };
        }
        // A binding that holds a value of an interface with a call
        // signature (`const S = String`) is called through the interface's
        // call signature, as the value itself is (`calls`). A value of a
        // function type is one by the type TypeScript reads it as (an
        // alias's label is the function type it names).
        let held = self
            .expression_facts(callee)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| match self.bound(symbol) {
                Some(Binding::Local(ty, _)) => Some(Type::clone(&ty)),
                Some(Binding::Global(_, ty)) => Some(ty),
                Some(Binding::Function(_)) | None => None,
            });
        // A variable that holds a placeholder (its declaration's value
        // has the checker's error, INT-026) has no value to call: that
        // error covers the call.
        if held == Some(Type::Error) {
            return Err(Stop::Covered);
        }
        // A variable holds what the checker reads at this call: its
        // declared type, or the one the checker narrowed it to.
        let held = match held {
            Some(declared) => Some(match self.narrowed_to(callee)? {
                Some(narrowed) => self.lower_type_at(narrowed, callee)?,
                None => declared,
            }),
            None => None,
        };
        if let Some(ty) = &held
            && !matches!(self.read_type(callee, ty.clone())?, Type::Function { .. })
        {
            return self.lower_value_call(node, callee);
        }
        // The callee first: a function whose declaration was refused is
        // that error's, and its call no second one (I-113).
        // A function is named by the `Call`.
        let mangled = match self.reference(callee)? {
            Binding::Function(mangled) => mangled,
            Binding::Local(..) | Binding::Global(..) => {
                return self.lower_held_function_call(node, callee, held);
            }
        };
        // A function whose rest parameter is of a tuple's type takes the
        // tuple (INT-044, D-315), where its type reads the tuple's
        // elements as parameters; one whose parameter or result is of a
        // generic function type (INT-038, INT-049) is called so too. Each
        // is called by its declaration's signature.
        let own = self
            .expression_facts(callee)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| self.declared_signature_function(symbol));
        let (generics, params, optional, has_rest) = match own {
            Some(own) => (
                GenericParameters::default(),
                own.params.clone(),
                own.optional,
                own.has_rest,
            ),
            None => {
                let callee_ty = self.recorded_type(callee)?;
                // Its parameters bind the arguments (INT-037: an omitted one
                // `undefined`, the rest's packed into its array).
                let Type::Function {
                    generics,
                    params,
                    optional,
                    has_rest,
                    ..
                } = self.read_type(callee, callee_ty)?
                else {
                    return Err(self.refuse_kind(node));
                };
                (generics, params, optional, has_rest)
            }
        };
        // A defence: the pin rejects type arguments to a function of none
        // (TS2558), and a generic function of the script is lowered above.
        if generics.is_empty() && !node.type_arguments(ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        let args = self.bind_named_function(node, &params, optional, has_rest, &generics.names)?;
        let result_ty = self.recorded_type(node)?;
        let kind = TypedExprKind::Call {
            mangled,
            args,
            type_predicate: self.own_call_predicate(node)?,
        };
        Ok((kind, result_ty))
    }

    /// The call `node` of the variable `callee`, which holds a function of the
    /// type `held` (its own where that is not known): a `CallClosure` of its
    /// read, narrowed where the checker narrowed it, by the type TypeScript
    /// reads it as (an alias's label is the function type it names), whose
    /// parameters bind the arguments (INT-037). A value of a generic function
    /// type is called at the type arguments the checker resolved the call at
    /// (INT-038).
    fn lower_held_function_call(
        &mut self,
        node: Node,
        callee: Node,
        held: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let held = match held {
            Some(held) => held,
            None => self.recorded_type(callee)?,
        };
        let held = self.read_type(callee, held)?;
        if let Some(call) = self.overload_object_call(node, callee, None)? {
            return Ok(call);
        }
        // A defence: the pin rejects type arguments to a function of none
        // (TS2558).
        if matches!(&held, Type::Function { generics, .. } if generics.is_empty())
            && !node.type_arguments(self.ast).is_empty()
        {
            return Err(self.refuse_kind(node));
        }
        let ((value, _), reached) = self.reach(|lowerer| lowerer.lower_expression(callee))?;
        let (value, function) = self.at_passed_arguments(node, (value, held), reached)?;
        let Type::Function {
            generics,
            params,
            optional,
            has_rest,
            ..
        } = function
        else {
            return Err(self.refuse_kind(node));
        };
        let ValueCall {
            args,
            ty,
            type_args,
        } = self.bind_value_call(node, (&params, optional, has_rest), &generics)?;
        let kind = TypedExprKind::CallClosure {
            callee: value,
            receiver: None,
            args,
            type_args,
        };
        Ok((kind, ty))
    }

    /// The arguments of the call `node` of a function by its name
    /// ([`Self::bind_by_function_type`]), the list of its written ones taken
    /// back where no copy of a static member needs it
    /// ([`Self::forget_copied_list`]).
    ///
    /// Out of line, for the stack of a deep nesting ([`Self::sharing_arguments`]).
    #[inline(never)]
    fn bind_named_function(
        &mut self,
        node: Node,
        params: &[Type],
        optional: usize,
        has_rest: bool,
        generics: &[String],
    ) -> Step<Vec<ExprId>> {
        let mark = self.kept_mark();
        let args = self.bind_by_function_type(node, params, optional, has_rest, generics, None)?;
        self.forget_copied_list(node, mark, &args)?;
        Ok(args)
    }

    /// The target of an assignment, `node`: a local or a global the subset
    /// binds, with its declared type, which is what a write is checked
    /// against (the checker narrows no target), and its name.
    pub(super) fn assignment_target(&mut self, node: Node) -> Step<(Assigned, Ident)> {
        // A static field of a class named through the class is its global
        // (`classes`).
        if let Some((mangled, ty, name, at)) = self.static_field_target(node) {
            let span = self.span(at)?;
            return Ok((Assigned::Global(mangled, ty), Ident { name, span }));
        }
        // A static of a dependency's class whose write through the class it
        // is named through has no lowering (`dependency_statics`).
        if let Some(stop) = self.refuse_dependency_static_write(node) {
            return Err(stop);
        }
        // A write of a member or an element is `elements`' (INT-019); any
        // other target is refused for its syntax.
        if node.kind(self.ast) != SyntaxKind::Identifier {
            return Err(self.refuse_syntax_kind(node));
        }
        let ident = self.ident(node)?;
        let (assigned, ident) = match self.reference(node)? {
            // A guarded local's write that may run before its declaration,
            // tested (`guarded`).
            Binding::Local(ty, _) if let Some(test) = self.use_guard(node) => {
                let ident = test.slot_ident(ident);
                (Assigned::Guarded(Type::clone(&ty), test), ident)
            }
            Binding::Local(ty, _) => (Assigned::Local(Type::clone(&ty)), ident),
            Binding::Global(mangled, ty) => (Assigned::Global(mangled, ty), ident),
            // A defence: an assignment to a function is the pin's error
            // (TS2630).
            Binding::Function(_) => return Err(self.refuse_kind(node)),
        };
        Ok((assigned, ident))
    }

    /// An assignment used as a value, `node`: of a name, the `Sequence`
    /// that holds and writes its value (`assignments`); of a property or an
    /// element, the one that holds its receiver and key too
    /// (`member_writes`, INT-034); of a pattern, the `Sequence` that holds
    /// its value and takes it apart (`assignment_patterns`, INT-059).
    fn lower_assignment_value(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        if let Some(write) = self.name_write(node) {
            return self.lower_write_value_sequence(write);
        }
        if let Some(write) = self.member_write(node) {
            return self.lower_member_write(write);
        }
        let ast = self.ast;
        let target = node.left(ast);
        if super::assignments::target_form(ast, target) == super::assignments::TargetForm::Pattern {
            // A compound or a logical assignment of a pattern is the pin's
            // error (TS2364).
            if node.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken {
                return Err(self.refuse_kind(node));
            }
            return self.lower_pattern_assignment_value(node);
        }
        Err(self.refuse_target(target))
    }

    /// Refuses the target `target` of a write (in parentheses or not) of a
    /// kind no write lowers. One TypeScript rejects as a target (TS2364,
    /// TS2357, TS2487) is covered by that error, so it adds none of the
    /// lowering's (INT-026; no directive hides it, row
    /// `suppression-directives`). One it
    /// takes through a cast (`checkReferenceExpression`'s
    /// `skipOuterExpressions`: `(x as T) = v`, `<T>x`, under `!` or
    /// `satisfies` or not; I-195) is refused by row `cast-write-target`
    /// (`Proposed`), as a refusal for its facts: TypeScript's flow walk does not
    /// see such a write (`isNarrowableReference`, `getAssignmentTarget`
    /// stop at a cast), and a cast to a wider type lets in a value of
    /// another type than the reference's. (Its non-null assertions write
    /// what they assert, and so does a `satisfies`,
    /// [`super::assignments::written_reference`].)
    pub(super) fn refuse_target(&mut self, target: Node) -> Stop {
        let written = super::assignments::written_reference(self.ast, target);
        if matches!(
            written.kind(self.ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        ) {
            return self.refuse_cast_target(written);
        }
        // A write to a member in an optional chain (`o?.p = 1`, `o?.p++`):
        // the pin's TS2779 (TS2777 of an update), which JavaScript rejects
        // as an early error, and covers the refusal (no suppression
        // directive hides it, row `suppression-directives`).
        if crate::ast::is_optional_chain(self.ast, written) {
            return self.refuse(target, "a write to an optional chain");
        }
        let construct = super::kind_phrase(skip_parentheses(self.ast, target).kind(self.ast));
        self.refuse(target, &construct)
    }

    /// [`Self::refuse_target`] in a search, once.
    pub(super) fn report_unlowered_target(&mut self, target: Node) -> Step<()> {
        self.report_once(target, |lowerer| lowerer.refuse_target(target))
    }

    /// The checker's text of the type it recorded for `node` (in
    /// parentheses or not), for a refusal's phrase.
    pub(super) fn recorded_text(&mut self, node: Node) -> String {
        let node = skip_parentheses(self.ast, node);
        // (An object literal's method has its symbol's type, INT-039.)
        match crate::generic_conversions::value_type_of(self.checker, self.ast, node) {
            Some(own) => self.type_text(own),
            // A defence: every lowered operand has its record.
            None => "?".to_string(),
        }
    }

    /// The lowered type the checker recorded for `node`, the whole type
    /// of a value (a generic function type is written there, INT-038).
    pub(super) fn recorded_type(&mut self, node: Node) -> Step<Type> {
        // (A conditional of a callee with a generic branch is of the union
        // of its branches' instances, `callees`.)
        if let Some(retyped) = self.retyped.get(&node).copied() {
            return self.lower_value_type_at(retyped, node);
        }
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        self.lower_value_type_at(facts.ty, node)
    }

    /// The value of the numeric literal `node`, from the literal type the
    /// checker gave it.
    fn number_value(&mut self, node: Node) -> Step<f64> {
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        match &self.checker.ty(facts.ty).data {
            TypeData::Literal(literal) => match &literal.value {
                Some(LiteralValue::Number(number)) => Ok(number.0),
                _ => Err(self.refuse_kind(node)),
            },
            _ => Err(self.refuse_kind(node)),
        }
    }
}

/// A node the search past a rooted use goes through
/// ([`Lowerer::search_under`]).
struct GoneThrough {
    node: Node,
    /// The length of the work list its operands are pushed above.
    depth: usize,
    /// Whether its own type is weighed after them (not a rooted use's,
    /// weighed where it was refused).
    weighed: bool,
    /// Whether an operand no error is in was refused: the walk stopped at
    /// this node, whatever error is elsewhere in it.
    stopped: bool,
}

/// Whether the walk lowers each operand of the expression `node`, past one
/// that is refused (`statements`' `sibling`): a conditional's, a `??`'s, a
/// comma's and an assignment's, and the elements and members of a literal.
/// It stops at the first refused operand of any other.
fn lowers_each_operand(ast: &crate::prelude::Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ConditionalExpression
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::ObjectLiteralExpression => true,
        SyntaxKind::BinaryExpression => matches!(
            node.operator_token(ast).kind(ast),
            SyntaxKind::QuestionQuestionToken | SyntaxKind::CommaToken | SyntaxKind::EqualsToken
        ),
        _ => false,
    }
}

/// Whether the expression `node` is an operand of one that stops at the first
/// of its operands refused, or a part of one through those that lower each of
/// theirs ([`lowers_each_operand`]).
fn is_operand_in_turn(ast: &crate::prelude::Ast, node: Node) -> bool {
    let mut around = node.parent(ast);
    while lowers_each_operand(ast, around)
        || matches!(
            around.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::SpreadAssignment
                | SyntaxKind::SpreadElement
                | SyntaxKind::TemplateSpan
        )
    {
        around = around.parent(ast);
    }
    crate::ast::is_expression_node(ast, around)
}

/// The operands an operator of the subset takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operands {
    /// Arithmetic and bitwise operators: two numbers or two bigints (or a
    /// string beside the pin's silent `never`, for `+`).
    Numbers,
    /// `<`, `>`, `<=`, `>=`, `&&`, `||`, `===`, `!==`: two values of any
    /// type TypeScript takes.
    Any,
}

/// Whether the operator `token` makes a primitive of any operands: an
/// arithmetic, a bitwise or a comparison operator.
pub(super) fn makes_a_primitive(token: SyntaxKind) -> bool {
    binary_op(token).is_some_and(|(op, _)| !matches!(op, BinOp::And | BinOp::Or))
}

fn binary_op(token: SyntaxKind) -> Option<(BinOp, Operands)> {
    use Operands::{Any, Numbers};
    Some(match token {
        SyntaxKind::PlusToken => (BinOp::Add, Numbers),
        SyntaxKind::MinusToken => (BinOp::Sub, Numbers),
        SyntaxKind::AsteriskToken => (BinOp::Mul, Numbers),
        SyntaxKind::SlashToken => (BinOp::Div, Numbers),
        SyntaxKind::PercentToken => (BinOp::Rem, Numbers),
        SyntaxKind::AsteriskAsteriskToken => (BinOp::Pow, Numbers),
        SyntaxKind::AmpersandToken => (BinOp::BitAnd, Numbers),
        SyntaxKind::BarToken => (BinOp::BitOr, Numbers),
        SyntaxKind::CaretToken => (BinOp::BitXor, Numbers),
        SyntaxKind::LessThanLessThanToken => (BinOp::Shl, Numbers),
        SyntaxKind::GreaterThanGreaterThanToken => (BinOp::Shr, Numbers),
        SyntaxKind::GreaterThanGreaterThanGreaterThanToken => (BinOp::UnsignedShr, Numbers),
        SyntaxKind::LessThanToken => (BinOp::Lt, Any),
        SyntaxKind::GreaterThanToken => (BinOp::Gt, Any),
        SyntaxKind::LessThanEqualsToken => (BinOp::Le, Any),
        SyntaxKind::GreaterThanEqualsToken => (BinOp::Ge, Any),
        // `==` and `!=` compare like `===` and `!==` (row
        // `loose-eq-as-strict`, O-11): the checker narrows them so in
        // `submilli` mode, and the comparisons where TypeScript's `==`
        // matches what `===` does not (an operand all `null` and
        // `undefined`) are row `eq-null`'s error (`operator_rules`).
        SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::EqualsEqualsToken => (BinOp::Eq, Any),
        SyntaxKind::ExclamationEqualsEqualsToken | SyntaxKind::ExclamationEqualsToken => {
            (BinOp::NotEq, Any)
        }
        SyntaxKind::AmpersandAmpersandToken => (BinOp::And, Any),
        SyntaxKind::BarBarToken => (BinOp::Or, Any),
        _ => return None,
    })
}

/// What an assignment writes: a local, or a global of its mangled name,
/// with the binding's declared type.
pub(super) enum Assigned {
    Local(Type),
    Global(MangledName, Type),
    /// A guarded local (`guarded`) at a write that may run before its
    /// declaration: written after the test of its flag
    /// ([`Lowerer::write_statement`]).
    Guarded(Type, super::guarded::GuardTest),
}

/// `ty` as an operator reads it ([`Lowerer::read_type`]): without the
/// aliases' labels, an enum as its members' primitive, each member of a
/// union so. Iterative over the labels; a union's members are no unions.
fn operand_reading(ty: &Type) -> Type {
    match ty.peel() {
        Type::NumberEnum { .. } => Type::Number,
        Type::StringEnum { .. } => Type::String,
        Type::Union(members) => Type::union(
            members
                .iter()
                .map(|member| match member.peel() {
                    Type::NumberEnum { .. } => Type::Number,
                    Type::StringEnum { .. } => Type::String,
                    other => other.clone(),
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether a value of `ty` is an operand of an operator on `base` (a
/// number or a string): a value of `base` or of one of its literals, or
/// of `never`, which no value is (a read after every member of its type
/// was ruled out), so that the pin types the operator as on `base`.
pub(super) fn is_operand_of(ty: &Type, base: &Type) -> bool {
    matches!(ty, Type::Never) || ty.widen_literal() == *base
}

/// Whether a value of `ty`, an operand as an operator reads it, may be a
/// bigint: a bigint, or a union with a bigint member.
pub(super) fn may_be_bigint(ty: &Type) -> bool {
    match ty.peel() {
        Type::Union(members) => members
            .iter()
            .any(|member| member.widen_literal() == Type::BigInt),
        other => other.widen_literal() == Type::BigInt,
    }
}

/// The pattern and the flags of the regular expression literal whose text
/// is `text` (`/pattern/flags`): the pattern between the slashes, which
/// the contract carries as written (D-086).
fn regular_expression_parts(text: &str) -> (String, String) {
    let text = crate::sources::text_of(text);
    let body = text.strip_prefix('/').unwrap_or(&text);
    match body.rsplit_once('/') {
        Some((source, flags)) => (source.to_string(), flags.to_string()),
        None => (body.to_string(), String::new()),
    }
}

/// Whether the expression `node` (in parentheses or not) is the callee of
/// a call.
fn is_called(ast: &crate::ast::Ast, node: Node) -> bool {
    let mut callee = node;
    while callee.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        callee = callee.parent(ast);
    }
    let call = callee.parent(ast);
    call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == callee
}

/// `node` without the parentheses around it.
pub(super) fn skip_parentheses(ast: &crate::ast::Ast, mut node: Node) -> Node {
    while node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = node.expression(ast);
    }
    node
}

/// What is still to be searched under the uses rooted at a refused alias
/// (`search_under_rooted`), how many uses were so refused, and what a
/// walk stopped at one is searched past (I-534).
#[derive(Debug, Default)]
pub(super) struct RootedSearch {
    /// The rooted uses whose refusals of their own are still to be
    /// searched, each with whether it is walked as a value (a
    /// declaration's value is, the rooted expression itself is not).
    pending: Vec<(Node, bool)>,
    /// Whether a search is under way (one met during it is queued).
    searching: bool,
    /// The constructs refused as rooted at a refused alias so far.
    rooted: usize,
    /// How many refusals were reported when the last was noted.
    refusals_at_last: usize,
    /// Whether a plain stop came after the last (`note_plain_stop`).
    plain_after_last: bool,
    /// The rooted uses met since the walk of the innermost unit that
    /// catches a stop (a statement, an expression body, a default) began
    /// ([`RootedSearch::mark_through`]).
    uses: Vec<Node>,
    /// The nodes on the way from a rooted use up to the unit it stopped:
    /// a search past the use goes through them, each of the others beside
    /// them walked whole, as the fixed program walks them
    /// (`search_under`).
    through: FxHashSet<Node>,
    /// The nodes something under which a search past a rooted use refused
    /// (the parentheses around it skipped): the fixed program stops at
    /// such an operand, and never weighs the type of a node gone through
    /// above it (`search_under`, I-537).
    refused_under: FxHashSet<Node>,
    /// The rooted uses met so far.
    used: FxHashSet<Node>,
    /// The declarations refused for a stop the fixed program lacks and
    /// nothing of their own (a use rooted at a refused alias, a header's
    /// part an error covers): a read of one is a rooted use too, which the
    /// fixed program lowers.
    declarations: FxHashSet<SymbolId>,
    /// The functions of the script asked whether they are refused for
    /// such a use alone (`is_rooted_declaration`).
    functions: FxHashMap<SymbolId, bool>,
    /// The type declarations of the script refused for a covered or rooted
    /// stop alone, or only through such declarations (I-542): a use of one
    /// is a rooted use, which the fixed program lowers.
    types: FxHashSet<SymbolId>,
    /// [`Self::note_refused_through`]'s count.
    refused_through: usize,
    /// The reads of names whose declarations are refused for a part of their
    /// own ([`Self::note_plain_read`]).
    plain_reads: Vec<Node>,
    /// The declarations whose placeholder hides a refusal of their own
    /// ([`Self::note_hiding`]).
    hiding: FxHashSet<SymbolId>,
}

impl RootedSearch {
    /// Notes a construct refused as rooted at a refused alias, at `node`,
    /// once `refusals` refusals were reported (those of its search under
    /// it among them).
    pub(super) fn note_rooted(&mut self, node: Node, refusals: usize) {
        self.rooted = self.rooted.saturating_add(1);
        self.refusals_at_last = refusals;
        self.plain_after_last = false;
        self.uses.push(node);
        self.used.insert(node);
    }

    /// Notes that the expression `node`, which a stop of another part left
    /// refused, is refused for its own too: the fixed program stops at it.
    pub(super) fn note_refused(&mut self, node: Node) {
        self.refused_under.insert(node);
    }

    /// Notes a stop of no error of its own and no rooted use: a use of a
    /// declaration refused for its own refusal elsewhere (`refused_elsewhere`,
    /// a read of a refused name), which the fixed program stops at too.
    pub(super) fn note_plain_stop(&mut self) {
        self.plain_after_last = true;
        self.note_refused_through();
    }

    /// [`Self::note_plain_stop`] of the read `node` of a refused name.
    pub(super) fn note_plain_read(&mut self, node: Node) {
        self.plain_reads.push(node);
        self.note_plain_stop();
    }

    /// Where the walk of a statement begins, among the reads of
    /// [`Self::plain_reads_since`].
    pub(super) fn plain_mark(&self) -> usize {
        self.plain_reads.len()
    }

    /// The reads met since `from` ([`Self::plain_mark`]) of names whose
    /// declarations are refused for a part of their own.
    pub(super) fn plain_reads_since(&self, from: usize) -> &[Node] {
        self.plain_reads.get(from..).unwrap_or_default()
    }

    /// Notes that the declaration `symbol`, whose value is an error's
    /// placeholder, hides a part of it refused for itself: the fixed program
    /// refuses the declaration.
    pub(super) fn note_hiding(&mut self, symbol: SymbolId) {
        self.hiding.insert(symbol);
    }

    /// Notes the read `node` of the name `symbol`, where that was so noted
    /// ([`Self::note_hiding`]): the fixed program stops at it.
    pub(super) fn note_hiding_read(&mut self, symbol: SymbolId, node: Node) {
        if self.hiding.contains(&symbol) {
            self.plain_reads.push(node);
            self.note_refused_through();
        }
    }

    /// Counts a construct refused through a declaration of the script
    /// refused otherwise than for a covered or rooted stop alone (a plain
    /// stop, or a type naming such a declaration): a declaration whose
    /// build meets one is no root (I-542, `declarations`'
    /// `is_built_past_alone`).
    pub(super) fn note_refused_through(&mut self) {
        self.refused_through = self.refused_through.saturating_add(1);
    }

    /// How many constructs were refused through a declaration refused
    /// otherwise ([`Self::note_refused_through`]).
    pub(super) fn refused_through(&self) -> usize {
        self.refused_through
    }

    /// Whether `node` is a rooted use, or lies on the way from one to the
    /// unit it stopped.
    pub(super) fn reaches(&self, node: Node) -> bool {
        self.used.contains(&node) || self.through.contains(&node)
    }

    /// Whether a stop is a refusal rooted at a refused alias: one was noted
    /// since `rooted` were, and no refusal was reported after the last,
    /// `refusals` being reported now (a refusal of its own after it is the
    /// stop's; one taken back since, `take_back_refusals`, is none), and no
    /// plain stop after it (`note_plain_stop`).
    pub(super) fn is_rooted_stop(&self, rooted: usize, refusals: usize) -> bool {
        self.rooted > rooted && refusals <= self.refusals_at_last && !self.plain_after_last
    }

    /// How many constructs were refused as rooted at a refused alias.
    pub(super) fn rooted(&self) -> usize {
        self.rooted
    }

    /// Where the walk of a unit that catches a stop begins.
    pub(super) fn uses_mark(&self) -> usize {
        self.uses.len()
    }

    /// Forgets the rooted uses met since `from` (`uses_mark`), in a unit
    /// that did not stop: each was weighed inside it, by a unit or a search
    /// it holds.
    pub(super) fn forget_uses(&mut self, from: usize) {
        self.uses.truncate(from);
    }

    /// Whether `node` lies on the way from a rooted use to the unit it
    /// stopped.
    pub(super) fn is_through(&self, node: Node) -> bool {
        self.through.contains(&node)
    }

    /// Notes the declarations `symbols` as refused for a rooted use alone.
    pub(super) fn note_declarations(&mut self, symbols: impl IntoIterator<Item = SymbolId>) {
        self.declarations.extend(symbols);
    }

    /// Whether the declaration `symbol` was noted as refused for a rooted
    /// use alone.
    pub(super) fn is_rooted_declaration(&self, symbol: SymbolId) -> bool {
        self.declarations.contains(&symbol)
    }

    /// Whether the function `symbol` was asked and found refused for a
    /// rooted use alone, if it was asked.
    pub(super) fn rooted_function(&self, symbol: SymbolId) -> Option<bool> {
        self.functions.get(&symbol).copied()
    }

    /// Notes the answer for the function `symbol`.
    pub(super) fn note_function(&mut self, symbol: SymbolId, rooted: bool) {
        self.functions.insert(symbol, rooted);
    }

    /// Notes the type declaration `symbol` as refused for a covered or
    /// rooted stop alone, or only through such declarations.
    pub(super) fn note_type(&mut self, symbol: SymbolId) {
        self.types.insert(symbol);
    }

    /// Whether the type declaration `symbol` was noted as refused for a
    /// covered or rooted stop alone ([`Self::note_type`]).
    pub(super) fn is_rooted_type_declaration(&self, symbol: SymbolId) -> bool {
        self.types.contains(&symbol)
    }
}

impl Lowerer<'_, '_> {
    /// Whether the walk of the unit `unit` (a statement, an expression
    /// body, a default), begun where [`RootedSearch::uses_mark`] was
    /// `from`, stopped with `stop` at a use rooted at a refused alias
    /// inside it ([`Self::mark_through`]), no error of its own reported
    /// but under such uses: its search then goes past them (I-534). (A
    /// stop an error covers, its root the error's, is searched anyway.)
    pub(super) fn is_stopped_at_rooted(&mut self, stop: &Stop, from: usize, unit: Node) -> bool {
        let inside = self.mark_through(from, unit);
        inside
            && matches!(stop, Stop::Refused)
            && self.rooted_search.is_rooted_stop(0, self.refusal_mark())
    }

    /// The walk `lowered` of the unit `unit` (an expression body, a
    /// default, a field's initializer), begun where
    /// [`RootedSearch::uses_mark`] was `from`: where it stopped at a use
    /// rooted at a refused alias inside it, `unit` is searched past the
    /// use, as a statement is (`statements`' `lower_block_statements`,
    /// I-534).
    pub(super) fn search_past_rooted<T>(
        &mut self,
        lowered: Step<T>,
        from: usize,
        unit: Node,
    ) -> Step<T> {
        match &lowered {
            Err(stop) => {
                if self.is_stopped_at_rooted(stop, from, unit) {
                    self.report_unlowered_under(unit)?;
                    // (Its stop, passed on, is a rooted use's for the unit
                    // around it, an expression body's: noted at it, after
                    // its search.)
                    let refusals = self.refusal_mark();
                    self.rooted_search.note_rooted(unit, refusals);
                }
            }
            Ok(_) => self.rooted_search.forget_uses(from),
        }
        lowered
    }

    /// [`sibling`](super::statements::sibling) of the walk `lower` of
    /// `operand`, one of the operands a construct lowers each (a
    /// conditional's, a loop's head): `operand` is a unit, searched past a
    /// use rooted at a refused alias it stops at, at once. (A sibling's
    /// refusal after it would leave the construct's stop no rooted one, and
    /// what the fixed program refuses beside the use unsearched, I-537.)
    pub(super) fn sibling_unit<T>(
        &mut self,
        operand: Node,
        lower: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Result<Option<T>, Stop> {
        let from = self.rooted_search.uses_mark();
        let lowered = lower(self);
        super::statements::sibling(self.search_past_rooted(lowered, from, operand))
    }

    /// Whether the walk of the unit `unit`, begun where
    /// [`RootedSearch::uses_mark`] was `from`, met a use rooted at a
    /// refused alias inside it (not `unit` itself): the nodes from each
    /// such use up to `unit` are then gone through by a search past it
    /// ([`RootedSearch::is_through`]). The uses met since `from` inside
    /// `unit` are handled: each is weighed once, by the innermost unit around it, up
    /// a chain of parents as deep as the source.
    pub(super) fn mark_through(&mut self, from: usize, unit: Node) -> bool {
        let ast = self.ast;
        let uses = self
            .rooted_search
            .uses
            .get(from..)
            .map(<[Node]>::to_vec)
            .unwrap_or_default();
        self.rooted_search.uses.truncate(from);
        let mut inside = false;
        let mut way = Vec::new();
        for using in uses {
            // (The unit itself: a use the unit around it goes past, `i ? 1 :
            // 2` of a rooted `i`, an argument of a call, I-551.)
            if using == unit {
                self.rooted_search.uses.push(using);
                continue;
            }
            way.clear();
            let mut node = using.parent(ast);
            while !node.is_nil() && node != unit {
                way.push(node);
                node = node.parent(ast);
            }
            if node == unit {
                inside = true;
                self.rooted_search.through.extend(way.iter().copied());
                self.rooted_search.through.insert(unit);
            }
        }
        inside
    }
}

/// The plain read of the local `ident` names, of the declared type `ty`,
/// declared in `scope`, with the binding it names.
pub(super) fn local_read(
    ident: Ident,
    ty: Type,
    scope: ScopeId,
) -> (TypedExprKind, Type, BindingId) {
    (
        TypedExprKind::LocalRef {
            ident: ident.clone(),
            boxed: false,
        },
        ty,
        BindingId::Local {
            name: ident.name,
            decl_scope: scope,
        },
    )
}

/// The plain read of the top-level variable `ident` names, of the mangled
/// name `mangled` and the declared type `ty`, with the binding it names.
pub(super) fn global_read(
    ident: Ident,
    mangled: MangledName,
    ty: Type,
) -> (TypedExprKind, Type, BindingId) {
    (
        TypedExprKind::GlobalRef {
            mangled: mangled.clone(),
            name: ident,
        },
        ty,
        BindingId::Global(mangled),
    )
}
