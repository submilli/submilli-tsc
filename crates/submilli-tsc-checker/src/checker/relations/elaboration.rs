//! Elaboration of an assignability error down to the element that fails.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:438 elaborateError
    // SIZE (inlineout1): out of line. PGO put a copy in a hot caller; it runs only when a relation
    // fails with an error to report.
    #[inline(never)]
    pub fn elaborate_error(
        &mut self,
        node: Node,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        head_message: Option<&'static Message>,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        if node.is_nil() || self.is_or_has_generic_conditional(target) {
            return false;
        }
        if self.compiler_options.no_check.is_true() {
            return false;
        }
        if self.elaborate_did_you_mean_to_call_or_construct(
            node,
            source,
            target,
            relation,
            SignatureKind::CONSTRUCT,
            head_message,
            diagnostic_output.as_deref_mut(),
        ) || self.elaborate_did_you_mean_to_call_or_construct(
            node,
            source,
            target,
            relation,
            SignatureKind::CALL,
            head_message,
            diagnostic_output.as_deref_mut(),
        ) {
            return true;
        }
        match node.kind(self.ast) {
            SyntaxKind::AsExpression | SyntaxKind::ParenthesizedExpression => {
                // Go: `case KindAsExpression: if !IsConstAssertion(node) { break }; fallthrough`
                if !(node.kind(self.ast) == SyntaxKind::AsExpression
                    && !is_const_assertion(self.ast, node))
                {
                    return self.elaborate_error(
                        node.expression(self.ast),
                        source,
                        target,
                        relation,
                        head_message,
                        diagnostic_output,
                    );
                }
            }
            SyntaxKind::BinaryExpression => match node.operator_token(self.ast).kind(self.ast) {
                SyntaxKind::EqualsToken | SyntaxKind::CommaToken => {
                    return self.elaborate_error(
                        node.right(self.ast),
                        source,
                        target,
                        relation,
                        head_message,
                        diagnostic_output,
                    );
                }
                _ => {}
            },
            SyntaxKind::ObjectLiteralExpression => {
                return self.elaborate_object_literal(
                    node,
                    source,
                    target,
                    relation,
                    diagnostic_output,
                );
            }
            SyntaxKind::ArrayLiteralExpression => {
                return self.elaborate_array_literal(
                    node,
                    source,
                    target,
                    relation,
                    diagnostic_output,
                );
            }
            SyntaxKind::ArrowFunction => {
                return self.elaborate_arrow_function(
                    node,
                    source,
                    target,
                    relation,
                    diagnostic_output,
                );
            }
            _ => {}
        }
        false
    }

    // Go: checker/relater.go:474 isOrHasGenericConditional
    pub fn is_or_has_generic_conditional(&self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::CONDITIONAL)
            || (self.ty(t).flags.intersects(TypeFlags::INTERSECTION)
                && self
                    .ty(t)
                    .types()
                    .iter()
                    .any(|&t| self.is_or_has_generic_conditional(t)))
    }

    // Go: checker/relater.go:478 elaborateDidYouMeanToCallOrConstruct
    // SIZE (inlineout1): out of line. PGO put a copy in a hot caller; it runs only when a relation
    // fails with an error to report.
    #[inline(never)]
    pub fn elaborate_did_you_mean_to_call_or_construct(
        &mut self,
        node: Node,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        kind: SignatureKind,
        head_message: Option<&'static Message>,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        let mut some = false;
        for s in self.get_signatures_of_type(source, kind) {
            let return_type = self.get_return_type_of_signature(s);
            if !self
                .ty(return_type)
                .flags
                .intersects(TypeFlags::ANY | TypeFlags::NEVER)
                && self.check_type_related_to(
                    return_type,
                    target,
                    relation,
                    Node::NIL, /*errorNode*/
                )
            {
                some = true;
                break;
            }
        }
        if some {
            let mut diags: Vec<Diagnostic> = Vec::new();
            if !self.check_type_related_to_ex(
                source,
                target,
                relation,
                node,
                head_message,
                Some(&mut diags),
            ) {
                let mut diagnostic = diags.swap_remove(0);
                let message = if kind == SignatureKind::CONSTRUCT {
                    diag::Did_you_mean_to_use_new_with_this_expression
                } else {
                    diag::Did_you_mean_to_call_this_expression
                };
                diagnostic.add_related_info(Some(create_diagnostic_for_node(
                    self.ast,
                    node,
                    message,
                    args![],
                )));
                self.report_diagnostic(diagnostic, diagnostic_output);
                return true;
            }
        }
        false
    }

    // Go: checker/relater.go:496 elaborateObjectLiteral
    pub fn elaborate_object_literal(
        &mut self,
        node: Node,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        if self
            .ty(target)
            .flags
            .intersects(TypeFlags::PRIMITIVE | TypeFlags::NEVER)
        {
            return false;
        }
        let mut reported_error = false;
        for prop in node.properties(self.ast) {
            if is_spread_assignment(self.ast, prop) {
                continue;
            }
            let prop_symbol = self.get_symbol_of_declaration(prop);
            let name_type = self.get_literal_type_from_property(
                prop_symbol,
                TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                false,
            );
            if name_type.is_nil() || self.ty(name_type).flags.intersects(TypeFlags::NEVER) {
                continue;
            }
            match prop.kind(self.ast) {
                SyntaxKind::SetAccessor
                | SyntaxKind::GetAccessor
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::ShorthandPropertyAssignment => {
                    reported_error = self.elaborate_element(
                        source,
                        target,
                        relation,
                        prop.name(self.ast),
                        Node::NIL,
                        name_type,
                        None,
                        diagnostic_output.as_deref_mut(),
                    ) || reported_error;
                }
                SyntaxKind::PropertyAssignment => {
                    let message = if is_computed_non_literal_name(self.ast, prop.name(self.ast)) {
                        Some(diag::Type_of_computed_property_s_value_is_0_which_is_not_assignable_to_type_1)
                    } else {
                        None
                    };
                    reported_error = self.elaborate_element(
                        source,
                        target,
                        relation,
                        prop.name(self.ast),
                        prop.initializer(self.ast),
                        name_type,
                        message,
                        diagnostic_output.as_deref_mut(),
                    ) || reported_error;
                }
                _ => {}
            }
        }
        reported_error
    }

    // Go: checker/relater.go:520 elaborateArrayLiteral
    pub fn elaborate_array_literal(
        &mut self,
        node: Node,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        let mut source = source;
        if self
            .ty(target)
            .flags
            .intersects(TypeFlags::PRIMITIVE | TypeFlags::NEVER)
        {
            return false;
        }
        if !self.is_tuple_like_type(source) {
            self.push_contextual_type(node, target, false /*isCache*/);
            source = self.check_array_literal(node, CheckMode::CONTEXTUAL | CheckMode::FORCE_TUPLE);
            self.pop_contextual_type();
            if !self.is_tuple_like_type(source) {
                return false;
            }
        }
        let mut reported_error = false;
        for (i, element) in node.elements(self.ast).iter().enumerate() {
            if is_omitted_expression(self.ast, element)
                || self.is_tuple_like_type(target)
                    && self
                        .get_property_of_type(
                            target,
                            &self
                                .ast
                                .names
                                .intern(&crate::jsnum::Number(i as f64).to_string()),
                        )
                        .is_nil()
            {
                continue;
            }
            let name_type = self.get_number_literal_type(crate::jsnum::Number(i as f64));
            let check_node = self.get_effective_check_node(element);
            reported_error = self.elaborate_element(
                source,
                target,
                relation,
                check_node,
                check_node,
                name_type,
                None,
                diagnostic_output.as_deref_mut(),
            ) || reported_error;
        }
        reported_error
    }

    // Go: checker/relater.go:544 elaborateElement
    // PORT: no `diagnosticFactory` parameter: only the JSX children
    // elaboration passed one (JSX is deleted, R-11).
    pub fn elaborate_element(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        prop: Node,
        next: Node,
        name_type: TypeId,
        error_message: Option<&'static Message>,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        let mut target_prop_type =
            self.get_best_match_indexed_access_type_or_undefined(source, target, name_type);
        if target_prop_type.is_nil()
            || self
                .ty(target_prop_type)
                .flags
                .intersects(TypeFlags::INDEXED_ACCESS)
        {
            // Don't elaborate on indexes on generic variables
            return false;
        }
        let mut source_prop_type = self.get_indexed_access_type_or_undefined(
            source,
            name_type,
            AccessFlags::NONE,
            Node::NIL,
            None,
        );
        if source_prop_type.is_nil()
            || self.check_type_related_to(
                source_prop_type,
                target_prop_type,
                relation,
                Node::NIL, /*errorNode*/
            )
        {
            // Don't elaborate on indexes on generic variables or when types match
            return false;
        }
        if next.is_some()
            && self.elaborate_error(
                next,
                source_prop_type,
                target_prop_type,
                relation,
                None, /*headMessage*/
                diagnostic_output.as_deref_mut(),
            )
        {
            return true;
        }
        // Issue error on the prop itself, since the prop couldn't elaborate the error
        let mut diags: Vec<Diagnostic> = Vec::new();
        // Use the expression type, if available
        let mut specific_source = source_prop_type;
        if next.is_some() {
            specific_source = self
                .check_expression_for_mutable_location_with_contextual_type(next, source_prop_type);
        }
        if self.exact_optional_property_types
            && self.is_exact_optional_property_mismatch(specific_source, target_prop_type)
        {
            let specific_source_string = self.type_to_string(specific_source);
            let target_prop_type_string = self.type_to_string(target_prop_type);
            diags.push(create_diagnostic_for_node(self.ast,
                prop,
                diag::Type_0_is_not_assignable_to_type_1_with_exactOptionalPropertyTypes_Colon_true_Consider_adding_undefined_to_the_type_of_the_target,
                args![specific_source_string, target_prop_type_string],
            ));
        } else {
            let prop_name =
                self.get_property_name_from_index(name_type, Node::NIL /*accessNode*/);
            let prop_key = self.ast.names.intern(&prop_name);
            let mut target_prop = self.get_property_of_type(target, &prop_key);
            if target_prop.is_nil() {
                target_prop = self.unknown_symbol;
            }
            let target_is_optional = self
                .sym(target_prop)
                .flags
                .intersects(SymbolFlags::OPTIONAL);
            let mut source_prop = self.get_property_of_type(source, &prop_key);
            if source_prop.is_nil() {
                source_prop = self.unknown_symbol;
            }
            let source_is_optional = self
                .sym(source_prop)
                .flags
                .intersects(SymbolFlags::OPTIONAL);
            target_prop_type = self.remove_missing_type(target_prop_type, target_is_optional);
            source_prop_type = self
                .remove_missing_type(source_prop_type, target_is_optional && source_is_optional);
            let result = self.check_type_related_to_ex(
                specific_source,
                target_prop_type,
                relation,
                prop,
                error_message,
                Some(&mut diags),
            );
            if result && specific_source != source_prop_type {
                // If for whatever reason the expression type doesn't yield an error, make sure we still issue an error on the sourcePropType
                self.check_type_related_to_ex(
                    source_prop_type,
                    target_prop_type,
                    relation,
                    prop,
                    error_message,
                    Some(&mut diags),
                );
            }
        }
        if diags.is_empty() {
            return false;
        }
        let mut diagnostic = diags.swap_remove(0);
        let mut property_name = String::new();
        let mut target_prop = SymbolId::NIL;
        if self.is_type_usable_as_property_name(name_type) {
            property_name = self.get_property_name_from_type(name_type);
            target_prop = self.get_property_of_type(target, &self.ast.names.intern(&property_name));
        }
        let mut issued_elaboration = false;
        if target_prop.is_nil() {
            let index_info = self.get_applicable_index_info(target, name_type);
            if index_info.is_some() {
                let declaration = self.index_info(index_info).declaration;
                // PORT: Go `c.program.IsSourceFileDefaultLibrary(file.Path())` is a
                // Program method, ported as a free function; `Path()` reads the
                // `SourceFileInfo.path` field.
                if declaration.is_some()
                    && !is_source_file_default_library(
                        self.program,
                        &source_file_info(self.ast, get_source_file_of_node(self.ast, declaration))
                            .path,
                    )
                {
                    issued_elaboration = true;
                    diagnostic.add_related_info(Some(create_diagnostic_for_node(
                        self.ast,
                        declaration,
                        diag::The_expected_type_comes_from_this_index_signature,
                        args![],
                    )));
                }
            }
        }
        let target_symbol = self.ty(target).symbol;
        if !issued_elaboration
            && (target_prop.is_some() && !self.sym(target_prop).declarations.is_empty()
                || target_symbol.is_some() && !self.sym(target_symbol).declarations.is_empty())
        {
            let target_node =
                if target_prop.is_some() && !self.sym(target_prop).declarations.is_empty() {
                    self.sym(target_prop).declarations[0]
                } else {
                    self.sym(target_symbol).declarations[0]
                };
            if property_name.is_empty()
                || self
                    .ty(name_type)
                    .flags
                    .intersects(TypeFlags::UNIQUE_ES_SYMBOL)
            {
                property_name = self.type_to_string(name_type);
            }
            if !is_source_file_default_library(
                self.program,
                &source_file_info(self.ast, get_source_file_of_node(self.ast, target_node)).path,
            ) {
                let target_string = self.type_to_string(target);
                diagnostic.add_related_info(Some(create_diagnostic_for_node(
                    self.ast,
                    target_node,
                    diag::The_expected_type_comes_from_property_0_which_is_declared_here_on_type_1,
                    args![property_name, target_string],
                )));
            }
        }
        self.report_diagnostic(diagnostic, diagnostic_output);
        true
    }

    // Go: checker/relater.go:618 getBestMatchIndexedAccessTypeOrUndefined
    pub fn get_best_match_indexed_access_type_or_undefined(
        &mut self,
        source: TypeId,
        target: TypeId,
        name_type: TypeId,
    ) -> TypeId {
        let idx = self.get_indexed_access_type_or_undefined(
            target,
            name_type,
            AccessFlags::NONE,
            Node::NIL,
            None,
        );
        if idx.is_some() {
            return idx;
        }
        if self.ty(target).flags.intersects(TypeFlags::UNION) {
            let best = self.get_best_matching_type(
                source,
                target,
                &mut |c: &mut Checker, s: TypeId, t: TypeId| {
                    c.compare_types_assignable_simple(s, t)
                },
            );
            if best.is_some() {
                return self.get_indexed_access_type_or_undefined(
                    best,
                    name_type,
                    AccessFlags::NONE,
                    Node::NIL,
                    None,
                );
            }
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:632 checkExpressionForMutableLocationWithContextualType
    pub fn check_expression_for_mutable_location_with_contextual_type(
        &mut self,
        next: Node,
        source_prop_type: TypeId,
    ) -> TypeId {
        self.push_contextual_type(next, source_prop_type, false /*isCache*/);
        let result = self.check_expression_for_mutable_location(next, CheckMode::CONTEXTUAL);
        self.pop_contextual_type();
        result
    }

    // Go: checker/relater.go:639 elaborateArrowFunction
    pub fn elaborate_arrow_function(
        &mut self,
        node: Node,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        // Don't elaborate blocks or functions with annotated parameter types
        if is_block(self.ast, node.body(self.ast))
            || node
                .parameters(self.ast)
                .iter()
                .any(|p| has_type(self.ast, p))
        {
            return false;
        }
        let source_sig = self.get_single_call_signature(source);
        if source_sig.is_nil() {
            return false;
        }
        let target_signatures = self.get_signatures_of_type(target, SignatureKind::CALL);
        if target_signatures.is_empty() {
            return false;
        }
        let return_expression = node.body(self.ast);
        let mut source_return = self.get_return_type_of_signature(source_sig);
        // SUBMILLI INTERVENTION (D-1006): in the strict check's elaboration,
        // the return type that tells what the call alone holds of the value
        // (`fresh_return`), so that only a part held elsewhere is an error's,
        // held as the relation of the signatures holds it (I-825); and no
        // elaboration of what it returns before that is told
        // (`is_no_error_of_the_return`);
        // Go: checker/relater.go:elaborateArrowFunction.
        if self.is_no_error_of_the_return(source_sig) {
            return false;
        }
        let written = self
            .is_strict_check_elaborating()
            .then(|| self.enter_written_function(source));
        if written.is_some() {
            source_return = self.fresh_return(source_sig).unwrap_or(source_return);
        }
        let mut target_return_types: Vec<TypeId> = Vec::with_capacity(target_signatures.len());
        for &sig in &target_signatures {
            target_return_types.push(self.get_return_type_of_signature(sig));
        }
        let target_return = self.get_union_type(&target_return_types);
        let held = written
            .is_some()
            .then(|| self.enter_held_return(SignatureHooks::Assignable, source_sig, source_return));
        let related = self.check_type_related_to(
            source_return,
            target_return,
            relation,
            Node::NIL, /*errorNode*/
        );
        if let Some(held) = held {
            self.leave_held_return(held);
        }
        if let Some(written) = written {
            self.leave_written_function(written);
        }
        if related {
            return false;
        }
        if return_expression.is_some()
            && self.elaborate_error(
                return_expression,
                source_return,
                target_return,
                relation,
                None, /*headMessage*/
                diagnostic_output.as_deref_mut(),
            )
        {
            return true;
        }
        let mut diags: Vec<Diagnostic> = Vec::new();
        self.check_type_related_to_ex(
            source_return,
            target_return,
            relation,
            return_expression,
            None, /*headMessage*/
            Some(&mut diags),
        );
        if !diags.is_empty() {
            let mut diagnostic = diags.swap_remove(0);
            let target_symbol = self.ty(target).symbol;
            if target_symbol.is_some() && !self.sym(target_symbol).declarations.is_empty() {
                let declaration = self.sym(target_symbol).declarations[0];
                diagnostic.add_related_info(Some(create_diagnostic_for_node(
                    self.ast,
                    declaration,
                    diag::The_expected_type_comes_from_the_return_type_of_this_signature,
                    args![],
                )));
            }
            // SUBMILLI INTERVENTION (I-030): in `submilli` mode the probe of
            // a promise of the result runs only where the global scope
            // declares `Promise` (the runtime's has none), so the error adds
            // no unlocated TS2318 the pin's does not have (I-883); Go:
            // checker/relater.go:elaborateArrowFunction.
            if !get_function_flags(self.ast, node).intersects(FunctionFlags::ASYNC)
                && self
                    .get_type_of_property_of_type(source_return, &Name::THEN)
                    .is_nil()
                && (self.compiler_options.submilli_scope().is_none()
                    || self.get_global_promise_type() != self.empty_generic_type)
            {
                let promise_type = self.create_promise_type(source_return);
                if self.check_type_related_to(
                    promise_type,
                    target_return,
                    relation,
                    Node::NIL, /*errorNode*/
                ) {
                    diagnostic.add_related_info(Some(create_diagnostic_for_node(
                        self.ast,
                        node,
                        diag::Did_you_mean_to_mark_this_function_as_async,
                        args![],
                    )));
                }
            }
            self.report_diagnostic(diagnostic, diagnostic_output);
            return true;
        }
        false
    }
}
