//! Creating, cloning and merging symbols and tables, merged and late-bound symbols,
//! and cached flags of declarations.
//!
//! PORT: Go symbol tables are maps with reference semantics; here they are
//! `SymbolTable` handles into `self.symbols`. `make(ast.SymbolTable)` is
//! `self.symbols.new_table()`, `t[k]` is `self.symbols.get(t, k)` and
//! `t[k] = v` is `self.symbols.set(t, k, v)`.

use crate::diagnostics::Message;
use crate::prelude::*;
use std::borrow::Cow;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:2243 getSymbol
    pub fn get_symbol(
        &mut self,
        symbols: SymbolTable,
        name: &Name,
        meaning: SymbolFlags,
    ) -> SymbolId {
        if meaning.intersects(SymbolFlags::ALL) {
            let found = self.symbols.get(symbols, name);
            let symbol = self.get_merged_symbol(found);
            if symbol.is_some() {
                if self.sym(symbol).flags.intersects(meaning) {
                    return symbol;
                }
                if self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
                    let target_flags = self.get_symbol_flags(symbol);
                    // `targetFlags` will be `SymbolFlags.All` if an error occurred in alias resolution; this avoids cascading errors
                    if target_flags.intersects(meaning) {
                        return symbol;
                    }
                }
            }
        }
        // return nil if we can't find a symbol
        SymbolId::NIL
    }

    // Go: checker/checker.go:14338 newSymbol
    pub fn new_symbol(&mut self, flags: SymbolFlags, name: Name) -> SymbolId {
        self.symbol_count += 1;
        self.symbols
            .new_symbol(flags | SymbolFlags::TRANSIENT, name)
    }

    // Go: checker/checker.go:14354 newSymbolEx
    pub fn new_symbol_ex(
        &mut self,
        flags: SymbolFlags,
        name: Name,
        check_flags: CheckFlags,
    ) -> SymbolId {
        let result = self.new_symbol(flags, name);
        self.sym_mut(result).check_flags = check_flags;
        result
    }

    // Go: checker/checker.go:14372 combineSymbolTables
    pub fn combine_symbol_tables(
        &mut self,
        first: SymbolTable,
        second: SymbolTable,
    ) -> SymbolTable {
        if self.symbols.len(first) == 0 {
            return second;
        }
        if self.symbols.len(second) == 0 {
            return first;
        }
        let combined = self.symbols.new_table();
        self.merge_symbol_table(combined, first, false, SymbolId::NIL);
        self.merge_symbol_table(combined, second, false, SymbolId::NIL);
        combined
    }

    // Go: checker/checker.go:14385 mergeSymbolTable
    // PORT: Go ranges over the map in random order; this iterates a snapshot
    // of `source` in insertion order.
    pub fn merge_symbol_table(
        &mut self,
        target: SymbolTable,
        source: SymbolTable,
        unidirectional: bool,
        merged_parent: SymbolId,
    ) {
        for (id, source_symbol) in self.symbols.entries(source) {
            let target_symbol = self.symbols.get(target, &id);
            let merged = if target_symbol.is_some() {
                self.merge_symbol(target_symbol, source_symbol, unidirectional)
            } else {
                self.get_merged_symbol(source_symbol)
            };
            if merged_parent.is_some() && target_symbol.is_some() {
                // If a merge was performed on the target symbol, set its parent to the merged parent that initiated the merge
                // of its exports. Otherwise, `merged` came only from `sourceSymbol` and can keep its parent:
                //
                // // a.ts
                // export interface A { x: number; }
                //
                // // b.ts
                // declare module "./a" {
                //   interface A { y: number; }
                //   interface B {}
                // }
                //
                // When merging the module augmentation into a.ts, the symbol for `A` will itself be merged, so its parent
                // should be the merged module symbol. But the symbol for `B` has only one declaration, so its parent should
                // be the module augmentation symbol, which contains its only declaration.
                if self.sym(merged).flags.intersects(SymbolFlags::TRANSIENT) {
                    self.sym_mut(merged).parent = merged_parent;
                }
            }
            self.symbols.set(target, &id, merged);
        }
    }

    // Go: checker/checker.go:14422 mergeSymbol
    /**
     * Note: if target is transient, then it is mutable, and mergeSymbol with both mutate and return it.
     * If target is not transient, mergeSymbol will produce a transient clone, mutate that and return it.
     */
    pub fn merge_symbol(
        &mut self,
        mut target: SymbolId,
        source: SymbolId,
        unidirectional: bool,
    ) -> SymbolId {
        self.merge_version += 1;
        let source_flags = self.sym(source).flags;
        let target_flags = self.sym(target).flags;
        if !target_flags.intersects(get_excluded_symbol_flags(source_flags))
            || (source_flags | target_flags).intersects(SymbolFlags::ASSIGNMENT)
        {
            if source == target {
                // This can happen when an export assigned namespace exports something also erroneously exported at the top level
                // See `declarationFileNoCrashOnExtraExportModifier` for an example
                return target;
            }
            if !target_flags.intersects(SymbolFlags::TRANSIENT) {
                let resolved_target = self.resolve_symbol(target);
                if resolved_target == self.unknown_symbol {
                    return source;
                }
                let resolved_flags = self.sym(resolved_target).flags;
                if !resolved_flags.intersects(get_excluded_symbol_flags(source_flags))
                    || (source_flags | resolved_flags).intersects(SymbolFlags::ASSIGNMENT)
                {
                    target = self.clone_symbol(resolved_target);
                } else {
                    self.report_merge_symbol_error(target, source);
                    return source;
                }
            }
            // Javascript static-property-assignment declarations always merge, even though they are also values
            let target_flags = self.sym(target).flags;
            if source_flags.intersects(SymbolFlags::VALUE_MODULE)
                && target_flags.intersects(SymbolFlags::VALUE_MODULE)
                && target_flags.intersects(SymbolFlags::CONST_ENUM_ONLY_MODULE)
                && !source_flags.intersects(SymbolFlags::CONST_ENUM_ONLY_MODULE)
            {
                // reset flag when merging instantiated module into value module that has only const enums
                self.sym_mut(target).flags =
                    target_flags.without(SymbolFlags::CONST_ENUM_ONLY_MODULE);
            }
            let mut merged_flags = source_flags;
            if !self
                .sym(target)
                .flags
                .intersects(SymbolFlags::CONST_ENUM_ONLY_MODULE)
            {
                merged_flags = merged_flags.without(SymbolFlags::CONST_ENUM_ONLY_MODULE);
            }
            self.sym_mut(target).flags |= merged_flags;
            let source_value_declaration = self.sym(source).value_declaration;
            if source_value_declaration.is_some() {
                set_value_declaration(
                    self.ast,
                    &mut self.symbols,
                    target,
                    source_value_declaration,
                );
            }
            let source_declarations = self.sym(source).declarations.clone();
            let target_declarations = &mut self.sym_mut(target).declarations;
            for &d in source_declarations.iter() {
                target_declarations.push(d);
            }
            let source_members = self.sym(source).members;
            if source_members.is_some() {
                let mut members = self.sym(target).members;
                let table = get_symbol_table(&mut self.symbols, &mut members);
                self.sym_mut(target).members = members;
                self.merge_symbol_table(table, source_members, unidirectional, SymbolId::NIL);
            }
            let source_exports = self.sym(source).exports;
            if source_exports.is_some() {
                let mut exports = self.sym(target).exports;
                let table = get_symbol_table(&mut self.symbols, &mut exports);
                self.sym_mut(target).exports = exports;
                self.merge_symbol_table(table, source_exports, unidirectional, target);
            }
            if !unidirectional {
                self.record_merged_symbol(target, source);
            }
        } else if target_flags.intersects(SymbolFlags::NAMESPACE_MODULE) {
            // Do not report an error when merging `var globalThis` with the built-in `globalThis`,
            // as we will already report a "Declaration name conflicts..." error, and this error
            // won't make much sense.
            if target != self.global_this_symbol {
                let first_declaration = self.get_first_declaration(source);
                let symbol_string = self.symbol_to_string(target);
                self.error(
                    get_name_of_declaration(self.ast, first_declaration),
                    diag::Cannot_augment_module_0_with_value_exports_because_it_resolves_to_a_non_module_entity,
                    args![symbol_string],
                );
            }
        } else {
            self.report_merge_symbol_error(target, source);
        }
        target
    }

    // Go: checker/checker.go:14477 reportMergeSymbolError
    pub fn report_merge_symbol_error(&mut self, target: SymbolId, source: SymbolId) {
        let target_flags = self.sym(target).flags;
        let source_flags = self.sym(source).flags;
        let is_either_enum = target_flags.intersects(SymbolFlags::ENUM)
            || source_flags.intersects(SymbolFlags::ENUM);
        let is_either_block_scoped = target_flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE)
            || source_flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE);
        let message: &'static Message = if is_either_enum {
            diag::Enum_declarations_can_only_merge_with_namespace_or_other_enum_declarations
        } else if is_either_block_scoped {
            diag::Cannot_redeclare_block_scoped_variable_0
        } else {
            diag::Duplicate_identifier_0
        };
        let symbol_name = self.symbol_to_string(source);
        self.add_duplicate_declaration_errors_for_symbols(source, message, &symbol_name, target);
        self.add_duplicate_declaration_errors_for_symbols(target, message, &symbol_name, source);
    }

    // Go: checker/checker.go:14502 addDuplicateDeclarationErrorsForSymbols
    pub fn add_duplicate_declaration_errors_for_symbols(
        &mut self,
        target: SymbolId,
        message: &'static Message,
        symbol_name: &str,
        source: SymbolId,
    ) {
        let target_declarations = self.sym(target).declarations.clone();
        let source_declarations = self.sym(source).declarations.clone();
        for &node in target_declarations.iter() {
            self.add_duplicate_declaration_error(node, message, symbol_name, &source_declarations);
        }
    }

    // Go: checker/checker.go:14508 addDuplicateDeclarationError
    // PORT: Go changes the diagnostic that `lookupOrIssueError` returns. Since
    // #4825 that is the stored one: an equal diagnostic added before, or the new
    // one. Here the call is inlined so the loop changes the stored entry in
    // `c.diagnostics`. When the diagnostic is discarded, Go changes a diagnostic
    // that is not stored, so nothing is done here.
    pub fn add_duplicate_declaration_error(
        &mut self,
        node: Node,
        message: &'static Message,
        symbol_name: &str,
        related_nodes: &[Node],
    ) {
        let ast = self.ast;
        let mut error_node = get_adjusted_node_for_error(ast, node);
        if error_node.is_nil() {
            error_node = node;
        }
        // Inlined `c.lookupOrIssueError(errorNode, message, symbolName)`.
        let diagnostic = new_diagnostic_for_node(ast, error_node, message, args![symbol_name]);
        if let Some(err) = self.add_diagnostic(diagnostic) {
            add_duplicate_declaration_related_info(
                ast,
                err,
                error_node,
                symbol_name,
                related_nodes,
            );
        }
    }
}

