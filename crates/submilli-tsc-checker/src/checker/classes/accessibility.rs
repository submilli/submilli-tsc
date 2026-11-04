//! Whether a property access is allowed: `private`, `protected`, `abstract`, the
//! declaring class, and the walk over enclosing classes.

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
    // Go: checker/checker.go:11988 checkPropertyAccessibility
    // Check whether the requested property access is valid.
    // Returns true if node is a valid property access, and false otherwise.
    // @param node The node to be checked.
    // @param isSuper True if the access is from `super.`.
    // @param type The type of the object whose property is being accessed. (Not the type of the property.)
    // @param prop The symbol for the property being accessed.
    pub fn check_property_accessibility(
        &mut self,
        node: Node,
        is_super: bool,
        writing: bool,
        t: TypeId,
        prop: SymbolId,
    ) -> bool {
        self.check_property_accessibility_ex(
            node, is_super, writing, t, prop, true, /*reportError*/
        )
    }

    // Go: checker/checker.go:11992 checkPropertyAccessibilityEx
    pub fn check_property_accessibility_ex(
        &mut self,
        node: Node,
        is_super: bool,
        writing: bool,
        t: TypeId,
        prop: SymbolId,
        report_error: bool, /*  = true */
    ) -> bool {
        let mut error_node = Node::NIL;
        if report_error {
            error_node = match node.kind(self.ast) {
                SyntaxKind::PropertyAccessExpression => node.name(self.ast),
                SyntaxKind::QualifiedName => node.right(self.ast),
                SyntaxKind::ImportType => node,
                SyntaxKind::BindingElement => get_binding_element_property_name(self.ast, node),
                _ => node.name(self.ast),
            };
        }
        self.check_property_accessibility_at_location(node, is_super, writing, t, prop, error_node)
    }

    // Go: checker/checker.go:12021 checkPropertyAccessibilityAtLocation
    // Check whether the requested property can be accessed at the requested location.
    // Returns true if node is a valid property access, and false otherwise.
    // @param location The location node where we want to check if the property is accessible.
    // @param isSuper True if the access is from `super.`.
    // @param writing True if this is a write property access, false if it is a read property access.
    // @param containingType The type of the object whose property is being accessed. (Not the type of the property.)
    // @param prop The symbol for the property being accessed.
    // @param errorNode The node where we should report an invalid property access error, or undefined if we should not report errors.
    pub fn check_property_accessibility_at_location(
        &mut self,
        location: Node,
        is_super: bool,
        writing: bool,
        containing_type: TypeId,
        prop: SymbolId,
        error_node: Node,
    ) -> bool {
        let mut containing_type = containing_type;
        let flags = self.get_declaration_modifier_flags_from_symbol_ex(prop, writing);
        if is_super {
            // TS 1.0 spec (April 2014): 4.8.2
            // - In a constructor, instance member function, instance member accessor, or
            //   instance member variable initializer where this references a derived class instance,
            //   a super property access is permitted and must specify a public instance member function of the base class.
            // - In a static member function or static member accessor
            //   where this references the constructor function object of a derived class,
            //   a super property access is permitted and must specify a public static member function of the base class.
            if flags.intersects(ModifierFlags::ABSTRACT) {
                // A method cannot be accessed in a super property access if the method is abstract.
                // This error could mask a private property access error. But, a member
                // cannot simultaneously be private and abstract, so this will trigger an
                // additional error elsewhere.
                if error_node.is_some() {
                    let prop_string = self.symbol_to_string(prop);
                    let declaring_class = self.get_declaring_class(prop);
                    let class_string = self.type_to_string(declaring_class);
                    self.error(
                        error_node,
                        diag::Abstract_method_0_in_class_1_cannot_be_accessed_via_super_expression,
                        args![prop_string, class_string],
                    );
                }
                return false;
            }
            // A class field cannot be accessed via super.* from a derived class.
            // This is true for both [[Set]] (old) and [[Define]] (ES spec) semantics.
            if !flags.intersects(ModifierFlags::STATIC)
                && self
                    .sym(prop)
                    .declarations
                    .iter()
                    .any(|&d| is_class_instance_property(self.ast, d))
            {
                if error_node.is_some() {
                    let prop_string = self.symbol_to_string(prop);
                    self.error(
                        error_node,
                        diag::Class_field_0_defined_by_the_parent_class_is_not_accessible_in_the_child_class_via_super,
                        args![prop_string],
                    );
                }
                return false;
            }
        }
        // Referencing abstract properties within their own constructors is not allowed
        if flags.intersects(ModifierFlags::ABSTRACT)
            && self.symbol_has_non_method_declaration(prop)
            && (is_this_property(self.ast, location)
                || is_this_initialized_object_binding_expression(self.ast, location)
                || is_object_binding_pattern(self.ast, location.parent(self.ast))
                    && is_this_initialized_declaration(
                        self.ast,
                        location.parent(self.ast).parent(self.ast),
                    ))
        {
            let parent_symbol = self.get_parent_of_symbol(prop);
            if parent_symbol.is_some()
                && self.sym(parent_symbol).flags.intersects(SymbolFlags::CLASS)
                && self.is_node_used_during_class_initialization(location)
            {
                if error_node.is_some() {
                    let prop_string = self.symbol_to_string(prop);
                    let parent_string = self.symbol_to_string(parent_symbol);
                    self.error(
                        error_node,
                        diag::Abstract_property_0_in_class_1_cannot_be_accessed_in_the_constructor,
                        args![prop_string, parent_string],
                    );
                }
                return false;
            }
        }
        // Public properties are otherwise accessible.
        if !flags.intersects(ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER) {
            return true;
        }
        // Property is known to be private or protected at this point
        // Private property is accessible if the property is within the declaring class
        if flags.intersects(ModifierFlags::PRIVATE) {
            let mut declaring_class_declaration = Node::NIL;
            let parent = self.get_parent_of_symbol(prop);
            if parent.is_some() {
                declaring_class_declaration =
                    get_class_like_declaration_of_symbol(self.ast, &self.symbols, parent);
            }
            if declaring_class_declaration.is_nil()
                || !self.is_node_within_class(location, declaring_class_declaration)
            {
                if error_node.is_some() {
                    let mut class = self.get_declaring_class(prop);
                    if class.is_nil() {
                        class = containing_type;
                    }
                    let prop_string = self.symbol_to_string(prop);
                    let class_string = self.type_to_string(class);
                    self.error(
                        error_node,
                        diag::Property_0_is_private_and_only_accessible_within_class_1,
                        args![prop_string, class_string],
                    );
                }
                return false;
            }
            return true;
        }
        // Property is known to be protected at this point
        // All protected properties of a supertype are accessible in a super access
        if is_super {
            return true;
        }
        // Find the first enclosing class that has the declaring classes of the protected constituents
        // of the property as base classes
        let mut enclosing_class = TypeId::NIL;
        let mut container = get_containing_class(self.ast, location);
        while container.is_some() {
            let container_symbol = self.get_symbol_of_declaration(container);
            let class = self.get_declared_type_of_symbol(container_symbol);
            if self.is_class_derived_from_declaring_classes(class, prop, writing) {
                enclosing_class = class;
                break;
            }
            container = get_containing_class(self.ast, container);
        }
        // A protected property is accessible if the property is within the declaring class or classes derived from it
        if enclosing_class.is_nil() {
            // allow PropertyAccessibility if context is in function with this parameter
            // static member access is disallowed
            let class = self.get_enclosing_class_from_this_parameter(location);
            if class.is_some() && self.is_class_derived_from_declaring_classes(class, prop, writing)
            {
                enclosing_class = class;
            }
            if flags.intersects(ModifierFlags::STATIC) || enclosing_class.is_nil() {
                if error_node.is_some() {
                    let mut class = self.get_declaring_class(prop);
                    if class.is_nil() {
                        class = containing_type;
                    }
                    let prop_string = self.symbol_to_string(prop);
                    let class_string = self.type_to_string(class);
                    self.error(
                        error_node,
                        diag::Property_0_is_protected_and_only_accessible_within_class_1_and_its_subclasses,
                        args![prop_string, class_string],
                    );
                }
                return false;
            }
        }
        // No further restrictions for static properties
        if flags.intersects(ModifierFlags::STATIC) {
            return true;
        }
        if self
            .ty(containing_type)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            // get the original type -- represented as the type constraint of the 'this' type
            if self.ty(containing_type).as_type_parameter().is_this_type {
                containing_type = self.get_constraint_of_type_parameter(containing_type);
            } else {
                containing_type = self.get_base_constraint_of_type(containing_type);
            }
        }
        if containing_type.is_nil() || !self.has_base_type(containing_type, enclosing_class) {
            if error_node.is_some() && containing_type.is_some() {
                let prop_string = self.symbol_to_string(prop);
                let enclosing_string = self.type_to_string(enclosing_class);
                let containing_string = self.type_to_string(containing_type);
                self.error(
                    error_node,
                    diag::Property_0_is_protected_and_only_accessible_through_an_instance_of_class_1_This_is_an_instance_of_class_2,
                    args![prop_string, enclosing_string, containing_string],
                );
            }
            return false;
        }
        true
    }

    // Go: checker/checker.go:12136 symbolHasNonMethodDeclaration
    pub fn symbol_has_non_method_declaration(&mut self, symbol: SymbolId) -> bool {
        self.for_each_property(symbol, &mut |c: &mut Checker, prop: SymbolId| {
            !c.sym(prop).flags.intersects(SymbolFlags::METHOD)
        })
    }

    // Go: checker/checker.go:12142 forEachProperty
    // Invoke the callback for each underlying property symbol of the given symbol and return the first
    // value that isn't undefined.
    pub fn for_each_property(
        &mut self,
        prop: SymbolId,
        callback: &mut dyn FnMut(&mut Checker, SymbolId) -> bool,
    ) -> bool {
        if !self.sym(prop).check_flags.intersects(CheckFlags::SYNTHETIC) {
            return callback(self, prop);
        }
        let containing_type = self
            .value_symbol_links
            .get_by_id(&self.symbols, prop)
            .containing_type;
        let types = self.ty(containing_type).types_list();
        let name = self.sym(prop).name.clone();
        for t in types {
            let p = self.get_property_of_type(t, &name);
            if p.is_some() && self.for_each_property(p, callback) {
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:12156 getDeclaringClass
    // Return the declaring class type of a property or undefined if property not declared in class
    pub fn get_declaring_class(&mut self, prop: SymbolId) -> TypeId {
        let parent = self.sym(prop).parent;
        if parent.is_some() && self.sym(parent).flags.intersects(SymbolFlags::CLASS) {
            let parent_of_symbol = self.get_parent_of_symbol(prop);
            return self.get_declared_type_of_symbol(parent_of_symbol);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:12164 isValidOverrideOf
    // Return true if source property is a valid override of protected parts of target property.
    pub fn is_valid_override_of(&mut self, source_prop: SymbolId, target_prop: SymbolId) -> bool {
        !self.for_each_property(target_prop, &mut |c: &mut Checker, tp: SymbolId| {
            if c.get_declaration_modifier_flags_from_symbol(tp)
                .intersects(ModifierFlags::PROTECTED)
            {
                let declaring_class = c.get_declaring_class(tp);
                return !c.is_property_in_class_derived_from(source_prop, declaring_class);
            }
            false
        })
    }

    // Go: checker/checker.go:12175 isPropertyInClassDerivedFrom
    // Return true if some underlying source property is declared in a class that derives
    // from the given base class.
    pub fn is_property_in_class_derived_from(
        &mut self,
        prop: SymbolId,
        base_class: TypeId,
    ) -> bool {
        self.for_each_property(prop, &mut |c: &mut Checker, sp: SymbolId| {
            let source_class = c.get_declaring_class(sp);
            if source_class.is_some() {
                return c.has_base_type(source_class, base_class);
            }
            false
        })
    }

    // Go: checker/checker.go:12185 isNodeUsedDuringClassInitialization
    pub fn is_node_used_during_class_initialization(&mut self, node: Node) -> bool {
        find_ancestor_or_quit(self.ast, node, |element| {
            if is_constructor_declaration(self.ast, element)
                && node_is_present(self.ast, element.body(self.ast))
                || is_property_declaration(self.ast, element)
            {
                FindAncestorResult::FIND_ANCESTOR_TRUE
            } else if is_class_like(self.ast, element)
                || is_function_like_declaration(self.ast, element)
            {
                FindAncestorResult::FIND_ANCESTOR_QUIT
            } else {
                FindAncestorResult::FIND_ANCESTOR_FALSE
            }
        })
        .is_some()
    }

    // Go: checker/checker.go:12196 isNodeWithinClass
    pub fn is_node_within_class(&mut self, node: Node, class_declaration: Node) -> bool {
        self.for_each_enclosing_class(node, &mut |_c: &mut Checker, n: Node| {
            n == class_declaration
        })
    }

    // Go: checker/checker.go:12200 forEachEnclosingClass
    pub fn for_each_enclosing_class(
        &mut self,
        node: Node,
        callback: &mut dyn FnMut(&mut Checker, Node) -> bool,
    ) -> bool {
        let mut containing_class = get_containing_class(self.ast, node);
        while containing_class.is_some() {
            let result = callback(self, containing_class);
            if result {
                return true;
            }
            containing_class = get_containing_class(self.ast, containing_class);
        }
        false
    }

    // Go: checker/checker.go:12214 isClassDerivedFromDeclaringClasses
    // Return true if the given class derives from each of the declaring classes of the protected
    // constituents of the given property.
    pub fn is_class_derived_from_declaring_classes(
        &mut self,
        check_class: TypeId,
        prop: SymbolId,
        writing: bool,
    ) -> bool {
        !self.for_each_property(prop, &mut |c: &mut Checker, p: SymbolId| {
            if c.get_declaration_modifier_flags_from_symbol_ex(p, writing)
                .intersects(ModifierFlags::PROTECTED)
            {
                let declaring_class = c.get_declaring_class(p);
                return !c.has_base_type(check_class, declaring_class);
            }
            false
        })
    }

    // Go: checker/checker.go:12223 getEnclosingClassFromThisParameter
    pub fn get_enclosing_class_from_this_parameter(&mut self, node: Node) -> TypeId {
        // 'this' type for a node comes from, in priority order...
        // 1. The type of a syntactic 'this' parameter in the enclosing function scope
        let this_parameter = get_this_parameter_from_node_context(self.ast, node);
        let mut this_type = TypeId::NIL;
        if this_parameter.is_some() && this_parameter.type_(self.ast).is_some() {
            this_type = self.get_type_from_type_node(this_parameter.type_(self.ast));
        }
        if this_type.is_some() {
            // 2. The constraint of a type parameter used for an explicit 'this' parameter
            if self
                .ty(this_type)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            {
                this_type = self.get_constraint_of_type_parameter(this_type);
            }
        } else {
            // 3. The 'this' parameter of a contextual type
            let this_container = get_this_container(
                self.ast, node, false, /*includeArrowFunctions*/
                false, /*includeClassComputedPropertyName*/
            );
            if this_container.is_some() && is_function_like(self.ast, this_container) {
                this_type = self.get_contextual_this_parameter_type(this_container);
            }
        }
        if this_type.is_some()
            && self
                .ty(this_type)
                .object_flags
                .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
        {
            return self.get_target_type(this_type);
        }
        TypeId::NIL
    }
}
