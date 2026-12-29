//! The rows of a class's declaration and its receiver that `submilli` mode
//! rejects for their syntax (PRF-008), rules of the layer after the check
//! (D-231), each with the row's repair:
//!
//! - **`this-outside-class`** (STC0113; the operator's O-60): a `this`
//!   that is not of a class's member ([`is_of_a_class`]: a function's, an
//!   object literal's method's, the module's; an arrow function has its
//!   container's), and a `this` parameter of any signature, whose type a
//!   call of the detached function does not keep. The parameter's error is
//!   that of each `this` of the function that declares it too. A type query of `this`
//!   (`typeof this.a`) reads no value and is TypeScript's.
//! - **`interface-merging`** (STC0114; O-73): a class and an interface of
//!   one name, whose members TypeScript gives the class's instances and
//!   nothing defines. One error, at the interface's first declaration.
//! - **`static-field-init`** (STC0116; O-08): a static field, or a static
//!   auto-accessor, of no initializer, or optional: no constructor assigns
//!   it, so TypeScript checks no read of it before its first write.
//!
//! None of a `this` or a field the pin reports an error at or in
//! (`pin_errors`), nor of a `this` parameter of an arrow function, a
//! constructor or an accessor, where the pin has none: its error is the
//! pin's alone.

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

use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, ModifierFlags, Node, NodeFlags, SyntaxKind};
use crate::program::{CheckerPool, Program};
use crate::quoting::quoted_source;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The error of a `this` outside a class.
const THIS_OUTSIDE_CLASS: &str = "`this` is only valid inside a class method or constructor body";

/// The repair of a `this` outside a class, which TypeScript's own errors at
/// one say too (`hints`).
pub(crate) const THIS_OUTSIDE_CLASS_REPAIR: &str = "Submilli has `this` only in a class's members: declare a class, or pass the object as a parameter and read it instead (a `this` parameter is rejected too)";

/// The error of a `this` parameter.
const THIS_PARAMETER: &str = "a `this` parameter is not supported: the function runs with any `this` once it is read off its object";

/// The repair of a `this` parameter.
const THIS_PARAMETER_REPAIR: &str = "pass the receiver as an ordinary parameter and read it instead of `this`, or declare a class; a `this: void` or an unused `this` parameter can be removed";

/// Why a static field needs an initializer, after its repair.
const STATIC_FIELD_REASON: &str =
    "no constructor runs to assign a static field, so TypeScript cannot check its reads";

/// A finding of the rules.
enum Finding {
    This,
    ThisParameter,
    /// An interface merged with the class of the name, its declaration.
    MergedInterface {
        name: String,
        class: Node,
    },
    /// A static field of no initializer, or an optional one.
    StaticField {
        name: String,
        /// Its modifiers as written, `private static readonly`.
        modifiers: String,
        /// The declared type's text and that of one that holds `undefined`
        /// (itself where it does); none where no type is written.
        ty: Option<(String, String)>,
        optional: bool,
    },
}

impl Finding {
    const fn code(&self) -> Stc {
        match self {
            Finding::This | Finding::ThisParameter => Stc::ThisOutsideClass,
            Finding::MergedInterface { .. } => Stc::InterfaceMerging,
            Finding::StaticField { .. } => Stc::StaticFieldInit,
        }
    }

    fn message(&self) -> String {
        match self {
            Finding::This => THIS_OUTSIDE_CLASS.to_string(),
            Finding::ThisParameter => THIS_PARAMETER.to_string(),
            Finding::MergedInterface { name, .. } => {
                format!("the class `{name}` cannot merge with an interface of its name")
            }
            Finding::StaticField {
                name,
                optional: false,
                ..
            } => format!("the static field `{name}` must be initialized"),
            Finding::StaticField { name, .. } => {
                format!("the static field `{name}` cannot be optional")
            }
        }
    }

