//! Resolves a module specifier to a module symbol, reports failures, and wraps
//! ES module interop.
//!
//! PORT: Go `module.GetResolutionDiagnostic` and a few `core` helpers have
//! no port in this crate. Private copies that follow the Go code exactly live
//! in the `module_helpers` and `core_helpers` modules here. The
//! `tspath_names` module names the tspath functions this module uses.
//!
//! PORT: Go `c.program.X(...)` methods are free functions with the Go snake
//! names. `*module.ResolvedModule` is `Option<&ResolvedModule>`.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:15329 getModuleSpecifierForImportOrExport
    pub fn get_module_specifier_for_import_or_export(&mut self, node: Node) -> Node {
        match node.kind(self.ast) {
            SyntaxKind::ImportClause => {
                return get_module_specifier_from_node(self.ast, node.parent(self.ast));
            }
            SyntaxKind::ImportEqualsDeclaration => {
                if is_external_module_reference(self.ast, node.module_reference(self.ast)) {
                    return node.module_reference(self.ast).expression(self.ast);
                } else {
                    return Node::NIL;
                }
            }
            SyntaxKind::NamespaceImport => {
                return get_module_specifier_from_node(
                    self.ast,
                    node.parent(self.ast).parent(self.ast),
                );
            }
            SyntaxKind::ImportSpecifier => {
                return get_module_specifier_from_node(
                    self.ast,
                    node.parent(self.ast).parent(self.ast).parent(self.ast),
                );
            }
            SyntaxKind::NamespaceExport => {
                return get_module_specifier_from_node(self.ast, node.parent(self.ast));
            }
            SyntaxKind::ExportSpecifier => {
                return get_module_specifier_from_node(
                    self.ast,
                    node.parent(self.ast).parent(self.ast),
                );
            }
            _ => {}
        }
        panic!("Unhandled case in getModuleSpecifierForImportOrExport");
    }
}

