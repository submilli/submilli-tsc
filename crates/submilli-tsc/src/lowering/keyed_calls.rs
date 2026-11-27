//! Calls of a value's method by a key of several names (I-401): `s[k]()` of
//! a `k: "toUpperCase" | "toLowerCase"`, `xs[k](3)` of a `k: "push" |
//! "unshift"`, `c[k]()` of a class's instance and a `k: "a" | "b"` that
//! names two of its methods.
//!
//! JavaScript reads the property of the key's name off the receiver and
//! calls it with the receiver as `this`. A method is no value the tree
//! holds (a built-in's or a class's read as a value is CD-020 (a)'s,
//! EXT-001), so the call is one call of a method per name: the receiver is
//! held, then the key by its name, then the arguments (as a dispatch holds
//! them, `dispatch`), and the key's name is tested, each branch the call of
//! the method it names on the held receiver, with the held arguments, as
//! the receiver's values call that member (a group's branch, or the chain
//! of the groups' tags; a class's instance viewed as the class):
//!
//! ```text
//! Sequence { const #member_n = s; const #key_n = k; } #key_n === "toUpperCase" ? <#member_n.toUpperCase()> : <#member_n.toLowerCase()>
//! ```
//!
//! The order is JavaScript's but for the member's read, which no method's
//! read observes: the receiver, the key, the arguments, the call. The key's
//! type holds the names, so its last name is called untested. A key that
//! names an element is not this module's, nor one whose names are all
//! fields (a function a property holds), called as the value its read
//! reads (`keyed`); one that names a method and a field, whose function the
//! call reads before the arguments, is refused (owner INT-075, I-413).

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, Span, StmtId, Type};

use super::dispatch::{Group, Reading, Site, Tag, Temporary, Use, group_method};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind};

/// What the names of a call's key of several names are.
enum KeyNamed<'l> {
    /// Methods, each of every value of the receiver.
    Methods(Vec<NamedMethod<'l>>),
    /// Methods of some names, and fields' functions of the others.
    WithFields,
}

/// A member of one class's instance by its name.
enum ClassNamed<'l> {
    /// A method, of the class's group.
    Method(Group<'l>),
    /// A property (a field, an accessor's), which may hold a function.
    Field,
}

