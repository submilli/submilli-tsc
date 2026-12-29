//! The repairs of the relation rows' errors (DIA-004, D-1419,
//! `docs/diagnostics.md`, "Relation rows"): an error of the pin's code that a
//! row of `submilli` mode makes (`Diagnostic::rule`, the hooks of the strict
//! check) says that one type is not assignable to another that TypeScript
//! takes it for, which alone tells a reader neither why nor what to write.
//!
//! Each row has a note of both ([`repair_of`]). Where the value is at hand,
//! an edit follows:
//!
//! - a copy of an array or an object held elsewhere (`[...row]`, `{ ...s }`),
//!   where the copy's own parts relate;
//! - the wider type where the value is made: of a variable of no written type
//!   that an object literal starts, and of a function literal's result
//!   (I-892);
//! - a cast to the enum, and `object` for `{}`;
//! - for a type predicate of `filter` and its like, the intersection with the
//!   element's type, with the row that rejects the guard's own (I-911).
//!
//! The notes are in `notes`, the edits of a value in `edits`.
//!
//! What the message cannot name gets a note: the assignment whose value is
//! held (I-800), the type parameter whose constraint rejects its inferred
//! type (I-807), the parameter and the member of an overload (I-826), the
//! `return` of the called function that gave the value (I-784).

mod edits;
mod notes;

use submilli_front_end::compiler_error::CompilerFailure;

use self::notes::{
    ARRAY_INVARIANCE, GUARD_FALSE_BRANCH, NOMINAL_CLASSES, OPTIONAL_MEMBER_WIDTH,
    WRITABLE_MEMBER_INVARIANCE, heritage_repair_of, repair_of,
};
use super::Hinter;
use super::assign::Checked;
use super::rank::count;
use super::repairs::{is_compound, scope};
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::prelude::{
    Diagnostic, Node, ObjectFlags, SignatureId, SignatureKind, SyntaxKind, TypeFlags, TypeId,
};

pub(super) use self::notes::SHARED_TYPE_PARAMETER_ASSIGNMENT;

/// The code of an overload that its implementation does not fit.
const OVERLOAD_CODE: i32 = 2394;

/// The work of one relation of two types.
const RELATION: u64 = 512;

/// The most properties a repair compares.
const COMPARED: usize = 200;

impl Hinter<'_, '_, '_, '_> {
    /// The repairs of the error `diagnostic` of the row `row`, reported at
    /// `node`, and the row to name in its place, where another one rejects
    /// what the error is of.
    pub(super) fn row_repairs(
        &mut self,
        diagnostic: &Diagnostic,
        row: &'static str,
        node: Node,
    ) -> Result<(Vec<Help>, Option<&'static str>), CompilerFailure> {
        self.checker.begin_query();
        if row == GUARD_FALSE_BRANCH {
            return self.guard_repairs(node);
        }
        let Some(text) = repair_of(row) else {
            return Ok((Vec::new(), None));
        };
        let mut helps = Vec::new();
        if diagnostic.code == OVERLOAD_CODE {
            helps.extend(self.overload_note(node));
        }
        let checked = self.checked_against(node);
        // (A type inferred from the value itself: a copy has it too.)
        let mut is_inferred = false;
        if let Some(checked) = &checked {
            helps.extend(self.assigned_value_note(checked));
            let note = self.constraint_note(checked);
            is_inferred = note.is_some();
            helps.extend(note);
        }
        let mut edits = Vec::new();
        let mut of_result = false;
        if let Some(checked) = &checked {
            if let Some((signature, target)) = self.function_pair(checked) {
                let own = self.checker.get_return_type_of_signature(signature);
                let expected = self.checker.get_return_type_of_signature(target);
                of_result = matches!(
                    row,
                    ARRAY_INVARIANCE | WRITABLE_MEMBER_INVARIANCE | OPTIONAL_MEMBER_WIDTH
                ) && !self.relates(own, expected);
                if of_result {
                    edits.extend(self.result_annotation(checked.value, expected)?);
                } else if row == SHARED_TYPE_PARAMETER_ASSIGNMENT {
                    edits.extend(self.place_annotation(node, checked)?);
                }
            } else if !is_inferred {
                edits.extend(self.value_edit(row, checked)?);
            }
        }
        helps.push(Help::Note {
            text: if of_result {
                "a function of this type may return a value that is held elsewhere, at the narrower type, and written through this one: declare the function's return type as the one expected here".to_string()
            } else {
                heritage_repair_of(diagnostic.code, row)
                    .unwrap_or(text)
                    .to_string()
            },
        });
        helps.extend(self.absorbed_note(row, node));
        helps.extend(self.returned_value(row, node)?);
        helps.extend(edits);
        Ok((helps, None))
    }