// Go: checker/checker.go:15351 getModuleSpecifierFromNode
pub fn get_module_specifier_from_node(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            return node.module_specifier(ast);
        }
        SyntaxKind::ExportDeclaration => return node.module_specifier(ast),
        _ => {}
    }
    panic!(
        "Unhandled case in getModuleSpecifierFromNode: {:?}",
        node.kind(ast)
    );
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:15400 resolveExternalModuleName
    pub fn resolve_external_module_name(
        &mut self,
        location: Node,
        module_reference_expression: Node,
        ignore_errors: bool,
        import_attributes_type: TypeId,
    ) -> SymbolId {
        let mut error_message = self
            .get_cannot_resolve_module_name_error_for_specific_module(module_reference_expression);
        if error_message.is_none() {
            error_message = Some(diag::Cannot_find_module_0_or_its_corresponding_type_declarations);
        }
        let ignore_errors = ignore_errors || self.compiler_options.no_check.is_true();
        self.resolve_external_module_name_worker(
            location,
            module_reference_expression,
            if ignore_errors { None } else { error_message },
            ignore_errors,
            false, /*isForAugmentation*/
            import_attributes_type,
        )
    }

    // Go: checker/checker.go:15409 getCannotResolveModuleNameErrorForSpecificModule
    pub fn get_cannot_resolve_module_name_error_for_specific_module(
        &mut self,
        module_name: Node,
    ) -> Option<&'static Message> {
        if is_string_literal(self.ast, module_name) {
            if core_helpers::is_node_core_module(module_name.text(self.ast)) {
                if self.compiler_options.uses_wildcard_types() {
                    return Some(diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_node_Try_npm_i_save_dev_types_Slashnode);
                }
                return Some(
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_node_Try_npm_i_save_dev_types_Slashnode_and_then_add_node_to_the_types_field_in_your_tsconfig,
                );
            }
        }
        None
    }

    // Go: checker/checker.go:15421 resolveExternalModuleNameWorker
    pub fn resolve_external_module_name_worker(
        &mut self,
        location: Node,
        module_reference_expression: Node,
        module_not_found_error: Option<&'static Message>,
        ignore_errors: bool,
        is_for_augmentation: bool,
        import_attributes_type: TypeId,
    ) -> SymbolId {
        if is_string_literal_like(self.ast, module_reference_expression) {
            // ts#63915, Go N' checker.go:15418: a source phase import has no
            // module symbol.
            if is_source_phase_import(self.ast, module_reference_expression.parent(self.ast)) {
                return SymbolId::NIL;
            }
            return self.resolve_external_module(
                location,
                module_reference_expression.text(self.ast),
                module_not_found_error,
                if !ignore_errors {
                    module_reference_expression
                } else {
                    Node::NIL
                },
                is_for_augmentation,
                import_attributes_type,
            );
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:15431 getExternalModuleFileFromDeclaration
    pub fn get_external_module_file_from_declaration(&mut self, declaration: Node) -> Node {
        let mut specifier = Node::NIL;
        if declaration.kind(self.ast) == SyntaxKind::ModuleDeclaration {
            if is_string_literal(self.ast, declaration.name(self.ast)) {
                specifier = declaration.name(self.ast);
            }
        } else {
            specifier = get_external_module_name(self.ast, declaration);
        }
        let mut import_attributes_type = TypeId::NIL;
        if has_import_attributes(self.ast, declaration) {
            import_attributes_type =
                self.get_type_from_import_attributes(get_import_attributes(self.ast, declaration));
        }
        // This is only used by emit and type printing, after checking has already reported any
        // resolution errors for this specifier. Resolve with ignoreErrors so that these queries
        // don't add new diagnostics (e.g. an implicit-any-module suggestion) as a side effect.
        // (ts#64479, Go N' checker.go:15385)
        let module_symbol = self.resolve_external_module_name_worker(
            specifier,
            specifier,
            None,  /*moduleNotFoundError*/
            true,  /*ignoreErrors*/
            false, /*isForAugmentation*/
            import_attributes_type,
        );
        if module_symbol.is_nil() {
            return Node::NIL;
        }
        let decl = get_declaration_of_kind(
            self.ast,
            &self.symbols,
            module_symbol,
            SyntaxKind::SourceFile,
        );
        if decl.is_nil() {
            return Node::NIL;
        }
        decl
    }

    // Go: checker/checker.go:15458 resolveExternalModule
    pub fn resolve_external_module(
        &mut self,
        location: Node,
        module_reference: &str,
        module_not_found_error: Option<&'static Message>,
        error_node: Node,
        is_for_augmentation: bool,
        import_attributes_type: TypeId,
    ) -> SymbolId {
        if error_node.is_some() && module_reference.starts_with("@types/") {
            let without_at_type_prefix = &module_reference["@types/".len()..];
            self.error(
                error_node,
                diag::Cannot_import_type_declaration_files_Consider_importing_0_instead_of_1,
                args![without_at_type_prefix, module_reference],
            );
        }
        let import_attributes_type = if import_attributes_type.is_nil() {
            self.empty_object_type
        } else {
            import_attributes_type
        };

        let ambient_module =
            self.try_find_ambient_module(module_reference, true /*withAugmentations*/);
        if ambient_module.is_some() {
            return self.try_resolve_pattern_ambient_module(
                ambient_module,
                module_reference,
                import_attributes_type,
            );
        }

        let importing_source_file = get_source_file_of_node(self.ast, location);
        let mut context_specifier = Node::NIL;
        let mode: ResolutionMode;

        if is_string_literal_like(self.ast, location)
            || location.parent(self.ast).is_some()
                && is_module_declaration(self.ast, location.parent(self.ast))
                && location.parent(self.ast).name(self.ast) == location
        {
            context_specifier = location;
        } else if is_module_declaration(self.ast, location) {
            context_specifier = location.name(self.ast);
        } else if is_literal_import_type_node(self.ast, location) {
            context_specifier = location.argument(self.ast).literal(self.ast);
        } else {
            let mut ancestor = find_ancestor(self.ast, location, |n| is_import_call(self.ast, n));
            if ancestor.is_some() {
                context_specifier = ancestor.arguments(self.ast).get(0);
            }

            if ancestor.is_nil() {
                ancestor =
                    find_ancestor(self.ast, location, |n| is_import_declaration(self.ast, n));
                if ancestor.is_some() {
                    context_specifier = ancestor.module_specifier(self.ast);
                }
            }
            if ancestor.is_nil() {
                ancestor =
                    find_ancestor(self.ast, location, |n| is_export_declaration(self.ast, n));
                if ancestor.is_some() {
                    context_specifier = ancestor.module_specifier(self.ast);
                }
            }
            if ancestor.is_nil() {
                ancestor = find_ancestor(self.ast, location, |n| {
                    is_import_equals_declaration(self.ast, n)
                });
                if ancestor.is_some() {
                    let module_refrence = ancestor.module_reference(self.ast);
                    if module_refrence.kind(self.ast) == SyntaxKind::ExternalModuleReference {
                        context_specifier = module_refrence.expression(self.ast);
                    }
                }
            }
        }

        if context_specifier.is_some() && is_string_literal_like(self.ast, context_specifier) {
            mode =
                get_mode_for_usage_location(self.program, importing_source_file, context_specifier);
        } else {
            mode = get_default_resolution_mode_for_file(self.program, importing_source_file);
        }

        // PERF: borrow the program's resolution instead of cloning it.
        let resolved_module_owner =
            get_resolved_module(self.program, importing_source_file, module_reference, mode);
        let resolved_module = resolved_module_owner.as_deref();

        let mut resolution_diagnostic: Option<&'static Message> = None;
        if error_node.is_some() && is_resolved_module(resolved_module) {
            resolution_diagnostic = module_helpers::get_resolution_diagnostic(
                self.ast,
                self.compiler_options,
                resolved_module.unwrap(),
                importing_source_file,
            );
        }

        let mut source_file = Node::NIL;
        if is_resolved_module(resolved_module)
            && (resolution_diagnostic.is_none()
                || message_is(
                    resolution_diagnostic,
                    diag::Module_0_was_resolved_to_1_but_jsx_is_not_set,
                ))
            && let Some(resolved) = resolved_module
        {
            source_file = get_source_file_for_resolved_module(self.program, resolved);
            // PORT: Go's autoimport alias resolver read and bound the file
            // here (DEL-001 deleted it with the language service).
        }

        if source_file.is_some() {
            // PORT: `resolvedModule` is resolved here, so the Go dereferences never see nil.
            let rm = resolved_module.unwrap();
            // If there's a resolutionDiagnostic we need to report it even if a sourceFile is found.
            if let Some(resolution_diagnostic) = resolution_diagnostic {
                self.error(
                    error_node,
                    resolution_diagnostic,
                    args![module_reference, rm.resolved_file_name],
                );
            }

            // ts#64638 (checker.go:15545): no disk-layout import
            // diagnostics for a custom (API) resolution.
            if error_node.is_some() && !rm.is_custom_resolution {
                // PORT: ts#64581 (checker.go:15546) also checks a relative
                // specifier that a content mapper output extension rewrites
                // (`checkDeclarationRewrite`). DEL-001 deleted the content
                // mappers, so no specifier is rewritten that way.
                if rm.resolved_using_ts_extension
                    && tspath_names::is_declaration_file_name(module_reference)
                {
                    if find_ancestor(self.ast, location, |n| is_emittable_import(self.ast, n))
                        .is_some()
                    {
                        let ts_extension = tspath_names::try_extract_ts_extension(module_reference);
                        if ts_extension.is_empty() {
                            panic!(
                                "should be able to extract TS extension from string that passes IsDeclarationFileName"
                            );
                        }
                        let suggested =
                            self.get_suggested_import_source(module_reference, ts_extension);
                        self.error(
                            error_node,
                            diag::A_declaration_file_cannot_be_imported_without_import_type_Did_you_mean_to_import_an_implementation_file_0_instead,
                            args![suggested],
                        );
                    }
                } else if rm.resolved_using_ts_extension
                    && !self.compiler_options.allow_importing_ts_extensions_from(
                        source_file_file_name(self.ast, importing_source_file),
                    )
                {
                    if find_ancestor(self.ast, location, |n| is_emittable_import(self.ast, n))
                        .is_some()
                    {
                        let mut ts_extension =
                            tspath_names::try_extract_ts_extension(module_reference);
                        if ts_extension.is_empty() {
                            // Fallback: do a best-effort extraction using strings.Contains.
                            // This handles cases where a wildcard pattern matches a TS extension that's
                            // not at the end of the module specifier, e.g., "#/foo.ts.omg" through "#/*.omg": "./src/*"
                            for &ext in tspath_names::SUPPORTED_TS_EXTENSIONS_FLAT {
                                if module_reference.contains(ext) {
                                    ts_extension = ext;
                                    break;
                                }
                            }
                        }
                        if ts_extension.is_empty() {
                            panic!(
                                "should be able to extract TS extension from string when resolvedUsingTsExtension is true"
                            );
                        }
                        self.error(
                            error_node,
                            diag::An_import_path_can_only_end_with_a_0_extension_when_allowImportingTsExtensions_is_enabled,
                            args![ts_extension],
                        );
                    }
                }
            }

            let source_file_symbol = source_file.symbol(self.ast);
            if source_file_symbol.is_some() {
                if error_node.is_some() {
                    if rm.is_external_library_import
                        && !resolution_extension_is_ts_or_json(&rm.extension)
                    {
                        self.error_on_implicit_any_module(
                            false, /*isError*/
                            error_node,
                            mode,
                            rm,
                            module_reference,
                        );
                    }
                }
                let merged = self.get_merged_symbol(source_file_symbol);
                return self.try_resolve_pattern_ambient_module(
                    merged,
                    module_reference,
                    import_attributes_type,
                );
            }
            let pattern_ambient_module = self.try_resolve_pattern_ambient_module(
                SymbolId::NIL, /*resolvedSymbol*/
                module_reference,
                import_attributes_type,
            );
            if pattern_ambient_module.is_some() {
                return pattern_ambient_module;
            }
            if error_node.is_some()
                && module_not_found_error.is_some()
                && !is_side_effect_import(self.ast, error_node)
            {
                self.error(
                    error_node,
                    diag::File_0_is_not_a_module,
                    args![rm.resolved_file_name],
                );
            }
            return SymbolId::NIL;
        }

        let pattern_ambient_module = self.try_resolve_pattern_ambient_module(
            SymbolId::NIL, /*resolvedSymbol*/
            module_reference,
            import_attributes_type,
        );
        if pattern_ambient_module.is_some() {
            return pattern_ambient_module;
        }

        if error_node.is_nil() {
            return SymbolId::NIL;
        }

        if is_resolved_module(resolved_module)
            && !resolution_extension_is_ts_or_json(&resolved_module.unwrap().extension)
            && resolution_diagnostic.is_none()
            || message_is(
                resolution_diagnostic,
                diag::Could_not_find_a_declaration_file_for_module_0_1_implicitly_has_an_any_type,
            )
        {
            // PORT: both sides of the condition imply `resolvedModule` is resolved.
            let rm = resolved_module.unwrap();
            if is_for_augmentation {
                self.error(
                    error_node,
                    diag::Invalid_module_name_in_augmentation_Module_0_resolves_to_an_untyped_module_at_1_which_cannot_be_augmented,
                    args![module_reference, rm.resolved_file_name],
                );
            } else {
                self.error_on_implicit_any_module(
                    self.no_implicit_any && module_not_found_error.is_some(),
                    error_node,
                    mode,
                    rm,
                    module_reference,
                );
            }
            return SymbolId::NIL;
        }

        if let Some(module_not_found_error) = module_not_found_error {
            // PORT: Go first reports a project reference whose output was not
            // built (`Output_file_0_has_not_been_built_from_source_file_1`,
            // `GetProjectReferenceFromSource`); DEL-012 deleted project
            // references.

            if let Some(resolution_diagnostic) = resolution_diagnostic {
                // PORT: a non-nil `resolutionDiagnostic` implies `resolvedModule` is resolved.
                let rm = resolved_module.unwrap();
                self.error(
                    error_node,
                    resolution_diagnostic,
                    args![module_reference, rm.resolved_file_name],
                );
            } else {
                if !self.compiler_options.get_resolve_json_module()
                    && tspath_names::file_extension_is(
                        module_reference,
                        tspath_names::EXTENSION_JSON,
                    )
                {
                    self.error(
                        error_node,
                        diag::Cannot_find_module_0_Consider_using_resolveJsonModule_to_import_module_with_json_extension,
                        args![module_reference],
                    );
                } else if let Some(rm) = resolved_module.filter(|r| !r.alternate_result.is_empty())
                {
                    let error_info = self.create_module_not_found_chain(
                        rm,
                        error_node,
                        module_reference,
                        mode,
                        module_reference,
                    );
                    self.add_diagnostic(new_diagnostic_chain_for_node(
                        self.ast,
                        Some(error_info),
                        error_node,
                        module_not_found_error,
                        args![module_reference],
                    ));
                } else {
                    self.error(error_node, module_not_found_error, args![module_reference]);
                }
            }
        }

        SymbolId::NIL
    }

    // Go: checker/checker.go:15781 tryResolvePatternAmbientModule
    // Resolves the module reference to a pattern ambient module, if one exists.
    // If a resolved symbol from regular module resolution exists and we have an empty import attributes type,
    // we prefer the resolved symbol.
    pub fn try_resolve_pattern_ambient_module(
        &mut self,
        resolved_symbol: SymbolId,
        module_reference: &str,
        import_attributes_type: TypeId,
    ) -> SymbolId {
        if self.is_empty_object_type(import_attributes_type) && resolved_symbol.is_some() {
            return resolved_symbol;
        }
        if !self.pattern_ambient_modules.is_empty() {
            // PERF: chkport1 item 3. Go filters a slice of pointers. A clone
            // of the whole list copied two strings per pattern on each call,
            // so the list is read by index and only candidates are cloned.
            // `initialize_checker` sets the list before any check.
            // PERF: the Go bytes of the module name are made once per call,
            // not three times per pattern (midway tests every import that
            // its paths do not resolve against many patterns).
            let module_reference_bytes = go_string_bytes(module_reference);
            let mut candidates: Vec<PatternAmbientModule> = Vec::new();
            debug_assert_eq!(
                self.pattern_ambient_module_go_bytes.len(),
                self.pattern_ambient_modules.len()
            );
            for i in 0..self.pattern_ambient_modules.len() {
                let symbol = self.pattern_ambient_modules[i].symbol;
                let module_attributes_type = self.get_type_of_module_import_attributes(symbol);
                let (prefix, suffix) = &self.pattern_ambient_module_go_bytes[i];
                let matches =
                    core_helpers::pattern_matches_go_bytes(prefix, suffix, &module_reference_bytes);
                if matches
                    && self.is_type_assignable_to(import_attributes_type, module_attributes_type)
                {
                    candidates.push(self.pattern_ambient_modules[i].clone());
                }
            }

            if !candidates.is_empty() {
                let augmentation = self.symbols.get_text(
                    &self.ast.names,
                    self.pattern_ambient_module_augmentations,
                    module_reference,
                );
                let augmentation_target = self.symbols.get_text(
                    &self.ast.names,
                    self.pattern_ambient_module_augmentation_targets,
                    module_reference,
                );

                if candidates.len() == 1 {
                    let merged_candidate = self.get_merged_symbol(candidates[0].symbol);
                    if augmentation.is_some() && augmentation_target == merged_candidate {
                        return self.get_merged_symbol(augmentation);
                    }
                    return merged_candidate;
                }

                let mut best_type_candidates: Vec<PatternAmbientModule> = Vec::new();
                'outer: for (i, candidate) in candidates.iter().enumerate() {
                    let candidate_type =
                        self.get_type_of_module_import_attributes(candidate.symbol);
                    for (j, other) in candidates.iter().enumerate() {
                        let other_type = self.get_type_of_module_import_attributes(other.symbol);
                        if i != j
                            && self.is_type_strict_subtype_of(other_type, candidate_type)
                            && !self.is_type_identical_to(other_type, candidate_type)
                        {
                            continue 'outer;
                        }
                    }
                    best_type_candidates.push(candidate.clone());
                }
                if best_type_candidates.len() == 1 {
                    let merged_candidate = self.get_merged_symbol(best_type_candidates[0].symbol);
                    if augmentation.is_some() && augmentation_target == merged_candidate {
                        return self.get_merged_symbol(augmentation);
                    }
                    return merged_candidate;
                }
                let pattern_symbol =
                    core_helpers::find_best_pattern_match(&best_type_candidates, module_reference)
                        .map(|p| p.symbol)
                        .unwrap_or(SymbolId::NIL);
                let merged_candidate = self.get_merged_symbol(pattern_symbol);
                if augmentation.is_some() && augmentation_target == merged_candidate {
                    return self.get_merged_symbol(augmentation);
                }
                return merged_candidate;
            }
        }
        resolved_symbol
    }
}

