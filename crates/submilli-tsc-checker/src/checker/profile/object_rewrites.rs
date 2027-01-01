//! Whether something else may write the member of an object that a variable of no written
//! type holds, since the program assigned it there (row `empty-object-type`, O-26; PRF-412,
//! D-2022).
//!
//! After `r.q = {}` the member is an object, whatever it was before, until something
//! writes it. TypeScript's flow knows the writes of `r.q` alone. Where the object is
//! another variable's too (`r = z`, `r = { a: z }`, `r.a = sh`), a `z.q = 5` is one as well;
//! and the element of an array that is moved (`r.reverse()`) is another one.
//!
//! So where the assignment of a member answers a read, the flow between the two is asked
//! for what may write it ([`Checker::is_rewritten`]): a write of a member of that name, or a
//! call, where a variable that has the object by another way may write a primitive there
//! ([`Checker::rewriters_of`]).
//!
//! What it does not own: what the variable's own uses write (`object_uses`), and what may
//! write an object that the program got from a place of a written type, whoever else has
//! that.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::object_places::{FLOW_STEPS, Met, Start, flow_at, may_run_since, target_within};
use super::object_uses::{Doing, Hold, LINKS, Link, Part, VARIABLES, moves_elements};
use super::only_read_walk::callback;
use super::stability::{is_written, written_target};
use crate::checker::flow::FlowState;
use crate::prelude::*;

/// What may write a primitive within what a variable holds.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Rewriter {
    hold: Hold,
    /// The function that the write is in, where it is that of a use of the variable itself.
    within: Option<Node>,
}

/// By variable, the variables whose value it is given, each with what it is of that.
pub(super) type Given = FxHashMap<SymbolId, Vec<(SymbolId, Link)>>;

/// What the flow between the assignment of a member and a read of it has.
#[derive(Default)]
struct Since {
    met: Met,
    /// Whether it meets an assignment of the member.
    is_assigned: bool,
    /// Whether it is too long to follow.
    is_cut: bool,
}

impl<'a> Checker<'a> {
    /// Whether the member or the element at `path` of what `variable` holds, which `access`
    /// reads by its `name`, may have been written by another way since the program assigned
    /// it there.
    pub(super) fn is_rewritten(
        &mut self,
        access: Node,
        (name, variable): (Node, SymbolId),
        path: &[Part],
    ) -> bool {
        let moved =
            path.iter().any(|part| matches!(part, Part::Element(_))) && self.may_be_moved(variable);
        let own = self.type_of_value(name);
        let rewriters = self.rewriters_of(variable);
        let mut by_a_call = moved;
        let mut by_a_write = false;
        let reader = self.get_control_flow_container(name);
        for rewriter in rewriters.iter() {
            let hold = &rewriter.hold;
            let mut parts = hold.path.iter().zip(path);
            if parts.all(|(held, at)| held.may_be(at))
                && self.is_reached(own, &hold.path, hold.ty, hold.written)
            {
                by_a_write = true;
                by_a_call |= rewriter.within != Some(reader);
            }
        }
        if !by_a_call && !by_a_write {
            return false;
        }
        let since = self.flow_since_assigned(access, variable, path);
        if since.is_cut {
            return true;
        }
        if !since.is_assigned {
            return false;
        }
        by_a_write && self.writes_since(access, (name, variable), path, &since)
            || self.calls_since(access, reader, &since, (by_a_call, by_a_write, moved))
    }

