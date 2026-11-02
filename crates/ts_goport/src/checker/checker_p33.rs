//! Port of `checker/checker.go` lines 29672-30606: contextual types for
//! object literal elements, array elements, conditionals and templates,
//! effective call arguments, contextual property
//! types, apparent contextual types and object literal discrimination.

use crate::jsnum::Number;
use crate::prelude::*;

/// The result of `get_effective_call_arguments`: Go `[]*ast.Node`.
// PERF: callcopy1. Go returns the call's own argument list without a copy.
// `Slice` is that list; it is `Copy`, so a caller that needs only a length
// or a position reads it in place. The other cases build a new list.
#[derive(Debug)]
pub enum EffectiveArgs<'a> {
    /// The call's arguments, with no spread (`node.arguments()`).
    Slice(NodeSlice<'a>),
    /// Synthetic arguments: spreads of tuple types, tagged templates and
    /// `instanceof`.
    Owned(Vec<Node>),
}

impl<'a> EffectiveArgs<'a> {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Slice(args) => args.len(),
            Self::Owned(args) => args.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Go `args[i]`. Panics when `i` is out of range, like Go.
    #[must_use]
    pub fn get(&self, i: usize) -> Node {
        match self {
            Self::Slice(args) => args.get(i),
            Self::Owned(args) => args[i],
        }
    }

    #[must_use]
    pub fn iter(&self) -> EffectiveArgsIter<'_> {
        match self {
            Self::Slice(args) => EffectiveArgsIter::Slice(args.iter()),
            Self::Owned(args) => EffectiveArgsIter::Owned(args.iter()),
        }
    }
}