// Go: checker/checker.go:15833 resolutionExtensionIsTSOrJson
pub fn resolution_extension_is_ts_or_json(ext: &str) -> bool {
    tspath_names::extension_is_ts(ext) || ext == tspath_names::EXTENSION_JSON
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:15837 getSuggestedImportSource
    pub fn get_suggested_import_source(
        &mut self,
        module_reference: &str,
        ts_extension: &str,
    ) -> String {
        let import_source_without_extension =
            tspath_names::remove_extension(module_reference, ts_extension);

        // Direct users to import source with .js extension if outputting an ES module.
        // @see https://github.com/microsoft/TypeScript/issues/42151
        let prefer_ts = tspath_names::is_declaration_file_name(module_reference)
            && self
                .compiler_options
                .allow_importing_ts_extensions
                .is_true();
        let ext = if ts_extension == tspath_names::EXTENSION_MTS
            || ts_extension == tspath_names::EXTENSION_DMTS
        {
            if prefer_ts { ".mts" } else { ".mjs" }
        } else if ts_extension == tspath_names::EXTENSION_CTS
            || ts_extension == tspath_names::EXTENSION_DCTS
        {
            if prefer_ts { ".cts" } else { ".cjs" }
        } else if prefer_ts {
            ".ts"
        } else {
            ".js"
        };

        format!("{import_source_without_extension}{ext}")
    }

    // Go: checker/checker.go:15884 errorOnImplicitAnyModule
    // PORT: Go takes `*module.ResolvedModule` and dereferences it without a nil
    // check. Every caller passes a resolved module, so this takes a reference.
    pub fn error_on_implicit_any_module(
        &mut self,
        is_error: bool,
        error_node: Node,
        mode: ResolutionMode,
        resolved_module: &ResolvedModule,
        module_reference: &str,
    ) {
        if is_side_effect_import(self.ast, error_node) {
            return;
        }

        let mut error_info: Option<Diagnostic> = None;
        if !tspath_names::is_external_module_name_relative(module_reference)
            && !resolved_module.package_id.name.is_empty()
        {
            error_info = Some(self.create_module_not_found_chain(
                resolved_module,
                error_node,
                module_reference,
                mode,
                &resolved_module.package_id.name,
            ));
        }
        self.add_error_or_suggestion(
            is_error,
            new_diagnostic_chain_for_node(
                self.ast,
                error_info,
                error_node,
                diag::Could_not_find_a_declaration_file_for_module_0_1_implicitly_has_an_any_type,
                args![module_reference, resolved_module.resolved_file_name],
            ),
        );
    }

    // Go: checker/checker.go:15905 createModuleNotFoundChain
    pub fn create_module_not_found_chain(
        &mut self,
        _resolved_module: &ResolvedModule,
        error_node: Node,
        module_reference: &str,
        mode: ResolutionMode,
        package_name: &str,
    ) -> Diagnostic {
        // Store the original packageName for repopulateInfo before any modifications
        let mut stored_package_name = package_name;
        if stored_package_name == module_reference {
            stored_package_name = "";
        }

        // PERF: chkport1 item 3. Go `program.GetPackagesMap()` builds the
        // map once per program; the port's builds it on each call, so the
        // checker's memo (Go `c.packagesMap`) is passed in.
        let program = self.program;
        let details = create_module_not_found_chain_with(
            program,
            get_source_file_of_node(self.ast, error_node),
            module_reference,
            mode,
            package_name,
            || self.get_packages_map(),
        );
        let mut result =
            new_diagnostic_for_node(self.ast, error_node, details.message, details.args);
        result.set_repopulate_info(Some(Rc::new(RepopulateDiagnosticInfo {
            kind: RepopulateDiagnosticKind::MODULE_NOT_FOUND,
            module_reference: module_reference.to_string(),
            mode,
            package_name: stored_package_name.to_string(),
        })));
        result
    }

    // Go: checker/checker.go:15932 tryFindAmbientModule
    pub fn try_find_ambient_module(
        &mut self,
        module_name: &str,
        with_augmentations: bool,
    ) -> SymbolId {
        if tspath_names::is_external_module_name_relative(module_name) {
            return SymbolId::NIL;
        }
        // PERF: chkport1 item 3. Go concatenates the three strings; `format!`
        // runs the formatting machinery for each lookup.
        let mut quoted = String::with_capacity(module_name.len() + 2);
        quoted.push('"');
        quoted.push_str(module_name);
        quoted.push('"');
        let symbol = self.get_symbol(
            self.globals,
            &self.ast.names.intern(&quoted),
            SymbolFlags::VALUE_MODULE,
        );
        // merged symbol is module declaration symbol combined with all augmentations
        if with_augmentations {
            return self.get_merged_symbol(symbol);
        }
        symbol
    }

    // Go: checker/checker.go:15944 GetAmbientModules
    // PORT: Go `sync.Once` becomes the `ambient_modules_once` flag.
    pub fn get_ambient_modules(&mut self) -> Vec<SymbolId> {
        if !self.ambient_modules_once {
            self.ambient_modules_once = true;
            let mut seen: FxHashSet<SymbolId> = FxHashSet::default();
            for (sym, global) in self.symbols.iter(self.globals) {
                if is_ambient_module_symbol_name(self.ast.names.text(&sym)) {
                    self.ambient_modules.push(global);
                    seen.insert(global);
                }
            }
            for i in 0..self.pattern_ambient_modules.len() {
                let symbol = self.get_merged_symbol(self.pattern_ambient_modules[i].symbol);
                if seen.insert(symbol) {
                    self.ambient_modules.push(symbol);
                }
            }
        }
        self.ambient_modules.clone()
    }

    // Go: checker/checker.go:15964 resolveExternalModuleSymbol
    pub fn resolve_external_module_symbol(
        &mut self,
        module_symbol: SymbolId,
        dont_resolve_alias: bool,
    ) -> SymbolId {
        if module_symbol.is_some() {
            let export_equals_symbol = self
                .symbols
                .get(self.sym(module_symbol).exports, &Name::EXPORT_EQUALS);
            let export_equals = self.resolve_symbol_ex(export_equals_symbol, dont_resolve_alias);
            if export_equals.is_some() {
                return self.get_merged_symbol(export_equals);
            }
        }
        module_symbol
    }

    // Go: checker/checker.go:15976 resolveESModuleSymbol
    //
    // Resolves the given external module symbol, possibly removing call and construct signatures or creating a
    // wrapper module with a synthetic default.
    // SIZE (inlineout1): out of line. PGO put a copy in a hot caller; it runs once per module
    // reference.
    #[inline(never)]
    pub fn resolve_es_module_symbol(
        &mut self,
        module_symbol: SymbolId,
        node: Node,
        module_specifier: Node,
    ) -> SymbolId {
        let mut symbol =
            self.resolve_external_module_symbol(module_symbol, true /*dontResolveAlias*/);
        if is_non_local_alias(
            &self.symbols,
            symbol,
            SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
        ) {
            // When the module has an export= with a pure alias, we transitively resolve and propagate any typeOnlyDeclaration
            let source = self.get_symbol_of_declaration(node);
            let indirection = self.resolve_indirection_alias(source, symbol);
            symbol = self.get_merged_symbol(indirection);
        }
        if symbol.is_some() {
            let reference_parent = module_specifier.parent(self.ast);
            let mut namespace_import = Node::NIL;
            if is_import_declaration(self.ast, reference_parent) {
                namespace_import = get_namespace_declaration_node(self.ast, reference_parent);
            }
            if namespace_import.is_some() || is_import_call(self.ast, reference_parent) {
                let reference = if is_import_call(self.ast, reference_parent) {
                    reference_parent.arguments(self.ast).get(0)
                } else {
                    reference_parent.module_specifier(self.ast)
                };
                let typ = self.get_type_of_symbol(symbol);
                // The attributes' type is checked here first, as Go's call for
                // `getTypeWithSyntheticDefaultOnly` does.
                self.get_import_attributes_type_for_module_specifier(reference);

                let target_file = self
                    .sym(module_symbol)
                    .declarations
                    .iter()
                    .copied()
                    .find(|d| is_source_file(self.ast, *d))
                    .unwrap_or_default();
                let usage_mode = self.get_emit_syntax_for_module_specifier_expression(reference);
                let is_esm_cjs_ref = target_file.is_some()
                    && is_esm_format_import_importing_commonjs_format_file(
                        usage_mode,
                        get_implied_node_format_for_emit(self.program, target_file),
                    );
                if self.has_signatures(typ)
                    || self
                        .get_property_of_type_ex(
                            typ,
                            &Name::DEFAULT,
                            true,  /*skipObjectFunctionPropertyAugment*/
                            false, /*includeTypeOnlyMembers*/
                        )
                        .is_some()
                    || is_esm_cjs_ref
                {
                    let module_type = if self.ty(typ).flags.intersects(TypeFlags::STRUCTURED_TYPE) {
                        self.get_type_with_synthetic_default_import_type(
                            typ,
                            symbol,
                            module_symbol,
                            reference,
                        )
                    } else {
                        let parent = self.sym(symbol).parent;
                        self.create_default_property_wrapper_for_module(
                            symbol,
                            parent,
                            SymbolId::NIL,
                        )
                    };
                    return self.clone_type_as_module_type(symbol, module_type, reference_parent);
                }
            }
        }
        symbol
    }

    // Go: checker/checker.go:16032 hasSignatures
    pub fn has_signatures(&mut self, t: TypeId) -> bool {
        !self
            .get_signatures_of_structured_type(t, SignatureKind::CALL)
            .is_empty()
            || !self
                .get_signatures_of_structured_type(t, SignatureKind::CONSTRUCT)
                .is_empty()
    }
}

