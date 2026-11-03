//! Global symbols and types: the one-time setup of a checker
//! (`initialize_checker`), merging of globals and module augmentations, and lookup
//! of global types by name.

use crate::diagnostics::Message;
use crate::prelude::*;
use std::cell::Cell;

// Go: checker/checker.go:1154 createFileIndexMap
pub fn create_file_index_map(files: &[Node]) -> FxHashMap<Node, i32> {
    let mut result: FxHashMap<Node, i32> = FxHashMap::default();
    result.reserve(files.len());
    for (i, file) in files.iter().enumerate() {
        result.insert(*file, i as i32);
    }
    result
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:1162 countGlobalSymbols
    // PORT: Go reads `len(file.Locals)` directly; the symbol tables live in the
    // checker's symbol arena, so this is a `Checker` method.
    pub fn count_global_symbols(&self, files: &[Node]) -> i32 {
        let mut count = 0;
        for &file in files {
            if !is_external_module(self.ast, file) {
                count += self.symbols.len(file.locals(self.ast)) as i32;
            }
        }
        count
    }

    // Go: checker/checker.go:1172 reportUnreliableWorker
    pub fn report_unreliable_worker(&mut self, t: TypeId) -> TypeId {
        if t == self.marker_super_type || t == self.marker_sub_type || t == self.marker_other_type {
            self.reliability_flags |= RelationComparisonResult::REPORTS_UNRELIABLE;
        }
        t
    }

    // Go: checker/checker.go:1179 reportUnmeasurableWorker
    pub fn report_unmeasurable_worker(&mut self, t: TypeId) -> TypeId {
        if t == self.marker_super_type || t == self.marker_sub_type || t == self.marker_other_type {
            self.reliability_flags |= RelationComparisonResult::REPORTS_UNMEASURABLE;
        }
        t
    }

    // Go: checker/checker.go:1187 getGlobalTypeResolver
    // Resolve to the global class or interface by the given name and arity, or emptyObjectType/emptyGenericType otherwise
    // PORT: Go `core.Memoize` becomes a closure over a `Cell` cache. Like Go,
    // the value is computed on the first call and returned afterwards.
    pub fn get_global_type_resolver(
        &self,
        name: &str,
        arity: i32,
        report_errors: bool,
    ) -> Rc<dyn Fn(&mut Checker) -> TypeId> {
        let name = name.to_string();
        let cache: Cell<Option<TypeId>> = Cell::new(None);
        Rc::new(move |c: &mut Checker| -> TypeId {
            if let Some(value) = cache.get() {
                return value;
            }
            let value = c.get_global_type(&name, arity, report_errors);
            cache.set(Some(value));
            value
        })
    }

    // Go: checker/checker.go:1194 getGlobalTypeAliasResolver
    // Resolve to the global type alias symbol by the given name and arity, or nil otherwise
    pub fn get_global_type_alias_resolver(
        &self,
        name: &str,
        arity: i32,
        report_errors: bool,
    ) -> Rc<dyn Fn(&mut Checker) -> SymbolId> {
        let name = name.to_string();
        let cache: Cell<Option<SymbolId>> = Cell::new(None);
        Rc::new(move |c: &mut Checker| -> SymbolId {
            if let Some(value) = cache.get() {
                return value;
            }
            let value = c.get_global_type_alias_symbol(&name, arity, report_errors);
            cache.set(Some(value));
            value
        })
    }

    // Go: checker/checker.go:1201 getGlobalValueSymbolResolver
    // Resolve to the global value symbol by the given name, or nil otherwise
    pub fn get_global_value_symbol_resolver(
        &self,
        name: &str,
        report_errors: bool,
    ) -> Rc<dyn Fn(&mut Checker) -> SymbolId> {
        let name = name.to_string();
        let cache: Cell<Option<SymbolId>> = Cell::new(None);
        Rc::new(move |c: &mut Checker| -> SymbolId {
            if let Some(value) = cache.get() {
                return value;
            }
            let value = c.get_global_symbol(
                &name,
                SymbolFlags::VALUE,
                if report_errors {
                    Some(diag::Cannot_find_global_value_0)
                } else {
                    None
                },
            );
            cache.set(Some(value));
            value
        })
    }

    // Go: checker/checker.go:1207 getGlobalTypeSymbolResolver
    pub fn get_global_type_symbol_resolver(
        &self,
        name: &str,
        report_errors: bool,
    ) -> Rc<dyn Fn(&mut Checker) -> SymbolId> {
        let name = name.to_string();
        let cache: Cell<Option<SymbolId>> = Cell::new(None);
        Rc::new(move |c: &mut Checker| -> SymbolId {
            if let Some(value) = cache.get() {
                return value;
            }
            let value = c.get_global_symbol(
                &name,
                SymbolFlags::TYPE,
                if report_errors {
                    Some(diag::Cannot_find_global_type_0)
                } else {
                    None
                },
            );
            cache.set(Some(value));
            value
        })
    }

    // Go: checker/checker.go:1213 getGlobalTypesResolver
    pub fn get_global_types_resolver(
        &self,
        names: &[&str],
        arity: i32,
        report_errors: bool,
    ) -> Rc<dyn Fn(&mut Checker) -> Vec<TypeId>> {
        let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        let cache: RefCell<Option<Vec<TypeId>>> = RefCell::new(None);
        Rc::new(move |c: &mut Checker| -> Vec<TypeId> {
            if let Some(value) = cache.borrow().as_ref() {
                return value.clone();
            }
            let value: Vec<TypeId> = names
                .iter()
                .map(|name| c.get_global_type(name, arity, report_errors))
                .collect();
            *cache.borrow_mut() = Some(value.clone());
            value
        })
    }

    // Go: checker/checker.go:1221 getGlobalTypeAliasSymbol
    pub fn get_global_type_alias_symbol(
        &mut self,
        name: &str,
        arity: i32,
        report_errors: bool,
    ) -> SymbolId {
        let symbol = self.get_global_symbol(
            name,
            SymbolFlags::TYPE_ALIAS,
            if report_errors {
                Some(diag::Cannot_find_global_type_0)
            } else {
                None
            },
        );
        if symbol.is_nil() {
            return SymbolId::NIL;
        }
        // Resolve the declared type of the symbol. This resolves type parameters for the type alias so that we can check arity.
        self.get_declared_type_of_symbol(symbol);
        if self.type_alias_links.get(symbol).type_parameters.len() as i32 != arity {
            if report_errors {
                let decl = self
                    .sym(symbol)
                    .declarations
                    .iter()
                    .copied()
                    .find(|&d| is_type_alias_declaration(self.ast, d))
                    .unwrap_or(Node::NIL);
                let symbol_name = symbol_name(self.ast, &self.symbols, symbol);
                self.error(
                    decl,
                    diag::Global_type_0_must_have_1_type_parameter_s,
                    args![symbol_name, arity],
                );
            }
            return SymbolId::NIL;
        }
        symbol
    }

    // Go: checker/checker.go:1238 GetTypeAliasTypeParameters
    pub fn get_type_alias_type_parameters(&mut self, symbol: SymbolId) -> Vec<TypeId> {
        if !self.sym(symbol).flags.intersects(SymbolFlags::TYPE_ALIAS) {
            panic!("Attempted to fetch type alias parameters for non-type-alias symbol");
        }
        self.get_declared_type_of_symbol(symbol);
        self.type_alias_links.get(symbol).type_parameters.clone()
    }

    // Go: checker/checker.go:1246 getGlobalType
    pub fn get_global_type(&mut self, name: &str, arity: i32, report_errors: bool) -> TypeId {
        let symbol = self.get_global_symbol(
            name,
            SymbolFlags::TYPE,
            if report_errors {
                Some(diag::Cannot_find_global_type_0)
            } else {
                None
            },
        );
        if symbol.is_some() {
            if self
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE)
            {
                let t = self.get_declared_type_of_symbol(symbol);
                if self.ty(t).as_interface_type().type_parameters().len() as i32 == arity {
                    return t;
                }
                if report_errors {
                    let decl = self.get_global_type_declaration(symbol);
                    let symbol_name = symbol_name(self.ast, &self.symbols, symbol);
                    self.error(
                        decl,
                        diag::Global_type_0_must_have_1_type_parameter_s,
                        args![symbol_name, arity],
                    );
                }
            } else if report_errors {
                let decl = self.get_global_type_declaration(symbol);
                let symbol_name = symbol_name(self.ast, &self.symbols, symbol);
                self.error(
                    decl,
                    diag::Global_type_0_must_be_a_class_or_interface_type,
                    args![symbol_name],
                );
            }
        }
        if arity != 0 {
            return self.empty_generic_type;
        }
        self.empty_object_type
    }

    // Go: checker/checker.go:1267 getGlobalTypeDeclaration
    // PORT: Go package function reading `symbol.Declarations`; it needs the
    // symbol arena, so it is a `Checker` method.
    pub fn get_global_type_declaration(&self, symbol: SymbolId) -> Node {
        for &declaration in &self.sym(symbol).declarations {
            match declaration.kind(self.ast) {
                SyntaxKind::ClassDeclaration
                | SyntaxKind::InterfaceDeclaration
                | SyntaxKind::EnumDeclaration
                | SyntaxKind::TypeAliasDeclaration => return declaration,
                _ => {}
            }
        }
        Node::NIL
    }

    // Go: checker/checker.go:1277 getGlobalSymbol
    // PORT: the nil-able Go `*diagnostics.Message` is `Option<&'static Message>`.
    pub fn get_global_symbol(
        &mut self,
        name: &str,
        meaning: SymbolFlags,
        diagnostic: Option<&'static Message>,
    ) -> SymbolId {
        // Don't track references for global symbols anyway, so value if `isReference` is arbitrary
        let resolve_name = self.resolve_name.clone();
        resolve_name(
            self,
            Node::NIL,
            name,
            meaning,
            diagnostic.map(NameNotFound::Message),
            false, /*isUse*/
            false, /*excludeGlobals*/
        )
    }

    // Go: checker/checker.go:1282 initializeClosures
    pub fn initialize_closures(&mut self) {
        self.is_primitive_or_object_or_empty_type = Rc::new(|c: &mut Checker, t: TypeId| -> bool {
            c.ty(t)
                .flags
                .intersects(TypeFlags::PRIMITIVE | TypeFlags::NON_PRIMITIVE)
                || c.is_empty_anonymous_object_type(t)
        });
        self.contains_missing_type = Rc::new(|c: &mut Checker, t: TypeId| -> bool {
            t == c.missing_type
                || c.ty(t).flags.intersects(TypeFlags::UNION)
                    && c.ty(t).types()[0] == c.missing_type
        });
        self.is_string_index_signature_only_type = Rc::new(|c: &mut Checker, t: TypeId| -> bool {
            c.is_string_index_signature_only_type_worker(t)
        });
        self.mark_node_assignments =
            Rc::new(|c: &mut Checker, node: Node| -> bool { c.mark_node_assignments_worker(node) });
        self.compare_types_assignable = Rc::new(
            |c: &mut Checker, s: TypeId, t: TypeId, report_errors: bool| -> Ternary {
                c.compare_types_assignable_worker(s, t, report_errors)
            },
        );
    }

    // Go: checker/checker.go:1295 initializeIterationResolvers
    pub fn initialize_iteration_resolvers(&mut self) {
        let sync_builtin = self.get_global_types_resolver(
            &[
                "ArrayIterator",
                "MapIterator",
                "SetIterator",
                "StringIterator",
            ],
            1,
            false, /*reportErrors*/
        );
        self.sync_iteration_types_resolver = Rc::new(IterationTypesResolver {
            iterator_symbol_name: "iterator".to_string(),
            get_global_iterator_type: self.get_global_iterator_type.clone(),
            get_global_iterable_type: self.get_global_iterable_type.clone(),
            get_global_iterable_type_checked: self.get_global_iterable_type_checked.clone(),
            get_global_iterable_iterator_type: self.get_global_iterable_iterator_type.clone(),
            get_global_iterable_iterator_type_checked: self
                .get_global_iterable_iterator_type_checked
                .clone(),
            get_global_iterator_object_type: self.get_global_iterator_object_type.clone(),
            get_global_generator_type: self.get_global_generator_type.clone(),
            get_global_builtin_iterator_types: sync_builtin,
            resolve_iteration_type: Rc::new(
                |_c: &mut Checker, t: TypeId, _error_node: Node| -> TypeId { t },
            ),
            must_have_a_next_method_diagnostic: diag::An_iterator_must_have_a_next_method,
            must_be_a_method_diagnostic: diag::The_0_property_of_an_iterator_must_be_a_method,
            must_have_a_value_diagnostic:
                diag::The_type_returned_by_the_0_method_of_an_iterator_must_have_a_value_property,
        });
        let async_builtin = self.get_global_types_resolver(
            &["ReadableStreamAsyncIterator"],
            1,
            false, /*reportErrors*/
        );
        self.async_iteration_types_resolver = Rc::new(IterationTypesResolver {
            iterator_symbol_name: "asyncIterator".to_string(),
            get_global_iterator_type: self.get_global_async_iterator_type.clone(),
            get_global_iterable_type: self.get_global_async_iterable_type.clone(),
            get_global_iterable_type_checked: self.get_global_async_iterable_type_checked.clone(),
            get_global_iterable_iterator_type: self.get_global_async_iterable_iterator_type.clone(),
            get_global_iterable_iterator_type_checked: self.get_global_async_iterable_iterator_type_checked.clone(),
            get_global_iterator_object_type: self.get_global_async_iterator_object_type.clone(),
            get_global_generator_type: self.get_global_async_generator_type.clone(),
            get_global_builtin_iterator_types: async_builtin,
            resolve_iteration_type: Rc::new(|c: &mut Checker, t: TypeId, error_node: Node| -> TypeId {
                c.get_awaited_type_ex(
                    t,
                    error_node,
                    Some(diag::Type_of_await_operand_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member),
                    args![],
                )
            }),
            must_have_a_next_method_diagnostic: diag::An_async_iterator_must_have_a_next_method,
            must_be_a_method_diagnostic: diag::The_0_property_of_an_async_iterator_must_be_a_method,
            must_have_a_value_diagnostic: diag::The_type_returned_by_the_0_method_of_an_async_iterator_must_be_a_promise_for_a_type_with_a_value_property,
        });
    }

    // Go: checker/checker.go:1332 initializeChecker
    pub fn initialize_checker(&mut self) {
        // Initialize global symbol table
        let mut ambient_module_symbols: Vec<SymbolId> = Vec::new();
        let files = self.files.clone();
        let mut augmentations: Vec<Vec<Node>> = Vec::with_capacity(files.len());
        for &file in &files {
            if !is_external_module(self.ast, file) {
                // It is an error for a non-external-module (i.e. script) to declare its own `globalThis`.
                let file_global_this_symbol =
                    self.symbols.get(file.locals(self.ast), &Name::GLOBAL_THIS);
                if file_global_this_symbol.is_some() {
                    let declarations = self.sym(file_global_this_symbol).declarations.clone();
                    for d in declarations {
                        self.add_diagnostic(new_diagnostic_for_node(
                            self.ast,
                            d,
                            diag::Declaration_name_conflicts_with_built_in_global_identifier_0,
                            args!["globalThis"],
                        ));
                    }
                }
                for symbol in self.symbols.values(file.locals(self.ast)) {
                    // We defer merging of global ambient module declarations since they may require other global symbols
                    // and types to be resolved. See https://github.com/microsoft/typescript-go/issues/2953.
                    if self.sym(symbol).flags.intersects(SymbolFlags::MODULE)
                        && is_ambient_module_symbol_name(
                            self.ast.names.text(&self.sym(symbol).name),
                        )
                    {
                        ambient_module_symbols.push(symbol);
                    } else {
                        self.merge_global_symbol(symbol);
                    }
                }
            }
            {
                let bind = file_bind_data(self.ast, file);
                let modules = &bind.pattern_ambient_modules;
                self.pattern_ambient_modules.extend(modules.iter().cloned());
                self.pattern_ambient_module_go_bytes
                    .extend(modules.iter().map(|m| {
                        (
                            go_string_bytes(&m.pattern_prefix).into_owned(),
                            go_string_bytes(&m.pattern_suffix).into_owned(),
                        )
                    }));
            }
            augmentations.push(
                source_file_info(self.ast, file)
                    .module_augmentations
                    .clone(),
            );
            if file.symbol(self.ast).is_some() {
                // Merge in UMD exports with first-in-wins semantics (see #9771)
                for (name, symbol) in self
                    .symbols
                    .entries(file_bind_data(self.ast, file).global_exports)
                {
                    if self.symbols.get(self.globals, &name).is_nil() {
                        self.symbols.set(self.globals, &name, symbol);
                    }
                }
            }
        }
        // We do global augmentations separately from module augmentations (and before creating global types) because they
        //  1. Affect global types. We won't have the correct global types until global augmentations are merged. Also,
        //  2. Module augmentation instantiation requires creating the type of a module, which, in turn, can require
        //       checking for an export or property on the module (if export=) which, in turn, can fall back to the
        //       apparent type of the module - either globalObjectType or globalFunctionType - which wouldn't exist if we
        //       did module augmentations prior to finalizing the global types.
        for list in &augmentations {
            for &augmentation in list {
                // Merge 'global' module augmentations. This needs to be done after global symbol table is initialized to
                // make sure that all ambient modules are indexed
                if is_global_scope_augmentation(self.ast, augmentation.parent(self.ast)) {
                    self.merge_module_augmentation(augmentation);
                }
            }
        }
        self.add_undefined_to_globals_or_error_on_redeclaration();
        let undefined_symbol = self.undefined_symbol;
        let undefined_widening_type = self.undefined_widening_type;
        self.value_symbol_links
            .get_by_id(&self.symbols, undefined_symbol)
            .resolved_type = undefined_widening_type;
        // Go reads the links of `argumentsSymbol` (which gives it its id)
        // before it gets `IArguments` (checker.go:1382): Go makes the calls
        // of an assignment in lexical order, so the left side comes first.
        let arguments_symbol = self.arguments_symbol;
        self.value_symbol_links
            .get_by_id(&self.symbols, arguments_symbol);
        let iarguments_type =
            self.get_global_type("IArguments", 0 /*arity*/, true /*reportErrors*/);
        self.value_symbol_links
            .get_by_id(&self.symbols, arguments_symbol)
            .resolved_type = iarguments_type;
        let unknown_symbol = self.unknown_symbol;
        let error_type = self.error_type;
        self.value_symbol_links
            .get_by_id(&self.symbols, unknown_symbol)
            .resolved_type = error_type;
        let global_this_symbol = self.global_this_symbol;
        let global_this_object_type =
            self.new_object_type(ObjectFlags::ANONYMOUS, global_this_symbol);
        self.value_symbol_links
            .get_by_id(&self.symbols, global_this_symbol)
            .resolved_type = global_this_object_type;
        // Initialize special types
        self.global_array_type =
            self.get_global_type("Array", 1 /*arity*/, true /*reportErrors*/);
        self.global_object_type =
            self.get_global_type("Object", 0 /*arity*/, true /*reportErrors*/);
        self.global_function_type =
            self.get_global_type("Function", 0 /*arity*/, true /*reportErrors*/);
        self.global_callable_function_type =
            self.get_global_strict_function_type("CallableFunction");
        self.global_newable_function_type = self.get_global_strict_function_type("NewableFunction");
        self.global_string_type =
            self.get_global_type("String", 0 /*arity*/, true /*reportErrors*/);
        self.global_number_type =
            self.get_global_type("Number", 0 /*arity*/, true /*reportErrors*/);
        self.global_boolean_type =
            self.get_global_type("Boolean", 0 /*arity*/, true /*reportErrors*/);
        self.global_reg_exp_type =
            self.get_global_type("RegExp", 0 /*arity*/, true /*reportErrors*/);
        let any_type = self.any_type;
        self.any_array_type = self.create_array_type(any_type);
        let auto_type = self.auto_type;
        self.auto_array_type = self.create_array_type(auto_type);
        if self.auto_array_type == self.empty_object_type {
            // autoArrayType is used as a marker, so even if global Array type is not defined, it needs to be a unique type
            self.auto_array_type =
                self.new_anonymous_type(SymbolId::NIL, SymbolTable::NIL, &[], &[], &[]);
        }
        self.global_readonly_array_type = self.get_global_type(
            "ReadonlyArray",
            1,     /*arity*/
            false, /*reportErrors*/
        );
        if self.global_readonly_array_type == self.empty_generic_type {
            self.global_readonly_array_type = self.global_array_type;
        }
        let global_readonly_array_type = self.global_readonly_array_type;
        self.any_readonly_array_type =
            self.create_type_from_generic_global_type(global_readonly_array_type, &[any_type]);
        self.global_this_type =
            self.get_global_type("ThisType", 1 /*arity*/, false /*reportErrors*/);
        // Now merge global ambient module declarations
        for symbol in ambient_module_symbols {
            self.merge_global_symbol(symbol);
        }
        self.merge_pattern_ambient_modules();
        // merge _nonglobal_ module augmentations.
        // this needs to be done after global symbol table is initialized to make sure that all ambient modules are indexed
        for list in &augmentations {
            for &augmentation in list {
                if !is_global_scope_augmentation(self.ast, augmentation.parent(self.ast)) {
                    self.merge_module_augmentation(augmentation);
                    // PERF (propfilt1): the merge can add names to the
                    // members of Object or Function in place.
                    self.rebuild_augment_filters();
                }
            }
        }
        // PORT: port-only. Lets `get_suggestion_for_symbol_name_lookup` keep
        // results from the globals table (see there).
        self.globals_complete = true;
    }

    // Go: checker/checker.go:1423 mergeGlobalSymbol
    pub fn merge_global_symbol(&mut self, symbol: SymbolId) {
        let name = self.sym(symbol).name.clone();
        let global_symbol = self.symbols.get(self.globals, &name);
        let merged;
        if global_symbol.is_some() {
            merged = self.merge_symbol(global_symbol, symbol, false /*unidirectional*/);
        } else {
            merged = self.get_merged_symbol(symbol);
        }
        self.symbols.set(self.globals, &name, merged);
    }

    // Go: checker/checker.go:1435 mergePatternAmbientModules
    // Pattern ambient modules are merged together if they have the same pattern and identical import attributes type.
    // PORT: Go `module.Pattern.Text` is the prefix, the star and the suffix
    // (`PatternAmbientModule` stores the prefix and suffix).
    pub fn merge_pattern_ambient_modules(&mut self) {
        let mut groups_by_pattern: FxHashMap<String, Vec<usize>> = FxHashMap::default();
        let pattern_ambient_modules = self.pattern_ambient_modules.clone();
        let mut grouped: Vec<PatternAmbientModule> =
            Vec::with_capacity(pattern_ambient_modules.len());
        for module in &pattern_ambient_modules {
            let pattern_text = format!("{}*{}", module.pattern_prefix, module.pattern_suffix);
            let attributes_type = self.get_type_of_module_import_attributes(module.symbol);
            let mut group_index: isize = -1;
            let indexes = groups_by_pattern
                .get(&pattern_text)
                .cloned()
                .unwrap_or_default();
            for index in indexes {
                let other = self.get_type_of_module_import_attributes(grouped[index].symbol);
                if self.is_type_identical_to(attributes_type, other) {
                    group_index = index as isize;
                    break;
                }
            }
            if group_index == -1 {
                groups_by_pattern
                    .entry(pattern_text)
                    .or_default()
                    .push(grouped.len());
                grouped.push(PatternAmbientModule {
                    pattern_prefix: module.pattern_prefix.clone(),
                    pattern_suffix: module.pattern_suffix.clone(),
                    symbol: module.symbol,
                });
            } else {
                let group_index = group_index as usize;
                let target = grouped[group_index].symbol;
                grouped[group_index].symbol =
                    self.merge_symbol(target, module.symbol, false /*unidirectional*/);
            }
        }
        for module in &pattern_ambient_modules {
            let name = self.sym(module.symbol).name.clone();
            if self.symbols.get(self.globals, &name).is_some() {
                let merged = self.get_merged_symbol(module.symbol);
                self.symbols.set(self.globals, &name, merged);
            }
        }
        self.pattern_ambient_modules = grouped;
        // Keep pattern_ambient_module_go_bytes in the same order as the merged list.
        self.pattern_ambient_module_go_bytes = self
            .pattern_ambient_modules
            .iter()
            .map(|m| {
                (
                    go_string_bytes(&m.pattern_prefix).into_owned(),
                    go_string_bytes(&m.pattern_suffix).into_owned(),
                )
            })
            .collect();
    }

    // Go: checker/checker.go:1462 mergeModuleAugmentation
    pub fn merge_module_augmentation(&mut self, module_name: Node) {
        let module_node = module_name.parent(self.ast);
        let module_augmentation_symbol = module_node.symbol(self.ast);
        if self.sym(module_augmentation_symbol).declarations[0] != module_node {
            // this is a combined symbol for multiple augmentations within the same file.
            // its symbol already has accumulated information for all declarations
            // so we need to add it just once - do the work only for first declaration
            return;
        }
        if is_global_scope_augmentation(self.ast, module_node) {
            let globals = self.globals;
            let exports = self.sym(module_augmentation_symbol).exports;
            self.merge_symbol_table(
                globals,
                exports,
                false,         /*unidirectional*/
                SymbolId::NIL, /*parent*/
            );
        } else {
            // find a module that about to be augmented
            // do not validate names of augmentations that are defined in ambient context
            let mut module_not_found_error: Option<&'static Message> = None;
            if !module_name
                .parent(self.ast)
                .parent(self.ast)
                .flags(self.ast)
                .intersects(NodeFlags::AMBIENT)
            {
                module_not_found_error =
                    Some(diag::Invalid_module_name_in_augmentation_module_0_cannot_be_found);
            }
            // We ban import attributes on module augmentation declarations.
            let mut main_module = self.resolve_external_module_name_worker(
                module_name,
                module_name,
                module_not_found_error,
                false,       /*ignoreErrors*/
                true,        /*isForAugmentation*/
                TypeId::NIL, /*importAttributesType*/
            );
            if main_module.is_nil() {
                return;
            }
            // obtain item referenced by 'export='
            main_module =
                self.resolve_external_module_symbol(main_module, false /*dontResolveAlias*/);
            if self
                .sym(main_module)
                .flags
                .intersects(SymbolFlags::NAMESPACE)
            {
                // If we're merging an augmentation to a pattern ambient module, we want to
                // perform the merge unidirectionally from the augmentation ('a.foo') to
                // the pattern ('*.foo'), so that 'getMergedSymbol()' on a.foo gives you
                // all the exports both from the pattern and from the augmentation, but
                // 'getMergedSymbol()' on *.foo only gives you exports from *.foo.
                if (0..self.pattern_ambient_modules.len()).any(|i| {
                    let module_symbol = self.pattern_ambient_modules[i].symbol;
                    main_module == self.get_merged_symbol(module_symbol)
                }) {
                    let merged = self.merge_symbol(
                        module_augmentation_symbol,
                        main_module,
                        true, /*unidirectional*/
                    );
                    // moduleName will be a StringLiteral since this is not `declare global`.
                    let table = get_symbol_table(
                        &mut self.symbols,
                        &mut self.pattern_ambient_module_augmentations,
                    );
                    self.symbols.set(
                        table,
                        &self.ast.names.intern(module_name.text(self.ast)),
                        merged,
                    );
                    let targets = get_symbol_table(
                        &mut self.symbols,
                        &mut self.pattern_ambient_module_augmentation_targets,
                    );
                    self.symbols.set(
                        targets,
                        &self.ast.names.intern(module_name.text(self.ast)),
                        main_module,
                    );
                } else {
                    let main_exports = self.sym(main_module).exports;
                    let augmentation_exports = self.sym(module_augmentation_symbol).exports;
                    if self
                        .symbols
                        .get(main_exports, &Name::INTERNAL_EXPORT_STAR)
                        .is_some()
                        && self.symbols.len(augmentation_exports) != 0
                    {
                        // We may need to merge the module augmentation's exports into the target symbols of the resolved exports
                        let resolved_exports = self.get_resolved_members_or_exports_of_symbol(
                            main_module,
                            MembersOrExportsResolutionKind::RESOLVED_EXPORTS,
                        );
                        for (key, value) in self.symbols.entries(augmentation_exports) {
                            let resolved = self.symbols.get(resolved_exports, &key);
                            let main_exports = self.sym(main_module).exports;
                            if resolved.is_some() && self.symbols.get(main_exports, &key).is_nil() {
                                self.merge_symbol(resolved, value, false /*unidirectional*/);
                            }
                        }
                    }
                    self.merge_symbol(
                        main_module,
                        module_augmentation_symbol,
                        false, /*unidirectional*/
                    );
                }
            } else {
                // moduleName will be a StringLiteral since this is not `declare global`.
                self.error(
                    module_name,
                    diag::Cannot_augment_module_0_because_it_resolves_to_a_non_module_entity,
                    args![module_name.text(self.ast)],
                );
            }
        }
    }

    // Go: checker/checker.go:1519 addUndefinedToGlobalsOrErrorOnRedeclaration
    pub fn add_undefined_to_globals_or_error_on_redeclaration(&mut self) {
        let name = self.sym(self.undefined_symbol).name.clone();
        let target_symbol = self.symbols.get(self.globals, &name);
        if target_symbol.is_some() {
            let declarations = self.sym(target_symbol).declarations.clone();
            for declaration in declarations {
                if !is_type_declaration(self.ast, declaration) {
                    self.add_diagnostic(create_diagnostic_for_node(
                        self.ast,
                        declaration,
                        diag::Declaration_name_conflicts_with_built_in_global_identifier_0,
                        args![self.ast.names.text(&name)],
                    ));
                }
            }
        } else {
            let undefined_symbol = self.undefined_symbol;
            self.symbols.set(self.globals, &name, undefined_symbol);
        }
    }

    // Go: checker/checker.go:25240 createTypeFromGenericGlobalType
    pub fn create_type_from_generic_global_type(
        &mut self,
        generic_global_type: TypeId,
        type_arguments: &[TypeId],
    ) -> TypeId {
        if generic_global_type != self.empty_generic_type {
            return self.create_type_reference(generic_global_type, type_arguments);
        }
        self.empty_object_type
    }

    // Go: checker/checker.go:25247 getGlobalStrictFunctionType
    pub fn get_global_strict_function_type(&mut self, name: &str) -> TypeId {
        if self.strict_bind_call_apply {
            return self.get_global_type(name, 0 /*arity*/, true /*reportErrors*/);
        }
        self.global_function_type
    }

    // Go: checker/checker.go:25254 getGlobalImportMetaExpressionType
    pub fn get_global_import_meta_expression_type(&mut self) -> TypeId {
        if self.deferred_global_import_meta_expression_type.is_nil() {
            // Create a synthetic type `ImportMetaExpression { meta: MetaProperty }`
            let symbol = self.new_symbol(SymbolFlags::NONE, Name::IMPORT_META_EXPRESSION);
            let import_meta_type = (self.get_global_import_meta_type.clone())(self);
            let meta_property_symbol =
                self.new_symbol_ex(SymbolFlags::PROPERTY, Name::META, CheckFlags::READONLY);
            self.sym_mut(meta_property_symbol).parent = symbol;
            self.value_symbol_links
                .get_by_id(&self.symbols, meta_property_symbol)
                .resolved_type = import_meta_type;
            let members = self.create_symbol_table(&[meta_property_symbol]);
            self.sym_mut(symbol).members = members;
            let t = self.new_anonymous_type(symbol, members, &[], &[], &[]);
            self.deferred_global_import_meta_expression_type = t;
        }
        self.deferred_global_import_meta_expression_type
    }
}
