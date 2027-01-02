//! Enum types and enum member values.

use crate::jsnum::Number;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:24447 getDeclaredTypeOfEnum
    pub fn get_declared_type_of_enum(&mut self, symbol: SymbolId) -> TypeId {
        if !(self.declared_type_links.get(symbol).declared_type.is_some()) {
            let mut member_type_list = Vec::new();
            for &declaration in self.sym(symbol).declarations.clone().iter() {
                if declaration.kind(self.ast) == SyntaxKind::EnumDeclaration {
                    for member in declaration.members(self.ast) {
                        if !has_dynamic_name(self.ast, member) {
                            let member_symbol = self.get_symbol_of_declaration(member);
                            let value = if self.out_of_work() {
                                None
                            } else {
                                self.get_enum_member_value(member).value
                            };
                            let member_type = if let Some(value) = value {
                                self.get_enum_literal_type(value, symbol, member_symbol)
                            } else {
                                self.create_computed_enum_type(member_symbol)
                            };
                            let fresh = self.get_fresh_type_of_literal_type(member_type);
                            self.declared_type_links.get(member_symbol).declared_type = fresh;
                            member_type_list.push(member_type);
                        }
                    }
                }
            }
            let enum_type = if member_type_list.len() != 0 {
                self.get_union_type_ex(
                    &member_type_list,
                    UnionReduction::LITERAL,
                    Some(Rc::new(TypeAlias {
                        symbol,
                        type_arguments: Vec::new(),
                    })),
                    TypeId::NIL, /*origin*/
                )
            } else {
                self.create_computed_enum_type(symbol)
            };
            if self.ty(enum_type).flags.intersects(TypeFlags::UNION) {
                let ty = self.ty_mut(enum_type);
                ty.flags |= TypeFlags::ENUM_LITERAL;
                ty.symbol = symbol;
            }
            self.declared_type_links.get(symbol).declared_type = enum_type;
        }
        self.declared_type_links.get(symbol).declared_type
    }

    // Go: checker/checker.go:24484 getEnumMemberValue
    pub fn get_enum_member_value(&mut self, node: Node) -> EvaluatorResult {
        self.compute_enum_member_values(node.parent(self.ast));
        self.enum_member_links.get(node).value.clone()
    }

    // Go: checker/checker.go:24489 createComputedEnumType
    pub fn create_computed_enum_type(&mut self, symbol: SymbolId) -> TypeId {
        let regular_type = self.new_literal_type(TypeFlags::ENUM, None, TypeId::NIL);
        self.ty_mut(regular_type).symbol = symbol;
        let fresh_type = self.new_literal_type(TypeFlags::ENUM, None, regular_type);
        self.ty_mut(fresh_type).symbol = symbol;
        self.ty_mut(regular_type).as_literal_type_mut().fresh_type = fresh_type;
        self.ty_mut(fresh_type).as_literal_type_mut().fresh_type = fresh_type;
        regular_type
    }

    // Go: checker/checker.go:24499 getDeclaredTypeOfEnumMember
    pub fn get_declared_type_of_enum_member(&mut self, symbol: SymbolId) -> TypeId {
        if !(self.declared_type_links.get(symbol).declared_type.is_some()) {
            let parent = self.get_parent_of_symbol(symbol);
            let enum_type = self.get_declared_type_of_enum(parent);
            let links = self.declared_type_links.get(symbol);
            if links.declared_type.is_nil() {
                links.declared_type = enum_type;
            }
        }
        self.declared_type_links.get(symbol).declared_type
    }

    // Go: checker/checker.go:24510 computeEnumMemberValues
    pub fn compute_enum_member_values(&mut self, node: Node) {
        let node_links = self.node_links.get(node);
        if !(node_links
            .flags
            .intersects(NodeCheckFlags::ENUM_VALUES_COMPUTED))
        {
            node_links.flags |= NodeCheckFlags::ENUM_VALUES_COMPUTED;
            let mut auto_value: Option<Number> = Some(Number::new(0.0));
            let mut previous = Node::NIL;
            for member in node.members(self.ast) {
                let result = self.compute_enum_member_value(member, auto_value, previous);
                let number_value = match &result.value {
                    Some(LiteralValue::Number(value)) => Some(*value),
                    _ => None,
                };
                self.enum_member_links.get(member).value = result;
                if let Some(value) = number_value {
                    let next_value = value + Number::new(1.0);
                    auto_value = Some(next_value);
                } else {
                    auto_value = None;
                }
                previous = member;
            }
        }
    }

    // Go: checker/checker.go:24530 computeEnumMemberValue
    pub fn compute_enum_member_value(
        &mut self,
        member: Node,
        auto_value: Option<Number>,
        previous: Node,
    ) -> EvaluatorResult {
        if is_computed_non_literal_name(self.ast, member.name(self.ast)) {
            self.error(
                member.name(self.ast),
                diag::Computed_property_names_are_not_allowed_in_enums,
                vec![],
            );
        } else if is_big_int_literal(self.ast, member.name(self.ast)) {
            self.error(
                member.name(self.ast),
                diag::An_enum_member_cannot_have_a_numeric_name,
                vec![],
            );
        } else {
            let text = get_text_of_property_name(self.ast, member.name(self.ast));
            if is_numeric_literal_name(&text) && !is_infinity_or_nan_string(&text) {
                self.error(
                    member.name(self.ast),
                    diag::An_enum_member_cannot_have_a_numeric_name,
                    vec![],
                );
            }
        }
        if member.initializer(self.ast).is_some() {
            return self.compute_constant_enum_member_value(member);
        }
        // In ambient non-const numeric enum declarations, enum members without initializers are
        // considered computed members (as opposed to having auto-incremented values).
        if member
            .parent(self.ast)
            .flags(self.ast)
            .intersects(NodeFlags::AMBIENT)
            && !is_enum_const(self.ast, member.parent(self.ast))
        {
            return new_result(None, false, false, false);
        }
        // If the member declaration specifies no value, the member is considered a constant enum member.
        // If the member is the first member in the enum declaration, it is assigned the value zero.
        // Otherwise, it is assigned the value of the immediately preceding member plus one, and an error
        // occurs if the immediately preceding member is not a constant enum member.
        let Some(auto_value) = auto_value else {
            self.error(
                member.name(self.ast),
                diag::Enum_member_must_have_initializer,
                vec![],
            );
            return new_result(None, false, false, false);
        };
        if self.compiler_options.get_isolated_modules()
            && previous.is_some()
            && previous.initializer(self.ast).is_some()
        {
            let prev_value = self.get_enum_member_value(previous);
            let prev_is_num = matches!(prev_value.value, Some(LiteralValue::Number(_)));
            if !prev_is_num || prev_value.resolved_other_files {
                self.error(
                    member.name(self.ast),
                    diag::Enum_member_following_a_non_literal_numeric_member_must_have_an_initializer_when_isolatedModules_is_enabled,
                    vec![],
                );
            }
        }
        new_result(Some(LiteralValue::Number(auto_value)), false, false, false)
    }

    // Go: checker/checker.go:24567 computeConstantEnumMemberValue
    pub fn compute_constant_enum_member_value(&mut self, member: Node) -> EvaluatorResult {
        let is_const_enum = is_enum_const(self.ast, member.parent(self.ast));
        let initializer = member.initializer(self.ast);
        let ev = self.evaluate.clone();
        let result = ev(self, initializer, member);
        if result.value.is_some() {
            if is_const_enum {
                if let Some(LiteralValue::Number(num_value)) = &result.value {
                    let num_value = *num_value;
                    if num_value.is_infinite() || num_value.is_nan() {
                        self.error(
                            initializer,
                            if num_value.is_nan() {
                                diag::X_const_enum_member_initializer_was_evaluated_to_disallowed_value_NaN
                            } else {
                                diag::X_const_enum_member_initializer_was_evaluated_to_a_non_finite_value
                            },
                            vec![],
                        );
                    }
                }
            }
            if self.compiler_options.get_isolated_modules() {
                if matches!(result.value, Some(LiteralValue::String(_)))
                    && !result.is_syntactically_string
                {
                    let member_name = format!(
                        "{}.{}",
                        member.parent(self.ast).name(self.ast).text(self.ast),
                        member.name(self.ast).text(self.ast)
                    );
                    self.error(
                        initializer,
                        diag::X_0_has_a_string_type_but_must_have_syntactically_recognizable_string_syntax_when_isolatedModules_is_enabled,
                        args![member_name],
                    );
                }
            }
        } else if is_const_enum {
            self.error(
                initializer,
                diag::X_const_enum_member_initializers_must_be_constant_expressions,
                vec![],
            );
        } else if member
            .parent(self.ast)
            .flags(self.ast)
            .intersects(NodeFlags::AMBIENT)
        {
            self.error(
                initializer,
                diag::In_ambient_enum_declarations_member_initializer_must_be_constant_expression,
                vec![],
            );
        } else {
            let source = self.check_expression(initializer);
            let number_type = self.number_type;
            self.check_type_assignable_to(
                source,
                number_type,
                initializer,
                Some(diag::Type_0_is_not_assignable_to_type_1_as_required_for_computed_enum_member_values),
            );
        }
        result
    }

    // Go: checker/checker.go:24596 evaluateEntity
    pub fn evaluate_entity(&mut self, expr: Node, location: Node) -> EvaluatorResult {
        match expr.kind(self.ast) {
            SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => {
                let symbol = self.resolve_entity_name(
                    expr,
                    SymbolFlags::VALUE,
                    true, /*ignoreErrors*/
                    false,
                    Node::NIL,
                );
                if symbol.is_nil() {
                    return new_result(None, false, false, false);
                }
                if expr.kind(self.ast) == SyntaxKind::Identifier {
                    if is_infinity_or_nan_string(expr.text(self.ast))
                        && (symbol
                            == self.get_global_symbol(
                                expr.text(self.ast),
                                SymbolFlags::VALUE,
                                None, /*diagnostic*/
                            ))
                    {
                        // Technically we resolved a global lib file here, but the decision to treat this as numeric
                        // is more predicated on the fact that the single-file resolution *didn't* resolve to a
                        // different meaning of `Infinity` or `NaN`. Transpilers handle this no problem.
                        return new_result(
                            Some(LiteralValue::Number(crate::jsnum::from_string(
                                expr.text(self.ast),
                            ))),
                            false,
                            false,
                            false,
                        );
                    }
                }
                if self.sym(symbol).flags.intersects(SymbolFlags::ENUM_MEMBER) {
                    if location.is_some() {
                        return self.evaluate_enum_member(expr, symbol, location);
                    }
                    let value_declaration = self.sym(symbol).value_declaration;
                    let value = self.get_enum_member_value(value_declaration);
                    self.spend_value(value.value.as_ref());
                    return value;
                }
                if self.is_constant_variable(symbol) {
                    let declaration = self.sym(symbol).value_declaration;
                    if declaration.is_some()
                        && is_variable_declaration(self.ast, declaration)
                        && declaration.type_(self.ast).is_nil()
                        && declaration.initializer(self.ast).is_some()
                        && (location.is_nil()
                            || declaration != location
                                && self.is_block_scoped_name_declared_before_use(
                                    declaration,
                                    location,
                                ))
                    {
                        let ev = self.evaluate.clone();
                        let result = ev(self, declaration.initializer(self.ast), declaration);
                        if location.is_some()
                            && get_source_file_of_node(self.ast, location)
                                != get_source_file_of_node(self.ast, declaration)
                        {
                            return new_result(result.value, false, true, true);
                        }
                        return new_result(
                            result.value,
                            result.is_syntactically_string,
                            result.resolved_other_files,
                            true, /*hasExternalReferences*/
                        );
                    }
                }
                new_result(None, false, false, false)
            }
            SyntaxKind::ElementAccessExpression => {
                let root = expr.expression(self.ast);
                if is_entity_name_expression(self.ast, root)
                    && is_string_literal_like(self.ast, expr.argument_expression(self.ast))
                {
                    let root_symbol = self.resolve_entity_name(
                        root,
                        SymbolFlags::VALUE,
                        true, /*ignoreErrors*/
                        false,
                        Node::NIL,
                    );
                    if root_symbol.is_some()
                        && self.sym(root_symbol).flags.intersects(SymbolFlags::ENUM)
                    {
                        let name = expr.argument_expression(self.ast).text(self.ast);
                        let exports = self.sym(root_symbol).exports;
                        let member = self.symbols.get_text(&self.ast.names, exports, name);
                        if member.is_some() {
                            if location.is_some() {
                                return self.evaluate_enum_member(expr, member, location);
                            }
                            let value_declaration = self.sym(member).value_declaration;
                            let value = self.get_enum_member_value(value_declaration);
                            self.spend_value(value.value.as_ref());
                            return value;
                        }
                    }
                }
                new_result(None, false, false, false)
            }
            _ => panic!("Unhandled case in evaluateEntity"),
        }
    }

    // Go: checker/checker.go:24649 evaluateEnumMember
    pub fn evaluate_enum_member(
        &mut self,
        expr: Node,
        symbol: SymbolId,
        location: Node,
    ) -> EvaluatorResult {
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() || declaration == location {
            let symbol_string = self.symbol_to_string(symbol);
            self.error(
                expr,
                diag::Property_0_is_used_before_being_assigned,
                args![symbol_string],
            );
            return new_result(None, false, false, false);
        }
        if !self.is_block_scoped_name_declared_before_use(declaration, location) {
            self.error(
                expr,
                diag::A_member_initializer_in_a_enum_declaration_cannot_reference_members_declared_after_it_including_members_defined_in_other_enums,
                vec![],
            );
            return new_result(
                Some(LiteralValue::Number(Number::new(0.0))),
                false,
                false,
                false,
            );
        }
        let value = self.get_enum_member_value(declaration);
        self.spend_value(value.value.as_ref());
        if location.parent(self.ast) != declaration.parent(self.ast) {
            return new_result(
                value.value,
                value.is_syntactically_string,
                value.resolved_other_files,
                true, /*hasExternalReferences*/
            );
        }
        value
    }
}
