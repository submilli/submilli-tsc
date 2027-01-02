//! Which of the values that a program gives a variable, or a field, a read of it may meet
//! (PRF-416, I-3716, I-3718; D-2010, D-2011): `let c = (o = []); if (w) c = (b = []);`
//! holds the array of `o` or that of `b` past the `if`, and that of `o` alone before it.
//!
//! TypeScript's type of each of the two is a `never[]`, so that its flow does not tell them
//! apart. This module walks the same flow back from the read to the declaration and the
//! assignments that reach it ([`Checker::places_met`]). What no walk tells is met by every
//! read: a value that another function gives, for that may run between the two, and each of
//! them where the read is in another function that runs at no known time.
//!
//! A class's field of no written type is one holder for all its instances, as its type is.
//!
//! What it does not own: who holds the empty arrays of a value ([`super::held_empties`]),
//! and how each reader is related to the holder ([`super::empty_reads`]).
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

use super::held_empties::HeldPart;
use super::joint_types::Part;
use super::pattern_values::{Wanted, is_a_rest};
use super::put_values::put_of;
use super::shared_parts::is_a_default;
use super::written_values::{past_transparent, returns_as_written};
use crate::checker::work::FLOW_STEPS;
use crate::prelude::*;
use std::cell::OnceCell;

/// Most nodes of the flow that one read is walked back through. Past them it may meet any
/// value of the variable.
const STEPS: usize = 1 << 16;

/// Most places of a variable's values that are told apart: of one with more, none is told.
const PLACES: usize = 1024;

/// Most values that one of an assignment to a member is followed through, and how deep.
const STEPS_OF_ONE: usize = 1024;
const DEPTH: usize = 64;

/// What the reads of a program's variables meet.
#[derive(Default)]
pub(super) struct MetValues {
    /// By variable that is assigned again: what gives it a value; none where that is not all
    /// known.
    given: FxHashMap<Node, Option<Rc<Given>>>,
    /// By what is read, and the node of the flow that a read of it is at: those that it meets.
    met: FxHashMap<(Read, FlowNodeId), Rc<[Node]>>,
    /// By the same, where no other variable is being followed: the places that hold an empty
    /// array of these; and at no node, of each of its values.
    held: FxHashMap<(Node, FlowNodeId), Rc<[HeldPart]>>,
    /// Whether the program writes an empty array that no variable and no assignment takes.
    is_any_unnamed: OnceCell<bool>,
}

impl MetValues {
    /// Forgets the places of what reads meet, but not what they meet.
    pub(super) fn forget_what_is_held(&mut self) {
        self.held.clear();
    }
}

/// What is read where a walk of the flow starts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Read {
    /// The variable of this declaration.
    Variable(Node),
    /// The member of this number ([`super::assigned_members`]).
    Member(usize),
}

/// What an assignment on the way back from a read leaves of what was there before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Leaves {
    Nothing,
    /// The value that was there, which the read may meet too.
    TheValue,
    /// What the member had where its object was made, and nothing that the flow assigned it since:
    /// another name of the object may have given it another value.
    AsMade,
    /// Nothing, and the assignment is of what the member is a part of: the read meets what that
    /// has, as where the function starts.
    TheWhole,
}

/// What gives a variable, or a member, a value.
pub(super) struct Given {
    /// Its declaration and the targets of its assignments, in the order of the program.
    pub(super) places: Vec<Node>,
    known: FxHashMap<Node, Leaves>,
    /// Those in other functions than the one it is declared in, which a read may meet at any time.
    elsewhere: Vec<Node>,
    /// Those in the tests of a `switch`'s cases, which the flow past it does not go through.
    in_tests: Vec<Node>,
    /// Those of a member that an earlier call of the function may have run: a read meets them
    /// where its function starts.
    before_the_start: Vec<Node>,
    /// Those that a call puts in a container ([`super::put_values`]), by the place of the call, in
    /// the order of that.
    put: Vec<(i32, i32, Node)>,
}

