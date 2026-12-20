//! Function declarations: overload agreement, implementation compatibility,
//! return paths, and collisions with reserved names.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:3457 checkFunctionDeclaration
    pub fn check_function_declaration(&mut self, node: Node) {
        self.check_function_or_method_declaration(node);
        self.check_grammar_for_generator(node);
        self.check_collisions_for_declaration_name(node, node.name(self.ast));
    }

    // Go: checker/checker.go:3463 checkFunctionOrMethodDeclaration
    pub fn check_function_or_method_declaration(&mut self, node: Node) {
        self.check_signature_declaration(node);
        let function_flags = get_function_flags(self.ast, node);
        // Do not use hasDynamicName here, because that returns false for well known symbols.
        // We want to perform checkComputedPropertyName for all computed properties, including
        // well known symbols.
        if node.name(self.ast).is_some() && is_computed_property_name(self.ast, node.name(self.ast))
        {
            // This check will account for methods in class/interface declarations,
            // as well as accessors in classes/object literals
            self.check_computed_property_name(node.name(self.ast));
        }
        if self.has_bindable_name(node) {
            // first we want to check the local symbol that contain this declaration
            // - if node.localSymbol !== undefined - this is current declaration is exported and localSymbol points to the local symbol
            // - if node.localSymbol === undefined - this node is non-exported so we can just pick the result of getSymbolOfNode
            let symbol = self.get_symbol_of_declaration(node);
            let local_symbol = symbol_or_else(node.local_symbol(self.ast), symbol);
            self.check_function_or_constructor_symbol(local_symbol);
            if self.sym(symbol).parent.is_some() {
                // run check on export symbol to check that modifiers agree across all exported declarations
                self.check_function_or_constructor_symbol(symbol);
            }
        }
        let body = node.body(self.ast);
        self.check_source_element(body);
        let return_type = self.get_return_type_from_annotation(node);
        self.check_all_code_paths_in_non_void_function_return_or_throw(node, return_type);
        if node.type_(self.ast).is_nil() {
            // Report an implicit any error if there is no body, no explicit return type, and node is not a private method
            // in an ambient context
            if node_is_missing(self.ast, body) && !is_private_within_ambient(self.ast, node) {
                let any_type = self.any_type;
                self.report_implicit_any(node, any_type, WideningKind::NORMAL);
            }
            if function_flags.intersects(FunctionFlags::GENERATOR)
                && node_is_present(self.ast, body)
            {
                // A generator with a body and no type annotation can still cause errors. It can error if the
                // yielded values have no common supertype, or it can give an implicit any error if it has no
                // yielded values. The only way to trigger these errors is to try checking its return type.
                let signature = self.get_signature_from_declaration(node);
                self.get_return_type_of_signature(signature);
            }
        }
    }

    // Go: checker/checker.go:3515 checkFunctionOrConstructorSymbol
    // (ts#64739: a set, so the check reads no links and gives no id)
    pub fn check_function_or_constructor_symbol(&mut self, symbol: SymbolId) {
        // Only check the symbol once
        if self.constructor_or_function_checked.insert(symbol) {
            self.check_function_or_constructor_symbol_worker(symbol);
        }
    }

    // Go: checker/checker.go:3522 checkFunctionOrConstructorSymbolWorker
    pub fn check_function_or_constructor_symbol_worker(&mut self, symbol: SymbolId) {
        let flags_to_check = ModifierFlags::EXPORT
            | ModifierFlags::AMBIENT
            | ModifierFlags::PRIVATE
            | ModifierFlags::PROTECTED
            | ModifierFlags::ABSTRACT;
        let mut some_node_flags = ModifierFlags::NONE;
        let mut all_node_flags = flags_to_check;
        let mut some_have_question_token = false;
        let mut all_have_question_token = true;
        let mut has_overloads = false;
        let mut body_declaration = Node::NIL;
        let mut last_seen_non_ambient_declaration = Node::NIL;
        let mut previous_declaration = Node::NIL;
        let declarations = self.sym(symbol).declarations.clone();
        let is_constructor = self.sym(symbol).flags.intersects(SymbolFlags::CONSTRUCTOR);
        let mut duplicate_function_declaration = false;
        let mut multiple_constructor_implementation = false;
        let mut has_non_ambient_class = false;
        let mut function_declarations: Vec<Node> = Vec::new();
        fn get_canonical_overload(ast: &Ast, overloads: &[Node], implementation: Node) -> Node {
            // Consider the canonical set of flags to be the flags of the bodyDeclaration or the first declaration
            // Error on all deviations from this canonical set of flags
            // The caveat is that if some overloads are defined in lib.d.ts, we don't want to
            // report the errors on those. To achieve this, we will say that the implementation is
            // the canonical signature only if it is in the same container as the first overload
            let implementation_shares_container_with_first_overload =
                implementation.is_some() && implementation.parent(ast) == overloads[0].parent(ast);
            if implementation_shares_container_with_first_overload {
                return implementation;
            }
            overloads[0]
        }
        let check_flag_agreement_between_overloads =
            |c: &mut Checker,
             overloads: &[Node],
             implementation: Node,
             flags_to_check: ModifierFlags,
             some_overload_flags: ModifierFlags,
             all_overload_flags: ModifierFlags| {
                // Error if some overloads have a flag that is not shared by all overloads. To find the
                // deviations, we XOR someOverloadFlags with allOverloadFlags
                let some_but_not_all_overload_flags =
                    ModifierFlags(some_overload_flags.0 ^ all_overload_flags.0);
                if !some_but_not_all_overload_flags.is_empty() {
                    let canonical_flags = c.get_effective_declaration_flags(
                        get_canonical_overload(self.ast, overloads, implementation),
                        flags_to_check,
                    );
                    // PORT: Go map iteration order is random; `IndexMap` keeps file
                    // insertion order. Diagnostics are sorted later.
                    let mut groups: IndexMap<Node, Vec<Node>> = IndexMap::new();
                    for &overload in overloads {
                        let source_file = get_source_file_of_node(self.ast, overload);
                        groups.entry(source_file).or_default().push(overload);
                    }
                    for (_, overloads_in_file) in groups {
                        let canonical_flags_for_file = c.get_effective_declaration_flags(
                            get_canonical_overload(self.ast, &overloads_in_file, implementation),
                            flags_to_check,
                        );
                        for &overload in &overloads_in_file {
                            let deviation = ModifierFlags(
                                c.get_effective_declaration_flags(overload, flags_to_check)
                                    .0
                                    ^ canonical_flags.0,
                            );
                            let deviation_in_file = ModifierFlags(
                                c.get_effective_declaration_flags(overload, flags_to_check)
                                    .0
                                    ^ canonical_flags_for_file.0,
                            );
                            if deviation_in_file.intersects(ModifierFlags::EXPORT) {
                                // Overloads in different files need not all have export modifiers. This is ok:
                                //   // lib.d.ts
                                //   declare function foo(s: number): string;
                                //   declare function foo(s: string): number;
                                //   export { foo };
                                //
                                //   // app.ts
                                //   declare module "lib" {
                                //     export function foo(s: boolean): boolean;
                                //   }
                                c.error(
                                    get_name_of_declaration(self.ast, overload),
                                    diag::Overload_signatures_must_all_be_exported_or_non_exported,
                                    args![],
                                );
                            } else if deviation_in_file.intersects(ModifierFlags::AMBIENT) {
                                // Though rare, a module augmentation (necessarily ambient) is allowed to add overloads
                                // to a non-ambient function in an implementation file.
                                c.error(
                                    get_name_of_declaration(self.ast, overload),
                                    diag::Overload_signatures_must_all_be_ambient_or_non_ambient,
                                    args![],
                                );
                            } else if deviation
                                .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
                            {
                                c.error(
                                node_or_else(get_name_of_declaration(self.ast, overload), overload),
                                diag::Overload_signatures_must_all_be_public_private_or_protected,
                                args![],
                            );
                            } else if deviation.intersects(ModifierFlags::ABSTRACT) {
                                c.error(
                                    get_name_of_declaration(self.ast, overload),
                                    diag::Overload_signatures_must_all_be_abstract_or_non_abstract,
                                    args![],
                                );
                            }
                        }
                    }
                }
            };
        let check_question_token_agreement_between_overloads =
            |c: &mut Checker,
             overloads: &[Node],
             implementation: Node,
             some_have_question_token: bool,
             all_have_question_token: bool| {
                if some_have_question_token != all_have_question_token {
                    let canonical_has_question_token = is_optional_declaration(
                        self.ast,
                        get_canonical_overload(self.ast, overloads, implementation),
                    );
                    for &o in overloads {
                        if is_optional_declaration(self.ast, o) != canonical_has_question_token {
                            c.error(
                                get_name_of_declaration(self.ast, o),
                                diag::Overload_signatures_must_all_be_optional_or_required,
                                args![],
                            );
                        }
                    }
                }
            };
        let report_implementation_expected_error = |c: &mut Checker, node: Node| {
            let name = node.name(self.ast);
            if name.is_some() && node_is_missing(self.ast, name) {
                return;
            }
            let mut seen = false;
            let mut subsequent_node = Node::NIL;
            node.parent(self.ast)
                .for_each_child(self.ast, &mut |child: Node| {
                    if seen {
                        subsequent_node = child;
                        return true;
                    }
                    seen = child == node;
                    false
                });
            // We may be here because of some extra nodes between overloads that could not be parsed into a valid node.
            // In this case the subsequent node is not really consecutive (.pos !== node.end), and we must ignore it here.
            if subsequent_node.is_some() && subsequent_node.pos(self.ast) == node.end(self.ast) {
                if subsequent_node.kind(self.ast) == node.kind(self.ast) {
                    let subsequent_name = subsequent_node.name(self.ast);
                    let error_node = node_or_else(subsequent_name, subsequent_node);
                    if name.is_some()
                        && subsequent_name.is_some()
                        && (is_private_identifier(self.ast, name)
                            && is_private_identifier(self.ast, subsequent_name)
                            && name.text(self.ast) == subsequent_name.text(self.ast)
                            || is_computed_property_name(self.ast, name)
                                && is_computed_property_name(self.ast, subsequent_name)
                                && {
                                    let t1 = c.check_computed_property_name(name);
                                    let t2 = c.check_computed_property_name(subsequent_name);
                                    c.is_type_identical_to(t1, t2)
                                }
                            || is_property_name_literal(self.ast, name)
                                && is_property_name_literal(self.ast, subsequent_name)
                                && name.text(self.ast) == subsequent_name.text(self.ast))
                    {
                        let report_error = (is_method_declaration(self.ast, node)
                            || is_method_signature_declaration(self.ast, node))
                            && is_static(self.ast, node) != is_static(self.ast, subsequent_node);
                        // we can get here in two cases
                        // 1. mixed static and instance class members
                        // 2. something with the same name was defined before the set of overloads that prevents them from merging
                        // here we'll report error only for the first case since for second we should already report error in binder
                        if report_error {
                            let diagnostic = if is_static(self.ast, node) {
                                diag::Function_overload_must_be_static
                            } else {
                                diag::Function_overload_must_not_be_static
                            };
                            c.error(error_node, diagnostic, args![]);
                        }
                        return;
                    }
                    if node_is_present(self.ast, subsequent_node.body(self.ast)) {
                        c.error(
                            error_node,
                            diag::Function_implementation_name_must_be_0,
                            args![declaration_name_to_string(self.ast, name)],
                        );
                        return;
                    }
                }
            }
            let error_node = node_or_else(name, node);
            if is_constructor {
                c.error(
                    error_node,
                    diag::Constructor_implementation_is_missing,
                    args![],
                );
            } else {
                // Report different errors regarding non-consecutive blocks of declarations depending on whether
                // the node in question is abstract.
                if has_syntactic_modifier(self.ast, node, ModifierFlags::ABSTRACT) {
                    c.error(
                        error_node,
                        diag::All_declarations_of_an_abstract_method_must_be_consecutive,
                        args![],
                    );
                } else {
                    c.error(error_node, diag::Function_implementation_is_missing_or_not_immediately_following_the_declaration, args![]);
                }
            }
        };
        for &node in &declarations {
            let in_ambient_context = node.flags(self.ast).intersects(NodeFlags::AMBIENT);
            let in_ambient_context_or_interface = in_ambient_context
                || node.parent(self.ast).is_some()
                    && (is_interface_declaration(self.ast, node.parent(self.ast))
                        || is_type_literal_node(self.ast, node.parent(self.ast)));
            if in_ambient_context_or_interface {
                // check if declarations are consecutive only if they are non-ambient
                // 1. ambient declarations can be interleaved
                // i.e. this is legal
                //     declare function foo();
                //     declare function bar();
                //     declare function foo();
                // 2. mixing ambient and non-ambient declarations is a separate error that will be reported - do not want to report an extra one
                previous_declaration = Node::NIL;
            }
            if is_class_like(self.ast, node) && !in_ambient_context {
                has_non_ambient_class = true;
            }
            if is_function_declaration(self.ast, node)
                || is_method_declaration(self.ast, node)
                || is_method_signature_declaration(self.ast, node)
                || is_constructor_declaration(self.ast, node)
            {
                function_declarations.push(node);
                let current_node_flags = self.get_effective_declaration_flags(node, flags_to_check);
                some_node_flags |= current_node_flags;
                all_node_flags &= current_node_flags;
                some_have_question_token =
                    some_have_question_token || is_optional_declaration(self.ast, node);
                all_have_question_token =
                    all_have_question_token && is_optional_declaration(self.ast, node);
                let body_is_present = node_is_present(self.ast, node.body(self.ast));
                if body_is_present && body_declaration.is_some() {
                    if is_constructor {
                        multiple_constructor_implementation = true;
                    } else {
                        duplicate_function_declaration = true;
                    }
                } else if previous_declaration.is_some()
                    && previous_declaration.parent(self.ast) == node.parent(self.ast)
                    && previous_declaration.end(self.ast) != node.pos(self.ast)
                {
                    report_implementation_expected_error(self, previous_declaration);
                }
                if body_is_present {
                    if body_declaration.is_nil() {
                        body_declaration = node;
                    }
                } else {
                    has_overloads = true;
                }
                previous_declaration = node;
                if !in_ambient_context_or_interface {
                    last_seen_non_ambient_declaration = node;
                }
            }
        }
        if multiple_constructor_implementation {
            for &declaration in &function_declarations {
                self.error(
                    declaration,
                    diag::Multiple_constructor_implementations_are_not_allowed,
                    args![],
                );
            }
        }
        if duplicate_function_declaration {
            for &declaration in &function_declarations {
                self.error(
                    node_or_else(get_name_of_declaration(self.ast, declaration), declaration),
                    diag::Duplicate_function_implementation,
                    args![],
                );
            }
        }
        if has_non_ambient_class
            && !is_constructor
            && self.sym(symbol).flags.intersects(SymbolFlags::FUNCTION)
            && !declarations.is_empty()
        {
            let mut related_diagnostics: Vec<Diagnostic> = Vec::new();
            for &declaration in &declarations {
                if is_class_declaration(self.ast, declaration) {
                    related_diagnostics.push(create_diagnostic_for_node(
                        self.ast,
                        declaration,
                        diag::Consider_adding_a_declare_modifier_to_this_class,
                        args![],
                    ));
                }
            }
            let symbol_name = self.sym(symbol).name.clone();
            for &declaration in &declarations {
                let diagnostic: Option<&'static Message> = match declaration.kind(self.ast) {
                    SyntaxKind::ClassDeclaration => {
                        Some(diag::Class_declaration_cannot_implement_overload_list_for_0)
                    }
                    SyntaxKind::FunctionDeclaration => Some(
                        diag::Function_with_bodies_can_only_merge_with_classes_that_are_ambient,
                    ),
                    _ => None,
                };
                if let Some(diagnostic) = diagnostic {
                    // PORT: Go `c.error(...).SetRelatedInfo(...)` mutates the
                    // diagnostic after it was added. `error` returns an owned
                    // copy here, so build it, set the related info, then add it
                    // (same as Go `c.error` body: NewDiagnosticForNode + addDiagnostic).
                    let mut d = new_diagnostic_for_node(
                        self.ast,
                        node_or_else(get_name_of_declaration(self.ast, declaration), declaration),
                        diagnostic,
                        args![self.ast.names.text(&symbol_name)],
                    );
                    d.set_related_info(related_diagnostics.clone());
                    self.add_diagnostic(d);
                }
            }
        }
        // Abstract methods can't have an implementation -- in particular, they don't need one.
        if last_seen_non_ambient_declaration.is_some()
            && last_seen_non_ambient_declaration.body(self.ast).is_nil()
            && !has_syntactic_modifier(
                self.ast,
                last_seen_non_ambient_declaration,
                ModifierFlags::ABSTRACT,
            )
            && !is_optional_declaration(self.ast, last_seen_non_ambient_declaration)
        {
            report_implementation_expected_error(self, last_seen_non_ambient_declaration);
        }
        if has_overloads {
            check_flag_agreement_between_overloads(
                self,
                &declarations,
                body_declaration,
                flags_to_check,
                some_node_flags,
                all_node_flags,
            );
            check_question_token_agreement_between_overloads(
                self,
                &declarations,
                body_declaration,
                some_have_question_token,
                all_have_question_token,
            );
            if body_declaration.is_some() {
                let signatures = self.get_signatures_of_symbol(symbol);
                let body_signature = self.get_signature_from_declaration(body_declaration);
                let mut compatible = true;
                for &signature in &signatures {
                    if !self.is_implementation_compatible_with_overload(body_signature, signature) {
                        compatible = false;
                        let error_node = self.sig(signature).declaration;
                        // PORT: Go `c.error(...).AddRelatedInfo(...)`; see the
                        // SetRelatedInfo note above.
                        let mut d = new_diagnostic_for_node(self.ast,
                            error_node,
                            diag::This_overload_signature_is_not_compatible_with_its_implementation_signature,
                            args![],
                        );
                        d.add_related_info(Some(create_diagnostic_for_node(
                            self.ast,
                            body_declaration,
                            diag::The_implementation_signature_is_declared_here,
                            args![],
                        )));
                        self.add_diagnostic(d);
                        break;
                    }
                }
                // SUBMILLI INTERVENTION (I-793): where every overload is
                // compatible with the implementation, the strict check of
                // their relation, its error the pin's TS2394 naming the row
                // (`profile::overloads`); Go:
                // checker/checker.go:checkFunctionOrConstructorSymbol.
                // SUBMILLI INTERVENTION (O-193): that check relates a
                // generic overload at its constraints, where the pin's erasure
                // takes each type parameter as `any`, and a failure no hook
                // explains is row `overload-type-parameter-erasure`'s TS2394
                // (D-950); Go: checker/checker.go:checkFunctionOrConstructorSymbol.
                if compatible {
                    self.strict_check_overloads(body_declaration, body_signature, &signatures);
                }
            }
        }
    }

    // Go: checker/checker.go:3754 getEffectiveDeclarationFlags
    pub fn get_effective_declaration_flags(
        &mut self,
        n: Node,
        flags_to_check: ModifierFlags,
    ) -> ModifierFlags {
        let mut flags = self.get_combined_modifier_flags_cached(n);
        // children of classes (even ambient classes) should not be marked as ambient or export
        // because those flags have no useful semantics there.
        if !is_interface_declaration(self.ast, n.parent(self.ast))
            && !is_class_declaration(self.ast, n.parent(self.ast))
            && !is_class_expression(self.ast, n.parent(self.ast))
            && n.flags(self.ast).intersects(NodeFlags::AMBIENT)
        {
            let container = get_enclosing_container(self.ast, n);
            if container.is_some()
                && container
                    .flags(self.ast)
                    .intersects(NodeFlags::EXPORT_CONTEXT)
                && !flags.intersects(ModifierFlags::AMBIENT)
                && !(is_module_block(self.ast, n.parent(self.ast))
                    && is_global_scope_augmentation(self.ast, n.parent(self.ast).parent(self.ast)))
            {
                // It is nested in an ambient export context, which means it is automatically exported
                flags |= ModifierFlags::EXPORT;
            }
            flags |= ModifierFlags::AMBIENT;
        }
        flags & flags_to_check
    }

    // Go: checker/checker.go:3769 isImplementationCompatibleWithOverload
    pub fn is_implementation_compatible_with_overload(
        &mut self,
        implementation: SignatureId,
        overload: SignatureId,
    ) -> bool {
        let erased_source = self.get_erased_signature(implementation);
        let erased_target = self.get_erased_signature(overload);
        // First see if the return types are compatible in either direction.
        let source_return_type = self.get_return_type_of_signature(erased_source);
        let target_return_type = self.get_return_type_of_signature(erased_target);
        if target_return_type == self.void_type
            || {
                let relation = self.assignable_relation.clone();
                self.is_type_related_to(target_return_type, source_return_type, &relation)
            }
            || {
                let relation = self.assignable_relation.clone();
                self.is_type_related_to(source_return_type, target_return_type, &relation)
            }
        {
            return self.is_signature_assignable_to(
                erased_source,
                erased_target,
                true, /*ignoreReturnTypes*/
            );
        }
        false
    }

    // Go: checker/checker.go:3781 checkAllCodePathsInNonVoidFunctionReturnOrThrow
    pub fn check_all_code_paths_in_non_void_function_return_or_throw(
        &mut self,
        fn_: Node,
        return_type: TypeId,
    ) {
        let function_flags = get_function_flags(self.ast, fn_);
        let mut t = TypeId::NIL;
        if return_type.is_some() {
            t = self.unwrap_return_type(return_type, function_flags);
        }
        // Functions with an explicitly specified return type that includes `void` or is exactly `any` or `undefined` don't
        // need any return statements.
        if t.is_some()
            && (self.maybe_type_of_kind(t, TypeFlags::VOID)
                || self
                    .ty(t)
                    .flags
                    .intersects(TypeFlags::ANY | TypeFlags::UNDEFINED))
        {
            return;
        }
        // If all we have is a function signature, or an arrow function with an expression body, then there is nothing to check.
        // also if HasImplicitReturn flag is not set this means that all codepaths in function body end with return or throw
        if is_method_signature_declaration(self.ast, fn_)
            || node_is_missing(self.ast, fn_.body(self.ast))
            || !is_block(self.ast, fn_.body(self.ast))
            || !self.function_has_implicit_return(fn_)
        {
            return;
        }
        let has_explicit_return = fn_
            .flags(self.ast)
            .intersects(NodeFlags::HAS_EXPLICIT_RETURN);
        let mut error_node = fn_.type_(self.ast);
        if error_node.is_nil() {
            error_node = fn_;
        }
        if t.is_some() && self.ty(t).flags.intersects(TypeFlags::NEVER) {
            self.error(
                error_node,
                diag::A_function_returning_never_cannot_have_a_reachable_end_point,
                args![],
            );
        } else if t.is_some() && !has_explicit_return {
            // minimal check: function has syntactic return type annotation and no explicit return statements in the body
            // this function does not conform to the specification.
            self.error(error_node, diag::A_function_whose_declared_type_is_neither_undefined_void_nor_any_must_return_a_value, args![]);
        } else if t.is_some() && self.strict_null_checks && {
            let undefined_type = self.undefined_type;
            !self.is_type_assignable_to(undefined_type, t)
        } {
            self.error(error_node, diag::Function_lacks_ending_return_statement_and_return_type_does_not_include_undefined, args![]);
        } else if self.compiler_options.no_implicit_returns == Tristate::True {
            if t.is_nil() {
                // If return type annotation is omitted check if function has any explicit return statements.
                // If it does not have any - its inferred return type is void - don't do any checks.
                // Otherwise get inferred return type from function body and report error only if it is not void / anytype
                if !has_explicit_return {
                    return;
                }
                let signature = self.get_signature_from_declaration(fn_);
                let inferred_return_type = self.get_return_type_of_signature(signature);
                if self.is_unwrapped_return_type_undefined_void_or_any(fn_, inferred_return_type) {
                    return;
                }
            }
            self.error(error_node, diag::Not_all_code_paths_return_a_value, args![]);
        }
    }

    // Go: checker/checker.go:3833 isUnwrappedReturnTypeUndefinedVoidOrAny
    pub fn is_unwrapped_return_type_undefined_void_or_any(
        &mut self,
        fn_: Node,
        return_type: TypeId,
    ) -> bool {
        let t = self.unwrap_return_type(return_type, get_function_flags(self.ast, fn_));
        t.is_some()
            && (self.maybe_type_of_kind(t, TypeFlags::VOID)
                || self
                    .ty(t)
                    .flags
                    .intersects(TypeFlags::ANY | TypeFlags::UNDEFINED))
    }

    // Go: checker/checker.go:10672 checkCollisionsForDeclarationName
    pub fn check_collisions_for_declaration_name(&mut self, node: Node, name: Node) {
        if name.is_nil() {
            return;
        }
        if is_class_like(self.ast, node) {
            self.check_type_name_is_reserved(name, diag::Class_name_cannot_be_0);
            if !node.flags(self.ast).intersects(NodeFlags::AMBIENT) {
                self.check_class_name_collision_with_object(name);
            }
        } else if is_enum_declaration(self.ast, node) {
            self.check_type_name_is_reserved(name, diag::Enum_name_cannot_be_0);
        }
    }

    // Go: checker/checker.go:10839 checkClassNameCollisionWithObject
    pub fn check_class_name_collision_with_object(&mut self, name: Node) {
        if name.text(self.ast) == "Object"
            && get_emit_module_format_of_file(self.program, get_source_file_of_node(self.ast, name))
                == ModuleKind::COMMON_JS
        {
            self.error(
                name,
                diag::Class_name_cannot_be_Object_when_targeting_ES5_and_above_with_module_0,
                args!["ESNext"],
            );
        }
    }
}
