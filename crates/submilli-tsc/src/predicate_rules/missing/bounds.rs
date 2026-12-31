//! Whether what an index reads of an array, a string or a record is there (D-1561,
//! PRF-245): where the flow to the read tells that the index is within it (`least`), or
//! that the key is one of the record's: an index or a key that a loop takes of the
//! value itself (`v.keys()`, `Object.keys(m)`, a `for`-`in`), one that is tested
//! (`"a" in m`), or one that it is written with (`{ a: 1 }`); and nothing that is run
//! since may take it away: by the type of the list, or by its name alone where nothing else holds it
//! ([`Apart`]).
//!
//! What it does not own: a name that is given such an element (`missing`), what
//! an element that is there holds (`stored`), and what no call shows to be run (`hidden`).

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::hidden::Hidden;
use super::least::loop_of;
use super::runs::Runs;
use super::{Passed, What, function_around, whole};
use crate::ast::{
    Ast, get_containing_function, get_function_flags, get_source_file_of_node,
    is_access_expression, is_assignment_expression, is_assignment_target, is_node_descendant_of,
    is_optional_chain, is_var_const, skip_parentheses,
};
use crate::binder::{is_narrowable_operand, is_narrowable_reference};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{
    as_it_is_used, past_casts, past_marks, past_negations, uses_of, write_of,
};
use crate::predicate_rules::throws::Within;
use crate::predicate_rules::writers::{Act, Doing, Effect, Key, Value, is_writer};
use crate::prelude::{FunctionFlags, Name, Node, SymbolId, SyntaxKind, TypeId};

/// The calls of a function that may take an element from an array, where it is
/// told of each when it is run.
pub(in crate::predicate_rules) type Shorteners = Rc<[Shortener]>;

/// What may shorten an array that is held so: the calls, and each length that is given a value
/// (`v.length = n`), which the flow has a node of.
#[derive(Clone)]
pub(in crate::predicate_rules) struct Shortened {
    calls: Shorteners,
    cuts: Rc<[Node]>,
}

/// [`Shortened`], of what one name alone holds, each with the function that runs it.
#[derive(Clone)]
pub(in crate::predicate_rules) struct OwnShortened {
    calls: OwnShorteners,
    cuts: Rc<[(Node, Node)]>,
}

/// A call that may shorten an array.
#[derive(Clone, Copy)]
pub(in crate::predicate_rules) struct Shortener {
    pub(super) at: Node,
    pub(super) taken: Taken,
}

/// How many elements a call may take from one array.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Taken {
    One,
    /// As many as it says, by a method of the array itself.
    Some,
    /// As many as it likes, or it gives another in the array's place.
    Any,
}

/// By what an array is held, which tells what may give another in its place.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) enum Held {
    /// A name that is given nothing else.
    Name,
    /// The member of this name of an object; none where it is one of a member.
    Member(Option<Name>),
    /// An element of another array, or a member of a record.
    Element,
    /// A key of a `Map`, or a value of a `Set`, which only a `delete` or a `clear` takes away.
    Key,
}

/// The lists that one name alone holds ([`Rules::is_list_alone`]) and whose writes are left out of
/// what may shorten another.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) enum Apart {
    None,
    Each,
    /// Each but this.
    But(SymbolId),
}

/// A step from a name to what is read.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Part {
    Member(Name),
    /// By the value of this name.
    By(SymbolId),
    Place(usize),
}

/// What is read by an index in a function: the name it starts from (`NIL` for
/// `this`), and the steps from there.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) struct Array {
    function: Node,
    pub(super) root: SymbolId,
    pub(super) path: Rc<[Part]>,
}

/// A read by an index.
pub(super) struct Row {
    /// The read.
    pub(super) node: Node,
    /// What is read.
    pub(super) array: Array,
    /// The name that it starts from, if it is no `this`.
    pub(super) root: Option<SymbolId>,
    /// The names that it is read by (`v[i]` of `v[i][j]`).
    pub(super) keys: Vec<SymbolId>,
    /// The function that reads it.
    pub(super) function: Node,
    pub(super) held: Held,
    /// Whether it is not the name itself.
    pub(super) is_member: bool,
    /// The calls of the function that may shorten it, and of those around it that run it in
    /// place.
    pub(super) shorteners: Shorteners,
    /// The lengths that are given a value there, where that is asked of ([`Rules::row_cut_by`]);
    /// elsewhere what one may be of has no row.
    pub(super) cuts: Rc<[Node]>,
    /// What may shorten it that no call shows, there too.
    pub(super) hidden: Hidden,
    /// Whether nothing of the function itself shortens it, though those around it may.
    pub(super) is_still: bool,
    /// Whether what may shorten it in each function around is among those.
    is_followed: bool,
    /// Whether the name that it is read by alone holds it.
    is_alone: bool,
    /// What is told of the calls that run the function, and those around it.
    pub(super) runs: Runs,
}

impl Row {
    /// Whether it reads the array that `other` does, by the same names.
    pub(super) fn is_of(&self, other: &Self) -> bool {
        self.array.root == other.array.root && self.array.path == other.array.path
    }

    /// It, where `runs` run what reads it.
    pub(super) fn run_by(self, runs: &Runs) -> Self {
        Self {
            runs: runs.clone(),
            ..self
        }
    }
}

/// Whether `effect` may take an element from an array that is `held` so, or give
/// another in its place.
pub(super) fn may_shorten(ast: &Ast, effect: &Effect, held: Held) -> bool {
    if held == Held::Key {
        return matches!(effect.key, Key::Named(name) if ast.names.text(&name) == "size")
            || effect.key == Key::Any;
    }
    if effect.adds {
        return false;
    }
    let is_told = !matches!(effect.value, Value::Moved | Value::Removed);
    match effect.key {
        Key::Named(name) => {
            // (A member of another name is no array that is read of.)
            let is_put = match held {
                Held::Name => false,
                Held::Member(of) => of.is_none_or(|of| of == name),
                Held::Element | Held::Key => true,
            };
            is_put || ast.names.text(&name) == "length" || !is_told && is_place(ast, name)
        }
        Key::Element => held == Held::Element || !is_told,
        Key::Any => true,
    }
}

/// The method that `node` calls.
pub(super) fn method_of(ast: &Ast, node: Node) -> Option<&str> {
    let callee = (node.kind(ast) == SyntaxKind::CallExpression)
        .then(|| skip_parentheses(ast, node.expression(ast)))?;
    (callee.kind(ast) == SyntaxKind::PropertyAccessExpression).then(|| callee.name(ast).text(ast))
}

/// Whether `node` calls a method that leaves an array as long as it is, or longer.
fn only_orders(ast: &Ast, node: Node) -> bool {
    matches!(
        method_of(ast, node),
        Some("sort" | "reverse" | "fill" | "copyWithin" | "unshift")
    )
}

/// Whether `name` is one of an element.
pub(super) fn is_place(ast: &Ast, name: Name) -> bool {
    let text = ast.names.text(&name);
    text.starts_with(|first: char| first.is_ascii_digit())
}

/// Whether `node` gives an element a value, `v[0] = e`, where the flow has a node of its
/// own of it ([`Passed::Grown`]).
fn is_element_set(ast: &Ast, node: Node) -> bool {
    if node.kind(ast) != SyntaxKind::BinaryExpression
        || node.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
    {
        return false;
    }
    let target = node.left(ast);
    target.kind(ast) == SyntaxKind::ElementAccessExpression
        && is_narrowable_operand(ast, target.expression(ast))
}

/// Whether `node` calls a method that never makes an array longer, or gives an element
/// that is there another value (`v[0] &&= e`).
fn leaves_as_long(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandEqualsToken
        || matches!(
            method_of(ast, node),
            Some("sort" | "reverse" | "fill" | "copyWithin" | "pop" | "shift")
        )
}

/// Whether `target`, which is given a value, is a length that the flow has a node of.
fn is_length_told(ast: &Ast, target: Node) -> bool {
    target.kind(ast) == SyntaxKind::PropertyAccessExpression
        && target.name(ast).text(ast) == "length"
        && is_narrowable_reference(ast, target)
}

