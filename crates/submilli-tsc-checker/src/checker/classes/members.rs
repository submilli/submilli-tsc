//! Class members: methods, constructors, accessors, static blocks and property
//! initialization.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:2866 checkMethodDeclaration
    pub fn check_method_declaration(&mut self, node: Node) {
        // Grammar checking
        if !self.check_grammar_method(node) {
            self.check_grammar_computed_property_name(node.name(self.ast));
            if is_method_declaration(self.ast, node)
                && node.asterisk_token(self.ast).is_some()
                && is_identifier(self.ast, node.name(self.ast))
                && node.name(self.ast).text(self.ast) == "constructor"
            {
                self.error(
                    node.name(self.ast),
                    diag::Class_constructor_may_not_be_a_generator,
                    args![],
                );
            }
        }
        // Grammar checking for modifiers is done inside the function checkGrammarFunctionLikeDeclaration
        self.check_function_or_method_declaration(node);
        // method signatures already report "implementation not allowed in ambient context" elsewhere
        if has_syntactic_modifier(self.ast, node, ModifierFlags::ABSTRACT)
            && is_method_declaration(self.ast, node)
            && node.body(self.ast).is_some()
        {
            self.error(
                node,
                diag::Method_0_cannot_have_an_implementation_because_it_is_marked_abstract,
                args![declaration_name_to_string(self.ast, node.name(self.ast))],
            );
        }
        // Private named methods are only allowed in class declarations
        if is_private_identifier(self.ast, node.name(self.ast))
            && get_containing_class(self.ast, node).is_nil()
        {
            self.error(
                node,
                diag::Private_identifiers_are_not_allowed_outside_class_bodies,
                args![],
            );
        }
    }

    // Go: checker/checker.go:2887 checkClassStaticBlockDeclaration
    pub fn check_class_static_block_declaration(&mut self, node: Node) {
        // Grammar checking
        self.check_grammar_modifiers(node);
        node.for_each_child(self.ast, &mut |child: Node| {
            self.check_source_element(child)
        });
        if self.symbols.len(node.locals(self.ast)) != 0 {
            self.register_for_unused_identifiers_check(node);
        }
    }

    // Go: checker/checker.go:2896 checkConstructorDeclaration
    pub fn check_constructor_declaration(&mut self, node: Node) {
        // Grammar check on signature of constructor and modifier of the constructor is done in checkSignatureDeclaration function.
        self.check_signature_declaration(node);
        // Grammar check for checking only related to constructorDeclaration
        if !self.check_grammar_constructor_type_parameters(node) {
            self.check_grammar_constructor_type_annotation(node);
        }
        self.check_source_element(node.body(self.ast));
        let symbol = self.get_symbol_of_declaration(node);
        self.check_function_or_constructor_symbol(symbol);
        // exit early in the case of signature - super checks are not relevant to them
        if node_is_missing(self.ast, node.body(self.ast)) {
            return;
        }
        // TS 1.0 spec (April 2014): 8.3.2
        // Constructors of classes with no extends clause may not contain super calls, whereas
        // constructors of derived classes must contain at least one super call somewhere in their function body.
        let containing_class_decl = node.parent(self.ast);
        if get_class_extends_heritage_element(self.ast, containing_class_decl).is_nil() {
            return;
        }
        let class_extends_null = self.class_declaration_extends_null(containing_class_decl);
        let super_call = self.find_first_super_call(node.body(self.ast));
        if super_call.is_some() {
            if class_extends_null {
                self.error(
                    super_call,
                    diag::A_constructor_cannot_contain_a_super_call_when_its_class_extends_null,
                    args![],
                );
            }
            // A super call must be root-level in a constructor if both of the following are true:
            // - The containing class is a derived class.
            // - The constructor declares parameter properties
            //   or the containing class declares instance member variables with initializers.
            let super_call_should_be_root_level = !self.emit_standard_class_fields
                && (node.parent(self.ast).members(self.ast).iter().any(|n| {
                    is_instance_property_with_initializer_or_private_identifier_property(
                        self.ast, n,
                    )
                }) || node.parameters(self.ast).iter().any(|p: Node| {
                    has_syntactic_modifier(self.ast, p, ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
                }));
            if super_call_should_be_root_level {
                // Until we have better flow analysis, it is an error to place the super call within any kind of block or conditional
                // See GH #8277
                if !super_call_is_root_level_in_constructor(
                    self.ast,
                    super_call,
                    node.body(self.ast),
                ) {
                    self.error(
                        super_call,
                        diag::A_super_call_must_be_a_root_level_statement_within_a_constructor_of_a_derived_class_that_contains_initialized_properties_parameter_properties_or_private_identifiers,
                        args![],
                    );
                } else {
                    let mut super_call_statement = Node::NIL;
                    for statement in node.body(self.ast).statements(self.ast) {
                        if is_expression_statement(self.ast, statement)
                            && is_super_call(
                                self.ast,
                                skip_outer_expressions(
                                    self.ast,
                                    statement.expression(self.ast),
                                    OuterExpressionKinds::OEK_ALL,
                                ),
                            )
                        {
                            super_call_statement = statement;
                            break;
                        }
                        if node_immediately_references_super_or_this(self.ast, statement) {
                            break;
                        }
                    }
                    // Until we have better flow analysis, it is an error to place the super call within any kind of block or conditional
                    // See GH #8277
                    if super_call_statement.is_nil() {
                        self.error(
                            node,
                            diag::A_super_call_must_be_the_first_statement_in_the_constructor_to_refer_to_super_or_this_when_a_derived_class_contains_initialized_properties_parameter_properties_or_private_identifiers,
                            args![],
                        );
                    }
                }
            }
        } else if !class_extends_null {
            self.error(
                node,
                diag::Constructors_for_derived_classes_must_contain_a_super_call,
                args![],
            );
        }
    }

    // Go: checker/checker.go:2961 findFirstSuperCall
    pub fn find_first_super_call(&self, node: Node) -> Node {
        fn visit(ast: &Ast, node: Node, super_call: &mut Node) -> bool {
            if is_super_call(ast, node) {
                *super_call = node;
                return true;
            }
            if is_function_like(ast, node) {
                return false;
            }
            node.for_each_child(ast, &mut |child: Node| visit(ast, child, super_call))
        }
        let mut super_call = Node::NIL;
        visit(self.ast, node, &mut super_call);
        super_call
    }
}

