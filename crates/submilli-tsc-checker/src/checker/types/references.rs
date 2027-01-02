//! Type arguments of a reference, and their defaults.

use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    /// Constituent `i` of the union, intersection or template literal type
    /// `t`. These lists never change after the type is created, so a loop can
    /// read them by index across checker calls instead of copying them.
    #[inline]
    pub fn type_at(&self, t: TypeId, i: usize) -> TypeId {
        self.ty(t).types()[i]
    }

    /// Go `core.Map(t.Types(), f)`: maps each constituent of `t` in order,
    /// read in place instead of from a copy of the list.
    pub fn map_constituents(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> TypeId,
    ) -> Vec<TypeId> {
        let count = self.ty(t).types().len();
        // SUBMILLI INTERVENTION (O-130): the members mapped, charged within
        // a charged analysis (`charge_member_tests`); Go: mapTypeWithAlias.
        self.charge_member_tests(count);
        let mut mapped = Vec::with_capacity(count);
        for i in 0..count {
            let u = self.type_at(t, i);
            mapped.push(f(self, u));
        }
        mapped
    }

    /// Go `core.SameMap` + `core.Same` over a type list stored on `owner`
    /// that never changes once set (constituents, resolved type arguments).
    /// `read(c, owner, i)` reads element `i` in place, so the list is copied
    /// only when an element changes. Each element is mapped once, in order.
    /// `None` means no element changed. Callers only read the result as a
    /// slice, so a short list stays on the stack.
    pub fn map_stored_types_if_changed(
        &mut self,
        owner: TypeId,
        count: usize,
        read: fn(&Checker<'a>, TypeId, usize) -> TypeId,
        map: &mut dyn FnMut(&mut Checker, TypeId) -> TypeId,
    ) -> Option<SmallVec<[TypeId; 8]>> {
        for i in 0..count {
            let value = read(self, owner, i);
            let mapped = map(self, value);
            if mapped != value {
                let mut result: SmallVec<[TypeId; 8]> = SmallVec::with_capacity(count);
                result.extend((0..i).map(|j| read(self, owner, j)));
                result.push(mapped);
                for j in i + 1..count {
                    let value = read(self, owner, j);
                    result.push(map(self, value));
                }
                return Some(result);
            }
        }
        None
    }

    /// Go `core.SameMap` + `core.Same` of `instantiateType` over a stored
    /// list that never changes (detached by the caller): each element is
    /// instantiated once, in order, and `None` means no element changed.
    /// The same calls as `map_stored_types_if_changed`, with direct reads.
    pub fn instantiate_types_if_changed(
        &mut self,
        list: &[TypeId],
        m: MapperId,
    ) -> Option<SmallVec<[TypeId; 8]>> {
        for (i, &value) in list.iter().enumerate() {
            let mapped = self.instantiate_type(value, m);
            if mapped != value {
                let mut result: SmallVec<[TypeId; 8]> = SmallVec::with_capacity(list.len());
                // PERF: a push loop; the prefix is short, and
                // `extend_from_slice` calls memmove and memcpy.
                for &value in &list[..i] {
                    result.push(value);
                }
                result.push(mapped);
                for &value in &list[i + 1..] {
                    result.push(self.instantiate_type(value, m));
                }
                return Some(result);
            }
        }
        None
    }

    // Go: checker/checker.go:22390 getTypeArguments
    pub fn get_type_arguments(&mut self, t: TypeId) -> SharedList<TypeId> {
        // SUBMILLI INTERVENTION (D-2242): a type that is no reference has no
        // type arguments, where Go panics: an interface of no type parameter
        // and no `this`, as the global scope renders a class beside a value
        // of its name, is none, where a class of no type parameter is a
        // reference to itself; Go: checker/checker.go:getTypeArguments
        if !self.is_type_reference(t) {
            return SharedList::default();
        }
        if let Some(count) = self.resolve_type_arguments(t) {
            return vec![self.error_type; count].into();
        }
        self.ty(t)
            .as_type_reference()
            .resolved_type_arguments
            .clone()
    }

    /// `get_type_arguments` without a copy of the resolved list. Use it when
    /// the caller only reads the list before its next checker call.
    pub fn type_arguments_of(&mut self, t: TypeId) -> std::borrow::Cow<'_, [TypeId]> {
        // SUBMILLI INTERVENTION (D-2242): as in `get_type_arguments`; Go:
        // checker/checker.go:getTypeArguments
        if !self.is_type_reference(t) {
            return std::borrow::Cow::Borrowed(&[]);
        }
        if let Some(count) = self.resolve_type_arguments(t) {
            return std::borrow::Cow::Owned(vec![self.error_type; count]);
        }
        std::borrow::Cow::Borrowed(&self.ty(t).as_type_reference().resolved_type_arguments[..])
    }

    /// Whether `t` refers to a type at type arguments: the declared type of an
    /// interface of no type parameter and no `this` has the data of a
    /// reference, and no target. (Data of another kind stays the readers'
    /// own invariant.)
    fn is_type_reference(&self, t: TypeId) -> bool {
        self.ty(t)
            .data
            .as_type_reference()
            .is_none_or(|reference| reference.object.target.is_some())
    }

    /// The body of Go `getTypeArguments`. It stores the resolved list on `t`.
    /// When the type arguments circularly reference themselves while they
    /// resolve, it stores nothing and returns the count of error types that
    /// Go returns in place of the list.
    fn resolve_type_arguments(&mut self, t: TypeId) -> Option<usize> {
        // PORT: Go tests `resolvedTypeArguments == nil`. The port stores a
        // non-nil list (`SharedList::non_nil`), also for an empty result where
        // Go stores nil and so resolves again on each call. The result is the
        // same: an empty result has no node (a deferred reference has at
        // least one type argument: see `getTypeFromClassOrInterfaceReference`
        // and `getTypeFromArrayOrTupleTypeNode`), so nothing runs between the
        // push and the pop, and the push finds no cycle.
        if self
            .ty(t)
            .as_type_reference()
            .resolved_type_arguments
            .is_nil()
        {
            let target = self.ty(t).as_type_reference().object.target;
            let type_parameter_count = self.ty(target).as_interface_type().type_parameters().len();
            if !self.push_type_resolution(
                TypeSystemEntity::Type(t),
                TypeSystemPropertyName::RESOLVED_TYPE_ARGUMENTS,
            ) {
                return Some(type_parameter_count);
            }
            let mut type_arguments: Vec<TypeId> = Vec::new();
            let node = self.ty(t).as_type_reference().node;
            if node.is_some() {
                match node.kind(self.ast) {
                    SyntaxKind::TypeReference => {
                        let outer = self
                            .ty(target)
                            .as_interface_type()
                            .outer_type_parameters()
                            .to_vec();
                        let local = self
                            .ty(target)
                            .as_interface_type()
                            .local_type_parameters()
                            .to_vec();
                        type_arguments = outer;
                        let effective = self.get_effective_type_arguments(node, &local);
                        type_arguments.extend(effective);
                    }
                    SyntaxKind::ArrayType => {
                        type_arguments =
                            vec![self.get_type_from_type_node(node.element_type(self.ast))];
                    }
                    SyntaxKind::TupleType => {
                        for e in node.elements(self.ast) {
                            let et = self.get_type_from_type_node(e);
                            type_arguments.push(et);
                        }
                    }
                    _ => panic!("Unhandled case in getTypeArguments"),
                }
            }
            if self.pop_type_resolution() {
                if self
                    .ty(t)
                    .as_type_reference()
                    .resolved_type_arguments
                    .is_nil()
                {
                    let mapper = self.ty(t).as_type_reference().object.mapper;
                    let resolved = self.instantiate_types(&type_arguments, mapper);
                    // constvar1: the instantiation can write the list first.
                    let old = &self.ty(t).as_type_reference().resolved_type_arguments;
                    let changed = !old.is_nil() && old[..] != resolved[..];
                    self.const_type_variable_memo.overwrite(changed);
                    self.ty_mut(t)
                        .as_type_reference_mut()
                        .resolved_type_arguments = SharedList::non_nil(&resolved);
                }
            } else {
                if self
                    .ty(t)
                    .as_type_reference()
                    .resolved_type_arguments
                    .is_nil()
                {
                    let error_type = self.error_type;
                    self.ty_mut(t)
                        .as_type_reference_mut()
                        .resolved_type_arguments =
                        SharedList::non_nil(&vec![error_type; type_parameter_count]);
                }
                let error_node = if node.is_some() {
                    node
                } else {
                    self.current_node
                };
                let target_symbol = self.ty(target).symbol;
                if target_symbol.is_some() {
                    let symbol_string = self.symbol_to_string(target_symbol);
                    self.error(
                        error_node,
                        diag::Type_arguments_for_0_circularly_reference_themselves,
                        args![symbol_string],
                    );
                } else {
                    self.error(
                        error_node,
                        diag::Tuple_type_arguments_circularly_reference_themselves,
                        args![],
                    );
                }
            }
        }
        None
    }

    // Go: checker/checker.go:22430 getEffectiveTypeArguments
    pub fn get_effective_type_arguments(
        &mut self,
        node: Node,
        type_parameters: &[TypeId],
    ) -> Vec<TypeId> {
        let mut type_arguments: Vec<TypeId> = Vec::new();
        for a in node.type_arguments(self.ast) {
            let at = self.get_type_from_type_node(a);
            type_arguments.push(at);
        }
        let min_type_argument_count = self.get_min_type_argument_count(type_parameters);
        self.fill_missing_type_arguments(&type_arguments, type_parameters, min_type_argument_count)
    }

    // Gets the minimum number of type arguments needed to satisfy all non-optional type parameters.
    // Go: checker/checker.go:22435 getMinTypeArgumentCount
    pub fn get_min_type_argument_count(&mut self, type_parameters: &[TypeId]) -> i32 {
        let mut min_type_argument_count: i32 = 0;
        for (i, &type_parameter) in type_parameters.iter().enumerate() {
            if !self.has_type_parameter_default(type_parameter) {
                min_type_argument_count = i as i32 + 1;
            }
        }
        min_type_argument_count
    }

    // Go: checker/checker.go:22445 hasTypeParameterDefault
    pub fn has_type_parameter_default(&self, t: TypeId) -> bool {
        let symbol = self.ty(t).symbol;
        symbol.is_some()
            && self.sym(symbol).declarations.iter().any(|&d| {
                is_type_parameter_declaration(self.ast, d) && d.default_type(self.ast).is_some()
            })
    }

    // Go: checker/checker.go:22451 fillMissingTypeArguments
    pub fn fill_missing_type_arguments(
        &mut self,
        type_arguments: &[TypeId],
        type_parameters: &[TypeId],
        min_type_argument_count: i32,
    ) -> Vec<TypeId> {
        let num_type_parameters = type_parameters.len();
        if num_type_parameters == 0 {
            return Vec::new();
        }
        let num_type_arguments = type_arguments.len();
        if num_type_arguments < num_type_parameters {
            let mut result = vec![TypeId::NIL; num_type_parameters];
            // PORT: Go `copy` copies min(len(dst), len(src)) elements.
            let copied = num_type_arguments.min(num_type_parameters);
            result[..copied].copy_from_slice(&type_arguments[..copied]);
            // Map invalid forward references in default types to the error type
            for i in num_type_arguments..num_type_parameters {
                result[i] = self.error_type;
            }
            let base_default_type = self.get_default_type_argument_type();
            for i in num_type_arguments..num_type_parameters {
                let default_type = self.get_default_from_type_parameter(type_parameters[i]);

                if default_type.is_some() {
                    // PORT: Go's mapper shares the `result` backing array, so a
                    // mapper kept by a lazily resolved instantiation sees later
                    // writes. `new_type_mapper` copies the targets here.
                    let m = self.new_type_mapper(type_parameters, &result);
                    result[i] = self.instantiate_type(default_type, m);
                } else {
                    result[i] = base_default_type;
                }
            }
            return result;
        }
        type_arguments.to_vec()
    }

    // Go: checker/checker.go:22483 getDefaultTypeArgumentType
    pub fn get_default_type_argument_type(&self) -> TypeId {
        self.unknown_type
    }

    // Gets the default type for a type parameter. If the type parameter is the result of an instantiation,
    // this gets the instantiated default type of its target. If the type parameter has no default type or
    // the default is circular, `undefined` is returned.
    // Go: checker/checker.go:22493 getDefaultFromTypeParameter
    pub fn get_default_from_type_parameter(&mut self, t: TypeId) -> TypeId {
        if !self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return TypeId::NIL;
        }
        let default_type = self.get_resolved_type_parameter_default(t);
        if default_type != self.no_constraint_type && default_type != self.circular_constraint_type
        {
            return default_type;
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:22504 getResolvedTypeParameterDefault
    pub fn get_resolved_type_parameter_default(&mut self, t: TypeId) -> TypeId {
        let resolved_default_type = self.ty(t).as_type_parameter().resolved_default_type;
        // PERF: portonly1 item 6. Go reads `d.resolvedDefaultType` once
        // (checker.go:22467) and returns it when it is set and not the
        // resolving marker; the port read the type data again at the end.
        if resolved_default_type.is_some() && resolved_default_type != self.resolving_default_type {
            return resolved_default_type;
        }
        if resolved_default_type.is_nil() {
            let target = self.ty(t).as_type_parameter().target;
            if target.is_some() {
                let target_default = self.get_resolved_type_parameter_default(target);
                if target_default.is_some() {
                    let mapper = self.ty(t).as_type_parameter().mapper;
                    let instantiated = self.instantiate_type(target_default, mapper);
                    self.ty_mut(t).as_type_parameter_mut().resolved_default_type = instantiated;
                } else {
                    let no_constraint_type = self.no_constraint_type;
                    self.ty_mut(t).as_type_parameter_mut().resolved_default_type =
                        no_constraint_type;
                }
            } else {
                // To block recursion, set the initial value to the resolvingDefaultType.
                let resolving_default_type = self.resolving_default_type;
                self.ty_mut(t).as_type_parameter_mut().resolved_default_type =
                    resolving_default_type;
                let mut default_type = self.no_constraint_type;
                let symbol = self.ty(t).symbol;
                if symbol.is_some() {
                    let mut default_declaration = Node::NIL;
                    for &decl in &self.sym(symbol).declarations {
                        if is_type_parameter_declaration(self.ast, decl) {
                            let d = decl.default_type(self.ast);
                            if d.is_some() {
                                default_declaration = d;
                                break;
                            }
                        }
                    }
                    if default_declaration.is_some() {
                        default_type = self.get_type_from_type_node(default_declaration);
                    }
                }
                if self.ty(t).as_type_parameter().resolved_default_type
                    == self.resolving_default_type
                {
                    // If we have not been called recursively, set the correct default type.
                    self.ty_mut(t).as_type_parameter_mut().resolved_default_type = default_type;
                }
            }
        } else if resolved_default_type == self.resolving_default_type {
            // If we are called recursively for this type parameter, mark the default as circular.
            let circular_constraint_type = self.circular_constraint_type;
            self.ty_mut(t).as_type_parameter_mut().resolved_default_type = circular_constraint_type;
        }
        self.ty(t).as_type_parameter().resolved_default_type
    }

    // Go: checker/checker.go:22541 getDefaultOrUnknownFromTypeParameter
    pub fn get_default_or_unknown_from_type_parameter(&mut self, t: TypeId) -> TypeId {
        let result = self.get_default_from_type_parameter(t);
        if result.is_some() {
            result
        } else {
            self.unknown_type
        }
    }
}
