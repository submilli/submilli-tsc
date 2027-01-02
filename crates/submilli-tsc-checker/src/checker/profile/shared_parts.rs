//! Who else holds a part that a pattern's target takes (PRF-372, D-1913):
//! `({ x: a, x: b } = { x: ["a"] })`, and `const c = ({ x: a } = { x: ["a"] })`.
//!
//! Rows `array-invariance` (O-20) and `writable-member-invariance` (O-21) relate a
//! literal as its site's alone. The part of one that a pattern's target takes
//! is that target's alone only where no other place of the same assignment
//! has it, and there are two kinds of these:
//!
//! - another target whose way through the pattern may lead to the same part
//!   ([`Pattern::may_meet`]): two properties of one name, one of a computed name
//!   beside any other, and what is within them. The elements of an array
//!   pattern, and a rest beside the properties it leaves out, never share one;
//! - the use of the assignment's own value, at the type TypeScript gives the
//!   value ([`Checker::parts_used_of`]). A statement's, a condition's or a `void`
//!   function's is dropped.
//!
//! This module finds them ([`Checker::other_holders`]). The target then takes
//! the value where the value's own type serves, as of any that another place
//! holds, or where one type serves all of its holders
//! ([`Checker::place_of_all`]), as for a `const` that several places read
//! ([`super::joint_types`]). A member that such a type adds to the value's own need
//! not be listed by the other holders, as a `const`'s reads must: one that does
//! not list it gives it to no place that does (row `optional-member-width`).
//!
//! What it does not own: which values a target takes ([`super::pattern_values`]);
//! and a rest's target, a new array or object that its own type tells of.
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

use super::joint_types::Part;
use super::member_variance::ValueHold;
use super::pattern_values::{Own, Step, Wanted, is_a_rest, is_in_a_pattern, is_pattern, level_of};
use super::relations::{Outcome, Undecided};
use super::written_values::{member_name, past_transparent};
use crate::prelude::*;

/// Most holders, and values around or within one, that are met for one value of
/// a target: past it the value is taken to be held at its own type.
const STEPS: usize = 16_384;

/// A way through a value, from the outside in; none for a member of a name that
/// is not known.
pub(super) type Way = Vec<Option<Part>>;

/// Who else may hold what a target takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sharing {
    /// No one.
    Alone,
    /// The value of the pattern's assignment.
    Used,
    /// Another target, and the assignment's value where it is used.
    Contested,
}

/// The parts of a value that the patterns it goes on to take ([`Checker::part_that_goes_on`]).
#[derive(Default)]
pub(super) struct Uses {
    /// Those of assignments, whose targets' own sites relate them.
    by_targets: Vec<Way>,
    /// Those of a declaration's names.
    pub(super) by_names: Vec<Way>,
    /// The value of that declaration.
    pub(super) declared: Option<Node>,
    /// Whether one of those names is a rest's, a new object or array of the parts.
    pub(super) has_a_rest: bool,
}

/// What the sites of a program asked.
#[derive(Default)]
pub(super) struct SharedParts {
    /// By target of a pattern: the type that its site relates its part to.
    pub(super) targets: FxHashMap<Node, TypeId>,
    /// By pattern: the outermost one it is of.
    outermost: FxHashMap<Node, Option<Node>>,
    /// By outermost pattern: whether the syntax says that no other place holds
    /// a part of it.
    alone: FxHashMap<Node, bool>,
    /// By outermost pattern: what is known of it.
    patterns: FxHashMap<Node, Rc<Pattern>>,
    /// By outermost pattern: who takes each value.
    takers: FxHashMap<Node, Rc<Takers>>,
    /// By value that a function returns: whether a caller may see what it is.
    seen_results: FxHashMap<Node, bool>,
}

/// An outermost pattern: its targets that others may meet, and what becomes of
/// its assignment's value.
#[derive(Default)]
struct Pattern {
    /// The value of its assignment; none of a loop's.
    value: Option<Node>,
    /// The parts of that value that its use may hold.
    uses: Vec<Way>,
    parts: Vec<PatternPart>,
    /// The targets that another one may meet, each with its part.
    contested: FxHashMap<Node, usize>,
}

/// A property or an element of a pattern.
struct PatternPart {
    /// The one that the pattern it is of is the target of.
    around: Option<usize>,
    depth: usize,
    key: Key,
}

/// Which part of its value a part of a pattern takes.
#[derive(PartialEq, Eq)]
enum Key {
    Named(Name),
    /// The member of a name that is not known.
    Unknown,
    /// An element, or what the parts beside it leave: no other's.
    Own,
}

/// How a place holds a value.
#[derive(Clone)]
enum Holder {
    /// At this type.
    At(TypeId),
    /// At the type that TypeScript gives the value.
    Own,
    /// Its members but those of these names, or its elements, in a value of its own,
    /// each at the type that TypeScript gives it.
    Copy(Rc<FxHashSet<Name>>),
    /// This part of it alone, of a value of this type, as this says.
    Within(Vec<Part>, TypeId, Box<Holder>),
}

/// The values that the contested targets of a pattern take.
#[derive(Default)]
struct Takers {
    by_value: FxHashMap<Node, Vec<Taker>>,
    /// The values, by where they start.
    values: Vec<(i32, Node)>,
}

/// A target that takes a value, or the part `way` of it.
struct Taker {
    part: usize,
    way: Way,
    /// The type of what it takes.
    of: TypeId,
    holder: Holder,
}

