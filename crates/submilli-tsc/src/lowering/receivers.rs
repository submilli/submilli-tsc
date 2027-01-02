//! Receivers (INT-039, D-351): `this` and `this` parameters, which no tree
//! holds.
//!
//! The operator rejects `this` outside a class's methods and constructors,
//! and a `this` parameter, in `submilli` mode (O-60, row
//! `this-outside-class`: a method read off its object and called runs with
//! another receiver than the one its type claims). So neither needs a form
//! of the tree: the row's rule reports each (`class_declaration_rules`,
//! STC0113), or the checker does, and that error covers the refusal here:
//! "`this` outside a class" (in a function expression, an object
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

use rustc_hash::FxHashMap;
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
    /// an assertion, `this is Other`, gives the same record; an instance
    /// the predicate holds to be of the other class's structure may reach
    /// it, whose view as the other class's instance stops at the back
    /// end's class check: a predicate's narrowing relates no value, so row
    /// `nominal-classes`, O-30, does not reach it.) Each use views it as
    /// one class's instance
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
    /// Of the part it would be viewed as, where neither a view nor a
    /// checked use types it ([`Lowerer::unreached_use`] gives none: a use
    /// of a type the tree has none of, TypeScript's `any`, I-287; a value
    /// of TypeScript's `this & Other & …` the checker reduces to `never`,
    /// D-597; a member's target of a pattern or a loop head that no
    /// candidate declares writable at TypeScript's type, I-475, I-522):
    /// refused when it is
    /// lowered ([`Lowerer::refuse_unreached`]); the routes before read it
    /// so.
    Refused(crate::prelude::TypeId),
    /// A use of the `this` that no candidate's view types (I-448, I-449,
    /// I-471: a place only the intersection fits, `both(this)`; a member
    /// two parts declare at two types read as an operand, TypeScript's
    /// `never`; a generic part's member read where TypeScript's `any`
    /// goes, `const n: number = this.a`), noted at the use and at each
    /// wrapper around it ([`Lowerer::unreached_use`]): the use is the view
    /// of `this` as the part, a class's its class neither is nor extends
    /// nor is extended by, cast to the use's type
    /// ([`Lowerer::lower_unreached_checked`]). What the use would run after
    /// `this` (its member's read, a call's arguments, a write) never runs,
    /// as no instance of the class reaches the branch (O-30), so the tree
    /// has none of it (D-543, D-545; a user guard that lies reaches it,
    /// row `user-predicates`' interim, O-43).
    Checked {
        /// The `this` the use reads first.
        this: Node,
        /// The checker's type of the part.
        part: crate::prelude::TypeId,
        /// The checker's type of the use: its place's, else TypeScript's
        /// of it; `None` for a statement's value, the view itself.
        place: Option<crate::prelude::TypeId>,
    },
}

impl UnreachedThis {
    /// Whether it is a checked use ([`Self::Checked`]).
    pub(super) fn is_checked(this: Option<&Self>) -> bool {
        matches!(this, Some(Self::Checked { .. }))
    }

    /// The checker's type the node is read at.
    pub(super) fn ty(self) -> crate::prelude::TypeId {
        match self {
            Self::Viewed(ty) | Self::Refused(ty) => ty,
            Self::Checked { part, place, .. } => place.unwrap_or(part),
        }
    }
}

/// The member an access of a `this` in a branch no value reaches reads,
/// where TypeScript's record of the access is of no one part
/// (`Lowerer::unreached_receiver_view`, I-448): `expression_facts` gives
/// the access its symbol and type.
#[derive(Clone, Copy)]
pub(super) struct ViewedMember {
    /// The part's member (none of a key of several names).
    pub(super) symbol: Option<crate::prelude::SymbolId>,
    /// The checker's type of the access where it is not TypeScript's: the
    /// part's member's (of a key of several names, the union of each's).
    pub(super) ty: Option<crate::prelude::TypeId>,
}