impl Given {
    /// What gives a member a value in the function that reads it, where `known` says what each
    /// leaves, and nothing else does; its first place, `whole`, is what the member is a part of.
    pub(super) fn of_a_member(ast: &Ast, whole: Node, known: FxHashMap<Node, Leaves>) -> Self {
        let mut places: Vec<Node> = known
            .iter()
            .filter(|&(_, &leaves)| leaves != Leaves::TheWhole)
            .map(|(&place, _)| place)
            .collect();
        places.sort_unstable_by_key(|place| place.pos(ast));
        let in_a_test = |place: &Node| is_in_the_test_of_a_case(ast, *place);
        let in_tests = places.iter().copied().filter(in_a_test).collect();
        let mut put: Vec<(i32, i32, Node)> = (places.iter())
            .filter_map(|&place| {
                let call = put_of(ast, place)?.call;
                Some((call.pos(ast), call.end(ast), place))
            })
            .collect();
        put.sort_unstable_by_key(|&(from, _, _)| from);
        Given {
            places: std::iter::once(whole).chain(places).collect(),
            known,
            elsewhere: Vec::new(),
            in_tests,
            before_the_start: Vec::new(),
            put,
        }
    }

    /// Takes `places` as those that an earlier call of the function may have left.
    pub(super) fn starts_with(&mut self, places: Vec<Node>) {
        self.before_the_start = places;
    }

    /// Whether `place` is one that the flow tells of.
    pub(super) fn has(&self, place: Node) -> bool {
        self.known.contains_key(&place)
    }

    /// Those that the calls put in a container which the node `ran` of the flow stands for: one, or
    /// each of an expression.
    fn put_by(&self, ast: &Ast, ran: Node) -> impl Iterator<Item = Node> + '_ {
        let (from, to) = if self.put.is_empty() || ran.is_nil() {
            (0, 0)
        } else {
            (ran.pos(ast), ran.end(ast))
        };
        let first = self.put.partition_point(|&(at, _, _)| at < from);
        (self.put.iter().skip(first))
            .take_while(move |&&(at, _, _)| at < to)
            .filter(move |&&(_, end, _)| end <= to)
            .map(|&(_, _, place)| place)
    }
}

/// The label before a `finally` that a walk past it goes through by some of its ways alone: those
/// that end where the walk came from, and not by an error.
struct LabelLeft {
    label: FlowNodeId,
    ways: Vec<FlowNodeId>,
    /// The one of a `finally` around it, which the walk is to meet after it.
    outer: usize,
}

/// A walk of the flow back to what gives a value.
#[derive(Clone, Copy)]
struct Walk {
    /// The name or the access that it starts from, and what that reads; none where it starts from
    /// the ends of a function.
    read: Option<(Node, Read)>,
    /// The function that it starts in, and the one that the value is made or given in.
    inside: Node,
    home: Node,
    /// The variable that is read, where one is.
    symbol: SymbolId,
}

