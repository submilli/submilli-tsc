//! Arrays whose element type evolves with `push` and element assignments.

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
    // An evolving array type tracks the element types that have so far been seen in an
    // 'x.push(value)' or 'x[n] = value' operation along the control flow graph. Evolving
    // array types are ultimately converted into manifest array types (using getFinalArrayType)
    // and never escape the getFlowTypeOfReference function.
    // Go: checker/flow.go:1509 getEvolvingArrayType
    pub fn get_evolving_array_type(&mut self, element_type: TypeId) -> TypeId {
        let key = CachedTypeKey {
            kind: CachedTypeKind::EVOLVING_ARRAY_TYPE,
            type_id: self.ty(element_type).id,
        };
        let mut result = self.cached_types.get(&key).copied().unwrap_or_default();
        if result.is_nil() {
            result = self.new_object_type(ObjectFlags::EVOLVING_ARRAY, SymbolId::NIL);
            self.ty_mut(result)
                .as_evolving_array_type_mut()
                .element_type = element_type;
            self.cached_types.insert(key, result);
        }
        result
    }

    // Go: checker/flow.go:1520 getElementTypeOfEvolvingArrayType
    pub fn get_element_type_of_evolving_array_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::EVOLVING_ARRAY)
        {
            return self.ty(t).as_evolving_array_type().element_type;
        }
        self.never_type
    }

    // Go: checker/flow.go:1527 isEvolvingArrayTypeList
    // PORT: Go package function that reads type data; a `Checker` method here.
    pub fn is_evolving_array_type_list(&self, types: &[TypeId]) -> bool {
        let mut has_evolving_array_type = false;
        for &t in types {
            if !self.ty(t).flags.intersects(TypeFlags::NEVER) {
                if !self
                    .ty(t)
                    .object_flags
                    .intersects(ObjectFlags::EVOLVING_ARRAY)
                {
                    return false;
                }
                has_evolving_array_type = true;
            }
        }
        has_evolving_array_type
    }

    // Return true if the given node is 'x' in an 'x.length', x.push(value)', 'x.unshift(value)' or
    // 'x[n] = value' operation, where 'n' is an expression of type any, undefined, or a number-like type.
    // Go: checker/flow.go:1542 isEvolvingArrayOperationTarget
    pub fn is_evolving_array_operation_target(&mut self, node: Node) -> bool {
        let root = self.get_reference_root(node);
        let parent = root.parent(self.ast);
        let is_length_push_or_unshift = is_property_access_expression(self.ast, parent)
            && (parent.name(self.ast).text(self.ast) == "length"
                || is_call_expression(self.ast, parent.parent(self.ast))
                    && is_identifier(self.ast, parent.name(self.ast))
                    && is_push_or_unshift_identifier(self.ast, parent.name(self.ast)));
        let is_element_assignment = self.is_evolving_array_element_assignment(root, parent);
        is_length_push_or_unshift || is_element_assignment
    }

    /// The Go `isElementAssignment` part of `isEvolvingArrayOperationTarget`
    /// for `root` (the reference root) and its `parent`. Unlike the length,
    /// push and unshift part, it can make types (`get_type_of_expression`),
    /// so a caller that does not need the answer still calls it at the same
    /// point (`check_identifier`).
    pub fn is_evolving_array_element_assignment(&mut self, root: Node, parent: Node) -> bool {
        is_element_access_expression(self.ast, parent)
            && parent.expression(self.ast) == root
            && is_binary_expression(self.ast, parent.parent(self.ast))
            && parent
                .parent(self.ast)
                .operator_token(self.ast)
                .kind(self.ast)
                == SyntaxKind::EqualsToken
            && parent.parent(self.ast).left(self.ast) == parent
            && !is_assignment_target(self.ast, parent.parent(self.ast))
            && {
                let argument_type =
                    self.get_type_of_expression(parent.argument_expression(self.ast));
                self.is_type_assignable_to_kind(argument_type, TypeFlags::NUMBER_LIKE)
            }
    }

    // When adding evolving array element types we do not perform subtype reduction. Instead,
    // we defer subtype reduction until the evolving array type is finalized into a manifest
    // array type.
    // Go: checker/flow.go:1557 addEvolvingArrayElementType
    pub fn add_evolving_array_element_type(
        &mut self,
        evolving_array_type: TypeId,
        node: Node,
    ) -> TypeId {
        let context_free = self.get_context_free_type_of_expression(node);
        let base = self.get_base_type_of_literal_type(context_free);
        let new_element_type = self.get_regular_type_of_object_literal(base);
        let element_type = self
            .ty(evolving_array_type)
            .as_evolving_array_type()
            .element_type;
        if self.is_type_subset_of(new_element_type, element_type) {
            return evolving_array_type;
        }
        let union = self.get_union_type(&[element_type, new_element_type]);
        self.get_evolving_array_type(union)
    }

    // Go: checker/flow.go:1566 finalizeEvolvingArrayType
    pub fn finalize_evolving_array_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::EVOLVING_ARRAY)
        {
            return self.get_final_array_type(t);
        }
        t
    }

    // Go: checker/flow.go:1573 getFinalArrayType
    // PORT: Go takes `*EvolvingArrayType`; this takes the evolving array `TypeId`.
    pub fn get_final_array_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .as_evolving_array_type()
            .final_array_type
            .is_nil()
        {
            let element_type = self.ty(t).as_evolving_array_type().element_type;
            // SUBMILLI INTERVENTION (D-924): the reduction notes no union:
            // the flow walk makes an array final where it narrows too, so
            // its values are held at the final type only where a read's
            // type is it, noted at the read (`profile::absorbed`);
            // Go: checker/flow.go:getFinalArrayType.
            let final_array_type =
                self.with_absorbing_held(|c| c.create_final_array_type(element_type));
            self.ty_mut(t).as_evolving_array_type_mut().final_array_type = final_array_type;
        }
        self.ty(t).as_evolving_array_type().final_array_type
    }

    // Go: checker/flow.go:1580 createFinalArrayType
    pub fn create_final_array_type(&mut self, element_type: TypeId) -> TypeId {
        let flags = self.ty(element_type).flags;
        if flags.intersects(TypeFlags::NEVER) {
            return self.auto_array_type;
        }
        if flags.intersects(TypeFlags::UNION) {
            let types = self.ty(element_type).types_list();
            let union = self.get_union_type_ex(&types, UnionReduction::SUBTYPE, None, TypeId::NIL);
            return self.create_array_type(union);
        }
        self.create_array_type(element_type)
    }
}