/// Iterator over `EffectiveArgs`. Yields `Node` by value.
pub enum EffectiveArgsIter<'a> {
    Slice(NodeSliceIter<'a>),
    Owned(std::slice::Iter<'a, Node>),
}

impl Iterator for EffectiveArgsIter<'_> {
    type Item = Node;

    #[inline]
    fn next(&mut self) -> Option<Node> {
        match self {
            Self::Slice(iter) => iter.next(),
            Self::Owned(iter) => iter.next().copied(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Slice(iter) => iter.size_hint(),
            Self::Owned(iter) => iter.size_hint(),
        }
    }
}

impl ExactSizeIterator for EffectiveArgsIter<'_> {}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:30564 getContextualTypeForObjectLiteralElement
    pub fn get_contextual_type_for_object_literal_element(
        &mut self,
        element: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let t = element.type_(self.ast);
        if t.is_some() && !is_object_literal_method(self.ast, element) {
            return self.get_type_from_type_node(t);
        }
        let object_literal = element.parent(self.ast);
        let t = self.get_apparent_type_of_contextual_type(object_literal, context_flags);
        if t.is_some() {
            if self.has_bindable_name(element) {
                // For a (non-symbol) computed property, there is no reason to look up the name
                // in the type. It will just be "__computed", which does not appear in any
                // SymbolTable.
                let symbol = self.get_symbol_of_declaration(element);
                let name = self.sym(symbol).name.clone();
                let name_type = self
                    .value_symbol_links
                    .get_by_id(&self.symbols, symbol)
                    .name_type;
                return self.get_type_of_property_of_contextual_type_ex(t, &name, name_type);
            }
            if has_dynamic_name(self.ast, element) {
                let name = get_name_of_declaration(self.ast, element);
                if name.is_some() && is_computed_property_name(self.ast, name) {
                    let expr_type = self.check_expression(name.expression(self.ast));
                    if self.is_type_usable_as_property_name(expr_type) {
                        let prop_name = self.get_property_name_from_type(expr_type);
                        let prop_type = self.get_type_of_property_of_contextual_type(
                            t,
                            &self.ast.names.intern(&prop_name),
                        );
                        if prop_type.is_some() {
                            return prop_type;
                        }
                    }
                }
            }
            if element.name(self.ast).is_some() {
                let name_type = self.get_literal_type_from_property_name(element.name(self.ast));
                // We avoid calling getApplicableIndexInfo here because it performs potentially expensive intersection reduction.
                return self.map_type_ex(
                    t,
                    &mut |c: &mut Checker, t: TypeId| -> TypeId {
                        let infos = c.get_index_infos_of_structured_type(t);
                        let index_info = c.find_applicable_index_info(&infos, name_type);
                        if index_info.is_nil() {
                            return TypeId::NIL;
                        }
                        c.index_info(index_info).value_type
                    },
                    true, /*noReductions*/
                );
            }
        }
        TypeId::NIL
    }

    // In an object literal contextually typed by a type T, the contextual type of a property assignment is the type of
    // the matching property in T, if one exists. Otherwise, it is the type of the numeric index signature in T, if one
    // exists. Otherwise, it is the type of the string index signature in T, if one exists.
    // Go: checker/checker.go:30608 getContextualTypeForObjectLiteralMethod
    pub fn get_contextual_type_for_object_literal_method(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        if node
            .flags(self.ast)
            .intersects(NodeFlags::IN_WITH_STATEMENT)
        {
            // We cannot answer semantic questions within a with block, do not proceed any further
            return TypeId::NIL;
        }
        self.get_contextual_type_for_object_literal_element(node, context_flags)
    }

    // Go: checker/checker.go:30616 getContextualTypeForElementExpression
    pub fn get_contextual_type_for_element_expression(
        &mut self,
        t: TypeId,
        index: i32,
        length: i32,
        first_spread_index: i32,
        last_spread_index: i32,
    ) -> TypeId {
        if t.is_nil() {
            return TypeId::NIL;
        }
        self.map_type_ex(
            t,
            &mut |c: &mut Checker, t: TypeId| -> TypeId {
                if c.is_tuple_type(t) {
                    // If index is before any spread element and within the fixed part of the contextual tuple type, return
                    // the type of the contextual tuple element.
                    if (first_spread_index < 0 || index < first_spread_index)
                        && index < c.target_tuple_type(t).fixed_length
                    {
                        let type_arg = c.type_arguments_of(t)[index as usize];
                        let is_optional = c.target_tuple_type(t).element_infos[index as usize]
                            .flags
                            .intersects(ElementFlags::OPTIONAL);
                        return c.remove_missing_type(type_arg, is_optional);
                    }
                    // When the length is known and the index is after all spread elements we compute the offset from the element
                    // to the end and the number of ending fixed elements in the contextual tuple type.
                    let mut offset = 0;
                    if length >= 0 && (last_spread_index < 0 || index > last_spread_index) {
                        offset = length - index;
                    }
                    let mut fixed_end_length = 0;
                    if offset > 0
                        && c.target_tuple_type(t)
                            .combined_flags
                            .intersects(ElementFlags::VARIABLE)
                    {
                        fixed_end_length =
                            get_end_element_count(c.target_tuple_type(t), ElementFlags::FIXED);
                    }
                    // If the offset is within the ending fixed part of the contextual tuple type, return the type of the contextual
                    // tuple element.
                    if offset > 0 && offset <= fixed_end_length {
                        let arity = c.get_type_reference_arity(t);
                        return c.type_arguments_of(t)[(arity - offset) as usize];
                    }
                    // Return a union of the possible contextual element types with no subtype reduction.
                    let mut tuple_index = c.target_tuple_type(t).fixed_length;
                    if first_spread_index >= 0 {
                        tuple_index = tuple_index.min(first_spread_index);
                    }
                    let mut end_skip_count = fixed_end_length;
                    if length >= 0 && last_spread_index >= 0 {
                        end_skip_count = fixed_end_length.min(length - last_spread_index);
                    }
                    return c.get_element_type_of_slice_of_tuple_type(
                        t,
                        tuple_index,
                        end_skip_count,
                        false, /*writing*/
                        true,  /*noReductions*/
                    );
                }
                // If element index is known and a contextual property with that name exists, return it. Otherwise return the
                // iterated or element type of the contextual type.
                if first_spread_index < 0 || index < first_spread_index {
                    let prop_type = c.get_type_of_property_of_contextual_type(
                        t,
                        &c.ast.names.intern(&index.to_string()),
                    );
                    if prop_type.is_some() {
                        return prop_type;
                    }
                }
                let undefined_type = c.undefined_type;
                c.get_iterated_type_or_element_type(
                    IterationUse::ELEMENT,
                    t,
                    undefined_type,
                    Node::NIL, /*errorNode*/
                    false,     /*checkAssignability*/
                )
            },
            true, /*noReductions*/
        )
    }

    // In a contextually typed conditional expression, the true/false expressions are contextually typed by the same type.
    // Go: checker/checker.go:30666 getContextualTypeForConditionalOperand
    pub fn get_contextual_type_for_conditional_operand(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let conditional = node.parent(self.ast);
        if node == conditional.when_true(self.ast) || node == conditional.when_false(self.ast) {
            return self.get_contextual_type(node.parent(self.ast), context_flags);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30674 getContextualTypeForSubstitutionExpression
    pub fn get_contextual_type_for_substitution_expression(
        &mut self,
        template: Node,
        substitution_expression: Node,
    ) -> TypeId {
        if is_tagged_template_expression(self.ast, template.parent(self.ast)) {
            return self.get_contextual_type_for_argument(
                template.parent(self.ast),
                substitution_expression,
            );
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30681 getContextualImportAttributeType
    pub fn get_contextual_import_attribute_type(&mut self, node: Node) -> TypeId {
        let get_global_import_attributes_type = self.get_global_import_attributes_type.clone();
        let import_attributes_type = get_global_import_attributes_type(self);
        self.get_type_of_property_of_contextual_type(
            import_attributes_type,
            &self.ast.names.intern(node.name(self.ast).text(self.ast)),
        )
    }

    // Returns the effective arguments for an expression that works like a function invocation.
    // Go: checker/checker.go:30686 getEffectiveCallArguments
    // PERF: portonly1 item 5. Go tests the kind with `ast.IsX(node)`, a field
    // read each. Here each test was a store read, so the kind is read once.
    pub fn get_effective_call_arguments(&mut self, node: Node) -> EffectiveArgs<'a> {
        let kind = node.kind(self.ast);
        if kind == SyntaxKind::TaggedTemplateExpression {
            let template = node.template(self.ast);
            let get_global_template_strings_array_type =
                self.get_global_template_strings_array_type.clone();
            let template_strings_array_type = get_global_template_strings_array_type(self);
            let first_arg = self.create_synthetic_expression(
                template,
                template_strings_array_type,
                false,
                Node::NIL,
            );
            if !is_template_expression(self.ast, template) {
                return EffectiveArgs::Owned(vec![first_arg]);
            }
            let spans = template.template_spans(self.ast).nodes(self.ast);
            let mut args = Vec::with_capacity(spans.len() + 1);
            args.push(first_arg);
            for span in spans.iter() {
                args.push(span.expression(self.ast));
            }
            return EffectiveArgs::Owned(args);
        } else if kind == SyntaxKind::BinaryExpression {
            // Handles instanceof operator
            return EffectiveArgs::Owned(vec![node.left(self.ast)]);
        }
        // PERF: callcopy1. Without a spread the result is the argument list
        // itself (`NodeSlice` is program data), like Go, which returns
        // `node.Arguments()` without a copy. The spread search is
        // `get_spread_argument_index` on the slice.
        let args = node.arguments(self.ast);
        if let Some(spread_index) = args.iter().position(|n| is_spread_argument(self.ast, n)) {
            // Create synthetic arguments from spreads of tuple types.
            let mut effective_args: Vec<Node> = args.iter().take(spread_index).collect();
            for arg in args.iter().skip(spread_index) {
                let mut spread_type = TypeId::NIL;
                // We can call checkExpressionCached because spread expressions never have a contextual type.
                if is_spread_element(self.ast, arg) {
                    if !self.flow_loop_stack.is_empty() {
                        spread_type = self.check_expression(arg.expression(self.ast));
                    } else {
                        spread_type = self.check_expression_cached(arg.expression(self.ast));
                    }
                }
                if spread_type.is_some() && self.is_tuple_type(spread_type) {
                    let element_types = self.get_element_types(spread_type);
                    for (i, t) in element_types.into_iter().enumerate() {
                        let flags = self.target_tuple_type(spread_type).element_infos[i].flags;
                        let labeled_declaration = self.target_tuple_type(spread_type).element_infos
                            [i]
                            .labeled_declaration;
                        let mut synthetic_type = t;
                        if flags.intersects(ElementFlags::REST) {
                            synthetic_type = self.create_array_type(t);
                        }
                        let synthetic_arg = self.create_synthetic_expression(
                            arg,
                            synthetic_type,
                            flags.intersects(ElementFlags::VARIABLE),
                            labeled_declaration,
                        );
                        effective_args.push(synthetic_arg);
                    }
                } else {
                    effective_args.push(arg);
                }
            }
            return EffectiveArgs::Owned(effective_args);
        }
        EffectiveArgs::Slice(args)
    }

    // Go: checker/checker.go:30752 getSpreadArgumentIndex
    pub fn get_spread_argument_index(&self, args: &[Node]) -> i32 {
        match args
            .iter()
            .position(|&arg| is_spread_argument(self.ast, arg))
        {
            Some(i) => i as i32,
            None => -1,
        }
    }
}

// Go: checker/checker.go:30756 isSpreadArgument
// PERF: portonly1 item 5. Go reads `arg.Kind` twice as a field; here the
// kind is one store read.
pub fn is_spread_argument(ast: &Ast, arg: Node) -> bool {
    match arg.kind(ast) {
        SyntaxKind::SpreadElement => true,
        SyntaxKind::SyntheticExpression => arg.is_spread(ast),
        _ => false,
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:30760 createSyntheticExpression
    pub fn create_synthetic_expression(
        &mut self,
        parent: Node,
        t: TypeId,
        is_spread: bool,
        tuple_name_source: Node,
    ) -> Node {
        let result = self
            .factory
            .new_synthetic_expression(t, is_spread, tuple_name_source);
        set_node_loc(self.ast, result, parent.loc(self.ast));
        set_node_parent(self.ast, result, parent);
        result
    }

    // Go: checker/checker.go:30767 getSpreadIndices
    pub fn get_spread_indices(&mut self, node: Node) -> (i32, i32) {
        if !self.array_literal_links.get(node).indices_computed {
            let (mut first, mut last) = (-1i32, -1i32);
            for (i, element) in node.elements(self.ast).iter().enumerate() {
                if is_spread_element(self.ast, element) {
                    if first < 0 {
                        first = i as i32;
                    }
                    last = i as i32;
                }
            }
            let links = self.array_literal_links.get(node);
            links.first_spread_index = first;
            links.last_spread_index = last;
            links.indices_computed = true;
        }
        let links = self.array_literal_links.get(node);
        (links.first_spread_index, links.last_spread_index)
    }

    // Go: checker/checker.go:31195 getTypeOfPropertyOfContextualType
    pub fn get_type_of_property_of_contextual_type(&mut self, t: TypeId, name: &Name) -> TypeId {
        self.get_type_of_property_of_contextual_type_ex(t, name, TypeId::NIL)
    }

    // Go: checker/checker.go:31199 getTypeOfPropertyOfContextualTypeEx
    // PERF: intern1 fix 7. The properties are looked up by id
    // (`get_type_of_concrete_property_of_contextual_type`); the text is read
    // only for a mapped type or an index info.
    pub fn get_type_of_property_of_contextual_type_ex(
        &mut self,
        t: TypeId,
        name: &Name,
        name_type: TypeId,
    ) -> TypeId {
        let key = *name;
        self.map_type_ex(
            t,
            &mut |c: &mut Checker, t: TypeId| -> TypeId {
                if c.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
                    let mut types: Vec<TypeId> = Vec::new();
                    let mut index_info_candidates: Vec<TypeId> = Vec::new();
                    let mut ignore_index_infos = false;
                    for i in 0..c.ty(t).types().len() {
                        let constituent_type = c.type_at(t, i);
                        if !c.ty(constituent_type).flags.intersects(TypeFlags::OBJECT) {
                            continue;
                        }
                        if c.is_generic_mapped_type(constituent_type)
                            && c.get_mapped_type_name_type_kind(constituent_type)
                                != MappedTypeNameTypeKind::REMAPPING
                        {
                            let substituted_type = c
                                .get_indexed_mapped_type_substituted_type_of_contextual_type(
                                    constituent_type,
                                    c.ast.names.text(&key),
                                    name_type,
                                );
                            types = c.append_contextual_property_type_constituent(
                                types,
                                substituted_type,
                            );
                            continue;
                        }
                        let property_type = c.get_type_of_concrete_property_of_contextual_type(
                            constituent_type,
                            &key,
                        );
                        if property_type.is_nil() {
                            if !ignore_index_infos {
                                index_info_candidates.push(constituent_type);
                            }
                            continue;
                        }
                        ignore_index_infos = true;
                        index_info_candidates = Vec::new();
                        types = c.append_contextual_property_type_constituent(types, property_type);
                    }
                    for candidate in index_info_candidates {
                        let index_info_type = c.get_type_from_index_infos_of_contextual_type(
                            candidate,
                            c.ast.names.text(&key),
                            name_type,
                        );
                        types =
                            c.append_contextual_property_type_constituent(types, index_info_type);
                    }
                    if types.is_empty() {
                        return TypeId::NIL;
                    }
                    if types.len() == 1 {
                        return types[0];
                    }
                    return c.get_intersection_type(&types);
                }
                if !c.ty(t).flags.intersects(TypeFlags::OBJECT) {
                    return TypeId::NIL;
                }
                if c.is_generic_mapped_type(t)
                    && c.get_mapped_type_name_type_kind(t) != MappedTypeNameTypeKind::REMAPPING
                {
                    return c.get_indexed_mapped_type_substituted_type_of_contextual_type(
                        t,
                        c.ast.names.text(&key),
                        name_type,
                    );
                }
                let result = c.get_type_of_concrete_property_of_contextual_type(t, &key);
                if result.is_some() {
                    return result;
                }
                c.get_type_from_index_infos_of_contextual_type(t, c.ast.names.text(&key), name_type)
            },
            true, /*noReductions*/
        )
    }

    // Go: checker/checker.go:31251 getIndexedMappedTypeSubstitutedTypeOfContextualType
    pub fn get_indexed_mapped_type_substituted_type_of_contextual_type(
        &mut self,
        t: TypeId,
        name: &str,
        name_type: TypeId,
    ) -> TypeId {
        let mut property_name_type = name_type;
        if property_name_type.is_nil() {
            property_name_type = self.get_string_literal_type(name);
        }
        let constraint = self.get_constraint_type_from_mapped_type(t);
        // special case for conditional types pretending to be negated types
        let mapped_name_type = self.ty(t).as_mapped_type().name_type;
        if mapped_name_type.is_some()
            && self.is_excluded_mapped_property_name(mapped_name_type, property_name_type)
            || self.is_excluded_mapped_property_name(constraint, property_name_type)
        {
            return TypeId::NIL;
        }
        let constraint_of_constraint = self.get_base_constraint_or_type(constraint);
        if !self.is_type_assignable_to(property_name_type, constraint_of_constraint) {
            return TypeId::NIL;
        }
        self.substitute_indexed_mapped_type(t, property_name_type)
    }

    // Go: checker/checker.go:31268 isExcludedMappedPropertyName
    pub fn is_excluded_mapped_property_name(
        &mut self,
        t: TypeId,
        property_name_type: TypeId,
    ) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::CONDITIONAL) {
            let true_type = self.get_true_type_from_conditional_type(t);
            let reduced_true_type = self.get_reduced_type(true_type);
            if !self
                .ty(reduced_true_type)
                .flags
                .intersects(TypeFlags::NEVER)
            {
                return false;
            }
            let false_type = self.get_false_type_from_conditional_type(t);
            let check_type = self.ty(t).as_conditional_type().check_type;
            if self.get_actual_type_variable(false_type)
                != self.get_actual_type_variable(check_type)
            {
                return false;
            }
            let extends_type = self.ty(t).as_conditional_type().extends_type;
            return self.is_type_assignable_to(property_name_type, extends_type);
        }
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            for i in 0..self.ty(t).types().len() {
                let t = self.type_at(t, i);
                if self.is_excluded_mapped_property_name(t, property_name_type) {
                    return true;
                }
            }
            return false;
        }
        false
    }

    // Go: checker/checker.go:31282 getTypeOfConcretePropertyOfContextualType
    pub fn get_type_of_concrete_property_of_contextual_type(
        &mut self,
        t: TypeId,
        name: &Name,
    ) -> TypeId {
        let prop = self.get_property_of_type_ex(
            t, name, false, /*skipObjectFunctionPropertyAugment*/
            false, /*includeTypeOnlyMembers*/
        );
        if prop.is_nil() || self.is_circular_mapped_property(prop) {
            return TypeId::NIL;
        }
        let prop_type = self.get_type_of_symbol(prop);
        let is_optional = self.sym(prop).flags.intersects(SymbolFlags::OPTIONAL);
        self.remove_missing_type(prop_type, is_optional)
    }

    // Go: checker/checker.go:31290 getTypeFromIndexInfosOfContextualType
    pub fn get_type_from_index_infos_of_contextual_type(
        &mut self,
        t: TypeId,
        name: &str,
        name_type: TypeId,
    ) -> TypeId {
        if self.is_tuple_type(t)
            && is_numeric_literal_name(name)
            && crate::jsnum::from_string(name) >= Number::new(0.0)
        {
            let fixed_length = self.target_tuple_type(t).fixed_length;
            let rest_type = self.get_element_type_of_slice_of_tuple_type(
                t,
                fixed_length,
                0,     /*endSkipCount*/
                false, /*writing*/
                true,  /*noReductions*/
            );
            if rest_type.is_some() {
                return rest_type;
            }
        }
        let mut name_type = name_type;
        if name_type.is_nil() {
            name_type = self.get_string_literal_type(name);
        }
        let infos = self.get_index_infos_of_structured_type(t);
        let index_info = self.find_applicable_index_info(&infos, name_type);
        if index_info.is_nil() {
            return TypeId::NIL;
        }
        self.index_info(index_info).value_type
    }

    // Go: checker/checker.go:31307 isCircularMappedProperty
    pub fn is_circular_mapped_property(&mut self, symbol: SymbolId) -> bool {
        if self.sym(symbol).check_flags.intersects(CheckFlags::MAPPED) {
            let resolved_type = self
                .value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type;
            return resolved_type.is_nil()
                && self.find_resolution_cycle_start_index(
                    TypeSystemEntity::Symbol(symbol),
                    TypeSystemPropertyName::TYPE,
                ) >= 0;
        }
        false
    }

    // Go: checker/checker.go:31315 appendContextualPropertyTypeConstituent
    pub fn append_contextual_property_type_constituent(
        &self,
        mut types: Vec<TypeId>,
        t: TypeId,
    ) -> Vec<TypeId> {
        // any doesn't provide any contextual information but could spoil the overall result by nullifying contextual information
        // provided by other intersection constituents so it gets replaced with `unknown` as `T & unknown` is just `T` and all
        // types computed based on the contextual information provided by other constituens are still assignable to any
        if t.is_nil() {
            return types;
        }
        if self.ty(t).flags.intersects(TypeFlags::ANY) {
            types.push(self.unknown_type);
            return types;
        }
        types.push(t);
        types
    }

    // Return the contextual type for a given expression node. During overload resolution, a contextual type may temporarily
    // be "pushed" onto a node using the contextualType property.
    // Go: checker/checker.go:31330 getApparentTypeOfContextualType
    pub fn get_apparent_type_of_contextual_type(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let contextual_type = if is_object_literal_method(self.ast, node) {
            self.get_contextual_type_for_object_literal_method(node, context_flags)
        } else {
            self.get_contextual_type(node, context_flags)
        };
        let instantiated_type =
            self.instantiate_contextual_type(contextual_type, node, context_flags);
        if instantiated_type.is_some()
            && !(context_flags.intersects(ContextFlags::NO_CONSTRAINTS)
                && self
                    .ty(instantiated_type)
                    .flags
                    .intersects(TypeFlags::TYPE_VARIABLE))
        {
            let apparent_type = self.map_type_ex(
                instantiated_type,
                &mut |c: &mut Checker, t: TypeId| -> TypeId {
                    if c.ty(t).object_flags.intersects(ObjectFlags::MAPPED) {
                        return t;
                    }
                    c.get_apparent_type(t)
                },
                true,
            );
            if self.ty(apparent_type).flags.intersects(TypeFlags::UNION)
                && is_object_literal_expression(self.ast, node)
            {
                return self.discriminate_contextual_type_by_object_members(node, apparent_type);
            } else {
                return apparent_type;
            }
        }
        TypeId::NIL
    }
}

