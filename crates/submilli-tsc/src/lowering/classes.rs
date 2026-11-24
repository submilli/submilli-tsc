//! A script's classes (INT-024, D-414): a class of the script's top level
//! with no `extends` and no type parameters, of its own or of its
//! methods, is a `TypedClassDecl` of the typed AST and a class entry of
//! the script's package (`TypeKind::Class`), under its mangled name, as
//! upstream's front end declares one (`typechecker/infer/classes.rs`).
//!
//! - **The entry** is built with the script's other types
//!   (`declarations`), from the checker's types of the members, so a type
//!   that names the class (`ClassRef`), a `new`, a member read, write or
//!   call and the class tables (`runtime_tests`) read it as they read a
//!   class of the global scope. Its fields are the instance's properties:
//!   each field, each parameter property, and each accessor's property
//!   (its getter's type, `readonly` without a setter); its methods, its
//!   accessors, its constructor's parameters, its statics and its static
//!   fields, each with its visibility (`public`, `private`, `protected`,
//!   CD-006's `Visibility::Protected`), and the interfaces it implements.
//! - **The declaration** holds the bodies, which the walk lowers after the
//!   script's top level, as it lowers its functions' (each body may read
//!   every global wherever it is declared): the instance fields'
//!   initializers, which run before the constructor's body as JavaScript
//!   runs them (upstream's codegen runs the initializers, then the
//!   parameters' defaults, then the parameter properties' copies, then the
//!   body: `emit_ctor_init`), the constructor, each method and each
//!   accessor. A body's `this` is the instance (`This`, of the class's
//!   type).
//! - **Where the class is declared** it runs its static fields'
//!   initializers, in the order of the source, as top-level statements:
//!   each static field is a `const` global `<C>.<f>`
//!   (`<class>#static#<f>`, rebindable where it is not `readonly`), and
//!   the class's place among the top-level statements is its
//!   `class_declaration_points` entry, from which the back end guards a use
//!   of the class before its declaration as JavaScript does
//!   (`ReferenceError`, `codegen/init_guard.rs`). A static method is a
//!   function of the tree, `<C>.<m>` (`<class>#static#<m>`).
//!
//! A class's `this` type (the type of `this`, a method's `: this`) is the
//! class in its members; a call of its member through a subclass's
//! instance is of the type the checker gives it there (`inheritance`).
//!
//! A class's base, its `super` and what it inherits are `inheritance`'s
//! (INT-063); an `abstract` method is a method whose body throws a
//! `TypeError`, an abstract accessor an accessor of throwing bodies (no
//! instance reaches one: an abstract class constructed, a class that
//! leaves one unimplemented and an abstract property are refused, D-423).
//!
//! What a class does not lower is refused with its owner: at the class,
//! type parameters (INT-064), a decorator (row `decorators`, PRF-001); at
//! a member, a `#private` name (INT-065: no form of the contract hides a
//! member from the object's keys), a generic method (INT-064), the
//! overloads of a method or of the constructor (row `overloads`,
//! EXT-001), an optional method, an auto-accessor, a static accessor, a
//! static block, an index signature, a member of an intersection with a
//! class's instance and an element by a key that names no one member
//! (INT-066, D-418); a static field of no initializer (row
//! `static-field-init`, O-08, PRF-008). A class declared below the top
//! level and a class expression are row `nested-classes`' (EXT-001), and
//! a class read as a value row `class-values`' (EXT-001).

use std::collections::BTreeMap;

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{
    AccessorSig, FieldSig, GenericParameters, MangledName, MethodSig, Param, Type, TypeKind,
    TypeSymbol, Visibility,
};

use super::declarations::ScriptType;
use super::script::{Lowerer, Step, Stop, present};
use super::structures::without_undefined;
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

/// The entry of a class before it is built: what a type that names it
/// reads (its type parameters).
pub(super) fn class_stub(generics: GenericParameters) -> TypeKind {
    TypeKind::Class {
        generics,
        fields: BTreeMap::new(),
        narrowing_checks: BTreeMap::new(),
        methods: BTreeMap::new(),
        method_visibility: BTreeMap::new(),
        accessors: Vec::new(),
        constructor: Vec::new(),
        constructor_visibility: Visibility::Public,
        statics: BTreeMap::new(),
        static_visibility: BTreeMap::new(),
        static_fields: BTreeMap::new(),
        extends: None,
        implements: Vec::new(),
        doc: None,
    }
}

/// The visibility a member's modifiers `flags` give it. (`#private` is
/// refused before.)
pub(super) fn visibility_of(flags: ModifierFlags) -> Visibility {
    if flags.intersects(ModifierFlags::PRIVATE) {
        Visibility::Private
    } else if flags.intersects(ModifierFlags::PROTECTED) {
        Visibility::Protected
    } else {
        Visibility::Public
    }
}

/// The modifiers a member of a class may have: its visibility,
/// `readonly`, `static`, `abstract` and `override` (`inheritance`).
const MEMBER_MODIFIERS: ModifierFlags = ModifierFlags::PUBLIC
    .union(ModifierFlags::PRIVATE)
    .union(ModifierFlags::PROTECTED)
    .union(ModifierFlags::READONLY)
    .union(ModifierFlags::STATIC)
    .union(ModifierFlags::ABSTRACT)
    .union(ModifierFlags::OVERRIDE);

/// The members a class's entry is built of, as the walk meets them.
#[derive(Default)]
struct Members {
    /// The names declared so far, each with whether it is static, and the
    /// accessor kinds of each accessor's property (a getter and a setter
    /// of one name are one property's halves; `None`: no accessor).
    declared: rustc_hash::FxHashMap<(String, bool), Option<Vec<SyntaxKind>>>,
    fields: BTreeMap<String, FieldSig>,
    methods: BTreeMap<String, MethodSig>,
    method_visibility: BTreeMap<String, Visibility>,
    accessors: Vec<AccessorSig>,
    constructor: Option<Vec<Param>>,
    constructor_visibility: Visibility,
    statics: BTreeMap<String, MethodSig>,
    static_visibility: BTreeMap<String, Visibility>,
    static_fields: BTreeMap<String, FieldSig>,
}

impl Members {
    /// Whether a member `name` (static where `is_static` says, an accessor
    /// of the kind `accessor`) clashes with one declared before, which it
    /// then is not noted beside: any member of its name, but the other half
    /// of an accessor.
    fn declares(&mut self, name: &str, is_static: bool, accessor: Option<SyntaxKind>) -> bool {
        match self.declared.get_mut(&(name.to_string(), is_static)) {
            None => {
                self.declared.insert(
                    (name.to_string(), is_static),
                    accessor.map(|kind| vec![kind]),
                );
                false
            }
            // The other half of an accessor.
            Some(Some(kinds)) if accessor.is_some_and(|kind| !kinds.contains(&kind)) => {
                kinds.extend(accessor);
                false
            }
            Some(_) => true,
        }
    }
}

impl Lowerer<'_, '_> {
    /// The entry of the class `script_type` (see the module
    /// documentation), or its refusal.
    pub(super) fn build_class(&mut self, script_type: &ScriptType) -> Step<TypeSymbol> {
        let ast = self.ast;
        let declaration = script_type.declaration;
        self.refuse_class_header(script_type)?;
        let base = self.class_base(script_type)?;
        if let Some(base) = &base {
            self.refuse_redeclared_kinds(script_type, base)?;
        }
        self.refuse_unimplemented_abstract(script_type, base.as_ref())?;
        let implements = self.implemented_interfaces(declaration)?;
        let mut members = Members::default();
        for member in declaration.members(ast).iter() {
            self.build_class_member(script_type, member, &mut members)?;
        }
        let Members {
            declared: _,
            fields,
            methods,
            method_visibility,
            accessors,
            constructor,
            constructor_visibility,
            statics,
            static_visibility,
            static_fields,
        } = members;
        // A class with no constructor of its own takes its base's
        // (`inheritance`).
        let (constructor, constructor_visibility) = match (constructor, &base) {
            (Some(own), _) => (own, constructor_visibility),
            (None, Some(base)) => (base.constructor(), base.constructor_visibility()),
            (None, None) => (Vec::new(), constructor_visibility),
        };
        Ok(TypeSymbol {
            kind: TypeKind::Class {
                generics: GenericParameters::default(),
                fields,
                narrowing_checks: BTreeMap::new(),
                methods,
                method_visibility,
                accessors,
                constructor,
                constructor_visibility,
                statics,
                static_visibility,
                static_fields,
                extends: base.as_ref().map(super::inheritance::ClassBase::extends),
                implements,
                doc: None,
            },
            ..script_type.entry().clone()
        })
    }

    /// Refuses what of the class `script_type`'s own header this part does
    /// not lower: type parameters (INT-064). (A decorator is refused
    /// before, with the modifiers, and `export` and `declare` are a
    /// package's and an ambient declaration's: `declarations`; its base is
    /// `inheritance`'s.)
    fn refuse_class_header(&mut self, script_type: &ScriptType) -> Step<()> {
        let ast = self.ast;
        let declaration = script_type.declaration;
        let name = script_type.name();
        if let Some(first) = declaration.type_parameters(ast).iter().next() {
            let construct = format!("the generic class `{name}`");
            return Err(self.refuse(first, &construct));
        }
        Ok(())
    }

