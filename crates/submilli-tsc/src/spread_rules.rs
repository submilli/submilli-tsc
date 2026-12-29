//! The rules of rows `spread-position-shift` (O-145, D-381),
//! `spread-over-optionals` (O-294, D-1097; PRF-052),
//! `optional-spread-generic-rest` (O-170, PRF-061) and
//! `optional-spread-last` (O-583, D-1448; PRF-158), STC0091, of the layer
//! after the check (D-231), which only add their errors in `submilli` mode: a
//! spread argument whose run-time length the checker does not
//! know, before arguments it types by their written places, or over
//! parameters it does not check it against.
//!
//! TypeScript checks each argument against the parameter at its static
//! position, where a tuple's spread takes a place for each element (its
//! optional ones and its rest among them) and any other spread one place;
//! JavaScript passes it at the position the values before it give. In a
//! call or a `new` the rule rejects a spread of unknown length (of an array
//! or another iterable, a tuple with an optional or a rest element, a
//! union of tuples of several lengths):
//!
//! - where an argument after it, or an element after the rest element of
//!   its own tuple, may run at another position than its static one, and
//!   one of the two is a fixed parameter's (one before the rest
//!   parameter, or a fixed element of a rest parameter's tuple):
//!   `f(...short, 5)` of a `[number, string?]`. Among the arguments of an
//!   array's rest parameter each has the one type (`Math.max(...xs, 0)`);
//! - where it is of no greatest length and the function's rest parameter
//!   is a tuple of no rest element (`(...args: [number, string?])`), which
//!   then holds more elements than its type has;
//! - where it is of no greatest length and runs on, past the parameter
//!   TypeScript checks its elements against, to another that does not take
//!   them (row `spread-over-optionals`): `f(1, ...xs)` of an `xs: string[]`
//!   and an `f(a: number, b?: string, c?: boolean)`, or `...c: boolean[]`.
//!
//! A spread that shifts among a rest parameter's own elements is row
//! `optional-spread-generic-rest`'s (O-170, D-497; PRF-061): one of a type
//! parameter's type, of a tuple's (`f(...opt, ...xs)` of an `f(a: number,
//! b?: number, ...ys: [number, number])`, I-410), or of a union of tuples,
//! whose fixed elements are those of the member that has the most. Within a
//! union's elements only an optional element of a tuple shifts: TypeScript
//! types any other spread there by the elements it may give.
//!
//! A spread of a tuple of optional elements that ends the arguments shifts
//! none, but TypeScript gives the rest parameter each of them, where
//! JavaScript gives those there are (row `optional-spread-last`): `f(...opt)`
//! of an `opt: [number, number?]` and an `f(a: number, ...xs: [number |
//! undefined] | [string, string])`, whose `xs` may be empty. Rejected where a
//! shorter run of the elements makes no value of the rest parameter's type,
//! as the call instantiates it.
//!
//! At the spread, with the operator's repair. None where the pin reports
//! an error within the call.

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
use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::array_rules::iterated_type;
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::pattern_rules::{Places, circular_read_of, tuple_element_flags};
use crate::prelude::{
    Checker, ElementFlags, Node, SignatureId, SyntaxKind, TupleElementInfo, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::quoting::{quoted_source, shortened};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};
use crate::span_sets::Inners;
use crate::type_parts::{recorded_type, union_members};

/// The rules' help, the operator's repair (D-381).
const REPAIR: &str = "pass the elements explicitly, or spread a tuple of fixed length";

/// The STC0091 errors of the caller's sources, in the caller's order and by
/// position in each; none in a call the pin reports an error within
/// (`pin_errors`).
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let mut rules = Rules {
        checker,
        ast,
        widths: FxHashMap::default(),
        places: Places::default(),
        runs: FxHashMap::default(),
        elements_related: 0,
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(Span, String, &'static str)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let spreads = rules.shifting_spreads(root, node);
            if spreads.is_empty() {
                continue;
            }
            let start = get_token_pos_of_node(ast, node, root, false);
            if pin_errors.any_within(files.span(root, start, node.end(ast))?) {
                continue;
            }
            for Found {
                spread,
                message,
                row,
            } in spreads
            {
                let start = get_token_pos_of_node(ast, spread, root, false);
                found.push((files.span(root, start, spread.end(ast))?, message, row));
            }
        }
        found.sort_unstable();
        diagnostics.extend(found.into_iter().map(|(span, message, row)| {
            Diagnostic::stc(Stc::SpreadPositionShift, span, message)
                .with_rule(row)
                .with_note(REPAIR)
        }));
    }
    Ok(diagnostics)
}