impl Checker<'_> {
    /// The places that hold an empty array of what `read`, a name of the variable that
    /// `declaration` declares and that something assigns again, may have there.
    pub(super) fn empties_met(&mut self, read: Node, declaration: Node) -> Rc<[HeldPart]> {
        let Some(given) = self.places_given(declaration) else {
            return Rc::from([]);
        };
        // (That of each of its values is kept at no node of the flow.)
        let flow = get_flow_node_of_node(self.ast, read);
        if let Some(known) = self.held_known(declaration, flow) {
            return known;
        }
        let of_each = self.held_known(declaration, FlowNodeId::NIL);
        // (Most variables are given no such array at all: no flow is asked of them.)
        let is_any = match &of_each {
            Some(known) => !known.is_empty(),
            None => given
                .places
                .iter()
                .any(|&place| !self.empties_declared(place).is_empty()),
        };
        let met = if is_any {
            self.places_met(read, Read::Variable(declaration), &given)
        } else {
            Rc::from([])
        };
        let is_of_each = !is_any || met.len() == given.places.len();
        let found = match of_each {
            Some(known) if is_of_each => known,
            _ => Rc::from(self.empties_of_the_places(&met)),
        };
        if !self.is_following() {
            let held = &mut self.strict_check.met_values.held;
            held.insert((declaration, flow), Rc::clone(&found));
            if is_of_each {
                held.insert((declaration, FlowNodeId::NIL), Rc::clone(&found));
            }
        }
        found
    }

    /// What [`Checker::empties_met`] found before of the variable of `declaration`, at `flow`.
    fn held_known(&self, declaration: Node, flow: FlowNodeId) -> Option<Rc<[HeldPart]>> {
        let held = &self.strict_check.met_values.held;
        held.get(&(declaration, flow)).cloned()
    }

    /// The places that hold an empty array of the values that `places` give, each once.
    fn empties_of_the_places(&mut self, places: &[Node]) -> Vec<HeldPart> {
        let mut found = Vec::new();
        let mut known: FxHashSet<HeldPart> = FxHashSet::default();
        for &place in places {
            for held in self.empties_declared(place).iter() {
                if known.insert(held.clone()) {
                    found.push(held.clone());
                }
            }
        }
        found
    }

    /// What gives the variable of `declaration` a value.
    pub(super) fn places_given(&mut self, declaration: Node) -> Option<Rc<Given>> {
        if let Some(known) = self.strict_check.met_values.given.get(&declaration) {
            return known.clone();
        }
        let ast = self.ast;
        let home = function_around(ast, declaration);
        let found = self.find_places_given(declaration).map(|places| {
            let those = |is_one: &dyn Fn(Node) -> bool| {
                places
                    .iter()
                    .copied()
                    .filter(|&place| is_one(place))
                    .collect()
            };
            Rc::new(Given {
                known: places
                    .iter()
                    .map(|&place| (place, left_by_an_assignment(ast, place)))
                    .collect(),
                elsewhere: those(&|place| function_around(ast, place) != home),
                in_tests: those(&|place| is_in_the_test_of_a_case(ast, place)),
                before_the_start: Vec::new(),
                put: Vec::new(),
                places,
            })
        });
        let given = &mut self.strict_check.met_values.given;
        given.insert(declaration, found.clone());
        found
    }

    /// See [`Checker::places_given`].
    fn find_places_given(&mut self, declaration: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let name = declaration.name(ast);
        if name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.get_symbol_of_declaration(declaration);
        let text = name.text_name(ast);
        let mut places = vec![declaration];
        for scope in self.scopes_that_name(declaration) {
            for named in self.named_within(scope, &text) {
                let parent = named.parent(ast);
                // (A `var` may be declared twice.)
                if parent != declaration
                    && is_declared_by(ast, parent, named)
                    && self.get_symbol_of_declaration(parent) == symbol
                {
                    places.push(parent);
                    continue;
                }
                let target = self.hook_marked_target(named);
                if get_assignment_target_kind(ast, target) == AssignmentKind::NONE {
                    continue;
                }
                // (A name in the module of an `export let` is of a symbol of its own.)
                let assigned = self.get_resolved_symbol(named);
                if self.get_export_symbol_of_value_symbol_if_exported(assigned) == symbol {
                    places.push(named);
                }
                if places.len() > PLACES {
                    return None;
                }
            }
        }
        Some(places)
    }

    /// What may name the variable of `declaration` as the target of an assignment: the scope that
    /// it is declared in, or each file, where that is a script's, whose variables are all of one.
    fn scopes_that_name(&self, declaration: Node) -> Vec<Node> {
        let ast = self.ast;
        let root = get_root_declaration(ast, declaration);
        let is_of_a_block = root.kind(ast) == SyntaxKind::VariableDeclaration
            && get_combined_node_flags(ast, root).intersects(NodeFlags::BLOCK_SCOPED);
        let mut scope = if is_of_a_block {
            get_enclosing_block_scope_container(ast, root)
        } else {
            find_ancestor(ast, root.parent(ast), |around| {
                is_function_like(ast, around)
                    || matches!(
                        around.kind(ast),
                        SyntaxKind::SourceFile
                            | SyntaxKind::ModuleBlock
                            | SyntaxKind::ClassStaticBlockDeclaration
                    )
            })
        };
        // (A namespace may be declared in more than one.)
        if scope.is_nil() || scope.kind(ast) == SyntaxKind::ModuleBlock {
            scope = get_source_file_of_node(ast, declaration);
        }
        if scope.kind(ast) == SyntaxKind::SourceFile && !is_external_module(ast, scope) {
            self.files.iter().copied().collect()
        } else {
            vec![scope]
        }
    }

    /// Those of `given`, the places that give what `read` reads, `of`, a value, whose value it may
    /// meet.
    pub(super) fn places_met(&mut self, read: Node, of: Read, given: &Given) -> Rc<[Node]> {
        let flow = get_flow_node_of_node(self.ast, read);
        if flow.is_nil() {
            return Rc::from(given.places.as_slice());
        }
        let key = (of, flow);
        if let Some(known) = self.strict_check.met_values.met.get(&key) {
            return Rc::clone(known);
        }
        let met = match self.walk_to_the_places(read, of, given) {
            Some(met) => Rc::from(met),
            None => Rc::from(given.places.as_slice()),
        };
        self.strict_check
            .met_values
            .met
            .insert(key, Rc::clone(&met));
        met
    }

    /// See [`Checker::places_met`]; none where `read` may meet each of them.
    fn walk_to_the_places(&mut self, read: Node, of: Read, given: &Given) -> Option<Vec<Node>> {
        let ast = self.ast;
        let &whole = given.places.first()?;
        let inside = function_around(ast, read);
        // (A member is asked for in the function that reads it alone.)
        let (home, symbol) = match of {
            Read::Variable(declaration) => (
                function_around(ast, declaration),
                self.get_symbol_of_declaration(declaration),
            ),
            Read::Member(_) => (inside, SymbolId::NIL),
        };
        if matches!(of, Read::Variable(_))
            && (get_source_file_of_node(ast, read) != get_source_file_of_node(ast, whole)
                || inside != home && !self.is_past_each_assignment(symbol, inside))
        {
            return None;
        }
        // (What a function gives that is not the one read in, it may give at any time.)
        let mut met: FxHashSet<Node> = given.elsewhere.iter().copied().collect();
        let walk = Walk {
            read: Some((read, of)),
            inside,
            home,
            symbol,
        };
        self.walk_back(walk, &[get_flow_node_of_node(ast, read)], given, &mut met)?;
        let mut met: Vec<Node> = met.into_iter().collect();
        met.sort_unstable_by_key(|place| (get_source_file_of_node(ast, *place), place.pos(ast)));
        Some(met)
    }

    /// Those of `given`, which give a member of a value that the function `inside` reads, that the
    /// flow leads from to one of its nodes `from`; none where it may be each.
    pub(super) fn walk_from_the_ends(
        &mut self,
        inside: Node,
        from: &[FlowNodeId],
        given: &Given,
    ) -> Option<FxHashSet<Node>> {
        let mut met = FxHashSet::default();
        let walk = Walk {
            read: None,
            inside,
            home: inside,
            symbol: SymbolId::NIL,
        };
        self.walk_back(walk, from, given, &mut met)?;
        Some(met)
    }

    /// Adds to `met` those of `given` that the flow leads from to one of its nodes `from`; none
    /// where that may be each.
    fn walk_back(
        &mut self,
        walk: Walk,
        from: &[FlowNodeId],
        given: &Given,
        met: &mut FxHashSet<Node>,
    ) -> Option<()> {
        let ast = self.ast;
        let &whole = given.places.first()?;
        let mut inside = walk.inside;
        // (The first is none.)
        let mut left: Vec<LabelLeft> = Vec::new();
        let mut known_left: FxHashMap<(FlowNodeId, usize), usize> = FxHashMap::default();
        let mut seen: FxHashSet<(FlowNodeId, usize)> = FxHashSet::default();
        let mut pending: Vec<(FlowNodeId, usize)> = from.iter().map(|&flow| (flow, 0)).collect();
        while let Some((flow, within)) = pending.pop() {
            if flow.is_nil() || !seen.insert((flow, within)) {
                continue;
            }
            self.spend(FLOW_STEPS);
            if seen.len() > STEPS || self.out_of_work() {
                return None;
            }
            // (A read before this one went on from here.)
            if within == 0
                && let Some((_, of)) = walk.read
                && let Some(known) = self.strict_check.met_values.met.get(&(of, flow))
            {
                met.extend(known.iter().copied());
                if met.len() == given.places.len() {
                    return None;
                }
                continue;
            }
            let data = flow.get_flow(ast);
            let flags = data.flags;
            if flags.intersects(FlowFlags::UNREACHABLE) || self.ends_there(data) {
                continue;
            }
            if flags.intersects(FlowFlags::START) {
                if inside == walk.home {
                    // (A parameter has its value where its function starts.)
                    met.insert(whole);
                    met.extend(given.before_the_start.iter().copied());
                    continue;
                }
                // (A function that is past each assignment reads what was there where it is
                // written; one that is declared may be called before that.)
                if data.node.is_nil() {
                    return None;
                }
                inside = function_around(ast, data.node);
                if inside != walk.home && !self.is_past_each_assignment(walk.symbol, inside) {
                    return None;
                }
                pending.push((data.node.flow_node(ast), 0));
                continue;
            }
            if flags.intersects(FlowFlags::REDUCE_LABEL) {
                let inner = match known_left.get(&(flow, within)) {
                    Some(&known) => known,
                    None => {
                        let (&label, ways) = data.antecedents.split_first()?;
                        left.push(LabelLeft {
                            label,
                            ways: ways.to_vec(),
                            outer: within,
                        });
                        known_left.insert((flow, within), left.len());
                        left.len()
                    }
                };
                pending.push((data.antecedent, inner));
                continue;
            }
            if let Some(taken) = within.checked_sub(1).and_then(|at| left.get(at))
                && taken.label == flow
            {
                pending.extend(taken.ways.iter().map(|&way| (way, taken.outer)));
                continue;
            }
            if flags.intersects(FlowFlags::SUBMILLI_CASE_WRITES) {
                // (The tests that the `switch` went through may have assigned it: O-187.)
                let writes =
                    (walk.read).is_none_or(|(read, _)| self.case_test_writes(read, data).is_some());
                if writes {
                    met.extend(given.in_tests.iter().copied());
                }
            } else if flags.intersects(FlowFlags::ASSIGNMENT) {
                let place = past_marks(ast, data.node);
                if let Some(&leaves) = given.known.get(&place) {
                    let is_of_the_whole = leaves == Leaves::TheWhole;
                    met.insert(if is_of_the_whole { whole } else { place });
                    if leaves == Leaves::AsMade {
                        met.insert(whole);
                    }
                    if leaves != Leaves::TheValue {
                        continue;
                    }
                }
            }
            if flags.intersects(FlowFlags::BRANCH_LABEL) {
                met.extend(given.put_by(ast, data.node));
            }
            pending.push((data.antecedent, within));
            // (Of any other node these are no nodes, as the numbers of a `switch`'s clauses.)
            if flags.intersects(FlowFlags::BRANCH_LABEL | FlowFlags::LOOP_LABEL) {
                pending.extend(data.antecedents.iter().map(|&before| (before, within)));
            }
        }
        Some(())
    }

    /// Whether the function `inside` runs past each assignment of the variable `symbol`, where
    /// TypeScript knows them: not those of one that is exported, or a script's.
    fn is_past_each_assignment(&mut self, symbol: SymbolId, inside: Node) -> bool {
        self.is_parameter_or_mutable_local_variable(symbol)
            && self.is_past_last_assignment(symbol, inside)
    }

    /// Whether the program never goes on from the node `data` of the flow: a call that gives
    /// `never`, or what is left of a `switch` that has a case for each value.
    fn ends_there(&mut self, data: &FlowNode) -> bool {
        if data.flags.intersects(FlowFlags::CALL) {
            let signature = self.get_effects_signature(data.node);
            return signature.is_some() && {
                let given = self.get_return_type_of_signature(signature);
                self.ty(given).flags.intersects(TypeFlags::NEVER)
            };
        }
        if data.flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            let clause = data.as_flow_switch_clause_data(self.ast);
            return clause.clause_start == clause.clause_end
                && self.is_exhaustive_switch_statement(clause.switch_statement);
        }
        false
    }

    /// Adds the places that hold an empty array of what `target`, one of an assignment that
    /// gives a variable a value, or a loop's, takes.
    pub(super) fn empties_of_a_target(
        &mut self,
        target: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        let mut whole = self.hook_marked_target(target);
        while whole.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            whole = whole.parent(ast);
        }
        let assignment = whole.parent(ast);
        let is_given_alone = assignment.kind(ast) == SyntaxKind::BinaryExpression
            && assignment.left(ast) == whole
            && !is_a_default(ast, assignment);
        if is_given_alone {
            if !self.is_aliasing_assignment(assignment) {
                self.empties_of_an_operation(assignment, (steps, depth), found);
                return;
            }
            self.empties_of(assignment.right(ast), (steps, depth), found);
            return;
        }
        // (The default of its own, in a pattern.)
        let default = if is_given_alone_by_a_default(ast, whole) {
            assignment.right(ast)
        } else if assignment.kind(ast) == SyntaxKind::ShorthandPropertyAssignment {
            assignment.object_assignment_initializer(ast)
        } else {
            Node::NIL
        };
        if default.is_some() {
            self.empties_of(default, (&mut *steps, depth), found);
        }
        let Some(parts) = self.values_taken(target, Wanted::All) else {
            return;
        };
        for part in parts.iter() {
            if is_a_rest(ast, target) {
                if let Some((from, steps)) = part.before_a_rest() {
                    found.extend(self.empties_left(target, (part.value, steps), from));
                }
                continue;
            }
            let (way, is_whole) = self.way_unwritten(&part.unwritten);
            if !is_whole {
                continue;
            }
            let of = self.type_of_value(part.value);
            found.extend(self.empties_of_fields(of, &way));
            let mut held = Vec::new();
            self.empties_of(part.value, (&mut *steps, depth), &mut held);
            for held in held {
                found.extend(self.part_held(&held, &way));
            }
        }
    }

    /// The places that hold an empty array of what `target`, of an assignment to a member or an
    /// element, takes.
    pub(super) fn empties_given_to(&mut self, target: Node) -> Vec<HeldPart> {
        let mut found = Vec::new();
        self.empties_of_a_target(target, (&mut { STEPS_OF_ONE }, DEPTH), &mut found);
        found
    }

    /// The places that hold an empty array of the part `way` of a value of the type `ty`, by the
    /// class's field that the way leads through: one of no written type.
    pub(super) fn empties_of_fields(&mut self, ty: TypeId, way: &[Option<Part>]) -> Vec<HeldPart> {
        let mut found = Vec::new();
        let mut ty = ty;
        for (position, part) in way.iter().enumerate() {
            let Some(Part::Member(name)) = part else {
                return found;
            };
            if ty.is_nil() {
                return found;
            }
            let object = self.get_non_nullable_type(ty);
            let object = self.get_apparent_type(object);
            let property = self.get_property_of_type(object, name);
            if property.is_nil() {
                return found;
            }
            let field = self.sym(property).value_declaration;
            if is_a_field_of_no_type(self.ast, field) || is_a_getter_of_no_type(self.ast, field) {
                let beyond = way.get(position.saturating_add(1)..).unwrap_or_default();
                let held = self.empties_of_a_field(field);
                found.extend(held.iter().filter_map(|held| self.part_held(held, beyond)));
                return found;
            }
            ty = self.get_type_of_symbol(property);
        }
        found
    }

    /// The places that hold an empty array of `field`, of a class: of its initializer, or of what
    /// a getter returns, and of each assignment to it.
    pub(super) fn empties_of_a_field(&mut self, field: Node) -> Vec<HeldPart> {
        let mut held = self.empties_declared(field).to_vec();
        if is_a_field_of_no_type(self.ast, field) {
            let given = self.assignments_of_a_field(field);
            held.extend(self.empties_of_the_members(&given));
        }
        held
    }

    /// The type of the value that the pattern of `declaration`, a variable's or a parameter's,
    /// takes apart: nil where it is not told.
    pub(super) fn type_taken_apart(&mut self, declaration: Node) -> TypeId {
        let ast = self.ast;
        let written = declaration.type_(ast);
        if written.is_some() {
            return self.get_type_from_type_node(written);
        }
        if declaration.kind(ast) == SyntaxKind::Parameter {
            let symbol = self.get_symbol_of_declaration(declaration);
            return self.get_type_of_symbol(symbol);
        }
        let value = declaration.initializer(ast);
        if value.is_some() {
            return self.type_of_value(value);
        }
        let turn = declaration.parent(ast).parent(ast);
        if turn.kind(ast) != SyntaxKind::ForOfStatement {
            return TypeId::NIL;
        }
        let over = self.type_of_value(turn.expression(ast));
        if over.is_some() {
            self.type_of_a_step(over)
        } else {
            over
        }
    }

    /// Whether the program writes an empty array that a class's field, a loop, a collection or the
    /// callback of a method takes, which is no value of a variable's or of an assignment's (I-3718).
    pub(super) fn is_any_unnamed(&self) -> bool {
        let known = &self.strict_check.met_values.is_any_unnamed;
        *known.get_or_init(|| {
            let ast = self.ast;
            let is_written =
                |file: &Node| !with_source_file_info(ast, *file, |info| info.is_declaration_file);
            let mut pending: Vec<Node> = self.files.iter().copied().filter(is_written).collect();
            while let Some(node) = pending.pop() {
                if is_empty_array_literal(ast, node) && is_unnamed(ast, node) {
                    return true;
                }
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
            false
        })
    }
}