    /// Refuses the first decorator of `node` (row `decorators`, which
    /// PRF-001 rejects).
    pub(super) fn refuse_decorators(&mut self, node: Node) -> Step<()> {
        let ast = self.ast;
        if let Some(decorator) = node
            .modifiers(ast)
            .nodes(ast)
            .iter()
            .find(|modifier| modifier.kind(ast) == SyntaxKind::Decorator)
        {
            return Err(self.refuse(decorator, "a decorator"));
        }
        Ok(())
    }

    /// The interfaces the class `declaration` implements, by their mangled
    /// names: each `implements` type that is an interface of the script or
    /// of the global scope. (`implements` is a check of the class's
    /// members, which runs nothing: a type of another kind, an alias of an
    /// object type, is left out.) An interface of the script that was
    /// refused is the root of the class's refusal.
    fn implemented_interfaces(&mut self, declaration: Node) -> Step<Vec<MangledName>> {
        let ast = self.ast;
        let mut implements = Vec::new();
        for clause in declaration.heritage_clauses(ast).nodes(ast).iter() {
            if clause.token(ast) != SyntaxKind::ImplementsKeyword {
                continue;
            }
            for reference in clause.types(ast).nodes(ast).iter() {
                let t = self.checker.get_type_from_type_node(reference);
                let symbol = self.checker.ty(t).symbol;
                if symbol.is_nil() {
                    continue;
                }
                match self.type_declaration(symbol) {
                    super::declared::TypeDeclaration::Declared(entry, _)
                        if matches!(entry.kind, TypeKind::Interface { .. }) =>
                    {
                        if !implements.contains(&entry.mangled_name) {
                            implements.push(entry.mangled_name.clone());
                        }
                    }
                    super::declared::TypeDeclaration::Script => {
                        return Err(self.refused_elsewhere());
                    }
                    _ => {}
                }
            }
        }
        Ok(implements)
    }

