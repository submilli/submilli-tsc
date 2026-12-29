//! What a loop, an `every` or a length goes over (PRF-112, PRF-213): an array
//! that is a path of the value, or the own members of an object that is one,
//! which `Object.values`, `Object.entries` or `Object.keys` lists.
//!
//! The list of an object's members may have a name (`const values =
//! Object.values(v)`). It tells of the object while it holds what the object
//! gave it, so the body does nothing with that name but read it
//! ([`Rules::is_list_left_alone`]); and what the object had where the list was
//! made, so it tells nothing past a write of a member
//! ([`Members::is_told_now`]).
//!
//! What it does not own: what is tested of each element (`elements`), what a
//! function does with a pair of `Object.entries` (`pairs`), and what a write
//! undoes (`predicate_rules::writes`).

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

use super::Members;
use super::pairs::{as_it_is_used, is_read_of_one, uses_of};
use crate::ast::{Ast, is_var_const, is_var_let, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::prelude::{Name, Node, SymbolId, SyntaxKind};

/// The methods of a list that give each element to a function and give none of
/// them on, those that give some on, and those that only read the list.
const TESTS: [&str; 5] = ["every", "findIndex", "findLastIndex", "forEach", "some"];
const PICKS: [&str; 4] = ["filter", "find", "findLast", "map"];
const READS: [&str; 5] = ["at", "includes", "indexOf", "join", "lastIndexOf"];

/// What of a value a loop or a call goes over, and by what name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    /// The elements of an array.
    Element,
    /// An object's own enumerable members (`Object.values(v)`), or each as its
    /// name and value (`Object.entries(v)`) by one name or by one of the value
    /// (`[key, value]`), or the names (`Object.keys(v)`), by which it is read
    /// (`v[key]`). They count as all of an index signature's (row
    /// `index-signature-by-values`, O-506).
    Value,
    Entry,
    EntryValue,
    Key,
}

/// A read of a path of the value, and what is gone over of it.
#[derive(Clone, Copy)]
pub(super) struct Over {
    pub(super) read: Node,
    pub(super) by: By,
    /// The declaration of the name that holds the list of an object's members,
    /// where one does.
    pub(super) named: Option<Node>,
}

/// The names of a body that hold the list of an object's members.
#[derive(Default)]
pub(super) struct Lists {
    held: FxHashMap<SymbolId, Over>,
    spelled: FxHashSet<Name>,
}

/// `node` past its parentheses, its `!`s and its casts, which change no element
/// and no member.
pub(in crate::predicate_rules) fn past_casts(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    while matches!(
        at.kind(ast),
        SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
    ) {
        at = at.expression(ast);
    }
    at
}

/// The name that the pattern `pattern` of a pair gives the second of the two, where it
/// gives names alone, with no default.
pub(super) fn second_assigned(ast: &Ast, pattern: Node) -> Option<Node> {
    let parts: Vec<Node> = pattern.elements(ast).iter().collect();
    let is_plain = parts.iter().all(|part| {
        matches!(
            part.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::OmittedExpression
        )
    });
    let second = parts
        .get(1)
        .copied()
        .filter(|_| is_plain && parts.len() == 2)?;
    (second.kind(ast) == SyntaxKind::Identifier).then_some(second)
}

/// The `const` that is given what `read` reads, by a name or a pattern.
pub(super) fn const_given(ast: &Ast, read: Node) -> Option<Node> {
    let used = as_it_is_used(ast, read)?;
    let declaration = used.parent(ast);
    (declaration.kind(ast) == SyntaxKind::VariableDeclaration
        && declaration.initializer(ast) == used
        && is_var_const(ast, declaration))
    .then_some(declaration)
}

/// The `const` that names the pair that `read` reads.
fn pair_named(ast: &Ast, read: Node) -> Option<Node> {
    const_given(ast, read)
        .filter(|declaration| declaration.name(ast).kind(ast) == SyntaxKind::Identifier)
}

/// Whether `declaration` is of a name that may hold a list.
pub(super) fn may_be_a_list(ast: &Ast, declaration: Node) -> bool {
    let value = declaration.initializer(ast);
    declaration.name(ast).kind(ast) == SyntaxKind::Identifier
        && value.is_some()
        && past_casts(ast, value).kind(ast) == SyntaxKind::CallExpression
        && (is_var_const(ast, declaration) || is_var_let(ast, declaration))
}

impl Members {
    /// Whether what is gone over is still what the object has: a list that has a
    /// name holds what it had before a write.
    pub(super) fn is_told_now(&self, over: Over) -> bool {
        over.named
            .is_none_or(|declaration| !self.undone.is_stale(declaration, self.floor))
    }
}