// Go: checker/checker.go:16036 isESMFormatImportImportingCommonjsFormatFile
pub fn is_esm_format_import_importing_commonjs_format_file(
    usage_mode: ResolutionMode,
    target_mode: ResolutionMode,
) -> bool {
    usage_mode == ModuleKind::ES_NEXT && target_mode == ModuleKind::COMMON_JS
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:16054 getTypeWithSyntheticDefaultImportType
    pub fn get_type_with_synthetic_default_import_type(
        &mut self,
        t: TypeId,
        symbol: SymbolId,
        original_symbol: SymbolId,
        module_specifier: Node,
    ) -> TypeId {
        if t.is_some() && !self.is_error_type(t) {
            let key = CachedTypeKey {
                kind: CachedTypeKind::SYNTHETIC_TYPE,
                type_id: t,
            };
            if let Some(&cached) = self.cached_types.get(&key) {
                if cached.is_some() {
                    return cached;
                }
            }
            let file = self
                .sym(original_symbol)
                .declarations
                .iter()
                .copied()
                .find(|d| is_source_file(self.ast, *d))
                .unwrap_or_default();
            let has_synthetic_default = self.can_have_synthetic_default(
                file,
                original_symbol,
                false, /*dontResolveAlias*/
                module_specifier,
            );
            let synthetic_type;
            if has_synthetic_default {
                let anonymous_symbol =
                    self.new_symbol(SymbolFlags::TYPE_LITERAL, Name::INTERNAL_TYPE);
                let declarations = self.sym(original_symbol).declarations.clone();
                self.sym_mut(anonymous_symbol).declarations = declarations;
                let default_containing_object = self.create_default_property_wrapper_for_module(
                    symbol,
                    original_symbol,
                    anonymous_symbol,
                );
                self.value_symbol_links
                    .get_by_id(&self.symbols, anonymous_symbol)
                    .resolved_type = default_containing_object;
                if self.is_valid_spread_type(t) {
                    synthetic_type = self.get_spread_type(
                        t,
                        default_containing_object,
                        anonymous_symbol,
                        ObjectFlags(0), /*objectFlags*/
                        false,          /*readonly*/
                    );
                } else {
                    synthetic_type = default_containing_object;
                }
            } else {
                synthetic_type = t;
            }
            self.cached_types.insert(key, synthetic_type);
            return synthetic_type;
        }
        t
    }

    // Go: checker/checker.go:16115 createDefaultPropertyWrapperForModule
    pub fn create_default_property_wrapper_for_module(
        &mut self,
        symbol: SymbolId,
        original_symbol: SymbolId,
        anonymous_symbol: SymbolId,
    ) -> TypeId {
        let member_table = self.symbols.new_table();
        let new_symbol = self.new_symbol(SymbolFlags::ALIAS, Name::DEFAULT);
        self.sym_mut(new_symbol).parent = original_symbol;
        let name_type = self.get_string_literal_type("default");
        self.value_symbol_links
            .get_by_id(&self.symbols, new_symbol)
            .name_type = name_type;
        let alias_target = self.resolve_symbol(symbol);
        self.alias_symbol_links.get(new_symbol).alias_target = alias_target;
        self.symbols.set(member_table, &Name::DEFAULT, new_symbol);
        let mut anonymous_symbol = anonymous_symbol;
        if anonymous_symbol.is_nil() && original_symbol.is_some() {
            anonymous_symbol = self.new_symbol(SymbolFlags::OBJECT_LITERAL, Name::INTERNAL_OBJECT);
            let declarations = self.sym(original_symbol).declarations.clone();
            self.sym_mut(anonymous_symbol).declarations = declarations;
        }
        self.new_anonymous_type(anonymous_symbol, member_table, &[], &[], &[])
    }

    // Go: checker/checker.go:16129 cloneTypeAsModuleType
    pub fn clone_type_as_module_type(
        &mut self,
        symbol: SymbolId,
        module_type: TypeId,
        reference_parent: Node,
    ) -> SymbolId {
        let (flags, name) = {
            let s = self.sym(symbol);
            (s.flags, s.name.clone())
        };
        let result = self.new_symbol(flags, name);
        let declarations = self.sym(symbol).declarations.clone();
        let value_declaration = self.sym(symbol).value_declaration;
        let (symbol_members, symbol_exports) = (self.sym(symbol).members, self.sym(symbol).exports);
        let members = maps_clone(&mut self.symbols, symbol_members);
        let exports = maps_clone(&mut self.symbols, symbol_exports);
        let parent = self.sym(symbol).parent;
        {
            let r = self.sym_mut(result);
            r.declarations = declarations;
            r.value_declaration = value_declaration;
            r.members = members;
            r.exports = exports;
            r.parent = parent;
        }
        let links = self.export_type_links.get(result);
        links.target = symbol;
        links.originating_import = reference_parent;
        self.resolve_structured_type_members(module_type);
        let (resolved_members, resolved_index_infos) = {
            let st = self.ty(module_type).as_structured_type();
            (st.members, st.index_infos_list())
        };
        let resolved_type =
            self.new_anonymous_type(result, resolved_members, &[], &[], &resolved_index_infos);
        self.value_symbol_links
            .get_by_id(&self.symbols, result)
            .resolved_type = resolved_type;
        result
    }
}