    /// One member `member` of the class `script_type`, into `members`, or
    /// its refusal.
    fn build_class_member(
        &mut self,
        script_type: &ScriptType,
        member: Node,
        members: &mut Members,
    ) -> Step<()> {
        let ast = self.ast;
        let kind = member.kind(ast);
        if kind == SyntaxKind::SemicolonClassElement {
            return Ok(());
        }
        self.refuse_decorators(member)?;
        self.refuse_documented(member)?;
        let class = script_type.name();
        let flags = member.modifier_flags(ast);
        let is_static = flags.intersects(ModifierFlags::STATIC);
        match kind {
            SyntaxKind::Constructor => return self.build_constructor(class, member, members),
            SyntaxKind::ClassStaticBlockDeclaration => {
                let construct = format!("a static block of the class `{class}`");
                return Err(self.refuse(member, &construct));
            }
            SyntaxKind::IndexSignature => {
                let construct = format!("an index signature of the class `{class}`");
                return Err(self.refuse(member, &construct));
            }
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => {}
            _ => return Err(self.refuse_syntax_kind(member)),
        }
        let name_node = member.name(ast);
        if name_node.kind(ast) == SyntaxKind::PrivateIdentifier {
            let construct = format!(
                "the private name `{}` of the class `{class}`",
                crate::sources::text_of(name_node.text(ast))
            );
            return Err(self.refuse(name_node, &construct));
        }
        let Some(name) = self.class_member_name(member) else {
            // A computed name (INT-066).
            if name_node.kind(ast) == SyntaxKind::ComputedPropertyName {
                let construct = format!(
                    "the computed name `{}` of a member of the class `{class}`",
                    self.source_text(name_node)
                );
                return Err(self.refuse(name_node, &construct));
            }
            return Err(self.refuse_syntax_kind(name_node));
        };
        if flags.intersects(ModifierFlags::ACCESSOR) {
            let construct = format!("the auto-accessor `{name}` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        // `async` and a generator are rows `async` and `generators`, and
        // `declare` an ambient field's: their syntax.
        // `declare` (an ambient field) is the gate's error at the keyword,
        // which covers its refusal there.
        if let Some(modifier) = member
            .modifiers(ast)
            .nodes(ast)
            .iter()
            .find(|modifier| modifier.kind(ast) == SyntaxKind::DeclareKeyword)
        {
            return Err(self.refuse(modifier, "a `declare` member"));
        }
        let generator =
            kind == SyntaxKind::MethodDeclaration && member.asterisk_token(ast).is_some();
        if !(flags & !MEMBER_MODIFIERS).is_empty() || generator {
            return Err(self.refuse_syntax_kind(member));
        }
        let visibility = visibility_of(flags);
        // A second member of a name (the pin's TS2300 or TS2393, which
        // covers it) has no place in the entry: one member a name, but a
        // getter and a setter, which are each other's halves.
        let accessor = matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor);
        if members.declares(&name, is_static, accessor.then_some(kind)) {
            let construct = format!("the second declaration of `{name}` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        // A static `prototype` (the pin's TS2699) and a field named
        // `constructor` (TS18006), under a suppression directive:
        // JavaScript throws a `TypeError` where the class is defined, and
        // a `SyntaxError` before the script runs.
        if is_static && name == "prototype" {
            let construct = format!("the static member `prototype` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        if kind == SyntaxKind::PropertyDeclaration && name == "constructor" {
            let construct = format!("the field `constructor` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        // An accessor named `constructor` (the pin's TS1341, under a
        // suppression directive): a `SyntaxError` in JavaScript.
        if !is_static
            && matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor)
            && name == "constructor"
        {
            let construct = format!("the accessor `constructor` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        match kind {
            // An abstract property, which JavaScript's class does not
            // define (absent from the instance until a subclass defines
            // it, and then in the subclass's order of keys), where the
            // contract's class gives it the base's field (INT-066).
            SyntaxKind::PropertyDeclaration if flags.intersects(ModifierFlags::ABSTRACT) => {
                let construct = format!("the abstract property `{name}` of the class `{class}`");
                return Err(self.refuse(member, &construct));
            }
            SyntaxKind::PropertyDeclaration => {
                let sig = self.class_field(member, visibility)?;
                if is_static && member.initializer(ast).is_nil() {
                    let construct = format!(
                        "the static field `{name}` of the class `{class}` of no initializer"
                    );
                    return Err(self.refuse(name_node, &construct));
                }
                let into = if is_static {
                    &mut members.static_fields
                } else {
                    &mut members.fields
                };
                into.insert(name, sig);
            }
            // A static abstract method (the pin's TS1243, under a
            // suppression directive), which JavaScript's class does not
            // define (`C.m` is `undefined`; INT-066).
            SyntaxKind::MethodDeclaration
                if is_static && flags.intersects(ModifierFlags::ABSTRACT) =>
            {
                let construct =
                    format!("the static abstract method `{name}` of the class `{class}`");
                return Err(self.refuse(member, &construct));
            }
            SyntaxKind::MethodDeclaration => {
                let sig = self.class_method(class, &name, member)?;
                let (into, visible) = if is_static {
                    (&mut members.statics, &mut members.static_visibility)
                } else {
                    (&mut members.methods, &mut members.method_visibility)
                };
                into.insert(name.clone(), sig);
                visible.insert(name, visibility);
            }
            // An accessor's property is a field of the instance: of its
            // getter's type, `readonly` without a setter (upstream's
            // entry); each half is an accessor of its own.
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                if is_static {
                    let construct = format!("the static accessor `{name}` of the class `{class}`");
                    return Err(self.refuse(member, &construct));
                }
                let accessor = self.class_accessor(&name, member)?;
                match &accessor {
                    AccessorSig::Getter { ret_ty, .. } => {
                        members
                            .fields
                            .entry(name)
                            .and_modify(|field| field.ty = ret_ty.clone())
                            .or_insert_with(|| FieldSig {
                                ty: ret_ty.clone(),
                                visibility,
                                readonly: true,
                                optional: false,
                                method: false,
                                doc: None,
                            });
                    }
                    AccessorSig::Setter { param, .. } => {
                        members
                            .fields
                            .entry(name)
                            .and_modify(|field| field.readonly = false)
                            .or_insert_with(|| FieldSig {
                                ty: param.ty.clone(),
                                visibility,
                                readonly: false,
                                optional: false,
                                method: false,
                                doc: None,
                            });
                    }
                }
                members.accessors.push(accessor);
            }
            // A defence: the kinds were matched above.
            _ => return Err(self.refuse_syntax_kind(member)),
        }
        Ok(())
    }

    /// The name of the member `member` of a class: an identifier, a string
    /// or a number (its canonical name); `None` for a computed name.
    pub(super) fn class_member_name(&mut self, member: Node) -> Option<String> {
        let ast = self.ast;
        if member.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName {
            return None;
        }
        self.declared_member_name(member)
    }

    /// The field `member` of the visibility `visibility`: the checker's type
    /// of its symbol, written without the `undefined` an optional one's has
    /// (its `optional`).
    fn class_field(&mut self, member: Node, visibility: Visibility) -> Step<FieldSig> {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(member);
        let declared = self.checker.get_type_of_symbol(symbol);
        let ty = self.lower_annotated_type_at(declared, member, present(member.type_(ast)))?;
        let optional = member.question_token(ast).is_some();
        let ty = if optional { without_undefined(ty) } else { ty };
        Ok(FieldSig {
            ty,
            visibility,
            readonly: member
                .modifier_flags(ast)
                .intersects(ModifierFlags::READONLY),
            optional,
            method: false,
            doc: None,
        })
    }

    /// The signature of the method `member`, `name` of the class `class`:
    /// its parameters (each as a call binds it: optional where it may be
    /// left out, of its declared type) and its result, refused where it
    /// is optional, generic or overloaded, or where a parameter is of a
    /// form the walk of its body would refuse.
    fn class_method(&mut self, class: &str, name: &str, member: Node) -> Step<MethodSig> {
        let ast = self.ast;
        // An abstract method has no body; any other with none is an
        // overload's signature, as is an abstract method of a name
        // another method of the class has.
        let is_abstract = member
            .modifier_flags(ast)
            .intersects(ModifierFlags::ABSTRACT);
        let overloaded = if is_abstract {
            self.has_other_method_named(member, name)
        } else {
            member.body(ast).is_nil()
        };
        if overloaded {
            let construct = format!("the overloads of `{name}` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        if member.question_token(ast).is_some() {
            let construct = format!("the optional method `{name}` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        if let Some(first) = member.type_parameters(ast).iter().next() {
            let construct = format!("the generic method `{name}` of the class `{class}`");
            return Err(self.refuse(first, &construct));
        }
        let params = self.class_parameters(member)?;
        let signature = self.checker.get_signature_from_declaration(member);
        let return_type = self.checker.get_return_type_of_signature(signature);
        let ret = self.lower_annotated_type_at(
            return_type,
            member,
            super::script::return_site(ast, member),
        )?;
        // A type guard or an assertion of a parameter is the method's
        // predicate.
        let predicate = match self
            .lower_part(|lowerer, walk| lowerer.lower_type_predicate(signature, 1, walk))
        {
            Ok(Some(predicate)) => predicate,
            Ok(None) => return Err(self.refuse_kind(member)),
            Err(limit) => {
                let span = self.span(member)?;
                return Err(Stop::Failed(limit.into_failure(Some(span))));
            }
        };
        Ok(MethodSig {
            overloads: Vec::new(),
            optional: false,
            generics: GenericParameters::default(),
            params,
            ret,
            predicate,
            doc: None,
        })
    }

    /// Whether a method of the class that declares `member` other than
    /// `member` is named `name`.
    fn has_other_method_named(&mut self, member: Node, name: &str) -> bool {
        let ast = self.ast;
        let class = member.parent(ast);
        class.members(ast).iter().any(|other| {
            other != member
                && other.kind(ast) == SyntaxKind::MethodDeclaration
                && self.class_member_name(other).as_deref() == Some(name)
        })
    }

    /// The parameters of the method, accessor or constructor `member` as
    /// a call binds them, each refused where the walk of the body would
    /// refuse it: an omittable one optional and of its declared type, a
    /// defaulted one's default run in the body (`parameters`).
    pub(super) fn class_parameters(&mut self, member: Node) -> Step<Vec<Param>> {
        let ast = self.ast;
        let parameters = member.parameters(ast);
        let count = parameters.len();
        let mut params = Vec::with_capacity(count);
        for (index, parameter) in parameters.iter().enumerate() {
            let last = index.saturating_add(1) == count;
            // A parameter's decorator is row `decorators`' (PRF-001).
            self.refuse_decorators(parameter)?;
            let header = self.lower_parameter_header(parameter, last)?;
            let form = header.form;
            params.push(Param {
                name: header.name.name,
                ty: if form.is_omittable() {
                    without_undefined(header.slot)
                } else {
                    header.slot
                },
                default: matches!(form, super::parameters::Form::Defaulted(_))
                    .then_some(submilli_front_end::DefaultValue::Undefined),
                optional: form.is_omittable(),
                rest: form == super::parameters::Form::Rest,
            });
        }
        Ok(params)
    }

    /// The constructor `member` of the class `class`: its parameters,
    /// each parameter property a field of the instance of its parameter's
    /// slot (upstream's), and its visibility. One with no body is an
    /// overload's signature.
    fn build_constructor(&mut self, class: &str, member: Node, members: &mut Members) -> Step<()> {
        let ast = self.ast;
        if member.body(ast).is_nil() || members.constructor.is_some() {
            let construct = format!("the overloads of the constructor of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        let flags = member.modifier_flags(ast);
        if !(flags & !ModifierFlags::ACCESSIBILITY_MODIFIER).is_empty() {
            return Err(self.refuse_syntax_kind(member));
        }
        let params = self.class_parameters(member)?;
        for (parameter, param) in member.parameters(ast).iter().zip(&params) {
            let modifiers = parameter.modifier_flags(ast);
            if !modifiers.intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER) {
                continue;
            }
            if members.declares(&param.name, false, None) {
                let construct = format!(
                    "the second declaration of `{}` of the class `{class}`",
                    param.name
                );
                return Err(self.refuse(parameter, &construct));
            }
            members.fields.insert(
                param.name.clone(),
                FieldSig {
                    ty: submilli_front_end::ObjectField::widen_optional(
                        param.optional,
                        param.ty.clone(),
                    ),
                    visibility: visibility_of(modifiers),
                    readonly: modifiers.intersects(ModifierFlags::READONLY),
                    optional: false,
                    method: false,
                    doc: None,
                },
            );
        }
        members.constructor = Some(params);
        members.constructor_visibility = visibility_of(flags);
        Ok(())
    }

    /// The accessor `member` of the property `name`: a getter of its
    /// result, a setter of its parameter.
    fn class_accessor(&mut self, name: &str, member: Node) -> Step<AccessorSig> {
        let ast = self.ast;
        if member.kind(ast) == SyntaxKind::GetAccessor {
            // A getter has no parameter (the pin's TS1054, TS2784).
            if !member.parameters(ast).is_empty() {
                return Err(self.refuse_kind(member));
            }
            let signature = self.checker.get_signature_from_declaration(member);
            let return_type = self.checker.get_return_type_of_signature(signature);
            let ret_ty = self.lower_annotated_type_at(
                return_type,
                member,
                super::script::return_site(ast, member),
            )?;
            return Ok(AccessorSig::Getter {
                name: name.to_string(),
                ret_ty,
            });
        }
        let mut params = self.class_parameters(member)?;
        // A setter has one parameter, required (the pin's TS1049, TS1051).
        let (Some(param), true) = (params.pop(), params.is_empty()) else {
            return Err(self.refuse_kind(member));
        };
        if param.optional || param.rest {
            return Err(self.refuse_kind(member));
        }
        Ok(AccessorSig::Setter {
            name: name.to_string(),
            param,
        })
    }
}

/// The class whose member's body the walk is in (`Lowerer::class_context`).
#[derive(Clone)]
pub(super) struct ClassContext {
    /// The class's declaration.
    pub(super) declaration: Node,
    /// The type of its instance, the type of `this` (`ClassRef`).
    pub(super) instance: Type,
    /// Whether the member is static: its `this` is the class's
    /// constructor, a value of the class (INT-066).
    pub(super) in_static: bool,
}

impl Lowerer<'_, '_> {
    /// The statement `statement`, a class of the top level met by the walk
    /// of the script: where it is declared (`class_declaration_points`),
    /// then its static fields' initializers, in the order of the source,
    /// each the `AssignGlobal` of its global. Nothing runs of a class
    /// refused by `declare_types`, whose error is the root of its uses.
    pub(super) fn lower_class_statement(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let Some(script_type) = self
            .library
            .script()
            .and_then(|script| script.of_declaration(statement))
        else {
            // A defence: the walk of the script's types reaches every class
            // of the top level.
            return Err(self.refuse_kind(statement));
        };
        if script_type.is_refused() {
            return Ok(());
        }
        let Some(entry) = script_type.built() else {
            return Err(self.refuse_kind(statement));
        };
        let TypeKind::Class { static_fields, .. } = &entry.kind else {
            return Err(self.refuse_kind(statement));
        };
        let class = entry.mangled_name.clone();
        let point = self.typed_ast.top_level_statements.len();
        self.typed_ast
            .class_declaration_points
            .insert(class.clone(), point);
        let instance = self.class_instance_type(script_type)?;
        let around = self.class_context.replace(ClassContext {
            declaration: statement,
            instance,
            in_static: true,
        });
        let lowered =
            self.lower_static_fields(statement, &class, script_type.name(), static_fields);
        self.class_context = around;
        lowered
    }

    /// The static fields of the class `statement` (`class`, named `name`),
    /// each a `const` global of its own, assigned its initializer's value
    /// at the top level, in order.
    fn lower_static_fields(
        &mut self,
        statement: Node,
        class: &MangledName,
        name: &str,
        static_fields: &BTreeMap<String, FieldSig>,
    ) -> Step<()> {
        let ast = self.ast;
        for member in statement.members(ast).iter() {
            if member.kind(ast) != SyntaxKind::PropertyDeclaration
                || !member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
            {
                continue;
            }
            let Some(field) = self.class_member_name(member) else {
                return Err(self.refuse_kind(member));
            };
            let (Some(sig), Some(initializer)) =
                (static_fields.get(&field), present(member.initializer(ast)))
            else {
                return Err(self.refuse_kind(member));
            };
            let ty = submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
            let span = self.span(member)?;
            self.enter(member)?;
            let value = self.lower_member_initializer(initializer);
            self.leave();
            let value = value?;
            let mangled = submilli_front_end::mangle::static_member(class, &field);
            let ident = submilli_front_end::Ident {
                name: format!("{name}.{field}"),
                span: self.span(member.name(ast))?,
            };
            self.collect_shapes(&ty);
            let assignment = self.push_stmt(
                submilli_front_end::typed_ast::TypedStmtKind::AssignGlobal {
                    ident: ident.clone(),
                    mangled: mangled.clone(),
                    target_ty: ty.clone(),
                    value,
                },
                span,
            )?;
            if !sig.readonly {
                self.typed_ast
                    .rebindable_globals
                    .insert(mangled.clone(), ident.name.clone());
            }
            self.typed_ast
                .globals
                .push(submilli_front_end::typed_ast::TypedGlobal {
                    name: ident,
                    mangled_name: mangled,
                    ty,
                    kind: submilli_front_end::typed_ast::GlobalKind::Const,
                    doc: None,
                    span,
                });
            self.typed_ast.top_level_statements.push(assignment);
        }
        Ok(())
    }

    /// The initializer `initializer` of a field: its expression, or, where
    /// the lowering refuses a construct in it (reported), the placeholder
    /// that takes its place, so that the class stays one of the tree; what
    /// the walk kept is taken back.
    fn lower_member_initializer(&mut self, initializer: Node) -> Step<submilli_front_end::ExprId> {
        let mark = self.kept_mark();
        match self.lower_expression(initializer) {
            Ok((value, _)) => Ok(value),
            Err(Stop::Refused) => {
                self.discard_since(mark);
                Ok(self.expression_placeholder(initializer)?.0)
            }
            Err(stop) => Err(stop),
        }
    }

    /// The type of an instance of the class `script_type` (`ClassRef`).
    pub(super) fn class_instance_type(&mut self, script_type: &ScriptType) -> Step<Type> {
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        self.lower_type_at(declared, script_type.declaration)
    }

    /// The declarations of the classes of the script, each with its
    /// members' bodies, after the walk of its top level and of its
    /// functions: its instance fields' initializers, its constructor, its
    /// methods and accessors, and its static methods, which are functions
    /// of the tree. A body the lowering refuses a construct in keeps its
    /// place (a statement's placeholder, `statements`).
    pub(super) fn lower_class_bodies(&mut self) -> Step<()> {
        let Some(script) = self.library.script() else {
            return Ok(());
        };
        for script_type in script.classes() {
            if script_type.is_refused() {
                continue;
            }
            let Some(entry) = script_type.built() else {
                continue;
            };
            let declaration = self.lower_class_declaration(script_type, entry)?;
            self.typed_ast
                .types
                .push(submilli_front_end::typed_ast::TypedTypeDecl::Class(
                    declaration,
                ));
        }
        Ok(())
    }

    /// The declaration of the class `script_type`, built as `entry`.
    fn lower_class_declaration(
        &mut self,
        script_type: &ScriptType,
        entry: &TypeSymbol,
    ) -> Step<submilli_front_end::typed_ast::TypedClassDecl> {
        use submilli_front_end::typed_ast::{TypedClassDecl, TypedClassField};
        let ast = self.ast;
        let declaration = script_type.declaration;
        let TypeKind::Class {
            fields: entry_fields,
            method_visibility,
            static_visibility,
            static_fields,
            implements,
            constructor: entry_constructor,
            extends,
            ..
        } = &entry.kind
        else {
            return Err(Stop::Failed(internal("a class's entry is no class")));
        };
        let instance = self.class_instance_type(script_type)?;
        let mut lowered = LoweredMembers::default();
        for member in declaration.members(ast).iter() {
            let is_static = member.modifier_flags(ast).intersects(ModifierFlags::STATIC);
            let around = self.class_context.replace(ClassContext {
                declaration,
                instance: instance.clone(),
                in_static: is_static,
            });
            let built = self.lower_class_member(
                script_type,
                member,
                (entry_fields, method_visibility, static_visibility),
                &mut lowered,
            );
            self.class_context = around;
            built?;
        }
        let LoweredMembers {
            properties,
            mut fields,
            constructor,
            methods,
            accessors,
        } = lowered;
        // The parameter properties are defined first, as JavaScript defines
        // them (TypeScript writes their declarations before the class's
        // own fields).
        let mut all: Vec<TypedClassField> = properties;
        all.append(&mut fields);
        // A class with no constructor of its own takes its base's
        // parameters, which its entry holds (`inheritance`).
        let inherited_ctor_params = match (&constructor, extends) {
            (None, Some(_)) => {
                super::inheritance::inherited_ctor_params(entry_constructor, entry.declaration_span)
            }
            _ => Vec::new(),
        };
        Ok(TypedClassDecl {
            name: submilli_front_end::Ident {
                name: script_type.key.clone(),
                span: entry.declaration_span,
            },
            generics: GenericParameters::default(),
            fields: all,
            static_methods: static_visibility.clone(),
            static_fields: static_fields.clone(),
            constructor,
            inherited_ctor_params,
            methods,
            accessors,
            extends: extends.clone(),
            implements: implements.clone(),
            mangled_name: entry.mangled_name.clone(),
            doc: None,
        })
    }

    /// One member `member` of the class `script_type`, lowered into
    /// `lowered` (a static method into the tree's functions), of the
    /// entry's `fields` and visibilities.
    fn lower_class_member(
        &mut self,
        script_type: &ScriptType,
        member: Node,
        (entry_fields, method_visibility, static_visibility): (
            &BTreeMap<String, FieldSig>,
            &BTreeMap<String, Visibility>,
            &BTreeMap<String, Visibility>,
        ),
        lowered: &mut LoweredMembers,
    ) -> Step<()> {
        use submilli_front_end::typed_ast::{
            TypedClassAccessor, TypedClassConstructor, TypedClassField, TypedClassMethod,
            TypedFunction,
        };
        let ast = self.ast;
        let is_static = member.modifier_flags(ast).intersects(ModifierFlags::STATIC);
        match member.kind(ast) {
            SyntaxKind::PropertyDeclaration if is_static => {}
            SyntaxKind::PropertyDeclaration => {
                let name = self.member_ident(member)?;
                let Some(sig) = entry_fields.get(&name.name) else {
                    return Err(Stop::Failed(internal(
                        "a class's field is not in its entry",
                    )));
                };
                let initializer = match present(member.initializer(ast)) {
                    Some(initializer) => {
                        self.enter(member)?;
                        let value = self.in_member(member, |lowerer| {
                            lowerer.lower_member_initializer(initializer)
                        });
                        self.leave();
                        Some(value?)
                    }
                    // An optional field is defined all the same, `undefined`
                    // (JavaScript's field definition, TypeScript's emit at
                    // ESNext): `in` and the keys see it.
                    None if sig.optional => {
                        let span = self.span(member.name(ast))?;
                        self.enter(member)?;
                        let value = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined);
                        self.leave();
                        Some(value?)
                    }
                    None => None,
                };
                self.collect_shapes(&sig.ty);
                lowered.fields.push(TypedClassField {
                    name,
                    ty: sig.ty.clone(),
                    visibility: sig.visibility,
                    readonly: sig.readonly,
                    optional: sig.optional,
                    initializer,
                    auto_assigned: false,
                    method_signature: false,
                    narrowing_check: None,
                    doc: None,
                });
            }
            SyntaxKind::Constructor => {
                let (params, _, body) = self.lower_member_body(member)?;
                for (parameter, param) in member.parameters(ast).iter().zip(&params) {
                    if !parameter
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
                    {
                        continue;
                    }
                    let Some(sig) = entry_fields.get(&param.name.name) else {
                        return Err(Stop::Failed(internal(
                            "a class's parameter property is not in its entry",
                        )));
                    };
                    self.collect_shapes(&sig.ty);
                    lowered.properties.push(TypedClassField {
                        name: param.name.clone(),
                        ty: sig.ty.clone(),
                        visibility: sig.visibility,
                        readonly: sig.readonly,
                        optional: false,
                        initializer: None,
                        auto_assigned: true,
                        method_signature: false,
                        narrowing_check: None,
                        doc: None,
                    });
                }
                lowered.constructor = Some(TypedClassConstructor {
                    doc: None,
                    span: self.span(member)?,
                    params,
                    body,
                });
            }
            SyntaxKind::MethodDeclaration => {
                let name = self.member_ident(member)?;
                let (params, return_type, body) = self.lower_member_body(member)?;
                if is_static {
                    let visibility = static_visibility.get(&name.name).copied();
                    let Some(_) = visibility else {
                        return Err(Stop::Failed(internal(
                            "a class's static is not in its entry",
                        )));
                    };
                    let class = script_type.entry().mangled_name.clone();
                    let signature = self.checker.get_signature_from_declaration(member);
                    let symbol = self.checker.get_symbol_of_declaration(member);
                    let own = self.checker.get_type_of_symbol(symbol);
                    let type_predicate = self.function_predicate(
                        member,
                        signature,
                        super::script::return_site(ast, member),
                        (member.name(ast), own),
                    )?;
                    self.typed_ast.functions.push(TypedFunction {
                        name: submilli_front_end::Ident {
                            name: format!("{}.{}", script_type.name(), name.name),
                            span: name.span,
                        },
                        mangled_name: submilli_front_end::mangle::static_member(&class, &name.name),
                        generics: GenericParameters::default(),
                        params,
                        return_type,
                        type_predicate,
                        body,
                        doc: None,
                        span: self.span(member)?,
                    });
                } else {
                    let Some(visibility) = method_visibility.get(&name.name).copied() else {
                        return Err(Stop::Failed(internal(
                            "a class's method is not in its entry",
                        )));
                    };
                    lowered.methods.push(TypedClassMethod {
                        name,
                        generics: GenericParameters::default(),
                        params,
                        return_type,
                        body,
                        visibility,
                        doc: None,
                    });
                }
            }
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                let name = self.member_ident(member)?;
                let visibility = visibility_of(member.modifier_flags(ast));
                let (mut params, return_type, body) = self.lower_member_body(member)?;
                let accessor = if member.kind(ast) == SyntaxKind::GetAccessor {
                    TypedClassAccessor::Getter {
                        name,
                        ret_ty: return_type,
                        visibility,
                        body,
                    }
                } else {
                    let (Some(param), true) = (params.pop(), params.is_empty()) else {
                        return Err(Stop::Failed(internal("a setter has no one parameter")));
                    };
                    TypedClassAccessor::Setter {
                        name,
                        param,
                        visibility,
                        body,
                    }
                };
                lowered.accessors.push(accessor);
            }
            // What holds nothing (`;`); the entry refused any other member.
            _ => {}
        }
        Ok(())
    }

    /// The name of the member `member` as an `Ident`, at its name.
    fn member_ident(&mut self, member: Node) -> Step<submilli_front_end::Ident> {
        let Some(name) = self.class_member_name(member) else {
            return Err(self.refuse_kind(member));
        };
        Ok(submilli_front_end::Ident {
            name,
            span: self.span(member.name(self.ast))?,
        })
    }

    /// `lower` in the body of the member `member`, a function's body to
    /// the walk (`in_function`, `current_function`), with a scope of its
    /// own.
    fn in_member<T>(&mut self, member: Node, lower: impl FnOnce(&mut Self) -> Step<T>) -> Step<T> {
        let in_function = std::mem::replace(&mut self.in_function, true);
        let in_constructor = std::mem::replace(
            &mut self.in_constructor,
            member.kind(self.ast) == SyntaxKind::Constructor,
        );
        let current = self.current_function.replace(member);
        self.enter_scope();
        let lowered = lower(self);
        self.leave_scope();
        self.in_function = in_function;
        self.in_constructor = in_constructor;
        self.current_function = current;
        lowered
    }

    /// The refusal of `return` of a value in a constructor (`node`), which
    /// in JavaScript makes the `new` give that value instead of the
    /// instance: the contract's constructor gives its instance (INT-065).
    pub(super) fn refuse_constructor_return(&mut self, node: Node) -> Stop {
        let class = self
            .class_context
            .as_ref()
            .map(|context| context.declaration.name(self.ast))
            .filter(|name| name.is_some())
            .map(|name| crate::sources::text_of(name.text(self.ast)))
            .unwrap_or_default();
        let construct = format!("a `return` of a value in the constructor of the class `{class}`");
        self.refuse(node, &construct)
    }

    /// The parameters, the result's type and the body of the method,
    /// accessor or constructor `member`, as a function's are
    /// (`script::lower_signature_and_body`): a constructor's and a
    /// setter's result is `void`.
    fn lower_member_body(
        &mut self,
        member: Node,
    ) -> Step<(
        Vec<submilli_front_end::typed_ast::TypedParam>,
        Type,
        submilli_front_end::StmtId,
    )> {
        let ast = self.ast;
        self.in_member(member, |lowerer| {
            let parameters = member.parameters(ast);
            let count = parameters.len();
            let mut headers = Vec::with_capacity(count);
            for (index, parameter) in parameters.iter().enumerate() {
                let last = index.saturating_add(1) == count;
                match lowerer.lower_parameter_header(parameter, last) {
                    Ok(header) => headers.push(header),
                    // A defence: the entry's build took each header.
                    Err(Stop::Refused | Stop::Covered) => {
                        return Err(Stop::Failed(internal(
                            "a class member's parameter was refused after its entry was built",
                        )));
                    }
                    Err(failure) => return Err(failure),
                }
            }
            let params = lowerer.bind_parameters(&headers)?;
            let return_type = match member.kind(ast) {
                SyntaxKind::Constructor | SyntaxKind::SetAccessor => Type::Void,
                _ => {
                    let signature = lowerer.checker.get_signature_from_declaration(member);
                    let ret = lowerer.checker.get_return_type_of_signature(signature);
                    lowerer.lower_annotated_type_at(
                        ret,
                        member,
                        super::script::return_site(ast, member),
                    )?
                }
            };
            lowerer.collect_shapes(&return_type);
            let body = member.body(ast);
            // An abstract method, which JavaScript's class does not have:
            // a call of it throws what calling no function throws
            // (`inheritance`).
            if body.is_nil() {
                // A defence: a class of the script has a name, and its
                // member's entry was built of its name.
                let class = lowerer
                    .class_context
                    .as_ref()
                    .map(|context| context.declaration.name(ast))
                    .filter(|name| name.is_some())
                    .map(|name| crate::sources::text_of(name.text(ast)));
                let (Some(class), Some(name)) = (class, lowerer.class_member_name(member)) else {
                    return Err(lowerer.refuse_kind(member));
                };
                let message = format!("{class}.prototype.{name} is not a function");
                let body = lowerer.throw_type_error(member, message)?;
                return Ok((params, return_type, body));
            }
            let mark = lowerer.kept_mark();
            let lowered = match lowerer.lower_function_body(&headers, body) {
                Ok(body) => body,
                // The body keeps its place in a tree with errors.
                Err(Stop::Refused | Stop::Covered) => {
                    lowerer.discard_since(mark);
                    lowerer.placeholder_body(body)?
                }
                Err(failure) => return Err(failure),
            };
            Ok((params, return_type, lowered))
        })
    }

    /// The body of a member whose lowering was refused: a block of the
    /// placeholder of its block.
    fn placeholder_body(&mut self, body: Node) -> Step<submilli_front_end::StmtId> {
        use submilli_front_end::typed_ast::TypedStmtKind;
        let (value, _) = self.expression_placeholder(body)?;
        let span = self.span(body)?;
        let statement = self.push_stmt(TypedStmtKind::Expr(value), span)?;
        self.push_stmt(TypedStmtKind::Block(vec![statement]), span)
    }
}

/// The members of a class as the walk lowers them.
#[derive(Default)]
struct LoweredMembers {
    /// The parameter properties, in the constructor's order.
    properties: Vec<submilli_front_end::typed_ast::TypedClassField>,
    /// The instance fields, in the order of the source.
    fields: Vec<submilli_front_end::typed_ast::TypedClassField>,
    constructor: Option<submilli_front_end::typed_ast::TypedClassConstructor>,
    methods: Vec<submilli_front_end::typed_ast::TypedClassMethod>,
    accessors: Vec<submilli_front_end::typed_ast::TypedClassAccessor>,
}

/// An internal failure of the lowering of classes.
fn internal(message: &str) -> submilli_front_end::compiler_error::CompilerFailure {
    submilli_front_end::compiler_error::CompilerFailure::Internal {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}

/// A member of a class, of the script or of the global scope
/// (`declared::class_member`).
#[derive(Clone, Copy)]
pub(super) struct ClassMember<'l> {
    /// The class that declares it.
    pub(super) owner: &'l TypeSymbol,
    pub(super) kind: ClassMemberKind<'l>,
}

/// How a value that is no one class's instance may hold one
/// (`Lowerer::may_hold_class_instance`).
enum Holding {
    None,
    /// A union of instances of several classes (INT-065).
    Classes,
    /// A union of a class's instance with other values (INT-065).
    Mixed,
    /// An intersection with a class's instance (INT-066).
    Intersection,
}

/// What a member of a class is.
#[derive(Clone, Copy)]
pub(super) enum ClassMemberKind<'l> {
    /// A property of the instance: a field, a parameter property or an
    /// accessor's property.
    Field(&'l str, &'l FieldSig),
    /// A method of the instance.
    Method(&'l str, &'l MethodSig),
    /// A static field, a global of its own.
    StaticField(&'l str, &'l FieldSig),
    /// A static method, a function of its own.
    StaticMethod(&'l str, &'l MethodSig),
}

impl<'l> ClassMember<'l> {
    /// The member `name` of the class `owner` that a declaration of the
    /// kind `kind` declares (static where `is_static` says), where the
    /// entry holds it.
    pub(super) fn of(
        owner: &'l TypeSymbol,
        name: &str,
        kind: SyntaxKind,
        is_static: bool,
    ) -> Option<Self> {
        let TypeKind::Class {
            fields,
            methods,
            statics,
            static_fields,
            ..
        } = &owner.kind
        else {
            return None;
        };
        let kind = match (kind, is_static) {
            (SyntaxKind::MethodDeclaration, false) => {
                let (name, sig) = methods.get_key_value(name)?;
                ClassMemberKind::Method(name, sig)
            }
            (SyntaxKind::MethodDeclaration, true) => {
                let (name, sig) = statics.get_key_value(name)?;
                ClassMemberKind::StaticMethod(name, sig)
            }
            (SyntaxKind::PropertyDeclaration, true) => {
                let (name, sig) = static_fields.get_key_value(name)?;
                ClassMemberKind::StaticField(name, sig)
            }
            (
                SyntaxKind::PropertyDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor,
                false,
            ) => {
                let (name, sig) = fields.get_key_value(name)?;
                ClassMemberKind::Field(name, sig)
            }
            _ => return None,
        };
        Some(Self { owner, kind })
    }
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the value `receiver` is an instance of the class `owner` or
    /// of a class of the global scope that extends it: the checker's
    /// apparent type of the value is that class's (no union, no other
    /// type that holds the member).
    fn is_class_instance(&mut self, receiver: Node, owner: &TypeSymbol) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let symbol = self.checker.ty(apparent).symbol;
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::CLASS)
        {
            return false;
        }
        let super::declared::TypeDeclaration::Declared(mut class, _) =
            self.type_declaration(symbol)
        else {
            return false;
        };
        // Up the `extends` chain of the global scope's classes, each class
        // once.
        let mut seen = rustc_hash::FxHashSet::default();
        loop {
            if class.mangled_name == owner.mangled_name {
                return true;
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &class.kind
            else {
                return false;
            };
            if !seen.insert(&class.mangled_name) {
                return false;
            }
            match self.library.type_by_mangled(&extends.parent) {
                Some((parent, _)) => class = parent,
                None => return false,
            }
        }
    }

    /// The class `node` names, where it is the class `owner` or a class
    /// that extends it (`inheritance`): its name, in parentheses too, with
    /// no value of its own to evaluate.
    fn named_class_extending(&mut self, node: Node, owner: &TypeSymbol) -> Option<&'l TypeSymbol> {
        let node = skip_parentheses_and_assertions(self.ast, node);
        if node.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        let symbol = if self
            .checker
            .sym(symbol)
            .flags
            .intersects(crate::prelude::SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        };
        let super::declared::TypeDeclaration::Declared(named, _) = self.type_declaration(symbol)
        else {
            return None;
        };
        // A subclass is a class of the script, whose receiver the tree's
        // table lists (a class of the global scope that extends another,
        // `RangeError.isError`, is read as a value: row `class-values`).
        if named.mangled_name != owner.mangled_name
            && self
                .library
                .script()
                .and_then(|script| script.of_entry(named))
                .is_none()
        {
            return None;
        }
        // Up its `extends` chain, each class once.
        let mut class = named;
        let mut seen = rustc_hash::FxHashSet::default();
        loop {
            if class.mangled_name == owner.mangled_name {
                return Some(named);
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &class.kind
            else {
                return None;
            };
            if !seen.insert(&class.mangled_name) {
                return None;
            }
            class = self.library.type_by_mangled(&extends.parent)?.0;
        }
    }

    /// Notes that the static `member` is read or called at `node` through
    /// the class `subclass`, which inherits it (`D.s`, `D.m()`): the read,
    /// or the call it is the callee of, is an entry of
    /// `inherited_static_receivers` with the subclass, as upstream's front
    /// end writes it (a use of the subclass, which may not be initialized
    /// yet, as JavaScript reads it).
    fn note_static_receiver(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
        subclass: &'l TypeSymbol,
    ) -> Step<()> {
        let ast = self.ast;
        let name = match member.kind {
            ClassMemberKind::StaticField(name, _) | ClassMemberKind::StaticMethod(name, _) => name,
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => return Ok(()),
        };
        let mangled = submilli_front_end::mangle::static_member(&member.owner.mangled_name, name);
        let span = self.span(node)?;
        self.static_receivers
            .insert((span, mangled.clone()), subclass.mangled_name.clone());
        let mut callee = node;
        while callee.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            callee = callee.parent(ast);
        }
        let call = callee.parent(ast);
        if call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == callee {
            let span = self.span(call)?;
            self.static_receivers
                .insert((span, mangled), subclass.mangled_name.clone());
        }
        Ok(())
    }

    /// The read `node` (`a.b`) of the member `member` of a class:
    /// [`Self::lower_class_member_read_named`] of its name, narrowed where
    /// the flow walk narrowed it.
    pub(super) fn lower_class_member_read(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.expression(ast);
        let name = self.ident(node.name(ast))?;
        self.lower_narrowable_access(node, |lowerer, ty| {
            lowerer.lower_class_member_read_named(node, left, name, member, ty)
        })
    }

    /// The read `node` of the member `member` of a class, named `name`
    /// (a property access's name, or an element access's literal key), of
    /// the type `ty` (`None`: the checker's type of the read): a property
    /// of an instance is a `FieldAccess` (an accessor's too, which the back
    /// end reads through its getter, upstream's form); a static field the
    /// read of its global. A method read as a value is JavaScript's unbound
    /// method (CD-020, INT-054), a static method read as a value INT-066's.
    pub(super) fn lower_class_member_read_named(
        &mut self,
        node: Node,
        left: Node,
        name: submilli_front_end::Ident,
        member: ClassMember<'l>,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let class = member.owner.name.clone();
        match member.kind {
            ClassMemberKind::Field(..) => {
                let ty = self.access_type(node, ty)?;
                let (receiver, receiver_ty) = self.lower_receiver(left)?;
                // Of the receiver's class, which the validator reads; of
                // a receiver the lowering replaced (a placeholder, in a
                // program with errors, INT-026), a field read by name, as
                // an interface's.
                if let Type::ClassRef { mangled, .. } = receiver_ty.peel() {
                    self.externals
                        .class_fields
                        .insert((mangled.clone(), name.name.clone()));
                } else {
                    self.externals.fields.insert(name.name.clone());
                }
                Ok((TypedExprKind::FieldAccess { receiver, name }, ty))
            }
            ClassMemberKind::StaticField(field, sig) => {
                let mangled =
                    submilli_front_end::mangle::static_member(&member.owner.mangled_name, field);
                // The global's own type, whatever the read's: a step of an
                // optional chain (`C?.["s"]`) is of the chain's type, with
                // its `undefined`, which the chain's hold reads it at
                // (`narrowing`).
                let ty =
                    submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
                let ident = submilli_front_end::Ident {
                    name: format!("{class}.{field}"),
                    span: name.span,
                };
                Ok((
                    TypedExprKind::GlobalRef {
                        mangled,
                        name: ident,
                    },
                    ty,
                ))
            }
            ClassMemberKind::Method(method, _) => {
                // The callee of a call by a key that is no string literal
                // (`c[k]()` of a `k: "m"`, `c[1]()`), which JavaScript
                // calls with its receiver, in parentheses too: INT-066's.
                let ast = self.ast;
                let mut callee = node;
                while callee.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                    callee = callee.parent(ast);
                }
                let parent = callee.parent(ast);
                let construct = if node.kind(ast) == SyntaxKind::ElementAccessExpression
                    && parent.kind(ast) == SyntaxKind::CallExpression
                    && parent.expression(ast) == callee
                {
                    format!(
                        "the method `{method}` of the class `{class}` called by a key that is no string literal"
                    )
                } else {
                    format!("the method `{method}` of the class `{class}` read as a value")
                };
                Err(self.refuse(node, &construct))
            }
            ClassMemberKind::StaticMethod(method, _) => {
                let construct = format!("the static method `{class}.{method}` read as a value");
                Err(self.refuse(node, &construct))
            }
        }
    }

    /// Refuses the element access `node` of a class's instance by a key
    /// that names no one member (`c[k]`, `k: "x" | "y"`, `keyof C`): a
    /// member the value decides by its name (INT-066; a key of a type
    /// parameter is row `class-generic-key`'s, INT-064).
    pub(super) fn refuse_class_element(&mut self, node: Node) -> Step<()> {
        let left = node.expression(self.ast);
        if !self.is_class_value(left) {
            return Ok(());
        }
        let text = self.source_text(node);
        // Of the class itself (`C[k]` of its statics), or of its instance.
        let construct = if self.is_class_constructor(left) {
            format!("the element `{text}` of a class")
        } else {
            format!("the element `{text}` of a class's instance")
        };
        Err(self.refuse(node, &construct))
    }

    /// Whether the checker's type of `left` is a class's constructor (the
    /// class read as a value, `typeof C`), not its instance.
    fn is_class_constructor(&mut self, left: Node) -> bool {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        let symbol = self.checker.ty(ty).symbol;
        symbol.is_some() && self.checker.get_declared_type_of_symbol(symbol) != ty
    }

    /// Whether the checker's apparent type of `left` is a class's instance.
    fn is_class_value(&mut self, left: Node) -> bool {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let symbol = self.checker.ty(apparent).symbol;
        symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::CLASS)
    }

    /// The member `symbol` of a class read, written or called through
    /// `left` (`left.m`), where the class route takes it: a property or a
    /// method of an instance of the class, a static named through the
    /// class. `None` where `left` holds no class's instance (an object type
    /// a spread of an instance gave, whose property is declared by the
    /// class): the member is the value's own. A member of a value that
    /// holds a class's instances among other values, which `instanceof`
    /// tells apart (INT-065), and a static through a value that holds the
    /// class (row `class-values`, EXT-001) are refused.
    pub(super) fn class_member_at(
        &mut self,
        node: Node,
        left: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Step<Option<ClassMember<'l>>> {
        // A class refused after its entry was built (for a declaration it
        // names): its refusal is the root of every use.
        if self.is_member_of_refused_class(symbol) {
            return Err(self.refused_elsewhere());
        }
        let Some(member) = self.class_member(symbol) else {
            return Ok(None);
        };
        match member.kind {
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => {
                if self.is_class_instance(left, member.owner) {
                    return Ok(Some(member));
                }
                // A receiver declared by a refused statement is that
                // statement's error's (`const t = <refused>; t.y`), and an
                // instance of a refused class of the script (a subclass
                // whose base declares the member, `new E("m").message` of
                // `class E extends Error {}`) that class's error's.
                let receiver = super::expressions::skip_parentheses(self.ast, left);
                if receiver.kind(self.ast) == SyntaxKind::Identifier
                    && let Some(symbol) = self
                        .expression_facts(receiver)
                        .and_then(|facts| facts.symbol)
                    && self.is_refused(symbol)
                {
                    return Err(self.refused_elsewhere());
                }
                if self.may_hold_refused_class(left) {
                    return Err(self.refused_elsewhere());
                }
                let text = self.source_text(node);
                let construct = match self.may_hold_class_instance(left) {
                    Holding::None => return Ok(None),
                    Holding::Classes => format!(
                        "the member `{text}` of a value that may be an instance of one of several classes"
                    ),
                    Holding::Mixed => format!(
                        "the member `{text}` of a value that may be a class's instance or another value"
                    ),
                    Holding::Intersection => {
                        format!("the member `{text}` of an intersection with a class's instance")
                    }
                };
                Err(self.refuse(node, &construct))
            }
            ClassMemberKind::StaticField(..) | ClassMemberKind::StaticMethod(..) => {
                if let Some(named) = self.named_class_extending(left, member.owner) {
                    // Through a subclass that inherits it (`inheritance`):
                    // the base's static, read at the subclass.
                    if named.mangled_name != member.owner.mangled_name {
                        self.note_static_receiver(node, member, named)?;
                    }
                    Ok(Some(member))
                } else if super::expressions::skip_parentheses(self.ast, left).kind(self.ast)
                    == SyntaxKind::ThisKeyword
                {
                    // `this` of a static member (INT-066), refused as `this`.
                    Err(match self.lower_this(left) {
                        Err(stop) => stop,
                        // A defence: a static's `this` is no instance.
                        Ok(_) => self.refuse_kind(left),
                    })
                } else if self.may_hold_refused_class(left) {
                    // Through a refused subclass (`D.s` of a `D` refused,
                    // `inheritance`): its refusal is the root.
                    Err(self.refused_elsewhere())
                } else {
                    let text = self.source_text(left);
                    let construct = format!("the class `{text}` read as a value");
                    Err(self.refuse(left, &construct))
                }
            }
        }
    }

    /// How a value of the checker's type of `left` may be an instance of a
    /// class: a part of its apparent type's union (or the type itself), or
    /// a part of its intersection, is one.
    fn may_hold_class_instance(&mut self, left: Node) -> Holding {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return Holding::None;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let (parts, union): (Vec<crate::prelude::TypeId>, bool) =
            match &self.checker.ty(apparent).data {
                crate::prelude::TypeData::Union(union) => {
                    (union.union_or_intersection.types.to_vec(), true)
                }
                crate::prelude::TypeData::Intersection(intersection) => {
                    (intersection.union_or_intersection.types.to_vec(), false)
                }
                _ => (vec![apparent], true),
            };
        let (mut instances, mut others) = (false, false);
        for part in parts {
            let symbol = self.checker.ty(part).symbol;
            let instance = symbol.is_some()
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::CLASS);
            if instance {
                instances = true;
            } else {
                others = true;
            }
        }
        match (instances, union, others) {
            (false, ..) => Holding::None,
            (true, false, _) => Holding::Intersection,
            (true, true, false) => Holding::Classes,
            (true, true, true) => Holding::Mixed,
        }
    }

