//! Go `checker/emitsupport.go` (ts#64649): the declaration visibility and
//! implicit undefined helpers of the checker, which the node builder and
//! the symbol accessibility checks call. DEL-003 deleted the emit resolver
//! (Go `emitresolver.go`) that held them before; its link store
//! `EmitResolverLinks` stays on the checker with the link that these
//! helpers read.

use crate::prelude::*;

// Go: checker/emitresolver.go:26 DeclarationLinks
// Links for declarations
#[derive(Clone, Copy, Default)]
pub struct DeclarationLinks {
    pub is_visible: Tristate, // if declaration is depended upon by exported declarations
}

// Go: checker/emitresolver.go:34 EmitResolverLinks (ts#64649)
// PORT: Go's `jsxLinks` and `declarationFileLinks` were read by the emit
// resolver only (DEL-003).
#[derive(Default)]
pub struct EmitResolverLinks {
    pub declaration_links: LinkStore<Node, DeclarationLinks>,
}

// Go: checker/emitsupport.go (ts#64649): the declaration visibility and
// implicit undefined helpers that ts#64649 moved from the emit resolver to the
// checker.
impl Checker {
    // Go: checker/emitsupport.go:12 isDeclarationVisible (ts#64649 moved it from the emit resolver)
    pub fn is_declaration_visible(&mut self, node: Node) -> bool {
        if !is_parse_tree_node(node) {
            return false;
        }
        if node.is_nil() {
            return false;
        }

        let is_visible = self
            .emit_resolver_links
            .declaration_links
            .get(node)
            .is_visible;
        if is_visible == Tristate::Unknown {
            let value = if self.determine_if_declaration_is_visible(node) {
                Tristate::True
            } else {
                Tristate::False
            };
            self.emit_resolver_links
                .declaration_links
                .get(node)
                .is_visible = value;
        }
        self.emit_resolver_links
            .declaration_links
            .get(node)
            .is_visible
            == Tristate::True
    }

