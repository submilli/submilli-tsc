//! A generic mapped type that is only read (PRF-388, D-1965): row
//! `readonly-member-view` (O-22) where the members are not known yet.
//!
//! TypeScript relates `Readonly<T>` to `T`, and to each mapped type over it
//! (`Pick<T, K>`, `Partial<T>`), by the types of the members alone, whichever of
//! them says that they are only read. `function id<T>(x: Readonly<T>): T { return
//! x; }` so gives back a view that writes what its argument holds, which the row
//! refuses of each type that `T` stands for. Here it refuses the pair itself
//! ([`Checker::hook_mapped_readonly_view`]): a mapped type that says `readonly`,
//! itself or by the one whose members it maps, at a type parameter or at a mapped
//! type that does not. A `T` at a `Readonly<T>` is a view that writes less.
//!
//! A copy is another object, whose members are its own: TypeScript types `{ ...x }`
//! of known members with none that is only read, but one of a `Readonly<T>` as
//! that. Where the value of a site is such a literal, or the rest of a pattern, or a
//! literal that has one in it, it is asked again at the type that says so
//! ([`Checker::copy_of_mapped`], [`Checker::literal_with_its_copies`]).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::fresh_values::{Built, DEPTH, Walk};
use super::member_variance::READONLY_MEMBER_VIEW;
use super::relations::FiredArgs;
use super::written_values::past_transparent;
use crate::prelude::*;

/// The copies of a program's generic mapped types.
#[derive(Default)]
pub(super) struct MappedCopies {
    /// By a mapped type that is only read: the type of a copy of its values.
    of: FxHashMap<TypeId, TypeId>,
    /// Those types.
    copies: FxHashSet<TypeId>,
    /// The types of object literals that write one.
    around: FxHashSet<TypeId>,
    /// By a type and the site's literal that it is of, the answers of
    /// [`Checker::held_by_any`]: a function that several members call gives each the
    /// same type, which is then rebuilt once.
    held: FxHashMap<(TypeId, Node), (TypeId, bool)>,
}

/// The element of the array literal `literal`, where it writes one alone; else the
/// nil node.
fn only_element(ast: &Ast, literal: Node) -> Node {
    let elements = literal.elements(ast);
    match elements.iter().next() {
        Some(only) if elements.len() == 1 => past_transparent(ast, only),
        _ => Node::NIL,
    }
}