    /// Whether a value of the checker's type of `left` may be an
    /// instance of a class of the script that was refused: a part of its
    /// apparent type's union or intersection (or the type itself) is one.
    fn may_hold_refused_class(&mut self, left: Node) -> bool {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let parts = match &self.checker.ty(apparent).data {
            crate::prelude::TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            crate::prelude::TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => vec![apparent],
        };
        let Some(script) = self.library.script() else {
            return false;
        };
        parts.into_iter().any(|part| {
            let symbol = self.checker.ty(part).symbol;
            symbol.is_some()
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::CLASS)
                && script
                    .of_symbol(symbol)
                    .is_some_and(|script_type| script_type.is_refused())
        })
    }

    /// The call `node` (`a.m(…)`) of the member `member` of a class: a
    /// method of an instance is called on it (`MethodCall` of the class,
    /// upstream's form, which the back end dispatches through the class's
    /// vtable), a static method is the call of its function; a property
    /// that holds a function is called as the value it reads (`None`).
    pub(super) fn lower_class_member_call(
        &mut self,
        node: Node,
        callee: Node,
        member: ClassMember<'l>,
    ) -> Option<Step<(TypedExprKind, Type)>> {
        let ast = self.ast;
        let left = callee.expression(ast);
        match member.kind {
            ClassMemberKind::Method(name, sig) => {
                let method = super::calls::Method {
                    owner: member.owner,
                    key: submilli_front_end::MemberKey::Named(name),
                    sig,
                    at: self.member_name(callee),
                };
                Some(self.lower_method_call(node, left, &method))
            }
            ClassMemberKind::StaticMethod(name, sig) => {
                let mangled =
                    submilli_front_end::mangle::static_member(&member.owner.mangled_name, name);
                Some(self.lower_static_call(node, mangled, sig))
            }
            // A property that holds a function: its value called
            // (`calls`).
            ClassMemberKind::Field(..) | ClassMemberKind::StaticField(..) => {
                Some(self.lower_function_value_call(node, callee))
            }
        }
    }
}

