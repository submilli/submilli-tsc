//! Declared types of classes, interfaces, aliases and type parameters, and
//! outer type parameters.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:17728 getDeclaredTypeOfClassOrInterface
    pub fn get_declared_type_of_class_or_interface(&mut self, symbol: SymbolId) -> TypeId {
        if self.declared_type_links.get(symbol).declared_type.is_nil() {
            let kind = if self.sym(symbol).flags.intersects(SymbolFlags::CLASS) {
                ObjectFlags::CLASS
            } else {
                ObjectFlags::INTERFACE
            };
            let t = self.new_object_type(kind, symbol);
            self.declared_type_links.get(symbol).declared_type = t;
            let outer_type_parameters =
                self.get_outer_type_parameters_of_class_or_interface(symbol);
            let outer_type_parameter_count = outer_type_parameters.len();
            let type_parameters = self
                .append_local_type_parameters_of_class_or_interface_or_type_alias(
                    outer_type_parameters,
                    symbol,
                );
            // A class or interface is generic if it has type parameters or a "this" type. We always give classes a "this" type
            // because it is not feasible to analyze all members to determine if the "this" type escapes the class (in particular,
            // property types inferred from initializers and method return types inferred from return statements are very hard
            // to exhaustively analyze). We give interfaces a "this" type if we can't definitely determine that they are free of
            // "this" references.
            // PORT: Go `typeParameters != nil`. The Go helpers only return a
            // non-nil slice when it has elements, so this checks for elements.
            if !type_parameters.is_empty()
                || kind == ObjectFlags::CLASS
                || !self.is_thisless_interface(symbol)
            {
                self.ty_mut(t).object_flags |= ObjectFlags::REFERENCE;
                let this_type = self.new_type_parameter(symbol);
                self.ty_mut(this_type).as_type_parameter_mut().is_this_type = true;
                self.ty_mut(this_type).as_type_parameter_mut().constraint = t;
                let mut all_type_parameters = type_parameters;
                all_type_parameters.push(this_type);
                let d = self.ty_mut(t).as_interface_type_mut();
                d.this_type = this_type;
                d.all_type_parameters = all_type_parameters;
                d.outer_type_parameter_count = outer_type_parameter_count as i32;
                d.reference.resolved_type_arguments = d.type_parameters().into();
                let key = get_type_list_key(&d.reference.resolved_type_arguments);
                let mut instantiations = InstantiationMap::default();
                instantiations.insert(key, t);
                d.instantiations = Some(instantiations);
                d.reference.object.target = t;
            }
        }
        self.declared_type_links.get(symbol).declared_type
    }

    /**
     * Returns true if the interface given by the symbol is free of "this" references.
     *
     * Specifically, the result is true if the interface itself contains no references
     * to "this" in its body, if all base types are interfaces,
     * and if none of the base interfaces have a "this" type.
     */
    // Go: checker/checker.go:17765 isThislessInterface
    pub fn is_thisless_interface(&mut self, symbol: SymbolId) -> bool {
        let declarations = self.sym(symbol).declarations.clone();
        for &declaration in declarations.iter() {
            if is_interface_declaration(self.ast, declaration) {
                if declaration
                    .flags(self.ast)
                    .intersects(NodeFlags::CONTAINS_THIS)
                {
                    return false;
                }
                let base_type_nodes = get_extends_heritage_clause_elements(self.ast, declaration);
                for node in base_type_nodes {
                    let name = get_heritage_clause_element_name(self.ast, node);
                    if is_entity_name(self.ast, name) || is_entity_name_expression(self.ast, name) {
                        let base_symbol = self.resolve_entity_name(
                            name,
                            SymbolFlags::TYPE,
                            true, /*ignoreErrors*/
                            false,
                            Node::NIL,
                        );
                        if base_symbol.is_nil()
                            || !self
                                .sym(base_symbol)
                                .flags
                                .intersects(SymbolFlags::INTERFACE)
                        {
                            return false;
                        }
                        let declared = self.get_declared_type_of_class_or_interface(base_symbol);
                        if self.ty(declared).as_interface_type().this_type.is_some() {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    // Returns true if the parameter or class/interface member given by the symbol is free of "this" references. The
    // function may return false for symbols that are actually free of "this" references because it is not
    // feasible to perform a complete analysis in all cases. In particular, property members with types
    // inferred from their initializers and function members with inferred return types are conservatively
    // assumed not to be free of "this" references.
    // Go: checker/checker.go:21239 isThisless
    pub fn is_thisless(&self, symbol: SymbolId) -> bool {
        let declarations = &self.sym(symbol).declarations;
        if declarations.len() == 1 {
            let declaration = declarations[0];
            if declaration.is_some() {
                match declaration.kind(self.ast) {
                    SyntaxKind::Parameter => {
                        return is_thisless_variable_like_declaration(self.ast, declaration);
                    }
                    SyntaxKind::PropertyDeclaration | SyntaxKind::PropertySignature => {
                        return is_thisless_variable_like_declaration(self.ast, declaration);
                    }
                    SyntaxKind::MethodDeclaration
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::Constructor
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor => {
                        return is_thisless_function_like_declaration(self.ast, declaration);
                    }
                    _ => {}
                }
            }
        }
        false
    }
}

// A variable-like declaration is free of this references if it has a type annotation
// that is thisless, or if it has no type annotation and no initializer (and is thus of type any).
// Go: checker/checker.go:21258 isThislessVariableLikeDeclaration
pub fn is_thisless_variable_like_declaration(ast: &Ast, node: Node) -> bool {
    let type_node = node.type_(ast);
    if type_node.is_some() {
        return is_thisless_type(ast, type_node);
    }
    node.initializer(ast).is_nil()
}

// A type is free of this references if it's the any, string, number, boolean, symbol, or void keyword, a string
// literal type, an array with an element type that is free of this references, or a type reference that is
// free of this references.
// Go: checker/checker.go:21269 isThislessType
pub fn is_thisless_type(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::AnyKeyword
        | SyntaxKind::UnknownKeyword
        | SyntaxKind::StringKeyword
        | SyntaxKind::NumberKeyword
        | SyntaxKind::BigIntKeyword
        | SyntaxKind::BooleanKeyword
        | SyntaxKind::SymbolKeyword
        | SyntaxKind::ObjectKeyword
        | SyntaxKind::VoidKeyword
        | SyntaxKind::UndefinedKeyword
        | SyntaxKind::NeverKeyword
        | SyntaxKind::LiteralType => true,
        SyntaxKind::ArrayType => is_thisless_type(ast, node.element_type(ast)),
        SyntaxKind::TypeReference => node
            .type_arguments(ast)
            .iter()
            .all(|n| is_thisless_type(ast, n)),
        _ => false,
    }
}

// A function-like declaration is considered free of `this` references if it has a return type
// annotation that is free of this references and if each parameter is thisless and if
// each type parameter (if present) is thisless.
// Go: checker/checker.go:21285 isThislessFunctionLikeDeclaration
pub fn is_thisless_function_like_declaration(ast: &Ast, node: Node) -> bool {
    let return_type = node.type_(ast);
    (is_constructor_declaration(ast, node)
        || return_type.is_some() && is_thisless_type(ast, return_type))
        && node
            .parameters(ast)
            .iter()
            .all(|n| is_thisless_variable_like_declaration(ast, n))
        && node
            .type_parameters(ast)
            .iter()
            .all(|n| is_thisless_type_parameter(ast, n))
}

// A type parameter is thisless if its constraint is thisless, or if it has no constraint. */
// Go: checker/checker.go:21293 isThislessTypeParameter
pub fn is_thisless_type_parameter(ast: &Ast, node: Node) -> bool {
    let constraint = node.constraint(ast);
    constraint.is_nil() || is_thisless_type(ast, constraint)
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:24232 getDeclaredTypeOfSymbol
    pub fn get_declared_type_of_symbol(&mut self, symbol: SymbolId) -> TypeId {
        let mut result = self.try_get_declared_type_of_symbol(symbol);
        if result.is_nil() {
            result = self.error_type;
        }
        result
    }

    // Go: checker/checker.go:24240 tryGetDeclaredTypeOfSymbol
    pub fn try_get_declared_type_of_symbol(&mut self, symbol: SymbolId) -> TypeId {
        if symbol.is_nil() {
            // Go reads `symbol.Flags` of a nil symbol: `getTypeOfNode` on a
            // type parameter that the binder skips (a JSDoc `@template` in
            // a TS file) passes nil here.
            // Go loads `symbol.Flags` (offset 0): addr=0x0 (checker.go:24242).
            crate::core::go_nil_dereference_at(0x0);
        }
        let flags = self.sym(symbol).flags;
        if flags.intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE) {
            return self.get_declared_type_of_class_or_interface(symbol);
        } else if flags.intersects(SymbolFlags::TYPE_PARAMETER) {
            return self.get_declared_type_of_type_parameter(symbol);
        } else if flags.intersects(SymbolFlags::TYPE_ALIAS) {
            return self.get_declared_type_of_type_alias(symbol);
        } else if flags.intersects(SymbolFlags::ENUM) {
            return self.get_declared_type_of_enum(symbol);
        } else if flags.intersects(SymbolFlags::ENUM_MEMBER) {
            return self.get_declared_type_of_enum_member(symbol);
        } else if flags.intersects(SymbolFlags::ALIAS) {
            return self.get_declared_type_of_alias(symbol);
        }
        TypeId::NIL
    }
}

// Go: checker/checker.go:24258 getTypeReferenceName
pub fn get_type_reference_name(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::TypeReference => {
            return node.type_name(ast);
        }
        SyntaxKind::ExpressionWithTypeArguments => {
            // We only support expressions that are simple qualified names. For other
            // expressions this produces nil
            let expr = node.expression(ast);
            if is_entity_name_expression(ast, expr) {
                return expr;
            }
        }
        _ => {}
    }
    Node::NIL
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:24273 getAliasForTypeNode
    pub fn get_alias_for_type_node(&mut self, node: Node) -> Option<Rc<TypeAlias>> {
        let symbol = self.get_alias_symbol_for_type_node(node);
        if symbol.is_some() {
            let type_arguments = self.get_type_arguments_for_alias_symbol(symbol);
            return Some(Rc::new(TypeAlias {
                symbol,
                type_arguments,
            }));
        }
        None
    }

    // Go: checker/checker.go:24281 getAliasSymbolForTypeNode
    pub fn get_alias_symbol_for_type_node(&mut self, node: Node) -> SymbolId {
        let mut host = node.parent(self.ast);
        while is_parenthesized_type_node(self.ast, host)
            || is_type_operator_node(self.ast, host)
                && host.operator(self.ast) == SyntaxKind::ReadonlyKeyword
        {
            host = host.parent(self.ast);
        }
        if is_type_alias(self.ast, host) {
            return self.get_symbol_of_declaration(host);
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:24292 getTypeArgumentsForAliasSymbol
    pub fn get_type_arguments_for_alias_symbol(&mut self, symbol: SymbolId) -> Vec<TypeId> {
        if symbol.is_some() {
            return self.get_local_type_parameters_of_class_or_interface_or_type_alias(symbol);
        }
        Vec::new()
    }

    // Go: checker/checker.go:24299 getOuterTypeParametersOfClassOrInterface
    pub fn get_outer_type_parameters_of_class_or_interface(
        &mut self,
        symbol: SymbolId,
    ) -> Vec<TypeId> {
        let declaration = self.get_class_or_interface_like_declaration(symbol);
        debug_assert!(
            declaration.is_some(),
            "Class was missing valueDeclaration -OR- non-class had no interface declarations"
        );
        self.get_outer_type_parameters(declaration, false /*includeThisTypes*/)
    }

    // Go: checker/checker.go:24306 getClassOrInterfaceLikeDeclaration
    // Returns the declaration used to obtain a class, interface, or function symbol's outer type parameters.
    pub fn get_class_or_interface_like_declaration(&self, symbol: SymbolId) -> Node {
        if self
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::CLASS | SymbolFlags::FUNCTION)
        {
            return self.sym(symbol).value_declaration;
        }
        self.sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|&d| {
                if is_interface_declaration(self.ast, d) {
                    return true;
                }
                if !is_variable_declaration(self.ast, d) {
                    return false;
                }
                let initializer = d.initializer(self.ast);
                initializer.is_some()
                    && is_function_expression_or_arrow_function(self.ast, initializer)
            })
            .unwrap_or_default()
    }

    // Go: checker/checker.go:24322 canGetTypeParametersOfClassOrInterface
    pub fn can_get_type_parameters_of_class_or_interface(&self, symbol: SymbolId) -> bool {
        self.get_class_or_interface_like_declaration(symbol)
            .is_some()
    }

    // Return the outer type parameters of a node or undefined if the node has no outer type parameters.
    // Go: checker/checker.go:24327 getOuterTypeParameters
    pub fn get_outer_type_parameters(
        &mut self,
        node: Node,
        include_this_types: bool,
    ) -> Vec<TypeId> {
        let mut node = node;
        loop {
            node = node.parent(self.ast);
            if node.is_nil() {
                return Vec::new();
            }
            let kind = node.kind(self.ast);
            match kind {
                SyntaxKind::ClassDeclaration
                | SyntaxKind::ClassExpression
                | SyntaxKind::InterfaceDeclaration
                | SyntaxKind::CallSignature
                | SyntaxKind::ConstructSignature
                | SyntaxKind::MethodSignature
                | SyntaxKind::FunctionType
                | SyntaxKind::ConstructorType
                | SyntaxKind::FunctionDeclaration
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::TypeAliasDeclaration
                | SyntaxKind::MappedType
                | SyntaxKind::ConditionalType => {
                    let mut outer_type_parameters =
                        self.get_outer_type_parameters(node, include_this_types);
                    if (kind == SyntaxKind::FunctionExpression
                        || kind == SyntaxKind::ArrowFunction
                        || is_object_literal_method(self.ast, node))
                        && self.is_context_sensitive(node)
                    {
                        let symbol = self.get_symbol_of_declaration(node);
                        let type_of_symbol = self.get_type_of_symbol(symbol);
                        let signature = self
                            .get_signatures_of_type(type_of_symbol, SignatureKind::CALL)
                            .first()
                            .copied()
                            .unwrap_or_default();
                        if signature.is_some() && self.sig(signature).type_parameters.len() != 0 {
                            outer_type_parameters
                                .extend(self.sig(signature).type_parameters.iter().copied());
                            return outer_type_parameters;
                        }
                    }
                    if kind == SyntaxKind::MappedType {
                        let symbol = self.get_symbol_of_declaration(node.type_parameter(self.ast));
                        let tp = self.get_declared_type_of_type_parameter(symbol);
                        outer_type_parameters.push(tp);
                        return outer_type_parameters;
                    }
                    if kind == SyntaxKind::ConditionalType {
                        let infer_type_parameters = self.get_infer_type_parameters(node);
                        outer_type_parameters.extend(infer_type_parameters);
                        return outer_type_parameters;
                    }
                    let mut outer_and_own_type_parameters = self.append_type_parameters(
                        outer_type_parameters,
                        node.type_parameters(self.ast),
                    );
                    let mut this_type = TypeId::NIL;
                    if include_this_types
                        && (kind == SyntaxKind::ClassDeclaration
                            || kind == SyntaxKind::ClassExpression
                            || kind == SyntaxKind::InterfaceDeclaration)
                    {
                        let symbol = self.get_symbol_of_declaration(node);
                        let declared = self.get_declared_type_of_class_or_interface(symbol);
                        this_type = self.ty(declared).as_interface_type().this_type;
                    }
                    if this_type.is_some() {
                        outer_and_own_type_parameters.push(this_type);
                        return outer_and_own_type_parameters;
                    }
                    return outer_and_own_type_parameters;
                }
                _ => {}
            }
        }
    }

    // Go: checker/checker.go:24365 getInferTypeParameters
    pub fn get_infer_type_parameters(&mut self, node: Node) -> Vec<TypeId> {
        let mut result = Vec::new();
        // PORT: Go ranges over the locals map (random order). We use the
        // symbol table insertion order; the sort below gives Go's order.
        for symbol in self.symbols.values(node.locals(self.ast)) {
            if self
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::TYPE_PARAMETER)
            {
                let t = self.get_declared_type_of_symbol(symbol);
                result.push(t);
            }
        }
        // ts#64621, Go N' checker.go:24334: a stable order for the type mapper.
        crate::gostd::slices::stable_sort_by(&mut result, |a, b| {
            self.compare_types(*a, *b).cmp(&0)
        });
        result
    }

    // The local type parameters are the combined set of type parameters from all declarations of the class,
    // interface, or type alias.
    // Go: checker/checker.go:24378 getLocalTypeParametersOfClassOrInterfaceOrTypeAlias
    pub fn get_local_type_parameters_of_class_or_interface_or_type_alias(
        &mut self,
        symbol: SymbolId,
    ) -> Vec<TypeId> {
        self.append_local_type_parameters_of_class_or_interface_or_type_alias(Vec::new(), symbol)
    }

    // Go: checker/checker.go:24382 appendLocalTypeParametersOfClassOrInterfaceOrTypeAlias
    pub fn append_local_type_parameters_of_class_or_interface_or_type_alias(
        &mut self,
        types: Vec<TypeId>,
        symbol: SymbolId,
    ) -> Vec<TypeId> {
        let mut types = types;
        for &node in self.sym(symbol).declarations.clone().iter() {
            if node_kind_is(
                self.ast,
                node,
                &[
                    SyntaxKind::InterfaceDeclaration,
                    SyntaxKind::ClassDeclaration,
                    SyntaxKind::ClassExpression,
                ],
            ) || is_type_alias(self.ast, node)
            {
                types = self.append_type_parameters(types, node.type_parameters(self.ast));
            }
        }
        types
    }

    // Appends the type parameters given by a list of declarations to a set of type parameters and returns the resulting set.
    // The function allocates a new array if the input type parameter set is undefined, but otherwise it modifies the set
    // in-place and returns the same array.
    // Go: checker/checker.go:24394 appendTypeParameters
    pub fn append_type_parameters(
        &mut self,
        type_parameters: Vec<TypeId>,
        declarations: NodeSlice,
    ) -> Vec<TypeId> {
        let mut type_parameters = type_parameters;
        for declaration in declarations {
            let symbol = self.get_symbol_of_declaration(declaration);
            let tp = self.get_declared_type_of_type_parameter(symbol);
            // Go: core.AppendIfUnique
            if !type_parameters.contains(&tp) {
                type_parameters.push(tp);
            }
        }
        type_parameters
    }

    // Go: checker/checker.go:24401 getDeclaredTypeOfTypeParameter
    pub fn get_declared_type_of_type_parameter(&mut self, symbol: SymbolId) -> TypeId {
        // One link lookup on the cached hit. The miss returns the type it
        // just stored, as Go returns links.declaredType.
        let cached = self.declared_type_links.get(symbol).declared_type;
        if cached.is_some() {
            return cached;
        }
        let t = self.new_type_parameter(symbol);
        self.declared_type_links.get(symbol).declared_type = t;
        t
    }

    // Go: checker/checker.go:24409 getDeclaredTypeOfTypeAlias
    pub fn get_declared_type_of_type_alias(&mut self, symbol: SymbolId) -> TypeId {
        if self.type_alias_links.get(symbol).declared_type.is_nil() {
            // Note that we use the links object as the target here because the symbol object is used as the unique
            // identity for resolution of the 'type' property in SymbolLinks.
            if !self.push_type_resolution(
                TypeSystemEntity::Symbol(symbol),
                TypeSystemPropertyName::DECLARED_TYPE,
            ) {
                return self.error_type;
            }
            let declaration = self
                .sym(symbol)
                .declarations
                .iter()
                .copied()
                .find(|&d| is_type_alias_declaration(self.ast, d))
                .unwrap_or_default();
            let type_node = declaration.type_(self.ast);
            let mut t = self.get_type_from_type_node(type_node);
            if self.pop_type_resolution() {
                let type_parameters =
                    self.get_local_type_parameters_of_class_or_interface_or_type_alias(symbol);
                if type_parameters.len() != 0 {
                    // Initialize the instantiation cache for generic type aliases. The declared type corresponds to
                    // an instantiation of the type alias with the type parameters supplied as type arguments.
                    let key = get_type_list_key(&type_parameters);
                    let links = self.type_alias_links.get(symbol);
                    links.type_parameters = type_parameters;
                    let mut instantiations = InstantiationMap::default();
                    instantiations.insert(key, t);
                    links.instantiations = Some(instantiations);
                }
                if t == self.intrinsic_marker_type
                    && self.sym(symbol).name == Name::BUILTIN_ITERATOR_RETURN
                {
                    t = self.get_builtin_iterator_return_type();
                }
            } else {
                let mut error_node = declaration.name(self.ast);
                if error_node.is_nil() {
                    error_node = declaration;
                }
                let symbol_string = self.symbol_to_string(symbol);
                self.error(
                    error_node,
                    diag::Type_alias_0_circularly_references_itself,
                    args![symbol_string],
                );
                t = self.error_type;
            }
            let links = self.type_alias_links.get(symbol);
            if links.declared_type.is_nil() {
                links.declared_type = t;
            }
        }
        self.type_alias_links.get(symbol).declared_type
    }

    // Go: checker/checker.go:24666 getDeclaredTypeOfAlias
    pub fn get_declared_type_of_alias(&mut self, symbol: SymbolId) -> TypeId {
        if self.declared_type_links.get(symbol).declared_type.is_nil() {
            let resolved = self.resolve_alias(symbol);
            let t = self.get_declared_type_of_symbol(resolved);
            self.declared_type_links.get(symbol).declared_type = t;
        }
        self.declared_type_links.get(symbol).declared_type
    }
}
