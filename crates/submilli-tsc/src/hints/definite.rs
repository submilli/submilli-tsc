//! The hints of definite assignment (DIA-007): TS2454 (a variable read
//! before it is assigned) and TS2564 (a property neither initialized nor
//! assigned in the constructor): the runtime's definite-assignment
//! diagnostics (`docs/diagnostics-parity.tsv`).
//!
//! The pin's message names the variable or the property; the hints carry
//! the runtime's repairs:
//!
//! - TS2454: "assign it on every path before reading it, or declare it
//!   with `| undefined`", in words, and at the declaration (a variable of
//!   a written type and no initializer, in a caller's file) the two as
//!   rewrites: an initial value and `| undefined` after the type (not
//!   after a function, constructor or conditional type, which would take
//!   it into their own, nor for a `const`, which takes its value only
//!   there), with the declaration as a related location. One that another
//!   clause of the same `switch` declares is told so, as no value given there
//!   reaches the read;
//! - TS2564: an initial value after the property's type, and the
//!   constructor's assignment in words (`this.name` on every path through
//!   the constructor, or a constructor that assigns it).
//!
//! An initial value is the runtime's for a type that takes it (`0`, `""`,
//! `false`, `0n`, each by its literal type), else a placeholder to
//! replace.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use crate::diagnostic::{Help, Related};
use crate::prelude::{
    Checker, Node, NodeFlags, ObjectFlags, SymbolFlags, SyntaxKind, TypeFlags, TypeId,
};
use crate::sources::text_of;
use crate::type_parts::union_members;

/// Whether a repair's `0`, `""`, `false` or `0n` may be a value of the type
/// `ty`, or of a member of the union it is: of a primitive's, of an
/// intersection with one (`string & {}`), and of an object type each of
/// whose members some primitive has (`{}`). Asked before the literals are
/// related to it, which compares each member of an object type, however many
/// an alias makes of it: a mapped type, and an intersection of objects alone,
/// are not read, and take none.
pub(super) fn may_take_a_literal(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let is_primitive = |checker: &Checker<'_>, ty: TypeId| {
        let flags = checker.ty(ty).flags;
        flags.intersects(TypeFlags::PRIMITIVE | TypeFlags::ANY_OR_UNKNOWN)
    };
    union_members(checker, ty).into_iter().any(|member| {
        let data = checker.ty(member);
        if data.flags.intersects(TypeFlags::INTERSECTION) {
            let parts = data.types().to_vec();
            return parts.into_iter().any(|part| is_primitive(checker, part));
        }
        if !data.flags.intersects(TypeFlags::OBJECT) {
            return is_primitive(checker, member);
        }
        !data.object_flags.intersects(ObjectFlags::MAPPED)
            && has_only_members_of_a_primitive(checker, member)
    })
}

