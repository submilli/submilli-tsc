//! The statics of a dependency's class, reached through another class
//! (INT-138; D-720, D-724, D-756, D-1077).
//!
//! JavaScript finds a static up the `extends` chain of the class it is
//! named through and runs a method or an accessor with `this` that class:
//! `Mine.m()`, `this.m()` and `super.m()` in a static of a `Mine` of the
//! tree, or `Sub.m()` of a dependency's `Sub`, below the `Base` that
//! declares `m`. The checker resolves each at the class that declares the
//! static (a declaration leaves out of a class what it lists as inherited,
//! CD-046), so the lowering finds the class's own entry:
//!
//! - the nearest class from the named one up that has the static of its
//!   own (`static_copies`' `resolved_static`): a class of the tree's own
//!   property or copy, or the entry a dependency's class lists though it
//!   inherits it (`inherited_statics`: a copy run on that class, an own
//!   property over a field);
//! - a method or an accessor's half that reads no `this` (CD-042's
//!   `reads_this`) gives the same on every class: the package's function,
//!   whatever class runs it;
//! - a `readonly` field's value is its declaring class's, over which no
//!   TypeScript code gives a subclass an own property (D-760); so is the
//!   value an own property listed over a field reads, up its chain.
//!
//! What is left is refused: a method or a half that reads `this`, run on a
//! class its package has no function of it for (the declaration holds no
//! body to copy), and a static that may be an own property of a
//! dependency's class between, which that class's declaration does not
//! list. A class of the runtime's packages (`submilli:`) is no
//! dependency's here: its statics read no `this`.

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

use rustc_hash::FxHashSet;
use submilli_front_end::{TypeKind, TypeSymbol};

use super::classes::{ClassMember, ClassMemberKind, skip_parentheses_and_assertions};
use super::script::{Lowerer, Step, Stop};
use super::static_copies::{Half, StaticUse};
use crate::prelude::{Node, SyntaxKind};

/// What a use of a static does: reads it, writes it (its setter's call or
/// an assignment), or both (`Sub.n += 1`).
#[derive(Clone, Copy, Debug)]
struct Use {
    reads: bool,
    writes: bool,
}

impl Use {
    /// The use of the static that the access `node` names.
    fn of(ast: &crate::ast::Ast, node: Node) -> Self {
        let writes = crate::ast::is_assignment_target(ast, node);
        Self {
            reads: !writes || super::inheritance::is_read_target(ast, node),
            writes,
        }
    }

    /// The call of an accessor's half.
    fn of_half(half: Half) -> Self {
        Self {
            reads: half != Half::Setter,
            writes: half == Half::Setter,
        }
    }
}

/// Why a static of a dependency's class is not lowered where a class below
/// its own reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Crossing {
    /// Its method, or the half of its accessor the use calls, reads `this`.
    ReadsThis,
    /// A class of a dependency between may have an own property of the name,
    /// which its declaration does not list.
    Unlisted,
    /// JavaScript gives each class its own property of the name (`name`,
    /// `length`), which is not the static (I-661).
    OwnOfEveryClass,
}