/// Row `spread-position-shift` (O-145).
const SHIFT: &str = "spread-position-shift";
/// Row `spread-over-optionals` (O-294).
const OVER_OPTIONALS: &str = "spread-over-optionals";
/// Row `optional-spread-generic-rest` (O-170).
const GENERIC_REST: &str = "optional-spread-generic-rest";
/// Row `optional-spread-last` (O-583).
const LAST: &str = "optional-spread-last";

/// An error found: the spread it is at, its message and its row.
struct Found {
    spread: Node,
    message: String,
    row: &'static str,
}

/// How many tuples a call's spreads of unions may make for a run of its last
/// spread to be asked: past it TypeScript's answer is kept.
const MOST_CHOICES: usize = 1_000;

/// How many elements the tuples made of the runs of a program's last spreads
/// may have together: each length of a wide tuple is a type of its own. Past
/// it TypeScript's answer is kept.
const MOST_ELEMENTS: usize = 200_000;

/// What a place among the checker's arguments gives a rest parameter's tuple.
#[derive(Clone, Copy)]
struct Part {
    ty: TypeId,
    /// Of one element, or of a spread that TypeScript passes on as it is.
    flags: ElementFlags,
    /// How many values it gives.
    values: usize,
}

impl Part {
    /// One element of the type `ty`.
    fn one(ty: TypeId) -> Part {
        Part {
            ty,
            flags: ElementFlags::REQUIRED,
            values: 1,
        }
    }
}

/// How many values an argument may give, and how many places the checker
/// gives it.
#[derive(Clone, Copy)]
struct Width {
    /// The places among the checker's arguments: one for each element of a
    /// spread tuple, one for any other argument.
    places: usize,
    /// The fewest values it gives.
    fewest: usize,
    /// The most, if it has a greatest number.
    most: Option<usize>,
    /// Of a tuple with a required element after its rest element, the
    /// place of the first of those.
    after_rest: Option<usize>,
    /// Of a tuple, how many of its elements are optional: TypeScript gives
    /// each a place, whatever type the rest parameter has.
    optional: usize,
}

impl Width {
    /// One value at its one place.
    const ONE: Width = Width {
        places: 1,
        fewest: 1,
        most: Some(1),
        after_rest: None,
        optional: 0,
    };

    /// The width as TypeScript types the arguments of a rest parameter of a
    /// tuple's type or a union of tuples: a spread of any length is the
    /// tuple's own spread element there (`[...T, 4]`, of each member of a
    /// union `T`), and an optional element of a tuple is always one place.
    fn of_typed_elements(self) -> Width {
        Width {
            fewest: self.places.saturating_sub(self.optional),
            most: Some(self.places),
            ..self
        }
    }

    /// Whether the number of values is known.
    fn is_known(self) -> bool {
        self.most == Some(self.fewest)
    }
}

/// Where the values before an argument put it at run time.
#[derive(Clone, Copy, Default)]
struct Position {
    /// Its place among the checker's arguments.
    place: usize,
    fewest: usize,
    /// The most values before it (`None`: no greatest number).
    most: Option<usize>,
}

impl Position {
    const FIRST: Position = Position {
        place: 0,
        fewest: 0,
        most: Some(0),
    };

    /// The position after an argument of `width` at this one.
    fn after(self, width: Width) -> Position {
        Position {
            place: self.place.saturating_add(width.places),
            fewest: self.fewest.saturating_add(width.fewest),
            most: self
                .most
                .zip(width.most)
                .map(|(before, most)| before.saturating_add(most)),
        }
    }

    /// Whether the argument runs at its place.
    fn is_sure(self) -> bool {
        self.fewest == self.place && self.most == Some(self.place)
    }

    /// Whether the number of values before the argument is known.
    fn is_known(self) -> bool {
        self.most == Some(self.fewest)
    }

    /// Whether the argument may run at another position than its place
    /// where either is one of the `fixed` first parameters'.
    fn shifts(self, fixed: usize) -> bool {
        !self.is_sure() && (self.place < fixed || self.fewest < fixed)
    }
}