impl Checker<'_> {
    /// Row `readonly-member-view` (O-22) of the mapped type `source`, which the pin
    /// related to `target`, a type parameter or a generic mapped type (`related`):
    /// in the strict assignability one that says that its members are only read is
    /// at none that does not. And in `submilli` mode it is no strict subtype of one
    /// (D-1967).
    pub(crate) fn hook_mapped_readonly_view(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target): (TypeId, TypeId),
        related: Ternary,
    ) -> Ternary {
        // (Of two concrete types TypeScript's strict subtype relation, by which a
        // union drops its members, asks this of each member, so that the union of a
        // type and its read-only view is the view, whichever comes first.)
        if relation_is(r, RelationKind::StrictSubtype) {
            let is_dropped = related != Ternary::FALSE
                && self.compiler_options.submilli_scope().is_some()
                && self.maps_to_readonly(source)
                && !self.maps_to_readonly(target);
            return if is_dropped { Ternary::FALSE } else { related };
        }
        if related == Ternary::FALSE
            || !self.member_hooks_run(r)
            || self.is_only_read()
            || self.is_a_copy(source)
            || !self.maps_to_readonly(source)
            || self.maps_to_readonly(target)
            || self.maps_a_primitive(source)
        {
            return related;
        }
        // (Reported by the site: of a type parameter the pin's report says that it may
        // be of any type, and drops the reason below it.)
        self.fire(
            READONLY_MEMBER_VIEW,
            diag::The_type_0_is_readonly_and_cannot_be_assigned_to_the_mutable_type_1,
            FiredArgs::Types(source, target),
            false,
        );
        Ternary::FALSE
    }

    /// Whether each member of the mapped type `ty` is only read: it says so, or
    /// says nothing of it and maps the members of a type of which each is
    /// (`Pick<Readonly<T>, K>`; `getCombinedMappedTypeOptionality` asks the same of
    /// `?`). A type parameter says nothing.
    fn maps_to_readonly(&mut self, ty: TypeId) -> bool {
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if !met.insert(ty) {
                continue;
            }
            if self.ty(ty).object_flags.intersects(ObjectFlags::MAPPED) {
                let modifiers = self.get_mapped_type_modifiers(ty);
                if modifiers.intersects(MappedTypeModifiers::EXCLUDE_READONLY) {
                    return false;
                }
                if !modifiers.intersects(MappedTypeModifiers::INCLUDE_READONLY) {
                    pending.push(self.get_modifiers_type_from_mapped_type(ty));
                }
                continue;
            }
            let flags = self.ty(ty).flags;
            if flags.intersects(TypeFlags::INTERSECTION) {
                pending.extend(self.ty(ty).types_list().iter().copied());
                continue;
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                return false;
            }
            let properties = self.get_properties_of_type(ty);
            if properties.is_empty()
                || !self.get_index_infos_of_type(ty).is_empty()
                || !properties.iter().all(|&each| self.is_readonly_symbol(each))
            {
                return false;
            }
        }
        true
    }

    /// Whether the mapped type `ty` is over a type parameter that stands for a
    /// primitive alone, of which it is that primitive (`Readonly<T>` of a `T extends
    /// string`).
    fn maps_a_primitive(&mut self, ty: TypeId) -> bool {
        let parameter = self.get_homomorphic_type_variable(ty);
        if parameter.is_nil() {
            return false;
        }
        let constraint = self.get_base_constraint_of_type(parameter);
        constraint.is_some() && self.is_all_primitive(constraint)
    }

    /// Whether `ty` is the type of a copy ([`Checker::copy_of_mapped`]), whose
    /// members nothing else holds, though the pin's type says that they are only
    /// read.
    pub(super) fn is_a_copy(&self, ty: TypeId) -> bool {
        self.strict_check.mapped_copies.copies.contains(&ty)
    }

    /// The type of a copy of a value of the pin's type `ty`, where that is, or has
    /// as a member of a union or an intersection, a generic mapped type that is only
    /// read; none where a copy is of `ty` itself.
    pub(super) fn copy_of_mapped(&mut self, ty: TypeId) -> Option<TypeId> {
        self.each_replaced(ty, &mut |c, member| c.copy_of_the_mapped(member))
    }

    /// `ty` with each member of its union, and of the intersections there, as `one`
    /// says; none where that says nothing of any.
    fn each_replaced(
        &mut self,
        ty: TypeId,
        one: &mut dyn FnMut(&mut Self, TypeId) -> Option<TypeId>,
    ) -> Option<TypeId> {
        let flags = self.ty(ty).flags;
        if !flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            return one(self, ty);
        }
        let mut replaced = false;
        let mut types = self.ty(ty).types_list().to_vec();
        for member in &mut types {
            // (A union is of no union, and an intersection of none of either.)
            let found = if self.ty(*member).flags.intersects(TypeFlags::INTERSECTION) {
                self.each_replaced(*member, one)
            } else {
                one(self, *member)
            };
            if let Some(found) = found {
                (*member, replaced) = (found, true);
            }
        }
        replaced.then(|| {
            if flags.intersects(TypeFlags::INTERSECTION) {
                self.get_intersection_type(&types)
            } else {
                self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL)
            }
        })
    }

    /// What the object literal `literal` makes, of the pin's type `ty`, where it is a
    /// copy of a value of such a mapped type or writes one at any depth; none where
    /// that is `ty`. It holds whoever else has the literal: a copy's members may be
    /// written by all of them.
    pub(super) fn literal_with_its_copies(
        &mut self,
        literal: Node,
        ty: TypeId,
        walk: &mut Walk,
    ) -> Option<Built> {
        let mut parts = Vec::new();
        let made = self.each_replaced(ty, &mut |c, member| {
            c.copy_of_the_mapped(member)
                .or_else(|| c.object_with_its_copies((literal, member), walk, &mut parts))
        })?;
        Some(Built {
            ty: made,
            held: false,
            called: parts.iter().any(|part| part.called),
            narrowed: parts.iter().any(|part| part.narrowed),
            joint: true,
            whole: false,
        })
    }

    /// [`Checker::literal_with_its_copies`] of one object type of the literal, whose
    /// members that write a copy it adds to `parts`.
    fn object_with_its_copies(
        &mut self,
        (literal, ty): (Node, TypeId),
        walk: &mut Walk,
        parts: &mut Vec<Built>,
    ) -> Option<TypeId> {
        if self.object_literal_of(ty) != Some(literal) {
            return None;
        }
        let mut copies = FxHashMap::default();
        for property in self.get_properties_of_object_type(ty) {
            if let Some(copy) = self.member_with_its_copies(literal, property, walk) {
                copies.insert(property, copy.ty);
                parts.push(copy);
            }
        }
        if copies.is_empty() {
            return None;
        }
        let made = self.object_of_the_copies(ty, &copies);
        if walk.is_at_the_site() {
            let fresh = self.ty(ty).object_flags & ObjectFlags::FRESH_LITERAL;
            self.ty_mut(made).object_flags |= fresh;
        }
        self.strict_check.mapped_copies.around.insert(made);
        Some(made)
    }

    /// The object literal's type `ty` with the types `copies` of its members, held by any
    /// place.
    pub(super) fn object_of_the_copies(
        &mut self,
        ty: TypeId,
        copies: &FxHashMap<SymbolId, TypeId>,
    ) -> TypeId {
        let members = self.symbols.new_table();
        for property in self.get_properties_of_object_type(ty) {
            let name = self.sym(property).name.clone();
            let member = match copies.get(&property) {
                Some(&copy) => self.create_symbol_with_type(property, copy),
                None => property,
            };
            self.symbols.set(members, &name, member);
        }
        let (symbol, flags) = (self.ty(ty).symbol, self.ty(ty).object_flags);
        let infos = self.ty(ty).as_structured_type().index_infos_list().to_vec();
        let made = self.new_anonymous_type(symbol, members, &[], &[], &infos);
        self.ty_mut(made).object_flags |= flags
            & (ObjectFlags::OBJECT_LITERAL
                | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL
                | ObjectFlags::CONTAINS_SPREAD);
        made
    }

    /// What the member `property` of the type of the object literal `literal` holds,
    /// where its value writes a copy; none where it writes none, or where a spread
    /// may give the member too.
    pub(super) fn member_with_its_copies(
        &mut self,
        literal: Node,
        property: SymbolId,
        walk: &mut Walk,
    ) -> Option<Built> {
        let value = self.value_written(literal, property);
        if value.is_nil() {
            return None;
        }
        let stated = self.get_type_of_symbol(property);
        // (A copy is told apart of a view of a type parameter alone.)
        if !self.could_contain_type_variables(stated) {
            return None;
        }
        let made = self.fresh_type(value, Some(stated), walk);
        // (The literals of the site's own value are held there alone, as TypeScript's
        // mark has it, whatever the literal around them holds.)
        let is_at_the_site = walk.is_at_the_site();
        let written = if is_at_the_site { value } else { Node::NIL };
        let (ty, found) = self.held_by_any(made.ty, written, DEPTH)?;
        if !found {
            return None;
        }
        let is_here = is_at_the_site && !made.called;
        Some(Built {
            ty: if is_here { made.ty } else { ty },
            joint: true,
            held: is_here && made.held,
            ..made
        })
    }

    /// The type `ty` of a value made at a site, as that of one that other places hold
    /// too: with no mark of the site's ([`ObjectFlags::HELD_HERE`]) at any depth, but
    /// at the literals of the site's own value `written`, if there is one. With
    /// whether there is a copy in it. None where a marked type is of another kind
    /// than a literal's or a reference.
    fn held_by_any(&mut self, ty: TypeId, written: Node, depth: usize) -> Option<(TypeId, bool)> {
        let depth = depth.checked_sub(1)?;
        let ast = self.ast;
        let mut found = self.has_a_copy(ty);
        if self
            .ty(ty)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            let is_union = self.ty(ty).flags.intersects(TypeFlags::UNION);
            let mut types = self.ty(ty).types_list().to_vec();
            for member in &mut types {
                if !is_union {
                    found |= self.has_a_copy(*member);
                    continue;
                }
                let (held, has_one) = self.held_by_any(*member, written, depth)?;
                *member = held;
                found |= has_one;
            }
            let ty = if is_union {
                self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL)
            } else {
                ty
            };
            return Some((ty, found));
        }
        let flags = self.ty(ty).object_flags;
        if !flags.intersects(ObjectFlags::HELD_HERE) {
            return Some((ty, found));
        }
        let asked = (ty, written);
        if let Some(&known) = self.strict_check.mapped_copies.held.get(&asked) {
            return Some(known);
        }
        let made = if flags.intersects(ObjectFlags::REFERENCE) {
            let is_written = written.is_some()
                && self.is_array_type(ty)
                && written.kind(ast) == SyntaxKind::ArrayLiteralExpression;
            let element = if is_written {
                only_element(ast, written)
            } else {
                Node::NIL
            };
            let mut parts = self.get_type_arguments(ty).to_vec();
            for part in &mut parts {
                let (held, has_one) = self.held_by_any(*part, element, depth)?;
                *part = held;
                found |= has_one;
            }
            let target = self
                .ty(ty)
                .data
                .as_type_reference()
                .map(|reference| reference.object.target)
                .filter(|target| target.is_some())?;
            let shared = self.create_normalized_type_reference(target, &parts);
            if is_written {
                let made = self.clone_type_reference(shared);
                self.ty_mut(made).object_flags |= flags;
                made
            } else {
                shared
            }
        } else {
            let literal = self.object_literal_of(ty)?;
            let is_written = literal == written;
            let mut parts = FxHashMap::default();
            for property in self.get_properties_of_object_type(ty) {
                let part = self.get_type_of_symbol(property);
                let value = if is_written {
                    self.value_written(literal, property)
                } else {
                    Node::NIL
                };
                let (held, has_one) = self.held_by_any(part, value, depth)?;
                found |= has_one;
                if held != part {
                    parts.insert(property, held);
                }
            }
            let made = self.object_of_the_copies(ty, &parts);
            if is_written {
                self.ty_mut(made).object_flags |= ObjectFlags::HELD_HERE;
            }
            made
        };
        if found {
            self.strict_check.mapped_copies.around.insert(made);
        }
        self.strict_check
            .mapped_copies
            .held
            .insert(asked, (made, found));
        Some((made, found))
    }

    /// Whether `ty` is the type of a copy, or of what was seen to have one.
    fn has_a_copy(&self, ty: TypeId) -> bool {
        self.is_a_copy(ty) || self.strict_check.mapped_copies.around.contains(&ty)
    }

    /// The expression that the object literal `literal` writes for its member
    /// `property`; the nil node where it writes none, or where a spread may give the
    /// member too.
    fn value_written(&self, literal: Node, property: SymbolId) -> Node {
        let ast = self.ast;
        let declaration = self.sym(property).value_declaration;
        if declaration.is_nil()
            || declaration.parent(ast) != literal
            || self.sym(property).declarations.len() != 1
        {
            return Node::NIL;
        }
        match declaration.kind(ast) {
            SyntaxKind::PropertyAssignment => past_transparent(ast, declaration.initializer(ast)),
            SyntaxKind::ShorthandPropertyAssignment => declaration.name(ast),
            _ => Node::NIL,
        }
    }

    /// The type of a copy of a value of the generic mapped type `ty`: an instance of
    /// its own, which the hooks know.
    fn copy_of_the_mapped(&mut self, ty: TypeId) -> Option<TypeId> {
        if let Some(&known) = self.strict_check.mapped_copies.of.get(&ty) {
            return Some(known);
        }
        if self.is_a_copy(ty) || !self.is_generic_mapped_type(ty) || !self.maps_to_readonly(ty) {
            return None;
        }
        let data = self.ty(ty).as_object_type();
        let (target, mapper) = (data.target, data.mapper);
        let declared = if target.is_some() { target } else { ty };
        let copy = self.instantiate_anonymous_type(declared, mapper, None);
        // (By the type itself: two of one alias are related by its arguments.)
        self.ty_mut(copy).alias = None;
        let copies = &mut self.strict_check.mapped_copies;
        copies.of.insert(ty, copy);
        copies.copies.insert(copy);
        Some(copy)
    }

    /// The type of the copy that the variable which `name` names holds, where nothing
    /// assigns it again: one of an object literal, whatever that spreads, or the
    /// rest of an object pattern; none where the pin's type is that.
    pub(super) fn copy_named(&mut self, name: Node) -> Option<TypeId> {
        let ast = self.ast;
        let mut names = self.written_names();
        let symbol = self.sure_value(name, &mut names)?;
        let bound = self.sym(symbol).value_declaration;
        if bound.is_nil() {
            return None;
        }
        let is_made = match bound.kind(ast) {
            SyntaxKind::VariableDeclaration => {
                let made = bound.initializer(ast);
                // (A loop's variable has none.)
                made.is_some()
                    && bound.type_(ast).is_nil()
                    && past_transparent(ast, made).kind(ast) == SyntaxKind::ObjectLiteralExpression
            }
            SyntaxKind::BindingElement => {
                has_dot_dot_dot_token(ast, bound)
                    && bound.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern
            }
            _ => false,
        };
        let is_kept = is_var_const(ast, bound)
            || self.is_never_assigned(symbol)
            || is_part_of_parameter_declaration(ast, bound) && !self.is_symbol_assigned(symbol);
        if !is_made || !is_kept {
            return None;
        }
        let ty = self.type_of_value(name);
        self.copy_of_mapped(ty)
    }
}
