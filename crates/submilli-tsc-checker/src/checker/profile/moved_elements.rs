//! Whether the elements of an array may be at others' positions since, by what the uses of the
//! variables that have it do (PRF-463, I-4046, I-4047; D-2179): of `const e = c; e.reverse();` the
//! first of `c` is another.
//!
//! The uses of a variable ([`super::object_uses`]) name the arrays that they move the elements of,
//! the variables that they give them to, and what something that is not known is given. A function of
//! the program that takes an array as a parameter moves what its own uses of that do: what it gives
//! on, by a type that does not say that it is an array (`<X>(x: X) => x`), may be moved by any that
//! has it. A call of a parameter gives its arguments to each function that the calls of that one's
//! own function give it.
//!
//! An array that a `Map` has at a key is told by the key alone here, where no type of it says what it
//! has: so of a `Map` that something is given whole, each may have been moved.
//!
//! What it does not own: how many elements an array has ([`super::listed_elements`]).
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

use super::functions_called::parameters_given;
use super::given_by_calls::position_of;
use super::map_values::is_a_maps;
use super::object_uses::{Found, LEVELS_OF_A_PART, Link, Part, VARIABLES, Way, moves_elements};
use super::put_values::method_named;
use super::shared_parts;
use super::written_values::{past_non_null, past_transparent};
use crate::checker::work::FAR_STEPS;
use crate::prelude::*;

/// Most functions that the calls of a function give one parameter of it.
const FUNCTIONS: usize = 32;

/// The methods of a `Map` that give nothing that it has, or the `Map` alone.
const KEEPS_ITS_VALUES: [&str; 5] = ["clear", "delete", "has", "keys", "set"];

/// An array whose own elements something moves.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Move {
    pub(super) path: Vec<Part>,
    /// The use that does.
    pub(super) at: Node,
}

/// A part of a value that something which is not known is given.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Passed {
    path: Vec<Part>,
    /// Whether that is a copy of it.
    copied: bool,
    /// Whether the type that it is given at says whether its elements may be written.
    is_told: bool,
}

/// What `way` leads to, an argument of `call` at `position`.
#[derive(Clone)]
pub(super) struct Called {
    call: Node,
    position: usize,
    way: Way,
}

/// How much is found before an argument is given to what may be known.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    moved: usize,
    passed: usize,
}

/// Which moves of the elements of an array are asked for ([`Checker::may_move_the_array`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Moved {
    /// Those that may put another in the place of one.
    ToAnother,
    /// Those too that take one out at the end (`pop`), where a later one may come.
    ToAnotherOrOut,
    /// Those of the first, and those that what is not known may make: a function that is given the
    /// array or what it is within, and another file.
    ToAnotherOrUnknown,
}

/// What is asked of the array at `way` of what `variable` holds.
#[derive(Clone, Debug)]
pub(super) struct Asked<'w> {
    pub(super) variable: SymbolId,
    pub(super) way: &'w [Part],
    pub(super) moved: Moved,
    /// Whether what is not known, and is given what the array is within, may move them.
    pub(super) is_by_unknown: bool,
    /// The read that is asked for, where a move that is written after it in its function surely is
    /// after it.
    pub(super) before: Option<Node>,
}

/// The answers to [`Checker::may_move_the_array`] where no read is asked for: one may be another once
/// the program's check has come to a further file, whose calls are then told.
#[derive(Debug, Default)]
pub(super) struct Moves {
    /// How many files the check had come to.
    checked: usize,
    /// By the array that is asked for, which moves, and whether by what is not known.
    known: FxHashMap<(SymbolId, Vec<Part>, Moved, bool), bool>,
    /// By variable's declaration and way: whether the array there is its own and stays as it was
    /// written ([`super::listed_elements`]).
    stay: FxHashMap<(Node, shared_parts::Way), bool>,
    /// By declaration: whether another file may name what it declares.
    named_by_others: FxHashMap<Node, bool>,
}

impl Passed {
    /// Whether what has it may move the elements of the array at `way`: of one that, as
    /// `is_given_on` says, a function of the program is given itself, whose type said that it may, or as
    /// `is_by_unknown` has it.
    fn may_move(&self, way: &[Part], (is_given_on, is_by_unknown): (bool, bool)) -> bool {
        let Some((before, beyond)) = way.split_at_checked(self.path.len()) else {
            return false;
        };
        let is_whole = beyond.is_empty();
        (is_by_unknown || is_given_on)
            && !(is_whole && (self.copied || self.is_told))
            && is_at(&self.path, before)
    }
}

