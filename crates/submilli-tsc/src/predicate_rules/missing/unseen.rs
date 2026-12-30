//! What an object of a package's caller runs that no call names (PRF-301, D-1739): the getter or the
//! setter of a member that a type, or a class which the package gives out, declares as one, and
//! what makes a text, a number or JSON of a value whose type declares how. Of a script, every such
//! function is in the program (`search`).
//!
//! What it does not own: a member that is declared as data, which is read as such whatever object
//! of the caller's has it.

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

use rustc_hash::FxHashSet;

use super::bounds::method_of;
use super::parts::{is_given_out, part_named};
use crate::ast::{
    has_syntactic_modifier, is_access_expression, is_assignment_target, is_class_like,
    skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, write_of};
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The types within one another that JSON is made of, which are asked of: past them, one may
/// declare how.
const WRITTEN: usize = 256;

/// What makes a text or a number of an object.
const TO_PRIMITIVE: &[&str] = &["toString", "valueOf"];

/// What makes JSON of one.
const TO_JSON: &[&str] = &["toJSON"];

impl Rules<'_, '_, '_> {
    /// Whether `node` may run a function of an object that the caller of the package gives, which no
    /// call names.
    pub(super) fn runs_unseen(&mut self, node: Node) -> bool {
        if self.is_script {
            return false;
        }
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.runs_accessor(node)
            }
            SyntaxKind::BindingElement => self.takes_by_getter(node),
            SyntaxKind::SpreadAssignment => {
                let from = node.expression(ast);
                self.type_of(from).is_some_and(|ty| self.has_own_getter(ty))
            }
            SyntaxKind::TemplateSpan => self.is_made_by_its_own(node.expression(ast), TO_PRIMITIVE),
            SyntaxKind::PrefixUnaryExpression => {
                let is_number = matches!(
                    node.operator(ast),
                    SyntaxKind::MinusToken | SyntaxKind::PlusToken | SyntaxKind::TildeToken
                );
                is_number && self.is_made_by_its_own(node.operand(ast), TO_PRIMITIVE)
            }
            SyntaxKind::BinaryExpression => {
                // (The others compare what the objects are, or give one of them.)
                let keeps = matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandEqualsToken
                        | SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarEqualsToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::CommaToken
                        | SyntaxKind::EqualsEqualsEqualsToken
                        | SyntaxKind::EqualsToken
                        | SyntaxKind::ExclamationEqualsEqualsToken
                        | SyntaxKind::InKeyword
                        | SyntaxKind::InstanceOfKeyword
                        | SyntaxKind::QuestionQuestionEqualsToken
                        | SyntaxKind::QuestionQuestionToken
                );
                !keeps
                    && [node.left(ast), node.right(ast)]
                        .into_iter()
                        .any(|operand| self.is_made_by_its_own(operand, TO_PRIMITIVE))
            }
            SyntaxKind::CallExpression => self.converts_its_own(node),
            _ => false,
        }
    }

    /// Whether the call `call`, of a function of the prelude's, makes a text, a number or JSON of a
    /// value whose type declares how, or runs the `next` of an iterator that the caller made.
    fn converts_its_own(&mut self, call: Node) -> bool {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) == SyntaxKind::Identifier {
            let is_one = matches!(callee.text(ast), "Number" | "String") && self.is_global(callee);
            return is_one
                && call
                    .arguments(ast)
                    .iter()
                    .any(|value| self.is_made_by_its_own(value, TO_PRIMITIVE));
        }
        let Some(method) = method_of(ast, call).filter(|_| self.is_builtin_member(callee)) else {
            return false;
        };
        let of = callee.expression(ast);
        match method {
            "stringify" if self.is_global(skip_parentheses(ast, of)) => call
                .arguments(ast)
                .first()
                .is_some_and(|value| self.is_made_by_its_own(value, TO_JSON)),
            // (What lists or copies the members of an object reads each.)
            "assign" | "entries" | "values" if self.is_global(skip_parentheses(ast, of)) => {
                let is_assign = method == "assign";
                let is_set = is_assign
                    && call
                        .arguments(ast)
                        .first()
                        .is_some_and(|into| self.has_setter_of_others(into));
                is_set
                    || call
                        .arguments(ast)
                        .iter()
                        .any(|from| self.type_of(from).is_some_and(|ty| self.has_own_getter(ty)))
            }
            "join" | "toString" => self.is_made_by_its_own(of, TO_PRIMITIVE),
            // (By no order of its own, by the texts of the elements.)
            "sort" | "toSorted" if call.arguments(ast).is_empty() => {
                self.is_made_by_its_own(of, TO_PRIMITIVE)
            }
            "next" => !self.is_iterator_made_there(of),
            _ => false,
        }
    }

    /// Whether the iterator `of` is what a method of the prelude's gives (`xs.values()`), itself or by
    /// a `const`.
    fn is_iterator_made_there(&mut self, of: Node) -> bool {
        let ast = self.ast;
        let mut made = past_casts(ast, of);
        if let Some(symbol) = self.symbol_named(made) {
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            made = past_casts(ast, value);
        }
        made.kind(ast) == SyntaxKind::CallExpression && {
            let callee = skip_parentheses(ast, made.expression(ast));
            self.is_builtin_member(callee)
        }
    }

    /// Whether the access `node` runs an accessor that the caller may have written.
    fn runs_accessor(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let Some(declaration) = self.declared_by(node) else {
            return false;
        };
        let is_plain_write = is_assignment_target(ast, node)
            && write_of(ast, node).is_none_or(|write| {
                write.kind(ast) != SyntaxKind::BinaryExpression
                    || write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            });
        // (A write by an operator reads it too.)
        let is_run = match declaration.kind(ast) {
            SyntaxKind::GetAccessor => !is_plain_write || self.has_setter(node),
            SyntaxKind::SetAccessor => is_assignment_target(ast, node),
            _ => false,
        };
        is_run && self.is_of_others(declaration)
    }

    /// Whether the member that the access `node` is of has a setter.
    fn has_setter(&self, node: Node) -> bool {
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol);
        member.is_some_and(|member| {
            self.checker
                .sym(member)
                .declarations
                .iter()
                .any(|declaration| declaration.kind(self.ast) == SyntaxKind::SetAccessor)
        })
    }

    /// Whether the part `part` of an object's pattern is what an accessor gives that the caller may
    /// have written.
    fn takes_by_getter(&mut self, part: Node) -> bool {
        let ast = self.ast;
        let pattern = part.parent(ast);
        let given = pattern.parent(ast);
        if pattern.kind(ast) != SyntaxKind::ObjectBindingPattern {
            return false;
        }
        let from = (given.kind(ast) == SyntaxKind::VariableDeclaration)
            .then(|| given.initializer(ast))
            .filter(|from| from.is_some());
        // (Of one within another, of a loop's or of a parameter's, the pattern's own type.)
        let ty = match from {
            Some(from) => self.type_of(from),
            None => self.type_taken(given).or_else(|| self.type_of(pattern)),
        };
        let Some(ty) = ty else {
            return true;
        };
        match part_named(ast, part) {
            Some((name, _)) => self.is_read_by_getter(ty, name),
            None => self.has_own_getter(ty),
        }
    }

    /// Whether the type of `into` declares a setter that the caller may have written.
    fn has_setter_of_others(&mut self, into: Node) -> bool {
        let ast = self.ast;
        let Some(ty) = self.type_of(into) else {
            return true;
        };
        self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
            let members = self.checker.get_properties_of_type(part).to_vec();
            members.into_iter().any(|member| {
                let declarations = self.checker.sym(member).declarations.clone();
                declarations.iter().any(|&declaration| {
                    declaration.kind(ast) == SyntaxKind::SetAccessor
                        && self.is_of_others(declaration)
                })
            })
        })
    }

    fn is_read_by_getter(&mut self, ty: TypeId, name: crate::prelude::Name) -> bool {
        self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
            let member = self.checker.get_property_of_type(part, &name);
            member != SymbolId::NIL && {
                let declaration = self.checker.sym(member).value_declaration;
                declaration.is_some()
                    && declaration.kind(self.ast) == SyntaxKind::GetAccessor
                    && self.is_of_others(declaration)
            }
        })
    }

    /// Whether a copy of an object of the type `ty` runs an accessor that the caller may have written.
    fn has_own_getter(&mut self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
            self.checker
                .get_properties_of_type(part)
                .to_vec()
                .into_iter()
                .any(|member| {
                    let declaration = self.checker.sym(member).value_declaration;
                    declaration.is_some()
                        && declaration.kind(self.ast) == SyntaxKind::GetAccessor
                        // (That of a class is no member of the object itself.)
                        && !is_class_like(self.ast, declaration.parent(self.ast))
                        && self.is_of_others(declaration)
                })
        })
    }

    /// Whether the caller of the package may write a function for the member that `declaration`
    /// declares: of a type, or of a class that it extends.
    fn is_of_others(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        let holder = declaration.parent(ast);
        !self.checker.is_prelude_declaration(declaration)
            && !(is_class_like(ast, holder)
                && (!is_given_out(ast, holder)
                    || has_syntactic_modifier(
                        ast,
                        declaration,
                        ModifierFlags::PRIVATE.union(ModifierFlags::STATIC),
                    )
                    || declaration.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier))
    }

    /// Whether the type of `value`, or of what it holds that is written too, declares one of `names`,
    /// or a member of a computed name, that the caller may have written.
    fn is_made_by_its_own(&mut self, value: Node, names: &[&str]) -> bool {
        let ast = self.ast;
        let Some(ty) = self.type_of(value) else {
            return true;
        };
        let is_json = names == TO_JSON;
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        let mut left = vec![ty];
        while let Some(ty) = left.pop() {
            for part in self.parts_of(ty, TypeFlags::UNION | TypeFlags::INTERSECTION) {
                if self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE) || !met.insert(part)
                {
                    continue;
                }
                if met.len() > WRITTEN || !self.pay(1) {
                    return true;
                }
                if let Some((_, of_all)) = self.elements_of(part) {
                    left.push(of_all);
                    continue;
                }
                for member in self.checker.get_properties_of_type(part).to_vec() {
                    let declaration = self.checker.sym(member).value_declaration;
                    if declaration.is_nil() || self.checker.is_prelude_declaration(declaration) {
                        continue;
                    }
                    let name = declaration.name(ast);
                    let is_one = name.is_some()
                        && match name.kind(ast) {
                            SyntaxKind::Identifier | SyntaxKind::StringLiteral => {
                                names.contains(&name.text(ast))
                                    || is_json && declaration.kind(ast) == SyntaxKind::GetAccessor
                            }
                            SyntaxKind::ComputedPropertyName => {
                                let key = skip_parentheses(ast, name.expression(ast));
                                !is_json && is_access_expression(ast, key)
                            }
                            _ => false,
                        };
                    if is_one && self.is_of_others(declaration) {
                        return true;
                    }
                    if is_json {
                        left.push(self.checker.get_type_of_symbol(member));
                    }
                }
            }
        }
        false
    }
}
