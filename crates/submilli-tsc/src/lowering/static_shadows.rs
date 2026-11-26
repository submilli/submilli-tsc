//! A class's own properties over the static fields it inherits (INT-067,
//! D-428).
//!
//! JavaScript's write of a static field through a subclass that inherits
//! it (`D.s = 2` of a `class D extends B {}` and `B`'s `static s`, or
//! `this.s = 2` of `D`'s static block) gives the subclass an own property:
//! `D.s` reads it from then on, and so does a subclass of `D` that has
//! none of its own, while `B.s` keeps its own; before the write, `D.s`
//! reads `B.s`, whatever `B.s` holds then. Upstream's contract has each
//! static field as one global of its class, so the lowering gives the
//! subclass two globals of its own, the property's value and whether it is
//! present, behind a static accessor of the subclass (a `StaticShadow`,
//! noted once by one walk of the script before any static is lowered):
//! its getter reads the value where it is present and the chain's
//! otherwise (the nearest class above with an own property of the name,
//! or the field's global), its setter writes the value and that it is
//! present. A read or a write of the field through the subclass, or
//! through a subclass of it, is then the accessor's (`classes`' routes of
//! a static accessor, D-425): its getter's or setter's call, and a
//! compound write both. A class written through no subclass is unchanged.
//!
//! The walk notes a write through a class it can name: by its name (in
//! parentheses or under `!`), or as the `this` of its static block, its
//! static field's initializer, or its static method or accessor (which
//! `receivers` names as the class only where it means it). A `delete` of a
//! static is row `static-field-init`'s (O-08 rejects the optional static
//! field that a `delete`, O-77, needs; PRF-008).
//!
//! The same walk of the script's written accesses answers two questions
//! of instances (INT-070): which static methods a write names (each held
//! in a static field, `is_written_static_method`), and which property
//! names a write of the script may name, with every field and parameter
//! property of a derived class (`is_written_member_name`): an optional
//! method of one of those names may hold an own property over it, maybe
//! `undefined` (CD-022), so `classes` no longer calls it as the
//! prototype's through `?.` or `!` (I-387).

use std::collections::BTreeMap;

use submilli_front_end::typed_ast::{TypedExprKind, TypedFunction, TypedStmtKind};
use submilli_front_end::{
    FieldSig, GenericParameters, Ident, MangledName, MethodSig, Type, TypeKind, TypeSymbol,
};

use super::classes::{ClassMember, ClassMemberKind};
use super::declarations::{ScriptType, StaticAccessor, StaticShadow};
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

/// The mark of a shadow's halves' keys among the class's statics, before a
/// static accessor's own suffix (`#<get>`, `#<set>`), by which the
/// validator knows a setter's call.
const HALF_MARK: &str = "#<own>";
/// The suffix of the name of a shadow's value's global.
const VALUE_SUFFIX: &str = "#<own>";
/// The suffix of the name of the global of whether a shadow is present.
const PRESENT_SUFFIX: &str = "#<present>";

/// The names of the properties a write of the script may name
/// (`Lowerer::is_written_member_name`).
#[derive(Default)]
pub(super) struct WrittenNames {
    /// The names.
    names: rustc_hash::FxHashSet<String>,
    /// Whether a write by a key of no literals may name any.
    any: bool,
    /// Whether a write by a key of number-like types of no literals may
    /// name any numeric name (`xs[i] = v`).
    numeric: bool,
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the static method `member` (its declaration, of a body) of a
    /// class of the script is written somewhere in the script (`C.sm = f`,
    /// through a subclass too): JavaScript's class property is then the
    /// written value from the write on, so the method is held in a static
    /// field of its own (`classes`), its function the field's first
    /// value, which calls, reads and writes reach as a field's. One walk of
    /// the script, the first time it is asked.
    pub(super) fn is_written_static_method(&mut self, member: Node) -> bool {
        if self.written_static_methods.is_none() {
            let ast = self.ast;
            let mut written = rustc_hash::FxHashSet::default();
            for node in self.written_accesses() {
                for symbol in self.written_symbols(node) {
                    for &declaration in &self.checker.sym(symbol).declarations {
                        if declaration.kind(ast) == SyntaxKind::MethodDeclaration
                            && declaration.body(ast).is_some()
                            && declaration
                                .modifier_flags(ast)
                                .intersects(ModifierFlags::STATIC)
                        {
                            written.insert(declaration);
                        }
                    }
                }
            }
            self.written_static_methods = Some(written);
        }
        self.written_static_methods
            .as_ref()
            .is_some_and(|written| written.contains(&member))
    }

