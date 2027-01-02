//! Exports and members of a symbol, late binding, qualified names and export stars.

use crate::prelude::*;

// Go: checker/checker.go:16549 ExportCollision
// PERF: Go stores `specifierText`, the text of the first export node's
// module specifier. We store that export node and make the text only when a
// TS2308 diagnostic uses it. Most entries never report, so this saves one
// String per re-exported name.
#[derive(Clone, Debug, Default)]
pub struct ExportCollision {
    pub export_node: Node,
    pub exports_with_duplicate: Vec<Node>,
}

// Go: checker/checker.go:16554 ExportCollisionTable
// PORT: Go `map[string]*ExportCollision`. Go iterates this map to report
// diagnostics; Go map order is random, so we keep insertion order
// (`IndexMap`) to be deterministic. Diagnostics are sorted later.
// PERF: keyed by interned `Name`, so an insert copies no text. The Fx hasher
// does not change the order: an `IndexMap` iterates in insertion order.
pub type ExportCollisionTable = FxIndexMap<Name, ExportCollision>;

// PORT: state captured by the Go `visit` closure in `getExportsOfModuleWorker`.
struct ExportsOfModuleVisitState {
    visited_symbols: Vec<SymbolId>,
    // PERF: interned names, so collecting them copies no text.
    non_type_only_names: FxHashSet<Name>,
    // PORT: Go nil map is an empty map; Go only reads it with lookups.
    type_only_export_star_map: FxHashMap<String, Node>,
}