/// How many elements the call `node`, which writes an array itself, takes.
fn taken_by(ast: &Ast, node: Node) -> Taken {
    match method_of(ast, node) {
        Some("pop" | "shift") => Taken::One,
        Some("splice") => Taken::Some,
        _ => Taken::Any,
    }
}

/// Whether `declaration`, of a pattern, is the first of a pair. (Of one that lists a key, or an
/// index, a default is never taken.)
pub(super) fn is_first_of_pair(ast: &Ast, declaration: Node) -> bool {
    let pattern = declaration.parent(ast);
    pattern.kind(ast) == SyntaxKind::ArrayBindingPattern
        && pattern.elements(ast).iter().next() == Some(declaration)
        && declaration.dot_dot_dot_token(ast).is_nil()
}

/// The outermost function around `node`, if one is.
pub(super) fn outermost_of(ast: &Ast, node: Node) -> Option<Node> {
    let mut outermost = None;
    let mut at = get_containing_function(ast, node);
    while at.is_some() {
        outermost = Some(at);
        at = get_containing_function(ast, at);
    }
    outermost
}

/// What the path `node` starts from: a name, `this`, or another expression.
pub(in crate::predicate_rules) fn root_of(ast: &Ast, node: Node) -> Node {
    let mut root = past_casts(ast, node);
    while is_access_expression(ast, root) {
        root = past_casts(ast, root.expression(ast));
    }
    root
}