impl Lowerer<'_, '_> {
    /// Notes the `this` type of each class of the script that was built
    /// ([`Lowerer::class_this_types`]).
    pub(super) fn note_class_this_types(&mut self) {
        let Some(script) = self.library.script() else {
            return;
        };
        for script_type in script.classes() {
            if script_type.is_refused() || script_type.built().is_none() {
                continue;
            }
            let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
            if let crate::prelude::TypeData::Interface(interface) = &self.checker.ty(declared).data
            {
                let this_type = interface.this_type();
                if this_type.is_some() {
                    self.class_this_types.insert(this_type, declared);
                }
            }
        }
    }

    /// `x instanceof C` (`node`), where `C` names a class of the script or
    /// of the global scope: `InstanceOf` of the value and the class's
    /// type, a `boolean` (upstream's form, a test of the value's class).
    /// The value runs first; the class is named, with no effect. Any
    /// other right operand (a value that is no class, `Map`'s constructor
    /// of the global scope, a function) needs the run-time test of a
    /// value's interface (INT-065, I-067).
    pub(super) fn lower_instance_of(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let right = super::expressions::skip_parentheses(ast, node.right(ast));
        let Some(entry) = self.constructed_class(right) else {
            // A class of the script whose declaration was refused is that
            // error's.
            let refused = self
                .expression_facts(right)
                .and_then(|facts| facts.symbol)
                .is_some_and(|symbol| self.is_refused(symbol));
            if refused {
                return Err(self.refused_elsewhere());
            }
            let text = self.source_text(right);
            let construct = format!("`instanceof` of the value `{text}` that is no class");
            return Err(self.refuse(node, &construct));
        };
        let Some(symbol) = self.expression_facts(right).and_then(|facts| facts.symbol) else {
            return Err(self.refuse_kind(node));
        };
        let symbol = if self
            .checker
            .sym(symbol)
            .flags
            .intersects(crate::prelude::SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        };
        // A left operand of primitive values alone (the pin's TS2358, under
        // a suppression directive, by its criterion,
        // `allTypesAssignableToKind`): `false` in JavaScript, and no value
        // of an object the run-time test reads.
        let left = super::expressions::skip_parentheses(ast, node.left(ast));
        if let Some(left_ty) = self.expression_facts(left).map(|facts| facts.ty)
            && !self
                .checker
                .ty(left_ty)
                .flags
                .intersects(crate::prelude::TypeFlags::ANY)
            && self
                .checker
                .all_types_assignable_to_kind(left_ty, crate::prelude::TypeFlags::PRIMITIVE)
        {
            return Err(self.refuse(node, "`instanceof` of a primitive value"));
        }
        let (value, _) = self.lower_expression(node.left(ast))?;
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        let class = self.lower_type_at(declared, right)?;
        if !matches!(class, Type::ClassRef { .. }) {
            return Err(self.refuse_kind(node));
        }
        self.externals.classes.insert(entry.mangled_name.clone());
        Ok((TypedExprKind::InstanceOf { value, class }, Type::Boolean))
    }
}

