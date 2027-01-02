//! Base types of classes and interfaces, and `this` arguments.

use crate::prelude::*;
use smallvec::SmallVec;

/// The bases that [`Checker::has_base_type`] goes through before it keeps those
/// it has met.
const FEW_BASES: usize = 64;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:19603 getBaseTypes
    pub fn get_base_types(&mut self, t: TypeId) -> Vec<TypeId> {
        self.get_base_types_shared(t).to_vec()
    }

    /// Go `getBaseTypes` as a shared list: no element copy. `has_base_type`
    /// tries `Type::resolved_base_types` first; keep the two in sync.
    pub fn get_base_types_shared(&mut self, t: TypeId) -> SharedList<TypeId> {
        if !self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::TUPLE)
        {
            return SharedList::default();
        }
        if !self.ty(t).as_interface_type().base_types_resolved {
            if !self.push_type_resolution(
                TypeSystemEntity::Type(t),
                TypeSystemPropertyName::RESOLVED_BASE_TYPES,
            ) {
                return self.ty(t).as_interface_type().resolved_base_types.clone();
            }
            let t_symbol = self.ty(t).symbol;
            if self.ty(t).object_flags.intersects(ObjectFlags::TUPLE) {
                let base = self.get_tuple_base_type(t);
                self.ty_mut(t).as_interface_type_mut().resolved_base_types =
                    SharedList::from(&[base][..]);
            } else if self
                .sym(t_symbol)
                .flags
                .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE)
            {
                if self.sym(t_symbol).flags.intersects(SymbolFlags::CLASS) {
                    self.resolve_base_types_of_class(t);
                }
                if self.sym(t_symbol).flags.intersects(SymbolFlags::INTERFACE) {
                    self.resolve_base_types_of_interface(t);
                }
            } else {
                panic!("Unhandled case in getBaseTypes");
            }
            // PORT: Go checks `t.symbol.Declarations != nil`; an empty list
            // has nothing to report either way.
            if !self.pop_type_resolution()
                && t_symbol.is_some()
                && !self.sym(t_symbol).declarations.is_empty()
            {
                let declarations = self.sym(t_symbol).declarations.clone();
                for &declaration in declarations.iter() {
                    if is_class_declaration(self.ast, declaration)
                        || is_interface_declaration(self.ast, declaration)
                    {
                        self.report_circular_base_type(declaration, t);
                    }
                }
            }
            // In general, base type resolution always precedes member resolution. However, it is possible
            // for resolution of type parameter defaults to cause circularity errors, possibly leaving
            // members partially resolved. Here we ensure any such partial resolution is reset.
            // See https://github.com/microsoft/TypeScript/issues/16861 for an example.
            {
                let object_flags = self
                    .ty(t)
                    .object_flags
                    .without(ObjectFlags::MEMBERS_RESOLVED);
                self.ty_mut(t).object_flags = object_flags;
            }
            self.drop_augment_filter_of(t);
            self.ty_mut(t).as_interface_type_mut().base_types_resolved = true;
        }
        self.ty(t).as_interface_type().resolved_base_types.clone()
    }

    // Go: checker/checker.go:19642 getTupleBaseType
    pub fn get_tuple_base_type(&mut self, t: TypeId) -> TypeId {
        let type_parameters = self.ty(t).as_interface_type().type_parameters().to_vec();
        let element_flags: Vec<ElementFlags> = self
            .ty(t)
            .as_tuple_type()
            .element_infos
            .iter()
            .map(|info| info.flags)
            .collect();
        let mut element_types: Vec<TypeId> = Vec::with_capacity(type_parameters.len());
        for (i, &tp) in type_parameters.iter().enumerate() {
            if element_flags[i].intersects(ElementFlags::VARIADIC) {
                let number_type = self.number_type;
                element_types.push(self.get_indexed_access_type(tp, number_type));
            } else {
                element_types.push(tp);
            }
        }
        let readonly = self.ty(t).as_tuple_type().readonly;
        let element_type = self.get_union_type(&element_types);
        self.create_array_type_ex(element_type, readonly)
    }

    // Go: checker/checker.go:19656 resolveBaseTypesOfClass
    pub fn resolve_base_types_of_class(&mut self, t: TypeId) {
        let base_constructor_type_of_class = self.get_base_constructor_type_of_class(t);
        let base_constructor_type = self.get_apparent_type(base_constructor_type_of_class);
        if !self
            .ty(base_constructor_type)
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION | TypeFlags::ANY)
        {
            return;
        }
        let base_type_node = self.get_base_type_node_of_class(t);
        let base_type: TypeId;
        let mut original_base_type = TypeId::NIL;
        let base_constructor_symbol = self.ty(base_constructor_type).symbol;
        if base_constructor_symbol.is_some() {
            original_base_type = self.get_declared_type_of_symbol(base_constructor_symbol);
        }
        if base_constructor_symbol.is_some()
            && self
                .sym(base_constructor_symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
            && self.are_all_outer_type_parameters_applied(original_base_type)
        {
            // When base constructor type is a class with no captured type arguments we know that the constructors all have the same type parameters as the
            // class and all return the instance type of the class. There is no need for further checks and we can apply the
            // type arguments in the same manner as a type reference to get the same error reporting experience.
            base_type = self.get_type_from_class_or_interface_reference(
                base_type_node,
                base_constructor_symbol,
            );
        } else if self
            .ty(base_constructor_type)
            .flags
            .intersects(TypeFlags::ANY)
        {
            base_type = base_constructor_type;
        } else {
            // The class derives from a "class-like" constructor function, check that we have at least one construct signature
            // with a matching number of type parameters and use the return type of the first instantiated signature. Elsewhere
            // we check that all instantiated signatures return the same type.
            let type_argument_nodes = base_type_node.type_arguments(self.ast).to_vec();
            let constructors = self.get_instantiated_constructors_for_type_arguments(
                base_constructor_type,
                &type_argument_nodes,
                base_type_node,
            );
            if constructors.is_empty() {
                self.error(
                    base_type_node.expression(self.ast),
                    diag::No_base_constructor_has_the_specified_number_of_type_arguments,
                    args![],
                );
                return;
            }
            base_type = self.get_return_type_of_signature(constructors[0]);
        }
        if self.is_error_type(base_type) {
            return;
        }
        let reduced_base_type = self.get_reduced_type(base_type);
        if !self.is_valid_base_type(reduced_base_type) {
            let error_node = base_type_node.expression(self.ast);
            let diagnostic = self.elaborate_never_intersection(None, error_node, base_type);
            let type_string = self.type_to_string_exported(reduced_base_type);
            let diagnostic = new_diagnostic_chain_for_node(self.ast,
                diagnostic,
                error_node,
                diag::Base_constructor_return_type_0_is_not_an_object_type_or_intersection_of_object_types_with_statically_known_members,
                args![type_string],
            );
            self.add_diagnostic(diagnostic);
            return;
        }
        if t == reduced_base_type || self.has_base_type(reduced_base_type, t) {
            let value_declaration = self.sym(self.ty(t).symbol).value_declaration;
            let type_string = self.type_to_string_exported(t);
            self.error(
                value_declaration,
                diag::Type_0_recursively_references_itself_as_a_base_type,
                args![type_string],
            );
            return;
        }
        self.ty_mut(t).as_interface_type_mut().resolved_base_types =
            SharedList::from(&[reduced_base_type][..]);
    }

    // Go: checker/checker.go:19703 getBaseTypeNodeOfClass
    // PORT: package-level Go function that reads type data, so it is a
    // `Checker` method.
    pub fn get_base_type_node_of_class(&self, t: TypeId) -> Node {
        let decl = get_class_like_declaration_of_symbol(self.ast, &self.symbols, self.ty(t).symbol);
        if decl.is_some() {
            return get_class_extends_heritage_element(self.ast, decl);
        }
        Node::NIL
    }

    // Go: checker/checker.go:19711 getInstantiatedConstructorsForTypeArguments
    pub fn get_instantiated_constructors_for_type_arguments(
        &mut self,
        t: TypeId,
        type_argument_nodes: &[Node],
        location: Node,
    ) -> Vec<SignatureId> {
        let signatures = self.get_constructors_for_type_arguments(t, type_argument_nodes, location);
        let type_arguments: Vec<TypeId> = type_argument_nodes
            .iter()
            .map(|&n| self.get_type_from_type_node(n))
            .collect();
        let mut result = Vec::with_capacity(signatures.len());
        for sig in signatures {
            if !self.sig(sig).type_parameters.is_empty() {
                result.push(self.get_signature_instantiation(sig, &type_arguments, &[], 0));
            } else {
                result.push(sig);
            }
        }
        result
    }

    // Go: checker/checker.go:19722 getConstructorsForTypeArguments
    pub fn get_constructors_for_type_arguments(
        &mut self,
        t: TypeId,
        type_argument_nodes: &[Node],
        location: Node,
    ) -> Vec<SignatureId> {
        let type_arg_count = type_argument_nodes.len() as i32;
        let signatures = self.get_signatures_of_type(t, SignatureKind::CONSTRUCT);
        let mut result = Vec::new();
        for sig in signatures {
            let type_parameters = self.sig(sig).type_parameters.clone();
            if type_arg_count >= self.get_min_type_argument_count(&type_parameters)
                && type_arg_count <= type_parameters.len() as i32
            {
                result.push(sig);
            }
        }
        result
    }

    // Go: checker/checker.go:19934 resolveBaseTypesOfInterface
    pub fn resolve_base_types_of_interface(&mut self, t: TypeId) {
        let declarations = self.sym(self.ty(t).symbol).declarations.clone();
        for &declaration in declarations.iter() {
            if is_interface_declaration(self.ast, declaration) {
                for node in get_extends_heritage_clause_elements(self.ast, declaration) {
                    let type_from_node = self.get_type_from_type_node(node);
                    let base_type = self.get_reduced_type(type_from_node);
                    if !self.is_error_type(base_type) {
                        if self.is_valid_base_type(base_type) {
                            if t != base_type && !self.has_base_type(base_type, t) {
                                // Go `append`. The list is shared, so it is
                                // rebuilt with the new element; a reentrant
                                // read sees each partial list, like Go.
                                let base_types =
                                    &mut self.ty_mut(t).as_interface_type_mut().resolved_base_types;
                                let mut appended: SmallVec<[TypeId; 8]> =
                                    SmallVec::with_capacity(base_types.len() + 1);
                                appended.extend(base_types.iter().copied());
                                appended.push(base_type);
                                *base_types = SharedList::from(&appended[..]);
                            } else {
                                self.report_circular_base_type(declaration, t);
                            }
                        } else {
                            self.error(
                                node,
                                diag::An_interface_can_only_extend_an_object_type_or_intersection_of_object_types_with_statically_known_members,
                                args![],
                            );
                        }
                    }
                }
            }
        }
    }

    // Go: checker/checker.go:19956 areAllOuterTypeParametersApplied
    pub fn are_all_outer_type_parameters_applied(&mut self, t: TypeId) -> bool {
        // An unapplied type parameter has its symbol still the same as the matching argument symbol.
        // Since parameters are applied outer-to-inner, only the last outer parameter needs to be checked.
        let outer_type_parameters = self
            .ty(t)
            .as_interface_type()
            .outer_type_parameters()
            .to_vec();
        if !outer_type_parameters.is_empty() {
            let last = outer_type_parameters.len() - 1;
            let last_type_argument = self.type_arguments_of(t)[last];
            return self.ty(outer_type_parameters[last]).symbol
                != self.ty(last_type_argument).symbol;
        }
        true
    }

    // Go: checker/checker.go:19968 reportCircularBaseType
    pub fn report_circular_base_type(&mut self, node: Node, t: TypeId) {
        let type_string = self.type_to_string_ex(
            t,
            Node::NIL,
            TypeFormatFlags::WRITE_ARRAY_AS_GENERIC_TYPE,
            None,
        );
        self.error(
            node,
            diag::Type_0_recursively_references_itself_as_a_base_type,
            args![type_string],
        );
    }
}

