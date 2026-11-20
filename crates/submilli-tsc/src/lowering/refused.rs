//! The two constructs of INT-045 that no tree holds yet (D-319):
//!
//! - **The `arguments` object.** TypeScript types it `IArguments` where
//!   a function that is no arrow function declares it (the checker's own
//!   `arguments` symbol, which `resolveName` gives inside such a function
//!   and its arrow functions). In `submilli` mode the operator rejects it
//!   (O-59, row `arguments`: its `any` elements are unsound; a rest
//!   parameter holds the arguments), so it needs no contract form: until
//!   PRF-001's rule reports the row's own diagnostic, the lowering refuses
//!   each read of it, and a type of it (`typeof arguments`, a closure that
//!   returns it), as "the `arguments` object", with the repair. A read the
//!   pin rejects (`arguments.length` of the empty `IArguments` of the
//!   internal file, TS2339) is that error's.
//! - **A tagged template** (`` tag`a${x}` ``). JavaScript calls the tag
//!   with the site's template object (a frozen array of the cooked
//!   strings with a frozen `raw` array of the raw ones, one object per
//!   site) and the substitutions' values. The contract has no node that
//!   builds such an object, so the lowering refuses the construct for its
//!   syntax ("a tagged template") until the operator decides CD-016,
//!   which proposes one, and its build is pinned (INT-045 is its owner).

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

    /// The STC0025 error at the tagged template `node`, which is refused
    /// for its syntax: no error of the checker's causes it.
    pub(super) fn refuse_tagged_template(&mut self, node: Node) -> Stop {
        let note = "a tagged template passes its tag a template object (the strings, frozen, \
                    with their raw text), which the runtime's typed AST has no node for until \
                    the operator decides CD-016; call the tag with an array of the strings and \
                    the values instead (`tag([\"a\", \"b\"], x)`)"
            .to_string();
        self.refuse_syntax_with_note(node, "a tagged template", note)
    }
}