    // Go: checker/emitsupport.go:31 determineIfDeclarationIsVisible (ts#64649 moved it from the emit resolver)
    fn determine_if_declaration_is_visible(&mut self, node: Node) -> bool {
        match node.kind() {
            SyntaxKind::JsDocCallbackTag
            // ast.KindJSDocEnumTag, // !!! TODO: JSDoc @enum support?
            | SyntaxKind::JsDocTypedefTag => {
                // Top-level jsdoc type aliases are considered exported
                // First parent is comment node, second is hosting declaration or token; we only care about those tokens or declarations whose parent is a source file
                node.parent().is_some()
                    && node.parent().parent().is_some()
                    && node.parent().parent().parent().is_some()
                    && is_source_file(node.parent().parent().parent())
            }
            SyntaxKind::BindingElement => self.is_declaration_visible(node.parent().parent()),
            SyntaxKind::VariableDeclaration
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::JsTypeAliasDeclaration
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::ImportEqualsDeclaration => {
                if is_variable_declaration(node) {
                    if is_binding_pattern(node.name()) && node.name().elements().is_empty() {
                        // If the binding pattern is empty, this variable declaration is not visible
                        return false;
                    }
                    // falls through
                }
                // External module augmentation is always visible
                // A @typedef at top-level in an external module is always visible
                if is_external_module_augmentation(node) || is_implicitly_exported_js_doc_declaration(node) {
                    return true;
                }
                let parent = get_declaration_container(node);
                // If the node is not exported or it is not ambient module element (except import declaration)
                if !self.get_combined_modifier_flags_cached(node).intersects(ModifierFlags::EXPORT)
                    && !(node.kind() != SyntaxKind::ImportEqualsDeclaration
                        && parent.kind() != SyntaxKind::SourceFile
                        && parent.flags().intersects(NodeFlags::AMBIENT))
                {
                    return is_global_source_file(parent);
                }
                // Exported members/ambient module elements (exception import declaration) are visible if parent is visible
                self.is_declaration_visible(parent)
            }

            SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature => {
                if self.get_effective_declaration_flags(node, ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
                    != ModifierFlags::NONE
                {
                    // Private/protected properties/methods are not visible
                    return false;
                }
                // Public properties/methods are visible if its parents are visible, so:
                self.is_declaration_visible(node.parent())
            }

            SyntaxKind::Constructor
            | SyntaxKind::ConstructSignature
            | SyntaxKind::CallSignature
            | SyntaxKind::IndexSignature
            | SyntaxKind::Parameter
            | SyntaxKind::ModuleBlock
            | SyntaxKind::FunctionType
            | SyntaxKind::ConstructorType
            | SyntaxKind::TypeLiteral
            | SyntaxKind::TypeReference
            | SyntaxKind::ArrayType
            | SyntaxKind::TupleType
            | SyntaxKind::UnionType
            | SyntaxKind::IntersectionType
            | SyntaxKind::ParenthesizedType
            | SyntaxKind::NamedTupleMember => self.is_declaration_visible(node.parent()),

            // Default binding, import specifier and namespace import is visible
            // only on demand so by default it is not visible
            SyntaxKind::ImportClause | SyntaxKind::NamespaceImport | SyntaxKind::ImportSpecifier => false,

            // Type parameters are always visible
            SyntaxKind::TypeParameter => true,
            // Source file and namespace export are always visible
            SyntaxKind::SourceFile | SyntaxKind::NamespaceExportDeclaration => true,

            // Export assignments do not create name bindings outside the module
            SyntaxKind::ExportAssignment => false,

            // An `export {X}` (without a module specifier) is itself a visible re-export of
            // the named binding; it contributes to the symbol's external visibility.
            SyntaxKind::ExportSpecifier => {
                let export_decl = node.parent().parent();
                if is_export_declaration(export_decl) && export_decl.module_specifier().is_nil() {
                    return self.is_declaration_visible(export_decl.parent());
                }
                false
            }

            _ => false,
        }
    }

    // Go: checker/emitsupport.go:159 isEntityNameVisible (ts#64649 moved it from the emit resolver)
    pub fn is_entity_name_visible(
        &mut self,
        entity_name: Node,
        enclosing_declaration: Node,
        should_compute_alias_to_make_visible: bool,
    ) -> SymbolAccessibilityResult {
        if !is_parse_tree_node(entity_name) {
            return SymbolAccessibilityResult {
                accessibility: SymbolAccessibility::NOT_ACCESSIBLE,
                ..Default::default()
            };
        }

        let meaning = get_meaning_of_entity_name_reference(entity_name);
        let first_identifier = get_first_identifier(entity_name);

        let symbol = self.resolve_name(
            enclosing_declaration,
            first_identifier.text(),
            meaning,
            None,
            false,
            false,
        );

        if symbol.is_some()
            && self
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::TYPE_PARAMETER)
            && meaning.intersects(SymbolFlags::TYPE)
        {
            return SymbolAccessibilityResult {
                accessibility: SymbolAccessibility::ACCESSIBLE,
                ..Default::default()
            };
        }

        if symbol.is_nil() && is_this_identifier(first_identifier) {
            let this_container = self.get_this_container(first_identifier, false, false);
            let sym = self.get_symbol_of_declaration(this_container);
            if self
                .is_symbol_accessible(sym, enclosing_declaration, meaning, false)
                .accessibility
                == SymbolAccessibility::ACCESSIBLE
            {
                return SymbolAccessibilityResult {
                    accessibility: SymbolAccessibility::ACCESSIBLE,
                    ..Default::default()
                };
            }
        }

        if symbol.is_nil() {
            return SymbolAccessibilityResult {
                accessibility: SymbolAccessibility::NOT_RESOLVED,
                error_symbol_name: first_identifier.text().to_string(),
                error_node: first_identifier,
                ..Default::default()
            };
        }

        let visible = self.has_visible_declarations(symbol, should_compute_alias_to_make_visible);
        if let Some(visible) = visible {
            return visible;
        }

        SymbolAccessibilityResult {
            accessibility: SymbolAccessibility::NOT_ACCESSIBLE,
            error_symbol_name: first_identifier.text().to_string(),
            error_node: first_identifier,
            ..Default::default()
        }
    }