/// Whether some primitive has each member that the object type `ty` requires.
fn has_only_members_of_a_primitive(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    checker.begin_query();
    let properties = checker.get_properties_of_type(ty);
    let primitives = [
        checker.number_type,
        checker.string_type,
        checker.boolean_type,
        checker.bigint_type,
    ];
    primitives.into_iter().any(|primitive| {
        properties.iter().all(|&property| {
            let data = checker.sym(property);
            data.flags.intersects(SymbolFlags::OPTIONAL) || {
                let name = data.name.clone();
                !checker.get_property_of_type(primitive, &name).is_nil()
            }
        })
    })
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of TS2454 at `node`, the variable's reference, and the
    /// related location of its declaration.
    pub(super) fn unassigned(
        &mut self,
        node: Node,
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return Ok(Vec::new());
        }
        let name = text_of(node.text(ast));
        self.checker.begin_query();
        let symbol = self.checker.get_resolved_symbol(node);
        // The pin's `getExportSymbolOfValueSymbolIfExported`: an exported
        // variable's local symbol has no declaration of its own.
        let declaration = if symbol.is_nil() {
            Node::NIL
        } else {
            let symbol = self
                .checker
                .get_export_symbol_of_value_symbol_if_exported(symbol);
            self.checker.sym(symbol).value_declaration
        };
        if !declaration.is_nil()
            && let Some(text) = self.of_another_clause(node, declaration, &name)
        {
            if let Some(span) = self.span_of(declaration.name(ast))? {
                related.push(Related {
                    span,
                    message: format!("`{name}` is declared in this clause"),
                });
            }
            return Ok(vec![Help::Note { text }]);
        }
        // A `const` (or `using`) takes its value only where it is declared
        // (TS1155 without one), and `| undefined` repairs nothing there.
        let constant = !declaration.is_nil() && self.checker.is_var_const_like(declaration);
        let text = if constant {
            format!(
                "give `{name}` its value where it is declared: a `const` is assigned nowhere else"
            )
        } else {
            format!(
                "assign `{name}` on every path before reading it, or declare it with `| undefined`"
            )
        };
        let mut helps = vec![Help::Note { text }];
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || !declaration.initializer(ast).is_nil()
        {
            return Ok(helps);
        }
        let written = declaration.type_(ast);
        let root = crate::ast::get_source_file_of_node(ast, declaration);
        if written.is_nil() || root.is_nil() || !self.files.is_source(root) {
            return Ok(helps);
        }
        let end = written.end(ast);
        let at = self.files.span(root, end, end)?;
        let declared = self.checker.get_type_from_type_node(written);
        helps.push(self.initial_value(at, declared));
        if !constant
            && !matches!(
                written.kind(ast),
                SyntaxKind::FunctionType
                    | SyntaxKind::ConstructorType
                    | SyntaxKind::ConditionalType
            )
        {
            helps.push(Help::Rewrite {
                span: at,
                replacement: " | undefined".to_string(),
                label: format!(
                    "declare it with `| undefined`: each read of `{name}` then handles `undefined`"
                ),
            });
        }
        if let Some(span) = self.span_of(declaration.name(ast))? {
            related.push(Related {
                span,
                message: format!("`{name}` is declared here, with no value"),
            });
        }
        Ok(helps)
    }

    /// What to do where the clause of a `switch` that reads `node` is not the
    /// one that declares it, `declaration` (DIA-008): no value given there
    /// reaches the read, which another variable of the name may be meant by.
    fn of_another_clause(&mut self, node: Node, declaration: Node, name: &str) -> Option<String> {
        let ast = self.ast;
        let list = self.around(declaration, |ast, at| {
            at.kind(ast) == SyntaxKind::VariableDeclarationList
        })?;
        let clause = list.parent(ast).parent(ast);
        // (A `var` is the function's.)
        let is_scoped =
            crate::ast::get_combined_node_flags(ast, list).intersects(NodeFlags::BLOCK_SCOPED);
        if clause.is_nil()
            || !is_scoped
            || !matches!(
                clause.kind(ast),
                SyntaxKind::CaseClause | SyntaxKind::DefaultClause
            )
        {
            return None;
        }
        let clauses = clause.parent(ast);
        let reading = self.around(node, |ast, at| at.parent(ast) == clauses)?;
        if reading == clause {
            return None;
        }
        let statement = clauses.parent(ast);
        let outer =
            self.checker
                .resolve_name(statement, name, SymbolFlags::VALUE, None, false, false);
        let repair = if outer.is_nil() {
            format!("declare `{name}` by `let` before the `switch`, and assign it in the clauses")
        } else {
            format!(
                "to read the `{name}` from outside the `switch`, put the statements of the clause that declares this one in braces, `case …: {{ … }}`"
            )
        };
        Some(format!(
            "`{name}` is declared in another clause of this `switch`, which has not run where this one is entered: {repair}"
        ))
    }

    /// The hints of TS2564 at `node`, the property's name.
    pub(super) fn uninitialized(
        &mut self,
        root: Node,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let property = node.parent(ast);
        if property.kind(ast) != SyntaxKind::PropertyDeclaration || property.name(ast) != node {
            return Ok(Vec::new());
        }
        let written = property.type_(ast);
        if written.is_nil() || !property.initializer(ast).is_nil() {
            return Ok(Vec::new());
        }
        self.checker.begin_query();
        let end = written.end(ast);
        let at = self.files.span(root, end, end)?;
        let declared = self.checker.get_type_from_type_node(written);
        let mut helps = vec![self.initial_value(at, declared)];
        // `this.name` as the class writes it: a name, a private name, or
        // a computed key in its brackets, the names the pin checks
        // (`checkPropertyInitialization`: no string or numeric key).
        let target = if node.kind(ast) == SyntaxKind::ComputedPropertyName {
            self.short_source(root, node)
                .map(|key| format!("this{key}"))
        } else {
            Some(format!("this.{}", text_of(node.text(ast))))
        };
        let class = property.parent(ast);
        let constructed = match self.constructed.get(&class) {
            Some(&constructed) => constructed,
            None => {
                let members = class.members(ast);
                if !self.work.charge_each(members.len(), 1) {
                    return Ok(helps);
                }
                // The pin's `FindConstructorDeclaration`: one with a body.
                let constructed = members.iter().any(|member| {
                    member.kind(ast) == SyntaxKind::Constructor && !member.body(ast).is_nil()
                });
                self.constructed.insert(class, constructed);
                constructed
            }
        };
        let target = target.map_or_else(|| "it".to_string(), |target| crate::quoting::code(target));
        let text = if constructed {
            format!("or assign {target} on every path through the constructor")
        } else {
            format!("or assign {target} in a constructor")
        };
        helps.push(Help::Note { text });
        Ok(helps)
    }

    /// The rewrite inserting an initial value at `at` of a declaration of
    /// the type `declared`: the runtime's `0`, `""`, `false` or `0n` where
    /// the type takes that literal, else a placeholder to replace.
    fn initial_value(&mut self, at: submilli_front_end::Span, declared: TypeId) -> Help {
        // The value's own literal type, not its primitive's: the pin's enum
        // takes a `number` but not `0` unless a member is 0.
        let zero = self
            .checker
            .get_number_literal_type(crate::jsnum::Number(0.0));
        let empty = self.checker.get_string_literal_type("");
        let zero_n = self
            .checker
            .get_big_int_literal_type(crate::jsnum::PseudoBigInt::new("0", false));
        let candidates = [
            (zero, "0"),
            (empty, "\"\""),
            (self.checker.regular_false_type, "false"),
            (zero_n, "0n"),
        ];
        let mut value = None;
        let may_take = may_take_a_literal(self.checker, declared);
        for (ty, text) in candidates {
            if !may_take || !self.work.charge(512) {
                break;
            }
            // The program's relation: `0` is no member of an enum in
            // `submilli` mode (row `nominal-enums`, D-906).
            if self.checker.is_type_assignable_in_profile(ty, declared) {
                value = Some(text);
                break;
            }
        }
        match value {
            Some(text) => Help::Rewrite {
                span: at,
                replacement: format!(" = {text}"),
                label: format!(
                    "give it the initial value {text_code}",
                    text_code = crate::quoting::code(&text)
                ),
            },
            None => Help::Rewrite {
                span: at,
                replacement: " = value".to_string(),
                label: "give it an initial value (replace `value` with it)".to_string(),
            },
        }
    }
}
