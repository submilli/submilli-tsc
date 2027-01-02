//! Widening of literal and object types, and implicit `any` reports.

use crate::prelude::*;

// Go: checker/checker.go:541 WideningContext
// PORT: Go `*WideningContext` links become `Rc<RefCell<WideningContext>>`;
// a nil parent is `None`.
#[derive(Clone, Default)]
pub struct WideningContext {
    /// Parent context
    // PORT: weak, so a parent and its `child_contexts` do not form an `Rc`
    // cycle that leaks (Go's GC frees them). A child is only used while its
    // parent is alive: the widening recursion holds the parent.
    pub parent: Option<std::rc::Weak<RefCell<WideningContext>>>,
    /// Name of property in parent
    pub property_name: String,
    /// Types of siblings
    pub siblings: Vec<TypeId>,
    /// Properties occurring in sibling object literals
    pub resolved_properties: Vec<SymbolId>,
    pub child_contexts: FxHashMap<String, Rc<RefCell<WideningContext>>>,
    pub widened_types: FxHashMap<TypeId, TypeId>,
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:18674 widenTypeForVariableLikeDeclaration
    pub fn widen_type_for_variable_like_declaration(
        &mut self,
        t: TypeId,
        declaration: Node,
        report_errors: bool,
    ) -> TypeId {
        let mut t = t;
        if t.is_some() {
            // This special case is required for backwards compatibility with libraries that merge a `symbol` property into `SymbolConstructor`.
            // See https://github.com/microsoft/typescript-go/issues/1212
            if self.ty(t).flags.intersects(TypeFlags::ES_SYMBOL)
                && self.is_global_symbol_constructor(declaration.parent(self.ast))
            {
                t = self.get_es_symbol_like_type_for_node(declaration);
            }

            if report_errors {
                self.report_errors_from_widening(declaration, t, WideningKind::NORMAL);
            }

            // always widen a 'unique symbol' type if the type was created for a different declaration.
            if self.ty(t).flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL)
                && (is_binding_element(self.ast, declaration)
                    || declaration.type_(self.ast).is_nil())
                && {
                    let declaration_symbol = self.get_symbol_of_declaration(declaration);
                    self.ty(t).symbol != declaration_symbol
                }
            {
                t = self.es_symbol_type;
            }
            return self.get_widened_type(t);
        }
        // Rest parameters default to type any[], other parameters default to type any
        if is_parameter_declaration(self.ast, declaration)
            && declaration.dot_dot_dot_token(self.ast).is_some()
        {
            t = self.any_array_type;
        } else {
            t = self.any_type;
        }
        // Report implicit any errors unless this is a private property within an ambient declaration
        if report_errors {
            if !declaration_belongs_to_private_ambient_member(self.ast, declaration) {
                self.report_implicit_any(declaration, t, WideningKind::NORMAL);
            }
        }
        t
    }

    // Go: checker/checker.go:18707 reportImplicitAny
    pub fn report_implicit_any(
        &mut self,
        declaration: Node,
        t: TypeId,
        widening_kind: WideningKind,
    ) {
        if is_in_json_file(self.ast, declaration) {
            // Only report implicit any errors/suggestions in TS files
            return;
        }
        let widened = self.get_widened_type(t);
        let type_as_string = self.type_to_string_exported(widened);
        let diagnostic: &'static crate::diagnostics::Message;
        match declaration.kind(self.ast) {
            SyntaxKind::BinaryExpression
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature => {
                diagnostic = if self.no_implicit_any {
                    diag::Member_0_implicitly_has_an_1_type
                } else {
                    diag::Member_0_implicitly_has_an_1_type_but_a_better_type_may_be_inferred_from_usage
                };
            }
            SyntaxKind::Parameter => {
                let param = declaration;
                if is_identifier(self.ast, param.name(self.ast)) {
                    let name = param.name(self.ast);
                    let original_keyword_kind = identifier_to_keyword_kind(self.ast, name);
                    let parent = declaration.parent(self.ast);
                    if (is_call_signature_declaration(self.ast, parent)
                        || is_method_signature_declaration(self.ast, parent)
                        || is_function_type_node(self.ast, parent))
                        && parent.parameters(self.ast).to_vec().contains(&declaration)
                        && (is_type_node_kind(original_keyword_kind)
                            || self
                                .resolve_name(
                                    declaration,
                                    name.text(self.ast),
                                    SymbolFlags::TYPE,
                                    None,  /*nameNotFoundMessage*/
                                    true,  /*isUse*/
                                    false, /*excludeGlobals*/
                                )
                                .is_some())
                    {
                        let index = parent
                            .parameters(self.ast)
                            .to_vec()
                            .iter()
                            .position(|&p| p == declaration)
                            .map_or(-1, |i| i as i32);
                        let new_name = format!("arg{index}");
                        let type_name = declaration_name_to_string(self.ast, param.name(self.ast))
                            + if param.dot_dot_dot_token(self.ast).is_some() {
                                "[]"
                            } else {
                                ""
                            };
                        let no_implicit_any = self.no_implicit_any;
                        self.error_or_suggestion(
                            no_implicit_any,
                            declaration,
                            diag::Parameter_has_a_name_but_no_type_Did_you_mean_0_Colon_1,
                            args![new_name, type_name],
                        );
                        return;
                    }
                }
                if param.dot_dot_dot_token(self.ast).is_some() {
                    if self.no_implicit_any {
                        diagnostic = diag::Rest_parameter_0_implicitly_has_an_any_type;
                    } else {
                        diagnostic =
                            diag::Rest_parameter_0_implicitly_has_an_any_type_but_a_better_type_may_be_inferred_from_usage;
                    }
                } else if self.no_implicit_any {
                    diagnostic = diag::Parameter_0_implicitly_has_an_1_type;
                } else {
                    diagnostic = diag::Parameter_0_implicitly_has_an_1_type_but_a_better_type_may_be_inferred_from_usage;
                }
            }
            SyntaxKind::BindingElement => {
                diagnostic = diag::Binding_element_0_implicitly_has_an_1_type;
                if !self.no_implicit_any {
                    // Don't issue a suggestion for binding elements since the codefix doesn't yet support them.
                    return;
                }
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction => {
                if self.no_implicit_any && declaration.name(self.ast).is_nil() {
                    if widening_kind == WideningKind::GENERATOR_YIELD {
                        self.error(
                            declaration,
                            diag::Generator_implicitly_has_yield_type_0_Consider_supplying_a_return_type_annotation,
                            args![type_as_string],
                        );
                    } else {
                        self.error(
                            declaration,
                            diag::Function_expression_which_lacks_return_type_annotation_implicitly_has_an_0_return_type,
                            args![type_as_string],
                        );
                    }
                    return;
                }
                if !self.no_implicit_any {
                    diagnostic = diag::X_0_implicitly_has_an_1_return_type_but_a_better_type_may_be_inferred_from_usage;
                } else if widening_kind == WideningKind::GENERATOR_YIELD {
                    diagnostic =
                        diag::X_0_which_lacks_return_type_annotation_implicitly_has_an_1_yield_type;
                } else {
                    diagnostic = diag::X_0_which_lacks_return_type_annotation_implicitly_has_an_1_return_type;
                }
            }
            SyntaxKind::MappedType => {
                if self.no_implicit_any {
                    self.error(
                        declaration,
                        diag::Mapped_object_type_implicitly_has_an_any_template_type,
                        args![],
                    );
                }
                return;
            }
            _ => {
                if self.no_implicit_any {
                    diagnostic = diag::Variable_0_implicitly_has_an_1_type;
                } else {
                    diagnostic = diag::Variable_0_implicitly_has_an_1_type_but_a_better_type_may_be_inferred_from_usage;
                }
            }
        }
        let no_implicit_any = self.no_implicit_any;
        let name_string =
            declaration_name_to_string(self.ast, get_name_of_declaration(self.ast, declaration));
        self.error_or_suggestion(
            no_implicit_any,
            declaration,
            diagnostic,
            args![name_string, type_as_string],
        );
    }

    // Go: checker/checker.go:18791 getWidenedType
    pub fn get_widened_type(&mut self, t: TypeId) -> TypeId {
        self.get_widened_type_with_context(t, None /*context*/)
    }

    // Go: checker/checker.go:18795 getWidenedTypeWithContext
    // PORT: Go `*WideningContext` is `Option<Rc<RefCell<WideningContext>>>`
    // (nil is `None`).
    pub fn get_widened_type_with_context(
        &mut self,
        t: TypeId,
        context: Option<Rc<RefCell<WideningContext>>>,
    ) -> TypeId {
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return self.error_type;
        }
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::REQUIRES_WIDENING)
        {
            let key = CachedTypeKey {
                kind: CachedTypeKind::WIDENED,
                type_id: t,
            };
            if context.is_none() {
                if let Some(&cached) = self.cached_types.get(&key) {
                    if cached.is_some() {
                        return cached;
                    }
                }
            }
            let mut result = TypeId::NIL;
            let flags = self.ty(t).flags;
            if flags.intersects(TypeFlags::ANY | TypeFlags::NULLABLE) {
                result = self.any_type;
            } else if self.is_object_literal_type(t) {
                result = self.get_widened_type_of_object_literal(t, context.clone());
            } else if flags.intersects(TypeFlags::UNION) {
                let types = self.ty(t).types_list();
                let union_context = match &context {
                    Some(ctx) => ctx.clone(),
                    None => Rc::new(RefCell::new(WideningContext {
                        siblings: types.to_vec(),
                        ..Default::default()
                    })),
                };
                let mut widened_types: Vec<TypeId> = Vec::with_capacity(types.len());
                for &member in &types {
                    if self.ty(member).flags.intersects(TypeFlags::NULLABLE) {
                        widened_types.push(member);
                    } else {
                        widened_types.push(
                            self.get_widened_type_with_context(member, Some(union_context.clone())),
                        );
                    }
                }
                // Widening an empty object literal transitions from a highly restrictive type to
                // a highly inclusive one. For that reason we perform subtype reduction here if the
                // union includes empty object types (e.g. reducing {} | string to just {}).
                let mut some_empty = false;
                for &w in &widened_types {
                    if self.is_empty_object_type(w) {
                        some_empty = true;
                        break;
                    }
                }
                let reduction = if some_empty {
                    UnionReduction::SUBTYPE
                } else {
                    UnionReduction::LITERAL
                };
                result = self.get_union_type_ex(&widened_types, reduction, None, TypeId::NIL);
            } else if flags.intersects(TypeFlags::INTERSECTION) {
                let types = self.ty(t).types_list();
                let mut widened_types: Vec<TypeId> = Vec::with_capacity(types.len());
                for member in types {
                    widened_types.push(self.get_widened_type(member));
                }
                result = self.get_intersection_type(&widened_types);
            } else if self.is_array_or_tuple_type(t) {
                let target = self.ty(t).target();
                let type_arguments = self.get_type_arguments(t);
                let mut widened_arguments: Vec<TypeId> = Vec::with_capacity(type_arguments.len());
                for arg in type_arguments {
                    widened_arguments.push(self.get_widened_type(arg));
                }
                result = self.create_type_reference(target, &widened_arguments);
            }
            if result.is_some() && context.is_none() {
                self.cached_types.insert(key, result);
            }
            return if result.is_some() { result } else { t };
        }
        t
    }

    // Go: checker/checker.go:18836 getWidenedTypeOfObjectLiteral
    pub fn get_widened_type_of_object_literal(
        &mut self,
        t: TypeId,
        context: Option<Rc<RefCell<WideningContext>>>,
    ) -> TypeId {
        if let Some(ctx) = &context {
            if let Some(&cached) = ctx.borrow().widened_types.get(&t) {
                if cached.is_some() {
                    return cached;
                }
            }
        }
        let members = self.symbols.new_table();
        for prop in self.get_properties_of_object_type(t) {
            let widened = self.get_widened_property(prop, context.clone());
            let name = self.sym(prop).name.clone();
            self.symbols.set(members, &name, widened);
        }
        if let Some(ctx) = &context {
            for prop in self.get_properties_of_context(ctx) {
                let name = self.sym(prop).name.clone();
                if self.symbols.get(members, &name).is_nil() {
                    let undefined_property = self.get_undefined_property(prop);
                    self.symbols.set(members, &name, undefined_property);
                }
            }
        }
        let symbol = self.ty(t).symbol;
        let infos = self.get_index_infos_of_type(t);
        let mut widened_infos: Vec<IndexInfoId> = Vec::with_capacity(infos.len());
        for info in infos {
            let (key_type, value_type, is_readonly, declaration, components) = {
                let i = self.index_info(info);
                (
                    i.key_type,
                    i.value_type,
                    i.is_readonly,
                    i.declaration,
                    i.components.clone(),
                )
            };
            let widened_value_type = self.get_widened_type(value_type);
            widened_infos.push(self.new_index_info(
                key_type,
                widened_value_type,
                is_readonly,
                declaration,
                &components,
            ));
        }
        let result = self.new_anonymous_type(symbol, members, &[], &[], &widened_infos);
        let retained = self.ty(t).object_flags & ObjectFlags::NON_INFERRABLE_TYPE;
        self.ty_mut(result).object_flags |= retained;
        // Only cache in child contexts since the root context never widens a particular object literal type more than once
        if let Some(ctx) = &context {
            if ctx.borrow().parent.is_some() {
                ctx.borrow_mut().widened_types.insert(t, result);
            }
        }
        result
    }

    // Go: checker/checker.go:18868 getWidenedProperty
    pub fn get_widened_property(
        &mut self,
        prop: SymbolId,
        context: Option<Rc<RefCell<WideningContext>>>,
    ) -> SymbolId {
        if !self.sym(prop).flags.intersects(SymbolFlags::PROPERTY) {
            // Since get accessors already widen their return value there is no need to
            // widen accessor based properties here.
            return prop;
        }
        let original = self.get_type_of_symbol(prop);
        let mut prop_context: Option<Rc<RefCell<WideningContext>>> = None;
        if let Some(ctx) = &context {
            let name = self.sym(prop).name.clone();
            prop_context = Some(WideningContext::get_child_context(
                ctx,
                self.ast.names.text(&name),
            ));
        }
        let widened = self.get_widened_type_with_context(original, prop_context);
        if widened == original {
            return prop;
        }
        self.create_symbol_with_type(prop, widened)
    }
}