    /// Whether a write of the script may name the property `name`: a
    /// written property access of the name, an element access by a key
    /// that is or may be the name (a literal key, a key of a type of
    /// literals one of which is the name), or by a key of a type of no
    /// literals alone (`o[k] = v` of a `k: string`), which may name any,
    /// but a numeric name alone where the key is number-like (`xs[i] =
    /// v`);
    /// and a data property a class of the script that extends another
    /// declares (a field or a parameter property, over a base's method of
    /// the name it is the instance's own property, which may be
    /// `undefined`, CD-022 (1)). One walk of the script, the first time it
    /// is asked.
    pub(super) fn is_written_member_name(&mut self, name: &str) -> bool {
        if self.written_member_names.is_none() {
            let ast = self.ast;
            let mut written = WrittenNames::default();
            for declaration in self.derived_class_declarations() {
                for member in declaration.members(ast).iter() {
                    if member.modifier_flags(ast).intersects(ModifierFlags::STATIC) {
                        continue;
                    }
                    match member.kind(ast) {
                        SyntaxKind::PropertyDeclaration => {
                            written.names.extend(self.class_member_name(member));
                        }
                        SyntaxKind::Constructor => {
                            for parameter in member.parameters(ast).iter() {
                                let parameter_name = parameter.name(ast);
                                if parameter
                                    .modifier_flags(ast)
                                    .intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
                                    && parameter_name.kind(ast) == SyntaxKind::Identifier
                                {
                                    written
                                        .names
                                        .insert(crate::sources::text_of(parameter_name.text(ast)));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            for node in self.written_accesses() {
                if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
                    written
                        .names
                        .insert(crate::sources::text_of(node.name(ast).text(ast)));
                    continue;
                }
                let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
                let Some(key_ty) = self.expression_facts(key).map(|facts| facts.ty) else {
                    written.any = true;
                    continue;
                };
                let members: Vec<crate::prelude::TypeId> = match &self.checker.ty(key_ty).data {
                    crate::prelude::TypeData::Union(union) => {
                        union.union_or_intersection.types.to_vec()
                    }
                    _ => vec![key_ty],
                };
                let literals = self.key_literals(key_ty);
                if literals.len() != members.len() {
                    // A key of number-like types names numeric names alone
                    // (`xs[i] = v`); any other may name any.
                    let numeric = members.iter().all(|&member| {
                        self.checker
                            .ty(member)
                            .flags
                            .intersects(crate::prelude::TypeFlags::NUMBER_LIKE)
                    });
                    if numeric {
                        written.numeric = true;
                    } else {
                        written.any = true;
                    }
                }
                written
                    .names
                    .extend(literals.into_iter().map(|literal| literal.name));
            }
            self.written_member_names = Some(written);
        }
        self.written_member_names.as_ref().is_some_and(|written| {
            written.any
                || written.names.contains(name)
                || (written.numeric && crate::prelude::is_numeric_literal_name(name))
        })
    }

    /// The declarations of the script's classes that extend another (an
    /// `extends` clause).
    fn derived_class_declarations(&self) -> Vec<Node> {
        let ast = self.ast;
        let Some(script) = self.library.script() else {
            return Vec::new();
        };
        script
            .classes()
            .map(|class| class.declaration)
            .filter(|declaration| {
                declaration
                    .heritage_clauses(ast)
                    .nodes(ast)
                    .iter()
                    .any(|clause| clause.token(ast) == SyntaxKind::ExtendsKeyword)
            })
            .collect()
    }

    /// The property and element accesses of the script that a write targets
    /// (an assignment, a compound or logical one, `++`, `--`, a pattern's
    /// or a loop's head's target, out of their parentheses), by one walk of
    /// the script.
    fn written_accesses(&self) -> Vec<Node> {
        let ast = self.ast;
        let mut accesses = Vec::new();
        let mut pending = vec![self.root];
        while let Some(node) = pending.pop() {
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
            if !matches!(
                node.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
                continue;
            }
            let mut target = node;
            while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                target = target.parent(ast);
            }
            if crate::ast::is_assignment_target(ast, target) {
                accesses.push(node);
            }
        }
        accesses
    }

    /// The members the written access `node` may name: the one the checker
    /// resolved, or, of an element by a key of several names (`C[k] = f` of
    /// a `k: "sm" | "x"`), each name's property of the receiver's type.
    fn written_symbols(&mut self, node: Node) -> Vec<crate::prelude::SymbolId> {
        let ast = self.ast;
        if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) {
            return vec![symbol];
        }
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return Vec::new();
        }
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let receiver = super::expressions::skip_parentheses(ast, node.expression(ast));
        let (Some(key_ty), Some(receiver_ty)) = (
            self.expression_facts(key).map(|facts| facts.ty),
            self.expression_facts(receiver).map(|facts| facts.ty),
        ) else {
            return Vec::new();
        };
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let mut symbols = Vec::new();
        for literal in self.key_literals(key_ty) {
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &literal.name);
            if !property.is_nil() {
                symbols.push(property);
            }
        }
        symbols
    }

    /// Notes every class's own properties over the static fields it
    /// inherits, once, by one walk of the script: each static field (of a
    /// class of the chain) written through a class of the script that
    /// inherits it, by its name, its `this` or `super` (module
    /// documentation); with the copies of the statics that read `this`,
    /// which a write through `this` or `super` runs in
    /// (`static_copies`), planned before and keyed after.
    pub(super) fn note_static_shadows(&mut self) {
        let Some(script) = self.library.script() else {
            return;
        };
        if script
            .classes()
            .next()
            .is_none_or(ScriptType::static_shadows_noted)
        {
            return;
        }
        let plan = self.plan_static_copies();
        // The fields written through each class, by its mangled name.
        let mut written: BTreeMap<MangledName, BTreeMap<String, Type>> = BTreeMap::new();
        for node in self.written_accesses() {
            for member in self.written_statics(node) {
                let ClassMemberKind::StaticField(name, _) = member.kind else {
                    continue;
                };
                for (through, ty) in self.written_own_properties(node, member) {
                    written
                        .entry(through.mangled_name.clone())
                        .or_default()
                        .insert(name.to_string(), ty);
                }
            }
        }
        for script_type in script.classes() {
            let shadows = match (
                script_type.built(),
                written.remove(&script_type.entry().mangled_name),
            ) {
                (Some(entry), Some(fields)) => shadows_of(script_type, entry, fields),
                _ => BTreeMap::new(),
            };
            script_type.note_static_shadows(shadows);
        }
        self.note_static_copies(&plan);
    }

    /// The classes the write `node` of the static field `member` gives an
    /// own property, each with the property's type (the field's it
    /// shadows): written through a class that inherits the field by its
    /// name, that class; through `this` of a static member, each class the
    /// member runs on (its own, and where it has copies each class
    /// extending it, `static_copies`) that has no static of the name of
    /// its own and inherits a static field of it, the nearest; through
    /// `super` in a static member, each class it runs on that has no
    /// static of the name of its own (JavaScript's `[[Set]]` from the
    /// base's prototype writes the receiver's own property where the base
    /// has a field), past which the nearest of the name is a field.
    fn written_own_properties(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
    ) -> Vec<(&'l TypeSymbol, Type)> {
        let ast = self.ast;
        let receiver = super::classes::skip_parentheses_and_assertions(ast, node.expression(ast));
        let name = member.name();
        match receiver.kind(ast) {
            SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword => {
                let through_super = receiver.kind(ast) == SyntaxKind::SuperKeyword;
                let mut properties = Vec::new();
                for class in self.static_member_runs_on(receiver, member.owner) {
                    let nearest = if through_super {
                        if self.declares_own_static(class, name) {
                            continue;
                        }
                        self.parent_class(class)
                            .and_then(|parent| self.declared_static_along(parent, name))
                    } else {
                        self.declared_static_along(class, name)
                    };
                    if let Some(field) = nearest
                        && field.owner.mangled_name != class.mangled_name
                        && let ClassMemberKind::StaticField(_, sig) = field.kind
                    {
                        let ty = submilli_front_end::ObjectField::widen_optional(
                            sig.optional,
                            sig.ty.clone(),
                        );
                        properties.push((class, ty));
                    }
                }
                properties
            }
            _ => {
                let ClassMemberKind::StaticField(_, sig) = member.kind else {
                    return Vec::new();
                };
                match self.named_class_extending(receiver, member.owner) {
                    Some(through) if through.mangled_name != member.owner.mangled_name => {
                        let ty = submilli_front_end::ObjectField::widen_optional(
                            sig.optional,
                            sig.ty.clone(),
                        );
                        vec![(through, ty)]
                    }
                    _ => Vec::new(),
                }
            }
        }
    }

    /// The classes of the script that the static member whose `this` or
    /// `super` `receiver` is runs on, where that member is of a class
    /// that is `owner` or extends it (through `super`, of any class): a
    /// static block's or a static field's initializer's, its class; a
    /// static method's or accessor's, its class, and each class extending
    /// it where it has copies (`static_copies`). None elsewhere.
    fn static_member_runs_on(&mut self, receiver: Node, owner: &TypeSymbol) -> Vec<&'l TypeSymbol> {
        let ast = self.ast;
        let container = crate::ast::get_this_container(ast, receiver, false, false);
        let is_static_member = match container.kind(ast) {
            SyntaxKind::ClassStaticBlockDeclaration => true,
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => container
                .modifier_flags(ast)
                .intersects(ModifierFlags::STATIC),
            _ => false,
        };
        if !is_static_member {
            return Vec::new();
        }
        let Some(class) = self
            .library
            .script()
            .and_then(|script| script.of_declaration(container.parent(ast)))
            .and_then(ScriptType::built)
        else {
            return Vec::new();
        };
        let through_super = receiver.kind(ast) == SyntaxKind::SuperKeyword;
        if !through_super && self.class_extending(class, owner).is_none() {
            return Vec::new();
        }
        let mut runs_on = vec![class];
        if self.copied_declarations.contains(&container) {
            runs_on.extend(self.lowered_subclasses(class));
        }
        runs_on
    }

