//! Type predicates of signatures.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:2049 getTypePredicateOfSignature
    pub fn get_type_predicate_of_signature(&mut self, sig: SignatureId) -> TypePredicateId {
        if self.sig(sig).resolved_type_predicate.is_nil() {
            let target = self.sig(sig).target;
            let composite = self.sig(sig).composite.clone();
            if target.is_some() {
                let target_type_predicate = self.get_type_predicate_of_signature(target);
                if target_type_predicate.is_some() {
                    let mapper = self.sig(sig).mapper;
                    let p = self.instantiate_type_predicate(target_type_predicate, mapper);
                    self.sig_mut(sig).resolved_type_predicate = p;
                }
            } else if let Some(composite) = composite {
                let p = self.get_union_or_intersection_type_predicate(
                    &composite.signatures,
                    composite.is_union,
                );
                self.sig_mut(sig).resolved_type_predicate = p;
            } else {
                let declaration = self.sig(sig).declaration;
                if declaration.is_some() {
                    let type_node = declaration.type_(self.ast);
                    if type_node.is_some() {
                        if is_type_predicate_node(self.ast, type_node) {
                            let p =
                                self.create_type_predicate_from_type_predicate_node(type_node, sig);
                            self.sig_mut(sig).resolved_type_predicate = p;
                        }
                    } else if is_function_like_declaration(self.ast, declaration)
                        && {
                            let resolved_return_type = self.sig(sig).resolved_return_type;
                            resolved_return_type.is_nil()
                                || self
                                    .ty(resolved_return_type)
                                    .flags
                                    .intersects(TypeFlags::BOOLEAN)
                        }
                        && self.get_parameter_count(sig) > 0
                    {
                        let no_type_predicate = self.no_type_predicate;
                        self.sig_mut(sig).resolved_type_predicate = no_type_predicate; // avoid infinite loop
                        // SUBMILLI INTERVENTION (D-1668): the function is noted
                        // while its predicate is being inferred, as the one that
                        // it has till then, against a loop, is no answer
                        // (`hook_predicate_from_body`, row
                        // `object-assign-record-source`, O-596); Go:
                        // checker/relater.go:getTypePredicateOfSignature
                        let p = self.hook_predicate_from_body(declaration);
                        self.sig_mut(sig).resolved_type_predicate = p;
                    }
                }
            }
            if self.sig(sig).resolved_type_predicate.is_nil() {
                let no_type_predicate = self.no_type_predicate;
                self.sig_mut(sig).resolved_type_predicate = no_type_predicate;
            }
        }
        let resolved = self.sig(sig).resolved_type_predicate;
        if resolved == self.no_type_predicate {
            return TypePredicateId::NIL;
        }
        resolved
    }

    // Go: checker/relater.go:2084 getUnionOrIntersectionTypePredicate
    pub fn get_union_or_intersection_type_predicate(
        &mut self,
        signatures: &[SignatureId],
        is_union: bool,
    ) -> TypePredicateId {
        let mut last = TypePredicateId::NIL;
        let mut types: Vec<TypeId> = Vec::new();
        for &sig in signatures {
            let pred = self.get_type_predicate_of_signature(sig);
            if pred.is_some() {
                // Constituent type predicates must all have matching kinds. We don't create composite type predicates for assertions.
                let kind = self.pred(pred).kind;
                if kind != TypePredicateKind::THIS && kind != TypePredicateKind::IDENTIFIER
                    || last.is_some() && !self.type_predicate_kinds_match(last, pred)
                {
                    return TypePredicateId::NIL;
                }
                last = pred;
                types.push(self.pred(pred).t);
            } else {
                // In composite union signatures we permit and ignore signatures with a return type `false`.
                let mut return_type = TypeId::NIL;
                if is_union {
                    return_type = self.get_return_type_of_signature(sig);
                }
                if return_type != self.false_type && return_type != self.regular_false_type {
                    return TypePredicateId::NIL;
                }
            }
        }
        if last.is_nil() {
            return TypePredicateId::NIL;
        }
        let composite_type =
            self.get_union_or_intersection_type(&types, is_union, UnionReduction::LITERAL);
        let (kind, parameter_name, parameter_index) = {
            let p = self.pred(last);
            (p.kind, p.parameter_name.clone(), p.parameter_index)
        };
        self.new_type_predicate(kind, &parameter_name, parameter_index, composite_type)
    }

    // Go: checker/relater.go:2114 typePredicateKindsMatch
    pub fn type_predicate_kinds_match(&self, a: TypePredicateId, b: TypePredicateId) -> bool {
        let (a, b) = (self.pred(a), self.pred(b));
        a.kind == b.kind && a.parameter_index == b.parameter_index
    }

    // Go: checker/relater.go:2118 createTypePredicateFromTypePredicateNode
    pub fn create_type_predicate_from_type_predicate_node(
        &mut self,
        node: Node,
        signature: SignatureId,
    ) -> TypePredicateId {
        let predicate_type_node = node.type_(self.ast);
        let mut t = TypeId::NIL;
        if predicate_type_node.is_some() {
            t = self.get_type_from_type_node(predicate_type_node);
        }
        let parameter_name = node.parameter_name(self.ast);
        let asserts_modifier = node.asserts_modifier(self.ast);
        if is_this_type_node(self.ast, parameter_name) {
            let kind = if asserts_modifier.is_some() {
                TypePredicateKind::ASSERTS_THIS
            } else {
                TypePredicateKind::THIS
            };
            return self.new_type_predicate(
                kind, "", /*parameterName*/
                0,  /*parameterIndex*/
                t,
            );
        }
        let kind = if asserts_modifier.is_some() {
            TypePredicateKind::ASSERTS_IDENTIFIER
        } else {
            TypePredicateKind::IDENTIFIER
        };
        let name = parameter_name.text(self.ast);
        let name_key = self.ast.names.find(name);
        let index = self
            .sig(signature)
            .parameters
            .iter()
            .position(|&p| Some(self.sym(p).name) == name_key)
            .map_or(-1, |i| i as i32);
        self.new_type_predicate(kind, name, index, t)
    }

    // Go: checker/relater.go:2134 instantiateTypePredicate
    pub fn instantiate_type_predicate(
        &mut self,
        predicate: TypePredicateId,
        mapper: MapperId,
    ) -> TypePredicateId {
        let predicate_type = self.pred(predicate).t;
        let t = self.instantiate_type(predicate_type, mapper);
        if t == predicate_type {
            return predicate;
        }
        let (kind, parameter_name, parameter_index) = {
            let p = self.pred(predicate);
            (p.kind, p.parameter_name.clone(), p.parameter_index)
        };
        self.new_type_predicate(kind, &parameter_name, parameter_index, t)
    }

    // Go: checker/relater.go:2142 newTypePredicate
    pub fn new_type_predicate(
        &mut self,
        kind: TypePredicateKind,
        parameter_name: &str,
        parameter_index: i32,
        t: TypeId,
    ) -> TypePredicateId {
        let id = TypePredicateId(
            u32::try_from(self.type_predicates.len()).expect("type predicate overflow"),
        );
        self.type_predicates.push(TypePredicate {
            kind,
            parameter_index,
            parameter_name: parameter_name.to_string(),
            t,
        });
        id
    }

    // Go: checker/relater.go:2146 isResolvingReturnTypeOfSignature
    pub fn is_resolving_return_type_of_signature(&mut self, signature: SignatureId) -> bool {
        if let Some(composite) = self.sig(signature).composite.clone() {
            for &s in &composite.signatures {
                if self.is_resolving_return_type_of_signature(s) {
                    return true;
                }
            }
        }
        self.sig(signature).resolved_return_type.is_nil()
            && self.find_resolution_cycle_start_index(
                TypeSystemEntity::Signature(signature),
                TypeSystemPropertyName::RESOLVED_RETURN_TYPE,
            ) >= 0
    }
}