/// The function, or what else has a flow of its own, that `node` runs in: one that is called
/// where it is written is a part of what is around it.
pub(super) fn function_around(ast: &Ast, node: Node) -> Node {
    find_ancestor(ast, node.parent(ast), |around| {
        let is_run_there = get_immediately_invoked_function_expression(ast, around).is_some()
            && !get_function_flags(ast, around)
                .intersects(FunctionFlags::ASYNC | FunctionFlags::GENERATOR);
        is_function_like(ast, around) && !is_run_there
            || matches!(
                around.kind(ast),
                SyntaxKind::SourceFile | SyntaxKind::ModuleBlock | SyntaxKind::PropertyDeclaration
            )
    })
}

/// Whether `place` is written in the test of a `case`.
fn is_in_the_test_of_a_case(ast: &Ast, place: Node) -> bool {
    let mut at = place;
    while at.is_some() {
        let around = at.parent(ast);
        if around.is_some()
            && around.kind(ast) == SyntaxKind::CaseClause
            && around.expression(ast) == at
        {
            return true;
        }
        at = around;
    }
    false
}

/// Whether `target` is the one of a pattern's that a default is written for.
fn is_given_alone_by_a_default(ast: &Ast, target: Node) -> bool {
    let around = target.parent(ast);
    around.kind(ast) == SyntaxKind::BinaryExpression
        && around.left(ast) == target
        && is_a_default(ast, around)
}