// Go: checker/checker.go:31357 ObjectLiteralDiscriminator
// PORT: Go keeps a `c *Checker` field. The Rust `Discriminator` trait
// methods receive the checker instead, so the struct only holds the items.
#[derive(Clone, Debug, Default)]
pub struct ObjectLiteralDiscriminator {
    pub props: Vec<Node>,
    pub members: Vec<SymbolId>,
}

impl Discriminator for ObjectLiteralDiscriminator {
    // Go: checker/checker.go:31363 ObjectLiteralDiscriminator.len
    fn len(&self) -> i32 {
        (self.props.len() + self.members.len()) as i32
    }

    // Go: checker/checker.go:31367 ObjectLiteralDiscriminator.name
    fn name(&self, ast: &Ast, c: &Checker, index: i32) -> Name {
        let index = index as usize;
        if index < self.props.len() {
            return c.sym(self.props[index].symbol(ast)).name.clone();
        }
        c.sym(self.members[index - self.props.len()]).name.clone()
    }

    // Go: checker/checker.go:31374 ObjectLiteralDiscriminator.matches
    fn matches(&mut self, ast: &Ast, c: &mut Checker, index: i32, t: TypeId) -> bool {
        let index = index as usize;
        let prop_type;
        if index < self.props.len() {
            let prop = self.props[index];
            if is_property_assignment(ast, prop) {
                let initializer = prop.initializer(ast);
                if initializer.is_some() {
                    prop_type = c.get_context_free_type_of_expression(prop.initializer(ast));
                } else {
                    // PORT: Go gives a JsxAttribute without an initializer
                    // `true` here (JSX is deleted, R-11).
                    prop_type = c.true_type;
                }
            } else {
                prop_type = c.get_context_free_type_of_expression(prop.name(ast));
            }
        } else {
            prop_type = c.undefined_type;
        }
        for &s in c.ty(prop_type).distributed().iter() {
            if c.is_type_assignable_to(s, t) {
                return true;
            }
        }
        false
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:31399 discriminateContextualTypeByObjectMembers
    pub fn discriminate_contextual_type_by_object_members(
        &mut self,
        node: Node,
        contextual_type: TypeId,
    ) -> TypeId {
        let key = DiscriminatedContextualTypeKey {
            node_id: node,
            type_id: contextual_type,
        };
        if let Some(&discriminated) = self.discriminated_contextual_types.get(&key) {
            if discriminated.is_some() {
                return discriminated;
            }
        }
        let mut discriminated =
            self.get_matching_union_constituent_for_object_literal(contextual_type, node);
        if discriminated.is_nil() {
            let mut discriminant_properties: Vec<Node> = Vec::new();
            for p in node.properties(self.ast).iter() {
                let symbol = p.symbol(self.ast);
                let keep = if symbol.is_nil() {
                    false
                } else if is_property_assignment(self.ast, p) {
                    let name = self.sym(symbol).name.clone();
                    self.is_possibly_discriminant_value(p.initializer(self.ast))
                        && self.is_discriminant_property(contextual_type, &name)
                } else if is_shorthand_property_assignment(self.ast, p) {
                    let name = self.sym(symbol).name.clone();
                    self.is_discriminant_property(contextual_type, &name)
                } else {
                    false
                };
                if keep {
                    discriminant_properties.push(p);
                }
            }
            let mut discriminant_members: Vec<SymbolId> = Vec::new();
            let node_members = self.sym(node.symbol(self.ast)).members;
            for s in self.get_properties_of_type(contextual_type) {
                let name = self.sym(s).name.clone();
                if self.sym(s).flags.intersects(SymbolFlags::OPTIONAL)
                    && self.symbols.get(node_members, &name).is_nil()
                    && self.is_discriminant_property(contextual_type, &name)
                {
                    discriminant_members.push(s);
                }
            }
            let mut discriminator = ObjectLiteralDiscriminator {
                props: discriminant_properties,
                members: discriminant_members,
            };
            discriminated =
                self.discriminate_type_by_discriminable_items(contextual_type, &mut discriminator);
        }
        self.discriminated_contextual_types
            .insert(key, discriminated);
        discriminated
    }

    // Go: checker/checker.go:31429 getMatchingUnionConstituentForObjectLiteral
    pub fn get_matching_union_constituent_for_object_literal(
        &mut self,
        union_type: TypeId,
        node: Node,
    ) -> TypeId {
        let key_property_name = self.get_key_property_name(union_type);
        if !key_property_name.is_empty() {
            let mut prop_node = Node::NIL;
            for p in node.properties(self.ast).iter() {
                if p.symbol(self.ast).is_some()
                    && is_property_assignment(self.ast, p)
                    && self.ast.names.text(&self.sym(p.symbol(self.ast)).name) == key_property_name
                    && self.is_possibly_discriminant_value(p.initializer(self.ast))
                {
                    prop_node = p;
                    break;
                }
            }
            if prop_node.is_some() {
                let prop_type =
                    self.get_context_free_type_of_expression(prop_node.initializer(self.ast));
                return self.get_constituent_type_for_key_type(union_type, prop_type);
            }
        }
        TypeId::NIL
    }

    // Return true if the given expression is possibly a discriminant value. We limit the kinds of
    // expressions we check to those that don't depend on their contextual type in order not to cause
    // recursive (and possibly infinite) invocations of getContextualType.
    // Go: checker/checker.go:31446 isPossiblyDiscriminantValue
    pub fn is_possibly_discriminant_value(&self, node: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::Identifier
            | SyntaxKind::UndefinedKeyword => return true,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ParenthesizedExpression => {
                return self.is_possibly_discriminant_value(node.expression(self.ast));
            }
            _ => {}
        }
        false
    }

