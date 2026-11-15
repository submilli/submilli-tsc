//! Alias resolution: the target of each import and export form, and type-only
//! aliases.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:2200 getTypeOnlyAliasDeclaration
    // Return the type-only declaration node (if any) for the given alias symbol (non-transitively)
    pub fn get_type_only_alias_declaration(&mut self, symbol: SymbolId) -> Node {
        if self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            self.resolve_alias(symbol);
            return self.alias_symbol_links.get(symbol).type_only_declaration;
        }
        Node::NIL
    }

    // Go: checker/checker.go:2210 getTypeOnlyAliasDeclarationEx
    // Return the first type-only alias declaration node (if any) in the resolution chain that affects
    // the symbol for the given meaning
    pub fn get_type_only_alias_declaration_ex(
        &mut self,
        symbol: SymbolId,
        meaning: SymbolFlags,
    ) -> Node {
        let mut symbol = symbol;
        while self.sym(symbol).flags.intersects(SymbolFlags::ALIAS)
            && !self.sym(symbol).flags.intersects(meaning)
        {
            let resolved = self.resolve_alias(symbol);
            let type_only_declaration = self.alias_symbol_links.get(symbol).type_only_declaration;
            if type_only_declaration.is_some() {
                return type_only_declaration;
            }
            symbol = resolved;
        }
        Node::NIL
    }

    // Go: checker/checker.go:2222 getImmediateAliasedSymbol
    pub fn get_immediate_aliased_symbol(&mut self, symbol: SymbolId) -> SymbolId {
        debug_assert!(
            self.sym(symbol).flags.intersects(SymbolFlags::ALIAS),
            "Should only get Alias here."
        );
        if self
            .alias_symbol_links
            .get(symbol)
            .immediate_target
            .is_nil()
        {
            let node = self.get_declaration_of_alias_symbol(symbol);
            if node.is_nil() {
                panic!("Unexpected nil in getImmediateAliasedSymbol");
            }
            let target = self.get_target_of_alias_declaration(node);
            self.alias_symbol_links.get(symbol).immediate_target = target;
        }
        self.alias_symbol_links.get(symbol).immediate_target
    }

    // Go: checker/checker.go:2235 addTypeOnlyDeclarationRelatedInfo
    // PORT: Go mutates the `*ast.Diagnostic` in place and returns it. Here the
    // owned diagnostic is taken by value and returned with the related info added.
    pub fn add_type_only_declaration_related_info(
        &mut self,
        mut diagnostic: Diagnostic,
        type_only_declaration: Node,
        name: &str,
    ) -> Diagnostic {
        if type_only_declaration.is_nil() {
            return diagnostic;
        }
        let is_export = is_export_specifier(self.ast, type_only_declaration)
            || is_export_declaration(self.ast, type_only_declaration)
            || is_namespace_export(self.ast, type_only_declaration);
        let message = if is_export {
            diag::X_0_was_exported_here
        } else {
            diag::X_0_was_imported_here
        };
        diagnostic.add_related_info(Some(new_diagnostic_for_node(
            self.ast,
            type_only_declaration,
            message,
            args![name],
        )));
        diagnostic
    }

    // Go: checker/checker.go:14702 resolveSymbol
    pub fn resolve_symbol(&mut self, symbol: SymbolId) -> SymbolId {
        self.resolve_symbol_ex(symbol, false /*dontResolveAlias*/)
    }

    // Go: checker/checker.go:14706 resolveSymbolEx
    pub fn resolve_symbol_ex(&mut self, symbol: SymbolId, dont_resolve_alias: bool) -> SymbolId {
        if !dont_resolve_alias
            && is_non_local_alias(
                &self.symbols,
                symbol,
                SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
            )
        {
            return self.resolve_alias(symbol);
        }
        symbol
    }

    // Go: checker/checker.go:14713 getTargetOfImportEqualsDeclaration
    pub fn get_target_of_import_equals_declaration(&mut self, node: Node) -> SymbolId {
        // Node is ImportEqualsDeclaration
        if node.module_reference(self.ast).kind(self.ast) == SyntaxKind::ExternalModuleReference {
            let module_reference =
                get_external_module_import_equals_declaration_expression(self.ast, node);
            let immediate = self.resolve_external_module_name(
                node,
                module_reference,
                false,       /*ignoreErrors*/
                TypeId::NIL, /*importAttributesType*/
            );
            let resolved =
                self.resolve_external_module_symbol(immediate, true /*dontResolveAlias*/);
            self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
            return resolved;
        }
        let resolved = self.get_symbol_of_part_of_right_hand_side_of_import_equals(
            node.module_reference(self.ast),
        );
        self.check_and_report_error_for_resolving_import_alias_to_type_only_symbol(node, resolved);
        resolved
    }

    // Go: checker/checker.go:14748 getSymbolOfPartOfRightHandSideOfImportEquals
    // This function is only for imports with entity names
    pub fn get_symbol_of_part_of_right_hand_side_of_import_equals(
        &mut self,
        mut entity_name: Node,
    ) -> SymbolId {
        // There are three things we might try to look for. In the following examples,
        // the search term is enclosed in |...|:
        //
        //     import a = |b|; // Namespace
        //     import a = |b.c|; // Value, type, namespace
        //     import a = |b.c|.d; // Namespace
        if entity_name.kind(self.ast) == SyntaxKind::Identifier
            && is_right_side_of_qualified_name_or_property_access(self.ast, entity_name)
        {
            entity_name = entity_name.parent(self.ast); // QualifiedName
        }
        // Check for case 1 and 3 in the above example
        if entity_name.kind(self.ast) == SyntaxKind::Identifier
            || entity_name.parent(self.ast).kind(self.ast) == SyntaxKind::QualifiedName
        {
            return self.resolve_entity_name(
                entity_name,
                SymbolFlags::NAMESPACE,
                false,     /*ignoreErrors*/
                true,      /*dontResolveAlias*/
                Node::NIL, /*location*/
            );
        }
        // Case 2 in above example
        // entityName.kind could be a QualifiedName or a Missing identifier
        go_assert!(
            entity_name.parent(self.ast).kind(self.ast) == SyntaxKind::ImportEqualsDeclaration
        );
        self.resolve_entity_name(
            entity_name,
            SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
            false,     /*ignoreErrors*/
            true,      /*dontResolveAlias*/
            Node::NIL, /*location*/
        )
    }

    // Go: checker/checker.go:14768 checkAndReportErrorForResolvingImportAliasToTypeOnlySymbol
    pub fn check_and_report_error_for_resolving_import_alias_to_type_only_symbol(
        &mut self,
        node: Node,
        resolved: SymbolId,
    ) {
        let module_reference = node.module_reference(self.ast);
        let mut name = module_reference;
        loop {
            let type_only_declaration = self.get_type_only_declaration_of_entity_name(name);
            if type_only_declaration.is_some() {
                let is_export = node_kind_is(
                    self.ast,
                    type_only_declaration,
                    &[SyntaxKind::ExportSpecifier, SyntaxKind::ExportDeclaration],
                );
                let message: &'static Message = if is_export {
                    diag::An_import_alias_cannot_reference_a_declaration_that_was_exported_using_export_type
                } else {
                    diag::An_import_alias_cannot_reference_a_declaration_that_was_imported_using_import_type
                };
                let related_message: &'static Message = if is_export {
                    diag::X_0_was_exported_here
                } else {
                    diag::X_0_was_imported_here
                };
                // TODO: how to get name for export *?
                let mut name_text = "*".to_string();
                if !is_export_declaration(self.ast, type_only_declaration) {
                    name_text = type_only_declaration
                        .name(self.ast)
                        .text(self.ast)
                        .to_string();
                }
                // PORT: Go adds related info to the diagnostic returned by
                // `c.error`. Build, annotate, then add (see the file comment).
                let mut diagnostic =
                    new_diagnostic_for_node(self.ast, module_reference, message, args![]);
                diagnostic.add_related_info(Some(create_diagnostic_for_node(
                    self.ast,
                    type_only_declaration,
                    related_message,
                    args![name_text],
                )));
                self.add_diagnostic(diagnostic);
                break;
            }
            if is_identifier(self.ast, name) {
                break;
            }
            name = name.left(self.ast);
        }
    }

    // Go: checker/checker.go:14795 getTypeOnlyDeclarationOfEntityName
    pub fn get_type_only_declaration_of_entity_name(&mut self, name: Node) -> Node {
        let symbol = self.resolve_entity_name(
            name,
            SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
            true,      /*ignoreErrors*/
            true,      /*dontResolveAlias*/
            Node::NIL, /*location*/
        );
        if symbol.is_some() {
            return self.get_type_only_alias_declaration(symbol);
        }
        Node::NIL
    }

    // Go: checker/checker.go:14802 getTargetOfImportClause
    pub fn get_target_of_import_clause(&mut self, node: Node) -> SymbolId {
        // ts#63915, Go N' checker.go:14798: `import source x from "m"` binds
        // x to a variable of type AbstractModuleSource.
        if node.phase_modifier(self.ast) == SyntaxKind::SourceKeyword {
            let alias = self.get_symbol_of_declaration(node);
            let immediate_target = self.alias_symbol_links.get(alias).immediate_target;
            if immediate_target.is_nil() {
                let symbol = self.new_symbol(
                    SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                    self.ast.names.intern(node.name(self.ast).text(self.ast)),
                );
                let declarations = self.sym(alias).declarations.clone();
                self.sym_mut(symbol).declarations = declarations;
                // Go reads the links (and gives the id) before the right side.
                self.value_symbol_links.get_by_id(&self.symbols, symbol);
                let resolved_type = self.get_global_abstract_module_source_type();
                self.value_symbol_links
                    .get_by_id(&self.symbols, symbol)
                    .resolved_type = resolved_type;
                self.alias_symbol_links.get(alias).immediate_target = symbol;
            }
            return self.alias_symbol_links.get(alias).immediate_target;
        }
        let module_specifier = get_module_specifier_from_node(self.ast, node.parent(self.ast));
        let import_attributes_type = self.get_type_from_import_attributes(get_import_attributes(
            self.ast,
            node.parent(self.ast),
        ));
        let module_symbol = self.resolve_external_module_name(
            node,
            module_specifier,
            false, /*ignoreErrors*/
            import_attributes_type,
        );
        if module_symbol.is_some() {
            return self.get_target_of_module_default(
                module_symbol,
                node,
                true, /*dontResolveAlias*/
            );
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:14821 getTargetOfModuleDefault
    pub fn get_target_of_module_default(
        &mut self,
        module_symbol: SymbolId,
        node: Node,
        dont_resolve_alias: bool,
    ) -> SymbolId {
        let file = self
            .sym(module_symbol)
            .declarations
            .iter()
            .copied()
            .find(|&d| is_source_file(self.ast, d))
            .unwrap_or(Node::NIL);
        let specifier = self.get_module_specifier_for_import_or_export(node);
        let export_default_symbol = self.resolve_export_by_name(
            module_symbol,
            INTERNAL_SYMBOL_NAME_DEFAULT,
            node,
            dont_resolve_alias,
        );
        if specifier.is_nil() {
            return export_default_symbol;
        }
        // node is ImportClause | ImportSpecifier | ExportSpecifier
        let mut attributes = Node::NIL;
        if is_import_clause(self.ast, node) {
            attributes = get_import_attributes(self.ast, node.parent(self.ast));
        } else if is_import_specifier(self.ast, node) {
            attributes = get_import_attributes(
                self.ast,
                node.parent(self.ast).parent(self.ast).parent(self.ast),
            );
        } else if is_export_specifier(self.ast, node) {
            attributes = get_import_attributes(self.ast, node.parent(self.ast).parent(self.ast));
        }
        // The attributes' type is checked here first, as Go's call for
        // `isOnlyImportableAsDefault` does.
        self.get_type_from_import_attributes(attributes);
        let pin_synthetic_default =
            self.can_have_synthetic_default(file, module_symbol, dont_resolve_alias, specifier);
        let module_file = (!file.is_nil()).then_some(file);
        // SUBMILLI INTERVENTION (O-74): row `default-import-namespace`, a
        // package's synthetic default is its namespace (`relax`); the pin's
        // answer in `pin` mode; Go: checker.go:getTargetOfModuleDefault
        let has_synthetic_default =
            self.hook_default_import_namespace(node, specifier, module_file, pin_synthetic_default);
        if export_default_symbol.is_nil() && !has_synthetic_default {
            if is_import_clause(self.ast, node) {
                self.report_non_default_export(module_symbol, node);
            } else {
                let name = if is_import_or_export_specifier(self.ast, node) {
                    node.property_name_or_name(self.ast)
                } else {
                    node.name(self.ast)
                };
                self.error_no_module_member_symbol(module_symbol, module_symbol, node, name);
            }
        } else if has_synthetic_default {
            // per emit behavior, a synthetic default overrides a "real" .default member if `__esModule` is not present
            let mut resolved =
                self.resolve_external_module_symbol(module_symbol, dont_resolve_alias);
            if resolved.is_nil() {
                resolved = self.resolve_symbol_ex(module_symbol, dont_resolve_alias);
            }
            self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
            return resolved;
        }
        self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
        export_default_symbol
    }

    // Go: checker/checker.go:14885 reportNonDefaultExport
    pub fn report_non_default_export(&mut self, module_symbol: SymbolId, node: Node) {
        let exports = self.sym(module_symbol).exports;
        let node_symbol = node.symbol(self.ast);
        let node_symbol_name = self.sym(node_symbol).name.clone();
        if exports.is_some() && self.symbols.get(exports, &node_symbol_name).is_some() {
            let module_string = self.symbol_to_string(module_symbol);
            let node_symbol_string = self.symbol_to_string(node_symbol);
            self.error(
                node,
                diag::Module_0_has_no_default_export_Did_you_mean_to_use_import_1_from_0_instead,
                args![module_string, node_symbol_string],
            );
        } else {
            // PORT: Go adds related info to the diagnostic returned by
            // `c.error`. Build, annotate, then add (see the file comment).
            let module_string = self.symbol_to_string(module_symbol);
            let mut diagnostic = new_diagnostic_for_node(
                self.ast,
                node.name(self.ast),
                diag::Module_0_has_no_default_export,
                args![module_string],
            );
            let mut export_star = SymbolId::NIL;
            if exports.is_some() {
                export_star = self.symbols.get(exports, &Name::INTERNAL_EXPORT_STAR);
            }
            if export_star.is_some() {
                let declarations = self.sym(export_star).declarations.clone();
                let mut default_export = Node::NIL;
                for &decl in declarations.iter() {
                    let found = if !(is_export_declaration(self.ast, decl)
                        && decl.module_specifier(self.ast).is_some())
                    {
                        false
                    } else {
                        let import_attributes_type = self
                            .get_type_from_import_attributes(get_import_attributes(self.ast, decl));
                        let resolved_external_module_name = self.resolve_external_module_name(
                            decl,
                            decl.module_specifier(self.ast),
                            false, /*ignoreErrors*/
                            import_attributes_type,
                        );
                        resolved_external_module_name.is_some() && {
                            let resolved_exports = self.sym(resolved_external_module_name).exports;
                            self.symbols.get(resolved_exports, &Name::DEFAULT).is_some()
                        }
                    };
                    if found {
                        default_export = decl;
                        break;
                    }
                }
                if default_export.is_some() {
                    diagnostic.add_related_info(Some(create_diagnostic_for_node(
                        self.ast,
                        default_export,
                        diag::X_export_Asterisk_does_not_re_export_a_default,
                        args![],
                    )));
                }
            }
            self.add_diagnostic(diagnostic);
        }
    }

    // Go: checker/checker.go:14909 resolveExportByName
    pub fn resolve_export_by_name(
        &mut self,
        module_symbol: SymbolId,
        name: &str,
        source_node: Node,
        dont_resolve_alias: bool,
    ) -> SymbolId {
        let exports = self.sym(module_symbol).exports;
        let export_value = self.symbols.get(exports, &Name::EXPORT_EQUALS);
        let export_symbol = if export_value.is_some() {
            let t = self.get_type_of_symbol(export_value);
            self.get_property_of_type_ex(
                t,
                &self.ast.names.intern(name),
                true,  /*skipObjectFunctionPropertyAugment*/
                false, /*includeTypeOnlyMembers*/
            )
        } else {
            self.symbols.get_text(&self.ast.names, exports, name)
        };
        let resolved = self.resolve_symbol_ex(export_symbol, dont_resolve_alias);
        self.mark_symbol_of_alias_declaration_if_type_only(source_node, Node::NIL);
        resolved
    }

    // Go: checker/checker.go:14922 getTargetOfNamespaceImport
    pub fn get_target_of_namespace_import(&mut self, node: Node) -> SymbolId {
        let module_specifier = self.get_module_specifier_for_import_or_export(node);
        let import_attributes_type = self.get_type_from_import_attributes(get_import_attributes(
            self.ast,
            node.parent(self.ast).parent(self.ast),
        ));
        let immediate = self.resolve_external_module_name(
            node,
            module_specifier,
            false, /*ignoreErrors*/
            import_attributes_type,
        );
        let resolved = self.resolve_es_module_symbol(immediate, node, module_specifier);
        self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
        resolved
    }

    // Go: checker/checker.go:14930 getTargetOfNamespaceExport
    pub fn get_target_of_namespace_export(&mut self, node: Node) -> SymbolId {
        let module_specifier = self.get_module_specifier_for_import_or_export(node);
        if module_specifier.is_some() {
            let import_attributes_type = self.get_type_from_import_attributes(
                get_import_attributes(self.ast, node.parent(self.ast)),
            );
            let immediate = self.resolve_external_module_name(
                node,
                module_specifier,
                false, /*ignoreErrors*/
                import_attributes_type,
            );
            let resolved = self.resolve_es_module_symbol(immediate, node, module_specifier);
            self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
            return resolved;
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:14941 getTargetOfImportSpecifier
    pub fn get_target_of_import_specifier(&mut self, node: Node) -> SymbolId {
        let name = node.property_name_or_name(self.ast);
        if is_import_specifier(self.ast, node) && module_export_name_is_default(self.ast, name) {
            let specifier = self.get_module_specifier_for_import_or_export(node);
            if specifier.is_some() {
                let import_attributes_type =
                    self.get_type_from_import_attributes(get_import_attributes(
                        self.ast,
                        node.parent(self.ast).parent(self.ast).parent(self.ast),
                    ));
                let module_symbol = self.resolve_external_module_name(
                    node,
                    specifier,
                    false, /*ignoreErrors*/
                    import_attributes_type,
                );
                if module_symbol.is_some() {
                    return self.get_target_of_module_default(
                        module_symbol,
                        node,
                        true, /*dontResolveAlias*/
                    );
                }
            }
        }
        let mut root = node.parent(self.ast).parent(self.ast).parent(self.ast); // ImportDeclaration
        if is_binding_element(self.ast, node) {
            root = get_root_declaration(self.ast, node);
        }
        let resolved = self.get_external_module_member(root, node, true /*dontResolveAlias*/);
        self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
        resolved
    }

    // Go: checker/checker.go:14961 getExternalModuleMember
    pub fn get_external_module_member(
        &mut self,
        node: Node,
        specifier: Node,
        dont_resolve_alias: bool,
    ) -> SymbolId {
        // node is ImportDeclaration | ExportDeclaration
        // specifier is ImportSpecifier | ExportSpecifier
        let module_specifier = get_external_module_name(self.ast, node);
        let mut attributes = Node::NIL;
        if has_import_attributes(self.ast, node) {
            attributes = get_import_attributes(self.ast, node);
        }
        let import_attributes_type = self.get_type_from_import_attributes(attributes);
        let module_symbol = self.resolve_external_module_name(
            node,
            module_specifier,
            false, /*ignoreErrors*/
            import_attributes_type,
        );
        let name = if !is_property_access_expression(self.ast, specifier) {
            specifier.property_name_or_name(self.ast)
        } else {
            specifier.name(self.ast)
        };
        if !is_identifier(self.ast, name) && !is_string_literal(self.ast, name) {
            return SymbolId::NIL;
        }
        let name_text = name.text(self.ast);
        // PERF (jsxname1): the export lookups below take the name's `Name`
        // (`text_name`), so they compare name ids.
        let name_key = name.text_name(self.ast);
        let target_symbol =
            self.resolve_es_module_symbol(module_symbol, specifier, module_specifier);
        if target_symbol.is_some() {
            // Note: The empty string is a valid module export name:
            //
            //   import { "" as foo } from "./foo";
            //   export { foo as "" };
            //
            if !name_text.is_empty() || name.kind(self.ast) == SyntaxKind::StringLiteral {
                if self.is_shorthand_ambient_module_symbol(module_symbol) {
                    return module_symbol;
                }
                // PORT: Go `moduleSymbol.Exports[...]` with a nil `moduleSymbol`
                // is guarded by `moduleSymbol != nil`.
                let has_export_equals = module_symbol.is_some() && {
                    let exports = self.sym(module_symbol).exports;
                    self.symbols.get(exports, &Name::EXPORT_EQUALS).is_some()
                };
                let mut symbol_from_variable;
                // First check if module was specified with "export=". If so, get the member from the resolved type
                if has_export_equals {
                    let t = self.get_type_of_symbol(target_symbol);
                    symbol_from_variable = self.get_property_of_type_ex(
                        t, &name_key, true,  /*skipObjectFunctionPropertyAugment*/
                        false, /*includeTypeOnlyMembers*/
                    );
                } else {
                    symbol_from_variable = self.get_property_of_variable(target_symbol, &name_key);
                }
                // if symbolFromVariable is export - get its final target
                symbol_from_variable =
                    self.resolve_symbol_ex(symbol_from_variable, dont_resolve_alias);
                let mut export_container = target_symbol;
                let has_export_equals = module_symbol.is_some() && {
                    let exports = self.sym(module_symbol).exports;
                    self.symbols.get(exports, &Name::EXPORT_EQUALS).is_some()
                };
                if has_export_equals {
                    // For `export =` modules, supplemental type/namespace exports live on the original module symbol.
                    export_container = module_symbol;
                }
                let mut symbol_from_module = self.get_export_of_module(
                    export_container,
                    &name_key,
                    specifier,
                    dont_resolve_alias,
                );
                if symbol_from_module.is_nil() && name_text == INTERNAL_SYMBOL_NAME_DEFAULT {
                    let file = self
                        .sym(module_symbol)
                        .declarations
                        .iter()
                        .copied()
                        .find(|&d| is_source_file(self.ast, d))
                        .unwrap_or(Node::NIL);
                    if self.can_have_synthetic_default(
                        file,
                        module_symbol,
                        dont_resolve_alias,
                        module_specifier,
                    ) {
                        symbol_from_module =
                            self.resolve_external_module_symbol(module_symbol, dont_resolve_alias);
                        if symbol_from_module.is_nil() {
                            symbol_from_module =
                                self.resolve_symbol_ex(module_symbol, dont_resolve_alias);
                        }
                    }
                }
                let mut symbol = symbol_from_variable;
                if symbol_from_module.is_some() {
                    symbol = symbol_from_module;
                    if symbol_from_variable.is_some() {
                        symbol = self.combine_value_and_type_symbols(
                            symbol_from_variable,
                            symbol_from_module,
                        );
                    }
                }
                if symbol.is_nil() {
                    self.error_no_module_member_symbol(module_symbol, target_symbol, node, name);
                }
                return symbol;
            }
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:15037 getPropertyOfVariable
    pub fn get_property_of_variable(&mut self, symbol: SymbolId, name: &Name) -> SymbolId {
        if self.sym(symbol).flags.intersects(SymbolFlags::VARIABLE) {
            let type_annotation = self.sym(symbol).value_declaration.type_(self.ast);
            if type_annotation.is_some() {
                let t = self.get_type_from_type_node(type_annotation);
                let prop = self.get_property_of_type(t, name);
                return self.resolve_symbol(prop);
            }
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:15065 combineValueAndTypeSymbols
    // This function creates a synthetic symbol that combines the value side of one symbol with the
    // type/namespace side of another symbol. Consider this example:
    //
    //	declare module graphics {
    //	    interface Point {
    //	        x: number;
    //	        y: number;
    //	    }
    //	}
    //	declare var graphics: {
    //	    Point: new (x: number, y: number) => graphics.Point;
    //	}
    //	declare module "graphics" {
    //	    export = graphics;
    //	}
    //
    // An 'import { Point } from "graphics"' needs to create a symbol that combines the value side 'Point'
    // property with the type/namespace side interface 'Point'.
    pub fn combine_value_and_type_symbols(
        &mut self,
        value_symbol: SymbolId,
        type_symbol: SymbolId,
    ) -> SymbolId {
        if value_symbol == self.unknown_symbol && type_symbol == self.unknown_symbol {
            return self.unknown_symbol;
        }
        if self.sym(type_symbol).flags.intersects(SymbolFlags::VALUE) {
            return type_symbol;
        }
        if self
            .sym(value_symbol)
            .flags
            .intersects(SymbolFlags::TYPE | SymbolFlags::NAMESPACE)
        {
            return value_symbol;
        }
        let flags = self.sym(value_symbol).flags | self.sym(type_symbol).flags;
        let name = self.sym(value_symbol).name.clone();
        let result = self.new_symbol(flags, name);
        go_assert!(
            !self.sym(value_symbol).declarations.is_empty()
                || !self.sym(type_symbol).declarations.is_empty()
        );
        // Go: slices.Compact(slices.Concat(...)) removes consecutive duplicates.
        let mut declarations: Vec<Node> = self.sym(value_symbol).declarations.to_vec();
        declarations.extend(self.sym(type_symbol).declarations.iter().copied());
        declarations.dedup();
        let mut parent = self.sym(value_symbol).parent;
        if parent.is_nil() {
            parent = self.sym(type_symbol).parent;
        }
        let value_declaration = self.sym(value_symbol).value_declaration;
        let type_members = self.sym(type_symbol).members;
        let value_exports = self.sym(value_symbol).exports;
        self.sym_mut(result).declarations = declarations.into();
        self.sym_mut(result).parent = parent;
        self.sym_mut(result).value_declaration = value_declaration;
        let members = maps_clone_symbol_table(&mut self.symbols, type_members);
        self.sym_mut(result).members = members;
        let exports = maps_clone_symbol_table(&mut self.symbols, value_exports);
        self.sym_mut(result).exports = exports;
        result
    }

    // Go: checker/checker.go:15088 getExportOfModule
    pub fn get_export_of_module(
        &mut self,
        symbol: SymbolId,
        name: &Name,
        specifier: Node,
        dont_resolve_alias: bool,
    ) -> SymbolId {
        if self.sym(symbol).flags.intersects(SymbolFlags::MODULE) {
            let name_text = self.ast.names.text(name);
            let exports = self.get_exports_of_symbol(symbol);
            let export_symbol = self.symbols.get(exports, name);
            let resolved = self.resolve_symbol_ex(export_symbol, dont_resolve_alias);
            let export_star_declaration = self
                .module_symbol_links
                .get(symbol)
                .type_only_export_star_map
                .get(name_text)
                .copied()
                .unwrap_or(Node::NIL);
            self.mark_symbol_of_alias_declaration_if_type_only(specifier, export_star_declaration);
            return resolved;
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:15117 canHaveSyntheticDefault
    pub fn can_have_synthetic_default(
        &mut self,
        file: Node,
        module_symbol: SymbolId,
        dont_resolve_alias: bool,
        usage: Node,
    ) -> bool {
        let mut usage_mode: ResolutionMode = ModuleKind::NONE;
        if file.is_some() {
            usage_mode = self.get_emit_syntax_for_module_specifier_expression(usage);
        }
        if file.is_some() && usage_mode != ModuleKind::NONE {
            let target_mode = get_implied_node_format_for_emit(self.program, file);
            if usage_mode == ModuleKind::ES_NEXT && target_mode == ModuleKind::ES_NEXT {
                // No matter what the `module` setting is, if we're confident that both files
                // are ESM, there cannot be a synthetic default.
                return false;
            }
            // PORT: Go then reads the module format of a declaration file
            // of a project reference from the referenced project's options
            // (`GetRedirectForResolution`, `GetProjectReferenceFromOutputDts`);
            // DEL-012 deleted project references.
        }
        // Declaration files (and ambient modules)
        if file.is_nil() || with_source_file_info(self.ast, file, |info| info.is_declaration_file) {
            // Definitely cannot have a synthetic default if they have a syntactic default member specified
            // PORT: Go passes `(moduleSymbol, Default, nil /*sourceNode*/, true /*dontResolveAlias*/)`
            // (its inline comments are misplaced); ported literally.
            let default_export_symbol = self.resolve_export_by_name(
                module_symbol,
                INTERNAL_SYMBOL_NAME_DEFAULT,
                Node::NIL,
                true,
            ); // Dont resolve alias because we want the immediately exported symbol's declaration
            if default_export_symbol.is_some()
                && self
                    .sym(default_export_symbol)
                    .declarations
                    .iter()
                    .any(|&d| is_syntactic_default(self.ast, d))
            {
                return false;
            }
            // It _might_ still be incorrect to assume there is no __esModule marker on the import at runtime, even if there is no `default` member
            // So we check a bit more,
            if self
                .resolve_export_by_name(
                    module_symbol,
                    "__esModule",
                    Node::NIL, /*sourceNode*/
                    dont_resolve_alias,
                )
                .is_some()
            {
                // If there is an `__esModule` specified in the declaration (meaning someone explicitly added it or wrote it in their code),
                // it definitely is a module and does not have a synthetic default
                return false;
            }
            // There are _many_ declaration files not written with esmodules in mind that still get compiled into a format with __esModule set
            // Meaning there may be no default at runtime - however to be on the permissive side, we allow access to a synthetic default member
            // as there is no marker to indicate if the accompanying JS has `__esModule` or not, or is even native esm
            return true;
        }
        // TypeScript files never have a synthetic default (as they are always emitted with an __esModule marker) _unless_ they contain an export= statement
        if !is_json_source_file(self.ast, file) {
            return self.has_export_assignment_symbol(module_symbol);
        }

        // JSON files have a synthetic default if they do not contain ES2015+ module syntax _and_ do not have an __esModule marker
        let external_module_indicator =
            with_source_file_info(self.ast, file, |info| info.external_module_indicator);
        (external_module_indicator.is_nil() || external_module_indicator == file)
            && self
                .resolve_export_by_name(
                    module_symbol,
                    "__esModule",
                    Node::NIL, /*sourceNode*/
                    dont_resolve_alias,
                )
                .is_nil()
    }

    // Go: checker/checker.go:15176 getEmitSyntaxForModuleSpecifierExpression
    pub fn get_emit_syntax_for_module_specifier_expression(
        &mut self,
        usage: Node,
    ) -> ResolutionMode {
        if is_string_literal_like(self.ast, usage) {
            return get_emit_syntax_for_usage_location(
                self.program,
                get_source_file_of_node(self.ast, usage),
                usage,
            );
        }
        ModuleKind::NONE
    }

    // Go: checker/checker.go:15183 errorNoModuleMemberSymbol
    pub fn error_no_module_member_symbol(
        &mut self,
        module_symbol: SymbolId,
        target_symbol: SymbolId,
        node: Node,
        name: Node,
    ) {
        if self.compiler_options.no_check.is_true() {
            return;
        }
        let module_name = self.get_fully_qualified_name(module_symbol, node);
        let declaration_name = declaration_name_to_string(self.ast, name);
        let mut suggestion = SymbolId::NIL;
        if is_identifier(self.ast, name) {
            suggestion = self.get_suggested_symbol_for_nonexistent_module(name, target_symbol);
        }
        if suggestion.is_some() {
            let suggestion_name = self.symbol_to_string(suggestion);
            // PORT: Go adds related info to the diagnostic returned by
            // `c.error`. Build, annotate, then add (see the file comment).
            let mut diagnostic = new_diagnostic_for_node(
                self.ast,
                name,
                diag::X_0_has_no_exported_member_named_1_Did_you_mean_2,
                args![module_name, declaration_name, suggestion_name],
            );
            let value_declaration = self.sym(suggestion).value_declaration;
            if value_declaration.is_some() {
                diagnostic.add_related_info(Some(create_diagnostic_for_node(
                    self.ast,
                    value_declaration,
                    diag::X_0_is_declared_here,
                    args![suggestion_name],
                )));
            }
            self.add_diagnostic(diagnostic);
        } else {
            let exports = self.sym(module_symbol).exports;
            if self.symbols.get(exports, &Name::DEFAULT).is_some() {
                self.error(
                    name,
                    diag::Module_0_has_no_exported_member_1_Did_you_mean_to_use_import_1_from_0_instead,
                    args![module_name, declaration_name],
                );
            } else {
                self.report_non_exported_member(
                    name,
                    &declaration_name,
                    module_symbol,
                    &module_name,
                );
            }
        }
    }
}

// PORT: Go compares `*diagnostics.Message` pointers. A nil message is `None`.
pub(crate) fn message_is(message: Option<&'static Message>, target: &'static Message) -> bool {
    message.is_some_and(|m| std::ptr::eq(m, target))
}

// PORT: Go `resolvedModule.IsResolved()` (nil-safe method on `*ResolvedModule`).
pub(crate) fn is_resolved_module(resolved_module: Option<&ResolvedModule>) -> bool {
    resolved_module.is_some_and(|r| !r.resolved_file_name.is_empty())
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:15208 reportNonExportedMember
    pub fn report_non_exported_member(
        &mut self,
        name: Node,
        declaration_name: &str,
        module_symbol: SymbolId,
        module_name: &str,
    ) {
        let mut local_symbol = SymbolId::NIL;
        let locals = self.sym(module_symbol).value_declaration.locals(self.ast);
        if locals.is_some() {
            local_symbol = self
                .symbols
                .get_text(&self.ast.names, locals, name.text(self.ast));
        }
        let exports = self.sym(module_symbol).exports;
        if local_symbol.is_some() {
            let exported_equals_symbol = self.symbols.get(exports, &Name::EXPORT_EQUALS);
            if exported_equals_symbol.is_some() {
                if self
                    .get_symbol_if_same_reference(exported_equals_symbol, local_symbol)
                    .is_some()
                {
                    self.report_invalid_import_equals_export_member(name, declaration_name);
                } else {
                    self.error(
                        name,
                        diag::Module_0_has_no_exported_member_1,
                        args![module_name, declaration_name],
                    );
                }
            } else {
                // PORT: Go `findInMap(exports, ...)` over the symbol table values.
                let mut exported_symbol = SymbolId::NIL;
                for symbol in self.symbols.values(exports) {
                    if self
                        .get_symbol_if_same_reference(symbol, local_symbol)
                        .is_some()
                    {
                        exported_symbol = symbol;
                        break;
                    }
                }
                let mut diagnostic = if exported_symbol.is_some() {
                    let exported_name = self.symbol_to_string(exported_symbol);
                    new_diagnostic_for_node(
                        self.ast,
                        name,
                        diag::Module_0_declares_1_locally_but_it_is_exported_as_2,
                        args![module_name, declaration_name, exported_name],
                    )
                } else {
                    new_diagnostic_for_node(
                        self.ast,
                        name,
                        diag::Module_0_declares_1_locally_but_it_is_not_exported,
                        args![module_name, declaration_name],
                    )
                };
                let declarations = self.sym(local_symbol).declarations.clone();
                for (i, decl) in declarations.iter().enumerate() {
                    let message = if i == 0 {
                        diag::X_0_is_declared_here
                    } else {
                        diag::X_and_here
                    };
                    diagnostic.add_related_info(Some(create_diagnostic_for_node(
                        self.ast,
                        *decl,
                        message,
                        args![declaration_name],
                    )));
                }
                self.add_diagnostic(diagnostic);
            }
        } else {
            self.error(
                name,
                diag::Module_0_has_no_exported_member_1,
                args![module_name, declaration_name],
            );
        }
    }

    // Go: checker/checker.go:15240 reportInvalidImportEqualsExportMember
    pub fn report_invalid_import_equals_export_member(
        &mut self,
        name: Node,
        declaration_name: &str,
    ) {
        self.error(
            name,
            diag::X_0_can_only_be_imported_by_using_a_default_import,
            args![declaration_name],
        );
    }

    // Go: checker/checker.go:15250 getTargetOfExportSpecifier
    pub fn get_target_of_export_specifier(
        &mut self,
        node: Node,
        meaning: SymbolFlags,
        dont_resolve_alias: bool,
    ) -> SymbolId {
        let name = node.property_name_or_name(self.ast);
        if module_export_name_is_default(self.ast, name) {
            let specifier = self.get_module_specifier_for_import_or_export(node);
            if specifier.is_some() {
                let import_attributes_type = self.get_type_from_import_attributes(
                    get_import_attributes(self.ast, node.parent(self.ast).parent(self.ast)),
                );
                let module_symbol = self.resolve_external_module_name(
                    node,
                    specifier,
                    false, /*ignoreErrors*/
                    import_attributes_type,
                );
                if module_symbol.is_some() {
                    return self.get_target_of_module_default(
                        module_symbol,
                        node,
                        dont_resolve_alias,
                    );
                }
            }
        }
        let export_declaration = node.parent(self.ast).parent(self.ast);
        let resolved = if export_declaration.module_specifier(self.ast).is_some() {
            self.get_external_module_member(export_declaration, node, dont_resolve_alias)
        } else if is_string_literal(self.ast, name) {
            SymbolId::NIL
        } else {
            self.resolve_entity_name(
                name,
                meaning,
                false, /*ignoreErrors*/
                dont_resolve_alias,
                Node::NIL, /*location*/
            )
        };
        self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
        resolved
    }

    // Go: checker/checker.go:15275 getTargetOfExportAssignment
    pub fn get_target_of_export_assignment(&mut self, node: Node) -> SymbolId {
        // An `export =` / `export default` inside a namespace/module block is a grammar error;
        // checkExportAssignment reports it and returns without resolving the expression. Mirror that
        // bail-out here (using the same container computation) so that alias resolution triggered by
        // the emit resolver does not resolve — and report "Cannot find name" diagnostics on — the
        // expression, which would produce diagnostics inconsistent with checking.
        if is_contained_by_namespace(self.ast, node) {
            return SymbolId::NIL;
        }
        let resolved = self.get_target_of_alias_like_expression(node.expression(self.ast));
        self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
        resolved
    }

    // Go: checker/checker.go:15295 getTargetOfAliasLikeExpression
    pub fn get_target_of_alias_like_expression(&mut self, expression: Node) -> SymbolId {
        if is_class_expression(self.ast, expression) {
            let t = self.check_expression_cached(expression);
            return self.ty(t).symbol;
        }
        if !is_entity_name(self.ast, expression) && !is_entity_name_expression(self.ast, expression)
        {
            return SymbolId::NIL;
        }
        let alias_like = self.resolve_entity_name(
            expression,
            SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
            true,      /*ignoreErrors*/
            true,      /*dontResolveAlias*/
            Node::NIL, /*location*/
        );
        if alias_like.is_some() {
            return alias_like;
        }
        self.check_expression_cached(expression);
        self.get_resolved_symbol_or_nil(expression)
    }

    // Go: checker/checker.go:15310 getTargetOfNamespaceExportDeclaration
    pub fn get_target_of_namespace_export_declaration(&mut self, node: Node) -> SymbolId {
        if can_have_symbol(self.ast, node.parent(self.ast)) {
            let resolved = self.resolve_external_module_symbol(
                node.parent(self.ast).symbol(self.ast),
                true, /*dontResolveAlias*/
            );
            self.mark_symbol_of_alias_declaration_if_type_only(node, Node::NIL);
            return resolved;
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:15319 getTargetOfAccessExpression
    pub fn get_target_of_access_expression(&mut self, node: Node) -> SymbolId {
        if is_binary_expression(self.ast, node.parent(self.ast)) {
            let expr = node.parent(self.ast);
            if expr.left(self.ast) == node
                && expr.operator_token(self.ast).kind(self.ast) == SyntaxKind::EqualsToken
            {
                return self.get_target_of_alias_like_expression(expr.right(self.ast));
            }
        }
        SymbolId::NIL
    }
    // Go: checker/checker.go:15382 markSymbolOfAliasDeclarationIfTypeOnly
    //
    // Marks a symbol as type-only if its declaration is syntactically type-only.
    // If it is not itself marked type-only, but resolves to a type-only alias
    // somewhere in its resolution chain, save a reference to the type-only alias declaration
    // so the alias _not_ marked type-only can be identified as _transitively_ type-only.
    //
    // This function is called on each alias declaration that could be type-only or resolve to
    // another type-only alias during `resolveAlias`, so that later, when an alias is used in a
    // JS-emitting expression, we can quickly determine if that symbol is effectively type-only
    // and issue an error if so.
    pub fn mark_symbol_of_alias_declaration_if_type_only(
        &mut self,
        alias_declaration: Node,
        export_star_declaration: Node,
    ) -> bool {
        if alias_declaration.is_nil() || !is_declaration_node(self.ast, alias_declaration) {
            return false;
        }
        // If the declaration itself is type-only, mark it and return. No need to check what it resolves to.
        let source_symbol = self.get_symbol_of_declaration(alias_declaration);
        let links = self.alias_symbol_links.get(source_symbol);
        if links.type_only_declaration.is_nil()
            && is_type_only_import_or_export_declaration(self.ast, alias_declaration)
        {
            links.type_only_declaration = alias_declaration;
            return true;
        }
        if links.type_only_declaration.is_nil() && export_star_declaration.is_some() {
            links.type_only_declaration = export_star_declaration;
            return true;
        }
        links.type_only_declaration.is_some()
    }

    // Go: checker/checker.go:16144 getTargetOfAliasDeclaration
    pub fn get_target_of_alias_declaration(&mut self, node: Node) -> SymbolId {
        if node.is_nil() {
            return SymbolId::NIL;
        }
        // SUBMILLI INTERVENTION (O-110): row `prelude-import-noop`, a
        // forgiven import's names alias the globals of their names (`relax`);
        // nothing in `pin` mode; Go: checker.go:getTargetOfAliasDeclaration
        if let Some(global) = self.hook_prelude_import_noop_target(node) {
            return global;
        }
        match node.kind(self.ast) {
            SyntaxKind::ImportEqualsDeclaration => {
                return self.get_target_of_import_equals_declaration(node);
            }
            SyntaxKind::ImportClause => return self.get_target_of_import_clause(node),
            SyntaxKind::NamespaceImport => return self.get_target_of_namespace_import(node),
            SyntaxKind::NamespaceExport => return self.get_target_of_namespace_export(node),
            SyntaxKind::ImportSpecifier => {
                return self.get_target_of_import_specifier(node);
            }
            SyntaxKind::ExportSpecifier => {
                return self.get_target_of_export_specifier(
                    node,
                    SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
                    true, /*dontRecursivelyResolve*/
                );
            }
            SyntaxKind::ExportAssignment => return self.get_target_of_export_assignment(node),
            SyntaxKind::NamespaceExportDeclaration => {
                return self.get_target_of_namespace_export_declaration(node);
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                return self.resolve_entity_name(
                    node.name(self.ast),
                    SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
                    true,      /*ignoreErrors*/
                    true,      /*dontRecursivelyResolve*/
                    Node::NIL, /*location*/
                );
            }
            SyntaxKind::PropertyAssignment => {
                return self.get_target_of_alias_like_expression(node.initializer(self.ast));
            }
            SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression => {
                return self.get_target_of_access_expression(node);
            }
            _ => {}
        }
        panic!(
            "Unhandled case in getTargetOfAliasDeclaration: {:?}",
            node.kind(self.ast)
        );
    }

    // Go: checker/checker.go:16180 resolveEntityName
    //
    // Resolves a qualified name and any involved aliases.
    pub fn resolve_entity_name(
        &mut self,
        name: Node,
        meaning: SymbolFlags,
        ignore_errors: bool,
        dont_resolve_alias: bool,
        location: Node,
    ) -> SymbolId {
        if node_is_missing(self.ast, name) {
            return SymbolId::NIL;
        }
        let mut symbol;
        match name.kind(self.ast) {
            SyntaxKind::Identifier => {
                let mut message: Option<NameNotFound> = None;
                if !ignore_errors {
                    if meaning == SymbolFlags::NAMESPACE || node_is_synthesized(self.ast, name) {
                        message = Some(NameNotFound::Message(diag::Cannot_find_namespace_0));
                    } else {
                        // PERF: the resolver builds this message only when
                        // the name is not found (see `NameNotFound`).
                        message = Some(NameNotFound::CannotFindName(get_first_identifier(
                            self.ast, name,
                        )));
                    }
                }
                let mut resolve_location = location;
                if resolve_location.is_nil() {
                    resolve_location = name;
                }
                // PERF: U1 (a). The name interned at parse
                // (`Node::text_name`) goes to each resolve call with its
                // text (`Checker::resolver_name_text`), so neither the node data nor
                // an intern is needed.
                let name_key = name.text_name(self.ast);
                if meaning == SymbolFlags::NAMESPACE {
                    let resolved = self.resolve_name(
                        resolve_location,
                        self.resolver_name_text(name_key.clone()),
                        meaning,
                        None,
                        true,  /*isUse*/
                        false, /*excludeGlobals*/
                    );
                    symbol = self.get_merged_symbol(resolved);
                    if symbol.is_nil() {
                        let resolved_alias = self.resolve_name(
                            resolve_location,
                            self.resolver_name_text(name_key.clone()),
                            SymbolFlags::ALIAS,
                            None,
                            true,  /*isUse*/
                            false, /*excludeGlobals*/
                        );
                        let alias = self.get_merged_symbol(resolved_alias);
                        if alias.is_some() && self.sym(alias).name == Name::EXPORT_EQUALS {
                            // resolve typedefs exported from commonjs, stored on the module symbol
                            symbol = self.sym(alias).parent;
                        }
                    }
                    if symbol.is_nil() && message.is_some() {
                        let resolve_name = self.resolve_name.clone();
                        let text = self.resolver_name_text(name_key);
                        resolve_name(
                            self,
                            resolve_location,
                            text,
                            meaning,
                            message,
                            true,  /*isUse*/
                            false, /*excludeGlobals*/
                        );
                    }
                } else {
                    let resolve_name = self.resolve_name.clone();
                    let text = self.resolver_name_text(name_key);
                    let resolved = resolve_name(
                        self,
                        resolve_location,
                        text,
                        meaning,
                        message,
                        true,  /*isUse*/
                        false, /*excludeGlobals*/
                    );
                    symbol = self.get_merged_symbol(resolved);
                }
            }
            SyntaxKind::QualifiedName => {
                symbol = self.resolve_qualified_name(
                    name,
                    name.left(self.ast),
                    name.right(self.ast),
                    meaning,
                    ignore_errors,
                    location,
                );
            }
            SyntaxKind::PropertyAccessExpression => {
                symbol = self.resolve_qualified_name(
                    name,
                    name.expression(self.ast),
                    name.name(self.ast),
                    meaning,
                    ignore_errors,
                    location,
                );
            }
            _ => panic!("Unknown entity name kind"),
        }
        if symbol.is_some() && symbol != self.unknown_symbol {
            if !node_is_synthesized(self.ast, name)
                && is_entity_name(self.ast, name)
                && (self.sym(symbol).flags.intersects(SymbolFlags::ALIAS)
                    || name.parent(self.ast).is_some()
                        && name.parent(self.ast).kind(self.ast) == SyntaxKind::ExportAssignment)
            {
                self.mark_symbol_of_alias_declaration_if_type_only(
                    get_alias_declaration_from_name(self.ast, name),
                    Node::NIL,
                );
            }
            // We know a symbol with the given meaning exists along the alias chain, so resolve until we find it.
            while !self.sym(symbol).flags.intersects(meaning)
                && !dont_resolve_alias
                && self.sym(symbol).flags.intersects(SymbolFlags::ALIAS)
            {
                symbol = self.resolve_alias(symbol);
            }
        }
        symbol
    }

    // Go: checker/checker.go:16663 ResolveAlias
    pub fn resolve_alias_exported(&mut self, symbol: SymbolId) -> (SymbolId, bool) {
        if symbol.is_nil() {
            return (SymbolId::NIL, false);
        }
        let resolved = self.resolve_alias(symbol);
        (resolved, resolved != self.unknown_symbol)
    }

    // Go: checker/checker.go:16674 resolveAlias
    // Resolve an alias symbol to the first target symbol in the resolution chain that includes some other
    // meaning. Pure aliases are eagerly resolved and any type-only markers are back-propagated to the original
    // symbol. The function panics if the argument is not a symbol with an alias meaning.
    pub fn resolve_alias(&mut self, symbol: SymbolId) -> SymbolId {
        if !self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            panic!("Should only get alias here");
        }
        if self.alias_symbol_links.get(symbol).alias_target.is_nil() {
            if !self.push_type_resolution(
                TypeSystemEntity::Symbol(symbol),
                TypeSystemPropertyName::ALIAS_TARGET,
            ) {
                return self.unknown_symbol;
            }
            let node = self.get_declaration_of_alias_symbol(symbol);
            if node.is_nil() {
                panic!(
                    "Unexpected nil in resolveAlias for symbol: {}",
                    self.symbol_to_string(symbol)
                );
            }
            let mut target = self.get_target_of_alias_declaration(node);
            if is_non_local_alias(
                &self.symbols,
                target,
                SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
            ) {
                // When the target is a pure alias, we transitively resolve and propagate any typeOnlyDeclaration
                target = self.resolve_indirection_alias(symbol, target);
            }
            let alias_target = if target.is_some() {
                target
            } else {
                self.unknown_symbol
            };
            self.alias_symbol_links.get(symbol).alias_target = alias_target;
            if !self.pop_type_resolution() {
                let symbol_text = self.symbol_to_string(symbol);
                self.error(
                    node,
                    diag::Circular_definition_of_import_alias_0,
                    args![symbol_text],
                );
                let unknown_symbol = self.unknown_symbol;
                self.alias_symbol_links.get(symbol).alias_target = unknown_symbol;
            }
        }
        self.alias_symbol_links.get(symbol).alias_target
    }

    // Go: checker/checker.go:16701 resolveIndirectionAlias
    pub fn resolve_indirection_alias(&mut self, source: SymbolId, target: SymbolId) -> SymbolId {
        let resolved = self.resolve_alias(target);
        let result = self.get_merged_symbol(resolved);
        let target_type_only_declaration =
            self.alias_symbol_links.get(target).type_only_declaration;
        if target_type_only_declaration.is_some() {
            let source_links = self.alias_symbol_links.get(source);
            if source_links.type_only_declaration.is_nil() {
                source_links.type_only_declaration = target_type_only_declaration;
            }
        }
        result
    }

    // Go: checker/checker.go:16711 tryResolveAlias
    pub fn try_resolve_alias(&mut self, symbol: SymbolId) -> SymbolId {
        let alias_target = self.alias_symbol_links.get(symbol).alias_target;
        if alias_target.is_some()
            || self.find_resolution_cycle_start_index(
                TypeSystemEntity::Symbol(symbol),
                TypeSystemPropertyName::ALIAS_TARGET,
            ) < 0
        {
            return self.resolve_alias(symbol);
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:16719 resolveAliasWithDeprecationCheck
    pub fn resolve_alias_with_deprecation_check(
        &mut self,
        symbol: SymbolId,
        location: Node,
    ) -> SymbolId {
        let mut symbol = symbol;
        if !self.sym(symbol).flags.intersects(SymbolFlags::ALIAS)
            || self.is_deprecated_symbol(symbol)
            || self.get_declaration_of_alias_symbol(symbol).is_nil()
        {
            return symbol;
        }
        let target_symbol = self.resolve_alias(symbol);
        if target_symbol == self.unknown_symbol {
            return target_symbol;
        }
        while self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            let target = self.get_immediate_aliased_symbol(symbol);
            if target.is_some() {
                if target == target_symbol {
                    break;
                }
                if !self.sym(target).declarations.is_empty() {
                    if self.is_deprecated_symbol(target) {
                        let declarations = self.sym(target).declarations.clone();
                        let name = self.sym(target).name.clone();
                        self.add_deprecated_suggestion(
                            location,
                            &declarations,
                            self.ast.names.text(&name),
                        );
                        break;
                    } else {
                        if symbol == target_symbol {
                            break;
                        }
                        symbol = target;
                    }
                }
            } else {
                break;
            }
        }
        target_symbol
    }

    // Go: checker/checker.go:16771 getSymbolFlags
    // Gets combined flags of a `symbol` and all alias targets it resolves to. `resolveAlias`
    // is typically recursive over chains of aliases, but stops mid-chain if an alias is merged
    // with another exported symbol, e.g.
    // ```ts
    // // a.ts
    // export const a = 0;
    // // b.ts
    // export { a } from "./a";
    // export type a = number;
    // // c.ts
    // import { a } from "./b";
    // ```
    // Calling `resolveAlias` on the `a` in c.ts would stop at the merged symbol exported
    // from b.ts, even though there is still more alias to resolve. Consequently, if we were
    // trying to determine if the `a` in c.ts has a value meaning, looking at the flags on
    // the local symbol and on the symbol returned by `resolveAlias` is not enough.
    // @returns SymbolFlags.All if `symbol` is an alias that ultimately resolves to `unknown`;
    // combined flags of all alias targets otherwise.
    pub fn get_symbol_flags(&mut self, symbol: SymbolId) -> SymbolFlags {
        self.get_symbol_flags_ex(
            symbol, false, /*excludeTypeOnlyMeanings*/
            false, /*excludeLocalMeanings*/
        )
    }

    // Go: checker/checker.go:16775 getSymbolFlagsEx
    pub fn get_symbol_flags_ex(
        &mut self,
        symbol: SymbolId,
        exclude_type_only_meanings: bool,
        exclude_local_meanings: bool,
    ) -> SymbolFlags {
        let mut symbol = symbol;
        let mut seen_symbols: FxHashSet<SymbolId> = FxHashSet::default();
        let mut flags = SymbolFlags::NONE;
        if !exclude_local_meanings {
            flags = self.sym(symbol).flags;
        }
        while self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            if exclude_type_only_meanings && self.get_type_only_alias_declaration(symbol).is_some()
            {
                break;
            }
            let resolved = self.resolve_alias(symbol);
            let target = self.get_export_symbol_of_value_symbol_if_exported(resolved);
            if target == self.unknown_symbol {
                return SymbolFlags::ALL;
            }
            if self.sym(target).flags.intersects(SymbolFlags::ALIAS) {
                // Optimization - try to avoid creating or adding to `seenSymbols` if possible
                if target == symbol || seen_symbols.contains(&target) {
                    break;
                }
                if seen_symbols.is_empty() {
                    seen_symbols.insert(symbol);
                }
                seen_symbols.insert(target);
            }
            flags |= self.sym(target).flags;
            symbol = target;
        }
        flags
    }

    // Go: checker/checker.go:16805 getDeclarationOfAliasSymbol
    pub fn get_declaration_of_alias_symbol(&self, symbol: SymbolId) -> Node {
        self.sym(symbol)
            .declarations
            .iter()
            .rev()
            .copied()
            .find(|&d| is_alias_symbol_declaration(self.ast, d))
            .unwrap_or(Node::NIL)
    }
}