/// Whether `declaration` declares the variable of the name `name`.
fn is_declared_by(ast: &Ast, declaration: Node, name: Node) -> bool {
    matches!(
        declaration.kind(ast),
        SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
    ) && declaration.name(ast) == name
}

/// Whether `field` declares a class's field, or a parameter that is one, whose type TypeScript
/// takes from its value, or from what the constructor assigns to it.
pub(super) fn is_a_field_of_no_type(ast: &Ast, field: Node) -> bool {
    field.is_some()
        && (field.kind(ast) == SyntaxKind::PropertyDeclaration
            || field.kind(ast) == SyntaxKind::Parameter
                && is_parameter_property_declaration(ast, field, field.parent(ast))
                && field.initializer(ast).is_some())
        && field.type_(ast).is_nil()
}

/// Whether `member` is a getter whose type TypeScript takes from what it returns.
pub(super) fn is_a_getter_of_no_type(ast: &Ast, member: Node) -> bool {
    member.is_some()
        && member.kind(ast) == SyntaxKind::GetAccessor
        && returns_as_written(ast, member)
}

/// What an assignment of the flow writes, past what its target is written in.
pub(super) fn past_marks(ast: &Ast, target: Node) -> Node {
    let mut at = target;
    while at.is_some()
        && matches!(
            at.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
        )
    {
        at = at.expression(ast);
    }
    at
}