impl Lowerer<'_, '_> {
    /// Refuses the store `node` of the property `name` of a value of
    /// `receiver_ty`, an instance of a class of the script, where the class
    /// declares no property `name` to write: a member it does not declare
    /// (`c.toString = f`, which gives the object an own property in
    /// JavaScript, INT-066's, as I-319), or a property of a getter alone
    /// (the pin's TS2540, under a suppression directive: JavaScript throws
    /// a `TypeError`).
    pub(super) fn refuse_undeclared_class_write(
        &mut self,
        node: Node,
        receiver_ty: &Type,
        name: &str,
    ) -> Step<()> {
        let Type::ClassRef { mangled, .. } = receiver_ty.peel() else {
            return Ok(());
        };
        if !self.is_script_class(receiver_ty) {
            return Ok(());
        }
        let Some((
            TypeSymbol {
                name: class,
                kind: TypeKind::Class { .. },
                ..
            },
            _,
        )) = self.library.type_by_mangled(mangled)
        else {
            return Err(self.refuse_kind(node));
        };
        let class = class.clone();
        // The nearest class along the chain that declares the property
        // (`inheritance`).
        let construct = match self.class_declaring_property(mangled, name) {
            None => {
                format!("the member `{name}` that the class `{class}` does not declare, written")
            }
            Some(TypeSymbol {
                name: owner,
                kind: TypeKind::Class { accessors, .. },
                ..
            }) if accessors.iter().any(|accessor| accessor.name() == name)
                && !accessors.iter().any(|accessor| {
                    matches!(accessor, AccessorSig::Setter { name: setter, .. } if setter == name)
                }) =>
            {
                format!("the property `{name}` of the class `{owner}` that only a getter declares, written")
            }
            Some(_) => return Ok(()),
        };
        Err(self.refuse(node, &construct))
    }