// Go: checker/checker.go:2978 isInstancePropertyWithInitializerOrPrivateIdentifierProperty
pub fn is_instance_property_with_initializer_or_private_identifier_property(
    ast: &Ast,
    n: Node,
) -> bool {
    is_private_identifier_class_element_declaration(ast, n)
        || is_property_declaration(ast, n) && !is_static(ast, n) && n.initializer(ast).is_some()
}

// Go: checker/checker.go:2982 superCallIsRootLevelInConstructor
pub fn super_call_is_root_level_in_constructor(ast: &Ast, super_call: Node, body: Node) -> bool {
    let super_call_parent = walk_up_parenthesized_expressions(ast, super_call.parent(ast));
    is_expression_statement(ast, super_call_parent) && super_call_parent.parent(ast) == body
}

// Go: checker/checker.go:2987 nodeImmediatelyReferencesSuperOrThis
pub fn node_immediately_references_super_or_this(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::SuperKeyword | SyntaxKind::ThisKeyword => return true,
        SyntaxKind::ArrowFunction
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::PropertyDeclaration => return false,
        SyntaxKind::Block => match node.parent(ast).kind(ast) {
            SyntaxKind::Constructor
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => return false,
            _ => {}
        },
        _ => {}
    }
    node.for_each_child(ast, &mut |child: Node| {
        node_immediately_references_super_or_this(ast, child)
    })
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:3002 checkAccessorDeclaration
    pub fn check_accessor_declaration(&mut self, node: Node) {
        // Grammar checking accessors
        if !self.check_grammar_function_like_declaration(node) && !self.check_grammar_accessor(node)
        {
            self.check_grammar_computed_property_name(node.name(self.ast));
        }
        let name = node.name(self.ast);
        if is_identifier(self.ast, name)
            && name.text(self.ast) == "constructor"
            && is_class_like(self.ast, node.parent(self.ast))
        {
            self.error(
                node.name(self.ast),
                diag::Class_constructor_may_not_be_an_accessor,
                args![],
            );
        }
        self.check_signature_declaration(node);
        if is_get_accessor_declaration(self.ast, node) {
            if !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                && node_is_present(self.ast, node.body(self.ast))
                && node
                    .flags(self.ast)
                    .intersects(NodeFlags::HAS_IMPLICIT_RETURN)
            {
                if !node
                    .flags(self.ast)
                    .intersects(NodeFlags::HAS_EXPLICIT_RETURN)
                {
                    self.error(name, diag::A_get_accessor_must_return_a_value, args![]);
                }
            }
        }
        // Do not use hasDynamicName here, because that returns false for well known symbols.
        // We want to perform checkComputedPropertyName for all computed properties, including
        // well known symbols.
        if is_computed_property_name(self.ast, name) {
            self.check_computed_property_name(name);
        }
        if self.has_bindable_name(node) {
            // TypeScript 1.0 spec (April 2014): 8.4.3
            // Accessors for the same member name must specify the same accessibility.
            let symbol = self.get_symbol_of_declaration(node);
            let getter =
                get_declaration_of_kind(self.ast, &self.symbols, symbol, SyntaxKind::GetAccessor);
            let setter =
                get_declaration_of_kind(self.ast, &self.symbols, symbol, SyntaxKind::SetAccessor);
            if getter.is_some()
                && setter.is_some()
                && !self
                    .node_links
                    .get(getter)
                    .flags
                    .intersects(NodeCheckFlags::TYPE_CHECKED)
            {
                self.node_links.get(getter).flags |= NodeCheckFlags::TYPE_CHECKED;
                let getter_flags = getter.modifier_flags(self.ast);
                let setter_flags = setter.modifier_flags(self.ast);
                if (getter_flags & ModifierFlags::ABSTRACT)
                    != (setter_flags & ModifierFlags::ABSTRACT)
                {
                    self.error(
                        getter.name(self.ast),
                        diag::Accessors_must_both_be_abstract_or_non_abstract,
                        args![],
                    );
                    self.error(
                        setter.name(self.ast),
                        diag::Accessors_must_both_be_abstract_or_non_abstract,
                        args![],
                    );
                }
                if (getter_flags.intersects(ModifierFlags::PROTECTED)
                    && !setter_flags.intersects(ModifierFlags::PROTECTED | ModifierFlags::PRIVATE))
                    || (getter_flags.intersects(ModifierFlags::PRIVATE)
                        && !setter_flags.intersects(ModifierFlags::PRIVATE))
                {
                    self.error(
                        getter.name(self.ast),
                        diag::A_get_accessor_must_be_at_least_as_accessible_as_the_setter,
                        args![],
                    );
                    self.error(
                        setter.name(self.ast),
                        diag::A_get_accessor_must_be_at_least_as_accessible_as_the_setter,
                        args![],
                    );
                }
            }
        }
        let accessor_symbol = self.get_symbol_of_declaration(node);
        let return_type = self.get_type_of_accessors(accessor_symbol);
        if node.kind(self.ast) == SyntaxKind::GetAccessor {
            self.check_all_code_paths_in_non_void_function_return_or_throw(node, return_type);
        }
        self.check_source_element(node.body(self.ast));
    }
}