/// What the assignment to `place` leaves of what was there.
fn left_by_an_assignment(ast: &Ast, place: Node) -> Leaves {
    if keeps_the_value_before(ast, place) {
        Leaves::TheValue
    } else {
        Leaves::Nothing
    }
}

/// Whether the assignment to `place` may leave the value that was there (`??=`).
pub(super) fn keeps_the_value_before(ast: &Ast, place: Node) -> bool {
    let mut at = place;
    while past_marks(ast, at.parent(ast)) == place {
        at = at.parent(ast);
    }
    let assignment = at.parent(ast);
    assignment.kind(ast) == SyntaxKind::BinaryExpression
        && assignment.left(ast) == at
        && matches!(
            assignment.operator_token(ast).kind(ast),
            SyntaxKind::QuestionQuestionEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
        )
}

/// Whether the empty array literal `literal` is, or is a part of, the value of a class's
/// field of no written type, what a loop goes over, what a collection is made with, or what a method
/// is called on.
fn is_unnamed(ast: &Ast, literal: Node) -> bool {
    let mut value = literal;
    loop {
        let around = value.parent(ast);
        if around.is_nil() {
            return false;
        }
        match around.kind(ast) {
            SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::SpreadElement
            | SyntaxKind::SpreadAssignment
            | SyntaxKind::ConditionalExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression => value = around,
            SyntaxKind::PropertyDeclaration | SyntaxKind::Parameter => {
                return is_a_field_of_no_type(ast, around);
            }
            // (A collection has what it is made with.)
            SyntaxKind::NewExpression => return true,
            SyntaxKind::ForOfStatement | SyntaxKind::PropertyAccessExpression => {
                return past_transparent(ast, around.expression(ast))
                    == past_transparent(ast, value);
            }
            _ => return false,
        }
    }
}
