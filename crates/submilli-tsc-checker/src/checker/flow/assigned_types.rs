//! The declared type of a reference, and the type an assignment gives it.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/flow.go:2234 getInitialType
    pub fn get_initial_type(&mut self, node: Node) -> TypeId {
        match node.kind(self.ast) {
            SyntaxKind::VariableDeclaration => {
                return self.get_initial_type_of_variable_declaration(node);
            }
            SyntaxKind::BindingElement => return self.get_initial_type_of_binding_element(node),
            _ => {}
        }
        panic!("Unhandled case in getInitialType")
    }

    // Go: checker/flow.go:2244 getInitialTypeOfVariableDeclaration
    pub fn get_initial_type_of_variable_declaration(&mut self, node: Node) -> TypeId {
        if node.initializer(self.ast).is_some() {
            return self.get_type_of_initializer(node.initializer(self.ast));
        }
        if is_for_in_statement(self.ast, node.parent(self.ast).parent(self.ast)) {
            return self.string_type;
        }
        if is_for_of_statement(self.ast, node.parent(self.ast).parent(self.ast)) {
            let t = self.check_right_hand_side_of_for_of(node.parent(self.ast).parent(self.ast));
            if t.is_some() {
                return t;
            }
        }
        self.error_type
    }

    // Go: checker/flow.go:2260 getTypeOfInitializer
    pub fn get_type_of_initializer(&mut self, node: Node) -> TypeId {
        // Return the cached type if one is available. If the type of the variable was inferred
        // from its initializer, we'll already have cached the type. Otherwise we compute it now
        // without caching such that transient types are reflected.
        if self.type_node_links.has(node) {
            let t = self.type_node_links.get(node).resolved_type;
            if t.is_some() {
                return t;
            }
        }
        self.get_type_of_expression(node)
    }

    // Go: checker/flow.go:2273 getInitialTypeOfBindingElement
    pub fn get_initial_type_of_binding_element(&mut self, node: Node) -> TypeId {
        let pattern = node.parent(self.ast);
        let parent_type = self.get_initial_type(pattern.parent(self.ast));
        let t = if is_object_binding_pattern(self.ast, pattern) {
            self.get_type_of_destructured_property(
                parent_type,
                get_binding_element_property_name(self.ast, node),
            )
        } else if !has_dot_dot_dot_token(self.ast, node) {
            let index = pattern
                .elements(self.ast)
                .iter()
                .position(|e| e == node)
                .map_or(-1, |i| i as i32);
            self.get_type_of_destructured_array_element(parent_type, index)
        } else {
            self.get_type_of_destructured_spread_expression(parent_type)
        };
        self.get_type_with_default(t, node.initializer(self.ast))
    }

    // Go: checker/flow.go:2288 getAssignedType
    pub fn get_assigned_type(&mut self, node: Node) -> TypeId {
        let parent = node.parent(self.ast);
        match parent.kind(self.ast) {
            SyntaxKind::ForInStatement => return self.string_type,
            SyntaxKind::ForOfStatement => {
                let t = self.check_right_hand_side_of_for_of(parent);
                if t.is_some() {
                    return t;
                }
            }
            SyntaxKind::BinaryExpression => {
                return self.get_assigned_type_of_binary_expression(parent);
            }
            SyntaxKind::DeleteExpression => return self.undefined_type,
            SyntaxKind::ArrayLiteralExpression => {
                return self.get_assigned_type_of_array_literal_element(parent, node);
            }
            SyntaxKind::SpreadElement => {
                return self.get_assigned_type_of_spread_expression(parent);
            }
            SyntaxKind::PropertyAssignment => {
                return self.get_assigned_type_of_property_assignment(parent);
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                return self.get_assigned_type_of_shorthand_property_assignment(parent);
            }
            _ => {}
        }
        self.error_type
    }

    // Go: checker/flow.go:2314 getAssignedTypeOfBinaryExpression
    pub fn get_assigned_type_of_binary_expression(&mut self, node: Node) -> TypeId {
        let is_destructuring_default_assignment =
            is_array_literal_expression(self.ast, node.parent(self.ast))
                && self.is_destructuring_assignment_target(node.parent(self.ast))
                || is_property_assignment(self.ast, node.parent(self.ast))
                    && self
                        .is_destructuring_assignment_target(node.parent(self.ast).parent(self.ast));
        if is_destructuring_default_assignment {
            let t = self.get_assigned_type(node);
            return self.get_type_with_default(t, node.right(self.ast));
        }
        self.get_type_of_expression(node.right(self.ast))
    }

    // Go: checker/flow.go:2323 getAssignedTypeOfArrayLiteralElement
    pub fn get_assigned_type_of_array_literal_element(
        &mut self,
        node: Node,
        element: Node,
    ) -> TypeId {
        let t = self.get_assigned_type(node);
        let index = node
            .elements(self.ast)
            .iter()
            .position(|e| e == element)
            .map_or(-1, |i| i as i32);
        self.get_type_of_destructured_array_element(t, index)
    }

    // Go: checker/flow.go:2327 getTypeOfDestructuredArrayElement
    pub fn get_type_of_destructured_array_element(&mut self, t: TypeId, index: i32) -> TypeId {
        if self.every_type(t, &mut |c: &mut Checker, t: TypeId| c.is_tuple_like_type(t)) {
            let element_type = self.get_tuple_element_type(t, index);
            if element_type.is_some() {
                return element_type;
            }
        }
        let undefined_type = self.undefined_type;
        let element_type = self.check_iterated_type_or_element_type(
            IterationUse::DESTRUCTURING,
            t,
            undefined_type,
            Node::NIL, /*errorNode*/
        );
        if element_type.is_some() {
            return self.include_undefined_in_index_signature(element_type);
        }
        self.error_type
    }

    // Go: checker/flow.go:2339 includeUndefinedInIndexSignature
    pub fn include_undefined_in_index_signature(&mut self, t: TypeId) -> TypeId {
        if t.is_nil() {
            return TypeId::NIL;
        }
        if self.compiler_options.no_unchecked_indexed_access == Tristate::True {
            let missing_type = self.missing_type;
            return self.get_union_type(&[t, missing_type]);
        }
        t
    }

    // Go: checker/flow.go:2349 getAssignedTypeOfSpreadExpression
    pub fn get_assigned_type_of_spread_expression(&mut self, node: Node) -> TypeId {
        let t = self.get_assigned_type(node.parent(self.ast));
        self.get_type_of_destructured_spread_expression(t)
    }

    // Go: checker/flow.go:2353 getTypeOfDestructuredSpreadExpression
    pub fn get_type_of_destructured_spread_expression(&mut self, t: TypeId) -> TypeId {
        let undefined_type = self.undefined_type;
        let mut element_type = self.check_iterated_type_or_element_type(
            IterationUse::DESTRUCTURING,
            t,
            undefined_type,
            Node::NIL, /*errorNode*/
        );
        if element_type.is_nil() {
            element_type = self.error_type;
        }
        self.create_array_type(element_type)
    }

    // Go: checker/flow.go:2361 getAssignedTypeOfPropertyAssignment
    pub fn get_assigned_type_of_property_assignment(&mut self, node: Node) -> TypeId {
        let t = self.get_assigned_type(node.parent(self.ast));
        self.get_type_of_destructured_property(t, node.name(self.ast))
    }

    // Go: checker/flow.go:2365 getTypeOfDestructuredProperty
    pub fn get_type_of_destructured_property(&mut self, t: TypeId, name: Node) -> TypeId {
        let name_type = self.get_literal_type_from_property_name(name);
        if !self.is_type_usable_as_property_name(name_type) {
            return self.error_type;
        }
        let text = self.get_property_name_from_type(name_type);
        let prop_type = self.get_type_of_property_of_type(t, &self.ast.names.intern(&text));
        if prop_type.is_some() {
            // SUBMILLI INTERVENTION (O-135): the type a pattern's target is
            // assigned is the read's (`hook_brand_member`, row
            // `brand-member`, D-987); Go: checker/flow.go:getTypeOfDestructuredProperty
            return self.hook_brand_member(t, &self.ast.names.intern(&text), prop_type);
        }
        let index_info = self.get_applicable_index_info_for_name(t, &text);
        if index_info.is_some() {
            let value_type = self.index_info(index_info).value_type;
            // SUBMILLI INTERVENTION (O-135): as the property's above; Go:
            // checker/flow.go:getTypeOfDestructuredProperty
            let value_type = self.hook_brand_member(t, &self.ast.names.intern(&text), value_type);
            return self.include_undefined_in_index_signature(value_type);
        }
        self.error_type
    }

    // Go: checker/flow.go:2380 getAssignedTypeOfShorthandPropertyAssignment
    pub fn get_assigned_type_of_shorthand_property_assignment(&mut self, node: Node) -> TypeId {
        let t = self.get_assigned_type_of_property_assignment(node);
        self.get_type_with_default(t, node.object_assignment_initializer(self.ast))
    }

    // Go: checker/flow.go:2384 isDestructuringAssignmentTarget
    pub fn is_destructuring_assignment_target(&mut self, parent: Node) -> bool {
        is_binary_expression(self.ast, parent.parent(self.ast))
            && parent.parent(self.ast).left(self.ast) == parent
            || is_for_of_statement(self.ast, parent.parent(self.ast))
                && parent.parent(self.ast).initializer(self.ast) == parent
    }

    // Go: checker/flow.go:2389 getTypeWithDefault
    pub fn get_type_with_default(&mut self, t: TypeId, default_expression: Node) -> TypeId {
        if default_expression.is_some() {
            let non_undefined = self.get_non_undefined_type(t);
            let default_type = self.get_type_of_expression(default_expression);
            return self.get_union_type(&[non_undefined, default_type]);
        }
        t
    }

    // Remove those constituent types of declaredType to which no constituent type of assignedType is assignable.
    // For example, when a variable of type number | string | boolean is assigned a value of type number | boolean,
    // we remove type string.
    // Go: checker/flow.go:2399 getAssignmentReducedType
    pub fn get_assignment_reduced_type(
        &mut self,
        declared_type: TypeId,
        assigned_type: TypeId,
    ) -> TypeId {
        if declared_type == assigned_type {
            return declared_type;
        }
        if self.ty(assigned_type).flags.intersects(TypeFlags::NEVER) {
            return assigned_type;
        }
        let key = AssignmentReducedKey {
            id1: self.ty(declared_type).id,
            id2: self.ty(assigned_type).id,
        };
        let mut result = self
            .assignment_reduced_types
            .get(&key)
            .copied()
            .unwrap_or_default();
        if result.is_nil() {
            // SUBMILLI INTERVENTION (O-130): the reduction computed is
            // charged within a charged loop analysis (`charge_reduction_work`,
            // row `loop-incomplete-narrowing`); Go:
            // checker/flow.go:getAssignmentReducedType
            self.charge_reduction_work(declared_type, assigned_type);
            result = self.get_assignment_reduced_type_worker(declared_type, assigned_type);
            self.assignment_reduced_types.insert(key, result);
        }
        result
    }

    // Go: checker/flow.go:2415 getAssignmentReducedTypeWorker
    pub fn get_assignment_reduced_type_worker(
        &mut self,
        declared_type: TypeId,
        assigned_type: TypeId,
    ) -> TypeId {
        let filtered_type =
            self.filter_type(declared_type, &mut |c: &mut Checker, t: TypeId| -> bool {
                c.type_maybe_assignable_to(assigned_type, t)
            });
        // Ensure that we narrow to fresh types if the assignment is a fresh boolean literal type.
        let mut reduced_type = filtered_type;
        if self
            .ty(assigned_type)
            .flags
            .intersects(TypeFlags::BOOLEAN_LITERAL)
            && self.is_fresh_literal_type(assigned_type)
        {
            reduced_type = self.map_type(filtered_type, &mut |c: &mut Checker, t: TypeId| {
                c.get_fresh_type_of_literal_type(t)
            });
        }
        // Our crude heuristic produces an invalid result in some cases: see GH#26130.
        // For now, when that happens, we give up and don't narrow at all.  (This also
        // means we'll never narrow for erroneous assignments where the assigned type
        // is not assignable to the declared type.)
        if self.is_type_assignable_to(assigned_type, reduced_type) {
            return reduced_type;
        }
        declared_type
    }

    // Go: checker/flow.go:2434 typeMaybeAssignableTo
    pub fn type_maybe_assignable_to(&mut self, source: TypeId, target: TypeId) -> bool {
        if !self.ty(source).flags.intersects(TypeFlags::UNION) {
            return self.is_type_assignable_to(source, target);
        }
        // Quick exit when source union contains the target type
        if self.contains_type(self.ty(source).types(), target) {
            return true;
        }
        // Otherwise, check if any constituent type of the source union is assignable to the target type
        for t in self.ty(source).types_list() {
            if self.is_type_assignable_to(t, target) {
                return true;
            }
        }
        false
    }
}