    /// The class `class` extends, where it is a class.
    fn parent_class(&mut self, class: &TypeSymbol) -> Option<&'l TypeSymbol> {
        let TypeKind::Class {
            extends: Some(extends),
            ..
        } = &class.kind
        else {
            return None;
        };
        self.library
            .type_by_mangled(&extends.parent)
            .map(|(parent, _)| parent)
    }

    /// Whether the class `class` declares a static named `name` (a field,
    /// a method, an accessor's property; no own property over a field is
    /// noted yet).
    fn declares_own_static(&self, class: &'l TypeSymbol, name: &str) -> bool {
        self.own_static(class, name).is_some()
    }

    /// The static named `name` that the nearest class from `class` up its
    /// chain that declares one declares (an own property over a field is
    /// none: shadows are not noted yet).
    fn declared_static_along(
        &mut self,
        class: &'l TypeSymbol,
        name: &str,
    ) -> Option<ClassMember<'l>> {
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return None;
            }
            if let Some(own) = self.own_static(entry, name) {
                return Some(own);
            }
            next = self.parent_class(entry);
        }
        None
    }

    /// The members the access `node` may write: the one the checker
    /// resolved, or, of an element by a key of several names (`D[k] = 1`
    /// of a `k: "s" | "t"`), the static each name names along the chain of
    /// the class the receiver names (`class_keys`).
    fn written_statics(&mut self, node: Node) -> Vec<ClassMember<'l>> {
        let ast = self.ast;
        if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) {
            return self.class_member(symbol).into_iter().collect();
        }
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return Vec::new();
        }
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let Some(key_ty) = self.expression_facts(key).map(|facts| facts.ty) else {
            return Vec::new();
        };
        let receiver = super::classes::skip_parentheses_and_assertions(ast, node.expression(ast));
        let Some(class) = self.receiver_class(receiver) else {
            return Vec::new();
        };
        let mut members = Vec::new();
        for literal in self.key_literals(key_ty) {
            if let Some(member) = self.static_field_along(class, &literal.name) {
                members.push(member);
            }
        }
        members
    }

    /// The class of the script that the static receiver `receiver` names:
    /// by its name, or as the `this` of a static member of its own.
    fn receiver_class(&mut self, receiver: Node) -> Option<&'l TypeSymbol> {
        let ast = self.ast;
        if receiver.kind(ast) == SyntaxKind::ThisKeyword {
            let container = crate::ast::get_this_container(ast, receiver, false, false);
            return self
                .library
                .script()?
                .of_declaration(container.parent(ast))?
                .built();
        }
        if receiver.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.expression_facts(receiver)?.symbol?;
        let super::declared::TypeDeclaration::Declared(class, _) = self.type_declaration(symbol)
        else {
            return None;
        };
        matches!(class.kind, TypeKind::Class { .. }).then_some(class)
    }

    /// The static field `name` of the nearest class from `class` up its
    /// chain that declares it.
    fn static_field_along(&mut self, class: &'l TypeSymbol, name: &str) -> Option<ClassMember<'l>> {
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return None;
            }
            let TypeKind::Class {
                static_fields,
                extends,
                ..
            } = &entry.kind
            else {
                return None;
            };
            if let Some((name, sig)) = static_fields.get_key_value(name) {
                return Some(ClassMember::new(
                    entry,
                    ClassMemberKind::StaticField(name, sig),
                ));
            }
            next = match extends {
                Some(extends) => self
                    .library
                    .type_by_mangled(&extends.parent)
                    .map(|(parent, _)| parent),
                None => None,
            };
        }
        None
    }

    /// The globals and the accessor's functions of the own properties of
    /// the class `script_type` over static fields (`entry`, the class's
    /// built entry, declared at `statement`), where the walk is (the
    /// class's declaration point, before its static initializers): each
    /// present global set to `false`, its value's global declared (the
    /// getter reads it only once present), the getter and the setter
    /// functions of the tree. Their keys are the class's static methods'
    /// (`lower_class_declaration`).
    pub(super) fn lower_static_shadows(
        &mut self,
        script_type: &'l ScriptType,
        entry: &'l TypeSymbol,
        statement: Node,
    ) -> Step<()> {
        let Some(shadows) = script_type.static_shadows() else {
            return Ok(());
        };
        let ast = self.ast;
        let span = self.span(statement.name(ast))?;
        let class = &entry.mangled_name;
        let class_name = script_type.name();
        for (name, shadow) in shadows {
            let Some(ty) = shadow.accessor.getter.clone() else {
                return Err(Stop::Failed(internal("a static shadow has no getter")));
            };
            let label = format!("{class_name}.{name}");
            self.collect_shapes(&ty);
            // Whether it is present: not yet.
            let absent = self.push_expr(TypedExprKind::Boolean(false), span, Type::Boolean)?;
            let present_ident = Ident {
                name: format!("{label}{PRESENT_SUFFIX}"),
                span,
            };
            let assignment = self.push_stmt(
                TypedStmtKind::AssignGlobal {
                    ident: present_ident.clone(),
                    mangled: shadow.present.clone(),
                    target_ty: Type::Boolean,
                    value: absent,
                },
                span,
            )?;
            self.typed_ast.top_level_statements.push(assignment);
            let value_ident = Ident {
                name: format!("{label}{VALUE_SUFFIX}"),
                span,
            };
            for (ident, mangled, global_ty) in [
                (present_ident.clone(), &shadow.present, Type::Boolean),
                (value_ident.clone(), &shadow.value, ty.clone()),
            ] {
                self.typed_ast
                    .rebindable_globals
                    .insert(mangled.clone(), ident.name.clone());
                self.typed_ast
                    .globals
                    .push(submilli_front_end::typed_ast::TypedGlobal {
                        name: ident,
                        mangled_name: mangled.clone(),
                        ty: global_ty,
                        kind: submilli_front_end::typed_ast::GlobalKind::Const,
                        doc: None,
                        span,
                    });
            }
            // The getter: the value where it is present, the chain's
            // otherwise.
            let present = self.push_expr(
                TypedExprKind::GlobalRef {
                    mangled: shadow.present.clone(),
                    name: present_ident.clone(),
                },
                span,
                Type::Boolean,
            )?;
            let own = self.push_expr(
                TypedExprKind::GlobalRef {
                    mangled: shadow.value.clone(),
                    name: value_ident.clone(),
                },
                span,
                ty.clone(),
            )?;
            let inherited = self.inherited_static_read(entry, name, &ty, span)?;
            let read = self.push_expr(
                TypedExprKind::Ternary {
                    cond: present,
                    then_: own,
                    else_: inherited,
                },
                span,
                ty.clone(),
            )?;
            let ret = self.push_stmt(TypedStmtKind::Return(Some(read)), span)?;
            let body = self.push_stmt(TypedStmtKind::Block(vec![ret]), span)?;
            self.typed_ast.functions.push(TypedFunction {
                name: Ident {
                    name: format!("{class_name}.get {name}"),
                    span,
                },
                mangled_name: super::classes::static_accessor_function(
                    class,
                    &shadow.accessor,
                    true,
                ),
                generics: GenericParameters::default(),
                params: Vec::new(),
                return_type: ty.clone(),
                type_predicate: None,
                body,
                doc: None,
                span,
            });
            // The setter: the value, then present.
            let param = Ident {
                name: "value".to_string(),
                span,
            };
            let written = self.push_expr(
                TypedExprKind::LocalRef {
                    ident: param.clone(),
                    boxed: false,
                },
                span,
                ty.clone(),
            )?;
            let store = self.push_stmt(
                TypedStmtKind::AssignGlobal {
                    ident: value_ident,
                    mangled: shadow.value.clone(),
                    target_ty: ty.clone(),
                    value: written,
                },
                span,
            )?;
            let yes = self.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)?;
            let mark = self.push_stmt(
                TypedStmtKind::AssignGlobal {
                    ident: present_ident,
                    mangled: shadow.present.clone(),
                    target_ty: Type::Boolean,
                    value: yes,
                },
                span,
            )?;
            let body = self.push_stmt(TypedStmtKind::Block(vec![store, mark]), span)?;
            self.typed_ast.functions.push(TypedFunction {
                name: Ident {
                    name: format!("{class_name}.set {name}"),
                    span,
                },
                mangled_name: super::classes::static_accessor_function(
                    class,
                    &shadow.accessor,
                    false,
                ),
                generics: GenericParameters::default(),
                params: vec![submilli_front_end::typed_ast::TypedParam {
                    name: param,
                    optional: false,
                    ty: ty.clone(),
                    boxed: false,
                    rest: false,
                    default: None,
                }],
                return_type: Type::Void,
                type_predicate: None,
                body,
                doc: None,
                span,
            });
        }
        Ok(())
    }

    /// The read of the static field `name` of the type `ty` that the class
    /// `entry` inherits, where the class has no own property of it: the
    /// getter's call of the nearest class above with one, or the field's
    /// global.
    fn inherited_static_read(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
        ty: &Type,
        span: submilli_front_end::Span,
    ) -> Step<submilli_front_end::ExprId> {
        let kind = self.inherited_static_read_kind(entry, name, span)?;
        self.push_expr(kind, span, ty.clone())
    }

    /// The read of [`Self::inherited_static_read`], not yet pushed: also
    /// `super.s` of a static member of `entry` (`inheritance`).
    pub(super) fn inherited_static_read_kind(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
        span: submilli_front_end::Span,
    ) -> Step<TypedExprKind> {
        let mut next = match &entry.kind {
            TypeKind::Class { extends, .. } => {
                extends.as_ref().map(|extends| extends.parent.clone())
            }
            _ => None,
        };
        let mut seen = std::collections::BTreeSet::new();
        while let Some(mangled) = next.take() {
            if !seen.insert(mangled.clone()) {
                break;
            }
            let Some((class, _)) = self.library.type_by_mangled(&mangled) else {
                break;
            };
            if let Some((_, shadow)) = self
                .library
                .script()
                .and_then(|script| script.of_entry(class))
                .and_then(|script_type| script_type.static_shadow(name))
            {
                let mangled = super::classes::static_accessor_function(
                    &class.mangled_name,
                    &shadow.accessor,
                    true,
                );
                return Ok(TypedExprKind::Call {
                    mangled,
                    args: Vec::new(),
                    type_predicate: None,
                });
            }
            let TypeKind::Class {
                static_fields,
                extends,
                ..
            } = &class.kind
            else {
                break;
            };
            if static_fields.contains_key(name) {
                return Ok(TypedExprKind::GlobalRef {
                    mangled: submilli_front_end::mangle::static_member(&class.mangled_name, name),
                    name: Ident {
                        name: format!("{}.{name}", class.name),
                        span,
                    },
                });
            }
            next = extends.as_ref().map(|extends| extends.parent.clone());
        }
        Err(Stop::Failed(internal(
            "a static shadow's field is declared by no class of the chain",
        )))
    }
}

