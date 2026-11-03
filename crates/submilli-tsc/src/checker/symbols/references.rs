//! Marks aliases and properties as referenced.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:28311 markPropertyAsReferenced
    pub fn mark_property_as_referenced(
        &mut self,
        prop: SymbolId,
        node_for_check_write_only: Node,
        is_self_type_access: bool,
    ) {
        let (prop_flags, value_declaration, check_flags) = {
            let s = self.sym(prop);
            (s.flags, s.value_declaration, s.check_flags)
        };
        if !prop_flags.intersects(SymbolFlags::CLASS_MEMBER) || value_declaration.is_nil() {
            return;
        }
        let has_private_modifier =
            has_modifier(self.ast, value_declaration, ModifierFlags::PRIVATE);
        let has_private_identifier = value_declaration.name(self.ast).is_some()
            && is_private_identifier(self.ast, value_declaration.name(self.ast));
        if !has_private_modifier && !has_private_identifier {
            return;
        }
        if node_for_check_write_only.is_some()
            && is_write_only_access(self.ast, node_for_check_write_only)
            && !prop_flags.intersects(SymbolFlags::SET_ACCESSOR)
        {
            return;
        }
        if is_self_type_access {
            // Find any FunctionLikeDeclaration because those create a new 'this' binding. But this should only matter for methods (or getters/setters).
            let containing_method = find_ancestor(self.ast, node_for_check_write_only, |n| {
                is_function_like_declaration(self.ast, n)
            });
            if containing_method.is_some() && containing_method.symbol(self.ast) == prop {
                return;
            }
        }
        let mut target = prop;
        if check_flags.intersects(CheckFlags::INSTANTIATED) {
            target = self
                .value_symbol_links
                .get_by_id(&self.symbols, prop)
                .target;
        }
        self.symbol_reference_links.get(target).reference_kinds |= SymbolFlags::ALL;
    }

    // Go: checker/checker.go:28814 markLinkedReferences
    pub fn mark_linked_references(
        &mut self,
        location: Node,
        hint: ReferenceHint,
        prop_symbol: SymbolId,
        parent_type: TypeId,
    ) {
        if !self.can_collect_symbol_alias_accessibility_data {
            return;
        }
        if location.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && !is_property_signature_declaration(self.ast, location)
            && !is_property_declaration(self.ast, location)
        {
            // References within types and declaration files are never going to contribute to retaining a JS import,
            // except for properties (which can be decorated).
            return;
        }
        match hint {
            ReferenceHint::IDENTIFIER => {
                self.mark_identifier_alias_referenced(location);
            }
            ReferenceHint::PROPERTY => {
                self.mark_property_alias_referenced(location, prop_symbol, parent_type);
            }
            ReferenceHint::EXPORT_ASSIGNMENT => {
                self.mark_export_assignment_alias_referenced(location);
            }
            ReferenceHint::EXPORT_IMPORT_EQUALS => {
                self.mark_import_equals_alias_referenced(location);
            }
            ReferenceHint::EXPORT_SPECIFIER => {
                self.mark_export_specifier_alias_referenced(location);
            }
            _ => panic!("Unhandled reference hint"),
        }
    }
}

// Go: checker/checker.go:28976 isExportOrExportExpression
// PERF: checkid1. The walk reads each node and its parent through views,
// with one kind read of the parent: the walk goes to the root for most
// locations. The tests and their order are Go's.
// PERF: parentname1. Go's `FindAncestor` callback reads `n.Parent`, and the
// walk then reads it again. Here the parent is read once per step and is
// the next node.
pub fn is_export_or_export_expression(ast: &Ast, location: Node) -> bool {
    let mut n = NodeRef::new(ast, location);
    while n.is_some() {
        let parent = n.parent(ast);
        match parent.kind_or_unknown(ast) {
            // `is_any_export_assignment(parent)`.
            SyntaxKind::ExportAssignment => {
                if parent.expression(ast) == n.node() && is_entity_name_expression(ast, n.node()) {
                    return true;
                }
            }
            SyntaxKind::ExportSpecifier => {
                let parent = parent.node();
                if parent.name(ast) == n.node() || parent.property_name(ast) == n.node() {
                    return true;
                }
            }
            _ => {}
        }
        n = parent;
    }
    false
}