impl WideningContext {
    // Go: checker/checker.go:18886 WideningContext.getChildContext
    // PORT: the child keeps a `Weak` to its parent, so this takes the
    // parent's `Rc` instead of `&self`. Call as
    // `WideningContext::get_child_context(&ctx, name)`.
    pub fn get_child_context(
        this: &Rc<RefCell<WideningContext>>,
        property_name: &str,
    ) -> Rc<RefCell<WideningContext>> {
        if let Some(cached) = this.borrow().child_contexts.get(property_name) {
            return cached.clone();
        }
        let result = Rc::new(RefCell::new(WideningContext {
            parent: Some(Rc::downgrade(this)),
            property_name: property_name.to_string(),
            ..Default::default()
        }));
        this.borrow_mut()
            .child_contexts
            .insert(property_name.to_string(), result.clone());
        result
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:18898 getPropertiesOfContext
    // PORT: Go tests `resolvedProperties == nil`. The Rust field is a `Vec`,
    // so an empty result is computed again on the next call. The inputs are
    // cached, so the result is the same.
    pub fn get_properties_of_context(
        &mut self,
        context: &Rc<RefCell<WideningContext>>,
    ) -> Vec<SymbolId> {
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return Vec::new();
        }
        if context.borrow().resolved_properties.is_empty() {
            let mut names: IndexMap<String, SymbolId> = IndexMap::new();
            for t in self.get_siblings_of_context(context) {
                if self.is_object_literal_type(t)
                    && !self
                        .ty(t)
                        .object_flags
                        .intersects(ObjectFlags::CONTAINS_SPREAD)
                {
                    for prop in self.get_properties_of_type(t) {
                        let name = self.ast.names.text(&self.sym(prop).name).to_string();
                        names.insert(name, prop);
                    }
                }
            }
            context.borrow_mut().resolved_properties = names.values().copied().collect();
        }
        let properties = context.borrow().resolved_properties.clone();
        // PORT: the copy is work of the program's (D-2112).
        self.spend(properties.len());
        properties
    }