impl Pattern {
    /// Whether the targets `one` and `other` may take one value: where their
    /// ways through the pattern part, both may take the same member.
    fn may_meet(&self, one: usize, other: usize) -> bool {
        let (mut one, mut other) = (one, other);
        while one != other {
            let (Some(left), Some(right)) = (self.parts.get(one), self.parts.get(other)) else {
                return false;
            };
            if left.around == right.around {
                return match (&left.key, &right.key) {
                    (Key::Own, _) | (_, Key::Own) => false,
                    (Key::Unknown, _) | (_, Key::Unknown) => true,
                    (Key::Named(left), Key::Named(right)) => left == right,
                };
            }
            if left.depth >= right.depth {
                let Some(around) = left.around else {
                    return false;
                };
                one = around;
            }
            if right.depth >= left.depth {
                let Some(around) = right.around else {
                    return false;
                };
                other = around;
            }
        }
        false
    }
}

impl Checker<'_> {
    /// Notes `target` as the type of the place `node`, a target that its site
    /// relates its part to.
    pub(super) fn note_pattern_target(&mut self, node: Node, target: TypeId) {
        if level_of(self.ast, node).is_some() {
            self.strict_check.shared_parts.targets.insert(node, target);
        }
    }

    /// Who else may hold what the target `target` takes. The types of names and
    /// of contexts are asked for where the files are checked: until then, a
    /// target that is not surely alone is said to be contested.
    pub(super) fn sharing_of(&mut self, target: Node) -> Sharing {
        let Some(root) = self.outermost_pattern(target) else {
            return Sharing::Alone;
        };
        if !self.strict_check.deciding {
            return if self.is_surely_alone(root) {
                Sharing::Alone
            } else {
                Sharing::Contested
            };
        }
        let pattern = self.pattern_of(root);
        if pattern.contested.contains_key(&target) {
            Sharing::Contested
        } else if pattern.uses.is_empty() {
            Sharing::Alone
        } else {
            Sharing::Used
        }
    }

    /// The outermost pattern that `target` is a part of; none where it is of
    /// none.
    fn outermost_pattern(&mut self, target: Node) -> Option<Node> {
        let ast = self.ast;
        let mut met = Vec::new();
        let mut found = None;
        // (Those past the outermost pattern are literals, of none.)
        let mut within = 0;
        let mut node = target;
        while let Some(level) = level_of(ast, node) {
            if node != target {
                if let Some(&known) = self.strict_check.shared_parts.outermost.get(&node) {
                    if known.is_some() {
                        found = known;
                        within = met.len();
                    }
                    break;
                }
                met.push(node);
            }
            if level.own.is_some() {
                found = Some(node);
                within = met.len();
            }
            let Some(part) = level.part else { break };
            node = part.parent(ast);
        }
        for (depth, node) in met.into_iter().enumerate() {
            let root = found.filter(|_| depth < within);
            self.strict_check.shared_parts.outermost.insert(node, root);
        }
        // (A loop's variable alone takes each element, a value of its own.)
        found.filter(|&root| root != target)
    }

    /// Whether the syntax alone says that no part of the outermost pattern `root`
    /// has another holder.
    fn is_surely_alone(&mut self, root: Node) -> bool {
        if let Some(&known) = self.strict_check.shared_parts.alone.get(&root) {
            return known;
        }
        let ast = self.ast;
        let assignment = root.parent(ast);
        let is_statement = assignment.kind(ast) == SyntaxKind::ForOfStatement || {
            let mut around = assignment.parent(ast);
            while around.is_some() && around.kind(ast) == SyntaxKind::ParenthesizedExpression {
                around = around.parent(ast);
            }
            around.is_some() && around.kind(ast) == SyntaxKind::ExpressionStatement
        };
        let is_alone = is_statement && self.walk_pattern(root).contested.is_empty();
        self.strict_check.shared_parts.alone.insert(root, is_alone);
        is_alone
    }

    /// What is known of the outermost pattern `root`, where the files are checked.
    fn pattern_of(&mut self, root: Node) -> Rc<Pattern> {
        if let Some(known) = self.strict_check.shared_parts.patterns.get(&root) {
            return Rc::clone(known);
        }
        let mut pattern = self.walk_pattern(root);
        // (Each value is checked whole before its parts are asked for, which it keeps: a
        // check of a part asks for the type that the whole pattern gives it.)
        match level_of(self.ast, root).and_then(|level| level.own) {
            Some(Own::Value(value)) => {
                self.type_of_value(value);
                pattern.value = Some(value);
                pattern.uses = self.parts_used_of(root.parent(self.ast));
            }
            Some(Own::ElementsOf(value)) => {
                self.type_of_value(value);
            }
            None => {}
        }
        let pattern = Rc::new(pattern);
        self.strict_check
            .shared_parts
            .patterns
            .insert(root, Rc::clone(&pattern));
        pattern
    }

    /// The parts of the pattern `root`. A computed name is told where the files are
    /// checked; until then it may be any.
    fn walk_pattern(&mut self, root: Node) -> Pattern {
        let ast = self.ast;
        let deciding = self.strict_check.deciding;
        let mut pattern = Pattern::default();
        let mut pending: Vec<(Node, Option<usize>, bool)> = vec![(root, None, false)];
        while let Some((node, around, is_contested)) = pending.pop() {
            let depth = around
                .and_then(|around| pattern.parts.get(around))
                .map_or(0, |part: &PatternPart| part.depth.saturating_add(1));
            let mut found = Vec::new();
            let mut named: FxHashMap<Name, usize> = FxHashMap::default();
            let mut unknown = 0_usize;
            if node.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                let last = node.properties(ast).last();
                for property in node.properties(ast).iter() {
                    if !is_checked_there(ast, property, last) {
                        continue;
                    }
                    let name = if deciding {
                        self.name_it_writes(property)
                    } else {
                        member_name(ast, property)
                    };
                    let key = if property.kind(ast) == SyntaxKind::SpreadAssignment {
                        Key::Own
                    } else if let Some(name) = name {
                        let times = named.entry(name.clone()).or_default();
                        *times = times.saturating_add(1);
                        Key::Named(name)
                    } else {
                        unknown = unknown.saturating_add(1);
                        Key::Unknown
                    };
                    found.push((property, key));
                }
            } else {
                let last = node.elements(ast).last();
                found.extend(
                    node.elements(ast)
                        .iter()
                        .filter(|&element| is_checked_there(ast, element, last))
                        .map(|element| (element, Key::Own)),
                );
            }
            let keyed = named
                .values()
                .fold(unknown, |sum, &times| sum.saturating_add(times));
            for (part, key) in found {
                let is_contested = is_contested
                    || match &key {
                        Key::Named(name) => unknown > 0 || named.get(name).is_some_and(|&n| n > 1),
                        Key::Unknown => keyed > 1,
                        Key::Own => false,
                    };
                let Some(target) = target_of(ast, part) else {
                    continue;
                };
                let at = pattern.parts.len();
                pattern.parts.push(PatternPart { around, depth, key });
                if is_pattern(ast, target) {
                    // (As the pattern's own value is, below.)
                    if deciding
                        && let Some(Own::Value(value)) =
                            level_of(ast, target).and_then(|level| level.own)
                    {
                        self.type_of_value(value);
                    }
                    pending.push((target, Some(at), is_contested));
                } else if is_contested {
                    pattern.contested.insert(target, at);
                }
            }
        }
        pattern
    }

    /// The parts of the value of `assignment`, a pattern's, that what is done with
    /// that value may hold; none where the value is dropped, tested or compared.
    fn parts_used_of(&mut self, assignment: Node) -> Vec<Way> {
        let mut uses = Uses::default();
        if let Some((way, _)) = self.part_that_goes_on(assignment, &mut uses) {
            uses.by_names.push(way);
        }
        uses.by_targets.append(&mut uses.by_names);
        uses.by_targets
    }

    /// The part of the value of `assignment`, or of another expression, that the place it
    /// ends at holds, if one does, and the expression that is there; the parts that the
    /// patterns on the way take are added to `uses`.
    pub(super) fn part_that_goes_on(
        &mut self,
        assignment: Node,
        uses: &mut Uses,
    ) -> Option<(Way, Node)> {
        let ast = self.ast;
        let mut way: Way = Vec::new();
        // Whether no code runs between the assignment and what is read of its value.
        let mut is_read_at_once = true;
        let mut child = assignment;
        loop {
            let parent = child.parent(ast);
            if parent.is_nil() {
                return Some((way, child));
            }
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::NonNullExpression => {}
                SyntaxKind::ExpressionStatement
                | SyntaxKind::VoidExpression
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::SwitchStatement
                | SyntaxKind::CaseClause
                | SyntaxKind::ForInStatement
                | SyntaxKind::IfStatement
                | SyntaxKind::WhileStatement
                | SyntaxKind::DoStatement
                | SyntaxKind::ForStatement => return None,
                // (A tag takes the values of its template; a text none.)
                SyntaxKind::TemplateSpan => {
                    let tagged = parent.parent(ast).parent(ast);
                    let is_tagged = tagged.kind(ast) == SyntaxKind::TaggedTemplateExpression;
                    return is_tagged.then_some((way, child));
                }
                SyntaxKind::ConditionalExpression => {
                    if parent.condition(ast) == child {
                        return None;
                    }
                }
                SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                    // (An object is no way out of the left of an `&&`.)
                    SyntaxKind::CommaToken | SyntaxKind::AmpersandAmpersandToken => {
                        if parent.left(ast) == child {
                            return None;
                        }
                    }
                    SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {}
                    SyntaxKind::EqualsEqualsToken
                    | SyntaxKind::EqualsEqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsToken
                    | SyntaxKind::ExclamationEqualsEqualsToken
                    | SyntaxKind::InstanceOfKeyword
                    | SyntaxKind::InKeyword => return None,
                    SyntaxKind::EqualsToken if parent.right(ast) == child => {
                        // (The assignment is of the same value, whatever its place says.)
                        let place = parent.left(ast);
                        if is_pattern(ast, place) {
                            uses.by_targets.extend(self.parts_named(place, &way));
                            if uses.by_targets.len() > STEPS {
                                return Some((Vec::new(), child));
                            }
                        } else if !self.is_of_unknown(child) {
                            return Some((way, child));
                        }
                        if is_a_default(ast, parent) {
                            return None;
                        }
                    }
                    _ => return Some((way, child)),
                },
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    if parent.expression(ast) == child =>
                {
                    way.push(self.member_accessed(parent));
                    // (An index runs before the element is read.)
                    is_read_at_once &= parent.kind(ast) != SyntaxKind::ElementAccessExpression
                        || self.runs_no_code(parent.argument_expression(ast));
                    let read = self.type_of_value(parent);
                    if read.is_some() && self.is_all_primitive(read) {
                        return (!is_read_at_once).then_some((way, child));
                    }
                }
                // (A method has its receiver.)
                SyntaxKind::CallExpression if parent.expression(ast) == child => {
                    way.pop();
                    let is_dropped = is_read_at_once && self.is_read_by_a_call(parent);
                    return (!is_dropped).then_some((way, child));
                }
                SyntaxKind::VariableDeclaration if parent.initializer(ast) == child => {
                    if !self.is_of_unknown(child) {
                        uses.declared = Some(child);
                        uses.has_a_rest = has_a_rest(ast, parent.name(ast));
                        uses.by_names
                            .extend(self.parts_named(parent.name(ast), &way));
                    }
                    return None;
                }
                // (The loop's pattern, name or place takes each element.)
                SyntaxKind::ForOfStatement if parent.expression(ast) == child => {
                    way.push(Some(Part::Element));
                    let taker = parent.initializer(ast);
                    if taker.kind(ast) == SyntaxKind::VariableDeclarationList {
                        for declaration in taker.declarations(ast).nodes(ast).iter() {
                            uses.has_a_rest |= has_a_rest(ast, declaration.name(ast));
                            uses.by_names
                                .extend(self.parts_named(declaration.name(ast), &way));
                        }
                    } else if is_pattern(ast, taker) {
                        uses.by_targets.extend(self.parts_named(taker, &way));
                    } else {
                        uses.by_targets.push(way);
                    }
                    return None;
                }
                SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::ShorthandPropertyAssignment => {
                    return (!self.is_of_unknown(child)).then_some((way, child));
                }
                SyntaxKind::ArrowFunction | SyntaxKind::ReturnStatement => {
                    return self.is_result_seen(child).then_some((way, child));
                }
                _ => return Some((way, child)),
            }
            child = parent;
        }
    }

    /// Whether `call` is of an array's method that only reads the array, at once: it is
    /// given primitives alone, so no function that runs within it, by arguments that run
    /// no code, and gives a primitive (`join()`, `indexOf("a")`).
    fn is_read_by_a_call(&mut self, call: Node) -> bool {
        let ast = self.ast;
        let method = skip_parentheses(ast, call.expression(ast));
        if method.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return false;
        }
        let receiver = self.type_of_value(method.expression(ast));
        if receiver.is_nil() || !self.is_array_type(receiver) {
            return false;
        }
        [call].into_iter().chain(call.arguments(ast)).all(|value| {
            let ty = self.type_of_value(value);
            ty.is_some() && self.is_all_primitive(ty) && (value == call || self.runs_no_code(value))
        })
    }

    /// Whether `index` is read with no code run that the syntax does not show: of names and
    /// literals of primitives, their operators, and the length of an array. (A member may
    /// be an accessor's.)
    fn runs_no_code(&mut self, index: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![index];
        while let Some(at) = pending.pop() {
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                    pending.push(at.expression(ast));
                }
                SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                    let operand = at.operand(ast);
                    let writes = matches!(
                        at.operator(ast),
                        SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
                    );
                    if writes && operand.kind(ast) != SyntaxKind::Identifier {
                        return false;
                    }
                    pending.push(operand);
                }
                SyntaxKind::BinaryExpression => {
                    if is_assignment_operator(at.operator_token(ast).kind(ast)) {
                        return false;
                    }
                    pending.extend([at.left(ast), at.right(ast)]);
                }
                SyntaxKind::TemplateExpression => {
                    let spans = at.template_spans(ast);
                    pending.extend(spans.nodes(ast).iter().map(|span| span.expression(ast)));
                }
                SyntaxKind::PropertyAccessExpression => {
                    let of = self.type_of_value(at.expression(ast));
                    if at.expression(ast).kind(ast) != SyntaxKind::Identifier
                        || at.name(ast).text(ast) != "length"
                        || of.is_nil()
                        || !self.is_array_type(of)
                    {
                        return false;
                    }
                }
                SyntaxKind::Identifier => {
                    let of = self.type_of_value(at);
                    if of.is_nil() || !self.is_all_primitive(of) {
                        return false;
                    }
                }
                _ if is_primitive_literal_value(ast, at, true) => {}
                _ => return false,
            }
        }
        true
    }

    /// Whether the place that takes `value` says nothing of it: what is read there is
    /// asked for at run time.
    pub(super) fn is_of_unknown(&mut self, value: Node) -> bool {
        let place = self.get_contextual_type(value, ContextFlags::NONE);
        place.is_some() && self.ty(place).flags.intersects(TypeFlags::UNKNOWN)
    }

    /// Whether a caller may see what `value`, which a function returns, is: not where the
    /// function has the type of a place whose result is `void` or `unknown`, and where
    /// each expression around it that leaves it its own type ([`Checker::keeps_own_type`])
    /// is of such a place too, or dropped.
    fn is_result_seen(&mut self, value: Node) -> bool {
        if let Some(&known) = self.strict_check.shared_parts.seen_results.get(&value) {
            return known;
        }
        let ast = self.ast;
        let result = self.get_contextual_type(value, ContextFlags::NONE);
        let function = get_containing_function(ast, value);
        let is_seen = if result.is_nil() || function.is_nil() || !self.is_unseen(result) {
            true
        } else {
            !self.declares_its_result(function) && self.keeps_own_type(function)
        };
        self.strict_check
            .shared_parts
            .seen_results
            .insert(value, is_seen);
        is_seen
    }

    /// Whether `function` is seen at the result type that it is written with: not by an
    /// overload's.
    pub(super) fn declares_its_result(&mut self, function: Node) -> bool {
        if function.type_(self.ast).is_nil() {
            return false;
        }
        let symbol = self.get_symbol_of_declaration(function);
        symbol.is_some() && self.sym(symbol).declarations.len() == 1
    }

    fn is_unseen(&self, result: TypeId) -> bool {
        self.ty(result)
            .flags
            .intersects(TypeFlags::VOID | TypeFlags::UNKNOWN)
    }

    /// Whether a place other than the one that gives `function` its context has it at
    /// the function's own type. A `satisfies` gives a context and is of its operand's
    /// type, and an assignment is of its value's, not of its target's: what becomes of
    /// their values is asked for too. An expression that is not told is taken to leave
    /// the function its type.
    fn keeps_own_type(&mut self, function: Node) -> bool {
        let ast = self.ast;
        // The way to the function within the value of `child`, from the inside out; none
        // where a function returns it.
        let mut inner: Option<Vec<Part>> = Some(Vec::new());
        let mut child = function;
        loop {
            let parent = child.parent(ast);
            if parent.is_nil() {
                return true;
            }
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::SpreadAssignment
                | SyntaxKind::SpreadElement => {}
                SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                    SyntaxKind::CommaToken if parent.left(ast) == child => return false,
                    SyntaxKind::CommaToken
                    | SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken => {}
                    // (These are of the target's type, of which the function's is a subtype.)
                    SyntaxKind::QuestionQuestionEqualsToken | SyntaxKind::BarBarEqualsToken => {
                        return false;
                    }
                    SyntaxKind::EqualsToken | SyntaxKind::AmpersandAmpersandEqualsToken => {
                        if is_a_default(ast, parent) || self.parts_used_of(parent).is_empty() {
                            return false;
                        }
                        if self.is_seen_past(parent, inner.as_deref()) {
                            return true;
                        }
                    }
                    _ => return true,
                },
                SyntaxKind::SatisfiesExpression => {
                    if self.parts_used_of(parent).is_empty() {
                        return false;
                    }
                    if self.is_seen_past(parent, inner.as_deref()) {
                        return true;
                    }
                }
                // (One to a type is a place of that type.)
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                    if !is_const_assertion(ast, parent) {
                        return false;
                    }
                }
                SyntaxKind::ObjectLiteralExpression => {
                    if child.kind(ast) != SyntaxKind::SpreadAssignment {
                        let name = self.name_it_writes(child);
                        inner = inner.zip(name).map(|(mut inner, name)| {
                            inner.push(Part::Member(name));
                            inner
                        });
                    }
                }
                SyntaxKind::ArrayLiteralExpression => {
                    if child.kind(ast) != SyntaxKind::SpreadElement
                        && let Some(inner) = &mut inner
                    {
                        inner.push(Part::Element);
                    }
                }
                // (What the function around returns, or gives where it is written.)
                SyntaxKind::ArrowFunction | SyntaxKind::ReturnStatement => {
                    inner = None;
                    child = if parent.kind(ast) == SyntaxKind::ArrowFunction {
                        parent
                    } else {
                        get_containing_function(ast, parent)
                    };
                    if child.is_nil() {
                        return true;
                    }
                    if self.declares_its_result(child) {
                        return false;
                    }
                    continue;
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression
                    if parent.expression(ast) != child =>
                {
                    return false;
                }
                SyntaxKind::CallExpression => inner = None,
                SyntaxKind::ExpressionStatement
                | SyntaxKind::VariableDeclaration
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::BindingElement => return false,
                _ => return true,
            }
            child = parent;
        }
    }

    /// Whether the value of `expression`, which is used, goes to a place that sees what the function that
    /// `inner` leads to within it returns, from the inside out.
    fn is_seen_past(&mut self, expression: Node, inner: Option<&[Part]>) -> bool {
        let place = self.get_contextual_type(expression, ContextFlags::NONE);
        let Some(inner) = inner.filter(|_| place.is_some()) else {
            return true;
        };
        let path: Vec<Part> = inner.iter().rev().cloned().collect();
        let Some(held) = self.type_of_the_part(place, &path) else {
            return true;
        };
        let signatures = self.get_signatures_of_type(held, SignatureKind::CALL);
        signatures.is_empty()
            || signatures.iter().any(|&signature| {
                let result = self.get_return_type_of_signature(signature);
                !self.is_unseen(result)
            })
    }

    /// The member or the element that `access` reads; none where it may be any.
    pub(super) fn member_accessed(&mut self, access: Node) -> Option<Part> {
        let ast = self.ast;
        if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
            return Some(Part::Member(access.name(ast).text_name(ast)));
        }
        let key = self.type_of_value(access.argument_expression(ast));
        self.is_type_usable_as_property_name(key)
            .then(|| Part::Member(self.get_property_name_from_type_as_name(key)))
    }

    /// The parts that `place` takes of the part `way` of a value: those that it names
    /// where it is a pattern, declared or assigned, else the whole.
    fn parts_named(&mut self, place: Node, way: &Way) -> Vec<Way> {
        let ast = self.ast;
        let mut found = Vec::new();
        match place.kind(ast) {
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                let by_name = place.kind(ast) == SyntaxKind::ObjectBindingPattern;
                for (position, element) in place.elements(ast).iter().enumerate() {
                    if element.kind(ast) != SyntaxKind::BindingElement || element.name(ast).is_nil()
                    {
                        continue;
                    }
                    if element.dot_dot_dot_token(ast).is_some() {
                        return vec![way.clone()];
                    }
                    let written = element.property_name(ast);
                    let member = if written.is_some() {
                        written
                    } else {
                        element.name(ast)
                    };
                    found.push(if !by_name {
                        Some(self.element_at(position))
                    } else if member.kind(ast) == SyntaxKind::Identifier
                        || is_string_literal_like(ast, member)
                    {
                        Some(Part::Member(member.text_name(ast)))
                    } else {
                        None
                    });
                }
            }
            SyntaxKind::ObjectLiteralExpression => {
                for property in place.properties(ast).iter() {
                    // (A rest takes the others; of what is not checked, nothing is asked.)
                    if !is_checked_there(ast, property, None) {
                        return vec![way.clone()];
                    }
                    found.push(self.name_it_writes(property).map(Part::Member));
                }
            }
            SyntaxKind::ArrayLiteralExpression => {
                for (position, element) in place.elements(ast).iter().enumerate() {
                    match element.kind(ast) {
                        SyntaxKind::SpreadElement => return vec![way.clone()],
                        SyntaxKind::OmittedExpression => {}
                        _ => found.push(Some(self.element_at(position))),
                    }
                }
            }
            _ => return vec![way.clone()],
        }
        // (Many names are taken for the whole.)
        if found.len() > STEPS {
            return vec![way.clone()];
        }
        found
            .into_iter()
            .map(|part| way.iter().cloned().chain([part]).collect())
            .collect()
    }

    /// The element at `position`, as the member of that name.
    pub(super) fn element_at(&self, position: usize) -> Part {
        Part::Member(self.ast.names.intern(&position.to_string()))
    }

    /// The type to relate `value`, or the part of it that the steps lead to, of the
    /// type `ty`, which the target `target` takes at the type `place`, to: `place` where nothing else holds it; its
    /// own, where that is then related to `place` as any that another place holds;
    /// or one that serves all that hold it. None where none does.
    pub(super) fn place_of_all(
        &mut self,
        (ty, place): (TypeId, TypeId),
        target: Node,
        (value, steps): (Node, &[Step]),
    ) -> Result<Option<TypeId>, Undecided> {
        if self.is_all_primitive(ty) {
            return Ok(Some(place));
        }
        let (mut holders, is_used_alone) = self.other_holders(target, value, steps);
        if holders.is_empty() {
            return Ok(Some(place));
        }
        // (The use takes an empty array literal, as that of any assignment does.)
        let site = self.enter_no_site();
        let saved = self.enter_value_hold(true, is_used_alone, false);
        let is_held = self.is_strictly_related(ty, place);
        self.leave_value_hold(saved);
        self.leave_no_site(site);
        if is_held {
            return Ok(Some(ty));
        }
        // (By the functions that it surely is or holds: what each call of one makes
        // is held by the caller alone.)
        if steps.is_empty() {
            let mut unreported = Vec::new();
            match self.strict_check_part_taken(
                (ty, place),
                (target, None),
                Some(&mut unreported),
                (value, ValueHold::Aliased),
            ) {
                Outcome::Held => return Ok(Some(ty)),
                Outcome::Undecided => return Err(Undecided),
                Outcome::Reported => {}
            }
        }
        holders.push(Holder::At(place));
        let places: Vec<TypeId> = holders
            .iter()
            .filter_map(|holder| match holder {
                Holder::At(place) => Some(*place),
                _ => None,
            })
            .collect();
        let site = self.enter_no_site();
        let found = self.types_for(ty, &places).into_iter().find(|&joint| {
            holders
                .iter()
                .all(|holder| self.serves_holder((joint, ty), holder))
        });
        self.leave_no_site(site);
        Ok(found)
    }

    /// Whether `holder` sees a value of the pin's type `own` as it is where it is of the
    /// type `joint`.
    fn serves_holder(&mut self, (joint, own): (TypeId, TypeId), holder: &Holder) -> bool {
        match holder {
            Holder::At(place) => self.is_seen_as(joint, joint, *place),
            Holder::Own => self.is_seen_as_its_own(joint, own),
            Holder::Copy(but) => self.parts_held(own).into_iter().all(|part| {
                matches!(&part, Part::Member(name) if but.contains(name))
                    || self
                        .part_type(joint, &part)
                        .zip(self.part_type(own, &part))
                        .is_some_and(|(held, seen)| self.is_seen_as(held, held, seen))
            }),
            Holder::Within(way, of, holder) => {
                self.type_of_the_part(joint, way).is_some_and(|held| {
                    // (Of what the place may hold, that which the value is.)
                    let held = self.members_of_a_value(held, *of);
                    self.serves_holder((held, *of), holder)
                })
            }
        }
    }

    /// Whether a place that has the pin's type `own` of a value sees it as it is where
    /// it is of the type `joint`. TypeScript relates to a literal's type none that has
    /// another member, which this one's place then does not list: such a type is told by
    /// the members that `own` has, each of which either place may write.
    pub(super) fn is_seen_as_its_own(&mut self, joint: TypeId, own: TypeId) -> bool {
        self.is_seen_as(joint, joint, own)
            || self
                .ty(own)
                .object_flags
                .intersects(ObjectFlags::OBJECT_LITERAL)
                && self.parts_held(own).into_iter().all(|part| {
                    self.part_type(joint, &part)
                        .zip(self.part_type(own, &part))
                        .is_some_and(|(held, seen)| {
                            self.is_seen_as(held, held, seen) && self.is_held_as(seen, held)
                        })
                })
    }

    /// The parts that a value of the type `ty` has.
    pub(super) fn parts_held(&mut self, ty: TypeId) -> Vec<Part> {
        if self.is_array_type(ty) {
            return vec![Part::Element];
        }
        self.get_properties_of_type(ty)
            .into_iter()
            .map(|property| Part::Member(self.sym(property).name.clone()))
            .collect()
    }

    /// The other holders of `value`, one that the target `target` takes, or of the
    /// part of it that `steps` lead to, and whether they are the use of the
    /// assignment's value alone.
    fn other_holders(&mut self, target: Node, value: Node, steps: &[Step]) -> (Vec<Holder>, bool) {
        let Some(root) = self.outermost_pattern(target) else {
            return (Vec::new(), false);
        };
        let pattern = self.pattern_of(root);
        // (A step to any of several parts ends the way: the holders are those of all.)
        let (way, _) = self.way_unwritten(steps);
        let of = (past_transparent(self.ast, value), way.as_slice());
        let mut holders = Vec::new();
        let mut left = STEPS;
        if let Some(&own) = pattern.contested.get(&target)
            && self
                .add_takers((root, &pattern, own), of, &mut holders, &mut left)
                .is_none()
        {
            return (vec![Holder::Own], false);
        }
        let is_used_alone = holders.is_empty();
        if self.is_used(&pattern, of.0, &mut left) {
            holders.push(Holder::Own);
        }
        (holders, is_used_alone)
    }

    /// Whether the use of the value of the assignment of `pattern` may hold `value`, or a
    /// part of it.
    fn is_used(&mut self, pattern: &Pattern, value: Node, steps: &mut usize) -> bool {
        let ast = self.ast;
        let Some(whole) = pattern.value.filter(|_| !pattern.uses.is_empty()) else {
            return false;
        };
        // (What a default within the pattern gives is no part of it.)
        if value.pos(ast) < whole.pos(ast) || whole.end(ast) < value.end(ast) {
            return false;
        }
        if pattern.uses.iter().any(Vec::is_empty) {
            return true;
        }
        // (What is not written there may be in several parts of the value it is of.)
        self.way_from(whole, value, Vec::new(), steps)
            .is_none_or(|way| pattern.uses.iter().any(|used| rests(used, &way).is_some()))
    }

    /// Adds the other targets of the pattern `root` than `own` that hold the part `way`
    /// of `value` to `holders`: those that take it, a value it is a part of, or a part of
    /// it. None where they are more than `steps`.
    fn add_takers(
        &mut self,
        (root, pattern, own): (Node, &Pattern, usize),
        (value, way): (Node, &[Option<Part>]),
        holders: &mut Vec<Holder>,
        steps: &mut usize,
    ) -> Option<()> {
        let ast = self.ast;
        let takers = self.takers_of(root, pattern);
        // (From the inside out, as the values around it are met.)
        let mut inner: Way = way.iter().rev().cloned().collect();
        let mut at = value;
        loop {
            for taker in takers.by_value.get(&at).into_iter().flatten() {
                *steps = steps.checked_sub(1)?;
                if pattern.may_meet(own, taker.part) {
                    let way: Way = inner.iter().rev().cloned().collect();
                    self.add_taker(taker, &taker.way, &way, holders);
                }
            }
            *steps = steps.checked_sub(1)?;
            match self.step_out(at, &mut inner) {
                Some(around) => at = around,
                None => break,
            }
        }
        let (from, to) = (value.pos(ast), value.end(ast));
        let start = takers.values.partition_point(|&(pos, _)| pos < from);
        for &(pos, within) in takers.values.iter().skip(start) {
            if pos >= to {
                break;
            }
            *steps = steps.checked_sub(1)?;
            if within == value || within.end(ast) > to {
                continue;
            }
            for taker in takers.by_value.get(&within).into_iter().flatten() {
                *steps = steps.checked_sub(1)?;
                if !pattern.may_meet(own, taker.part) {
                    continue;
                }
                match self.way_from(value, within, taker.way.clone(), steps) {
                    Some(taken) => self.add_taker(taker, &taken, way, holders),
                    None => holders.push(Holder::Own),
                }
            }
        }
        Some(())
    }

    /// Adds `taker`, which takes the part `taken` of a value, to `holders` where that may
    /// be, or have, or be a part of, the part `way` of the same value.
    fn add_taker(
        &mut self,
        taker: &Taker,
        taken: &[Option<Part>],
        way: &[Option<Part>],
        holders: &mut Vec<Holder>,
    ) {
        if let Some((left, beyond)) = rests(taken, way) {
            holders.extend(self.holder_from(taker, left, beyond));
        }
    }

    /// How `taker` holds a value of which it takes the part `left`, or of which what
    /// it takes has the value as its part `beyond`; none where it holds nothing of that.
    fn holder_from(
        &mut self,
        taker: &Taker,
        left: &[Option<Part>],
        beyond: &[Option<Part>],
    ) -> Option<Holder> {
        let known = |way: &[Option<Part>]| way.iter().cloned().collect::<Option<Vec<Part>>>();
        let (Some(left), Some(beyond)) = (known(left), known(beyond)) else {
            return Some(Holder::Own);
        };
        if !left.is_empty() {
            return Some(Holder::Within(
                left,
                taker.of,
                Box::new(taker.holder.clone()),
            ));
        }
        let Some(first) = beyond.first() else {
            return Some(taker.holder.clone());
        };
        match &taker.holder {
            Holder::At(place) => {
                let part = self.type_of_the_part(*place, &beyond);
                Some(part.map_or(Holder::Own, Holder::At))
            }
            Holder::Copy(but) if matches!(first, Part::Member(name) if but.contains(name)) => None,
            Holder::Copy(_) | Holder::Own | Holder::Within(..) => Some(Holder::Own),
        }
    }

    /// The values that the contested targets of the pattern `root` take.
    fn takers_of(&mut self, root: Node, pattern: &Pattern) -> Rc<Takers> {
        if let Some(known) = self.strict_check.shared_parts.takers.get(&root) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut targets: Vec<(Node, usize)> = pattern
            .contested
            .iter()
            .map(|(&node, &part)| (node, part))
            .collect();
        targets.sort_unstable_by_key(|&(_, part)| part);
        let mut takers = Takers::default();
        for (node, part) in targets {
            let place = self.strict_check.shared_parts.targets.get(&node).copied();
            let holder = if is_a_rest(ast, node) {
                Holder::Copy(Rc::new(self.names_beside(node)))
            } else {
                match place {
                    Some(place)
                        if !self.ty(place).flags.intersects(TypeFlags::ANY)
                            && place != self.auto_array_type =>
                    {
                        Holder::At(place)
                    }
                    // (It has the type of what it takes.)
                    _ => Holder::Own,
                }
            };
            for taken in self
                .values_taken(node, Wanted::All)
                .iter()
                .flat_map(|taken| taken.iter())
            {
                let (way, is_whole) = self.way_unwritten(&taken.unwritten);
                let of = self.type_of_part(taken);
                takers
                    .by_value
                    .entry(past_transparent(ast, taken.value))
                    .or_default()
                    .push(Taker {
                        part,
                        way,
                        of,
                        holder: if is_whole {
                            holder.clone()
                        } else {
                            Holder::Own
                        },
                    });
            }
        }
        takers.values = takers
            .by_value
            .keys()
            .map(|&value| (value.pos(ast), value))
            .collect();
        takers
            .values
            .sort_unstable_by_key(|&(pos, value)| (pos, value.end(ast), value));
        let takers = Rc::new(takers);
        self.strict_check
            .shared_parts
            .takers
            .insert(root, Rc::clone(&takers));
        takers
    }

    /// The names of the properties beside the rest `rest` of an object pattern,
    /// which it leaves out.
    pub(super) fn names_beside(&mut self, rest: Node) -> FxHashSet<Name> {
        let ast = self.ast;
        let pattern = rest.parent(ast).parent(ast);
        if pattern.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return FxHashSet::default();
        }
        pattern
            .properties(ast)
            .iter()
            .filter(|&property| is_checked_there(ast, property, None))
            .filter_map(|property| self.name_it_writes(property))
            .collect()
    }

    /// The way to the part of a value that `steps` lead to, and whether it ends there:
    /// not where a step may be to any of several parts, or to what others leave.
    pub(super) fn way_unwritten(&self, steps: &[Step]) -> (Way, bool) {
        let mut way = Vec::with_capacity(steps.len());
        for step in steps {
            way.push(Some(match step {
                Step::Element(position) => self.element_at(*position),
                Step::Member(Some(name)) => Part::Member(name.clone()),
                Step::Each => Part::Element,
                Step::Member(None) | Step::Rest(_) | Step::Others => return (way, false),
            }));
        }
        (way, true)
    }

    /// The way from the value `whole` to the part `way` of the value `value` that is
    /// written within it; none where it is not told.
    fn way_from(&mut self, whole: Node, value: Node, way: Way, steps: &mut usize) -> Option<Way> {
        let mut inner = way;
        inner.reverse();
        let mut at = value;
        while at != whole {
            *steps = steps.checked_sub(1)?;
            at = self.step_out(at, &mut inner)?;
        }
        inner.reverse();
        Some(inner)
    }

    /// The value around `value` that is it or has it as a part, which is added to
    /// `inner`, the way within from the inside out; none where no value written
    /// around it is.
    pub(super) fn step_out(&mut self, value: Node, inner: &mut Way) -> Option<Node> {
        let ast = self.ast;
        let parent = value.parent(ast);
        if parent.is_nil() {
            return None;
        }
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => {}
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if is_const_assertion(ast, parent) => {}
            SyntaxKind::ConditionalExpression if parent.condition(ast) != value => {}
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {}
                SyntaxKind::CommaToken | SyntaxKind::AmpersandAmpersandToken
                    if parent.right(ast) == value => {}
                _ => return None,
            },
            SyntaxKind::ArrayLiteralExpression => {
                let position = self.position_of(value);
                inner.push(Some(if position < self.listed_elements(parent) {
                    self.element_at(position)
                } else {
                    Part::Element
                }));
            }
            // (An element of what is spread is one of the array's, at a place that
            // is not told.)
            SyntaxKind::SpreadElement => {
                if let Some(outermost) = inner.last_mut() {
                    *outermost = Some(Part::Element);
                }
                return Some(parent.parent(ast));
            }
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == value => {
                inner.push(self.name_it_writes(parent).map(Part::Member));
                return Some(parent.parent(ast));
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                inner.push(Some(Part::Member(parent.name(ast).text_name(ast))));
                return Some(parent.parent(ast));
            }
            SyntaxKind::SpreadAssignment => return Some(parent.parent(ast)),
            _ => return None,
        }
        Some(parent)
    }
}

