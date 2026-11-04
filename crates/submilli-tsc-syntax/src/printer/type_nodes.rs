//! Emits type nodes and binding patterns.

use crate::gostd::debug::kind_string;
use crate::prelude::*;

impl<'a> Printer<'a> {
    //
    // Types
    //

    // Go: printer/printer.go:1869 emitKeywordTypeNode
    pub(crate) fn emit_keyword_type_node(&mut self, node: Node) {
        self.emit_keyword_node(node);
    }

    // Go: printer/printer.go:1873 emitTypePredicateParameterName
    pub(crate) fn emit_type_predicate_parameter_name(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_reference(node),
            SyntaxKind::ThisType => self.emit_this_type(node),
            _ => panic!(
                "unexpected TypePredicateParameterName: {}",
                kind_string(node.kind(self.ast))
            ),
        }
    }

    // Go: printer/printer.go:1884 emitTypePredicate
    pub(crate) fn emit_type_predicate(&mut self, node: Node) {
        let state = self.enter_node(node);
        if node.asserts_modifier(self.ast).is_some() {
            self.emit_token_node(node.asserts_modifier(self.ast));
            self.write_space();
        }
        self.emit_type_predicate_parameter_name(node.parameter_name(self.ast));
        if node.type_(self.ast).is_some() {
            self.write_space();
            self.write_keyword("is");
            self.write_space();
            self.emit_type_node_outside_extends(node.type_(self.ast));
        }
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1900 emitTypeArgument
    pub(crate) fn emit_type_argument(&mut self, node: Node) {
        self.emit_type_node_outside_extends(node);
    }

    // Go: printer/printer.go:1904 emitTypeArguments
    pub(crate) fn emit_type_arguments(&mut self, parent_node: Node, nodes: NodeList) {
        if nodes.is_nil() {
            return;
        }
        // TODO: preserve trailing comma after Strada migration
        self.emit_list(
            Printer::emit_type_parameter_declaration_node,
            parent_node,
            nodes,
            ListFormat::TYPE_ARGUMENTS, /*|core.IfElse(p.shouldAllowTrailingComma(parentNode, nodes), LFAllowTrailingComma, LFNone)*/
        );
    }

    // Go: printer/printer.go:1911 emitTypeReference
    pub(crate) fn emit_type_reference(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_entity_name(node.type_name(self.ast));
        self.emit_type_arguments(node, node.type_argument_list(self.ast));
        self.exit_node(node, state);
    }

    // Emits the return type of a FunctionTypeNode or ConstructorTypeNode, including the arrow (`=>`)
    // Go: printer/printer.go:1919 emitReturnType
    pub(crate) fn emit_return_type(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }
        self.write_punctuation("=>");
        self.write_space();
        if self.in_extends
            && node.kind(self.ast) == SyntaxKind::InferType
            && node.type_parameter(self.ast).constraint(self.ast).is_some()
        {
            // if the parent FunctionTypeNode or ConstructorTypeNode is in the `extends` clause of a ConditionalTypeNode,
            // we must parenthesize `infer ... extends ...` so as not to result in an ambiguous parse.
            //
            // `T extends () => infer U extends V ? W : X` would parse the `? W : X` as part of a ConditionalTypeNode in the
            // return type of the FunctionTypeNode, thus we must emit as `T extends () => (infer U extends V) ? W : X`
            self.emit_type_node_preserving_extends(node, TypePrecedence::HIGHEST);
        } else {
            self.emit_type_node_preserving_extends(node, TypePrecedence::LOWEST);
        }
    }

    // Go: printer/printer.go:1937 emitFunctionType
    pub(crate) fn emit_function_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        let indented = self.should_emit_indented(node);
        self.increase_indent_if(indented);
        self.push_name_generation_scope(node);
        // !!! in the old emitter, quickinfo uses type arguments in place of type parameters for instantiated signatures
        self.emit_type_parameters(node, node.type_parameter_list(self.ast));
        self.emit_parameters(node, node.parameter_list(self.ast));
        self.write_space();
        self.emit_return_type(node.type_(self.ast));
        self.pop_name_generation_scope(node);
        self.decrease_indent_if(indented);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1952 emitConstructorType
    pub(crate) fn emit_constructor_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        self.write_keyword("new");
        self.write_space();
        let indented = self.should_emit_indented(node);
        self.increase_indent_if(indented);
        self.push_name_generation_scope(node);
        // !!! in the old emitter, quickinfo uses type arguments in place of type parameters for instantiated signatures
        self.emit_type_parameters(node, node.type_parameter_list(self.ast));
        self.emit_parameters(node, node.parameter_list(self.ast));
        self.write_space();
        self.emit_return_type(node.type_(self.ast));
        self.pop_name_generation_scope(node);
        self.decrease_indent_if(indented);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1970 emitTypeQuery
    pub(crate) fn emit_type_query(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_keyword("typeof");
        self.write_space();
        self.emit_entity_name(node.expr_name(self.ast));
        self.emit_type_arguments(node, node.type_argument_list(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1979 emitTypeLiteral
    pub(crate) fn emit_type_literal(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.push_name_generation_scope(node);
        self.generate_all_member_names(node.member_list(self.ast));
        self.write_punctuation("{");
        let flags = if self.should_emit_on_single_line(node) {
            ListFormat::SINGLE_LINE_TYPE_LITERAL_MEMBERS
        } else {
            ListFormat::MULTI_LINE_TYPE_LITERAL_MEMBERS
        };
        self.emit_list(
            Printer::emit_type_element,
            node,
            node.member_list(self.ast),
            flags | ListFormat::NO_SPACE_IF_EMPTY,
        );
        self.write_punctuation("}");
        self.pop_name_generation_scope(node);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1991 emitArrayType
    pub(crate) fn emit_array_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_postfix_type_operand(node.element_type(self.ast), node);
        self.write_punctuation("[");
        self.write_punctuation("]");
        self.exit_node(node, state);
    }

    // emitPostfixTypeOperand emits the operand of a postfix type (ArrayType, IndexedAccessType,
    // OptionalType). It is equivalent to `emitTypeNode(operand, TypePrecedencePostfix)` except
    // that it preserves a parsed `typeof X` operand without adding parentheses (e.g.,
    // `typeof C[K]` instead of `(typeof C)[K]`). TypeScript's `parenthesizeNonArrayTypeOfPostfixType`
    // factory rule wraps `TypeQuery` in `ParenthesizedType` only when a postfix type is constructed
    // via the factory, so parsed postfix types preserve the source as written during round-trip
    // emit while synthesized postfix types (e.g., from declaration emit) still get the parentheses.
    // Go: printer/printer.go:2006 emitPostfixTypeOperand
    pub(crate) fn emit_postfix_type_operand(&mut self, operand: Node, parent: Node) {
        if is_parse_tree_node(self.ast, parent) && operand.kind(self.ast) == SyntaxKind::TypeQuery {
            self.emit_type_node(operand, TypePrecedence::TYPE_OPERATOR);
            return;
        }
        self.emit_type_node(operand, TypePrecedence::POSTFIX);
    }

    // Go: printer/printer.go:2014 emitTupleElementType
    pub(crate) fn emit_tuple_element_type(&mut self, node: Node) {
        self.emit_type_node_outside_extends(node);
    }

    // Go: printer/printer.go:2018 emitTupleType
    pub(crate) fn emit_tuple_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::OpenBracketToken,
            node.pos(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        let flags = if self.should_emit_on_single_line(node) {
            ListFormat::SINGLE_LINE_TUPLE_TYPE_ELEMENTS
        } else {
            ListFormat::MULTI_LINE_TUPLE_TYPE_ELEMENTS
        };
        self.emit_list(
            Printer::emit_tuple_element_type,
            node,
            node.element_list(self.ast),
            flags | ListFormat::NO_SPACE_IF_EMPTY,
        );
        self.emit_token(
            SyntaxKind::CloseBracketToken,
            node.element_list(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2027 emitRestType
    pub(crate) fn emit_rest_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("...");
        self.emit_type_node_outside_extends(node.type_(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2034 emitOptionalType
    pub(crate) fn emit_optional_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        // !!! May need extra parenthesization if we also have JSDocNullableType
        self.emit_postfix_type_operand(node.type_(self.ast), node);
        self.write_punctuation("?");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2042 emitNamedTupleMember
    pub(crate) fn emit_named_tuple_member(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_punctuation_node(node.dot_dot_dot_token(self.ast));
        self.emit_identifier_name(node.name(self.ast));
        self.emit_punctuation_node(node.question_token(self.ast));
        let colon_pos = greatest_end(
            self.ast,
            node.name(self.ast).end(self.ast),
            &[&node.question_token(self.ast)],
        );
        self.emit_token(
            SyntaxKind::ColonToken,
            colon_pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.write_space();
        self.emit_type_node_outside_extends(node.type_(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2053 emitUnionTypeConstituent
    pub(crate) fn emit_union_type_constituent(&mut self, node: Node) {
        self.emit_type_node(node, TypePrecedence::TYPE_OPERATOR);
    }

    // Go: printer/printer.go:2057 emitUnionType
    pub(crate) fn emit_union_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_list(
            Printer::emit_union_type_constituent,
            node,
            node.types(self.ast),
            ListFormat::UNION_TYPE_CONSTITUENTS,
        );
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2063 emitIntersectionTypeConstituent
    pub(crate) fn emit_intersection_type_constituent(&mut self, node: Node) {
        self.emit_type_node(node, TypePrecedence::TYPE_OPERATOR);
    }

    // Go: printer/printer.go:2067 emitIntersectionType
    pub(crate) fn emit_intersection_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_list(
            Printer::emit_intersection_type_constituent,
            node,
            node.types(self.ast),
            ListFormat::INTERSECTION_TYPE_CONSTITUENTS, /*, parenthesizer.parenthesizeConstituentTypeOfIntersectionType*/
        ); // !!!
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2073 emitConditionalType
    pub(crate) fn emit_conditional_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_type_node(node.check_type(self.ast), TypePrecedence::UNION);
        self.write_space();
        self.write_keyword("extends");
        self.write_space();
        self.emit_type_node_in_extends(node.extends_type(self.ast));
        self.write_space();
        self.write_punctuation("?");
        self.write_space();
        self.emit_type_node_outside_extends(node.true_type(self.ast));
        self.write_space();
        self.write_punctuation(":");
        self.write_space();
        self.emit_type_node_outside_extends(node.false_type(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2091 emitInferTypeParameter
    pub(crate) fn emit_infer_type_parameter(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_binding_identifier(node.name(self.ast));
        if node.constraint(self.ast).is_some() {
            self.write_space();
            self.write_keyword("extends");
            self.write_space();
            self.emit_type_node_in_extends(node.constraint(self.ast));
        }
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2103 emitInferType
    pub(crate) fn emit_infer_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_keyword("infer");
        self.write_space();
        self.emit_infer_type_parameter(node.type_parameter(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2111 emitParenthesizedType
    pub(crate) fn emit_parenthesized_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("(");
        self.emit_type_node_outside_extends(node.type_(self.ast));
        self.write_punctuation(")");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2119 emitThisType
    pub(crate) fn emit_this_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_keyword("this");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2125 emitTypeOperator
    pub(crate) fn emit_type_operator(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            node.operator(self.ast),
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        let precedence = if node.operator(self.ast) == SyntaxKind::ReadonlyKeyword {
            TypePrecedence::POSTFIX
        } else {
            TypePrecedence::TYPE_OPERATOR
        };
        self.emit_type_node(node.type_(self.ast), precedence);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2133 emitIndexedAccessType
    pub(crate) fn emit_indexed_access_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_postfix_type_operand(node.object_type(self.ast), node);
        self.write_punctuation("[");
        self.emit_type_node_outside_extends(node.index_type(self.ast));
        self.write_punctuation("]");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2142 emitMappedTypeParameter
    pub(crate) fn emit_mapped_type_parameter(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_binding_identifier(node.name(self.ast));
        self.write_space();
        self.write_keyword("in");
        self.write_space();
        self.emit_type_node_outside_extends(node.constraint(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2152 emitMappedType
    pub(crate) fn emit_mapped_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        let single_line = self.should_emit_on_single_line(node);
        self.write_punctuation("{");
        if single_line {
            self.write_space();
        } else {
            self.write_line();
            self.increase_indent();
        }
        let readonly_token = node.readonly_token(self.ast);
        if readonly_token.is_some() {
            self.emit_token_node(readonly_token);
            if readonly_token.kind(self.ast) != SyntaxKind::ReadonlyKeyword {
                self.write_keyword("readonly");
            }
            self.write_space();
        }
        self.write_punctuation("[");
        self.emit_mapped_type_parameter(node.type_parameter(self.ast));
        if node.name_type(self.ast).is_some() {
            self.write_space();
            self.write_keyword("as");
            self.write_space();
            self.emit_type_node_outside_extends(node.name_type(self.ast));
        }
        self.write_punctuation("]");
        let question_token = node.question_token(self.ast);
        if question_token.is_some() {
            self.emit_punctuation_node(question_token);
            if question_token.kind(self.ast) != SyntaxKind::QuestionToken {
                self.write_punctuation("?");
            }
        }
        if node.type_(self.ast).is_some() {
            self.write_punctuation(":");
            self.write_space();
            self.emit_type_node_outside_extends(node.type_(self.ast));
        }
        self.write_trailing_semicolon();
        let members = node.member_list(self.ast);
        if members.is_some() && !members.nodes(self.ast).is_empty() {
            if single_line {
                self.write_space();
            } else {
                self.write_line();
            }
            self.emit_list(
                Printer::emit_type_element,
                node,
                members,
                ListFormat::PRESERVE_LINES,
            );
        }
        if single_line {
            self.write_space();
        } else {
            self.write_line();
            self.decrease_indent();
        }
        self.write_punctuation("}");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2210 emitLiteralType
    pub(crate) fn emit_literal_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_expression(node.literal(self.ast), OperatorPrecedence::COMMA);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2216 emitTemplateTypeSpan
    pub(crate) fn emit_template_type_span(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_type_node_outside_extends(node.type_(self.ast));
        self.emit_template_middle_tail(node.literal(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2223 emitTemplateTypeSpanNode
    pub(crate) fn emit_template_type_span_node(&mut self, node: Node) {
        self.emit_template_type_span(node);
    }

    // Go: printer/printer.go:2227 emitTemplateType
    pub(crate) fn emit_template_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_template_head(node.head(self.ast));
        self.emit_list(
            Printer::emit_template_type_span_node,
            node,
            node.template_spans(self.ast),
            ListFormat::TEMPLATE_EXPRESSION_SPANS,
        );
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2234 emitImportTypeNodeAttributes
    pub(crate) fn emit_import_type_node_attributes(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("{");
        self.write_space();
        self.write_keyword(if node.token(self.ast) == SyntaxKind::AssertKeyword {
            "assert"
        } else {
            "with"
        });
        self.write_punctuation(":");
        self.write_space();
        // PORT: Go `node.AsImportAttributes().Attributes` is the NodeList
        // accessor `attribute_list` (the Go method `Attributes()` wins the
        // `attributes` name).
        self.emit_list(
            Printer::emit_import_attribute_node,
            node,
            node.attribute_list(self.ast),
            ListFormat::IMPORT_ATTRIBUTES,
        );
        self.write_space();
        self.write_punctuation("}");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2247 emitImportTypeNode
    pub(crate) fn emit_import_type_node(&mut self, node: Node) {
        let state = self.enter_node(node);
        if node.is_type_of(self.ast) {
            self.write_keyword("typeof");
            self.write_space();
        }
        self.write_keyword("import");
        self.write_punctuation("(");
        self.emit_type_node_outside_extends(node.argument(self.ast));
        if node.attributes(self.ast).is_some() {
            self.write_punctuation(",");
            self.write_space();
            self.emit_import_type_node_attributes(node.attributes(self.ast));
        }
        self.write_punctuation(")");
        if node.qualifier(self.ast).is_some() {
            self.write_punctuation(".");
            self.emit_entity_name(node.qualifier(self.ast));
        }
        self.emit_type_arguments(node, node.type_argument_list(self.ast));
        self.exit_node(node, state);
    }

    // emits a Type node in the `extends` clause of a ConditionalType
    // Go: printer/printer.go:2271 emitTypeNodeInExtends
    pub(crate) fn emit_type_node_in_extends(&mut self, node: Node) {
        let saved_in_extends = self.in_extends;
        self.in_extends = true;
        self.emit_type_node_preserving_extends(node, TypePrecedence::LOWEST);
        self.in_extends = saved_in_extends;
    }

    // emits a Type node not in the `extends` clause of a ConditionalType or InferType
    // Go: printer/printer.go:2279 emitTypeNodeOutsideExtends
    pub(crate) fn emit_type_node_outside_extends(&mut self, node: Node) {
        let saved_in_extends = self.in_extends;
        self.in_extends = false;
        self.emit_type_node_preserving_extends(node, TypePrecedence::LOWEST);
        self.in_extends = saved_in_extends;
    }

    // emits a Type node preserving whether or not we are currently in the `extends` clause of a ConditionalType or InferType
    // Go: printer/printer.go:2287 emitTypeNodePreservingExtends
    pub(crate) fn emit_type_node_preserving_extends(
        &mut self,
        node: Node,
        precedence: TypePrecedence,
    ) {
        self.emit_type_node(node, precedence);
    }

    // Go: printer/printer.go:2291 emitTypeNode
    pub(crate) fn emit_type_node(&mut self, node: Node, mut precedence: TypePrecedence) {
        if self.in_extends && precedence <= TypePrecedence::CONDITIONAL {
            // in the `extends` clause of a ConditionalType or InferType, a ConditionalType must be parenthesized
            precedence = TypePrecedence::FUNCTION;
        }

        let saved_in_extends = self.in_extends;
        // PERF: printfast1. One kind read for the precedence and the switch
        // (Go reads the `Kind` field twice).
        let kind = node.kind(self.ast);
        let parens = type_node_precedence_of_kind(self.ast, node, kind) < precedence;
        if parens {
            self.in_extends = false;
            self.write_punctuation("(");
        }

        match kind {
            // Keyword Types
            SyntaxKind::AnyKeyword
            | SyntaxKind::UnknownKeyword
            | SyntaxKind::NumberKeyword
            | SyntaxKind::BigIntKeyword
            | SyntaxKind::ObjectKeyword
            | SyntaxKind::BooleanKeyword
            | SyntaxKind::StringKeyword
            | SyntaxKind::SymbolKeyword
            | SyntaxKind::VoidKeyword
            | SyntaxKind::UndefinedKeyword
            | SyntaxKind::NeverKeyword
            | SyntaxKind::IntrinsicKeyword => self.emit_keyword_type_node(node),

            // Types
            SyntaxKind::TypePredicate => self.emit_type_predicate(node),
            SyntaxKind::TypeReference => self.emit_type_reference(node),
            SyntaxKind::FunctionType => self.emit_function_type(node),
            SyntaxKind::ConstructorType => self.emit_constructor_type(node),
            SyntaxKind::TypeQuery => self.emit_type_query(node),
            SyntaxKind::TypeLiteral => self.emit_type_literal(node),
            SyntaxKind::ArrayType => self.emit_array_type(node),
            SyntaxKind::TupleType => self.emit_tuple_type(node),
            SyntaxKind::OptionalType => self.emit_optional_type(node),
            SyntaxKind::RestType => self.emit_rest_type(node),
            SyntaxKind::UnionType => self.emit_union_type(node),
            SyntaxKind::IntersectionType => self.emit_intersection_type(node),
            SyntaxKind::ConditionalType => self.emit_conditional_type(node),
            SyntaxKind::InferType => self.emit_infer_type(node),
            SyntaxKind::ParenthesizedType => self.emit_parenthesized_type(node),
            SyntaxKind::ThisType => self.emit_this_type(node),
            SyntaxKind::TypeOperator => self.emit_type_operator(node),
            SyntaxKind::IndexedAccessType => self.emit_indexed_access_type(node),
            SyntaxKind::MappedType => self.emit_mapped_type(node),
            SyntaxKind::LiteralType => self.emit_literal_type(node),
            SyntaxKind::NamedTupleMember => self.emit_named_tuple_member(node),
            SyntaxKind::TemplateLiteralType => self.emit_template_type(node),
            SyntaxKind::TemplateLiteralTypeSpan => self.emit_template_type_span(node),
            SyntaxKind::ImportType => self.emit_import_type_node(node),

            SyntaxKind::PropertyAccessExpression => {
                // Occurs in pseudo-types such as `f<T>.C`, where `f` is a generic function and `C` is a local type
                self.emit_property_access_expression(node);
            }
            SyntaxKind::ExpressionWithTypeArguments => {
                // !!! Should this actually be considered a type?
                self.emit_expression_with_type_arguments(node);
            }

            SyntaxKind::JsDocAllType => self.emit_js_doc_all_type(node),
            SyntaxKind::JsDocNonNullableType => self.emit_js_doc_non_nullable_type(node),
            SyntaxKind::JsDocNullableType => self.emit_js_doc_nullable_type(node),
            SyntaxKind::JsDocOptionalType => self.emit_js_doc_optional_type(node),
            SyntaxKind::JsDocVariadicType => self.emit_js_doc_variadic_type(node),

            _ => panic!("unhandled TypeNode: {}", kind_string(kind)),
        }

        if parens {
            self.write_punctuation(")");
        }

        self.in_extends = saved_in_extends;
    }

    //
    // Binding patterns
    //

    // Go: printer/printer.go:2403 emitObjectBindingPattern
    pub(crate) fn emit_object_binding_pattern(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("{");
        self.emit_list(
            Printer::emit_binding_element_node,
            node,
            node.element_list(self.ast),
            ListFormat::OBJECT_BINDING_PATTERN_ELEMENTS,
        );
        self.write_punctuation("}");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2411 emitArrayBindingPattern
    pub(crate) fn emit_array_binding_pattern(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("[");
        self.emit_list(
            Printer::emit_binding_element_node,
            node,
            node.element_list(self.ast),
            ListFormat::ARRAY_BINDING_PATTERN_ELEMENTS,
        );
        self.write_punctuation("]");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2419 emitBindingElement
    pub(crate) fn emit_binding_element(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token_node(node.dot_dot_dot_token(self.ast));
        if node.property_name(self.ast).is_some() {
            self.emit_property_name(node.property_name(self.ast));
            self.write_punctuation(":");
            self.write_space();
        }
        // Old parser used `OmittedExpression` as a substitute for `Elision`. New parser uses a `BindingElement` with nil members
        let name = node.name(self.ast);
        if name.is_some() {
            self.emit_binding_name(name);
            self.emit_initializer(
                node.initializer(self.ast),
                node.name(self.ast).end(self.ast),
                node,
            );
        }
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2435 emitBindingElementNode
    pub(crate) fn emit_binding_element_node(&mut self, node: Node) {
        self.emit_binding_element(node);
    }

    // Go: printer/printer.go:2439 emitJSDocAllType
    pub(crate) fn emit_js_doc_all_type(&mut self, node: Node) {
        self.emit_keyword_node(node);
    }

    // Go: printer/printer.go:2443 emitJSDocNonNullableType
    pub(crate) fn emit_js_doc_non_nullable_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("!");
        self.emit_type_node(node.type_(self.ast), TypePrecedence::NON_ARRAY);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2450 emitJSDocNullableType
    pub(crate) fn emit_js_doc_nullable_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("?");
        self.emit_type_node(node.type_(self.ast), TypePrecedence::NON_ARRAY);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2457 emitJSDocOptionalType
    pub(crate) fn emit_js_doc_optional_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_type_node(node.type_(self.ast), TypePrecedence::JS_DOC);
        self.write_punctuation("=");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:2464 emitJSDocVariadicType
    pub(crate) fn emit_js_doc_variadic_type(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("...");
        self.emit_type_node(node.type_(self.ast), TypePrecedence::JS_DOC);
        self.exit_node(node, state);
    }
}
