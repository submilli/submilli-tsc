//! The `arguments` object (INT-045, D-319), which no tree holds. TypeScript
//! types it `IArguments` where a function that is no arrow function
//! declares it (the checker's own `arguments` symbol, which `resolveName`
//! gives inside such a function and its arrow functions). In `submilli`
//! mode the operator rejects it (O-59, row `arguments`: its `any` elements
//! are unsound; a rest parameter holds the arguments), so it needs no
//! contract form: the lowering refuses each read of it, and a type of it
//! (`typeof arguments`, a closure that returns it), as "the `arguments`
//! object", with the repair, covered by the error of the row's rule
//! (`function_rules`, PRF-013) wherever it reported a read. A read the pin
//! rejects (`arguments.length` of the empty `IArguments` of the internal
//! file, TS2339) is that error's.
//!
//! A function with properties (`f.p = v`, the binder's expando
//! assignments, which TypeScript types into the function's own type), which
//! no tree holds either: the operator rejects it in `submilli` mode (O-84,
//! row `function-expando`: a function is no object to hold fields), so the
//! lowering refuses the function, at its name (a function expression or an
//! arrow function whole), as "a function with properties", with the repair
//! (INT-053, D-355), covered where the row's rule (`function_rules`,
//! PRF-013) reported one of its writes. Its reads, calls and the writes of
//! its properties are that error's.
//!
//! A tagged template, refused here until CD-016's node was pinned, is a
//! call of its tag since (`templates`, D-341); a type of its strings
//! (`TemplateStringsArray`), which the contract has no type for, is
//! refused with its repair ([`Lowerer::refuse_template_strings_type`]).

use submilli_front_end::compiler_error::CompilerFailure;

use super::script::{Lowerer, Stop};
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeId};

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
    /// type of it, with O-59's repair; covered where row `arguments`' rule
    /// reported a read (`function_rules`, STC0055), the one maker of its
    /// type: its error at the read is the root, whether the refusal is at
    /// that read or far from it (a function's inferred result).
    pub(super) fn refuse_arguments_object(&mut self, node: Node) -> Stop {
        // (The rule reports every read of the caller's sources, the only
        // makers of the type, so in `submilli` mode it has always
        // reported: the refusal below is a defence for a read it did not
        // report, which no program reaches.)
        if self.covering().reports_arguments() {
            return Stop::Covered;
        }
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
    /// note at the first declaration merged with the function that gives
    /// one (a namespace's export), which names it, and the repair. A
    /// property written onto the function is the error of the row's rule
    /// at the write, which covers the refusal.
    pub(super) fn refuse_function_with_properties(&mut self, node: Node, own: TypeId) -> Stop {
        // Row `function-expando`'s rule reports each write of a property
        // onto a function (`function_rules`, STC0054): its error at one of
        // the writes is the root.
        match self.is_property_write_reported(own) {
            Ok(true) => return Stop::Covered,
            Ok(false) => {}
            Err(failure) => return Stop::Failed(failure),
        }
        let (at, property) = match self.first_merged_property(own) {
            Some((at, name)) => (at, Some(name)),
            None => (node, None),
        };
        let note_at = match self.span(at) {
            Ok(span) => span,
            Err(stop) => return stop,
        };
        // (No such declaration: a defence, as the property is a write the
        // rule reported, which no program reaches.)
        let declared = match property {
            Some(name) => format!("`{name}` is a property of the function by this declaration; "),
            None => String::new(),
        };
        let note = format!(
            "{declared}keep the value in a binding of its own, or make an object that holds the \
             function as a method beside the value"
        );
        let help = "Submilli rejects properties on a function (the operator's O-84, row \
                    `function-expando`): the program must change, as the note says"
            .to_string();
        self.refuse_rejected(node, FUNCTION_WITH_PROPERTIES, help, (note_at, note))
    }

    /// Whether `node` reads a member of a function with properties (`f.p`,
    /// `f["p"]`) whose write row `function-expando`'s rule reported: the
    /// read is refused for the function's properties, which that error
    /// rejects.
    pub(super) fn is_reported_function_property_read(
        &mut self,
        node: Node,
    ) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        if !self.has_errors()
            || !matches!(
                node.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            )
        {
            return Ok(false);
        }
        // (A defence: the check records every expression the lowering
        // refuses a member read of.)
        let Some(receiver) = self.expression_facts(node.expression(ast)) else {
            return Ok(false);
        };
        if !self.has_function_properties(receiver.ty) {
            return Ok(false);
        }
        // (No reported write: a property a merged declaration gives, whose
        // function is refused at its declaration and whose reads are that
        // refusal's, or a callable interface's field, STC0054 at the
        // interface; neither reaches here.)
        self.is_property_write_reported(receiver.ty)
    }

    /// Whether a rule after the check reported an error at the target of a
    /// write of a property of `own` onto the function (an expando
    /// assignment, `function_rules::is_function_property_write`).
    fn is_property_write_reported(&mut self, own: TypeId) -> Result<bool, CompilerFailure> {
        if !self.has_errors() {
            return Ok(false);
        }
        let ast = self.ast;
        let writes: Vec<Node> = self
            .checker
            .get_properties_of_type(own)
            .iter()
            .flat_map(|property| self.checker.sym(*property).declarations.iter().copied())
            .filter(|declaration| {
                crate::function_rules::is_function_property_write(self.checker, ast, *declaration)
            })
            .collect();
        for write in writes {
            if self.is_reported_at_node(write.left(ast))? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The first declaration in the source of a property of `own` merged
    /// with the function (a namespace's export), not a write onto it (an
    /// expando property's, `f.p = v`, the rule's error); its node and the
    /// property's name.
    fn first_merged_property(&mut self, own: TypeId) -> Option<(Node, String)> {
        let ast = self.ast;
        let mut first: Option<(Node, String)> = None;
        for property in self.checker.get_properties_of_type(own).iter() {
            let symbol = self.checker.sym(*property);
            if symbol.name.is_internal() {
                continue;
            }
            let name = crate::sources::literal_text(ast.names.text(&symbol.name));
            for declaration in symbol.declarations.iter() {
                if declaration.kind(ast) == crate::prelude::SyntaxKind::BinaryExpression {
                    continue;
                }
                let earlier = first
                    .as_ref()
                    .is_none_or(|(node, _)| declaration.pos(ast) < node.pos(ast));
                if earlier {
                    first = Some((*declaration, name.clone()));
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
