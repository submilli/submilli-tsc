//! The hints of an assignment to a read-only member (TS2540): what makes the
//! member read-only, how the value is changed all the same, and the
//! `readonly` removed from a declaration of the program.
//!
//! - Of a value of a union type, the member may be read-only in some of its
//!   types alone (DIA-008): those are named, with the test that leaves one in
//!   which it can be written, where one tells it from them.
//! - The `length` of a `readonly` array is as its type is, and a tuple's is
//!   fixed by its type.

use submilli_front_end::compiler_error::CompilerFailure;

use super::advice::AROUND;
use super::rank::count;
use super::repairs::scope::{shown_type, written_type};
use super::{Hinter, shown_name};
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::prelude::{
    ElementFlags, ModifierFlags, Name, Node, ObjectFlags, SymbolFlags, SyntaxKind, TypeFlags,
    TypeId,
};
use crate::quoting::code;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::text_of;

/// The work of one type of a union.
const PART: u64 = 64;

/// The most types of a union, and the most members of one, that the search
/// for a test reads.
const PARTS: usize = 32;

/// The most types of a union that a sentence names.
const NAMED: usize = 3;

/// The types of a union by whether a member may be written in each.
struct Parts {
    writable: Vec<TypeId>,
    read_only: Vec<TypeId>,
}