// PORT: Go `maps.Clone(table)` on an `ast.SymbolTable`. A nil map clones to
// nil; otherwise a new table with the same entries.
fn maps_clone(symbols: &mut SymbolArena, table: SymbolTable) -> SymbolTable {
    symbols.clone_table(table)
}

/// Go `tspath` names that this unit and `declarations` use.
// PORT: these were private copies of Go tspath. ts#64544 and ts#64159 changed
// the root rules (dynamic file names, file URLs without case), so the path
// functions now come from the tspath port. Only the base name helpers stay
// here: they return slices of the name (PERF).
pub(crate) mod tspath_names {
    pub use crate::frontend::tspath::{
        EXTENSION_CJS, EXTENSION_CTS, EXTENSION_DCTS, EXTENSION_DMTS, EXTENSION_DTS, EXTENSION_JS,
        EXTENSION_JSON, EXTENSION_JSX, EXTENSION_MJS, EXTENSION_MTS, EXTENSION_TS, EXTENSION_TSX,
        SUPPORTED_TS_EXTENSIONS_FLAT, extension_is_ts, file_extension_is,
        is_external_module_name_relative, remove_extension, try_extract_ts_extension,
    };
    use crate::frontend::tspath::{
        SUPPORTED_DECLARATION_EXTENSIONS, get_root_length, normalize_slashes,
        remove_trailing_directory_separator,
    };