    // Go: checker/checker.go:18913 getSiblingsOfContext
    // PORT: Go tests `siblings == nil`. The Rust field is a `Vec`, so an
    // empty result is computed again on the next call. The inputs are
    // cached, so the result is the same.
    pub fn get_siblings_of_context(
        &mut self,
        context: &Rc<RefCell<WideningContext>>,
    ) -> Vec<TypeId> {
        if context.borrow().siblings.is_empty() {
            let mut siblings: Vec<TypeId> = Vec::new();
            let (parent, property_name) = {
                let ctx = context.borrow();
                (
                    ctx.parent
                        .as_ref()
                        .and_then(std::rc::Weak::upgrade)
                        .expect("child widening context has a live parent"),
                    ctx.property_name.clone(),
                )
            };
            for t in self.get_siblings_of_context(&parent) {
                if self.is_object_literal_type(t) {
                    let prop =
                        self.get_property_of_object_type(t, &self.ast.names.intern(&property_name));
                    if prop.is_some() {
                        let prop_type = self.get_type_of_symbol(prop);
                        siblings.extend(self.ty(prop_type).distributed());
                    }
                }
            }
            context.borrow_mut().siblings = siblings;
        }
        let siblings = context.borrow().siblings.clone();
        // PORT: the copy is work of the program's (D-2112).
        self.spend(siblings.len());
        siblings
    }

