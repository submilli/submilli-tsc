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

use super::script::{Lowerer, Step, Stop};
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
    /// To the instance of a class that neither the class nor a subclass
    /// extends (`this instanceof Other`, I-378): its instance, of a branch
    /// no value reaches.
    Unrelated(Type),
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
                // the value's own class (`narrowed_this`, INT-065); to an
                // unrelated class's instance, that instance (I-378).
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
                    // To an unrelated class's instance (I-378), a branch no
                    // value reaches (`instanceof` reads the prototype chain,
                    // which no instance of the class has the other class
                    // in): the receiver of its class's own member, the
                    // instance as it is; any other use, `this` narrowed to
                    // the other class's instance, as a narrowed variable is
                    // (upstream's path of `this`), whose members read as
                    // TypeScript types them.
                    ThisNarrowing::Unrelated(other) => {
                        if self.receives_own_class_member(node, &instance) {
                            return Ok((TypedExprKind::This, instance));
                        }
                        let path = submilli_front_end::narrowing::ReferencePath::root(
                            submilli_front_end::narrowing::BindingId::This,
                        );
                        self.enter(node)?;
                        let wrapped =
                            self.wrap_narrowed(node, TypedExprKind::This, instance, other, path);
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
            | ThisNarrowing::Unrelated(_) => None,
        })
    }

    /// How the checker narrowed the `this` `node` of an instance's member
    /// of the class whose instance is `instance` (D-428): the one
    /// classification [`Self::lower_this`] and the dispatch of a member by
    /// class (`narrowed_this`) read.
    fn this_narrowing(&mut self, node: Node, instance: &Type) -> Step<ThisNarrowing> {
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
        // To a class no instance of the class or of its subclasses is
        // (`this instanceof Other` of a class neither extends, I-378).
        if self.narrows_to_unrelated_class(&recorded) {
            let other = match recorded {
                Type::Refined { ty, .. } => *ty,
                other => other,
            };
            return Ok(ThisNarrowing::Unrelated(other));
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
    /// checker's `this & B`, whose `B` part it is), or of a class neither
    /// extends (I-378), at which a pattern reads it as a narrowed
    /// variable's (a `B`); `None` for any other value.
    pub(super) fn narrowed_this_part(&mut self, value: Node) -> Option<crate::prelude::TypeId> {
        let ast = self.ast;
        let value = super::classes::skip_parentheses_and_assertions(ast, value);
        if value.kind(ast) != SyntaxKind::ThisKeyword || !self.is_narrowed_this(value) {
            return None;
        }
        let recorded = self.recorded_type(value).ok()?;
        // (Or of a class neither extends, `this instanceof Other`, I-378.)
        if !self.narrows_to_subclass(&recorded) && !self.narrows_to_unrelated_class(&recorded) {
            return None;
        }
        let checked = self.expression_facts(value)?.ty;
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(checked).data
        else {
            return None;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        let Type::ClassRef { mangled, .. } = recorded.peel() else {
            return None;
        };
        let mangled = mangled.clone();
        parts.into_iter().find(|part| {
            self.lower_type_at(*part, value).is_ok_and(
                |ty| matches!(ty.peel(), Type::ClassRef { mangled: own, .. } if *own == mangled),
            )
        })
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

    /// Whether `narrowed`, the lowered type of a narrowed `this`, is an
    /// instance of a class that neither is of the tree's chain nor a base
    /// of it (`this instanceof Other`, the checker's `this & Other`, I-378):
    /// no instance of the class or of a subclass is one, as JavaScript's
    /// `instanceof` reads the prototype chain.
    fn narrows_to_unrelated_class(&mut self, narrowed: &Type) -> bool {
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
        matches!(narrowed.kind, TypeKind::Class { .. })
            && !self.entry_extends(narrowed, own)
            && !self.entry_extends(own, narrowed)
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