    fn repair(&self) -> String {
        match self {
            Finding::This => THIS_OUTSIDE_CLASS_REPAIR.to_string(),
            Finding::ThisParameter => THIS_PARAMETER_REPAIR.to_string(),
            Finding::MergedInterface { name, .. } => format!(
                "TypeScript gives the interface's members to every instance of the class, and nothing defines them: declare them in the class `{name}`, or give the interface another name and have the class implement it"
            ),
            // (One of no type and no value is TypeScript's TS7008.)
            Finding::StaticField {
                name,
                modifiers,
                ty: None,
                optional: true,
            } => format!("remove the `?`, as the field has its value: `{modifiers} {name} = …;`"),
            Finding::StaticField {
                name,
                modifiers,
                ty: None,
                optional: false,
            } => {
                format!("write a value, `{modifiers} {name} = <value>;`: {STATIC_FIELD_REASON}")
            }
            Finding::StaticField {
                name,
                modifiers,
                ty: Some((ty, or_undefined)),
                optional: false,
            } if ty == or_undefined => {
                format!(
                    "write a value, `{modifiers} {name}: {ty} = undefined;`: {STATIC_FIELD_REASON}"
                )
            }
            Finding::StaticField {
                name,
                modifiers,
                ty: Some((ty, or_undefined)),
                optional: false,
            } => format!(
                "write a value, `{modifiers} {name}: {ty} = <value>;`, or declare a type that holds `undefined`, `{modifiers} {name}: {or_undefined} = undefined;`: {STATIC_FIELD_REASON}"
            ),
            Finding::StaticField {
                name,
                modifiers,
                ty: Some((_, or_undefined)),
                ..
            } => format!(
                "declare it with a type that holds `undefined` and a value, `{modifiers} {name}: {or_undefined} = undefined;`"
            ),
        }
    }
}

/// The errors of the three rows over the caller's sources, in the caller's
/// order and by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(Span, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some((at, finding)) = finding(ast, checker, files, root, node) else {
                continue;
            };
            let start = get_token_pos_of_node(ast, at, root, false);
            let span = files.span(root, start, at.end(ast))?;
            let reported = match finding {
                Finding::This => pin_errors.contains(span),
                Finding::StaticField { .. } => {
                    let start = get_token_pos_of_node(ast, node, root, false);
                    pin_errors.any_within(files.span(root, start, node.end(ast))?)
                }
                // (TypeScript has none of an arrow function, a constructor,
                // a constructor's type or an accessor: its error asks for
                // the same repair.)
                Finding::ThisParameter => {
                    matches!(
                        node.parent(ast).kind(ast),
                        SyntaxKind::ArrowFunction
                            | SyntaxKind::Constructor
                            | SyntaxKind::GetAccessor
                            | SyntaxKind::SetAccessor
                            | SyntaxKind::ConstructorType
                            | SyntaxKind::ConstructSignature
                    ) && pin_errors.contains(span)
                }
                Finding::MergedInterface { .. } => false,
            };
            if !reported {
                found.push((span, finding));
            }
        }
        found.sort_by_key(|(span, _)| *span);
        for (span, finding) in found {
            let mut diagnostic = Diagnostic::stc(finding.code(), span, finding.message())
                .with_note(finding.repair());
            if let Finding::MergedInterface { class, .. } = finding {
                let file = crate::ast::get_source_file_of_node(ast, class);
                let name = class.name(ast);
                if name.is_some() && files.is_source(file) {
                    let start = get_token_pos_of_node(ast, name, file, false);
                    diagnostic = diagnostic
                        .with_related(files.span(file, start, name.end(ast))?, "the class");
                }
            }
            diagnostics.push(diagnostic);
        }
    }
    Ok(diagnostics)
}

