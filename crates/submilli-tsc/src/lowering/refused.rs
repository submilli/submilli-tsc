//! The `arguments` object (INT-045, D-319), which no tree holds. TypeScript
//! types it `IArguments` where a function that is no arrow function
//! declares it (the checker's own `arguments` symbol, which `resolveName`
//! gives inside such a function and its arrow functions). In `submilli`
//! mode the operator rejects it (O-59, row `arguments`: its `any` elements
//! are unsound; a rest parameter holds the arguments), so it needs no
//! contract form: until PRF-001's rule reports the row's own diagnostic,
//! the lowering refuses each read of it, and a type of it (`typeof
//! arguments`, a closure that returns it), as "the `arguments` object",
//! with the repair. A read the pin rejects (`arguments.length` of the
//! empty `IArguments` of the internal file, TS2339) is that error's.
//!
//! A tagged template, refused here until CD-016's node was pinned, is a
//! call of its tag since (`templates`, D-341); a type of its strings
//! (`TemplateStringsArray`), which the contract has no type for, is
//! refused with its repair ([`Lowerer::refuse_template_strings_type`]).

use super::script::{Lowerer, Stop};
use crate::prelude::{Node, SymbolId, TypeId};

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
