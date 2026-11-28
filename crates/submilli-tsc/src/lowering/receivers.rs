//! Receivers (INT-039, D-351): `this` and `this` parameters, which no tree
//! holds.
//!
//! The operator rejects `this` outside a class's methods and constructors,
//! and a `this` parameter, in `submilli` mode (O-60, row
//! `this-outside-class`: a method read off its object and called runs with
//! another receiver than the one its type claims). So neither needs a form
//! of the tree: until PRF-008's rule reports the row's own diagnostic, the
//! lowering refuses each with the repair, as it refuses the `arguments`
//! object (`refused`, D-319; an error the checker reports at it covers
//! it): "`this` outside a class" (in a function expression, an object
//! literal's method, a nested function or a function of the top level, an
//! arrow function in one of them, or the top level itself) and "a `this`
//! parameter". A `this` of a class's member is the class's instance
//! (`This`, of the class's type), which INT-024 lowers (`classes`); a
//! `this` of a static block or a static field's initializer is the class,
//! which its statics' routes name (`static_this_class`, INT-066), and a
//! value of the class as a value (row `class-values`, EXT-001); one of a
//! static method or accessor, the class it is called through, is in each
//! function of the tree one class: a member that reads `this` of a class
//! with subclasses has a copy for each (`static_copies`, INT-069, D-435),
//! whose `this` is the class it runs on, and its own runs on its class
//! alone; a held static method's (one a write names, which has no
//! copies) is its class where that is one class's statics for every
//! class it may run on (`static_this_is_the_class`, D-428), and refused
//! otherwise (row `class-values`, EXT-001, D-435); as a value, the class
//! (row `class-values`, EXT-001).
//!
//! What stays of receivers is the functions that have one: a function
//! expression and an object literal's method are each a `Closure` the tree
//! gives a receiver (`closure_this`, `unknown`; `closures`), which the back
//! end binds at a call of a property (`o.m()`), as JavaScript passes it, and
//! which nothing reads.

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{Type, TypeKind, TypeSymbol};

use super::script::{Lowerer, Step, Stop, present};
use crate::prelude::{Node, SyntaxKind};

/// How the checker narrowed a `this` of an instance's member
/// (`Lowerer::this_narrowing`).
enum ThisNarrowing {
    /// Not narrowed.
    None,
    /// To a subclass's instance (`this instanceof D`), or twice along one
    /// chain: the most derived's, refined from the class's.
    Subclass(Type),
    /// To what is no subclass (`"z" in this`, a `this is I` guard), or,
    /// where it is one, to the union of subclasses' instances it holds.
    NoSubclass(Option<Type>),
    /// To instances of classes, one of which neither the class nor a
    /// subclass extends nor is (`this instanceof Other`, I-378; twice,
    /// `this & Other & Third` or `this & D & Other`, I-431; a generic
    /// class's, `this & Other<any>`, I-433): a branch no value reaches,
    /// as JavaScript's `instanceof` reads the prototype chain, which no
    /// instance of the class has the other class in. (A type predicate or
    /// an assertion, `this is Other`, gives the same record; a value of
    /// the class's structure may reach it, whose view as the other class's
    /// instance stops at the back end's class check: row `nominal-classes`'
    /// interim, O-30.) Each use views it as one class's instance
    /// (`note_unreached_this`).
    Unreached,
}

/// The view of a `this` of an instance's member that
/// `note_unreached_this` notes, which `expression_facts` gives the node.
#[derive(Clone, Copy)]
pub(super) enum UnreachedThis {
    /// The checker's type of the class's instance or of the part it is
    /// lowered as.
    Viewed(crate::prelude::TypeId),
    /// Of the part it would be lowered as, a generic class's viewed at its
    /// constraints, where the access's place takes TypeScript's `any`
    /// (I-449): refused when it is lowered; the routes before read it so.
    Refused(crate::prelude::TypeId),
}

impl UnreachedThis {
    /// The checker's type the node is read at.
    pub(super) fn ty(self) -> crate::prelude::TypeId {
        match self {
            Self::Viewed(ty) | Self::Refused(ty) => ty,
        }
    }
}

/// A class part of a `this` narrowed in a branch no value reaches
/// ([`ThisNarrowing::Unreached`]): the instance it is viewed as.
#[derive(Clone, Copy)]
struct UnreachedPart {
    /// The checker's type of the view: the part, or, of a generic class's
    /// part of `any` arguments (`instanceof`'s), its instance at each
    /// type parameter's base constraint (`unknown` where none), which
    /// holds no `any` ([`Lowerer::constraint_view`]).
    checker: crate::prelude::TypeId,
    /// The checker's part (`Other<any>`), the view's own where it is
    /// viewed as it is.
    original: crate::prelude::TypeId,
    /// Whether it is viewed at its type parameters' constraints.
    at_constraints: bool,
}

/// The class parts of a `this` narrowed in a branch no value reaches
/// ([`Lowerer::unreached_parts`]).
struct UnreachedParts {
    /// The checker's declared type of the class, whose instance `this` is.
    instance: crate::prelude::TypeId,
    /// The other parts, in the checker's order.
    parts: Vec<UnreachedPart>,
}

/// The construct a `this` is outside a class's members.
const THIS_OUTSIDE_A_CLASS: &str = "`this` outside a class";

/// The construct a `this` parameter is.
const THIS_PARAMETER: &str = "a `this` parameter";