/// The finding at `node` of the source `root`, if any, and the node its
/// error is at.
fn finding(
    ast: &Ast,
    checker: &mut Checker<'_>,
    files: &Files<'_>,
    root: Node,
    node: Node,
) -> Option<(Node, Finding)> {
    match node.kind(ast) {
        SyntaxKind::ThisKeyword
            if !is_of_a_class(ast, node) && !is_of_a_this_parameter(ast, node) =>
        {
            Some((node, Finding::This))
        }
        SyntaxKind::Parameter if crate::ast::is_this_parameter(ast, node) => {
            Some((node, Finding::ThisParameter))
        }
        SyntaxKind::InterfaceDeclaration => {
            let class = merged_class(ast, checker, files, node)?;
            Some((
                node.name(ast),
                Finding::MergedInterface {
                    name: quoted_source(ast, root, node.name(ast)),
                    class,
                },
            ))
        }
        SyntaxKind::PropertyDeclaration => {
            let optional = node.question_token(ast).is_some();
            if !node.modifier_flags(ast).intersects(ModifierFlags::STATIC)
                || node.modifier_flags(ast).intersects(ModifierFlags::AMBIENT)
                || node.flags(ast).intersects(NodeFlags::AMBIENT)
                || (node.initializer(ast).is_some() && !optional)
            {
                return None;
            }
            let ty = Some(node.type_(ast)).filter(|ty| ty.is_some());
            let undefined = checker.undefined_type;
            Some((
                node.name(ast),
                Finding::StaticField {
                    name: quoted_source(ast, root, node.name(ast)),
                    modifiers: crate::quoting::keywords(ast, root, node),
                    ty: ty.map(|ty| {
                        let written = quoted_source(ast, root, ty);
                        let declared = checker.get_type_from_type_node(ty);
                        let or_undefined = if checker.is_type_assignable_to(undefined, declared) {
                            written.clone()
                        } else {
                            crate::quoting::quoted_or_undefined(ast, root, ty)
                        };
                        (written, or_undefined)
                    }),
                    optional,
                },
            ))
        }
        _ => None,
    }
}

/// Whether the `this` `node` is of a class's member: the container
/// TypeScript reads it by (`getThisContainer`, past arrow functions) is one
/// (a method, an accessor, a constructor, a field with its initializer, a
/// static block). Shared with the lowering (`lowering/receivers`).
pub(crate) fn is_of_a_class(ast: &Ast, node: Node) -> bool {
    let container = crate::ast::get_this_container(ast, node, false, false);
    if container.is_nil() {
        return false;
    }
    let parent = container.parent(ast);
    parent.is_some() && crate::ast::is_class_like(ast, parent)
}

/// Whether a `this` parameter types the `this` `node`: its container
/// declares one, whose error is the root of the read's. Shared with the
/// lowering (`lowering/receivers`).
pub(crate) fn is_of_a_this_parameter(ast: &Ast, node: Node) -> bool {
    let container = crate::ast::get_this_container(ast, node, false, false);
    container.is_some()
        && crate::ast::is_function_like(ast, container)
        && crate::ast::get_this_parameter(ast, container).is_some()
}

/// The class the interface declaration `node` merges with, where `node` is
/// the first of the caller's declarations of the interface: of the symbol
/// they share, or of the module's own name where one of the two alone is
/// exported (TS2395, which the author mends by exporting both or none).
/// The module's own name is asked first, as it holds every declaration of
/// the name: one alone is reported, whichever of them are exported.
fn merged_class(
    ast: &Ast,
    checker: &mut Checker<'_>,
    files: &Files<'_>,
    node: Node,
) -> Option<Node> {
    let shared = checker.get_symbol_of_declaration_exported(node);
    for symbol in [node.local_symbol(ast), shared] {
        if symbol.is_nil() {
            continue;
        }
        let declarations = &checker.sym(symbol).declarations;
        let class = declarations
            .iter()
            .copied()
            .find(|declaration| declaration.kind(ast) == SyntaxKind::ClassDeclaration);
        if class.is_none() {
            continue;
        }
        let first = declarations.iter().copied().find(|declaration| {
            declaration.kind(ast) == SyntaxKind::InterfaceDeclaration
                && files.is_source(crate::ast::get_source_file_of_node(ast, *declaration))
        });
        return class.filter(|_| first == Some(node));
    }
    None
}