/// What is left of each of two ways of one value where both may lead to one part,
/// the one within the other; none where they part.
pub(super) fn rests<'a>(
    one: &'a [Option<Part>],
    other: &'a [Option<Part>],
) -> Option<(&'a [Option<Part>], &'a [Option<Part>])> {
    let may_be_one = |pair: (&Option<Part>, &Option<Part>)| match pair {
        (Some(Part::Member(one)), Some(Part::Member(other))) => one == other,
        // (Of a key that is not known, any.)
        (Some(Part::Value(one)), Some(Part::Value(other))) => {
            one.is_none() || other.is_none() || one == other
        }
        (Some(Part::Value(_)), Some(_)) | (Some(_), Some(Part::Value(_))) => false,
        _ => true,
    };
    let shared = one.len().min(other.len());
    one.iter().zip(other).all(may_be_one).then(|| {
        (
            one.get(shared..).unwrap_or_default(),
            other.get(shared..).unwrap_or_default(),
        )
    })
}

/// Whether the name `name` of a declaration is a pattern with a rest.
fn has_a_rest(ast: &Ast, name: Node) -> bool {
    matches!(
        name.kind(ast),
        SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
    ) && name.elements(ast).iter().any(|element| {
        element.kind(ast) == SyntaxKind::BindingElement && element.dot_dot_dot_token(ast).is_some()
    })
}