    // Go: checker/checker.go:18929 getUndefinedProperty
    pub fn get_undefined_property(&mut self, prop: SymbolId) -> SymbolId {
        if let Some(&cached) = self.undefined_properties.get(&prop) {
            if cached.is_some() {
                return cached;
            }
        }
        let undefined_or_missing_type = self.undefined_or_missing_type;
        let result = self.create_symbol_with_type(prop, undefined_or_missing_type);
        self.sym_mut(result).flags |= SymbolFlags::OPTIONAL;
        self.undefined_properties.insert(prop, result);
        result
    }
    // Go: checker/checker.go:20888 reportErrorsFromWidening
    pub fn report_errors_from_widening(
        &mut self,
        declaration: Node,
        t: TypeId,
        widening_kind: WideningKind,
    ) {
        if self.no_implicit_any
            && self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::CONTAINS_WIDENING_TYPE)
        {
            if widening_kind == WideningKind::NORMAL
                || is_function_like_declaration(self.ast, declaration)
                    && self.should_report_errors_from_widening_with_contextual_signature(
                        declaration,
                        widening_kind,
                    )
            {
                // Report implicit any error within type if possible, otherwise report error on declaration
                if !self.report_widening_errors_in_type(t) {
                    self.report_implicit_any(declaration, t, widening_kind);
                }
            }
        }
    }

    // Go: checker/checker.go:20899 shouldReportErrorsFromWideningWithContextualSignature
    pub fn should_report_errors_from_widening_with_contextual_signature(
        &mut self,
        declaration: Node,
        widening_kind: WideningKind,
    ) -> bool {
        let signature = self.get_contextual_signature_for_function_like_declaration(declaration);
        if signature.is_nil() {
            return true;
        }
        let mut return_type = self.get_return_type_of_signature(signature);
        let flags = get_function_flags(self.ast, declaration);
        if widening_kind == WideningKind::FUNCTION_RETURN {
            if flags.intersects(FunctionFlags::GENERATOR) {
                let iteration_type = self.get_iteration_type_of_generator_function_return_type(
                    IterationTypeKind::RETURN,
                    return_type,
                    flags.intersects(FunctionFlags::ASYNC),
                );
                if iteration_type.is_some() {
                    return_type = iteration_type;
                }
            } else if flags.intersects(FunctionFlags::ASYNC) {
                let awaited_type = self.get_awaited_type_no_alias(return_type);
                if awaited_type.is_some() {
                    return_type = awaited_type;
                }
            }
            return self.is_generic_type(return_type);
        } else if widening_kind == WideningKind::GENERATOR_YIELD {
            let yield_type = self.get_iteration_type_of_generator_function_return_type(
                IterationTypeKind::YIELD,
                return_type,
                flags.intersects(FunctionFlags::ASYNC),
            );
            return yield_type.is_some() && self.is_generic_type(yield_type);
        } else if widening_kind == WideningKind::GENERATOR_NEXT {
            let next_type = self.get_iteration_type_of_generator_function_return_type(
                IterationTypeKind::NEXT,
                return_type,
                flags.intersects(FunctionFlags::ASYNC),
            );
            return next_type.is_some() && self.is_generic_type(next_type);
        }
        false
    }

    // Reports implicit any errors that occur as a result of widening 'null' and 'undefined'
    // to 'any'. A call to reportWideningErrorsInType is normally accompanied by a call to
    // getWidenedType. But in some cases getWidenedType is called without reporting errors
    // (type argument inference is an example).
    //
    // The return value indicates whether an error was in fact reported. The particular circumstances
    // are on a best effort basis. Currently, if the null or undefined that causes widening is inside
    // an object literal property (arbitrarily deeply), this function reports an error. If no error is
    // reported, reportImplicitAnyError is a suitable fallback to report a general error.
    // Go: checker/checker.go:20933 reportWideningErrorsInType
    pub fn report_widening_errors_in_type(&mut self, t: TypeId) -> bool {
        let mut error_reported = false;
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::CONTAINS_WIDENING_TYPE)
        {
            if self.ty(t).flags.intersects(TypeFlags::UNION) {
                let types = self.ty(t).types_list();
                if types.iter().any(|&s| self.is_empty_object_type(s)) {
                    error_reported = true;
                } else {
                    for s in types {
                        error_reported = error_reported || self.report_widening_errors_in_type(s);
                    }
                }
            } else if self.is_array_or_tuple_type(t) {
                for s in self.get_type_arguments(t) {
                    error_reported = error_reported || self.report_widening_errors_in_type(s);
                }
            } else if self.is_object_literal_type(t) {
                for p in self.get_properties_of_object_type(t) {
                    let s = self.get_type_of_symbol(p);
                    if self
                        .ty(s)
                        .object_flags
                        .intersects(ObjectFlags::CONTAINS_WIDENING_TYPE)
                    {
                        error_reported = self.report_widening_errors_in_type(s);
                        if !error_reported {
                            // we need to account for property types coming from object literal type normalization in unions
                            let t_value_declaration = self.sym(self.ty(t).symbol).value_declaration;
                            let value_declaration = self
                                .sym(p)
                                .declarations
                                .iter()
                                .copied()
                                .find(|&d| {
                                    let value_declaration =
                                        self.sym(d.symbol(self.ast)).value_declaration;
                                    value_declaration.is_some()
                                        && value_declaration.parent(self.ast) == t_value_declaration
                                })
                                .unwrap_or(Node::NIL);
                            if value_declaration.is_some() {
                                let prop_string = self.symbol_to_string(p);
                                let widened_type = self.get_widened_type(s);
                                let type_string = self.type_to_string(widened_type);
                                self.error(
                                    value_declaration,
                                    diag::Object_literal_s_property_0_implicitly_has_an_1_type,
                                    args![prop_string, type_string],
                                );
                                error_reported = true;
                            }
                        }
                    }
                }
            }
        }
        error_reported
    }

    // Go: checker/checker.go:28784 getRegularTypeOfObjectLiteral
    pub fn get_regular_type_of_object_literal(&mut self, t: TypeId) -> TypeId {
        if !(self.is_object_literal_type(t)
            && self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::FRESH_LITERAL))
        {
            return t;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::REGULAR_OBJECT_LITERAL,
            type_id: t,
        };
        if let Some(&cached) = self.cached_types.get(&key) {
            if cached.is_some() {
                return cached;
            }
        }
        self.resolve_structured_type_members(t);
        let members = self.transform_type_of_members(t, &mut |c: &mut Checker, pt: TypeId| {
            c.get_regular_type_of_object_literal(pt)
        });
        // PORT: Go `resolved` is the StructuredType embedded in `t`, so
        // `resolved.flags`/`resolved.objectFlags` are `t`'s flags.
        let symbol = self.ty(t).symbol;
        let (call_signatures, construct_signatures, index_infos) = {
            let resolved = self.ty(t).as_structured_type();
            (
                resolved.call_signatures().to_vec(),
                resolved.construct_signatures().to_vec(),
                resolved.index_infos_list(),
            )
        };
        let regular = self.new_anonymous_type(
            symbol,
            members,
            &call_signatures,
            &construct_signatures,
            &index_infos,
        );
        let resolved_flags = self.ty(t).flags;
        let resolved_object_flags = self.ty(t).object_flags;
        self.ty_mut(regular).flags = resolved_flags;
        self.ty_mut(regular).object_flags |=
            resolved_object_flags.without(ObjectFlags::FRESH_LITERAL);
        self.cached_types.insert(key, regular);
        regular
    }

    // Go: checker/checker.go:28801 transformTypeOfMembers
    pub fn transform_type_of_members(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> TypeId,
    ) -> SymbolTable {
        let members = self.symbols.new_table();
        for property in self.get_properties_of_object_type(t) {
            let mut property = property;
            let original = self.get_type_of_symbol(property);
            let updated = f(self, original);
            if updated != original {
                property = self.create_symbol_with_type(property, updated);
            }
            let name = self.sym(property).name.clone();
            self.symbols.set(members, &name, property);
        }
        members
    }
}
