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
//! parameter". A `this` of a class's member is the class's instance
//! (`This`, of the class's type), which INT-024 lowers (`classes`); a
//! `this` of a static block or a static field's initializer is the class,
//! which its statics' routes name (`static_this_class`, INT-066), and a
//! value of the class as a value (row `class-values`, EXT-001); one of a
//! static method or accessor, the class it is called through (INT-067).
//!
//! What stays of receivers is the functions that have one: a function
//! expression and an object literal's method are each a `Closure` the tree
//! gives a receiver (`closure_this`, `unknown`; `closures`), which the back
//! end binds at a call of a property (`o.m()`), as JavaScript passes it, and
//! which nothing reads.

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{Type, TypeSymbol};

use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SyntaxKind};

/// The construct a `this` is outside a class's members.
const THIS_OUTSIDE_A_CLASS: &str = "`this` outside a class";

/// The construct a `this` parameter is.
const THIS_PARAMETER: &str = "a `this` parameter";

impl<'l> Lowerer<'l, '_> {
    /// The expression `this`, `node`: in a member of the class whose body
    /// the walk is in (past arrow functions), the instance, of the class's
    /// type; refused otherwise ([`Self::refuse_this`]).
    pub(super) fn lower_this(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        match self.this_of_class(node) {
            Some(Ok(instance)) => {
                // The checker narrows `this` too (`this instanceof D`, to
                // the class's instance refined by the subclass's): as the
                // receiver of a member, the receiver held and its read
                // narrowed (`narrow_held`), at the checker's type, which
                // the member's route reads as the subclass's instance
                // (`classes`). A narrowed `this` used as a value (a
                // pattern's, an argument), or narrowed to what is no
                // subclass of its class (`"z" in this`, a `this is I`
                // guard, `instanceof` of an unrelated class), is refused
                // (INT-067).
                let recorded = self.recorded_type(node)?;
                if recorded != instance {
                    if !self.is_member_receiver(node) || !self.narrows_to_subclass(&recorded) {
                        let class = match &instance {
                            Type::ClassRef { name, .. } => name.clone(),
                            _ => String::new(),
                        };
                        let construct = format!("`this` of the class `{class}` narrowed");
                        return Err(self.refuse(node, &construct));
                    }
                    return self.narrow_held(node, instance.clone(), recorded, |_, _| {
                        Ok((TypedExprKind::This, instance))
                    });
                }
                Ok((TypedExprKind::This, instance))
            }
            // A static block's or a static field's initializer's `this`
            // is the class, whose statics are named through it (`classes`)
            // but which, as a value, is row `class-values`' (EXT-001); a
            // static method's or accessor's is the class it is called
            // through (INT-067).
            Some(Err(class)) if self.static_this_class(node).is_some() => {
                let construct = format!("the class `{class}` read as a value");
                Err(self.refuse(node, &construct))
            }
            Some(Err(class)) => {
                let construct = format!("`this` in a static member of the class `{class}`");
                Err(self.refuse(node, &construct))
            }
            None => Err(self.refuse_this(node)),
        }
    }

    /// Whether the `this` `node` of an instance's member is one the checker
    /// narrowed (its record is not the class's instance), which
    /// `lower_this` holds.
    pub(super) fn is_narrowed_this(&mut self, node: Node) -> bool {
        let Some(Ok(instance)) = self.this_of_class(node) else {
            return false;
        };
        self.recorded_type(node)
            .map_or(true, |recorded| recorded != instance)
    }

    /// Whether `node` (in parentheses or under `!`) is the receiver of a
    /// property or an element access (`this.b`, `this[k]`, `this.m()`).
    fn is_member_receiver(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut receiver = node;
        while matches!(
            receiver.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            receiver = receiver.parent(ast);
        }
        let access = receiver.parent(ast);
        matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && access.expression(ast) == receiver
    }

    /// Whether `narrowed`, the lowered type of a narrowed `this`, is an
    /// instance of a class of the tree's chain (the class's instance
    /// refined by a subclass's, `this instanceof D` of a `D` that extends
    /// it): what the member routes read as the subclass's instance.
    fn narrows_to_subclass(&mut self, narrowed: &Type) -> bool {
        let Type::ClassRef { mangled, .. } = narrowed.peel() else {
            return false;
        };
        let Some(context) = self.class_context.as_ref() else {
            return false;
        };
        let Type::ClassRef { mangled: own, .. } = context.instance.peel() else {
            return false;
        };
        let (Some((narrowed, _)), Some((own, _))) = (
            self.library.type_by_mangled(mangled),
            self.library.type_by_mangled(own),
        ) else {
            return false;
        };
        self.entry_extends(narrowed, own)
    }

    /// The receiver `super` (`node`) of a base's field written
    /// (`inheritance`'s `super_write_is_this`): the instance, `This` of
    /// the class whose member the walk is in (JavaScript writes the
    /// instance's own property). `None` outside an instance's member.
    pub(super) fn super_as_this(&self, node: Node) -> Option<(TypedExprKind, Type)> {
        match self.this_of_class(node)? {
            Ok(instance) => Some((TypedExprKind::This, instance)),
            Err(_) => None,
        }
    }

    /// Of the `this` `node` in a member of the class whose body the walk is
    /// in: the class's instance type, or, in a static member, the class's
    /// name (`Err`); `None` anywhere else.
    fn this_of_class(&self, node: Node) -> Option<Result<Type, String>> {
        let ast = self.ast;
        let context = self.class_context.as_ref()?;
        let container = crate::ast::get_this_container(ast, node, false, false);
        if container.parent(ast) != context.declaration {
            return None;
        }
        if context.in_static {
            let name = context.declaration.name(ast);
            return Some(Err(crate::sources::text_of(name.text(ast))));
        }
        Some(Ok(context.instance.clone()))
    }

    /// The class that the `this` `node` (out of its parentheses) is, where
    /// it is in a static block or a static field's initializer of the
    /// class whose body the walk is in, past arrow functions: JavaScript
    /// runs both with the class as `this`. `None` anywhere else (a static
    /// method's or accessor's `this` is the class it is called through,
    /// `Sub.m()`, which no form of the contract reads, INT-067).
    pub(super) fn static_this_class(&self, node: Node) -> Option<&'l TypeSymbol> {
        let ast = self.ast;
        // (In parentheses or under `!` too, which name the class as `this`
        // does: a class's value is never nullish.)
        let node = super::classes::skip_parentheses_and_assertions(ast, node);
        if node.kind(ast) != SyntaxKind::ThisKeyword {
            return None;
        }
        let context = self.class_context.as_ref()?;
        if !context.in_static {
            return None;
        }
        let container = crate::ast::get_this_container(ast, node, false, false);
        if container.parent(ast) != context.declaration {
            return None;
        }
        let in_initializer = match container.kind(ast) {
            SyntaxKind::ClassStaticBlockDeclaration => true,
            SyntaxKind::PropertyDeclaration => container
                .modifier_flags(ast)
                .intersects(crate::prelude::ModifierFlags::STATIC),
            _ => false,
        };
        if !in_initializer {
            return None;
        }
        self.library
            .script()?
            .of_declaration(context.declaration)?
            .built()
    }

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
        // (A static block's or a static field's initializer's `this`,
        // the class, is named by its statics' routes.)
        if matches!(self.this_of_class(node), Some(Ok(_))) || self.static_this_class(node).is_some()
        {
            return Ok(());
        }
        self.report_once(node, |lowerer| match lowerer.lower_this(node) {
            Err(stop) => stop,
            // A defence: a `this` the walk lowers is reported above.
            Ok(_) => lowerer.refuse_kind(node),
        })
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
    /// In a class's member: of a class whose walk refused it (a class
    /// below the top level, a class expression), or of a class whose
    /// member's body is no body the walk is in.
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