/// The key of each static method's function among a class's statics, by
/// its name, a held one's too (`held`, a static method a write names,
/// `static_shadows`), with the set of the keys and names taken, which the
/// static accessors' halves take theirs past (`static_accessor_keys`). A
/// static method keeps its name as its key unless an instance's method
/// `static#<name>` takes that function's name too (upstream composes a
/// method's as `<class>#<method>`, I-335), when [`STATIC_METHOD_SUFFIX`] is
/// written after it until the key is taken by nothing; a held one's key is
/// its name and [`HELD_SUFFIX`], written again likewise. Every key is then
/// taken, in the order of the names, so no two are equal; the statics'
/// names are taken from the start, so no key is another static's name.
/// Each key takes at most one more suffix than there are keys taken.
pub(super) fn static_function_keys(
    statics: &BTreeMap<String, MethodSig>,
    held: &std::collections::BTreeSet<String>,
    static_fields: &BTreeMap<String, FieldSig>,
    methods: &BTreeMap<String, MethodSig>,
) -> (BTreeMap<String, String>, std::collections::BTreeSet<String>) {
    let instance_static = format!("static{}", submilli_front_end::mangle::SEP);
    let instance: std::collections::BTreeSet<&str> = methods
        .keys()
        .filter_map(|name| name.strip_prefix(instance_static.as_str()))
        .collect();
    let mut taken: std::collections::BTreeSet<String> = statics
        .keys()
        .chain(static_fields.keys())
        .cloned()
        .chain(instance.iter().map(|name| (*name).to_string()))
        .collect();
    let mut keys = BTreeMap::new();
    for name in statics.keys() {
        let key = if instance.contains(name.as_str()) {
            let mut key = format!("{name}{STATIC_METHOD_SUFFIX}");
            while taken.contains(&key) {
                key.push_str(STATIC_METHOD_SUFFIX);
            }
            key
        } else {
            name.clone()
        };
        taken.insert(key.clone());
        keys.insert(name.clone(), key);
    }
    for name in held {
        let mut key = format!("{name}{HELD_SUFFIX}");
        while taken.contains(&key) {
            key.push_str(HELD_SUFFIX);
        }
        taken.insert(key.clone());
        keys.insert(name.clone(), key);
    }
    (keys, taken)
}

