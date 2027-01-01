//! A variable that one expression alone reads (I-878, D-1234): what it is
//! initialized with is held where that expression puts it, and by nothing
//! else.
//!
//! `const r = bs.map((b) => ({ v: "a" })); return r;` gives its caller the
//! array the call made, as `return bs.map(…)` does: no other place reads `r`,
//! so none sees the array at the type `r` has. A name read twice is a second
//! place (`const r = …; use(r); return r;`), which the program may write
//! through, and so is one that a function or a class within the variable's
//! scope reads: it runs again, over a value it was given before, and a type
//! parameter of its own may differ each time.
//!
//! The reads are told by name alone: every identifier of the variable's
//! text within its scope counts, but the name of a member, read or declared
//! (a shorthand `{ r }` is a read). A second variable of the name in an inner
//! scope so counts as a read, and the value keeps the pin's type.
//!
//! A variable of no initializer may have one read too: that of a `for…of`, and
//! the first parameter of an arrow function given to a method that calls it with
//! each element and keeps none (`forEach`, `map`, `flatMap`). Each step gives it
//! an element ([`Checker::step_read_once`]), which the place of the read holds
//! besides what the elements are of.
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

use super::written_values::past_transparent;
use crate::prelude::*;

/// The reads of the program's names, and what was asked of them.
#[derive(Default)]
pub(super) struct ReadOnce {
    /// By source file: its identifiers with their positions, in order, by
    /// their text.
    names: Option<FxHashMap<Node, NamePositions>>,
    /// By the read of a name: the value it alone reads.
    values: FxHashMap<Node, Option<Node>>,
    /// By the read of a name: what gives the elements of which it alone reads
    /// each.
    steps: FxHashMap<Node, Option<Step>>,
}

/// What gives the elements of which a name reads each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    /// The value that a `for…of` goes over.
    Iterated(Node),
    /// The call of a method named as one of [`GIVES_EACH`], to its first
    /// argument: whose method it is, is not told while the call is checked.
    Given(Node),
}

/// The methods of the default library's arrays that give a function each
/// element, and give it to no other.
const GIVES_EACH: [&str; 3] = ["forEach", "map", "flatMap"];

type NamePositions = FxHashMap<Name, Vec<(i32, Node)>>;

/// Whether the identifier `node` is the name of a member, read or declared,
/// which names no variable.
pub(super) fn names_a_member(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    matches!(
        parent.kind(ast),
        SyntaxKind::PropertyAccessExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodSignature
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
    ) && parent.name(ast) == node
}

/// The call of a method named as one of [`GIVES_EACH`] whose first argument the
/// function `function` is.
fn call_giving_each(ast: &Ast, function: Node) -> Option<Node> {
    let mut argument = function;
    while argument.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        argument = argument.parent(ast);
    }
    let call = argument.parent(ast);
    if call.kind(ast) != SyntaxKind::CallExpression
        || call.arguments(ast).iter().next() != Some(argument)
    {
        return None;
    }
    let callee = past_transparent(ast, call.expression(ast));
    (callee.kind(ast) == SyntaxKind::PropertyAccessExpression
        && GIVES_EACH.contains(&callee.name(ast).text(ast)))
    .then_some(call)
}

/// Whether the variable or the parameter `variable` is one name, of no written
/// type.
fn is_plain(ast: &Ast, variable: Node) -> bool {
    variable.type_(ast).is_nil() && variable.name(ast).kind(ast) == SyntaxKind::Identifier
}