    /// The flow back from `access` to the assignments of the same part, and of its variable.
    fn flow_since_assigned(&mut self, access: Node, variable: SymbolId, path: &[Part]) -> Since {
        let ast = self.ast;
        let met = &self.strict_check.objects.steps_to_a_member;
        let mut steps = met.get(&variable).copied().unwrap_or(0);
        let mut since = Since::default();
        let mut f = FlowState {
            reference: access,
            ..FlowState::default()
        };
        let mut pending = vec![(access.flow_node(ast), false)];
        while let Some((flow, is_turned)) = pending.pop() {
            if flow.is_nil() {
                continue;
            }
            let (is_to_follow, is_new) = since.met.meets(flow, is_turned);
            if !is_to_follow {
                continue;
            }
            steps = steps.saturating_add(usize::from(is_new));
            if steps > FLOW_STEPS {
                since.is_cut = true;
                break;
            }
            let mut guard = None;
            let data = self.flow_data(&mut f, flow, &mut guard);
            if data.flags.intersects(FlowFlags::START) {
                continue;
            }
            if let Some(ways) = since.met.ways_back(flow, data, is_turned) {
                pending.extend(ways);
                continue;
            }
            let (flags, node, antecedent) = (data.flags, data.node, data.antecedent);
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                if self.is_of_the_part(node, variable, path) {
                    since.is_assigned = true;
                    continue;
                }
                if self.name_assigned(node, variable) {
                    continue;
                }
            }
            pending.push((antecedent, is_turned));
        }
        let known = &mut self.strict_check.objects.steps_to_a_member;
        known.insert(variable, steps);
        since
    }

    /// Whether `target` is the part at `path` of what `variable` holds, as the program names
    /// it.
    fn is_of_the_part(&mut self, target: Node, variable: SymbolId, path: &[Part]) -> bool {
        let ast = self.ast;
        if !matches!(
            target.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return false;
        }
        let (name, at) = self.part_named(target);
        at == path
            && name.kind(ast) == SyntaxKind::Identifier
            && self.get_resolved_symbol(name) == variable
    }

    /// Whether a write of the function that `access` is in, of a member that may be the one
    /// at `path`, by another name, may be in the flow `since`.
    fn writes_since(
        &mut self,
        access: Node,
        (name, variable): (Node, SymbolId),
        path: &[Part],
        since: &Since,
    ) -> bool {
        let ast = self.ast;
        let reader = self.get_control_flow_container(name);
        for start in self.writes_known(reader).iter() {
            let target = start.node;
            let part = self.accessed_part(target);
            if path.iter().any(|at| at.may_be(&part))
                && may_run_since(ast, start, access, &since.met)
                && !self.is_of_the_part(target, variable, path)
            {
                let ty = self.type_written_at(target);
                if self.any_part(ty, |c, part, _| c.takes_a_primitive(part), false) {
                    return true;
                }
            }
        }
        false
    }

    /// Whether a call in the flow `since` may write the member: one that runs a function of
    /// the program, where that may (`by_a_call`), or `Object.assign` and its like, where
    /// this one may (`by_a_write`); or may move the elements of an array (`moved`).
    fn calls_since(
        &mut self,
        access: Node,
        reader: Node,
        since: &Since,
        (by_a_call, by_a_write, moved): (bool, bool, bool),
    ) -> bool {
        let ast = self.ast;
        for start in self.calls_known(reader).iter() {
            let call = start.node;
            if !may_run_since(ast, start, access, &since.met) {
                continue;
            }
            let library = if call.kind(ast) == SyntaxKind::CallExpression {
                self.type_of_value(call);
                self.method_of_the_library(call)
            } else {
                None
            };
            let does = match library.and_then(|method| self.names_of_a_librarys(method)) {
                Some((owner, name)) => {
                    let calls_back =
                        (0..2).any(|position| callback(owner, name, position).is_some());
                    let writes = matches!(name, "assign" | "fill" | "push" | "splice" | "unshift");
                    by_a_call && calls_back || by_a_write && writes || moved && moves_elements(name)
                }
                None => by_a_call,
            };
            if does {
                return true;
            }
        }
        false
    }

    /// The accesses that the function (or the file) `within` writes, but in those within it.
    fn writes_known(&mut self, within: Node) -> Rc<[Start]> {
        if let Some(known) = self.strict_check.objects.written.get(&within) {
            return Rc::clone(known);
        }
        let written = self.starts_in(within, |c, node| {
            let ast = c.ast;
            let is_an_access = matches!(
                node.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            );
            (is_an_access && is_written(ast, node)).then(|| flow_at(ast, written_target(ast, node)))
        });
        let known = &mut self.strict_check.objects.written;
        known.insert(within, Rc::clone(&written));
        written
    }

    /// Whether `variable`, or one whose value it is given, may move the elements of an
    /// array that it has.
    fn may_be_moved(&mut self, variable: SymbolId) -> bool {
        self.may_do(variable, Doing::Moves) || self.a_giver_may_do(variable, Doing::Moves)
    }

    /// Whether one of the variables whose value `variable` is given, or one that has that
    /// value from it, may do what `doing` says.
    fn a_giver_may_do(&mut self, variable: SymbolId, doing: Doing) -> bool {
        let known = self
            .strict_check
            .objects
            .doing_givers
            .get(&(variable, doing));
        if let Some(&does) = known {
            return does;
        }
        let givers = self.every_giver_of(variable);
        let does =
            givers.len() >= VARIABLES || givers.iter().any(|&giver| self.may_do(giver, doing));
        let known = &mut self.strict_check.objects.doing_givers;
        known.insert((variable, doing), does);
        does
    }

    /// The variables whose value `variable` is given, and those that gave them theirs:
    /// [`VARIABLES`] at most.
    pub(super) fn every_giver_of(&mut self, variable: SymbolId) -> Rc<[SymbolId]> {
        if let Some(known) = self.strict_check.objects.every_giver.get(&variable) {
            return Rc::clone(known);
        }
        let mut seen = FxHashSet::from_iter([variable]);
        let mut givers = Vec::new();
        let mut pending = vec![variable];
        while let Some(at) = pending.pop() {
            for &(giver, _) in self.givers_of(at).iter() {
                if givers.len() < VARIABLES && seen.insert(giver) {
                    givers.push(giver);
                    pending.push(giver);
                }
            }
        }
        let givers: Rc<[_]> = Rc::from(givers);
        let known = &mut self.strict_check.objects.every_giver;
        known.insert(variable, Rc::clone(&givers));
        givers
    }

    /// What may write a primitive within what `variable` holds, by the variables whose value
    /// it is given, or a part of it is.
    fn rewriters_of(&mut self, variable: SymbolId) -> Rc<[Rewriter]> {
        if let Some(known) = self.strict_check.objects.rewriters.get(&variable) {
            return Rc::clone(known);
        }
        let mut rewriters = Vec::new();
        let givers = if self.a_giver_may_do(variable, Doing::Writes) {
            self.givers_followed(variable)
        } else {
            Some(Vec::new())
        };
        if let Some(givers) = givers {
            let mut known = FxHashSet::default();
            for (giver, link) in givers {
                for write in self.writes_of_a_giver(giver).iter() {
                    let Some(hold) = self.hold_through(&link, &write.hold) else {
                        continue;
                    };
                    let within = write.within;
                    let rewriter = Rewriter { hold, within };
                    if known.insert(rewriter.clone()) {
                        rewriters.push(rewriter);
                    }
                }
            }
        } else {
            let whole = self.type_of_values_given(variable);
            rewriters.push(Rewriter {
                hold: Hold::of_the_whole(whole),
                within: None,
            });
        }
        let rewriters: Rc<[Rewriter]> = Rc::from(rewriters);
        let known = &mut self.strict_check.objects.rewriters;
        known.insert(variable, Rc::clone(&rewriters));
        rewriters
    }

    /// What may write a primitive within what `giver` holds, by a use of it or by what that
    /// gives the value to.
    fn writes_of_a_giver(&mut self, giver: SymbolId) -> Rc<[Rewriter]> {
        if let Some(known) = self.strict_check.objects.given_writes.get(&giver) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut writes = Vec::new();
        if self.may_do(giver, Doing::Writes) {
            for &name in &self.uses_known(giver).names {
                let value = self.assignment_of(name).unwrap_or(name);
                let found = self.used_at(value);
                let is_its_own = found.links.is_empty();
                let whole = self.type_of_value(value);
                let whole = self.get_widened_type(whole);
                let (holds, _) = self.holds_of(found, giver, whole);
                let within = (is_its_own && is_written_through(ast, name))
                    .then(|| self.get_control_flow_container(name));
                writes.extend(holds.into_iter().map(|hold| Rewriter { hold, within }));
            }
            let mut known = FxHashSet::default();
            writes.retain(|write| known.insert(write.clone()));
        }
        let writes: Rc<[_]> = Rc::from(writes);
        let known = &mut self.strict_check.objects.given_writes;
        known.insert(giver, Rc::clone(&writes));
        writes
    }

    /// The widened type of what the assignments of `variable` give it.
    fn type_of_values_given(&mut self, variable: SymbolId) -> TypeId {
        let ast = self.ast;
        let uses = self.uses_known(variable);
        let mut types = Vec::with_capacity(uses.assigned.len());
        for &(assignment, _) in &uses.assigned {
            let own = self.type_of_value(assignment.right(ast));
            types.push(self.get_widened_type(own));
        }
        self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL)
    }

    /// The variables whose value `variable` is given, or has within, each with what
    /// `variable` is of its value; none where they are more than [`LINKS`].
    fn givers_followed(&mut self, variable: SymbolId) -> Option<Vec<(SymbolId, Link)>> {
        let mut givers: Vec<(SymbolId, Link)> = Vec::new();
        let mut seen = FxHashSet::default();
        let mut pending: Vec<(SymbolId, Option<Link>)> = vec![(variable, None)];
        while let Some((at, to_variable)) = pending.pop() {
            for (giver, link) in self.givers_of(at).iter() {
                let link = match &to_variable {
                    Some(to_variable) => link.followed_by(to_variable),
                    None => Some(link.clone()),
                };
                let Some(link) = link else { continue };
                if *giver == variable || !seen.insert((*giver, link.clone())) {
                    continue;
                }
                if seen.len() > LINKS || link.is_too_deep() {
                    return None;
                }
                givers.push((*giver, link.clone()));
                pending.push((*giver, Some(link)));
            }
        }
        Some(givers)
    }

    /// The variables that a statement which names `variable` gives it the value of, or puts
    /// that within what it holds.
    pub(super) fn givers_of(&mut self, variable: SymbolId) -> Rc<[(SymbolId, Link)]> {
        if let Some(known) = self.strict_check.objects.givers.get(&variable) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut givers = Vec::new();
        let mut looked_at = FxHashSet::default();
        let mut roots = Vec::new();
        let declaration = self.sym(variable).value_declaration;
        if declaration.is_some() {
            roots.push(get_root_declaration(ast, declaration));
        }
        roots.extend(self.uses_known(variable).names.iter().copied());
        for root in roots {
            let top = outermost_expression(ast, root);
            if looked_at.insert(top)
                && let Some(given) = self.given_within(top).get(&variable)
            {
                givers.extend(given.iter().cloned());
            }
        }
        let givers: Rc<[_]> = Rc::from(givers);
        let known = &mut self.strict_check.objects.givers;
        known.insert(variable, Rc::clone(&givers));
        givers
    }

    /// By variable, those that the expression, the declaration or the loop's head `top`
    /// gives it the value of.
    fn given_within(&mut self, top: Node) -> Rc<Given> {
        if let Some(known) = self.strict_check.objects.given_within.get(&top) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut given = Given::default();
        // (A loop's own body is none of its expressions.)
        let mut pending = if top.kind(ast) == SyntaxKind::ForOfStatement {
            vec![top.initializer(ast), top.expression(ast)]
        } else {
            vec![top]
        };
        while let Some(node) = pending.pop() {
            if is_function_like(ast, node) || is_class_like(ast, node) {
                continue;
            }
            if node.kind(ast) == SyntaxKind::Identifier && self.is_a_use(node) {
                let giver = self.get_resolved_symbol(node);
                if giver.is_some() && self.sym(giver).flags.intersects(SymbolFlags::VARIABLE) {
                    let value = self.assignment_of(node).unwrap_or(node);
                    for link in self.used_at(value).links {
                        if link.variable != giver {
                            given.entry(link.variable).or_default().push((giver, link));
                        }
                    }
                }
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        let given = Rc::new(given);
        let known = &mut self.strict_check.objects.given_within;
        known.insert(top, Rc::clone(&given));
        given
    }
}

/// Whether the use `name` of a variable is the target of a write, or of one of a part of
/// what it holds.
fn is_written_through(ast: &Ast, name: Node) -> bool {
    target_within(ast, name).is_some()
}

/// The expression or the declaration that `node` is a part of, below its statement, or the
/// `for…of` whose head it is in.
fn outermost_expression(ast: &Ast, node: Node) -> Node {
    let mut top = node;
    loop {
        let around = top.parent(ast);
        if around.is_nil() || is_function_like(ast, around) {
            return top;
        }
        match around.kind(ast) {
            SyntaxKind::ForOfStatement => return around,
            _ if is_statement(ast, around) => return top,
            _ => top = around,
        }
    }
}