    /// Notes, for the validator, the property `name` of an instance of a
    /// class of `receiver_ty` written (`inheritance`): one a class of the
    /// global scope that the class extends declares is admitted by it.
    pub(super) fn note_class_field(&mut self, receiver_ty: &Type, name: &str) {
        if let Type::ClassRef { mangled, .. } = receiver_ty.peel() {
            self.externals
                .class_fields
                .insert((mangled.clone(), name.to_string()));
        }
    }

    /// The refusal of the class named by `node` (`C`), read as the
    /// receiver of its own static member (`C.sm`, `C[k]`), by what the
    /// access does: the class route reads and calls a static by name and
    /// writes a static field by name or by a literal key, so such a
    /// receiver is read only where a static method is written (as a target
    /// of any form: `C.sm = f`, `[C.sm] = …`, `C.sm &&= …`), a static field
    /// deleted (`delete C.s`), or a static field read or written by a key
    /// that is no literal (`C[k]` of a `k: "s"`), INT-066's. `None` where
    /// the class is no such receiver (`const K = C`, row `class-values`).
    pub(super) fn refuse_static_member_through_class(&mut self, node: Node) -> Option<Stop> {
        let ast = self.ast;
        let mut receiver = node;
        while matches!(
            receiver.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            receiver = receiver.parent(ast);
        }
        let access = receiver.parent(ast);
        if !matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) || access.expression(ast) != receiver
        {
            return None;
        }
        let symbol = self.expression_facts(access)?.symbol?;
        let member = self.class_member(symbol)?;
        let class = member.owner.name.clone();
        let mut operand = access;
        while operand.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            operand = operand.parent(ast);
        }
        let deleted = operand.parent(ast).kind(ast) == SyntaxKind::DeleteExpression;
        let by_key = access.kind(ast) == SyntaxKind::ElementAccessExpression;
        // A static field written through a subclass that inherits it,
        // which JavaScript gives the subclass as an own property, leaving
        // the base's (INT-066).
        let through = self
            .named_class_extending(node, member.owner)
            .filter(|named| named.mangled_name != member.owner.mangled_name)
            .map(|named| named.name.clone());
        if let (ClassMemberKind::StaticField(field, _), Some(subclass)) = (member.kind, through)
            && crate::ast::is_assignment_target(ast, operand)
        {
            let construct = format!(
                "the static field `{class}.{field}` written through the class `{subclass}`"
            );
            return Some(self.refuse(access, &construct));
        }
        let construct = match member.kind {
            ClassMemberKind::StaticField(field, _) if deleted => {
                format!("the `delete` of the static field `{class}.{field}`")
            }
            ClassMemberKind::StaticField(field, _) if by_key => {
                format!("the static field `{class}.{field}` by a key that is no literal")
            }
            ClassMemberKind::StaticMethod(method, _) => {
                format!("the static method `{class}.{method}` written")
            }
            _ => return None,
        };
        Some(self.refuse(access, &construct))
    }

    /// Refuses the read `node` of the static `member` of a class by a key
    /// that is no literal (`C[k]` of a `k: "s"`, `C[key()]`), which the
    /// class route reads by name only: INT-066's.
    pub(super) fn refuse_static_by_key(&mut self, node: Node, member: ClassMember<'_>) -> Step<()> {
        let class = member.owner.name.clone();
        let construct = match member.kind {
            ClassMemberKind::StaticField(field, _) => {
                format!("the static field `{class}.{field}` by a key that is no literal")
            }
            ClassMemberKind::StaticMethod(method, _) => {
                format!("the static method `{class}.{method}` by a key that is no literal")
            }
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => return Ok(()),
        };
        Err(self.refuse(node, &construct))
    }

    /// Refuses the write `node` of the member `symbol` where it is a
    /// method of a class, of an instance or static (`c.m = f`, `C.sm =
    /// f`), which gives the object an own property in JavaScript: INT-066's.
    pub(super) fn refuse_class_method_write(
        &mut self,
        node: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Step<()> {
        if self.is_member_of_refused_class(symbol) {
            return Err(self.refused_elsewhere());
        }
        let Some(member) = self.class_member(symbol) else {
            return Ok(());
        };
        let class = member.owner.name.clone();
        let construct = match member.kind {
            ClassMemberKind::Method(method, _) => {
                format!("the method `{method}` of the class `{class}` written")
            }
            ClassMemberKind::StaticMethod(method, _) => {
                format!("the static method `{class}.{method}` written")
            }
            ClassMemberKind::Field(..) | ClassMemberKind::StaticField(..) => return Ok(()),
        };
        Err(self.refuse(node, &construct))
    }
}