    /// The type `ty` as a note shows it (`repairs::scope::shown_type`).
    fn type_shown(&mut self, ty: TypeId) -> Option<String> {
        scope::shown_type(self.checker, &mut self.work, ty)
    }

    /// The type `ty` as an edit at `at` writes it
    /// (`repairs::scope::written_type`).
    fn type_written(&mut self, ty: TypeId, at: Node) -> Option<String> {
        scope::written_type(self.checker, &mut self.work, ty, at)
    }

    /// Whether the profile relates `source` to `target`.
    fn relates(&mut self, source: TypeId, target: TypeId) -> bool {
        self.work.charge(RELATION) && self.checker.is_type_assignable_in_profile(source, target)
    }

    /// The call signatures of the value and the type it is checked against,
    /// where both are functions.
    fn function_pair(&mut self, checked: &Checked) -> Option<(SignatureId, SignatureId)> {
        let target = self.checker.get_non_nullable_type(checked.target);
        let mut pair = [checked.source, target].into_iter().map(|ty| {
            self.checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .first()
                .copied()
        });
        Some((pair.next()??, pair.next()??))
    }

    /// The function literal, or the declaration of a body, that `value` is
    /// or names.
    fn function_literal(&mut self, value: Node) -> Option<Node> {
        let ast = self.ast;
        let is_literal = |node: Node| {
            matches!(
                node.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            )
        };
        let value = skip_parentheses(ast, value);
        if is_literal(value) {
            return Some(value);
        }
        let declaration = self.declaration_of(value)?;
        if declaration.kind(ast) == SyntaxKind::FunctionDeclaration {
            return declaration.body(ast).is_some().then_some(declaration);
        }
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
        ) || declaration.type_(ast).is_some()
            || declaration.initializer(ast).is_nil()
        {
            return None;
        }
        let made = skip_parentheses(ast, declaration.initializer(ast));
        is_literal(made).then_some(made)
    }

    /// The one declaration of the variable or function `value` names, in a
    /// source of the program.
    fn declaration_of(&mut self, value: Node) -> Option<Node> {
        let ast = self.ast;
        if value.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(value);
        if symbol.is_nil() {
            return None;
        }
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        let mut declarations = self.checker.sym(symbol).declarations.iter().copied();
        let (Some(declaration), None) = (declarations.next(), declarations.next()) else {
            return None;
        };
        let root = crate::ast::get_source_file_of_node(ast, declaration);
        (root.is_some() && self.files.is_source(root)).then_some(declaration)
    }

    /// I-800: the assignment whose value is held, of an error that names its
    /// target's type.
    fn assigned_value_note(&mut self, checked: &Checked) -> Option<Help> {
        let ast = self.ast;
        let value = skip_parentheses(ast, checked.value);
        if !is_assignment(ast, value) {
            return None;
        }
        let root = crate::ast::get_source_file_of_node(ast, value);
        let target = self.short_source(root, value.left(ast))?;
        Some(Help::Note {
            text: format!(
                "the value of the assignment is the value `{target}` holds from here on, so both types are asked of it: assign `{target}` in a statement of its own, and give this place a value of its own"
            ),
        })
    }

    /// I-807: the type parameter that the argument is inferred for, whose
    /// constraint does not take the argument's type.
    fn constraint_note(&mut self, checked: &Checked) -> Option<Help> {
        let ast = self.ast;
        let call = checked.value.parent(ast);
        if !matches!(
            call.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) || call.expression(ast) == checked.value
        {
            return None;
        }
        let position = call
            .arguments(ast)
            .iter()
            .take(COMPARED)
            .position(|argument| argument == checked.value)?;
        // (The callee's own signature, whose type parameters the call infers.)
        let callee = self.checker.get_type_at_location(call.expression(ast));
        let signatures = self
            .checker
            .get_signatures_of_type(callee, SignatureKind::CALL);
        let &[declared] = &signatures[..] else {
            return None;
        };
        let position = i32::try_from(position).ok()?;
        if position >= self.checker.get_parameter_count(declared) {
            return None;
        }
        let parameter = self.checker.get_type_at_position(declared, position);
        if !self
            .checker
            .ty(parameter)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return None;
        }
        let constraint = self.checker.get_constraint_of_type_parameter(parameter);
        if constraint.is_nil() {
            return None;
        }
        let name = self.type_shown(parameter)?;
        let constraint = self.type_shown(constraint)?;
        let own = self.type_shown(checked.source)?;
        Some(Help::Note {
            text: format!(
                "`{name}` is inferred as `{own}`, the argument's type, and its constraint `{constraint}` does not take that: pass a value declared `{constraint}`, or bound `{name}` by a type whose members are `readonly`"
            ),
        })
    }

    /// I-826: the parameter of the overload named `node` that its
    /// implementation's does not take, and the member they differ in.
    fn overload_note(&mut self, node: Node) -> Option<Help> {
        let ast = self.ast;
        let overload = if is_declared_function(ast, node) {
            node
        } else {
            node.parent(ast)
        };
        if !is_declared_function(ast, overload) {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(overload);
        if symbol.is_nil() {
            return None;
        }
        let implementation = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .take(COMPARED)
            .find(|declaration| {
                is_declared_function(ast, *declaration) && declaration.body(ast).is_some()
            })?;
        let [overload, implementation] = [overload, implementation]
            .map(|declaration| self.checker.get_signature_from_declaration(declaration));
        let shared = self
            .checker
            .get_parameter_count(overload)
            .min(self.checker.get_parameter_count(implementation))
            .min(64);
        for position in 0..shared {
            let given = self.checker.get_type_at_position(overload, position);
            let taken = self.checker.get_type_at_position(implementation, position);
            if self.relates(given, taken) {
                continue;
            }
            let name = self
                .checker
                .get_parameter_name_at_position(implementation, position);
            let given_text = self.type_shown(given)?;
            let taken_text = self.type_shown(taken)?;
            let member = self.member_apart(given, taken);
            let member = member.map_or_else(String::new, |member| {
                format!(", which differ in `{member}`")
            });
            return Some(Help::Note {
                text: format!(
                    "the parameter `{name}` is `{given_text}` in the overload and `{taken_text}` in the implementation{member}: declare one type in both"
                ),
            });
        }
        None
    }

    /// The first member of `target` that `source` lacks, or has of a type
    /// the profile does not take for it both ways.
    fn member_apart(&mut self, source: TypeId, target: TypeId) -> Option<String> {
        let properties = self.checker.get_properties_of_type(target).to_vec();
        for property in properties.into_iter().take(COMPARED) {
            let name = self.checker.sym(property).name.clone();
            let own = self.checker.get_property_of_type(source, &name);
            let apart = if own.is_nil() {
                true
            } else {
                let own = self.checker.get_type_of_symbol(own);
                let expected = self.checker.get_type_of_symbol(property);
                !self.relates(own, expected) || !self.relates(expected, own)
            };
            if apart {
                return Some(self.checker.symbol_to_string(property));
            }
        }
        None
    }

    /// The note of a value held at the type of another one beside it, in an
    /// array or a conditional of no declared type (D-924).
    fn absorbed_note(&mut self, row: &str, node: Node) -> Option<Help> {
        let ast = self.ast;
        let whole = node.parent(ast);
        if row != NOMINAL_CLASSES
            || !matches!(
                whole.kind(ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::ConditionalExpression
            )
            || !self.work.charge(RELATION)
            || self
                .checker
                .get_contextual_type(whole, crate::prelude::ContextFlags::NONE)
                .is_some()
        {
            return None;
        }
        let what = if whole.kind(ast) == SyntaxKind::ArrayLiteralExpression {
            "the array has no declared type, so TypeScript gives it the class of the values beside this one: declare its elements' type, a union of both (`(A | B)[]`)"
        } else {
            "the conditional has no declared type, so TypeScript gives it the class of its other value: declare the type of what holds it, a union of both (`A | B`)"
        };
        Some(Help::Note {
            text: what.to_string(),
        })
    }

    /// For a value that is the result of a call at `node`, or of the
    /// variable `node` names, of a function that writes no return type: the
    /// `return` whose value is not of the class TypeScript gives the result
    /// for the other ones, and the type to write (I-784). The error is at
    /// the place that first asks for the function's type, which says
    /// nothing of either.
    fn returned_value(&mut self, row: &str, node: Node) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let parent = node.parent(ast);
        let call =
            if parent.kind(ast) == SyntaxKind::VariableDeclaration && parent.name(ast) == node {
                parent.initializer(ast)
            } else {
                node
            };
        if row != NOMINAL_CLASSES
            || call.is_nil()
            || call.kind(ast) != SyntaxKind::CallExpression
            || !self.work.charge(RELATION)
        {
            return Ok(Vec::new());
        }
        let signature = self.checker.get_resolved_signature_exported(call);
        if signature.is_nil() {
            return Ok(Vec::new());
        }
        let result = self.checker.get_return_type_of_signature(signature);
        let function = self.checker.sig(signature).declaration;
        if function.is_nil() || !is_returning(ast, function) || function.type_(ast).is_some() {
            return Ok(Vec::new());
        }
        let body = function.body(ast);
        if body.is_nil() || body.kind(ast) != SyntaxKind::Block {
            return Ok(Vec::new());
        }
        let length = body.end(ast).saturating_sub(body.pos(ast));
        if !self.work.charge(u64::try_from(length).unwrap_or(u64::MAX)) {
            return Ok(Vec::new());
        }
        let mut returned = Vec::new();
        crate::ast::for_each_return_statement(ast, body, |statement| {
            let value = statement.expression(ast);
            if value.is_some() {
                returned.push(value);
            }
            false
        });
        let mut other = None;
        for value in returned {
            if !self.work.charge(RELATION) {
                return Ok(Vec::new());
            }
            let own = self.checker.get_type_at_location(value);
            if !self.relates(own, result) {
                other = Some((value, own));
                break;
            }
        }
        let Some((value, own)) = other else {
            return Ok(Vec::new());
        };
        let own = self.checker.get_widened_type_exported(own);
        let root = crate::ast::get_source_file_of_node(ast, function);
        let (Some(own), Some(result), Some(written), Some(at)) = (
            self.type_shown(own),
            self.type_shown(result),
            self.short_source(root, value),
            past_parameters(ast, root, function),
        ) else {
            return Ok(Vec::new());
        };
        let ty = format!("{result} | {own}");
        let mut helps = vec![Help::Note {
            text: format!(
                "the value is the function's `return {written}`: the function has no declared return type, so TypeScript gives it `{result}`, the class of what its other `return`s give: declare the type of both, `{ty}`"
            ),
        }];
        if scope::are_names_in_scope(self.checker, &mut self.work, function, &ty) {
            helps.extend(self.insertion(
                root,
                at,
                format!(": {ty}"),
                "declare the function's return type".to_string(),
            )?);
        }
        Ok(helps)
    }

    /// The repairs of a guard that a callback's place does not take (I-911):
    /// where the guard's type is one TypeScript takes for the parameter's
    /// and a variance row does not, that row and the intersection.
    fn guard_repairs(
        &mut self,
        node: Node,
    ) -> Result<(Vec<Help>, Option<&'static str>), CompilerFailure> {
        let ast = self.ast;
        let none = (Vec::new(), None);
        let Some(function) = self.function_literal(node) else {
            return Ok(none);
        };
        let predicate = function.type_(ast);
        if predicate.is_nil()
            || predicate.kind(ast) != SyntaxKind::TypePredicate
            || predicate.asserts_modifier(ast).is_some()
            || predicate.type_(ast).is_nil()
        {
            return Ok(none);
        }
        let name = predicate.parameter_name(ast);
        let Some(parameter) = function.parameters(ast).iter().find(|parameter| {
            let own = parameter.name(ast);
            own.kind(ast) == SyntaxKind::Identifier
                && name.kind(ast) == SyntaxKind::Identifier
                && own.text(ast) == name.text(ast)
        }) else {
            return Ok(none);
        };
        let guarded = self.checker.get_type_from_type_node(predicate.type_(ast));
        let symbol = self.checker.get_symbol_of_declaration(parameter);
        let declared = self.checker.get_type_of_symbol(symbol);
        if !self.work.charge(RELATION)
            || !self
                .checker
                .is_type_assignable_to_exported(guarded, declared)
            || self.relates(guarded, declared)
        {
            return Ok(none);
        }
        let row = self.variance_row(guarded, declared);
        let root = crate::ast::get_source_file_of_node(ast, function);
        let (Some(whole), Some(own)) = (
            self.type_shown(declared),
            self.short_source(root, predicate.type_(ast)),
        ) else {
            return Ok(none);
        };
        let whole = if self.checker.ty(declared).flags.intersects(TypeFlags::UNION)
            && whole.contains('|')
        {
            format!("({whole})")
        } else {
            whole
        };
        let mut helps = vec![Help::Note {
            text: format!(
                "the guard's type `{own}` is not one of the parameter's, `{whole}`, by row `{row}`, as the value may be written through both: write the guard's type as an intersection with the parameter's"
            ),
        }];
        let written = predicate.type_(ast);
        if scope::are_names_in_scope(self.checker, &mut self.work, written, &whole)
            && let Some(span) = self.span_of(written)?
        {
            let own =
                if is_compound(written.kind(ast)) || written.kind(ast) == SyntaxKind::UnionType {
                    format!("({own})")
                } else {
                    own
                };
            helps.push(Help::Rewrite {
                span,
                replacement: format!("{whole} & {own}"),
                label: "write the guard's type".to_string(),
            });
        }
        Ok((helps, Some(row)))
    }

    /// The variance row that keeps `source` from `target`, which TypeScript
    /// relates.
    fn variance_row(&mut self, source: TypeId, target: TypeId) -> &'static str {
        if self.checker.is_array_or_tuple_type(source) {
            return ARRAY_INVARIANCE;
        }
        let properties = self.checker.get_properties_of_type(target).to_vec();
        let lacks = properties.into_iter().take(COMPARED).any(|property| {
            let name = self.checker.sym(property).name.clone();
            self.checker.get_property_of_type(source, &name).is_nil()
        });
        if lacks {
            OPTIONAL_MEMBER_WIDTH
        } else {
            WRITABLE_MEMBER_INVARIANCE
        }
    }
}

/// Whether `node` declares a function, a method or a constructor.
fn is_declared_function(ast: &crate::ast::Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::FunctionDeclaration | SyntaxKind::MethodDeclaration | SyntaxKind::Constructor
    )
}

/// Whether `node` is a function whose body's `return`s give its result.
fn is_returning(ast: &crate::ast::Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
    )
}

/// Whether `value` is an assignment by `=`.
pub(super) fn is_assignment(ast: &crate::ast::Ast, value: Node) -> bool {
    value.kind(ast) == SyntaxKind::BinaryExpression
        && value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
}

/// The offset past the `)` of the parameters of `function` in the file
/// `root`.
fn past_parameters(ast: &crate::ast::Ast, root: Node, function: Node) -> Option<i32> {
    let close = super::parameters_close(ast, root, function)?;
    i32::try_from(close.checked_add(1)?).ok()
}