/// The members that every object has of its prototype.
const INHERITED: &[&str] = &[
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

/// The methods of an array that give an element of it.
pub(super) const GIVES_ONE: &[&str] = &["at", "find", "findLast", "pop", "shift"];

/// The methods of the prelude that run the function they are given before they return,
/// and keep it nowhere.
const RUNS: &[&str] = &[
    "every",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flatMap",
    "forEach",
    "from",
    "map",
    "reduce",
    "reduceRight",
    "replace",
    "replaceAll",
    "some",
    "sort",
    "toSorted",
];

/// The string or the number that `key` is written as.
fn key_written(ast: &Ast, key: Node) -> Option<&str> {
    let key = skip_parentheses(ast, key);
    matches!(
        key.kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    )
    .then(|| key.text(ast))
}

impl Rules<'_, '_, '_> {
    /// Whether the read `node` by an index meets an element that is there, and that was
    /// not given what is missing: it throws nothing then.
    pub(in crate::predicate_rules) fn is_element_there(
        &mut self,
        node: Node,
        within: &Within,
    ) -> bool {
        if node.kind(self.ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let of = node.expression(self.ast);
        self.is_within_bounds(node, within)
            && !self.lacks_of(node, within).any()
            // (No getter gives an element of an array.)
            && (self.is_array_value(of) || self.is_string_value(of) || !self.may_run_getter(node))
    }

    /// Whether `root` is a parameter that the caller of the guard gives what its type
    /// says.
    pub(super) fn is_given_by_caller(&mut self, root: Node, within: &Within) -> bool {
        let ast = self.ast;
        if root.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(root);
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::Parameter
            && declaration.initializer(ast).is_nil()
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            // (The first is the guard, whose own caller gives what its types say.)
            && within
                .iter()
                .skip(1)
                .all(|&(function, _)| function != declaration.parent(ast))
    }

    /// Whether the read `node` by an index, or of a member by its name, is of what is
    /// there: by what each way to it tells, and what is told before the calls that run it.
    pub(super) fn is_within_bounds(&mut self, node: Node, within: &Within) -> bool {
        let ast = self.ast;
        let array = past_casts(ast, node.expression(ast));
        let function = function_around(ast, node);
        if function.is_nil() || is_optional_chain(ast, node) {
            return false;
        }
        let key = (node.kind(ast) == SyntaxKind::ElementAccessExpression)
            .then(|| skip_parentheses(ast, node.argument_expression(ast)));
        if let Some(place) = key.and_then(|key| whole(ast, key))
            && self.is_made_with(array, place, function)
        {
            return true;
        }
        // (`v.slice(-1)[0]`.)
        if let Some(count) = key
            .and_then(|key| whole(ast, key))
            .and_then(|place| place.checked_add(1))
            && self.gives_as_many(array, count, &within.runs)
        {
            return true;
        }
        let Some(row) = self.row_of(node, array, function) else {
            return false;
        };
        let row = row.run_by(&within.runs);
        if self.is_key_there(&row) {
            return true;
        }
        let Some(key) = key else {
            return false;
        };
        self.is_key_of_loop(&row, key)
            || (self.is_array_value(array) || self.is_string_value(array))
                && self.is_index_within(&row, key)
                // (`m[k]` of a `Record<string, string[]>` may be a function.)
                && (!self.is_stranger(array) || self.is_array_tested(&row, array))
    }

    /// Whether each way to the read of `row` tests what it reads, `array`, by
    /// `Array.isArray`.
    fn is_array_tested(&mut self, row: &Row, array: Node) -> bool {
        let Some(symbol) = self.symbol_named(array) else {
            return false;
        };
        self.is_told_before(row.node, true, &mut |rules, passed| match passed {
            Passed::Test(test, outcome) => rules
                .is_array_test(test, outcome, What::Name(symbol))
                .then_some(true),
            _ => None,
        })
    }

    /// Whether the index of `target`, an element that is given a value, is no more than the
    /// length of its array, so that no hole is left before it; or another that the same pattern
    /// gives a value is the one before it.
    pub(super) fn is_next_to_an_element(&mut self, target: Node) -> bool {
        self.is_next_to_one_there(target) || self.is_next_in_pattern(target)
    }

    /// [`Self::is_next_to_an_element`], of `target` alone.
    pub(super) fn is_next_to_one_there(&mut self, target: Node) -> bool {
        let ast = self.ast;
        let array = past_casts(ast, target.expression(ast));
        let function = function_around(ast, target);
        if function.is_nil() {
            return false;
        }
        let key = skip_parentheses(ast, target.argument_expression(ast));
        if whole(ast, key) == Some(0) {
            return true;
        }
        let Some(row) = self.row_of(target, array, function) else {
            return false;
        };
        // (The index is taken before what is given, which may shorten the array.)
        let given = write_of(ast, target)
            .filter(|write| write.kind(ast) == SyntaxKind::BinaryExpression)
            .map(|write| write.right(ast));
        let is_hidden = given.is_some_and(|given| {
            row.hidden
                .iter()
                .any(|&(place, _)| is_node_descendant_of(ast, place, given))
        });
        let taken: Vec<Node> = row
            .shorteners
            .iter()
            .map(|one| one.at)
            .filter(|&at| given.is_some_and(|given| is_node_descendant_of(ast, at, given)))
            .collect();
        // (`v[i] = v.pop()!` of an index takes one, and leaves as many as that at least.)
        let takes_one = matches!(taken.as_slice(), &[one] if matches!(method_of(ast, one), Some("pop" | "shift")));
        let is_as_long = taken.is_empty();
        !is_hidden
            && (is_as_long && self.is_index_up_to_end(&row, key)
                || (is_as_long || takes_one)
                    && (self.is_found_or_less(&row, key, is_as_long)
                        || self.is_within_bounds(target, &Within::default())))
    }

    /// Whether `key`, a name by which what `row` reads is given an element, is less than its
    /// length (or, `or_equal`, no more), though it may be no index: what a search of it gave, or
    /// one that is tested so, on each way there past which nothing shortens it. (By `-1`, or by a
    /// fraction, a member is written, and no hole is left.)
    pub(super) fn is_found_or_less(&mut self, row: &Row, key: Node, or_equal: bool) -> bool {
        let ast = self.ast;
        let mut read_by = row.root.iter().chain(&row.keys);
        let is_assigned = read_by.any(|&name| self.checker.is_symbol_assigned(name));
        let Some(name) = self
            .symbol_named(key)
            .filter(|&name| !is_assigned && !self.checker.is_symbol_assigned(name))
        else {
            return false;
        };
        let is_found = self.is_found_in(name, row);
        if is_found && row.shorteners.is_empty() && row.cuts.is_empty() && row.hidden.is_empty() {
            return true;
        }
        let is_kept = self.is_kept_around(row);
        self.is_told_before(row.node, is_kept, &mut |rules, passed| match passed {
            Passed::Called(call) => rules.holds_any(call, &row.shorteners).then_some(false),
            Passed::Given(target) if row.cuts.contains(&target) => Some(false),
            Passed::Given(target) => rules
                .is_given_to(target, name)
                .then(|| is_found && rules.is_still_so(row, target)),
            Passed::Test(test, outcome) if !rules.holds_any(test, &row.shorteners) => rules
                .is_test_of_less((test, outcome), name, (row, or_equal))
                .then(|| rules.is_still_so(row, test)),
            Passed::Test(..) | Passed::Grown(_) | Passed::Case(_) => None,
        })
    }

    /// Whether the `const` of `name` is given what a search of what `row` reads gives.
    fn is_found_in(&mut self, name: SymbolId, row: &Row) -> bool {
        let Some(found) = self.value_of_const(name) else {
            return false;
        };
        self.is_place_in(found, row)
    }

    /// Whether what the search `search` gives is a place of what `row` reads: not where its own
    /// test may shorten that.
    pub(super) fn is_place_in(&mut self, search: Node, row: &Row) -> bool {
        let ast = self.ast;
        // (An empty text is found past the end of another.)
        let is_told_text = search.arguments(ast).first().is_some_and(|text| {
            let text = skip_parentheses(ast, text);
            text.kind(ast) == SyntaxKind::StringLiteral && !text.text(ast).is_empty()
        });
        self.searched_by(search)
            .is_some_and(|of| (is_told_text || self.is_array_value(of)) && self.is_read_of(of, row))
            && !self.holds_any(search, &row.shorteners)
            && !row
                .hidden
                .iter()
                .any(|&(place, _)| is_node_descendant_of(ast, place, search))
    }

    /// The list whose place, or `-1`, the search `call` gives.
    pub(super) fn searched_by(&mut self, call: Node) -> Option<Node> {
        let ast = self.ast;
        let is_search = matches!(
            method_of(ast, call)?,
            "findIndex" | "findLastIndex" | "indexOf" | "lastIndexOf"
        );
        let callee = skip_parentheses(ast, call.expression(ast));
        (is_search && !is_optional_chain(ast, call) && self.is_builtin_member(callee))
            .then(|| callee.expression(ast))
    }

    /// Whether `test`, of the outcome `outcome`, says that `name` is less than the length of
    /// what `row` reads, or (`or_equal`) no more.
    fn is_test_of_less(
        &mut self,
        (test, outcome): (Node, bool),
        name: SymbolId,
        (row, or_equal): (&Row, bool),
    ) -> bool {
        let ast = self.ast;
        let (test, outcome) = past_negations(ast, test, Some(outcome));
        let Some(outcome) = outcome.filter(|_| test.kind(ast) == SyntaxKind::BinaryExpression)
        else {
            return false;
        };
        super::sides(ast, test)
            .into_iter()
            .any(|(one, operator, other)| {
                let is_less = match operator {
                    SyntaxKind::LessThanToken => outcome,
                    SyntaxKind::LessThanEqualsToken => outcome && or_equal,
                    SyntaxKind::GreaterThanToken => !outcome && or_equal,
                    SyntaxKind::GreaterThanEqualsToken => !outcome,
                    _ => false,
                };
                is_less
                    && self.is_name_of(skip_parentheses(ast, one), name)
                    && self.is_length_of(other, row)
            })
    }

    /// Whether `node` reads the length of what `row` reads.
    pub(super) fn is_length_of(&mut self, node: Node, row: &Row) -> bool {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        node.kind(ast) == SyntaxKind::PropertyAccessExpression
            && node.name(ast).text(ast) == "length"
            && !is_optional_chain(ast, node)
            && self.is_read_of(node.expression(ast), row)
    }

    /// The path that `node` reads from a name or `this` (`NIL`).
    pub(super) fn path_read(&mut self, node: Node) -> Option<(SymbolId, Vec<Part>)> {
        let ast = self.ast;
        let mut path = Vec::new();
        let mut at = past_casts(ast, node);
        while is_access_expression(ast, at) {
            path.push(self.part_read(at)?);
            at = past_casts(ast, at.expression(ast));
        }
        path.reverse();
        let root = match at.kind(ast) {
            SyntaxKind::ThisKeyword => SymbolId::NIL,
            SyntaxKind::Identifier => {
                let symbol = self.checker.get_resolved_symbol(at);
                Some(symbol).filter(|&symbol| symbol != SymbolId::NIL)?
            }
            _ => return None,
        };
        Some((root, path))
    }

    /// The step that the access `node` is.
    pub(super) fn part_read(&mut self, node: Node) -> Option<Part> {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
            return Some(Part::Member(node.name(ast).text_name(ast)));
        }
        let mut key = skip_parentheses(ast, node.argument_expression(ast));
        if key.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_resolved_symbol(key);
            match self.value_of_const(symbol) {
                Some(value) if key_written(ast, value).is_some() => key = value,
                _ => {
                    return Some(symbol)
                        .filter(|&symbol| symbol != SymbolId::NIL)
                        .map(Part::By);
                }
            }
        }
        if let Some(place) = whole(ast, key) {
            return Some(Part::Place(place));
        }
        (key.kind(ast) != SyntaxKind::NumericLiteral)
            .then(|| key_written(ast, key))
            .flatten()
            .map(|text| Part::Member(ast.names.intern(text)))
    }

    /// Whether `node` reads what `row` does.
    pub(super) fn is_read_of(&mut self, node: Node, row: &Row) -> bool {
        self.path_read(node)
            .is_some_and(|(root, path)| root == row.array.root && *path == *row.array.path)
    }

    /// The read `node` of `array` in `function`, where the name it starts from is
    /// given nothing else and the flow tells what may shorten it.
    pub(super) fn row_of(&mut self, node: Node, array: Node, function: Node) -> Option<Row> {
        let mut row = self.row_unasked(node, array, function)?;
        if !row.is_member && self.is_string_value(array) {
            return Some(row);
        }
        self.shortened_by(&mut row)?;
        Some(row)
    }

    /// The array whose length `target` is, where that is given a value: with each other place
    /// where its length, or that of one that may be it, is.
    pub(super) fn row_cut_by(&mut self, target: Node) -> Option<Row> {
        let ast = self.ast;
        let function = function_around(ast, target);
        function.is_some().then_some(())?;
        let array = past_casts(ast, target.expression(ast));
        let mut row = self.row_unasked(target, array, function)?;
        let is_alone = !row.is_member && row.root.is_some_and(|root| self.is_kept_alone(root));
        let mut cuts = Vec::new();
        if let Some(root) = row.root {
            let own = self.own_shortened(root, row.held)?;
            let is_here = own.calls.iter().all(|&(at, _)| at == function)
                && own.cuts.iter().all(|&(at, _)| at == function);
            is_here.then_some(())?;
            cuts.extend(own.cuts.iter().map(|&(_, cut)| cut));
            row.shorteners = own.calls.iter().map(|&(_, call)| call).collect();
        }
        if !is_alone {
            let shortened = self.shortened_in(function, row.held, Apart::None)?;
            cuts.extend(shortened.cuts.iter());
            row.shorteners = row
                .shorteners
                .iter()
                .chain(shortened.calls.iter())
                .copied()
                .collect();
            row.hidden = self.hidden_of(function, row.held)?;
        }
        row.is_still = false;
        row.cuts = cuts.into();
        Some(row)
    }

    /// Gives `row` what may shorten what it reads; none where the flow does not tell when.
    pub(super) fn shortened_by(&mut self, row: &mut Row) -> Option<()> {
        // (What one name alone holds, no other shortens.)
        let alone = row
            .root
            .filter(|&root| !row.is_member && row.held == Held::Name && self.is_list_alone(root));
        if let Some(root) = alone {
            let own = self.shortened_alone(root, row.held);
            if own
                .and_then(|own| self.shortened_with(row, &own, true))
                .is_some()
            {
                return Some(());
            }
            // (Another function takes from it, which its calls tell.)
            if self.is_kept_alone(root) {
                return None;
            }
        }
        let is_alone = !row.is_member
            && row.held == Held::Key
            && row.root.is_some_and(|root| self.is_map_alone(root));
        let own = match row.root {
            Some(root) => self.own_shorteners(root, row.held)?,
            None => Rc::from([]),
        };
        self.shortened_with(row, &own, is_alone)
    }

    /// [`Self::shortened_by`], where `own` are the calls by its own name, and, where that alone
    /// holds it (`is_alone`), all.
    fn shortened_with(
        &mut self,
        row: &mut Row,
        own: &[(Node, Shortener)],
        is_alone: bool,
    ) -> Option<()> {
        let function = row.function;
        row.is_alone = is_alone && row.held == Held::Name;
        row.shorteners = Rc::from([]);
        row.hidden = Rc::from([]);
        if !is_alone {
            row.shorteners = self.shorteners_for(row, function)?;
            row.hidden = self.hidden_of(function, row.held)?;
        }
        let is_own_here = own.iter().all(|&(at, _)| at == function);
        let has_own_here = own.iter().any(|&(at, _)| at == function);
        row.is_still = row.shorteners.is_empty() && row.hidden.is_empty() && !has_own_here;
        if row.is_still && self.follow_around(row, own, is_alone).is_some() {
            row.is_followed = true;
            return Some(());
        }
        // (Another function takes from it at no place that is told.)
        is_own_here.then_some(())?;
        if has_own_here {
            let own = own.iter().map(|&(_, call)| call);
            row.shorteners = row.shorteners.iter().copied().chain(own).collect();
        }
        Some(())
    }

    /// Whether one name alone holds the `Map` or the `Set` that the `const` of `symbol` is given.
    fn is_map_alone(&mut self, symbol: SymbolId) -> bool {
        let Some(value) = self.value_of_const(symbol) else {
            return false;
        };
        let value = past_casts(self.ast, value);
        let declaration = self.checker.sym(symbol).value_declaration;
        value.kind(self.ast) == SyntaxKind::NewExpression
            && self.is_collection(value)
            && self.is_held_alone(symbol, declaration, value)
    }

    /// Gives `row`, whose function shortens nothing, what may shorten what it reads in each
    /// function around, where each runs the one within it in place: at that place what is told
    /// before it is still so.
    fn follow_around(
        &mut self,
        row: &mut Row,
        own: &[(Node, Shortener)],
        is_alone: bool,
    ) -> Option<()> {
        let mut shorteners: Vec<Shortener> = Vec::new();
        let mut hidden: Vec<(Node, bool)> = Vec::new();
        let mut functions = Vec::new();
        let mut at = row.function;
        loop {
            let around = function_around(self.ast, at);
            if around.is_nil() {
                break;
            }
            if !self.is_run_at_once(at) || !self.pay(1) {
                return None;
            }
            if !is_alone {
                shorteners.extend(self.shorteners_for(row, around)?.iter());
                hidden.extend(self.hidden_of(around, row.held)?.iter());
            }
            functions.push(around);
            at = around;
        }
        for &(function, call) in own {
            functions.contains(&function).then_some(())?;
            shorteners.push(call);
        }
        row.shorteners = shorteners.into();
        row.hidden = hidden.into();
        Some(())
    }

    /// [`Self::row_of`], where what may shorten it is not asked.
    pub(super) fn row_unasked(&mut self, node: Node, array: Node, function: Node) -> Option<Row> {
        let (start, path) = self.path_read(array)?;
        self.row_by_path(node, (start, path), function)
    }

    /// [`Self::row_unasked`], of what is read by `path` from the name `start` (`NIL` for `this`).
    pub(super) fn row_by_path(
        &mut self,
        node: Node,
        (start, path): (SymbolId, Vec<Part>),
        function: Node,
    ) -> Option<Row> {
        let ast = self.ast;
        let root = Some(start).filter(|&root| root != SymbolId::NIL);
        if root.is_some_and(|root| self.checker.is_symbol_assigned(root)) {
            return None;
        }
        let mut keys = Vec::new();
        let mut held = Held::Name;
        for part in &path {
            match *part {
                // (`m["1"]` is what `m[n]` may write too.)
                Part::Member(name) if is_place(ast, name) => {
                    held = Held::Element;
                }
                Part::Member(name) if held == Held::Name => {
                    // (A getter reads what is written by another name.)
                    let is_plain = self.implicit().getters_of(Some(name)).is_empty();
                    held = Held::Member(Some(name).filter(|_| is_plain));
                }
                Part::Member(_) if held == Held::Element => {}
                Part::Member(_) => held = Held::Member(None),
                Part::Place(_) => held = Held::Element,
                Part::By(key) => {
                    held = Held::Element;
                    // (One that another function gives a value is told nowhere.)
                    if self.checker.is_symbol_assigned(key) && !self.is_whole_in(key, function) {
                        return None;
                    }
                    keys.push(key);
                }
            }
        }
        let is_member = !path.is_empty();
        Some(Row {
            node,
            array: Array {
                function,
                root: start,
                path: Rc::from(path),
            },
            root,
            keys,
            function,
            held,
            is_member,
            shorteners: Rc::from([]),
            cuts: Rc::from([]),
            hidden: Rc::from([]),
            is_still: true,
            is_followed: false,
            is_alone: false,
            runs: Runs::default(),
        })
    }

    /// Whether `array` is written with an element at `place`, or is a `const` of
    /// what is, which nothing shortens.
    fn is_made_with(&mut self, array: Node, place: usize, function: Node) -> bool {
        let ast = self.ast;
        let mut made = array;
        if array.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_resolved_symbol(array);
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            made = past_casts(ast, value);
            let is_kept = if made.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                self.is_held_here(array, function)
            } else {
                let declaration = self.checker.sym(symbol).value_declaration;
                function_around(ast, declaration) == function
                    && self
                        .shorteners_of(function, Held::Name)
                        .is_some_and(|calls| calls.is_empty())
                    && self
                        .hidden_of(function, Held::Name)
                        .is_some_and(|calls| calls.is_empty())
            };
            if !is_kept
                || self
                    .own_shorteners(symbol, Held::Name)
                    .is_none_or(|calls| !calls.is_empty())
            {
                return false;
            }
        }
        self.count_made(made).is_some_and(|count| count > place)
    }

    /// How many elements an array that is written as `made` has at least: a literal,
    /// or a text split by another.
    pub(super) fn count_made(&mut self, made: Node) -> Option<usize> {
        let ast = self.ast;
        let made = past_casts(ast, made);
        match made.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                // (As many as are no spread of another's, which may have none.)
                let elements = || made.elements(ast).iter();
                let count = elements()
                    .filter(|one| one.kind(ast) != SyntaxKind::SpreadElement)
                    .count();
                elements()
                    .all(|one| one.kind(ast) != SyntaxKind::OmittedExpression)
                    .then_some(count)
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, made.expression(ast));
                let arguments: Vec<Node> = made.arguments(ast).iter().collect();
                let is_split = callee.kind(ast) == SyntaxKind::PropertyAccessExpression
                    && callee.name(ast).text(ast) == "split"
                    && !is_optional_chain(ast, made)
                    && matches!(arguments.as_slice(), [by] if by.kind(ast) == SyntaxKind::StringLiteral
                        && !by.text(ast).is_empty())
                    && self.is_string_value(callee.expression(ast));
                is_split.then_some(1)
            }
            _ => None,
        }
    }

    /// Whether the key that `row` is read by (none of `v.a`) is one of what it reads, by
    /// a test of it (`"a" in m`, `Object.hasOwn(m, k)`) or by the literal it is written
    /// as, on each way there past which nothing takes it away.
    fn is_key_there(&mut self, row: &Row) -> bool {
        let ast = self.ast;
        let Some(part) = self.part_read(row.node) else {
            return false;
        };
        if let Part::By(name) = part
            && self.checker.is_symbol_assigned(name)
        {
            return false;
        }
        let is_kept = self.is_kept_around(row);
        self.is_told_before(row.node, is_kept, &mut |rules, passed| match passed {
            Passed::Called(call) => rules.holds_any(call, &row.shorteners).then_some(false),
            Passed::Test(test, outcome) if !rules.holds_any(test, &row.shorteners) => rules
                .is_test_of_key(test, outcome, (row, part))
                .then(|| rules.is_still_so(row, test)),
            // (`m[k] = e`.)
            Passed::Given(target) if rules.is_what(target, What::Read(row, part)) => {
                Some(rules.is_still_so(row, target))
            }
            Passed::Given(target) => {
                let is_declared = target.kind(ast) == SyntaxKind::VariableDeclaration
                    && Some(target.symbol(ast)) == row.root;
                if is_declared {
                    return Some(
                        !row.is_member
                            && rules.is_written_with(target, part)
                            && rules.is_still_so(row, target),
                    );
                }
                row.keys
                    .iter()
                    .any(|&key| rules.is_given_to(target, key))
                    .then_some(false)
            }
            Passed::Test(..) | Passed::Grown(_) | Passed::Case(_) => None,
        })
    }

    /// Whether `declaration` gives its name an object literal with the member `part`.
    fn is_written_with(&mut self, declaration: Node, part: Part) -> bool {
        let ast = self.ast;
        let Part::Member(name) = part else {
            return false;
        };
        let made = declaration.initializer(ast);
        if made.is_nil() {
            return false;
        }
        let made = past_casts(ast, made);
        if made.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return false;
        }
        let mut is_written = false;
        for member in made.properties(ast).iter() {
            // (What is spread past it may give another value in its place.)
            is_written = member.kind(ast) != SyntaxKind::SpreadAssignment
                && (is_written
                    || matches!(
                        member.kind(ast),
                        SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
                    ) && matches!(
                        member.name(ast).kind(ast),
                        SyntaxKind::Identifier | SyntaxKind::StringLiteral
                    ) && member.name(ast).text_name(ast) == name);
        }
        is_written
    }

    /// Whether `test`, of the outcome `outcome`, asks whether what `row` reads has the
    /// member `part`, and it has.
    fn is_test_of_key(&mut self, test: Node, outcome: bool, (row, part): (&Row, Part)) -> bool {
        let ast = self.ast;
        let (test, Some(true)) = past_negations(ast, test, Some(outcome)) else {
            return false;
        };
        let (key, of) = match test.kind(ast) {
            SyntaxKind::BinaryExpression
                if test.operator_token(ast).kind(ast) == SyntaxKind::InKeyword =>
            {
                (test.left(ast), test.right(ast))
            }
            SyntaxKind::CallExpression if method_of(ast, test) == Some("hasOwn") => {
                let callee = skip_parentheses(ast, test.expression(ast));
                let holder = skip_parentheses(ast, callee.expression(ast));
                let mut arguments = test.arguments(ast).iter();
                let (Some(of), Some(key)) = (arguments.next(), arguments.next()) else {
                    return false;
                };
                if !self.is_global(holder) || holder.text(ast) != "Object" {
                    return false;
                }
                (key, of)
            }
            _ => return false,
        };
        let key = skip_parentheses(ast, key);
        // (`in` is true of what every object inherits, `toString`.)
        let is_own = test.kind(ast) == SyntaxKind::CallExpression;
        let is_key = match part {
            Part::Member(name) if !is_own && INHERITED.contains(&ast.names.text(&name)) => false,
            Part::By(_) if !is_own => false,
            Part::Member(name) => {
                let value = (key.kind(ast) == SyntaxKind::Identifier)
                    .then(|| self.checker.get_resolved_symbol(key))
                    .and_then(|symbol| self.value_of_const(symbol));
                key_written(ast, value.unwrap_or(key))
                    .is_some_and(|text| text == ast.names.text(&name))
            }
            Part::By(name) => self.is_name_of(key, name),
            Part::Place(_) => false,
        };
        is_key && self.is_read_of(of, row)
    }

    /// Whether `key` is a key that a loop takes of what `row` reads, or an index that
    /// one takes of a text, and nothing took an element away since.
    fn is_key_of_loop(&mut self, row: &Row, key: Node) -> bool {
        let ast = self.ast;
        if key.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(key);
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || self.checker.is_symbol_assigned(symbol) {
            return false;
        }
        // (`for (const [i, e] of v.entries())`.)
        let is_part = declaration.kind(ast) == SyntaxKind::BindingElement;
        if is_part && !is_first_of_pair(ast, declaration) {
            return false;
        }
        let Some(statement) = loop_of(ast, declaration) else {
            return false;
        };
        let of = if statement.kind(ast) == SyntaxKind::ForInStatement {
            Some(statement.expression(ast))
        } else {
            let method = if is_part { "entries" } else { "keys" };
            self.asked_for_keys(statement.expression(ast), method)
        };
        let Some(of) = of.filter(|&of| self.is_read_of(of, row)) else {
            return false;
        };
        // (The keys that `Object.keys(v)` lists stay when one is taken away.)
        let is_list = of.parent(ast).kind(ast) == SyntaxKind::CallExpression;
        if is_list && self.holds_any(statement, &row.shorteners)
            || row.is_member && !self.is_same_within(row, statement)
        {
            return false;
        }
        let is_kept = self.is_kept_around(row);
        self.is_told_before(row.node, is_kept, &mut |rules, passed| match passed {
            Passed::Given(target) if target == declaration => {
                Some(rules.is_still_so(row, declaration))
            }
            Passed::Given(target) => row
                .keys
                .iter()
                .any(|&key| rules.is_given_to(target, key))
                .then_some(false),
            Passed::Called(call) => rules.holds_any(call, &row.shorteners).then_some(false),
            Passed::Test(..) | Passed::Grown(_) | Passed::Case(_) => None,
        })
    }

    /// What the call `node` takes the keys of by `method`: `v` of `v.keys()` and of
    /// `Object.keys(v)`.
    pub(super) fn asked_for_keys(&mut self, node: Node, method: &str) -> Option<Node> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        if node.kind(ast) != SyntaxKind::CallExpression || is_optional_chain(ast, node) {
            return None;
        }
        let callee = skip_parentheses(ast, node.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || callee.name(ast).text(ast) != method
        {
            return None;
        }
        let of = skip_parentheses(ast, callee.expression(ast));
        if self.is_global(of) {
            return node
                .arguments(ast)
                .first()
                .filter(|_| of.text(ast) == "Object");
        }
        self.is_array_value(of).then_some(of)
    }

    /// Whether `row` reads the same array at each turn of the loop `statement`, which goes
    /// over the one that it met first.
    pub(super) fn is_same_within(&mut self, row: &Row, statement: Node) -> bool {
        // (A method of an array puts no other in the place of one that a member holds.)
        let is_put = row.shorteners.iter().any(|one| {
            let is_kept = matches!(row.held, Held::Member(_)) && one.taken != Taken::Any;
            !is_kept && self.holds(statement, one.at)
        });
        !is_put
            && !row
                .keys
                .iter()
                .any(|&key| self.checker.is_symbol_assigned(key))
    }

    /// Whether what `at` tells of what `row` reads is so where it is read, by what no flow
    /// shows: nothing hidden is run between, and `at` is not of the first run alone of a
    /// function around the read that calls itself.
    pub(super) fn is_still_so(&mut self, row: &Row, at: Node) -> bool {
        self.is_none_run_between(&row.hidden, at, row.node)
            && (row.shorteners.is_empty() && row.hidden.is_empty()
                || !self.is_out_of_run(at, row.node))
    }

    /// Whether `node` is or holds one of `calls`.
    pub(super) fn holds_any(&self, node: Node, calls: &[Shortener]) -> bool {
        calls.iter().any(|call| self.holds(node, call.at))
    }

    /// The calls of `function` that may take an element from an array that is `held` so,
    /// or give another in its place; none where the flow does not tell when one is
    /// run, or another write may.
    pub(super) fn shorteners_of(&mut self, function: Node, held: Held) -> Option<Shorteners> {
        self.shorteners_but(function, held, Apart::None)
    }

    /// [`Self::shorteners_of`], of what `row` reads: none by the name of another list that this
    /// alone holds.
    fn shorteners_for(&mut self, row: &Row, function: Node) -> Option<Shorteners> {
        let apart = match row.held {
            _ if !self.are_types_kept() => Apart::None,
            Held::Name | Held::Member(_) => match row.root {
                Some(root) if self.is_list_alone(root) => Apart::But(root),
                _ => Apart::Each,
            },
            Held::Element | Held::Key => Apart::None,
        };
        self.shorteners_but(function, row.held, apart)
    }

    fn shorteners_but(&mut self, function: Node, held: Held, apart: Apart) -> Option<Shorteners> {
        self.shortened_in(function, held, apart)
            .filter(|shortened| shortened.cuts.is_empty())
            .map(|shortened| shortened.calls)
    }

    /// [`Self::shorteners_of`], with the lengths that the flow tells to be given a value.
    fn shortened_in(&mut self, function: Node, held: Held, apart: Apart) -> Option<Shortened> {
        let asked = (function, held, apart);
        if let Some(known) = self.writers.shorteners.get(&asked) {
            return known.clone();
        }
        let found = self.shortened_now(function, held, apart);
        self.writers.shorteners.insert(asked, found.clone());
        found
    }

    fn shortened_now(&mut self, function: Node, held: Held, apart: Apart) -> Option<Shortened> {
        let ast = self.ast;
        let mut calls = Vec::new();
        let mut cuts = Vec::new();
        let mut leaves = FxHashMap::default();
        for act in self.acts_of(function).iter() {
            if !self.may_act_shorten(act, held) || self.is_apart(act, apart) {
                continue;
            }
            let at = act.at.filter(|&at| {
                at.kind(ast) == SyntaxKind::CallExpression
                    && !self.is_past_a_jump(at, function, &mut leaves)
            });
            let Some(at) = at else {
                let cut = act.target.filter(|&target| {
                    !act.given
                        && is_length_told(ast, target)
                        && !self.is_past_a_jump(target, function, &mut leaves)
                });
                cuts.push(cut?);
                continue;
            };
            let taken = match act.doing {
                Doing::Writes(_) if held != Held::Element && act.at == Some(act.node) => {
                    taken_by(ast, act.node)
                }
                _ => Taken::Any,
            };
            calls.push(Shortener { at, taken });
        }
        Some(Shortened {
            calls: calls.into(),
            cuts: cuts.into(),
        })
    }

    /// Whether `act` writes a list that a name alone holds, one of those that `apart` leaves out.
    fn is_apart(&mut self, act: &Act, apart: Apart) -> bool {
        apart != Apart::None
            && self
                .list_written(act)
                .is_some_and(|list| apart != Apart::But(list) && self.is_list_alone(list))
    }

    /// Whether `act` writes a list that a name alone holds.
    pub(super) fn is_of_a_list_alone(&mut self, act: &Act) -> bool {
        self.is_apart(act, Apart::Each)
    }

    /// The name of the list that `act` itself writes.
    fn list_written(&mut self, act: &Act) -> Option<SymbolId> {
        let ast = self.ast;
        matches!(act.doing, Doing::Writes(_)).then_some(())?;
        let written = match act.target {
            Some(target) => is_access_expression(ast, target).then(|| target.expression(ast))?,
            None => {
                method_of(ast, act.node)?;
                skip_parentheses(ast, act.node.expression(ast)).expression(ast)
            }
        };
        self.symbol_named(past_casts(ast, written))
    }

    /// Whether `act` may shorten an array that is `held` so, or give another in its
    /// place.
    fn may_act_shorten(&mut self, act: &Act, held: Held) -> bool {
        let ast = self.ast;
        let is_own = matches!(act.doing, Doing::Writes(_));
        if is_own && held != Held::Element && only_orders(ast, act.node)
            || is_own
                && held == Held::Key
                && matches!(method_of(ast, act.node), Some("add" | "set"))
            // (`xs.slice().pop()` takes none of `xs`.)
            || is_own && self.is_of_a_list_made_there(act.node)
        {
            return false;
        }
        !self.pay(1)
            || self
                .writes_of(act.doing, act.through_cast)
                .is_none_or(|effects| effects.iter().any(|effect| may_shorten(ast, effect, held)))
    }

    /// The calls that may shorten the array that the `const` of `symbol`
    /// is given where it is written, or a member of it, each with the function that runs it:
    /// what is written into an object that one name alone holds is no act of a function
    /// (`Rules::acts_of`). None where no call may.
    pub(super) fn own_shorteners(&mut self, symbol: SymbolId, held: Held) -> Option<OwnShorteners> {
        self.own_shortened(symbol, held)
            .filter(|shortened| shortened.cuts.is_empty())
            .map(|shortened| shortened.calls)
    }

    /// [`Self::own_shorteners`], with the lengths that the flow tells to be given a value.
    fn own_shortened(&mut self, symbol: SymbolId, held: Held) -> Option<OwnShortened> {
        let ast = self.ast;
        let is_made = self.value_of_const(symbol).is_some_and(|value| {
            matches!(
                past_casts(ast, value).kind(ast),
                SyntaxKind::ArrayLiteralExpression
                    | SyntaxKind::ObjectLiteralExpression
                    | SyntaxKind::NewExpression
            )
        });
        if !is_made {
            return Some(OwnShortened {
                calls: Rc::from([]),
                cuts: Rc::from([]),
            });
        }
        self.own_shortened_made(symbol, held)
    }

    /// The calls that may shorten the list that the `const` of `symbol` alone holds
    /// ([`Self::is_list_alone`]).
    fn shortened_alone(&mut self, symbol: SymbolId, held: Held) -> Option<OwnShorteners> {
        self.own_shortened_made(symbol, held)
            .filter(|shortened| shortened.cuts.is_empty())
            .map(|shortened| shortened.calls)
    }

    /// [`Self::own_shortened`], of what is made where it is given.
    fn own_shortened_made(&mut self, symbol: SymbolId, held: Held) -> Option<OwnShortened> {
        let ast = self.ast;
        let is_of_element = held == Held::Element;
        let asked = (symbol, held);
        if let Some(known) = self.writers.own_shorteners.get(&asked) {
            return known.clone();
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        let mut found = self.pay_walk(scope).then(Vec::new);
        let mut cuts = Vec::new();
        let mut leaves: FxHashMap<Node, _> = FxHashMap::default();
        for used in uses_of(ast, scope, declaration.name(ast).text(ast)) {
            let Some(calls) = &mut found else {
                break;
            };
            if used.parent(ast) == declaration || !self.is_name_of(used, symbol) {
                continue;
            }
            let written = if held == Held::Key {
                key_taken_by(ast, used)
            } else {
                written_by(ast, used)
            };
            match written {
                // (Another element in the place of one is another array to read of.)
                Written::Not if is_of_element && !leaves_each(ast, used) => found = None,
                Written::Not => {}
                Written::Call(_) if is_of_element => found = None,
                Written::Call(call) => {
                    let function = function_around(ast, used);
                    let leaves = leaves.entry(function).or_default();
                    if self.is_past_a_jump(call, function, leaves) {
                        found = None;
                    } else {
                        let taken = taken_by(ast, call);
                        calls.push((function, Shortener { at: call, taken }));
                    }
                }
                Written::Length(target) if !is_of_element => {
                    let function = function_around(ast, used);
                    let leaves = leaves.entry(function).or_default();
                    if self.is_past_a_jump(target, function, leaves) {
                        found = None;
                    } else {
                        cuts.push((function, target));
                    }
                }
                Written::Length(_) | Written::Else => found = None,
            }
        }
        let found = found.map(|calls| OwnShortened {
            calls: calls.into(),
            cuts: cuts.into(),
        });
        self.writers.own_shorteners.insert(asked, found.clone());
        found
    }

    /// Whether nothing that the functions around that of `row` run may take an element
    /// from an array: what one of them tells of its length is so where the
    /// function, a value, is called.
    pub(super) fn is_kept_around(&mut self, row: &Row) -> bool {
        // (What a module tells, any function may undo.)
        let outermost = outermost_of(self.ast, row.node).filter(|&one| one != row.function);
        let are_keys_kept = row
            .keys
            .iter()
            .all(|&key| !self.checker.is_symbol_assigned(key));
        if row.is_followed && outermost.is_some() {
            return are_keys_kept;
        }
        row.is_still
            && are_keys_kept
            && outermost.is_some_and(|outermost| {
                self.shorteners_for(row, outermost)
                    .is_some_and(|calls| calls.is_empty())
                    && self
                        .hidden_of(outermost, row.held)
                        .is_some_and(|calls| calls.is_empty())
            })
            && (self.is_run_within(row.function)
                // (None but the function itself has an array that a name alone holds.)
                || row.is_alone)
    }

    /// Whether each function from `function` to the outermost around it is run by the one
    /// it is written in alone, before that ends: called by its name or in place, or by a
    /// method that is given it ([`RUNS`]). Another may run it past any write.
    fn is_run_within(&mut self, function: Node) -> bool {
        if let Some(&known) = self.writers.run_within.get(&function) {
            return known;
        }
        let mut at = function;
        let mut is_within = true;
        while is_within {
            let around = function_around(self.ast, at);
            if around.is_nil() {
                break;
            }
            is_within = self.is_run_by(at, around);
            at = around;
        }
        self.writers.run_within.insert(function, is_within);
        is_within
    }

    /// Whether `function` is run by the call that it is written in, and by nothing else.
    pub(super) fn is_run_in_place(&mut self, function: Node) -> bool {
        let ast = self.ast;
        get_function_flags(ast, function) == FunctionFlags::NORMAL
            && as_it_is_used(ast, function).is_some_and(|used| self.is_use_run(used))
    }

    /// The call that runs `function`, written there, before it returns.
    pub(super) fn call_in_place(&mut self, function: Node) -> Option<Node> {
        let used = as_it_is_used(self.ast, function).filter(|_| self.is_run_in_place(function))?;
        Some(used.parent(self.ast))
    }

    /// The call of a method of the prelude that runs `function`, written there, for each
    /// element of a list, if one does, with the list and the place of the index among what
    /// `function` is given.
    pub(super) fn listed_for(&mut self, function: Node) -> Option<(Node, usize)> {
        let ast = self.ast;
        let used = as_it_is_used(ast, function).filter(|_| self.is_run_in_place(function))?;
        let call = used.parent(ast);
        if call.expression(ast) == used {
            return None;
        }
        let place = match method_of(ast, call)? {
            "replace" | "replaceAll" | "sort" | "toSorted" => return None,
            "reduce" | "reduceRight" => 2,
            "from" => return Some((call.arguments(ast).first()?, 1)),
            _ => 1,
        };
        Some((
            skip_parentheses(ast, call.expression(ast)).expression(ast),
            place,
        ))
    }

    /// [`Self::is_run_within`], of `function` alone, written in `around`.
    pub(super) fn is_run_by(&mut self, function: Node, around: Node) -> bool {
        let ast = self.ast;
        if self.is_run_in_place(function) {
            return true;
        }
        let Some(used) = as_it_is_used(ast, function)
            .filter(|_| get_function_flags(ast, function) == FunctionFlags::NORMAL)
        else {
            return false;
        };
        let declaration = used.parent(ast);
        let is_named = declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && is_var_const(ast, declaration)
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
        if !is_named || !self.pay_walk(around) {
            return false;
        }
        let symbol = declaration.symbol(ast);
        uses_of(ast, around, declaration.name(ast).text(ast))
            .into_iter()
            .filter(|&used| used.parent(ast) != declaration)
            .all(|used| {
                !self.is_name_of(used, symbol)
                    || self.is_use_run(used) && self.is_run_there(used, function, around)
            })
    }

    /// Whether each function around `used` within `around` is run in place: up to
    /// `function` itself, where it calls itself.
    pub(super) fn is_run_there(&mut self, used: Node, function: Node, around: Node) -> bool {
        let mut at = function_around(self.ast, used);
        while at != around && at != function {
            if at.is_nil() || !self.is_run_in_place(at) {
                return false;
            }
            at = function_around(self.ast, at);
        }
        true
    }

    /// Whether the function that `used` gives is run there: called, or given to a method
    /// that runs it.
    fn is_use_run(&mut self, used: Node) -> bool {
        let ast = self.ast;
        let call = used.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        if call.expression(ast) == used {
            return true;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let Some(method) = method_of(ast, call).filter(|method| RUNS.contains(method)) else {
            return false;
        };
        let place = usize::from(matches!(method, "from" | "replace" | "replaceAll"));
        call.arguments(ast).iter().nth(place) == Some(used) && self.is_builtin_member(callee)
    }

    /// Whether `function` is run where it is written ([`Self::is_run_in_place`]), before a
    /// name is given a value again: what is given past it may do so.
    pub(super) fn is_run_at_once(&mut self, function: Node) -> bool {
        let ast = self.ast;
        let Some(used) = as_it_is_used(ast, function).filter(|_| self.is_run_in_place(function))
        else {
            return false;
        };
        let call = used.parent(ast);
        let mut arguments = call.arguments(ast).iter();
        call.expression(ast) == used
            || arguments.any(|argument| argument == used)
                && arguments.all(|argument| self.is_still(argument))
    }

    /// Whether `node`, and what it runs, holds no write, and no call that is not followed.
    pub(super) fn is_still(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut met = FxHashSet::default();
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if matches!(
                node.kind(ast),
                SyntaxKind::CallExpression | SyntaxKind::NewExpression
            ) {
                for doing in self.doings_of_call(node) {
                    let Doing::Runs(function) = doing else {
                        return false;
                    };
                    if met.insert(function) {
                        stack.push(function);
                    }
                }
            }
            let may_write = matches!(
                node.kind(ast),
                SyntaxKind::DeleteExpression
                    | SyntaxKind::PostfixUnaryExpression
                    | SyntaxKind::TaggedTemplateExpression
            ) || node.kind(ast) == SyntaxKind::PrefixUnaryExpression
                && is_assignment_target(ast, node.operand(ast))
                || is_assignment_expression(ast, node, false);
            if may_write || !self.pay(1) {
                return false;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        true
    }

    /// The calls of the function of `row` past which the array may be longer than it was,
    /// or another; none where another function, or no call, may make it so.
    pub(super) fn growers_of(&mut self, row: &Row) -> Option<Shorteners> {
        let element = self.element_read(row);
        self.growers_by(row, element)
    }

    /// The type of an element of the array that `row` reads; none where its node, a call that
    /// gives the array on, tells none.
    fn element_read(&mut self, row: &Row) -> Option<TypeId> {
        let ast = self.ast;
        let node = row.node;
        if node.kind(ast) == SyntaxKind::ElementAccessExpression
            && self.is_read_of(node.expression(ast), row)
        {
            return self.type_of(node);
        }
        // (`xs.length`, and `xs` of `xs.slice(1)`.)
        let list = if self.is_read_of(node, row) {
            node
        } else if is_access_expression(ast, node) && self.is_read_of(node.expression(ast), row) {
            node.expression(ast)
        } else {
            return None;
        };
        let list = self.type_of(list)?;
        self.elements_of(list).map(|(_, of_all)| of_all)
    }

    /// [`Self::growers_of`], of an array of the elements `element`.
    pub(super) fn growers_by(&mut self, row: &Row, element: Option<TypeId>) -> Option<Shorteners> {
        let asked = (row.function, row.held, row.root, element);
        if let Some(known) = self.writers.growers.get(&asked) {
            return known.clone();
        }
        let found = self.growers_now(row, element);
        self.writers.growers.insert(asked, found.clone());
        found
    }

    fn growers_now(&mut self, row: &Row, element: Option<TypeId>) -> Option<Shorteners> {
        let ast = self.ast;
        let mut found = Vec::new();
        for act in self.acts_of(row.function).iter() {
            let is_own = matches!(act.doing, Doing::Writes(_)) && act.at == Some(act.node);
            if is_own && row.held != Held::Element && leaves_as_long(ast, act.node) {
                continue;
            }
            let own = Some(act).filter(|_| matches!(act.doing, Doing::Writes(_)));
            let own = own.and_then(|act| self.elements_written(act));
            let effects = self
                .pay(1)
                .then(|| self.writes_of(act.doing, act.through_cast));
            let may_grow = effects.flatten().is_none_or(|effects| {
                effects.iter().any(|effect| {
                    let is_element = match effect.key {
                        Key::Element => true,
                        Key::Named(name) => is_place(ast, name),
                        Key::Any => false,
                    };
                    // (An array of another type is another.)
                    let written = own.or(effect.target).or(match effect.value {
                        Value::Told(ty) if effect.adds => Some(ty),
                        _ => None,
                    });
                    let is_another = !effect.through_cast
                        && effect.cast_from.is_none()
                        && element.zip(written).is_some_and(|(element, written)| {
                            !self.is_of(element, written) && !self.is_of(written, element)
                        });
                    !is_another && (effect.adds || is_element || may_shorten(ast, effect, row.held))
                })
            });
            if may_grow {
                // (The flow has a node of its own of each target.)
                let target = act.target.filter(|&target| {
                    !act.given
                        && !is_element_set(ast, act.node)
                        && is_narrowable_reference(ast, target)
                });
                found.push(target.or(act.at)?);
            }
        }
        // (What is written into an object that one name holds is no act.)
        if let Some(root) = row.root
            && self.value_of_const(root).is_some()
        {
            found.extend(self.own_growers(root, row)?);
        }
        let mut leaves = FxHashMap::default();
        let is_told = found.iter().all(|&at| {
            (at.kind(ast) == SyntaxKind::CallExpression
                || is_element_set(ast, at)
                || is_access_expression(ast, at) && is_narrowable_reference(ast, at))
                && !self.is_past_a_jump(at, row.function, &mut leaves)
        });
        let taken = Taken::Any;
        is_told.then(|| {
            found
                .into_iter()
                .map(|at| Shortener { at, taken })
                .collect()
        })
    }

    /// The type of the elements of the array that `act` itself writes.
    fn elements_written(&mut self, act: &Act) -> Option<TypeId> {
        let ast = self.ast;
        let of = match act.target {
            Some(target) => target.expression(ast),
            None if method_of(ast, act.node).is_some() => {
                skip_parentheses(ast, act.node.expression(ast)).expression(ast)
            }
            None => return None,
        };
        let ty = self.type_of(of)?;
        self.elements_of(ty).map(|(_, of_all)| of_all)
    }

    /// The calls by the `const` `root` that may make what it holds longer, or a member
    /// of it, each in the function of `row`.
    fn own_growers(&mut self, root: SymbolId, row: &Row) -> Option<Vec<Node>> {
        let ast = self.ast;
        let declaration = self.checker.sym(root).value_declaration;
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        if !self.pay_walk(scope) {
            return None;
        }
        let mut found = Vec::new();
        for used in uses_of(ast, scope, declaration.name(ast).text(ast)) {
            let at = path_from(ast, used);
            let around = at.parent(ast);
            let is_called =
                around.kind(ast) == SyntaxKind::CallExpression && around.expression(ast) == at;
            let is_write = if is_called {
                method_of(ast, around).is_some_and(is_writer)
                    && (row.held == Held::Element || !leaves_as_long(ast, around))
            } else {
                at != used
                    && (is_assignment_target(ast, at)
                        || around.kind(ast) == SyntaxKind::DeleteExpression)
            };
            if !is_write || !self.is_name_of(used, root) {
                continue;
            }
            if function_around(ast, used) != row.function {
                return None;
            }
            found.push(around);
        }
        Some(found)
    }

    /// The place of the element of what `row` reads that `node`, which is evaluated,
    /// reads a member of: it throws where there is none.
    pub(super) fn place_read_through(&mut self, node: Node, row: &Row) -> Option<usize> {
        let ast = self.ast;
        let node = past_casts(ast, node);
        if node.kind(ast) != SyntaxKind::PropertyAccessExpression || is_optional_chain(ast, node) {
            return None;
        }
        let element = past_casts(ast, node.expression(ast));
        if element.kind(ast) != SyntaxKind::ElementAccessExpression
            || is_optional_chain(ast, element)
            || !self.is_read_of(element.expression(ast), row)
        {
            return None;
        }
        whole(ast, element.argument_expression(ast))
    }
}

/// The calls that shorten what one name alone holds, each with the function that runs it.
pub(in crate::predicate_rules) type OwnShorteners = Rc<[(Node, Shortener)]>;

/// What the use `used` of the name of a `Map` or a `Set` does to its keys.
fn key_taken_by(ast: &Ast, used: Node) -> Written {
    let call = path_from(ast, used).parent(ast);
    match method_of(ast, call) {
        Some("clear" | "delete") => Written::Call(call),
        _ => Written::Not,
    }
}

/// What a use of a name does to the object that it holds.
enum Written {
    /// It takes no element away.
    Not,
    /// This call may.
    Call(Node),
    /// This, its length, is given a value.
    Length(Node),
    /// Something else may.
    Else,
}

/// The longest path that is read from the use `used` of a name.
fn path_from(ast: &Ast, used: Node) -> Node {
    let mut at = used;
    loop {
        let around = at.parent(ast);
        let is_read = is_access_expression(ast, around) && around.expression(ast) == at;
        if !is_read && past_marks(ast, around) == around {
            return at;
        }
        at = around;
    }
}

/// Whether the use `used` of a name, which takes nothing away ([`written_by`]), leaves
/// each element that is there where it is.
fn leaves_each(ast: &Ast, used: Node) -> bool {
    let at = path_from(ast, used);
    let around = at.parent(ast);
    let is_called = around.kind(ast) == SyntaxKind::CallExpression && around.expression(ast) == at;
    if is_called {
        !only_orders(ast, around)
    } else {
        at == used || !is_assignment_target(ast, at)
    }
}

/// What the use `used` of a name does to the object it holds, or to a member of it.
fn written_by(ast: &Ast, used: Node) -> Written {
    let at = path_from(ast, used);
    let around = at.parent(ast);
    if around.kind(ast) == SyntaxKind::CallExpression
        && around.expression(ast) == at
        && at.kind(ast) == SyntaxKind::PropertyAccessExpression
    {
        let method = at.name(ast).text(ast);
        let is_kept = !is_writer(method) || method == "push" || only_orders(ast, around);
        return if is_kept {
            Written::Not
        } else {
            Written::Call(around)
        };
    }
    let is_removed = around.kind(ast) == SyntaxKind::DeleteExpression;
    if at == used || !is_removed && !is_assignment_target(ast, at) {
        return Written::Not;
    }
    // (`v[0] = "a"` leaves it as long, or makes it longer.)
    let is_element = at.kind(ast) == SyntaxKind::ElementAccessExpression
        && past_marks(ast, at.expression(ast)) == used;
    let is_length =
        !is_removed && is_length_told(ast, at) && past_marks(ast, at.expression(ast)) == used;
    if is_element && !is_removed {
        Written::Not
    } else if is_length {
        Written::Length(at)
    } else {
        Written::Else
    }
}
