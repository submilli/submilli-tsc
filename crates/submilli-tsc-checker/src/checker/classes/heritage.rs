//! Class and interface declarations: base types, overrides, inherited properties,
//! index constraints and duplicate index signatures.

use crate::checker::profile::{IndexConstrained, IndexConstraintSite, StaticSide};
use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:4331 checkClassDeclaration
    pub fn check_class_declaration(&mut self, node: Node) {
        if node.name(self.ast).is_nil()
            && !has_syntactic_modifier(self.ast, node, ModifierFlags::DEFAULT)
        {
            self.grammar_error_on_first_token(
                node,
                diag::A_class_declaration_without_the_default_modifier_must_have_a_name,
                args![],
            );
        }
        self.check_class_like_declaration(node);
        self.check_source_elements(node.members(self.ast));
        self.register_for_unused_identifiers_check(node);
    }

    // Go: checker/checker.go:4359 checkClassLikeDeclaration
    pub fn check_class_like_declaration(&mut self, node: Node) {
        self.check_grammar_class_like_declaration(node);
        self.check_collisions_for_declaration_name(node, node.name(self.ast));
        self.check_type_parameters(node.type_parameters(self.ast));
        self.check_exports_on_merged_declarations(node);
        let symbol = self.get_symbol_of_declaration(node);
        let class_type = self.get_declared_type_of_symbol(symbol);
        let type_with_this = self.get_type_with_this_argument(class_type, TypeId::NIL, false);
        let static_type = self.get_type_of_symbol(symbol);
        self.check_type_parameter_lists_identical(symbol);
        self.check_function_or_constructor_symbol(symbol);
        self.check_object_type_for_duplicate_declarations(node, true /*checkPrivateNames*/);

        // Only check for reserved static identifiers on non-ambient context.
        let node_in_ambient_context = node.flags(self.ast).intersects(NodeFlags::AMBIENT);
        if !node_in_ambient_context {
            self.check_class_for_static_property_name_conflicts(node);
        }

        let base_type_node = get_class_extends_heritage_element(self.ast, node);
        if base_type_node.is_some() {
            self.check_source_elements(base_type_node.type_arguments(self.ast));
            let base_types = self.get_base_types(class_type);
            if !base_types.is_empty() {
                let base_type = base_types[0];
                let base_constructor_type = self.get_base_constructor_type_of_class(class_type);
                let static_base_type = self.get_apparent_type(base_constructor_type);
                self.check_base_type_accessibility(static_base_type, base_type_node);
                self.check_source_element(base_type_node.expression(self.ast));
                let type_argument_nodes = base_type_node.type_arguments(self.ast).to_vec();
                if !type_argument_nodes.is_empty() {
                    self.check_source_elements(type_argument_nodes.iter().copied());
                    for constructor in self.get_constructors_for_type_arguments(
                        static_base_type,
                        &type_argument_nodes,
                        base_type_node,
                    ) {
                        let type_parameters = self.sig(constructor).type_parameters.clone();
                        if !self.check_type_argument_constraints(base_type_node, &type_parameters) {
                            break;
                        }
                    }
                }
                let class_this_type = self.ty(class_type).as_interface_type().this_type;
                let base_with_this =
                    self.get_type_with_this_argument(base_type, class_this_type, false);
                if !self.check_type_assignable_to(type_with_this, base_with_this, Node::NIL, None) {
                    self.issue_member_specific_error(
                        node,
                        type_with_this,
                        base_with_this,
                        diag::Class_0_incorrectly_extends_base_class_1,
                    );
                } else {
                    // Report static side error only when instance type is assignable
                    let without_signatures = self.get_type_without_signatures(static_base_type);
                    let static_node = or_else_node(node.name(self.ast), node);
                    // SUBMILLI INTERVENTION (D-907): the strict check of the
                    // relation the pin found to hold, then the pin's relation of
                    // the static side, which site 1 does not check where the
                    // strict check reported (one side's error, as the pin
                    // reports), or checks with it where a hook is undecided; Go:
                    // checker/checker.go:checkClassLikeDeclaration.
                    self.check_heritage_sides(
                        node,
                        type_with_this,
                        base_with_this,
                        diag::Class_0_incorrectly_extends_base_class_1,
                        StaticSide {
                            source: static_type,
                            target: without_signatures,
                            error_node: static_node,
                            head_message:
                                diag::Class_static_side_0_incorrectly_extends_base_class_static_side_1,
                        },
                    );
                }
                if self
                    .ty(base_constructor_type)
                    .flags
                    .intersects(TypeFlags::TYPE_VARIABLE)
                {
                    if !self.is_mixin_constructor_type(static_type) {
                        self.error(
                            or_else_node(node.name(self.ast), node),
                            diag::A_mixin_class_must_have_a_constructor_with_a_single_rest_parameter_of_type_any,
                            args![],
                        );
                    } else {
                        let construct_signatures = self.get_signatures_of_type(
                            base_constructor_type,
                            SignatureKind::CONSTRUCT,
                        );
                        if construct_signatures.iter().any(|&signature| {
                            self.sig(signature)
                                .flags
                                .intersects(SignatureFlags::ABSTRACT)
                        }) && !has_syntactic_modifier(self.ast, node, ModifierFlags::ABSTRACT)
                        {
                            self.error(
                                or_else_node(node.name(self.ast), node),
                                diag::A_mixin_class_that_extends_from_a_type_variable_containing_an_abstract_construct_signature_must_also_be_declared_abstract,
                                args![],
                            );
                        }
                    }
                }
                let static_base_symbol = self.ty(static_base_type).symbol;
                if !(static_base_symbol.is_some()
                    && self
                        .sym(static_base_symbol)
                        .flags
                        .intersects(SymbolFlags::CLASS))
                    && !self
                        .ty(base_constructor_type)
                        .flags
                        .intersects(TypeFlags::TYPE_VARIABLE)
                {
                    // When the static base type is a "class-like" constructor function (but not actually a class), we verify
                    // that all instantiated base constructor signatures return the same type.
                    let constructors = self.get_instantiated_constructors_for_type_arguments(
                        static_base_type,
                        &base_type_node.type_arguments(self.ast).to_vec(),
                        base_type_node,
                    );
                    let mut all_same = true;
                    for sig in constructors {
                        let return_type = self.get_return_type_of_signature(sig);
                        if !self.is_type_identical_to(return_type, base_type) {
                            all_same = false;
                            break;
                        }
                    }
                    if !all_same {
                        self.error(
                            base_type_node.expression(self.ast),
                            diag::Base_constructors_must_all_have_the_same_return_type,
                            args![],
                        );
                    }
                }
                self.check_kinds_of_property_member_overrides(class_type, base_type);
            }
        }
        self.check_members_for_override_modifier(node, class_type, type_with_this, static_type);
        let implemented_type_nodes = get_implements_heritage_clause_elements(self.ast, node);
        for type_ref_node in implemented_type_nodes {
            if is_expression_with_type_arguments(self.ast, type_ref_node) {
                let expr = type_ref_node.expression(self.ast);
                if !is_entity_name_expression(self.ast, expr) || is_optional_chain(self.ast, expr) {
                    self.error(
                        expr,
                        diag::A_class_can_only_implement_an_identifier_Slashqualified_name_with_optional_type_arguments,
                        args![],
                    );
                }
            }
            self.check_type_reference_node(type_ref_node);
            let from_node = self.get_type_from_type_node(type_ref_node);
            let t = self.get_reduced_type(from_node);
            if !self.is_error_type(t) {
                if self.is_valid_base_type(t) {
                    let t_symbol = self.ty(t).symbol;
                    let generic_diag = if t_symbol.is_some()
                        && self.sym(t_symbol).flags.intersects(SymbolFlags::CLASS)
                    {
                        diag::Class_0_incorrectly_implements_class_1_Did_you_mean_to_extend_1_and_inherit_its_members_as_a_subclass
                    } else {
                        diag::Class_0_incorrectly_implements_interface_1
                    };
                    let class_this_type = self.ty(class_type).as_interface_type().this_type;
                    let base_with_this =
                        self.get_type_with_this_argument(t, class_this_type, false);
                    if !self.check_type_assignable_to(
                        type_with_this,
                        base_with_this,
                        Node::NIL,
                        None,
                    ) {
                        self.issue_member_specific_error(
                            node,
                            type_with_this,
                            base_with_this,
                            generic_diag,
                        );
                    } else {
                        // SUBMILLI INTERVENTION (D-907): the strict check of
                        // the relation the pin found to hold; Go: checker/checker.go:checkClassLikeDeclaration.
                        self.strict_check_heritage(
                            node,
                            type_with_this,
                            base_with_this,
                            generic_diag,
                        );
                    }
                } else {
                    self.error(
                        type_ref_node,
                        diag::A_class_can_only_implement_an_object_type_or_intersection_of_object_types_with_statically_known_members,
                        args![],
                    );
                }
            }
        }
        self.check_index_constraints(class_type, symbol, false /*isStaticIndex*/);
        self.check_index_constraints(static_type, symbol, true /*isStaticIndex*/);
        self.check_class_or_interface_for_duplicate_index_signatures(node);
        self.check_property_initialization(node);
    }

    // Go: checker/checker.go:4462 checkClassForStaticPropertyNameConflicts
    pub fn check_class_for_static_property_name_conflicts(&mut self, node: Node) {
        if self.compiler_options.get_use_define_for_class_fields() {
            return;
        }
        for member in node.members(self.ast) {
            let member_name_node = member.name(self.ast);
            let is_static_member = is_static(self.ast, member);
            if is_static_member && member_name_node.is_some() {
                let (member_name, _) =
                    self.get_effective_property_name_for_property_name_node(member_name_node);
                match &*member_name {
                    "name" | "length" | "caller" | "arguments" => {
                        let class_symbol = self.get_symbol_of_declaration(node);
                        let class_name = self.symbol_to_string(class_symbol);
                        self.error(
                            member_name_node,
                            diag::Static_property_0_conflicts_with_built_in_property_Function_0_of_constructor_function_1,
                            args![member_name, class_name],
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    // Check that type parameter lists are identical across multiple declarations
    // Go: checker/checker.go:4485 checkTypeParameterListsIdentical
    pub fn check_type_parameter_lists_identical(&mut self, symbol: SymbolId) {
        if self.sym(symbol).declarations.len() == 1 {
            return;
        }
        let links = self.declared_type_links.get(symbol);
        if !links.type_parameters_checked {
            links.type_parameters_checked = true;
            let declarations = self.get_class_or_interface_declarations_of_symbol(symbol);
            if declarations.len() <= 1 {
                return;
            }
            let t = self.get_declared_type_of_symbol(symbol);
            let local_type_parameters = self
                .ty(t)
                .as_interface_type()
                .local_type_parameters()
                .to_vec();
            if !self.are_type_parameters_identical(
                &declarations,
                &local_type_parameters,
                &|n: Node| n.type_parameters(self.ast).to_vec(),
            ) {
                // Report an error on every conflicting declaration.
                let name = self.symbol_to_string(symbol);
                for declaration in declarations {
                    self.error(
                        declaration.name(self.ast),
                        diag::All_declarations_of_0_must_have_identical_type_parameters,
                        args![name],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:4507 getClassOrInterfaceDeclarationsOfSymbol
    pub fn get_class_or_interface_declarations_of_symbol(&self, symbol: SymbolId) -> Vec<Node> {
        self.sym(symbol)
            .declarations
            .iter()
            .copied()
            .filter(|&d| is_class_declaration(self.ast, d) || is_interface_declaration(self.ast, d))
            .collect()
    }

    // Go: checker/checker.go:4513 areTypeParametersIdentical
    // PORT: Go `getTypeParameterDeclarations func(node *ast.Node) []*ast.Node`
    // is `&dyn Fn(Node) -> Vec<Node>`.
    pub fn are_type_parameters_identical(
        &mut self,
        declarations: &[Node],
        target_parameters: &[TypeId],
        get_type_parameter_declarations: &dyn Fn(Node) -> Vec<Node>,
    ) -> bool {
        let max_type_argument_count = target_parameters.len();
        let min_type_argument_count = self.get_min_type_argument_count(target_parameters);
        for &declaration in declarations {
            // If this declaration has too few or too many type parameters, we report an error
            let source_parameters = get_type_parameter_declarations(declaration);
            if (source_parameters.len() as i32) < min_type_argument_count
                || source_parameters.len() > max_type_argument_count
            {
                return false;
            }
            for (i, &source) in source_parameters.iter().enumerate() {
                let target = target_parameters[i];
                // If the type parameter node does not have the same name as the resolved type
                // parameter at this position, we report an error.
                let target_symbol = self.ty(target).symbol;
                if source.name(self.ast).text(self.ast)
                    != self.ast.names.text(&self.sym(target_symbol).name)
                {
                    return false;
                }
                // If the type parameter node does not have an identical constraintNode as the resolved
                // type parameter at this position, we report an error.
                let constraint_node = source.constraint(self.ast);
                let target_constraint = self.get_constraint_of_type_parameter(target);
                // relax check if later interface augmentation has no constraint, it's more broad and is OK to merge with
                // a more constrained interface (this could be generalized to a full hierarchy check, but that's maybe overkill)
                if constraint_node.is_some() && target_constraint.is_some() {
                    let constraint_type = self.get_type_from_type_node(constraint_node);
                    if !self.is_type_identical_to(constraint_type, target_constraint) {
                        return false;
                    }
                }
                // If the type parameter node has a default and it is not identical to the default
                // for the type parameter at this position, we report an error.
                let default_node = source.default_type(self.ast);
                let target_default = self.get_default_from_type_parameter(target);
                if default_node.is_some() && target_default.is_some() {
                    let default_type = self.get_type_from_type_node(default_node);
                    if !self.is_type_identical_to(default_type, target_default) {
                        return false;
                    }
                }
            }
        }
        true
    }

    // Go: checker/checker.go:4550 checkBaseTypeAccessibility
    pub fn check_base_type_accessibility(&mut self, t: TypeId, node: Node) {
        let signatures = self.get_signatures_of_type(t, SignatureKind::CONSTRUCT);
        let accessibility_error =
            self.get_constructor_accessibility_error(node, &signatures, ModifierFlags::PRIVATE);
        if let Some(accessibility_error) = accessibility_error {
            let declaring_class_symbol = self.ty(accessibility_error.declaring_class).symbol;
            let name = self.get_fully_qualified_name(declaring_class_symbol, Node::NIL);
            self.error(
                node,
                diag::Cannot_extend_a_class_0_Class_constructor_is_marked_as_private,
                args![name],
            );
        }
    }

    // Go: checker/checker.go:4558 issueMemberSpecificError
    pub fn issue_member_specific_error(
        &mut self,
        node: Node,
        type_with_this: TypeId,
        base_with_this: TypeId,
        broad_diag: &'static Message,
    ) {
        // iterate over all implemented properties and issue errors on each one which isn't compatible, rather than the class as a whole, if possible
        let mut issued_member_error = false;
        for member in node.members(self.ast) {
            if is_static(self.ast, member) {
                continue;
            }
            let declared_prop = self.get_symbol_of_declaration(member);
            if declared_prop.is_some() && self.sym(declared_prop).name != Name::INTERNAL_COMPUTED {
                let declared_name = self.sym(declared_prop).name.clone();
                let prop = self.get_property_of_type(type_with_this, &declared_name);
                let base_prop = self.get_property_of_type(base_with_this, &declared_name);
                if prop.is_some() && base_prop.is_some() {
                    let mut diags: Vec<Diagnostic> = Vec::new();
                    let prop_type = self.get_type_of_symbol(prop);
                    let base_prop_type = self.get_type_of_symbol(base_prop);
                    if !self.check_type_assignable_to_ex(
                        prop_type,
                        base_prop_type,
                        or_else_node(member.name(self.ast), member),
                        None, /*headMessage*/
                        Some(&mut diags),
                    ) {
                        let prop_name = self.symbol_to_string(declared_prop);
                        let type_name = self.type_to_string_exported(type_with_this);
                        let base_name = self.type_to_string_exported(base_with_this);
                        let diagnostic = new_diagnostic_chain(
                            Some(diags[0].clone()),
                            diag::Property_0_in_type_1_is_not_assignable_to_the_same_property_in_base_type_2,
                            args![prop_name, type_name, base_name],
                        );
                        self.add_diagnostic(diagnostic);
                        issued_member_error = true;
                    }
                }
            }
        }
        if !issued_member_error {
            // check again with diagnostics to generate a less-specific error
            self.check_type_assignable_to(
                type_with_this,
                base_with_this,
                or_else_node(node.name(self.ast), node),
                Some(broad_diag),
            );
        }
    }

    // Go: checker/checker.go:4583 getTypeWithoutSignatures
    pub fn get_type_without_signatures(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::OBJECT) {
            // PORT: Go `resolveStructuredTypeMembers` returns `t.AsStructuredType()`,
            // so we read the resolved members back from `t`.
            let _ = self.resolve_structured_type_members(t);
            let (has_signatures, members, properties) = {
                let resolved = self.ty(t).as_structured_type();
                (
                    !resolved.signatures().is_empty(),
                    resolved.members,
                    resolved.properties.clone(),
                )
            };
            if has_signatures {
                let symbol = self.ty(t).symbol;
                let result = self.new_object_type(ObjectFlags::ANONYMOUS, symbol);
                self.ty_mut(result).object_flags |= ObjectFlags::MEMBERS_RESOLVED;
                let structured = self.ty_mut(result).as_structured_type_mut();
                structured.members = members;
                structured.properties = properties;
                return result;
            }
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            let types = self.ty(t).types_list();
            let mut mapped = Vec::with_capacity(types.len());
            for member in types {
                mapped.push(self.get_type_without_signatures(member));
            }
            return self.get_intersection_type(&mapped);
        }
        t
    }

    // Go: checker/checker.go:4600 checkKindsOfPropertyMemberOverrides
    pub fn check_kinds_of_property_member_overrides(&mut self, t: TypeId, base_type: TypeId) {
        // TypeScript 1.0 spec (April 2014): 8.2.3
        // A derived class inherits all members from its base class it doesn't override.
        // Inheritance means that a derived class implicitly contains all non - overridden members of the base class.
        // Both public and private property members are inherited, but only public property members can be overridden.
        // A property member in a derived class is said to override a property member in a base class
        // when the derived class property member has the same name and kind(instance or static)
        // as the base class property member.
        // The type of an overriding property member must be assignable(section 3.8.4)
        // to the type of the overridden property member, or otherwise a compile - time error occurs.
        // Base class instance member functions can be overridden by derived class instance member functions,
        // but not by other kinds of members.
        // Base class instance member variables and accessors can be overridden by
        // derived class instance member variables and accessors, but not by other kinds of members.
        // NOTE: assignability is checked in checkClassDeclaration
        #[derive(Clone, Default)]
        struct MemberInfo {
            missed_properties: Vec<String>,
            base_type_name: String,
            type_name: String,
        }
        // PORT: Go iterates a map (random order); IndexMap keeps insertion order.
        let mut not_implemented_info: IndexMap<Node, MemberInfo> = IndexMap::new();
        'base_property_check: for base_property in self.get_properties_of_type(base_type) {
            let base = self.get_target_symbol(base_property);
            if self.sym(base).flags.intersects(SymbolFlags::PROTOTYPE) {
                continue;
            }
            let base_name = self.sym(base).name.clone();
            let base_symbol = self.get_property_of_object_type(t, &base_name);
            if base_symbol.is_nil() {
                continue;
            }
            let derived = self.get_target_symbol(base_symbol);
            let base_declaration_flags = self.get_declaration_modifier_flags_from_symbol(base);
            // In order to resolve whether the inherited method was overridden in the base class or not,
            // we compare the Symbols obtained. Since getTargetSymbol returns the symbol on the *uninstantiated*
            // type declaration, derived and base resolve to the same symbol even in the case of generic classes.
            if derived == base {
                // derived class inherits base without override/redeclaration.
                if base_declaration_flags.intersects(ModifierFlags::ABSTRACT) {
                    // It is an error to inherit an abstract member without implementing it or being declared abstract.
                    // If there is no declaration for the derived class (as in the case of class expressions),
                    // then the class cannot be declared abstract.
                    let t_symbol = self.ty(t).symbol;
                    let derived_class_decl =
                        get_class_like_declaration_of_symbol(self.ast, &self.symbols, t_symbol);
                    if derived_class_decl.is_nil()
                        || !has_syntactic_modifier(
                            self.ast,
                            derived_class_decl,
                            ModifierFlags::ABSTRACT,
                        )
                    {
                        // Searches other base types for a declaration that would satisfy the inherited abstract member.
                        // (The class may have more than one base type via declaration merging with an interface with the
                        // same name.)
                        for other_base_type in self.get_base_types(t) {
                            if other_base_type == base_type {
                                continue;
                            }
                            let base_symbol =
                                self.get_property_of_object_type(other_base_type, &base_name);
                            if base_symbol.is_some() && base != self.get_target_symbol(base_symbol)
                            {
                                // Derived property exists elsewhere.
                                continue 'base_property_check;
                            }
                        }
                        let base_type_name = self.type_to_string_exported(base_type);
                        let type_name = self.type_to_string_exported(t);
                        let mut missed_properties = not_implemented_info
                            .get(&derived_class_decl)
                            .map(|info| info.missed_properties.clone())
                            .unwrap_or_default();
                        missed_properties.push(self.symbol_to_string(base_property));
                        not_implemented_info.insert(
                            derived_class_decl,
                            MemberInfo {
                                base_type_name,
                                type_name,
                                missed_properties,
                            },
                        );
                    }
                }
            } else {
                // derived overrides base.
                let derived_declaration_flags =
                    self.get_declaration_modifier_flags_from_symbol(derived);
                if base_declaration_flags.intersects(ModifierFlags::PRIVATE)
                    || derived_declaration_flags.intersects(ModifierFlags::PRIVATE)
                {
                    // either base or derived property is private - not override, skip it
                    continue;
                }
                let error_message: &'static Message;
                let base_flags = self.sym(base).flags;
                let derived_flags = self.sym(derived).flags;
                let base_property_flags = base_flags & SymbolFlags::PROPERTY_OR_ACCESSOR;
                let derived_property_flags = derived_flags & SymbolFlags::PROPERTY_OR_ACCESSOR;
                let derived_value_declaration = self.sym(derived).value_declaration;
                if !base_property_flags.is_empty() && !derived_property_flags.is_empty() {
                    // property/accessor is overridden with property/accessor
                    if self.sym(base).check_flags.intersects(CheckFlags::MAPPED)
                        || derived_value_declaration.is_some()
                            && is_binary_expression(self.ast, derived_value_declaration)
                        || self.are_properties_abstract_or_interface(base, base_declaration_flags)
                    {
                        // when the base property is abstract or from an interface, base/derived flags don't need to match
                        // for intersection properties, this must be true of *any* of the declarations, for others it must be true of *all*
                        // same when the derived property is from an assignment
                        continue;
                    }
                    let overridden_instance_property = base_property_flags != SymbolFlags::PROPERTY
                        && derived_property_flags == SymbolFlags::PROPERTY;
                    let overridden_instance_accessor = base_property_flags == SymbolFlags::PROPERTY
                        && derived_property_flags != SymbolFlags::PROPERTY;
                    if overridden_instance_property || overridden_instance_accessor {
                        let error_message = if overridden_instance_property {
                            diag::X_0_is_defined_as_an_accessor_in_class_1_but_is_overridden_here_in_2_as_an_instance_property
                        } else {
                            diag::X_0_is_defined_as_a_property_in_class_1_but_is_overridden_here_in_2_as_an_accessor
                        };
                        let error_node = or_else_node(
                            get_name_of_declaration(self.ast, derived_value_declaration),
                            derived_value_declaration,
                        );
                        let base_string = self.symbol_to_string(base);
                        let base_type_string = self.type_to_string_exported(base_type);
                        let type_string = self.type_to_string_exported(t);
                        self.error(
                            error_node,
                            error_message,
                            args![base_string, base_type_string, type_string],
                        );
                    } else if self.compiler_options.get_use_define_for_class_fields() {
                        let derived_declarations = self.sym(derived).declarations.clone();
                        let uninitialized = derived_declarations
                            .iter()
                            .copied()
                            .find(|&d| {
                                is_property_declaration(self.ast, d)
                                    && d.initializer(self.ast).is_nil()
                            })
                            .unwrap_or(Node::NIL);
                        if uninitialized.is_some()
                            && !derived_flags.intersects(SymbolFlags::TRANSIENT)
                            && !base_declaration_flags.intersects(ModifierFlags::ABSTRACT)
                            && !derived_declaration_flags.intersects(ModifierFlags::ABSTRACT)
                            && !derived_declarations
                                .iter()
                                .any(|&d| d.flags(self.ast).intersects(NodeFlags::AMBIENT))
                        {
                            let t_symbol = self.ty(t).symbol;
                            let constructor = find_constructor_declaration(
                                self.ast,
                                get_class_like_declaration_of_symbol(
                                    self.ast,
                                    &self.symbols,
                                    t_symbol,
                                ),
                            );
                            let prop_name = uninitialized.name(self.ast);
                            if is_exclamation_token(self.ast, uninitialized.postfix_token(self.ast))
                                || constructor.is_nil()
                                || !is_identifier(self.ast, prop_name)
                                || !self.strict_null_checks
                                || !self.is_property_initialized_in_constructor(
                                    prop_name,
                                    t,
                                    constructor,
                                )
                            {
                                let error_message = diag::Property_0_will_overwrite_the_base_property_in_1_If_this_is_intentional_add_an_initializer_Otherwise_add_a_declare_modifier_or_remove_the_redundant_declaration;
                                let error_node = or_else_node(
                                    get_name_of_declaration(self.ast, derived_value_declaration),
                                    derived_value_declaration,
                                );
                                let base_string = self.symbol_to_string(base);
                                let base_type_string = self.type_to_string_exported(base_type);
                                self.error(
                                    error_node,
                                    error_message,
                                    args![base_string, base_type_string],
                                );
                            }
                        }
                    }
                    // correct case
                    continue;
                } else if self.is_prototype_property(base) {
                    if self.is_prototype_property(derived)
                        || derived_flags.intersects(SymbolFlags::PROPERTY)
                    {
                        // method is overridden with method or property -- correct case
                        continue;
                    } else {
                        error_message = diag::Class_0_defines_instance_member_function_1_but_extended_class_2_defines_it_as_instance_member_accessor;
                    }
                } else if base_flags.intersects(SymbolFlags::ACCESSOR) {
                    error_message = diag::Class_0_defines_instance_member_accessor_1_but_extended_class_2_defines_it_as_instance_member_function;
                } else {
                    error_message = diag::Class_0_defines_instance_member_property_1_but_extended_class_2_defines_it_as_instance_member_function;
                }
                let error_node = or_else_node(
                    get_name_of_declaration(self.ast, derived_value_declaration),
                    derived_value_declaration,
                );
                let base_type_string = self.type_to_string_exported(base_type);
                let base_string = self.symbol_to_string(base);
                let type_string = self.type_to_string_exported(t);
                self.error(
                    error_node,
                    error_message,
                    args![base_type_string, base_string, type_string],
                );
            }
        }
        for (error_node, member_info) in not_implemented_info {
            let count = member_info.missed_properties.len();
            if count == 1 {
                let missed_property = member_info.missed_properties[0].clone();
                if is_class_expression(self.ast, error_node) {
                    self.error(
                        error_node,
                        diag::Non_abstract_class_expression_does_not_implement_inherited_abstract_member_0_from_class_1,
                        args![missed_property, member_info.base_type_name],
                    );
                } else {
                    self.error(
                        error_node,
                        diag::Non_abstract_class_0_does_not_implement_inherited_abstract_member_1_from_class_2,
                        args![member_info.type_name, missed_property, member_info.base_type_name],
                    );
                }
            } else if count > 5 {
                let missed_properties =
                    quoted_and_comma_separated(&member_info.missed_properties[..4]);
                let remaining_missed_properties = count as i32 - 4;
                if is_class_expression(self.ast, error_node) {
                    self.error(
                        error_node,
                        diag::Non_abstract_class_expression_is_missing_implementations_for_the_following_members_of_0_Colon_1_and_2_more,
                        args![member_info.base_type_name, missed_properties, remaining_missed_properties],
                    );
                } else {
                    self.error(
                        error_node,
                        diag::Non_abstract_class_0_is_missing_implementations_for_the_following_members_of_1_Colon_2_and_3_more,
                        args![member_info.type_name, member_info.base_type_name, missed_properties, remaining_missed_properties],
                    );
                }
            } else {
                let missed_properties = quoted_and_comma_separated(&member_info.missed_properties);
                if is_class_expression(self.ast, error_node) {
                    self.error(
                        error_node,
                        diag::Non_abstract_class_expression_is_missing_implementations_for_the_following_members_of_0_Colon_1,
                        args![member_info.base_type_name, missed_properties],
                    );
                } else {
                    self.error(
                        error_node,
                        diag::Non_abstract_class_0_is_missing_implementations_for_the_following_members_of_1_Colon_2,
                        args![member_info.type_name, member_info.base_type_name, missed_properties],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:4756 arePropertiesAbstractOrInterface
    pub fn are_properties_abstract_or_interface(
        &self,
        base: SymbolId,
        base_declaration_flags: ModifierFlags,
    ) -> bool {
        let symbol = self.sym(base);
        if symbol.check_flags.intersects(CheckFlags::SYNTHETIC) {
            return symbol
                .declarations
                .iter()
                .any(|&d| self.is_property_abstract_or_interface(d, base_declaration_flags));
        }
        symbol
            .declarations
            .iter()
            .all(|&d| self.is_property_abstract_or_interface(d, base_declaration_flags))
    }

    // Go: checker/checker.go:4763 isPropertyAbstractOrInterface
    pub fn is_property_abstract_or_interface(
        &self,
        declaration: Node,
        base_declaration_flags: ModifierFlags,
    ) -> bool {
        is_interface_declaration(self.ast, declaration.parent(self.ast))
            || base_declaration_flags.intersects(ModifierFlags::ABSTRACT)
                && (!is_property_declaration(self.ast, declaration)
                    || declaration.initializer(self.ast).is_nil())
    }

    // Go: checker/checker.go:4768 checkMembersForOverrideModifier
    pub fn check_members_for_override_modifier(
        &mut self,
        node: Node,
        t: TypeId,
        type_with_this: TypeId,
        static_type: TypeId,
    ) {
        let mut base_with_this = TypeId::NIL;
        let base_type_node = get_class_extends_heritage_element(self.ast, node);
        if base_type_node.is_some() {
            let base_types = self.get_base_types(t);
            if !base_types.is_empty() {
                let this_type = self.ty(t).as_interface_type().this_type;
                base_with_this = self.get_type_with_this_argument(base_types[0], this_type, false);
            }
        }
        let base_static_type = self.get_base_constructor_type_of_class(t);
        for member in node.members(self.ast) {
            if !has_ambient_modifier(self.ast, member) {
                if is_constructor_declaration(self.ast, member) {
                    for param in member.parameters(self.ast) {
                        if is_parameter_property_declaration(self.ast, param, member) {
                            self.check_member_for_override_modifier(
                                node,
                                static_type,
                                base_static_type,
                                base_with_this,
                                t,
                                type_with_this,
                                param,
                            );
                        }
                    }
                } else {
                    self.check_member_for_override_modifier(
                        node,
                        static_type,
                        base_static_type,
                        base_with_this,
                        t,
                        type_with_this,
                        member,
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:4793 checkMemberForOverrideModifier
    pub fn check_member_for_override_modifier(
        &mut self,
        node: Node,
        static_type: TypeId,
        base_static_type: TypeId,
        base_with_this: TypeId,
        t: TypeId,
        type_with_this: TypeId,
        member: Node,
    ) {
        let symbol = self.get_symbol_of_declaration(member);
        if symbol.is_nil() {
            return;
        }

        self.check_member_for_override_modifier_worker(
            node,
            static_type,
            base_static_type,
            base_with_this,
            t,
            type_with_this,
            has_override_modifier(self.ast, member),
            has_abstract_modifier(self.ast, member),
            is_static(self.ast, member),
            is_parameter_declaration(self.ast, member),
            symbol,
            member,
        );
    }

    // Go: checker/checker.go:4802 getMemberOverrideModifierStatus
    pub fn get_member_override_modifier_status(
        &mut self,
        node: Node,
        member: Node,
        member_symbol: SymbolId,
    ) -> MemberOverrideStatus {
        if member.name(self.ast).is_nil() || member_symbol.is_nil() {
            return MemberOverrideStatus::NONE;
        }

        let class_symbol = self.get_symbol_of_declaration(node);
        if class_symbol.is_nil() {
            return MemberOverrideStatus::NONE;
        }

        let t = self.get_declared_type_of_symbol(class_symbol);
        let type_with_this = self.get_type_with_this_argument(t, TypeId::NIL, false);
        let static_type = self.get_type_of_symbol(class_symbol);

        let mut base_with_this = TypeId::NIL;
        if get_class_extends_heritage_element(self.ast, node).is_some() {
            let base_types = self.get_base_types(t);
            if !base_types.is_empty() {
                let this_type = self.ty(t).as_interface_type().this_type;
                base_with_this = self.get_type_with_this_argument(base_types[0], this_type, false);
            }
        }

        let base_static_type = self.get_base_constructor_type_of_class(t);
        self.check_member_for_override_modifier_worker(
            node,
            static_type,
            base_static_type,
            base_with_this,
            t,
            type_with_this,
            has_syntactic_modifier(self.ast, member, ModifierFlags::OVERRIDE),
            has_abstract_modifier(self.ast, member),
            is_static(self.ast, member),
            false, /*memberIsParameterProperty*/
            member_symbol,
            Node::NIL, /*errorNode*/
        )
    }

    // Go: checker/checker.go:4827 checkMemberForOverrideModifierWorker
    #[allow(clippy::too_many_arguments)]
    pub fn check_member_for_override_modifier_worker(
        &mut self,
        node: Node,
        static_type: TypeId,
        base_static_type: TypeId,
        base_with_this: TypeId,
        t: TypeId,
        type_with_this: TypeId,
        member_has_override_modifier: bool,
        member_has_abstract_modifier: bool,
        member_is_static: bool,
        member_is_parameter_property: bool,
        member: SymbolId,
        error_node: Node,
    ) -> MemberOverrideStatus {
        let value_declaration = self.sym(member).value_declaration;
        if member_has_override_modifier
            && value_declaration.is_some()
            && is_class_element(self.ast, value_declaration)
            && value_declaration.name(self.ast).is_some()
            && self.is_non_bindable_dynamic_name(value_declaration.name(self.ast))
        {
            if error_node.is_some() {
                let message =
                    diag::This_member_cannot_have_an_override_modifier_because_its_name_is_dynamic;
                self.error(error_node, message, args![]);
            }
            return MemberOverrideStatus::HAS_INVALID_OVERRIDE;
        }

        if base_with_this.is_some()
            && (member_has_override_modifier
                || self.compiler_options.no_implicit_override.is_true())
        {
            let this_type = if member_is_static {
                static_type
            } else {
                type_with_this
            };
            let base_type = if member_is_static {
                base_static_type
            } else {
                base_with_this
            };
            let member_name = self.sym(member).name.clone();
            let prop = self.get_property_of_type(this_type, &member_name);
            let base_prop = self.get_property_of_type(base_type, &member_name);

            if prop.is_some() && base_prop.is_nil() && member_has_override_modifier {
                if error_node.is_some() {
                    let name = symbol_name(self.ast, &self.symbols, member);
                    let suggestion =
                        self.get_suggested_symbol_for_nonexistent_class_member(&name, base_type);
                    if suggestion.is_some() {
                        let message = diag::This_member_cannot_have_an_override_modifier_because_it_is_not_declared_in_the_base_class_0_Did_you_mean_1;
                        let base_string = self.type_to_string_exported(base_with_this);
                        let suggestion_string = self.symbol_to_string(suggestion);
                        self.error(error_node, message, args![base_string, suggestion_string]);
                    } else {
                        let message = diag::This_member_cannot_have_an_override_modifier_because_it_is_not_declared_in_the_base_class_0;
                        let base_string = self.type_to_string_exported(base_with_this);
                        self.error(error_node, message, args![base_string]);
                    }
                }
                return MemberOverrideStatus::HAS_INVALID_OVERRIDE;
            }

            if prop.is_some()
                && base_prop.is_some()
                && !self.sym(base_prop).declarations.is_empty()
                && self.compiler_options.no_implicit_override.is_true()
                && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
            {
                let base_has_abstract = self
                    .sym(base_prop)
                    .declarations
                    .iter()
                    .any(|&d| has_abstract_modifier(self.ast, d));
                if member_has_override_modifier {
                    return MemberOverrideStatus::NONE;
                }
                if !base_has_abstract {
                    if error_node.is_some() {
                        let message = if member_is_parameter_property {
                            diag::This_parameter_property_must_have_an_override_modifier_because_it_overrides_a_member_in_base_class_0
                        } else {
                            diag::This_member_must_have_an_override_modifier_because_it_overrides_a_member_in_the_base_class_0
                        };
                        let base_string = self.type_to_string_exported(base_with_this);
                        self.error(error_node, message, args![base_string]);
                    }
                    return MemberOverrideStatus::NEEDS_OVERRIDE;
                }
                if member_has_abstract_modifier {
                    if error_node.is_some() {
                        let base_string = self.type_to_string_exported(base_with_this);
                        self.error(
                            error_node,
                            diag::This_member_must_have_an_override_modifier_because_it_overrides_an_abstract_method_that_is_declared_in_the_base_class_0,
                            args![base_string],
                        );
                    }
                    return MemberOverrideStatus::NEEDS_OVERRIDE;
                }
            }
        } else if member_has_override_modifier {
            if error_node.is_some() {
                let message = diag::This_member_cannot_have_an_override_modifier_because_its_containing_class_0_does_not_extend_another_class;
                let type_string = self.type_to_string_exported(t);
                self.error(error_node, message, args![type_string]);
            }
            return MemberOverrideStatus::HAS_INVALID_OVERRIDE;
        }

        MemberOverrideStatus::NONE
    }

    // Go: checker/checker.go:4885 getSuggestedSymbolForNonexistentClassMember
    pub fn get_suggested_symbol_for_nonexistent_class_member(
        &mut self,
        name: &str,
        base_type: TypeId,
    ) -> SymbolId {
        // PORT: Go passes `slices.Values(props)` (an `iter.Seq`); the Rust callee takes a slice.
        let properties = self.get_properties_of_type(base_type);
        self.get_spelling_suggestion_for_name(name, &properties, SymbolFlags::CLASS_MEMBER)
    }

    // Go: checker/checker.go:4889 checkIndexConstraints
    pub fn check_index_constraints(&mut self, t: TypeId, symbol: SymbolId, is_static_index: bool) {
        let index_infos = self.get_index_infos_of_type(t);
        if index_infos.is_empty() {
            return;
        }
        for prop in self.get_properties_of_object_type(t) {
            if !(is_static_index && self.sym(prop).flags.intersects(SymbolFlags::PROTOTYPE)) {
                let prop_name_type = self.get_literal_type_from_property(
                    prop,
                    TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                    true, /*includeNonPublic*/
                );
                let prop_type = self.get_non_missing_type_of_symbol(prop);
                self.check_index_constraint_for_property(t, prop, prop_name_type, prop_type);
            }
        }
        let type_declaration = self.sym(symbol).value_declaration;
        if type_declaration.is_some() && is_class_like(self.ast, type_declaration) {
            for member in type_declaration.members(self.ast) {
                // Only process instance properties against instance index signatures and static properties against static index signatures
                if is_static(self.ast, member) == is_static_index && !self.has_bindable_name(member)
                {
                    let symbol = self.get_symbol_of_declaration(member);
                    let name_type =
                        self.get_type_of_expression(member.name(self.ast).expression(self.ast));
                    let prop_type = self.get_non_missing_type_of_symbol(symbol);
                    self.check_index_constraint_for_property(t, symbol, name_type, prop_type);
                }
            }
        }
        if index_infos.len() > 1 {
            for info in index_infos {
                self.check_index_constraint_for_index_signature(t, info);
            }
        }
    }
}

// Go: checker/checker.go:5136 (struct) InheritanceInfo
#[derive(Clone, Copy, Debug, Default)]
pub struct InheritanceInfo {
    pub prop: SymbolId,
    pub containing_type: TypeId,
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:4916 checkIndexConstraintForProperty
    pub fn check_index_constraint_for_property(
        &mut self,
        t: TypeId,
        prop: SymbolId,
        prop_name_type: TypeId,
        prop_type: TypeId,
    ) {
        let declaration = self.sym(prop).value_declaration;
        let name = get_name_of_declaration(self.ast, declaration);
        if name.is_some() && is_private_identifier(self.ast, name) {
            return;
        }
        let index_infos = self.get_applicable_index_infos(t, prop_name_type);
        if index_infos.is_empty() {
            return;
        }
        let t_symbol = self.ty(t).symbol;
        let mut interface_declaration = Node::NIL;
        if self.ty(t).object_flags.intersects(ObjectFlags::INTERFACE) {
            interface_declaration = get_declaration_of_kind(
                self.ast,
                &self.symbols,
                t_symbol,
                SyntaxKind::InterfaceDeclaration,
            );
        }
        let mut prop_declaration = Node::NIL;
        if declaration.is_some() && is_binary_expression(self.ast, declaration)
            || name.is_some() && is_computed_property_name(self.ast, name)
        {
            prop_declaration = declaration;
        }
        let mut local_prop_declaration = Node::NIL;
        if self.get_parent_of_symbol(prop) == t_symbol {
            local_prop_declaration = declaration;
        }
        for info in index_infos {
            let info_declaration = self.index_info(info).declaration;
            let info_key_type = self.index_info(info).key_type;
            let info_value_type = self.index_info(info).value_type;
            let mut local_index_declaration = Node::NIL;
            if info_declaration.is_some() {
                let decl_symbol = self.get_symbol_of_declaration(info_declaration);
                if self.get_parent_of_symbol(decl_symbol) == t_symbol {
                    local_index_declaration = info_declaration;
                }
            }
            // We check only when (a) the property is declared in the containing type, or (b) the applicable index signature is declared
            // in the containing type, or (c) the containing type is an interface and no base interface contains both the property and
            // the index signature (i.e. property and index signature are declared in separate inherited interfaces).
            let mut error_node = if local_prop_declaration.is_some() {
                local_prop_declaration
            } else {
                local_index_declaration
            };
            if error_node.is_nil() && interface_declaration.is_some() {
                let prop_name = self.sym(prop).name.clone();
                let mut some = false;
                for base in self.get_base_types(t) {
                    if self.get_property_of_object_type(base, &prop_name).is_some()
                        && self.get_index_type_of_type(base, info_key_type).is_some()
                    {
                        some = true;
                        break;
                    }
                }
                if !some {
                    error_node = interface_declaration;
                }
            }
            if error_node.is_some() && !self.is_type_assignable_to(prop_type, info_value_type) {
                let mut diagnostic = new_diagnostic_for_node(
                    self.ast,
                    error_node,
                    diag::Property_0_of_type_1_is_not_assignable_to_2_index_type_3,
                    args![
                        self.symbol_to_string(prop),
                        self.type_to_string(prop_type),
                        self.type_to_string(info_key_type),
                        self.type_to_string(info_value_type)
                    ],
                );
                if prop_declaration.is_some() && error_node != prop_declaration {
                    diagnostic.add_related_info(Some(new_diagnostic_for_node(
                        self.ast,
                        prop_declaration,
                        diag::X_0_is_declared_here,
                        args![self.symbol_to_string(prop)],
                    )));
                }
                self.add_diagnostic(diagnostic);
            } else if error_node.is_some() {
                // SUBMILLI INTERVENTION (I-787): the strict check of the
                // relation the pin found to hold, its error the pin's
                // TS2411 naming the row; Go:
                // checker/checker.go:checkIndexConstraintForProperty.
                self.strict_check_index_constraint(IndexConstraintSite {
                    of: IndexConstrained::Property {
                        prop,
                        declaration: prop_declaration,
                    },
                    source_type: prop_type,
                    key_type: info_key_type,
                    value_type: info_value_type,
                    error_node,
                });
            }
        }
    }

    // Go: checker/checker.go:4962 checkIndexConstraintForIndexSignature
    pub fn check_index_constraint_for_index_signature(
        &mut self,
        t: TypeId,
        check_info: IndexInfoId,
    ) {
        let declaration = self.index_info(check_info).declaration;
        let check_key_type = self.index_info(check_info).key_type;
        let check_value_type = self.index_info(check_info).value_type;
        let index_infos = self.get_applicable_index_infos(t, check_key_type);
        if index_infos.is_empty() {
            return;
        }
        let t_symbol = self.ty(t).symbol;
        let mut interface_declaration = Node::NIL;
        if self.ty(t).object_flags.intersects(ObjectFlags::INTERFACE) {
            interface_declaration = get_declaration_of_kind(
                self.ast,
                &self.symbols,
                t_symbol,
                SyntaxKind::InterfaceDeclaration,
            );
        }
        let mut local_check_declaration = Node::NIL;
        if declaration.is_some() {
            let decl_symbol = self.get_symbol_of_declaration(declaration);
            if self.get_parent_of_symbol(decl_symbol) == t_symbol {
                local_check_declaration = declaration;
            }
        }
        for info in index_infos {
            if info == check_info {
                continue;
            }
            let info_declaration = self.index_info(info).declaration;
            let info_key_type = self.index_info(info).key_type;
            let info_value_type = self.index_info(info).value_type;
            let mut local_index_declaration = Node::NIL;
            if info_declaration.is_some() {
                let decl_symbol = self.get_symbol_of_declaration(info_declaration);
                if self.get_parent_of_symbol(decl_symbol) == t_symbol {
                    local_index_declaration = info_declaration;
                }
            }
            // We check only when (a) the check index signature is declared in the containing type, or (b) the applicable index
            // signature is declared in the containing type, or (c) the containing type is an interface and no base interface contains
            // both index signatures (i.e. the index signatures are declared in separate inherited interfaces).
            let mut error_node = if local_check_declaration.is_some() {
                local_check_declaration
            } else {
                local_index_declaration
            };
            if error_node.is_nil() && interface_declaration.is_some() {
                let mut some = false;
                for base in self.get_base_types(t) {
                    if self.get_index_info_of_type(base, check_key_type).is_some()
                        && self.get_index_type_of_type(base, info_key_type).is_some()
                    {
                        some = true;
                        break;
                    }
                }
                if !some {
                    error_node = interface_declaration;
                }
            }
            if error_node.is_some()
                && !self.is_type_assignable_to(check_value_type, info_value_type)
            {
                let a0 = self.type_to_string(check_key_type);
                let a1 = self.type_to_string(check_value_type);
                let a2 = self.type_to_string(info_key_type);
                let a3 = self.type_to_string(info_value_type);
                self.error(
                    error_node,
                    diag::X_0_index_type_1_is_not_assignable_to_2_index_type_3,
                    args![a0, a1, a2, a3],
                );
            } else if error_node.is_some() {
                // SUBMILLI INTERVENTION (I-787): the strict check of the
                // relation the pin found to hold, its error the pin's
                // TS2413 naming the row; Go:
                // checker/checker.go:checkIndexConstraintForIndexSignature.
                self.strict_check_index_constraint(IndexConstraintSite {
                    of: IndexConstrained::IndexSignature {
                        key_type: check_key_type,
                    },
                    source_type: check_value_type,
                    key_type: info_key_type,
                    value_type: info_value_type,
                    error_node,
                });
            }
        }
    }

    // Go: checker/checker.go:4999 checkClassOrInterfaceForDuplicateIndexSignatures
    pub fn check_class_or_interface_for_duplicate_index_signatures(&mut self, node: Node) {
        // Only check the type once
        let symbol = self.get_symbol_of_declaration(node);
        if !self
            .declared_type_links
            .get(symbol)
            .index_signatures_checked
        {
            self.declared_type_links
                .get(symbol)
                .index_signatures_checked = true;
            self.check_type_for_duplicate_index_signatures(node);
        }
    }

    // Go: checker/checker.go:5007 checkTypeForDuplicateIndexSignatures
    pub fn check_type_for_duplicate_index_signatures(&mut self, node: Node) {
        // TypeScript 1.0 spec (April 2014)
        // 3.7.4: An object type can contain at most one string index signature and one numeric index signature.
        // 8.5: A class declaration can have at most one string index member declaration and one numeric index member declaration
        let node_symbol = self.get_symbol_of_declaration(node);
        let index_symbol = self.get_index_symbol(node_symbol);
        if index_symbol.is_nil() || self.sym(index_symbol).declarations.len() <= 1 {
            return;
        }
        // PORT: Go map iteration order is random; IndexMap keeps first-seen order.
        let mut index_signature_map: IndexMap<TypeId, Vec<Node>> = IndexMap::new();
        for declaration in self.sym(index_symbol).declarations.clone() {
            if is_index_signature_declaration(self.ast, declaration) {
                let parameters = declaration.parameters(self.ast);
                if parameters.len() == 1 && parameters.get(0).type_(self.ast).is_some() {
                    let param_type =
                        self.get_type_from_type_node(parameters.get(0).type_(self.ast));
                    let distributed = self.ty(param_type).distributed();
                    for t in distributed {
                        index_signature_map.entry(t).or_default().push(declaration);
                    }
                }
            }
            // Do nothing for late-bound index signatures: allow these to duplicate one another and explicit indexes
        }
        for (t, declarations) in index_signature_map {
            if declarations.len() > 1 {
                for declaration in declarations {
                    let s = self.type_to_string(t);
                    self.error(
                        declaration,
                        diag::Duplicate_index_signature_for_type_0,
                        args![s],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:5094 checkInterfaceDeclaration
    pub fn check_interface_declaration(&mut self, node: Node) {
        if !self.check_grammar_modifiers(node) {
            self.check_grammar_interface_declaration(node);
        }
        if !self.container_allows_block_scoped_variable(node.parent(self.ast)) {
            self.grammar_error_on_node(
                node,
                diag::X_0_declarations_can_only_be_declared_inside_a_block,
                args!["interface"],
            );
        }
        self.check_type_parameters(node.type_parameters(self.ast));
        self.check_type_name_is_reserved(node.name(self.ast), diag::Interface_name_cannot_be_0);
        self.check_exports_on_merged_declarations(node);
        let symbol = self.get_symbol_of_declaration(node);
        self.check_type_parameter_lists_identical(symbol);
        // Check once per checker, but report on the first interface declaration,
        // independently of which declaration is checked first.
        // (ts#64566, Go N' checker.go:5110)
        if !self.declared_type_links.get(symbol).interface_checked {
            self.declared_type_links.get(symbol).interface_checked = true;
            let first_interface_declaration = get_declaration_of_kind(
                self.ast,
                &self.symbols,
                symbol,
                SyntaxKind::InterfaceDeclaration,
            );
            let t = self.get_declared_type_of_symbol(symbol);
            let type_with_this = self.get_type_with_this_argument(t, TypeId::NIL, false);
            // run subsequent checks only if first set succeeded
            if self.check_inherited_properties_are_identical(
                t,
                first_interface_declaration.name(self.ast),
            ) {
                for base_type in self.get_base_types(t) {
                    let this_type = self.ty(t).as_interface_type().this_type;
                    let base_with_this =
                        self.get_type_with_this_argument(base_type, this_type, false);
                    self.check_type_assignable_to(
                        type_with_this,
                        base_with_this,
                        first_interface_declaration.name(self.ast),
                        Some(diag::Interface_0_incorrectly_extends_interface_1),
                    );
                }
                self.check_index_constraints(t, symbol, false /*isStaticIndex*/);
            }
        }
        self.check_object_type_for_duplicate_declarations(node, false /*checkPrivateNames*/);
        for heritage_element in get_extends_heritage_clause_elements(self.ast, node) {
            if is_expression_with_type_arguments(self.ast, heritage_element) {
                let expr = heritage_element.expression(self.ast);
                if !is_entity_name_expression(self.ast, expr) || is_optional_chain(self.ast, expr) {
                    self.error(expr, diag::An_interface_can_only_extend_an_identifier_Slashqualified_name_with_optional_type_arguments, args![]);
                }
            }
            self.check_type_reference_node(heritage_element);
        }
        self.check_source_elements(node.members(self.ast));
        self.check_class_or_interface_for_duplicate_index_signatures(node);
        self.register_for_unused_identifiers_check(node);
    }

    // Go: checker/checker.go:5141 checkInheritedPropertiesAreIdentical
    pub fn check_inherited_properties_are_identical(&mut self, t: TypeId, type_node: Node) -> bool {
        let base_types = self.get_base_types(t);
        if base_types.len() < 2 {
            return true;
        }
        let mut seen: FxHashMap<String, InheritanceInfo> = FxHashMap::default();
        // PORT: Go `c.resolveDeclaredMembers(t)` returns `t.AsInterfaceType()`;
        // the declared members are read back from `t` after the call.
        self.resolve_declared_members(t);
        let declared_members = self.ty(t).as_interface_type().declared_members;
        for (id, p) in self.symbols.entries(declared_members) {
            if self.is_named_member(p, &id) {
                let name = self.ast.names.text(&self.sym(p).name).to_string();
                seen.insert(
                    name,
                    InheritanceInfo {
                        prop: p,
                        containing_type: t,
                    },
                );
            }
        }
        let mut identical = true;
        for base in base_types {
            let this_type = self.ty(t).as_interface_type().this_type;
            let base_with_this = self.get_type_with_this_argument(base, this_type, false);
            let properties = self.get_properties_of_type(base_with_this);
            for prop in properties {
                let prop_name = self.ast.names.text(&self.sym(prop).name).to_string();
                match seen.get(&prop_name).copied() {
                    None => {
                        seen.insert(
                            prop_name,
                            InheritanceInfo {
                                prop,
                                containing_type: base,
                            },
                        );
                    }
                    Some(existing) => {
                        let is_inherited_property = existing.containing_type != t;
                        if is_inherited_property
                            && !self.is_property_identical_to(existing.prop, prop)
                        {
                            identical = false;
                            let type_name1 = self.type_to_string(existing.containing_type);
                            let type_name2 = self.type_to_string(base);
                            let error_info = new_diagnostic_for_node(
                                self.ast,
                                type_node,
                                diag::Named_property_0_of_types_1_and_2_are_not_identical,
                                args![self.symbol_to_string(prop), type_name1, type_name2],
                            );
                            let t_name = self.type_to_string(t);
                            self.add_diagnostic(new_diagnostic_chain(
                                Some(error_info),
                                diag::Interface_0_cannot_simultaneously_extend_types_1_and_2,
                                args![t_name, type_name1, type_name2],
                            ));
                        }
                    }
                }
            }
        }
        identical
    }

    // Go: checker/checker.go:5173 isPropertyIdenticalTo
    pub fn is_property_identical_to(
        &mut self,
        source_prop: SymbolId,
        target_prop: SymbolId,
    ) -> bool {
        self.compare_properties(
            source_prop,
            target_prop,
            &mut |c: &mut Checker, s: TypeId, t: TypeId| c.compare_types_identical(s, t),
        ) != Ternary::FALSE
    }

    // Go: checker/checker.go:10269 checkClassExpression
    pub fn check_class_expression(&mut self, node: Node) -> TypeId {
        self.check_class_like_declaration(node);
        self.check_node_deferred(node);
        let symbol = self.get_symbol_of_declaration(node);
        self.get_type_of_symbol(symbol)
    }

    // Go: checker/checker.go:10331 checkClassExpressionDeferred
    pub fn check_class_expression_deferred(&mut self, node: Node) {
        self.check_source_elements(node.members(self.ast));
        self.register_for_unused_identifiers_check(node);
    }
}
