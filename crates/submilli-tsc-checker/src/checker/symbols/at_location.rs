//! The symbol or type at a node, for hosts and for the baseline writers.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:32229 GetSymbolAtLocation
    pub fn get_symbol_at_location_exported(&mut self, node: Node) -> SymbolId {
        // !!!
        // const node = getParseTreeNode(nodeIn);

        // set ignoreErrors: true because any lookups invoked by the API shouldn't cause any new errors
        self.get_symbol_at_location(node, true /*ignoreErrors*/)
    }

    // Go: checker/checker.go:32242 getSymbolAtLocation
    // Returns the symbol associated with a given AST node. Do *not* use this function in the checker itself! It should
    // be used only by the language service and external tools. The semantics of the function are deliberately "fuzzy"
    // and aim to just return *some* symbol for the node. To obtain the symbol associated with a node for type checking
    // purposes, use appropriate function for the context, e.g. `getResolvedSymbol` for an expression identifier,
    // `getSymbolOfDeclaration` for a declaration, etc.
    // PERF: noderef1 G1. `node_ref`, `parent_ref` and `grand_parent_ref` are
    // views (`NodeRef`): the kind, parent and flags reads of this function
    // and its predicates do one block lookup for the node, none for a
    // parent in its store.
    // PERF: effinline1. Never inline: in the int98 PGO builds, PGO put a copy
    // of this body (about 17 KB hot) into the Effect rule
    // `run_stability_api_usage` (deleted by DEL-002), and effect with the
    // plugin ran +0.85% more cycles at flat instructions. Every checker
    // caller calls it out of line.
    #[inline(never)]
    pub fn get_symbol_at_location(&mut self, node: Node, ignore_errors: bool) -> SymbolId {
        let node_ref = NodeRef::new(self.ast, node);
        let kind = node_ref.kind(self.ast);
        if kind == SyntaxKind::SourceFile {
            if is_external_module(self.ast, node) {
                return self.get_merged_symbol(node.symbol(self.ast));
            }
            return SymbolId::NIL;
        }
        let parent_ref = node_ref.parent(self.ast);
        let grand_parent_ref = parent_ref.parent(self.ast);
        let parent = parent_ref.node();
        let grand_parent = grand_parent_ref.node();

        if node_ref
            .flags(self.ast)
            .intersects(NodeFlags::IN_WITH_STATEMENT)
        {
            // We cannot answer semantic questions within a with block, do not proceed any further
            return SymbolId::NIL;
        }

        if is_declaration_name_or_import_property_name_ref(self.ast, node_ref) {
            // This is a declaration, call getSymbolOfNode
            let parent_symbol = self.get_symbol_of_declaration(parent);
            if matches!(
                parent_ref.kind(self.ast),
                SyntaxKind::ImportSpecifier | SyntaxKind::ExportSpecifier
            ) && parent.property_name(self.ast) == node
            {
                return self.get_immediate_aliased_symbol(parent_symbol);
            }
            return parent_symbol;
        } else if is_literal_computed_property_declaration_name_ref(self.ast, node_ref) {
            return self.get_symbol_of_declaration(grand_parent);
        }

        if kind == SyntaxKind::Identifier {
            if is_in_right_side_of_import_or_export_assignment_ref(self.ast, node_ref) {
                return self.get_symbol_of_name_or_property_access_expression(node);
            } else if parent_ref.kind(self.ast) == SyntaxKind::BindingElement
                && grand_parent_ref.kind(self.ast) == SyntaxKind::ObjectBindingPattern
                && node == parent.property_name(self.ast)
            {
                let type_of_pattern = self.get_type_of_node(grand_parent);
                let property_declaration = self.get_property_of_type(
                    type_of_pattern,
                    &self.ast.names.intern(node.text(self.ast)),
                );
                if property_declaration.is_some() {
                    return property_declaration;
                }
            } else if parent_ref.kind(self.ast) == SyntaxKind::MetaProperty
                && parent_ref.name(self.ast) == node
            {
                let keyword_token = parent.keyword_token(self.ast);
                if keyword_token == SyntaxKind::NewKeyword && node.text(self.ast) == "target" {
                    // `target` in `new.target`
                    let t = self.check_new_target_meta_property(parent);
                    return self.ty(t).symbol;
                }
                // The `meta` in `import.meta` could be given `getTypeOfNode(parent).symbol` (the `ImportMeta` interface symbol), but
                // we have a fake expression type made for other reasons already, whose transient `meta`
                // member should more exactly be the kind of (declarationless) symbol we want.
                // (See #44364 and #45031 for relevant implementation PRs)
                if keyword_token == SyntaxKind::ImportKeyword && node.text(self.ast) == "meta" {
                    let t = self.get_global_import_meta_expression_type();
                    let members = self.ty(t).as_object_type().structured.members;
                    return self.symbols.get(members, &Name::META);
                }
                // no other meta properties are valid syntax, thus no others should have symbols
                return SymbolId::NIL;
            } else if parent_ref.kind(self.ast) == SyntaxKind::JsDocParameterTag
                && parent_ref.name(self.ast) == node
            {
                let fn_ = get_node_at_position(
                    self.ast,
                    get_source_file_of_node(self.ast, node),
                    node.pos(self.ast),
                    false,
                );
                if fn_.is_some() && is_function_like(self.ast, fn_) {
                    for param in fn_.parameters(self.ast) {
                        if is_identifier(self.ast, param.name(self.ast))
                            && param.name(self.ast).text(self.ast) == node.text(self.ast)
                        {
                            return self.get_symbol_of_node(param);
                        }
                    }
                }
            }
        }

        match kind {
            SyntaxKind::Identifier
            | SyntaxKind::PrivateIdentifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::QualifiedName
            | SyntaxKind::ThisKeyword
            | SyntaxKind::ThisType => {
                // PORT: Go `fallthrough` from the name kinds into ThisKeyword, then into ThisType.
                if matches!(
                    kind,
                    SyntaxKind::Identifier
                        | SyntaxKind::PrivateIdentifier
                        | SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::QualifiedName
                ) && !is_this_in_type_query(self.ast, node)
                {
                    return self.get_symbol_of_name_or_property_access_expression(node);
                }
                if kind != SyntaxKind::ThisType {
                    let container = self.get_this_container(
                        node, false, /*includeArrowFunctions*/
                        false, /*includeClassComputedPropertyName*/
                    );
                    if is_function_like(self.ast, container) {
                        let sig = self.get_signature_from_declaration(container);
                        let this_parameter = self.sig(sig).this_parameter;
                        if this_parameter.is_some() {
                            return this_parameter;
                        }
                    }
                    if is_in_expression_context(self.ast, node) {
                        let t = self.check_expression(node);
                        return self.ty(t).symbol;
                    }
                }
                let t = self.get_type_from_this_type_node(node);
                self.ty(t).symbol
            }
            SyntaxKind::SuperKeyword => {
                let t = self.check_expression(node);
                self.ty(t).symbol
            }
            SyntaxKind::ConstructorKeyword => {
                // constructor keyword for an overload, should take us to the definition if it exist
                let constructor_declaration = parent;
                if constructor_declaration.is_some()
                    && constructor_declaration.kind(self.ast) == SyntaxKind::Constructor
                {
                    return constructor_declaration.parent(self.ast).symbol(self.ast);
                }
                SymbolId::NIL
            }
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral => {
                // PORT: Go `fallthrough` from the string literal kinds into NumericLiteral.
                if kind != SyntaxKind::NumericLiteral {
                    // 1). import x = require("./mo/*gotToDefinitionHere*/d")
                    // 2). External module name in an import declaration
                    // 3). type A = import("./f/*gotToDefinitionHere*/oo")
                    if (is_external_module_import_equals_declaration(self.ast, grand_parent)
                        && get_external_module_import_equals_declaration_expression(
                            self.ast,
                            grand_parent,
                        ) == node)
                        || ((parent.kind(self.ast) == SyntaxKind::ImportDeclaration
                            || parent.kind(self.ast) == SyntaxKind::ExportDeclaration)
                            && get_external_module_name(self.ast, parent) == node)
                        || is_import_call(self.ast, parent)
                        || (is_literal_type_node(self.ast, parent)
                            && is_literal_import_type_node(self.ast, grand_parent)
                            && grand_parent.argument(self.ast) == parent)
                    {
                        let import_attributes_type =
                            self.get_import_attributes_type_for_module_specifier(node);
                        return self.resolve_external_module_name(
                            node,
                            node,
                            ignore_errors,
                            import_attributes_type,
                        );
                    }
                }
                // index access
                let mut object_type = TypeId::NIL;
                if is_element_access_expression(self.ast, parent) {
                    if parent.argument_expression(self.ast) == node {
                        object_type = self.get_type_of_expression(parent.expression(self.ast));
                    }
                } else if is_literal_type_node(self.ast, parent)
                    && is_indexed_access_type_node(self.ast, grand_parent)
                {
                    object_type = self.get_type_from_type_node(grand_parent.object_type(self.ast));
                }

                if object_type.is_some() {
                    return self.get_property_of_type(
                        object_type,
                        &self.ast.names.intern(node.text(self.ast)),
                    );
                }
                SymbolId::NIL
            }
            SyntaxKind::DefaultKeyword
            | SyntaxKind::FunctionKeyword
            | SyntaxKind::EqualsGreaterThanToken
            | SyntaxKind::ClassKeyword => self.get_symbol_of_node(node.parent(self.ast)),
            SyntaxKind::ImportType => {
                if is_literal_import_type_node(self.ast, node) {
                    return self.get_symbol_at_location(
                        node.argument(self.ast).literal(self.ast),
                        ignore_errors,
                    );
                }
                SymbolId::NIL
            }
            SyntaxKind::ExportKeyword => {
                if is_export_assignment(self.ast, parent) {
                    if parent.symbol(self.ast).is_nil() {
                        panic!("Symbol should be defined");
                    }
                    return parent.symbol(self.ast);
                }
                SymbolId::NIL
            }
            SyntaxKind::ImportKeyword | SyntaxKind::NewKeyword => {
                // PORT: Go `fallthrough` from ImportKeyword into NewKeyword.
                // ts#63915, Go N' checker.go:32282
                if kind == SyntaxKind::ImportKeyword
                    && is_import_phase_meta_property(self.ast, node.parent(self.ast))
                {
                    return SymbolId::NIL;
                }
                if is_meta_property(self.ast, parent) {
                    let t = self.check_meta_property_keyword(parent);
                    return self.ty(t).symbol;
                }
                SymbolId::NIL
            }
            SyntaxKind::InstanceOfKeyword => {
                if is_binary_expression(self.ast, parent) {
                    let t = self.get_type_of_expression(parent.right(self.ast));
                    let has_instance_method_type =
                        self.get_symbol_has_instance_method_of_object_type(t);
                    if has_instance_method_type.is_some()
                        && self.ty(has_instance_method_type).symbol.is_some()
                    {
                        return self.ty(has_instance_method_type).symbol;
                    }
                    return self.ty(t).symbol;
                }
                SymbolId::NIL
            }
            SyntaxKind::MetaProperty => {
                let t = self.check_expression(node);
                self.ty(t).symbol
            }
            _ => SymbolId::NIL,
        }
    }
    // Go: checker/checker.go:32412 getIndexSignaturesAtLocation
    pub fn get_index_signatures_at_location(&mut self, node: Node) -> Vec<Node> {
        let mut signatures: Vec<Node> = Vec::new();
        if is_identifier(self.ast, node)
            && is_property_access_expression(self.ast, node.parent(self.ast))
            && node.parent(self.ast).name(self.ast) == node
        {
            let key_type = self.get_literal_type_from_property_name(node);
            let object_type =
                self.get_type_of_expression(node.parent(self.ast).expression(self.ast));
            let distributed = self.ty(object_type).distributed();
            for t in distributed {
                for info in self.get_applicable_index_infos(t, key_type) {
                    let declaration = self.index_info(info).declaration;
                    if declaration.is_some() {
                        // Go: core.AppendIfUnique
                        if !signatures.contains(&declaration) {
                            signatures.push(declaration);
                        }
                    }
                }
            }
        }
        signatures
    }

    // Go: checker/checker.go:32428 getSymbolOfNameOrPropertyAccessExpression
    // PERF: noderef1 G1. `name_ref` is the view (`NodeRef`) of `name`: the
    // kind and parent reads of the predicates below do one block lookup
    // per node, not one per read.
    pub fn get_symbol_of_name_or_property_access_expression(&mut self, mut name: Node) -> SymbolId {
        let mut name_ref = NodeRef::new(self.ast, name);
        if is_declaration_name_ref(self.ast, name_ref) {
            return self.get_symbol_of_node(name_ref.parent(self.ast).node());
        }
        let is_entity_name_kind = matches!(
            name_ref.kind(self.ast),
            SyntaxKind::Identifier | SyntaxKind::QualifiedName
        );
        if name_ref.parent(self.ast).kind(self.ast) == SyntaxKind::ExportAssignment
            && is_entity_name_expression(self.ast, name)
        {
            // Even an entity name expression that doesn't resolve as an entityname may still typecheck as a property access expression
            let success = self.resolve_entity_name(
                name,
                /*all meanings*/
                SymbolFlags::VALUE
                    | SymbolFlags::TYPE
                    | SymbolFlags::NAMESPACE
                    | SymbolFlags::ALIAS,
                true,      /*ignoreErrors*/
                false,     /*dontResolveAlias*/
                Node::NIL, /*location*/
            );
            if success.is_some() && success != self.unknown_symbol {
                return success;
            }
        } else if is_entity_name_kind
            && is_in_right_side_of_import_or_export_assignment_ref(self.ast, name_ref)
        {
            // Since we already checked for ExportAssignment, this really could only be an Import
            let import_equals_declaration =
                find_ancestor_kind(self.ast, name, SyntaxKind::ImportEqualsDeclaration);
            if import_equals_declaration.is_nil() {
                panic!("ImportEqualsDeclaration should be defined");
            }
            return self.get_symbol_of_part_of_right_hand_side_of_import_equals(name);
        }

        if is_entity_name_kind {
            let possible_import_node = is_import_type_qualifier_part_ref(self.ast, name_ref);
            if possible_import_node.is_some() {
                self.get_type_from_type_node(possible_import_node);
                let sym = self.get_resolved_symbol_or_nil(name);
                return if sym == self.unknown_symbol {
                    SymbolId::NIL
                } else {
                    sym
                };
            }
        }

        loop {
            let parent = name_ref.parent(self.ast);
            if !is_right_side_of_qualified_name_or_property_access_of(
                self.ast,
                name_ref.node(),
                parent,
            ) {
                break;
            }
            name_ref = parent;
        }
        name = name_ref.node();

        if is_in_name_of_expression_with_type_arguments_or_heritage_type_reference_ref(
            self.ast, name_ref,
        ) {
            let mut meaning: SymbolFlags;
            if matches!(
                name_ref.parent(self.ast).kind(self.ast),
                SyntaxKind::ExpressionWithTypeArguments | SyntaxKind::TypeReference
            ) {
                // A heritage element name may appear in type space, value space, or both;
                // ensure the meaning matches its context.
                meaning = if is_part_of_type_node(self.ast, name) {
                    SymbolFlags::TYPE
                } else {
                    SymbolFlags::VALUE
                };

                // In a class 'extends' clause we are also looking for a value.
                if is_expression_with_type_arguments_in_class_extends_clause(
                    self.ast,
                    name.parent(self.ast),
                ) {
                    meaning = meaning | SymbolFlags::VALUE;
                }
            } else {
                meaning = SymbolFlags::NAMESPACE;
            }

            meaning = meaning | SymbolFlags::ALIAS;
            let mut entity_name_symbol = SymbolId::NIL;
            if is_entity_name_expression(self.ast, name) {
                entity_name_symbol = self.resolve_entity_name(
                    name,
                    meaning,
                    true,      /*ignoreErrors*/
                    false,     /*dontResolveAlias*/
                    Node::NIL, /*location*/
                );
            }
            if entity_name_symbol.is_some() {
                return entity_name_symbol;
            }
        }

        if is_expression_node_ref(self.ast, name_ref) {
            if node_is_missing(self.ast, name) {
                // Missing entity name.
                return SymbolId::NIL;
            }
            let is_js_doc = is_js_doc_name_reference_context(self.ast, name);
            if name_ref.kind(self.ast) == SyntaxKind::Identifier {
                let meaning = if is_js_doc {
                    SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE
                } else {
                    SymbolFlags::VALUE
                };
                let mut location = Node::NIL;
                if is_js_doc {
                    location = get_host_signature_from_js_doc(self.ast, name);
                }
                let mut result = self.resolve_entity_name(
                    name, meaning, true, /*ignoreErrors*/
                    true, /*dontResolveAlias*/
                    location,
                );
                if result.is_nil() && is_js_doc {
                    let container =
                        find_ancestor(self.ast, name, |n| is_class_or_interface_like(self.ast, n));
                    if container.is_some() {
                        let symbol = self.get_symbol_of_declaration(container);
                        // Handle unqualified references to class static members and class or interface instance members
                        let exports = self.get_exports_of_symbol(symbol);
                        let s = self.get_symbol(
                            exports,
                            &self.ast.names.intern(name.text(self.ast)),
                            meaning,
                        );
                        result = self.get_merged_symbol(s);
                        if result.is_nil() {
                            let declared_type = self.get_declared_type_of_symbol(symbol);
                            result = self.get_property_of_type(
                                declared_type,
                                &self.ast.names.intern(name.text(self.ast)),
                            );
                        }
                    }
                }
                return result;
            } else if is_private_identifier(self.ast, name) {
                return self.get_symbol_for_private_identifier_expression(name);
            } else if is_property_access_expression(self.ast, name)
                || is_qualified_name(self.ast, name)
            {
                let resolved_symbol = self.symbol_node_links.get(name).resolved_symbol;
                if resolved_symbol.is_some() {
                    return resolved_symbol;
                }
                if is_property_access_expression(self.ast, name) {
                    self.check_property_access_expression(
                        name,
                        CheckMode::NORMAL,
                        false, /*writeOnly*/
                    );
                    if self.symbol_node_links.get(name).resolved_symbol.is_nil()
                        && !is_private_identifier(self.ast, name.name(self.ast))
                    {
                        let expr_type = self.check_expression_cached(name.expression(self.ast));
                        let key_type =
                            self.get_literal_type_from_property_name(name.name(self.ast));
                        let index_symbol = self.get_applicable_index_symbol(expr_type, key_type);
                        self.symbol_node_links.get(name).resolved_symbol = index_symbol;
                    }
                } else {
                    self.check_qualified_name(name, CheckMode::NORMAL);
                }
                if self.symbol_node_links.get(name).resolved_symbol.is_nil()
                    && is_js_doc
                    && is_qualified_name(self.ast, name)
                {
                    return self.resolve_js_doc_member_name(name);
                }
                return self.symbol_node_links.get(name).resolved_symbol;
            }
        } else if is_entity_name(self.ast, name) && is_type_reference_identifier(self.ast, name) {
            let meaning = if name.parent(self.ast).kind(self.ast) == SyntaxKind::TypeReference {
                SymbolFlags::TYPE
            } else {
                SymbolFlags::NAMESPACE
            };
            let symbol = self.resolve_entity_name(
                name,
                meaning,
                true,      /*ignoreErrors*/
                true,      /*dontResolveAlias*/
                Node::NIL, /*location*/
            );
            if symbol.is_some() && symbol != self.unknown_symbol {
                return symbol;
            }
            if is_name_of_heritage_clause_type_reference(self.ast, name) {
                return SymbolId::NIL;
            }
            return self.get_unresolved_symbol_for_entity_name(name);
        }

        if name.parent(self.ast).kind(self.ast) == SyntaxKind::TypePredicate {
            return self.resolve_entity_name(
                name,
                SymbolFlags::FUNCTION_SCOPED_VARIABLE, /*meaning*/
                true,                                  /*ignoreErrors*/
                false,                                 /*dontResolveAlias*/
                Node::NIL,                             /*location*/
            );
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:32563 isThisPropertyAndThisTyped
    pub fn is_this_property_and_this_typed(&mut self, node: Node) -> bool {
        if node.expression(self.ast).kind(self.ast) == SyntaxKind::ThisKeyword {
            let container = self.get_this_container(
                node, false, /*includeArrowFunctions*/
                false, /*includeClassComputedPropertyName*/
            );
            if is_function_like(self.ast, container) {
                let containing_literal = get_containing_object_literal(self.ast, container);
                if containing_literal.is_some() {
                    let contextual_type = self.get_apparent_type_of_contextual_type(
                        containing_literal,
                        ContextFlags::NONE,
                    );
                    let t = self.get_this_type_of_object_literal_from_contextual_type(
                        containing_literal,
                        contextual_type,
                    );
                    return t.is_some() && !self.is_type_any(t);
                }
            }
        }
        false
    }

    // Go: checker/checker.go:32578 getTypeOfNode
    pub fn get_type_of_node(&mut self, node: Node) -> TypeId {
        if is_source_file(self.ast, node) && !is_external_module(self.ast, node) {
            return self.error_type;
        }

        if node
            .flags(self.ast)
            .intersects(NodeFlags::IN_WITH_STATEMENT)
        {
            // We cannot answer semantic questions within a with block, do not proceed any further
            return self.error_type;
        }

        let (class_decl, is_implements) =
            try_get_class_implementing_or_extending_heritage_clause_element(self.ast, node);
        let mut class_type = TypeId::NIL;
        if class_decl.is_some() {
            let class_symbol = self.get_symbol_of_declaration(class_decl);
            class_type = self.get_declared_type_of_class_or_interface(class_symbol);
        }

        if is_part_of_type_node(self.ast, node) {
            let type_from_type_node = self.get_type_from_type_node(node);
            if class_type.is_some() {
                let this_type = self.ty(class_type).as_interface_type().this_type;
                return self.get_type_with_this_argument(
                    type_from_type_node,
                    this_type,
                    false, /*needApparentType*/
                );
            }
            return type_from_type_node;
        }

        if is_expression_node(self.ast, node) {
            return self.get_regular_type_of_expression(node);
        }

        if class_type.is_some() && !is_implements {
            // A SyntaxKind.ExpressionWithTypeArguments is considered a type node, except when it occurs in the
            // extends clause of a class. We handle that case here.
            let base_type = self
                .get_base_types(class_type)
                .first()
                .copied()
                .unwrap_or(TypeId::NIL);
            if base_type.is_some() {
                let this_type = self.ty(class_type).as_interface_type().this_type;
                return self.get_type_with_this_argument(
                    base_type, this_type, false, /*needApparentType*/
                );
            }
            return self.error_type;
        }

        if is_type_declaration(self.ast, node) {
            // In this case, we call getSymbolOfDeclaration instead of getSymbolAtLocation because it is a declaration
            let symbol = self.get_symbol_of_declaration(node);
            return self.get_declared_type_of_symbol(symbol);
        }

        if is_type_declaration_name(self.ast, node) {
            let symbol = self.get_symbol_at_location(node, false /*ignoreErrors*/);
            if symbol.is_some() {
                return self.get_declared_type_of_symbol(symbol);
            }
            return self.error_type;
        }

        if is_binding_element(self.ast, node) {
            let t = self.get_type_for_variable_like_declaration(
                node,
                true, /*includeOptionality*/
                CheckMode::NORMAL,
            );
            if t.is_some() {
                return t;
            }
            return self.error_type;
        }

        if is_declaration(self.ast, node) {
            // In this case, we call getSymbolOfDeclaration instead of getSymbolLAtocation because it is a declaration
            let symbol = self.get_symbol_of_declaration(node);
            if symbol.is_some() {
                return self.get_type_of_symbol(symbol);
            }
            return self.error_type;
        }

        if is_declaration_name_or_import_property_name(self.ast, node) {
            let symbol = self.get_symbol_at_location(node, false /*ignoreErrors*/);
            if symbol.is_some() {
                return self.get_type_of_symbol(symbol);
            }
            return self.error_type;
        }

        if is_binding_pattern(self.ast, node) {
            let t = self.get_type_for_variable_like_declaration(
                node.parent(self.ast),
                true, /*includeOptionality*/
                CheckMode::NORMAL,
            );
            if t.is_some() {
                return t;
            }
            return self.error_type;
        }

        if is_in_right_side_of_import_or_export_assignment(self.ast, node) {
            let symbol = self.get_symbol_at_location(node, false /*ignoreErrors*/);
            if symbol.is_some() {
                let declared_type = self.get_declared_type_of_symbol(symbol);
                if !self.is_error_type(declared_type) {
                    return declared_type;
                }
                return self.get_type_of_symbol(symbol);
            }
        }

        if is_meta_property(self.ast, node.parent(self.ast))
            && node.parent(self.ast).keyword_token(self.ast) == node.kind(self.ast)
        {
            return self.check_meta_property_keyword(node.parent(self.ast));
        }

        if is_import_attributes(self.ast, node) {
            return self.check_import_attributes_expression(node);
        }

        self.error_type
    }

    // Go: checker/checker.go:32690 getThisTypeOfObjectLiteralFromContextualType
    pub fn get_this_type_of_object_literal_from_contextual_type(
        &mut self,
        containing_literal: Node,
        contextual_type: TypeId,
    ) -> TypeId {
        let mut literal = containing_literal;
        let mut t = contextual_type;
        while t.is_some() {
            let this_type = self.get_this_type_from_contextual_type(t);
            if this_type.is_some() {
                return this_type;
            }
            if literal.parent(self.ast).kind(self.ast) != SyntaxKind::PropertyAssignment {
                break;
            }
            literal = literal.parent(self.ast).parent(self.ast);
            t = self.get_apparent_type_of_contextual_type(literal, ContextFlags::NONE);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:32707 getThisTypeFromContextualType
    pub fn get_this_type_from_contextual_type(&mut self, t: TypeId) -> TypeId {
        self.map_type(t, &mut |c: &mut Checker, t: TypeId| -> TypeId {
            if c.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
                for i in 0..c.ty(t).types().len() {
                    let t = c.type_at(t, i);
                    let type_arg = c.get_this_type_argument(t);
                    if type_arg.is_some() {
                        return type_arg;
                    }
                }
                TypeId::NIL
            } else {
                c.get_this_type_argument(t)
            }
        })
    }

    // Go: checker/checker.go:32723 getThisTypeArgument
    pub fn get_this_type_argument(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE)
            && self.ty(t).target() == self.global_this_type
        {
            return self.type_arguments_of(t)[0];
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:32730 getApplicableIndexInfos
    pub fn get_applicable_index_infos(&mut self, t: TypeId, key_type: TypeId) -> Vec<IndexInfoId> {
        // Go: core.Filter
        let infos = self.get_index_infos_of_type(t);
        let mut result = Vec::new();
        for info in infos {
            let info_key_type = self.index_info(info).key_type;
            if self.is_applicable_index_type(key_type, info_key_type) {
                result.push(info);
            }
        }
        result
    }

    // Go: checker/checker.go:32734 getApplicableIndexSymbol
    pub fn get_applicable_index_symbol(&mut self, t: TypeId, key_type: TypeId) -> SymbolId {
        let info = self.get_applicable_index_info(t, key_type);
        if info.is_some() && info != self.any_base_type_index_info {
            if self.index_info(info).index_symbol.is_nil() {
                let mut declarations: Vec<Node> = Vec::new();
                let info_declaration = self.index_info(info).declaration;
                if info_declaration.is_some() {
                    declarations = vec![info_declaration];
                } else {
                    for info in self.get_index_infos_of_type(t) {
                        let declaration = self.index_info(info).declaration;
                        let info_key_type = self.index_info(info).key_type;
                        if declaration.is_some()
                            && self.is_applicable_index_type(key_type, info_key_type)
                        {
                            declarations.push(declaration);
                        }
                    }
                }
                if !declarations.is_empty() {
                    let symbol = self.new_symbol(SymbolFlags::PROPERTY, Name::INTERNAL_INDEX);
                    let type_symbol = self.ty(t).symbol;
                    {
                        let s = self.sym_mut(symbol);
                        s.check_flags = s.check_flags | CheckFlags::INDEX_SYMBOL;
                        s.value_declaration = declarations[0];
                        s.declarations = declarations.into();
                        s.parent = type_symbol;
                    }
                    let value_type = self.index_info(info).value_type;
                    self.value_symbol_links
                        .get_by_id(&self.symbols, symbol)
                        .resolved_type = value_type;
                    self.index_info_mut(info).index_symbol = symbol;
                }
            }
            return self.index_info(info).index_symbol;
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:32763 getRegularTypeOfExpression
    pub fn get_regular_type_of_expression(&mut self, mut expr: Node) -> TypeId {
        if is_right_side_of_qualified_name_or_property_access(self.ast, expr) {
            expr = expr.parent(self.ast);
        }
        let t = self.get_type_of_expression(expr);
        self.get_regular_type_of_literal_type(t)
    }

    // Go: checker/checker.go:32770 containsArgumentsReference
    pub fn contains_arguments_reference(&mut self, node: Node) -> bool {
        if node.body(self.ast).is_nil() {
            return false;
        }

        if let Some(&contains_arguments) = self.cached_arguments_referenced.get(&node) {
            return contains_arguments;
        }

        let contains_arguments = self.contains_arguments_reference_visit(node.body(self.ast));
        self.cached_arguments_referenced
            .insert(node, contains_arguments);
        contains_arguments
    }

    // Go: checker/checker.go:32779 containsArgumentsReference.visit
    // PORT: the Go recursive closure `visit` becomes this helper method.
    fn contains_arguments_reference_visit(&mut self, node: Node) -> bool {
        if node.is_nil() {
            return false;
        }
        match node.kind(self.ast) {
            SyntaxKind::Identifier => {
                let arguments_name = self.sym(self.arguments_symbol).name.clone();
                return node.text(self.ast) == self.ast.names.text(&arguments_name) && {
                    let resolved = self.get_resolved_symbol(node);
                    // PORT: Go c.IsArgumentsSymbol (services.go) is `symbol == c.argumentsSymbol`; inlined.
                    resolved == self.arguments_symbol
                };
            }
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => {
                if is_computed_property_name(self.ast, node.name(self.ast)) {
                    return self.contains_arguments_reference_visit(node.name(self.ast));
                }
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                return self.contains_arguments_reference_visit(node.expression(self.ast));
            }
            SyntaxKind::PropertyAssignment => {
                return self.contains_arguments_reference_visit(node.initializer(self.ast));
            }
            _ => {}
        }
        if node_starts_new_lexical_environment(self.ast, node)
            || is_part_of_type_node(self.ast, node)
        {
            return false;
        }
        node.for_each_child(self.ast, &mut |child: Node| {
            self.contains_arguments_reference_visit(child)
        })
    }

    // Go: checker/checker.go:32807 GetTypeAtLocation
    pub fn get_type_at_location(&mut self, node: Node) -> TypeId {
        self.get_type_of_node(node)
    }

    // Go: checker/checker.go:32815 GetAliasedSymbol
    pub fn get_aliased_symbol(&mut self, symbol: SymbolId) -> SymbolId {
        self.resolve_alias(symbol)
    }
}
