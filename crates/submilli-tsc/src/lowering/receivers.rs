//! Receivers (INT-039, D-351): `this` and `this` parameters, which no tree
//! holds.
//!
//! The operator rejects `this` outside a class's methods and constructors,
//! and a `this` parameter, in `submilli` mode (O-60, row
//! `this-outside-class`: a method read off its object and called runs with
//! another receiver than the one its type claims). So neither needs a form
//! of the tree: until PRF-008's rule reports the row's own diagnostic, the
//! lowering refuses each with the repair, as it refuses the `arguments`
//! object (`refused`, D-319; an error the checker reports at it covers
//! it): "`this` outside a class" (in a function expression, an object
//! literal's method, a nested function or a function of the top level, an
//! arrow function in one of them, or the top level itself) and "a `this`
//! parameter". A `this` of a class's member is the class's, which INT-024
//! lowers.
//!
//! What stays of receivers is the functions that have one: a function
//! expression and an object literal's method are each a `Closure` the tree
//! gives a receiver (`closure_this`, `unknown`; `closures`), which the back
//! end binds at a call of a property (`o.m()`), as JavaScript passes it, and
//! which nothing reads.

use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SyntaxKind};

/// The construct a `this` is outside a class's members.
const THIS_OUTSIDE_A_CLASS: &str = "`this` outside a class";

/// The construct a `this` parameter is.
const THIS_PARAMETER: &str = "a `this` parameter";

impl Lowerer<'_, '_> {
    /// The STC0025 error of the expression `this`, `node`: O-60's refusal
    /// outside a class, with its repair; a class's (INT-024) for its kind.
    pub(super) fn refuse_this(&mut self, node: Node) -> Stop {
        match self.this_place(node) {
            ThisPlace::OutsideClass => {
                self.refuse_with_note(node, THIS_OUTSIDE_A_CLASS, outside_class_note())
            }
            ThisPlace::InClass => self.refuse_syntax_kind(node),
        }
    }

    /// The STC0025 error of the `this` parameter `node`, with O-60's
    /// repair.
    pub(super) fn refuse_this_parameter(&mut self, node: Node) -> Stop {
        self.refuse_with_note(node, THIS_PARAMETER, this_parameter_note())
    }

    /// Reports the `this` `node`, which a search of what an error covers
    /// meets (`expressions`), as [`Self::refuse_this`] refuses it, once.
    pub(super) fn report_this(&mut self, node: Node) -> Step<()> {
        self.report_once(node, |lowerer| lowerer.refuse_this(node))
    }

    /// Reports the `this` parameter `node`, which a search of what an error
    /// covers meets (`closures`), as [`Self::refuse_this_parameter`]
    /// refuses it, once.
    pub(super) fn report_this_parameter(&mut self, node: Node) -> Step<()> {
        self.report_once(node, |lowerer| lowerer.refuse_this_parameter(node))
    }

    /// Where the `this` `node` is: in a class's member (the container
    /// TypeScript reads it by, `getThisContainer`, past arrow functions, is
    /// one), or outside.
    fn this_place(&self, node: Node) -> ThisPlace {
        let ast = self.ast;
        let container = crate::ast::get_this_container(ast, node, false, false);
        let parent = container.parent(ast);
        if parent.is_some()
            && matches!(
                parent.kind(ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
        {
            ThisPlace::InClass
        } else {
            ThisPlace::OutsideClass
        }
    }
}

/// Where a `this` the lowering reads no receiver of is.
enum ThisPlace {
    /// Outside a class's members: O-60 rejects it.
    OutsideClass,
    /// In a class's member, which INT-024 lowers with the class. (A
    /// defence until then: a class is refused whole, its declaration and
    /// its expression, so neither the walk nor the search of what an error
    /// covers reaches its members' `this`.)
    InClass,
}

/// The repair of a `this` outside a class (O-60).
fn outside_class_note() -> String {
    "Submilli allows `this` only in a class's methods and constructors (the operator's \
     O-60, row `this-outside-class`): declare a class, or pass the object as a parameter \
     and read it instead"
        .to_string()
}

/// The repair of a `this` parameter (O-60).
fn this_parameter_note() -> String {
    "Submilli rejects `this` parameters (the operator's O-60, row `this-outside-class`): \
     pass the receiver as an ordinary parameter, or declare a class"
        .to_string()
}