    // Go: checker/emitsupport.go:200 noopAddVisibleAlias
    // Go: checker/emitsupport.go:202 hasVisibleDeclarations (ts#64649 moved it from the emit resolver)
    // PORT: Go picks `addVisibleAlias` or `noopAddVisibleAlias` once; here
    // one closure checks `should_compute_alias_to_make_visible`.
    // PORT: Go collects `maps.Values` of a map keyed by node id, so the order
    // of `AliasesToMakeVisible` is unspecified in Go. An `IndexMap` keeps
    // insertion order.
    pub fn has_visible_declarations(
        &mut self,
        symbol: SymbolId,
        should_compute_alias_to_make_visible: bool,
    ) -> Option<SymbolAccessibilityResult> {
        let mut aliases_to_make_visible_set: IndexMap<Node, Node> = IndexMap::new();

        let mut add_visible_alias =
            |c: &mut Checker, declaration: Node, aliasing_statement: Node| {
                if should_compute_alias_to_make_visible {
                    c.emit_resolver_links
                        .declaration_links
                        .get(declaration)
                        .is_visible = Tristate::True;
                    aliases_to_make_visible_set.insert(declaration, aliasing_statement);
                }
            };

        let symbol_flags = self.sym(symbol).flags;
        let declarations = self.sym(symbol).declarations.clone();
        for declaration in declarations {
            if is_identifier(declaration) {
                continue;
            }
            if !self.is_declaration_visible(declaration) {
                // Mark the unexported alias as visible if its parent is visible
                // because these kind of aliases can be used to name types in declaration file
                let any_import_syntax = get_any_import_syntax(declaration);
                if any_import_syntax.is_some()
                    && !has_syntactic_modifier(any_import_syntax, ModifierFlags::EXPORT) // import clause without export
                    && self.is_declaration_visible(any_import_syntax.parent())
                {
                    add_visible_alias(self, declaration, any_import_syntax);
                    continue;
                }
                if is_variable_declaration(declaration)
                    && is_variable_statement(declaration.parent().parent())
                    && !has_syntactic_modifier(declaration.parent().parent(), ModifierFlags::EXPORT) // unexported variable statement
                    && self.is_declaration_visible(declaration.parent().parent().parent())
                {
                    add_visible_alias(self, declaration, declaration.parent().parent());
                    continue;
                }
                if is_late_visibility_painted_statement(declaration) // unexported top-level statement
                    && !has_syntactic_modifier(declaration, ModifierFlags::EXPORT)
                    && self.is_declaration_visible(declaration.parent())
                {
                    add_visible_alias(self, declaration, declaration);
                    continue;
                }
                if is_binding_element(declaration) {
                    if symbol_flags.intersects(SymbolFlags::ALIAS)
                        && is_in_js_file(declaration)
                        && declaration.parent().is_some()
                        && declaration.parent().parent().is_some() // exported import-like top-level JS require statement
                        && is_variable_declaration(declaration.parent().parent())
                        && declaration.parent().parent().parent().parent().is_some()
                        && is_variable_statement(declaration.parent().parent().parent().parent())
                        && !has_syntactic_modifier(declaration.parent().parent().parent().parent(), ModifierFlags::EXPORT)
                        && declaration.parent().parent().parent().parent().parent().is_some() // check if the thing containing the variable statement is visible (ie, the file)
                        && self.is_declaration_visible(declaration.parent().parent().parent().parent().parent())
                    {
                        add_visible_alias(
                            self,
                            declaration,
                            declaration.parent().parent().parent().parent(),
                        );
                        continue;
                    }
                    if symbol_flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE) {
                        let root_declaration = walk_up_binding_elements_and_patterns(declaration);
                        if is_parameter_declaration(root_declaration) {
                            return None;
                        }
                        let variable_statement = root_declaration.parent().parent();
                        if !is_variable_statement(variable_statement) {
                            return None;
                        }
                        if has_syntactic_modifier(variable_statement, ModifierFlags::EXPORT) {
                            continue; // no alias to add, already exported
                        }
                        if !self.is_declaration_visible(variable_statement.parent()) {
                            return None; // not visible
                        }
                        add_visible_alias(self, declaration, variable_statement);
                        continue;
                    }
                }

                // Declaration is not visible
                return None;
            }
        }

        Some(SymbolAccessibilityResult {
            accessibility: SymbolAccessibility::ACCESSIBLE,
            aliases_to_make_visible: aliases_to_make_visible_set.values().copied().collect(),
            ..Default::default()
        })
    }

    // Go: checker/emitsupport.go:285 requiresAddingImplicitUndefined (ts#64649 moved it from the emit resolver)
    pub fn requires_adding_implicit_undefined(
        &mut self,
        declaration: Node,
        symbol: SymbolId,
        enclosing_declaration: Node,
    ) -> bool {
        if !is_parse_tree_node(declaration) {
            return false;
        }
        match declaration.kind() {
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::JsDocPropertyTag => {
                let mut symbol = symbol;
                if symbol.is_nil() {
                    symbol = self.get_symbol_of_declaration(declaration);
                }
                let t = self.get_type_of_symbol(symbol);
                let _ = self.mapped_symbol_links.has(symbol);
                let flags = self.sym(symbol).flags;
                flags.intersects(SymbolFlags::PROPERTY)
                    && flags.intersects(SymbolFlags::OPTIONAL)
                    && is_optional_declaration(declaration)
                    && self.reverse_mapped_symbol_links.has(symbol)
                    && self
                        .reverse_mapped_symbol_links
                        .get(symbol)
                        .mapped_type
                        .is_some()
                    && self.contains_non_missing_undefined_type(t)
            }
            SyntaxKind::Parameter | SyntaxKind::JsDocParameterTag => {
                self.requires_adding_implicit_undefined_worker(declaration, enclosing_declaration)
            }
            _ => panic!("Node cannot possibly require adding undefined"),
        }
    }
}

