//! The stack that detects circular type resolution.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:19194 pushTypeResolution
    /// Push an entry on the type resolution stack. If an entry with the given target and the given property name
    /// is already on the stack, and no entries in between already have a type, then a circularity has occurred.
    /// In this case, the result values of the existing entry and all entries pushed after it are changed to false,
    /// and the value false is returned. Otherwise, the new entry is just pushed onto the stack, and true is returned.
    /// In order to see if the same query has already been done before, the target object and the propertyName both
    /// must match the one passed in.
    ///
    /// target: The symbol, type, or signature whose type is being queried
    /// property_name: The property name that should be used to query the target for its type
    pub fn push_type_resolution(
        &mut self,
        target: TypeSystemEntity,
        property_name: TypeSystemPropertyName,
    ) -> bool {
        let resolution_cycle_start_index =
            self.find_resolution_cycle_start_index(target, property_name);
        if resolution_cycle_start_index >= 0 {
            // A cycle was found
            // constvar1: `ConstTypeVariableMemo`.
            self.const_type_variable_memo.mark += 1;
            for i in resolution_cycle_start_index as usize..self.type_resolutions.len() {
                self.type_resolutions[i].result = false;
            }
            return false;
        }
        self.type_resolutions.push(TypeResolution {
            target,
            property_name,
            result: true,
        });
        true
    }

    // Go: checker/checker.go:19211 popTypeResolution
    /// Pop an entry from the type resolution stack and return its associated result value. The result value will
    /// be true if no circularities were detected, or false if a circularity was found.
    pub fn pop_type_resolution(&mut self) -> bool {
        let last = self
            .type_resolutions
            .pop()
            .expect("popTypeResolution on empty stack");
        last.result
    }

    // Go: checker/checker.go:19219 findResolutionCycleStartIndex
    pub fn find_resolution_cycle_start_index(
        &mut self,
        target: TypeSystemEntity,
        property_name: TypeSystemPropertyName,
    ) -> i32 {
        // PORT: the stack is searched to where the search starts
        // (`checker::work`, D-2112).
        self.spend(self.type_resolutions.len());
        let mut i = self.type_resolutions.len() as i32 - 1;
        while i >= self.resolution_start {
            let resolution = self.type_resolutions[i as usize];
            if self.type_resolution_has_property(&resolution) {
                return -1;
            }
            if resolution.target == target && resolution.property_name == property_name {
                return i;
            }
            i -= 1;
        }
        -1
    }

    // Go: checker/checker.go:19232 typeResolutionHasProperty
    pub fn type_resolution_has_property(&mut self, r: &TypeResolution) -> bool {
        let as_symbol = |e: TypeSystemEntity| match e {
            TypeSystemEntity::Symbol(s) => s,
            _ => panic!("interface conversion: TypeSystemEntity is not *ast.Symbol"),
        };
        let as_type = |e: TypeSystemEntity| match e {
            TypeSystemEntity::Type(t) => t,
            _ => panic!("interface conversion: TypeSystemEntity is not *Type"),
        };
        match r.property_name {
            // Go `Get` gives no id here: each push site read the symbol first.
            TypeSystemPropertyName::TYPE => self
                .value_symbol_links
                .get_noted(as_symbol(r.target))
                .resolved_type
                .is_some(),
            TypeSystemPropertyName::DECLARED_TYPE => self
                .type_alias_links
                .get(as_symbol(r.target))
                .declared_type
                .is_some(),
            TypeSystemPropertyName::RESOLVED_TYPE_ARGUMENTS => !self
                .ty(as_type(r.target))
                .as_type_reference()
                .resolved_type_arguments
                .is_nil(),
            TypeSystemPropertyName::RESOLVED_BASE_TYPES => {
                self.ty(as_type(r.target))
                    .as_interface_type()
                    .base_types_resolved
            }
            TypeSystemPropertyName::RESOLVED_BASE_CONSTRUCTOR_TYPE => self
                .ty(as_type(r.target))
                .as_interface_type()
                .resolved_base_constructor_type
                .is_some(),
            TypeSystemPropertyName::RESOLVED_RETURN_TYPE => match r.target {
                TypeSystemEntity::Signature(s) => self.sig(s).resolved_return_type.is_some(),
                _ => panic!("interface conversion: TypeSystemEntity is not *Signature"),
            },
            TypeSystemPropertyName::RESOLVED_BASE_CONSTRAINT => self
                .ty(as_type(r.target))
                .as_constrained_type()
                .resolved_base_constraint
                .is_some(),
            TypeSystemPropertyName::INITIALIZER_IS_UNDEFINED => match r.target {
                TypeSystemEntity::Node(n) => self
                    .node_links
                    .get(n)
                    .flags
                    .intersects(NodeCheckFlags::INITIALIZER_IS_UNDEFINED_COMPUTED),
                _ => panic!("interface conversion: TypeSystemEntity is not *ast.Node"),
            },
            // Go `Get` gives no id here: each push site read the symbol first.
            TypeSystemPropertyName::WRITE_TYPE => self
                .value_symbol_links
                .get_noted(as_symbol(r.target))
                .write_type
                .is_some(),
            TypeSystemPropertyName::ALIAS_TARGET => self
                .alias_symbol_links
                .get(as_symbol(r.target))
                .alias_target
                .is_some(),
            _ => panic!("Unhandled case in typeResolutionHasProperty"),
        }
    }

    // Go: checker/checker.go:19258 reportCircularityError
    pub fn report_circularity_error(&mut self, symbol: SymbolId) -> TypeId {
        let declaration = self.sym(symbol).value_declaration;
        // Check if variable has type annotation that circularly references the variable itself
        if declaration.is_some() {
            if declaration.type_(self.ast).is_some() {
                let name = self.symbol_to_string(symbol);
                self.error(
                    declaration,
                    diag::X_0_is_referenced_directly_or_indirectly_in_its_own_type_annotation,
                    args![name],
                );
                return self.error_type;
            }
            // Check if variable has initializer that circularly references the variable itself
            if self.no_implicit_any
                && (!is_parameter_declaration(self.ast, declaration)
                    || declaration.initializer(self.ast).is_some())
            {
                let name = self.symbol_to_string(symbol);
                self.error(
                    declaration,
                    diag::X_0_implicitly_has_type_any_because_it_does_not_have_a_type_annotation_and_is_referenced_directly_or_indirectly_in_its_own_initializer,
                    args![name],
                );
            }
        } else if self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            let node = self.get_declaration_of_alias_symbol(symbol);
            if node.is_some() {
                let name = self.symbol_to_string(symbol);
                self.error(
                    node,
                    diag::Circular_definition_of_import_alias_0,
                    args![name],
                );
            }
        }
        // Circularities could also result from parameters in function expressions that end up
        // having themselves as contextual types following type argument inference. In those cases
        // we have already reported an implicit any error so we don't report anything here.
        self.any_type
    }
}