    // Go: tspath/path.go:883 GetBaseFileName
    // PERF: returns a slice of `path`. NormalizeSlashes swaps one byte for
    // one byte, and the base name has no separator, so the same byte range
    // of `path` holds the same text. Only a path with a backslash builds the
    // normalized copy.
    fn get_base_file_name(path: &str) -> &str {
        let range = if path.contains('\\') {
            base_file_name_range(&normalize_slashes(path))
        } else {
            base_file_name_range(path)
        };
        &path[range]
    }

    // The byte range of the Go GetBaseFileName result in the normalized `path`.
    fn base_file_name_range(path: &str) -> std::ops::Range<usize> {
        // if the path provided is itself the root, then it has no file name.
        let root_length = get_root_length(path);
        if root_length == path.len() {
            return 0..0;
        }

        // return the trailing portion of the path starting after the last (non-terminal) directory
        // separator but not including any trailing directory separator.
        let path = remove_trailing_directory_separator(path);
        let after_last = path.rfind('/').map_or(0, |i| i + 1);
        get_root_length(path).max(after_last)..path.len()
    }

    // Go: tspath/extension.go:113 IsDeclarationFileName
    pub fn is_declaration_file_name(file_name: &str) -> bool {
        !get_declaration_file_extension(file_name).is_empty()
    }

