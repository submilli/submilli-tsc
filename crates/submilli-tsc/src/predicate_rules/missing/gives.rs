//! What a method of the prelude's gives where a mark says that it gives something (PRF-277,
//! D-1679): an element of a list that is made of another there (`xs.slice(-1).pop()!`), the value
//! of a key that a `Map` is written with (`new Map([["a", e]]).get("a")!`), and what a `find` or a
//! `filter` gives past a `some` of the same test; and which list is no other, as nothing else
//! holds what is made there (PRF-293, D-1729).
//!
//! What it does not own: what is stored in what it gives (`stored`), and the keys that a test
//! tells of (`marks`).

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

use rustc_hash::FxHashSet;

use super::bounds::{method_of, outermost_of, root_of};
use super::least::{NESTED, number, steps_within};
use super::marks::Key;
use super::runs::Runs;
use super::{Passed, function_around};
use crate::ast::{
    Ast, get_combined_modifier_flags, get_source_file_of_node, is_assignment_target, is_block,
    is_optional_chain, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_negations, uses_of};
use crate::predicate_rules::writers::{Doing, may_change_its_own};
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind, TypeFlags};
use crate::scanner_util::get_text_of_node;

/// The lists, each made of the next, that are followed.
const LISTS: usize = 8;

/// The methods of an array that make another.
const MAKES: &[&str] = &[
    "concat",
    "filter",
    "flat",
    "flatMap",
    "map",
    "slice",
    "splice",
    "toReversed",
    "toSorted",
    "toSpliced",
];

/// The methods of a `Map` that take no key away.
const KEEPS_KEYS: &[&str] = &["entries", "forEach", "get", "has", "keys", "set", "values"];

