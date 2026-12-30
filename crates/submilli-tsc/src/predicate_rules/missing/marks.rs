//! What a mark (`e!`), or a cast, says to be there where its type lets it be missing (PRF-249,
//! D-1639): what nothing tells to be there may be missing in JavaScript, and may be `null` where
//! that is what they hide. It is told of what a `pop` takes from an array that has an element,
//! of what a `Map` has by a key that is tested (`m.has(k)`), that was just set or that a loop
//! goes over (`for (const k of m.keys())`), of a text that a regular expression is told to match
//! (`re.test(s)`), and of what a function of the program gives back.
//!
//! What it does not own: what the checker's own narrowing tells, which the type of what is marked
//! says already.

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

use super::bounds::{Held, Row};
use super::least::loop_of;
use super::stored::{Place, Stored};
use super::{NAMES, function_around, within_run};
use super::{Passed, bounds::method_of};
use crate::ast::{Ast, is_access_expression, is_optional_chain, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_negations};
use crate::predicate_rules::throws::Within;
use crate::prelude::{Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The methods of an array that give an element of it.
const GIVES_ONE: &[&str] = &["at", "find", "findLast", "pop", "shift"];

impl Rules<'_, '_, '_> {
    /// What a mark or a cast is written on in `node`, itself one, whose type lets it be missing
    /// where that of the mark does not.
    pub(super) fn marked_within(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut at = skip_parentheses(ast, node);
        while super::wider::is_written_on(ast, at) {
            let inner = skip_parentheses(ast, at.expression(ast));
            if self.is_nullable(inner) && !self.is_nullable(at) {
                return Some(inner);
            }
            at = inner;
        }
        None
    }

    /// Whether the type of `node` says that it may be `undefined` or `null`.
    pub(super) fn is_nullable(&mut self, node: Node) -> bool {
        let nullable = TypeFlags::NULLABLE.union(TypeFlags::VOID);
        self.type_of(node).is_some_and(|ty| {
            self.parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|part| self.checker.ty(part).flags.intersects(nullable))
        })
    }

    /// Whether the type of `node` says that it may be `null`.
    pub(super) fn is_of_null(&mut self, node: Node) -> bool {
        self.type_of(node).is_some_and(|ty| self.is_null_of(ty))
    }

    /// Whether a value of the type `ty` may be `null`, as far as that says.
    fn is_null_of(&mut self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .any(|part| self.checker.ty(part).flags.intersects(TypeFlags::NULL))
    }

    /// Whether a mark or a cast that is written on `node`, or on what a `const` it names is
    /// given, hides that it may be `null`.
    pub(super) fn is_null_hidden(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut at = node;
        for _ in 0..NAMES {
            while super::wider::is_written_on(ast, at) {
                at = at.expression(ast);
                if self.is_of_null(at) {
                    return true;
                }
            }
            let value = self
                .symbol_named(at)
                .and_then(|symbol| self.value_of_const(symbol));
            match value {
                Some(value) => at = value,
                None => return false,
            }
        }
        false
    }

    /// Whether what `node` gives, by the names it goes through, may be `null` though its type
    /// says not: by a mark or a cast, or by what is stored where it is read.
    pub(super) fn may_be_null(&mut self, node: Node, within: &Within) -> bool {
        let ast = self.ast;
        if self.is_null_hidden(node) {
            return true;
        }
        let mut read = past_casts(ast, node);
        for _ in 0..NAMES {
            let Some(symbol) = self.symbol_named(read) else {
                break;
            };
            let Some(value) = self.value_of_const(symbol) else {
                let declaration = self.checker.sym(symbol).value_declaration;
                return declaration.is_some() && self.may_part_named_be_null(declaration, within);
            };
            read = past_casts(ast, value);
        }
        if self.lacks_of_cast(read).1 {
            return true;
        }
        is_access_expression(ast, read) && {
            let of = read.expression(ast);
            let stores = self.stores_for(of, within);
            let place = (self.place_read(read), self.type_of(read));
            let reading = self.reading(place, of, read, (&stores, within));
            self.may_reach_null(&stores, reading)
        }
    }

    /// What `row`, which may be missing, is then: whether it may be `undefined`, and whether it
    /// may be `null`.
    pub(in crate::predicate_rules) fn lacks_of(
        &mut self,
        row: Node,
        within: &Within,
    ) -> (bool, bool) {
        let symbol = self.symbol_named(row);
        if let Some(symbol) = symbol
            && !self.checker.is_symbol_assigned(symbol)
        {
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_some() && self.is_default_there(declaration, within) {
                return (false, true);
            }
        }
        let value = symbol
            .and_then(|symbol| self.value_of_const(symbol))
            .unwrap_or(row);
        let is_null = self.is_of_null(row) || self.may_be_null(value, within);
        let is_alone =
            is_null && (self.is_null_alone(value, within) || self.is_only_null(value, within));
        (!is_alone, is_null)
    }

    /// Whether the type of `node` says that it may be `undefined`.
    pub(super) fn is_of_undefined(&mut self, node: Node) -> bool {
        let undefined = TypeFlags::UNDEFINED.union(TypeFlags::VOID);
        self.type_of(node).is_some_and(|ty| {
            self.parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|part| self.checker.ty(part).flags.intersects(undefined))
        })
    }

    /// Whether what `node` gives, which may be missing, is `null` then: what a mark hides, that
    /// is a member or what a method of the prelude's gives, whose type names no `undefined`; or an
    /// element that a cast of its list hides.
    pub(super) fn is_null_alone(&mut self, node: Node, within: &Within) -> bool {
        if let Some(marked) = self.marked_within(node) {
            return self.is_only_null(marked, within);
        }
        // (`(xs as string[][])[0]` of a list of `string[] | null`.)
        let read = past_casts(self.ast, node);
        read.kind(self.ast) == SyntaxKind::ElementAccessExpression
            && self.lacks_of_cast(read) == (false, true)
            && self.is_within_bounds(read)
            && !self.may_hold_missing(read, within)
    }

    /// [`Self::lacks_hidden`] of the list that `node` reads an element of, by an index or by a
    /// method.
    fn lacks_of_cast(&mut self, node: Node) -> (bool, bool) {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ElementAccessExpression => self.lacks_hidden(node.expression(ast)),
            SyntaxKind::CallExpression
                if method_of(ast, node).is_some_and(|method| GIVES_ONE.contains(&method)) =>
            {
                let callee = skip_parentheses(ast, node.expression(ast));
                self.lacks_hidden(callee.expression(ast))
            }
            _ => (false, false),
        }
    }

    /// Whether `marked`, whose type lets it be missing, is `null` then.
    fn is_only_null(&mut self, marked: Node, within: &Within) -> bool {
        let ast = self.ast;
        let is_null = (self.is_of_null(marked) || {
            let read = past_casts(ast, marked);
            read.kind(ast) == SyntaxKind::CallExpression && self.lacks_of_cast(read).1
        }) && (!self.is_of_undefined(marked)
            || self.is_element_given(marked, within));
        let marked = past_casts(ast, marked);
        is_null
            && match marked.kind(ast) {
                SyntaxKind::PropertyAccessExpression => {
                    self.is_of_declared_member(marked) && !self.may_hold_missing(marked, within)
                }
                // (`xs[0]!` past a test of the length.)
                SyntaxKind::ElementAccessExpression => {
                    self.is_array_value(marked.expression(ast))
                        && self.is_within_bounds(marked)
                        && self.lacks_hidden(marked.expression(ast)) == (false, false)
                        && !self.may_hold_missing(marked, within)
                }
                SyntaxKind::CallExpression => {
                    let callee = skip_parentheses(ast, marked.expression(ast));
                    self.is_builtin_member(callee) && !is_optional_chain(ast, marked)
                }
                _ => false,
            }
    }

    /// Whether `marked` is a call that gives an element of an array (`xs.pop()`) where there is one,
    /// which is not `undefined`.
    fn is_element_given(&mut self, marked: Node, within: &Within) -> bool {
        let ast = self.ast;
        let call = past_casts(ast, marked);
        if call.kind(ast) != SyntaxKind::CallExpression || is_optional_chain(ast, call) {
            return false;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let undefined = TypeFlags::UNDEFINED.union(TypeFlags::VOID);
        self.is_builtin_member(callee) && {
            let of = callee.expression(ast);
            self.gives_an_element(call, callee) == Some(true)
                && !self.has_elements_of(past_casts(ast, of), undefined)
                && !self.may_an_element_be_missing(of, within)
        }
    }

    /// Whether `call` of `callee`, a method of the prelude's that gives an element of an array,
    /// is where there is one; none of another method.
    fn gives_an_element(&mut self, call: Node, callee: Node) -> Option<bool> {
        let ast = self.ast;
        let of = callee.expression(ast);
        let method = method_of(ast, call)?;
        let first = call.arguments(ast).first();
        if !GIVES_ONE.contains(&method) || !self.is_array_value(of) {
            return None;
        }
        Some(match (method, first) {
            ("pop" | "shift", None) => self.has_one(callee, of),
            ("at", Some(index)) => self.is_at_told(callee, of, index),
            ("find" | "findLast", Some(test)) => {
                call.arguments(ast).len() == 1 && self.is_find_told(call, of, test)
            }
            _ => false,
        })
    }

    /// Whether what is stored so may be `null`, by its type or by what a mark of it hides.
    pub(super) fn may_store_null(&mut self, stored: Stored) -> bool {
        let is_told = matches!(stored, Stored::Value(value) if self.is_null_hidden(value));
        is_told
            || self.type_stored(stored).is_some_and(|ty| {
                let nulls = TypeFlags::NULL | TypeFlags::ANY_OR_UNKNOWN | TypeFlags::INSTANTIABLE;
                self.parts_of(ty, TypeFlags::UNION)
                    .into_iter()
                    .any(|part| self.checker.ty(part).flags.intersects(nulls))
            })
    }

    /// Whether a mark or a cast of the program may hide a `null`: that its value may be one, or
    /// that a member or an element of it may.
    pub(super) fn hides_null(&mut self) -> bool {
        if let Some(known) = self.writers.hides_null {
            return known;
        }
        let ast = self.ast;
        let mut is_one = false;
        let mut stack: Vec<Node> = self.files.roots().collect();
        while let Some(node) = stack.pop() {
            if self.may_hide_null(node) {
                is_one = true;
                break;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        self.writers.hides_null = Some(is_one);
        is_one
    }

    /// Whether `node` is a mark or a cast that may hide a `null`: one of a value that may be
    /// `null`, or of any type; or a cast of an object to what its type does not say it is.
    fn may_hide_null(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let untold = TypeFlags::NULL | TypeFlags::ANY_OR_UNKNOWN | TypeFlags::INSTANTIABLE;
        let object = TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE | TypeFlags::INTERSECTION;
        let (hidden, is_cast) = match node.kind(ast) {
            SyntaxKind::NonNullExpression => (untold, false),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                (untold | object, true)
            }
            _ => return false,
        };
        let (Some(from), Some(to)) = (self.type_of(node.expression(ast)), self.type_of(node))
        else {
            return true;
        };
        self.parts_of(from, TypeFlags::UNION)
            .into_iter()
            .any(|part| self.checker.ty(part).flags.intersects(hidden))
            && !(is_cast && self.is_of(from, to))
    }

    /// Whether `node`, which a mark is written on, may be missing, through at most `names`
    /// names: nothing tells that it is there. Asked once.
    pub(super) fn may_mark_missing(&mut self, node: Node, names: usize, within: &Within) -> bool {
        let asked = (node, names, within.clone());
        if let Some(&known) = self.writers.marked.get(&asked) {
            return known;
        }
        let may = self.may_mark_missing_now(node, names, within);
        self.writers.marked.insert(asked, may);
        may
    }

    fn may_mark_missing_now(&mut self, node: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if !self.pay(1) {
                return true;
            }
            // (A part whose own type says that it is there.)
            if !self.is_nullable(node) {
                if self.may_be_missing_by(node, names, within) {
                    return true;
                }
                continue;
            }
            let node = past_casts(ast, node);
            match node.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    stack.extend([node.when_true(ast), node.when_false(ast)]);
                }
                SyntaxKind::BinaryExpression
                    if matches!(
                        node.operator_token(ast).kind(ast),
                        SyntaxKind::QuestionQuestionToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::CommaToken
                            | SyntaxKind::EqualsToken
                    ) =>
                {
                    stack.push(node.right(ast));
                }
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(node);
                    let value = self.value_of_const(symbol);
                    let (Some(value), Some(names)) = (value, names.checked_sub(1)) else {
                        return true;
                    };
                    if self.may_mark_missing(value, names, within) {
                        return true;
                    }
                }
                SyntaxKind::CallExpression => {
                    if self.may_call_give_nothing(node, names, within) {
                        return true;
                    }
                }
                _ => return true,
            }
        }
        false
    }

    /// Whether the call `call`, whose type says that it may give nothing, may do so.
    fn may_call_give_nothing(&mut self, call: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        if is_optional_chain(ast, call) || !self.pay(1) {
            return true;
        }
        if !self.is_builtin_member(callee) {
            return self.may_program_give_nothing(call, callee, names, within);
        }
        let Some(method) = method_of(ast, call) else {
            return true;
        };
        let of = callee.expression(ast);
        let first = call.arguments(ast).first();
        if let Some(is_told) = self.gives_an_element(call, callee) {
            // (What no list is made for is asked of what its type says alone.)
            let list = past_casts(ast, of);
            let is_untold = matches!(method, "find" | "findLast")
                || matches!(
                    list.kind(ast),
                    SyntaxKind::ArrayLiteralExpression | SyntaxKind::CallExpression
                );
            let lacking = TypeFlags::NULLABLE.union(TypeFlags::VOID);
            let lacks = self.has_elements_of(list, lacking)
                || is_untold && (self.may_lack_an_element(list) || self.hides_an_element(of));
            return !is_told || lacks || self.may_an_element_be_missing(of, within);
        }
        let is_told = match (method, first) {
            ("get", Some(key)) => {
                self.is_key_told(callee, of, key) && !self.may_a_value_be_missing(call, of, within)
            }
            ("match", Some(by)) if self.is_string_value(of) => self.is_match_told(call, of, by),
            ("exec", Some(text)) => self.is_match_told(call, text, of),
            _ => false,
        };
        !is_told
    }

    /// Whether what is read of `of` has an element where `callee`, a method of it, is read.
    fn has_one(&mut self, callee: Node, of: Node) -> bool {
        // (One that is made there: `s.split(",").pop()`, `xs.slice(-1).pop()`.)
        if self.count_made(of).is_some_and(|count| count > 0) || self.gives_as_many(of, 1) {
            return true;
        }
        let function = function_around(self.ast, callee);
        let of = past_casts(self.ast, of);
        function.is_some()
            && self
                .row_of(callee, of, function)
                .is_some_and(|row| self.has_as_many(&row, 1))
    }

    /// Whether `of.at(index)` meets an element.
    fn is_at_told(&mut self, callee: Node, of: Node, index: Node) -> bool {
        let ast = self.ast;
        let function = function_around(ast, callee);
        let of = past_casts(ast, of);
        if function.is_nil() {
            return false;
        }
        let Some(row) = self.row_of(callee, of, function) else {
            return false;
        };
        let index = skip_parentheses(ast, index);
        let from_end = (index.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && index.operator(ast) == SyntaxKind::MinusToken)
            .then(|| super::whole(ast, index.operand(ast)))
            .flatten();
        match from_end {
            Some(count) => self.has_as_many(&row, count.max(1)),
            None => self.is_index_within(&row, index),
        }
    }

    /// Whether the `Map` `of` has the key `key` where its `get`, `callee`, is read: by a test
    /// (`m.has(k)`), or by a value that it was set to, with no key taken away since.
    fn is_key_told(&mut self, callee: Node, of: Node, key: Node) -> bool {
        let ast = self.ast;
        let function = function_around(ast, callee);
        let of = past_casts(ast, of);
        if function.is_nil() {
            return false;
        }
        if self
            .key_asked(key)
            .is_some_and(|asked| self.is_key_written(of, asked))
        {
            return true;
        }
        let (Some(asked), Some(mut row)) =
            (self.key_asked(key), self.row_unasked(callee, of, function))
        else {
            return false;
        };
        if let Key::By(name) = asked
            && self.checker.is_symbol_assigned(name)
        {
            return false;
        }
        // (Another may be put in the place of one that a member holds.)
        let is_put = row.is_member
            && self
                .row_of(callee, of, function)
                .is_none_or(|row| !row.shorteners.is_empty() || !row.hidden.is_empty());
        if is_put || self.take_keys(&mut row).is_none() {
            return false;
        }
        let is_kept = self.is_kept_around(&row);
        self.is_told_before(callee, is_kept, &mut |rules, passed| match passed {
            Passed::Called(call) if rules.is_of_key(call, "set", &row, asked) => {
                Some(rules.is_still_so(&row, call))
            }
            Passed::Called(call) => rules.holds_any(call, &row.shorteners).then_some(false),
            Passed::Test(test, outcome) => {
                let (test, outcome) = past_negations(rules.ast, test, Some(outcome));
                (outcome == Some(true)
                    && !rules.holds_any(test, &row.shorteners)
                    && rules.is_of_key(test, "has", &row, asked))
                .then(|| rules.is_still_so(&row, test))
            }
            Passed::Given(target) if rules.is_key_gone_over(target, &row, asked) => {
                Some(rules.is_still_so(&row, target))
            }
            Passed::Given(target) => row
                .root
                .is_some_and(|root| rules.is_given_to(target, root))
                .then_some(false),
            Passed::Grown(_) | Passed::Case(_) => None,
        })
    }

    /// Whether `target` declares the name `asked` in a loop over the keys of what `row` reads.
    fn is_key_gone_over(&mut self, target: Node, row: &Row, asked: Key) -> bool {
        let ast = self.ast;
        let Key::By(name) = asked else {
            return false;
        };
        let is_name = target.kind(ast) == SyntaxKind::VariableDeclaration
            && target.name(ast).kind(ast) == SyntaxKind::Identifier
            && target.symbol(ast) == name;
        let Some(over) = loop_of(ast, target)
            .filter(|one| is_name && one.kind(ast) == SyntaxKind::ForOfStatement)
            .map(|statement| past_casts(ast, statement.expression(ast)))
        else {
            return false;
        };
        method_of(ast, over) == Some("keys") && !is_optional_chain(ast, over) && {
            let callee = skip_parentheses(ast, over.expression(ast));
            self.is_builtin_member(callee) && self.is_read_of(callee.expression(ast), row)
        }
    }

    /// Gives `row`, of a `Map`, the calls that may take a key away.
    fn take_keys(&mut self, row: &mut Row) -> Option<()> {
        row.held = Held::Key;
        self.shortened_by(row)
    }

    /// Whether `call` calls `method` of what `row` reads, with the key `asked` first.
    fn is_of_key(&mut self, call: Node, method: &str, row: &Row, asked: Key) -> bool {
        let ast = self.ast;
        method_of(ast, call) == Some(method) && !is_optional_chain(ast, call) && {
            let callee = skip_parentheses(ast, call.expression(ast));
            let first = call.arguments(ast).first();
            self.is_builtin_member(callee)
                && self.is_read_of(callee.expression(ast), row)
                && first.is_some_and(|key| self.key_asked(key) == Some(asked))
        }
    }

    /// What `key` is, where the same one is told again: a text or a number that is written, or
    /// a name.
    pub(super) fn key_asked(&mut self, key: Node) -> Option<Key> {
        let ast = self.ast;
        let key = skip_parentheses(ast, key);
        match key.kind(ast) {
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                Some(Key::Text(key.text_name(ast)))
            }
            SyntaxKind::NumericLiteral => Some(Key::Number(ast.names.intern(key.text(ast)))),
            SyntaxKind::Identifier => self.symbol_named(key).map(Key::By),
            _ => None,
        }
    }

    /// Whether a value of the `Map` `of`, that `call` gets, may be missing though its type says
    /// not.
    fn may_a_value_be_missing(&mut self, call: Node, of: Node, within: &Within) -> bool {
        let stores = self.stores_for(of, within);
        let ty = self.type_of(past_casts(self.ast, of)).and_then(|map| {
            let given = self.checker.type_arguments_of(map).to_vec();
            given.get(1).copied()
        });
        if ty.is_none_or(|ty| self.may_lack(ty)) {
            return true;
        }
        let reading = self.reading((Place::Kept, ty), of, call, (&stores, within));
        self.may_be_stored(&stores, reading) || self.may_be_lacking(&stores, reading, Some(of))
    }

    /// Whether a test on each way to `call` tells that the regular expression `by` matches the
    /// text `text`, a name that is given nothing else.
    fn is_match_told(&mut self, call: Node, text: Node, by: Node) -> bool {
        let ast = self.ast;
        let read = past_casts(ast, text);
        let Some(text) = self
            .symbol_named(read)
            .filter(|&text| !self.checker.is_symbol_assigned(text))
        else {
            return false;
        };
        let Some(pattern) = self.pattern_of(by) else {
            return false;
        };
        // (`y`, and `g` of an `exec`, go on from where the last match ended.)
        let flags = ast
            .names
            .text(&pattern)
            .rsplit('/')
            .next()
            .unwrap_or_default();
        let is_from_last =
            flags.contains('y') || flags.contains('g') && method_of(ast, call) == Some("exec");
        if is_from_last {
            return false;
        }
        self.is_told_before(read, true, &mut |rules, passed| {
            let Passed::Test(test, outcome) = passed else {
                return None;
            };
            let (test, Some(true)) = past_negations(ast, test, Some(outcome)) else {
                return None;
            };
            if method_of(ast, test) != Some("test") || is_optional_chain(ast, test) {
                return None;
            }
            let callee = skip_parentheses(ast, test.expression(ast));
            let first = test.arguments(ast).first()?;
            let is_same = rules.is_builtin_member(callee)
                && rules.is_name_of(skip_parentheses(ast, first), text)
                && rules.pattern_of(callee.expression(ast)) == Some(pattern);
            is_same.then_some(true)
        })
    }

    /// The text of the regular expression that `node` is written as, or is a `const` of.
    fn pattern_of(&mut self, node: Node) -> Option<Name> {
        let ast = self.ast;
        let mut made = past_casts(ast, node);
        if let Some(symbol) = self.symbol_named(made) {
            made = past_casts(ast, self.value_of_const(symbol)?);
        }
        (made.kind(ast) == SyntaxKind::RegularExpressionLiteral)
            .then(|| ast.names.intern(made.text(ast)))
    }

    /// Whether what the call `call` of `callee`, a function of the program, gives back may be
    /// missing, though a mark says not.
    fn may_program_give_nothing(
        &mut self,
        call: Node,
        callee: Node,
        names: usize,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let functions = self.functions_called(callee);
        let (Some(&[function]), Some(names)) = (functions.as_deref(), names.checked_sub(1)) else {
            return true;
        };
        if !function_ends_by_return(ast, function) || !self.pay_walk(function) {
            return true;
        }
        let is_given = call
            .arguments(ast)
            .iter()
            .all(|argument| !self.may_be_missing_by(argument, names, within));
        let within = within_run(ast, function, is_given, within);
        super::search::given_back(ast, function)
            .into_iter()
            .any(|value| self.may_mark_missing(value, names, &within))
    }
}

/// A key that is asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Key {
    Text(Name),
    Number(Name),
    By(SymbolId),
}

/// Whether `function` gives back a value on each way that its text ends by: its body is one, or
/// its last statement returns one, and none returns nothing.
fn function_ends_by_return(ast: &Ast, function: Node) -> bool {
    let body = function.body(ast);
    if body.is_nil() {
        return false;
    }
    if !crate::ast::is_block(ast, body) {
        return true;
    }
    let mut is_told = true;
    crate::ast::for_each_return_statement(ast, body, |statement| {
        is_told &= statement.expression(ast).is_some();
        false
    });
    is_told
        && body
            .statements(ast)
            .iter()
            .last()
            .is_some_and(|last| last.kind(ast) == SyntaxKind::ReturnStatement)
}