// Go: checker/utilities.go:218 entityNameToString
// PORT: the checker wrapper `entityNameToString(name)` has the same snake
// name as the ast function `EntityNameToString(name, getTextOfNode)` that is
// already ported as `entity_name_to_string(name, Option<..>)`. To avoid the
// glob-import clash, this file calls the ast function with
// `scanner.GetTextOfNode`, which is exactly what the checker wrapper does.
fn checker_entity_name_to_string(ast: &Ast, name: Node) -> String {
    entity_name_to_string(ast, name, Some(&|n| get_text_of_node(ast, n)))
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:16236 resolveQualifiedName
    pub fn resolve_qualified_name(
        &mut self,
        name: Node,
        left: Node,
        right: Node,
        meaning: SymbolFlags,
        ignore_errors: bool,
        location: Node,
    ) -> SymbolId {
        let namespace = self.resolve_entity_name(
            left,
            SymbolFlags::NAMESPACE,
            ignore_errors,
            false, /*dontResolveAlias*/
            location,
        );
        if namespace.is_nil() || node_is_missing(self.ast, right) {
            return SymbolId::NIL;
        }
        if namespace == self.unknown_symbol {
            return namespace;
        }
        // PERF: intern1 fix 9. The export lookups by the identifier's `Name`
        // compare ids; the text is read only for a diagnostic.
        let right_name = right.text_name(self.ast);
        let exports = self.get_exports_of_symbol(namespace);
        let s = self.get_symbol(exports, &right_name, meaning);
        let mut symbol = self.get_merged_symbol(s);
        if symbol.is_nil() && self.sym(namespace).flags.intersects(SymbolFlags::ALIAS) {
            // `namespace` can be resolved further if there was a symbol merge with a re-export
            let resolved = self.resolve_alias(namespace);
            let exports = self.get_exports_of_symbol(resolved);
            let s = self.get_symbol(exports, &right_name, meaning);
            symbol = self.get_merged_symbol(s);
        }
        if symbol.is_nil() {
            if !ignore_errors {
                let namespace_name =
                    self.get_fully_qualified_name(namespace, Node::NIL /*containingLocation*/);
                let declaration_name = declaration_name_to_string(self.ast, right);
                let suggestion_for_nonexistent_module =
                    self.get_suggested_symbol_for_nonexistent_module(right, namespace);
                if suggestion_for_nonexistent_module.is_some() {
                    let suggestion = self.symbol_to_string(suggestion_for_nonexistent_module);
                    self.error(
                        right,
                        diag::X_0_has_no_exported_member_named_1_Did_you_mean_2,
                        args![namespace_name, declaration_name, suggestion],
                    );
                    return SymbolId::NIL;
                }
                let mut containing_qualified_name = Node::NIL;
                if is_qualified_name(self.ast, name) {
                    containing_qualified_name = get_containing_qualified_name_node(self.ast, name);
                }
                let can_suggest_typeof = self.global_object_type.is_some()
                    && meaning.intersects(SymbolFlags::TYPE)
                    && containing_qualified_name.is_some()
                    && !is_type_of_expression(self.ast, containing_qualified_name.parent(self.ast))
                    && self
                        .try_get_qualified_name_as_value(containing_qualified_name)
                        .is_some();
                if can_suggest_typeof {
                    self.error(
                        containing_qualified_name,
                        diag::X_0_refers_to_a_value_but_is_being_used_as_a_type_here_Did_you_mean_typeof_0,
                        args![checker_entity_name_to_string(self.ast, containing_qualified_name)],
                    );
                    return SymbolId::NIL;
                }
                if meaning.intersects(SymbolFlags::NAMESPACE) {
                    if is_qualified_name(self.ast, name.parent(self.ast)) {
                        let exports = self.get_exports_of_symbol(namespace);
                        let s = self.get_symbol(exports, &right_name, SymbolFlags::TYPE);
                        let exported_type_symbol = self.get_merged_symbol(s);
                        if exported_type_symbol.is_some() {
                            let qualified_right = name.parent(self.ast).right(self.ast);
                            let type_symbol_text = self.symbol_to_string(exported_type_symbol);
                            self.error(
                                qualified_right,
                                diag::Cannot_access_0_1_because_0_is_a_type_but_not_a_namespace_Did_you_mean_to_retrieve_the_type_of_the_property_1_in_0_with_0_1,
                                args![type_symbol_text, qualified_right.text(self.ast)],
                            );
                            return SymbolId::NIL;
                        }
                    }
                }
                self.error(
                    right,
                    diag::Namespace_0_has_no_exported_member_1,
                    args![namespace_name, declaration_name],
                );
            }
        }
        symbol
    }

    // Go: checker/checker.go:16299 tryGetQualifiedNameAsValue
    pub fn try_get_qualified_name_as_value(&mut self, node: Node) -> SymbolId {
        let id = get_first_identifier(self.ast, node);
        let mut symbol = self.resolve_name(
            id,
            id.text(self.ast),
            SymbolFlags::VALUE,
            None,  /*nameNotFoundMessage*/
            true,  /*isUse*/
            false, /*excludeGlobals*/
        );
        if symbol.is_nil() {
            return SymbolId::NIL;
        }
        let mut n = id;
        while is_qualified_name(self.ast, n.parent(self.ast)) {
            let t = self.get_type_of_symbol(symbol);
            symbol = self.get_property_of_type(
                t,
                &self
                    .ast
                    .names
                    .intern(n.parent(self.ast).right(self.ast).text(self.ast)),
            );
            if symbol.is_nil() {
                return SymbolId::NIL;
            }
            n = n.parent(self.ast);
        }
        symbol
    }

    // Go: checker/checker.go:16317 getSuggestedSymbolForNonexistentModule
    pub fn get_suggested_symbol_for_nonexistent_module(
        &mut self,
        name: Node,
        target_module: SymbolId,
    ) -> SymbolId {
        let exports = self.get_exports_of_module(target_module);
        let symbols = self.symbols.values(exports);
        self.get_spelling_suggestion_for_name(
            name.text(self.ast),
            &symbols,
            SymbolFlags::MODULE_MEMBER,
        )
    }

    // Go: checker/checker.go:16321 getFullyQualifiedName
    pub fn get_fully_qualified_name(
        &mut self,
        symbol: SymbolId,
        containing_location: Node,
    ) -> String {
        let parent = self.sym(symbol).parent;
        if parent.is_some() {
            let parent_name = self.get_fully_qualified_name(parent, containing_location);
            return parent_name + "." + &self.symbol_to_string(symbol);
        }
        self.symbol_to_string_ex(
            symbol,
            containing_location,
            SymbolFlags::ALL,
            SymbolFormatFlags::DO_NOT_INCLUDE_SYMBOL_CHAIN | SymbolFormatFlags::ALLOW_ANY_NODE_KIND,
        )
    }

    // Go: checker/checker.go:16328 getExportsOfSymbol
    pub fn get_exports_of_symbol(&mut self, symbol: SymbolId) -> SymbolTable {
        let flags = self.sym(symbol).flags;
        if flags.intersects(SymbolFlags::LATE_BINDING_CONTAINER) {
            return self.get_resolved_members_or_exports_of_symbol(
                symbol,
                MembersOrExportsResolutionKind::RESOLVED_EXPORTS,
            );
        }
        if flags.intersects(SymbolFlags::MODULE) {
            return self.get_exports_of_module(symbol);
        }
        self.sym(symbol).exports
    }

    // Go: checker/checker.go:16338 getResolvedMembersOrExportsOfSymbol
    pub fn get_resolved_members_or_exports_of_symbol(
        &mut self,
        symbol: SymbolId,
        resolution_kind: MembersOrExportsResolutionKind,
    ) -> SymbolTable {
        let kind = resolution_kind.0 as usize;
        if self.members_and_exports_links.get(symbol)[kind].is_nil() {
            let is_static = resolution_kind == MembersOrExportsResolutionKind::RESOLVED_EXPORTS;
            let mut early_symbols = self.sym(symbol).exports;
            if !is_static {
                early_symbols = self.sym(symbol).members;
            } else if self.sym(symbol).flags.intersects(SymbolFlags::MODULE) {
                early_symbols = self.get_exports_of_module_worker(symbol).0;
            }
            self.members_and_exports_links.get(symbol)[kind] = early_symbols;
            // fill in any as-yet-unresolved late-bound members.
            let mut late_symbols = SymbolTable::NIL;
            let declarations = self.sym(symbol).declarations.clone();
            for &decl in declarations.iter() {
                for member in get_members_of_declaration(self.ast, decl) {
                    if is_static == has_static_modifier(self.ast, member) {
                        if self.has_late_bindable_name(member) {
                            if late_symbols.is_nil() {
                                late_symbols = self.symbols.new_table();
                            }
                            self.late_bind_member(symbol, early_symbols, late_symbols, member);
                        } else if self.has_late_bindable_index_signature(member) {
                            if late_symbols.is_nil() {
                                late_symbols = self.symbols.new_table();
                            }
                            self.late_bind_index_signature(symbol, early_symbols, late_symbols, member /* as LateBoundDeclaration | LateBoundBinaryExpressionDeclaration */);
                        }
                    }
                }
            }
            if is_static {
                let exports = self.sym(symbol).exports;
                let assignment_symbol = self
                    .symbols
                    .get(exports, &Name::INTERNAL_ASSIGNMENT_DECLARATION);
                if assignment_symbol.is_some() {
                    let members = self.sym(assignment_symbol).declarations.clone();
                    for &member in members.iter() {
                        if self.has_late_bindable_name(member) {
                            if late_symbols.is_nil() {
                                late_symbols = self.symbols.new_table();
                            }
                            self.late_bind_member(symbol, early_symbols, late_symbols, member);
                        }
                    }
                }
            }
            let combined = self.combine_symbol_tables(early_symbols, late_symbols);
            self.members_and_exports_links.get(symbol)[kind] = combined;
        }
        self.members_and_exports_links.get(symbol)[kind]
    }

    // Go: checker/checker.go:16413 lateBindMember
    // Performs late-binding of a dynamic member. This performs the same function for
    // late-bound members that `declareSymbol` in binder.ts performs for early-bound
    // members.
    //
    // If a symbol is a dynamic name from a computed property, we perform an additional "late"
    // binding phase to attempt to resolve the name for the symbol from the type of the computed
    // property's expression. If the type of the expression is a string-literal, numeric-literal,
    // or unique symbol type, we can use that type as the name of the symbol.
    //
    // For example, given:
    //
    //	const x = Symbol();
    //
    //	interface I {
    //	  [x]: number;
    //	}
    //
    // The binder gives the property `[x]: number` a special symbol with the name "__computed".
    // In the late-binding phase we can type-check the expression `x` and see that it has a
    // unique symbol type which we can then use as the name of the member. This allows users
    // to define custom symbols that can be used in the members of an object type.
    //
    // @param parent The containing symbol for the member.
    // @param earlySymbols The early-bound symbols of the parent.
    // @param lateSymbols The late-bound symbols of the parent.
    // @param decl The member to bind.
    pub fn late_bind_member(
        &mut self,
        parent: SymbolId,
        early_symbols: SymbolTable,
        late_symbols: SymbolTable,
        decl: Node,
    ) -> SymbolId {
        debug_assert!(
            decl.symbol(self.ast).is_some(),
            "The member is expected to have a symbol."
        );
        if self.symbol_node_links.get(decl).resolved_symbol.is_nil() {
            // In the event we attempt to resolve the late-bound name of this member recursively,
            // fall back to the early-bound name of this member.
            self.symbol_node_links.get(decl).resolved_symbol = decl.symbol(self.ast);
            let decl_name = if is_binary_expression(self.ast, decl) {
                decl.left(self.ast)
            } else {
                decl.name(self.ast)
            };
            let t = if is_element_access_expression(self.ast, decl_name) {
                self.check_expression_cached(decl_name.argument_expression(self.ast))
            } else {
                self.check_computed_property_name(decl_name)
            };
            if self.is_type_usable_as_property_name(t) {
                let member_name = self.get_property_name_from_type(t);
                let member_key = self.ast.names.intern(&member_name);
                let symbol_flags = self.sym(decl.symbol(self.ast)).flags;
                // Get or add a late-bound symbol for the member. This allows us to merge late-bound accessor declarations.
                let mut late_symbol = self.symbols.get(late_symbols, &member_key);
                if late_symbol.is_nil() {
                    late_symbol =
                        self.new_symbol_ex(SymbolFlags::NONE, member_key, CheckFlags::LATE);
                    self.symbols.set(late_symbols, &member_key, late_symbol);
                }
                // Report an error if there's a symbol declaration with the same name and conflicting flags.
                let early_symbol = self.symbols.get(early_symbols, &member_key);
                if self
                    .sym(late_symbol)
                    .flags
                    .intersects(get_excluded_symbol_flags(symbol_flags))
                {
                    // If we have an existing early-bound member, combine its declarations so that we can
                    // report an error at each declaration.
                    let declarations: Vec<Node> = if early_symbol.is_some() {
                        let mut d = self.sym(early_symbol).declarations.to_vec();
                        d.extend(self.sym(late_symbol).declarations.iter().copied());
                        d
                    } else {
                        self.sym(late_symbol).declarations.to_vec()
                    };
                    let mut name = member_name;
                    if self.ty(t).flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
                        name = declaration_name_to_string(self.ast, decl_name);
                    }
                    for d in declarations {
                        let name_of_declaration = get_name_of_declaration(self.ast, d);
                        let location = if name_of_declaration.is_some() {
                            name_of_declaration
                        } else {
                            d
                        };
                        self.error(location, diag::Duplicate_identifier_0, args![name]);
                    }
                    let location = if decl_name.is_some() { decl_name } else { decl };
                    self.error(location, diag::Duplicate_identifier_0, args![name]);
                    let late_flags = self.sym(late_symbol).flags;
                    if late_flags.intersects(SymbolFlags::ACCESSOR)
                        && (late_flags & SymbolFlags::ACCESSOR)
                            != (symbol_flags & SymbolFlags::ACCESSOR)
                    {
                        self.sym_mut(late_symbol).flags |= SymbolFlags::ACCESSOR;
                    }
                    late_symbol =
                        self.new_symbol_ex(SymbolFlags::NONE, member_key, CheckFlags::LATE);
                }
                self.value_symbol_links
                    .get_by_id(&self.symbols, late_symbol)
                    .name_type = t;
                self.add_declaration_to_late_bound_symbol(late_symbol, decl, symbol_flags);
                if self.sym(late_symbol).parent.is_nil() {
                    self.sym_mut(late_symbol).parent = parent;
                }
                self.symbol_node_links.get(decl).resolved_symbol = late_symbol;
            }
        }
        self.symbol_node_links.get(decl).resolved_symbol
    }

    // Go: checker/checker.go:16476 lateBindIndexSignature
    pub fn late_bind_index_signature(
        &mut self,
        parent: SymbolId,
        early_symbols: SymbolTable,
        late_symbols: SymbolTable,
        decl: Node,
    ) {
        // First, late bind the index symbol itself, if needed
        let mut index_symbol = self.symbols.get(late_symbols, &Name::INTERNAL_INDEX);
        if index_symbol.is_nil() {
            let early = self.symbols.get(early_symbols, &Name::INTERNAL_INDEX);
            if early.is_nil() {
                index_symbol =
                    self.new_symbol_ex(SymbolFlags::NONE, Name::INTERNAL_INDEX, CheckFlags::LATE);
            } else {
                index_symbol = self.clone_symbol(early);
                self.sym_mut(index_symbol).check_flags |= CheckFlags::LATE;
            }
            self.symbols
                .set(late_symbols, &Name::INTERNAL_INDEX, index_symbol);
        }
        // Then just add the computed name as a late bound declaration
        // (note: unlike `addDeclarationToLateBoundSymbol` we do not set up a `.lateSymbol` on `decl`'s links,
        // since that would point at an index symbol and not a single property symbol, like most consumers would expect)
        self.sym_mut(index_symbol).declarations.push(decl);
    }

    // Go: checker/checker.go:16504 addDeclarationToLateBoundSymbol
    // Adds a declaration to a late-bound dynamic member. This performs the same function for
    // late-bound members that `addDeclarationToSymbol` in binder.ts performs for early-bound
    // members.
    pub fn add_declaration_to_late_bound_symbol(
        &mut self,
        symbol: SymbolId,
        member: Node,
        symbol_flags: SymbolFlags,
    ) {
        debug_assert!(
            self.sym(symbol).check_flags.intersects(CheckFlags::LATE),
            "Expected a late-bound symbol."
        );
        self.late_bound_links
            .get(member.symbol(self.ast))
            .late_symbol = symbol;
        let s = self.sym_mut(symbol);
        s.flags |= symbol_flags;
        s.declarations.push(member);
        if symbol_flags.intersects(SymbolFlags::VALUE) {
            set_value_declaration(self.ast, &mut self.symbols, symbol, member);
        }
    }

    // Go: checker/checker.go:16532 getMembersOfSymbol
    // Gets a SymbolTable containing both the early- and late-bound members of a symbol.
    //
    // For a description of late-binding, see `lateBindMember`.
    pub fn get_members_of_symbol(&mut self, symbol: SymbolId) -> SymbolTable {
        if self
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::LATE_BINDING_CONTAINER)
        {
            return self.get_resolved_members_or_exports_of_symbol(
                symbol,
                MembersOrExportsResolutionKind::RESOLVED_MEMBERS,
            );
        }
        self.sym(symbol).members
    }

    // Go: checker/checker.go:16539 getExportsOfModule
    pub fn get_exports_of_module(&mut self, module_symbol: SymbolId) -> SymbolTable {
        if self
            .module_symbol_links
            .get(module_symbol)
            .resolved_exports
            .is_nil()
        {
            let (exports, type_only_export_star_map) =
                self.get_exports_of_module_worker(module_symbol);
            let links = self.module_symbol_links.get(module_symbol);
            links.resolved_exports = exports;
            links.type_only_export_star_map = type_only_export_star_map;
        }
        self.module_symbol_links.get(module_symbol).resolved_exports
    }

    // Go: checker/checker.go:16556 getExportsOfModuleWorker
    pub fn get_exports_of_module_worker(
        &mut self,
        module_symbol: SymbolId,
    ) -> (SymbolTable, FxHashMap<String, Node>) {
        let mut module_symbol = module_symbol;
        let size_hint = if module_symbol.is_some() {
            self.symbols.len(self.sym(module_symbol).exports)
        } else {
            0
        };
        let mut state = ExportsOfModuleVisitState {
            visited_symbols: Vec::new(),
            non_type_only_names: FxHashSet::with_capacity_and_hasher(size_hint, Default::default()),
            type_only_export_star_map: FxHashMap::default(),
        };
        let mut original_module = SymbolId::NIL;
        if module_symbol.is_some() {
            let export_equals = self
                .symbols
                .get(self.sym(module_symbol).exports, &Name::EXPORT_EQUALS);
            if self
                .resolve_symbol_ex(export_equals, false /*dontResolveAlias*/)
                .is_some()
            {
                original_module = module_symbol;
            }
        }
        // A module defined by an 'export=' consists of one export that needs to be resolved
        module_symbol =
            self.resolve_external_module_symbol(module_symbol, false /*dontResolveAlias*/);
        let mut exports =
            self.get_exports_of_module_worker_visit(&mut state, module_symbol, Node::NIL, false);
        if exports.is_nil() {
            exports = self.symbols.new_table();
        }
        // A CommonJS module defined by an 'export=' might also export typedefs, stored on the original module
        if original_module.is_some() && self.symbols.len(self.sym(original_module).exports) > 1 {
            let original_exports = self.symbols.values(self.sym(original_module).exports);
            for symbol in original_exports {
                let symbol_name = self.sym(symbol).name.clone();
                if symbol_name == Name::EXPORT_EQUALS || symbol_name == Name::INTERNAL_EXPORT_STAR {
                    continue;
                }
                let flags = self.get_symbol_flags(symbol);
                if flags.intersects(SymbolFlags::TYPE | SymbolFlags::NAMESPACE)
                    && !flags.intersects(SymbolFlags::VALUE)
                    && self.symbols.get(exports, &symbol_name).is_nil()
                {
                    self.symbols.set(exports, &symbol_name, symbol);
                }
            }
        }
        for name in &state.non_type_only_names {
            state
                .type_only_export_star_map
                .remove(self.ast.names.text(name));
        }
        (exports, state.type_only_export_star_map)
    }

    // Go: checker/checker.go:16562 getExportsOfModuleWorker.visit
    // PORT: the Go recursive closure `visit`; the captured variables live in
    // `state`.
    // The ES6 spec permits export * declarations in a module to circularly reference the module itself. For example,
    // module 'a' can 'export * from "b"' and 'b' can 'export * from "a"' without error.
    fn get_exports_of_module_worker_visit(
        &mut self,
        state: &mut ExportsOfModuleVisitState,
        symbol: SymbolId,
        export_star: Node,
        is_type_only: bool,
    ) -> SymbolTable {
        // PORT: the program is out of work (`checker::work`, D-2112); the list
        // of the modules visited is searched below.
        self.spend(state.visited_symbols.len());
        if self.out_of_work() {
            return SymbolTable::NIL;
        }
        if !is_type_only && symbol.is_some() {
            // Add non-type-only names before checking if we've visited this module,
            // because we might have visited it via an 'export type *', and visiting
            // again with 'export *' will override the type-onlyness of its exports.
            for (name, _) in self.symbols.entries(self.sym(symbol).exports) {
                state.non_type_only_names.insert(name);
            }
        }
        if symbol.is_nil()
            || self.sym(symbol).exports.is_nil()
            || state.visited_symbols.contains(&symbol)
        {
            return SymbolTable::NIL;
        }
        state.visited_symbols.push(symbol);
        let symbol_exports = self.sym(symbol).exports;
        // Go: `symbols := maps.Clone(symbol.Exports)`. Exports is not nil here.
        let symbols = self.symbols.clone_table(symbol_exports);
        // All export * declarations are collected in an __export symbol by the binder
        let export_stars = self
            .symbols
            .get(symbol_exports, &Name::INTERNAL_EXPORT_STAR);
        if export_stars.is_some() {
            let nested_symbols = self.symbols.new_table();
            let mut lookup_table = ExportCollisionTable::default();
            let declarations = self.sym(export_stars).declarations.clone();
            for &node in declarations.iter() {
                // PORT: Go `node.ModuleSpecifier()` panics for other kinds,
                // and the port `module_specifier()` returns nil. An export
                // specifier named with the byte 0xFE + "export" declares this
                // symbol too, and Go panics on it, so the port does too.
                if !matches!(
                    node.kind(self.ast),
                    SyntaxKind::ImportDeclaration
                        | SyntaxKind::ExportDeclaration
                        | SyntaxKind::JsDocImportTag
                ) {
                    go_panic(format!(
                        "Unhandled case in Node.ModuleSpecifier: Kind{:?}",
                        node.kind(self.ast)
                    ));
                }
                let import_attributes_type =
                    self.get_type_from_import_attributes(get_import_attributes(self.ast, node));
                let resolved_module = self.resolve_external_module_name(
                    node,
                    node.module_specifier(self.ast),
                    false, /*ignoreErrors*/
                    import_attributes_type,
                );
                let exported_symbols = self.get_exports_of_module_worker_visit(
                    state,
                    resolved_module,
                    node,
                    is_type_only || node.is_type_only(self.ast),
                );
                self.extend_export_symbols(
                    nested_symbols,
                    exported_symbols,
                    Some(&mut lookup_table),
                    node,
                );
            }
            for (id, s) in &lookup_table {
                // It's not an error if the file with multiple `export *`s with duplicate names exports a member with that name itself
                // PERF: the empty test is first; it skips most entries without
                // a text compare. The three tests have no side effects.
                if s.exports_with_duplicate.is_empty()
                    || *id == Name::EXPORT_EQUALS
                    || self.symbols.get(symbols, id).is_some()
                {
                    continue;
                }
                // Go `s.specifierText`, made here (see `ExportCollision`).
                let specifier_text =
                    get_text_of_node(self.ast, s.export_node.module_specifier(self.ast));
                for &node in &s.exports_with_duplicate {
                    let diagnostic = create_diagnostic_for_node(self.ast,
                        node,
                        diag::Module_0_has_already_exported_a_member_named_1_Consider_explicitly_re_exporting_to_resolve_the_ambiguity,
                        args![specifier_text, self.ast.names.text(id)],
                    );
                    self.add_diagnostic(diagnostic);
                }
            }
            self.extend_export_symbols(symbols, nested_symbols, None, Node::NIL);
        }
        if export_star.is_some() && export_star.is_type_only(self.ast) {
            for (name, _) in self.symbols.entries(symbols) {
                state
                    .type_only_export_star_map
                    .insert(self.ast.names.text(&name).to_string(), export_star);
            }
        }
        symbols
    }

    // Go: checker/checker.go:16643 extendExportSymbols
    // Extends one symbol table with another while collecting information on name collisions for error message generation into the `lookupTable` argument
    // Not passing `lookupTable` and `exportNode` disables this collection, and just extends the tables
    pub fn extend_export_symbols(
        &mut self,
        target: SymbolTable,
        source: SymbolTable,
        mut lookup_table: Option<&mut ExportCollisionTable>,
        export_node: Node,
    ) {
        // PERF: names are interned, so equal texts have equal ids, and each
        // name test is an id compare. The target lookup is by id (`get_slot`),
        // and the store reuses that slot. The loop changes `target` and
        // resolves symbols, so it walks an `entries` snapshot.
        for (id, source_symbol) in self.symbols.entries(source) {
            if id == Name::DEFAULT {
                continue;
            }
            let (target_symbol, slot) = self.symbols.get_slot(target, &id);
            if target_symbol.is_nil() {
                self.symbols.set_slot(slot, source_symbol);
                if let Some(table) = lookup_table.as_deref_mut() {
                    if export_node.is_some() {
                        table.insert(
                            id,
                            ExportCollision {
                                export_node,
                                exports_with_duplicate: Vec::new(),
                            },
                        );
                    }
                }
            } else if lookup_table.is_some()
                && export_node.is_some()
                && self.resolve_symbol(target_symbol) != self.resolve_symbol(source_symbol)
            {
                let table = lookup_table.as_deref_mut().unwrap();
                // PORT: Go dereferences the map entry; a missing entry is a nil
                // pointer panic there.
                let s = table.get_mut(&id).expect("nil ExportCollision");
                s.exports_with_duplicate.push(export_node);
            }
        }
    }

    /**
     * Indicates whether a declaration has an early-bound name or a dynamic name that can be late-bound.
     */
    // Go: checker/checker.go:20377 hasBindableName
    pub fn has_bindable_name(&mut self, node: Node) -> bool {
        !has_dynamic_name(self.ast, node) || self.has_late_bindable_name(node)
    }

    /**
     * Indicates whether a declaration has a late-bindable dynamic name.
     */
    // Go: checker/checker.go:20384 hasLateBindableName
    pub fn has_late_bindable_name(&mut self, node: Node) -> bool {
        let name = get_name_of_declaration(self.ast, node);
        name.is_some() && self.is_late_bindable_name(name)
    }

    /**
     * Indicates whether a declaration name is definitely late-bindable.
     * A declaration name is only late-bindable if:
     * - It is a `ComputedPropertyName`.
     * - Its expression is an `Identifier` or either a `PropertyAccessExpression` an
     * `ElementAccessExpression` consisting only of these same three types of nodes.
     * - The type of its expression is a string or numeric literal type, or is a `unique symbol` type.
     */
    // Go: checker/checker.go:20397 isLateBindableName
    pub fn is_late_bindable_name(&mut self, node: Node) -> bool {
        if !is_late_bindable_ast(self.ast, node) {
            return false;
        }
        if is_computed_property_name(self.ast, node) {
            let t = self.check_computed_property_name(node);
            return self.is_type_usable_as_property_name(t);
        }
        let t = self.check_expression_cached(node.argument_expression(self.ast));
        self.is_type_usable_as_property_name(t)
    }

    // Go: checker/checker.go:20407 hasLateBindableIndexSignature
    pub fn has_late_bindable_index_signature(&mut self, node: Node) -> bool {
        let name = get_name_of_declaration(self.ast, node);
        name.is_some() && self.is_late_bindable_index_signature(name)
    }

    // Go: checker/checker.go:20412 isLateBindableIndexSignature
    pub fn is_late_bindable_index_signature(&mut self, node: Node) -> bool {
        if !is_late_bindable_ast(self.ast, node) {
            return false;
        }
        if is_computed_property_name(self.ast, node) {
            let t = self.check_computed_property_name(node);
            return self.is_type_usable_as_index_signature_declaration(t);
        }
        let t = self.check_expression_cached(node.argument_expression(self.ast));
        self.is_type_usable_as_index_signature_declaration(t)
    }

    // Go: checker/checker.go:20422 isTypeUsableAsIndexSignatureDeclaration
    pub fn is_type_usable_as_index_signature_declaration(&mut self, t: TypeId) -> bool {
        let string_number_symbol_type = self.string_number_symbol_type;
        self.is_type_assignable_to(t, string_number_symbol_type)
    }
}

// Go: checker/checker.go:20426 isLateBindableAST
pub fn is_late_bindable_ast(ast: &Ast, node: Node) -> bool {
    let mut expr = Node::NIL;
    if is_computed_property_name(ast, node) {
        expr = node.expression(ast);
    } else if is_element_access_expression(ast, node) {
        expr = node.argument_expression(ast);
    }
    expr.is_some() && is_entity_name_expression(ast, expr)
}
