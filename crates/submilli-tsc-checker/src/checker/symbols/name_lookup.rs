//! The hooks of the name resolver: errors and suggestions for a failed lookup, and
//! use-before-declaration checks. The lookup itself is
//! `checker/symbols/name_resolver.rs`.

use crate::diagnostics::Message;
use crate::prelude::*;
use std::cell::Cell;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:1533 createNameResolver
    // PORT: Go binds checker methods as closures. Here each callback takes the
    // checker as its first argument (see `name_resolver.rs`). Go
    // `c.compilerOptions` is `program.Options()`, which is `self.compiler_options`.
    pub fn create_name_resolver(&self) -> NameResolver<'a> {
        let get_symbol_of_declaration: NameResolverGetSymbolOfDeclarationFn =
            Rc::new(|c: &mut Checker, node: Node| -> SymbolId {
                c.get_symbol_of_declaration(node)
            });
        let error: NameResolverErrorFn = Rc::new(
            |c: &mut Checker,
             location: Node,
             message: &'static Message,
             args: Vec<String>|
             -> Diagnostic { c.error(location, message, args) },
        );
        let lookup: NameResolverLookupFn = Rc::new(
            |c: &mut Checker, symbols: SymbolTable, key: &Name, meaning: SymbolFlags| -> SymbolId {
                c.get_symbol(symbols, key, meaning)
            },
        );
        let symbol_referenced: NameResolverSymbolReferencedFn =
            Rc::new(|c: &mut Checker, symbol: SymbolId, meaning: SymbolFlags| {
                c.symbol_referenced(symbol, meaning)
            });
        let set_requires_scope_change_cache: NameResolverSetRequiresScopeChangeCacheFn =
            Rc::new(|c: &mut Checker, node: Node, value: Tristate| {
                c.set_requires_scope_change_cache(node, value)
            });
        let get_requires_scope_change_cache: NameResolverGetRequiresScopeChangeCacheFn =
            Rc::new(|c: &mut Checker, node: Node| -> Tristate {
                c.get_requires_scope_change_cache(node)
            });
        let on_property_with_invalid_initializer: NameResolverOnPropertyWithInvalidInitializerFn =
            Rc::new(
                |c: &mut Checker,
                 error_location: Node,
                 name: &str,
                 property_with_invalid_initializer: Node,
                 result: SymbolId|
                 -> bool {
                    c.check_and_report_error_for_invalid_initializer(
                        error_location,
                        name,
                        property_with_invalid_initializer,
                        result,
                    )
                },
            );
        let on_failed_to_resolve_symbol: NameResolverOnFailedToResolveSymbolFn = Rc::new(
            |c: &mut Checker,
             error_location: Node,
             name: &str,
             meaning: SymbolFlags,
             name_not_found_message: &'static Message| {
                c.on_failed_to_resolve_symbol(error_location, name, meaning, name_not_found_message)
            },
        );
        let on_successfully_resolved_symbol: NameResolverOnSuccessfullyResolvedSymbolFn = Rc::new(
            |c: &mut Checker,
             error_location: Node,
             result: SymbolId,
             meaning: SymbolFlags,
             last_location: Node,
             associated_declaration_for_containing_initializer_or_binding_name: Node,
             within_deferred_context: bool| {
                c.on_successfully_resolved_symbol(
                    error_location,
                    result,
                    meaning,
                    last_location,
                    associated_declaration_for_containing_initializer_or_binding_name,
                    within_deferred_context,
                )
            },
        );
        NameResolver {
            ast: self.ast,
            compiler_options: self.compiler_options,
            get_symbol_of_declaration: Some(get_symbol_of_declaration),
            error: Some(error),
            globals: self.globals,
            arguments_symbol: Cell::new(self.arguments_symbol),
            lookup: Some(lookup),
            symbol_referenced: Some(symbol_referenced),
            set_requires_scope_change_cache: Some(set_requires_scope_change_cache),
            get_requires_scope_change_cache: Some(get_requires_scope_change_cache),
            on_property_with_invalid_initializer: Some(on_property_with_invalid_initializer),
            on_failed_to_resolve_symbol: Some(on_failed_to_resolve_symbol),
            on_successfully_resolved_symbol: Some(on_successfully_resolved_symbol),
        }
    }

    // Go: checker/checker.go:1551 createNameResolverForSuggestion
    pub fn create_name_resolver_for_suggestion(&self) -> NameResolver<'a> {
        let get_symbol_of_declaration: NameResolverGetSymbolOfDeclarationFn =
            Rc::new(|c: &mut Checker, node: Node| -> SymbolId {
                c.get_symbol_of_declaration(node)
            });
        let error: NameResolverErrorFn = Rc::new(
            |c: &mut Checker,
             location: Node,
             message: &'static Message,
             args: Vec<String>|
             -> Diagnostic { c.error(location, message, args) },
        );
        let lookup: NameResolverLookupFn = Rc::new(
            |c: &mut Checker, symbols: SymbolTable, key: &Name, meaning: SymbolFlags| -> SymbolId {
                c.get_suggestion_for_symbol_name_lookup(symbols, key, meaning)
            },
        );
        let symbol_referenced: NameResolverSymbolReferencedFn =
            Rc::new(|c: &mut Checker, symbol: SymbolId, meaning: SymbolFlags| {
                c.symbol_referenced(symbol, meaning)
            });
        let set_requires_scope_change_cache: NameResolverSetRequiresScopeChangeCacheFn =
            Rc::new(|c: &mut Checker, node: Node, value: Tristate| {
                c.set_requires_scope_change_cache(node, value)
            });
        let get_requires_scope_change_cache: NameResolverGetRequiresScopeChangeCacheFn =
            Rc::new(|c: &mut Checker, node: Node| -> Tristate {
                c.get_requires_scope_change_cache(node)
            });
        NameResolver {
            ast: self.ast,
            compiler_options: self.compiler_options,
            get_symbol_of_declaration: Some(get_symbol_of_declaration),
            error: Some(error),
            globals: self.globals,
            arguments_symbol: Cell::new(self.arguments_symbol),
            lookup: Some(lookup),
            symbol_referenced: Some(symbol_referenced),
            set_requires_scope_change_cache: Some(set_requires_scope_change_cache),
            get_requires_scope_change_cache: Some(get_requires_scope_change_cache),
            on_property_with_invalid_initializer: None,
            on_failed_to_resolve_symbol: None,
            on_successfully_resolved_symbol: None,
        }
    }

    // Go: checker/checker.go:1566 symbolReferenced
    pub fn symbol_referenced(&mut self, symbol: SymbolId, meaning: SymbolFlags) {
        self.symbol_reference_links.get(symbol).reference_kinds |= meaning;
    }

    // Go: checker/checker.go:1570 getRequiresScopeChangeCache
    pub fn get_requires_scope_change_cache(&mut self, node: Node) -> Tristate {
        self.node_links.get(node).declaration_requires_scope_change
    }

    // Go: checker/checker.go:1574 setRequiresScopeChangeCache
    pub fn set_requires_scope_change_cache(&mut self, node: Node, value: Tristate) {
        self.node_links.get(node).declaration_requires_scope_change = value;
    }

    // Go: checker/checker.go:1581 checkAndReportErrorForInvalidInitializer
    // The invalid initializer error is needed in two situation:
    // 1. When result is undefined, after checking for a missing "this."
    // 2. When result is defined
    pub fn check_and_report_error_for_invalid_initializer(
        &mut self,
        error_location: Node,
        name: &str,
        property_with_invalid_initializer: Node,
        result: SymbolId,
    ) -> bool {
        if !self.compiler_options.get_use_define_for_class_fields() {
            if error_location.is_some()
                && result.is_nil()
                && self.check_and_report_error_for_missing_prefix(error_location, name)
            {
                return true;
            }
            // We have a match, but the reference occurred within a property initializer and the identifier also binds
            // to a local variable in the constructor where the code will be emitted. Note that this is actually allowed
            // with emitStandardClassFields because the scope semantics are different.
            let prop = property_with_invalid_initializer;
            let prop_type = prop.type_(self.ast);
            let message = if error_location.is_some()
                && prop_type.is_some()
                && prop_type
                    .loc(self.ast)
                    .contains_inclusive(error_location.pos(self.ast))
            {
                diag::Type_of_instance_member_variable_0_cannot_reference_identifier_1_declared_in_the_constructor
            } else {
                diag::Initializer_of_instance_member_variable_0_cannot_reference_identifier_1_declared_in_the_constructor
            };
            self.error(
                error_location,
                message,
                args![
                    declaration_name_to_string(self.ast, prop.name(self.ast)),
                    name
                ],
            );
            return true;
        }
        false
    }

    // Go: checker/checker.go:1599 checkAndReportErrorForMissingPrefix
    pub fn check_and_report_error_for_missing_prefix(
        &mut self,
        error_location: Node,
        name: &str,
    ) -> bool {
        if !is_identifier(self.ast, error_location)
            || error_location.text(self.ast) != name
            || is_type_reference_identifier(self.ast, error_location)
            || is_in_type_query(self.ast, error_location)
        {
            return false;
        }
        let container = self.get_this_container(
            error_location,
            false, /*includeArrowFunctions*/
            false, /*includeClassComputedPropertyName*/
        );
        let mut location = container;
        while location.parent(self.ast).is_some() {
            if is_class_like(self.ast, location.parent(self.ast)) {
                let class_symbol = self.get_symbol_of_declaration(location.parent(self.ast));
                if class_symbol.is_nil() {
                    break;
                }
                // Check to see if a static member exists.
                let constructor_type = self.get_type_of_symbol(class_symbol);
                if self
                    .get_property_of_type(constructor_type, &self.ast.names.intern(name))
                    .is_some()
                {
                    let class_name = self.symbol_to_string(class_symbol);
                    self.error(
                        error_location,
                        diag::Cannot_find_name_0_Did_you_mean_the_static_member_1_0,
                        args![name, class_name],
                    );
                    return true;
                }
                // No static member is present.
                // Check if we're in an instance method and look for a relevant instance member.
                if location == container && !is_static(self.ast, location) {
                    let declared_type = self.get_declared_type_of_symbol(class_symbol);
                    let instance_type = self.ty(declared_type).as_interface_type().this_type;
                    // TODO: GH#18217
                    if self
                        .get_property_of_type(instance_type, &self.ast.names.intern(name))
                        .is_some()
                    {
                        self.error(
                            error_location,
                            diag::Cannot_find_name_0_Did_you_mean_the_instance_member_this_0,
                            args![name],
                        );
                        return true;
                    }
                }
            }
            location = location.parent(self.ast);
        }
        false
    }

    // Go: checker/checker.go:1631 onFailedToResolveSymbol
    pub fn on_failed_to_resolve_symbol(
        &mut self,
        error_location: Node,
        name: &str,
        meaning: SymbolFlags,
        name_not_found_message: &'static Message,
    ) {
        // The `const` in a `const` assertion (`x as const`) is a syntactic marker, not a real
        // type reference, and must never be resolved or reported as an unresolvable name.
        if is_const_type_reference_name(self.ast, error_location) {
            return;
        }
        if error_location.is_some()
            && (error_location.parent(self.ast).kind(self.ast) == SyntaxKind::JsDocLink
                || self.check_and_report_error_for_missing_prefix(error_location, name)
                || self.check_and_report_error_for_extending_interface(error_location)
                || self.check_and_report_error_for_using_type_as_namespace(
                    error_location,
                    name,
                    meaning,
                )
                || self.check_and_report_error_for_exporting_primitive_type(error_location, name)
                || self.check_and_report_error_for_using_namespace_as_type_or_value(
                    error_location,
                    name,
                    meaning,
                )
                || self.check_and_report_error_for_using_type_as_value(
                    error_location,
                    name,
                    meaning,
                )
                || self.check_and_report_error_for_using_value_as_type(
                    error_location,
                    name,
                    meaning,
                ))
        {
            return;
        }
        let mut declaration_name = name.to_string();
        if error_location.is_some()
            && is_identifier(self.ast, error_location)
            && error_location.text(self.ast) == name
        {
            declaration_name = declaration_name_to_string(self.ast, error_location); // use escape sequences from original file
        }
        // Report missing lib first
        let suggested_lib = self.get_suggested_lib_for_non_existent_name(name);
        if !suggested_lib.is_empty() {
            self.error(
                error_location,
                name_not_found_message,
                args![declaration_name, suggested_lib],
            );
            return;
        }
        // Then spelling suggestions
        let suggestion =
            self.get_suggested_symbol_for_nonexistent_symbol(error_location, name, meaning);
        if suggestion.is_some() && {
            let value_declaration = self.sym(suggestion).value_declaration;
            !(value_declaration.is_some()
                && is_ambient_module(self.ast, value_declaration)
                && is_global_scope_augmentation(self.ast, value_declaration))
        } {
            let suggestion_name = self.symbol_to_string(suggestion);
            let message = if meaning == SymbolFlags::NAMESPACE {
                diag::Cannot_find_namespace_0_Did_you_mean_1
            } else {
                diag::Cannot_find_name_0_Did_you_mean_1
            };
            let mut diagnostic = new_diagnostic_for_node(
                self.ast,
                error_location,
                message,
                args![declaration_name, suggestion_name],
            );
            let value_declaration = self.sym(suggestion).value_declaration;
            if value_declaration.is_some() {
                diagnostic.add_related_info(Some(new_diagnostic_for_node(
                    self.ast,
                    value_declaration,
                    diag::X_0_is_declared_here,
                    args![suggestion_name],
                )));
            }
            self.add_error_or_suggestion(true, diagnostic);
            return;
        }
        // And then fall back to unspecified "not found"
        self.error(
            error_location,
            name_not_found_message,
            args![declaration_name],
        );
    }

    // Go: checker/checker.go:1675 checkAndReportErrorForUsingTypeAsNamespace
    pub fn check_and_report_error_for_using_type_as_namespace(
        &mut self,
        error_location: Node,
        name: &str,
        meaning: SymbolFlags,
    ) -> bool {
        if meaning == SymbolFlags::NAMESPACE {
            let resolve_name = self.resolve_name.clone();
            let resolved = resolve_name(
                self,
                error_location,
                name,
                SymbolFlags::TYPE.without(SymbolFlags::NAMESPACE),
                None,  /*nameNotFoundMessage*/
                false, /*isUse*/
                false, /*excludeGlobals*/
            );
            let symbol = self.resolve_symbol(resolved);
            if symbol.is_some() {
                let parent = error_location.parent(self.ast);
                if is_qualified_name(self.ast, parent) {
                    debug_assert!(
                        parent.left(self.ast) == error_location,
                        "Should only be resolving left side of qualified name as a namespace"
                    );
                    let prop_name = parent.right(self.ast).text(self.ast);
                    let declared_type = self.get_declared_type_of_symbol(symbol);
                    let prop_type =
                        self.get_property_of_type(declared_type, &self.ast.names.intern(prop_name));
                    if prop_type.is_some() {
                        self.error(
                            parent,
                            diag::Cannot_access_0_1_because_0_is_a_type_but_not_a_namespace_Did_you_mean_to_retrieve_the_type_of_the_property_1_in_0_with_0_1,
                            args![name, prop_name],
                        );
                        return true;
                    }
                }
                self.error(
                    error_location,
                    diag::X_0_only_refers_to_a_type_but_is_being_used_as_a_namespace_here,
                    args![name],
                );
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:1696 checkAndReportErrorForExportingPrimitiveType
    pub fn check_and_report_error_for_exporting_primitive_type(
        &mut self,
        error_location: Node,
        name: &str,
    ) -> bool {
        if is_primitive_type_name(name)
            && error_location.parent(self.ast).kind(self.ast) == SyntaxKind::ExportSpecifier
        {
            self.error(
                error_location,
                diag::Cannot_export_0_Only_local_declarations_can_be_exported_from_a_module,
                args![name],
            );
            return true;
        }
        false
    }
}

// Go: checker/checker.go:1704 isPrimitiveTypeName
pub fn is_primitive_type_name(s: &str) -> bool {
    s == "any" || s == "string" || s == "number" || s == "boolean" || s == "never" || s == "unknown"
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:1708 checkAndReportErrorForUsingNamespaceAsTypeOrValue
    pub fn check_and_report_error_for_using_namespace_as_type_or_value(
        &mut self,
        error_location: Node,
        name: &str,
        meaning: SymbolFlags,
    ) -> bool {
        if meaning.intersects(SymbolFlags::VALUE.without(SymbolFlags::TYPE)) {
            let resolve_name = self.resolve_name.clone();
            let resolved = resolve_name(
                self,
                error_location,
                name,
                SymbolFlags::NAMESPACE_MODULE,
                None,  /*nameNotFoundMessage*/
                false, /*isUse*/
                false, /*excludeGlobals*/
            );
            let symbol = self.resolve_symbol(resolved);
            if symbol.is_some() {
                // `export = ns` may legitimately reference a namespace; checkExportAssignment decides
                // whether that is an error, so don't report "cannot use namespace as a value" here.
                if !is_export_assignment_expression_name(self.ast, error_location) {
                    self.error(
                        error_location,
                        diag::Cannot_use_namespace_0_as_a_value,
                        args![name],
                    );
                }
                return true;
            }
        } else if meaning.intersects(SymbolFlags::TYPE.without(SymbolFlags::VALUE)) {
            let resolve_name = self.resolve_name.clone();
            let resolved = resolve_name(
                self,
                error_location,
                name,
                SymbolFlags::MODULE,
                None,  /*nameNotFoundMessage*/
                false, /*isUse*/
                false, /*excludeGlobals*/
            );
            let symbol = self.resolve_symbol(resolved);
            if symbol.is_some() {
                self.error(
                    error_location,
                    diag::Cannot_use_namespace_0_as_a_type,
                    args![name],
                );
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:1729 checkAndReportErrorForUsingTypeAsValue
    pub fn check_and_report_error_for_using_type_as_value(
        &mut self,
        error_location: Node,
        name: &str,
        meaning: SymbolFlags,
    ) -> bool {
        if meaning.intersects(SymbolFlags::VALUE) {
            if is_primitive_type_name(name) {
                let grandparent = error_location.parent(self.ast).parent(self.ast);
                if grandparent.is_some()
                    && grandparent.parent(self.ast).is_some()
                    && is_heritage_clause(self.ast, grandparent)
                {
                    let heritage_kind = grandparent.token(self.ast);
                    let container_kind = grandparent.parent(self.ast).kind(self.ast);
                    if container_kind == SyntaxKind::InterfaceDeclaration
                        && heritage_kind == SyntaxKind::ExtendsKeyword
                    {
                        self.error(
                            error_location,
                            diag::An_interface_cannot_extend_a_primitive_type_like_0_It_can_only_extend_other_named_object_types,
                            args![name],
                        );
                    } else if is_class_like(self.ast, grandparent.parent(self.ast))
                        && heritage_kind == SyntaxKind::ExtendsKeyword
                    {
                        self.error(
                            error_location,
                            diag::A_class_cannot_extend_a_primitive_type_like_0_Classes_can_only_extend_constructable_values,
                            args![name],
                        );
                    } else if is_class_like(self.ast, grandparent.parent(self.ast))
                        && heritage_kind == SyntaxKind::ImplementsKeyword
                    {
                        self.error(
                            error_location,
                            diag::A_class_cannot_implement_a_primitive_type_like_0_It_can_only_implement_other_named_object_types,
                            args![name],
                        );
                    }
                } else {
                    self.error(
                        error_location,
                        diag::X_0_only_refers_to_a_type_but_is_being_used_as_a_value_here,
                        args![name],
                    );
                }
                return true;
            }
            let resolve_name = self.resolve_name.clone();
            let resolved = resolve_name(
                self,
                error_location,
                name,
                SymbolFlags::TYPE.without(SymbolFlags::VALUE),
                None,  /*nameNotFoundMessage*/
                false, /*isUse*/
                false, /*excludeGlobals*/
            );
            let symbol = self.resolve_symbol(resolved);
            if symbol.is_some() {
                let all_flags = self.get_symbol_flags(symbol);
                if !all_flags.intersects(SymbolFlags::VALUE) {
                    // `export = SomeType` may legitimately reference a type-only name; checkExportAssignment
                    // decides whether that is an error, so don't report "used as a value" here.
                    if is_export_assignment_expression_name(self.ast, error_location) {
                        return true;
                    }
                    if is_es2015_or_later_constructor_name(name) {
                        self.error(
                            error_location,
                            diag::X_0_only_refers_to_a_type_but_is_being_used_as_a_value_here_Do_you_need_to_change_your_target_library_Try_changing_the_lib_compiler_option_to_es2015_or_later,
                            args![name],
                        );
                    } else if self.maybe_mapped_type(error_location, symbol) {
                        self.error(
                            error_location,
                            diag::X_0_only_refers_to_a_type_but_is_being_used_as_a_value_here_Did_you_mean_to_use_1_in_0,
                            args![name, if name == "K" { "P" } else { "K" }],
                        );
                    } else {
                        self.error(
                            error_location,
                            diag::X_0_only_refers_to_a_type_but_is_being_used_as_a_value_here,
                            args![name],
                        );
                    }
                    return true;
                }
            }
        }
        false
    }
}

// Go: checker/checker.go:1771 isES2015OrLaterConstructorName
pub fn is_es2015_or_later_constructor_name(s: &str) -> bool {
    s == "Promise" || s == "Symbol" || s == "Map" || s == "WeakMap" || s == "Set" || s == "WeakSet"
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:1775 maybeMappedType
    pub fn maybe_mapped_type(&mut self, node: Node, symbol: SymbolId) -> bool {
        let mut node = node;
        loop {
            node = node.parent(self.ast);
            if !(is_computed_property_name(self.ast, node)
                || is_property_signature_declaration(self.ast, node))
            {
                break;
            }
        }
        if is_type_literal_node(self.ast, node) && node.members(self.ast).len() == 1 {
            let t = self.get_declared_type_of_symbol(symbol);
            return self.ty(t).flags.intersects(TypeFlags::UNION)
                && self.all_types_assignable_to_kind_ex(
                    t,
                    TypeFlags::STRING_OR_NUMBER_LITERAL,
                    true, /*strict*/
                );
        }
        false
    }

    // Go: checker/checker.go:1789 checkAndReportErrorForUsingValueAsType
    pub fn check_and_report_error_for_using_value_as_type(
        &mut self,
        error_location: Node,
        name: &str,
        meaning: SymbolFlags,
    ) -> bool {
        if meaning.intersects(SymbolFlags::TYPE.without(SymbolFlags::NAMESPACE)) {
            let resolve_name = self.resolve_name.clone();
            let resolved = resolve_name(
                self,
                error_location,
                name,
                !SymbolFlags::TYPE & SymbolFlags::VALUE,
                None,  /*nameNotFoundMessage*/
                false, /*isUse*/
                false, /*excludeGlobals*/
            );
            let symbol = self.resolve_symbol(resolved);
            if symbol.is_some() && !self.sym(symbol).flags.intersects(SymbolFlags::NAMESPACE) {
                self.error(
                    error_location,
                    diag::X_0_refers_to_a_value_but_is_being_used_as_a_type_here_Did_you_mean_typeof_0,
                    args![name],
                );
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:1800 getSuggestedLibForNonExistentName
    pub fn get_suggested_lib_for_non_existent_name(&mut self, name: &str) -> String {
        let feature_map = get_feature_map();
        if let Some(type_features) = feature_map.get(name) {
            return type_features[0].lib.to_string();
        }
        String::new()
    }

    // Go: checker/checker.go:1808 getSuggestedSymbolForNonexistentSymbol
    pub fn get_suggested_symbol_for_nonexistent_symbol(
        &mut self,
        location: Node,
        outer_name: &str,
        meaning: SymbolFlags,
    ) -> SymbolId {
        let resolve_name_for_symbol_suggestion = self.resolve_name_for_symbol_suggestion.clone();
        resolve_name_for_symbol_suggestion(
            self, location, outer_name, meaning, None,  /*nameNotFoundMessage*/
            false, /*isUse*/
            false, /*excludeGlobals*/
        )
    }

    // Go: checker/checker.go:1812 primitiveTypeAliasSuggestions
    // Go: checker/checker.go:1830 getPrimitiveTypeAliasSuggestions
    // PORT: Go builds the six transient suggestion symbols once per process
    // (`sync.OnceValue`) and yields those whose builtin name is present in
    // `symbols`, in random map order. Symbols live in the checker's arena
    // here, so they are created in this checker on each call, in the listed
    // order, and only for builtins that are present.
    pub fn get_primitive_type_alias_suggestions(&mut self, symbols: SymbolTable) -> Vec<SymbolId> {
        const PRIMITIVE_TYPE_ALIAS_SUGGESTIONS: [(&str, &str); 6] = [
            ("string", "String"),
            ("number", "Number"),
            ("boolean", "Boolean"),
            ("object", "Object"),
            ("bigint", "BigInt"),
            ("symbol", "Symbol"),
        ];
        let mut result = Vec::new();
        for (primitive, builtin) in PRIMITIVE_TYPE_ALIAS_SUGGESTIONS {
            if self
                .symbols
                .get_text(&self.ast.names, symbols, builtin)
                .is_some()
            {
                result.push(self.symbols.new_symbol(
                    SymbolFlags::TYPE_ALIAS | SymbolFlags::TRANSIENT,
                    self.ast.names.intern(primitive),
                ));
            }
        }
        result
    }

    // Go: checker/checker.go:1842 getSuggestionForSymbolNameLookup
    // PORT: the name is a `Name` because this is a `NameResolver` lookup
    // callback (see `NameResolverLookupFn`).
    // PERF: the globals table gives the same suggestion for the same name and
    // meaning while its names and the flags and declarations of its symbols
    // stay the same, so the result is kept in `global_spelling_suggestions`
    // (port-only).
    // - Names: the table is complete after `initialize_checker`. During it,
    //   names are added and flags change (a non-global module augmentation
    //   adds flags to a merged global namespace that an `export =` names), and
    //   suggestions are asked too (a failed `export =`, the import attribute
    //   types of pattern ambient modules). So the memo is read and filled only
    //   when `globals_complete` is set. Before that, each lookup scans the
    //   table, as in Go.
    // - Flags and declarations: after `initialize_checker`, only
    //   `merge_symbol` changes a symbol that already exists:
    //   `combine_symbol_tables` merges a late-bound member into a transient
    //   early member in place. When `globalThis` is also a class with a
    //   static computed member, its early exports are the globals table, so a
    //   global gets new flags. Each entry keeps the `merge_version` from
    //   before its scan and is used only while `merge_version` is the same. A
    //   merge during the scan (from an alias candidate's resolution) makes the
    //   entry old at once.
    // - Aliases: while an alias candidate's target is being resolved,
    //   `try_resolve_alias` gives nil and the candidate is left out. Such a
    //   result is not kept. A target can still change after a kept scan
    //   read it, with no merge: a nested resolution (after
    //   `get_resolved_signature` moves `resolution_start`, Go
    //   checker.go:8621) sets it, and the outer one (checker.go:16692 to
    //   16695) writes it again, so a kept entry can have seen `unknown`
    //   where a late member is now. Both are Property-like value symbols,
    //   so no meaning that a name lookup asks for tells them apart (spell1
    //   skeptic case c17 matches Go).
    // The primitive type alias symbols are made on each call, as before, so a
    // hit makes the same symbols as a miss.
    // A project where a test runner's types are missing asks this for
    // `expect` thousands of times (nestjs-graphql: 24% of the check).
    pub fn get_suggestion_for_symbol_name_lookup(
        &mut self,
        symbols: SymbolTable,
        name: &Name,
        meaning: SymbolFlags,
    ) -> SymbolId {
        let symbol = self.get_symbol(symbols, name, meaning);
        if symbol.is_some() {
            return symbol;
        }
        let memo_key =
            (symbols == self.globals && self.globals_complete).then(|| (name.id(), meaning));
        let merge_version = self.merge_version;
        let memo = memo_key.and_then(|key| match self.global_spelling_suggestions.get(&key) {
            Some(&(version, memo)) if version == merge_version => Some(memo),
            _ => None,
        });
        // PORT: Go `core.ConcatenateSeq(maps.Values(symbols), extras)` -> one Vec.
        let mut candidates = if memo.is_some() {
            Vec::new()
        } else {
            self.symbols.values(symbols)
        };
        let table_len = candidates.len();
        if meaning.intersects(SymbolFlags::GLOBAL_LOOKUP) {
            let extras = self.get_primitive_type_alias_suggestions(symbols);
            candidates.extend(extras);
        }
        match memo {
            Some(GlobalSpellingSuggestion::NotFound) => return SymbolId::NIL,
            Some(GlobalSpellingSuggestion::Table(symbol)) => return symbol,
            Some(GlobalSpellingSuggestion::Extra(index)) => return candidates[index],
            None => {}
        }
        let mut alias_in_progress = false;
        let named = self.get_spelling_candidate_names(&candidates, meaning, &mut alias_in_progress);
        let best = self.pick_spelling_suggestion(self.ast.names.text(name), named);
        if let Some(key) = memo_key
            && !alias_in_progress
        {
            let memo = if best.is_nil() {
                GlobalSpellingSuggestion::NotFound
            } else if let Some(index) = candidates[table_len..].iter().position(|&s| s == best) {
                GlobalSpellingSuggestion::Extra(index)
            } else {
                GlobalSpellingSuggestion::Table(best)
            };
            self.global_spelling_suggestions
                .insert(key, (merge_version, memo));
        }
        best
    }

    // Go: checker/checker.go:1867 getSpellingSuggestionForName
    // Given a name and a list of symbols whose names are *not* equal to the name, return a spelling suggestion if there is
    // one that is close enough. Names less than length 3 only check for case-insensitive equality, not levenshtein distance.
    //
    // If there is a candidate that's the same except for case, return that.
    // If there is a candidate that's within one edit of the name, return that.
    // Otherwise, return the candidate with the smallest Levenshtein distance,
    //
    // Except for candidates:
    //   - With no name
    //   - Whose meaning doesn't match the `meaning` parameter.
    //   - Whose length differs from the target name by more than 0.34 of the length of the name.
    //   - Whose levenshtein distance is more than 0.4 of the length of the name (0.4 allows 1 substitution/transposition
    //     for every 5 characters, and 1 insertion/deletion at 3 characters)
    // PORT: Go `iter.Seq[*ast.Symbol]` -> slice. Go computes each candidate
    // name lazily inside `core.GetSpellingSuggestion`; here all names are
    // computed first (same order), because the name callback and the
    // `compareSymbols` callback both need `&mut self`. The selection result
    // is the same.
    // PERF: the names are borrows of interned or node text,
    // so no candidate makes a `String`.
    pub fn get_spelling_suggestion_for_name(
        &mut self,
        name: &str,
        symbols: &[SymbolId],
        meaning: SymbolFlags,
    ) -> SymbolId {
        let named = self.get_spelling_candidate_names(symbols, meaning, &mut false);
        self.pick_spelling_suggestion(name, named)
    }

    // PORT: the first half of Go getSpellingSuggestionForName: each
    // candidate with its `getCandidateName` result, in order.
    // `alias_in_progress` is set when an alias candidate was left out because
    // it is being resolved (see `get_suggestion_for_symbol_name_lookup`).
    fn get_spelling_candidate_names(
        &mut self,
        symbols: &[SymbolId],
        meaning: SymbolFlags,
        alias_in_progress: &mut bool,
    ) -> Vec<(SymbolId, &'a str)> {
        symbols
            .iter()
            .map(|&candidate| {
                let candidate_name = self.get_candidate_name_for_spelling_suggestion(
                    candidate,
                    meaning,
                    alias_in_progress,
                );
                (candidate, candidate_name)
            })
            .collect()
    }

    // PORT: the second half of Go getSpellingSuggestionForName:
    // `core.GetSpellingSuggestion` with `c.compareSymbols`.
    fn pick_spelling_suggestion(&self, name: &str, named: Vec<(SymbolId, &'a str)>) -> SymbolId {
        let (best, _) = get_spelling_suggestion(
            name,
            named,
            |entry: &(SymbolId, &'a str)| entry.1,
            |a: &(SymbolId, &'a str), b: &(SymbolId, &'a str)| {
                self.compare_symbols_worker(a.0, b.0)
            },
            |steps| {
                self.spend(steps);
                !self.out_of_work()
            },
        );
        best
    }

    // Go: checker/checker.go:1868 getSpellingSuggestionForName.getCandidateName
    // PORT: Go closure inside getSpellingSuggestionForName.
    fn get_candidate_name_for_spelling_suggestion(
        &mut self,
        candidate: SymbolId,
        meaning: SymbolFlags,
        alias_in_progress: &mut bool,
    ) -> &'a str {
        // PERF: the text of `symbol_name` without its `String` copy. Both
        // sources (a private identifier's text and the interned symbol name)
        // live as long as the `Ast`.
        let candidate_name: &'a str = {
            let s = self.sym(candidate);
            if s.value_declaration.is_some()
                && is_private_identifier_class_element_declaration(self.ast, s.value_declaration)
            {
                s.value_declaration.name(self.ast).text(self.ast)
            } else {
                self.ast.names.text(&s.name)
            }
        };
        // PORT: Go compares the first byte with '\xFE', which is
        // INTERNAL_SYMBOL_NAME_PREFIX in the port form.
        if candidate_name.is_empty()
            || candidate_name.starts_with('"')
            || candidate_name.starts_with(INTERNAL_SYMBOL_NAME_PREFIX)
        {
            return "";
        }
        if self.sym(candidate).flags.intersects(meaning) {
            return candidate_name;
        }
        if self.sym(candidate).flags.intersects(SymbolFlags::ALIAS) {
            let alias = self.try_resolve_alias(candidate);
            if alias.is_some() && self.sym(alias).flags.intersects(meaning) {
                return candidate_name;
            }
            // `try_resolve_alias` gives nil only while the alias is being resolved.
            *alias_in_progress |= alias.is_nil();
        }
        ""
    }

    // Go: checker/checker.go:1887 onSuccessfullyResolvedSymbol
    pub fn on_successfully_resolved_symbol(
        &mut self,
        error_location: Node,
        result: SymbolId,
        meaning: SymbolFlags,
        last_location: Node,
        associated_declaration_for_containing_initializer_or_binding_name: Node,
        within_deferred_context: bool,
    ) {
        let name = self.sym(result).name.clone();
        let is_in_external_module = last_location.is_some()
            && is_source_file(self.ast, last_location)
            && is_external_module(self.ast, last_location);
        // Only check for block-scoped variable if we have an error location and are looking for the
        // name with variable meaning
        //      For example,
        //          declare module foo {
        //              interface bar {}
        //          }
        //      const foo/*1*/: foo/*2*/.bar;
        // The foo at /*1*/ and /*2*/ will share same symbol with two meanings:
        // block-scoped variable and namespace module. However, only when we
        // try to resolve name in /*1*/ which is used in variable position,
        // we want to check for block-scoped
        if error_location.is_some()
            && (meaning.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE)
                || meaning.intersects(SymbolFlags::CLASS | SymbolFlags::ENUM)
                    && (meaning & SymbolFlags::VALUE) == SymbolFlags::VALUE)
        {
            let export_or_local_symbol = self.get_export_symbol_of_value_symbol_if_exported(result);
            if self.sym(export_or_local_symbol).flags.intersects(
                SymbolFlags::BLOCK_SCOPED_VARIABLE | SymbolFlags::CLASS | SymbolFlags::ENUM,
            ) {
                self.check_resolved_block_scoped_variable(export_or_local_symbol, error_location);
            }
        }
        // If we're in an external module, we can't reference value symbols created from UMD export declarations
        if is_in_external_module
            && (meaning & SymbolFlags::VALUE) == SymbolFlags::VALUE
            && !error_location.flags(self.ast).intersects(NodeFlags::JS_DOC)
        {
            let merged = self.get_merged_symbol(result);
            let declarations = self.sym(merged).declarations.clone();
            if !declarations.is_empty()
                && declarations.iter().all(|&d| {
                    is_namespace_export_declaration(self.ast, d)
                        || is_source_file(self.ast, d)
                            && file_bind_data(self.ast, d).global_exports.is_some()
                })
            {
                self.error_or_suggestion(
                    self.compiler_options.allow_umd_global_access != Tristate::True,
                    error_location,
                    diag::X_0_refers_to_a_UMD_global_but_the_current_file_is_a_module_Consider_adding_an_import_instead,
                    args![self.ast.names.text(&name)],
                );
            }
        }
        // If we're in a parameter initializer or binding name, we can't reference the values of the parameter whose initializer we're within or parameters to the right
        let assoc = associated_declaration_for_containing_initializer_or_binding_name;
        if assoc.is_some()
            && !within_deferred_context
            && (meaning & SymbolFlags::VALUE) == SymbolFlags::VALUE
        {
            let late_bound = self.get_late_bound_symbol(result);
            let candidate = self.get_merged_symbol(late_bound);
            let root = get_root_declaration(self.ast, assoc);
            // A parameter initializer or binding pattern initializer within a parameter cannot refer to itself
            if candidate == self.get_symbol_of_declaration(assoc) {
                self.error(
                    error_location,
                    diag::Parameter_0_cannot_reference_itself,
                    args![declaration_name_to_string(self.ast, assoc.name(self.ast))],
                );
            } else {
                let candidate_value_declaration = self.sym(candidate).value_declaration;
                if candidate_value_declaration.is_some()
                    && candidate_value_declaration.pos(self.ast) > assoc.pos(self.ast)
                    && root.parent(self.ast).locals(self.ast).is_some()
                    && {
                        let candidate_name = self.sym(candidate).name.clone();
                        self.get_symbol(
                            root.parent(self.ast).locals(self.ast),
                            &candidate_name,
                            meaning,
                        ) == candidate
                    }
                {
                    self.error(
                        error_location,
                        diag::Parameter_0_cannot_reference_identifier_1_declared_after_it,
                        args![
                            declaration_name_to_string(self.ast, assoc.name(self.ast)),
                            declaration_name_to_string(self.ast, error_location)
                        ],
                    );
                }
            }
        }
        if error_location.is_some()
            && meaning.intersects(SymbolFlags::VALUE)
            && self.sym(result).flags.intersects(SymbolFlags::ALIAS)
            && !self.sym(result).flags.intersects(SymbolFlags::VALUE)
            && !is_valid_type_only_alias_use_site(self.ast, error_location)
        {
            let type_only_declaration =
                self.get_type_only_alias_declaration_ex(result, SymbolFlags::VALUE);
            if type_only_declaration.is_some() {
                let message = if node_kind_is(
                    self.ast,
                    type_only_declaration,
                    &[
                        SyntaxKind::ExportSpecifier,
                        SyntaxKind::ExportDeclaration,
                        SyntaxKind::NamespaceExport,
                    ],
                ) {
                    diag::X_0_cannot_be_used_as_a_value_because_it_was_exported_using_export_type
                } else {
                    diag::X_0_cannot_be_used_as_a_value_because_it_was_imported_using_import_type
                };
                // PORT: Go passes the diagnostic returned by `c.error` and mutates it
                // in place. Here it is built, given the related info, then added.
                let diagnostic = new_diagnostic_for_node(
                    self.ast,
                    error_location,
                    message,
                    args![self.ast.names.text(&name)],
                );
                let diagnostic = self.add_type_only_declaration_related_info(
                    diagnostic,
                    type_only_declaration,
                    self.ast.names.text(&name),
                );
                self.add_diagnostic(diagnostic);
            }
        }
        // Look at 'compilerOptions.isolatedModules' and not 'getIsolatedModules(...)' (which considers 'verbatimModuleSyntax')
        // here because 'verbatimModuleSyntax' will already have an error for importing a type without 'import type'.
        if self.compiler_options.isolated_modules == Tristate::True
            && result.is_some()
            && is_in_external_module
            && (meaning & SymbolFlags::VALUE) == SymbolFlags::VALUE
        {
            let globals = self.globals;
            let is_global = self.get_symbol(globals, &name, meaning) == result;
            let mut non_value_symbol = SymbolId::NIL;
            if is_global && is_source_file(self.ast, last_location) {
                non_value_symbol =
                    self.get_symbol(last_location.locals(self.ast), &name, !SymbolFlags::VALUE);
            }
            if non_value_symbol.is_some() {
                let import_decl = self
                    .sym(non_value_symbol)
                    .declarations
                    .iter()
                    .copied()
                    .find(|&d| {
                        node_kind_is(
                            self.ast,
                            d,
                            &[
                                SyntaxKind::ImportSpecifier,
                                SyntaxKind::ImportClause,
                                SyntaxKind::NamespaceImport,
                                SyntaxKind::ImportEqualsDeclaration,
                            ],
                        )
                    })
                    .unwrap_or(Node::NIL);
                if import_decl.is_some() && !is_type_only_import_declaration(self.ast, import_decl)
                {
                    self.error(
                        import_decl,
                        diag::Import_0_conflicts_with_global_value_used_in_this_file_so_must_be_declared_with_a_type_only_import_when_isolatedModules_is_enabled,
                        args![self.ast.names.text(&name)],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:1955 checkResolvedBlockScopedVariable
    pub fn check_resolved_block_scoped_variable(&mut self, result: SymbolId, error_location: Node) {
        let result_flags = self.sym(result).flags;
        debug_assert!(
            result_flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE)
                || result_flags.intersects(SymbolFlags::CLASS)
                || result_flags.intersects(SymbolFlags::ENUM)
        );
        if result_flags.intersects(
            SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_SCOPED_VARIABLE | SymbolFlags::ASSIGNMENT,
        ) && result_flags.intersects(SymbolFlags::CLASS)
        {
            // constructor functions aren't block scoped
            return;
        }
        // Block-scoped variables cannot be used before their definition
        let declaration = self
            .sym(result)
            .declarations
            .iter()
            .copied()
            .find(|&d| {
                is_block_or_catch_scoped(self.ast, d)
                    || is_class_like(self.ast, d)
                    || is_enum_declaration(self.ast, d)
            })
            .unwrap_or(Node::NIL);
        if declaration.is_nil() {
            panic!("checkResolvedBlockScopedVariable could not find block-scoped declaration");
        }
        if !declaration.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && !self.is_block_scoped_name_declared_before_use(declaration, error_location)
        {
            // PORT: Go keeps the `*ast.Diagnostic` returned by `c.error` and adds
            // related info afterwards. Here the diagnostic is built, finished,
            // then added.
            let mut diagnostic: Option<Diagnostic> = None;
            let declaration_name = declaration_name_to_string(
                self.ast,
                get_name_of_declaration(self.ast, declaration),
            );
            if result_flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE) {
                diagnostic = Some(new_diagnostic_for_node(
                    self.ast,
                    error_location,
                    diag::Block_scoped_variable_0_used_before_its_declaration,
                    args![declaration_name],
                ));
            } else if result_flags.intersects(SymbolFlags::CLASS) {
                diagnostic = Some(new_diagnostic_for_node(
                    self.ast,
                    error_location,
                    diag::Class_0_used_before_its_declaration,
                    args![declaration_name],
                ));
            } else if result_flags.intersects(SymbolFlags::REGULAR_ENUM) {
                diagnostic = Some(new_diagnostic_for_node(
                    self.ast,
                    error_location,
                    diag::Enum_0_used_before_its_declaration,
                    args![declaration_name],
                ));
            } else {
                debug_assert!(result_flags.intersects(SymbolFlags::CONST_ENUM));
                if self.compiler_options.get_isolated_modules() {
                    diagnostic = Some(new_diagnostic_for_node(
                        self.ast,
                        error_location,
                        diag::Enum_0_used_before_its_declaration,
                        args![declaration_name],
                    ));
                }
            }
            if let Some(mut diagnostic) = diagnostic {
                diagnostic.add_related_info(Some(create_diagnostic_for_node(
                    self.ast,
                    declaration,
                    diag::X_0_is_declared_here,
                    args![declaration_name],
                )));
                self.add_diagnostic(diagnostic);
            }
        }
    }

    // Go: checker/checker.go:1989 isBlockScopedNameDeclaredBeforeUse
    pub fn is_block_scoped_name_declared_before_use(
        &mut self,
        declaration: Node,
        usage: Node,
    ) -> bool {
        let declaration_file = get_source_file_of_node(self.ast, declaration);
        let use_file = get_source_file_of_node(self.ast, usage);
        if declaration_file != use_file {
            // nodes are in different files and order cannot be determined
            return true;
        }
        // deferred usage in a type context is always OK regardless of the usage position:
        if usage.flags(self.ast).intersects(NodeFlags::JS_DOC)
            || is_in_type_query(self.ast, usage)
            || self.is_in_ambient_or_type_node(usage)
        {
            return true;
        }
        // PERF: Go reads `declContainer` before the two early returns above.
        // It is a walk up the parents that changes nothing, so it is read
        // after them.
        let decl_container = get_enclosing_block_scope_container(self.ast, declaration);
        if declaration.pos(self.ast) <= usage.pos(self.ast)
            && !(is_property_declaration(self.ast, declaration)
                && is_this_property(self.ast, usage.parent(self.ast))
                && declaration.initializer(self.ast).is_nil()
                && !is_exclamation_token(self.ast, declaration.postfix_token(self.ast)))
        {
            // declaration is before usage
            if declaration.kind(self.ast) == SyntaxKind::BindingElement {
                // still might be illegal if declaration and usage are both binding elements (eg var [a = b, b = b] = [1, 2])
                let error_binding_element =
                    find_ancestor_kind(self.ast, usage, SyntaxKind::BindingElement);
                if error_binding_element.is_some() {
                    return find_ancestor(self.ast, error_binding_element, |n| {
                        is_binding_element(self.ast, n)
                    }) != find_ancestor(self.ast, declaration, |n| {
                        is_binding_element(self.ast, n)
                    }) || declaration.pos(self.ast) < error_binding_element.pos(self.ast);
                }
                // or it might be illegal if usage happens before parent variable is declared (eg var [a] = a)
                return self.is_block_scoped_name_declared_before_use(
                    find_ancestor_kind(self.ast, declaration, SyntaxKind::VariableDeclaration),
                    usage,
                );
            } else if declaration.kind(self.ast) == SyntaxKind::VariableDeclaration {
                // still might be illegal if usage is in the initializer of the variable declaration (eg var a = a)
                return !is_immediately_used_in_initializer_of_block_scoped_variable(
                    self.ast,
                    declaration,
                    usage,
                    decl_container,
                );
            } else if is_class_like(self.ast, declaration) {
                // still might be illegal if the usage is within a computed property name in the class (eg class A { static p = "a"; [A.p]() {} })
                let mut container = usage;
                while container.is_some() && container != declaration {
                    if is_computed_property_name(self.ast, container)
                        && container.parent(self.ast).parent(self.ast) == declaration
                    {
                        break;
                    }
                    container = container.parent(self.ast);
                }
                if container.is_nil() || container == declaration {
                    return true;
                }
                return false;
            } else if is_property_declaration(self.ast, declaration) {
                // still might be illegal if a self-referencing property initializer (eg private x = this.x)
                return !is_property_immediately_referenced_within_declaration(
                    self.ast,
                    declaration,
                    usage,
                    false, /*stopAtAnyPropertyDeclaration*/
                );
            } else if is_parameter_property_declaration(
                self.ast,
                declaration,
                declaration.parent(self.ast),
            ) {
                // foo = this.bar is illegal in emitStandardClassFields when bar is a parameter property
                return !(self.emit_standard_class_fields
                    && get_containing_class(self.ast, declaration)
                        == get_containing_class(self.ast, usage)
                    && self.is_used_in_function_or_instance_property(
                        usage,
                        declaration,
                        decl_container,
                    ));
            }
            return true;
        }
        // declaration is after usage, but it can still be legal if usage is deferred:
        // 1. inside an export specifier
        // 2. inside a function
        // 3. inside an instance property initializer, a reference to a non-instance property
        //    (except when emitStandardClassFields: true and the reference is to a parameter property)
        // 4. inside a static property initializer, a reference to a static method in the same class
        // 5. inside a TS export= declaration (since we will move the export statement during emit to avoid TDZ)
        if is_export_specifier(self.ast, usage.parent(self.ast))
            || is_export_assignment(self.ast, usage.parent(self.ast))
                && usage.parent(self.ast).is_export_equals(self.ast)
        {
            // export specifiers do not use the variable, they only make it available for use
            return true;
        }
        // When resolving symbols for exports, the `usage` location passed in can be the export site directly
        if is_export_assignment(self.ast, usage) && usage.is_export_equals(self.ast) {
            return true;
        }
        if self.is_used_in_function_or_instance_property(usage, declaration, decl_container) {
            if self.emit_standard_class_fields
                && get_containing_class(self.ast, declaration).is_some()
                && (is_property_declaration(self.ast, declaration)
                    || is_parameter_property_declaration(
                        self.ast,
                        declaration,
                        declaration.parent(self.ast),
                    ))
            {
                return !is_property_immediately_referenced_within_declaration(
                    self.ast,
                    declaration,
                    usage,
                    true, /*stopAtAnyPropertyDeclaration*/
                );
            }
            return true;
        }
        false
    }

    // Go: checker/checker.go:2078 isUsedInFunctionOrInstanceProperty
    pub fn is_used_in_function_or_instance_property(
        &mut self,
        usage: Node,
        declaration: Node,
        decl_container: Node,
    ) -> bool {
        find_ancestor_or_quit(self.ast, usage, |current: Node| -> FindAncestorResult {
            if current == decl_container {
                return FindAncestorResult::FIND_ANCESTOR_QUIT;
            }
            if is_function_like(self.ast, current) {
                return to_find_ancestor_result(
                    get_immediately_invoked_function_expression(self.ast, current).is_nil(),
                );
            }
            if is_class_static_block_declaration(self.ast, current) {
                return to_find_ancestor_result(declaration.pos(self.ast) < usage.pos(self.ast));
            }

            if current.parent(self.ast).is_some()
                && is_property_declaration(self.ast, current.parent(self.ast))
            {
                let property_declaration = current.parent(self.ast);
                let initializer_of_property = property_declaration.initializer(self.ast) == current;
                if initializer_of_property {
                    if is_static(self.ast, current.parent(self.ast)) {
                        if is_method_declaration(self.ast, declaration) {
                            return FindAncestorResult::FIND_ANCESTOR_TRUE;
                        }
                        if is_property_declaration(self.ast, declaration)
                            && get_containing_class(self.ast, usage)
                                == get_containing_class(self.ast, declaration)
                        {
                            let prop_name = declaration.name(self.ast);
                            if is_identifier(self.ast, prop_name)
                                || is_private_identifier(self.ast, prop_name)
                            {
                                let declaration_symbol =
                                    self.get_symbol_of_declaration(declaration);
                                let t = self.get_type_of_symbol(declaration_symbol);
                                let static_blocks: Vec<Node> = declaration
                                    .parent(self.ast)
                                    .members(self.ast)
                                    .iter()
                                    .filter(|&m| is_class_static_block_declaration(self.ast, m))
                                    .collect();
                                if self.is_property_initialized_in_static_blocks(
                                    prop_name,
                                    t,
                                    &static_blocks,
                                    declaration.parent(self.ast).pos(self.ast),
                                    current.pos(self.ast),
                                ) {
                                    return FindAncestorResult::FIND_ANCESTOR_TRUE;
                                }
                            }
                        }
                    } else {
                        let is_declaration_instance_property =
                            is_property_declaration(self.ast, declaration)
                                && !is_static(self.ast, declaration);
                        if !is_declaration_instance_property
                            || get_containing_class(self.ast, usage)
                                != get_containing_class(self.ast, declaration)
                        {
                            return FindAncestorResult::FIND_ANCESTOR_TRUE;
                        }
                    }
                }
            }

            FindAncestorResult::FIND_ANCESTOR_FALSE
        })
        .is_some()
    }
}

/// A spelling suggestion from the globals table, kept by
/// `get_suggestion_for_symbol_name_lookup`.
#[derive(Clone, Copy, Debug)]
pub enum GlobalSpellingSuggestion {
    /// No candidate is close enough.
    NotFound,
    /// A symbol of the globals table.
    Table(SymbolId),
    /// The symbol at this index of `get_primitive_type_alias_suggestions`,
    /// which makes new symbols on each call.
    Extra(usize),
}

// Go: checker/checker.go:2139 isImmediatelyUsedInInitializerOfBlockScopedVariable
pub fn is_immediately_used_in_initializer_of_block_scoped_variable(
    ast: &Ast,
    declaration: Node,
    usage: Node,
    decl_container: Node,
) -> bool {
    // PERF: chkA. The grandparent is read once (Go reads it twice).
    let grandparent = declaration.parent(ast).parent(ast);
    match grandparent.kind(ast) {
        SyntaxKind::VariableStatement | SyntaxKind::ForStatement | SyntaxKind::ForOfStatement => {
            // variable statement/for/for-of statement case,
            // use site should not be inside variable declaration (initializer of declaration or binding element)
            if is_same_scope_descendent_of(ast, usage, declaration, decl_container) {
                return true;
            }
        }
        _ => {}
    }
    // ForIn/ForOf case - use site should not be used in expression part
    is_for_in_or_of_statement(ast, grandparent)
        && is_same_scope_descendent_of(ast, usage, grandparent.expression(ast), decl_container)
}

// Go: checker/checker.go:2157 isSameScopeDescendentOf
// Starting from 'initial' node walk up the parent chain until 'stopAt' node is reached.
// If at any point current node is equal to 'parent' node - return true.
// If current node is an IIFE, continue walking up.
// Return false if 'stopAt' node is reached or isFunctionLike(current) === true.
// PERF: chkA. One walk up the store tables (`find_ancestor_with_kind`,
// which gives each kind), in place of a `parent()` and a `kind()` lookup per
// step. The tests and their order are Go's.
pub fn is_same_scope_descendent_of(ast: &Ast, initial: Node, parent: Node, stop_at: Node) -> bool {
    if parent.is_nil() {
        return false;
    }
    let mut found = false;
    find_ancestor_with_kind(ast, initial, |n, kind| {
        if n == parent {
            found = true;
            return true;
        }
        n == stop_at
            || is_function_like_kind(kind)
                && (get_immediately_invoked_function_expression(ast, n).is_nil()
                    || get_function_flags(ast, n).intersects(FunctionFlags::ASYNC_GENERATOR))
    });
    found
}

// Go: checker/checker.go:2173 isPropertyImmediatelyReferencedWithinDeclaration
// isPropertyImmediatelyReferencedWithinDeclaration is used for detecting ES-standard class field use-before-def errors
pub fn is_property_immediately_referenced_within_declaration(
    ast: &Ast,
    declaration: Node,
    usage: Node,
    stop_at_any_property_declaration: bool,
) -> bool {
    // always legal if usage is after declaration
    if usage.end(ast) > declaration.end(ast) {
        return false;
    }
    // still might be legal if usage is deferred (e.g. x: any = () => this.x)
    // otherwise illegal if immediately referenced within the declaration (e.g. x: any = this.x)
    let mut node = usage;
    while node.is_some() && node != declaration {
        match node.kind(ast) {
            SyntaxKind::ArrowFunction => return false,
            SyntaxKind::PropertyDeclaration => {
                // even when stopping at any property declaration, they need to come from the same class
                return stop_at_any_property_declaration
                    && ((is_property_declaration(ast, declaration)
                        && node.parent(ast) == declaration.parent(ast))
                        || (is_parameter_property_declaration(
                            ast,
                            declaration,
                            declaration.parent(ast),
                        ) && node.parent(ast) == declaration.parent(ast).parent(ast)));
            }
            SyntaxKind::Block => match node.parent(ast).kind(ast) {
                SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor => return false,
                _ => {}
            },
            _ => {}
        }
        node = node.parent(ast);
    }
    true
}

// PORT: Go `node.AsTypeParameterDeclaration().Expression`. The Go `Node.Expression()`
// method panics on type parameters, and fields.rs skips the clashing field name, so
// the field is read from the astdata data directly.
pub(crate) fn type_parameter_declaration_expression(ast: &Ast, node: Node) -> Node {
    with_ast_data(ast, node, |d| match d {
        crate::astdata::NodeData::TypeParameterDeclaration(d) => match d.expression {
            Some(id) => Node::new(ast, node.file_index(), id),
            None => Node::NIL,
        },
        _ => panic!("AsTypeParameterDeclaration on {:?}", node.kind(ast)),
    })
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:14158 getResolvedSymbol
    pub fn get_resolved_symbol(&mut self, node: Node) -> SymbolId {
        // One link lookup on the cached hit. The miss returns the value it
        // just stored, as Go returns links.resolvedSymbol.
        let cached = self.symbol_node_links.get(node).resolved_symbol;
        if cached.is_some() {
            return cached;
        }
        let mut symbol = SymbolId::NIL;
        if !node_is_missing(self.ast, node) {
            // PERF: U1 (a). The name interned at parse (`Node::text_name`)
            // goes to the resolver with its text (`resolver_name_text`), so
            // neither the node data nor an intern is needed.
            let text = self.resolver_name_text(node.text_name(self.ast));
            // PERF: the resolver builds the Go
            // `getCannotFindNameDiagnosticForName(node)` message only when
            // the name is not found (see `NameNotFound`).
            let resolve_name = self.resolve_name.clone();
            symbol = resolve_name(
                self,
                node,
                text,
                SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE,
                Some(NameNotFound::CannotFindName(node)),
                !is_write_only_access(self.ast, node),
                false, /*excludeGlobals*/
            );
        }
        let resolved = if symbol.is_some() {
            symbol
        } else {
            self.unknown_symbol
        };
        self.symbol_node_links.get(node).resolved_symbol = resolved;
        resolved
    }

    // Go: checker/checker.go:14171 getResolvedSymbolOrNil
    pub fn get_resolved_symbol_or_nil(&mut self, node: Node) -> SymbolId {
        self.symbol_node_links.get(node).resolved_symbol
    }

    // Go: checker/checker.go:14175 getReferencedValueOrAliasSymbol
    pub fn get_referenced_value_or_alias_symbol(&mut self, reference: Node) -> SymbolId {
        let resolved_symbol = self.symbol_node_links.get(reference).resolved_symbol;
        if resolved_symbol.is_some() && resolved_symbol != self.unknown_symbol {
            return resolved_symbol;
        }
        let text = reference.text(self.ast);
        let resolve_name = self.resolve_name.clone();
        resolve_name(
            self,
            reference,
            &text,
            SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE | SymbolFlags::ALIAS,
            None,
            false, /*isUse*/
            false, /*excludeGlobals*/
        )
    }

    // Go: checker/checker.go:14183 getCannotFindNameDiagnosticForName
    pub fn get_cannot_find_name_diagnostic_for_name(&self, node: Node) -> &'static Message {
        let text = node.text(self.ast);
        let uses_wildcard_types = self.compiler_options.uses_wildcard_types();
        match &*text {
            "document" | "console" => {
                diag::Cannot_find_name_0_Do_you_need_to_change_your_target_library_Try_changing_the_lib_compiler_option_to_include_dom
            }
            "$" => {
                if uses_wildcard_types {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_jQuery_Try_npm_i_save_dev_types_Slashjquery
                } else {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_jQuery_Try_npm_i_save_dev_types_Slashjquery_and_then_add_jquery_to_the_types_field_in_your_tsconfig
                }
            }
            "beforeEach" | "describe" | "suite" | "it" | "test" => {
                if uses_wildcard_types {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_a_test_runner_Try_npm_i_save_dev_types_Slashjest_or_npm_i_save_dev_types_Slashmocha
                } else {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_a_test_runner_Try_npm_i_save_dev_types_Slashjest_or_npm_i_save_dev_types_Slashmocha_and_then_add_jest_or_mocha_to_the_types_field_in_your_tsconfig
                }
            }
            "process" | "require" | "Buffer" | "module" | "NodeJS" => {
                if uses_wildcard_types {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_node_Try_npm_i_save_dev_types_Slashnode
                } else {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_node_Try_npm_i_save_dev_types_Slashnode_and_then_add_node_to_the_types_field_in_your_tsconfig
                }
            }
            "Bun" => {
                if uses_wildcard_types {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_Bun_Try_npm_i_save_dev_types_Slashbun
                } else {
                    diag::Cannot_find_name_0_Do_you_need_to_install_type_definitions_for_Bun_Try_npm_i_save_dev_types_Slashbun_and_then_add_bun_to_the_types_field_in_your_tsconfig
                }
            }
            // PORT: Go lists the literal "ast.Symbol" here (a rename artifact); kept as-is for fidelity.
            "Map" | "Set" | "Promise" | "ast.Symbol" | "WeakMap" | "WeakSet" | "Iterator" | "AsyncIterator"
            | "SharedArrayBuffer" | "Atomics" | "AsyncIterable" | "AsyncIterableIterator" | "AsyncGenerator"
            | "AsyncGeneratorFunction" | "BigInt" | "Reflect" | "BigInt64Array" | "BigUint64Array" => {
                diag::Cannot_find_name_0_Do_you_need_to_change_your_target_library_Try_changing_the_lib_compiler_option_to_1_or_later
            }
            _ => {
                // PORT: Go's "await" case falls through to the default branch when the parent is not a call.
                if &*text == "await" && is_call_expression(self.ast, node.parent(self.ast)) {
                    return diag::Cannot_find_name_0_Did_you_mean_to_write_this_in_an_async_function;
                }
                if node.parent(self.ast).kind(self.ast) == SyntaxKind::ShorthandPropertyAssignment {
                    return diag::No_value_exists_in_scope_for_the_shorthand_property_0_Either_declare_one_or_provide_an_initializer;
                }
                diag::Cannot_find_name_0
            }
        }
    }
}