impl Hinter<'_, '_, '_, '_> {
    /// What makes the member `node` read-only.
    pub(super) fn read_only(&mut self, node: Node) -> Result<Option<String>, CompilerFailure> {
        let ast = self.ast;
        let name = text_of(node.text(ast));
        let receiver = self.receiver_of(node);
        if let Some((object, ty)) = receiver {
            if let Some(text) = self.read_only_in_some(object, ty, node) {
                return Ok(Some(text));
            }
            if name == "length"
                && let Some(text) = self.fixed_length(object, ty)
            {
                return Ok(Some(text));
            }
        }
        let by_type = format!(
            "the value is read by a type that makes each member read-only, as `Readonly<T>` does: build a new value with the change, `{{ ...value, {name}: next }}`, or declare it by `T` itself"
        );
        let Some((_, declaration)) = self.declared_at(node) else {
            // (A member of a mapped type has no declaration of its own.)
            let is_member = node.kind(ast) == SyntaxKind::Identifier
                && self.checker.get_symbol_at_location(node, true).is_some();
            return Ok(is_member.then_some(by_type));
        };
        if self.caller_file(declaration).is_none() {
            return Ok(Some(format!(
                "the runtime gives `{name}` its value: build a new value in place of writing to it"
            )));
        }
        let is_static = crate::ast::has_syntactic_modifier(ast, declaration, ModifierFlags::STATIC);
        Ok(match declaration.kind(ast) {
            SyntaxKind::GetAccessor => {
                let owner = self.owner_of(declaration);
                Some(format!(
                    "`{name}` has a getter alone: add a setter to {owner}, `set {name}(value: T) {{ … }}`, or change the field it reads"
                ))
            }
            SyntaxKind::EnumMember => Some(
                "the members of an enum are fixed: hold the value that changes in a variable"
                    .to_string(),
            ),
            SyntaxKind::PropertyDeclaration if is_static => Some(format!(
                "a `static readonly` field is written where it is declared alone: remove `readonly` from the declaration of `{name}` if it changes"
            )),
            SyntaxKind::PropertyDeclaration | SyntaxKind::Parameter => Some(format!(
                "a `readonly` field is assigned in the constructor of its own class alone: remove `readonly` from the declaration of `{name}` if it changes later"
            )),
            SyntaxKind::VariableDeclaration | SyntaxKind::FunctionDeclaration => Some(format!(
                "a module's exports are read-only to the modules that import it: export a function from it that changes `{name}`, and call that"
            )),
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                Some(format!(
                    "`as const` makes each member read-only: build a new value with the change, `{{ ...value, {name}: next }}`, or declare the value by a type of its own in place of `as const`"
                ))
            }
            SyntaxKind::PropertySignature
                if !crate::ast::has_syntactic_modifier(
                    ast,
                    declaration,
                    ModifierFlags::READONLY,
                ) =>
            {
                Some(by_type)
            }
            _ => None,
        })
    }

    /// The object of the access whose member `node` names, and its type
    /// without `null` and `undefined`.
    fn receiver_of(&mut self, node: Node) -> Option<(Node, TypeId)> {
        let ast = self.ast;
        let access = node.parent(ast);
        let reads = match access.kind(ast) {
            SyntaxKind::PropertyAccessExpression => access.name(ast) == node,
            SyntaxKind::ElementAccessExpression => access.argument_expression(ast) == node,
            _ => false,
        };
        if !reads {
            return None;
        }
        let object = access.expression(ast);
        self.checker.begin_query();
        let ty = self.recorded_type(object)?;
        Some((object, self.checker.get_non_nullable_type(ty)))
    }

    /// What declares the getter `getter`, as a sentence names it.
    fn owner_of(&self, getter: Node) -> String {
        let ast = self.ast;
        let owner = getter.parent(ast);
        match owner.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => "the object".to_string(),
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::ClassExpression
                if owner.name(ast).is_some() =>
            {
                code(text_of(owner.name(ast).text(ast)))
            }
            SyntaxKind::TypeLiteral => "the type".to_string(),
            _ => "the class".to_string(),
        }
    }

    /// Why the `length` of `object`, of the type `ty`, cannot be written,
    /// where that is an array's or a tuple's.
    pub(super) fn fixed_length(&mut self, object: Node, ty: TypeId) -> Option<String> {
        // (Of a tuple of a rest element, it is the array's alone.)
        let is_tuple = self.checker.is_tuple_type(ty)
            && !self
                .checker
                .target_tuple_type(ty)
                .combined_flags
                .intersects(ElementFlags::VARIABLE);
        if !is_tuple && !self.checker.is_readonly_array_type(ty) && !self.checker.is_tuple_type(ty)
        {
            return None;
        }
        let written = shown_type(self.checker, &mut self.work, ty).map(code);
        let root = crate::ast::get_source_file_of_node(self.ast, object);
        let object = self
            .short_source(root, object)
            .unwrap_or_else(|| "value".to_string());
        let written = written.unwrap_or_else(|| format!("the type of `{object}`"));
        Some(if is_tuple {
            format!(
                "{written} fixes the length of the tuple: take the elements to keep as an array, `{object}.slice(0, n)`, or declare it as an array, `T[]`"
            )
        } else {
            format!(
                "{written} is `readonly`, and its `length` with it: take the elements to keep as a new array, `{object}.slice(0, n)`, or declare it without `readonly`"
            )
        })
    }

    /// Of `object`, a value of the union type `union`, the types that have the
    /// member `node` read-only, and the test that leaves another one.
    fn read_only_in_some(&mut self, object: Node, union: TypeId, node: Node) -> Option<String> {
        let ast = self.ast;
        let member = ast.names.find(node.text(ast))?;
        let parts = self.parts_by_writing(union, &member)?;
        let name = text_of(node.text(ast));
        let root = crate::ast::get_source_file_of_node(ast, object);
        let Some(&first) = parts.writable.first() else {
            // (One declaration that each shares says it better.)
            if self.declared_at(node).is_some() {
                return None;
            }
            let is_callers = parts.read_only.iter().any(|&part| {
                self.declaration_in(part, &member)
                    .is_some_and(|declaration| self.caller_file(declaration).is_some())
            });
            if !is_callers {
                return Some(format!(
                    "the runtime gives `{name}` its value: build a new value in place of writing to it"
                ));
            }
            return Some(format!(
                "`{name}` is read-only in each type of the union, so no test makes it writable: build a new value with the change, or remove `readonly` from each declaration (of a getter alone, add its setter)"
            ));
        };
        let (value, held) = self.tested_name(root, object);
        let found =
            parts.writable.iter().copied().take(NAMED).find_map(|part| {
                Some((part, self.test_for(part, &parts.read_only, &value, object)?))
            });
        let read_only = self.named_types(&parts.read_only);
        let into = found.as_ref().map_or(first, |(part, _)| *part);
        let into = self.named_type(into);
        let Some((_, test)) = found else {
            let mut is_sliced = name == "length";
            for &part in parts.writable.iter().chain(&parts.read_only) {
                is_sliced = is_sliced && self.checker.is_array_or_tuple_type(part);
            }
            let repair = if is_sliced {
                format!("take the elements to keep as a new array, `{value}.slice(0, n)`")
            } else {
                format!("build a new value with the change, `{{ ...{value}, {name}: next }}`")
            };
            return Some(format!(
                "`{name}` is read-only in {read_only} and can be written in {into}, and no test of their members tells the two apart: {repair}, or declare the value by the one type"
            ));
        };
        Some(format!(
            "`{name}` is read-only in {read_only} and can be written in {into}: {held}narrow `{value}` to that one before the write, `if ({test}) {{ … }}`"
        ))
    }

    /// The types of `union` by whether the member `name` can be written; `None`
    /// where it is no union, or in none of them read-only.
    fn parts_by_writing(&mut self, union: TypeId, name: &Name) -> Option<Parts> {
        let data = self.checker.ty(union);
        if !data.flags.intersects(TypeFlags::UNION) || data.types().len() > PARTS {
            return None;
        }
        let types = data.types().to_vec();
        if !self.facts.charge_each(types.len(), PART) {
            return None;
        }
        let mut parts = Parts {
            writable: Vec::new(),
            read_only: Vec::new(),
        };
        for part in types {
            let apparent = self.checker.get_apparent_type(part);
            let property = self.checker.get_property_of_type(apparent, name);
            if property.is_nil() {
                return None;
            }
            if self.checker.is_readonly_symbol_exported(property) {
                parts.read_only.push(part);
            } else {
                parts.writable.push(part);
            }
        }
        (!parts.read_only.is_empty()).then_some(parts)
    }

    /// The declaration of the member `name` of `ty`.
    fn declaration_in(&mut self, ty: TypeId, name: &Name) -> Option<Node> {
        let apparent = self.checker.get_apparent_type(ty);
        let property = self.checker.get_property_of_type(apparent, name);
        if property.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(property).value_declaration;
        declaration.is_some().then_some(declaration)
    }

    /// `types` as a sentence names them, the first three.
    fn named_types(&mut self, types: &[TypeId]) -> String {
        let named: Vec<String> = types
            .iter()
            .take(NAMED)
            .map(|&ty| self.named_type(ty))
            .collect();
        let listed = named.join(", ");
        match types.len().saturating_sub(named.len()) {
            0 => listed,
            more => format!("{listed} and {more} more"),
        }
    }

    /// `ty` as a sentence names it: as it is written, where that is short.
    pub(super) fn named_type(&mut self, ty: TypeId) -> String {
        shown_type(self.checker, &mut self.work, ty)
            .map_or_else(|| "a type of many members".to_string(), code)
    }

    /// The name a test of `object` narrows, and how it is held first where
    /// none does.
    fn tested_name(&mut self, root: Node, object: Node) -> (String, String) {
        let is_path = self.is_narrowable(object);
        match self.short_source(root, skip_parentheses(self.ast, object)) {
            Some(source) if is_path => (source, String::new()),
            Some(source) => (
                "value".to_string(),
                format!("hold it first, `const value = {source};`, and "),
            ),
            None => (
                "value".to_string(),
                "hold it in a `const value` first, and ".to_string(),
            ),
        }
    }

    /// Whether a test narrows the expression `node`: a variable, `this` or a
    /// path of properties, a `!` within it or not, whose narrowing no row refuses.
    pub(super) fn is_narrowable(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let read = skip_parentheses(ast, node);
        let mut at = read;
        for _ in 0..AROUND {
            self.work.spend(1);
            match at.kind(ast) {
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword => {
                    return !self
                        .checker
                        .refused_narrowings
                        .get(&read)
                        .is_some_and(|cause| cause.refuses_every_test());
                }
                SyntaxKind::PropertyAccessExpression => {
                    at = skip_parentheses(ast, at.expression(ast));
                }
                // (Of a `!` around it all, what is declared and what a row
                // refuses are its operand's.)
                SyntaxKind::NonNullExpression if at != read => {
                    at = skip_parentheses(ast, at.expression(ast));
                }
                _ => return false,
            }
        }
        false
    }

    /// A test of `value` that is true of `part` and of none of `others`: that
    /// it is of the class, that a member has the literal that `part` alone
    /// gives it, or that it has a member that `part` alone declares.
    fn test_for(
        &mut self,
        part: TypeId,
        others: &[TypeId],
        value: &str,
        at: Node,
    ) -> Option<String> {
        if let Some(class) = self.class_name_of(part, at)
            && !others
                .iter()
                .any(|&other| self.checker.is_type_derived_from(other, part))
        {
            return Some(format!("{value} instanceof {class}"));
        }
        // (A `readonly` array is the array that it was made as.)
        let mut arrays = Vec::with_capacity(others.len());
        for &ty in others {
            arrays.push(self.checker.is_array_or_tuple_type(ty));
        }
        let of_array = self.checker.is_array_or_tuple_type(part);
        if of_array && arrays.iter().all(|is_array| !is_array) {
            return Some(format!("Array.isArray({value})"));
        }
        if of_array || arrays.contains(&true) {
            return None;
        }
        let objects = std::iter::once(part)
            .chain(others.iter().copied())
            .all(|ty| self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT));
        if !objects {
            return None;
        }
        let members = self.checker.get_properties_of_type(part);
        let members: Vec<_> = members.iter().copied().take(PARTS).collect();
        if !self
            .facts
            .charge_each(members.len().saturating_mul(others.len()), PART)
        {
            return None;
        }
        let mut own = None;
        for member in members {
            let data = self.checker.sym(member);
            let (name, is_optional) = (data.name, data.flags.intersects(SymbolFlags::OPTIONAL));
            // (A name the checker makes, a symbol's or a private one's.)
            if is_optional || name.is_internal() {
                continue;
            }
            let shown = shown_name(&text_of(self.ast.names.text(&name)));
            let given = self.checker.get_type_of_symbol(member);
            let is_literal = self.checker.ty(given).flags.intersects(TypeFlags::UNIT);
            let theirs: Vec<TypeId> = others
                .iter()
                .map(|&other| self.checker.get_type_of_property_of_type(other, &name))
                .filter(|ty| !ty.is_nil())
                .collect();
            if theirs.is_empty() {
                // (A `ReadonlyMap` is a `Map` at run time, with its members.)
                let is_callers = self
                    .declaration_in(part, &name)
                    .is_some_and(|declaration| self.caller_file(declaration).is_some());
                if is_callers {
                    own = own.or(Some(shown));
                }
                continue;
            }
            if is_literal
                && theirs.len() == others.len()
                && theirs.iter().all(|&ty| self.is_other_literal(given, ty))
            {
                let Some(literal) = written_type(self.checker, &mut self.work, given, at) else {
                    continue;
                };
                let read = if shown.starts_with('"') {
                    format!("[{shown}]")
                } else {
                    format!(".{shown}")
                };
                return Some(format!("{value}{read} === {literal}"));
            }
        }
        own.map(|name| {
            let key = if name.starts_with('"') {
                name
            } else {
                format!("\"{name}\"")
            };
            format!("{key} in {value}")
        })
    }

    /// Whether `ty` is of literals alone, `literal` none of them.
    fn is_other_literal(&mut self, literal: TypeId, ty: TypeId) -> bool {
        let data = self.checker.ty(ty);
        let is_literals = if data.flags.intersects(TypeFlags::UNION) {
            let types = data.types().to_vec();
            self.work.spend(count(types.len()));
            types
                .into_iter()
                .all(|ty| self.checker.ty(ty).flags.intersects(TypeFlags::UNIT))
        } else {
            data.flags.intersects(TypeFlags::UNIT)
        };
        is_literals && !self.fits(literal, ty)
    }

    /// The name of the class whose instance `ty` is, where it names that class
    /// at `at`.
    pub(super) fn class_name_of(&mut self, ty: TypeId, at: Node) -> Option<String> {
        let data = self.checker.ty(ty);
        let symbol = data.symbol;
        // (The type of the class itself is of its symbol too.)
        if symbol.is_nil()
            || data.object_flags.intersects(ObjectFlags::ANONYMOUS)
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
            || self.nameless_class(symbol)
        {
            return None;
        }
        let name = text_of(self.ast.names.text(&self.checker.sym(symbol).name));
        let mut named =
            self.checker
                .resolve_name(at, &name, SymbolFlags::VALUE, None, false, false);
        if named.is_some() && self.checker.sym(named).flags.intersects(SymbolFlags::ALIAS) {
            named = self.checker.resolve_alias(named);
        }
        // (An exported class's name finds its local symbol.)
        let named = if named.is_some() {
            self.checker
                .get_export_symbol_of_value_symbol_if_exported(named)
        } else {
            named
        };
        (named == symbol).then_some(name)
    }

    /// TS2540: the declaration of the member `node` without its `readonly`.
    pub(super) fn made_writable(&mut self, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some((_, declaration)) = self.declared_at(node) else {
            return Ok(None);
        };
        let Some(root) = self.caller_file(declaration) else {
            return Ok(None);
        };
        let modifiers = declaration.modifiers(ast);
        let modifiers: Vec<Node> = modifiers.nodes(ast).iter().take(AROUND).collect();
        // (A parameter of the constructor is a field by its modifier.)
        if declaration.kind(ast) == SyntaxKind::Parameter && modifiers.len() < 2 {
            return Ok(None);
        }
        let Some(readonly) = modifiers
            .into_iter()
            .find(|modifier| modifier.kind(ast) == SyntaxKind::ReadonlyKeyword)
        else {
            return Ok(None);
        };
        let start = get_token_pos_of_node(ast, readonly, root, false);
        let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(readonly.end(ast)))
        else {
            return Ok(None);
        };
        // (The blanks after it, and no comment.)
        let text = self.text(root);
        let after = text.get(end..).unwrap_or("");
        let end = end.saturating_add(
            after
                .len()
                .saturating_sub(after.trim_start_matches([' ', '\t']).len()),
        );
        self.rewritten(
            root,
            start,
            end,
            String::new(),
            "remove `readonly` from its declaration".to_string(),
        )
    }
}