/// The suffix of a held static method's function's key
/// ([`static_function_keys`]).
const HELD_SUFFIX: &str = "#<held>";

/// The suffix a static method's key takes past a clash
/// ([`static_function_keys`]).
const STATIC_METHOD_SUFFIX: &str = "#<static>";

impl Lowerer<'_, '_> {
    /// The function of the tree the static method `name` of the class
    /// `owner` is, a held one's too: `<class>#static#<key>` (upstream's
    /// `mangle::static_member`), its key the one its class's entry noted
    /// (`static_function_keys`); of a class of the global scope, its name.
    pub(super) fn static_method_function(&self, owner: &TypeSymbol, name: &str) -> MangledName {
        let key = self
            .library
            .script()
            .and_then(|script| script.of_entry(owner))
            .and_then(|script_type| script_type.static_key(name))
            .unwrap_or(name);
        submilli_front_end::mangle::static_member(&owner.mangled_name, key)
    }
}

/// The own properties of the class `script_type` (`entry`) over the static
/// fields `fields` (by name, each of its type), each with its accessor's
/// keys and its globals' names apart from every other static of the class
/// (each suffix written again while a static is so named: a static of a
/// string name may be, `static "s#<own>#<get>"`).
fn shadows_of(
    script_type: &ScriptType,
    entry: &TypeSymbol,
    fields: BTreeMap<String, Type>,
) -> BTreeMap<String, StaticShadow> {
    let TypeKind::Class {
        methods,
        statics,
        static_fields,
        ..
    } = &entry.kind
    else {
        return BTreeMap::new();
    };
    let instance_static = format!("static{}", submilli_front_end::mangle::SEP);
    let mut taken: std::collections::BTreeSet<String> = statics
        .keys()
        .chain(static_fields.keys())
        .cloned()
        .chain(
            methods
                .keys()
                .filter_map(|name| name.strip_prefix(instance_static.as_str()))
                .map(str::to_string),
        )
        .collect();
    // (Every static method's key, a held one's too.)
    if let Some(keys) = script_type.static_keys() {
        taken.extend(keys.values().cloned());
    }
    if let Some(accessors) = script_type.static_accessors() {
        for accessor in accessors.values() {
            taken.extend(accessor.keys.iter().cloned());
        }
    }
    let mut key_of = |name: &str, suffix: &str| {
        let mut key = format!("{name}{suffix}");
        while taken.contains(&key) {
            key.push_str(suffix);
        }
        taken.insert(key.clone());
        key
    };
    fields
        .into_iter()
        .map(|(name, ty)| {
            let keys = [true, false].map(|is_getter| {
                let suffix = format!(
                    "{HALF_MARK}{}",
                    super::classes::static_accessor_suffix(is_getter)
                );
                key_of(&name, &suffix)
            });
            let value = key_of(&name, VALUE_SUFFIX);
            let present = key_of(&name, PRESENT_SUFFIX);
            let shadow = StaticShadow {
                accessor: StaticAccessor {
                    getter: Some(ty.clone()),
                    setter: Some(ty),
                    keys,
                },
                value: submilli_front_end::mangle::static_member(&entry.mangled_name, &value),
                present: submilli_front_end::mangle::static_member(&entry.mangled_name, &present),
            };
            (name, shadow)
        })
        .collect()
}

/// An internal failure of the lowering of a static's own property.
fn internal(message: &str) -> submilli_front_end::compiler_error::CompilerFailure {
    submilli_front_end::compiler_error::CompilerFailure::Internal {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}
