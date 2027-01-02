//! Resolves a type node to a type (`get_type_from_type_node`) with type aliases and
//! references. Checks of type nodes are `checker/declarations/type_nodes.rs`.

use crate::checker::work::SCANNED_PER_STEP;
use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:23325 tryGetTypeFromTypeNode
    pub fn try_get_type_from_type_node(&mut self, node: Node) -> TypeId {
        let type_node = node.type_(self.ast);
        if type_node.is_some() {
            return self.get_type_from_type_node(type_node);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:23333 getTypeFromTypeNode
    pub fn get_type_from_type_node(&mut self, node: Node) -> TypeId {
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return self.error_type;
        }
        let t = self.get_type_from_type_node_worker(node);
        self.get_conditional_flow_type_of_type(t, node)
    }

    // Go: checker/checker.go:23337 getTypeFromTypeNodeWorker
    pub fn get_type_from_type_node_worker(&mut self, node: Node) -> TypeId {
        match node.kind(self.ast) {
            SyntaxKind::AnyKeyword | SyntaxKind::JsDocAllType => self.any_type,
            SyntaxKind::JsDocNonNullableType => self.get_type_from_type_node(node.type_(self.ast)),
            SyntaxKind::JsDocNullableType => {
                let t = self.get_type_from_type_node(node.type_(self.ast));
                if self.strict_null_checks {
                    self.get_nullable_type(t, TypeFlags::NULL)
                } else {
                    t
                }
            }
            SyntaxKind::JsDocVariadicType => {
                let t = self.get_type_from_type_node(node.type_(self.ast));
                self.create_array_type(t)
            }
            SyntaxKind::JsDocOptionalType => {
                let t = self.get_type_from_type_node(node.type_(self.ast));
                self.add_optionality(t)
            }
            SyntaxKind::UnknownKeyword => self.unknown_type,
            SyntaxKind::StringKeyword => self.string_type,
            SyntaxKind::NumberKeyword => self.number_type,
            SyntaxKind::BigIntKeyword => self.bigint_type,
            SyntaxKind::BooleanKeyword => self.boolean_type,
            SyntaxKind::SymbolKeyword => self.es_symbol_type,
            SyntaxKind::VoidKeyword => self.void_type,
            SyntaxKind::UndefinedKeyword => self.undefined_type,
            SyntaxKind::NullKeyword => self.null_type,
            SyntaxKind::NeverKeyword => self.never_type,
            SyntaxKind::ObjectKeyword => self.non_primitive_type,
            SyntaxKind::IntrinsicKeyword => self.intrinsic_marker_type,
            SyntaxKind::ThisType | SyntaxKind::ThisKeyword => {
                self.get_type_from_this_type_node(node)
            }
            SyntaxKind::LiteralType => self.get_type_from_literal_type_node(node),
            SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments => {
                self.get_type_from_type_reference(node)
            }
            SyntaxKind::TypePredicate => {
                if node.asserts_modifier(self.ast).is_some() {
                    return self.void_type;
                }
                self.boolean_type
            }
            SyntaxKind::TypeQuery => self.get_type_from_type_query_node(node),
            SyntaxKind::ArrayType | SyntaxKind::TupleType => {
                self.get_type_from_array_or_tuple_type_node(node)
            }
            SyntaxKind::OptionalType => self.get_type_from_optional_type_node(node),
            SyntaxKind::UnionType => self.get_type_from_union_type_node(node),
            SyntaxKind::IntersectionType => self.get_type_from_intersection_type_node(node),
            SyntaxKind::NamedTupleMember => self.get_type_from_named_tuple_type_node(node),
            SyntaxKind::ParenthesizedType => self.get_type_from_type_node(node.type_(self.ast)),
            SyntaxKind::RestType => self.get_type_from_rest_type_node(node),
            SyntaxKind::FunctionType | SyntaxKind::ConstructorType | SyntaxKind::TypeLiteral => {
                self.get_type_from_type_literal_or_function_or_constructor_type_node(node)
            }
            SyntaxKind::TypeOperator => self.get_type_from_type_operator_node(node),
            SyntaxKind::IndexedAccessType => self.get_type_from_indexed_access_type_node(node),
            SyntaxKind::TemplateLiteralType => self.get_type_from_template_type_node(node),
            SyntaxKind::MappedType => self.get_type_from_mapped_type_node(node),
            SyntaxKind::ConditionalType => self.get_type_from_conditional_type_node(node),
            SyntaxKind::InferType => self.get_type_from_infer_type_node(node),
            SyntaxKind::ImportType => self.get_type_from_import_type_node(node),
            _ => self.error_type,
        }
    }

    // Go: checker/checker.go:23426 getTypeFromThisTypeNode
    pub fn get_type_from_this_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let t = self.get_this_type(node);
            self.type_node_links.get(node).resolved_type = t;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:23434 getThisType
    pub fn get_this_type(&mut self, node: Node) -> TypeId {
        let container = get_this_container(
            self.ast, node,  /*includeArrowFunctions*/
            false, /*includeClassComputedPropertyName*/
            false,
        );
        if container.is_some() {
            let parent = container.parent(self.ast);
            if parent.is_some()
                && (is_class_like(self.ast, parent) || is_interface_declaration(self.ast, parent))
            {
                if !is_static(self.ast, container)
                    && (!is_constructor_declaration(self.ast, container)
                        || is_node_descendant_of(self.ast, node, container.body(self.ast)))
                {
                    let symbol = self.get_symbol_of_declaration(parent);
                    let declared = self.get_declared_type_of_class_or_interface(symbol);
                    let this_type = self.ty(declared).as_interface_type().this_type;
                    return if this_type.is_some() {
                        this_type
                    } else {
                        self.error_type
                    };
                }
            }
        }
        self.error(
            node,
            diag::A_this_type_is_available_only_in_a_non_static_member_of_a_class_or_interface,
            args![],
        );
        self.error_type
    }

    // Go: checker/checker.go:23448 getTypeFromLiteralTypeNode
    pub fn get_type_from_literal_type_node(&mut self, node: Node) -> TypeId {
        if node.literal(self.ast).kind(self.ast) == SyntaxKind::NullKeyword {
            return self.null_type;
        }
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let t = self.check_expression(node.literal(self.ast));
            let resolved = self.get_regular_type_of_literal_type(t);
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:23459 getTypeFromTypeLiteralOrFunctionOrConstructorTypeNode
    pub fn get_type_from_type_literal_or_function_or_constructor_type_node(
        &mut self,
        node: Node,
    ) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            // Deferred resolution of members is handled by resolveObjectTypeMembers
            let alias = self.get_alias_for_type_node(node);
            let sym = node.symbol(self.ast);
            let resolved = if sym.is_nil() || {
                let members = self.get_members_of_symbol(sym);
                self.symbols.len(members) == 0 && alias.is_none()
            } {
                self.empty_type_literal_type
            } else {
                let t = self.new_object_type(ObjectFlags::ANONYMOUS, node.symbol(self.ast));
                self.ty_mut(t).alias = alias;
                t
            };
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:23475 getTypeFromIndexedAccessTypeNode
    pub fn get_type_from_indexed_access_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let object_type = self.get_type_from_type_node(node.object_type(self.ast));
            let index_type = self.get_type_from_type_node(node.index_type(self.ast));
            let potential_alias = self.get_alias_for_type_node(node);
            let resolved = self.get_indexed_access_type_ex(
                object_type,
                index_type,
                AccessFlags::NONE,
                node,
                potential_alias,
            );
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:23486 getTypeFromTypeOperatorNode
    pub fn get_type_from_type_operator_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let arg_type = node.type_(self.ast);
            let resolved = match node.operator(self.ast) {
                SyntaxKind::KeyOfKeyword => {
                    let t = self.get_type_from_type_node(arg_type);
                    self.get_index_type(t)
                }
                SyntaxKind::UniqueKeyword => {
                    if arg_type.kind(self.ast) == SyntaxKind::SymbolKeyword {
                        self.get_es_symbol_like_type_for_node(walk_up_parenthesized_types(
                            self.ast,
                            node.parent(self.ast),
                        ))
                    } else {
                        self.error_type
                    }
                }
                SyntaxKind::ReadonlyKeyword => self.get_type_from_type_node(arg_type),
                _ => panic!("Unhandled case in getTypeFromTypeOperatorNode"),
            };
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:23508 getESSymbolLikeTypeForNode
    pub fn get_es_symbol_like_type_for_node(&mut self, node: Node) -> TypeId {
        if is_valid_es_symbol_declaration(self.ast, node) {
            let symbol = self.get_symbol_of_node(node);
            if symbol.is_some() {
                let mut unique_type = self
                    .unique_es_symbol_types
                    .get(&symbol)
                    .copied()
                    .unwrap_or_default();
                if unique_type.is_nil() {
                    let mut b = String::new();
                    b.push_str(INTERNAL_SYMBOL_NAME_PREFIX);
                    b.push('@');
                    b.push_str(self.ast.names.text(&self.sym(symbol).name));
                    b.push('@');
                    b.push_str(&get_symbol_id(&self.symbols, symbol).to_string());
                    unique_type = self.new_unique_es_symbol_type(symbol, &b);
                    self.unique_es_symbol_types.insert(symbol, unique_type);
                }
                return unique_type;
            }
        }
        self.es_symbol_type
    }

    // Go: checker/checker.go:23529 getTypeFromTypeReference
    pub fn get_type_from_type_reference(&mut self, node: Node) -> TypeId {
        // PORT: a cache hit reads the links once. The miss path stores the
        // result and returns it, which is what Go reads back from the links.
        let cached = self.type_node_links.get(node).resolved_type;
        if cached.is_nil() {
            // Cache both the resolved symbol and the resolved type. The resolved symbol is needed when we check the
            // type reference in checkTypeReferenceNode.
            // handle LS queries on the `const` in `x as const` by resolving to the type of `x`
            let resolved = if is_const_type_reference(self.ast, node)
                && is_assertion_expression(self.ast, node.parent(self.ast))
            {
                self.check_expression_cached(node.parent(self.ast).expression(self.ast))
            } else {
                let t = self.get_intended_type_from_js_doc_type_reference(node);
                if t.is_some() {
                    t
                } else {
                    let symbol = self.get_symbol_from_type_reference(node);
                    let t = self.get_type_reference_type(node, symbol);
                    self.get_distributed_type_parameter(node, t)
                }
            };
            self.type_node_links.get(node).resolved_type = resolved;
            return resolved;
        }
        cached
    }

    // Go: checker/checker.go:23546 getDistributedTypeParameter
    pub fn get_distributed_type_parameter(&mut self, node: Node, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER)
            && !self.ty(t).as_type_parameter().is_distributed
        {
            let mut n = node.parent(self.ast);
            while n.is_some() && !is_statement(self.ast, n) {
                if is_conditional_type_node(self.ast, n) {
                    let check_type_node = n.check_type(self.ast);
                    if is_simple_identifier_type_reference(self.ast, check_type_node)
                        && self.get_symbol_from_type_reference(check_type_node) == self.ty(t).symbol
                    {
                        // If node is contained in a distributive conditional type for the given type parameter,
                        // return the distributed form of the type parameter.
                        return self.get_distributed_type_from_type_parameter(t);
                    }
                }
                n = n.parent(self.ast);
            }
        }
        t
    }

    // Go: checker/checker.go:23561 getDistributedTypeFromTypeParameter
    pub fn get_distributed_type_from_type_parameter(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).as_type_parameter().distributed_type.is_nil() {
            let symbol = self.ty(t).symbol;
            let distributed_type = self.new_type_parameter(symbol);
            self.ty_mut(t).as_type_parameter_mut().distributed_type = distributed_type;
            let tp = self.ty_mut(distributed_type).as_type_parameter_mut();
            tp.is_distributed = true;
            tp.constraint = t;
        }
        self.ty(t).as_type_parameter().distributed_type
    }

    // Go: checker/checker.go:23571 getNonDistributedTypeParameter
    // PORT: a Go package function; a `Checker` method here because it reads
    // the type arena.
    pub fn get_non_distributed_type_parameter(&self, t: TypeId) -> TypeId {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::TYPE_PARAMETER) && ty.as_type_parameter().is_distributed {
            return ty.as_type_parameter().constraint;
        }
        t
    }

    // Go: checker/checker.go:23582 getIntendedTypeFromJSDocTypeReference
    pub fn get_intended_type_from_js_doc_type_reference(&mut self, node: Node) -> TypeId {
        if node.flags(self.ast).intersects(NodeFlags::JS_DOC)
            && is_type_reference_node(self.ast, node)
        {
            let type_name = node.type_name(self.ast);
            if is_identifier(self.ast, type_name) {
                let type_args = node.type_arguments(self.ast);
                match type_name.text(self.ast) {
                    "String" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.string_type;
                    }
                    "Number" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.number_type;
                    }
                    "BigInt" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.bigint_type;
                    }
                    "Boolean" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.boolean_type;
                    }
                    "Void" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.void_type;
                    }
                    "Undefined" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.undefined_type;
                    }
                    "Null" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.null_type;
                    }
                    "Function" | "function" => {
                        self.check_no_type_arguments(node, SymbolId::NIL);
                        return self.global_function_type;
                    }
                    "array" => {
                        if type_args.is_empty() && !self.no_implicit_any {
                            return self.any_array_type;
                        }
                    }
                    "promise" => {
                        if type_args.is_empty() && !self.no_implicit_any {
                            let any_type = self.any_type;
                            return self.create_promise_type(any_type);
                        }
                    }
                    "Object" => {
                        if type_args.len() == 2 {
                            let record_symbol = self.get_global_record_symbol();
                            if record_symbol.is_some() {
                                let index_type = self.get_type_from_type_node(type_args.get(0));
                                if self.is_valid_index_key_type(index_type) {
                                    let value_type = self.get_type_from_type_node(type_args.get(1));
                                    return self.get_type_alias_instantiation(
                                        record_symbol,
                                        &[index_type, value_type],
                                        None,
                                    );
                                }
                            }
                            return self.any_type;
                        }
                        if !self.no_implicit_any {
                            self.check_no_type_arguments(node, SymbolId::NIL);
                            return self.any_type;
                        }
                    }
                    _ => {}
                }
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:23639 getSymbolFromTypeReference
    pub fn get_symbol_from_type_reference(&mut self, node: Node) -> SymbolId {
        if self.symbol_node_links.get(node).resolved_symbol.is_nil() {
            // The `const` in a `const` assertion resolves to nothing; resolveName knows not to
            // report an error for it, so no special-casing is needed here.
            let resolved = self.resolve_type_reference_name(
                node,
                SymbolFlags::TYPE,
                false, /*ignoreErrors*/
            );
            self.symbol_node_links.get(node).resolved_symbol = resolved;
        }
        self.symbol_node_links.get(node).resolved_symbol
    }

    // Go: checker/checker.go:23649 resolveTypeReferenceName
    pub fn resolve_type_reference_name(
        &mut self,
        type_reference: Node,
        meaning: SymbolFlags,
        ignore_errors: bool,
    ) -> SymbolId {
        let name = get_type_reference_name(self.ast, type_reference);
        if name.is_nil() {
            return self.unknown_symbol;
        }
        let symbol = self.resolve_entity_name(
            name,
            meaning,
            ignore_errors,
            false,     /*dontResolveAlias*/
            Node::NIL, /*location*/
        );
        if symbol.is_some() && symbol != self.unknown_symbol {
            return symbol;
        }
        if ignore_errors {
            return self.unknown_symbol;
        }
        self.get_unresolved_symbol_for_entity_name(name)
    }

    // Go: checker/checker.go:23664 getUnresolvedSymbolForEntityName
    pub fn get_unresolved_symbol_for_entity_name(&mut self, name: Node) -> SymbolId {
        let identifier = match name.kind(self.ast) {
            SyntaxKind::QualifiedName => name.right(self.ast),
            SyntaxKind::PropertyAccessExpression => name.name(self.ast),
            _ => name,
        };
        let text = identifier.text(self.ast);
        if !text.is_empty() {
            let parent_symbol = match name.kind(self.ast) {
                SyntaxKind::QualifiedName => {
                    self.get_unresolved_symbol_for_entity_name(name.left(self.ast))
                }
                SyntaxKind::PropertyAccessExpression => {
                    self.get_unresolved_symbol_for_entity_name(name.expression(self.ast))
                }
                _ => SymbolId::NIL,
            };
            let path = if parent_symbol.is_some() {
                format!("{}.{}", self.get_symbol_path(parent_symbol), text)
            } else {
                text.to_string()
            };
            let mut result = self
                .unresolved_symbols
                .get(&path)
                .copied()
                .unwrap_or_default();
            if result.is_nil() {
                result = self.new_symbol_ex(
                    SymbolFlags::TYPE_ALIAS,
                    self.ast.names.intern(text),
                    CheckFlags::UNRESOLVED,
                );
                self.unresolved_symbols.insert(path, result);
                self.sym_mut(result).parent = parent_symbol;
                let unresolved_type = self.unresolved_type;
                self.type_alias_links.get(result).declared_type = unresolved_type;
            }
            return result;
        }
        self.unknown_symbol
    }

    // Go: checker/checker.go:23701 getSymbolPath
    pub fn get_symbol_path(&self, symbol: SymbolId) -> String {
        let parent = self.sym(symbol).parent;
        if parent.is_some() {
            let path = format!(
                "{}.{}",
                self.get_symbol_path(parent),
                self.ast.names.text(&self.sym(symbol).name)
            );
            // PORT: each level copies the text of those before it (D-2112).
            self.spend(path.len() / SCANNED_PER_STEP);
            return path;
        }
        self.ast.names.text(&self.sym(symbol).name).to_string()
    }

    // Go: checker/checker.go:23708 getTypeReferenceType
    pub fn get_type_reference_type(&mut self, node: Node, symbol: SymbolId) -> TypeId {
        if symbol == self.unknown_symbol {
            return self.error_type;
        }
        let flags = self.sym(symbol).flags;
        if flags.intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE) {
            return self.get_type_from_class_or_interface_reference(node, symbol);
        }
        if flags.intersects(SymbolFlags::TYPE_ALIAS) {
            return self.get_type_from_type_alias_reference(node, symbol);
        }
        // Get type from reference to named type that cannot be generic (enum or type parameter)
        let res = self.try_get_declared_type_of_symbol(symbol);
        if res.is_some() && self.check_no_type_arguments(node, symbol) {
            return self.get_regular_type_of_literal_type(res);
        }

        // !!! Resolving values as types for JS
        self.error_type
    }

    /**
     * Get type from type-reference that reference to class or interface
     */
    // Go: checker/checker.go:23731 getTypeFromClassOrInterfaceReference
    pub fn get_type_from_class_or_interface_reference(
        &mut self,
        node: Node,
        symbol: SymbolId,
    ) -> TypeId {
        let merged = self.get_merged_symbol(symbol);
        let t = self.get_declared_type_of_class_or_interface(merged);
        let type_parameters = self
            .ty(t)
            .as_interface_type()
            .local_type_parameters()
            .to_vec();
        if !type_parameters.is_empty() {
            let num_type_arguments = node.type_arguments(self.ast).len() as i32;
            let min_type_argument_count = self.get_min_type_argument_count(&type_parameters);
            if num_type_arguments < min_type_argument_count
                || num_type_arguments > type_parameters.len() as i32
            {
                let message: &'static crate::diagnostics::Message =
                    if (min_type_argument_count as usize) < type_parameters.len() {
                        diag::Generic_type_0_requires_between_1_and_2_type_arguments
                    } else {
                        diag::Generic_type_0_requires_1_type_argument_s
                    };
                let type_str = self.type_to_string_ex(
                    t,
                    Node::NIL, /*enclosingDeclaration*/
                    TypeFormatFlags::WRITE_ARRAY_AS_GENERIC_TYPE,
                    None,
                );
                self.error(
                    node,
                    message,
                    args![type_str, min_type_argument_count, type_parameters.len()],
                );
                return self.error_type;
            }
            if node.kind(self.ast) == SyntaxKind::TypeReference
                && self.is_deferred_type_reference_node(
                    node,
                    num_type_arguments != type_parameters.len() as i32,
                )
            {
                return self.create_deferred_type_reference(
                    t,
                    node,
                    MapperId::NIL, /*mapper*/
                    None,          /*alias*/
                );
            }
            // In a type reference, the outer type parameters of the referenced class or interface are automatically
            // supplied as type arguments and the type reference only specifies arguments for the local type parameters
            // of the class or interface.
            let node_type_arguments = self.get_type_arguments_from_node(node);
            let local_type_arguments = self.fill_missing_type_arguments(
                &node_type_arguments,
                &type_parameters,
                min_type_argument_count,
            );
            // PORT: the arguments stay on the stack; `create_type_reference_ex`
            // copies them only on a cache miss.
            // PERF: copy loops, not `from_slice` (memmove and memcpy calls).
            let outer_type_parameters = self.ty(t).as_interface_type().outer_type_parameters();
            let mut type_arguments: SmallVec<[TypeId; 8]> =
                SmallVec::with_capacity(outer_type_parameters.len() + local_type_arguments.len());
            type_arguments.extend(outer_type_parameters.iter().copied());
            type_arguments.extend(local_type_arguments);
            return self.create_type_reference_ex(t, &type_arguments, ObjectFlags::FROM_TYPE_NODE);
        }
        if self.check_no_type_arguments(node, symbol) {
            return t;
        }
        self.error_type
    }
}

