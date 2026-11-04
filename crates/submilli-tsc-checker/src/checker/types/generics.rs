//! Whether a type is generic.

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
    // Go: checker/checker.go:25440 isGenericType
    pub fn is_generic_type(&mut self, t: TypeId) -> bool {
        !self.get_generic_object_flags(t).is_empty()
    }

    // Go: checker/checker.go:25444 isGenericObjectType
    pub fn is_generic_object_type(&mut self, t: TypeId) -> bool {
        self.get_generic_object_flags(t)
            .intersects(ObjectFlags::IS_GENERIC_OBJECT_TYPE)
    }

    // Go: checker/checker.go:25448 isGenericIndexType
    pub fn is_generic_index_type(&mut self, t: TypeId) -> bool {
        self.get_generic_object_flags(t)
            .intersects(ObjectFlags::IS_GENERIC_INDEX_TYPE)
    }

    // Go: checker/checker.go:25452 getGenericObjectFlags
    pub fn get_generic_object_flags(&mut self, t: TypeId) -> ObjectFlags {
        let mut combined_flags = ObjectFlags::NONE;
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::UNION_OR_INTERSECTION | TypeFlags::SUBSTITUTION) {
            if !self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_GENERIC_TYPE_COMPUTED)
            {
                if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                    for i in 0..self.ty(t).types().len() {
                        let u = self.type_at(t, i);
                        combined_flags |= self.get_generic_object_flags(u);
                    }
                } else {
                    let (base_type, constraint) = {
                        let d = self.ty(t).as_substitution_type();
                        (d.base_type, d.constraint)
                    };
                    combined_flags = self.get_generic_object_flags(base_type)
                        | self.get_generic_object_flags(constraint);
                }
                self.ty_mut(t).object_flags |=
                    ObjectFlags::IS_GENERIC_TYPE_COMPUTED | combined_flags;
            }
            return self.ty(t).object_flags & ObjectFlags::IS_GENERIC_TYPE;
        }
        if flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
            || self.is_generic_mapped_type(t)
            || self.is_generic_tuple_type(t)
        {
            combined_flags |= ObjectFlags::IS_GENERIC_OBJECT_TYPE;
        }
        if flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE | TypeFlags::INDEX)
            || self.is_generic_string_like_type(t)
        {
            combined_flags |= ObjectFlags::IS_GENERIC_INDEX_TYPE;
        }
        combined_flags
    }

    // Go: checker/checker.go:25476 isGenericTupleType
    pub fn is_generic_tuple_type(&self, t: TypeId) -> bool {
        self.is_tuple_type(t)
            && self
                .target_tuple_type(t)
                .combined_flags
                .intersects(ElementFlags::VARIADIC)
    }

    // Go: checker/checker.go:25480 isGenericMappedType
    // PERF: the `MAPPED` test is inline and the rest out of line, so a type
    // that is not mapped (most calls) makes no call.
    #[inline]
    pub fn is_generic_mapped_type(&mut self, t: TypeId) -> bool {
        self.ty(t).object_flags.intersects(ObjectFlags::MAPPED)
            && self.is_generic_mapped_type_worker(t)
    }

    /// The body of `is_generic_mapped_type` for a mapped type.
    #[inline(never)]
    fn is_generic_mapped_type_worker(&mut self, t: TypeId) -> bool {
        let constraint = self.get_constraint_type_from_mapped_type(t);
        if self.is_generic_index_type(constraint) {
            return true;
        }
        // A mapped type is generic if the 'as' clause references generic types other than the iteration type.
        // To determine this, we substitute the constraint type (that we now know isn't generic) for the iteration
        // type and check whether the resulting type is generic.
        let name_type = self.get_name_type_from_mapped_type(t);
        if name_type.is_some() {
            let type_parameter = self.get_type_parameter_from_mapped_type(t);
            let mapper = self.new_simple_type_mapper(type_parameter, constraint);
            let instantiated = self.instantiate_type(name_type, mapper);
            if self.is_generic_index_type(instantiated) {
                return true;
            }
        }
        false
    }

    // A union type which is reducible upon instantiation (meaning some members are removed under certain instantiations)
    // must be kept generic, as that instantiation information needs to flow through the type system. By replacing all
    // type parameters in the union with a special never type that is treated as a literal in `getReducedType`, we can cause
    // the `getReducedType` logic to reduce the resulting type if possible (since only intersections with conflicting
    // literal-typed properties are reducible).
    // Go: checker/checker.go:25504 isGenericReducibleType
    pub fn is_generic_reducible_type(&mut self, t: TypeId) -> bool {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::UNION)
            && self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::CONTAINS_INTERSECTIONS)
        {
            for i in 0..self.ty(t).types().len() {
                let u = self.type_at(t, i);
                if self.is_generic_reducible_type(u) {
                    return true;
                }
            }
        }
        flags.intersects(TypeFlags::INTERSECTION) && self.is_reducible_intersection(t)
    }

    // Go: checker/checker.go:25509 isReducibleIntersection
    pub fn is_reducible_intersection(&mut self, t: TypeId) -> bool {
        if self
            .ty(t)
            .as_intersection_type()
            .unique_literal_filled_instantiation
            .is_nil()
        {
            let unique_literal_mapper = self.unique_literal_mapper;
            let instantiated = self.instantiate_type(t, unique_literal_mapper);
            self.ty_mut(t)
                .as_intersection_type_mut()
                .unique_literal_filled_instantiation = instantiated;
        }
        let filled = self
            .ty(t)
            .as_intersection_type()
            .unique_literal_filled_instantiation;
        self.get_reduced_type(filled) != filled
    }
}