    // If the given contextual type contains instantiable types and if a mapper representing
    // return type inferences is available, instantiate those types using that mapper.
    // Go: checker/checker.go:31461 instantiateContextualType
    pub fn instantiate_contextual_type(
        &mut self,
        contextual_type: TypeId,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        if contextual_type.is_some()
            && self.maybe_type_of_kind(contextual_type, TypeFlags::INSTANTIABLE)
        {
            let inference_context = self.get_inference_context(node);
            // If no inferences have been made, and none of the type parameters for which we are inferring
            // specify default types, nothing is gained from instantiating as type parameters would just be
            // replaced with their constraints similar to the apparent type.
            if inference_context.is_some() {
                if context_flags.intersects(ContextFlags::SIGNATURE) {
                    let inference_count =
                        self.inference_context(inference_context).inferences.len();
                    let mut has_candidates_or_default = false;
                    for i in 0..inference_count {
                        if self.has_inference_candidates_or_default(inference_context, i) {
                            has_candidates_or_default = true;
                            break;
                        }
                    }
                    if has_candidates_or_default {
                        // For contextual signatures we incorporate all inferences made so far, e.g. from return
                        // types as well as arguments to the left in a function call.
                        let non_fixing_mapper =
                            self.inference_context(inference_context).non_fixing_mapper;
                        let t =
                            self.instantiate_instantiable_types(contextual_type, non_fixing_mapper);
                        if !self.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                            return t;
                        }
                    }
                }
                let return_mapper = self.inference_context(inference_context).return_mapper();
                if return_mapper.is_some() {
                    // For other purposes (e.g. determining whether to produce literal types) we only
                    // incorporate inferences made from the return type in a function call. We remove
                    // the 'boolean' type from the contextual type such that contextually typed boolean
                    // literals actually end up widening to 'boolean' (see #48363).
                    let t = self.instantiate_instantiable_types(contextual_type, return_mapper);
                    if !self.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                        if self.ty(t).flags.intersects(TypeFlags::UNION) {
                            let types = self.ty(t).types_list();
                            let (regular_false_type, regular_true_type) =
                                (self.regular_false_type, self.regular_true_type);
                            if self.contains_type(&types, regular_false_type)
                                && self.contains_type(&types, regular_true_type)
                            {
                                return self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
                                    t != c.regular_false_type && t != c.regular_true_type
                                });
                            }
                        }
                        return t;
                    }
                }
            }
        }
        contextual_type
    }
}