// PORT: Go `core.AppendIfUnique` for type slices.
pub(crate) fn append_if_unique(list: &mut Vec<TypeId>, t: TypeId) {
    if !list.contains(&t) {
        list.push(t);
    }
}

// PORT: Go `core.OrElse` for types.
pub(crate) fn type_or_else(t: TypeId, fallback: TypeId) -> TypeId {
    if t.is_some() { t } else { fallback }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:19973 isValidBaseType
    pub fn is_valid_base_type(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            let constraint = self.get_base_constraint_of_type(t);
            if constraint.is_some() {
                return self.is_valid_base_type(constraint);
            }
        }
        // TODO: Given that we allow type parameters here now, is this `!isGenericMappedType(type)` check really needed?
        // There's no reason a `T` should be allowed while a `Readonly<T>` should not.
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE | TypeFlags::ANY)
            && !self.is_generic_mapped_type(t)
        {
            return true;
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            return (0..self.ty(t).types().len())
                .all(|i| self.is_valid_base_type(self.type_at(t, i)));
        }
        false
    }

    // TODO: GH#18217 If `checkBase` is undefined, we should not call this because this will always return false.
    // Go: checker/checker.go:19987 hasBaseType
    pub fn has_base_type(&mut self, t: TypeId, check_base: TypeId) -> bool {
        // PORT: the Go recursive closure `check` is a nested fn.
        // PERF: Go has no memo here, so a chain of classes that each list
        // all the classes before it makes an exponential walk (corpus case
        // intersectionConstructorReductionCrash.ts): a long walk goes through
        // each target once (D-2113), `walked` of them so far. Each step reads the
        // arena once for `t` (once more for a reference to another type),
        // inlines `getTargetType`, and reads resolved base types in place
        // with no list copy.
        fn check(
            c: &mut Checker,
            t: TypeId,
            check_base: TypeId,
            walked: &mut (usize, FxHashSet<TypeId>),
        ) -> bool {
            // PORT: the program is out of work (`checker::work`, D-2112).
            if c.out_of_work() {
                return false;
            }
            let ty = c.ty(t);
            let object_flags = ty.object_flags;
            if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE) {
                // Go: checker/checker.go:20002 getTargetType
                let (target, target_ty) = if object_flags.intersects(ObjectFlags::REFERENCE) {
                    // A class or interface with `Reference` is its own
                    // target: a generic one, and also a non-generic class or
                    // an interface that is not thisless (Go
                    // `getDeclaredTypeOfClassOrInterface`, checker.go:17719).
                    // PERF: its target without the `Type::target` dispatch.
                    let target = match &ty.data {
                        TypeData::Interface(data) => data.reference.object.target,
                        _ => ty.target(),
                    };
                    (target, if target == t { ty } else { c.ty(target) })
                } else {
                    (t, ty)
                };
                if target == check_base {
                    return true;
                }
                walked.0 = walked.0.saturating_add(1);
                if walked.0 > FEW_BASES && !walked.1.insert(target) {
                    return false;
                }
                let mut buf: SharedListBuf<TypeId> = Default::default();
                if let Some(base_types) = target_ty
                    .resolved_base_types()
                    .and_then(|base_types| base_types.detach(&mut buf))
                {
                    return base_types.iter().any(|&b| check(c, b, check_base, walked));
                }
                let base_types = c.get_base_types_shared(target);
                return base_types.iter().any(|&b| check(c, b, check_base, walked));
            }
            if ty.flags.intersects(TypeFlags::INTERSECTION) {
                let types = ty.types_list();
                return types.iter().any(|&t| check(c, t, check_base, walked));
            }
            false
        }
        check(self, t, check_base, &mut Default::default())
    }

    // Go: checker/checker.go:20002 getTargetType
    pub fn get_target_type(&self, t: TypeId) -> TypeId {
        if self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
            return self.ty(t).target();
        }
        t
    }

    // Go: checker/checker.go:20009 getTypeWithThisArgument
    pub fn get_type_with_this_argument(
        &mut self,
        t: TypeId,
        this_argument: TypeId,
        need_apparent_type: bool,
    ) -> TypeId {
        let mut this_argument = this_argument;
        if self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
            let target = self.ty(t).target();
            let type_parameter_count = self.ty(target).as_interface_type().type_parameters().len();
            let args = {
                let type_arguments = self.type_arguments_of(t);
                (type_parameter_count == type_arguments.len()).then(|| {
                    // PERF: room for the this-argument, and no heap
                    // allocation for up to 8 arguments.
                    let mut args: SmallVec<[TypeId; 8]> =
                        SmallVec::with_capacity(type_arguments.len() + 1);
                    // PERF: a copy loop; `extend_from_slice` calls memmove
                    // and memcpy for a few ids.
                    args.extend(type_arguments.iter().copied());
                    args
                })
            };
            if let Some(mut args) = args {
                if this_argument.is_nil() {
                    this_argument = self.ty(target).as_interface_type().this_type;
                }
                args.push(this_argument);
                return self.create_type_reference(target, &args);
            }
            return t;
        } else if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            // PORT: Go `core.SameMap` + `core.Same` is "no element changed"
            // (`None`) here.
            let count = self.ty(t).types().len();
            let Some(new_types) =
                self.map_stored_types_if_changed(t, count, Checker::type_at, &mut |c, ty| {
                    c.get_type_with_this_argument(ty, this_argument, need_apparent_type)
                })
            else {
                return t;
            };
            return self.get_intersection_type(&new_types);
        }
        if need_apparent_type {
            return self.get_apparent_type(t);
        }
        t
    }
}
