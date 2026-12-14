//! The `arguments` object (INT-045, D-319), which no tree holds. TypeScript
//! types it `IArguments` where a function that is no arrow function
//! declares it (the checker's own `arguments` symbol, which `resolveName`
//! gives inside such a function and its arrow functions). In `submilli`
//! mode the operator rejects it (O-59, row `arguments`: its `any` elements
//! are unsound; a rest parameter holds the arguments), so it needs no
//! contract form: until PRF-013's rule reports the row's own diagnostic,
//! the lowering refuses each read of it, and a type of it (`typeof
//! arguments`, a closure that returns it), as "the `arguments` object",
//! with the repair. A read the pin rejects (`arguments.length` of the
//! empty `IArguments` of the internal file, TS2339) is that error's.
//!
//! A function with properties (`f.p = v`, the binder's expando
//! assignments, which TypeScript types into the function's own type), which
//! no tree holds either: the operator rejects it in `submilli` mode (O-84,
//! row `function-expando`: a function is no object to hold fields), so
//! until PRF-013's rule reports the row's own diagnostic, the lowering
//! refuses the function, at its name (a function expression or an arrow
//! function whole), as "a function with properties", with the repair
//! (INT-053, D-355). Its reads, calls and the writes of its properties are
//! that error's.
//!
//! A tagged template, refused here until CD-016's node was pinned, is a
//! call of its tag since (`templates`, D-341); a type of its strings
//! (`TemplateStringsArray`), which the contract has no type for, is
//! refused with its repair ([`Lowerer::refuse_template_strings_type`]).

use super::script::{Lowerer, Stop};
use crate::prelude::{Node, SymbolId, TypeId};

/// The construct a function with properties is (O-84).
const FUNCTION_WITH_PROPERTIES: &str = "a function with properties";

impl Lowerer<'_, '_> {
    /// Whether `symbol` is the checker's `arguments` object.
    pub(super) fn is_arguments_object(&self, symbol: SymbolId) -> bool {
        self.checker.is_arguments_symbol(symbol)
    }

    /// Whether `t` is the type of the checker's `arguments` object
    /// (`IArguments`), which only that object has: user code cannot name
    /// it (STC0027).
    pub(super) fn is_arguments_type(&mut self, t: TypeId) -> bool {
        let symbol = self.checker.get_arguments_symbol();
        self.checker.get_type_of_symbol(symbol) == t
    }

    /// The STC0025 error at `node`, a read of the `arguments` object or a
    /// type of it, with O-59's repair.
    pub(super) fn refuse_arguments_object(&mut self, node: Node) -> Stop {
        let note = "Submilli rejects the `arguments` object (the operator's O-59, row \
                    `arguments`): declare a rest parameter (`...args: T[]`) and read it instead"
            .to_string();
        self.refuse_with_note(node, "the `arguments` object", note)
    }

    /// Whether `t`, the checker's own type of a function, has a property
    /// beside its signatures: one the script writes onto the function
    /// (`f.p = v`) or one a declaration merged with it gives. (A member
    /// keyed by a symbol is the checker's, no program's.)
    pub(super) fn has_function_properties(&mut self, t: TypeId) -> bool {
        self.checker
            .get_properties_of_type(t)
            .iter()
            .any(|property| !self.checker.sym(*property).name.is_internal())
    }

    /// The STC0025 error at `node`, a function with properties of the
    /// checker's own type `own` (its name, or a function expression or an
    /// arrow function whole): O-84's rejection, with the row's help, and a
    /// note at the first property's write that names it and the repair.
    pub(super) fn refuse_function_with_properties(&mut self, node: Node, own: TypeId) -> Stop {
        let (at, property) = match self.first_property_declaration(own) {
            Some((at, name, written)) => (at, Some((name, written))),
            None => (node, None),
        };
        let note_at = match self.span(at) {
            Ok(span) => span,
            Err(stop) => return stop,
        };
        // A property a declaration merged with the function gives (a
        // namespace's export) is declared there, not written.
        let written = match property {
            Some((name, true)) => format!("`{name}` is written onto the function here; "),
            Some((name, false)) => {
                format!("`{name}` is a property of the function by this declaration; ")
            }
            None => String::new(),
        };
        let note = format!(
            "{written}keep the value in a binding of its own, or make an object that holds the \
             function as a method beside the value"
        );
        let help = "Submilli rejects properties on a function (the operator's O-84, row \
                    `function-expando`): the program must change, as the note says"
            .to_string();
        self.refuse_rejected(node, FUNCTION_WITH_PROPERTIES, help, (note_at, note))
    }

    /// The first declaration of a property of `own` in the source: a
    /// write the script makes (an expando property's, `f.p = v` or
    /// `f["p"] = v`, its target) or another declaration merged with the
    /// function (a namespace's export); its node, the property's name and
    /// whether it is a write.
    fn first_property_declaration(&mut self, own: TypeId) -> Option<(Node, String, bool)> {
        let ast = self.ast;
        let mut first: Option<(Node, String, bool)> = None;
        for property in self.checker.get_properties_of_type(own).iter() {
            let symbol = self.checker.sym(*property);
            if symbol.name.is_internal() {
                continue;
            }
            let name = crate::sources::literal_text(ast.names.text(&symbol.name));
            for declaration in symbol.declarations.iter() {
                let is_write =
                    declaration.kind(ast) == crate::prelude::SyntaxKind::BinaryExpression;
                let at = if is_write {
                    declaration.left(ast)
                } else {
                    *declaration
                };
                let earlier = first
                    .as_ref()
                    .is_none_or(|(node, _, _)| at.pos(ast) < node.pos(ast));
                if earlier {
                    first = Some((at, name.clone(), is_write));
                }
            }
        }
        first
    }

    /// The STC0025 error at `node`, a value of the type of a tagged
    /// template's strings (`TemplateStringsArray`), which the contract has
    /// no type for (CD-016: a template object is a `readonly string[]`);
    /// EXT-001 proposes one (D-341).
    pub(super) fn refuse_template_strings_type(&mut self, node: Node) -> Stop {
        let note = "the runtime's typed AST has no type for a tagged template's strings, whose \
                    `raw` it holds; write the tag's type argument (`` tag<readonly string[]>`a` ``), \
                    or declare the tag's parameter `readonly string[]` instead of a type \
                    parameter that takes them"
            .to_string();
        self.refuse_with_note(node, "the type of a tagged template's strings", note)
    }
}