// PORT: loop body of Go `addDuplicateDeclarationError`, split out so it can
// run on either the stored or the new diagnostic.
fn add_duplicate_declaration_related_info(
    ast: &Ast,
    err: &mut Diagnostic,
    error_node: Node,
    symbol_name: &str,
    related_nodes: &[Node],
) {
    for &related_node in related_nodes {
        let adjusted_node = get_adjusted_node_for_error(ast, related_node);
        if adjusted_node == error_node {
            continue;
        }
        let leading_message = create_diagnostic_for_node(
            ast,
            adjusted_node,
            diag::X_0_was_also_declared_here,
            args![symbol_name],
        );
        let follow_on_message =
            create_diagnostic_for_node(ast, adjusted_node, diag::X_and_here, args![]);
        if err.related_information().len() >= 5
            || err.related_information().iter().any(|d| {
                compare_diagnostics(ast, d, &follow_on_message) == 0
                    || compare_diagnostics(ast, d, &leading_message) == 0
            })
        {
            continue;
        }
        if err.related_information().is_empty() {
            err.add_related_info(Some(leading_message));
        } else {
            err.add_related_info(Some(follow_on_message));
        }
    }
}

// Go: checker/checker.go:14534 createDiagnosticForNode
pub fn create_diagnostic_for_node(
    ast: &Ast,
    node: Node,
    message: &'static Message,
    args: Vec<String>,
) -> Diagnostic {
    new_diagnostic_for_node(ast, node, message, args)
}