/// Whether the ways `moved` and `way` may be of one array.
fn is_at(moved: &[Part], way: &[Part]) -> bool {
    moved.len() == way.len() && moved.iter().zip(way).all(|(one, other)| one.may_be(other))
}

impl Found {
    /// The steps of a look at each thing that it lists.
    fn length(&self) -> usize {
        [
            self.moved.len(),
            self.shortened.len(),
            self.passed.len(),
            self.links.len(),
            self.taken.len(),
            self.called.len(),
        ]
        .into_iter()
        .fold(FAR_STEPS, usize::saturating_add)
    }

    pub(super) fn mark(&self) -> Mark {
        Mark {
            moved: self.moved.len(),
            passed: self.passed.len(),
        }
    }

    /// Forgets what moved elements, or was given to something not known, since `mark`.
    pub(super) fn back_to(&mut self, mark: Mark) {
        self.moved.truncate(mark.moved);
        self.passed.truncate(mark.passed);
    }

    /// Something that is not known is given what `way` leads to; `is_told` as [`Passed`] has it.
    pub(super) fn pass(&mut self, way: &Way, is_told: bool) {
        self.passed.push(Passed {
            path: way.down.clone(),
            copied: way.copied,
            is_told,
        });
    }

    /// The elements of the array that `way` leads to are moved there.
    pub(super) fn move_elements(&mut self, way: &Way) {
        if way.up.is_empty() && !way.copied {
            self.moved.push(Move {
                path: way.down.clone(),
                at: way.held,
            });
        }
    }

    /// One is taken out at the end of the array that `way` leads to, where `name` says so.
    pub(super) fn shorten(&mut self, way: &Way, name: &str) {
        if name == "pop" && way.up.is_empty() && !way.copied {
            self.shortened.push(way.down.clone());
        }
    }
}

impl<'a> Checker<'a> {
    /// Whether another file may name what `declaration` declares: its uses there are not looked for.
    fn is_named_by_other_files(&mut self, declaration: Node) -> bool {
        let known = &self.strict_check.assigned_members.moves.named_by_others;
        if let Some(&known) = known.get(&declaration) {
            return known;
        }
        let is_named = self.find_whether_other_files_name_it(declaration);
        let known = &mut self.strict_check.assigned_members.moves.named_by_others;
        known.insert(declaration, is_named);
        is_named
    }