impl<'l> Lowerer<'l, '_> {
    /// The expression `this`, `node`: in a member of the class whose body
    /// the walk is in (past arrow functions), the instance, of the class's
    /// type; refused otherwise ([`Self::refuse_this`]).
    pub(super) fn lower_this(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        match self.this_of_class(node) {
            Some(Ok(instance)) => {
                // The checker narrows `this` too (`this instanceof D`, to
                // the class's instance refined by the subclass's, D-428):
                // as the receiver of a member, the receiver held and its
                // read narrowed (`narrow_held`), at the checker's type,
                // which the member's route reads as the subclass's
                // instance (`classes`); as a value (a pattern's, an
                // argument), the narrowing of `this` itself, at the
                // subclass's instance. Narrowed twice, it is the most
                // derived class's; narrowed to what is no subclass of its
                // class (`"z" in this`, a `this is I` guard), the instance
                // as it is: as a value, and as the receiver of its class's
                // member; a member its class does not declare is decided by
                // the value's own class (`narrowed_this`, INT-065); in a
                // branch no value reaches (to an unrelated class's
                // instance, I-378, I-431, I-433), the class's instance
                // each use reads (`note_unreached_this`).
                match self.this_narrowing(node, &instance)? {
                    ThisNarrowing::None => {}
                    // Narrowed to what is no subclass (`"z" in this`, a
                    // `this is I` guard), or to a union of subclasses
                    // (`this instanceof B || this instanceof C`).
                    ThisNarrowing::NoSubclass(union) => {
                        // The receiver of a member its class declares, or
                        // inherits, is the instance as it is (the narrowing
                        // adds nothing to that member).
                        if self.receives_own_class_member(node, &instance) {
                            return Ok((TypedExprKind::This, instance));
                        }
                        // To a union of subclasses, as a value: the
                        // narrowing of `this` at the union of their
                        // instances. (As a receiver, the member's route
                        // views it.)
                        if !self.is_member_receiver(node)
                            && let Some(union) = union
                        {
                            let path = submilli_front_end::narrowing::ReferencePath::root(
                                submilli_front_end::narrowing::BindingId::This,
                            );
                            self.enter(node)?;
                            let wrapped = self.wrap_narrowed(
                                node,
                                TypedExprKind::This,
                                instance,
                                union,
                                path,
                            );
                            self.leave();
                            return wrapped;
                        }
                        // As a value, the instance at its class's type
                        // (D-428); as the receiver of a member of what it
                        // is narrowed to that its class does not declare,
                        // held by the dispatch over the subclasses that
                        // declare it (`narrowed_this`, INT-065). Any other
                        // receiver's use of such a member is refused.
                        if !self.is_member_receiver(node)
                            || self.dispatch_state.narrowed_this == Some(node)
                        {
                            return Ok((TypedExprKind::This, instance));
                        }
                        let class = match &instance {
                            Type::ClassRef { name, .. } => name.clone(),
                            _ => String::new(),
                        };
                        let construct = format!("`this` of the class `{class}` narrowed");
                        return Err(self.refuse(node, &construct));
                    }
                    // In a branch no value reaches (I-378, I-431, I-433):
                    // the receiver of its class's own member, the instance
                    // as it is; any other use, `this` narrowed to the part
                    // the use reads (`note_unreached_this`), as a narrowed
                    // variable is (upstream's path of `this`), whose
                    // members read as TypeScript types them.
                    ThisNarrowing::Unreached => {
                        if self.receives_own_class_member(node, &instance) {
                            return Ok((TypedExprKind::This, instance));
                        }
                        let viewed = match self.unreached_this.get(&node).copied() {
                            Some(UnreachedThis::Viewed(viewed)) => Some(viewed),
                            Some(UnreachedThis::Refused(_)) => {
                                return Err(self.refuse_unreached(node));
                            }
                            None => None,
                        };
                        let Some(viewed) = viewed else {
                            // The left operand of `instanceof`, which tests
                            // any object: the instance as it is.
                            if self.is_instance_of_operand(node) {
                                return Ok((TypedExprKind::This, instance));
                            }
                            return Err(self.refuse_unreached(node));
                        };
                        let viewed = self.lower_type_at(viewed, node)?;
                        if viewed == instance {
                            return Ok((TypedExprKind::This, instance));
                        }
                        let path = submilli_front_end::narrowing::ReferencePath::root(
                            submilli_front_end::narrowing::BindingId::This,
                        );
                        self.enter(node)?;
                        let wrapped =
                            self.wrap_narrowed(node, TypedExprKind::This, instance, viewed, path);
                        self.leave();
                        return wrapped;
                    }
                    ThisNarrowing::Subclass(recorded) => {
                        // As a member's receiver, held; as a value (a
                        // pattern's, an argument), the narrowing of `this`
                        // itself (upstream's path of `this`).
                        if !self.is_member_receiver(node) {
                            let path = submilli_front_end::narrowing::ReferencePath::root(
                                submilli_front_end::narrowing::BindingId::This,
                            );
                            // (At the subclass's instance, which the
                            // refinement peels to: `this & B` is a `B`.)
                            let narrowed = match recorded {
                                Type::Refined { ty, .. } => *ty,
                                other => other,
                            };
                            // (The source and the binding's read a level below
                            // the node, as a narrowed variable's.)
                            self.enter(node)?;
                            let wrapped = self.wrap_narrowed(
                                node,
                                TypedExprKind::This,
                                instance,
                                narrowed,
                                path,
                            );
                            self.leave();
                            return wrapped;
                        }
                        return self.narrow_held(node, instance.clone(), recorded, |_, _| {
                            Ok((TypedExprKind::This, instance))
                        });
                    }
                }
                Ok((TypedExprKind::This, instance))
            }
            // A static block's or a static field's initializer's `this`
            // is the class, whose statics are named through it (`classes`)
            // but which, as a value, is row `class-values`' (EXT-001); a
            // static method's or accessor's is the class it runs on
            // (`static_this_class`, `static_copies`), but a held static
            // method's where it is no one class for every class it may
            // run on: its field's function runs on the class it is read
            // through, which no form but a class's value passes (row
            // `class-values`, EXT-001, D-435).
            Some(Err(class)) if self.static_this_class(node).is_some() => {
                // (The receiver of a static the routes take as a value
                // only where it is refused for what the access does: a
                // `delete`, a static method written, `classes`.)
                if let Some(stop) = self.refuse_static_member_through_class(node) {
                    return Err(stop);
                }
                let construct = format!("the class `{class}` read as a value");
                Err(self.refuse(node, &construct))
            }
            Some(Err(class)) => {
                let construct = format!("`this` in a static member of the class `{class}`");
                Err(self.refuse(node, &construct))
            }
            None => Err(self.refuse_this(node)),
        }
    }

    /// The class's instance, where the `this` `node` of an instance's
    /// member is narrowed to what is no subclass of its class (`"z" in
    /// this`, a `this is I` guard), as [`Self::lower_this`] tells it: not
    /// to a subclass's instance, nor to an unrelated class's, nor twice
    /// along one chain, nor to a union of subclasses. `None` for any other
    /// `this`.
    pub(super) fn this_narrowed_to_no_subclass(&mut self, node: Node) -> Step<Option<Type>> {
        let Some(Ok(instance)) = self.this_of_class(node) else {
            return Ok(None);
        };
        Ok(match self.this_narrowing(node, &instance)? {
            ThisNarrowing::NoSubclass(None) => Some(instance),
            ThisNarrowing::None
            | ThisNarrowing::NoSubclass(Some(_))
            | ThisNarrowing::Subclass(_)
            | ThisNarrowing::Unreached => None,
        })
    }

    /// How the checker narrowed the `this` `node` of an instance's member
    /// of the class whose instance is `instance` (D-428): the one
    /// classification [`Self::lower_this`] and the dispatch of a member by
    /// class (`narrowed_this`) read.
    fn this_narrowing(&mut self, node: Node, instance: &Type) -> Step<ThisNarrowing> {
        // In a branch no value reaches (`this instanceof Other` of a class
        // neither extends, I-378), told by the checker's type, which may
        // hold a type the tree has none of (`this & Other<any>`, I-433).
        if self.unreached_parts(node).is_some() {
            return Ok(ThisNarrowing::Unreached);
        }
        let recorded = self.recorded_type(node)?;
        // Narrowed twice (`instanceof B`, then `instanceof C` of a `C` that
        // extends `B`: the checker's `this & B & C`), the most derived of
        // the classes, which the others are.
        let recorded = self
            .most_derived_class(&recorded)
            .map_or(recorded, |derived| Type::Refined {
                original: Box::new(instance.clone()),
                ty: Box::new(derived),
            });
        if recorded == *instance {
            return Ok(ThisNarrowing::None);
        }
        if self.narrows_to_subclass(&recorded) {
            return Ok(ThisNarrowing::Subclass(recorded));
        }
        Ok(ThisNarrowing::NoSubclass(
            self.union_of_subclasses(&recorded),
        ))
    }

    /// Whether the `this` `node` of an instance's member is one the checker
    /// narrowed (its record is not the class's instance), which
    /// `lower_this` holds.
    pub(super) fn is_narrowed_this(&mut self, node: Node) -> bool {
        let Some(Ok(instance)) = self.this_of_class(node) else {
            return false;
        };
        self.recorded_type(node)
            .map_or(true, |recorded| recorded != instance)
    }

    /// The checker's type of the subclass's instance that the `this`
    /// `value` (in parentheses or under `!`) is narrowed to where it is a
    /// narrowed `this` of a class's member (`this instanceof B`: the
    /// checker's `this & B`, whose `B` part it is), at which a pattern
    /// reads it as a narrowed variable's (a `B`); in a branch no value
    /// reaches (I-378, I-433), the instance a pattern's names are read
    /// from (`note_unreached_this`: the class's, or a part's); `None` for
    /// any other value.
    pub(super) fn narrowed_this_part(&mut self, value: Node) -> Option<crate::prelude::TypeId> {
        let ast = self.ast;
        let value = super::classes::skip_parentheses_and_assertions(ast, value);
        if value.kind(ast) != SyntaxKind::ThisKeyword {
            return None;
        }
        // (Before `is_narrowed_this`, which reads the view: the class's
        // instance's is no narrowing of it.)
        if matches!(self.this_of_class(value), Some(Ok(_))) && self.unreached_parts(value).is_some()
        {
            return match self.unreached_this.get(&value).copied() {
                Some(UnreachedThis::Viewed(viewed)) => Some(viewed),
                Some(UnreachedThis::Refused(_)) | None => None,
            };
        }
        if !self.is_narrowed_this(value) {
            return None;
        }
        let recorded = self.recorded_type(value).ok()?;
        if !self.narrows_to_subclass(&recorded) {
            return None;
        }
        let Type::ClassRef { mangled, .. } = recorded.peel() else {
            return None;
        };
        let mangled = mangled.clone();
        self.intersection_part_of_class(value, &mangled)
    }

    /// The part of the checker's intersection of the narrowed `this`
    /// `value` that lowers to the class's instance whose mangled name is
    /// `mangled`.
    fn intersection_part_of_class(
        &mut self,
        value: Node,
        mangled: &submilli_front_end::MangledName,
    ) -> Option<crate::prelude::TypeId> {
        let checked = self.expression_facts(value)?.ty;
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(checked).data
        else {
            return None;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        parts.into_iter().find(|part| {
            self.lower_type_at(*part, value).is_ok_and(
                |ty| matches!(ty.peel(), Type::ClassRef { mangled: own, .. } if own == mangled),
            )
        })
    }

    /// Notes the view of each `this` of the instance's member `member` (its
    /// body, its initializer, past arrow functions) that is in a branch no
    /// value reaches ([`ThisNarrowing::Unreached`]), or the receiver of its
    /// class's own member narrowed to what the tree writes as no class's
    /// instance ([`Self::own_member_receiver_view`]), before the member is
    /// lowered: every route then reads it as the instance it is viewed as
    /// ([`Lowerer::unreached_this`], read by `expression_facts`), as the
    /// lowered `this` is. One walk of the member, each node once, an
    /// explicit stack.
    pub(super) fn note_unreached_this(&mut self, member: Node) {
        let ast = self.ast;
        let mut pending = vec![member];
        while let Some(node) = pending.pop() {
            if node.kind(ast) == SyntaxKind::ThisKeyword {
                let viewed = self.unreached_view(node).or_else(|| {
                    self.own_member_receiver_view(node)
                        .map(UnreachedThis::Viewed)
                });
                if let Some(viewed) = viewed {
                    self.unreached_this.insert(node, viewed);
                }
                continue;
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
    }

    /// The checker's type of the instance the `this` `node` of the class's
    /// member is viewed as where it is in a branch no value reaches: as a
    /// member's receiver, the first of the class's instance and the parts
    /// that has the member (by its name or a key's) at a type TypeScript's
    /// type of the access holds, or of the access's own symbol (the class
    /// or the part that declares it, or any of several whose types the
    /// access's intersection of them holds; where the part is viewed at its
    /// type parameters' constraints,
    /// the access is of the member's type there, `retyped`: TypeScript's
    /// holds `any`, which the tree has none of); as a pattern's value, the
    /// first that has every name the pattern reads (each at TypeScript's
    /// type); as any other value, the candidate its place takes (a class's
    /// instance, or any place it is assignable to), or with no place the
    /// one part; as the receiver of its class's own member, the instance as
    /// it is. `None` for any other `this`, and where none is so
    /// (refused, [`Self::refuse_unreached`], but for `instanceof`'s
    /// operand).
    fn unreached_view(&mut self, node: Node) -> Option<UnreachedThis> {
        let ast = self.ast;
        if !matches!(self.this_of_class(node), Some(Ok(_))) {
            return None;
        }
        let UnreachedParts { instance, parts } = self.unreached_parts(node)?;
        let instance = UnreachedPart {
            checker: instance,
            original: instance,
            at_constraints: false,
        };
        let candidates: Vec<UnreachedPart> = std::iter::once(instance)
            .chain(parts.iter().copied())
            .collect();
        if self.is_member_receiver(node) {
            // (Its class's own member: the instance as it is, as
            // `lower_this` takes it.)
            let own = self.class_context.as_ref()?.instance.clone();
            if self.receives_own_class_member(node, &own) {
                return Some(UnreachedThis::Viewed(instance.checker));
            }
            let access = self.out_of_parentheses_and_assertions(node).parent(ast);
            let name = self.accessed_name(access)?;
            let facts = self.expression_facts(access)?;
            // (TypeScript's type of the access before the flow walk, and
            // before a chain's `?.` narrows it.)
            let access_ty = facts.declared.unwrap_or(facts.ty);
            let (part, member) = candidates.iter().find_map(|part| {
                let property = self
                    .checker
                    .get_property_of_type_exported(part.checker, &name);
                if property.is_nil() {
                    return None;
                }
                let member = self.checker.get_type_of_symbol(property);
                (facts
                    .symbol
                    .is_some_and(|symbol| self.same_declarations(symbol, property))
                    || self
                        .checker
                        .is_type_assignable_to_exported(member, access_ty))
                .then_some((*part, member))
            })?;
            // (Of a part viewed at its constraints, a member whose type
            // there is not TypeScript's (`T[]` at `string[]`, TypeScript's
            // `any[]`): an access whose value only a member's read takes,
            // `this.k.length`, is of the member's type there; any other has
            // a place the tree has no value of, a write's too: refused
            // where it is lowered, I-449.)
            if part.at_constraints && member != access_ty {
                if !self.is_receiver_of_member(access) {
                    return Some(UnreachedThis::Refused(part.checker));
                }
                self.retyped.insert(access, member);
            }
            return Some(UnreachedThis::Viewed(part.checker));
        }
        // A pattern's value: the first that has every name, each at
        // TypeScript's type (a part viewed at its constraints may read a
        // member at another, `T[]` at `string[]`, not TypeScript's `any[]`).
        if let Some(pattern) = self.pattern_of_value(node) {
            let names = self.pattern_names(pattern)?;
            let part = candidates.iter().copied().find(|part| {
                names.iter().all(|name| {
                    !self
                        .checker
                        .get_property_of_type_exported(part.checker, name)
                        .is_nil()
                })
            })?;
            if part.at_constraints {
                for name in &names {
                    let viewed = self
                        .checker
                        .get_type_of_property_of_type_exported(part.checker, name);
                    let typed = self
                        .checker
                        .get_type_of_property_of_type_exported(part.original, name);
                    if viewed != typed {
                        return None;
                    }
                }
            }
            return Some(UnreachedThis::Viewed(part.checker));
        }
        // Any other value: the candidate its place takes (the checker's
        // contextual type). A class's instance (or of a class it extends)
        // takes that class's candidate: `takeC(this)` the instance,
        // `take(this)` of a `take(o: Other)` the part. Any other place (a
        // union, an object type, an interface, `object`) the first
        // candidate assignable to it, the instance first (`C | undefined`,
        // `{ c: number }`). None: refused. With no place, the one part (the
        // base's, I-378). A part viewed at its constraints is no instance a
        // place takes, which TypeScript gives `any` arguments. (Under
        // `satisfies` or a cast, whose own record the use reads, the
        // contextual type is the asserted one: no place.)
        let contextual = self
            .checker
            .get_contextual_type_exported(node, crate::prelude::ContextFlags::NONE);
        if !contextual.is_nil() && !self.is_asserted_operand(node) {
            let place = self.instance_class_entry(contextual);
            return candidates
                .iter()
                .copied()
                .find(|part| {
                    !part.at_constraints
                        && match place {
                            Some(place) => self
                                .instance_class_entry(part.checker)
                                .is_some_and(|entry| self.entry_extends(entry, place)),
                            None => self
                                .checker
                                .is_type_assignable_to_exported(part.checker, contextual),
                        }
                })
                .map(|part| UnreachedThis::Viewed(part.checker));
        }
        match parts.as_slice() {
            [part] if !part.at_constraints => Some(UnreachedThis::Viewed(part.checker)),
            _ => None,
        }
    }

    /// Whether the symbols `symbol` and `property` are one member's: the
    /// same symbol or the same declarations (the checker's copy of a member
    /// instantiated at the narrowed `this`, `self(): this` read off `this &
    /// Other`, is `Other`'s declaration).
    fn same_declarations(
        &self,
        symbol: crate::prelude::SymbolId,
        property: crate::prelude::SymbolId,
    ) -> bool {
        if symbol == property {
            return true;
        }
        let declarations = &self.checker.sym(property).declarations;
        let others = &self.checker.sym(symbol).declarations;
        !declarations.is_empty()
            && declarations.len() == others.len()
            && declarations.iter().zip(others.iter()).all(|(a, b)| a == b)
    }

    /// The checker's declared type of the class where the `this` `node` of
    /// its instance's member is the receiver of the class's own member and
    /// the checker narrowed it to an intersection of its `this` type and
    /// parts of no class (`this & Record<"a", unknown>` of an `in` guard;
    /// of two, `& Record<"t", unknown>` too, whose record the routes viewed
    /// as a part of it, an internal failure at the base): `lower_this`
    /// gives the instance as it is, which every route then reads it as.
    /// `None` for any other `this`.
    fn own_member_receiver_view(&mut self, node: Node) -> Option<crate::prelude::TypeId> {
        if !matches!(self.this_of_class(node), Some(Ok(_))) || !self.is_member_receiver(node) {
            return None;
        }
        let checked = self.checker.typed_facts().expression(node)?.ty;
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(checked).data
        else {
            return None;
        };
        let members = intersection.union_or_intersection.types.to_vec();
        let mut declared = None;
        for member in members {
            if let Some(class) = self.class_this_types.get(&member) {
                declared = Some(*class);
            } else if self.instance_class_entry(member).is_some() {
                return None;
            }
        }
        let own = self.class_context.as_ref()?.instance.clone();
        if !self.receives_own_class_member(node, &own) {
            return None;
        }
        declared
    }

    /// The name the member access `access` reads: its name, or its key's
    /// (a literal's, or the name of one literal type, `member_key`).
    fn accessed_name(&mut self, access: Node) -> Option<String> {
        let ast = self.ast;
        match access.kind(ast) {
            SyntaxKind::PropertyAccessExpression
                if access.name(ast).kind(ast) == SyntaxKind::Identifier =>
            {
                Some(crate::sources::text_of(access.name(ast).text(ast)))
            }
            SyntaxKind::ElementAccessExpression => self
                .member_key(access)
                .ok()
                .flatten()
                .map(|(name, _)| name.name),
            _ => None,
        }
    }

    /// The refusal of the `this` `node` in a branch no value reaches that
    /// no one class's instance is viewed as ([`Self::unreached_view`]): a
    /// member's receiver, a pattern's value, or a value of several parts,
    /// which no one class's instance is (its place, an `Other`'s, a
    /// `Third`'s, is not told: I-448).
    fn refuse_unreached(&mut self, node: Node) -> Stop {
        let ast = self.ast;
        if self.is_member_receiver(node) {
            let access = self.out_of_parentheses_and_assertions(node).parent(ast);
            let text = self.source_text(access);
            // (A member of a part viewed at its constraints whose type
            // there is not TypeScript's, `unreached_view`.)
            let generic = self.accessed_name(access).is_some_and(|name| {
                self.unreached_parts(node).is_some_and(|found| {
                    found.parts.iter().any(|part| {
                        part.at_constraints
                            && !self
                                .checker
                                .get_property_of_type_exported(part.checker, &name)
                                .is_nil()
                    })
                })
            });
            if generic {
                let construct = format!(
                    "the member `{text}` of `this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments, used other than as a member's receiver"
                );
                return self.refuse(access, &construct);
            }
            let construct = match self.accessed_name(access) {
                Some(_) => format!(
                    "the member `{text}` of `this` narrowed in a branch no value reaches, which neither its class nor one class it is narrowed to has at the access's type"
                ),
                None => format!(
                    "the member `{text}` of `this` narrowed in a branch no value reaches, by a key that names no one member"
                ),
            };
            return self.refuse(access, &construct);
        }
        let generic = self
            .unreached_parts(node)
            .is_some_and(|found| found.parts.iter().any(|part| part.at_constraints));
        let pattern = self.pattern_of_value(node).is_some();
        let construct = match (pattern, generic) {
            (true, true) => {
                "a pattern of `this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments"
            }
            (true, false) => {
                "a pattern of `this` narrowed in a branch no value reaches, whose names no one class has"
            }
            (false, true) => {
                "`this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments, read as a value"
            }
            (false, false) => {
                "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
            }
        };
        self.refuse(node, construct)
    }

    /// Whether the `this` `node` (in parentheses) is the operand of
    /// `satisfies`, `as` or a type assertion.
    fn is_asserted_operand(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut operand = node;
        while operand.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            operand = operand.parent(ast);
        }
        matches!(
            operand.parent(ast).kind(ast),
            SyntaxKind::SatisfiesExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
        )
    }

    /// Whether the `this` `node` (in parentheses) is the left operand of
    /// `instanceof`.
    fn is_instance_of_operand(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut operand = node;
        while operand.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            operand = operand.parent(ast);
        }
        let parent = operand.parent(ast);
        parent.kind(ast) == SyntaxKind::BinaryExpression
            && parent.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword
            && parent.left(ast) == operand
    }

    /// Whether the access `access` (in parentheses or under `!`) is the
    /// receiver of a member access that is read and no more: not called
    /// (whose arguments fill places TypeScript may type `any`,
    /// `this.k.indexOf(5)`), not written, not deleted.
    fn is_receiver_of_member(&self, access: Node) -> bool {
        let ast = self.ast;
        let outermost = |mut node: Node| {
            while matches!(
                node.parent(ast).kind(ast),
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
            ) {
                node = node.parent(ast);
            }
            node
        };
        let receiver = outermost(access);
        let read = receiver.parent(ast);
        if !matches!(
            read.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) || read.expression(ast) != receiver
        {
            return false;
        }
        let used = outermost(read);
        let parent = used.parent(ast);
        let called = matches!(
            parent.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
        ) && (parent.kind(ast) == SyntaxKind::TaggedTemplateExpression
            || parent.expression(ast) == used);
        // (A `delete` of such a member, `delete this.k.length`, is refused
        // before it as no optional property's, row `delete`: a defence.)
        !called
            && !crate::ast::is_assignment_target(ast, used)
            && parent.kind(ast) != SyntaxKind::DeleteExpression
    }

    /// The class parts of the `this` `node` of an instance's member where
    /// the checker narrowed it to an intersection of instances of classes
    /// one of which neither the class nor a subclass extends nor is (a
    /// branch no value reaches, [`ThisNarrowing::Unreached`]): every part
    /// but the class's `this` type, each an instance of a class
    /// (`instance_class_entry`), viewed as [`UnreachedPart`] says. Of the
    /// checker's record, before the view `expression_facts` gives the
    /// node. `None` for any other `this`.
    fn unreached_parts(&mut self, node: Node) -> Option<UnreachedParts> {
        let checked = self.checker.typed_facts().expression(node)?.ty;
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(checked).data
        else {
            return None;
        };
        let members = intersection.union_or_intersection.types.to_vec();
        let context = self.class_context.as_ref()?;
        let Type::ClassRef { mangled, .. } = context.instance.peel() else {
            return None;
        };
        let (own, _) = self.library.type_by_mangled(mangled)?;
        let mut instance = None;
        let mut parts = Vec::with_capacity(members.len());
        let mut unrelated = false;
        for member in members {
            // (The class's `this` type, the instance itself.)
            if let Some(declared) = self.class_this_types.get(&member) {
                instance = Some(*declared);
                continue;
            }
            // (A part of no class, an interface's or an object type's, as
            // `"z" in this` gives: no instance each use may be viewed as.)
            let Some(entry) = self
                .instance_class_entry(member)
                .filter(|entry| matches!(entry.kind, TypeKind::Class { .. }))
            else {
                continue;
            };
            unrelated |= !self.entry_extends(entry, own) && !self.entry_extends(own, entry);
            parts.push(match self.constraint_view(member) {
                Some(view) => UnreachedPart {
                    checker: view,
                    original: member,
                    at_constraints: true,
                },
                None => UnreachedPart {
                    checker: member,
                    original: member,
                    at_constraints: false,
                },
            });
        }
        let instance = instance?;
        unrelated.then_some(UnreachedParts { instance, parts })
    }

    /// The instance a class part `part` of a `this` narrowed in a branch
    /// no value reaches is viewed as where a type argument is `any`
    /// (`instanceof` of a generic class gives each): the class's instance
    /// at each type parameter's base constraint, `unknown` where it has
    /// none or names a type parameter (as `narrowed_this`'s
    /// `instance_at_constraints` views a generic subclass). `None` where
    /// the part is viewed as it is.
    fn constraint_view(&mut self, part: crate::prelude::TypeId) -> Option<crate::prelude::TypeId> {
        let target = self.checker.get_target_type(part);
        let parameters = self
            .checker
            .ty(target)
            .data
            .as_interface_type()
            .map(|interface| interface.type_parameters().to_vec())?;
        let arguments = self.checker.type_arguments_of(part).to_vec();
        let any = arguments.iter().take(parameters.len()).any(|argument| {
            self.checker
                .ty(*argument)
                .flags
                .intersects(crate::prelude::TypeFlags::ANY)
        });
        if parameters.is_empty() || !any {
            return None;
        }
        let unknown = self.checker.get_unknown_type();
        let mut constraints = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            let constraint = self.checker.get_base_constraint_of_type(parameter);
            constraints.push(
                if constraint.is_nil() || self.checker.could_contain_type_variables(constraint) {
                    unknown
                } else {
                    constraint
                },
            );
        }
        Some(self.checker.create_type_reference(target, &constraints))
    }

    /// The object pattern the value `node` (in parentheses or under `!`,
    /// `as` or `satisfies`) is taken apart by: a variable declaration's
    /// whose initializer it is, or an assignment's whose value it is.
    /// `None` otherwise.
    fn pattern_of_value(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut value = node;
        while matches!(
            value.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::TypeAssertionExpression
        ) {
            value = value.parent(ast);
        }
        let parent = value.parent(ast);
        let pattern = match parent.kind(ast) {
            SyntaxKind::VariableDeclaration if parent.initializer(ast) == value => parent.name(ast),
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && parent.right(ast) == value =>
            {
                super::expressions::skip_parentheses(ast, parent.left(ast))
            }
            _ => return None,
        };
        matches!(
            pattern.kind(ast),
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ObjectLiteralExpression
        )
        .then_some(pattern)
    }

    /// The names the object pattern `pattern` reads, each once; `None`
    /// where it has a rest or a name that is no identifier, string or
    /// number literal.
    fn pattern_names(&self, pattern: Node) -> Option<Vec<String>> {
        let ast = self.ast;
        let elements = match pattern.kind(ast) {
            SyntaxKind::ObjectBindingPattern => pattern.elements(ast),
            _ => pattern.properties(ast),
        };
        let mut names = Vec::new();
        for element in elements.iter() {
            let name = match element.kind(ast) {
                SyntaxKind::BindingElement if !element.dot_dot_dot_token(ast).is_some() => {
                    match present(element.property_name(ast)) {
                        Some(property) => property,
                        None => element.name(ast),
                    }
                }
                SyntaxKind::ShorthandPropertyAssignment | SyntaxKind::PropertyAssignment => {
                    element.name(ast)
                }
                _ => return None,
            };
            if !matches!(
                name.kind(ast),
                SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
            ) {
                return None;
            }
            let text = crate::sources::text_of(name.text(ast));
            if !names.contains(&text) {
                names.push(text);
            }
        }
        Some(names)
    }

    /// Whether the `this` `node` is the receiver of a member (`this.x`,
    /// `this.m()`, `this["x"]`) that the class of `instance`, or a class it
    /// extends, declares.
    fn receives_own_class_member(&mut self, node: Node, instance: &Type) -> bool {
        if !self.is_member_receiver(node) {
            return false;
        }
        let ast = self.ast;
        let receiver = self.out_of_parentheses_and_assertions(node);
        let access = receiver.parent(ast);
        let Some(symbol) = self.expression_facts(access).and_then(|facts| facts.symbol) else {
            return false;
        };
        let Some(member) = self.class_member(symbol) else {
            return false;
        };
        let Type::ClassRef { mangled, .. } = instance.peel() else {
            return false;
        };
        let Some((class, _)) = self.library.type_by_mangled(mangled) else {
            return false;
        };
        !member.is_static() && self.entry_extends(class, member.owner)
    }

    /// The union of the instances of subclasses that `narrowed`, the
    /// lowered type of a narrowed `this`, is, where it is a union each of
    /// whose members is a subclass's instance (refined from the class's or
    /// not): the union of those instances; `None` otherwise.
    fn union_of_subclasses(&mut self, narrowed: &Type) -> Option<Type> {
        let Type::Union(members) = narrowed.peel() else {
            return None;
        };
        let mut parts = Vec::with_capacity(members.len());
        for member in members {
            let part = match member {
                Type::Refined { ty, .. } => (**ty).clone(),
                other => other.clone(),
            };
            if !self.narrows_to_subclass(&part) {
                return None;
            }
            parts.push(part);
        }
        Some(Type::union(parts))
    }

    /// The most derived class of `ty` where it is an intersection of
    /// instances of classes of one chain, each extending the one before it
    /// or after (`A & B & C`, a `this` narrowed twice): the instance of the
    /// one that extends every other; `None` otherwise.
    pub(super) fn most_derived_class(&mut self, ty: &Type) -> Option<Type> {
        let Type::Intersection(parts) = ty.peel() else {
            return None;
        };
        let mut entries = Vec::with_capacity(parts.len());
        for part in parts {
            let Type::ClassRef { mangled, .. } = part.peel() else {
                return None;
            };
            let (entry, _) = self.library.type_by_mangled(mangled)?;
            entries.push((part.clone(), entry));
        }
        entries
            .iter()
            .find(|(_, candidate)| {
                entries
                    .iter()
                    .all(|(_, other)| self.entry_extends(candidate, other))
            })
            .map(|(part, _)| part.clone())
    }

    /// `node` with the parentheses and `!`s around it, the outermost: the
    /// expression a member access takes as its receiver.
    fn out_of_parentheses_and_assertions(&self, node: Node) -> Node {
        let ast = self.ast;
        let mut receiver = node;
        while matches!(
            receiver.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            receiver = receiver.parent(ast);
        }
        receiver
    }

    /// Whether `node` (in parentheses or under `!`) is the receiver of a
    /// property or an element access (`this.b`, `this[k]`, `this.m()`).
    fn is_member_receiver(&self, node: Node) -> bool {
        let ast = self.ast;
        let receiver = self.out_of_parentheses_and_assertions(node);
        let access = receiver.parent(ast);
        matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && access.expression(ast) == receiver
    }

    /// Whether `narrowed`, the lowered type of a narrowed `this`, is an
    /// instance of a class of the tree's chain (the class's instance
    /// refined by a subclass's, `this instanceof D` of a `D` that extends
    /// it): what the member routes read as the subclass's instance.
    fn narrows_to_subclass(&mut self, narrowed: &Type) -> bool {
        let Type::ClassRef { mangled, .. } = narrowed.peel() else {
            return false;
        };
        let Some(context) = self.class_context.as_ref() else {
            return false;
        };
        let Type::ClassRef { mangled: own, .. } = context.instance.peel() else {
            return false;
        };
        let (Some((narrowed, _)), Some((own, _))) = (
            self.library.type_by_mangled(mangled),
            self.library.type_by_mangled(own),
        ) else {
            return false;
        };
        self.entry_extends(narrowed, own)
    }

    /// The receiver `super` (`node`) of a base's field written
    /// (`inheritance`'s `super_write_is_this`): the instance, `This` of
    /// the class whose member the walk is in (JavaScript writes the
    /// instance's own property). `None` outside an instance's member.
    pub(super) fn super_as_this(&self, node: Node) -> Option<(TypedExprKind, Type)> {
        match self.this_of_class(node)? {
            Ok(instance) => Some((TypedExprKind::This, instance)),
            Err(_) => None,
        }
    }

    /// Of the `this` `node` in a member of the class whose body the walk is
    /// in: the class's instance type, or, in a static member, the class's
    /// name (`Err`); `None` anywhere else.
    pub(super) fn this_of_class(&self, node: Node) -> Option<Result<Type, String>> {
        let ast = self.ast;
        let context = self.class_context.as_ref()?;
        let container = crate::ast::get_this_container(ast, node, false, false);
        if container.parent(ast) != context.declaration {
            return None;
        }
        if context.in_static {
            let name = context.declaration.name(ast);
            return Some(Err(crate::sources::text_of(name.text(ast))));
        }
        Some(Ok(context.instance.clone()))
    }

    /// The class that the `this` `node` (out of its parentheses) is, where
    /// it is in a static block or a static field's initializer of the
    /// class whose body the walk is in, past arrow functions (JavaScript
    /// runs both with the class as `this`), or in its static method or
    /// accessor where the class is what `this` means for every class the
    /// member may run on ([`Self::static_this_is_the_class`]). `None`
    /// anywhere else.
    pub(super) fn static_this_class(&mut self, node: Node) -> Option<&'l TypeSymbol> {
        let ast = self.ast;
        // (In parentheses or under `!` too, which name the class as `this`
        // does: a class's value is never nullish.)
        let node = super::classes::skip_parentheses_and_assertions(ast, node);
        if node.kind(ast) != SyntaxKind::ThisKeyword {
            return None;
        }
        let context = self.class_context.as_ref()?;
        if !context.in_static {
            return None;
        }
        let running = context.running.clone();
        let container = crate::ast::get_this_container(ast, node, false, false);
        if container.parent(ast) != context.declaration {
            return None;
        }
        let is_static = container
            .modifier_flags(ast)
            .intersects(crate::prelude::ModifierFlags::STATIC);
        let class = self
            .library
            .script()?
            .of_declaration(context.declaration)?
            .built()?;
        match container.kind(ast) {
            SyntaxKind::ClassStaticBlockDeclaration => Some(class),
            SyntaxKind::PropertyDeclaration if is_static => Some(class),
            // A static method's or accessor's `this` is the class it is
            // called through (`Sub.m()`): of a copy, the class it runs on
            // (`static_copies`); of a member that has copies, its own
            // class, which it runs on alone; of any other, its class where
            // that is what it means for every class it may run on (a held
            // static method's, `static_this_is_the_class`).
            SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                if is_static =>
            {
                if let Some(running) = running {
                    return self
                        .library
                        .type_by_mangled(&running)
                        .map(|(class, _)| class);
                }
                (self.copied_declarations.contains(&container)
                    || self.static_this_is_the_class(node, class))
                .then_some(class)
            }
            _ => None,
        }
    }

    /// Whether the `this` `node` of a static method or accessor of the
    /// class `class` means `class` for every class the member may run on:
    /// the member runs with `this` the class it is called through (`D.m()`
    /// runs `B`'s `m` with `this` `D`, as `super.m()` of a static of `D`
    /// and `this.m()` of one `D.n()` runs do), which may be `class` or any
    /// class of the script that extends it. Where no class extends it,
    /// `this` is `class`; otherwise `this` is the receiver of a member
    /// named the same for every such class (`this.s`, `this.m()`,
    /// `this["s"]`): no class that extends it declares a static of the
    /// name, and a static field of the name is not written through it
    /// (JavaScript writes the subclass's own property, `D.s = 1`). Asked of
    /// a held static method's `this` (a member that reads `this` otherwise
    /// has a copy for each class it runs on, `static_copies`): any other
    /// is the class as a value (row `class-values`, EXT-001, D-435).
    fn static_this_is_the_class(&mut self, node: Node, class: &'l TypeSymbol) -> bool {
        let ast = self.ast;
        let subclasses = self.script_subclasses(class);
        if subclasses.is_empty() {
            return true;
        }
        // The member access `this` is the receiver of, out of the
        // parentheses and assertions around `this`.
        let receiver = self.out_of_parentheses_and_assertions(node);
        let access = receiver.parent(ast);
        // The names it may read: its name, a literal key's, or each of a
        // key's literal type (`this[k]` of a `k: "s" | "t"`).
        let names: Vec<String> = match access.kind(ast) {
            SyntaxKind::PropertyAccessExpression if access.expression(ast) == receiver => {
                vec![crate::sources::text_of(access.name(ast).text(ast))]
            }
            SyntaxKind::ElementAccessExpression if access.expression(ast) == receiver => match self
                .member_key(access)
            {
                Ok(Some((name, _))) => vec![name.name],
                _ => {
                    let key =
                        super::expressions::skip_parentheses(ast, access.argument_expression(ast));
                    let Some(key_ty) = self.expression_facts(key).map(|facts| facts.ty) else {
                        return false;
                    };
                    let literals = self.key_literals(key_ty);
                    if literals.is_empty() || !self.is_literal_key_type(key_ty) {
                        return false;
                    }
                    literals.into_iter().map(|literal| literal.name).collect()
                }
            },
            _ => return false,
        };
        for subclass in subclasses {
            for name in &names {
                if self.declares_static(subclass, name) {
                    return false;
                }
            }
        }
        // A write of a static field through it writes the class's own
        // property in JavaScript.
        let mut target = access;
        while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            target = target.parent(ast);
        }
        let written = crate::ast::is_assignment_target(ast, target)
            || target.parent(ast).kind(ast) == SyntaxKind::DeleteExpression;
        !written
            || names
                .iter()
                .all(|name| self.declares_static_accessor_along(class, name))
    }

    /// The classes of the script that extend the class `class`, each once,
    /// found once for each class (`script_subclasses`).
    pub(super) fn script_subclasses(&mut self, class: &'l TypeSymbol) -> Vec<&'l TypeSymbol> {
        if let Some(found) = self.script_subclasses.get(&class.mangled_name) {
            return found.clone();
        }
        let Some(script) = self.library.script() else {
            return Vec::new();
        };
        let mut subclasses = Vec::new();
        for script_type in script.classes() {
            let Some(entry) = script_type.built() else {
                continue;
            };
            if entry.mangled_name != class.mangled_name && self.entry_extends(entry, class) {
                subclasses.push(entry);
            }
        }
        self.script_subclasses
            .insert(class.mangled_name.clone(), subclasses.clone());
        subclasses
    }

    /// Whether the class `entry` of the script declares a static member
    /// (a field, a method, an accessor) named `name`, or has an own
    /// property over a static field of the name (`static_shadows`).
    fn declares_static(&mut self, entry: &TypeSymbol, name: &str) -> bool {
        let declared = matches!(&entry.kind, TypeKind::Class { statics, static_fields, .. }
            if statics.contains_key(name) || static_fields.contains_key(name));
        declared
            || self
                .library
                .script()
                .and_then(|script| script.of_entry(entry))
                .is_some_and(|script_type| {
                    script_type.static_accessor(name).is_some()
                        || script_type.static_shadow(name).is_some()
                })
    }

    /// Whether the nearest class of the chain of `class` (its own
    /// included) that declares a static named `name` declares an
    /// accessor of it, whose setter a write calls.
    fn declares_static_accessor_along(&mut self, class: &'l TypeSymbol, name: &str) -> bool {
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return false;
            }
            let accessor = self
                .library
                .script()
                .and_then(|script| script.of_entry(entry))
                .is_some_and(|script_type| script_type.static_accessor(name).is_some());
            if accessor {
                return true;
            }
            if self.declares_static(entry, name) {
                return false;
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &entry.kind
            else {
                return false;
            };
            next = self
                .library
                .type_by_mangled(&extends.parent)
                .map(|(parent, _)| parent);
        }
        false
    }

    /// The STC0025 error of the expression `this`, `node`: O-60's refusal
    /// outside a class, with its repair; a class's (INT-024) for its kind.
    pub(super) fn refuse_this(&mut self, node: Node) -> Stop {
        match self.this_place(node) {
            ThisPlace::OutsideClass => {
                self.refuse_with_note(node, THIS_OUTSIDE_A_CLASS, outside_class_note())
            }
            ThisPlace::InClass => self.refuse_syntax_kind(node),
        }
    }

    /// The STC0025 error of the `this` parameter `node`, with O-60's
    /// repair.
    pub(super) fn refuse_this_parameter(&mut self, node: Node) -> Stop {
        self.refuse_with_note(node, THIS_PARAMETER, this_parameter_note())
    }

    /// Reports the `this` `node`, which a search of what an error covers
    /// meets (`expressions`), as [`Self::refuse_this`] refuses it, once.
    pub(super) fn report_this(&mut self, node: Node) -> Step<()> {
        // (A static block's or a static field's initializer's `this`,
        // the class, is named by its statics' routes.)
        if matches!(self.this_of_class(node), Some(Ok(_))) || self.static_this_class(node).is_some()
        {
            return Ok(());
        }
        // A member's `this` of a top-level class, met outside the walk of
        // its bodies: the search of the class's statement, left out as an
        // error covers it (INT-076), whose error is the root.
        let ast = self.ast;
        let container = crate::ast::get_this_container(ast, node, false, false);
        let class = if container.is_nil() {
            Node::NIL
        } else {
            container.parent(ast)
        };
        if !class.is_nil()
            && class.kind(ast) == SyntaxKind::ClassDeclaration
            && class.parent(ast) == self.root
        {
            return Ok(());
        }
        self.report_once(node, |lowerer| match lowerer.lower_this(node) {
            Err(stop) => stop,
            // A defence: a `this` the walk lowers is reported above.
            Ok(_) => lowerer.refuse_kind(node),
        })
    }

    /// Reports the `this` parameter `node`, which a search of what an error
    /// covers meets (`closures`), as [`Self::refuse_this_parameter`]
    /// refuses it, once.
    pub(super) fn report_this_parameter(&mut self, node: Node) -> Step<()> {
        self.report_once(node, |lowerer| lowerer.refuse_this_parameter(node))
    }

    /// Where the `this` `node` is: in a class's member (the container
    /// TypeScript reads it by, `getThisContainer`, past arrow functions, is
    /// one), or outside.
    fn this_place(&self, node: Node) -> ThisPlace {
        let ast = self.ast;
        let container = crate::ast::get_this_container(ast, node, false, false);
        let parent = container.parent(ast);
        if parent.is_some()
            && matches!(
                parent.kind(ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
        {
            ThisPlace::InClass
        } else {
            ThisPlace::OutsideClass
        }
    }
}

/// Where a `this` the lowering reads no receiver of is.
enum ThisPlace {
    /// Outside a class's members: O-60 rejects it.
    OutsideClass,
    /// In a class's member: of a class whose walk refused it (a class
    /// below the top level, a class expression), or of a class whose
    /// member's body is no body the walk is in.
    InClass,
}

/// The repair of a `this` outside a class (O-60).
fn outside_class_note() -> String {
    "Submilli allows `this` only in a class's methods and constructors (the operator's \
     O-60, row `this-outside-class`): declare a class, or pass the object as a parameter \
     and read it instead"
        .to_string()
}

/// The repair of a `this` parameter (O-60).
fn this_parameter_note() -> String {
    "Submilli rejects `this` parameters (the operator's O-60, row `this-outside-class`): \
     pass the receiver as an ordinary parameter, or declare a class"
        .to_string()
}
