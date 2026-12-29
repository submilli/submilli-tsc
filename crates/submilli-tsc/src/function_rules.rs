//! Rows `function-expando` (the operator's O-84) and `arguments` (O-59):
//! rules of the layer after the check (D-231; PRF-013, D-856), which only
//! add their errors in `submilli` mode, each with the row's repair.
//!
//! - **`arguments`** (STC0055): a read of the checker's `arguments` object
//!   (the symbol `resolveName` gives inside a function that is no arrow
//!   function, and its arrow functions), as an expression or in a type
//!   query (`typeof arguments`), at the name: TypeScript types its elements
//!   `any`, and a rest parameter holds the arguments. The lowering refuses
//!   each such read (`lowering/refused.rs`), and the rule's error, at the
//!   read, covers that refusal (INT-026).
//! - **`function-expando`** (STC0054): a write of a property onto a
//!   function (`f.p = v`, `f["p"] = v`), the binder's expando assignment
//!   (`bindDeferredExpandoAssignment`: a declaration of a property of a
//!   function declaration or of a `const` initialized with a function
//!   expression or an arrow function), at its target; and an interface
//!   whose type has a call signature and a field (a property that is no
//!   method, its own or inherited), once per interface, at the name of its
//!   first declaration. The lowering refuses a function with properties
//!   (`lowering/refused.rs`), covered where the rule reported one of its
//!   writes.
//!
//! What it does not own: a function a declaration merged with it gives a
//! property (`namespace f { export … }`: row `namespaces`' feature, the
//! lowering's refusal), a type literal of a call signature and fields
//! (`{ (): void; p: number }`: the row names interfaces, I-753), and a
//! binding named `arguments` (the pin's TS1100 in a module's strict code).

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

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, Node, SignatureKind, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The error of a read of the `arguments` object.
const ARGUMENTS: &str = "The 'arguments' object is excluded from this language profile.";

/// The repair of a read of the `arguments` object.
const ARGUMENTS_REPAIR: &str = "declare a rest parameter (`...args: T[]`) and read it instead: it holds the arguments, each of its type";

/// The error of a write of a property onto a function.
const FUNCTION_PROPERTY: &str = "Properties on functions are excluded from this language profile.";

/// The repair of a write of a property onto a function.
const FUNCTION_PROPERTY_REPAIR: &str = "keep the value in a binding of its own, or make an object that holds the function as a method beside the value";

/// The error of an interface of a call signature and fields.
const CALLABLE_INTERFACE: &str =
    "Interfaces with a call signature and fields are excluded from this language profile.";

/// The repair of an interface of a call signature and fields.
pub(crate) const CALLABLE_INTERFACE_REPAIR: &str = "declare an interface of the fields with the function as a method beside them, or a function type of the call signature alone";

/// A finding of the rules, in the file it was found in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Finding {
    /// A read of the `arguments` object.
    Arguments,
    /// A write of a property onto a function.
    FunctionProperty,
    /// An interface of a call signature and fields.
    CallableInterface,
}

impl Finding {
    const fn code(self) -> Stc {
        match self {
            Finding::Arguments => Stc::ArgumentsObject,
            Finding::FunctionProperty | Finding::CallableInterface => Stc::FunctionProperties,
        }
    }

    const fn message(self) -> &'static str {
        match self {
            Finding::Arguments => ARGUMENTS,
            Finding::FunctionProperty => FUNCTION_PROPERTY,
            Finding::CallableInterface => CALLABLE_INTERFACE,
        }
    }

    const fn repair(self) -> &'static str {
        match self {
            Finding::Arguments => ARGUMENTS_REPAIR,
            Finding::FunctionProperty => FUNCTION_PROPERTY_REPAIR,
            Finding::CallableInterface => CALLABLE_INTERFACE_REPAIR,
        }
    }
}

/// The errors of rows `arguments` and `function-expando` of the caller's
/// sources, in the caller's order and by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let mut rules = Rules {
        checker,
        ast,
        files,
        interfaces: FxHashMap::default(),
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some((at, finding)) = rules.finding(node) else {
                continue;
            };
            found.push((
                get_token_pos_of_node(ast, at, root, false),
                at.end(ast),
                finding,
            ));
        }
        found.sort_unstable();
        for (start, end, finding) in found {
            diagnostics.push(
                Diagnostic::stc(
                    finding.code(),
                    files.span(root, start, end)?,
                    finding.message(),
                )
                .with_note(finding.repair()),
            );
        }
    }
    Ok(diagnostics)
}

