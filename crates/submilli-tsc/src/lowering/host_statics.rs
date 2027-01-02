//! The statics a class inherits from a built-in class that the global scope
//! renders as an interface beside the value of its name (`RegExp`, the
//! `Temporal` types; INT-132, I-628): the class's statics are the members of
//! the interface that value is declared at (`PlainDateConstructor`), which
//! the class's entry has none of.
//!
//! JavaScript finds such a static on the constructor, up the prototype
//! chain of the class it is named through (`Day.from(s)`, `this.from(s)` and
//! `super.from(s)` in a static member of a `class Day extends
//! Temporal.PlainDate`), and the built-in's reads nothing of its receiver
//! (`Temporal.PlainDate.from` gives a `PlainDate` whatever class it is
//! called through; ECMA-262's `RegExp.escape` reads no `this`). So the
//! receiver of such an access is lowered as the constructor's value, the
//! `GlobalRef` the built-in's own name gives, and the access as any other
//! of that value: by name, by a key, optional, called or read.
//!
//! Two parts of the class's name stay its own:
//!
//! - a use of a class of the script before its declaration has run throws
//!   (`Day.from(s)` above `class Day`): the receiver is listed with the class
//!   in the tree's `inherited_static_receivers`, as a static of a script's
//!   class read through its subclass is;
//! - a static of the name that a class below declares is the one JavaScript
//!   finds. By name the checker resolves it; through the `this` of a static
//!   member run on a subclass (`static_copies`) the running class's is found
//!   here, as one over a script's class's static is.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use submilli_front_end::{
    MangledName, MemberKey, Type, TypeKind, TypeSymbol, TypedExprKind, ValueKind,
};

use super::calls::Method;
use super::classes::{ClassMember, ClassMemberKind};
use super::declared::{InterfaceMember, MemberKind};
use super::script::{Lowerer, Step};

use crate::prelude::{Node, SymbolFlags, SymbolId, SyntaxKind};

/// A built-in class and the value of its name, its constructor.
#[derive(Clone, Copy)]
struct HostClass<'l> {
    class: &'l TypeSymbol,
    constructor: &'l submilli_front_end::ValueSymbol,
    /// The type the value is declared at.
    ty: &'l Type,
}

/// A receiver that reaches the constructor of `host` through the name of the
/// class `class`.
#[derive(Clone, Copy)]
pub(super) struct HostReceiver<'l> {
    host: HostClass<'l>,
    class: &'l TypeSymbol,
}

impl HostClass<'_> {
    /// Whether the constructor's value is declared at the interface `owner`,
    /// whose members are the class's statics.
    fn declares(&self, owner: &TypeSymbol) -> bool {
        matches!(self.ty, Type::InterfaceRef { mangled, .. } if *mangled == owner.mangled_name)
    }
}