impl Lowerer<'_, '_> {
    /// Of the reference `node`, where it is a static field of a class of
    /// the script named through the class (`C.x`, or by a literal key,
    /// `C["x"]`): its global's mangled name, its type and its name
    /// (`C.x`), which a write of it writes as a global's (`assignments`).
    pub(super) fn static_field_target(
        &self,
        node: Node,
    ) -> Option<(MangledName, Type, String, Node)> {
        let ast = self.ast;
        let at = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => node.name(ast),
            SyntaxKind::ElementAccessExpression => {
                let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
                if !matches!(
                    key.kind(ast),
                    SyntaxKind::StringLiteral
                        | SyntaxKind::NoSubstitutionTemplateLiteral
                        | SyntaxKind::NumericLiteral
                ) {
                    return None;
                }
                key
            }
            _ => return None,
        };
        let symbol = self.expression_facts(node)?.symbol?;
        let declaration = self.checker.sym(symbol).declarations.first().copied()?;
        if declaration.kind(ast) != SyntaxKind::PropertyDeclaration
            || !declaration
                .modifier_flags(ast)
                .intersects(ModifierFlags::STATIC)
        {
            return None;
        }
        let holder = declaration.parent(ast);
        let script_type = self.library.script()?.of_declaration(holder)?;
        // A class refused after its entry was built declares no global:
        // the write is the member route's, which roots it at the refusal.
        if script_type.is_refused() {
            return None;
        }
        let entry = script_type.built()?;
        let TypeKind::Class { static_fields, .. } = &entry.kind else {
            return None;
        };
        let name = crate::sources::text_of(self.ast.names.text(&self.checker.sym(symbol).name));
        let sig = static_fields.get(&name)?;
        // Named through the class, with no value of its own.
        let left = skip_parentheses_and_assertions(ast, node.expression(ast));
        let named = self.expression_facts(left)?.symbol?;
        if left.kind(ast) != SyntaxKind::Identifier
            || named != script_type.symbol
            || self
                .checker
                .sym(named)
                .flags
                .intersects(crate::prelude::SymbolFlags::ALIAS)
        {
            return None;
        }
        Some((
            submilli_front_end::mangle::static_member(&entry.mangled_name, &name),
            submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone()),
            format!("{}.{name}", script_type.name()),
            at,
        ))
    }
}

impl<'l> Lowerer<'l, '_> {
    /// Whether `ty` is an instance of a class (`ClassRef`) whose entry, or
    /// that of a class it extends, declares the property `name` (a field,
    /// a parameter property or an accessor's property).
    pub(super) fn class_declares_property(&mut self, ty: &Type, name: &str) -> bool {
        let Type::ClassRef { mangled, .. } = ty.peel() else {
            return false;
        };
        self.class_declaring_property(mangled, name).is_some()
    }

    /// The class `mangled`, or the nearest class it extends, whose entry
    /// declares the property `name` (a field, a parameter property or an
    /// accessor's property).
    pub(super) fn class_declaring_property(
        &mut self,
        mangled: &MangledName,
        name: &str,
    ) -> Option<&'l TypeSymbol> {
        let mut next = Some(mangled.clone());
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(mangled) = next.take() {
            if !seen.insert(mangled.clone()) {
                return None;
            }
            let (entry, _) = self.library.type_by_mangled(&mangled)?;
            let TypeKind::Class {
                fields, extends, ..
            } = &entry.kind
            else {
                return None;
            };
            if fields.contains_key(name) {
                return Some(entry);
            }
            next = extends.as_ref().map(|extends| extends.parent.clone());
        }
        None
    }
}

/// The construct the class `declaration`, declared below the top level,
/// is refused as (row `nested-classes`, EXT-001).
pub(super) fn nested_class_construct(ast: &crate::ast::Ast, declaration: Node) -> String {
    let name = declaration.name(ast);
    if name.is_nil() {
        "a class declared below the top level".to_string()
    } else {
        format!(
            "the class `{}` declared below the top level",
            crate::sources::text_of(name.text(ast))
        )
    }
}

/// `node` under its parentheses and non-null assertions (`(C)!`), which
/// name the class as `C` does: a class's value is never nullish.
pub(super) fn skip_parentheses_and_assertions(ast: &crate::ast::Ast, node: Node) -> Node {
    let mut node = super::expressions::skip_parentheses(ast, node);
    while node.kind(ast) == SyntaxKind::NonNullExpression {
        node = super::expressions::skip_parentheses(ast, node.expression(ast));
    }
    node
}