impl Rules<'_, '_, '_> {
    /// Whether `list`, a list that is made where it is written, has `count` elements at least,
    /// where `runs` run what makes it.
    pub(super) fn gives_as_many(&mut self, list: Node, count: usize, runs: &Runs) -> bool {
        self.is_made_as_long(list, count, (runs, NESTED))
    }

    /// [`Self::gives_as_many`], of a list that a name was given, asked `nested` within others: one
    /// of the lists that it is made of has as many as are asked.
    pub(super) fn is_made_as_long(
        &mut self,
        list: Node,
        count: usize,
        (runs, nested): (&Runs, usize),
    ) -> bool {
        let ast = self.ast;
        let mut left = vec![(list, count, LISTS)];
        while let Some((list, count, lists)) = left.pop() {
            let whole = past_casts(ast, list);
            let Some(lists) = lists.checked_sub(1).filter(|_| self.pay(1)) else {
                continue;
            };
            if self.hides_an_element(list) {
                continue;
            }
            match whole.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => {
                    let elements: Vec<Node> = whole.elements(ast).iter().collect();
                    let is_spread = |one: &Node| one.kind(ast) == SyntaxKind::SpreadElement;
                    let own = elements.iter().filter(|one| !is_spread(one)).count();
                    let Some(rest) = count.checked_sub(own).filter(|&rest| rest > 0) else {
                        return true;
                    };
                    let spreads = elements.iter().filter(|one| is_spread(one));
                    // (Of several, which has them is not told of.)
                    if spreads.clone().count() > 1 && !self.are_types_kept() {
                        continue;
                    }
                    left.extend(spreads.map(|of| (of.expression(ast), rest, lists)));
                }
                SyntaxKind::CallExpression if self.is_filter_told(whole, count) => return true,
                SyntaxKind::CallExpression => {
                    if let Some((of, count)) = self.taken_of(whole, count) {
                        left.push((of, count, lists));
                    }
                    let added = self.concatenated_by(whole).into_iter();
                    left.extend(added.map(|of| (of, count, lists)));
                }
                _ => {
                    if self.is_as_long(whole, count, (runs, nested)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// The lists that the call `call` of a `concat` of the prelude's makes one of.
    fn concatenated_by(&mut self, call: Node) -> Vec<Node> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        let is_concat = method_of(ast, call) == Some("concat")
            && !is_optional_chain(ast, call)
            && self.is_builtin_member(callee)
            && self.are_types_kept();
        if !is_concat {
            return Vec::new();
        }
        std::iter::once(callee.expression(ast))
            .chain(call.arguments(ast).iter())
            .filter(|&of| of.kind(ast) != SyntaxKind::SpreadElement && self.is_array_value(of))
            .collect()
    }

    /// Whether the call `call`, a `filter` of the prelude's, gives `count` elements, none or one,
    /// as a `some` of the same test found one ([`Self::is_find_told`]).
    fn is_filter_told(&mut self, call: Node, count: usize) -> bool {
        let ast = self.ast;
        if count > 1 || method_of(ast, call) != Some("filter") || is_optional_chain(ast, call) {
            return false;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let of = callee.expression(ast);
        let mut given = call.arguments(ast).iter();
        let (Some(test), None) = (given.next(), given.next()) else {
            return false;
        };
        self.is_builtin_member(callee)
            && self.is_array_value(of)
            && self.are_types_kept()
            && self.is_find_told(call, of, test)
    }

    /// Whether `call` calls a method of the prelude's of a list that is made where it is written,
    /// which no other name holds.
    pub(super) fn is_of_a_list_made_there(&mut self, call: Node) -> bool {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || !self.is_builtin_member(callee)
        {
            return false;
        }
        let of = past_casts(ast, callee.expression(ast));
        of.kind(ast) == SyntaxKind::ArrayLiteralExpression || self.makes_a_list(of)
    }

    /// Whether `node` calls a method of the prelude's that makes a list, of another.
    pub(super) fn makes_a_list(&mut self, node: Node) -> bool {
        let ast = self.ast;
        method_of(ast, node).is_some_and(|method| MAKES.contains(&method)) && {
            let made_by = skip_parentheses(ast, node.expression(ast));
            self.is_builtin_member(made_by) && self.is_array_value(made_by.expression(ast))
        }
    }

    /// Whether one name alone, the `const` `symbol`, holds the list that it is given, which is
    /// made there.
    pub(super) fn is_list_alone(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        self.is_kept_alone(symbol)
            || self.value_of_const(symbol).is_some_and(|value| {
                let made = past_casts(ast, value);
                let declaration = self.checker.sym(symbol).value_declaration;
                (made.kind(ast) == SyntaxKind::ArrayLiteralExpression || self.makes_a_list(made))
                    && self.are_types_kept()
                    && self.is_held_alone(symbol, declaration, value)
            })
    }

    /// Whether the array that `list` names has `count` elements where it is read there.
    fn is_as_long(&mut self, list: Node, count: usize, (runs, nested): (&Runs, usize)) -> bool {
        let function = function_around(self.ast, list);
        function.is_some()
            && self.is_array_value(list)
            // (`m[k]` of a `Record<string, string[]>` may be a function.)
            && !self.is_stranger(list)
            && self
                .row_of(list, list, function)
                .is_some_and(|row| self.has_as_many_within(&row.run_by(runs), count, nested))
    }

    /// The array that the call `call` of a method of the prelude's makes a list of, and how many
    /// elements it has at least where the list has `count`.
    fn taken_of(&mut self, call: Node, count: usize) -> Option<(Node, usize)> {
        let ast = self.ast;
        if let Some(of) = self.copied_by(call) {
            return Some((of, count));
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let method = method_of(ast, call)?;
        if is_optional_chain(ast, call) || !self.is_builtin_member(callee) {
            return None;
        }
        let of = callee.expression(ast);
        self.is_array_value(of).then_some(())?;
        let mut given = Vec::new();
        if method == "reverse" {
            return Some((of, count));
        }
        (method == "slice").then_some(())?;
        for argument in call.arguments(ast).iter() {
            given.push(number(ast, argument)?);
        }
        let asked = i64::try_from(count).ok()?;
        let of_all = match *given.as_slice() {
            [from] if from < 0 => (from.checked_neg()? >= asked).then_some(asked)?,
            [from] => from.checked_add(asked)?,
            [from, to] if from >= 0 && to >= 0 => {
                (to.checked_sub(from)? >= asked).then_some(())?;
                from.checked_add(asked)?
            }
            _ => return None,
        };
        Some((of, usize::try_from(of_all).ok()?))
    }

    /// Whether the `Map` `of` is written with the key `asked`, itself or by a `const` of which
    /// nothing takes a key away.
    pub(super) fn is_key_written(&mut self, of: Node, asked: Key) -> bool {
        let ast = self.ast;
        if matches!(asked, Key::By(_)) {
            return false;
        }
        let mut made = past_casts(ast, of);
        if let Some(symbol) = self.symbol_named(made) {
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            if !self.keeps_its_keys(symbol) {
                return false;
            }
            made = past_casts(ast, value);
        }
        if made.kind(ast) != SyntaxKind::NewExpression || made.argument_list(ast).is_nil() {
            return false;
        }
        let class = skip_parentheses(ast, made.expression(ast));
        if !self.is_global(class) || class.text(ast) != "Map" {
            return false;
        }
        let Some(pairs) = made
            .arguments(ast)
            .first()
            .map(|pairs| past_casts(ast, pairs))
            .filter(|pairs| pairs.kind(ast) == SyntaxKind::ArrayLiteralExpression)
        else {
            return false;
        };
        pairs.elements(ast).iter().any(|pair| {
            let pair = past_casts(ast, pair);
            pair.kind(ast) == SyntaxKind::ArrayLiteralExpression
                && pair
                    .elements(ast)
                    .iter()
                    .next()
                    .is_some_and(|key| self.key_asked(key) == Some(asked))
        })
    }

    /// Whether each use of the `const` `symbol`, a `Map`, only calls what takes no key away.
    fn keeps_its_keys(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        let scope = outermost_of(ast, declaration);
        let is_outer = scope.is_none() && !self.is_script
            || get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::EXPORT);
        let scope = scope.unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        !is_outer
            && self.pay_walk(scope)
            && uses_of(ast, scope, declaration.name(ast).text(ast))
                .into_iter()
                .filter(|&used| used.parent(ast) != declaration)
                .all(|used| {
                    let read = used.parent(ast);
                    let call = read.parent(ast);
                    let is_call = read.kind(ast) == SyntaxKind::PropertyAccessExpression
                        && call.kind(ast) == SyntaxKind::CallExpression
                        && call.expression(ast) == read
                        && KEEPS_KEYS.contains(&read.name(ast).text(ast));
                    // (`{ m }` gives it away, whatever the name resolves to.)
                    let is_given = matches!(
                        read.kind(ast),
                        SyntaxKind::ExportSpecifier | SyntaxKind::ShorthandPropertyAssignment
                    );
                    !is_given
                        && (is_call && !self.hands_map_on(call)
                            || read.kind(ast) == SyntaxKind::ForOfStatement
                            || !self.is_name_of(used, symbol))
                })
    }

    /// Whether `call`, of a method of a `Map`, gives the `Map` itself to another: `set`, whose
    /// value is used, or `forEach`, whose callback takes it.
    fn hands_map_on(&self, call: Node) -> bool {
        let ast = self.ast;
        match method_of(ast, call) {
            Some("set") => call.parent(ast).kind(ast) != SyntaxKind::ExpressionStatement,
            Some("forEach") => call.arguments(ast).first().is_none_or(|callback| {
                let callback = skip_parentheses(ast, callback);
                callback.kind(ast) != SyntaxKind::ArrowFunction
                    || callback.parameters(ast).len() > 2
                    || callback
                        .parameters(ast)
                        .iter()
                        .any(|one| one.dot_dot_dot_token(ast).is_some())
            }),
            _ => false,
        }
    }

    /// Whether a test on each way to `call`, a `find` of the test `test` in `of`, tells that a
    /// `some` of the same test found one, in a function that writes nothing.
    pub(super) fn is_find_told(&mut self, call: Node, of: Node, test: Node) -> bool {
        let ast = self.ast;
        let function = function_around(ast, call);
        if function.is_nil()
            || !self.acts_of_made_alone(function)
            || !self.writes_none_of(function, [of, test])
            || self.runs_unshown(function)
            || !self.is_plain_test(test)
        {
            return false;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let of = past_casts(ast, of);
        let Some(row) = self.row_of(callee, of, function) else {
            return false;
        };
        self.is_told_before(callee, false, &mut |rules, passed| match passed {
            Passed::Test(tested, outcome) => {
                let (tested, Some(true)) = past_negations(ast, tested, Some(outcome)) else {
                    return None;
                };
                let is_some =
                    method_of(ast, tested) == Some("some") && !is_optional_chain(ast, tested) && {
                        let some = skip_parentheses(ast, tested.expression(ast));
                        rules.is_builtin_member(some)
                            && rules.is_read_of(some.expression(ast), &row)
                    };
                let given = tested.arguments(ast);
                (is_some && given.len() == 1)
                    .then(|| given.first())
                    .flatten()
                    .is_some_and(|given| rules.is_same_test(given, test))
                    .then_some(true)
            }
            // (Each turn of a loop declares another.)
            Passed::Given(target) => row
                .root
                .into_iter()
                .chain(row.keys.iter().copied())
                .any(|name| rules.is_given_to(target, name))
                .then_some(false),
            Passed::Called(_) | Passed::Grown(_) | Passed::Case(_) => None,
        })
    }

    /// Whether all that `function` writes or runs is of lists that it makes, which nothing else
    /// holds.
    fn acts_of_made_alone(&mut self, function: Node) -> bool {
        let acts = self.acts_of(function);
        (acts.is_empty() || self.are_types_kept())
            && acts.iter().all(|act| {
                matches!(act.doing, Doing::Writes(_))
                    && (self.is_of_a_list_made_there(act.node) || self.is_of_a_list_alone(act))
            })
    }

    /// Whether `function` itself writes no member and no element of what `read` names, of what one
    /// name alone holds either, which is no act of it.
    fn writes_none_of(&mut self, function: Node, read: [Node; 2]) -> bool {
        let ast = self.ast;
        let known = self.writers.roots_written.get(&function).cloned();
        let written = known.unwrap_or_else(|| {
            let written = self.roots_written(function).map(Rc::new);
            let kept = written.clone();
            self.writers.roots_written.insert(function, kept);
            written
        });
        written.is_some_and(|written| {
            written.is_empty()
                || read.into_iter().all(|node| {
                    self.pay_walk(node)
                        && names_in(ast, node)
                            .into_iter()
                            .all(|name| !written.contains(&self.checker.get_resolved_symbol(name)))
                })
        })
    }

    /// The names that `function` writes a member or an element of; none where one is written of
    /// what has no name.
    fn roots_written(&mut self, function: Node) -> Option<FxHashSet<SymbolId>> {
        let ast = self.ast;
        let mut written = FxHashSet::default();
        self.pay_walk(function).then_some(())?;
        let mut stack = vec![function];
        while let Some(node) = stack.pop() {
            stack.extend(parts_of(ast, node));
            let of = match node.kind(ast) {
                SyntaxKind::CallExpression
                    if method_of(ast, node).is_some_and(may_change_its_own)
                        && !self.is_of_a_list_made_there(node) =>
                {
                    skip_parentheses(ast, node.expression(ast)).expression(ast)
                }
                SyntaxKind::DeleteExpression => node.expression(ast),
                SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
                    if is_assignment_target(ast, node) =>
                {
                    node.expression(ast)
                }
                _ => continue,
            };
            let root = root_of(ast, of);
            // (`Object.assign(o, …)` writes what it is given.)
            if root.kind(ast) != SyntaxKind::Identifier || self.is_global(root) {
                return None;
            }
            written.insert(self.checker.get_resolved_symbol(root));
        }
        Some(written)
    }

    /// Whether `list`, or what a `const` it names is given, is a list by a cast from one whose
    /// type does not say what its elements are.
    pub(super) fn hides_an_element(&mut self, list: Node) -> bool {
        let ast = self.ast;
        let mut at = list;
        for _ in 0..LISTS {
            let of = past_casts(ast, at);
            if of != at && self.has_untold_elements(of) && !self.has_untold_elements(at) {
                return true;
            }
            let value = self
                .symbol_named(of)
                .and_then(|symbol| self.value_of_const(symbol));
            match value {
                Some(value) => at = value,
                None => return false,
            }
        }
        true
    }

    /// Whether the type of `list` does not say what its elements are.
    pub(super) fn has_untold_elements(&mut self, list: Node) -> bool {
        let Some(ty) = self.type_of(list) else {
            return true;
        };
        self.is_untold_type(ty)
            || self
                .elements_of(ty)
                .is_some_and(|(_, of_all)| self.is_untold_type(of_all))
    }

    /// Whether `test` is an arrow function that gives an expression in which nothing is run, of
    /// its parameters and of names that nothing gives another value.
    fn is_plain_test(&mut self, test: Node) -> bool {
        let ast = self.ast;
        let test = skip_parentheses(ast, test);
        if test.kind(ast) != SyntaxKind::ArrowFunction || is_block(ast, test.body(ast)) {
            return false;
        }
        let body = test.body(ast);
        !super::calls::runs_something(ast, body)
            && !steps_within(ast, body)
            && names_in(ast, body)
                .into_iter()
                .all(|name| match self.symbol_named(name) {
                    Some(symbol) => !self.checker.is_symbol_assigned(symbol),
                    None => false,
                })
    }

    /// Whether `one` and `other`, two tests, are written the same, of the same names but their own.
    fn is_same_test(&mut self, one: Node, other: Node) -> bool {
        let ast = self.ast;
        let (one, other) = (skip_parentheses(ast, one), skip_parentheses(ast, other));
        let place_in = |test: Node, name: Option<SymbolId>| {
            let mut own = test.parameters(ast).iter();
            own.position(|own| name == Some(own.symbol(ast)))
        };
        let mut left = vec![(one, other)];
        while let Some((node, of_other)) = left.pop() {
            if node.kind(ast) != of_other.kind(ast) || !self.pay(1) {
                return false;
            }
            let is_step = matches!(
                node.kind(ast),
                SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression
            );
            if is_step && node.operator(ast) != of_other.operator(ast) {
                return false;
            }
            if is_name_read(ast, node) && is_name_read(ast, of_other) {
                let (name, named) = (self.symbol_named(node), self.symbol_named(of_other));
                let place = place_in(one, name);
                let is_same = match place {
                    Some(_) => place == place_in(other, named),
                    None => name.is_some() && name == named,
                };
                if !is_same {
                    return false;
                }
                continue;
            }
            // (What a parameter is called, or its type, is nothing that it gives.)
            if node.parent(ast).kind(ast) == SyntaxKind::Parameter {
                continue;
            }
            let (parts, of_others) = (parts_of(ast, node), parts_of(ast, of_other));
            let is_leaf = parts.is_empty();
            if parts.len() != of_others.len()
                || is_leaf && get_text_of_node(ast, node) != get_text_of_node(ast, of_other)
            {
                return false;
            }
            left.extend(parts.into_iter().zip(of_others));
        }
        true
    }
}

/// What `node` is made of.
fn parts_of(ast: &Ast, node: Node) -> Vec<Node> {
    let mut parts = Vec::new();
    node.for_each_child(ast, |child| {
        parts.push(child);
        false
    });
    parts
}

/// Whether `node` is a name that is read: none of a member, or of a parameter.
fn is_name_read(ast: &Ast, node: Node) -> bool {
    let around = node.parent(ast);
    let is_member = matches!(
        around.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::PropertyAssignment
    ) && around.name(ast) == node;
    node.kind(ast) == SyntaxKind::Identifier
        && !is_member
        && around.kind(ast) != SyntaxKind::Parameter
}

/// The names that are read in `node`, in order: none of a member, or of a type.
fn names_in(ast: &Ast, node: Node) -> Vec<Node> {
    let mut names = Vec::new();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if crate::ast::is_type_node(ast, node) {
            continue;
        }
        if is_name_read(ast, node) {
            names.push(node);
        }
        stack.extend(parts_of(ast, node));
    }
    names
}
