//! Array literals and their tuple or array types.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:8219 checkArrayLiteral
    pub fn check_array_literal(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let elements = node.elements(self.ast);
        let mut element_types: Vec<TypeId> = vec![TypeId::NIL; elements.len()];
        let mut element_infos: Vec<TupleElementInfo> =
            vec![TupleElementInfo::default(); elements.len()];
        self.push_cached_contextual_type(node);
        let in_destructuring_pattern = is_assignment_target(self.ast, node);
        let in_const_context = self.is_const_context(node);
        let contextual_type = self.get_apparent_type_of_contextual_type(node, ContextFlags::NONE);
        let in_tuple_context = is_spread_into_call_or_new(self.ast, node)
            || contextual_type.is_some()
                && self.some_type(contextual_type, &mut |c: &mut Checker, t: TypeId| {
                    c.is_tuple_like_type(t)
                        || c.is_generic_mapped_type(t)
                            && c.ty(t).as_mapped_type().name_type.is_nil()
                            && {
                                let target = c.ty(t).as_mapped_type().object.target;
                                let base = if target.is_some() { target } else { t };
                                c.get_homomorphic_type_variable(base).is_some()
                            }
                });
        let mut has_omitted_expression = false;
        for (i, e) in elements.iter().enumerate() {
            if is_spread_element(self.ast, e) {
                let spread_type = self.check_expression_ex(e.expression(self.ast), check_mode);
                if self.is_array_like_type(spread_type) {
                    // SUBMILLI INTERVENTION (O-122): in `submilli` mode a
                    // regex match is spread as the array of its elements,
                    // `string | undefined`, not of the `string` its index
                    // signature gives a read by an index
                    // (`hook_match_array_spread`); Go:
                    // checker/checker.go:checkArrayLiteral.
                    element_types[i] = if in_destructuring_pattern {
                        spread_type
                    } else {
                        self.hook_match_array_spread(spread_type)
                    };
                    element_infos[i] = TupleElementInfo {
                        flags: ElementFlags::VARIADIC,
                        ..Default::default()
                    };
                } else if in_destructuring_pattern {
                    // Given the following situation:
                    //    var c: {};
                    //    [...c] = ["", 0];
                    //
                    // c is represented in the tree as a spread element in an array literal.
                    // But c really functions as a rest element, and its purpose is to provide
                    // a contextual type for the right hand side of the assignment. Therefore,
                    // instead of calling checkExpression on "...c", which will give an error
                    // if c is not iterable/array-like, we need to act as if we are trying to
                    // get the contextual element type from it. So we do something similar to
                    // getContextualTypeForElementExpression, which will crucially not error
                    // if there is no index type / iterated type.
                    let mut rest_element_type =
                        self.get_index_type_of_type(spread_type, self.number_type);
                    if rest_element_type.is_nil() {
                        rest_element_type = self.get_iterated_type_or_element_type(
                            IterationUse::DESTRUCTURING,
                            spread_type,
                            self.undefined_type,
                            Node::NIL, /*errorNode*/
                            false,     /*checkAssignability*/
                        );
                        if rest_element_type.is_nil() {
                            rest_element_type = self.unknown_type;
                        }
                    }
                    element_types[i] = rest_element_type;
                    element_infos[i] = TupleElementInfo {
                        flags: ElementFlags::REST,
                        ..Default::default()
                    };
                } else {
                    element_types[i] = self.check_iterated_type_or_element_type(
                        IterationUse::SPREAD,
                        spread_type,
                        self.undefined_type,
                        e.expression(self.ast),
                    );
                    element_infos[i] = TupleElementInfo {
                        flags: ElementFlags::REST,
                        ..Default::default()
                    };
                }
            } else if self.exact_optional_property_types && is_omitted_expression(self.ast, e) {
                has_omitted_expression = true;
                element_types[i] = self.undefined_or_missing_type;
                element_infos[i] = TupleElementInfo {
                    flags: ElementFlags::OPTIONAL,
                    ..Default::default()
                };
            } else {
                let t = self.check_expression_for_mutable_location(e, check_mode);
                element_types[i] =
                    self.add_optionality_ex(t, true /*isProperty*/, has_omitted_expression);
                element_infos[i] = TupleElementInfo {
                    flags: if has_omitted_expression {
                        ElementFlags::OPTIONAL
                    } else {
                        ElementFlags::REQUIRED
                    },
                    ..Default::default()
                };
                if in_tuple_context
                    && check_mode.intersects(CheckMode::INFERENTIAL)
                    && !check_mode.intersects(CheckMode::SKIP_CONTEXT_SENSITIVE)
                    && self.is_context_sensitive(e)
                {
                    let inference_context = self.get_inference_context(node);
                    // In CheckMode.Inferential we should always have an inference context
                    self.add_intra_expression_inference_site(inference_context, e, t);
                }
            }
        }
        self.pop_contextual_type();
        if in_destructuring_pattern {
            return self.create_tuple_type_ex(&element_types, &element_infos, false);
        }
        if check_mode.intersects(CheckMode::FORCE_TUPLE) || in_const_context || in_tuple_context {
            let readonly = in_const_context
                && !(contextual_type.is_some()
                    && self.some_type(contextual_type, &mut |c: &mut Checker, t: TypeId| {
                        c.is_mutable_array_like_type(t)
                    }));
            let tuple = self.create_tuple_type_ex(
                &element_types,
                &element_infos,
                readonly, /*readonly*/
            );
            return self.create_array_literal_type(tuple);
        }
        let element_type;
        if !element_types.is_empty() {
            for i in 0..element_types.len() {
                if element_infos[i].flags.intersects(ElementFlags::VARIADIC) {
                    let e = element_types[i];
                    let indexed = self.get_indexed_access_type_or_undefined(
                        e,
                        self.number_type,
                        AccessFlags::NONE,
                        Node::NIL,
                        None,
                    );
                    element_types[i] = if indexed.is_some() {
                        indexed
                    } else {
                        self.any_type
                    };
                }
            }
            element_type =
                self.get_union_type_ex(&element_types, UnionReduction::SUBTYPE, None, TypeId::NIL);
        } else {
            element_type = if self.strict_null_checks {
                self.implicit_never_type
            } else {
                self.undefined_widening_type
            };
        }
        let array_type = self.create_array_type_ex(element_type, in_const_context);
        self.create_array_literal_type(array_type)
    }

    // Go: checker/checker.go:8301 createArrayLiteralType
    pub fn create_array_literal_type(&mut self, t: TypeId) -> TypeId {
        if !self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
            return t;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::ARRAY_LITERAL_TYPE,
            type_id: self.ty(t).id,
        };
        if let Some(&cached) = self.cached_types.get(&key) {
            return cached;
        }
        let literal_type = self.clone_type_reference(t);
        self.ty_mut(literal_type).object_flags |=
            ObjectFlags::ARRAY_LITERAL | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL;
        self.cached_types.insert(key, literal_type);
        literal_type
    }
}

// Go: checker/checker.go:8315 isSpreadIntoCallOrNew
pub fn is_spread_into_call_or_new(ast: &Ast, node: Node) -> bool {
    let parent = walk_up_parenthesized_expressions(ast, node.parent(ast));
    is_spread_element(ast, parent) && is_call_or_new_expression(ast, parent.parent(ast))
}
