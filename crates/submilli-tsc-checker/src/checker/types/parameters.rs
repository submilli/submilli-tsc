//! Parameter counts and types at a position of a signature.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Return the number of parameters in a signature. The rest parameter, if present, counts as one
    // parameter. For example, the parameter count of (x: number, y: number, ...z: string[]) is 3 and
    // the parameter count of (x: number, ...args: [number, ...string[], boolean])) is also 3. In the
    // latter example, the effective rest type is [...string[], boolean].
    // Go: checker/relater.go:1726 getParameterCount
    pub fn get_parameter_count(&mut self, signature: SignatureId) -> i32 {
        let length = self.sig(signature).parameters.len() as i32;
        if self.signature_has_rest_parameter(signature) {
            let last = self.sig(signature).parameters[(length - 1) as usize];
            let rest_type = self.get_type_of_symbol(last);
            if self.is_tuple_type(rest_type) {
                let tuple = self.target_tuple_type(rest_type);
                return length + tuple.fixed_length
                    - if tuple.combined_flags.intersects(ElementFlags::VARIABLE) {
                        0
                    } else {
                        1
                    };
            }
        }
        length
    }

    // Go: checker/relater.go:1737 getMinArgumentCount
    pub fn get_min_argument_count(&mut self, signature: SignatureId) -> i32 {
        self.get_min_argument_count_ex(signature, MinArgumentCountFlags::NONE)
    }

    // Go: checker/relater.go:1741 getMinArgumentCountEx
    pub fn get_min_argument_count_ex(
        &mut self,
        signature: SignatureId,
        flags: MinArgumentCountFlags,
    ) -> i32 {
        let void_is_non_optional = flags & MinArgumentCountFlags::VOID_IS_NON_OPTIONAL;
        if void_is_non_optional.0 != 0 || self.sig(signature).resolved_min_argument_count == -1 {
            let mut min_argument_count: i32 = -1;
            if self.signature_has_rest_parameter(signature) {
                let parameters_len = self.sig(signature).parameters.len();
                let last = self.sig(signature).parameters[parameters_len - 1];
                let rest_type = self.get_type_of_symbol(last);
                if self.is_tuple_type(rest_type) {
                    let tuple = self.target_tuple_type(rest_type);
                    let first_optional_index: i32 = tuple
                        .element_infos
                        .iter()
                        .position(|info| !info.flags.intersects(ElementFlags::REQUIRED))
                        .map_or(-1, |i| i as i32);
                    let mut required_count = first_optional_index;
                    if first_optional_index < 0 {
                        required_count = tuple.fixed_length;
                    }
                    if required_count > 0 {
                        min_argument_count = parameters_len as i32 - 1 + required_count;
                    }
                }
            }
            if min_argument_count == -1 {
                min_argument_count = self.sig(signature).min_argument_count;
            }
            if void_is_non_optional.0 != 0 {
                return min_argument_count;
            }
            let mut i = min_argument_count - 1;
            while i >= 0 {
                let t = self.get_type_at_position(signature, i);
                if !self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
                    c.ty(t).flags.intersects(TypeFlags::VOID)
                }) {
                    break;
                }
                min_argument_count = i;
                i -= 1;
            }
            self.sig_mut(signature).resolved_min_argument_count = min_argument_count;
        }
        self.sig(signature).resolved_min_argument_count
    }

    // Go: checker/relater.go:1782 hasEffectiveRestParameter
    pub fn has_effective_rest_parameter(&mut self, signature: SignatureId) -> bool {
        if self.signature_has_rest_parameter(signature) {
            let parameters_len = self.sig(signature).parameters.len();
            let last = self.sig(signature).parameters[parameters_len - 1];
            let rest_type = self.get_type_of_symbol(last);
            return !self.is_tuple_type(rest_type)
                || self
                    .target_tuple_type(rest_type)
                    .combined_flags
                    .intersects(ElementFlags::VARIABLE);
        }
        false
    }

    // Go: checker/relater.go:1790 getTypeAtPosition
    pub fn get_type_at_position(&mut self, signature: SignatureId, pos: i32) -> TypeId {
        let t = self.try_get_type_at_position(signature, pos);
        if t.is_some() {
            return t;
        }
        self.any_type
    }

    // Go: checker/relater.go:1798 tryGetTypeAtPosition
    pub fn try_get_type_at_position(&mut self, signature: SignatureId, pos: i32) -> TypeId {
        let param_count = self.sig(signature).parameters.len() as i32
            - if self.signature_has_rest_parameter(signature) {
                1
            } else {
                0
            };
        if pos < param_count {
            // PORT: Go indexes with the int `pos`, so a negative one (an API
            // argument index) panics with the runtime text.
            if pos < 0 {
                crate::core::go_panic(format!("runtime error: index out of range [{pos}]"));
            }
            let parameter = self.sig(signature).parameters[pos as usize];
            return self.get_type_of_parameter(parameter);
        }
        if self.signature_has_rest_parameter(signature) {
            // We want to return the value undefined for an out of bounds parameter position,
            // so we need to check bounds here before calling getIndexedAccessType (which
            // otherwise would return the type 'undefined').
            let rest_parameter = self.sig(signature).parameters[param_count as usize];
            let rest_type = self.get_type_of_symbol(rest_parameter);
            let index = pos - param_count;
            if !self.is_tuple_type(rest_type)
                || self
                    .target_tuple_type(rest_type)
                    .combined_flags
                    .intersects(ElementFlags::VARIABLE)
                || index < self.target_tuple_type(rest_type).fixed_length
            {
                let index_type = self.get_number_literal_type(crate::jsnum::Number(index as f64));
                return self.get_indexed_access_type(rest_type, index_type);
            }
        }
        TypeId::NIL
    }

    // Return the rest type at the given position, transforming `any[]` into just `any`. We do this because
    // in signatures we want `any[]` in a rest position to be compatible with anything, but `any[]` isn't
    // assignable to tuple types with required elements.
    // Go: checker/relater.go:1819 getRestOrAnyTypeAtPosition
    pub fn get_rest_or_any_type_at_position(&mut self, source: SignatureId, pos: i32) -> TypeId {
        let rest_type = self.get_rest_type_at_position(source, pos, false);
        if rest_type.is_some() {
            let element_type = self.get_element_type_of_array_type(rest_type);
            if element_type.is_some() && self.is_type_any(element_type) {
                return self.any_type;
            }
        }
        rest_type
    }

    // Go: checker/relater.go:1829 getRestTypeAtPosition
    pub fn get_rest_type_at_position(
        &mut self,
        source: SignatureId,
        pos: i32,
        readonly: bool,
    ) -> TypeId {
        let parameter_count = self.get_parameter_count(source);
        let min_argument_count = self.get_min_argument_count(source);
        let rest_type = self.get_effective_rest_type(source);
        if rest_type.is_some() && pos >= parameter_count - 1 {
            if pos == parameter_count - 1 {
                return rest_type;
            } else {
                let number_type = self.number_type;
                let element_type = self.get_indexed_access_type(rest_type, number_type);
                return self.create_array_type(element_type);
            }
        }
        let length = parameter_count - pos;
        if length <= 0 {
            return self.create_tuple_type_ex(&[], &[], readonly);
        }
        let length = length as usize;
        let mut types: Vec<TypeId> = vec![TypeId::NIL; length];
        let mut infos: Vec<TupleElementInfo> = vec![TupleElementInfo::default(); length];
        for i in 0..length {
            let flags: ElementFlags;
            let position = i as i32 + pos;
            if rest_type.is_nil() || i < length - 1 {
                types[i] = self.get_type_at_position(source, position);
                flags = if position < min_argument_count {
                    ElementFlags::REQUIRED
                } else {
                    ElementFlags::OPTIONAL
                };
            } else {
                types[i] = rest_type;
                flags = ElementFlags::VARIADIC;
            }
            let labeled_declaration = self.get_nameable_declaration_at_position(source, position);
            infos[i] = TupleElementInfo {
                flags,
                labeled_declaration,
            };
        }
        self.create_tuple_type_ex(&types, &infos, readonly)
    }
    // Go: checker/relater.go:1860 getNameableDeclarationAtPosition
    pub fn get_nameable_declaration_at_position(
        &mut self,
        signature: SignatureId,
        pos: i32,
    ) -> Node {
        let parameters = self.sig(signature).parameters.clone();
        let param_count = parameters.len() as i32
            - if self.signature_has_rest_parameter(signature) {
                1
            } else {
                0
            };
        if pos < param_count {
            let decl = self.sym(parameters[pos as usize]).value_declaration;
            if decl.is_some() && self.is_valid_declaration_for_tuple_label(decl) {
                return decl;
            }
            return Node::NIL;
        }
        if self.signature_has_rest_parameter(signature) {
            let rest_parameter = parameters[param_count as usize];
            let rest_type = self.get_type_of_symbol(rest_parameter);
            if self.is_tuple_type(rest_type) {
                let element_infos = self.target_tuple_type(rest_type).element_infos.clone();
                let index = pos - param_count;
                if (index as usize) < element_infos.len() {
                    return element_infos[index as usize].labeled_declaration;
                }
                return Node::NIL;
            }
            let value_declaration = self.sym(rest_parameter).value_declaration;
            if value_declaration.is_some()
                && self.is_valid_declaration_for_tuple_label(value_declaration)
            {
                return value_declaration;
            }
        }
        Node::NIL
    }

    // Go: checker/relater.go:1887 isValidDeclarationForTupleLabel
    pub fn is_valid_declaration_for_tuple_label(&self, d: Node) -> bool {
        is_named_tuple_member(self.ast, d)
            || is_parameter_declaration(self.ast, d)
                && d.name(self.ast).is_some()
                && is_identifier(self.ast, d.name(self.ast))
    }

    // Go: checker/relater.go:1891 getNonArrayRestType
    pub fn get_non_array_rest_type(&mut self, signature: SignatureId) -> TypeId {
        let rest_type = self.get_effective_rest_type(signature);
        if rest_type.is_some() && !self.is_array_type(rest_type) && !self.is_type_any(rest_type) {
            return rest_type;
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:1899 getEffectiveRestType
    pub fn get_effective_rest_type(&mut self, signature: SignatureId) -> TypeId {
        if self.signature_has_rest_parameter(signature) {
            let last = *self
                .sig(signature)
                .parameters
                .last()
                .expect("rest parameter");
            let rest_type = self.get_type_of_symbol(last);
            if !self.is_tuple_type(rest_type) {
                if self.is_type_any(rest_type) {
                    return self.any_array_type;
                }
                return rest_type;
            }
            let (combined_flags, fixed_length) = {
                let tuple = self.target_tuple_type(rest_type);
                (tuple.combined_flags, tuple.fixed_length)
            };
            if combined_flags.intersects(ElementFlags::VARIABLE) {
                return self.slice_tuple_type(rest_type, fixed_length, 0);
            }
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:1915 sliceTupleType
    pub fn slice_tuple_type(&mut self, t: TypeId, index: i32, end_skip_count: i32) -> TypeId {
        let fixed_length = self.target_tuple_type(t).fixed_length;
        let end_index = self.get_type_reference_arity(t) - end_skip_count.max(0);
        if index > fixed_length {
            let rest_array_type = self.get_rest_array_type_of_tuple_type(t);
            if rest_array_type.is_some() {
                return rest_array_type;
            }
            return self.create_tuple_type(&[]);
        }
        if index >= end_index {
            return self.create_tuple_type(&[]);
        }
        let type_arguments = self.get_type_arguments(t);
        let element_infos =
            self.target_tuple_type(t).element_infos[index as usize..end_index as usize].to_vec();
        self.create_tuple_type_ex(
            &type_arguments[index as usize..end_index as usize],
            &element_infos,
            false, /*readonly*/
        )
    }

    // Go: checker/relater.go:1930 getKnownKeysOfTupleType
    pub fn get_known_keys_of_tuple_type(&mut self, t: TypeId) -> TypeId {
        let fixed_length = self.target_tuple_type(t).fixed_length;
        let mut keys: Vec<TypeId> = Vec::with_capacity(fixed_length as usize + 1);
        for i in 0..fixed_length {
            keys.push(self.get_string_literal_type(&i.to_string()));
        }
        let array_type = if self.target_tuple_type(t).readonly {
            self.global_readonly_array_type
        } else {
            self.global_array_type
        };
        keys.push(self.get_index_type(array_type));
        self.get_union_type(&keys)
    }

    // Go: checker/relater.go:1940 getRestArrayTypeOfTupleType
    pub fn get_rest_array_type_of_tuple_type(&mut self, t: TypeId) -> TypeId {
        let rest_type = self.get_rest_type_of_tuple_type(t);
        if rest_type.is_some() {
            return self.create_array_type(rest_type);
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:1947 getThisTypeOfSignature
    pub fn get_this_type_of_signature(&mut self, signature: SignatureId) -> TypeId {
        let this_parameter = self.sig(signature).this_parameter;
        if this_parameter.is_some() {
            return self.get_type_of_symbol(this_parameter);
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:1954 isInstantiatedGenericParameter
    pub fn is_instantiated_generic_parameter(&mut self, signature: SignatureId, pos: i32) -> bool {
        let target = self.sig(signature).target;
        if target.is_nil() {
            return false;
        }
        let t = self.try_get_type_at_position(target, pos);
        t.is_some() && self.is_generic_type(t)
    }

    // Go: checker/relater.go:1962 getParameterNameAtPosition
    pub fn get_parameter_name_at_position(&mut self, signature: SignatureId, pos: i32) -> String {
        let parameters = self.sig(signature).parameters.clone();
        let param_count = parameters.len() as i32
            - if self.signature_has_rest_parameter(signature) {
                1
            } else {
                0
            };
        if pos < param_count {
            return self
                .ast
                .names
                .text(&self.sym(parameters[pos as usize]).name)
                .to_string();
        }
        let rest_parameter = parameters[param_count as usize];
        let rest_type = self.get_type_of_symbol(rest_parameter);
        if self.is_tuple_type(rest_type) {
            let index = pos - param_count;
            let element_info = self.target_tuple_type(rest_type).element_infos[index as usize];
            return self.get_tuple_element_label(element_info, rest_parameter, index);
        }
        self.ast
            .names
            .text(&self.sym(rest_parameter).name)
            .to_string()
    }

    // Go: checker/relater.go:1976 getTupleElementLabel
    pub fn get_tuple_element_label(
        &self,
        element_info: TupleElementInfo,
        rest_symbol: SymbolId,
        index: i32,
    ) -> String {
        if element_info.labeled_declaration.is_some() {
            return element_info
                .labeled_declaration
                .name(self.ast)
                .text(self.ast)
                .to_string();
        }
        if rest_symbol.is_some() {
            let value_declaration = self.sym(rest_symbol).value_declaration;
            if value_declaration.is_some() && is_parameter_declaration(self.ast, value_declaration)
            {
                return self.get_tuple_element_label_from_binding_element(
                    value_declaration,
                    index,
                    element_info.flags,
                );
            }
        }
        let root_name = if rest_symbol.is_some() {
            self.ast.names.text(&self.sym(rest_symbol).name).to_string()
        } else {
            "arg".to_string()
        };
        root_name + "_" + &index.to_string()
    }

    // Go: checker/relater.go:1992 getTupleElementLabelFromBindingElement
    pub fn get_tuple_element_label_from_binding_element(
        &self,
        node: Node,
        index: i32,
        element_flags: ElementFlags,
    ) -> String {
        if node.name(self.ast).is_some() {
            match node.name(self.ast).kind(self.ast) {
                SyntaxKind::Identifier => {
                    let name = node.name(self.ast).text(self.ast).to_string();
                    if has_dot_dot_dot_token(self.ast, node) {
                        // given
                        //   (...[x, y, ...z]: [number, number, ...number[]]) => ...
                        // this produces
                        //   (x: number, y: number, ...z: number[]) => ...
                        // which preserves rest elements of 'z'

                        // given
                        //   (...[x, y, ...z]: [number, number, ...[...number[], number]]) => ...
                        // this produces
                        //   (x: number, y: number, ...z: number[], z_1: number) => ...
                        // which preserves rest elements of z but gives distinct numbers to fixed elements of 'z'
                        if element_flags.intersects(ElementFlags::VARIABLE) {
                            return name;
                        }
                        return name + "_" + &index.to_string();
                    }
                    // given
                    //   (...[x]: [number]) => ...
                    // this produces
                    //   (x: number) => ...
                    // which preserves fixed elements of 'x'

                    // given
                    //   (...[x]: ...number[]) => ...
                    // this produces
                    //   (x_0: number) => ...
                    // which which numbers fixed elements of 'x' whose tuple element type is variable
                    if element_flags.intersects(ElementFlags::FIXED) {
                        return name;
                    }
                    return name + "_n";
                }
                SyntaxKind::ArrayBindingPattern => {
                    if has_dot_dot_dot_token(self.ast, node) {
                        let elements = node.name(self.ast).elements(self.ast);
                        let last_element = if elements.is_empty() {
                            Node::NIL
                        } else {
                            elements.get(elements.len() - 1)
                        };
                        let last_element_is_binding_element_rest = last_element.is_some()
                            && is_binding_element(self.ast, last_element)
                            && has_dot_dot_dot_token(self.ast, last_element);
                        let element_count = elements.len() as i32
                            - if last_element_is_binding_element_rest {
                                1
                            } else {
                                0
                            };
                        if index < element_count {
                            let element = elements.get(index as usize);
                            if is_binding_element(self.ast, element) {
                                return self.get_tuple_element_label_from_binding_element(
                                    element,
                                    index,
                                    element_flags,
                                );
                            }
                        } else if last_element_is_binding_element_rest {
                            return self.get_tuple_element_label_from_binding_element(
                                last_element,
                                index - element_count,
                                element_flags,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        "arg_".to_string() + &index.to_string()
    }
}
