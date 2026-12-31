//! The hints of TS2322 at a place whose type no declaration of the program
//! writes, so that it cannot be declared to take the value (DIA-008):
//!
//! - the `length` of a tuple, whose type fixes it;
//! - the right side of `in`, which is an object.

use super::Hinter;
use crate::ast::skip_parentheses;
use crate::prelude::{Node, SignatureKind, SyntaxKind, TypeFlags, TypeId};
use crate::quoting::code;

/// The most types of a union whose `typeof` is asked.
const PARTS: usize = 32;

impl Hinter<'_, '_, '_, '_> {
    /// Why the place of the error at `node` takes only the type it has, and
    /// what to write.
    pub(super) fn fixed_place(&mut self, node: Node) -> Option<String> {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::PropertyAccessExpression
            && node.name(ast).text(ast) == "length"
            && crate::ast::is_assignment_target(ast, node)
        {
            let object = node.expression(ast);
            let ty = self.recorded_type(object)?;
            let ty = self.checker.get_non_nullable_type(ty);
            return self.fixed_length(object, ty);
        }
        // (The error of a value in parentheses is at the value.)
        let mut value = node;
        while value.parent(ast).is_some()
            && value.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression
        {
            self.work.spend(1);
            value = value.parent(ast);
        }
        let test = value.parent(ast);
        if test.is_nil()
            || test.kind(ast) != SyntaxKind::BinaryExpression
            || test.operator_token(ast).kind(ast) != SyntaxKind::InKeyword
            || test.right(ast) != value
        {
            return None;
        }
        let ty = self.recorded_type(node)?;
        Some(self.no_keys(node, ty))
    }

    /// Why `in` finds no key in the value `node` of the type `ty`.
    fn no_keys(&mut self, node: Node, ty: TypeId) -> String {
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, node);
        let is_path = self.is_narrowable(node);
        let value = self
            .short_source(root, skip_parentheses(ast, node))
            .filter(|_| is_path)
            .unwrap_or_else(|| "value".to_string());
        // (`T` without `null` is an intersection.)
        let is_parameter = self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER);
        if is_parameter {
            let bound = self.checker.get_constraint_of_type_parameter(ty);
            if bound.is_nil() {
                return "`in` looks for a key of an object, and the caller may choose another type: give the type parameter a bound, `T extends object`".to_string();
            }
            return self.no_keys_of(&value, bound);
        }
        self.no_keys_of(&value, ty)
    }

    /// [`Self::no_keys`] of the value `value` of a type that is no parameter.
    fn no_keys_of(&mut self, value: &str, ty: TypeId) -> String {
        let present = self.checker.get_non_nullable_type(ty);
        // (What the caller may choose is what its bound takes.)
        let mut parts = Vec::new();
        for part in self.parts_of(present) {
            let flags = self.checker.ty(part).flags;
            if flags.intersects(TypeFlags::INSTANTIABLE | TypeFlags::INTERSECTION) {
                let bound = self.checker.get_base_constraint_of_type(part);
                if bound.is_nil() {
                    parts.push(self.checker.unknown_type);
                } else {
                    parts.extend(self.parts_of(bound));
                }
            } else {
                parts.push(part);
            }
        }
        if parts
            .iter()
            .all(|&part| self.has_kind(part, TypeFlags::STRING_LIKE))
        {
            return format!(
                "`in` looks for a key of an object, and a text has none: for a part of the text, write `{value}.includes(part)`"
            );
        }
        // What `typeof` gives of the objects among them: a class is a function.
        let (mut functions, mut others) = (false, false);
        for &part in parts.iter().take(PARTS) {
            if self.has_kind(part, TypeFlags::PRIMITIVE) {
                continue;
            }
            let mut is_function = false;
            for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                is_function |= !self.checker.get_signatures_of_type(part, kind).is_empty();
            }
            functions |= is_function;
            others |= !is_function;
        }
        if functions || others {
            let has_null = self.checker.maybe_type_of_kind(
                ty,
                TypeFlags::NULL | TypeFlags::INSTANTIABLE | TypeFlags::UNKNOWN,
            );
            let object = if has_null {
                format!("typeof {value} === \"object\" && {value} !== null")
            } else {
                format!("typeof {value} === \"object\"")
            };
            let function = format!("typeof {value} === \"function\"");
            let test = match (functions, others) {
                (true, true) if has_null => format!("({object}) || {function}"),
                (true, true) => format!("{object} || {function}"),
                (true, false) => function,
                _ => object,
            };
            return format!(
                "`in` looks for a key of an object, and {value_code} may be none: test that first, `if ({test}) {{ … }}`",
                value_code = code(value)
            );
        }
        format!(
            "`in` looks for a key of an object, and this value is none: test what it is with `typeof {value}`"
        )
    }

    /// The types of the union `ty`, the first [`PARTS`]; `ty` itself where it is
    /// none.
    fn parts_of(&mut self, ty: TypeId) -> Vec<TypeId> {
        let data = self.checker.ty(ty);
        if data.flags.intersects(TypeFlags::UNION) {
            data.types().iter().copied().take(PARTS).collect()
        } else {
            vec![ty]
        }
    }

    /// Whether `ty` is of one of `kinds`, or an intersection of one with
    /// another type (`keyof T & string`).
    fn has_kind(&self, ty: TypeId, kinds: TypeFlags) -> bool {
        let data = self.checker.ty(ty);
        if data.flags.intersects(TypeFlags::INTERSECTION) {
            data.types()
                .iter()
                .take(PARTS)
                .any(|&part| self.checker.ty(part).flags.intersects(kinds))
        } else {
            data.flags.intersects(kinds)
        }
    }
}