// Go: checker/emitsupport.go:136 getMeaningOfEntityNameReference (ts#64649 moved it from emitresolver.go)
// node_copy.rs (Go nodecopy.go) calls it.
pub(super) fn get_meaning_of_entity_name_reference(entity_name: Node) -> SymbolFlags {
    let parent = entity_name.parent();
    // get symbol of the first identifier of the entityName
    if parent.kind() == SyntaxKind::TypeQuery
        || parent.kind() == SyntaxKind::ExpressionWithTypeArguments && !is_part_of_type_node(parent)
        || parent.kind() == SyntaxKind::ComputedPropertyName
        || parent.kind() == SyntaxKind::TypePredicate && parent.parameter_name() == entity_name
        || parent.kind() == SyntaxKind::BinaryExpression
    {
        // Typeof value
        return SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE;
    }
    if entity_name.kind() == SyntaxKind::QualifiedName
        || entity_name.kind() == SyntaxKind::PropertyAccessExpression
        || parent.kind() == SyntaxKind::ImportEqualsDeclaration
        || (parent.kind() == SyntaxKind::QualifiedName && parent.left() == entity_name)
        || (parent.kind() == SyntaxKind::PropertyAccessExpression
            && parent.expression() == entity_name)
        || (parent.kind() == SyntaxKind::ElementAccessExpression
            && parent.expression() == entity_name)
    {
        // Left identifier from type reference or TypeAlias
        // Entity name of the import declaration
        return SymbolFlags::NAMESPACE;
    }
    // Type Reference or TypeAlias entity = Identifier
    SymbolFlags::TYPE
}

// Go: checker/emitsupport.go (ts#64649): the implicit undefined helpers that
// ts#64649 moved from the emit resolver to the checker.
impl Checker {
    // Go: checker/emitsupport.go:304 requiresAddingImplicitUndefinedWorker (ts#64649 moved it from the emit resolver)
    pub fn requires_adding_implicit_undefined_worker(
        &mut self,
        parameter: Node,
        enclosing_declaration: Node,
    ) -> bool {
        (self.is_required_initialized_parameter(parameter, enclosing_declaration)
            || self.is_optional_uninitialized_parameter_property(parameter))
            && !self.declared_parameter_type_contains_undefined(parameter)
    }

    // Go: checker/emitsupport.go:308 declaredParameterTypeContainsUndefined (ts#64649 moved it from the emit resolver)
    pub fn declared_parameter_type_contains_undefined(&mut self, parameter: Node) -> bool {
        // typeNode := getNonlocalEffectiveTypeAnnotationNode(parameter); // !!! JSDoc Support
        let type_node = parameter.type_();
        if type_node.is_nil() {
            return false;
        }
        let t = self.get_type_from_type_node(type_node);
        // allow error type here to avoid confusing errors that the annotation has to contain undefined when it does in cases like this:
        //
        // export function fn(x?: Unresolved | undefined): void {}
        self.is_error_type(t) || self.contains_undefined_type(t)
    }

    // Go: checker/emitsupport.go:321 isOptionalUninitializedParameterProperty (ts#64649 moved it from the emit resolver)
    pub fn is_optional_uninitialized_parameter_property(&mut self, parameter: Node) -> bool {
        self.strict_null_checks
            && self.is_optional_parameter(parameter)
            && ( /*isJSDocParameterTag(parameter) ||*/parameter.initializer().is_nil()) // !!! TODO: JSDoc support
            && has_syntactic_modifier(parameter, ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
    }

    // Go: checker/emitsupport.go:328 isRequiredInitializedParameter (ts#64649 moved it from the emit resolver)
    pub fn is_required_initialized_parameter(
        &mut self,
        parameter: Node,
        enclosing_declaration: Node,
    ) -> bool {
        if !self.strict_null_checks || self.is_optional_parameter(parameter) || /*isJSDocParameterTag(parameter) ||*/ parameter.initializer().is_nil()
        {
            // !!! TODO: JSDoc Support
            return false;
        }
        if has_syntactic_modifier(parameter, ModifierFlags::PARAMETER_PROPERTY_MODIFIER) {
            return enclosing_declaration.is_some()
                && is_function_like_declaration(enclosing_declaration);
        }
        true
    }
}