impl Rules<'_, '_, '_> {
    /// Those of `declarations` that hold the list of the members of what is a
    /// path of the value, and nothing else ever.
    pub(super) fn lists_named(&mut self, members: &Members, declarations: &[Node]) -> Lists {
        let ast = self.ast;
        let mut lists = Lists::default();
        for &declaration in declarations {
            let value = past_casts(ast, declaration.initializer(ast));
            let symbol = declaration.symbol(ast);
            if let Some((read, by)) = self.members_listed(value)
                && members.paths.contains_key(&read)
                && !self.checker.is_symbol_assigned(symbol)
                && self.is_list_left_alone(declaration, by, members.function)
            {
                let named = Some(declaration);
                lists.held.insert(symbol, Over { read, by, named });
                lists.spelled.insert(declaration.name(ast).text_name(ast));
            }
        }
        lists
    }

    /// The object whose own members the call `call` of `Object.values`, `entries`
    /// or `keys` lists, and by what.
    fn members_listed(&mut self, call: Node) -> Option<(Node, By)> {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let by = match callee.name(ast).text(ast) {
            "values" => By::Value,
            "entries" => By::Entry,
            "keys" => By::Key,
            _ => return None,
        };
        let holder = skip_parentheses(ast, callee.expression(ast));
        let object = call.arguments(ast).first()?;
        (holder.kind(ast) == SyntaxKind::Identifier
            && holder.text(ast) == "Object"
            && self.is_global(holder))
        .then(|| (past_casts(ast, object), by))
    }

    /// What the expression `node`, of a loop or of the receiver of an `every`,
    /// goes over: the list of an object's own members, by a call or by its name;
    /// any other is a read of an array itself.
    pub(super) fn gone_over(&mut self, members: &Members, node: Node) -> Over {
        let read = past_casts(self.ast, node);
        if let Some(over) = self.list_named(members, read) {
            return over;
        }
        let (read, by) = self.members_listed(read).unwrap_or((read, By::Element));
        Over {
            read,
            by,
            named: None,
        }
    }

    /// The list that the name `node` holds, if it is one's.
    pub(super) fn list_named(&mut self, members: &Members, node: Node) -> Option<Over> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier
            || !members.lists.spelled.contains(&node.text_name(ast))
        {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(node);
        members.lists.held.get(&symbol).copied()
    }

    /// Whether `function` does nothing with the name that `declaration` gives a
    /// list, of an object's members `by` that, but what leaves the list, and each
    /// pair in it, as they were made: it reads the length or an element, goes
    /// over them, or calls a method that changes none, with a function that does
    /// not have the list.
    fn is_list_left_alone(&mut self, declaration: Node, by: By, function: Node) -> bool {
        let ast = self.ast;
        let name = declaration.name(ast);
        let body = function.body(ast);
        self.pay_walk(function)
            && uses_of(ast, body, name.text(ast))
                .into_iter()
                .all(|found| found == name || self.is_list_read_by(found, by, function))
    }

    /// Whether the use `list` of a list's name in `function` leaves it and what is in it.
    fn is_list_read_by(&mut self, list: Node, by: By, function: Node) -> bool {
        let ast = self.ast;
        let Some(used) = as_it_is_used(ast, list) else {
            return false;
        };
        let around = used.parent(ast);
        // (An element of `entries` is a pair, which may be written.)
        let is_of_pairs = by == By::Entry;
        match around.kind(ast) {
            SyntaxKind::ForOfStatement if around.expression(ast) == used => {
                !is_of_pairs || self.is_each_pair_read_alone(around)
            }
            SyntaxKind::PropertyAccessExpression if around.name(ast).text(ast) != "length" => {
                let Some(callee) = as_it_is_used(ast, around) else {
                    return false;
                };
                let call = callee.parent(ast);
                let method = around.name(ast).text(ast);
                if call.kind(ast) != SyntaxKind::CallExpression
                    || call.expression(ast) != callee
                    || !self.is_builtin_member(around)
                {
                    return false;
                }
                if READS.contains(&method) {
                    return !is_of_pairs;
                }
                let mut arguments = call.arguments(ast).iter();
                let (Some(callback), None) = (arguments.next(), arguments.next()) else {
                    return false;
                };
                (TESTS.contains(&method) || !is_of_pairs && PICKS.contains(&method))
                    && self.leaves_each(skip_parentheses(ast, callback), by)
            }
            SyntaxKind::PropertyAccessExpression => is_read_of_one(ast, list),
            SyntaxKind::ElementAccessExpression if is_of_pairs => {
                around.expression(ast) == used && self.is_pair_at_read_alone(around, function)
            }
            _ => !is_of_pairs && is_read_of_one(ast, list),
        }
    }

    /// Whether `function` leaves the pair that `read` takes of a list by an index as it
    /// is made: it reads one of the two (`pairs[i][1]`), or names them or the pair.
    fn is_pair_at_read_alone(&mut self, read: Node, function: Node) -> bool {
        let ast = self.ast;
        is_read_of_one(ast, read)
            || pair_named(ast, read)
                .is_some_and(|declaration| self.is_pair_read_alone(declaration.name(ast), function))
    }

    /// Whether the loop `statement` over the pairs of `Object.entries` leaves
    /// each as it is made.
    fn is_each_pair_read_alone(&mut self, statement: Node) -> bool {
        let ast = self.ast;
        let declared = statement.initializer(ast);
        if declared.kind(ast) == SyntaxKind::ArrayLiteralExpression {
            // (It names what is in the pair.)
            return second_assigned(ast, declared).is_some();
        }
        declared.kind(ast) == SyntaxKind::VariableDeclarationList
            && declared
                .declarations(ast)
                .nodes(ast)
                .iter()
                .all(|pair| self.is_pair_read_alone(pair.name(ast), statement.statement(ast)))
    }
}