/// A method a key's name names, as the receiver's values call it.
struct NamedMethod<'l> {
    /// The name.
    name: String,
    /// The groups of the receiver's values for the member, each of which
    /// calls it as a method.
    groups: Vec<Group<'l>>,
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the call `node` of the callee `callee` is a call of a
    /// method by a key of several names ([`Self::lower_call_by_key_names`]):
    /// an element access by a key that is no literal, whose values are
    /// strings that name members alone, two at least, each of which every
    /// value of the receiver calls as a method (an interface's, a part's
    /// of its intersection or a class's), none of them generic. As many
    /// lookups as the key's names.
    /// A key whose names are methods of some and fields of others (a
    /// class's method and its property that holds a function) is this
    /// route's too, refused ([`KeyNamed::WithFields`]).
    pub(super) fn calls_by_key_names(&mut self, node: Node, callee: Node) -> bool {
        self.key_name_methods(node, callee).is_some()
    }

    /// The methods the key of the callee `callee` of the call `node` names
    /// ([`Self::calls_by_key_names`]); `None` where it names no such methods:
    /// a name some values have as a generic method, or as a method beside
    /// other values' fields, is called as the value its read reads, and so
    /// is a key whose names are all fields.
    fn key_name_methods(&mut self, node: Node, callee: Node) -> Option<KeyNamed<'l>> {
        let ast = self.ast;
        if callee.kind(ast) != SyntaxKind::ElementAccessExpression {
            return None;
        }
        let key = super::expressions::skip_parentheses(ast, callee.argument_expression(ast));
        if super::elements::is_literal_key(ast, key) {
            return None;
        }
        let names = self.key_names(key)?;
        if !names.elements.is_empty() || names.members.len() < 2 {
            return None;
        }
        let left = callee.expression(ast);
        // (A name of the global scope's members by such a key are
        // `key_names`' reads, called as the value they read.)
        if self.named_receiver(left).is_some() {
            return None;
        }
        // Only where the key's read reads a method as a value (a
        // built-in's, a class's), which the read's route refuses: a key
        // whose values read every name by name (an object's fields, a
        // script interface's members) is called as the value its read
        // reads.
        if !self.key_reads_a_method(left, &names.members) {
            return None;
        }
        let mut methods = Vec::with_capacity(names.members.len());
        let mut fields = false;
        for (name, _) in names.members {
            let groups = match self.class_named(left, &name) {
                Some(ClassNamed::Method(group)) => vec![group],
                Some(ClassNamed::Field) => {
                    fields = true;
                    continue;
                }
                None => self.member_groups(left, &name, Use::Call)?,
            };
            let called: Vec<Option<bool>> = groups
                .iter()
                .map(|group| {
                    group_method(group.reading, key).map(|method| method.sig.generics.is_empty())
                })
                .collect();
            if called.is_empty() {
                return None;
            }
            // (A value of no such member, `Absent`, a hidden error's: not
            // this route's.)
            if groups
                .iter()
                .any(|group| matches!(group.reading, Reading::Absent))
            {
                return None;
            }
            if called.iter().all(Option::is_none) {
                fields = true;
                continue;
            }
            // (A name some values have as a method and others hold in a
            // field, and a generic method, whose call through the key's
            // union of generic function types is row
            // `generic-value-conversions`' STC0036 (O-141): called as the
            // value its read reads.)
            if !called.iter().all(|plain| *plain == Some(true)) {
                return None;
            }
            methods.push(NamedMethod { name, groups });
        }
        match (methods.is_empty(), fields) {
            (true, _) => None,
            (false, true) => Some(KeyNamed::WithFields),
            (false, false) => Some(KeyNamed::Methods(methods)),
        }
    }

    /// Whether a value of the receiver `left` reads one of the key's names
    /// `names` as a method no read holds as a value: a one class's
    /// instance's method, or by the read's groups, an interface's method
    /// read off the prototype or a class's (`dispatch`' readings).
    fn key_reads_a_method(
        &mut self,
        left: Node,
        names: &[(String, crate::prelude::TypeId)],
    ) -> bool {
        names.iter().any(|(name, _)| {
            matches!(self.class_named(left, name), Some(ClassNamed::Method(_)))
                || self
                    .member_groups(left, name, Use::Read)
                    .is_some_and(|groups| {
                        groups.iter().any(|group| match group.reading {
                            Reading::Method(_) => true,
                            Reading::Class(_) => group_method(group.reading, left).is_some(),
                            _ => false,
                        })
                    })
        })
    }

    /// The member `name` of the receiver `left` where its value is one
    /// class's instance that has it: a method's group, the class's as a
    /// dispatch over classes reads it (`Reading::Class`), called on the
    /// receiver viewed as the class's instance; or a property. `None` for
    /// any other receiver or member.
    fn class_named(&mut self, left: Node, name: &str) -> Option<ClassNamed<'l>> {
        let values = self.receiver_values(left)?;
        let [(value, Tag::Object)] = values.as_slice() else {
            return None;
        };
        // (A type parameter's value through its bound, a class's instance,
        // as the class's route reads it: `t[k]()` of a `T extends P`.)
        let value = match self.generic_constraint(*value) {
            Some(constraint) => constraint,
            None => *value,
        };
        let (class, member) = self.class_reading(value, name)?;
        let reading = Reading::Class(member);
        if group_method(reading, left).is_none() {
            return Some(ClassNamed::Field);
        }
        Some(ClassNamed::Method(Group {
            tag: Tag::Object,
            class: Some(class),
            types: vec![value],
            reading,
        }))
    }

    /// The call `node` of a method of the receiver of the callee `callee`
    /// by a key of several names ([`Self::calls_by_key_names`]; see the
    /// module documentation): a `Sequence` that holds the receiver, the key
    /// by its name and the arguments, then the chain of the tests of the
    /// key's name, each branch the call of the method it names. The
    /// `Sequence` is at the node's level of the tree; its declarations and
    /// its chain one below it.
    pub(super) fn lower_call_by_key_names(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let methods = match self.key_name_methods(node, callee) {
            Some(KeyNamed::Methods(methods)) => methods,
            Some(KeyNamed::WithFields) => {
                let text = self.source_text(callee);
                let construct = format!(
                    "a call of `{text}` by a key of several names, some of which name a function a field holds"
                );
                let note = format!(
                    "JavaScript reads the member of the key's name, a field's function before the arguments are evaluated; the lowering calls the method each name names on the held receiver with the held arguments, and a field's function read before them is not built yet (owner INT-075, I-413): call each name's member in its own branch (`k === \"a\" ? {left}.a() : {left}.b()`)",
                    left = self.source_text(callee.expression(self.ast)),
                );
                return Err(self.refuse_with_note(node, &construct, note));
            }
            // A defence: the call's route asks first.
            None => return Err(self.refuse_kind(node)),
        };
        // (An overloaded method, which TypeScript calls by the overload the
        // arguments fit, is refused as its call is; a class's or an
        // interface's overloads are refused at their declaration first.)
        let ast = self.ast;
        let key = callee.argument_expression(ast);
        for method in &methods {
            for group in &method.groups {
                if let Some(called) = group_method(group.reading, key) {
                    self.refuse_overloaded_method(node, &called)?;
                }
            }
        }
        // A defence: the pin rejects type arguments to a callee of no type
        // parameter (TS2558).
        if !node.type_arguments(ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        let ty = self.recorded_type(node)?;
        let site = Site {
            node,
            left: callee.expression(ast),
            arguments: self.call_arguments(node),
            used: Use::Call,
            ty: ty.clone(),
            callee: None,
            held: None,
            optional: false,
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.key_name_calls_in(&site, key, span, &methods);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The held receiver, key and arguments of
    /// [`Self::lower_call_by_key_names`] and its chain, at its statements'
    /// level.
    fn key_name_calls_in(
        &mut self,
        site: &Site,
        key: Node,
        span: Span,
        methods: &[NamedMethod<'l>],
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let (mut stmts, receiver) = self.hold_receiver(site, span)?;
        let (held_key, held_name) = self.hold_key_name(key, span)?;
        stmts.push(held_key);
        let held = self.hold_arguments(&site.arguments, &mut stmts)?;
        let calls = KeyNameCalls {
            site,
            receiver: &receiver,
            key: &held_name,
            key_node: key,
            held: &held,
        };
        let chain = self.key_name_chain(&calls, methods)?;
        Ok((stmts, chain))
    }

    /// The chain of the tests of the held key's name, at the current
    /// level: `#key_n === "<name>" ? <call> : <the rest>`, its test and
    /// branches a level below it; the last method's call untested. One call
    /// a method, each a level of the tree deeper (`enter`).
    fn key_name_chain(
        &mut self,
        calls: &KeyNameCalls<'_>,
        methods: &[NamedMethod<'l>],
    ) -> Step<ExprId> {
        let node = calls.site.node;
        let Some((first, rest)) = methods.split_first() else {
            // A defence: a key of several names names a method.
            return Err(self.refuse_kind(node));
        };
        if rest.is_empty() {
            return self.key_name_call(calls, first);
        }
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self
            .key_test(node, span, calls.key, &first.name)
            .and_then(|test| {
                let then = self.key_name_call(calls, first)?;
                let otherwise = self.key_name_chain(calls, rest)?;
                Ok((test, then, otherwise))
            });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            calls.site.ty.clone(),
        )
    }

    /// The call of the method `method` on the held receiver with the held
    /// arguments, at the current level: its one group's call on the
    /// receiver's view, or the chain of its groups' tags.
    fn key_name_call(
        &mut self,
        calls: &KeyNameCalls<'_>,
        method: &NamedMethod<'l>,
    ) -> Step<ExprId> {
        let node = calls.site.node;
        let key = calls.key_node;
        let site = Site {
            node,
            left: calls.site.left,
            arguments: Vec::new(),
            used: Use::Call,
            ty: calls.site.ty.clone(),
            callee: None,
            held: None,
            optional: false,
        };
        let name = method.name.clone();
        let held = calls.held;
        let mut branch = |lowerer: &mut Self, group: &Group<'l>, viewed: Option<ExprId>| {
            // A defence: a method's branch has its view, and the group calls
            // the member as a method (`key_name_methods`).
            let (Some(receiver), Some(called)) = (viewed, group_method(group.reading, key)) else {
                return Err(lowerer.refuse_kind(node));
            };
            lowerer.held_method_call(node, (&called, &group.types, &name), None, receiver, held)
        };
        match method.groups.as_slice() {
            [group] => self.branch(&site, calls.receiver, group, &mut branch),
            groups => self.chain(&site, calls.receiver, groups, &mut branch),
        }
    }
}

/// What a call by a key of several names holds: the site, the held
/// receiver, the key by its name and the arguments.
struct KeyNameCalls<'c> {
    site: &'c Site,
    receiver: &'c super::dispatch::HeldReceiver,
    key: &'c Temporary,
    /// The key as written, which each method's span names.
    key_node: Node,
    held: &'c [Temporary],
}