/// Whether TypeScript checks `part`, of a pattern whose last part is `last`: none of a rest
/// that is not the last, nor of an array's with an initializer, nor a method. A question of what is
/// within one would report the errors that it leaves out.
pub(super) fn is_checked_there(ast: &Ast, part: Node, last: Option<Node>) -> bool {
    match part.kind(ast) {
        SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => false,
        SyntaxKind::SpreadAssignment => Some(part) == last,
        SyntaxKind::SpreadElement => {
            let rest = part.expression(ast);
            Some(part) == last
                && (rest.kind(ast) != SyntaxKind::BinaryExpression
                    || rest.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken)
        }
        _ => true,
    }
}

/// Whether `assignment`, of one operator, is a target of a pattern with its default, whose
/// value goes to the target alone.
pub(super) fn is_a_default(ast: &Ast, assignment: Node) -> bool {
    level_of(ast, assignment.left(ast))
        .and_then(|level| level.part)
        .is_some_and(|part| is_in_a_pattern(ast, part.parent(ast)))
}

/// The target or the pattern that `part`, a property or an element of a pattern,
/// gives its value to, without its default; none of an omitted element.
pub(super) fn target_of(ast: &Ast, part: Node) -> Option<Node> {
    let target = match part.kind(ast) {
        SyntaxKind::PropertyAssignment => part.initializer(ast),
        SyntaxKind::ShorthandPropertyAssignment => part.name(ast),
        SyntaxKind::SpreadAssignment | SyntaxKind::SpreadElement => part.expression(ast),
        SyntaxKind::OmittedExpression => return None,
        _ if part.parent(ast).kind(ast) == SyntaxKind::ArrayLiteralExpression => part,
        _ => return None,
    };
    let has_default = target.is_some()
        && target.kind(ast) == SyntaxKind::BinaryExpression
        && target.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken;
    Some(if has_default {
        target.left(ast)
    } else {
        target
    })
    .filter(|target| target.is_some())
}