// Go: checker/checker.go:28991 shouldMarkIdentifierAliasReferenced
// PERF: chkA. The parent and the great-grandparent come with their kinds
// (`node_parent_and_kind`, one store lookup each), so each node is looked up
// once. The tests and their order are Go's.
pub fn should_mark_identifier_alias_referenced(ast: &Ast, node: Node) -> bool {
    let (parent, parent_kind) = node_parent_and_kind(ast, node);
    if parent.is_some() {
        // A property access expression LHS? checkPropertyAccessExpression will handle that.
        if parent_kind == SyntaxKind::PropertyAccessExpression && parent.expression(ast) == node {
            return false;
        }
        // Next two check for an identifier inside a type only export.
        if parent_kind == SyntaxKind::ExportSpecifier && parent.is_type_only(ast) {
            return false;
        }
        let grandparent = parent.parent(ast);
        if grandparent.is_some() {
            let (great_grandparent, great_grandparent_kind) =
                node_parent_and_kind(ast, grandparent);
            if great_grandparent_kind == SyntaxKind::ExportDeclaration
                && great_grandparent.is_type_only(ast)
            {
                return false;
            }
        }
    }
    true
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:29017 markIdentifierAliasReferenced
    pub fn mark_identifier_alias_referenced(&mut self, location: Node) {
        if is_this_in_type_query(self.ast, location) {
            return;
        }
        let symbol = self.get_resolved_symbol(location);
        if symbol.is_some() && symbol != self.arguments_symbol && symbol != self.unknown_symbol {
            self.mark_alias_referenced(symbol, location);
        }
    }

    // Go: checker/checker.go:29027 markPropertyAliasReferenced
    // PERF: aliasmark1n. Go tests `isPartOfImportEqualsModuleReference` (a
    // walk to the root) before the `left` test. Both only read the AST and
    // return with no effect, so the cheap `left` test goes first: `this.x`
    // and the outer accesses of `a.b.c` skip the walk. Returns and effects
    // are Go's for every input; `getResolvedSymbol` and the rest keep Go's
    // order.
    pub fn mark_property_alias_referenced(
        &mut self,
        location: Node, /*PropertyAccessExpression | QualifiedName*/
        prop_symbol: SymbolId,
        parent_type: TypeId,
    ) {
        let left = if is_property_access_expression(self.ast, location) {
            location.expression(self.ast)
        } else {
            location.left(self.ast)
        };
        if is_this_identifier(self.ast, left) || !is_identifier(self.ast, left) {
            return;
        }
        if is_part_of_import_equals_module_reference(self.ast, location) {
            return;
        }
        let parent_symbol = self.get_resolved_symbol(left);
        if parent_symbol.is_nil() || parent_symbol == self.unknown_symbol {
            return;
        }
        // In `Foo.Bar.Baz`, 'Foo' is not referenced if 'Bar' is a const enum or a module containing only const enums.
        // `Foo` is also not referenced in `enum FooCopy { Bar = Foo.Bar }`, because the enum member value gets inlined
        // here even if `Foo` is not a const enum.
        //
        // The exceptions are:
        //   1. if 'isolatedModules' is enabled, because the const enum value will not be inlined, and
        //   2. if 'preserveConstEnums' is enabled and the expression is itself an export, e.g. `export = Foo.Bar.Baz`.
        //
        // The property lookup is deferred as much as possible, in as many situations as possible, to avoid alias marking
        // pulling on types/symbols it doesn't strictly need to.
        if self.compiler_options.get_isolated_modules()
            || (self.compiler_options.should_preserve_const_enums()
                && is_export_or_export_expression(self.ast, location))
        {
            self.mark_alias_referenced(parent_symbol, location);
            return;
        }
        // Hereafter, this relies on type checking - but every check prior to this only used symbol information
        let mut left_type = parent_type;
        if left_type.is_nil() {
            left_type = self.check_expression_cached(left);
        }
        if self.is_type_any(left_type) || left_type == self.silent_never_type {
            self.mark_alias_referenced(parent_symbol, location);
            return;
        }
        let mut prop = prop_symbol;
        if prop.is_nil() && parent_type.is_nil() {
            let right = if is_property_access_expression(self.ast, location) {
                location.name(self.ast)
            } else {
                location.right(self.ast)
            };
            let mut lexically_scoped_symbol = SymbolId::NIL;
            if is_private_identifier(self.ast, right) {
                lexically_scoped_symbol = self
                    .lookup_symbol_for_private_identifier_declaration(right.text(self.ast), right);
            }
            let assignment_kind = get_assignment_target_kind(self.ast, location);
            let apparent_type = if assignment_kind != AssignmentKind::NONE
                || self.is_method_access_for_call(location)
            {
                let widened = self.get_widened_type(left_type);
                self.get_apparent_type(widened)
            } else {
                self.get_apparent_type(left_type)
            };
            if is_private_identifier(self.ast, right) {
                if lexically_scoped_symbol.is_some() {
                    prop = self.get_private_identifier_property_of_type(
                        apparent_type,
                        lexically_scoped_symbol,
                    );
                }
            } else {
                prop = self.get_property_of_type(
                    apparent_type,
                    &self.ast.names.intern(right.text(self.ast)),
                );
            }
        }
        if !(prop.is_some()
            && (self.is_const_enum_or_const_enum_only_module(prop)
                || self.sym(prop).flags.intersects(SymbolFlags::ENUM_MEMBER)
                    && location.parent(self.ast).kind(self.ast) == SyntaxKind::EnumMember))
        {
            self.mark_alias_referenced(parent_symbol, location);
        }
    }
}