impl<'l> Lowerer<'l, '_> {
    /// Whether `class` is a class of a package the compile depends on, not
    /// of the tree and not of the runtime's (`submilli:`) packages: one
    /// this compiler may have compiled, whose static members may read
    /// `this`.
    pub(super) fn is_dependency_class(&self, class: &TypeSymbol) -> bool {
        !self.is_script_entry(class) && !submilli_front_end::mangle::is_builtin(&class.mangled_name)
    }

    /// Whether the static `member` is a data property: a static field, or
    /// an own property that a dependency's class lists over a field it
    /// inherits (its halves name the class that declares the field, CD-046).
    /// A write of one through a class below gives that class its own
    /// property.
    pub(super) fn is_data_property(&mut self, member: ClassMember<'_>) -> bool {
        match member.kind {
            ClassMemberKind::StaticField(..) => true,
            ClassMemberKind::StaticAccessor(name, accessor) => accessor
                .inherited_from
                .as_ref()
                .and_then(|declaring| self.library.type_by_mangled(declaring))
                .is_some_and(|(declaring, _)| {
                    matches!(&declaring.kind, TypeKind::Class { static_fields, .. }
                        if static_fields.contains_key(name))
                }),
            ClassMemberKind::Field(..)
            | ClassMemberKind::Method(..)
            | ClassMemberKind::StaticMethod(..) => false,
        }
    }

    /// Whether a class between the class of the listed static `found` and
    /// the class `owner` above it (neither included) declares it again: the
    /// one its listing names, which its package does not export, or the
    /// checker would have found the static there.
    pub(super) fn is_declared_between(
        &mut self,
        found: ClassMember<'l>,
        owner: &TypeSymbol,
    ) -> bool {
        let Some(declaring) = found.inherited_from() else {
            return false;
        };
        let mut seen = FxHashSet::default();
        let mut next = self.parent_class(found.owner);
        while let Some(class) = next.take()
            && class.mangled_name != owner.mangled_name
            && seen.insert(&class.mangled_name)
        {
            if class.mangled_name == *declaring {
                return true;
            }
            next = self.parent_class(class);
        }
        false
    }

    /// The static `member` that `super` names in a static of the running
    /// class, as that class's base reaches it: of a dependency's class, the
    /// entry that the base lists, or the nearest above it. `member` itself
    /// of any other class.
    pub(super) fn static_of_base(&mut self, member: ClassMember<'l>) -> ClassMember<'l> {
        match self.current_base() {
            Some(base) if self.is_dependency_class(member.owner) => {
                self.resolved_static(member, base)
            }
            _ => member,
        }
    }

    /// [`Self::static_of_base`] of the read or the call (`used`) at `node`;
    /// refused where the base's entry has another type than the checker's
    /// `member` (a class its package does not export declares it again).
    pub(super) fn super_static(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
        used: StaticUse,
    ) -> Step<ClassMember<'l>> {
        let found = self.static_of_base(member);
        if self.redeclared_static(node, found, used)?.is_none() {
            return Ok(found);
        }
        let construct = format!(
            "the static `{}.{}` that a class its package does not export redeclares at another type, through `super`",
            member.owner.name,
            member.name()
        );
        let note = "the package's declaration does not hold the class between (INT-182): give both declarations one type, or export the class".to_string();
        Err(self.refuse_with_note(node, &construct, note))
    }

    /// Why the use `used` of the static `member`, as the class `through`
    /// reaches it (`resolved_static`), is not lowered; `None` where it is:
    /// `member` is no dependency's, or is `through`'s own, or gives
    /// JavaScript's result on `through` (module documentation).
    fn crossing(
        &mut self,
        used: Use,
        member: ClassMember<'l>,
        through: &'l TypeSymbol,
    ) -> Option<Crossing> {
        if through.mangled_name == member.owner.mangled_name
            || !self.is_dependency_class(member.owner)
        {
            return None;
        }
        // (A field of the name through a class of the tree alone is read as
        // a script's is, I-661.)
        if super::inherited_statics::is_own_of_every_class(member.name())
            && (!matches!(member.kind, ClassMemberKind::StaticField(..))
                || self.package_class_between(through, member.owner).is_some())
        {
            return Some(Crossing::OwnOfEveryClass);
        }
        match member.kind {
            ClassMemberKind::StaticMethod(_, sig) => sig.reads_this.then_some(Crossing::ReadsThis),
            // (A class of the tree written through has its own property,
            // `static_shadows`, which is no dependency's: a write that
            // reaches here is through a dependency's class. A dependency's
            // class between lists its own property, where this compiler
            // wrote its declaration.)
            ClassMemberKind::StaticAccessor(..) if self.is_data_property(member) => {
                let is_unlisted =
                    used.writes || self.package_class_between(through, member.owner).is_some();
                is_unlisted.then_some(Crossing::Unlisted)
            }
            ClassMemberKind::StaticAccessor(_, accessor) => {
                let [getter, setter] = accessor.reads_this;
                (used.reads && getter || used.writes && setter).then_some(Crossing::ReadsThis)
            }
            ClassMemberKind::StaticField(_, sig) if sig.readonly && !used.writes => None,
            ClassMemberKind::StaticField(..) => self
                .package_class_between(through, member.owner)
                .map(|_| Crossing::Unlisted),
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => None,
        }
    }

    /// The refusal of the use at `node` of the static `member` of a
    /// dependency's class, as the class `through` reaches it
    /// (`resolved_static`), where it has no lowering ([`Self::crossing`]).
    pub(super) fn refuse_dependency_static(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
        through: &'l TypeSymbol,
    ) -> Option<Stop> {
        let used = Use::of(self.ast, node);
        self.refuse_crossing(node, used, member, through)
    }

    /// [`Self::refuse_dependency_static`] of a call of the half `half` of
    /// the static accessor `member` that no access of the source makes (an
    /// own property's read of what it is over, `static_shadows`), refused
    /// at `node`.
    pub(super) fn refuse_dependency_half(
        &mut self,
        node: Node,
        half: Half,
        member: ClassMember<'l>,
        through: &'l TypeSymbol,
    ) -> Option<Stop> {
        self.refuse_crossing(node, Use::of_half(half), member, through)
    }

    /// The refusal at `node` of the use `used` of `member` through
    /// `through`, where [`Self::crossing`] gives a reason.
    fn refuse_crossing(
        &mut self,
        node: Node,
        used: Use,
        member: ClassMember<'l>,
        through: &'l TypeSymbol,
    ) -> Option<Stop> {
        let crossing = self.crossing(used, member, through)?;
        let owner = &member.owner.name;
        let name = member.name();
        let subclass = self.package_class_between(through, member.owner);
        let construct = match subclass {
            Some(subclass) => format!(
                "the static `{owner}.{name}` through `{}`, a package's class that inherits it",
                subclass.name
            ),
            None => format!(
                "the static `{owner}.{name}` of a package's class, run on `{}`",
                through.name
            ),
        };
        let note = match crossing {
            Crossing::ReadsThis if used.writes => format!(
                "a write of `{owner}.{name}` is of the class it is reached through, `{}` (its setter uses `this`, or it is a field of a class that the package does not export), and the package has a function of it for its own classes alone (INT-182): write it through `{owner}`; or, in the package, export the class that declares the field, or have the setter name its class instead of `this`",
                through.name
            ),
            Crossing::ReadsThis => format!(
                "`{owner}.{name}` reads `this`, which JavaScript makes the class it is reached through, `{}`; the package has a function of it for its own classes alone, and its declaration holds no body to run on another (INT-182): name it through `{owner}`, or declare it in the package without `this`",
                through.name
            ),
            Crossing::Unlisted => format!(
                "a write through `{class}` gives `{class}` a property `{name}` of its own, which `{class}`'s package does not list in its declaration (a class between it and `{owner}` is not exported, or another compiler wrote the declaration; INT-182): name the static through `{owner}`, or export the class between",
                class = subclass.unwrap_or(through).name
            ),
            Crossing::OwnOfEveryClass => format!(
                "JavaScript gives each class its own `name` and `length`, so `{}`'s is not `{owner}`'s static, which the lowering does not model yet (I-661, INT-098): read the static through `{owner}`",
                subclass.unwrap_or(through).name
            ),
        };
        Some(self.refuse_with_note(node, &construct, note))
    }

    /// The refusal at `node` of the static method `C.m` of a dependency's
    /// class read as a value (`const f = C.m`) where it reads `this`,
    /// which JavaScript's call of the value leaves `undefined` (row
    /// `static-method-value-this`, O-157); `None` where `member` is any
    /// other static.
    pub(super) fn refuse_dependency_method_value(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
    ) -> Option<Stop> {
        let ClassMemberKind::StaticMethod(method, sig) = member.kind else {
            return None;
        };
        if !sig.reads_this || !self.is_dependency_class(member.owner) {
            return None;
        }
        let class = &member.owner.name;
        let construct = format!(
            "the static method `{class}.{method}` of a package's class, which reads `this`, read as a value"
        );
        let note = format!(
            "JavaScript calls a static method read as a value with `this` `undefined`, where the package's function reads its class (row `static-method-value-this`, INT-182): call it through its class (`() => {class}.{method}(…)`)"
        );
        Some(self.refuse_with_note(node, &construct, note))
    }

    /// The refusal of the write target `node` (`Sub.s`, `Sub["s"]`), a
    /// static of a dependency's class whose write has no lowering through
    /// the class it is named through.
    pub(super) fn refuse_dependency_static_write(&mut self, node: Node) -> Option<Stop> {
        let (member, through) = self.dependency_static_target(node)?;
        self.refuse_dependency_static(node, member, through)
    }

    /// Whether the write target `node` is one that
    /// [`Self::refuse_dependency_static_write`] refuses.
    pub(super) fn is_refused_dependency_static(&mut self, node: Node) -> bool {
        let used = Use::of(self.ast, node);
        self.dependency_static_target(node)
            .is_some_and(|(member, through)| self.crossing(used, member, through).is_some())
    }

    /// Of the reference `node` (`Sub.s`, `Mine["s"]`, `super.s`), the static
    /// of a dependency's class it names, as the class it is named through
    /// reaches it, and that class: one of the tree by its name or as a
    /// static's `this` or `super` (whose receiver is the class it runs on),
    /// or a dependency's subclass by its name.
    fn dependency_static_target(
        &mut self,
        node: Node,
    ) -> Option<(ClassMember<'l>, &'l TypeSymbol)> {
        let ast = self.ast;
        let node = super::expressions::skip_parentheses(ast, node);
        if !matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return None;
        }
        let symbol = self.expression_facts(node)?.symbol?;
        let member = self.class_member(symbol)?;
        if !member.is_static() || !self.is_dependency_class(member.owner) {
            return None;
        }
        let left = node.expression(ast);
        let is_super =
            skip_parentheses_and_assertions(ast, left).kind(ast) == SyntaxKind::SuperKeyword;
        if is_super {
            // (An accessor's half, or a method, of the base, run on the
            // class, or what a class its package does not export declares
            // over the checker's field; a write of a field is of the
            // class's own property.)
            let found = self.static_of_base(member);
            if !self.is_data_property(found) {
                let running = self.running_class()?;
                return Some((found, running));
            }
        }
        let through = if is_super {
            self.running_class()
        } else {
            self.static_receiver_class(left, member.owner)
                .or_else(|| self.package_subclass_named(left, member.owner))
        }?;
        Some((self.resolved_static(member, through), through))
    }

    /// The class `node` names, by its name or through an own module's
    /// namespace import, where it is a class of a package the compile
    /// depends on ([`Self::is_dependency_class`]) that extends the class
    /// `owner` below it.
    pub(super) fn package_subclass_named(
        &mut self,
        node: Node,
        owner: &TypeSymbol,
    ) -> Option<&'l TypeSymbol> {
        let node = skip_parentheses_and_assertions(self.ast, node);
        if node.kind(self.ast) != SyntaxKind::Identifier && !self.is_own_namespace_name(node) {
            return None;
        }
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        let symbol = self.resolved_alias(symbol);
        let super::declared::TypeDeclaration::Declared(named, _) = self.type_declaration(symbol)
        else {
            return None;
        };
        if named.mangled_name == owner.mangled_name || !self.is_dependency_class(named) {
            return None;
        }
        // Up its `extends` chain, each class once.
        let mut class = named;
        let mut seen = FxHashSet::default();
        while seen.insert(&class.mangled_name) {
            class = self.parent_class(class)?;
            if class.mangled_name == owner.mangled_name {
                return Some(named);
            }
        }
        None
    }

    /// The first class of a package the compile depends on
    /// ([`Self::is_dependency_class`]) along the `extends` chain from the
    /// class `from` (itself included) up to the class `owner` (not
    /// included): the subclass of `owner` that a static of `owner` read
    /// through `from` passes. `None` where `from` is `owner`, or the chain
    /// passes no such class or does not reach `owner`.
    fn package_class_between(
        &mut self,
        from: &'l TypeSymbol,
        owner: &TypeSymbol,
    ) -> Option<&'l TypeSymbol> {
        let mut class = from;
        let mut seen = FxHashSet::default();
        while class.mangled_name != owner.mangled_name && seen.insert(&class.mangled_name) {
            if self.is_dependency_class(class) {
                return Some(class);
            }
            class = self.parent_class(class)?;
        }
        None
    }
}