// Go: checker/checker.go:14538 getAdjustedNodeForError
pub fn get_adjusted_node_for_error(ast: &Ast, node: Node) -> Node {
    let name = get_name_of_declaration(ast, node);
    if name.is_some() {
        return name;
    }
    node
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:14546 lookupOrIssueError
    // PORT: Go (#4825) returns `c.addDiagnostic(NewDiagnosticForNode(...))`:
    // `Add` finds an equal stored diagnostic, so there is no `Lookup`. That is
    // the body of `error`, which returns a clone of the stored diagnostic. A
    // caller that changes the stored entry inlines this call (see
    // `add_duplicate_declaration_error`).
    pub fn lookup_or_issue_error(
        &mut self,
        location: Node,
        message: &'static Message,
        args: Vec<String>,
    ) -> Diagnostic {
        self.error(location, message, args)
    }

    // Go: checker/checker.go:14550 getFirstDeclaration
    // PORT: package-level Go function that reads symbol data, so a method.
    pub fn get_first_declaration(&self, symbol: SymbolId) -> Node {
        let declarations = &self.sym(symbol).declarations;
        if !declarations.is_empty() {
            return declarations[0];
        }
        Node::NIL
    }
}

// Go: checker/checker.go:14557 getExcludedSymbolFlags
pub fn get_excluded_symbol_flags(flags: SymbolFlags) -> SymbolFlags {
    let mut result = SymbolFlags::NONE;
    if flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE) {
        result |= SymbolFlags::BLOCK_SCOPED_VARIABLE_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::FUNCTION_SCOPED_VARIABLE) {
        result |= SymbolFlags::FUNCTION_SCOPED_VARIABLE_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::PROPERTY) {
        result |= SymbolFlags::PROPERTY_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::ENUM_MEMBER) {
        result |= SymbolFlags::ENUM_MEMBER_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::FUNCTION) {
        result |= SymbolFlags::FUNCTION_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::CLASS) {
        result |= SymbolFlags::CLASS_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::INTERFACE) {
        result |= SymbolFlags::INTERFACE_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::REGULAR_ENUM) {
        result |= SymbolFlags::REGULAR_ENUM_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::CONST_ENUM) {
        result |= SymbolFlags::CONST_ENUM_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::VALUE_MODULE) {
        result |= SymbolFlags::VALUE_MODULE_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::METHOD) {
        result |= SymbolFlags::METHOD_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::GET_ACCESSOR) {
        result |= SymbolFlags::GET_ACCESSOR_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::SET_ACCESSOR) {
        result |= SymbolFlags::SET_ACCESSOR_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::TYPE_PARAMETER) {
        result |= SymbolFlags::TYPE_PARAMETER_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::TYPE_ALIAS) {
        result |= SymbolFlags::TYPE_ALIAS_EXCLUDES;
    }
    if flags.intersects(SymbolFlags::ALIAS) {
        result |= SymbolFlags::ALIAS_EXCLUDES;
    }
    result
}