/// The rules' state over one program.
struct Rules<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
    files: &'r Files<'a>,
    /// The interfaces asked about, by merged symbol, each once: the
    /// declaration its error is at (its first in the caller's files), or
    /// none where its type has no call signature or no field.
    interfaces: FxHashMap<SymbolId, Option<Node>>,
}

impl Rules<'_, '_, '_> {
    /// The finding at `node`, if any, and the node its error is at.
    fn finding(&mut self, node: Node) -> Option<(Node, Finding)> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::Identifier if self.is_arguments_read(node) => {
                Some((node, Finding::Arguments))
            }
            SyntaxKind::BinaryExpression if is_function_property_write(self.checker, ast, node) => {
                Some((node.left(ast), Finding::FunctionProperty))
            }
            SyntaxKind::InterfaceDeclaration if self.is_first_callable_interface(node) => {
                Some((node.name(ast), Finding::CallableInterface))
            }
            _ => None,
        }
    }

    /// Whether the identifier `node` reads the checker's `arguments`
    /// object: its symbol (of a shorthand property, the value's) is it.
    fn is_arguments_read(&mut self, node: Node) -> bool {
        let ast = self.ast;
        // (The port's text of an ASCII name is the name itself.)
        if node.text(ast) != "arguments" {
            return false;
        }
        let parent = node.parent(ast);
        let symbol = if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
            && parent.name(ast) == node
        {
            self.checker.get_shorthand_assignment_value_symbol(parent)
        } else {
            self.checker.get_symbol_at_location(node, true)
        };
        !symbol.is_nil() && self.checker.is_arguments_symbol(symbol)
    }

    /// Whether the interface declaration `node` is the first declaration in
    /// the caller's files of an interface whose type has a call signature
    /// and a field (a property that is no method, or an accessor).
    fn is_first_callable_interface(&mut self, node: Node) -> bool {
        let symbol = self.checker.get_symbol_of_declaration_exported(node);
        // (A defence: the binder gives every interface declaration a
        // symbol.)
        if symbol.is_nil() {
            return false;
        }
        let first = match self.interfaces.get(&symbol) {
            Some(first) => *first,
            None => {
                let first = self.callable_interface(symbol);
                self.interfaces.insert(symbol, first);
                first
            }
        };
        first == Some(node)
    }

    /// The first declaration in the caller's files of the interface
    /// `symbol`, where its type has a call signature and a field.
    fn callable_interface(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let files = self.files;
        // (Of the caller's files, a defence: an interface of the caller's
        // merges with none of the prelude's or a package's (a script's
        // `interface TemplateStringsArray { … }` is its own), and `None`
        // cannot be, the declaration the walk met being one.)
        let first = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| {
                declaration.kind(ast) == SyntaxKind::InterfaceDeclaration
                    && files.is_source(crate::ast::get_source_file_of_node(ast, *declaration))
            })?;
        let ty = self.checker.get_declared_type_of_symbol_exported(symbol);
        if self
            .checker
            .get_signatures_of_type(ty, SignatureKind::CALL)
            .is_empty()
        {
            return None;
        }
        let has_field = self
            .checker
            .get_properties_of_type(ty)
            .iter()
            .any(|property| {
                let property = self.checker.sym(*property);
                property
                .flags
                .intersects(SymbolFlags::PROPERTY | SymbolFlags::ACCESSOR)
                // (A member keyed by a symbol is the checker's, as the
                // lowering's `has_function_properties` reads it; no script
                // makes one, `Symbol` being no global of Submilli's, row
                // `absent-globals`.)
                && !property.name.is_internal()
            });
        has_field.then_some(first)
    }
}

/// Whether the binary expression `node` writes a property onto a function:
/// the binder declared it a property of the function's symbol (an expando
/// assignment, `Property | Assignment`), which it does in a TypeScript
/// file for a function declaration or a `const` of a function expression
/// or an arrow function alone. Shared with the lowering, whose refusal of
/// the function with properties it covers.
pub(crate) fn is_function_property_write(checker: &Checker<'_>, ast: &Ast, node: Node) -> bool {
    let symbol = node.symbol(ast);
    symbol.is_some()
        && checker
            .sym(symbol)
            .flags
            .contains(SymbolFlags::PROPERTY | SymbolFlags::ASSIGNMENT)
}