// Go: ast/utilities.go:4351 IsPotentiallyExecutableNode
/// `is_potentially_executable_node(node)` with `kind`, the kind of `node`
/// that the caller read.
// PERF: chkport1 item 9. The ast function reads the kind up to five times.
pub(crate) fn is_potentially_executable_kind(ast: &Ast, node: Node, kind: SyntaxKind) -> bool {
    if (SyntaxKind::FIRST_STATEMENT as u16) <= (kind as u16)
        && (kind as u16) <= (SyntaxKind::LAST_STATEMENT as u16)
    {
        if kind == SyntaxKind::VariableStatement {
            let declaration_list = node.declaration_list(ast);
            if get_combined_node_flags(ast, declaration_list).intersects(NodeFlags::BLOCK_SCOPED) {
                return true;
            }
            return declaration_list
                .declarations(ast)
                .nodes(ast)
                .iter()
                .any(|d| d.initializer(ast).is_some());
        }
        return true;
    }
    matches!(
        kind,
        SyntaxKind::ClassDeclaration | SyntaxKind::EnumDeclaration | SyntaxKind::ModuleDeclaration
    )
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:5036 checkPropertyInitialization
    pub fn check_property_initialization(&mut self, node: Node) {
        if !self.strict_null_checks
            || !self.strict_property_initialization
            || node.flags(self.ast).intersects(NodeFlags::AMBIENT)
        {
            return;
        }
        let constructor = find_constructor_declaration(self.ast, node);
        for member in node.members(self.ast) {
            if member
                .modifier_flags(self.ast)
                .intersects(ModifierFlags::AMBIENT)
            {
                continue;
            }
            if !is_static(self.ast, member) && self.is_property_without_initializer(member) {
                let prop_name = member.name(self.ast);
                if is_identifier(self.ast, prop_name)
                    || is_private_identifier(self.ast, prop_name)
                    || is_computed_property_name(self.ast, prop_name)
                {
                    let member_symbol = self.get_symbol_of_declaration(member);
                    let t = self.get_type_of_symbol(member_symbol);
                    if !(self.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
                        || self.contains_undefined_type(t))
                    {
                        if constructor.is_nil()
                            || !self.is_property_initialized_in_constructor(
                                prop_name,
                                t,
                                constructor,
                            )
                        {
                            self.error(
                                member.name(self.ast),
                                diag::Property_0_has_no_initializer_and_is_not_definitely_assigned_in_the_constructor,
                                args![declaration_name_to_string(self.ast, prop_name)],
                            );
                        }
                    }
                }
            }
        }
    }

    // Go: checker/checker.go:5059 isPropertyWithoutInitializer
    pub fn is_property_without_initializer(&self, node: Node) -> bool {
        is_property_declaration(self.ast, node)
            && !has_abstract_modifier(self.ast, node)
            && !is_exclamation_token(self.ast, node.postfix_token(self.ast))
            && node.initializer(self.ast).is_nil()
    }

    // Go: checker/checker.go:5063 isPropertyInitializedInStaticBlocks
    pub fn is_property_initialized_in_static_blocks(
        &mut self,
        prop_name: Node,
        prop_type: TypeId,
        static_blocks: &[Node],
        start_pos: i32,
        end_pos: i32,
    ) -> bool {
        for &static_block in static_blocks {
            // static block must be within the provided range as they are evaluated in document order (unlike constructors)
            if static_block.pos(self.ast) >= start_pos && static_block.pos(self.ast) <= end_pos {
                let this_keyword = self.factory.new_keyword_expression(SyntaxKind::ThisKeyword);
                let reference = self.factory.new_property_access_expression(
                    this_keyword,
                    Node::NIL,
                    prop_name,
                    NodeFlags::NONE,
                );
                set_node_parent(self.ast, reference.expression(self.ast), reference);
                set_node_parent(self.ast, reference, static_block);
                set_node_flow_node(self.ast, reference, static_block.return_flow_node(self.ast));
                let optional_type = self.get_optional_type(prop_type, false);
                let flow_type = self.get_flow_type_of_reference_ex(
                    reference,
                    prop_type,
                    optional_type,
                    Node::NIL,
                    FlowNodeId::NIL,
                );
                if !self.contains_undefined_type(flow_type) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/checker.go:5080 isPropertyInitializedInConstructor
    pub fn is_property_initialized_in_constructor(
        &mut self,
        prop_name: Node,
        prop_type: TypeId,
        constructor: Node,
    ) -> bool {
        let reference = if is_computed_property_name(self.ast, prop_name) {
            let this_keyword = self.factory.new_keyword_expression(SyntaxKind::ThisKeyword);
            self.factory.new_element_access_expression(
                this_keyword,
                Node::NIL,
                prop_name.expression(self.ast),
                NodeFlags::NONE,
            )
        } else {
            let this_keyword = self.factory.new_keyword_expression(SyntaxKind::ThisKeyword);
            self.factory.new_property_access_expression(
                this_keyword,
                Node::NIL,
                prop_name,
                NodeFlags::NONE,
            )
        };
        set_node_parent(self.ast, reference.expression(self.ast), reference);
        set_node_parent(self.ast, reference, constructor);
        set_node_flow_node(self.ast, reference, constructor.return_flow_node(self.ast));
        let optional_type = self.get_optional_type(prop_type, false);
        let flow_type = self.get_flow_type_of_reference_ex(
            reference,
            prop_type,
            optional_type,
            Node::NIL,
            FlowNodeId::NIL,
        );
        !self.contains_undefined_type(flow_type)
    }
}
