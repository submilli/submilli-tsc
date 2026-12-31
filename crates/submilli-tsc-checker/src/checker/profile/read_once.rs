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
}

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
            || variable.type_(ast).is_some()
            || variable.name(ast).kind(ast) != SyntaxKind::Identifier
            || get_combined_modifier_flags(ast, variable).intersects(ModifierFlags::EXPORT)
            || !(is_var_const(ast, variable) || self.is_never_assigned(symbol))
        {
            return None;
        }
        let value = Some(past_transparent(ast, variable.initializer(ast)))
            .filter(|value| value.is_some())?;
        // (From the read out to the variable's scope, no function or class.)
        let scope = get_enclosing_block_scope_container(ast, variable);
        let mut around = name.parent(ast);
        while around != scope {
            if around.is_nil() || is_function_like(ast, around) || is_class_like(ast, around) {
                return None;
            }
            around = around.parent(ast);
        }
        let text = name.text_name(ast);
        (self.times_named(scope, &text) == 2).then_some(value)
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
