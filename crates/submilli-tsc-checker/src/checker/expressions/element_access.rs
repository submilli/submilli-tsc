//! Qualified names and element access, with numeric `for..in` variables.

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

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:8320 checkQualifiedName
    pub fn check_qualified_name(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let left = node.left(self.ast);
        let left_type;
        if is_part_of_type_query(self.ast, node) && is_this_identifier(self.ast, left) {
            let this_type = self.check_this_expression(left);
            left_type = self.check_non_null_type(this_type, left);
        } else {
            left_type = self.check_non_null_expression(left);
        }
        self.check_property_access_expression_or_qualified_name(
            node,
            left,
            left_type,
            node.right(self.ast),
            check_mode,
            false,
        )
    }

    // Go: checker/checker.go:8331 checkIndexedAccess
    pub fn check_indexed_access(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        if node.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN) {
            return self.check_element_access_chain(node, check_mode);
        }
        let expr_type = self.check_non_null_expression(node.expression(self.ast));
        self.check_element_access_expression(node, expr_type, check_mode)
    }

    // Go: checker/checker.go:8338 checkElementAccessChain
    pub fn check_element_access_chain(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let expr_type = self.check_expression(node.expression(self.ast));
        let non_optional_type =
            self.get_optional_expression_type(expr_type, node.expression(self.ast));
        let non_null_type = self.check_non_null_type(non_optional_type, node.expression(self.ast));
        let access_type = self.check_element_access_expression(node, non_null_type, check_mode);
        self.propagate_optional_type_marker(access_type, node, non_optional_type != expr_type)
    }

    // Go: checker/checker.go:8344 checkElementAccessExpression
    pub fn check_element_access_expression(
        &mut self,
        node: Node,
        expr_type: TypeId,
        check_mode: CheckMode,
    ) -> TypeId {
        let mut object_type = expr_type;
        if get_assignment_target_kind(self.ast, node) != AssignmentKind::NONE
            || self.is_method_access_for_call(node)
        {
            object_type = self.get_widened_type(object_type);
        }
        let index_expression = node.argument_expression(self.ast);
        let index_type = self.check_expression(index_expression);
        if self.is_error_type(object_type) || object_type == self.silent_never_type {
            return object_type;
        }
        if self.is_const_enum_object_type(object_type)
            && !is_string_literal_like(self.ast, index_expression)
        {
            self.error(
                index_expression,
                diag::A_const_enum_member_can_only_be_accessed_using_a_string_literal,
                args![],
            );
            return self.error_type;
        }
        let mut effective_index_type = index_type;
        if self.is_for_in_variable_for_numeric_property_names(index_expression) {
            effective_index_type = self.number_type;
        }
        let assignment_target_kind = get_assignment_target_kind(self.ast, node);
        let access_flags;
        if assignment_target_kind == AssignmentKind::NONE {
            access_flags = AccessFlags::EXPRESSION_POSITION;
        } else {
            let mut flags = AccessFlags::WRITING;
            if assignment_target_kind == AssignmentKind::COMPOUND {
                flags |= AccessFlags::EXPRESSION_POSITION;
            }
            if self.is_generic_object_type(object_type) && !self.is_this_type_parameter(object_type)
            {
                flags |= AccessFlags::NO_INDEX_SIGNATURES;
            }
            access_flags = flags;
        }
        let indexed = self.get_indexed_access_type_or_undefined(
            object_type,
            effective_index_type,
            access_flags,
            node,
            None,
        );
        let indexed_access_type = if indexed.is_some() {
            indexed
        } else {
            self.error_type
        };
        let resolved_symbol = self.get_resolved_symbol_or_nil(node);
        let flow_type = self.get_flow_type_of_access_expression(
            node,
            resolved_symbol,
            indexed_access_type,
            index_expression,
            check_mode,
        );
        self.check_indexed_access_index_type(flow_type, node)
    }

    // Return true if given node is an expression consisting of an identifier (possibly parenthesized)
    // that references a for-in variable for an object with numeric property names.
    // Go: checker/checker.go:8377 isForInVariableForNumericPropertyNames
    pub fn is_for_in_variable_for_numeric_property_names(&mut self, expr: Node) -> bool {
        let e = skip_parentheses(self.ast, expr);
        if is_identifier(self.ast, e) {
            let symbol = self.get_resolved_symbol(e);
            if self.sym(symbol).flags.intersects(SymbolFlags::VARIABLE) {
                let mut child = expr;
                let mut node = expr.parent(self.ast);
                while node.is_some() {
                    if is_for_in_statement(self.ast, node)
                        && child == node.statement(self.ast)
                        && self.get_for_in_variable_symbol(node) == symbol
                        && {
                            let t = self.get_type_of_expression(node.expression(self.ast));
                            self.has_numeric_property_names(t)
                        }
                    {
                        return true;
                    }
                    child = node;
                    node = node.parent(self.ast);
                }
            }
        }
        false
    }

    // Return the symbol of the for-in variable declared or referenced by the given for-in statement.
    // Go: checker/checker.go:8397 getForInVariableSymbol
    pub fn get_for_in_variable_symbol(&mut self, node: Node) -> SymbolId {
        let initializer = node.initializer(self.ast);
        if is_variable_declaration_list(self.ast, initializer) {
            let declarations = initializer.declarations(self.ast).nodes(self.ast);
            if declarations.len() > 0 {
                let variable = declarations.get(0);
                if !variable.is_nil() && !is_binding_pattern(self.ast, variable.name(self.ast)) {
                    return self.get_symbol_of_declaration(variable);
                }
            }
        } else if is_identifier(self.ast, initializer) {
            return self.get_resolved_symbol(initializer);
        }
        SymbolId::NIL
    }

    // Return true if the given type is considered to have numeric property names.
    // Go: checker/checker.go:8414 hasNumericPropertyNames
    pub fn has_numeric_property_names(&mut self, t: TypeId) -> bool {
        self.get_index_infos_of_type(t).len() == 1
            && self.get_index_info_of_type(t, self.number_type).is_some()
    }

    // Go: checker/checker.go:8418 checkIndexedAccessIndexType
    pub fn check_indexed_access_index_type(&mut self, t: TypeId, access_node: Node) -> TypeId {
        if !self.ty(t).flags.intersects(TypeFlags::INDEXED_ACCESS) {
            return t;
        }
        // Check if the index type is assignable to 'keyof T' for the object type.
        let object_type = self.ty(t).as_indexed_access_type().object_type;
        let index_type = self.ty(t).as_indexed_access_type().index_type;
        let has_number_index_info = self
            .get_index_info_of_type(object_type, self.number_type)
            .is_some();
        if self.every_type(index_type, &mut |c: &mut Checker, t: TypeId| {
            let object_index_type = c.get_index_type_ex(object_type, IndexFlags::NONE);
            c.is_type_assignable_to(t, object_index_type)
                || has_number_index_info && c.is_applicable_index_type(t, c.number_type)
        }) {
            if access_node.kind(self.ast) == SyntaxKind::ElementAccessExpression
                && is_assignment_target(self.ast, access_node)
                && self
                    .ty(object_type)
                    .object_flags
                    .intersects(ObjectFlags::MAPPED)
                && self
                    .get_mapped_type_modifiers(object_type)
                    .intersects(MappedTypeModifiers::INCLUDE_READONLY)
            {
                let type_string = self.type_to_string_exported(object_type);
                self.error(
                    access_node,
                    diag::Index_signature_in_type_0_only_permits_reading,
                    args![type_string],
                );
            }
            return t;
        }
        if self.is_generic_object_type(object_type) {
            let property_name = self.get_property_name_from_index(index_type, access_node);
            if property_name != INTERNAL_SYMBOL_NAME_MISSING {
                let property_symbol = self.get_constituent_property(object_type, &property_name);
                if property_symbol.is_some()
                    && self
                        .get_declaration_modifier_flags_from_symbol(property_symbol)
                        .intersects(ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER)
                {
                    self.error(
                        access_node,
                        diag::Private_or_protected_member_0_cannot_be_accessed_on_a_type_parameter,
                        args![property_name],
                    );
                    return self.error_type;
                }
            }
        }
        let index_string = self.type_to_string_exported(index_type);
        let object_string = self.type_to_string_exported(object_type);
        self.error(
            access_node,
            diag::Type_0_cannot_be_used_to_index_type_1,
            args![index_string, object_string],
        );
        self.error_type
    }

    // Go: checker/checker.go:8448 getConstituentProperty
    pub fn get_constituent_property(
        &mut self,
        object_type: TypeId,
        property_name: &str,
    ) -> SymbolId {
        let apparent_type = self.get_apparent_type(object_type);
        let distributed = self.ty(apparent_type).distributed();
        let property_name = self.ast.names.intern(property_name);
        for t in distributed {
            let prop = self.get_property_of_type(t, &property_name);
            if prop.is_some() {
                return prop;
            }
        }
        SymbolId::NIL
    }
}