/// `file`'s identifiers by their text, but the names of members, which name no
/// variable.
fn name_positions(ast: &Ast, file: Node) -> NamePositions {
    let mut names = NamePositions::default();
    let mut pending = vec![file];
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::Identifier {
            if !names_a_member(ast, node) {
                names
                    .entry(node.text_name(ast))
                    .or_default()
                    .push((node.pos(ast), node));
            }
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    for positions in names.values_mut() {
        positions.sort_unstable();
    }
    names
}

/// Those of `names`, in order, that are within `from` to `to`.
fn within(names: &[(i32, Node)], from: i32, to: i32) -> &[(i32, Node)] {
    let start = names.partition_point(|&(position, _)| position < from);
    let end = names.partition_point(|&(position, _)| position < to);
    names.get(start..end).unwrap_or_default()
}

impl Checker<'_> {
    /// The value that the expression `name`, an identifier, alone reads: the
    /// initializer of a variable of no written type that nothing assigns or
    /// exports, where `name` is the one read of it, in its own function.
    pub(super) fn read_once(&mut self, name: Node) -> Option<Node> {
        if let Some(&known) = self.strict_check.read_once.values.get(&name) {
            return known;
        }
        let found = self.find_read_once(name);
        self.strict_check.read_once.values.insert(name, found);
        found
    }

    /// See [`Checker::read_once`].
    fn find_read_once(&mut self, name: Node) -> Option<Node> {
        let ast = self.ast;
        let mut names = self.written_names();
        let symbol = self.sure_value(name, &mut names)?;
        let variable = self.sym(symbol).value_declaration;
        if variable.is_nil()
            || variable.kind(ast) != SyntaxKind::VariableDeclaration
            || !is_plain(ast, variable)
            || get_combined_modifier_flags(ast, variable).intersects(ModifierFlags::EXPORT)
            || !(is_var_const(ast, variable) || self.is_never_assigned(symbol))
        {
            return None;
        }
        let value = Some(past_transparent(ast, variable.initializer(ast)))
            .filter(|value| value.is_some())?;
        let scope = get_enclosing_block_scope_container(ast, variable);
        self.is_the_one_read(name, scope).then_some(value)
    }

    /// Whether the read `name` of a variable of the scope `scope` is the one
    /// that there is, in the variable's own function.
    fn is_the_one_read(&mut self, name: Node, scope: Node) -> bool {
        let ast = self.ast;
        // (From the read out to the variable's scope, no function or class.)
        let mut around = name.parent(ast);
        while around != scope {
            if around.is_nil() || is_function_like(ast, around) || is_class_like(ast, around) {
                return false;
            }
            around = around.parent(ast);
        }
        let text = name.text_name(ast);
        self.times_named(scope, &text) == 2
    }

    /// What gives the elements of which the expression `name`, an identifier,
    /// alone reads each: the value that a `for…of` goes over, where `name` is the
    /// one read of its variable, or the call of a method that calls an arrow
    /// function with each ([`GIVES_EACH`]), where it is that of its first
    /// parameter and the function takes no array.
    pub(super) fn step_read_once(&mut self, name: Node) -> Option<Step> {
        if let Some(&known) = self.strict_check.read_once.steps.get(&name) {
            return known;
        }
        let found = self.find_step_read_once(name);
        self.strict_check.read_once.steps.insert(name, found);
        found
    }

    /// See [`Checker::step_read_once`].
    fn find_step_read_once(&mut self, name: Node) -> Option<Step> {
        let ast = self.ast;
        let mut names = self.written_names();
        let symbol = self.sure_value(name, &mut names)?;
        let variable = self.sym(symbol).value_declaration;
        if variable.is_nil() || !is_plain(ast, variable) {
            return None;
        }
        let holder = variable.parent(ast);
        let (scope, given) = match variable.kind(ast) {
            SyntaxKind::VariableDeclaration => {
                let statement = holder.parent(ast);
                let is_kept = is_var_const(ast, variable) || self.is_never_assigned(symbol);
                if statement.kind(ast) != SyntaxKind::ForOfStatement || !is_kept {
                    return None;
                }
                (statement, Step::Iterated(statement.expression(ast)))
            }
            SyntaxKind::Parameter => {
                if holder.kind(ast) != SyntaxKind::ArrowFunction
                    || holder.parameters(ast).len() > 2
                    || holder.parameters(ast).iter().next() != Some(variable)
                    || holder
                        .parameters(ast)
                        .iter()
                        .any(|parameter| has_dot_dot_dot_token(ast, parameter))
                    || self.is_symbol_assigned(symbol)
                {
                    return None;
                }
                (holder, Step::Given(call_giving_each(ast, holder)?))
            }
            _ => return None,
        };
        self.is_the_one_read(name, scope).then_some(given)
    }

    /// How many identifiers of the text `text` the block `scope` holds, of a
    /// script's file those of every file, whose names are one scope.
    pub(super) fn times_named(&mut self, scope: Node, text: &Name) -> usize {
        let ast = self.ast;
        let names = self.program_names();
        if scope.kind(ast) == SyntaxKind::SourceFile && !is_external_module(ast, scope) {
            return names
                .values()
                .filter_map(|names| names.get(text))
                .map(Vec::len)
                .fold(0, usize::saturating_add);
        }
        names
            .get(&get_source_file_of_node(ast, scope))
            .and_then(|names| names.get(text))
            .map_or(0, |names| {
                within(names, scope.pos(ast), scope.end(ast)).len()
            })
    }

    /// The identifiers of the text `text` that `scope` holds, in order.
    pub(super) fn named_within(&mut self, scope: Node, text: &Name) -> Vec<Node> {
        let ast = self.ast;
        self.program_names()
            .get(&get_source_file_of_node(ast, scope))
            .and_then(|names| names.get(text))
            .map_or_else(Vec::new, |names| {
                within(names, scope.pos(ast), scope.end(ast))
                    .iter()
                    .map(|&(_, name)| name)
                    .collect()
            })
    }

    /// The identifiers of each file of the program, found once.
    fn program_names(&mut self) -> &FxHashMap<Node, NamePositions> {
        let ast = self.ast;
        let files = &self.files;
        self.strict_check.read_once.names.get_or_insert_with(|| {
            files
                .iter()
                .copied()
                .filter(|&file| !with_source_file_info(ast, file, |info| info.is_declaration_file))
                .map(|file| (file, name_positions(ast, file)))
                .collect()
        })
    }
}
