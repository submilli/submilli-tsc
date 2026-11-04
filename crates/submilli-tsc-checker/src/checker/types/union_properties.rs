//! Properties of unions and intersections, built on demand.

use crate::prelude::*;
use smallvec::SmallVec;

/// Go `temporaryPropertyCounts` (utilities.go:936): the declaration count of
/// each property name of an intersection in first-seen order, keyed by the
/// name id (`some_property_reduces_to_never`). The free maps are in the
/// `Checker` field `free_property_counts`.
pub(crate) type TemporaryPropertyCounts = FxIndexMap<u32, i32>;

/// `is_reserved_member_name` of a symbol table key.
// PERF: a reserved name starts with `INTERNAL_SYMBOL_NAME_PREFIX`, and
// exactly those names have the `Name::is_internal` bit (set from the text
// at intern time), so a normal name reads no text.
#[inline]
pub(crate) fn is_reserved_member_name_of(ast: &Ast, name: &Name) -> bool {
    let reserved = name.is_internal() && is_reserved_member_name(ast.names.text(name));
    debug_assert_eq!(reserved, is_reserved_member_name(ast.names.text(name)));
    reserved
}

impl<'a> Checker<'a> {
    /**
     * If the given type is an object type and that type has a property by the given name,
     * return the symbol for that property. Otherwise return undefined.
     */
    // Go: checker/checker.go:21844 getPropertyOfObjectType
    pub fn get_property_of_object_type(&mut self, t: TypeId, name: &Name) -> SymbolId {
        if self.ty(t).flags.intersects(TypeFlags::OBJECT) {
            let members = self.resolve_structured_type_members(t).members;
            let symbol = self.symbols.get(members, name);
            if symbol.is_some() && self.symbol_is_value(symbol) {
                return symbol;
            }
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:21855 getPropertyOfUnionOrIntersectionType
    pub fn get_property_of_union_or_intersection_type(
        &mut self,
        t: TypeId,
        name: &Name,
        skip_object_function_property_augment: bool,
    ) -> SymbolId {
        let prop =
            self.get_union_or_intersection_property(t, name, skip_object_function_property_augment);
        // We need to filter out partial properties in union types
        if prop.is_some()
            && self
                .sym(prop)
                .check_flags
                .intersects(CheckFlags::READ_PARTIAL)
        {
            return SymbolId::NIL;
        }
        prop
    }

    // Return the symbol for a given property in a union or intersection type, or undefined if the property
    // does not exist in any constituent type. Note that the returned property may only be present in some
    // constituents, in which case the isPartial flag is set when the containing type is union type. We need
    // these partial properties when identifying discriminant properties, but otherwise they are filtered out
    // and do not appear to be present in the union type.
    // Go: checker/checker.go:21869 getUnionOrIntersectionProperty
    pub fn get_union_or_intersection_property(
        &mut self,
        t: TypeId,
        name: &Name,
        skip_object_function_property_augment: bool,
    ) -> SymbolId {
        let cache = self.property_cache_table(t, skip_object_function_property_augment);
        let prop = self.symbols.get(cache, name);
        if prop.is_some() {
            return prop;
        }
        let prop = self.create_union_or_intersection_property(
            t,
            name,
            skip_object_function_property_augment,
        );
        if prop.is_some() {
            let name = *name;
            self.symbols.set(cache, &name, prop);
            // Propagate an entry from the non-augmented cache to the augmented cache unless the property is partial.
            if skip_object_function_property_augment
                && !self.sym(prop).check_flags.intersects(CheckFlags::PARTIAL)
            {
                let augmented_cache = self.property_cache_table(t, false);
                // PORT: Go `if augmentedCache[name] == nil { ... = prop }` in
                // one lookup.
                self.symbols.set_if_absent(augmented_cache, &name, prop);
            }
        }
        prop
    }

    /// Go `ast.GetSymbolTable(&t.AsUnionOrIntersectionType().propertyCache)`,
    /// or of `propertyCacheWithoutFunctionPropertyAugment` when
    /// `without_augment`: the table, made when it is nil.
    // PERF: a table that exists is read with one cast and not written back.
    fn property_cache_table(&mut self, t: TypeId, without_augment: bool) -> SymbolTable {
        let u = self.ty(t).as_union_or_intersection_type();
        let table = if without_augment {
            u.property_cache_without_function_property_augment
        } else {
            u.property_cache
        };
        if table.is_some() {
            return table;
        }
        let table = self.symbols.new_table();
        let u = self.ty_mut(t).as_union_or_intersection_type_mut();
        if without_augment {
            u.property_cache_without_function_property_augment = table;
        } else {
            u.property_cache = table;
        }
        table
    }

    // Go: checker/checker.go:21893 createUnionOrIntersectionProperty
    pub fn create_union_or_intersection_property(
        &mut self,
        containing_type: TypeId,
        name: &Name,
        skip_object_function_property_augment: bool,
    ) -> SymbolId {
        let mut prop_flags = SymbolFlags::NONE;
        let mut single_prop = SymbolId::NIL;
        // PORT: Go `orderedSet[*ast.Symbol]` is a list here, kept free of
        // duplicates by `ordered_symbol_set_add`. Most sets hold a few symbols.
        // PERF: `prop_set`, `index_types` and `prop_types` are short, so they
        // live on the stack up to their inline size.
        let mut prop_set: SmallVec<[SymbolId; 8]> = SmallVec::new();
        let mut prop_set_index: FxHashSet<SymbolId> = FxHashSet::default();
        let mut index_types: SmallVec<[TypeId; 4]> = SmallVec::new();
        let is_union = self.ty(containing_type).flags.intersects(TypeFlags::UNION);
        // Flags we want to propagate to the result if they exist in all source symbols
        let mut check_flags = CheckFlags::NONE;
        let mut optional_flag = SymbolFlags::NONE;
        if !is_union {
            check_flags = CheckFlags::READONLY;
            optional_flag = SymbolFlags::OPTIONAL;
        }
        let mut synthetic_flag = CheckFlags::SYNTHETIC_METHOD;
        let mut merged_instantiations = false;
        // PERF: the constituents are read from a copy of the list (no
        // element copy), not from the containing type at each step.
        let types = self.ty(containing_type).types_list();
        // PERF: Go `getApplicableIndexInfoForName(t, name)` tests
        // `isLateBoundName(name)` and makes or finds the string literal type
        // of `name` for each constituent that lacks the property. Here the
        // test is made once, and the type at the first such constituent,
        // where Go first makes it; later constituents use it.
        // PERF: intern1 fix 1. A `Name` that is not internal is not late
        // bound, with no text read.
        let late_bound_name = name.is_internal() && is_late_bound_name(self.ast.names.text(name));
        let mut name_literal_type = TypeId::NIL;
        for &current in types.iter() {
            let t = self.get_apparent_type(current);
            if !self.is_error_type(t) && !self.ty(t).flags.intersects(TypeFlags::NEVER) {
                let prop = self.get_property_of_type_ex(
                    t,
                    name,
                    skip_object_function_property_augment,
                    false,
                );
                let modifiers;
                if prop.is_some() {
                    modifiers = self.get_declaration_modifier_flags_from_symbol(prop);
                    let write_modifiers = self
                        .get_declaration_modifier_flags_from_symbol_ex(prop, true /*isWrite*/);
                    let prop_symbol_flags = self.sym(prop).flags;
                    if prop_symbol_flags.intersects(SymbolFlags::CLASS_MEMBER) {
                        if is_union {
                            optional_flag |= prop_symbol_flags & SymbolFlags::OPTIONAL;
                        } else {
                            optional_flag = optional_flag & prop_symbol_flags;
                        }
                    }
                    if single_prop.is_nil() {
                        single_prop = prop;
                        let accessor = prop_symbol_flags & SymbolFlags::ACCESSOR;
                        prop_flags = if accessor != SymbolFlags::NONE {
                            accessor
                        } else {
                            SymbolFlags::PROPERTY
                        };
                    } else if prop != single_prop {
                        let is_instantiation =
                            self.get_target_symbol(prop) == self.get_target_symbol(single_prop);
                        // If the symbols are instances of one another with identical types - consider the symbols
                        // equivalent and just use the first one, which thus allows us to avoid eliding private
                        // members when intersecting a (this-)instantiations of a class with its raw base or another instance
                        if is_instantiation
                            && self.compare_properties(
                                single_prop,
                                prop,
                                &mut |_c: &mut Checker, s: TypeId, t: TypeId| {
                                    compare_types_equal(s, t)
                                },
                            ) == Ternary::TRUE
                        {
                            // If we merged instantiations of a generic type, we replicate the symbol parent resetting behavior we used
                            // to do when we recorded multiple distinct symbols so that we still get, eg, `Array<T>.length` printed
                            // back and not `Array<string>.length` when we're looking at a `.length` access on a `string[] | number[]`
                            let single_parent = self.sym(single_prop).parent;
                            merged_instantiations = single_parent.is_some()
                                && !self
                                    .get_local_type_parameters_of_class_or_interface_or_type_alias(
                                        single_parent,
                                    )
                                    .is_empty();
                        } else {
                            if prop_set.is_empty() {
                                ordered_symbol_set_add(
                                    &mut prop_set,
                                    &mut prop_set_index,
                                    single_prop,
                                );
                            }
                            ordered_symbol_set_add(&mut prop_set, &mut prop_set_index, prop);
                        }
                        // classes created by mixins are represented as intersections
                        // and overriding a property in a derived class redefines it completely at runtime
                        // so a get accessor can't be merged with a set accessor in a base class,
                        // for that reason the accessor flags are only used when they are the same in all constituents
                        if prop_flags.intersects(SymbolFlags::ACCESSOR)
                            && (prop_symbol_flags & SymbolFlags::ACCESSOR)
                                != (prop_flags & SymbolFlags::ACCESSOR)
                        {
                            prop_flags =
                                prop_flags.without(SymbolFlags::ACCESSOR) | SymbolFlags::PROPERTY;
                        }
                    }
                    if is_union && self.is_readonly_symbol(prop) {
                        check_flags |= CheckFlags::READONLY;
                    } else if !is_union && !self.is_readonly_symbol(prop) {
                        check_flags = check_flags.without(CheckFlags::READONLY);
                    }
                    if modifiers.intersects(ModifierFlags::PROTECTED)
                        && !modifiers.intersects(ModifierFlags::PUBLIC)
                    {
                        check_flags |= CheckFlags::CONTAINS_PROTECTED;
                    } else if modifiers.intersects(ModifierFlags::PRIVATE)
                        && !modifiers.intersects(ModifierFlags::PUBLIC)
                    {
                        check_flags |= CheckFlags::CONTAINS_PRIVATE;
                    } else {
                        check_flags |= CheckFlags::CONTAINS_PUBLIC;
                    }
                    if write_modifiers.intersects(ModifierFlags::PROTECTED)
                        && !write_modifiers.intersects(ModifierFlags::PUBLIC)
                    {
                        check_flags |= CheckFlags::CONTAINS_WRITE_PROTECTED;
                    } else if write_modifiers.intersects(ModifierFlags::PRIVATE)
                        && !write_modifiers.intersects(ModifierFlags::PUBLIC)
                    {
                        check_flags |= CheckFlags::CONTAINS_WRITE_PRIVATE;
                    } else {
                        check_flags |= CheckFlags::CONTAINS_WRITE_PUBLIC;
                    }
                    if modifiers.intersects(ModifierFlags::STATIC) {
                        check_flags |= CheckFlags::CONTAINS_STATIC;
                    }
                    if !self.is_prototype_property(prop) {
                        synthetic_flag = CheckFlags::SYNTHETIC_PROPERTY;
                    }
                } else if is_union {
                    let mut index_info = IndexInfoId::NIL;
                    if !late_bound_name {
                        if name_literal_type.is_nil() {
                            name_literal_type =
                                self.get_string_literal_type(self.ast.names.text(name));
                        }
                        index_info = self.get_applicable_index_info(t, name_literal_type);
                    }
                    if index_info.is_some() {
                        prop_flags =
                            prop_flags.without(SymbolFlags::ACCESSOR) | SymbolFlags::PROPERTY;
                        let readonly = if self.index_info(index_info).is_readonly {
                            CheckFlags::READONLY
                        } else {
                            CheckFlags::NONE
                        };
                        check_flags |= CheckFlags::WRITE_PARTIAL | readonly;
                        if self.is_tuple_type(t) {
                            let mut index_type = self.get_rest_type_of_tuple_type(t);
                            if index_type.is_nil() {
                                index_type = self.undefined_type;
                            }
                            index_types.push(index_type);
                        } else {
                            index_types.push(self.index_info(index_info).value_type);
                        }
                    } else if self.is_object_literal_type(t)
                        && !self
                            .ty(t)
                            .object_flags
                            .intersects(ObjectFlags::CONTAINS_SPREAD)
                    {
                        check_flags |= CheckFlags::WRITE_PARTIAL;
                        index_types.push(self.undefined_type);
                    } else {
                        check_flags |= CheckFlags::READ_PARTIAL;
                    }
                }
            }
        }
        if single_prop.is_nil() {
            // No property was found
            return SymbolId::NIL;
        }
        if is_union
            && (!prop_set.is_empty() || check_flags.intersects(CheckFlags::PARTIAL))
            && check_flags.intersects(
                CheckFlags::CONTAINS_PRIVATE
                    | CheckFlags::CONTAINS_PROTECTED
                    | CheckFlags::CONTAINS_WRITE_PRIVATE
                    | CheckFlags::CONTAINS_WRITE_PROTECTED,
            )
            && !(!prop_set.is_empty() && self.has_common_declaration(&prop_set))
        {
            // A property in a union has a private or protected declaration in one constituent, but is missing
            // or has a different declaration in another constituent. If the private or protected declaration is
            // for reading, we don't create a property.
            if check_flags.intersects(CheckFlags::CONTAINS_PRIVATE | CheckFlags::CONTAINS_PROTECTED)
            {
                return SymbolId::NIL;
            }
            // Otherwise, if the private or protected declaration is for writing, reduce accessibility to that of
            // the most restricted constituent.
            if check_flags.intersects(CheckFlags::CONTAINS_WRITE_PRIVATE) {
                check_flags = check_flags.without(
                    CheckFlags::CONTAINS_WRITE_PUBLIC | CheckFlags::CONTAINS_WRITE_PROTECTED,
                );
            } else if check_flags.intersects(CheckFlags::CONTAINS_WRITE_PROTECTED) {
                check_flags = check_flags.without(CheckFlags::CONTAINS_WRITE_PUBLIC);
            }
        }
        if prop_set.is_empty()
            && !check_flags.intersects(CheckFlags::READ_PARTIAL)
            && index_types.is_empty()
        {
            if !merged_instantiations {
                return single_prop;
            }
            // No symbol from a union/intersection should have a `.parent` set (since unions/intersections don't act as symbol parents)
            // Unless that parent is "reconstituted" from the "first value declaration" on the symbol (which is likely different than its instantiated parent!)
            // They also have a `.containingType` set, which affects some services endpoints behavior, like `getRootSymbol`
            let mut single_prop_type = TypeId::NIL;
            let mut single_prop_mapper = MapperId::NIL;
            if self
                .sym(single_prop)
                .flags
                .intersects(SymbolFlags::TRANSIENT)
            {
                let links = self
                    .value_symbol_links
                    .get_by_id(&self.symbols, single_prop);
                single_prop_type = links.resolved_type;
                single_prop_mapper = links.mapper;
            }
            let clone = self.create_symbol_with_type(single_prop, single_prop_type);
            let value_declaration = self.sym(single_prop).value_declaration;
            if value_declaration.is_some() {
                let parent = self.sym(value_declaration.symbol(self.ast)).parent;
                self.sym_mut(clone).parent = parent;
            }
            // PORT: Go reads the links of `clone` before it gets the write
            // type of `single_prop` (checker.go:22041-22044). The order is
            // the same in effect: `create_symbol_with_type` gave `clone` its
            // id (Go's does too, checker.go:22170), so that read gives no
            // id, and the write type does not read `clone`. Go's order needs
            // a second read of the links here, which cost zod 0.012% more
            // --singleThreaded instructions (followups76).
            let write_type = self.get_write_type_of_symbol(single_prop);
            let links = self.value_symbol_links.get_by_id(&self.symbols, clone);
            links.containing_type = containing_type;
            links.mapper = single_prop_mapper;
            links.write_type = write_type;
            return clone;
        }
        if prop_set.is_empty() {
            prop_set.push(single_prop);
        }
        let declaration_count = prop_set
            .iter()
            .map(|&prop| self.sym(prop).declarations.len())
            .sum();
        // PERF: the declarations are collected on the stack. A list of 0 or 1
        // declarations is stored with no heap list (no malloc). A longer list
        // moves into one `Vec` for `Declarations::from`, as before.
        let mut declarations: SmallVec<[Node; 4]> = SmallVec::with_capacity(declaration_count);
        // PERF: Go `core.AppendIfUnique` scans the list for each declaration,
        // which is quadratic in a long list (blueprint: 43k calls with 181
        // declarations, 178 of them distinct; the scans were about half of
        // its check). A long list keeps a set of its nodes beside it
        // (`DeclarationSet`); the list and its order stay Go's.
        let mut declaration_set = DeclarationSet::default();
        let mut first_type = TypeId::NIL;
        let mut name_type = TypeId::NIL;
        let mut prop_types: SmallVec<[TypeId; 4]> =
            SmallVec::with_capacity(prop_set.len() + index_types.len());
        // PORT: Go nil slice `writeTypes` is `None`.
        let mut write_types: Option<Vec<TypeId>> = None;
        let mut first_value_declaration = Node::NIL;
        let mut has_non_uniform_value_declaration = false;
        for &prop in &prop_set {
            let prop_value_declaration = self.sym(prop).value_declaration;
            if first_value_declaration.is_nil() {
                first_value_declaration = prop_value_declaration;
            } else if prop_value_declaration.is_some()
                && prop_value_declaration != first_value_declaration
            {
                has_non_uniform_value_declaration = true;
            }
            for &declaration in self.sym(prop).declarations.iter() {
                // Go: core.AppendIfUnique
                declaration_set.add(&mut declarations, declaration, declaration_count);
            }
            let t = self.get_type_of_symbol(prop);
            if first_type.is_nil() {
                first_type = t;
                name_type = self
                    .value_symbol_links
                    .get_by_id(&self.symbols, prop)
                    .name_type;
            }
            let write_type = self.get_write_type_of_symbol(prop);
            if write_types.is_some() || write_type != t {
                if write_types.is_none() {
                    write_types = Some(prop_types.to_vec());
                }
                write_types.as_mut().unwrap().push(write_type);
            }
            if t != first_type {
                check_flags |= CheckFlags::HAS_NON_UNIFORM_TYPE;
            }
            if self.is_literal_type(t) || self.is_pattern_literal_type(t) {
                check_flags |= CheckFlags::HAS_LITERAL_TYPE;
            }
            if self.ty(t).flags.intersects(TypeFlags::NEVER) && t != self.unique_literal_type {
                check_flags |= CheckFlags::HAS_NEVER_TYPE;
            }
            prop_types.push(t);
        }
        prop_types.extend(index_types.iter().copied());
        let result = self.new_symbol_ex(
            prop_flags | optional_flag,
            *name,
            check_flags | synthetic_flag,
        );
        let declarations = if declarations.len() < 2 {
            let mut list = Declarations::default();
            if let Some(&node) = declarations.first() {
                list.push(node);
            }
            list
        } else {
            Declarations::from(declarations.into_vec())
        };
        self.sym_mut(result).declarations = declarations;
        if !has_non_uniform_value_declaration && first_value_declaration.is_some() {
            self.sym_mut(result).value_declaration = first_value_declaration;
            // Inherit information about parent type.
            let parent = self.sym(first_value_declaration.symbol(self.ast)).parent;
            self.sym_mut(result).parent = parent;
        }
        {
            let links = self.value_symbol_links.get_by_id(&self.symbols, result);
            links.containing_type = containing_type;
            links.name_type = name_type;
        }
        if prop_types.len() > 2 {
            // When `propTypes` has the potential to explode in size when normalized, defer normalization until absolutely needed
            self.sym_mut(result).check_flags |= CheckFlags::DEFERRED_TYPE;
            let deferred = self.deferred_symbol_links.get(result);
            deferred.parent = containing_type;
            deferred.constituents = prop_types.into_vec();
            deferred.write_constituents = write_types.unwrap_or_default();
            return result;
        }
        let resolved_type = if is_union {
            self.get_union_type(&prop_types)
        } else {
            self.get_intersection_type(&prop_types)
        };
        self.value_symbol_links
            .get_by_id(&self.symbols, result)
            .resolved_type = resolved_type;
        if let Some(write_types) = write_types {
            let write_type = if is_union {
                self.get_union_type(&write_types)
            } else {
                self.get_intersection_type(&write_types)
            };
            self.value_symbol_links
                .get_by_id(&self.symbols, result)
                .write_type = write_type;
        }
        result
    }

    // Go: checker/checker.go:22124 getTargetSymbol
    pub fn get_target_symbol(&mut self, s: SymbolId) -> SymbolId {
        // if symbol is instantiated its flags are not copied from the 'target'
        // so we'll need to get back original 'target' symbol to work with correct set of flags
        if s.is_some() && self.sym(s).check_flags.intersects(CheckFlags::INSTANTIATED) {
            return self.value_symbol_links.get_by_id(&self.symbols, s).target;
        }
        s
    }

    /**
     * Return whether this symbol is a member of a prototype somewhere
     * Note that this is not tracked well within the compiler, so the answer may be incorrect.
     */
    // Go: checker/checker.go:22137 isPrototypeProperty
    pub fn is_prototype_property(&self, symbol: SymbolId) -> bool {
        let s = self.sym(symbol);
        s.flags.intersects(SymbolFlags::METHOD)
            || s.check_flags.intersects(CheckFlags::SYNTHETIC_METHOD)
    }

    // Go: checker/checker.go:22141 hasCommonDeclaration
    pub fn has_common_declaration(&self, symbols: &[SymbolId]) -> bool {
        // PORT: Go `collections.Set[*ast.Node]`; only its size is observed, so
        // iteration order does not matter.
        let mut common_declarations: FxHashSet<Node> = FxHashSet::default();
        for &symbol in symbols {
            let decls = &self.sym(symbol).declarations;
            if decls.is_empty() {
                return false;
            }
            if common_declarations.is_empty() {
                for &d in decls {
                    common_declarations.insert(d);
                }
                continue;
            }
            common_declarations.retain(|d| decls.contains(d));
            if common_declarations.is_empty() {
                return false;
            }
        }
        !common_declarations.is_empty()
    }

    // Go: checker/checker.go:22165 createSymbolWithType
    pub fn create_symbol_with_type(&mut self, source: SymbolId, t: TypeId) -> SymbolId {
        let (flags, name, check_flags, declarations, parent, value_declaration) = {
            let s = self.sym(source);
            (
                s.flags,
                s.name.clone(),
                s.check_flags,
                s.declarations.clone(),
                s.parent,
                s.value_declaration,
            )
        };
        let symbol = self.new_symbol_ex(flags, name, check_flags & CheckFlags::READONLY);
        {
            let s = self.sym_mut(symbol);
            s.declarations = declarations;
            s.parent = parent;
            s.value_declaration = value_declaration;
        }
        // Go reads the links of `symbol` before those of `source`.
        let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
        links.resolved_type = t;
        links.target = source;
        let source_name_type = self
            .value_symbol_links
            .get_by_id(&self.symbols, source)
            .name_type;
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .name_type = source_name_type;
        symbol
    }
}

/// Go `core.AppendIfUnique` for the declarations list of
/// `create_union_or_intersection_property`, which can grow long. While the
/// list is short, an add scans it. From `SCAN` nodes on, an open-addressing
/// table of the listed nodes answers instead. A node is pushed only when it
/// is new, so the list keeps Go's order.
// Go: core/core.go:380 AppendIfUnique
#[derive(Default)]
struct DeclarationSet {
    /// Empty until the list reaches `SCAN` nodes, then a power-of-two table
    /// at most half full. `Node::NIL` marks a free slot.
    slots: Vec<Node>,
}

impl DeclarationSet {
    /// The list length from which the table answers. Lists are mostly
    /// shorter than 8 or longer than 32; blueprint runs fastest from 8 to 16.
    const SCAN: usize = 16;

    /// Pushes `node` to `list` unless the list has it. `len_hint` is the
    /// expected final list length, which sizes the table. The table doubles
    /// before it is more than half full, so a longer list is also correct.
    /// `Node::NIL` cannot go in the table and takes the scan.
    fn add(&mut self, list: &mut SmallVec<[Node; 4]>, node: Node, len_hint: usize) {
        if list.len() < Self::SCAN || node.is_nil() {
            if !list.contains(&node) {
                list.push(node);
                if list.len() == Self::SCAN {
                    self.fill(list, (len_hint.max(Self::SCAN) * 2).next_power_of_two());
                }
            }
            return;
        }
        if list.len() * 2 >= self.slots.len() {
            self.fill(list, self.slots.len() * 2);
        }
        if self.insert(node) {
            list.push(node);
        }
    }

    /// Makes a table of `len` slots (a power of two) that has each listed
    /// node.
    fn fill(&mut self, list: &[Node], len: usize) {
        self.slots = vec![Node::NIL; len];
        for &listed in list {
            self.insert(listed);
        }
    }

    /// Puts `node` in the table. False when the table has it.
    fn insert(&mut self, node: Node) -> bool {
        let mask = self.slots.len() - 1;
        // Fibonacci hashing: the top bits of the product pick the first slot.
        let shift = 64 - self.slots.len().trailing_zeros();
        let mut i = (node.0.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize;
        loop {
            let slot = self.slots[i];
            if slot.is_nil() {
                self.slots[i] = node;
                return true;
            }
            if slot == node {
                return false;
            }
            i = (i + 1) & mask;
        }
    }
}

/// Go `orderedSet.Add` for a small symbol set kept as a list. Lookups scan the
/// list while it is short; from `ORDERED_SYMBOL_SET_SCAN` symbols on, `index`
/// holds every member and answers them instead.
fn ordered_symbol_set_add(
    list: &mut SmallVec<[SymbolId; 8]>,
    index: &mut FxHashSet<SymbolId>,
    s: SymbolId,
) {
    const ORDERED_SYMBOL_SET_SCAN: usize = 32;
    if list.len() < ORDERED_SYMBOL_SET_SCAN {
        if !list.contains(&s) {
            list.push(s);
            if list.len() == ORDERED_SYMBOL_SET_SCAN {
                index.extend(list.iter().copied());
            }
        }
    } else if index.insert(s) {
        list.push(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::union_sort_tests::with_alias_types;

    /// An empty type argument list and an empty intersection property list
    /// are resolved once: the resolver stores a non-nil empty list, so the
    /// next call does not resolve again (Go `resolvedTypeArguments` and
    /// `resolvedProperties` are `== nil` tests).
    #[test]
    fn empty_resolved_lists_are_not_nil() {
        const SOURCE: &str = r#"
type E = [];
type I<T, U> = T & U;
"#;
        let got = with_alias_types(SOURCE, |c, types| {
            let (e, i) = (types[0], types[1]);
            let nil = |c: &Checker| {
                [
                    c.ty(e).as_type_reference().resolved_type_arguments.is_nil(),
                    c.ty(i)
                        .as_union_or_intersection_type()
                        .resolved_properties
                        .is_nil(),
                ]
            };
            let before = nil(c);
            let lens = [
                c.get_type_arguments(e).len(),
                c.get_properties_of_union_or_intersection_type(i).len(),
            ];
            (before, lens, nil(c))
        });
        assert_eq!(got, ([true, true], [0, 0], [false, false]));
    }

    /// `some_property_reduces_to_never` tests the shared names in first-seen
    /// order, as Go N' does (ts#64521, checker.go:22283). In `A & B` the
    /// method `m` is seen first, so its synthetic property is made before
    /// `kind` (`"a" & "b"` is never, a discriminant, Go
    /// `isDiscriminantWithNeverType`, checker.go:22341) ends the test. In
    /// `C & D` `kind` is seen first, so the test ends before `m` is tested,
    /// and the property cache of the intersection has no `m`.
    #[test]
    fn never_reduction_tests_names_in_first_seen_order() {
        const SOURCE: &str = r#"
interface A { m(): string; kind: "a" }
interface B { m(): number; kind: "b" }
interface C { kind: "c"; m(): string }
interface D { kind: "d"; m(): number }
type MK = A & B;
type KM = C & D;
"#;
        let got = with_alias_types(SOURCE, |c, types| {
            types[..2]
                .iter()
                .map(|&i| {
                    let reduces = c.some_property_reduces_to_never(i);
                    let cache = c
                        .ty(i)
                        .as_union_or_intersection_type()
                        .property_cache_without_function_property_augment;
                    (
                        reduces,
                        ["kind", "m"]
                            .map(|name| c.symbols.get(cache, &c.ast.names.intern(name)).is_some()),
                    )
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(got, vec![(true, [true, true]), (true, [true, false])]);
    }

    /// The free list of the property count maps, as Go
    /// TestTemporaryPropertyCounts (types_test.go:307). A map keeps the
    /// first-seen order of its keys. A map taken while another is out is a
    /// separate map. A released map is empty and is the next map taken (a new
    /// map has no capacity). A map that held more than 4,096 names is
    /// dropped; a map that held 4,096 is kept.
    #[test]
    fn temporary_property_counts() {
        let got = with_alias_types("type T = {};", |c, _| {
            c.free_property_counts.clear();
            let (first, second) = (10, 20);
            let mut outer = c.get_temporary_property_counts();
            *outer.entry(second).or_insert(0) += 1;
            *outer.entry(first).or_insert(0) += 1;
            *outer.entry(second).or_insert(0) += 1;
            let outer_keys: Vec<u32> = outer.keys().copied().collect();
            let mut inner = c.get_temporary_property_counts();
            let inner_was_new = inner.capacity() == 0;
            inner.insert(first, 4);
            let outer_counts = (outer[&first], outer[&second]);
            c.release_temporary_property_counts(inner);
            let free = &c.free_property_counts;
            let released = free.len() == 1 && free[0].is_empty() && !free[0].contains_key(&first);
            let mut reused = c.get_temporary_property_counts();
            let reused_inner = reused.capacity() > 0 && c.free_property_counts.is_empty();
            reused.insert(second, 3);
            reused.insert(first, 5);
            let reused_keys: Vec<u32> = reused.keys().copied().collect();
            let outer_first = outer[&first];
            c.release_temporary_property_counts(reused);
            c.release_temporary_property_counts(outer);
            let mut reused = c.get_temporary_property_counts();
            let reused_outer = reused.capacity() > 0 && reused.is_empty();
            reused.extend((0..4097).map(|i| (i, i as i32)));
            c.release_temporary_property_counts(reused);
            let free = &c.free_property_counts;
            let large_dropped = free.len() == 1 && free.iter().all(|m| m.capacity() < 4097);
            let mut kept = c.get_temporary_property_counts();
            kept.extend((0..4096).map(|i| (i, i as i32)));
            c.release_temporary_property_counts(kept);
            let free = &c.free_property_counts;
            let limit_kept = free.len() == 1 && free[0].is_empty() && free[0].capacity() >= 4096;
            (
                outer_keys,
                inner_was_new,
                outer_counts,
                released,
                reused_inner,
                reused_keys,
                outer_first,
                reused_outer,
                large_dropped,
                limit_kept,
            )
        });
        assert_eq!(
            got,
            (
                vec![20, 10],
                true,
                (1, 2),
                true,
                true,
                vec![20, 10],
                1,
                true,
                true,
                true
            )
        );
    }

    /// A nested intersection reduction takes its own count map, as Go
    /// TestIntersectionReductionReentrancy (types_test.go:348). In
    /// `(object & object) & object` the reduction of the outer intersection
    /// reduces the inner one in its first loop (`get_properties_of_type`),
    /// while the outer map is out, so two maps end on the free list. Then a
    /// conflicting private `value` in the outer property cache makes the
    /// reduction return early. It takes the last map and gives it back
    /// empty: the free list is the same.
    #[test]
    fn intersection_reduction_reentrancy() {
        let got = with_alias_types("type T = {};", |c, _| {
            c.free_property_counts.clear();
            let property = c.new_symbol(SymbolFlags::PROPERTY, c.ast.names.intern("value"));
            let members = c.create_symbol_table(&[property]);
            let object = c.new_anonymous_type(SymbolId::NIL, members, &[], &[], &[]);
            let inner = c.new_intersection_type(ObjectFlags::NONE, &[object, object]);
            let outer = c.new_intersection_type(ObjectFlags::NONE, &[inner, object]);
            let reduced = (
                c.get_reduced_type(outer) == outer,
                c.get_reduced_type(inner) == inner,
            );
            let found = c.get_property_of_union_or_intersection_type(
                outer,
                &c.ast.names.intern("value"),
                true,
            ) == property;
            let capacities = |c: &Checker| -> Vec<usize> {
                c.free_property_counts
                    .iter()
                    .map(|m| m.capacity())
                    .collect()
            };
            let workspace = capacities(c);
            let conflicting = c.new_symbol_ex(
                SymbolFlags::PROPERTY,
                c.ast.names.intern("value"),
                CheckFlags::CONTAINS_PRIVATE,
            );
            let cache = c
                .ty(outer)
                .as_union_or_intersection_type()
                .property_cache_without_function_property_augment;
            c.symbols
                .set(cache, &c.ast.names.intern("value"), conflicting);
            let reduces = c.some_property_reduces_to_never(outer);
            let value = c.sym(property).name.id();
            let all_empty = c
                .free_property_counts
                .iter()
                .all(|m| m.is_empty() && !m.contains_key(&value));
            (
                reduced,
                found,
                workspace.len(),
                workspace.iter().all(|&n| n > 0),
                reduces,
                capacities(c) == workspace,
                all_empty,
            )
        });
        assert_eq!(got, ((true, true), true, 2, true, true, true, true));
    }

    /// `get_reduced_apparent_type` returns early for object types (plain,
    /// mapped, homomorphic mapped over an array) with the type that Go's
    /// `getReducedType(getApparentType(getReducedType(t)))` gives
    /// (checker.go:22319). A union property takes the value type of the
    /// index signature of each member that lacks the property and has one
    /// for the name's literal type (`a${string}` holds `"a"`, `x${string}`
    /// does not), with the literal type made once (Go
    /// `getApplicableIndexInfoForName`, checker.go:19419, per member).
    #[test]
    fn reduced_apparent_types_and_index_members_of_union_properties() {
        const SOURCE: &str = r#"
interface A { a: string }
interface B { [k: string]: number }
interface C { [k: string]: boolean }
interface D { [k: `x${string}`]: null }
interface E { [k: `a${string}`]: bigint }
type U = A | B | C | D | E;
type M = Record<"a" | "b", 1>;
type H<T> = { [K in keyof T]: T[K] };
type HA = H<string[]>;
type I = A & M;
"#;
        let got = with_alias_types(SOURCE, |c, types| {
            let same: Vec<bool> = types
                .iter()
                .map(|&t| {
                    let fast = c.get_reduced_apparent_type(t);
                    let reduced = c.get_reduced_type(t);
                    let apparent = c.get_apparent_type(reduced);
                    fast == c.get_reduced_type(apparent)
                })
                .collect();
            let u = types[0];
            let a = c.get_union_or_intersection_property(u, &c.ast.names.intern("a"), false);
            let partial = c.sym(a).check_flags & CheckFlags::PARTIAL;
            let a_type = c.get_type_of_symbol(a);
            (same, partial, c.type_to_string(a_type))
        });
        assert_eq!(
            got,
            (
                vec![true; got.0.len()],
                CheckFlags::READ_PARTIAL | CheckFlags::WRITE_PARTIAL,
                "string | number | bigint | boolean".to_string(),
            )
        );
        assert!(got.0.len() >= 4);
    }

    /// `DeclarationSet::add` gives the list of Go `core.AppendIfUnique`
    /// (a scan per add), before and after the table takes over, for nodes
    /// of several files.
    #[test]
    fn declaration_set_keeps_the_append_if_unique_list() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut cases: Vec<Vec<Node>> = Vec::new();
        for (adds, distinct) in [
            (10, 4),
            (16, 16),
            (40, 16),
            (17, 17),
            (700, 300),
            (2000, 2000),
        ] {
            let nodes = (0..adds)
                .map(|_| {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let k = (seed >> 33) % distinct;
                    Node(((k % 3 + 1) << 32) | (k * 7 + 1))
                })
                .collect();
            cases.push(nodes);
        }
        // Every node distinct: the table is filled to its bound.
        cases.push((1..=64).map(|k| Node((1 << 32) | k)).collect());
        for nodes in cases {
            let mut want: Vec<Node> = Vec::new();
            for &node in &nodes {
                if !want.contains(&node) {
                    want.push(node);
                }
            }
            let mut set = DeclarationSet::default();
            let mut got: SmallVec<[Node; 4]> = SmallVec::new();
            for &node in &nodes {
                set.add(&mut got, node, nodes.len());
            }
            assert_eq!(got.as_slice(), want.as_slice());
        }
    }

    /// `DeclarationSet::add` gives the `core.AppendIfUnique` list when the
    /// list grows past `len_hint`: the table doubles before it is more than
    /// half full (a full table would loop forever). `Node::NIL`, which marks
    /// a free slot, takes the scan and is listed once.
    #[test]
    fn declaration_set_grows_past_its_hint() {
        let node = |k: u64| Node(((k % 3 + 1) << 32) | k);
        let mut nodes: Vec<Node> = (1..=300).map(node).collect();
        nodes.extend((1..=300).step_by(7).map(node));
        nodes.insert(40, Node::NIL);
        nodes.push(Node::NIL);
        let mut want: Vec<Node> = Vec::new();
        for &node in &nodes {
            if !want.contains(&node) {
                want.push(node);
            }
        }
        for len_hint in [0, 16, 40] {
            let mut set = DeclarationSet::default();
            let mut got: SmallVec<[Node; 4]> = SmallVec::new();
            for &node in &nodes {
                set.add(&mut got, node, len_hint);
                let used = set.slots.iter().filter(|slot| slot.is_some()).count();
                assert!(
                    used * 2 <= set.slots.len(),
                    "len_hint {len_hint}: {used} used"
                );
            }
            assert_eq!(got.as_slice(), want.as_slice(), "len_hint {len_hint}");
        }
    }

    /// `Node::NIL` added while the list is scanned, before the table takes
    /// over (R183 reviewer item 7): the fill puts each other listed node in
    /// the table, NIL stays listed once, and the later adds of NIL and of
    /// listed nodes (the first 20 again) push nothing. NIL as the add that fills the table
    /// (the 16th node) too. Go `core.AppendIfUnique` (core.go:380) lists a
    /// nil element like any other.
    #[test]
    fn declaration_set_lists_nil_added_before_the_table() {
        let node = |k: u64| Node(((k % 3 + 1) << 32) | k);
        for nil_at in [0, 3, DeclarationSet::SCAN - 1] {
            let mut nodes: Vec<Node> = (1..=100).map(node).collect();
            nodes.insert(nil_at, Node::NIL);
            nodes.extend([Node::NIL, node(50), Node::NIL, node(100)]);
            nodes.extend((1..=20).map(node));
            let mut want: Vec<Node> = Vec::new();
            for &node in &nodes {
                if !want.contains(&node) {
                    want.push(node);
                }
            }
            for len_hint in [0, 16, 200] {
                let mut set = DeclarationSet::default();
                let mut got: SmallVec<[Node; 4]> = SmallVec::new();
                for (i, &node) in nodes.iter().enumerate() {
                    set.add(&mut got, node, len_hint);
                    if i == DeclarationSet::SCAN {
                        assert!(!set.slots.is_empty(), "nil at {nil_at}: no table");
                    }
                }
                assert_eq!(
                    got.as_slice(),
                    want.as_slice(),
                    "nil at {nil_at}, len_hint {len_hint}"
                );
                let listed = got.iter().filter(|node| node.is_some()).count();
                let used = set.slots.iter().filter(|slot| slot.is_some()).count();
                assert_eq!(used, listed, "nil at {nil_at}, len_hint {len_hint}");
            }
        }
    }
}