/// The rule's state over one program.
struct Rules<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
    /// The width of a spread of a value of each type ([`Self::spread`]),
    /// each read once.
    widths: FxHashMap<TypeId, Width>,
    /// The places of circular reads ([`Self::circular_type`]).
    places: Places,
    /// The answer of [`Self::untaken_run`] for the values of a tuple type,
    /// the fewest there are and the rest parameter's type.
    runs: FxHashMap<(TypeId, usize, TypeId), Option<usize>>,
    /// The elements of the tuples it made of a run each.
    elements_related: usize,
}

impl Rules<'_, '_, '_> {
    /// The spreads of unknown length of the call `node`, of the source
    /// `root`, that shift a value from the parameter TypeScript checks it
    /// against, or that run on to one that does not take their elements.
    fn shifting_spreads(&mut self, root: Node, node: Node) -> Vec<Found> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return Vec::new();
        }
        let arguments: Vec<Node> = node.arguments(ast).iter().collect();
        if !arguments
            .iter()
            .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
        {
            return Vec::new();
        }
        let Some(signature) = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.signature)
        else {
            return Vec::new();
        };
        self.checker.begin_query();
        let Parameters {
            fixed,
            of_elements,
            tuple_rest,
            closed_tuple_rest,
            rest,
        } = self.parameters(signature);
        let mut position = Position::FIRST;
        // The position by the optional elements of tuples alone.
        let mut among_elements = Position::FIRST;
        // The spreads of unknown length with no error yet, a value that shifts
        // being each such spread's before it, each with whether it is a tuple
        // of optional elements and with the message of an element of its own
        // that no parameter it is checked against takes.
        let mut unknown: Vec<(Node, bool, Option<String>)> = Vec::new();
        let mut found: Vec<Found> = Vec::new();
        // The last argument that may give a value, where that is a tuple's
        // spread with optional elements after a known number of values.
        let mut last: Option<Node> = None;
        for &argument in &arguments {
            let spread = argument.kind(ast) == SyntaxKind::SpreadElement;
            let width = if spread {
                self.width_of_spread(argument.expression(ast))
            } else {
                Width::ONE
            };
            // (An empty tuple's spread puts no value anywhere.)
            let shifts = position.shifts(fixed);
            if width.most != Some(0) && (shifts || among_elements.shifts(of_elements)) {
                let value = quoted_source(ast, root, argument);
                let parameter = self.parameter_name(signature, position.place);
                let row = if tuple_rest.is_some_and(|rest| spread || position.place >= rest) {
                    GENERIC_REST
                } else {
                    SHIFT
                };
                let (shifting, others) = std::mem::take(&mut unknown)
                    .into_iter()
                    .partition(|&(_, optional, _)| shifts || optional);
                unknown = others;
                for (spread, _, _) in shifting {
                    let source = quoted_source(ast, root, spread.expression(ast));
                    let message = format!(
                        "TypeScript checks `{value}` against {parameter}, but the length of `{source}`, known only at run time, decides which parameter takes it"
                    );
                    found.push(Found {
                        spread,
                        message,
                        row,
                    });
                }
            }
            if spread && !width.is_known() {
                let source = quoted_source(ast, root, argument.expression(ast));
                if closed_tuple_rest && width.most.is_none() {
                    found.push(Found {
                        spread: argument,
                        message: format!(
                            "the length of `{source}`, known only at run time, may give the rest parameter more elements than its tuple type has"
                        ),
                        row: SHIFT,
                    });
                } else if width.after_rest.is_some_and(|place| {
                    // (The elements before it are the tuple's own, of which
                    // its rest element may be none or many.)
                    let first = position.place.saturating_add(place);
                    first < fixed || position.fewest.saturating_add(place) <= fixed
                }) {
                    found.push(Found {
                        spread: argument,
                        message: format!(
                            "TypeScript checks the elements after the rest element of `{source}` by their places in its type, but its length, known only at run time, decides which parameters take them"
                        ),
                        row: SHIFT,
                    });
                } else {
                    let untaken = if width.most.is_none() {
                        self.many_at(argument, position.place)
                            .and_then(|many| self.untaken(signature, &source, many))
                    } else {
                        None
                    };
                    unknown.push((argument, width.optional > 0, untaken));
                }
            }
            if width.most != Some(0) {
                last = (width.optional > 0 && position.is_known()).then_some(argument);
            }
            position = position.after(width);
            among_elements = among_elements.after(width.of_typed_elements());
        }
        found.extend(unknown.into_iter().filter_map(|(spread, _, message)| {
            Some(Found {
                spread,
                message: message?,
                row: OVER_OPTIONALS,
            })
        }));
        if found.is_empty()
            && let Some(spread) = last
            && let Some((place, rest)) = tuple_rest.zip(rest)
            && let Some(count) = self.untaken_run(&arguments, spread, place, rest)
        {
            let source = quoted_source(ast, root, spread.expression(ast));
            let parameter = self.parameter_name(signature, place);
            let ty = shortened(&self.checker.type_to_string(rest));
            let plural = if count == 1 { "" } else { "s" };
            found.push(Found {
                spread,
                message: format!(
                    "TypeScript gives {parameter} each optional element of `{source}`, but its length, known only at run time, may leave {count} element{plural} there, which is no value of its type `{ty}`"
                ),
                row: LAST,
            });
        }
        found
    }

    /// How many elements the rest parameter, at `rest_place` and of the type
    /// `rest`, has where the tuple the argument `spread` gives has the fewest
    /// of its optional elements that make no value of that type. `spread` is
    /// the last of `arguments` to give a value.
    fn untaken_run(
        &mut self,
        arguments: &[Node],
        spread: Node,
        rest_place: usize,
        rest: TypeId,
    ) -> Option<usize> {
        let ty = self.spread_type(spread.expression(self.ast))?;
        // (What is of a type parameter or a union, TypeScript passes on as it
        // is: it gives the elements of a tuple alone each a place.)
        if !self.checker.is_tuple_type(ty) {
            return None;
        }
        let mut given: Vec<Part> = Vec::with_capacity(arguments.len());
        // The members of the unions among them, of which the checker makes
        // a tuple for each choice.
        let mut choices = 1_usize;
        for &argument in arguments {
            if argument == spread {
                break;
            }
            if argument.kind(self.ast) != SyntaxKind::SpreadElement {
                given.push(Part::one(recorded_type(self.checker, argument)?));
                continue;
            }
            let ty = self.spread_type(argument.expression(self.ast))?;
            if self.checker.is_tuple_type(ty) {
                let elements = self.checker.get_element_types(ty);
                given.extend(elements.iter().copied().map(Part::one));
            } else {
                choices = choices.saturating_mul(union_members(self.checker, ty).len());
                given.push(Part {
                    ty,
                    flags: ElementFlags::VARIADIC,
                    values: self.spread(ty).fewest,
                });
            }
        }
        if choices > MOST_CHOICES {
            return None;
        }
        let mut fewest = given.len();
        let elements = self.checker.get_element_types(ty).to_vec();
        for (flags, element) in tuple_element_flags(self.checker, ty)?
            .into_iter()
            .zip(elements)
        {
            // (Without its rest element's, which a rest parameter that takes
            // any number of them takes none of too.)
            if flags.intersects(ElementFlags::VARIABLE) {
                break;
            }
            if flags.intersects(ElementFlags::REQUIRED) {
                fewest = fewest.saturating_add(1);
            }
            given.push(Part::one(element));
        }
        let given = given.get(rest_place..)?;
        let fewest = fewest.saturating_sub(rest_place);
        // How many values more than places there are.
        let more = given
            .iter()
            .map(|part| part.values)
            .fold(0_usize, usize::saturating_add)
            .saturating_sub(given.len());
        let all = self.tuple_of(given);
        let key = (all, fewest, rest);
        if let Some(&untaken) = self.runs.get(&key) {
            return untaken;
        }
        // A member of the type that takes them all takes any run no shorter
        // than its fewest elements.
        let mut taken_from = given.len();
        let mut lengths: Vec<(usize, Option<usize>)> = Vec::new();
        for member in union_members(self.checker, rest) {
            let (least, most) = self.lengths_of(member);
            let least = least.saturating_sub(more);
            lengths.push((least, most.map(|most| most.saturating_sub(more))));
            self.checker.begin_query();
            if least < taken_from && self.checker.is_type_assignable_to(all, member) {
                taken_from = least;
            }
        }
        let mut untaken = None;
        for count in fewest..taken_from {
            // (A length no member has needs no tuple.)
            let is_of_a_member = lengths
                .iter()
                .any(|&(least, most)| least <= count && most.is_none_or(|most| count <= most));
            if is_of_a_member {
                // (The checker makes a tuple of it for each choice.)
                self.elements_related = self
                    .elements_related
                    .saturating_add(count.saturating_mul(choices));
                if self.elements_related > MOST_ELEMENTS {
                    break;
                }
                let run = self.tuple_of(given.get(..count).unwrap_or_default());
                self.checker.begin_query();
                if self.checker.is_type_assignable_to(run, rest) {
                    continue;
                }
            }
            untaken = Some(count.saturating_add(more));
            break;
        }
        self.runs.insert(key, untaken);
        untaken
    }

    /// The tuple of `parts`, as TypeScript types the arguments of a rest
    /// parameter.
    fn tuple_of(&mut self, parts: &[Part]) -> TypeId {
        let types: Vec<TypeId> = parts.iter().map(|part| part.ty).collect();
        let infos: Vec<TupleElementInfo> = parts
            .iter()
            .map(|part| TupleElementInfo {
                flags: part.flags,
                labeled_declaration: Node::NIL,
            })
            .collect();
        self.checker.create_tuple_type_ex(&types, &infos, false)
    }

    /// The fewest elements and the most a value of the tuple type `ty` has, a
    /// type parameter it spreads by its bound; none and no greatest number of
    /// any other type.
    fn lengths_of(&mut self, ty: TypeId) -> (usize, Option<usize>) {
        if !self.checker.is_tuple_type(ty) {
            return (0, None);
        }
        let Width { fewest, most, .. } = self.spread(ty);
        (fewest, most)
    }

    /// The values the spread argument `spread`, at the checker's place
    /// `place`, gives any number of: of a tuple, those of its first rest
    /// element.
    fn many_at(&mut self, spread: Node, place: usize) -> Option<Many> {
        let ty = self.spread_type(spread.expression(self.ast))?;
        if !self.checker.is_tuple_type(ty) {
            return Some(Many {
                ty: iterated_type(self.checker, ty)?,
                place,
            });
        }
        let flags = tuple_element_flags(self.checker, ty)?;
        let index = flags
            .iter()
            .position(|flags| flags.intersects(ElementFlags::VARIABLE))?;
        let element = self.checker.get_element_types(ty).get(index).copied()?;
        let is_variadic = flags
            .get(index)
            .is_some_and(|flags| flags.intersects(ElementFlags::VARIADIC));
        Some(Many {
            ty: if is_variadic {
                iterated_type(self.checker, element)?
            } else {
                element
            },
            place: place.saturating_add(index),
        })
    }

    /// The type of the value `value` that an argument spreads: one read while
    /// its variable's was circular, by the variable's.
    fn spread_type(&mut self, value: Node) -> Option<TypeId> {
        let ty = recorded_type(self.checker, value)?;
        if self.checker.ty(ty).flags.intersects(TypeFlags::ANY) {
            return self.circular_type(value);
        }
        Some(ty)
    }

    /// The error of the values `many`, of the spread `source`, where a
    /// parameter of `signature` past the one TypeScript checks them against
    /// does not take them.
    fn untaken(&mut self, signature: SignatureId, source: &str, many: Many) -> Option<String> {
        let count = usize::try_from(self.checker.get_parameter_count(signature)).unwrap_or(0);
        let mut taken: FxHashSet<TypeId> = FxHashSet::default();
        for place in many.place.saturating_add(1)..count {
            let at = i32::try_from(place).ok()?;
            let parameter = self.checker.get_type_at_position(signature, at);
            if !taken.insert(parameter) {
                continue;
            }
            self.checker.begin_query();
            if self.checker.is_type_assignable_to(many.ty, parameter) {
                continue;
            }
            let element = shortened(&self.checker.type_to_string(many.ty));
            let ty = shortened(&self.checker.type_to_string(parameter));
            let checked = self.parameter_name(signature, many.place);
            let reached = self.parameter_name(signature, place);
            return Some(format!(
                "TypeScript checks the elements of `{source}`, of type `{element}`, against {checked} alone, but its length, known only at run time, may give one to {reached}, which takes a `{ty}`"
            ));
        }
        None
    }

    /// What `signature` gives each position.
    fn parameters(&mut self, signature: SignatureId) -> Parameters {
        let count = usize::try_from(self.checker.get_parameter_count(signature)).unwrap_or(0);
        let declared = self.checker.sig(signature).parameters.clone();
        let rest = declared
            .last()
            .copied()
            .filter(|_| self.checker.signature_has_rest_parameter(signature))
            .map(|rest| self.checker.get_type_of_symbol(rest));
        let before = declared.len().saturating_sub(1);
        // The most fixed elements a tuple of the rest parameter has: a
        // union's by its members, of which TypeScript checks one or another.
        let members = rest.map(|rest| union_members(self.checker, rest));
        let elements = members
            .unwrap_or_default()
            .into_iter()
            .filter_map(|member| {
                if self
                    .checker
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::TYPE_PARAMETER)
                {
                    return Some(0);
                }
                let flags = self
                    .checker
                    .is_tuple_type(member)
                    .then(|| tuple_element_flags(self.checker, member))?
                    .unwrap_or_default();
                Some(
                    flags
                        .iter()
                        .take_while(|flags| !flags.intersects(ElementFlags::VARIABLE))
                        .count(),
                )
            })
            .max();
        let of_parameters = if self.checker.has_effective_rest_parameter(signature) {
            count.saturating_sub(1)
        } else {
            count
        };
        Parameters {
            fixed: of_parameters,
            of_elements: elements.map_or(0, |elements| before.saturating_add(elements)),
            tuple_rest: elements.map(|_| before),
            closed_tuple_rest: !self.checker.has_effective_rest_parameter(signature)
                && rest.is_some_and(|rest| self.checker.is_tuple_type(rest)),
            rest,
        }
    }

    /// The parameter at `place` of `signature`, as a message names it: past
    /// the others, the rest parameter, if there is one.
    fn parameter_name(&self, signature: SignatureId, place: usize) -> String {
        let parameters = &self.checker.sig(signature).parameters;
        let rest = parameters
            .last()
            .filter(|_| self.checker.signature_has_rest_parameter(signature));
        parameters.get(place).or(rest).map_or_else(
            || "no parameter".to_string(),
            |parameter| {
                let name = text_of(self.ast.names.text(&self.checker.sym(*parameter).name));
                format!("the parameter `{}`", shortened(&name))
            },
        )
    }

    /// The width of a spread of the expression `spread`.
    fn width_of_spread(&mut self, spread: Node) -> Width {
        let ty = recorded_type(self.checker, spread);
        // (A defence: the checker records each argument of a call it
        // resolves.)
        let Some(ty) = ty else {
            return UNKNOWN;
        };
        if self.checker.ty(ty).flags.intersects(TypeFlags::ANY) {
            // (An `any` of no circular read is row `any-ban`'s error.)
            return self
                .circular_type(spread)
                .map_or(Width::ONE, |ty| self.spread(ty));
        }
        self.spread(ty)
    }

    /// The type the variable's resolved type gives `spread`, a read the
    /// check made at `any` while that type was circular
    /// ([`circular_read_of`]), through what keeps or reads a member of it.
    fn circular_type(&mut self, spread: Node) -> Option<TypeId> {
        let ast = self.ast;
        let mut name = spread;
        while matches!(
            name.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::PropertyAccessExpression
        ) {
            name = name.expression(ast);
        }
        let (_, retyped) = circular_read_of(self.checker, ast, name, &mut self.places)?;
        self.checker.begin_query();
        retyped
            .iter()
            .find(|retyped| retyped.node == spread)
            .map(|retyped| retyped.ty)
    }

    /// The width of a spread of a value of `ty`: a tuple's by its elements;
    /// one place of any other value, whose fewest and most values are those
    /// of its members (a union's, a type parameter's by its bound), an
    /// iterable's none and no greatest number.
    ///
    /// A work list: a tuple may spread a type parameter bound by a tuple
    /// that spreads another, and so on (`T2 extends [...T1, 1]`).
    fn spread(&mut self, ty: TypeId) -> Width {
        // Each type, and whether the bounds its tuples spread are read.
        let mut pending = vec![(ty, false)];
        while let Some((at, bounds_read)) = pending.pop() {
            if bounds_read {
                let width = self.width(at);
                self.widths.insert(at, width);
            } else if !self.widths.contains_key(&at) {
                // (Until it is read: a type that rests on itself.)
                self.widths.insert(at, UNKNOWN);
                pending.push((at, true));
                for member in self.members(at) {
                    pending.extend(
                        self.elements(member)
                            .into_iter()
                            .filter_map(|(_, bound)| Some((bound?, false))),
                    );
                }
            }
        }
        self.known(ty)
    }

    /// The width [`Self::spread`] has read of `ty`.
    fn known(&self, ty: TypeId) -> Width {
        self.widths.get(&ty).copied().unwrap_or(UNKNOWN)
    }

    /// The types a value of `ty` may be: a tuple, or the members of a union
    /// (of a type parameter's bound).
    fn members(&mut self, ty: TypeId) -> Vec<TypeId> {
        let mut read = ty;
        if self
            .checker
            .ty(read)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            let constraint = self.checker.get_base_constraint_of_type_exported(read);
            if !constraint.is_nil() {
                read = constraint;
            }
        }
        union_members(self.checker, read)
    }

    /// The width of a spread of a value of `ty`, by those of the bounds its
    /// tuples spread.
    fn width(&mut self, ty: TypeId) -> Width {
        if self.checker.is_tuple_type(ty) {
            return self.tuple(ty);
        }
        self.members(ty)
            .into_iter()
            .map(|member| {
                if self.checker.is_tuple_type(member) {
                    self.tuple(member)
                } else {
                    UNKNOWN
                }
            })
            .reduce(|one, other| Width {
                places: 1,
                fewest: one.fewest.min(other.fewest),
                most: one.most.zip(other.most).map(|(one, other)| one.max(other)),
                after_rest: None,
                optional: 0,
            })
            .map_or(UNKNOWN, |width| Width {
                places: 1,
                after_rest: None,
                ..width
            })
    }

    /// The elements of `ty`, where it is a tuple type, by their flags; of a
    /// variadic one (`...T`; a tuple in a tuple is spread in it already),
    /// the bound of its type.
    fn elements(&mut self, ty: TypeId) -> Vec<(ElementFlags, Option<TypeId>)> {
        if !self.checker.is_tuple_type(ty) {
            return Vec::new();
        }
        // (The empty tuple, which is its own target, has none.)
        let flags = tuple_element_flags(self.checker, ty).unwrap_or_default();
        let types = self.checker.get_element_types(ty).to_vec();
        flags
            .into_iter()
            .zip(types)
            .map(|(flags, element)| {
                let bound = flags
                    .intersects(ElementFlags::VARIADIC)
                    .then(|| self.checker.get_base_constraint_of_type_exported(element))
                    .filter(|bound| !bound.is_nil() && *bound != element);
                (flags, bound)
            })
            .collect()
    }

    /// The width of a spread of the tuple type `ty`.
    fn tuple(&mut self, ty: TypeId) -> Width {
        let elements = self.elements(ty);
        let mut width = Width {
            places: elements.len(),
            fewest: 0,
            most: Some(0),
            after_rest: None,
            optional: 0,
        };
        let mut open = false;
        for (place, (flags, bound)) in elements.into_iter().enumerate() {
            let element = if flags.intersects(ElementFlags::REQUIRED) {
                Width::ONE
            } else if flags.intersects(ElementFlags::OPTIONAL) {
                width.optional = width.optional.saturating_add(1);
                Width {
                    fewest: 0,
                    ..Width::ONE
                }
            } else {
                // (`...T[]`, or `...T` by the bound of `T`.)
                bound.map_or(UNKNOWN, |bound| self.known(bound))
            };
            if open && width.after_rest.is_none() && element.fewest > 0 {
                width.after_rest = Some(place);
            }
            open |= !element.is_known() && !flags.intersects(ElementFlags::OPTIONAL);
            width.fewest = width.fewest.saturating_add(element.fewest);
            width.most = width
                .most
                .zip(element.most)
                .map(|(before, most)| before.saturating_add(most));
        }
        width
    }
}

/// The width of a spread of an iterable of any length.
const UNKNOWN: Width = Width {
    places: 1,
    fewest: 0,
    most: None,
    after_rest: None,
    optional: 0,
};

/// The values a spread gives any number of: their type, and the checker's
/// place of the first.
#[derive(Clone, Copy)]
struct Many {
    ty: TypeId,
    place: usize,
}

/// What a signature's parameters are to the rule.
struct Parameters {
    /// The first positions of one parameter each, before the rest
    /// parameter, the fixed elements of its tuple among them.
    fixed: usize,
    /// Those positions and the fixed elements of a rest parameter of a union
    /// of tuples, by the member that has the most; none where the rest
    /// parameter is no tuple's.
    of_elements: usize,
    /// The position of its rest parameter, where that is of a tuple's, a
    /// union of tuples' or a type parameter's type.
    tuple_rest: Option<usize>,
    /// Whether its rest parameter is a tuple of no rest element.
    closed_tuple_rest: bool,
    /// The type of its rest parameter.
    rest: Option<TypeId>,
}
