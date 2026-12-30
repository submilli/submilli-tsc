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

use super::bounds::{GIVES_ONE, Held, Row, method_of};
use super::lacks::Lacks;
use super::least::loop_of;
use super::stored::Place;
use super::through::Step;
use super::{Passed, function_around, within_run};
use crate::ast::{Ast, is_access_expression, is_optional_chain, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_negations};
use crate::predicate_rules::throws::Within;
use crate::prelude::{MapperId, Name, Node, SymbolId, SyntaxKind, TypeFlags};

impl Rules<'_, '_, '_> {
    /// What a mark or a cast is written on in `node`, itself one, whose type lets it be missing
    /// in a way that that of the mark does not.
    pub(super) fn marked_within(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut at = skip_parentheses(ast, node);
        while super::wider::is_written_on(ast, at) {
            let inner = skip_parentheses(ast, at.expression(ast));
            let hidden = self.lacks_by_type(inner).without(self.lacks_by_type(at));
            if hidden.any() || self.is_mark_of_generic(inner, at) {
                return Some(inner);
            }
            at = inner;
        }
        None
    }

    /// Whether `mark`, written on `inner`, says that a value of a type parameter is there.
    fn is_mark_of_generic(&self, inner: Node, mark: Node) -> bool {
        self.type_of(inner)
            .zip(self.type_of(mark))
            .is_some_and(|(inner, mark)| inner != mark && self.is_of_parameter(inner))
    }

    /// Whether the type of `node` says that it may be `undefined` or `null`.
    pub(super) fn is_nullable(&mut self, node: Node) -> bool {
        self.lacks_by_type(node).any()
    }

    /// What `row`, which may be missing, may be then, by its type too; `undefined`, where nothing
    /// tells.
    pub(in crate::predicate_rules) fn lacks_of_row(&mut self, row: Node, within: &Within) -> Lacks {
        let lacks = self.lacks_by_type(row) | self.lacks_of(row, within);
        if lacks.any() { lacks } else { Lacks::UNDEFINED }
    }

    /// Whether `call` of `callee`, a method of the prelude's that gives an element of an array,
    /// is where there is one; none of another method.
    fn gives_an_element(&mut self, call: Node, callee: Node, within: &Within) -> Option<bool> {
        let ast = self.ast;
        let of = callee.expression(ast);
        let method = method_of(ast, call)?;
        let first = call.arguments(ast).first();
        if !GIVES_ONE.contains(&method) || !self.is_array_value(of) {
            return None;
        }
        Some(match (method, first) {
            ("pop" | "shift", None) => self.has_one(callee, of, within),
            ("at", Some(index)) => self.is_at_told(callee, of, index, within),
            ("find" | "findLast", Some(test)) => {
                call.arguments(ast).len() == 1 && self.is_find_told(call, of, test)
            }
            _ => false,
        })
    }

    /// What a value may be that is missing where nothing tells: `null` too, where a mark or a cast of
    /// the program may hide one.
    pub(super) fn lacks_unknown(&mut self) -> Lacks {
        Lacks::UNDEFINED | Lacks::NULL.when(self.hides_null())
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

    /// What `node`, which a mark is written on, may be that is missing, through at most `names`
    /// names: what its type says, but where something tells that it is there. Asked once.
    pub(super) fn lacks_marked(&mut self, node: Node, names: usize, within: &Within) -> Lacks {
        let asked = (node, names, within.clone());
        if let Some(&known) = self.writers.marked.get(&asked) {
            return known;
        }
        let lacks = self.lacks_marked_now(node, names, within);
        self.writers.marked.insert(asked, lacks);
        lacks
    }

    fn lacks_marked_now(&mut self, node: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let mut lacks = Lacks::NONE;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if lacks == Lacks::EITHER {
                break;
            }
            if !self.pay(1) {
                return Lacks::EITHER;
            }
            // (A part whose own type says that it is there.)
            if !self.is_nullable(node) {
                lacks = lacks
                    | self.lacks_by(node, names, within)
                    | self.lacks_of_generic(node, within);
                continue;
            }
            let node = past_casts(ast, node);
            let own = self.lacks_by_type(node);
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
                    let said = match (value, names.checked_sub(1)) {
                        (Some(value), Some(names)) => {
                            // (What the name's type there says no more, a test took from it.)
                            let told = self.lacks_by_type(value).without(own);
                            self.lacks_marked(value, names, within).without(told)
                        }
                        _ => own,
                    };
                    let hidden = self.lacks_by(node, names, within);
                    lacks = lacks
                        | Lacks {
                            undefined: said.undefined && own.undefined,
                            null: said.null && own.null,
                        }
                        | hidden;
                }
                SyntaxKind::CallExpression => {
                    lacks = lacks | self.lacks_of_marked_call(node, names, within);
                }
                _ => lacks = lacks | own | self.lacks_by(node, names, within),
            }
        }
        lacks
    }

    /// What the call `call`, whose type says that it may give nothing, may give then.
    fn lacks_of_marked_call(&mut self, call: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let own = self.lacks_by_type(call);
        let callee = skip_parentheses(ast, call.expression(ast));
        if !self.pay(1) {
            return Lacks::EITHER;
        }
        if is_optional_chain(ast, call) {
            return own | self.lacks_by(call, names, within);
        }
        if !self.is_builtin_member(callee) {
            return self
                .lacks_of_program(call, callee, names, within)
                .unwrap_or(own);
        }
        let Some(method) = method_of(ast, call) else {
            return own;
        };
        let of = callee.expression(ast);
        let first = call.arguments(ast).first();
        if let Some(is_told) = self.gives_an_element(call, callee, within) {
            // (What no list is made for is asked of what its type says alone.)
            let list = past_casts(ast, of);
            let is_untold = matches!(method, "find" | "findLast")
                || matches!(
                    list.kind(ast),
                    SyntaxKind::ArrayLiteralExpression | SyntaxKind::CallExpression
                );
            let is_hidden =
                is_untold && (self.has_untold_elements(list) || self.hides_an_element(of));
            // (`ys.find((y) => y !== null)`.)
            let told = self.told_by_test(call);
            let lacks = Lacks::EITHER.when(is_hidden)
                | self.lacks_of_elements_by_type(list)
                | self.lacks_of_elements(of, within);
            return Lacks::UNDEFINED.when(!is_told) | lacks.without(told);
        }
        let is_told = match (method, first) {
            ("get", Some(key)) => {
                let is_told = self.is_key_told(callee, of, key);
                return Lacks::UNDEFINED.when(!is_told) | self.lacks_of_value(call, of, within);
            }
            ("match", Some(by)) if self.is_string_value(of) => self.is_match_told(call, of, by),
            ("exec", Some(text)) => self.is_match_told(call, text, of),
            _ => false,
        };
        own.when(!is_told)
    }

    /// Whether what is read of `of` has an element where `callee`, a method of it, is read.
    fn has_one(&mut self, callee: Node, of: Node, within: &Within) -> bool {
        // (One that is made there: `s.split(",").pop()`, `xs.slice(-1).pop()`.)
        if self.count_made(of).is_some_and(|count| count > 0)
            || self.gives_as_many(of, 1, &within.runs)
        {
            return true;
        }
        let function = function_around(self.ast, callee);
        let of = past_casts(self.ast, of);
        function.is_some()
            && self
                .row_of(callee, of, function)
                .is_some_and(|row| self.has_as_many(&row.run_by(&within.runs), 1))
    }

    /// Whether `of.at(index)` meets an element.
    fn is_at_told(&mut self, callee: Node, of: Node, index: Node, within: &Within) -> bool {
        let ast = self.ast;
        let function = function_around(ast, callee);
        let of = past_casts(ast, of);
        if function.is_nil() {
            return false;
        }
        let Some(row) = self.row_of(callee, of, function) else {
            return false;
        };
        let row = row.run_by(&within.runs);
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

    /// What a value of the `Map` `of`, that `call` gets, may be that is missing.
    pub(super) fn lacks_of_value(&mut self, call: Node, of: Node, within: &Within) -> Lacks {
        let ty = self.type_of(past_casts(self.ast, of)).and_then(|map| {
            let given = self.checker.type_arguments_of(map).to_vec();
            given.get(1).copied()
        });
        // (Of a type parameter, each call tells: `lacks_of_program`.)
        let is_untold = |rules: &Self, ty| {
            rules
                .parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|part| {
                    rules
                        .checker
                        .ty(part)
                        .flags
                        .intersects(TypeFlags::ANY_OR_UNKNOWN)
                })
        };
        let Some(ty) = ty.filter(|&ty| !is_untold(self, ty)) else {
            return Lacks::EITHER;
        };
        let stores = self.stores_for(of, within);
        let reading = self.reading((Place::Kept, Some(ty)), of, call, (&stores, within));
        self.lacks_typed(ty)
            | self.lacks_stored(&stores, reading, (Some(of), Some(within)))
            | self.lacks_through(of, vec![Step::Kept], within)
            | self.lacks_past_call(call, Some(of), within)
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

    /// What the call `call` of `callee`, a function of the program, may give back that is missing,
    /// though a mark says not; none of one that is not told.
    fn lacks_of_program(
        &mut self,
        call: Node,
        callee: Node,
        names: usize,
        within: &Within,
    ) -> Option<Lacks> {
        let ast = self.ast;
        let functions = self.functions_called(callee);
        let (Some(&[function]), Some(names)) = (functions.as_deref(), names.checked_sub(1)) else {
            return None;
        };
        if !function_ends_by_return(ast, function) || !self.pay_walk(function) {
            return None;
        }
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let given = self.given_to(function, &arguments, names, within);
        let own = self.lacks_by_type(call);
        // (What it reads may be there by what is told before this call alone.)
        let lacks_by = |rules: &mut Self, told: Option<Node>, within: &Within| {
            let within = within_run(ast, (function, given), told, within);
            let mut lacks = Lacks::NONE;
            for value in super::search::given_back(ast, function) {
                lacks = lacks | rules.lacks_marked(value, names, &within);
                // (What is of a type parameter is what the call says of it: `xs[0]` of an `xs: T[]`.)
                if rules.is_untold_value(value, function) {
                    lacks = lacks | rules.lacks_by_call(call, value).unwrap_or(own);
                }
            }
            lacks
        };
        let lacks = lacks_by(self, None, &within.of_any());
        if !lacks.any() {
            return Some(lacks);
        }
        let told = self.where_told(function, call, within, |rules, call| {
            lacks_by(rules, Some(call), within)
        });
        Some(told.map_or(lacks, |told| lacks & told))
    }

    /// What `value`, which the function that `call` runs gives back, may be by what the call gives for
    /// the type parameters that it is of; none where that is not told.
    fn lacks_by_call(&mut self, call: Node, value: Node) -> Option<Lacks> {
        let signature = self.checker.get_resolved_signature_exported(call);
        let mapper = self.checker.sig(signature).mapper;
        let ty = self.type_of(past_casts(self.ast, value))?;
        if mapper == MapperId::NIL {
            return None;
        }
        let mut lacks = Lacks::NONE;
        for part in self.parts_of(ty, TypeFlags::UNION) {
            if self.is_untold_type(part) {
                let given = self.checker.instantiate_type(part, mapper);
                if self.is_untold_type(given) {
                    return None;
                }
                lacks = lacks | self.lacks_typed(given);
            }
        }
        Some(lacks)
    }

    /// Whether the type of `value`, that `function` gives back, says nothing of what it may be: not
    /// one of its parameters, which is asked by what it is given.
    fn is_untold_value(&mut self, value: Node, function: Node) -> bool {
        let ast = self.ast;
        let mut value = past_casts(ast, value);
        // (Of `a ?? b`, an `a` that is missing is not given.)
        while value.kind(ast) == SyntaxKind::BinaryExpression
            && matches!(
                value.operator_token(ast).kind(ast),
                SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken
            )
        {
            value = past_casts(ast, value.right(ast));
        }
        let is_untold = self.type_of(value).is_none_or(|ty| {
            self.parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|part| self.is_untold_type(part))
        });
        is_untold
            && !self.symbol_named(value).is_some_and(|symbol| {
                let declaration = self.checker.sym(symbol).value_declaration;
                declaration.is_some()
                    && declaration.kind(ast) == SyntaxKind::Parameter
                    && declaration.parent(ast) == function
                    && !self.checker.is_symbol_assigned(symbol)
            })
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