/// The part of a held value of TypeScript's `this & Other & …` that a
/// member is read through ([`Lowerer::class_this_part`]).
#[derive(Clone, Copy)]
pub(super) enum ClassThisPart {
    /// The checker's type of a part that declares it as a property.
    Property(crate::prelude::TypeId),
    /// The checker's type of the first part that declares it, as a method,
    /// where no part declares it as a property.
    Method(crate::prelude::TypeId),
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
                        // (Under an error at the access: row
                        // `narrowed-this-member-write`'s, of a target whose
                        // write is walked past it.)
                        let access = self
                            .out_of_parentheses_and_assertions(node)
                            .parent(self.ast);
                        if let Some(stop) = self.covered_stop(access) {
                            return Err(stop);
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
                        // (The view noted first: a member its class and a
                        // part declare may be read off the part.)
                        if !self.unreached_this.contains_key(&node)
                            && self.receives_own_class_member(node, &instance)
                        {
                            return Ok((TypedExprKind::This, instance));
                        }
                        let viewed = match self.unreached_this.get(&node).copied() {
                            Some(UnreachedThis::Viewed(viewed)) => Some(viewed),
                            // (A use that is `this` itself.)
                            Some(UnreachedThis::Checked { this, part, place }) => {
                                return self.lower_unreached_checked(node, this, part, place);
                            }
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
                        return self.narrow_held(node, instance.clone(), recorded, None, |_, _| {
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
                // The receiver of a static the class inherits from a
                // built-in's constructor (`host_statics`).
                if let Some(receiver) = self.host_static_receiver(node) {
                    return self.lower_host_constructor(node, receiver);
                }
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
    /// `value` (in parentheses, under `!` or `satisfies`, after commas) is
    /// narrowed to where it is a narrowed `this` of a class's member (`this
    /// instanceof B`: the checker's `this & B`, whose `B` part it is), at
    /// which a pattern reads it as a narrowed variable's (a `B`); in a
    /// branch no value reaches (I-378, I-433), the instance a pattern's
    /// names are read from (`note_unreached_this`: the class's, or a
    /// part's); `None` for any other value.
    pub(super) fn narrowed_this_part(&mut self, value: Node) -> Option<crate::prelude::TypeId> {
        let value = super::narrowed_this::this_through_commas(self.ast, value)?;
        // (Before `is_narrowed_this`, which reads the view: the class's
        // instance's is no narrowing of it.)
        if matches!(self.this_of_class(value), Some(Ok(_))) && self.unreached_parts(value).is_some()
        {
            return match self.unreached_this.get(&value).copied() {
                Some(UnreachedThis::Viewed(viewed)) => Some(viewed),
                Some(UnreachedThis::Refused(_) | UnreachedThis::Checked { .. }) | None => None,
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
    /// lowered `this` is; of an unreached `this` no view types, its use
    /// checked whole, noted at the use and its wrappers
    /// ([`UnreachedThis::Checked`], [`Self::unreached_use`]), else
    /// [`UnreachedThis::Refused`]. One walk of the member, each node once,
    /// an explicit stack.
    pub(super) fn note_unreached_this(&mut self, member: Node) {
        let ast = self.ast;
        let mut pending = vec![member];
        while let Some(node) = pending.pop() {
            if node.kind(ast) == SyntaxKind::ThisKeyword {
                // (The parts found once for the three readings below.)
                let found = if matches!(self.this_of_class(node), Some(Ok(_))) {
                    self.unreached_parts(node)
                } else {
                    None
                };
                // (The value of a comma that receives its class's own member
                // is the instance as it is, `(f(), this).c`.)
                let own_through_comma = found.as_ref().and_then(|found| {
                    self.comma_of_value(node)
                        .filter(|comma| self.receives_class_member_through(*comma))
                        .map(|_| UnreachedThis::Viewed(found.instance))
                });
                let viewed = own_through_comma
                    .or_else(|| {
                        found
                            .as_ref()
                            .and_then(|found| self.unreached_view(node, found))
                    })
                    .or_else(|| {
                        self.own_member_receiver_view(node)
                            .map(UnreachedThis::Viewed)
                    });
                if let Some(viewed) = viewed {
                    self.unreached_this.insert(node, viewed);
                    // (A `satisfies` around it is its operand, which the
                    // routes read the receiver's type of, I-450; so is a
                    // comma whose value it is, `(f(), this).t`.)
                    let mut inner = node;
                    let mut around = node.parent(ast);
                    loop {
                        let comma = around.kind(ast) == SyntaxKind::BinaryExpression
                            && around.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                            && around.right(ast) == inner;
                        if !comma
                            && !matches!(
                                around.kind(ast),
                                SyntaxKind::ParenthesizedExpression
                                    | SyntaxKind::SatisfiesExpression
                                    | SyntaxKind::NonNullExpression
                            )
                        {
                            break;
                        }
                        if around.kind(ast) != SyntaxKind::ParenthesizedExpression {
                            self.unreached_this.insert(around, viewed);
                        }
                        inner = around;
                        around = around.parent(ast);
                    }
                } else if let Some(found) = found {
                    if let Some((uses, checked)) = self.unreached_use(node, &found) {
                        // No candidate's view types its use: the use
                        // checked (I-449, I-471).
                        for used in uses {
                            self.unreached_this.insert(used, checked);
                        }
                    } else if !self.is_instance_of_operand(node)
                        && !self.receives_class_member(node)
                        && let Some(part) = self.unrelated_part(found.instance, &found.parts)
                    {
                        // (Refused where it is lowered, read so before;
                        // `instanceof`'s operand and the receiver of its
                        // class's own member no checked use takes are the
                        // instance as it is, `lower_this`.)
                        self.unreached_this
                            .insert(node, UnreachedThis::Refused(part.checker));
                    }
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
    /// it is. `None` for any other `this`, and where none is so (the use
    /// checked, [`Self::unreached_use`], or refused,
    /// [`Self::refuse_unreached`], but for `instanceof`'s operand).
    fn unreached_view(&mut self, node: Node, found: &UnreachedParts) -> Option<UnreachedThis> {
        let ast = self.ast;
        let UnreachedParts { instance, parts } = found;
        let instance = *instance;
        let instance = UnreachedPart {
            checker: instance,
            original: instance,
            at_constraints: false,
        };
        let candidates: Vec<UnreachedPart> = std::iter::once(instance)
            .chain(parts.iter().copied())
            .collect();
        // (A comma's value that is a member's receiver, `(f(), this).t`, is
        // that member's receiver: I-474.)
        let through_comma = self
            .comma_of_value(node)
            .filter(|comma| self.is_member_receiver(*comma));
        if self.is_member_receiver(node) || through_comma.is_some() {
            // (Its class's own member: the instance as it is, as
            // `lower_this` takes it, where the instance's member is the one
            // TypeScript reads: of the signature the call resolved to, or
            // at a type the access's holds; else the candidates', review
            // round 2.)
            let own = self.class_context.as_ref()?.instance.clone();
            let receiver = through_comma.unwrap_or(node);
            let access = self.out_of_parentheses_and_assertions(receiver).parent(ast);
            // (A pattern's or a loop head's target, its own member too, is
            // the target's view, `unreached_receiver_view`: the write's
            // type, I-475.)
            if self.receives_own_class_member(node, &own)
                && !is_pattern_target(ast, self.out_of_parentheses_and_assertions(access))
                && self.instance_reads_member(access, instance.checker)
            {
                return Some(UnreachedThis::Viewed(instance.checker));
            }
            return self.unreached_receiver_view(access, &candidates);
        }
        // A pattern's value: the first that has every name, each at
        // TypeScript's type of it (a part viewed at its constraints may read
        // a member at another, `T[]` at `string[]`, not TypeScript's
        // `any[]`; a name two candidates declare at two types is
        // TypeScript's intersection of them, `never`, which neither reads).
        if let Some(pattern) = self.pattern_of_value(node) {
            let names = self.pattern_names(pattern)?;
            let checked = self.checker.typed_facts().expression(node)?.ty;
            let mut typed = Vec::with_capacity(names.len());
            for name in &names {
                let ty = self.checker.get_type_of_property_of_type_exported(
                    checked,
                    &crate::sources::port_text(name),
                );
                if ty.is_nil() {
                    return None;
                }
                typed.push(ty);
            }
            let whole = candidates.iter().copied().find(|part| {
                names
                    .iter()
                    .zip(&typed)
                    .all(|(name, ty)| self.has_at_type(part.checker, name, *ty))
            });
            if let Some(part) = whole {
                return Some(UnreachedThis::Viewed(part.checker));
            }
            // No one has every name (`const { j, k } = this` of `this &
            // Other`, `j` the class's, I-448): the value is the instance,
            // each name read off the first candidate that has it, at
            // TypeScript's type of it (`patterns`'
            // `unreached_pattern_view`). A name the first candidate has at
            // another type (TypeScript's intersection of two, `never`; a
            // part's at its constraints) is the view of `this` checked at
            // TypeScript's type (`patterns`' `unreached_checked_read`,
            // I-471), where the tree has that type.
            for (name, ty) in names.iter().zip(&typed) {
                let first = candidates.iter().copied().find(|part| {
                    !self
                        .checker
                        .get_property_of_type_exported(
                            part.checker,
                            &crate::sources::port_text(name),
                        )
                        .is_nil()
                })?;
                if (first.at_constraints || !self.has_at_type(first.checker, name, *ty))
                    && !matches!(self.lower_type(*ty), Ok(Some(_)))
                {
                    return None;
                }
            }
            self.unreached_pattern_values.insert(node);
            return Some(UnreachedThis::Viewed(instance.checker));
        }
        // The operand of a `satisfies` is the value the `satisfies` is, of
        // its place (TypeScript types it as its operand; the lowering steps
        // through it, `expressions`' `transparent_operand`, I-448).
        let node = self.out_of_satisfies(node);
        // A value any object is (the right operand of `in`, the operand of
        // `typeof`, I-448): the instance as it is, the object `this` is.
        if self.tests_any_object(node) {
            return Some(UnreachedThis::Viewed(instance.checker));
        }
        // The operand of `as` or a type assertion: the first candidate the
        // asserted type takes, the instance first (`this as object`, `this
        // as C`, I-448). None (a cast TypeScript rejects, TS2352, or to the
        // intersection): the one part, below.
        if let Some(asserted) = self.this_asserted_type(node) {
            let fitting = candidates.iter().copied().find(|part| {
                !part.at_constraints
                    && self
                        .checker
                        .is_type_assignable_to_exported(part.checker, asserted)
            });
            if let Some(part) = fitting {
                return Some(UnreachedThis::Viewed(part.checker));
            }
        }
        // Any other value: the candidate its place takes (the checker's
        // contextual type). A class's instance (or of a class it extends)
        // takes that class's candidate: `takeC(this)` the instance,
        // `take(this)` of a `take(o: Other)` the part. Any other place (a
        // union, an object type, an interface, `object`) the first
        // candidate assignable to it, the instance first (`C | undefined`,
        // `{ c: number }`), else the intersection checked as it (below).
        // With no place, the one part (the base's, I-378). A part viewed at
        // its constraints is no instance a place takes, which TypeScript
        // gives `any` arguments.
        let contextual = self
            .checker
            .get_contextual_type_exported(node, crate::prelude::ContextFlags::NONE);
        if !contextual.is_nil() && !self.is_asserted_operand(node) {
            let place = self.instance_class_entry(contextual);
            let fitting = candidates.iter().copied().find(|part| {
                !part.at_constraints
                    && match place {
                        Some(place) => self
                            .instance_class_entry(part.checker)
                            .is_some_and(|entry| self.entry_extends(entry, place)),
                        None => self
                            .checker
                            .is_type_assignable_to_exported(part.checker, contextual),
                    }
            });
            // (Else a place only the intersection fits, or no candidate:
            // the use checked, `unreached_use`.)
            return fitting.map(|part| UnreachedThis::Viewed(part.checker));
        }
        match parts.as_slice() {
            [part] if !part.at_constraints => Some(UnreachedThis::Viewed(part.checker)),
            _ => None,
        }
    }

    /// The view of an unreached `this` that is the receiver of the access
    /// `access`, of the instance and the parts `candidates`
    /// ([`Self::unreached_view`]). Of a member by its name or a key of one
    /// name: the first candidate that has it at a type TypeScript's type of
    /// the access holds, or of the access's own symbol; where several parts
    /// declare it at types whose intersection, TypeScript's, neither holds
    /// (`a: number` and `a: string`, `never`; two methods, of two
    /// signatures, I-448), called, the part that declares the signature the
    /// call resolved to, and read, the first that has it where its type
    /// there is one the access's place takes ([`Self::place_takes`]), the
    /// access then of that type. Of a member by a key of several names, the
    /// first that has each, the access of the union of their types there
    /// where it is not TypeScript's and its place takes it. Every access so
    /// viewed whose record is of no one part reads the part's member
    /// ([`Lowerer::unreached_members`]). `None` where none is so.
    fn unreached_receiver_view(
        &mut self,
        access: Node,
        candidates: &[UnreachedPart],
    ) -> Option<UnreachedThis> {
        let ast = self.ast;
        let facts = self.expression_facts(access)?;
        // (TypeScript's type of the access before the flow walk, and
        // before a chain's `?.` narrows it.)
        let access_ty = facts.declared.unwrap_or(facts.ty);
        let names = self.accessed_names(access)?;
        let [name] = names.as_slice() else {
            return self.unreached_key_view(access, candidates, &names, access_ty);
        };
        // Called: the part whose member declares the signature the call
        // resolved to, whatever another part's type is (a method's
        // parameters are bivariant: `f(a: number)` is assignable to the
        // intersection of it and `f(a: number | string)`, whose call
        // `this.f("s")` resolved to the second).
        if let Some(declaration) = self.resolved_declaration(access) {
            let called = candidates
                .iter()
                .copied()
                .filter(|part| !part.at_constraints)
                .find_map(|part| {
                    let property = self.checker.get_property_of_type_exported(
                        part.checker,
                        &crate::sources::port_text(name),
                    );
                    (!property.is_nil()
                        && self
                            .checker
                            .sym(property)
                            .declarations
                            .contains(&declaration))
                    .then_some((part, property))
                });
            if let Some((part, property)) = called {
                if facts
                    .symbol
                    .is_some_and(|symbol| !self.same_declarations(symbol, property))
                {
                    let member = self.checker.get_type_of_symbol(property);
                    self.unreached_members.insert(
                        access,
                        ViewedMember {
                            symbol: Some(property),
                            ty: Some(member),
                        },
                    );
                }
                return Some(UnreachedThis::Viewed(part.checker));
            }
        }
        // A target of a destructuring assignment or of a loop's head,
        // which its write route lowers part by part (I-475): the first
        // candidate that declares the member writable at a type
        // TypeScript's type of the access is assignable to (every value
        // written is one of TypeScript's type, so a value of the part's).
        // Of a part at its constraints, where TypeScript types the access
        // `any`, at the member's type there, which the write route holds
        // the value written to (`assignment_patterns`, `loops`).
        if is_pattern_target(ast, self.out_of_parentheses_and_assertions(access)) {
            // (TypeScript's `any`, of a generic part's `any` arguments,
            // takes any value: the member's own type is the write's, which
            // each value is held to, as at the constraints.)
            // (Of a generic part's: an `any` of the pin's error is the
            // access's own, refused as its type, which that error covers.)
            let any_access = self
                .checker
                .ty(access_ty)
                .flags
                .intersects(crate::prelude::TypeFlags::ANY)
                && candidates.iter().any(|part| part.at_constraints);
            // (A part at its type's own arguments before one at its
            // constraints, whose type is no TypeScript's.)
            let mut ordered = candidates
                .iter()
                .filter(|part| !part.at_constraints)
                .chain(candidates.iter().filter(|part| part.at_constraints))
                .copied();
            let (part, property, member) = ordered.find_map(|part| {
                let written = if part.at_constraints || any_access {
                    None
                } else {
                    Some(access_ty)
                };
                let (property, member) = self.writable_member(part.checker, name, written)?;
                Some((part, property, member))
            })?;
            let retype = (part.at_constraints || any_access) && member != access_ty;
            if retype
                || facts
                    .symbol
                    .is_some_and(|symbol| !self.same_declarations(symbol, property))
            {
                self.unreached_members.insert(
                    access,
                    ViewedMember {
                        symbol: Some(property),
                        ty: retype.then_some(member),
                    },
                );
            }
            return Some(UnreachedThis::Viewed(part.checker));
        }
        let found = candidates.iter().find_map(|part| {
            let property = self
                .checker
                .get_property_of_type_exported(part.checker, &crate::sources::port_text(name));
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
            .then_some((*part, property, member))
        });
        if let Some((part, property, member)) = found {
            // (Of a part viewed at its constraints, a member whose type
            // there is not TypeScript's (`T[]` at `string[]`, TypeScript's
            // `any[]`): an access whose value only a member's read takes,
            // `this.k.length`, is of the member's type there; any other has
            // a place the tree has no value of, a write's too: refused
            // where it is lowered, I-449.)
            // (Where TypeScript types the member's read `any` too,
            // `this.a.length` of an `a: T`, the use is checked,
            // `unreached_use`.)
            if part.at_constraints && member != access_ty {
                if !self.is_receiver_of_member(access) || !self.member_read_lowers(access) {
                    return None;
                }
                self.retyped.insert(access, member);
            }
            // (A member several parts declare at one type, `x: number` of
            // one and `x: number | string` of another: the part's.)
            if facts
                .symbol
                .is_some_and(|symbol| !self.same_declarations(symbol, property))
            {
                self.unreached_members.insert(
                    access,
                    ViewedMember {
                        symbol: Some(property),
                        ty: None,
                    },
                );
            }
            return Some(UnreachedThis::Viewed(part.checker));
        }
        // Several parts declare it at types whose intersection neither
        // holds, read (a call took the part of its signature, above): the
        // first that has it at a type its place takes.
        let (part, property, member) = candidates
            .iter()
            .copied()
            .filter(|part| !part.at_constraints)
            .find_map(|part| {
                let property = self
                    .checker
                    .get_property_of_type_exported(part.checker, &crate::sources::port_text(name));
                if property.is_nil() {
                    return None;
                }
                let member = self.checker.get_type_of_symbol(property);
                self.place_takes(access, member)
                    .then_some((part, property, member))
            })?;
        self.unreached_members.insert(
            access,
            ViewedMember {
                symbol: Some(property),
                ty: Some(member),
            },
        );
        Some(UnreachedThis::Viewed(part.checker))
    }

    /// Whether `target` (in parentheses) is a member of an unreached `this`
    /// retyped at a generic part's constraints
    /// ([`Self::check_unreached_write`]).
    pub(super) fn is_unreached_retyped(&self, target: Node) -> bool {
        let target = written_access(self.ast, target);
        self.unreached_members
            .get(&target)
            .is_some_and(|member| member.ty.is_some())
    }

    /// Refuses the write of a value of the checker's type `written` to
    /// `target` (in parentheses), a pattern's or a loop head's target that
    /// [`Self::unreached_receiver_view`] views as a generic part's member
    /// at the type parameters' constraints (TypeScript's `any` of the
    /// part's `any` arguments, I-475), where the value is no value of the
    /// member's type there, which the tree writes it at: TypeScript's
    /// `any` is row `any-ban`'s (I-287, PRF-015). Any other write is left
    /// to its route.
    pub(super) fn check_unreached_write(
        &mut self,
        target: Node,
        written: crate::prelude::TypeId,
    ) -> Step<()> {
        let target = written_access(self.ast, target);
        // (Only a pattern's or a loop head's target is retyped, which its
        // callers write.)
        let Some(ViewedMember {
            ty: Some(member), ..
        }) = self.unreached_members.get(&target).copied()
        else {
            return Ok(());
        };
        if self.checker.is_type_assignable_to_exported(written, member) {
            return Ok(());
        }
        let text = self.source_text(target);
        let construct = format!(
            "the member `{text}` of `this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments, written a value its type at the type parameters' constraints does not take"
        );
        Err(self.refuse(target, &construct))
    }

    /// Whether the access `access` of an unreached `this` reads the
    /// instance's member as TypeScript does, the instance's checker type
    /// being `instance`: called, where the signature the call resolved to is
    /// its declaration's; read, where its type is one TypeScript's type of
    /// the access holds (not of a member a part declares at another type
    /// too, `never`).
    fn instance_reads_member(&mut self, access: Node, instance: crate::prelude::TypeId) -> bool {
        let Some(name) = self.accessed_name(access) else {
            return false;
        };
        let property = self
            .checker
            .get_property_of_type_exported(instance, &crate::sources::port_text(&name));
        if property.is_nil() {
            return false;
        }
        if let Some(declaration) = self.resolved_declaration(access) {
            return self
                .checker
                .sym(property)
                .declarations
                .contains(&declaration);
        }
        let Some(facts) = self.expression_facts(access) else {
            return false;
        };
        let access_ty = facts.declared.unwrap_or(facts.ty);
        let member = self.checker.get_type_of_symbol(property);
        self.checker
            .is_type_assignable_to_exported(member, access_ty)
    }

    /// [`Self::unreached_receiver_view`] of the access `access` by a key of
    /// the several names `names`, of TypeScript's type `access_ty`.
    fn unreached_key_view(
        &mut self,
        access: Node,
        candidates: &[UnreachedPart],
        names: &[String],
        access_ty: crate::prelude::TypeId,
    ) -> Option<UnreachedThis> {
        // A pattern's or a loop head's target (I-475): the first candidate
        // that declares each name writable at a type TypeScript's type of
        // the access is assignable to, written by the key on its view.
        let ast = self.ast;
        if is_pattern_target(ast, self.out_of_parentheses_and_assertions(access)) {
            let part = candidates
                .iter()
                .copied()
                .filter(|part| !part.at_constraints)
                .find(|part| {
                    names.iter().all(|name| {
                        self.writable_member(part.checker, name, Some(access_ty))
                            .is_some()
                    })
                })?;
            return Some(UnreachedThis::Viewed(part.checker));
        }
        let (part, members) = candidates
            .iter()
            .copied()
            .filter(|part| !part.at_constraints)
            .find_map(|part| {
                let mut members = Vec::with_capacity(names.len());
                for name in names {
                    let property = self.checker.get_property_of_type_exported(
                        part.checker,
                        &crate::sources::port_text(name),
                    );
                    if property.is_nil() {
                        return None;
                    }
                    members.push(self.checker.get_type_of_symbol(property));
                }
                Some((part, members))
            })?;
        let read = self.checker.get_union_type(&members);
        if read != access_ty {
            if !self.place_takes(access, read) {
                return None;
            }
            self.unreached_members.insert(
                access,
                ViewedMember {
                    symbol: None,
                    ty: Some(read),
                },
            );
        }
        Some(UnreachedThis::Viewed(part.checker))
    }

    /// The declaration of the signature the call whose callee is the access
    /// `access` (in parentheses or under `!`) resolved to; `None` where it
    /// is no callee.
    fn resolved_declaration(&self, access: Node) -> Option<Node> {
        let ast = self.ast;
        let mut callee = access;
        while matches!(
            callee.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            callee = callee.parent(ast);
        }
        let call = callee.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression || call.expression(ast) != callee {
            return None;
        }
        let signature = self.checker.typed_facts().expression(call)?.signature?;
        let declaration = self.checker.sig(signature).declaration;
        (!declaration.is_nil()).then_some(declaration)
    }

    /// Whether the place of the value `node` (the checker's type of what
    /// it flows into: a declared variable's, a parameter's, a function's
    /// result's, `generic_conversions`' `slot_type`) takes a value of the
    /// checker's type `ty`. A statement's value, a template's substitution
    /// and the operand of `typeof`, `void` or `!` take any; any other
    /// operand none (TypeScript relates it to the other operand at its own
    /// type, `never`: `this.a < 3` of a `string` part would be its TS2365,
    /// review round 2), nor a callee or a receiver, whose member or
    /// signature TypeScript resolved at its own type (I-471).
    fn place_takes(&mut self, node: Node, ty: crate::prelude::TypeId) -> bool {
        let ast = self.ast;
        let mut outer = node;
        while matches!(
            outer.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            outer = outer.parent(ast);
        }
        let parent = outer.parent(ast);
        let read_through = matches!(
            parent.kind(ast),
            SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::TaggedTemplateExpression
        ) && (parent.kind(ast) == SyntaxKind::TaggedTemplateExpression
            || parent.expression(ast) == outer);
        if read_through {
            return false;
        }
        let Some(slot) = crate::generic_conversions::slot_type(self.checker, ast, node) else {
            // (A statement's value is read by nothing; a template's
            // substitution, `typeof`'s, `void`'s and `!`'s operand take a
            // value of any type.)
            return match parent.kind(ast) {
                SyntaxKind::ExpressionStatement
                | SyntaxKind::TemplateSpan
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::VoidExpression => true,
                SyntaxKind::PrefixUnaryExpression => {
                    parent.operator(ast) == SyntaxKind::ExclamationToken
                }
                _ => false,
            };
        };
        self.checker.is_type_assignable_to_exported(ty, slot)
    }

    /// The use `node` of the unreached `this` `this` that
    /// [`UnreachedThis::Checked`] views as the part `part` and casts to its
    /// type `place`: `Cast { Narrowed(this as part), place, check }`, the
    /// view a level below the cast, which the validator holds to a view of
    /// `this` as a class no instance of its class is
    /// (`Externals::unreached_casts`); the check the place's type where the
    /// back end tests it (as a written cast's, `casts`' `untested_part`),
    /// none of a type with a part it does not test (a class's, a function's,
    /// an erased form's, row `cast-targets`). A statement's value (`place`
    /// none) is the view itself. The left operand of each comma whose value
    /// holds `this` on the way to the use runs before it, as JavaScript runs
    /// it (`(f(), this).t`, I-474): `EffectThen` of each, outermost first,
    /// a level each.
    pub(super) fn lower_unreached_checked(
        &mut self,
        node: Node,
        this: Node,
        part: crate::prelude::TypeId,
        place: Option<crate::prelude::TypeId>,
    ) -> Step<(TypedExprKind, Type)> {
        let commas = commas_before(self.ast, this, node);
        self.lower_checked_after(&commas, node, this, (part, place))
    }

    /// [`Self::lower_unreached_checked`] after the left operands of
    /// `commas`, outermost first, each a level below the last (a recursion
    /// [`Self::enter`] bounds).
    fn lower_checked_after(
        &mut self,
        commas: &[Node],
        node: Node,
        this: Node,
        (part, place): (crate::prelude::TypeId, Option<crate::prelude::TypeId>),
    ) -> Step<(TypedExprKind, Type)> {
        let Some((comma, inner)) = commas.split_first() else {
            return self.lower_checked_view(node, this, part, place);
        };
        let comma = *comma;
        let span = self.span(comma.right(self.ast))?;
        self.enter(comma)?;
        let built = self.lower_checked_effect(comma, inner, node, this, (part, place), span);
        self.leave();
        built
    }

    /// The `EffectThen` of the comma `comma`'s left operand and the checked
    /// use after `inner`'s, at the current level.
    fn lower_checked_effect(
        &mut self,
        comma: Node,
        inner: &[Node],
        node: Node,
        this: Node,
        use_of: (crate::prelude::TypeId, Option<crate::prelude::TypeId>),
        span: submilli_front_end::Span,
    ) -> Step<(TypedExprKind, Type)> {
        let effect = super::statements::sibling(self.lower_expression(comma.left(self.ast)))?;
        let (kind, ty) = self.lower_checked_after(inner, node, this, use_of)?;
        // (A left operand refused: the use lowered for its own diagnostics,
        // nothing pushed of it.)
        let Some((effect, _)) = effect else {
            return Err(Stop::Refused);
        };
        let result = self.push_expr(kind, span, ty.clone())?;
        Ok((TypedExprKind::EffectThen { effect, result }, ty))
    }

    /// [`Self::lower_unreached_checked`] past the commas: the cast of the
    /// view, or the view itself.
    fn lower_checked_view(
        &mut self,
        node: Node,
        this: Node,
        part: crate::prelude::TypeId,
        place: Option<crate::prelude::TypeId>,
    ) -> Step<(TypedExprKind, Type)> {
        // (A defence: a use is noted of an instance's member's `this`.)
        let Some(Ok(instance)) = self.this_of_class(this) else {
            return Err(self.refuse_unreached(this));
        };
        // (The class's instance under an alias's labels, `type Q =
        // Set<number>`: the view is the instance itself, as the validator's
        // `views_unreached_this` reads it.)
        let viewed = match self.lower_type_at(part, this)? {
            labelled if matches!(labelled.peel(), Type::ClassRef { .. }) => labelled.peel().clone(),
            other => other,
        };
        let path = submilli_front_end::narrowing::ReferencePath::root(
            submilli_front_end::narrowing::BindingId::This,
        );
        let Some(place) = place else {
            self.enter(this)?;
            let wrapped = self.wrap_narrowed(this, TypedExprKind::This, instance, viewed, path);
            self.leave();
            return wrapped;
        };
        // (A defence: the use's type is one the tree has, `unreached_use`.)
        let place = match self.lower_type(place) {
            Ok(Some(place)) => place,
            Ok(None) => return Err(self.refuse_unreached(this)),
            Err(exceeded) => {
                let span = self.span(node)?;
                return Err(Stop::Failed(exceeded.into_failure(Some(span))));
            }
        };
        let check = self
            .untested_part(&place)
            .is_none()
            .then(|| Box::new(place.clone()));
        let span = self.span(this)?;
        self.enter(node)?;
        let wrapped = self.enter(this).and_then(|()| {
            let wrapped = self.wrap_narrowed(this, TypedExprKind::This, instance, viewed, path);
            self.leave();
            wrapped
        });
        let cast = wrapped.and_then(|(kind, ty)| {
            let value = self.push_expr(kind, span, ty)?;
            self.externals.unreached_casts.insert(value);
            Ok(TypedExprKind::Cast {
                value,
                target_ty: place.clone(),
                check,
            })
        });
        self.leave();
        let cast = cast?;
        Ok((cast, place))
    }

    /// The use of the `this` `node` in a branch no value reaches that no
    /// candidate's view types ([`Self::unreached_view`] gives none): the
    /// expression it is read first by, each wrapper around it, and its
    /// [`UnreachedThis::Checked`]. From `this` up: a member's receiver and
    /// a callee are read through to the access or the call (their value is
    /// no place's: the receiver of a member two parts declare at two types,
    /// a generic part's method called, `this.k.indexOf(5)`); a write's
    /// target to the write (`this.a = 5`, `this.k.length = 0`, `++`, `--`,
    /// `delete`, a logical assignment); then, of a value, a statement's
    /// (the view itself), or the type of its place (`generic_conversions`'
    /// `slot_type`; of a literal's part whose slot the tree has no type of,
    /// none), or TypeScript's type of it (TypeScript's `this & Other & …`
    /// too, I-473, I-476), where the tree has the type, or `unknown` where
    /// its place takes any value (a condition, a template's substitution);
    /// else, where it is the operand its parent reads first (a binary
    /// operator's left, a unary operator's, a condition's), the parent's. A
    /// comma's value is of the comma's place, the comma kept, its left
    /// operand run first (I-474). The use is read off the first part of a
    /// class its class neither is nor extends nor is extended by (`this
    /// instanceof Other` gives one). `None` where none is so (a value of no
    /// place whose type holds `any`; a comma read through or read first; a
    /// target of a destructuring assignment or of a loop's head that
    /// [`Self::unreached_view`] views as no part: refused,
    /// [`Self::refuse_unreached`]). The walk goes up the ancestors once.
    fn unreached_use(
        &mut self,
        node: Node,
        found: &UnreachedParts,
    ) -> Option<(Vec<Node>, UnreachedThis)> {
        let ast = self.ast;
        let part = self.unrelated_part(found.instance, &found.parts)?;
        let mut used = node;
        loop {
            let outer = wrapped(ast, used);
            let parent = outer.parent(ast);
            if is_read_through(ast, outer) {
                used = parent;
                continue;
            }
            // (A target of a destructuring assignment or of a loop's head,
            // which its write route lowers part by part, and which
            // `unreached_view` viewed as no part: refused, I-475.)
            if crate::ast::is_assignment_target(ast, outer) {
                return None;
            }
            let checked = |place| UnreachedThis::Checked {
                this: node,
                part: part.checker,
                place,
            };
            if parent.kind(ast) == SyntaxKind::ExpressionStatement {
                return Some((wrapped_nodes(ast, used, outer), checked(None)));
            }
            // (A spread's operand is no value of its literal's place.)
            let spread = matches!(
                parent.kind(ast),
                SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment
            );
            let slot = if spread {
                None
            } else {
                crate::generic_conversions::slot_type(self.checker, ast, outer)
            };
            let own_type = self.expression_facts(outer).map(|facts| facts.ty);
            // (A place whose type the tree has none of, an array pattern's
            // implied `{ k: any }`, takes no value of it: refused.)
            // (An operand read first whose slot is its operator's own type,
            // `this.a && flag` of `any`, goes up to the operator, below.)
            let slot_lowers = slot.map(|slot| matches!(self.lower_type(slot), Ok(Some(_))));
            // (`this` as a literal's element or property, whose slot is only
            // its contextual type, an array pattern's implied `{ k: any }`:
            // at its own type, of which TypeScript types the literal, I-473.
            // An operator's use, `[this instanceof Y]`, keeps its own.)
            let literal_part = used == node
                && matches!(
                    parent.kind(ast),
                    SyntaxKind::ArrayLiteralExpression | SyntaxKind::PropertyAssignment
                );
            let (slot, slot_lowers) = if slot_lowers == Some(false) && literal_part {
                (None, None)
            } else {
                (slot, slot_lowers)
            };
            if slot_lowers == Some(false)
                && !takes_any_value(ast, parent, outer)
                && !is_read_first(ast, parent, outer)
            {
                return None;
            }
            for ty in [slot, own_type].into_iter().flatten() {
                // (A value of TypeScript's `this & Other & …` too, which the
                // tree types as the intersection of the class's instance and
                // the parts, whose members a pattern reads through the part
                // that declares each, `dispatch`, I-476.)
                // (Not of one TypeScript reduces to `never` at its accesses,
                // two parts' literal discriminants or a private member beside
                // a public one, which no part's view reads by a key: refused,
                // as at the base, I-522.)
                let fits = !self.is_never_reduced_class_this(ty)
                    && matches!(self.lower_type(ty), Ok(Some(_)));
                // (An operand its parent reads first whose parent's own
                // type the tree has none of, `this.get() ?? 0` of `any`:
                // the parent's use.)
                if fits && !(is_read_first(ast, parent, outer) && !self.own_type_lowers(parent)) {
                    return Some((wrapped_nodes(ast, used, outer), checked(Some(ty))));
                }
            }
            // A place that takes a value of any type (a condition, a
            // template's substitution, the operand of `typeof`, `void` or
            // `!`, a `switch`'s value): `unknown`.
            if takes_any_value(ast, parent, outer) {
                let unknown = self.checker.get_unknown_type();
                return Some((wrapped_nodes(ast, used, outer), checked(Some(unknown))));
            }
            if !is_read_first(ast, parent, outer) {
                return None;
            }
            used = parent;
        }
    }

    /// The member of the intersection `ty` that holds a class's `this` type
    /// (TypeScript's type of a narrowed `this` held, `this & Other &
    /// Third`) that declares `name`, first in the checker's order: the
    /// class's `this` (the class's instance in the tree) for its own
    /// member, else a part; one that declares it as a property (a field or
    /// an accessor) at a type TypeScript's type of the read holds (`k:
    /// number` before an optional `k?: number`), which the read is typed
    /// by, before one that declares it as a method, which is no field to
    /// read by name ([`ClassThisPart`]); where no part declares it at such
    /// a type (`a: number` beside `a: string`, TypeScript's `never`), the
    /// first that declares it as a property, as a held `this & Other`'s
    /// one part is read (I-522). `dispatch` reads a held value's member
    /// through its view as that part, which the tree's intersection holds
    /// (I-476). `None` for any other type
    /// ([`Self::holds_unreached_class_this`]).
    pub(super) fn class_this_part(
        &mut self,
        ty: crate::prelude::TypeId,
        name: &str,
        write: bool,
    ) -> Option<ClassThisPart> {
        if !self.holds_unreached_class_this(ty) {
            return None;
        }
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return None;
        };
        let members = intersection.union_or_intersection.types.to_vec();
        // (TypeScript's type of the read, the intersection of the parts'.)
        let read = self
            .checker
            .get_type_of_property_of_type_exported(ty, &crate::sources::port_text(name));
        let mut method = None;
        let mut first = None;
        for member in members {
            let apparent = self.checker.get_apparent_type_exported(member);
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(name));
            if property.is_nil() {
                continue;
            }
            if self
                .checker
                .sym(property)
                .flags
                .intersects(crate::prelude::SymbolFlags::METHOD)
            {
                method = method.or(Some(ClassThisPart::Method(member)));
                continue;
            }
            // (A write: a part that declares it writable at a type
            // TypeScript's takes, `writable_member`.)
            if write {
                if !read.is_nil() && self.writable_member(apparent, name, Some(read)).is_some() {
                    return Some(ClassThisPart::Property(member));
                }
                continue;
            }
            let own = self
                .checker
                .get_type_of_property_of_type_exported(apparent, &crate::sources::port_text(name));
            if !read.is_nil()
                && (own == read || self.checker.is_type_assignable_to_exported(own, read))
            {
                return Some(ClassThisPart::Property(member));
            }
            first = first.or(Some(ClassThisPart::Property(member)));
        }
        first.or(method)
    }

    /// The property `name` of the checker's type `part` and its write type
    /// (a setter's) where `part` declares it writable (not readonly) at a
    /// type the checker's type `written` is assignable to; any writable one
    /// where `written` is `None` (TypeScript's `any`, a part at its
    /// constraints): the one criterion of a write through a part (I-475,
    /// I-476).
    fn writable_member(
        &mut self,
        part: crate::prelude::TypeId,
        name: &str,
        written: Option<crate::prelude::TypeId>,
    ) -> Option<(crate::prelude::SymbolId, crate::prelude::TypeId)> {
        let property = self
            .checker
            .get_property_of_type_exported(part, &crate::sources::port_text(name));
        if property.is_nil() || self.checker.is_readonly_symbol_exported(property) {
            return None;
        }
        let member = self.checker.get_write_type_of_symbol(property);
        written
            .is_none_or(|written| self.checker.is_type_assignable_to_exported(written, member))
            .then_some((property, member))
    }

    /// Whether the checker's type `ty` is TypeScript's type of a `this`
    /// narrowed in a branch no value reaches held
    /// ([`Self::holds_unreached_class_this`]) that the checker reduces to
    /// `never` (`getReducedType`: two parts' literal discriminants, a
    /// private member beside a public one).
    fn is_never_reduced_class_this(&mut self, ty: crate::prelude::TypeId) -> bool {
        if !self.holds_unreached_class_this(ty) {
            return false;
        }
        let reduced = self.checker.get_reduced_type_exported(ty);
        self.checker
            .ty(reduced)
            .flags
            .intersects(crate::prelude::TypeFlags::NEVER)
    }

    /// Whether the checker's type `ty` is an intersection that holds a
    /// class's `this` type (`this & D` of a narrowed `this` held, `this &
    /// J`, `this & Other`), whose members the tree reads off the class's
    /// instance or its parts.
    pub(super) fn holds_class_this_type(&self, ty: crate::prelude::TypeId) -> bool {
        match &self.checker.ty(ty).data {
            crate::prelude::TypeData::Intersection(intersection) => intersection
                .union_or_intersection
                .types
                .iter()
                .any(|member| self.class_this_types.contains_key(member)),
            _ => false,
        }
    }

    /// Whether the checker's type `ty` is a held `this` narrowed to one
    /// class it may be an instance of (`this & D` of a subclass's
    /// `instanceof`, beside another part: an `in` test's, an interface's,
    /// `this & D & J`): an intersection that holds a class's `this` type and
    /// the instance of one class, and is no unreached `this`'s
    /// ([`Self::holds_unreached_class_this`], read through its parts). Its
    /// member read through the base constraint of its `this`, which the
    /// tree holds no type parameter for, is refused
    /// ([`Self::refuse_held_class_this`]).
    pub(super) fn holds_one_class_this(&mut self, ty: crate::prelude::TypeId) -> bool {
        if !self.holds_class_this_type(ty) || self.holds_unreached_class_this(ty) {
            return false;
        }
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return false;
        };
        let members = intersection.union_or_intersection.types.to_vec();
        let mut classes = 0usize;
        for member in members {
            if self.class_this_types.contains_key(&member) {
                continue;
            }
            let symbol = self.checker.ty(member).symbol;
            if !symbol.is_nil()
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::CLASS)
            {
                classes = classes.saturating_add(1);
            }
        }
        classes == 1
    }

    /// The STC0025 error at `node`, a member read off a held value of the
    /// checker's type `held` ([`Self::holds_one_class_this`]), through the
    /// base constraint of its `this`, which the tree holds as the class's
    /// instance (I-476's, the base's; owner INT-102).
    pub(super) fn refuse_held_class_this(
        &mut self,
        node: Node,
        held: crate::prelude::TypeId,
    ) -> Stop {
        let text = self.type_text(held);
        let construct = format!("a member of a narrowed `this` held at the type `{text}`");
        let note = "TypeScript types a narrowed `this` held in a local, an element or a call's result as the intersection of the class's `this` and the classes and parts it is narrowed to; the lowering reads its members through the class it is narrowed to only where no other part is beside it (I-523, owner INT-102); read the member off `this` itself".to_string();
        self.refuse_with_note(node, &construct, note)
    }

    /// Whether the checker's type `ty` is an intersection with a class's
    /// `this` type (a `this` that a guard narrowed).
    pub(super) fn holds_class_this(&self, ty: crate::prelude::TypeId) -> bool {
        matches!(
            &self.checker.ty(ty).data,
            crate::prelude::TypeData::Intersection(intersection)
                if intersection
                    .union_or_intersection
                    .types
                    .iter()
                    .any(|member| self.class_this_types.contains_key(member))
        )
    }

    /// Whether the checker's type `ty` is TypeScript's type of a `this`
    /// narrowed in a branch no value reaches, held
    /// ([`ThisNarrowing::Unreached`]): an intersection that holds a class's
    /// `this` type and the instance of a class that class neither is nor
    /// extends nor is extended by (`this & Other`, `this & Other & Third`,
    /// `this & Other & Record<"z", unknown>`); not a value of `this & J` of
    /// an interface `J` (a generic call's result, a guard that tells the
    /// truth), which an instance of the class may be.
    pub(super) fn holds_unreached_class_this(&mut self, ty: crate::prelude::TypeId) -> bool {
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return false;
        };
        let members = intersection.union_or_intersection.types.to_vec();
        let Some(own) = members
            .iter()
            .find_map(|member| self.class_this_types.get(member).copied())
            .and_then(|declared| self.instance_class_entry(declared))
        else {
            return false;
        };
        members.into_iter().any(|member| {
            self.instance_class_entry(member).is_some_and(|entry| {
                matches!(entry.kind, TypeKind::Class { .. })
                    && !self.entry_extends(entry, own)
                    && !self.entry_extends(own, entry)
            })
        })
    }

    /// Whether TypeScript's type of the expression `node` is one the tree
    /// has.
    fn own_type_lowers(&mut self, node: Node) -> bool {
        self.expression_facts(node)
            .is_some_and(|facts| matches!(self.lower_type(facts.ty), Ok(Some(_))))
    }

    /// The outermost comma whose value is the `this` `node` (in
    /// parentheses or under `satisfies`, a right operand of commas); `None`
    /// where it is no comma's value.
    fn comma_of_value(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut inner = node;
        let mut comma = None;
        loop {
            let parent = inner.parent(ast);
            let is_comma = parent.kind(ast) == SyntaxKind::BinaryExpression
                && parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && parent.right(ast) == inner;
            if is_comma {
                comma = Some(parent);
            } else if !matches!(
                parent.kind(ast),
                SyntaxKind::ParenthesizedExpression
                    | SyntaxKind::SatisfiesExpression
                    | SyntaxKind::NonNullExpression
            ) {
                return comma;
            }
            inner = parent;
        }
    }

    /// Whether the expression `node` (a comma whose value is a `this`) is
    /// the receiver of a member the class declares or inherits
    /// ([`Self::reads_own_class_member`] of the class's instance).
    fn receives_class_member_through(&mut self, node: Node) -> bool {
        let Some(own) = self
            .class_context
            .as_ref()
            .map(|context| context.instance.clone())
        else {
            return false;
        };
        self.reads_own_class_member(node, &own)
    }

    /// Whether the `this` `node` of an instance's member is the receiver of
    /// a member its class declares or inherits
    /// ([`Self::receives_own_class_member`] of the class's instance).
    fn receives_class_member(&mut self, node: Node) -> bool {
        let Some(own) = self
            .class_context
            .as_ref()
            .map(|context| context.instance.clone())
        else {
            return false;
        };
        self.receives_own_class_member(node, &own)
    }

    /// The expression the `this` `node` is read through: out of its
    /// wrappers (parentheses, `!`, assertions), up through the accesses
    /// and calls it is the receiver or the callee of and the writes it is
    /// the target of, as [`Self::unreached_use`] goes up first.
    fn use_top(&self, node: Node) -> Node {
        let ast = self.ast;
        let mut used = node;
        loop {
            let outer = wrapped(ast, used);
            if !is_read_through(ast, outer) {
                return outer;
            }
            used = outer.parent(ast);
        }
    }

    /// The first of the parts `parts` of a `this` in a branch no value
    /// reaches that is an instance of a class the class of `instance` (the
    /// checker's declared type of it) neither is nor extends nor is
    /// extended by, which no instance of the class is
    /// ([`UnreachedThis::Checked`]).
    fn unrelated_part(
        &mut self,
        instance: crate::prelude::TypeId,
        parts: &[UnreachedPart],
    ) -> Option<UnreachedPart> {
        let own = self.instance_class_entry(instance)?;
        parts.iter().copied().find(|part| {
            self.instance_class_entry(part.checker)
                .is_some_and(|entry| {
                    !self.entry_extends(entry, own) && !self.entry_extends(own, entry)
                })
        })
    }

    /// Whether the checker's type `part` has the property `name` at a type
    /// identical to the checker's type `ty` (TypeScript's identity
    /// relation: a member's type instantiated by the part's `this`,
    /// `o = { q: 1 }` read through `this & Other`, is another type of the
    /// same structure).
    pub(super) fn has_at_type(
        &mut self,
        part: crate::prelude::TypeId,
        name: &str,
        ty: crate::prelude::TypeId,
    ) -> bool {
        if self
            .checker
            .get_property_of_type_exported(part, &crate::sources::port_text(name))
            .is_nil()
        {
            return false;
        }
        let own = self
            .checker
            .get_type_of_property_of_type_exported(part, &crate::sources::port_text(name));
        own == ty || self.checker.is_type_identical_to(own, ty)
    }

    /// The candidates each name of the pattern whose value is the `this`
    /// `value` (in parentheses, under `!` or `satisfies`, after commas,
    /// `narrowed_this`' `this_through_commas`) is read off, where no one has
    /// every name ([`Self::unreached_view`], I-448): the class's instance,
    /// then the parts, in the checker's order, each the checker's type its
    /// read is viewed as (`patterns`' `unreached_pattern_view`); and
    /// TypeScript's type of the value, of which a nested pattern's element
    /// is typed. `None` for any other value.
    pub(super) fn unreached_pattern_candidates(
        &mut self,
        value: Node,
    ) -> Option<super::patterns::UnreachedHeld> {
        let value = super::narrowed_this::this_through_commas(self.ast, value)?;
        if !self.unreached_pattern_values.contains(&value) {
            return None;
        }
        let checked = self.checker.typed_facts().expression(value)?.ty;
        let UnreachedParts { instance, parts } = self.unreached_parts(value)?;
        let off = self.unrelated_part(instance, &parts)?;
        Some(super::patterns::UnreachedHeld {
            candidates: std::iter::once(instance)
                .chain(parts.iter().map(|part| part.checker))
                .collect(),
            checked,
            checked_off: super::patterns::CheckedOff {
                this: value,
                part: off.checker,
            },
        })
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

    /// The names the member access `access` may read: its name, or its
    /// key's ([`Self::accessed_name`]), or of a key of several names
    /// (`keyed`'s `key_names`, of no element's: `k: "a" | "t"`, I-448).
    fn accessed_names(&mut self, access: Node) -> Option<Vec<String>> {
        if let Some(name) = self.accessed_name(access) {
            return Some(vec![name]);
        }
        let ast = self.ast;
        if access.kind(ast) != SyntaxKind::ElementAccessExpression {
            return None;
        }
        let names = self.key_names(access.argument_expression(ast))?;
        names
            .elements
            .is_empty()
            .then(|| names.members.into_iter().map(|(name, _)| name).collect())
    }

    /// The name the member access `access` reads: its name, or its key's
    /// (a literal's, or the name of one literal type, `member_key`).
    pub(super) fn accessed_name(&mut self, access: Node) -> Option<String> {
        let ast = self.ast;
        match access.kind(ast) {
            SyntaxKind::PropertyAccessExpression
                if access.name(ast).kind(ast) == SyntaxKind::Identifier =>
            {
                Some(crate::sources::literal_text(access.name(ast).text(ast)))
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
    /// no one class's instance is viewed as ([`Self::unreached_view`]) and
    /// whose use is checked at no type the tree has
    /// ([`Self::unreached_use`]): a member's receiver, a pattern's value,
    /// or a value, of a use TypeScript types `any` (a generic part's, row
    /// `any-ban`'s, PRF-015, I-287), of a value of TypeScript's `this &
    /// Other & …` the checker reduces to `never` (D-597), or of a target
    /// of a pattern or a loop head no candidate declares writable at
    /// TypeScript's type (I-475, I-522); covered by an error at the use,
    /// at its operator or in its pattern.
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
                                .get_property_of_type_exported(
                                    part.checker,
                                    &crate::sources::port_text(&name),
                                )
                                .is_nil()
                    })
                })
            });
            if generic {
                let construct = format!(
                    "the member `{text}` of `this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments, read where its use is of a type the tree has none of"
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
            // (A pattern's or a loop head's target that no class of the
            // candidates declares writable, a part of no class's member:
            // with its owner, I-522.)
            if is_pattern_target(ast, self.out_of_parentheses_and_assertions(access)) {
                let note = "TypeScript writes the member of a narrowed `this` through the intersection of its class and the parts it is narrowed to; the lowering writes it through a class that declares it writable at TypeScript's type, which none here does (a branch no value reaches; I-522, owner INT-102); write the member with `=` instead".to_string();
                return self.refuse_with_note(access, &construct, note);
            }
            return self.refuse(access, &construct);
        }
        // (A use the checker reports an error at, or at the operator whose
        // operand it is, `1 + this` of TS2365: the error covers it,
        // INT-026.)
        let top = self.use_top(node);
        for reported in [top, top.parent(ast)] {
            match self.is_reported_at(reported) {
                Ok(true) => return Stop::Covered,
                Ok(false) => {}
                Err(stop) => return stop,
            }
        }
        let generic = self
            .unreached_parts(node)
            .is_some_and(|found| found.parts.iter().any(|part| part.at_constraints));
        let pattern = self.pattern_of_value(node);
        // (A pattern of a name TypeScript does not find, TS2339: the
        // error covers it, INT-026.)
        if let Some(pattern) = pattern {
            match self.is_covered(pattern) {
                Ok(true) => return Stop::Covered,
                Ok(false) => {}
                Err(failure) => return Stop::Failed(failure),
            }
        }
        let pattern = pattern.is_some();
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

    /// `node` with the parentheses and `satisfies` around it, the outermost
    /// `satisfies` (in no parentheses); `node` itself where none is around
    /// it.
    fn out_of_satisfies(&self, node: Node) -> Node {
        let ast = self.ast;
        let mut at = node;
        let mut value = node;
        while matches!(
            at.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
        ) {
            at = at.parent(ast);
            if at.kind(ast) == SyntaxKind::SatisfiesExpression {
                value = at;
            }
        }
        value
    }

    /// Whether the `this` `node` (in parentheses) is a value that any
    /// object is: the right operand of `in`, or the operand of `typeof`.
    fn tests_any_object(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut operand = node;
        while operand.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            operand = operand.parent(ast);
        }
        let parent = operand.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::BinaryExpression => {
                parent.operator_token(ast).kind(ast) == SyntaxKind::InKeyword
                    && parent.right(ast) == operand
            }
            SyntaxKind::TypeOfExpression => true,
            _ => false,
        }
    }

    /// The checker's type that the `this` `node` (in parentheses) is
    /// asserted to: of the `as`, the type assertion or the `satisfies`
    /// whose operand it is. `None` for any other `this`.
    fn this_asserted_type(&mut self, node: Node) -> Option<crate::prelude::TypeId> {
        let ast = self.ast;
        if !self.is_asserted_operand(node) {
            return None;
        }
        let mut operand = node;
        while operand.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            operand = operand.parent(ast);
        }
        let annotation = present(operand.parent(ast).type_(ast))?;
        let asserted = self.checker.get_type_from_type_node(annotation);
        (!asserted.is_nil()).then_some(asserted)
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

    /// Whether TypeScript's type of the member read whose receiver is the
    /// access `access` (in parentheses or under `!`) is one the tree has
    /// (not `any`, the read of a member of `any`).
    fn member_read_lowers(&mut self, access: Node) -> bool {
        let ast = self.ast;
        let mut receiver = access;
        while matches!(
            receiver.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            receiver = receiver.parent(ast);
        }
        let read = receiver.parent(ast);
        self.own_type_lowers(read)
    }

    /// Whether the access `access` (in parentheses or under `!`) is the
    /// receiver of a member access that is read and no more: not called
    /// (whose arguments fill places TypeScript may type `any`,
    /// `this.k.indexOf(5)`), not written, not deleted.
    fn is_receiver_of_member(&self, access: Node) -> bool {
        let ast = self.ast;
        let Some(read) = access_through(ast, access) else {
            return false;
        };
        let used = out_of_assertions(ast, read);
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
            // (A read-only view of a built-in class, `ReadonlySet<number>`,
            // is viewed as the class's instance it views, as the dispatch
            // by class views it, `instance_of_view`.)
            let viewed = self.instance_of_view(member, entry).unwrap_or(member);
            parts.push(match self.constraint_view(viewed) {
                Some(view) => UnreachedPart {
                    checker: view,
                    original: member,
                    at_constraints: true,
                },
                None => UnreachedPart {
                    checker: viewed,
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
        // (Only a reference has type arguments: a class of no type
        // parameters, `RegExp`'s interface beside its value, D-703, is
        // viewed as it is.)
        let object_flags = self.checker.ty(part).object_flags;
        if !object_flags.intersects(crate::prelude::ObjectFlags::REFERENCE) {
            return None;
        }
        let target = self.checker.get_target_type(part);
        let parameters = self
            .checker
            .ty(target)
            .data
            .as_interface_type()
            .map(|interface| interface.type_parameters().to_vec())?;
        if parameters.is_empty() {
            return None;
        }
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

    /// The object pattern the value `node` (in parentheses, under `!` or
    /// `satisfies`, or a comma's right operand, as `narrowed_this`'
    /// `this_through_commas` reads a value; a cast's value is the cast's) is
    /// taken apart by: a variable declaration's or an unannotated
    /// parameter's whose initializer it is, or an assignment's whose value
    /// it is. `None` otherwise.
    fn pattern_of_value(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut value = node;
        loop {
            let parent = value.parent(ast);
            let comma_value = parent.kind(ast) == SyntaxKind::BinaryExpression
                && parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && parent.right(ast) == value;
            if !comma_value
                && !matches!(
                    parent.kind(ast),
                    SyntaxKind::ParenthesizedExpression
                        | SyntaxKind::NonNullExpression
                        | SyntaxKind::SatisfiesExpression
                )
            {
                break;
            }
            value = parent;
        }
        let parent = value.parent(ast);
        let pattern = match parent.kind(ast) {
            SyntaxKind::VariableDeclaration if parent.initializer(ast) == value => parent.name(ast),
            // (A parameter's of no annotation, whose type is its default's;
            // an annotated one's default flows into its annotation.)
            SyntaxKind::Parameter
                if parent.initializer(ast) == value && present(parent.type_(ast)).is_none() =>
            {
                parent.name(ast)
            }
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

    /// The names the object pattern `pattern` reads, each once, but its
    /// rest's (which reads what is left of the value it is viewed as);
    /// `None` where it has a name that is no identifier, string or number
    /// literal.
    fn pattern_names(&self, pattern: Node) -> Option<Vec<String>> {
        let ast = self.ast;
        let elements = match pattern.kind(ast) {
            SyntaxKind::ObjectBindingPattern => pattern.elements(ast),
            _ => pattern.properties(ast),
        };
        let mut names = Vec::new();
        for element in elements.iter() {
            let name = match element.kind(ast) {
                SyntaxKind::BindingElement if element.dot_dot_dot_token(ast).is_some() => {
                    continue;
                }
                SyntaxKind::SpreadAssignment => continue,
                SyntaxKind::BindingElement => match present(element.property_name(ast)) {
                    Some(property) => property,
                    None => element.name(ast),
                },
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
            let text = crate::sources::literal_text(name.text(ast));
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
        self.reads_own_class_member(node, instance)
    }

    /// Whether the expression `node` (in parentheses, under `!` or
    /// `satisfies`) is the receiver of an access whose member the class of
    /// `instance`, or a class it extends, declares (`this`, or a comma
    /// whose value it is).
    fn reads_own_class_member(&mut self, node: Node, instance: &Type) -> bool {
        let ast = self.ast;
        let receiver = self.out_of_parentheses_and_assertions(node);
        let access = receiver.parent(ast);
        if !matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) || access.expression(ast) != receiver
        {
            return false;
        }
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

    /// `node` with the parentheses, `!`s and `satisfies` around it, the
    /// outermost: the expression a member access takes as its receiver (a
    /// `satisfies` is its operand, `expressions`' `transparent_operand`,
    /// I-450).
    pub(super) fn out_of_parentheses_and_assertions(&self, node: Node) -> Node {
        let ast = self.ast;
        let mut receiver = node;
        while matches!(
            receiver.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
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
            return Some(Err(crate::sources::literal_text(name.text(ast))));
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
                vec![crate::sources::literal_text(access.name(ast).text(ast))]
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
                // (Each class has its own `name` and `length`.)
                if super::class_own_names::is_own_of_every_class(name)
                    || self.declares_static(subclass, name)
                {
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
        let parent = |entry: &'l TypeSymbol| match &entry.kind {
            TypeKind::Class { extends, .. } => extends.as_ref().map(|extends| &extends.parent),
            _ => None,
        };
        let entries = || {
            script
                .classes()
                .filter_map(super::declarations::ScriptType::built)
        };
        // (Most classes are no class's parent, and have none below them.)
        if entries().any(|entry| parent(entry) == Some(&class.mangled_name)) {
            // (Each class is asked once: a chain is walked up to one that was.)
            let mut asked = FxHashMap::default();
            for entry in entries() {
                if entry.mangled_name != class.mangled_name
                    && parent(entry).is_some()
                    && self.entry_extends_asked(entry, class, &mut asked)
                {
                    subclasses.push(entry);
                }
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

    /// The refusal of the expression `this`, `node`: outside a class, which
    /// row `this-outside-class`' error at it covers (O-60); a class's
    /// (INT-024) for its kind.
    pub(super) fn refuse_this(&mut self, node: Node) -> Stop {
        if crate::class_declaration_rules::is_of_a_class(self.ast, node) {
            // Of a class whose walk refused it (a class below the top
            // level, a class expression), or of a class whose member's body
            // is no body the walk is in.
            self.refuse_syntax_kind(node)
        } else if crate::class_declaration_rules::is_of_a_this_parameter(self.ast, node) {
            // (The parameter's error is the read's.)
            self.refused_elsewhere()
        } else {
            self.refuse(node, THIS_OUTSIDE_A_CLASS)
        }
    }

    /// The refusal of the `this` parameter `node`, which row
    /// `this-outside-class`' error at it covers (O-60).
    pub(super) fn refuse_this_parameter(&mut self, node: Node) -> Stop {
        self.refuse(node, THIS_PARAMETER)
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
            && self.modules.is_root(class.parent(ast))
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
}

/// The outermost of the wrappers around the expression `node` that hold
/// its value (parentheses, `!`, `satisfies`, a cast); `node` where none
/// is.
fn wrapped(ast: &crate::prelude::Ast, node: Node) -> Node {
    let mut outer = node;
    while wraps(ast, outer.parent(ast), outer) {
        outer = outer.parent(ast);
    }
    outer
}

/// Whether the expression `node` (out of its wrappers) is a target that a
/// write route lowers part by part: of a destructuring assignment's
/// pattern (with a default too, `[this.a = 5] = []`, whose element is an
/// assignment), or of a `for…in` or `for…of` head; not an assignment's
/// left operand nor the operand of `++`, `--` or `delete` ([`is_written`]).
fn is_pattern_target(ast: &crate::prelude::Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    let defaulted = parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && parent.left(ast) == node
        && crate::ast::is_assignment_target(ast, parent);
    defaulted || (crate::ast::is_assignment_target(ast, node) && !is_written(ast, node))
}

/// The member access a write's target `node` writes: out of its
/// parentheses and `!` (`(this.a)!`).
fn written_access(ast: &crate::prelude::Ast, node: Node) -> Node {
    let mut at = node;
    while matches!(
        at.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        at = at.expression(ast);
    }
    at
}

/// The commas between the expression `this` and its ancestor `node` whose
/// right operand holds `this` (whose left operand runs before it),
/// outermost first; none where `node` is no ancestor of `this` (a
/// pattern's element whose checked read views the `this` its value holds,
/// `patterns`' `unreached_checked_read`: the value, commas and all, is
/// held before it). The walk goes up the ancestors once.
fn commas_before(ast: &crate::prelude::Ast, this: Node, node: Node) -> Vec<Node> {
    let mut commas = Vec::new();
    let mut at = this;
    while at != node {
        if at.kind(ast) == SyntaxKind::SourceFile {
            return Vec::new();
        }
        let parent = at.parent(ast);
        if parent.kind(ast) == SyntaxKind::BinaryExpression
            && parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
            && parent.right(ast) == at
        {
            commas.push(parent);
        }
        at = parent;
    }
    commas.reverse();
    commas
}

/// The expression `node` and the wrappers around it up to `outer`
/// ([`wrapped`]), innermost first.
fn wrapped_nodes(ast: &crate::prelude::Ast, node: Node, outer: Node) -> Vec<Node> {
    let mut nodes = vec![node];
    let mut at = node;
    while at != outer && wraps(ast, at.parent(ast), at) {
        at = at.parent(ast);
        nodes.push(at);
    }
    nodes
}

/// Whether `node` is a wrapper whose value is its operand `operand`'s: a
/// parenthesized expression, `!`, `satisfies`, an assertion, or a comma
/// whose right operand it is (whose left operand runs before it, I-474,
/// which [`Lowerer::lower_unreached_checked`] keeps).
fn wraps(ast: &crate::prelude::Ast, node: Node, operand: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::SatisfiesExpression
        | SyntaxKind::AsExpression
        | SyntaxKind::TypeAssertionExpression => true,
        SyntaxKind::BinaryExpression => {
            node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && node.right(ast) == operand
        }
        _ => false,
    }
}

/// The expression `node` in its parentheses and under its `!`s.
fn out_of_assertions(ast: &crate::prelude::Ast, mut node: Node) -> Node {
    while matches!(
        node.parent(ast).kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        node = node.parent(ast);
    }
    node
}

/// The access of a member or an element whose receiver the expression
/// `node` is, through parentheses and `!`; `None` where it is none's.
pub(super) fn access_through(ast: &crate::prelude::Ast, node: Node) -> Option<Node> {
    let receiver = out_of_assertions(ast, node);
    let access = receiver.parent(ast);
    (matches!(
        access.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    ) && access.expression(ast) == receiver)
        .then_some(access)
}

/// Whether the expression `node` (out of its wrappers) is read through by
/// its parent: the receiver of an access, the callee of a call or the tag
/// of a tagged template, or the target of a write ([`is_written`]).
fn is_read_through(ast: &crate::prelude::Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    let read = match parent.kind(ast) {
        SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression
        | SyntaxKind::CallExpression => parent.expression(ast) == node,
        SyntaxKind::TaggedTemplateExpression => parent.tag(ast) == node,
        _ => false,
    };
    read || is_written(ast, node)
}

/// Whether the expression `node` (out of its wrappers) is the target of a
/// write that reads it first: an assignment's left operand (`=`, a compound
/// or a logical one), the operand of `++` or `--`, or of `delete`.
fn is_written(ast: &crate::prelude::Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::BinaryExpression => {
            parent.left(ast) == node
                && super::assignments::is_assignment(parent.operator_token(ast).kind(ast))
        }
        SyntaxKind::PrefixUnaryExpression => matches!(
            parent.operator(ast),
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
        ),
        SyntaxKind::PostfixUnaryExpression | SyntaxKind::DeleteExpression => true,
        _ => false,
    }
}

/// Whether `parent` reads its operand `operand` before anything else of
/// its own: a binary operator's left operand (no assignment's, a write's
/// target), a unary operator's, `typeof`'s, `void`'s, a conditional's
/// condition.
fn is_read_first(ast: &crate::prelude::Ast, parent: Node, operand: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::BinaryExpression => {
            parent.left(ast) == operand
                && !super::assignments::is_assignment(parent.operator_token(ast).kind(ast))
        }
        SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::VoidExpression => true,
        SyntaxKind::ConditionalExpression => parent.condition(ast) == operand,
        _ => false,
    }
}

/// Whether `parent` takes its operand `operand` at any type: the
/// condition of an `if`, a loop or a conditional, a `switch`'s value, a
/// template's substitution, the operand of `typeof`, `void` or `!`.
fn takes_any_value(ast: &crate::prelude::Ast, parent: Node, operand: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::IfStatement
        | SyntaxKind::WhileStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::SwitchStatement
        | SyntaxKind::TemplateSpan => parent.expression(ast) == operand,
        SyntaxKind::ForStatement | SyntaxKind::ConditionalExpression => {
            parent.condition(ast) == operand
        }
        SyntaxKind::TypeOfExpression | SyntaxKind::VoidExpression => true,
        SyntaxKind::PrefixUnaryExpression => parent.operator(ast) == SyntaxKind::ExclamationToken,
        _ => false,
    }
}