// Go: checker/checker.go:23578 isSimpleIdentifierTypeReference
pub fn is_simple_identifier_type_reference(ast: &Ast, node: Node) -> bool {
    is_type_reference_node(ast, node)
        && is_identifier(ast, node.type_name(ast))
        && node.type_argument_list(ast).is_nil()
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:23778 getTypeArgumentsFromNode
    pub fn get_type_arguments_from_node(&mut self, node: Node) -> Vec<TypeId> {
        let mut result = Vec::new();
        for n in node.type_arguments(self.ast) {
            result.push(self.get_type_from_type_node(n));
        }
        result
    }

    // Go: checker/checker.go:23782 checkNoTypeArguments
    pub fn check_no_type_arguments(&mut self, node: Node, symbol: SymbolId) -> bool {
        if node.type_arguments(self.ast).len() != 0 {
            let type_name = if symbol.is_some() {
                self.symbol_to_string(symbol)
            } else {
                declaration_name_to_string(self.ast, node.type_name(self.ast))
            };
            self.error(node, diag::Type_0_is_not_generic, args![type_name]);
            return false;
        }
        true
    }

    // Return true if the given type reference node is directly aliased or if it needs to be deferred
    // because it is possibly contained in a circular chain of eagerly resolved types.
    // Go: checker/checker.go:23798 isDeferredTypeReferenceNode
    pub fn is_deferred_type_reference_node(
        &mut self,
        node: Node,
        has_default_type_arguments: bool,
    ) -> bool {
        if self.get_alias_symbol_for_type_node(node).is_some() {
            return true;
        }
        if self.is_resolved_by_type_alias(node) {
            match node.kind(self.ast) {
                SyntaxKind::ArrayType => {
                    return self.may_resolve_type_alias(node.element_type(self.ast));
                }
                SyntaxKind::TupleType => {
                    for e in node.elements(self.ast) {
                        if self.may_resolve_type_alias(e) {
                            return true;
                        }
                    }
                    return false;
                }
                SyntaxKind::TypeReference => {
                    if has_default_type_arguments {
                        return true;
                    }
                    for a in node.type_arguments(self.ast) {
                        if self.may_resolve_type_alias(a) {
                            return true;
                        }
                    }
                    return false;
                }
                _ => {}
            }
            panic!("Unhandled case in isDeferredTypeReferenceNode");
        }
        false
    }

    // Return true when the given node is transitively contained in type constructs that eagerly
    // resolve their constituent types. We include SyntaxKind.TypeReference because type arguments
    // of type aliases are eagerly resolved.
    // Go: checker/checker.go:23819 isResolvedByTypeAlias
    pub fn is_resolved_by_type_alias(&self, node: Node) -> bool {
        let parent = node.parent(self.ast);
        match parent.kind(self.ast) {
            SyntaxKind::ParenthesizedType
            | SyntaxKind::NamedTupleMember
            | SyntaxKind::TypeReference
            | SyntaxKind::UnionType
            | SyntaxKind::IntersectionType
            | SyntaxKind::IndexedAccessType
            | SyntaxKind::ConditionalType
            | SyntaxKind::TypeOperator
            | SyntaxKind::ArrayType
            | SyntaxKind::TupleType => self.is_resolved_by_type_alias(parent),
            SyntaxKind::TypeAliasDeclaration => true,
            _ => false,
        }
    }

    // Return true if resolving the given node (i.e. getTypeFromTypeNode) possibly causes resolution
    // of a type alias.
    // Go: checker/checker.go:23833 mayResolveTypeAlias
    pub fn may_resolve_type_alias(&mut self, node: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::TypeReference => {
                let s = self.resolve_type_reference_name(node, SymbolFlags::TYPE, false);
                self.sym(s).flags.intersects(SymbolFlags::TYPE_ALIAS)
            }
            SyntaxKind::TypeQuery => true,
            SyntaxKind::TypeOperator => {
                node.operator(self.ast) != SyntaxKind::UniqueKeyword
                    && self.may_resolve_type_alias(node.type_(self.ast))
            }
            SyntaxKind::ParenthesizedType
            | SyntaxKind::OptionalType
            | SyntaxKind::NamedTupleMember => self.may_resolve_type_alias(node.type_(self.ast)),
            SyntaxKind::RestType => {
                node.type_(self.ast).kind(self.ast) != SyntaxKind::ArrayType
                    || self.may_resolve_type_alias(node.type_(self.ast).element_type(self.ast))
            }
            SyntaxKind::UnionType | SyntaxKind::IntersectionType => {
                for t in node.types(self.ast).nodes(self.ast) {
                    if self.may_resolve_type_alias(t) {
                        return true;
                    }
                }
                false
            }
            SyntaxKind::IndexedAccessType => {
                self.may_resolve_type_alias(node.object_type(self.ast))
                    || self.may_resolve_type_alias(node.index_type(self.ast))
            }
            SyntaxKind::ConditionalType => {
                self.may_resolve_type_alias(node.check_type(self.ast))
                    || self.may_resolve_type_alias(node.extends_type(self.ast))
                    || self.may_resolve_type_alias(node.true_type(self.ast))
                    || self.may_resolve_type_alias(node.false_type(self.ast))
            }
            _ => false,
        }
    }

    /**
     * Get type from reference to type alias. When a type alias is generic, the declared type of the type alias may include
     * references to the type parameters of the alias. We replace those with the actual type arguments by instantiating the
     * declared type. Instantiations are cached using the type identities of the type arguments as the key.
     */
    // Go: checker/checker.go:24142 getTypeFromTypeAliasReference
    pub fn get_type_from_type_alias_reference(&mut self, node: Node, symbol: SymbolId) -> TypeId {
        let type_arguments = node.type_arguments(self.ast);
        if self
            .sym(symbol)
            .check_flags
            .intersects(CheckFlags::UNRESOLVED)
        {
            let mut alias_type_arguments = Vec::new();
            for a in type_arguments {
                alias_type_arguments.push(self.get_type_from_type_node(a));
            }
            let alias = Rc::new(TypeAlias {
                symbol,
                type_arguments: alias_type_arguments,
            });
            let key = get_alias_key(&self.symbols, Some(&*alias));
            let mut error_type = self.error_types.get(&key).copied().unwrap_or_default();
            if error_type.is_nil() {
                error_type = self.new_intrinsic_type(TypeFlags::ANY, "error");
                self.ty_mut(error_type).alias = Some(alias);
                self.error_types.insert(key, error_type);
            }
            return error_type;
        }
        let t = self.get_declared_type_of_symbol(symbol);
        let type_parameters = self.type_alias_links.get(symbol).type_parameters.clone();
        if type_parameters.len() != 0 {
            let num_type_arguments = type_arguments.len() as i32;
            let min_type_argument_count = self.get_min_type_argument_count(&type_parameters);
            if num_type_arguments < min_type_argument_count
                || num_type_arguments > type_parameters.len() as i32
            {
                let message = if min_type_argument_count == type_parameters.len() as i32 {
                    diag::Generic_type_0_requires_1_type_argument_s
                } else {
                    diag::Generic_type_0_requires_between_1_and_2_type_arguments
                };
                let symbol_string = self.symbol_to_string(symbol);
                self.error(
                    node,
                    message,
                    args![
                        symbol_string,
                        min_type_argument_count,
                        type_parameters.len()
                    ],
                );
                return self.error_type;
            }
            // We refrain from associating a local type alias with an instantiation of a top-level type alias
            // because the local alias may end up being referenced in an inferred return type where it is not
            // accessible--which in turn may lead to a large structural expansion of the type when generating
            // a .d.ts file. See #43622 for an example.
            let alias_symbol = self.get_alias_symbol_for_type_node(node);
            let mut new_alias_symbol = SymbolId::NIL;
            if alias_symbol.is_some()
                && (self.is_local_type_alias(symbol) || !self.is_local_type_alias(alias_symbol))
            {
                new_alias_symbol = alias_symbol;
            }
            let mut alias_type_arguments = Vec::new();
            if new_alias_symbol.is_some() {
                alias_type_arguments = self.get_type_arguments_for_alias_symbol(new_alias_symbol);
            } else if is_type_reference_type(self.ast, node) {
                let alias_symbol = self.resolve_type_reference_name(
                    node,
                    SymbolFlags::ALIAS,
                    true, /*ignoreErrors*/
                );
                // refers to an alias import/export/reexport - by making sure we use the target as an aliasSymbol,
                // we ensure the exported symbol is used to refer to the type when it is reserialized later
                if alias_symbol.is_some() && alias_symbol != self.unknown_symbol {
                    let resolved = self.resolve_alias(alias_symbol);
                    if resolved.is_some()
                        && self.sym(resolved).flags.intersects(SymbolFlags::TYPE_ALIAS)
                    {
                        new_alias_symbol = resolved;
                        alias_type_arguments = self.get_type_arguments_from_node(node);
                    }
                }
            }
            let mut new_alias = None;
            if new_alias_symbol.is_some() {
                new_alias = Some(Rc::new(TypeAlias {
                    symbol: new_alias_symbol,
                    type_arguments: alias_type_arguments,
                }));
            }
            let args_from_node = self.get_type_arguments_from_node(node);
            return self.get_type_alias_instantiation(symbol, &args_from_node, new_alias);
        }
        if self.check_no_type_arguments(node, symbol) {
            return t;
        }
        self.error_type
    }

    // Go: checker/checker.go:24203 getTypeAliasInstantiation
    pub fn get_type_alias_instantiation(
        &mut self,
        symbol: SymbolId,
        type_arguments: &[TypeId],
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let t = self.get_declared_type_of_symbol(symbol);
        if t == self.intrinsic_marker_type {
            let name = self.sym(symbol).name.clone();
            if let Some(&type_kind) = INTRINSIC_TYPE_KINDS.get(self.ast.names.text(&name)) {
                if type_arguments.len() == 1 {
                    match type_kind {
                        IntrinsicTypeKind::NO_INFER => {
                            return self.get_no_infer_type(type_arguments[0]);
                        }
                        _ => {
                            return self.get_string_mapping_type(symbol, type_arguments[0]);
                        }
                    }
                }
            }
        }
        let type_parameters = self.type_alias_links.get(symbol).type_parameters.clone();
        let key = get_type_alias_instantiation_key(&self.symbols, type_arguments, alias.as_deref());
        let mut instantiation = self
            .type_alias_links
            .get(symbol)
            .instantiations
            .as_ref()
            .and_then(|m| m.get(&key).copied())
            .unwrap_or_default();
        if instantiation.is_nil() {
            let min_type_argument_count = self.get_min_type_argument_count(&type_parameters);
            let filled = self.fill_missing_type_arguments(
                type_arguments,
                &type_parameters,
                min_type_argument_count,
            );
            let mapper = self.new_type_mapper(&type_parameters, &filled);
            instantiation = self.instantiate_type_with_alias(t, mapper, alias);
            // PORT: Go writes into the links map; a nil map (non-generic alias) panics like Go.
            self.type_alias_links
                .get(symbol)
                .instantiations
                .as_mut()
                .expect("assignment to entry in nil map")
                .insert(key, instantiation);
        }
        instantiation
    }

    // PORT: Go package function `isLocalTypeAlias` reads symbol data, so it
    // is a `Checker` method.
    // Go: checker/checker.go:24227 isLocalTypeAlias
    pub fn is_local_type_alias(&self, symbol: SymbolId) -> bool {
        let declaration = self
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|&d| is_type_alias(self.ast, d))
            .unwrap_or_default();
        declaration.is_some() && get_containing_function(self.ast, declaration).is_some()
    }

    // Go: checker/checker.go:24674 getTypeFromTypeQueryNode
    pub fn get_type_from_type_query_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            // TypeScript 1.0 spec (April 2014): 3.6.3
            // The expression is processed as an identifier expression (section 4.3)
            // or property access expression(section 4.10),
            // the widened type(section 3.9) of which becomes the result.
            let t = self.check_expression_with_type_arguments(node);
            let widened = self.get_widened_type(t);
            let resolved = self.get_regular_type_of_literal_type(widened);
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:24687 getTypeFromArrayOrTupleTypeNode
    pub fn get_type_from_array_or_tuple_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let target = self.get_array_or_tuple_target_type(node);
            let resolved_type;
            if target == self.empty_generic_type {
                resolved_type = self.empty_object_type;
            } else if !(node.kind(self.ast) == SyntaxKind::TupleType && {
                let mut some = false;
                for e in node.elements(self.ast) {
                    if self.is_variadic_tuple_element(e) {
                        some = true;
                        break;
                    }
                }
                some
            }) && self.is_deferred_type_reference_node(node, false)
            {
                if node.kind(self.ast) == SyntaxKind::TupleType
                    && node.elements(self.ast).len() == 0
                {
                    resolved_type = target;
                } else {
                    resolved_type = self.create_deferred_type_reference(
                        target,
                        node,
                        MapperId::NIL, /*mapper*/
                        None,          /*alias*/
                    );
                }
            } else {
                let element_types = if node.kind(self.ast) == SyntaxKind::ArrayType {
                    vec![self.get_type_from_type_node(node.element_type(self.ast))]
                } else {
                    let mut types = Vec::new();
                    for e in node.elements(self.ast) {
                        types.push(self.get_type_from_type_node(e));
                    }
                    types
                };
                if self.ty(target).object_flags.intersects(ObjectFlags::TUPLE) {
                    resolved_type = self.create_normalized_tuple_type_ex(
                        target,
                        &element_types,
                        ObjectFlags::FROM_TYPE_NODE,
                    );
                } else {
                    resolved_type = self.create_type_reference_ex(
                        target,
                        &element_types,
                        ObjectFlags::FROM_TYPE_NODE,
                    );
                }
            }
            self.type_node_links.get(node).resolved_type = resolved_type;
        }
        self.type_node_links.get(node).resolved_type
    }
    // Go: checker/checker.go:24716 isVariadicTupleElement
    pub fn is_variadic_tuple_element(&mut self, node: Node) -> bool {
        self.get_tuple_element_flags(node)
            .intersects(ElementFlags::VARIADIC)
    }

    // Go: checker/checker.go:24720 getArrayOrTupleTargetType
    pub fn get_array_or_tuple_target_type(&mut self, node: Node) -> TypeId {
        let readonly = self.is_readonly_type_operator(node.parent(self.ast));
        let element_type = self.get_array_element_type_node(node);
        if element_type.is_some() {
            if readonly {
                return self.global_readonly_array_type;
            }
            return self.global_array_type;
        }
        let elements = node.elements(self.ast);
        let mut element_infos: Vec<TupleElementInfo> = Vec::with_capacity(elements.len());
        for e in elements {
            element_infos.push(self.get_tuple_element_info(e));
        }
        self.get_tuple_target_type(&element_infos, readonly)
    }

    // Go: checker/checker.go:24732 isReadonlyTypeOperator
    pub fn is_readonly_type_operator(&self, node: Node) -> bool {
        is_type_operator_node(self.ast, node)
            && node.operator(self.ast) == SyntaxKind::ReadonlyKeyword
    }

    // Go: checker/checker.go:24736 getTypeFromNamedTupleTypeNode
    pub fn get_type_from_named_tuple_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let resolved = if node.dot_dot_dot_token(self.ast).is_some() {
                self.get_type_from_rest_type_node(node)
            } else {
                let t = self.get_type_from_type_node(node.type_(self.ast));
                self.add_optionality_ex(
                    t,
                    true, /*isProperty*/
                    node.question_token(self.ast).is_some(),
                )
            };
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:24748 getTypeFromRestTypeNode
    pub fn get_type_from_rest_type_node(&mut self, node: Node) -> TypeId {
        let mut type_node = node.type_(self.ast);
        let element_type_node = self.get_array_element_type_node(type_node);
        if element_type_node.is_some() {
            type_node = element_type_node;
        }
        self.get_type_from_type_node(type_node)
    }

    // Go: checker/checker.go:24757 getArrayElementTypeNode
    pub fn get_array_element_type_node(&self, node: Node) -> Node {
        match node.kind(self.ast) {
            SyntaxKind::ParenthesizedType => {
                return self.get_array_element_type_node(node.type_(self.ast));
            }
            SyntaxKind::TupleType => {
                if node.elements(self.ast).len() == 1 {
                    let node = node.elements(self.ast).get(0);
                    if node.kind(self.ast) == SyntaxKind::RestType {
                        return self.get_array_element_type_node(node.type_(self.ast));
                    }
                    if node.kind(self.ast) == SyntaxKind::NamedTupleMember
                        && node.dot_dot_dot_token(self.ast).is_some()
                    {
                        return self.get_array_element_type_node(node.type_(self.ast));
                    }
                }
            }
            SyntaxKind::ArrayType => {
                return node.element_type(self.ast);
            }
            _ => {}
        }
        Node::NIL
    }

    // Go: checker/checker.go:24777 getTypeFromOptionalTypeNode
    pub fn get_type_from_optional_type_node(&mut self, node: Node) -> TypeId {
        let t = self.get_type_from_type_node(node.type_(self.ast));
        self.add_optionality_ex(t, true /*isProperty*/, true /*isOptional*/)
    }

    // Go: checker/checker.go:24781 getTypeFromUnionTypeNode
    pub fn get_type_from_union_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let alias = self.get_alias_for_type_node(node);
            let nodes = node.types(self.ast).nodes(self.ast);
            let mut types: Vec<TypeId> = Vec::with_capacity(nodes.len());
            for n in nodes {
                types.push(self.get_type_from_type_node(n));
            }
            let resolved = self.get_union_type_ex(
                &types,
                UnionReduction::LITERAL,
                alias,
                TypeId::NIL, /*origin*/
            );
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:24790 getTypeFromIntersectionTypeNode
    pub fn get_type_from_intersection_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let alias = self.get_alias_for_type_node(node);
            let nodes = node.types(self.ast).nodes(self.ast);
            let mut types: Vec<TypeId> = Vec::with_capacity(nodes.len());
            for n in nodes {
                types.push(self.get_type_from_type_node(n));
            }
            // We perform no supertype reduction for X & {} or {} & X, where X is one of string, number, bigint,
            // or a pattern literal template type. This enables union types like "a" | "b" | string & {} or
            // "aa" | "ab" | `a${string}` which preserve the literal types for purposes of statement completion.
            let mut no_supertype_reduction = false;
            if types.len() == 2 {
                let empty_type_literal_type = self.empty_type_literal_type;
                if let Some(empty_index) = types.iter().position(|&t| t == empty_type_literal_type)
                {
                    let t = types[1 - empty_index];
                    let flags = self.ty(t).flags;
                    no_supertype_reduction = flags
                        .intersects(TypeFlags::STRING | TypeFlags::NUMBER | TypeFlags::BIG_INT)
                        || flags.intersects(TypeFlags::TEMPLATE_LITERAL)
                            && self.is_pattern_literal_type(t);
                }
            }
            let flags = if no_supertype_reduction {
                IntersectionFlags::NO_SUPERTYPE_REDUCTION
            } else {
                IntersectionFlags::NONE
            };
            let resolved = self.get_intersection_type_ex(&types, flags, alias);
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:24811 getTypeFromTemplateTypeNode
    pub fn get_type_from_template_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let spans = node.template_spans(self.ast).nodes(self.ast).to_vec();
            let mut texts: Vec<String> = vec![String::new(); spans.len() + 1];
            let mut types: Vec<TypeId> = vec![TypeId::NIL; spans.len()];
            texts[0] = node.head(self.ast).text(self.ast).to_string();
            for (i, span) in spans.iter().copied().enumerate() {
                texts[i + 1] = span.literal(self.ast).text(self.ast).to_string();
                types[i] = self.get_type_from_type_node(span.type_(self.ast));
            }
            let resolved = self.get_template_literal_type(&texts, &types);
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:24827 getTypeFromMappedTypeNode
    pub fn get_type_from_mapped_type_node(&mut self, node: Node) -> TypeId {
        let ast = self.ast;
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let t = self.new_object_type(ObjectFlags::MAPPED, node.symbol(ast));
            self.ty_mut(t)
                .as_mapped_type_mut()
                .set_declaration(ast, node);
            let alias = self.get_alias_for_type_node(node);
            self.ty_mut(t).alias = alias;
            self.type_node_links.get(node).resolved_type = t;
            // Eagerly resolve the constraint type which forces an error if the constraint type circularly
            // references itself through one or more type aliases.
            self.get_constraint_type_from_mapped_type(t);
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:24841 getTypeFromConditionalTypeNode
    pub fn get_type_from_conditional_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let check_type = self.get_type_from_type_node(node.check_type(self.ast));
            let alias = self.get_alias_for_type_node(node);
            let all_outer_type_parameters =
                self.get_outer_type_parameters(node, true /*includeThisTypes*/);
            let outer_type_parameters: SharedList<TypeId> =
                if alias.is_some() && !alias.type_arguments().is_empty() {
                    all_outer_type_parameters.into()
                } else {
                    let mut filtered = Vec::with_capacity(all_outer_type_parameters.len());
                    for tp in all_outer_type_parameters {
                        if self.is_type_parameter_possibly_referenced(tp, node) {
                            filtered.push(tp);
                        }
                    }
                    filtered.into()
                };
            let extends_type = self.get_type_from_type_node(node.extends_type(self.ast));
            let is_distributive = self
                .ty(check_type)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER);
            let infer_type_parameters = self.get_infer_type_parameters(node);
            let root = Rc::new(RefCell::new(ConditionalRoot {
                node,
                check_type,
                extends_type,
                is_distributive,
                infer_type_parameters,
                outer_type_parameters: outer_type_parameters.clone(),
                instantiations: None,
                alias,
            }));
            let resolved = self.get_conditional_type(
                root.clone(),
                MapperId::NIL, /*mapper*/
                false,         /*forConstraint*/
                None,
            );
            self.type_node_links.get(node).resolved_type = resolved;
            // PORT: Go tests `outerTypeParameters != nil`. A non-nil empty list only
            // creates a map that is never read (instantiations are only used when
            // there are outer type parameters), so testing for non-empty is equivalent.
            if !outer_type_parameters.is_empty() {
                let mut instantiations = InstantiationMap::default();
                let key = self.get_conditional_type_key(
                    &outer_type_parameters,
                    None,  /*alias*/
                    false, /*forConstraint*/
                );
                instantiations.insert(key, resolved);
                root.borrow_mut().instantiations = Some(instantiations);
            }
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:25139 getTypeFromInferTypeNode
    pub fn get_type_from_infer_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let symbol = self.get_symbol_of_declaration(node.type_parameter(self.ast));
            let resolved = self.get_declared_type_of_type_parameter(symbol);
            self.type_node_links.get(node).resolved_type = resolved;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:25147 getTypeFromImportTypeNode
    pub fn get_type_from_import_type_node(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let n = node;
            if !is_literal_import_type_node(self.ast, node) {
                self.error(n.argument(self.ast), diag::String_literal_expected, args![]);
                let unknown_symbol = self.unknown_symbol;
                self.symbol_node_links.get(node).resolved_symbol = unknown_symbol;
                let error_type = self.error_type;
                self.type_node_links.get(node).resolved_type = error_type;
                return error_type;
            }
            let target_meaning = if n.is_type_of(self.ast) {
                SymbolFlags::VALUE
            } else {
                SymbolFlags::TYPE
            };
            // Go comment: Future work: support unions/generics/whatever via a deferred import-type
            let import_attributes_type =
                self.get_type_from_import_attributes(get_import_attributes(self.ast, node));
            let inner_module_symbol = self.resolve_external_module_name(
                node,
                n.argument(self.ast).literal(self.ast),
                false, /*ignoreErrors*/
                import_attributes_type,
            );
            if inner_module_symbol.is_nil() {
                let unknown_symbol = self.unknown_symbol;
                self.symbol_node_links.get(node).resolved_symbol = unknown_symbol;
                let error_type = self.error_type;
                self.type_node_links.get(node).resolved_type = error_type;
                return error_type;
            }
            let module_symbol = self.resolve_external_module_symbol(
                inner_module_symbol,
                false, /*dontResolveAlias*/
            );
            if !node_is_missing(self.ast, n.qualifier(self.ast)) {
                let name_chain = self.get_identifier_chain(n.qualifier(self.ast));
                let mut current_namespace = module_symbol;
                let chain_len = name_chain.len();
                for (i, current) in name_chain.into_iter().enumerate() {
                    let mut meaning = SymbolFlags::NAMESPACE;
                    if i == chain_len - 1 {
                        meaning = target_meaning;
                    }
                    // typeof a.b.c is normally resolved using `checkExpression` which in turn defers to `checkQualifiedName`
                    // That, in turn, ultimately uses `getPropertyOfType` on the type of the symbol, which differs slightly from
                    // the `exports` lookup process that only looks up namespace members which is used for most type references
                    let resolved_namespace = self.resolve_symbol(current_namespace);
                    let merged_resolved_symbol = self.get_merged_symbol(resolved_namespace);
                    let mut symbol_from_variable = SymbolId::NIL;
                    let mut symbol_from_module = SymbolId::NIL;
                    if n.is_type_of(self.ast) {
                        let t = self.get_type_of_symbol(merged_resolved_symbol);
                        symbol_from_variable = self.get_property_of_type_ex(
                            t,
                            &self.ast.names.intern(current.text(self.ast)),
                            false, /*skipObjectFunctionPropertyAugment*/
                            true,  /*includeTypeOnlyMembers*/
                        );
                    } else {
                        let exports = self.get_exports_of_symbol(merged_resolved_symbol);
                        symbol_from_module = self.get_symbol(
                            exports,
                            &self.ast.names.intern(current.text(self.ast)),
                            meaning,
                        );
                    }
                    let next = if symbol_from_module.is_some() {
                        symbol_from_module
                    } else {
                        symbol_from_variable
                    };
                    if next.is_nil() {
                        let namespace_name =
                            self.get_fully_qualified_name(current_namespace, Node::NIL);
                        self.error(
                            current,
                            diag::Namespace_0_has_no_exported_member_1,
                            args![
                                namespace_name,
                                declaration_name_to_string(self.ast, current)
                            ],
                        );
                        let error_type = self.error_type;
                        self.type_node_links.get(node).resolved_type = error_type;
                        return error_type;
                    }
                    self.symbol_node_links.get(current).resolved_symbol = next;
                    self.symbol_node_links
                        .get(current.parent(self.ast))
                        .resolved_symbol = next;
                    current_namespace = next;
                }
                let resolved =
                    self.resolve_import_symbol_type(node, current_namespace, target_meaning);
                self.type_node_links.get(node).resolved_type = resolved;
            } else if self
                .get_symbol_flags(module_symbol)
                .intersects(target_meaning)
            {
                let resolved = self.resolve_import_symbol_type(node, module_symbol, target_meaning);
                self.type_node_links.get(node).resolved_type = resolved;
            } else {
                let message = if target_meaning == SymbolFlags::VALUE {
                    diag::Module_0_does_not_refer_to_a_value_but_is_used_as_a_value_here
                } else {
                    diag::Module_0_does_not_refer_to_a_type_but_is_used_as_a_type_here_Did_you_mean_typeof_import_0
                };
                self.error(
                    node,
                    message,
                    args![n.argument(self.ast).literal(self.ast).text(self.ast)],
                );
                let unknown_symbol = self.unknown_symbol;
                self.symbol_node_links.get(node).resolved_symbol = unknown_symbol;
                let error_type = self.error_type;
                self.type_node_links.get(node).resolved_type = error_type;
            }
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:25222 getIdentifierChain
    pub fn get_identifier_chain(&self, node: Node) -> Vec<Node> {
        if is_identifier(self.ast, node) {
            return vec![node];
        }
        let mut chain = self.get_identifier_chain(node.left(self.ast));
        chain.push(node.right(self.ast));
        chain
    }

    // Go: checker/checker.go:25229 resolveImportSymbolType
    pub fn resolve_import_symbol_type(
        &mut self,
        node: Node,
        symbol: SymbolId,
        meaning: SymbolFlags,
    ) -> TypeId {
        let resolved_symbol = self.resolve_symbol(symbol);
        self.symbol_node_links.get(node).resolved_symbol = resolved_symbol;
        if meaning == SymbolFlags::VALUE {
            // intentionally doesn't use resolved symbol so type is cached as expected on the alias
            let t = self.get_type_of_symbol(symbol);
            return self.get_instantiation_expression_type(t, node);
        }
        // getTypeReferenceType doesn't handle aliases - it must get the resolved symbol
        self.get_type_reference_type(node, resolved_symbol)
    }
}