impl<'l> Lowerer<'l, '_> {
    /// The nearest built-in class of the `extends` chain of `class` that has
    /// a value of its name, its constructor: the one whose statics the class
    /// inherits (`TypeError` of a `class E extends TypeError`, whose value
    /// declares each of them, `Error`'s too; `Error` of one that extends
    /// `TimeoutError`, a class alone).
    fn host_class_of(&mut self, class: &'l TypeSymbol) -> Option<HostClass<'l>> {
        let mut host = class;
        let mut seen = rustc_hash::FxHashSet::default();
        loop {
            if submilli_front_end::mangle::is_builtin(&host.mangled_name)
                && let Some(constructor) = self.library.value_by_mangled(&host.mangled_name)
            {
                return match &constructor.kind {
                    ValueKind::Let { ty, .. } | ValueKind::Const { ty, .. } => Some(HostClass {
                        class: host,
                        constructor,
                        ty,
                    }),
                    ValueKind::Function { .. } => None,
                };
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &host.kind
            else {
                return None;
            };
            if !seen.insert(&host.mangled_name) {
                return None;
            }
            host = self.library.type_by_mangled(&extends.parent)?.0;
        }
    }

    /// The member `symbol` where it is one of the interface the
    /// constructor of `host` is declared at.
    fn host_static(
        &mut self,
        host: HostClass<'l>,
        symbol: SymbolId,
    ) -> Option<InterfaceMember<'l>> {
        self.interface_member(symbol)
            .filter(|member| host.declares(member.owner))
    }

    /// The class the receiver `node` (a class's name, the `this` of a static
    /// member that is one class, or its `super`) names.
    fn named_receiver_class(&mut self, node: Node) -> Option<&'l TypeSymbol> {
        match node.kind(self.ast) {
            SyntaxKind::ThisKeyword => self.static_this_class(node),
            SyntaxKind::SuperKeyword => self.running_class(),
            _ => {
                let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
                let symbol = self.resolved_alias(symbol);
                // (No class's name: the most of a program's receivers.)
                if !self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::CLASS)
                {
                    return None;
                }
                match self.type_declaration(symbol) {
                    super::declared::TypeDeclaration::Declared(class, _)
                        if matches!(class.kind, TypeKind::Class { .. }) =>
                    {
                        Some(class)
                    }
                    _ => None,
                }
            }
        }
    }

    /// The built-in class whose static the access that the receiver `node`
    /// is of names, with the class `node` names and the static.
    fn host_static_named(
        &mut self,
        node: Node,
    ) -> Option<(HostClass<'l>, &'l TypeSymbol, InterfaceMember<'l>)> {
        let access = self.access_of_receiver(node)?;
        let symbol = self
            .expression_facts(access)
            .and_then(|facts| facts.symbol)?;
        let class = self.named_receiver_class(node)?;
        let host = self.host_class_of(class)?;
        let member = self.host_static(host, symbol)?;
        Some((host, class, member))
    }

    /// The member `symbol` of the receiver `left` where it is a static that
    /// the class `left` names inherits from a built-in's constructor.
    #[inline(never)]
    pub(super) fn inherited_host_static(
        &mut self,
        left: Node,
        symbol: SymbolId,
    ) -> Option<InterfaceMember<'l>> {
        let (host, _) = self.host_receiver(left)?;
        self.host_static(host, symbol)
    }

    /// The static method `name` that the class `entry` of the script inherits
    /// from a built-in's constructor, as a member of the interface its value
    /// is declared at, with the checker's symbol: what the class reads until
    /// a static field of the name of its own is initialized
    /// (`static_shadows`). `None` where the built-in has none, or one
    /// that reads its receiver.
    pub(super) fn host_static_method_above(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
    ) -> Option<ClassMember<'l>> {
        let host = self.host_class_of(entry)?;
        let symbol = self.library.script()?.of_entry(entry)?.symbol;
        let class = self.checker.get_declared_type_of_symbol(symbol);
        let above = self
            .checker
            .get_base_constructor_type_of_class_exported(class);
        let symbol = self
            .checker
            .get_property_of_type_exported(above, &crate::sources::port_text(name));
        if symbol.is_nil() {
            return None;
        }
        let member = self.host_static(host, symbol)?;
        let MemberKind::Method(MemberKey::Named(name), sig) = member.kind else {
            return None;
        };
        if !super::function_values::is_static_method(member.owner, name) {
            return None;
        }
        Some(ClassMember {
            declared_symbol: Some(symbol),
            ..ClassMember::new(member.owner, ClassMemberKind::StaticMethod(name, sig))
        })
    }

    /// The class that the receiver `node` (a class's name, `this` or `super`)
    /// of a static that it inherits from a built-in's constructor names:
    /// [`Self::lower_host_constructor`] lowers it. `None` for any other
    /// `node`.
    ///
    /// (Asked where expressions in one another are lowered, whose frames hold
    /// none of its own.)
    #[inline(never)]
    pub(super) fn host_static_receiver(&mut self, node: Node) -> Option<HostReceiver<'l>> {
        let (host, class, _) = self.host_static_named(node)?;
        Some(HostReceiver { host, class })
    }

    /// The value of the constructor that the receiver `node` reaches,
    /// `receiver`.
    #[inline(never)]
    pub(super) fn lower_host_constructor(
        &mut self,
        node: Node,
        HostReceiver { host, class }: HostReceiver<'l>,
    ) -> Step<(TypedExprKind, Type)> {
        self.sharing.note_host_static();
        let span = self.span(node)?;
        self.note_named_class(node, (span, &host.constructor.mangled_name), host, class);
        let name = submilli_front_end::Ident {
            name: host.constructor.name.clone(),
            span,
        };
        self.global_reference(host.constructor, name, host.ty.clone())
    }

    /// `route`'s lowering of the read `node` of a static by a key that may
    /// run code, below a use of the class the receiver `left` names where
    /// that is a class of the script that inherits its statics from a
    /// built-in's constructor: JavaScript evaluates `R` of `R[k()]`, which
    /// throws before the class's declaration has run, and then the key.
    pub(super) fn after_host_class(
        &mut self,
        node: Node,
        left: Node,
        route: impl FnOnce(&mut Self) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let receiver = super::classes::skip_parentheses_and_assertions(self.ast, left);
        let named = !matches!(
            receiver.kind(self.ast),
            SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword
        );
        let Some((host, class)) = self
            .host_receiver(receiver)
            .filter(|(_, class)| named && self.is_script_entry(class))
        else {
            return route(self);
        };
        let at = self.span(receiver)?;
        let (constructor, constructor_ty) =
            self.lower_host_constructor(receiver, HostReceiver { host, class })?;
        let effect = self.push_expr(constructor, at, constructor_ty)?;
        self.enter(node)?;
        let read = route(self);
        self.leave();
        let (kind, ty) = read?;
        let result = self.push_expr(kind, self.span(node)?, ty.clone())?;
        Ok((TypedExprKind::EffectThen { effect, result }, ty))
    }

    /// Notes that the expression of the tree at `span` that names `mangled`
    /// (the constructor of `host`, or a method of its interface) is a use of
    /// the class `class`, which the receiver `node` names and which may not
    /// be initialized yet. (A static member's `this` and `super` are no
    /// name's binding, and a dependency's class is defined before the tree
    /// runs.)
    fn note_named_class(
        &mut self,
        node: Node,
        (span, mangled): (submilli_front_end::Span, &MangledName),
        host: HostClass<'l>,
        class: &'l TypeSymbol,
    ) {
        let is_named = !matches!(
            node.kind(self.ast),
            SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword
        );
        if !is_named || !self.is_script_entry(class) {
            return;
        }
        if let Type::InterfaceRef { mangled, .. } = host.ty {
            self.externals
                .constructor_interfaces
                .insert(host.class.mangled_name.clone(), mangled.clone());
        }
        self.static_receivers
            .insert((span, mangled.clone()), class.mangled_name.clone());
    }

    /// The built-in class whose constructor the class `left` names inherits
    /// its statics from, with that class.
    fn host_receiver(&mut self, left: Node) -> Option<(HostClass<'l>, &'l TypeSymbol)> {
        let receiver = super::classes::skip_parentheses_and_assertions(self.ast, left);
        let class = self.named_receiver_class(receiver)?;
        Some((self.host_class_of(class)?, class))
    }

    /// Notes the read as a value or the call, at `node`, of the method
    /// `name` of the interface `owner` through the receiver `left`, where
    /// `left` names a class that inherits the method from a built-in's
    /// constructor (`Day.from`); whether it does. A value is the function
    /// the built-in's own name reads (`Day.from ===
    /// Temporal.PlainDate.from`); either is a use of the class it is
    /// reached through (the back end reads no constructor to call its
    /// method, so the call is listed as well as the receiver).
    #[inline(never)]
    pub(super) fn note_host_static_use(
        &mut self,
        node: Node,
        left: Node,
        (owner, name): (&TypeSymbol, &str),
    ) -> Step<bool> {
        let Some((host, class)) = self.host_receiver(left) else {
            return Ok(false);
        };
        if !host.declares(owner) {
            return Ok(false);
        }
        let receiver = super::classes::skip_parentheses_and_assertions(self.ast, left);
        let function = submilli_front_end::mangle::extend(&owner.mangled_name, name);
        let span = self.span(node)?;
        self.note_named_class(receiver, (span, &function), host, class);
        Ok(true)
    }

    /// Whether `left` names a class that inherits its statics from a
    /// built-in's constructor: a receiver of no value and no effect of its
    /// own, as a name of the global scope is.
    pub(super) fn is_host_receiver(&mut self, left: Node) -> bool {
        self.host_receiver(left).is_some()
    }

    /// Whether the class `left` names, or one between it and the built-in
    /// class `left` inherits its statics from, declares a static named
    /// `name`, which its `this` reads.
    pub(super) fn redeclares_host_static(&mut self, left: Node, name: &str) -> bool {
        let Some((host, class)) = self.host_receiver(left) else {
            return false;
        };
        let mut next = class;
        let mut seen = rustc_hash::FxHashSet::default();
        while next.mangled_name != host.class.mangled_name && seen.insert(&next.mangled_name) {
            if self.own_static(next, name).is_some() {
                return true;
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &next.kind
            else {
                return false;
            };
            let Some((parent, _)) = self.library.type_by_mangled(&extends.parent) else {
                return false;
            };
            next = parent;
        }
        false
    }

    /// Whether the access `node` through `super` names a static of a
    /// built-in's constructor.
    #[inline(never)]
    pub(super) fn is_super_host_static(&mut self, node: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        self.host_static_named(receiver).is_some()
    }

    /// The static method of a built-in's constructor that `callee` names
    /// through `super`, and its receiver; `None` for any other callee.
    #[inline(never)]
    pub(super) fn super_host_static_method(&mut self, callee: Node) -> Option<(Node, Method<'l>)> {
        let receiver = super::expressions::skip_parentheses(self.ast, callee.expression(self.ast));
        let (_, _, member) = self.host_static_named(receiver)?;
        let MemberKind::Method(key, sig) = member.kind else {
            return None;
        };
        let method = Method {
            owner: member.owner,
            key,
            sig,
            overload: None,
            at: self.member_name(callee),
        };
        Some((receiver, method))
    }

    /// The static that the member `symbol`, a built-in's constructor's, is
    /// where the `this` `left` of a static member's copy reaches it at a
    /// class below that declares one of its name (`static_copies`'
    /// `resolved_static`): that class's. `None` where none does (the
    /// constructor's own), and for any other member or receiver.
    pub(super) fn redeclared_host_static(
        &mut self,
        node: Node,
        left: Node,
        symbol: SymbolId,
    ) -> Step<Option<ClassMember<'l>>> {
        let receiver = super::classes::skip_parentheses_and_assertions(self.ast, left);
        if receiver.kind(self.ast) != SyntaxKind::ThisKeyword {
            return Ok(None);
        }
        // (By the member asked for: a key of several names is asked for each,
        // and the access names none.)
        let Some((host, running)) = self.host_receiver(receiver) else {
            return Ok(None);
        };
        let Some(member) = self.host_static(host, symbol) else {
            return Ok(None);
        };
        let MemberKind::Method(MemberKey::Named(name), sig) = member.kind else {
            return Ok(None);
        };
        let declared = ClassMember::new(host.class, ClassMemberKind::StaticMethod(name, sig));
        let found = self.resolved_static(declared, running);
        if found.owner.mangled_name == host.class.mangled_name {
            return Ok(None);
        }
        self.sharing.note_host_static();
        if running.mangled_name != found.owner.mangled_name {
            self.note_static_receiver(node, found, running)?;
        }
        Ok(Some(ClassMember {
            declared_symbol: Some(symbol),
            ..found
        }))
    }
}