// PORT: Go `maps.Clone(table)` on an `ast.SymbolTable`. A nil map clones to
// nil; otherwise a new table with the same entries.
pub(crate) fn maps_clone_symbol_table(
    symbols: &mut SymbolArena,
    table: SymbolTable,
) -> SymbolTable {
    symbols.clone_table(table)
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:14613 cloneSymbol
    pub fn clone_symbol(&mut self, symbol: SymbolId) -> SymbolId {
        let flags = self.sym(symbol).flags;
        let name = self.sym(symbol).name.clone();
        let result = self.new_symbol(flags, name);
        // Force reallocation if anything is ever appended to declarations
        // PORT: a `Vec` clone never shares storage, which is what the Go
        // capacity-limited slice ensures.
        let declarations = self.sym(symbol).declarations.clone();
        let parent = self.sym(symbol).parent;
        let value_declaration = self.sym(symbol).value_declaration;
        let members = self.sym(symbol).members;
        let exports = self.sym(symbol).exports;
        self.sym_mut(result).declarations = declarations;
        self.sym_mut(result).parent = parent;
        self.sym_mut(result).value_declaration = value_declaration;
        let cloned_members = maps_clone_symbol_table(&mut self.symbols, members);
        self.sym_mut(result).members = cloned_members;
        let cloned_exports = maps_clone_symbol_table(&mut self.symbols, exports);
        self.sym_mut(result).exports = cloned_exports;
        self.record_merged_symbol(result, symbol);
        result
    }

    // Go: checker/checker.go:14625 getMergedSymbol
    pub fn get_merged_symbol(&self, symbol: SymbolId) -> SymbolId {
        if symbol.is_some() {
            if let Some(&merged) = self.merged_symbols.get(&symbol) {
                if merged.is_some() {
                    return merged;
                }
            }
        }
        symbol
    }

    // Go: checker/checker.go:14635 getParentOfSymbol
    pub fn get_parent_of_symbol(&mut self, symbol: SymbolId) -> SymbolId {
        let parent = self.sym(symbol).parent;
        if parent.is_some() {
            let late = self.get_late_bound_symbol(parent);
            return self.get_merged_symbol(late);
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:14642 recordMergedSymbol
    pub fn record_merged_symbol(&mut self, target: SymbolId, source: SymbolId) {
        self.merge_version += 1;
        self.merged_symbols.insert(source, target);
    }

    // Go: checker/checker.go:14646 getResolvedTarget (ts#64469)
    pub fn get_resolved_target(&mut self, symbol: SymbolId) -> SymbolId {
        let merged = self.get_merged_symbol(symbol);
        let resolved = self.resolve_symbol(merged);
        self.get_merged_symbol(resolved)
    }

    // Go: checker/checker.go:14650 getSymbolIfSameReference
    pub fn get_symbol_if_same_reference(&mut self, s1: SymbolId, s2: SymbolId) -> SymbolId {
        // ts#64469, Go N' checker.go:14646
        if self.get_resolved_target(s1) == self.get_resolved_target(s2) {
            return s1;
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:14657 getExportSymbolOfValueSymbolIfExported
    pub fn get_export_symbol_of_value_symbol_if_exported(&self, mut symbol: SymbolId) -> SymbolId {
        if symbol.is_some()
            && self.sym(symbol).flags.intersects(SymbolFlags::EXPORT_VALUE)
            && self.sym(symbol).export_symbol.is_some()
        {
            symbol = self.sym(symbol).export_symbol;
        }
        self.get_merged_symbol(symbol)
    }

    // Go: checker/checker.go:14664 getSymbolOfDeclaration
    pub fn get_symbol_of_declaration(&mut self, node: Node) -> SymbolId {
        let symbol = node.symbol(self.ast);
        if symbol.is_some() {
            let late = self.get_late_bound_symbol(symbol);
            return self.get_merged_symbol(late);
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:14674 getSymbolOfNode
    // Get the merged symbol for a node. If you know the node is a `Declaration`, it is more type safe to
    // use use `getSymbolOfDeclaration` instead.
    // PORT: Go reads `node.DeclarationData().Symbol`; `node.symbol()` is the
    // binder symbol stored for declaration nodes (nil for other nodes), the
    // same value Go `node.Symbol()` reads from `DeclarationData`.
    pub fn get_symbol_of_node(&mut self, node: Node) -> SymbolId {
        let symbol = node.symbol(self.ast);
        if symbol.is_some() {
            let late = self.get_late_bound_symbol(symbol);
            return self.get_merged_symbol(late);
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:14682 getLateBoundSymbol
    // PERF: chkport1 item 7. Most calls take the early exit. It reads the
    // symbol once and compares the name by id (`Name::INTERNAL_COMPUTED`), and
    // it is inlined: the rest is out of line (`get_late_bound_symbol_slow`),
    // so the exit saves and restores no registers.
    #[inline]
    pub fn get_late_bound_symbol(&mut self, symbol: SymbolId) -> SymbolId {
        let s = self.sym(symbol);
        if !s.flags.intersects(SymbolFlags::CLASS_MEMBER) || s.name != Name::INTERNAL_COMPUTED {
            return symbol;
        }
        self.get_late_bound_symbol_slow(symbol)
    }

    /// `get_late_bound_symbol` after the early exit: `symbol` is a class
    /// member named `INTERNAL_SYMBOL_NAME_COMPUTED`.
    #[inline(never)]
    fn get_late_bound_symbol_slow(&mut self, symbol: SymbolId) -> SymbolId {
        if self.late_bound_links.get(symbol).late_symbol.is_nil() {
            let declarations = self.sym(symbol).declarations.clone();
            let mut has_late_bindable = false;
            for &d in &declarations {
                if self.has_late_bindable_name(d) {
                    has_late_bindable = true;
                    break;
                }
            }
            if has_late_bindable {
                // force late binding of members/exports. This will set the late-bound symbol
                let parent = self.get_merged_symbol(self.sym(symbol).parent);
                if declarations
                    .iter()
                    .any(|&d| has_static_modifier(self.ast, d))
                {
                    self.get_exports_of_symbol(parent);
                } else {
                    self.get_members_of_symbol(parent);
                }
            }
        }
        let links = self.late_bound_links.get(symbol);
        if links.late_symbol.is_nil() {
            links.late_symbol = symbol;
        }
        links.late_symbol
    }

    // Go: checker/checker.go:19117 getDeclarationNodeFlagsFromSymbol
    pub fn get_declaration_node_flags_from_symbol(&mut self, s: SymbolId) -> NodeFlags {
        let value_declaration = self.sym(s).value_declaration;
        if value_declaration.is_some() {
            return self.get_combined_node_flags_cached(value_declaration);
        }
        NodeFlags::NONE
    }

    // Go: checker/checker.go:19124 getCombinedNodeFlagsCached
    // PORT: the result has no binder-added bit (`BINDER_ADDED_FLAGS`). Every
    // caller (and `get_declaration_node_flags_from_symbol`) tests parser
    // bits only: block scope, `CONSTANT`, `AMBIENT` and the deprecated tag.
    // A caller that needs a binder bit uses `get_combined_node_flags`.
    // PERF: lsshells M3 repair. The walk reads no binder data; `narrow_type`
    // and the discriminant checks made it one of the most frequent reads.
    pub fn get_combined_node_flags_cached(&mut self, node: Node) -> NodeFlags {
        // we hold onto the last node and result to speed up repeated lookups against the same node.
        if self.last_get_combined_node_flags_node == node {
            return self.last_get_combined_node_flags_result;
        }
        self.last_get_combined_node_flags_node = node;
        self.last_get_combined_node_flags_result =
            get_combined_parser_flags(self.ast, node, PARSER_ONLY_FLAGS);
        self.last_get_combined_node_flags_result
    }

    // Go: checker/checker.go:19134 isVarConstLike
    pub fn is_var_const_like(&mut self, node: Node) -> bool {
        let block_scope_kind = self.get_combined_node_flags_cached(node) & NodeFlags::BLOCK_SCOPED;
        block_scope_kind == NodeFlags::CONST
            || block_scope_kind == NodeFlags::USING
            || block_scope_kind == NodeFlags::AWAIT_USING
    }

    // Go: checker/checker.go:19139 getEffectivePropertyNameForPropertyNameNode
    // PERF: a name read from the tree is borrowed (`property_name_text`), so
    // most calls make no String.
    pub fn get_effective_property_name_for_property_name_node(
        &mut self,
        node: Node,
    ) -> (Cow<'a, str>, bool) {
        let name = property_name_text(self.ast, node);
        if name != INTERNAL_SYMBOL_NAME_MISSING {
            return (name, true);
        } else if is_computed_property_name(self.ast, node) {
            // This is cached so `getTypeOfExpression` isn't constantly reinvoked for every property name lookup
            let links = self.computed_name_links.get(node);
            if let Some(has_name) = links.has_name {
                return (Cow::Owned(links.name.clone()), has_name);
            }
            let t = self.get_type_of_expression(node.expression(self.ast));
            let (name, exists) = self.try_get_name_from_type(t);
            let links = self.computed_name_links.get(node);
            links.name = name.clone();
            links.has_name = Some(exists);
            return (Cow::Owned(name), exists);
        }
        (Cow::Borrowed(""), false)
    }

    /// `get_effective_property_name_for_property_name_node` as the interned
    /// `Name` of Go's string, or `None` when Go's `ok` is false. Equal texts
    /// give equal names, so `a`, `"a"`, `["a"]` and a computed name whose
    /// type is the literal "a" give one key, as Go's string does.
    // PERF: parentname1. An Identifier or PrivateIdentifier reads the name
    // interned with its store slot (`text_name`): no text read and no
    // intern. The other names intern Go's string.
    pub fn get_effective_property_name_key(&mut self, node: Node) -> Option<Name> {
        if matches!(
            node.kind(self.ast),
            SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier
        ) {
            // PORT: Go tests the text against `InternalSymbolNameMissing`
            // first. An identifier's text never has its U+FDD0 (not an
            // identifier character; a missing identifier has the text ""),
            // so the identifier name is always Go's `(name, true)`.
            let name = node.text_name(self.ast);
            debug_assert_ne!(self.ast.names.text(&name), INTERNAL_SYMBOL_NAME_MISSING);
            return Some(name);
        }
        let (text, ok) = self.get_effective_property_name_for_property_name_node(node);
        ok.then(|| self.ast.names.intern(text.as_ref()))
    }

    // Go: checker/checker.go:19158 tryGetNameFromType
    pub fn try_get_name_from_type(&mut self, t: TypeId) -> (String, bool) {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
            (self.ty(t).as_unique_es_symbol_type().name.clone(), true)
        } else if flags.intersects(TypeFlags::STRING_LITERAL) {
            let s = self.get_string_literal_value(t);
            (s, true)
        } else if flags.intersects(TypeFlags::NUMBER_LITERAL) {
            let s = self.get_number_literal_value(t).to_string();
            (s, true)
        } else {
            (String::new(), false)
        }
    }

    // Go: checker/checker.go:19173 getCombinedModifierFlagsCached
    pub fn get_combined_modifier_flags_cached(&mut self, node: Node) -> ModifierFlags {
        // we hold onto the last node and result to speed up repeated lookups against the same node.
        if self.last_get_combined_modifier_flags_node == node {
            return self.last_get_combined_modifier_flags_result;
        }
        self.last_get_combined_modifier_flags_node = node;
        self.last_get_combined_modifier_flags_result = get_combined_modifier_flags(self.ast, node);
        self.last_get_combined_modifier_flags_result
    }
    // Go: checker/utilities.go:351 createSymbolTable
    pub fn create_symbol_table(&mut self, symbols: &[SymbolId]) -> SymbolTable {
        if symbols.is_empty() {
            return SymbolTable::NIL;
        }
        let result = self.symbols.new_table_with_capacity(symbols.len());
        for &symbol in symbols {
            let name = self.sym(symbol).name.clone();
            self.symbols.set(result, &name, symbol);
        }
        result
    }
}