    /// See [`Checker::is_named_by_other_files`].
    fn find_whether_other_files_name_it(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        if get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::EXPORT) {
            return true;
        }
        let name = declaration.name(ast);
        let scope = get_enclosing_block_scope_container(ast, declaration);
        if scope.kind(ast) != SyntaxKind::SourceFile || name.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let named = self.named_within(scope, &name.text_name(ast));
        named.into_iter().any(|used| {
            matches!(
                used.parent(ast).kind(ast),
                SyntaxKind::ExportSpecifier | SyntaxKind::ExportAssignment
            )
        })
    }

    /// Whether a use that is known may move the elements of the array that `asked` names: a use of
    /// its variable, or of one that its uses give the array or what it is within. Those of an array
    /// that is an element of it are others. Past [`VARIABLES`] none is known.
    pub(super) fn may_move_the_array(&mut self, asked: &Asked<'_>) -> bool {
        if asked.before.is_some() {
            return self.find_whether_it_may_move(asked);
        }
        let checked = self.checked_files();
        let moves = self.moves_now();
        let key = (
            asked.variable,
            asked.way.to_vec(),
            asked.moved,
            asked.is_by_unknown,
        );
        if let Some(&known) = moves.known.get(&key) {
            return known;
        }
        let may_move = self.find_whether_it_may_move(asked);
        let moves = &mut self.strict_check.assigned_members.moves;
        if moves.checked == checked {
            moves.known.insert(key, may_move);
        }
        may_move
    }

    /// The answers that hold now.
    fn moves_now(&mut self) -> &mut Moves {
        let checked = self.checked_files();
        let moves = &mut self.strict_check.assigned_members.moves;
        if moves.checked != checked {
            moves.checked = checked;
            moves.known.clear();
            moves.stay.clear();
        }
        moves
    }

    /// Whether the array at a variable's way is known to stay as it was written.
    pub(super) fn known_to_stay(&mut self, array: &(Node, shared_parts::Way)) -> Option<bool> {
        self.moves_now().stay.get(array).copied()
    }

    /// Keeps that answer, but where the assignments by other names are being found, which it asks.
    pub(super) fn keep_what_stays(&mut self, array: (Node, shared_parts::Way), stays: bool) {
        if !(self.strict_check.assigned_members.second_names).is_asking() {
            self.moves_now().stay.insert(array, stays);
        }
    }

    /// See [`Checker::may_move_the_array`].
    fn find_whether_it_may_move(&mut self, asked: &Asked<'_>) -> bool {
        let ast = self.ast;
        let mut pending = vec![(asked.variable, asked.way.to_vec(), false)];
        let mut seen = FxHashSet::default();
        while let Some(at) = pending.pop() {
            if self.out_of_work() {
                return false;
            }
            if !seen.insert(at.clone()) {
                continue;
            }
            if seen.len() > VARIABLES {
                return asked.moved == Moved::ToAnotherOrUnknown;
            }
            let (variable, way, is_given_on) = at;
            let declaration = self.sym(variable).value_declaration;
            if asked.moved == Moved::ToAnotherOrUnknown
                && declaration.is_some()
                && self.is_named_by_other_files(declaration)
            {
                return true;
            }
            let found = self.found_of(variable);
            self.spend(found.length());
            // (What another variable has may be of another call.)
            let before = asked.before.filter(|_| seen.len() == 1);
            let mut moved = found.moved.iter();
            let mut shortened = found.shortened.iter();
            let mut passed = found.passed.iter();
            let is_moved = moved.any(|moved| {
                is_at(&moved.path, &way)
                    && !before.is_some_and(|read| is_written_after(ast, moved.at, read))
            }) || asked.moved == Moved::ToAnotherOrOut
                && shortened.any(|moved| is_at(moved, &way))
                || passed.any(|passed| passed.may_move(&way, (is_given_on, asked.is_by_unknown)));
            if is_moved {
                return true;
            }
            let mut given = Found::default();
            for called in &found.called {
                if !self.given_to_those_called(called, &mut given)
                    && given
                        .passed
                        .iter()
                        .any(|passed| passed.may_move(&way, (is_given_on, asked.is_by_unknown)))
                {
                    return true;
                }
            }
            let links = found.links.iter().map(|link| (link, is_given_on));
            let taken = found.taken.iter().chain(&given.taken);
            let taken = taken.map(|link| (link, is_given_on || link.down.len() == way.len()));
            for (link, is_given_on) in links.chain(taken) {
                let Some((before, beyond)) = way.split_at_checked(link.down.len()) else {
                    continue;
                };
                // (A copy has the same arrays within, and is another itself.)
                if !is_at(&link.down, before) || link.copied && beyond.is_empty() {
                    continue;
                }
                let within: Vec<Part> = link.up.iter().chain(beyond).cloned().collect();
                if within.len() <= LEVELS_OF_A_PART {
                    pending.push((link.variable, within, is_given_on));
                }
            }
        }
        false
    }

    /// What is held is an argument of a call, or is within the literal that one is: see
    /// [`Checker::taken_by_a_parameter`].
    pub(super) fn taken_in_an_argument(&mut self, way: &Way, found: &mut Found) -> bool {
        let ast = self.ast;
        let mut way = way.clone();
        loop {
            let around = way.held.parent(ast);
            way = match around.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => way.at(around),
                SyntaxKind::ArrayLiteralExpression => {
                    let position = position_among(ast, around.elements(ast).iter(), way.held);
                    way.around(around, Part::Element(position))
                }
                SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                    let name = self.name_it_writes(around);
                    way.around(around.parent(ast), Part::Member(name))
                }
                SyntaxKind::CallExpression => {
                    return self.taken_by_a_parameter(around, &way, found);
                }
                _ => return false,
            };
        }
    }

    /// What is held is an argument of `call`, whose function states the type that it takes it at:
    /// that one's parameter has it, where the function is the program's. Whether that is surely all
    /// that the call does with it.
    pub(super) fn taken_by_a_parameter(
        &mut self,
        call: Node,
        way: &Way,
        found: &mut Found,
    ) -> bool {
        let Some(position) = position_given(self.ast, call, way.held) else {
            return false;
        };
        let function = self
            .resolved_call(call)
            .map(|called| self.declared_as(called));
        let Some(function) = function.filter(|function| function.is_some()) else {
            return false;
        };
        self.given_to_the_parameter((function, position), way, found)
            && self.is_surely(call.expression(self.ast), function)
    }

    /// The parameter of `function` at `position` is given what `way` leads to; whether that is all
    /// of the function that has it.
    fn given_to_the_parameter(
        &mut self,
        (function, position): (Node, usize),
        way: &Way,
        found: &mut Found,
    ) -> bool {
        let ast = self.ast;
        if !is_function_like(ast, function) || function.body(ast).is_nil() {
            return false;
        }
        let parameters = parameters_given(ast, function);
        let is_rest = |each: &Node| each.dot_dot_dot_token(ast).is_some();
        if parameters
            .iter()
            .take(position.saturating_add(1))
            .any(is_rest)
        {
            return false;
        }
        let mut taken = Found::default();
        if let Some(parameter) = parameters.get(position) {
            self.given_to(parameter.name(ast), way.clone(), way.held, &mut taken);
        }
        found.taken.append(&mut taken.links);
        // (By `arguments`, a function has each under no name.)
        taken.moved.is_empty()
            && taken.passed.is_empty()
            && taken.holds.is_empty()
            && !self.reads_its_arguments(function)
    }

    /// Whether `function` may read what it is given by `arguments`.
    fn reads_its_arguments(&mut self, function: Node) -> bool {
        let name = self.ast.names.intern("arguments");
        !self.named_within(function, &name).is_empty()
    }

    /// Whether `call`, which `way` leads to an argument of, calls a parameter of a function: it is
    /// then told by the calls of that function what has the argument.
    pub(super) fn is_given_to_a_parameter(&self, call: Node, way: &Way, found: &mut Found) -> bool {
        let ast = self.ast;
        let callee = past_non_null(ast, past_transparent(ast, call.expression(ast)));
        let Some(position) = position_given(ast, call, way.held) else {
            return false;
        };
        if callee.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        found.called.push(Called {
            call,
            position,
            way: way.clone(),
        });
        true
    }

    /// Adds to `found` what each function that `called` may call does with its argument; whether
    /// all of them are known, and have no other of it.
    fn given_to_those_called(&mut self, called: &Called, found: &mut Found) -> bool {
        let is_known = match self.functions_given(called.call) {
            Some(functions) => functions.into_iter().all(|function| {
                self.given_to_the_parameter((function, called.position), &called.way, found)
            }),
            None => false,
        };
        if !is_known {
            found.pass(&called.way, false);
        }
        is_known
    }

    /// The functions that the calls of its own function give the parameter that `call` calls; none
    /// where one of them is not told, or it calls no parameter.
    fn functions_given(&mut self, call: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let callee = past_non_null(ast, past_transparent(ast, call.expression(ast)));
        let symbol = self.get_resolved_symbol(callee);
        let parameter = self.sym(symbol).value_declaration;
        let is_a_parameter = parameter.is_some()
            && parameter.kind(ast) == SyntaxKind::Parameter
            && parameter.initializer(ast).is_nil()
            && parameter.dot_dot_dot_token(ast).is_nil()
            && (self.places_given(parameter)).is_some_and(|given| given.places == [parameter]);
        if !is_a_parameter {
            return None;
        }
        let function = parameter.parent(ast);
        let index = position_of(ast, function, parameter)?;
        // (What has the value came by one of these calls, with the function that it gives.)
        let (given, _) =
            self.given_by_its_calls((function, index), &super::shared_parts::Way::new());
        if given.is_empty() || given.len() > FUNCTIONS {
            return None;
        }
        let mut functions = Vec::new();
        for (value, _) in given {
            let mut value = past_transparent(ast, value);
            if value.kind(ast) == SyntaxKind::Identifier {
                value = self.value_of_variable(value)?;
            }
            if !is_function_expression_or_arrow_function(ast, value) {
                return None;
            }
            functions.push(value);
        }
        Some(functions)
    }

    /// The name of the library's method of an array that `call` calls by a text in brackets.
    pub(super) fn method_in_brackets(&mut self, call: Node) -> Option<&'a str> {
        let ast = self.ast;
        let (array, name) = method_named(ast, call)?;
        if array.is_nil() {
            return None;
        }
        let signature = self.signature_called(call)?;
        let method = self.declared_as(signature);
        let is_an_arrays = method.is_some()
            && self.is_prelude_declaration(method)
            && self
                .names_of_a_librarys(method)
                .is_some_and(|(owner, _)| matches!(owner, "Array" | "ReadonlyArray"));
        is_an_arrays.then_some(name)
    }

    /// What `call`, of a method that the program writes in brackets and that `way` leads to the
    /// array of, moves there: `c["push"](x)` no more than `c.push(x)` does.
    pub(super) fn moved_in_brackets(
        &mut self,
        (call, way): (Node, &Way),
        before: Mark,
        found: &mut Found,
    ) {
        let Some(name) = self.method_in_brackets(call) else {
            return;
        };
        if !moves_elements(name) {
            found.moved.truncate(before.moved);
            found.shorten(way, name);
        }
    }

    /// What `call`, of the method of the library that `method` declares, does with the arrays of a
    /// `Map` that `way` leads to, which `before` was found before: a `get` gives one of them, and of
    /// what is done there the `Map`'s own type says what it writes, and not what it moves.
    pub(super) fn moved_in_a_map(
        &mut self,
        (call, method): (Node, Node),
        way: Way,
        before: Mark,
        found: &mut Found,
    ) {
        let Some(of) = self.names_of_a_librarys(method) else {
            return;
        };
        if !way.up.is_empty() || way.copied {
            return;
        }
        let way = if is_a_maps(of, "get") {
            way.step(Part::Member(None))
        } else if KEEPS_ITS_VALUES.iter().any(|name| is_a_maps(of, name)) {
            (of.1 == "set").then_some(way)
        } else {
            return;
        };
        found.back_to(before);
        let value = call;
        let mut within = Found::default();
        let mut way = way.map(|way| way.at(call));
        while let Some(at) = way {
            way = self.used_around(at, value, &mut within);
        }
        found.moved.extend(within.moved);
        found.shortened.extend(within.shortened);
        found.passed.extend(within.passed);
        found.called.extend(within.called);
        found.taken.extend(within.links);
        found.taken.extend(within.taken);
    }

    /// Whether `value` is, or may be, a `Map` of the prelude's.
    pub(super) fn may_be_a_map(&mut self, value: Node) -> bool {
        let own = self.type_of_value(value);
        own.is_some()
            && self
                .union_members(own)
                .into_iter()
                .any(|member| self.value_of_a_map(member).is_some())
    }

    /// `read`, of the variable that `declaration` declares, where each move that is written after it
    /// in the function of both is after it: the array is made where the variable is, each time.
    pub(super) fn read_in_order(&self, declaration: Node, read: Node) -> Option<Node> {
        let ast = self.ast;
        let statement = declaration.parent(ast).parent(ast);
        let is_made_there = declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && statement.kind(ast) == SyntaxKind::VariableStatement
            && is_var_const(ast, declaration)
            && declaration.initializer(ast).is_some()
            && past_transparent(ast, declaration.initializer(ast)).kind(ast)
                == SyntaxKind::ArrayLiteralExpression
            && get_containing_function(ast, declaration) == get_containing_function(ast, read);
        if !is_made_there {
            return None;
        }
        let block = statement.parent(ast);
        let loop_ = find_ancestor(ast, read, |around| {
            around == block || is_iteration_statement(ast, around, false)
        });
        (loop_ == block).then_some(read)
    }
}

/// Whether the use `at` is written after all that the access of the array `read` runs, in its
/// function.
fn is_written_after(ast: &Ast, at: Node, read: Node) -> bool {
    let mut whole = read;
    loop {
        let around = whole.parent(ast);
        let is_of_it = match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => true,
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::CallExpression => around.expression(ast) == whole,
            _ => false,
        };
        if !is_of_it {
            break;
        }
        whole = around;
    }
    at.pos(ast) >= whole.end(ast)
        && get_containing_function(ast, at) == get_containing_function(ast, read)
}

/// The position of the argument `held` of `call`, where none before it is spread.
fn position_given(ast: &Ast, call: Node, held: Node) -> Option<usize> {
    position_among(ast, call.arguments(ast).iter(), held)
}

/// The position of `held` among `values`, where none before it is spread.
fn position_among(ast: &Ast, values: impl Iterator<Item = Node>, held: Node) -> Option<usize> {
    for (position, value) in values.enumerate() {
        if value == held {
            return Some(position);
        }
        if is_spread_element(ast, value) {
            return None;
        }
    }
    None
}