    // Go: tspath/extension.go:121 GetDeclarationFileExtension
    // PERF: returns a slice of `file_name` or a constant, not a copy.
    fn get_declaration_file_extension(file_name: &str) -> &str {
        let base = get_base_file_name(file_name);
        for ext in SUPPORTED_DECLARATION_EXTENSIONS {
            if base.ends_with(ext) {
                return ext;
            }
        }
        if base.ends_with(EXTENSION_TS) {
            if let Some(index) = base.find(".d.") {
                return &base[index..];
            }
        }
        ""
    }
}

/// Private copies of Go `core` helpers used by this unit.
mod core_helpers {
    use crate::prelude::*;

    // Go: core/nodemodules.go UnprefixedNodeCoreModules
    const UNPREFIXED_NODE_CORE_MODULES: [&str; 54] = [
        "assert",
        "assert/strict",
        "async_hooks",
        "buffer",
        "child_process",
        "cluster",
        "console",
        "constants",
        "crypto",
        "dgram",
        "diagnostics_channel",
        "dns",
        "dns/promises",
        "domain",
        "events",
        "fs",
        "fs/promises",
        "http",
        "http2",
        "https",
        "inspector",
        "inspector/promises",
        "module",
        "net",
        "os",
        "path",
        "path/posix",
        "path/win32",
        "perf_hooks",
        "process",
        "punycode",
        "querystring",
        "readline",
        "readline/promises",
        "repl",
        "stream",
        "stream/consumers",
        "stream/promises",
        "stream/web",
        "string_decoder",
        "sys",
        "timers",
        "timers/promises",
        "tls",
        "trace_events",
        "tty",
        "url",
        "util",
        "util/types",
        "v8",
        "vm",
        "wasi",
        "worker_threads",
        "zlib",
    ];

    // Go: core/nodemodules.go ExclusivelyPrefixedNodeCoreModules
    const EXCLUSIVELY_PREFIXED_NODE_CORE_MODULES: [&str; 5] = [
        "node:quic",
        "node:sea",
        "node:sqlite",
        "node:test",
        "node:test/reporters",
    ];

    // Go: core/nodemodules.go NodeCoreModules
    // PORT: Go builds a map once (each unprefixed name plus its "node:" form,
    // plus the exclusively prefixed names). This checks membership directly.
    pub fn is_node_core_module(name: &str) -> bool {
        let unprefixed = name.strip_prefix("node:").unwrap_or(name);
        UNPREFIXED_NODE_CORE_MODULES.contains(&unprefixed)
            || EXCLUSIVELY_PREFIXED_NODE_CORE_MODULES.contains(&name)
    }