// Go: checker/checker.go:29099 isPartOfImportEqualsModuleReference
pub fn is_part_of_import_equals_module_reference(ast: &Ast, location: Node) -> bool {
    let import_equals = find_ancestor_kind(ast, location, SyntaxKind::ImportEqualsDeclaration);
    if import_equals.is_nil() {
        return false;
    }
    let mut node = location;
    while node.is_some() && node != import_equals {
        if node == import_equals.module_reference(ast) {
            return true;
        }
        node = node.parent(ast);
    }
    false
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:29112 markExportAssignmentAliasReferenced
    pub fn mark_export_assignment_alias_referenced(
        &mut self,
        location: Node, /*ExportAssignment*/
    ) {
        let id = location.expression(self.ast);
        if is_identifier(self.ast, id) {
            let resolved = self.resolve_entity_name(
                id,
                SymbolFlags::ALL,
                true, /*ignoreErrors*/
                true, /*dontResolveAlias*/
                location,
            );
            let sym = self.get_export_symbol_of_value_symbol_if_exported(resolved);
            if sym.is_some() {
                self.mark_alias_referenced(sym, id);
            }
        }
    }

    // Go: checker/checker.go:29168 markImportEqualsAliasReferenced
    pub fn mark_import_equals_alias_referenced(
        &mut self,
        location: Node, /*ImportEqualsDeclaration*/
    ) {
        if has_syntactic_modifier(self.ast, location, ModifierFlags::EXPORT) {
            self.mark_export_as_referenced(location);
        }
    }

    // Go: checker/checker.go:29174 markExportSpecifierAliasReferenced
    pub fn mark_export_specifier_alias_referenced(
        &mut self,
        location: Node, /*ExportSpecifier*/
    ) {
        if location
            .parent(self.ast)
            .parent(self.ast)
            .module_specifier(self.ast)
            .is_nil()
            && !location.is_type_only(self.ast)
            && !location
                .parent(self.ast)
                .parent(self.ast)
                .is_type_only(self.ast)
        {
            let exported_name = location.property_name_or_name(self.ast);
            if exported_name.kind(self.ast) == SyntaxKind::StringLiteral {
                return; // Skip for invalid syntax like this: export { "x" }
            }
            let symbol = self.resolve_name(
                exported_name,
                exported_name.text(self.ast),
                SymbolFlags::VALUE
                    | SymbolFlags::TYPE
                    | SymbolFlags::NAMESPACE
                    | SymbolFlags::ALIAS,
                None,  /*nameNotFoundMessage*/
                true,  /*isUse*/
                false, /*excludeGlobals*/
            );
            if symbol.is_some()
                && (symbol == self.undefined_symbol
                    || symbol == self.global_this_symbol
                    || !self.sym(symbol).declarations.is_empty()
                        && is_global_source_file(
                            self.ast,
                            get_declaration_container(self.ast, self.sym(symbol).declarations[0]),
                        ))
            {
                // Do nothing, non-local symbol
            } else {
                let mut target = symbol;
                if target.is_some() && self.sym(target).flags.intersects(SymbolFlags::ALIAS) {
                    target = self.resolve_alias(target);
                }
                if target.is_nil() || self.get_symbol_flags(target).intersects(SymbolFlags::VALUE) {
                    self.mark_export_as_referenced(location); // marks export as used
                    self.mark_identifier_alias_referenced(exported_name); // marks target of export as used
                }
            }
        }
    }

    // Go: checker/checker.go:29426 markAliasReferenced
    pub fn mark_alias_referenced(&mut self, symbol: SymbolId, location: Node) {
        if !self.can_collect_symbol_alias_accessibility_data {
            return;
        }
        if is_non_local_alias(&self.symbols, symbol, SymbolFlags::VALUE /*excludes*/)
            && !is_in_type_query(self.ast, location)
        {
            let target = self.resolve_alias(symbol);
            if self
                .get_symbol_flags_ex(
                    symbol, true,  /*excludeTypeOnlyMeanings*/
                    false, /*excludeLocalMeanings*/
                )
                .intersects(SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE)
            {
                // An alias resolving to a const enum cannot be elided if (1) 'isolatedModules' is enabled
                // (because the const enum value will not be inlined), or if (2) the alias is an export
                // of a const enum declaration that will be preserved.
                if self.compiler_options.get_isolated_modules()
                    || self.compiler_options.should_preserve_const_enums()
                        && is_export_or_export_expression(self.ast, location)
                    || {
                        let export_symbol =
                            self.get_export_symbol_of_value_symbol_if_exported(target);
                        !self.is_const_enum_or_const_enum_only_module(export_symbol)
                    }
                {
                    self.mark_alias_symbol_as_referenced(symbol);
                }
            }
        }
    }

    // When an alias symbol is referenced, we need to mark the entity it references as referenced and in turn repeat that until
    // we reach a non-alias or an exported entity (which is always considered referenced). We do this by checking the target of
    // the alias as an expression (which recursively takes us back here if the target references another alias).
    // Go: checker/checker.go:29448 markAliasSymbolAsReferenced
    pub fn mark_alias_symbol_as_referenced(&mut self, symbol: SymbolId) {
        if !self.alias_symbol_links.get(symbol).referenced {
            self.alias_symbol_links.get(symbol).referenced = true;
            let node = self.get_declaration_of_alias_symbol(symbol);
            if node.is_nil() {
                panic!("Unexpected nil in markAliasSymbolAsReferenced");
            }
            // We defer checking of the reference of an `import =` until the import itself is referenced,
            // This way a chain of imports can be elided if ultimately the final input is only used in a type
            // position.
            if is_import_equals_declaration(self.ast, node)
                && node.module_reference(self.ast).kind(self.ast)
                    != SyntaxKind::ExternalModuleReference
            {
                let resolved = self.resolve_symbol(symbol);
                if self
                    .get_symbol_flags(resolved)
                    .intersects(SymbolFlags::VALUE)
                {
                    // import foo = <symbol>
                    let left = get_first_identifier(self.ast, node.module_reference(self.ast));
                    self.mark_identifier_alias_referenced(left);
                }
            }
        }
    }

    // Go: checker/checker.go:29469 markExportAsReferenced
    pub fn mark_export_as_referenced(
        &mut self,
        node: Node, /*ImportEqualsDeclaration | ExportSpecifier*/
    ) {
        let symbol = self.get_symbol_of_declaration(node);
        let target = self.resolve_alias(symbol);
        if target.is_some() {
            let mark_alias = target == self.unknown_symbol
                || (self
                    .get_symbol_flags_ex(
                        symbol, true,  /*excludeTypeOnlyMeanings*/
                        false, /*excludeLocalMeanings*/
                    )
                    .intersects(SymbolFlags::VALUE)
                    && !self.is_const_enum_or_const_enum_only_module(target));
            if mark_alias {
                self.mark_alias_symbol_as_referenced(symbol);
            }
        }
    }

    // Go: checker/checker.go:29481 markEntityNameOrEntityExpressionAsReference
    pub fn mark_entity_name_or_entity_expression_as_reference(
        &mut self,
        type_name: Node, /*EntityNameOrEntityNameExpression | nil*/
    ) {
        if type_name.is_nil() {
            return;
        }

        let root_name = get_first_identifier(self.ast, type_name);
        let meaning = (if type_name.kind(self.ast) == SyntaxKind::Identifier {
            SymbolFlags::TYPE
        } else {
            SymbolFlags::NAMESPACE
        }) | SymbolFlags::ALIAS;
        let root_symbol = self.resolve_name(
            root_name,
            root_name.text(self.ast),
            meaning,
            None,  /*nameNotFoundMessage*/
            true,  /*isUse*/
            false, /*excludeGlobals*/
        );

        if root_symbol.is_some() && self.sym(root_symbol).flags.intersects(SymbolFlags::ALIAS) {
            if self.can_collect_symbol_alias_accessibility_data
                && self.symbol_is_value(root_symbol)
                && {
                    let resolved = self.resolve_alias(root_symbol);
                    !self.is_const_enum_or_const_enum_only_module(resolved)
                }
                && self.get_type_only_alias_declaration(root_symbol).is_nil()
            {
                self.mark_alias_symbol_as_referenced(root_symbol);
            }
        }
    }
}

// Go: checker/checker.go:29516 getEntityNameFromTypeNode
pub fn get_entity_name_from_type_node(ast: &Ast, node: Node /*TypeNode*/) -> Node {
    match node.kind(ast) {
        SyntaxKind::TypeReference => node.type_name(ast),

        SyntaxKind::ExpressionWithTypeArguments => {
            if is_entity_name_expression(ast, node.expression(ast)) {
                return node.expression(ast);
            }
            Node::NIL
        }

        // These aren't valid TypeNodes, but we treat them as such because of `isPartOfTypeNode`, which returns `true` for things that aren't `TypeNode`s.
        SyntaxKind::Identifier | SyntaxKind::QualifiedName => node,

        _ => Node::NIL,
    }
}

impl<'a> Checker<'a> {
    // If a TypeNode can be resolved to a value symbol imported from an external module, it is
    // marked as referenced to prevent import elision.
    // Go: checker/checker.go:29537 markTypeNodeAsReferenced
    pub fn mark_type_node_as_referenced(&mut self, node: Node /*TypeNode*/) {
        if node.is_some() {
            self.mark_entity_name_or_entity_expression_as_reference(
                get_entity_name_from_type_node(self.ast, node),
            );
        }
    }
}