    // Go: core/pattern.go FindBestPatternMatch
    // PORT: `ast.PatternAmbientModule.Pattern` is stored as a prefix and a
    // suffix. Ambient module patterns always contain a star, so Go
    // `StarIndex` is the prefix length and `Pattern.Matches` checks
    // `len(candidate) >= len(Text)-1` plus the prefix and suffix.
    pub fn find_best_pattern_match<'a>(
        values: &'a [PatternAmbientModule],
        candidate: &str,
    ) -> Option<&'a PatternAmbientModule> {
        let mut best_pattern = None;
        let mut longest_match_prefix_length: isize = -1;
        // PORT: Go compares bytes. The texts are port forms, so this
        // compares their Go bytes (see `scanner_util::GO_STRING_MARKER`).
        let candidate = go_string_bytes(candidate);
        for value in values {
            let star_index = go_len(&value.pattern_prefix) as isize;
            let matches = pattern_matches_go_bytes(
                &go_string_bytes(&value.pattern_prefix),
                &go_string_bytes(&value.pattern_suffix),
                &candidate,
            );
            if star_index > longest_match_prefix_length && matches {
                best_pattern = Some(value);
                longest_match_prefix_length = star_index;
            }
        }
        best_pattern
    }

    // Go: core/pattern.go:22 Pattern.Matches
    // PORT: for `ast.PatternAmbientModule.Pattern`, which always has a star
    // (see `find_best_pattern_match`). The caller gives the Go bytes of the
    // candidate, prefix and suffix. The prefix and suffix bytes come from
    // `Checker::pattern_ambient_module_go_bytes`.
    // PERF: a first or last byte that differs rejects the pattern before
    // the `memcmp` call of `starts_with` or `ends_with`.
    pub fn pattern_matches_go_bytes(prefix: &[u8], suffix: &[u8], candidate: &[u8]) -> bool {
        candidate.len() >= prefix.len() + suffix.len()
            && (prefix.is_empty() || (candidate[0] == prefix[0] && candidate.starts_with(prefix)))
            && (suffix.is_empty()
                || (candidate[candidate.len() - 1] == suffix[suffix.len() - 1]
                    && candidate.ends_with(suffix)))
    }
}

/// Private copy of Go `module.GetResolutionDiagnostic`.
mod module_helpers {
    use super::tspath_names::*;
    use crate::diagnostics::Message;
    use crate::prelude::*;

    // Go: module/util.go:132 GetResolutionDiagnostic
    pub fn get_resolution_diagnostic(
        ast: &Ast,
        options: &CompilerOptions,
        resolved_module: &ResolvedModule,
        file: Node,
    ) -> Option<&'static Message> {
        let need_allow_js = || -> Option<&'static Message> {
            if !options
                .no_implicit_any
                .default_if_unknown(options.strict)
                .is_true()
            {
                return None;
            }
            Some(diag::Could_not_find_a_declaration_file_for_module_0_1_implicitly_has_an_any_type)
        };

        let need_resolve_json_module = || -> Option<&'static Message> {
            if options.get_resolve_json_module() {
                return None;
            }
            Some(diag::Module_0_was_resolved_to_1_but_resolveJsonModule_is_not_used)
        };

        let need_allow_arbitrary_extensions = || -> Option<&'static Message> {
            if with_source_file_info(ast, file, |info| info.is_declaration_file)
                || options.allow_arbitrary_extensions.is_true()
            {
                return None;
            }
            Some(diag::Module_0_was_resolved_to_1_but_allowArbitraryExtensions_is_not_set)
        };

        // tsgo#4712: a content mapper extension is always allowed.
        if resolved_module.resolved_using_extra_extensions {
            return None;
        }

        let ext = resolved_module.extension.as_str();
        if ext == EXTENSION_TS
            || ext == EXTENSION_DTS
            || ext == EXTENSION_MTS
            || ext == EXTENSION_DMTS
            || ext == EXTENSION_CTS
            || ext == EXTENSION_DCTS
        {
            // These are always allowed.
            None
        } else if ext == EXTENSION_TSX || ext == EXTENSION_JSX {
            // The `jsx` option is deleted (R-11), so this is the pin's result
            // for an unset `jsx`.
            Some(diag::Module_0_was_resolved_to_1_but_jsx_is_not_set)
        } else if ext == EXTENSION_JS || ext == EXTENSION_MJS || ext == EXTENSION_CJS {
            need_allow_js()
        } else if ext == EXTENSION_JSON {
            need_resolve_json_module()
        } else {
            need_allow_arbitrary_extensions()
        }
    }
}

#[cfg(test)]
mod pattern_match_tests {
    use super::core_helpers::pattern_matches_go_bytes;
    use crate::prelude::*;

    /// `pattern_matches_go_bytes` gives Go `Pattern.Matches`
    /// (core/pattern.go:22) on the Go bytes: `len(candidate) >= len(Text)-1`,
    /// `strings.HasPrefix` and `strings.HasSuffix`. The texts include empty
    /// affixes, affixes that overlap in a short candidate, and port forms
    /// with invalid byte units, where a byte suffix can match inside a char.
    #[test]
    fn pattern_matches_as_go_on_go_bytes() {
        let invalid = |bytes: &[u8]| go_string_from_bytes(bytes.to_vec());
        let patterns = [
            ("", ".svg"),
            ("virtual:", ""),
            ("ab", "ba"),
            ("", ""),
            ("", &invalid(&[0xA9])),
            (&invalid(&[0xC3]), ""),
            ("x", &invalid(&[0xFF, b'z'])),
        ];
        let candidates = [
            "a.svg",
            ".svg",
            "svg",
            "virtual:x",
            "virtual",
            "aba",
            "abba",
            "ab-ba",
            "",
            "é",
            "xé",
            &invalid(&[b'x', 0xFF, b'z']),
            &invalid(&[0xC3]),
        ];
        let mut got = Vec::new();
        let mut want = Vec::new();
        for (prefix, suffix) in &patterns {
            for candidate in &candidates {
                let (c, p, s) = (
                    go_string_bytes(candidate),
                    go_string_bytes(prefix),
                    go_string_bytes(suffix),
                );
                want.push(c.len() >= p.len() + s.len() && c.starts_with(&p) && c.ends_with(&s));
                got.push(pattern_matches_go_bytes(&p, &s, &c));
            }
        }
        assert_eq!(got, want);
        // `é` (C3 A9) ends with the byte A9, as in Go.
        assert!(got[4 * candidates.len() + 9]);
        assert_eq!(got.iter().filter(|&&m| m).count(), 23);
    }
}
