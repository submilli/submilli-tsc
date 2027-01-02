//! A script's classes (INT-024, D-414): a class of the script's top level
//! is a `TypedClassDecl` of the typed AST and a class entry of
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
//! (INT-063); a class's and a method's type parameters
//! `generic_classes`' (INT-064); an `abstract` method or accessor is the
//! contract's `abstract_member`, which defines nothing on the prototype,
//! of an empty body (CD-030, INT-071, D-733; no instance reaches one: an
//! abstract class constructed and a class that leaves one unimplemented
//! are refused, D-423); an abstract property a field of
//! `abstract_property`, of no initializer, which defines no storage
//! (CD-023, INT-070). A class of the global scope read as a value is the
//! contract's `ClassValue` (`lower_class_value`, D-730), and `instanceof`
//! of a class the host makes the objects of the class's `InstanceOf`
//! (`lower_instance_of`, D-730).
//!
//! Since INT-070 (D-451): a method's name written on an instance, or a
//! member every object has (`c.toString = f`, `e.toString = f` of an
//! `Error`), is the instance's own property over the prototype's member,
//! the `AssignField` of the name (CD-022 (2)); since INT-084 (D-502) an
//! optional method called through `?.` or `!` is its property's value read
//! off the instance (`own_calls`, I-387), which such a write may replace.
//!
//! Since INT-067 (D-428): an optional static method is a static method
//! (a bodyless one a static field that holds `undefined`); a computed name
//! the checker names by one string or number literal (`[k]`) names its
//! member, its expression evaluated where the class is defined; a method
//! `["constructor"]` is a method of that name; a getter alone over a
//! base's pair has a setter that throws JavaScript's `TypeError`; a static
//! method a write names is held in a static field of its own, and a
//! static field written through a subclass is the subclass's own property
//! (`static_shadows`).
//!
//! What a class does not lower is refused with its owner: at the class,
//! a decorator (row `decorators`, PRF-001); at
//! a member, a `#private` name and an auto-accessor, whose storage is a
//! private name (INT-130, CD-028), the overloads of a method
//! or of the constructor (row `overloads`, EXT-001), an index signature
//! (CD-024, rejected for now, D-430: EXT-001, with the operator's repair),
//! a computed name of no one literal's name (a unique symbol's, row
//! `symbols`, EXT-001; a name the checker does not bind, EXT-001 with
//! CD-024) or one the pin names otherwise than JavaScript (`[-0]`, row
//! `computed-name-key`, whose rule rejects it, O-155, `class_rules`), a
//! static abstract property or one of an initializer (TS1243, TS1267,
//! which cover the refusals);
//! a static accessor's property of no getter read (row `setter-only-read`,
//! O-120, whose error covers it: STC0118); a static field of no
//! initializer (row `static-field-init`, O-08: STC0116); what the pin rejects (a static
//! `prototype`, a member named `constructor` that no method is, a static
//! abstract method or accessor: the pin's error covers each since
//! PRF-002, D-427, D-733). A class declared below the top level and a class expression
//! are row `nested-classes`' (EXT-001), and a class read as a value row
//! `class-values`' (EXT-001).

use std::collections::BTreeMap;

use submilli_front_end::package_declaration::is_internal_slot;
use submilli_front_end::typed_ast::{FieldNarrowingTest, TypedExprKind};
use submilli_front_end::{
    AccessorSig, FieldSig, GenericParameters, MangledName, MethodSig, Param, Type, TypeKind,
    TypeSymbol, Visibility,
};

use super::declarations::{ScriptType, StaticAccessor};
use super::parameters::PastStop;
use super::script::{Lowerer, Step, Stop, present};
use super::structures::without_undefined;
use crate::prelude::{ModifierFlags, Node, SyntaxKind, TypeFlags, TypeId};

/// The entry of a class before it is built: what a type that names it
/// reads (its type parameters).
pub(super) fn class_stub(generics: GenericParameters) -> TypeKind {
    TypeKind::Class {
        abstract_class: false,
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
        static_accessors: Vec::new(),
        extends: None,
        implements: Vec::new(),
        doc: None,
    }
}

/// Whether the member `member` of a class is named by a private name
/// (`#x`, CD-028).
pub(super) fn is_private_name_member(ast: &crate::ast::Ast, member: Node) -> bool {
    // (Of a member's kind alone: another node, an expando's assignment,
    // has no name to read.)
    matches!(
        member.kind(ast),
        SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
    ) && member.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
}

/// The visibility of the member `member` of a class: `Private` for a
/// private name (the contract's `TypedClassDecl`), else its modifiers'.
pub(super) fn member_visibility(ast: &crate::ast::Ast, member: Node) -> Visibility {
    if is_private_name_member(ast, member) {
        Visibility::Private
    } else {
        visibility_of(member.modifier_flags(ast))
    }
}

/// The visibility a member's modifiers `flags` give it (a private name's
/// is `Private`, [`member_visibility`]).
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
    static_accessors: BTreeMap<String, StaticHalves>,
    /// The static methods a write names, held in static fields
    /// (`static_shadows`' `is_written_static_method`).
    held: std::collections::BTreeSet<String>,
    /// The instance's data properties among `fields`: each field and
    /// parameter property (no accessor's property, no bodyless optional
    /// method), whose `over_prototype` the chain decides.
    data: std::collections::BTreeSet<String>,
    /// The private names declared so far (`#x`), each with whether it is
    /// static.
    private_names: std::collections::BTreeSet<(String, bool)>,
}

/// Whether the `this` `node` is a class's (its container, past arrow
/// functions, `getThisContainer`, is a static block, or a static field's
/// initializer, method or accessor), not an instance's.
fn is_static_this(ast: &crate::ast::Ast, node: Node) -> bool {
    let container = crate::ast::get_this_container(ast, node, false, false);
    container.is_some()
        && (container.kind(ast) == SyntaxKind::ClassStaticBlockDeclaration
            || (matches!(
                container.kind(ast),
                SyntaxKind::PropertyDeclaration
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor
            ) && container
                .modifier_flags(ast)
                .intersects(ModifierFlags::STATIC)))
}

/// The halves a static accessor's property declares, as the walk meets
/// them, before their functions are named ([`named_static_accessors`]).
#[derive(Default)]
struct StaticHalves {
    /// The getter's result.
    getter: Option<Type>,
    /// The setter's parameter's type.
    setter: Option<Type>,
    /// Whether the property is a private name (`static get #g()`).
    private_name: bool,
    /// Each half's signature, visibility and doc, as the class's entry
    /// holds it (CD-038; the doc is its declaration's, which the class's
    /// declaration of the tree holds no node of, as a static field's).
    sigs: Vec<(
        AccessorSig,
        Visibility,
        Option<submilli_front_end::DocComment>,
    )>,
    /// Whether its getter and its setter use a `this` or a `super` of their
    /// own (CD-042's `reads_this`).
    reads_this: [bool; 2],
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
        // (Of this build alone, a defence: a component's member refused
        // with no root is built again, `declare_types`.)
        self.classes_past_stop.remove(&declaration);
        // Type parameters of one name twice (the pin's TS2300 at the
        // second): the class's types name its type parameters by name, so
        // its instance type has no lowering. Refused, which that error
        // covers, and its uses are rooted at it (I-366).
        let mut names = rustc_hash::FxHashSet::default();
        let duplicated = declaration.type_parameters(ast).iter().any(|parameter| {
            !names.insert(crate::sources::literal_text(parameter.name(ast).text(ast)))
        });
        if duplicated {
            let construct = format!(
                "the class `{}` of two type parameters of one name",
                script_type.name()
            );
            let note = "TypeScript reports the second (TS2300), which covers this refusal (no suppression directive hides it, row `suppression-directives`)".to_string();
            return Err(self.refuse_with_note(declaration, &construct, note));
        }
        // A base refused for a covered or rooted stop alone stops the
        // class past its members (I-542), as a member so stopped does; what
        // is asked of the base then is not.
        let mark = self.part_mark();
        let (base, mut past) = match self.class_base(script_type) {
            Ok(base) => (base, None),
            Err(stop) => (None, Some(self.past_stop(None, stop, mark)?)),
        };
        if past.is_none() {
            // (A member over an accessor of the base the pin rejects is that
            // error's, past which the others are asked, I-760.)
            if let Some(base) = &base {
                let mark = self.part_mark();
                if let Err(stop) = self.refuse_redeclared_kinds(script_type, base) {
                    past = Some(self.past_stop(None, stop, mark)?);
                }
            }
            self.refuse_unimplemented_abstract(script_type, base.as_ref())?;
        } else {
            // (Past a stopped base, whose entry is not built, an abstract
            // member it leaves unimplemented is asked of the checker: the
            // fixed program refuses the class for it.)
            let mark = self.part_mark();
            if let Err(stop) = self.refuse_past_redeclared_kinds(script_type) {
                past = Some(self.past_stop(past, stop, mark)?);
            }
            self.refuse_unimplemented_abstract(script_type, None)?;
            self.refuse_inherited_abstract(script_type)?;
        }
        // (An interface refused for a covered or rooted stop alone is such a
        // stop too, I-542.)
        let mark = self.part_mark();
        let implements = match self.implemented_interfaces(declaration) {
            Ok(implements) => implements,
            Err(stop) => {
                past = Some(self.past_stop(past, stop, mark)?);
                Vec::new()
            }
        };
        let mut members = Members::default();
        // A member an error covers, or one rooted at a refused alias,
        // stops the build, but after the other members are asked for
        // refusals of their own (I-529, I-534), as a function's header is
        // (D-617 (4)).
        // A later member of a stopped one's name (an overload, an
        // accessor's other half) is that member's symbol's, typed by it: no
        // refusal of its own; so is one whose type reads it.
        let mut stopped: rustc_hash::FxHashSet<(String, bool)> = rustc_hash::FxHashSet::default();
        // (Those members, whose parameters the walk of the class's bodies
        // sets aside: `walk_past_class_members`.)
        let mut stopped_members = rustc_hash::FxHashSet::default();
        let mut own_refusals = false;
        for member in declaration.members(ast).iter() {
            // (Of a member of a name: a property, a method or an accessor.)
            let named = matches!(
                member.kind(ast),
                SyntaxKind::PropertyDeclaration
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor
            )
            .then(|| self.class_member_name(member))
            .flatten()
            .map(|name| {
                let is_static = member.modifier_flags(ast).intersects(ModifierFlags::STATIC);
                (name, is_static)
            });
            if named.as_ref().is_some_and(|named| stopped.contains(named)) {
                stopped_members.insert(member);
                continue;
            }
            // (So is one typed by a stopped member's type, `C["a"]`.)
            if !stopped.is_empty()
                && self.reads_stopped_member(member, declaration, &|name| {
                    stopped.contains(&(name.to_string(), false))
                        || stopped.contains(&(name.to_string(), true))
                })
            {
                stopped_members.insert(member);
                continue;
            }
            let mark = self.part_mark();
            let before = self.refusal_mark();
            let kept = self.kept_mark();
            if let Err(stop) = self.build_class_member(script_type, member, &mut members) {
                // A setter of no written type is typed by its getter's
                // result: where a later getter's is covered or rooted, the
                // setter is that getter's, as a later half is an earlier
                // stopped one's; its refusal, of its parameter alone, is
                // taken back (I-546). (One elsewhere, of a decorator, is
                // the fixed program's too.)
                if matches!(stop, Stop::Refused)
                    && !self.is_rooted_since(mark)
                    && super::covering::is_untyped_setter(ast, member)
                    && let Some(parameter) = member.parameters(ast).iter().next()
                    && self.are_refusals_within(before, self.span(parameter)?)
                    && let Some(getter) = self.getter_of(member)
                    && getter.pos(ast) > member.pos(ast)
                    && let Some(getter_stop) = self.later_getter_stop(getter)?
                {
                    self.take_back_refusals(before);
                    self.discard_since(kept);
                    past = Some(PastStop::join(past, getter_stop));
                    stopped_members.insert(member);
                    continue;
                }
                // (A covered member's header with a refusal of its own
                // after the covered part, `m(y = f(1)): symbol`, refuses the
                // class in the fixed program, which then lowers no body;
                // what a rooted member's search finds under it does not.)
                own_refusals |= matches!(stop, Stop::Covered) && self.refusal_mark() > before;
                past = Some(self.past_stop(past, stop, mark)?);
                stopped.extend(named);
            }
        }
        // (No body is walked where a covered member's build reported a
        // refusal of its own, which refuses the class in the fixed program
        // too (any other's stops the build); nor of a class of overloads,
        // which the fixed program refuses for their syntax, D-635 (10),
        // reported here only where the build reached them.)
        if let Some(past) = past
            && (own_refusals || has_overload_signature(ast, declaration))
        {
            return Err(past.stop());
        }
        // (A bound an error covers, or one rooted at a refused alias, stops
        // the class past its bodies too, I-551; one refused for its own ends
        // it, as in the fixed program.)
        let (generics, bounds) = match self.declared_type_parameters(declaration) {
            Ok(declared) => declared,
            Err(stop) => return Err(past.map_or(stop, PastStop::stop)),
        };
        if let Some(past) = PastStop::either(past, bounds) {
            // (Its members' bodies are walked all the same, INT-110:
            // `walk_past_class_members`.)
            self.classes_past_stop.insert(declaration, stopped_members);
            return Err(past.stop());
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
            static_accessors,
            held,
            data,
            private_names: _,
        } = members;
        // A data property of the name of a method or an accessor a class
        // of the base's chain declares is the instance's own property over
        // the prototype's member (CD-022's `over_prototype`); a private
        // name is over nothing (`private_names`).
        let mut fields = fields;
        if let Some(base) = &base {
            for name in &data {
                if fields.get(name).is_some_and(|field| !field.private_name)
                    && self.is_over_prototype(base, name)
                    && let Some(field) = fields.get_mut(name)
                {
                    field.over_prototype = true;
                }
            }
        }
        script_type.note_held_statics(held);
        let (static_accessors, static_accessor_sigs) =
            named_static_accessors(static_accessors, &script_type.entry().mangled_name);
        script_type.note_static_accessors(static_accessors);
        // A class with no constructor of its own takes its base's
        // (`inheritance`).
        let (constructor, constructor_visibility) = match (constructor, &base) {
            (Some(own), _) => (own, constructor_visibility),
            (None, Some(base)) => (base.constructor(), base.constructor_visibility()),
            (None, None) => (Vec::new(), constructor_visibility),
        };
        // The checks of the fields that narrow an inherited one (O-163,
        // `field_checks`).
        let narrowing_checks =
            self.field_narrowing_checks(script_type, &fields, &accessors, base.is_some())?;
        Ok(TypeSymbol {
            kind: TypeKind::Class {
                // (Whatever its members, CD-043.)
                abstract_class: declaration
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::ABSTRACT),
                generics,
                fields,
                narrowing_checks,
                methods,
                method_visibility,
                accessors,
                constructor,
                constructor_visibility,
                statics,
                static_visibility,
                static_fields,
                static_accessors: static_accessor_sigs,
                extends: base.as_ref().map(super::inheritance::ClassBase::extends),
                implements,
                doc: None,
            },
            ..script_type.entry().clone()
        })
    }

    /// Refuses the first decorator of `node` (row `decorators`, which the
    /// syntax gate rejects since PRF-001: the refusal is dropped beside
    /// its error, D-859).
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
    /// refused is the root of the class's refusal; one refused for a
    /// covered or rooted stop alone (`is_root_declaration`, I-542) is a
    /// rooted use, past which the class's members are asked.
    fn implemented_interfaces(&mut self, declaration: Node) -> Step<Vec<MangledName>> {
        let ast = self.ast;
        let mut implements = Vec::new();
        let mut rooted = None;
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
                    // A refused declaration of the script: its error is the
                    // root.
                    super::declared::TypeDeclaration::Script
                        if self
                            .library
                            .script()
                            .is_some_and(|script| script.of_symbol(symbol).is_some()) =>
                    {
                        // (A root is asked past: a later one refused for
                        // its own is the root, as in the fixed program.)
                        if self.is_root_declaration(symbol) {
                            rooted = rooted.or(Some(reference));
                            continue;
                        }
                        return Err(self.refused_elsewhere());
                    }
                    // Any other type of the script (an alias's object type,
                    // `implements T1` of a `type T1 = { x: string }`) is no
                    // interface the class lists: TypeScript checks it
                    // structurally, and JavaScript has nothing of it.
                    _ => {}
                }
            }
        }
        if let Some(reference) = rooted {
            return Err(self.refuse_rooted(reference));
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
        let class = script_type.name();
        let flags = member.modifier_flags(ast);
        let is_static = flags.intersects(ModifierFlags::STATIC);
        match kind {
            SyntaxKind::Constructor => return self.build_constructor(class, member, members),
            // A static block runs where the class is declared
            // (`lower_class_statement`); the entry holds nothing of it.
            SyntaxKind::ClassStaticBlockDeclaration => return Ok(()),
            // CD-024, rejected for now (D-430): owner EXT-001, with the
            // operator's repair.
            SyntaxKind::IndexSignature => {
                let construct = format!("an index signature of the class `{class}`");
                let note = self.index_signature_note(member);
                return Err(self.refuse_with_note(member, &construct, note));
            }
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => {}
            _ => return Err(self.refuse_syntax_kind(member)),
        }
        let name_node = member.name(ast);
        // A private name (`#x`, CD-028): the declaring class's own member,
        // keyed by its name with its `#` and flagged (`private_names`).
        let private_name = name_node.kind(ast) == SyntaxKind::PrivateIdentifier;
        let Some(name) = self.class_member_name(member) else {
            // A computed name that the checker names by no string or
            // number literal, or that the pin names otherwise than
            // JavaScript (`late_bound_member_name`).
            if name_node.kind(ast) == SyntaxKind::ComputedPropertyName {
                let construct = format!(
                    "the computed name `{}` of a member of the class `{class}`",
                    self.source_text(name_node)
                );
                return Err(self.refuse(name_node, &construct));
            }
            return Err(self.refuse_syntax_kind(name_node));
        };
        // An auto-accessor (`accessor x`, `auto_accessors`).
        let auto_accessor = super::auto_accessors::is_auto_accessor(ast, member);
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
        // `accessor` on a member that is no property (the pin's TS1275 at
        // the keyword, which covers its refusal there).
        if !auto_accessor
            && let Some(modifier) = member
                .modifiers(ast)
                .nodes(ast)
                .iter()
                .find(|modifier| modifier.kind(ast) == SyntaxKind::AccessorKeyword)
        {
            return Err(self.refuse(modifier, "an `accessor` modifier of no property"));
        }
        let generator =
            kind == SyntaxKind::MethodDeclaration && member.asterisk_token(ast).is_some();
        let modifiers = if auto_accessor {
            MEMBER_MODIFIERS.union(ModifierFlags::ACCESSOR)
        } else {
            MEMBER_MODIFIERS
        };
        if generator {
            return Err(self.refuse_syntax_kind(member));
        }
        if !(flags & !modifiers).is_empty() {
            return Err(self.refuse_modifiers_but(member, modifiers));
        }
        // A private name is `Private` (the contract's `TypedClassDecl`).
        let visibility = if private_name {
            Visibility::Private
        } else {
            visibility_of(flags)
        };
        // An abstract private name (the pin's TS18019) and `#constructor`
        // (TS18012), whose errors cover the refusals: the contract
        // has no abstract private name, and JavaScript's parser rejects
        // `#constructor` before the script runs.
        if private_name && (flags.intersects(ModifierFlags::ABSTRACT) || name == "#constructor") {
            let construct = format!("the private name `{name}` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        // A private abstract method or accessor (the pin's TS1243, which
        // covers the refusal), which no subclass can implement: the
        // contract's abstract member is none (CD-030). An
        // abstract property declares nothing, private or not.
        if flags.intersects(ModifierFlags::ABSTRACT)
            && visibility == submilli_front_end::Visibility::Private
            && kind != SyntaxKind::PropertyDeclaration
        {
            let construct = format!("the private abstract member `{name}` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        // A second member of a name (the pin's TS2300 or TS2393, which
        // covers it) has no place in the entry: one member a name, but a
        // getter and a setter, which are each other's halves.
        let accessor = matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor);
        if members.declares(&name, is_static, accessor.then_some(kind)) {
            // A private name beside a member named by the same string (`#x`
            // and `"#x"`), which TypeScript accepts: the contract's class
            // keys its members by name, and refuses such a class (CD-028,
            // the contract's `TypedClassDecl`; D-744).
            let other_private = members.private_names.contains(&(name.clone(), is_static));
            let construct = if other_private == private_name {
                format!("the second declaration of `{name}` of the class `{class}`")
            } else {
                format!(
                    "the private name `{name}` beside a member named by its text, of the class `{class}`"
                )
            };
            return Err(self.refuse(member, &construct));
        }
        // A private name declared static and of the instance both (the
        // pin's TS2804, which covers the refusal):
        // JavaScript's parser rejects it before the script runs.
        if private_name && members.private_names.contains(&(name.clone(), !is_static)) {
            let construct = format!(
                "the private name `{name}` of the class `{class}`, static and of the instance"
            );
            return Err(self.refuse(member, &construct));
        }
        if private_name {
            members.private_names.insert((name.clone(), is_static));
        }
        // A static `prototype` (the pin's TS2699) and a field named
        // `constructor` by no computed name (TS18006), whose errors cover
        // the refusals: JavaScript throws a `TypeError` where the
        // class is defined, and a `SyntaxError` before the script runs. A
        // computed name, `["constructor"]`, names a field or an accessor
        // of that name, which TypeScript and JavaScript accept.
        if is_static && name == "prototype" {
            let construct = format!("the static member `prototype` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        let computed = name_node.kind(ast) == SyntaxKind::ComputedPropertyName;
        if kind == SyntaxKind::PropertyDeclaration && name == "constructor" && !computed {
            let construct = format!("the field `constructor` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        // An accessor named `constructor` by an identifier (the pin's
        // TS1341, which covers the refusal): a `SyntaxError`
        // in JavaScript. By a string (`get "constructor"()`), which
        // TypeScript accepts and JavaScript rejects as that early error, it
        // is lowered as TypeScript means it (D-380's rule; I-339).
        if !is_static
            && matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor)
            && name == "constructor"
            && name_node.kind(ast) == SyntaxKind::Identifier
        {
            let construct = format!("the accessor `constructor` of the class `{class}`");
            return Err(self.refuse(member, &construct));
        }
        match kind {
            SyntaxKind::PropertyDeclaration if auto_accessor => {
                self.build_auto_accessor(member, (class, &name, private_name), members)?;
            }
            // A static abstract property (the pin's TS1243) or one of an
            // initializer (TS1267), whose errors cover the refusals:
            // JavaScript defines the property, which the
            // abstract one would not.
            SyntaxKind::PropertyDeclaration
                if flags.intersects(ModifierFlags::ABSTRACT)
                    && (is_static || !member.initializer(ast).is_nil()) =>
            {
                let construct = if is_static {
                    format!("the static abstract property `{name}` of the class `{class}`")
                } else {
                    format!(
                        "the abstract property `{name}` of the class `{class}` of an initializer"
                    )
                };
                return Err(self.refuse(member, &construct));
            }
            // An abstract property, which JavaScript's class does not
            // define: absent from the instance until a subclass defines it,
            // and then in the subclass's order of keys (CD-023's
            // `abstract_property`).
            SyntaxKind::PropertyDeclaration if flags.intersects(ModifierFlags::ABSTRACT) => {
                let sig = self.class_field(member, visibility)?;
                members.data.insert(name.clone());
                members.fields.insert(
                    name,
                    FieldSig {
                        abstract_property: true,
                        ..sig
                    },
                );
            }
            SyntaxKind::PropertyDeclaration => {
                let sig = FieldSig {
                    private_name,
                    ..self.class_field(member, visibility)?
                };
                if !is_static {
                    members.data.insert(name.clone());
                }
                if is_static && member.initializer(ast).is_nil() {
                    let construct = format!(
                        "the static field `{name}` of the class `{class}` of no initializer"
                    );
                    return Err(self.refuse_static_without_value(name_node, &construct));
                }
                if is_static {
                    // A static field's doc is its signature's: the class's
                    // declaration holds no other node of it (a package's
                    // declaration reads it there, `document`).
                    let doc = self.doc_of(member)?;
                    members.static_fields.insert(name, FieldSig { doc, ..sig });
                } else {
                    members.fields.insert(name, sig);
                }
            }
            // A static abstract method (the pin's TS1243, which covers the
            // refusal), which JavaScript's class does not define (`C.m` is
            // `undefined`; D-427).
            SyntaxKind::MethodDeclaration
                if is_static && flags.intersects(ModifierFlags::ABSTRACT) =>
            {
                let construct =
                    format!("the static abstract method `{name}` of the class `{class}`");
                return Err(self.refuse(member, &construct));
            }
            // A bodyless optional method (`m?(): T;`), which JavaScript's
            // class does not define: a field of the method's type that no
            // initializer sets, absent until written (upstream's
            // `FieldSig::method` and `method_signature`).
            SyntaxKind::MethodDeclaration if is_method_signature(ast, member) => {
                if self.has_other_method_named(member, &name) {
                    let construct = format!("the overloads of `{name}` of the class `{class}`");
                    return Err(self.refuse_syntax(member, &construct));
                }
                let symbol = self.checker.get_symbol_of_declaration(member);
                let declared = self.checker.get_type_of_symbol(symbol);
                let ty = without_undefined(self.lower_type_at(declared, member)?);
                // A static one is a static field of its own, `undefined`
                // where the class is defined (`lower_static_fields`).
                let into = if is_static {
                    &mut members.static_fields
                } else {
                    &mut members.fields
                };
                into.insert(
                    name,
                    FieldSig {
                        private_name: false,
                        ty,
                        visibility,
                        readonly: false,
                        optional: true,
                        method: true,
                        over_prototype: false,
                        abstract_property: false,
                        inherited_from: None,
                        doc: None,
                    },
                );
            }
            // A static method a write names (`C.sm = f`): a static field
            // of the method's function type, holding the function where
            // the class is defined (`static_shadows`'
            // `is_written_static_method`).
            SyntaxKind::MethodDeclaration if is_static && self.is_written_static_method(member) => {
                // (The method's own refusals, a generic one's, first.)
                self.class_method(class, &name, member)?;
                let symbol = self.checker.get_symbol_of_declaration(member);
                let declared = self.checker.get_type_of_symbol(symbol);
                let ty = self.lower_type_at(declared, member)?;
                members.held.insert(name.clone());
                members.static_fields.insert(
                    name,
                    FieldSig {
                        private_name: false,
                        ty,
                        visibility,
                        readonly: false,
                        optional: false,
                        method: false,
                        over_prototype: false,
                        abstract_property: false,
                        inherited_from: None,
                        doc: None,
                    },
                );
            }
            SyntaxKind::MethodDeclaration => {
                let sig = MethodSig {
                    private_name,
                    // (CD-042: of a static, for a consumer alone.)
                    reads_this: is_static && crate::class_rules::uses_own_this(ast, member),
                    ..self.class_method(class, &name, member)?
                };
                let (into, visible) = if is_static {
                    (&mut members.statics, &mut members.static_visibility)
                } else {
                    (&mut members.methods, &mut members.method_visibility)
                };
                into.insert(name.clone(), sig);
                visible.insert(name, visibility);
            }
            // A static abstract accessor of no body (the pin's TS1243),
            // which JavaScript's class
            // does not define (`C.x` is `undefined`), as the static
            // abstract method above (D-733). One with a body is
            // an accessor the class has (D-733 (9)).
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                if is_static && is_abstract_member_declaration(ast, member) =>
            {
                let construct =
                    format!("the static abstract accessor `{name}` of the class `{class}`");
                return Err(self.refuse(member, &construct));
            }
            // A static accessor's halves are functions of the tree
            // (`static_names`), which its property's reads and
            // writes call; the entry holds each half with its function
            // (`static_accessors`, CD-038).
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor if is_static => {
                let mut accessor = self.class_accessor(&name, member)?;
                let private_name = is_private_name_member(ast, member);
                let (AccessorSig::Getter {
                    private_name: flag, ..
                }
                | AccessorSig::Setter {
                    private_name: flag, ..
                }) = &mut accessor;
                *flag = private_name;
                let doc = self.doc_of(member)?;
                let noted = members.static_accessors.entry(name).or_default();
                noted.private_name = private_name;
                let reads_this = crate::class_rules::uses_own_this(ast, member);
                let [getter_reads, setter_reads] = &mut noted.reads_this;
                match &accessor {
                    AccessorSig::Getter { ret_ty, .. } => {
                        noted.getter = Some(ret_ty.clone());
                        *getter_reads = reads_this;
                    }
                    AccessorSig::Setter { param, .. } => {
                        noted.setter = Some(param.ty.clone());
                        *setter_reads = reads_this;
                    }
                }
                noted
                    .sigs
                    .push((accessor, member_visibility(ast, member), doc));
            }
            // An accessor's property is a field of the instance: of its
            // getter's type, `readonly` without a setter (upstream's
            // entry); each half is an accessor of its own.
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                let mut accessor = self.class_accessor(&name, member)?;
                let (AccessorSig::Getter {
                    private_name: flag, ..
                }
                | AccessorSig::Setter {
                    private_name: flag, ..
                }) = &mut accessor;
                *flag = private_name;
                match &accessor {
                    AccessorSig::Getter { ret_ty, .. } => {
                        members
                            .fields
                            .entry(name)
                            .and_modify(|field| field.ty = ret_ty.clone())
                            .or_insert_with(|| FieldSig {
                                private_name,
                                ty: ret_ty.clone(),
                                visibility,
                                readonly: true,
                                optional: false,
                                method: false,
                                over_prototype: false,
                                abstract_property: false,
                                inherited_from: None,
                                doc: None,
                            });
                    }
                    AccessorSig::Setter { param, .. } => {
                        members
                            .fields
                            .entry(name)
                            .and_modify(|field| field.readonly = false)
                            .or_insert_with(|| FieldSig {
                                private_name,
                                ty: param.ty.clone(),
                                visibility,
                                readonly: false,
                                optional: false,
                                method: false,
                                over_prototype: false,
                                abstract_property: false,
                                inherited_from: None,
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

    /// The auto-accessor `member` (`accessor x`, named `name`, a private
    /// name where `private_name` says) of the class `class`, into
    /// `members` (`auto_accessors`): the property's halves, of its
    /// declared type, and its storage, a private field (static where the
    /// member is) of that type, which an abstract one has none of. A
    /// static one of no initializer is refused as a static field of none
    /// is (its storage would hold `undefined` where its type may have
    /// none); a static abstract one as a static abstract accessor is.
    fn build_auto_accessor(
        &mut self,
        member: Node,
        (class, name, private_name): (&str, &str, bool),
        members: &mut Members,
    ) -> Step<()> {
        let ast = self.ast;
        let flags = member.modifier_flags(ast);
        let is_static = flags.intersects(ModifierFlags::STATIC);
        let abstract_member = flags.intersects(ModifierFlags::ABSTRACT);
        let visibility = member_visibility(ast, member);
        let sig = self.class_field(member, visibility)?;
        // The property's type: of an optional one (`accessor x?: T`),
        // with `undefined`.
        let ty = submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
        let storage = |lowerer: &mut Self, sig: &FieldSig| {
            let Some(storage) = lowerer.auto_accessor_storage(member) else {
                return Err(lowerer.refuse_kind(member));
            };
            Ok((
                storage,
                FieldSig {
                    private_name: true,
                    visibility: super::auto_accessors::STORAGE_VISIBILITY,
                    readonly: false,
                    doc: None,
                    ..sig.clone()
                },
            ))
        };
        if is_static {
            if abstract_member {
                let construct =
                    format!("the static abstract accessor `{name}` of the class `{class}`");
                return Err(self.refuse(member, &construct));
            }
            if member.initializer(ast).is_nil() {
                let construct = format!(
                    "the static auto-accessor `{name}` of the class `{class}` of no initializer"
                );
                return Err(self.refuse_static_without_value(member.name(ast), &construct));
            }
            let (storage, field) = storage(self, &sig)?;
            members.static_fields.insert(storage, field);
            let halves = auto_accessor_halves(name, &ty, private_name, abstract_member);
            let doc = self.doc_of(member)?;
            members.static_accessors.insert(
                name.to_string(),
                StaticHalves {
                    getter: Some(ty.clone()),
                    setter: Some(ty),
                    private_name,
                    sigs: halves
                        .into_iter()
                        .map(|half| (half, visibility, doc.clone()))
                        .collect(),
                    // (Its halves are of `this`'s storage.)
                    reads_this: [true; 2],
                },
            );
            return Ok(());
        }
        if !abstract_member {
            let (storage, field) = storage(self, &sig)?;
            members.data.insert(storage.clone());
            members.fields.insert(storage, field);
        }
        members.fields.insert(
            name.to_string(),
            FieldSig {
                private_name,
                ty: ty.clone(),
                visibility,
                readonly: false,
                optional: false,
                method: false,
                over_prototype: false,
                abstract_property: false,
                inherited_from: None,
                doc: None,
            },
        );
        members.accessors.extend(auto_accessor_halves(
            name,
            &ty,
            private_name,
            abstract_member,
        ));
        Ok(())
    }

    /// The getter whose result types the setter `setter` that writes no
    /// type: its symbol's first, as TypeScript asks it
    /// (`getTypeOfAccessors`; a second getter of the name, TS2300, is
    /// another symbol's).
    fn getter_of(&mut self, setter: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(setter);
        if symbol.is_nil() {
            return None;
        }
        let declarations = &self.checker.sym(symbol).declarations;
        declarations
            .iter()
            .copied()
            .find(|declaration| declaration.kind(ast) == SyntaxKind::GetAccessor)
    }

    /// The stop the build of the getter `getter` meets at its result (at
    /// the type it writes, else at its name): covered by an error, or
    /// rooted at a refused alias (`script`'s `is_rooted_type`), asked as
    /// questions alone (nothing reported); `None` where its result lowers
    /// or is refused for itself.
    fn later_getter_stop(&mut self, getter: Node) -> Step<Option<PastStop>> {
        let ast = self.ast;
        let signature = self.checker.get_signature_from_declaration(getter);
        let result = self.checker.get_return_type_of_signature(signature);
        let site = super::script::return_site(ast, getter).unwrap_or(getter);
        match self.lower_type(result) {
            Ok(Some(_)) => Ok(None),
            Ok(None) => {
                let outside = self.outside(result);
                if self.is_rooted_type(result, outside, site) {
                    return Ok(Some(PastStop::Rooted));
                }
                match self.covers_type_refusal(site, result) {
                    Ok(true) => Ok(Some(PastStop::Covered)),
                    Ok(false) => Ok(None),
                    Err(failure) => Err(Stop::Failed(failure)),
                }
            }
            Err(exceeded) => {
                let span = self.span(site)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// The name of the member `member` of a class: an identifier, a string
    /// or a number (its canonical name), or a computed name of a literal
    /// (`["comp"]`, `[1]`, `` [`t`] ``, `[-1]`: [`is_literal_name`]), which
    /// JavaScript evaluates to the same key with no effect, by the name
    /// the checker gives it; of any other computed name, the checker's
    /// late-bound name of one literal (`[k]`, which JavaScript evaluates
    /// where the class is defined: [`Self::late_bound_member_name`]).
    pub(super) fn class_member_name(&mut self, member: Node) -> Option<String> {
        let ast = self.ast;
        // (A static block has none, with a modifier of its own too, `static
        // static {}`, the checker's error.)
        let name = present(member.name(ast))?;
        if name.kind(ast) == SyntaxKind::ComputedPropertyName && !is_literal_name(ast, name) {
            return self.late_bound_member_name(member);
        }
        // A private name is its text, `#` and all (the checker's symbol is
        // named apart for its class, `__#<class>@#x`).
        if name.kind(ast) == SyntaxKind::PrivateIdentifier {
            return Some(crate::sources::literal_text(name.text(ast)));
        }
        let name = self.declared_member_name(member)?;
        if self.is_behind_own_data(member) {
            return Some(super::inheritance::name_behind_own_data(&name));
        }
        Some(name)
    }

    /// The repair of the class's index signature `signature` (CD-024,
    /// rejected for now, D-430): a field of a `Map` of its key and value
    /// types, as written.
    fn index_signature_note(&self, signature: Node) -> String {
        let ast = self.ast;
        let written = |node: Node| present(node).map(|node| self.source_text(node));
        let key = signature
            .parameters(ast)
            .iter()
            .next()
            .and_then(|parameter| written(parameter.type_(ast)))
            .unwrap_or_else(|| "string".to_string());
        let value = written(signature.type_(ast)).unwrap_or_else(|| "unknown".to_string());
        format!(
            "Submilli does not take a class's index signature (the operator's decision on \
             CD-024, owner EXT-001): hold the entries in a field, \
             `entries = new Map<{key}, {value}>()`, read and written with `get` and `set`"
        )
    }

    /// The name the checker gives the member `member` of a computed name
    /// of no literal that is an entity name of one string or number
    /// literal's type (`[k]` of a `const k = "z"`, `[o.k]`: the checker's
    /// late-bound name, `isLateBindableName`, which is JavaScript's key of
    /// that value; `[f()]` is none);
    /// `None` for any other (a unique symbol's, `[Symbol.iterator]`, row
    /// `symbols`, EXT-001; a name the checker does not bind, of a type of
    /// no one literal, EXT-001 with the rejected CD-024), and for a signed
    /// number the pin names otherwise than JavaScript (`[-0]`, `[+1]`,
    /// which the rule of row `computed-name-key` rejects, O-155,
    /// `class_rules`). JavaScript evaluates such a name where the
    /// class is defined (`lower_class_statement`).
    fn late_bound_member_name(&mut self, member: Node) -> Option<String> {
        let ast = self.ast;
        let name = member.name(ast);
        let expression = super::expressions::skip_parentheses(ast, name.expression(ast));
        if expression.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && expression.operand(ast).kind(ast) == SyntaxKind::NumericLiteral
        {
            return None;
        }
        if !self.checker.is_late_bindable_name(name) {
            return None;
        }
        // (The declaration's symbol is the late-bound one, of the name;
        // a unique symbol's is internal.)
        self.declared_member_name(member)
    }

    /// The computed names of no literal of the members of the class
    /// `statement` (`[k]`), each an expression statement where the walk
    /// is, in the order of the source: JavaScript evaluates each where
    /// the class is defined, before any static field's initializer.
    fn lower_computed_names(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        for member in statement.members(ast).iter() {
            if !matches!(
                member.kind(ast),
                SyntaxKind::PropertyDeclaration
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor
            ) {
                continue;
            }
            let name = member.name(ast);
            if name.kind(ast) != SyntaxKind::ComputedPropertyName || is_literal_name(ast, name) {
                continue;
            }
            let span = self.span(name)?;
            // (The expression a level below its statement, as a static
            // field's initializer is.)
            self.enter(name)?;
            let key = self.lower_member_initializer(name.expression(ast));
            self.leave();
            let key = key?;
            let statement = self.push_stmt(
                submilli_front_end::typed_ast::TypedStmtKind::Expr(key),
                span,
            )?;
            self.typed_ast.top_level_statements.push(statement);
        }
        Ok(())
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
            private_name: false,
            ty,
            visibility,
            readonly: member
                .modifier_flags(ast)
                .intersects(ModifierFlags::READONLY),
            optional,
            method: false,
            over_prototype: false,
            abstract_property: false,
            inherited_from: None,
            doc: None,
        })
    }

    /// The signature of the method `member`, `name` of the class `class`:
    /// its parameters (each as a call binds it: optional where it may be
    /// left out, of its declared type) and its result, refused where it
    /// is optional, generic or overloaded, or where a parameter is of a
    /// form the walk of its body would refuse.
    fn class_method(&mut self, class: &str, name: &str, member: Node) -> Step<MethodSig> {
        self.with_method_type_parameters(member, |lowerer| {
            lowerer.class_method_renamed(class, name, member)
        })
    }

    /// [`Self::class_method`], with the method's type parameters named
    /// apart from its class's (`generic_classes`).
    fn class_method_renamed(&mut self, class: &str, name: &str, member: Node) -> Step<MethodSig> {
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
            // (Beside another method of the name, the overloads are refused
            // for their syntax, which no error inside a signature makes: a
            // covered first one hides none, I-541. A lone signature's error,
            // TS2391's missing body, covers it.)
            if is_abstract || self.has_other_method_named(member, name) {
                return Err(self.refuse_syntax(member, &construct));
            }
            return Err(self.refuse(member, &construct));
        }
        // A bound an error covers, or one rooted at a refused alias, stops
        // the method past the rest of its header (I-540), as a parameter
        // so stopped does, after its result is asked (D-617 (4), I-529).
        let (generics, bounds) =
            self.header_type_parameters(member, super::parameters::TypeParameterNaming::Renamed)?;
        let mark = self.part_mark();
        // (Not past a `this` parameter's stop: its reads, which the
        // covering walk does not link to it, may make the result, as a
        // function's header stops at once, `lower_header_parameters`.)
        let has_this = member
            .parameters(ast)
            .iter()
            .any(|parameter| crate::ast::is_this_parameter(ast, parameter));
        let (params, mut past) = match self.class_parameters(member) {
            Ok(params) => (params, bounds),
            Err(stop) if has_this => return Err(stop),
            Err(stop) => (Vec::new(), Some(self.past_stop(bounds, stop, mark)?)),
        };
        let signature = self.checker.get_signature_from_declaration(member);
        let return_type = self.checker.get_return_type_of_signature(signature);
        let mark = self.part_mark();
        let ret = match self.lower_annotated_type_at(
            return_type,
            member,
            super::script::return_site(ast, member),
        ) {
            Ok(ret) => ret,
            Err(stop) => {
                past = Some(self.past_stop(past, stop, mark)?);
                Type::Error
            }
        };
        if let Some(past) = past {
            return Err(past.stop());
        }
        // A type guard or an assertion of a parameter or of `this` is the
        // method's predicate, its asserted type refused at its own place as
        // the result's is (as a static method's, `lower_static_function`).
        let own = {
            let symbol = self.checker.get_symbol_of_declaration(member);
            self.checker.get_type_of_symbol(symbol)
        };
        let predicate = self.function_predicate(
            member,
            signature,
            super::script::return_site(ast, member),
            (member.name(ast), own),
        )?;
        Ok(MethodSig {
            // `abstract m(): T;` defines nothing on the prototype
            // (CD-030, SUB-2507).
            abstract_member: is_abstract_member_declaration(ast, member),
            private_name: false,
            overloads: Vec::new(),
            // `m?() { … }`: TypeScript's type of the member holds
            // `undefined`, so a call goes through `?.` (the prototype's
            // method is always there).
            optional: member.question_token(ast).is_some(),
            generics,
            params,
            ret,
            predicate,
            inherited_from: None,
            reads_this: false,
            doc: None,
        })
    }

    /// Whether a method of the class that declares `member`, as static as
    /// it, other than
    /// `member` is named `name`.
    fn has_other_method_named(&mut self, member: Node, name: &str) -> bool {
        let ast = self.ast;
        let class = member.parent(ast);
        // (A static method and an instance one of a name are two members,
        // INT-070's review, round 3.)
        let is_static = |node: Node| node.modifier_flags(ast).intersects(ModifierFlags::STATIC);
        let static_member = is_static(member);
        class.members(ast).iter().any(|other| {
            other != member
                && other.kind(ast) == SyntaxKind::MethodDeclaration
                && is_static(other) == static_member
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
        // A parameter an error covers, or one rooted at a refused alias,
        // stops the member after the others are asked (D-617 (4), I-529).
        let mut past = None;
        for (index, parameter) in parameters.iter().enumerate() {
            let last = index.saturating_add(1) == count;
            // A parameter's decorator is row `decorators`' (PRF-001).
            self.refuse_decorators(parameter)?;
            let mark = self.part_mark();
            let header = match self.lower_parameter_header(parameter, last) {
                Ok(header) => header,
                // (A `this` parameter's, at once, as a function's header
                // stops: `parameters`' `lower_header_parameters`.)
                Err(Stop::Covered) if crate::ast::is_this_parameter(ast, parameter) => {
                    return Err(Stop::Covered);
                }
                Err(stop) => {
                    past = Some(self.past_stop(past, stop, mark)?);
                    continue;
                }
            };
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
        match past {
            Some(past) => Err(past.stop()),
            None => Ok(params),
        }
    }

    /// The constructor `member` of the class `class`: its parameters,
    /// each parameter property a field of the instance of its parameter's
    /// slot (upstream's), and its visibility. One with no body is an
    /// overload's signature.
    fn build_constructor(&mut self, class: &str, member: Node, members: &mut Members) -> Step<()> {
        let ast = self.ast;
        // (A second body is the overloads' too where the first was stopped
        // before it was built, as where it was: the fixed program builds
        // the first, I-541.)
        let second_body = !member.body(ast).is_nil()
            && members.constructor.is_none()
            && member
                .parent(ast)
                .members(ast)
                .iter()
                .take_while(|other| *other != member)
                .any(|other| {
                    other.kind(ast) == SyntaxKind::Constructor && !other.body(ast).is_nil()
                });
        if member.body(ast).is_nil() || members.constructor.is_some() || second_body {
            let construct = format!("the overloads of the constructor of the class `{class}`");
            // (Beside another constructor, the overloads are refused for
            // their syntax, as a method's are, which no error inside a
            // signature makes: a covered first one hides none, I-541. A
            // lone signature's error, TS2390's missing body, covers it.)
            let overloaded = member
                .parent(ast)
                .members(ast)
                .iter()
                .any(|other| other != member && other.kind(ast) == SyntaxKind::Constructor);
            if overloaded {
                return Err(self.refuse_syntax(member, &construct));
            }
            return Err(self.refuse(member, &construct));
        }
        let flags = member.modifier_flags(ast);
        let modifiers = ModifierFlags::ACCESSIBILITY_MODIFIER;
        if !(flags & !modifiers).is_empty() {
            return Err(self.refuse_modifiers_but(member, modifiers));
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
            members.data.insert(param.name.clone());
            // Of TypeScript's type: `T | undefined` of an optional one
            // (`s?: T`), `T` of one with a default (`s: T = d`), which the
            // field holds once the default is applied (upstream's own
            // form: the field of the type, the parameter of its slot).
            let defaulted = !parameter.initializer(ast).is_nil();
            members.fields.insert(
                param.name.clone(),
                FieldSig {
                    private_name: false,
                    ty: submilli_front_end::ObjectField::widen_optional(
                        param.optional && !defaulted,
                        param.ty.clone(),
                    ),
                    visibility: visibility_of(modifiers),
                    readonly: modifiers.intersects(ModifierFlags::READONLY),
                    optional: false,
                    method: false,
                    over_prototype: false,
                    abstract_property: false,
                    inherited_from: None,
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
        // `abstract get x(): T;` defines nothing on the prototype (CD-030,
        // SUB-2507).
        let abstract_member = is_abstract_member_declaration(ast, member);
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
                abstract_member,
                private_name: false,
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
            abstract_member,
            private_name: false,
            name: name.to_string(),
            param,
        })
    }
}

/// The class whose members' bodies [`Lowerer::walk_past_class_members`]
/// walks, refused for a member an error covers or one rooted at a refused
/// alias (I-529, I-534, D-629): a use of it the fixed program lowers (of
/// its `this` or `super`, a `new` or an `instanceof` of it, a member
/// through it, a type of it) is its stop's.
pub(super) struct PastClass {
    /// The class's declaration.
    declaration: Node,
    /// Its symbol.
    symbol: crate::prelude::SymbolId,
    /// Each node asked whether it is a use of its `this` or `super`, or an
    /// access or a call through one ([`Lowerer::is_past_class_use`]).
    uses: rustc_hash::FxHashMap<Node, bool>,
}

impl PastClass {
    /// The class's declaration.
    pub(super) fn declaration(&self) -> Node {
        self.declaration
    }
}

/// How many parts of a type [`Lowerer::names_past_class`] takes in at most.
const MAX_PAST_CLASS_TYPE_PARTS: usize = 256;

/// The class whose member's body the walk is in (`Lowerer::class_context`).
#[derive(Clone)]
pub(super) struct ClassContext {
    /// The class's declaration.
    pub(super) declaration: Node,
    /// The type of its instance, the type of `this` (`ClassRef`).
    pub(super) instance: Type,
    /// Whether the member is static: its `this` is the class's
    /// constructor (the class of a static block or a static field's
    /// initializer, `receivers`; of a static method or accessor, the class
    /// it is called through, `receivers`' `static_this_class`).
    pub(super) in_static: bool,
    /// Of a copy of a static method or accessor's half (`static_copies`),
    /// the class it runs on, which its `this` is.
    pub(super) running: Option<MangledName>,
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
            // A class of no name: a default export's (O-74), the only
            // class of the top level the walk of the script's types does
            // not reach (a defence otherwise).
            self.refuse_default_export_of(statement)?;
            return Err(self.refuse_kind(statement));
        };
        if script_type.is_refused() {
            // (One refused for a covered or rooted member alone: its static
            // initializers and blocks walked where they run, INT-110.)
            if self.classes_past_stop.contains_key(&statement) {
                self.walk_past_class_members(statement, true)?;
            } else {
                // (Else none of its bodies is walked, only searched: the
                // lowering reads no record in it, I-550.)
                self.leave_out_class(statement)?;
            }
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
        // (Outside the class's members: a computed name's `this` is the
        // code's around the class.)
        self.lower_computed_names(statement)?;
        // Its own properties over the static fields it inherits, absent
        // where it is defined (`static_shadows`).
        self.lower_static_shadows(script_type, entry, statement)?;
        let instance = self.class_instance_type(script_type)?;
        let around = self.class_context.replace(ClassContext {
            declaration: statement,
            instance,
            in_static: true,
            running: None,
        });
        let lowered = self.lower_at_constraints((statement, statement), |lowerer| {
            lowerer.lower_static_fields(statement, &class, script_type.name(), static_fields)
        });
        self.class_context = around;
        lowered?;
        // Its outer binding, initialized once its static initialization
        // has ended (`outer_bindings`, I-425).
        if let Some(guard) = script_type.outer_guard() {
            self.define_outer_binding(statement, script_type.name(), guard)?;
        }
        Ok(())
    }

    /// The static fields of the class `statement` (`class`, named `name`),
    /// each a `const` global of its own, assigned its initializer's value
    /// at the top level, and its static blocks, in the order of the
    /// source, as JavaScript runs them where the class is defined.
    fn lower_static_fields(
        &mut self,
        statement: Node,
        class: &MangledName,
        name: &str,
        static_fields: &BTreeMap<String, FieldSig>,
    ) -> Step<()> {
        let ast = self.ast;
        // A bodyless optional static method (`static m?(): T;`), which
        // JavaScript's class does not define: a static field of the
        // method's type that holds `undefined` from where the class is
        // defined, before any initializer runs, until it is written.
        for member in statement.members(ast).iter() {
            if member.kind(ast) != SyntaxKind::MethodDeclaration
                || !member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
                || !is_method_signature(ast, member)
            {
                continue;
            }
            let Some(field) = self.class_member_name(member) else {
                return Err(self.refuse_kind(member));
            };
            let Some(sig) = static_fields.get(&field).filter(|sig| sig.method) else {
                return Err(self.refuse_kind(member));
            };
            let span = self.span(member.name(ast))?;
            self.enter(member)?;
            let value = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined);
            self.leave();
            let doc = self.doc_of(member)?;
            self.define_static_field(member, (class, name, &field), (sig, doc), value?)?;
        }
        // A static method a write names: a static field that holds its
        // function from where the class is defined, before any initializer
        // runs (JavaScript defines the class's methods first).
        for member in statement.members(ast).iter() {
            if member.kind(ast) != SyntaxKind::MethodDeclaration
                || !member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
                || !self.is_written_static_method(member)
            {
                continue;
            }
            let Some(field) = self.class_member_name(member) else {
                return Err(self.refuse_kind(member));
            };
            let (Some(sig), Some(entry)) = (
                static_fields.get(&field),
                self.library
                    .script()
                    .and_then(|script| script.of_declaration(statement))
                    .and_then(super::declarations::ScriptType::built),
            ) else {
                return Err(self.refuse_kind(member));
            };
            let span = self.span(member.name(ast))?;
            let function = self.static_method_function(entry, &field);
            self.enter(member)?;
            // Of the function's own type (an optional method's field holds
            // `undefined` too, which the function is not).
            let value = self.push_expr(
                TypedExprKind::FunctionRef {
                    mangled: function,
                    name: submilli_front_end::Ident {
                        name: format!("{name}.{field}"),
                        span,
                    },
                },
                span,
                without_undefined(sig.ty.clone()),
            );
            self.leave();
            // (The method's doc is its function's.)
            self.define_static_field(member, (class, name, &field), (sig, None), value?)?;
        }
        for member in statement.members(ast).iter() {
            // A static block, among the initializers in the order of the
            // source: its block, a top-level statement of a scope of its
            // own (a statement in it the walk refuses keeps its place,
            // `statements`).
            if member.kind(ast) == SyntaxKind::ClassStaticBlockDeclaration {
                for lowered in self.lower_statement(member.body(ast))? {
                    self.typed_ast.top_level_statements.push(lowered);
                }
                continue;
            }
            if member.kind(ast) != SyntaxKind::PropertyDeclaration
                || !member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
            {
                continue;
            }
            // A static auto-accessor's initializer is its storage's.
            let field = if super::auto_accessors::is_auto_accessor(ast, member) {
                self.auto_accessor_storage(member)
            } else {
                self.class_member_name(member)
            };
            let Some(field) = field else {
                return Err(self.refuse_kind(member));
            };
            let (Some(sig), Some(initializer)) =
                (static_fields.get(&field), present(member.initializer(ast)))
            else {
                return Err(self.refuse_kind(member));
            };
            self.enter(member)?;
            let value = self.lower_member_initializer(initializer);
            self.leave();
            let doc = self.doc_of(member)?;
            self.define_static_field(member, (class, name, &field), (sig, doc), value?)?;
        }
        Ok(())
    }

    /// The static field `field` of the class `class` (named `name`),
    /// declared by `member` with the signature `sig`: a `const` global of
    /// its own (rebindable where it is not `readonly`), assigned `value`
    /// at the top level where the walk is.
    fn define_static_field(
        &mut self,
        member: Node,
        (class, name, field): (&MangledName, &str, &str),
        (sig, doc): (&FieldSig, Option<submilli_front_end::DocComment>),
        value: submilli_front_end::ExprId,
    ) -> Step<()> {
        let ast = self.ast;
        let ty = submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
        let span = self.span(member)?;
        let mangled = submilli_front_end::mangle::static_member(class, field);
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
        self.add_global(submilli_front_end::typed_ast::TypedGlobal {
            name: ident,
            mangled_name: mangled,
            ty,
            kind: submilli_front_end::typed_ast::GlobalKind::Const,
            doc,
            span,
        });
        self.typed_ast.top_level_statements.push(assignment);
        // A field its class's code may read before this initializer has
        // run, where it redeclares an inherited static: present from here
        // on (`static_shadows`, I-354).
        if let Some(shadow) = self.own_field_shadow(class, field) {
            let yes = self.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)?;
            let mark = self.push_stmt(
                submilli_front_end::typed_ast::TypedStmtKind::AssignGlobal {
                    ident: submilli_front_end::Ident {
                        name: super::static_names::label(
                            &format!("{name}.{field}"),
                            super::static_names::PRESENT,
                        ),
                        span,
                    },
                    mangled: shadow,
                    target_ty: Type::Boolean,
                    value: yes,
                },
                span,
            )?;
            self.typed_ast.top_level_statements.push(mark);
        }
        Ok(())
    }

    /// The setter of the own property over the static field `field` of the
    /// class `owner` that its class's code may write before the field's
    /// initializer has run (`ShadowOver::Own`), where the write `node` is
    /// inside the class's body: JavaScript's `[[Set]]` through the class
    /// there runs an inherited accessor's setter, or defines the class's
    /// own property, until the initializer has (`static_shadows`, I-423).
    /// (Outside the body the class's binding is not initialized until the
    /// class is, as for a read.)
    pub(super) fn own_shadow_setter(
        &mut self,
        node: Node,
        owner: &TypeSymbol,
        field: &str,
    ) -> Option<MangledName> {
        let script_type = self.library.script()?.of_entry(owner)?;
        let (_, shadow) = script_type.static_shadow(field)?;
        (shadow.over == super::declarations::ShadowOver::Own
            && crate::ast::is_node_descendant_of(self.ast, node, script_type.declaration))
        .then(|| shadow.accessor.function(false).clone())
    }

    /// The global of whether the static field `field` of the class `class`
    /// is present, where it is an own property its class's code may read
    /// before its initializer has run (`ShadowOver::Own`).
    fn own_field_shadow(&mut self, class: &MangledName, field: &str) -> Option<MangledName> {
        let (entry, _) = self.library.type_by_mangled(class)?;
        let (_, shadow) = self
            .library
            .script()?
            .of_entry(entry)?
            .static_shadow(field)?;
        (shadow.over == super::declarations::ShadowOver::Own).then(|| shadow.present.clone())
    }

    /// The initializer `initializer` of a field: its expression, or, where
    /// the lowering refuses a construct in it (reported), the placeholder
    /// that takes its place, so that the class stays one of the tree; what
    /// the walk kept is taken back.
    fn lower_member_initializer(&mut self, initializer: Node) -> Step<submilli_front_end::ExprId> {
        let mark = self.kept_mark();
        let uses = self.rooted_search.uses_mark();
        let lowered = self.lower_expression(initializer);
        // (Searched past a use rooted at a refused alias it stops at, as a
        // statement is, I-534.)
        match self.search_past_rooted(lowered, uses, initializer) {
            Ok((value, _)) => Ok(value),
            Err(Stop::Refused) => {
                self.discard_since(mark);
                Ok(self.expression_placeholder(initializer)?.0)
            }
            Err(stop) => Err(stop),
        }
    }

    /// Walks the members of the class `declaration`, refused for a member
    /// an error covers or one rooted at a refused alias alone
    /// (`classes_past_stop`), for the refusals of their own the fixed
    /// program reports in their bodies (I-529, I-534, D-629): with
    /// `statics`, its static fields' initializers and static blocks, which
    /// run where the class is declared (`lower_class_statement`); else its
    /// instance fields' initializers, its constructor, its methods and its
    /// accessors, static or not (`lower_class_bodies`). Nothing of a walk
    /// is kept: the class has no entry, so its bodies have no class
    /// context, and a use of its `this` or `super` is its stop's
    /// ([`Self::refuse_past_class_use`]), which the unit around it is
    /// searched past, as a use rooted at a refused alias is.
    fn walk_past_class_members(&mut self, declaration: Node, statics: bool) -> Step<()> {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let around = self.past_class.replace(PastClass {
            declaration,
            symbol,
            uses: rustc_hash::FxHashMap::default(),
        });
        let class_context = self.class_context.take();
        let mut walked = Ok(());
        for member in declaration.members(ast).iter() {
            let is_static = member.modifier_flags(ast).intersects(ModifierFlags::STATIC);
            let runs_where_declared = match member.kind(ast) {
                SyntaxKind::ClassStaticBlockDeclaration => true,
                SyntaxKind::PropertyDeclaration => is_static,
                _ => false,
            };
            if runs_where_declared != statics {
                continue;
            }
            // (A member of a stopped one's name, or typed by its type, which
            // the build left to that one: `build_class`.)
            let left_to_stopped = self
                .classes_past_stop
                .get(&declaration)
                .is_some_and(|left| left.contains(&member));
            let mark = self.kept_mark();
            let member_walked = self.walk_past_class_member(member, is_static, left_to_stopped);
            self.discard_since(mark);
            if let Err(Stop::Failed(failure)) = member_walked {
                walked = Err(Stop::Failed(failure));
                break;
            }
        }
        self.class_context = class_context;
        self.past_class = around;
        walked
    }

    /// [`Self::walk_past_class_members`] of the member `member` (static
    /// where `is_static` says): a field's initializer, a static block, or a
    /// function-like member's body after its header, whose covered or
    /// rooted parameters are set aside (`lower_header_parameters`); every
    /// parameter of one `left_to_stopped` (an accessor's other half, whose
    /// type is the stopped half's).
    fn walk_past_class_member(
        &mut self,
        member: Node,
        is_static: bool,
        left_to_stopped: bool,
    ) -> Step<()> {
        let ast = self.ast;
        match member.kind(ast) {
            SyntaxKind::PropertyDeclaration => {
                let Some(initializer) = present(member.initializer(ast)) else {
                    return Ok(());
                };
                self.enter(member)?;
                let value = if is_static {
                    self.lower_member_initializer(initializer)
                } else {
                    self.in_member(member, |lowerer| {
                        lowerer.lower_member_initializer(initializer)
                    })
                };
                self.leave();
                value.map(drop)
            }
            SyntaxKind::ClassStaticBlockDeclaration => {
                self.lower_statement(member.body(ast)).map(drop)
            }
            SyntaxKind::Constructor
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => {
                let Some(body) = present(member.body(ast)) else {
                    return Ok(());
                };
                // (A method's type parameters first, as its build asks
                // them: a bound an error covers, or one rooted at a refused
                // alias, stops it past the rest of its header, I-540; its
                // build stopped the class so.)
                let bounds = if member.kind(ast) == SyntaxKind::MethodDeclaration {
                    self.header_type_parameters(
                        member,
                        super::parameters::TypeParameterNaming::Renamed,
                    )?
                    .1
                } else {
                    None
                };
                let around = std::mem::replace(&mut self.in_static_member, is_static);
                let walked = self.with_method_type_parameters(member, |lowerer| {
                    lowerer.in_member(member, |lowerer| {
                        let header = if left_to_stopped {
                            super::parameters::HeaderParameters {
                                lowered: Vec::new(),
                                stopped: member.parameters(ast).iter().collect(),
                                stop: bounds,
                            }
                        } else {
                            lowerer.lower_header_parameters(member, bounds)?
                        };
                        lowerer.bind_parameters(&header.lowered)?;
                        lowerer.set_aside_parameters(&header.stopped)?;
                        lowerer.lower_function_body(&header.lowered, body)
                    })
                });
                self.in_static_member = around;
                walked.map(drop)
            }
            _ => Ok(()),
        }
    }

    /// The stop of `node`, where it is a use of the `this` or `super` of
    /// the class whose bodies [`Self::walk_past_class_members`] walks, or
    /// an access or a call through one ([`Self::is_past_class_use`]): the
    /// class is refused for a member an error covers or one rooted at a
    /// refused alias, which the fixed program lowers, so the use has no
    /// error of its own; it is noted as a rooted use, what is under it
    /// searched, so that the unit around it is searched past it (I-534).
    /// An instance method read as a value through one (`const g =
    /// this.n`, `super.n`) is refused as the fixed program refuses it; an
    /// access through one (`this.n.length`) is lowered as there, its
    /// receiver first.
    pub(super) fn refuse_past_class_use(&mut self, node: Node) -> Option<Stop> {
        if !self.is_past_class_use(node) {
            return None;
        }
        let ast = self.ast;
        // A member no class declares read through an instance's `this`
        // (`this.zz`, the pin's TS2339, which covers it): the
        // fixed program refuses it as an instance's unknown member (I-546).
        if node.kind(ast) == SyntaxKind::PropertyAccessExpression
            && let this = super::expressions::skip_parentheses(ast, node.expression(ast))
            && this.kind(ast) == SyntaxKind::ThisKeyword
            && !is_static_this(ast, this)
            && self
                .expression_facts(node)
                .and_then(|facts| facts.symbol)
                .is_none_or(|symbol| symbol == self.checker.unknown_symbol)
        {
            let construct = format!(
                "the member `{}` of an instance of a class",
                self.source_text(node)
            );
            return Some(self.refuse(node, &construct));
        }
        // (A static member's `this` as a value, `const { n } = this`: the
        // class read as one, row `class-values`, as `lower_this` refuses
        // it, I-551.)
        // (Not a receiver's, `this.t += 1`, which the member's route reads.)
        if node.kind(ast) == SyntaxKind::ThisKeyword
            && is_static_this(ast, node)
            && super::receivers::access_through(ast, node).is_none()
        {
            if let Some(stop) = self.refuse_static_member_through_class(node) {
                return Some(stop);
            }
            // (Where the class is read as a value elsewhere, that error's,
            // I-756.)
            if let Some(facts) = self.expression_facts(node)
                && self.is_made_by_reported_form(facts.ty)
            {
                return Some(Stop::Covered);
            }
            let name = self
                .past_class
                .as_ref()
                .map(|past| past.declaration.name(ast))
                .and_then(present)
                .map_or_else(|| "this".to_string(), |name| self.source_text(name));
            let construct = format!("the class `{name}` read as a value");
            return Some(self.refuse(node, &construct));
        }
        let receiver = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                Some(node.expression(ast))
            }
            SyntaxKind::NonNullExpression => Some(node),
            _ => None,
        };
        if let Some(mut receiver) = receiver {
            while matches!(
                receiver.kind(ast),
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
            ) {
                receiver = receiver.expression(ast);
            }
            if self.is_instance_method_access(receiver) {
                return None;
            }
        }
        if let Some(stop) = self.refuse_past_method_value(node) {
            return Some(stop);
        }
        Some(self.refuse_rooted(node))
    }

    /// The refusal of `node`, an access through the `this` or `super` of
    /// the class whose bodies [`Self::walk_past_class_members`] walks,
    /// where it reads an instance method as a value (neither called nor
    /// written): the fixed program's (`lower_class_member_read`'s, and
    /// `inheritance`'s for `super`), JavaScript's unbound method.
    fn refuse_past_method_value(&mut self, node: Node) -> Option<Stop> {
        let ast = self.ast;
        if !self.is_instance_method_access(node) {
            return None;
        }
        let symbol = self.expression_facts(node)?.symbol?;
        // (A method of no class of the script, an inherited built-in's
        // (`this.toString`), is read as the fixed program reads it.)
        let member = self.class_member_declaration(symbol);
        let mut operand = node;
        while operand.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            operand = operand.parent(ast);
        }
        let parent = operand.parent(ast);
        // (A call through `!` or a cast calls the method on its receiver, a
        // built-in's one only tested is a function that throws, and one of a
        // value that is an instance and more (`"a" in u && u.m`) is no class's
        // read.)
        let is_called = self.is_called(node)
            || self.is_cast_callee(node)
            || parent.kind(ast) == SyntaxKind::TaggedTemplateExpression
                && parent.tag(ast) == operand;
        let is_lowered = member.is_some_and(|(declaration, _)| {
            self.checker.is_prelude_declaration(declaration) && self.is_only_tested(node)
        }) || self.is_read_off_intersection(node);
        if is_called || is_lowered || crate::ast::is_assignment_target(ast, operand) {
            return None;
        }
        let receiver = super::expressions::skip_parentheses(ast, node.expression(ast));
        if receiver.kind(ast) == SyntaxKind::SuperKeyword {
            let construct = format!("the method `{}` read as a value", self.source_text(node));
            return Some(self.refuse_unless_at_member(node, &construct, unbound_method_note()));
        }
        let Some((declaration, holder)) = member else {
            return Some(self.refuse_method_value(node));
        };
        let class = crate::sources::literal_text(holder.name(ast).text(ast));
        let method = self.class_member_name(declaration)?;
        // (An optional one of no body reads as a field, of its type.)
        if !self.is_prototype_method(symbol) {
            return Some(self.refuse_class_method_value(node, &class, &method));
        }
        let construct = class_method_value(&class, &method);
        Some(self.refuse_unless_at_member(node, &construct, unbound_method_note()))
    }

    /// The refusal of `node`, in a program with errors, where it reads a method
    /// of a class of the script as a value: the fixed program refuses it so
    /// before its receiver, whatever an error covers of either
    /// ([`Self::refuse_past_method_value`]). Not off an instance of a class
    /// refused for a part of its own, whose refusal is the root there too.
    pub(super) fn refuse_covered_method_value(&mut self, node: Node) -> Option<Stop> {
        if !self.has_errors() || !self.is_instance_method_access(node) {
            return None;
        }
        let symbol = self.expression_facts(node)?.symbol?;
        if !self.is_prototype_method(symbol) || self.is_read_off_refused_class(node) {
            return None;
        }
        self.refuse_past_method_value(node)
    }

    /// Whether the receiver of the access `node` is an instance of a class of
    /// the script refused for a part of its own, which the fixed program
    /// refuses too: the read is no refusal of its own there.
    fn is_read_off_refused_class(&mut self, node: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        let Some(receiver) = self.expression_facts(receiver) else {
            return false;
        };
        let class = self.checker.ty(receiver.ty).symbol;
        !class.is_nil()
            && self.is_refused_declaration(class)
            && !self.is_refused_through_alias(class)
    }

    /// Whether the receiver of the access `node` is of an intersection.
    fn is_read_off_intersection(&self, node: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        self.expression_facts(receiver).is_some_and(|facts| {
            self.checker
                .ty(facts.ty)
                .flags
                .intersects(TypeFlags::INTERSECTION)
        })
    }

    /// Whether `node` is a property or element access naming a method that
    /// is no static one of a class of the script.
    fn is_instance_method_access(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return false;
        }
        let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return false;
        };
        self.checker
            .sym(symbol)
            .flags
            .intersects(crate::prelude::SymbolFlags::METHOD)
            && !self
                .class_member_declaration(symbol)
                .is_some_and(|(declaration, _)| {
                    declaration
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::STATIC)
                })
    }

    /// Whether the member `symbol` is a method of a class of the script that
    /// a read finds on the prototype alone: no static one, no optional one
    /// of no body, which reads as a field, and none over such a one of a
    /// base, whose field the back end fills with the method.
    pub(super) fn is_prototype_method(&mut self, symbol: crate::prelude::SymbolId) -> bool {
        let ast = self.ast;
        let key = self.checker.sym(symbol).name.clone();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut next = Some(symbol);
        while let Some(member) = next.take() {
            let Some((declaration, class)) = self.class_member_declaration(member) else {
                break;
            };
            if declaration.kind(ast) != SyntaxKind::MethodDeclaration
                || declaration
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::STATIC)
                || is_method_signature(ast, declaration)
            {
                return false;
            }
            let class = self.checker.get_symbol_of_declaration(class);
            if class.is_nil() || !seen.insert(class) {
                break;
            }
            let declared = self.checker.get_declared_type_of_symbol(class);
            next = self
                .checker
                .get_base_types(declared)
                .first()
                .copied()
                .map(|base| self.checker.get_property_of_type(base, &key))
                .filter(|inherited| !inherited.is_nil());
        }
        !seen.is_empty()
    }

    /// Whether `node` is a use of the `this` or `super` of the class whose
    /// bodies [`Self::walk_past_class_members`] walks (of its members, past
    /// arrow functions, as the checker's `getThisContainer` finds it), or
    /// an access or a call through one, down the chain of receivers,
    /// callees and tags (through parentheses and `!`). Each node of a chain
    /// is decided once ([`PastClass`]'s `uses`).
    pub(super) fn is_past_class_use(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let Some(declaration) = self.past_class.as_ref().map(|past| past.declaration) else {
            return false;
        };
        let mut chain = Vec::new();
        let mut at = node;
        let found = loop {
            if let Some(known) = self
                .past_class
                .as_ref()
                .and_then(|past| past.uses.get(&at).copied())
            {
                break known;
            }
            chain.push(at);
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::NonNullExpression => at = at.expression(ast),
                SyntaxKind::TaggedTemplateExpression => at = at.tag(ast),
                SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword => {
                    let container = crate::ast::get_this_container(ast, at, false, false);
                    break container.is_some() && container.parent(ast) == declaration;
                }
                _ => break false,
            }
        };
        if let Some(past) = self.past_class.as_mut() {
            for link in chain {
                past.uses.insert(link, found);
            }
        }
        found
    }

    /// Whether `symbol` is the class whose bodies
    /// [`Self::walk_past_class_members`] walks.
    pub(super) fn is_past_class(&self, symbol: crate::prelude::SymbolId) -> bool {
        self.past_class
            .as_ref()
            .is_some_and(|past| past.symbol == symbol)
    }

    /// The refusal of `node`, a class's name read as a value
    /// (`lower_reference`; of the class whose bodies
    /// [`Self::walk_past_class_members`] walks too, as the fixed program
    /// refuses it): a static member through it refused for what the access
    /// does, or the class itself, row `class-values` (EXT-001, O-64).
    pub(super) fn refuse_class_value(&mut self, node: Node) -> Stop {
        if let Some(stop) = self.refuse_static_member_through_class(node) {
            return stop;
        }
        // A member a namespace merged with the class exports (`C.x` of a
        // `namespace C`): the namespace's, whose refusal is the root, as in
        // the fixed program.
        if self.reads_namespace_export(node) {
            return self.refused_elsewhere();
        }
        // An instance method read as a value off the class's prototype
        // (`C.prototype.n`): the fixed program refuses that read (I-546).
        if let Some(stop) = self.refuse_prototype_method_value(node) {
            return stop;
        }
        // (Through an own module's namespace import, `m.C`, its source.)
        let name = if node.kind(self.ast) == SyntaxKind::Identifier {
            crate::sources::literal_text(node.text(self.ast))
        } else {
            self.source_text(node)
        };
        self.refuse(node, &format!("the class `{name}` read as a value"))
    }

    /// Whether the type `slot` of the place of the value `node`, of no
    /// lowering, holds an `any` that a value beside `node` made of an error
    /// (`f(1) || Map`), and no part refused for itself. Not the `any` of a place
    /// typed whatever flows to it (`const m: any = Map`, `g(Map)` of a parameter
    /// of no written type): an `unknown`, which it is once fixed, takes the
    /// class.
    fn is_slot_of_error(&mut self, node: Node, slot: TypeId) -> Step<bool> {
        Ok(self.has_errors()
            && self.is_untyped_operand(node)
            && super::covering::holds_any(self.checker, slot) == Some(true)
            && super::built_types::holds_refused_shape(self.checker, slot) == Some(false)
            && !self.is_beside_written_any(node)?)
    }

    /// Whether `node` is an operand of an operator, or a part of a literal,
    /// that no context types: its place is of the type of the whole.
    fn is_untyped_operand(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut whole = node;
        // Up the source: bounded by its size.
        loop {
            let around = whole.parent(ast);
            match around.kind(ast) {
                // (An assignment's target types its value.)
                SyntaxKind::BinaryExpression if is_giving(around.operator_token(ast).kind(ast)) => {
                    break;
                }
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::BinaryExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression => whole = around,
                _ => break,
            }
        }
        whole != node
            && self
                .checker
                .get_contextual_type(whole, crate::prelude::ContextFlags::NONE)
                .is_nil()
    }

    /// Whether the value `node` is given to a declaration of no written type,
    /// its place: of a name or a default, whose own type `node`'s is a part of
    /// (`const m = f(1) ? Map : 1`), or of a pattern no error is in, whose own
    /// `any` TypeScript gives it for context (`{ a: f(1) || Map }` of a `const {
    /// a } = …`). No error's `any` there is why the place takes no class. Nor
    /// is it beside an `unknown` (`[Map, u, f(1)]`), which is the place's type
    /// once the error is fixed.
    fn is_given_to_untyped(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut part = node;
        // (The right operand of a `||` or a `??` of no context is of its left
        // one's, and a literal's part of no place of its own.)
        let (mut of_left, mut nested) = (false, false);
        loop {
            let around = part.parent(ast);
            if around.is_nil() {
                return false;
            }
            if super::covering::is_absorbed(ast, self.checker, around) {
                return true;
            }
            match around.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::ConditionalExpression => {}
                SyntaxKind::BinaryExpression => {
                    of_left |= matches!(
                        around.operator_token(ast).kind(ast),
                        SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken
                    );
                }
                SyntaxKind::PropertyAssignment
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression => nested = true,
                SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::BindingElement => {
                    let name = around.name(ast);
                    if around.kind(ast) != SyntaxKind::BindingElement && !around.type_(ast).is_nil()
                    {
                        return false;
                    }
                    if !super::patterns::is_pattern(ast, name) {
                        return !of_left && !nested;
                    }
                    return self.span(name).is_ok_and(|span| {
                        !self.covering().is_within(span) && !self.covering().is_tainted_within(span)
                    });
                }
                _ => return false,
            }
            part = around;
        }
    }

    /// Whether `node` (in parentheses or under `!` too) is the receiver of
    /// a property's or an element's access.
    fn is_access_receiver(&self, node: Node) -> bool {
        self.access_of_receiver(node).is_some()
    }

    /// The property's or element's access that `node` (in parentheses or
    /// under `!` too) is the receiver of.
    pub(super) fn access_of_receiver(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut receiver = node;
        while matches!(
            receiver.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            receiver = receiver.parent(ast);
        }
        let access = receiver.parent(ast);
        (matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && access.expression(ast) == receiver)
            .then_some(access)
    }

    /// The class `node` names read as a value (`lower_reference`): of the
    /// global scope (`Map`, `Set`, `Error`: a class the prelude declares
    /// with no value of its name beside it), the contract's `ClassValue`
    /// (SUB-2590, INT-071, D-730), JavaScript's constructor function: one
    /// value a class, a function to `typeof`, which throws a `TypeError`
    /// called without `new`. Its type is `unknown`: the contract has no
    /// type of a class's constructor (`typeof Map`, row
    /// `construct-signatures`, O-64), so a place that holds the value at
    /// that type (`const m = Map`, a parameter of `typeof Map`) is refused
    /// for its type, and a place of `unknown` takes it. A class of the
    /// script read so is row `class-values`' alone
    /// ([`Self::refuse_class_value`], which refuses what the access does
    /// first: a static member through the class, a namespace's export, a
    /// prototype's method). (A package's class read as a value is its
    /// import's reference, refused there.)
    /// (One an error alone leaves with no lowering, `f || Map` of an `f(x)` of
    /// an implicit `any`, is such a place once it is fixed.)
    pub(super) fn lower_class_value(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        // The receiver of a static the class inherits from a built-in's
        // constructor (`Day.from`): that constructor (`host_statics`).
        if let Some(receiver) = self.host_static_receiver(node) {
            return self.lower_host_constructor(node, receiver);
        }
        let symbol = self.symbol_at(node);
        let entry = if symbol.is_nil() {
            None
        } else {
            match self.type_declaration(symbol) {
                super::declared::TypeDeclaration::Declared(entry, _)
                    if submilli_front_end::mangle::is_prelude_symbol(&entry.mangled_name)
                        && matches!(entry.kind, TypeKind::Class { .. }) =>
                {
                    Some(entry)
                }
                _ => None,
            }
        };
        let Some(entry) = entry else {
            return Err(self.refuse_class_value(node));
        };
        // The receiver of a member's access (`Map.prototype`, `Map.name`):
        // what the access does is refused for itself, as a script's
        // class's is.
        if self.is_access_receiver(node) {
            return Err(self.refuse_class_value(node));
        }
        // The place the value flows to holds it at a type of no member
        // (`unknown`, `object`, `{}`): a place whose type names a member
        // of the constructor (`{ prototype: unknown }`, an interface of
        // a static's name) reads it off the value at that type, which
        // the `unknown` of the tree's `ClassValue` does not have
        // (the constructor's type, row `construct-signatures`, O-64). A
        // place whose own type does not lower (`typeof Map`, the type of
        // `const m = Map`) is refused for that type where it is written.
        // The left operand of `&&` flows nowhere: a class is truthy, so
        // the whole is the right operand's value.
        if !self.is_left_of_and(node)
            && let Some(slot) = crate::generic_conversions::slot_type(self.checker, self.ast, node)
            && !self.holds_any_object(slot)
            && (matches!(self.lower_type(slot), Ok(Some(_)))
                || self.is_slot_of_error(node, slot)? && !self.is_given_to_untyped(node))
        {
            // A place the checker rejected the value at is its error's
            // alone (INT-026).
            match self.is_place_rejected(node) {
                Ok(true) => return Err(Stop::Covered),
                Ok(false) => {}
                Err(failure) => return Err(Stop::Failed(failure)),
            }
            let construct = format!(
                "the class `{}` read as a value at the type `{}`",
                entry.name,
                self.type_text(slot)
            );
            return Err(self.refuse(node, &construct));
        }
        self.note_global_chain(entry);
        self.externals
            .class_values
            .insert(entry.mangled_name.clone());
        Ok((
            TypedExprKind::ClassValue {
                class: entry.mangled_name.clone(),
            },
            Type::Unknown,
        ))
    }

    /// Whether `node`, in parentheses or not, is the left operand of an
    /// `&&`.
    fn is_left_of_and(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut child = node;
        let mut parent = node.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            child = parent;
            parent = parent.parent(ast);
        }
        parent.kind(ast) == SyntaxKind::BinaryExpression
            && parent.left(ast) == child
            && parent.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandToken
    }

    /// Whether the checker reported an error at the target of the place
    /// the value of `node` flows to (the pin's TS2322 of a value its place
    /// does not take): the name of the declaration, of the property or of
    /// the pattern's element it initializes, the parameter it is the
    /// default of, the `return` statement it is the value of, or the
    /// target of the assignment, `node` the whole value or a part of it
    /// (an operand of `||` or `??`). At an argument, an element, an
    /// arrow's body or a branch of a conditional the error is at the
    /// value itself, which [`Lowerer::refuse`] reads.
    fn is_place_rejected(
        &self,
        node: Node,
    ) -> Result<bool, submilli_front_end::compiler_error::CompilerFailure> {
        if !self.has_errors() {
            return Ok(false);
        }
        let ast = self.ast;
        let mut child = node;
        let mut parent = node.parent(ast);
        while crate::generic_conversions::is_value_wrapper(ast, parent)
            || crate::generic_conversions::is_part_of(ast, parent, child)
        {
            child = parent;
            parent = parent.parent(ast);
        }
        let target = match parent.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::BindingElement
                if parent.initializer(ast) == child =>
            {
                parent.name(ast)
            }
            // (The pin's error of a parameter's default is at the
            // parameter, `getErrorSpanForNode`.)
            SyntaxKind::Parameter if parent.initializer(ast) == child => parent,
            // (Of a `return`'s value, at the statement's first token:
            // `checkReturnExpression`, `getErrorSpanForNode`.)
            SyntaxKind::ReturnStatement => return self.is_reported_at_construct(parent),
            SyntaxKind::BinaryExpression
                if parent.right(ast) == child
                    && is_giving(parent.operator_token(ast).kind(ast)) =>
            {
                parent.left(ast)
            }
            _ => return Ok(false),
        };
        self.is_error_at(target)
    }

    /// Whether a place of the type `slot` holds any object with no member
    /// of its own read off it: `unknown`, the non-primitive type, an
    /// object type of no member (TypeScript's `isEmptyObjectType`: `{}`,
    /// an interface of none, an intersection of such) that names no
    /// class, or a union of such types with primitive ones. A place of
    /// primitive types alone holds no object (the pin's TS2322), and a
    /// class's instance type, of members or none, holds its instances
    /// alone (row `nominal-classes`, O-30).
    fn holds_any_object(&mut self, slot: TypeId) -> bool {
        let members: Vec<TypeId> = if self.checker.ty(slot).flags.intersects(TypeFlags::UNION) {
            self.checker.ty(slot).types_list().iter().copied().collect()
        } else {
            vec![slot]
        };
        let mut holds = false;
        for member in members {
            let flags = self.checker.ty(member).flags;
            if flags.intersects(TypeFlags::UNKNOWN | TypeFlags::NON_PRIMITIVE) {
                holds = true;
            } else if flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION) {
                if !self.checker.is_empty_object_type(member) || self.names_a_class(member) {
                    return false;
                }
                holds = true;
            } else if !flags.intersects(
                TypeFlags::STRING_LIKE
                    | TypeFlags::NUMBER_LIKE
                    | TypeFlags::BIG_INT_LIKE
                    | TypeFlags::BOOLEAN_LIKE
                    | TypeFlags::ES_SYMBOL_LIKE
                    | TypeFlags::VOID
                    | TypeFlags::UNDEFINED
                    | TypeFlags::NULL,
            ) {
                return false;
            }
        }
        holds
    }

    /// Whether the object type `ty` is a class's instance type, an
    /// interface that extends one (through any number of interfaces), or
    /// an intersection with one. Each type is asked once: the walk ends
    /// with the declarations' bases.
    fn names_a_class(&mut self, ty: TypeId) -> bool {
        let mut pending = vec![ty];
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            let (flags, object_flags, symbol) = {
                let ty = self.checker.ty(ty);
                (ty.flags, ty.object_flags, ty.symbol)
            };
            if flags.intersects(TypeFlags::INTERSECTION) {
                pending.extend(self.checker.ty(ty).types_list().iter().copied());
                continue;
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                continue;
            }
            if self.checker.is_class_symbol(symbol) {
                return true;
            }
            // An instantiation's bases are its declaration's.
            let declared = if object_flags.intersects(crate::prelude::ObjectFlags::REFERENCE) {
                self.checker.ty(ty).target()
            } else {
                ty
            };
            pending.extend(self.checker.get_base_types(declared));
        }
        false
    }

    /// Refuses the class `script_type`, of no `abstract` modifier, whose
    /// stopped base leaves an abstract member unimplemented, as
    /// `inheritance`'s `refuse_unimplemented_abstract` refuses it once the
    /// base is built: a property of the class's type the checker resolves
    /// to an abstract declaration of another class, the first of the
    /// nearest class that declares one (up the checker's bases, each class
    /// once), in its source's order.
    fn refuse_inherited_abstract(&mut self, script_type: &ScriptType) -> Step<()> {
        let ast = self.ast;
        let declaration = script_type.declaration;
        if declaration
            .modifier_flags(ast)
            .intersects(ModifierFlags::ABSTRACT)
        {
            return Ok(());
        }
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        let unimplemented: rustc_hash::FxHashSet<Node> = self
            .checker
            .get_properties_of_type(declared)
            .iter()
            .filter_map(|property| self.checker.sym(*property).declarations.first().copied())
            .filter(|member| {
                member.parent(ast) != declaration
                    && member
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::ABSTRACT)
            })
            .collect();
        if unimplemented.is_empty() {
            return Ok(());
        }
        let mut seen = rustc_hash::FxHashSet::default();
        let mut class = declared;
        while let Some(base) = self.checker.get_base_types(class).first().copied() {
            let symbol = self.checker.ty(base).symbol;
            if symbol.is_nil() || !seen.insert(symbol) {
                break;
            }
            let owner = self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .copied()
                .find(|owner| owner.kind(ast) == SyntaxKind::ClassDeclaration);
            if let Some(owner) = owner
                && let Some(member) = owner
                    .members(ast)
                    .iter()
                    .find(|member| unimplemented.contains(member))
                && let Some(name) = self.class_member_name(member)
            {
                let class_name = script_type.name().to_string();
                // (A default export's class of no name is `default`.)
                let base_name = present(owner.name(ast)).map_or_else(
                    || "default".to_string(),
                    |name| crate::sources::literal_text(name.text(ast)),
                );
                let construct = format!(
                    "the class `{class_name}`, which implements no `{name}` of the abstract class `{base_name}`"
                );
                let at = present(declaration.name(ast)).unwrap_or(declaration);
                return Err(self.refuse(at, &construct));
            }
            class = self.checker.get_declared_type_of_symbol(symbol);
        }
        Ok(())
    }

    /// Whether `node` is the receiver of a member read (`C.x`) of a member
    /// a namespace declares (one merged with the class `node` names).
    fn reads_namespace_export(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let access = node.parent(ast);
        if access.kind(ast) != SyntaxKind::PropertyAccessExpression
            || access.expression(ast) != node
        {
            return false;
        }
        let member = self.symbol_at(access.name(ast));
        if member.is_nil() {
            return false;
        }
        self.checker
            .sym(member)
            .declarations
            .iter()
            .any(|declaration| {
                let mut holder = declaration.parent(ast);
                // (A `var`'s declaration is in its list and its statement.)
                while matches!(
                    holder.kind(ast),
                    SyntaxKind::VariableDeclarationList | SyntaxKind::VariableStatement
                ) {
                    holder = holder.parent(ast);
                }
                holder.kind(ast) == SyntaxKind::ModuleBlock
            })
    }

    /// The refusal of the read of an instance method as a value off the
    /// prototype of the class `node` names (`C.prototype.n`, in parentheses
    /// too), as the fixed program refuses it ([`Self::refuse_past_method_value`]).
    fn refuse_prototype_method_value(&mut self, node: Node) -> Option<Stop> {
        let ast = self.ast;
        let mut at = node;
        while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            at = at.parent(ast);
        }
        let prototype = at.parent(ast);
        if prototype.kind(ast) != SyntaxKind::PropertyAccessExpression
            || prototype.expression(ast) != at
            || crate::sources::literal_text(prototype.name(ast).text(ast)) != "prototype"
        {
            return None;
        }
        let mut at = prototype;
        while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            at = at.parent(ast);
        }
        let access = at.parent(ast);
        if !matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) || access.expression(ast) != at
        {
            return None;
        }
        self.refuse_past_method_value(access)
    }

    /// The stop of `node`, an `instanceof` of the refused class `symbol`:
    /// where it is the class whose bodies [`Self::walk_past_class_members`]
    /// walks, or one refused for a covered or rooted stop alone (I-542), a
    /// rooted use (the fixed program lowers it); else its declaration's.
    pub(super) fn refused_class_stop(
        &mut self,
        node: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Stop {
        if self.is_past_class(symbol) || self.rooted_search.is_rooted_type_declaration(symbol) {
            return self.refuse_rooted(node);
        }
        self.refused_elsewhere()
    }

    /// The stop of `node`, a use of the member `member` of a refused class
    /// through the receiver `left`: where it is the class whose bodies
    /// [`Self::walk_past_class_members`] walks, or one refused for a
    /// covered or rooted stop alone (I-542), its stop's (a rooted use,
    /// which the fixed program lowers, its receiver first); else its
    /// refusal's, which is the root.
    pub(super) fn refused_member_stop(
        &mut self,
        node: Node,
        left: Node,
        member: crate::prelude::SymbolId,
    ) -> Stop {
        let past = self.past_class.as_ref().map(|past| past.declaration);
        if let Some((declaration, holder)) = self.class_member_declaration(member)
            && (Some(holder) == past
                || self
                    .rooted_search
                    .is_rooted_type_declaration(self.checker.get_symbol_of_declaration(holder)))
        {
            let is_static = declaration
                .modifier_flags(self.ast)
                .intersects(ModifierFlags::STATIC);
            return self.past_receiver_stop(node, left, is_static);
        }
        self.refused_elsewhere()
    }

    /// The stop of `node`, an access of a member (a static one where
    /// `is_static`) through the receiver `left` and the class whose bodies
    /// [`Self::walk_past_class_members`] walks: what the fixed program
    /// gives its receiver first, else a rooted use (the fixed program
    /// lowers it). A static's receiver other than the class's name or its
    /// `this` (through parentheses and `!`, `static_receiver_class`) is
    /// the class read as a value (`(C as typeof C).t`, row
    /// `class-values`); an instance member's other than its `this` is
    /// lowered, its refusal of its own reported.
    fn past_receiver_stop(&mut self, node: Node, left: Node, is_static: bool) -> Stop {
        let ast = self.ast;
        let named = skip_parentheses_and_assertions(ast, left);
        // (A class's name: the class or a subclass the member is read
        // through, as `named_class_extending` takes it.)
        let by_name = if named.kind(ast) == SyntaxKind::Identifier {
            self.expression_facts(named)
                .and_then(|facts| facts.symbol)
                .is_some_and(|symbol| {
                    self.checker
                        .sym(symbol)
                        .flags
                        .intersects(crate::prelude::SymbolFlags::CLASS)
                })
        } else {
            // (Its `this`, `static_this_class`.)
            self.is_past_class_use(named)
        };
        if is_static && !by_name {
            let text = self.source_text(left);
            return self.refuse(left, &format!("the class `{text}` read as a value"));
        }
        // (A field's read of a type refused for itself, `(new
        // B<symbol>()).b`: the fixed program lowers the read's type before
        // its receiver, I-549.)
        if !is_static && let Some(stop) = self.refuse_own_type_of_field(node) {
            return stop;
        }
        // (An instance method read as a value through a cast of the class's
        // `this`, `(this as C).n`: the fixed program's refusal, I-546.
        // Not off an instance of a class refused for a part of its own, which
        // extends the one walked.)
        if !is_static
            && !self.is_read_off_refused_class(node)
            && let Some(stop) = self.refuse_past_method_value(node)
        {
            return stop;
        }
        // (A receiver of the class's type that lowers is a defence: each
        // value of it comes of a use of the class, which is refused.)
        if !is_static
            && !by_name
            && let Err(stop) = self.lower_expression(left)
        {
            return stop;
        }
        self.refuse_rooted(node)
    }

    /// The refusal of `node`, a read of a field of a class refused for a
    /// covered or rooted stop alone, where its type is refused for itself
    /// (not through the class, nor a refused alias).
    fn refuse_own_type_of_field(&mut self, node: Node) -> Option<Stop> {
        let facts = self.expression_facts(node)?;
        let (ty, symbol) = (facts.ty, facts.symbol?);
        let field = self
            .checker
            .sym(symbol)
            .flags
            .intersects(crate::prelude::SymbolFlags::PROPERTY);
        if !field || !matches!(self.lower_type(ty), Ok(None)) {
            return None;
        }
        // (Or through a declaration refused through the alias, applied to a
        // part refused for itself, `H<symbol>`, I-539.)
        let outside = self.outside(ty);
        let own = match outside {
            super::types::Outside::Unexpressed(_) => !self.is_rooted_type(ty, outside, node),
            super::types::Outside::ScriptDeclaration => {
                self.own_application(node) != super::alias_roots::Application::Elsewhere
            }
            _ => false,
        };
        own.then(|| self.refuse_type_outside(node, ty, outside))
    }

    /// The stop of `node`, a use of a member through the receiver `left`,
    /// which may hold an instance of a refused class
    /// (`may_hold_refused_class`): where its type names the class whose
    /// bodies [`Self::walk_past_class_members`] walks, or only declarations
    /// refused for a covered or rooted stop alone (I-542), its stop's (a
    /// rooted use); else the refusal's, which is the root.
    fn refused_receiver_stop(&mut self, node: Node, left: Node, is_static: bool) -> Stop {
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        if let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty)
            && ((self.past_class.is_some() && self.names_past_class(ty))
                || self.names_only_rooted_declarations(ty))
        {
            return self.past_receiver_stop(node, left, is_static);
        }
        self.refused_elsewhere()
    }

    /// Whether the type `t` names the class whose bodies
    /// [`Self::walk_past_class_members`] walks: its instance's type, its
    /// `this` type or its constructor's (`typeof C`), as a part of a union
    /// or an intersection, the operand of `keyof` or of an indexed access,
    /// a type argument, or an anonymous object type's member, at most
    /// [`MAX_PAST_CLASS_TYPE_PARTS`] parts taken in (past them, no: the
    /// refusal is its declaration's, as at the base).
    pub(super) fn names_past_class(&mut self, t: crate::prelude::TypeId) -> bool {
        use crate::prelude::{ObjectFlags, TypeFlags};
        let Some(class) = self.past_class.as_ref().map(|past| past.symbol) else {
            return false;
        };
        let mut seen = rustc_hash::FxHashSet::default();
        let mut pending = vec![t];
        // (Each part counted as it is taken in, so that a wide union or
        // object asks no more than the bound.)
        let mut taken = 1usize;
        while let Some(t) = pending.pop() {
            if !seen.insert(t) {
                continue;
            }
            if self.checker.ty(t).symbol == class {
                return true;
            }
            let flags = self.checker.ty(t).flags;
            let object_flags = self.checker.ty(t).object_flags;
            let parts: Vec<crate::prelude::TypeId> = if let Some(data) =
                self.checker.ty(t).data.as_union_or_intersection_type()
            {
                data.types.to_vec()
            } else if let crate::prelude::TypeData::Index(index) = &self.checker.ty(t).data {
                vec![index.target]
            } else if let crate::prelude::TypeData::IndexedAccess(access) = &self.checker.ty(t).data
            {
                vec![access.object_type, access.index_type]
            } else if object_flags.intersects(ObjectFlags::REFERENCE) {
                self.checker.get_type_arguments(t).to_vec()
            } else if flags.intersects(TypeFlags::OBJECT)
                && object_flags.intersects(ObjectFlags::ANONYMOUS)
            {
                let properties = self.checker.get_properties_of_type(t);
                let room = MAX_PAST_CLASS_TYPE_PARTS.saturating_sub(taken);
                let mut types = Vec::new();
                for property in properties.iter().take(room.saturating_add(1)) {
                    types.push(self.checker.get_type_of_symbol(*property));
                }
                types
            } else {
                Vec::new()
            };
            taken = taken.saturating_add(parts.len());
            if taken > MAX_PAST_CLASS_TYPE_PARTS {
                return false;
            }
            pending.extend(parts);
        }
        false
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
                if self
                    .classes_past_stop
                    .contains_key(&script_type.declaration)
                {
                    self.walk_past_class_members(script_type.declaration, false)?;
                }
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
            narrowing_checks,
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
                running: None,
            });
            if !is_static {
                self.note_unreached_this(member);
            }
            let mut lower = |lowerer: &mut Self| {
                lowerer.lower_class_member(
                    script_type,
                    member,
                    (entry_fields, method_visibility, static_visibility),
                    &mut lowered,
                )
            };
            let built = if is_static {
                self.lower_at_constraints((declaration, member), lower)
            } else {
                lower(self)
            };
            self.class_context = around;
            built?;
        }
        // A getter alone over a base's pair, the class's own or the one it
        // inherits: JavaScript's property has the getter alone, whose
        // write throws a `TypeError` (in the strict code a class is) that
        // names the instance's class; the base's setter is not reached.
        // The class has a setter that throws so.
        for (property, ty) in self.getter_only_properties(entry) {
            let span = self.span(declaration.name(ast))?;
            let name = submilli_front_end::Ident {
                name: property,
                span,
            };
            let message = format!(
                "Cannot set property {} of #<{}> which has only a getter",
                name.name,
                script_type.name()
            );
            let body = self.in_member(declaration, |lowerer| {
                lowerer.throw_type_error(declaration, message)
            })?;
            self.collect_shapes(&ty);
            lowered
                .accessors
                .push(submilli_front_end::typed_ast::TypedClassAccessor::Setter {
                    abstract_member: false,
                    private_name: false,
                    param: submilli_front_end::typed_ast::TypedParam {
                        name: submilli_front_end::Ident {
                            name: "value".to_string(),
                            span,
                        },
                        optional: false,
                        ty,
                        boxed: false,
                        rest: false,
                        default: None,
                    },
                    name,
                    visibility: Visibility::Public,
                    body,
                });
        }
        let LoweredMembers {
            properties,
            mut fields,
            constructor,
            methods,
            accessors,
        } = lowered;
        // Its copies of the statics of its own class and of the classes it
        // extends that read `this` (`static_copies`).
        self.lower_static_copies(script_type, entry)?;
        // The parameter properties are defined first, as JavaScript defines
        // them (TypeScript writes their declarations before the class's
        // own fields).
        let mut all: Vec<TypedClassField> = properties;
        all.append(&mut fields);
        // A field that narrows an inherited one is checked where it is
        // read (O-163, `field_checks`), as its entry records.
        for field in &mut all {
            let check = narrowing_checks.get(&field.name.name).cloned();
            // The test's type is the field's read type, an optional
            // field's with `undefined` (`number | undefined` of `x?:
            // number`), which no declaration or expression of the tree
            // need hold: its shapes are the tree's all the same (I-606).
            if let Some(check) = &check {
                if let FieldNarrowingTest::Shape(tested) = &check.test {
                    self.collect_shapes(tested);
                }
                if let Some(target) = &check.minimal_test_target {
                    self.collect_shapes(target);
                }
            }
            field.narrowing_check = check.map(Box::new);
        }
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
            generics: match &entry.kind {
                TypeKind::Class { generics, .. } => generics.clone(),
                _ => GenericParameters::default(),
            },
            fields: all,
            // (By its name, as the back end names its function: a static
            // accessor's halves and what the lowering makes beside a
            // static are no static methods, and a held one is a field.)
            static_methods: static_visibility.clone(),
            static_fields: static_fields.clone(),
            constructor,
            inherited_ctor_params,
            methods,
            accessors,
            extends: extends.clone(),
            implements: implements.clone(),
            mangled_name: entry.mangled_name.clone(),
            doc: self.doc_of(declaration)?,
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
            // A static auto-accessor's halves: functions of the tree, as a
            // static accessor's (its storage is a static field,
            // `lower_static_fields`).
            SyntaxKind::PropertyDeclaration
                if is_static && super::auto_accessors::is_auto_accessor(ast, member) =>
            {
                let name = self.member_ident(member)?;
                let Some((_, accessor)) = script_type.static_accessor(&name.name) else {
                    return Err(Stop::Failed(internal(
                        "a class's static auto-accessor is not noted",
                    )));
                };
                for is_getter in [true, false] {
                    let mangled = accessor.function(is_getter).clone();
                    let function =
                        self.auto_accessor_function(script_type, member, is_getter, mangled)?;
                    self.add_function(function);
                }
            }
            SyntaxKind::PropertyDeclaration if is_static => {}
            // An auto-accessor: its storage, a private field where the
            // declaration is among the fields, initialized by its
            // initializer, and its halves (`auto_accessors`).
            SyntaxKind::PropertyDeclaration
                if super::auto_accessors::is_auto_accessor(ast, member) =>
            {
                let name = self.member_ident(member)?;
                let Some(property) = entry_fields.get(&name.name) else {
                    return Err(Stop::Failed(internal(
                        "a class's auto-accessor is not in its entry",
                    )));
                };
                let storage = match self.auto_accessor_storage(member) {
                    Some(storage) if entry_fields.contains_key(&storage) => Some(storage),
                    // An abstract one has none.
                    _ if member
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::ABSTRACT) =>
                    {
                        None
                    }
                    _ => {
                        return Err(Stop::Failed(internal(
                            "an auto-accessor's storage is not in its entry",
                        )));
                    }
                };
                if let Some(storage) = &storage
                    && let Some(sig) = entry_fields.get(storage)
                {
                    let initializer = self.field_initializer(member, sig)?;
                    self.collect_shapes(&sig.ty);
                    lowered.fields.push(TypedClassField {
                        private_name: true,
                        name: submilli_front_end::Ident {
                            name: storage.clone(),
                            span: name.span,
                        },
                        ty: sig.ty.clone(),
                        visibility: sig.visibility,
                        readonly: false,
                        optional: sig.optional,
                        initializer,
                        auto_assigned: false,
                        method_signature: false,
                        over_prototype: sig.over_prototype,
                        abstract_property: false,
                        narrowing_check: None,
                        doc: None,
                    });
                }
                let ty = property.ty.clone();
                let Some(instance) = self
                    .class_context
                    .as_ref()
                    .map(|context| context.instance.clone())
                else {
                    return Err(Stop::Failed(internal(
                        "an auto-accessor of a class lowered with no class context",
                    )));
                };
                let halves = self.auto_accessor_halves(
                    member,
                    (&script_type.entry().mangled_name, &instance),
                    (&name, &ty, storage.as_deref()),
                )?;
                lowered.accessors.extend(halves);
            }
            SyntaxKind::PropertyDeclaration => {
                let name = self.member_ident(member)?;
                let Some(sig) = entry_fields.get(&name.name) else {
                    return Err(Stop::Failed(internal(
                        "a class's field is not in its entry",
                    )));
                };
                let initializer = self.field_initializer(member, sig)?;
                self.collect_shapes(&sig.ty);
                lowered.fields.push(TypedClassField {
                    private_name: sig.private_name,
                    name,
                    ty: sig.ty.clone(),
                    visibility: sig.visibility,
                    readonly: sig.readonly,
                    optional: sig.optional,
                    initializer,
                    auto_assigned: false,
                    method_signature: false,
                    over_prototype: sig.over_prototype,
                    abstract_property: sig.abstract_property,
                    narrowing_check: None,
                    doc: self.doc_of(member)?,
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
                        private_name: false,
                        name: param.name.clone(),
                        ty: sig.ty.clone(),
                        visibility: sig.visibility,
                        readonly: sig.readonly,
                        optional: false,
                        initializer: None,
                        auto_assigned: true,
                        method_signature: false,
                        over_prototype: sig.over_prototype,
                        abstract_property: sig.abstract_property,
                        narrowing_check: None,
                        doc: None,
                    });
                }
                lowered.constructor = Some(TypedClassConstructor {
                    doc: self.doc_of(member)?.map(Box::new),
                    span: self.span(member)?,
                    params,
                    body,
                });
            }
            // A bodyless optional static method is a static field
            // (`lower_static_fields`).
            SyntaxKind::MethodDeclaration if is_static && is_method_signature(ast, member) => {}
            // A bodyless optional method: a field no initializer sets.
            SyntaxKind::MethodDeclaration if is_method_signature(ast, member) => {
                let name = self.member_ident(member)?;
                let Some(sig) = entry_fields.get(&name.name).filter(|sig| sig.method) else {
                    return Err(Stop::Failed(internal(
                        "a class's bodyless optional method is not in its entry",
                    )));
                };
                self.collect_shapes(&sig.ty);
                lowered.fields.push(TypedClassField {
                    private_name: false,
                    name,
                    ty: sig.ty.clone(),
                    visibility: sig.visibility,
                    readonly: false,
                    optional: true,
                    initializer: None,
                    auto_assigned: false,
                    method_signature: true,
                    over_prototype: sig.over_prototype,
                    abstract_property: sig.abstract_property,
                    narrowing_check: None,
                    doc: self.doc_of(member)?,
                });
            }
            SyntaxKind::MethodDeclaration if is_static => {
                let name = self.member_ident(member)?;
                // (One a write names is held in a static field,
                // `lower_static_fields`, its function apart.)
                let held = self.is_written_static_method(member);
                let visibility = static_visibility.get(&name.name).copied();
                if visibility.is_none() && !held {
                    return Err(Stop::Failed(internal(
                        "a class's static is not in its entry",
                    )));
                }
                let mangled = self.static_method_function(script_type.entry(), &name.name);
                let function = TypedFunction {
                    doc: self.doc_of(member)?,
                    ..self.lower_static_function(script_type, member, mangled)?
                };
                self.add_function(function);
            }
            SyntaxKind::MethodDeclaration => {
                let name = self.member_ident(member)?;
                let ((params, return_type, body), generics) =
                    self.with_method_type_parameters(member, |lowerer| {
                        let lowered = lowerer.lower_member_body(member)?;
                        Ok::<_, Stop>((lowered, lowerer.type_parameters_of(member)?))
                    })?;
                let Some(visibility) = method_visibility.get(&name.name).copied() else {
                    return Err(Stop::Failed(internal(
                        "a class's method is not in its entry",
                    )));
                };
                lowered.methods.push(TypedClassMethod {
                    abstract_member: is_abstract_member_declaration(ast, member),
                    private_name: is_private_name_member(ast, member),
                    name,
                    generics,
                    params,
                    return_type,
                    body,
                    visibility,
                    doc: self.doc_of(member)?,
                });
            }
            // A static accessor's half: a function of the tree (the back end
            // guards a call of one before the class is declared, as
            // JavaScript's class binding throws there).
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor if is_static => {
                let name = self.member_ident(member)?;
                let is_getter = member.kind(ast) == SyntaxKind::GetAccessor;
                let Some((_, accessor)) = script_type.static_accessor(&name.name) else {
                    return Err(Stop::Failed(internal(
                        "a class's static accessor is not noted",
                    )));
                };
                let mangled = accessor.function(is_getter).clone();
                let function = self.lower_static_function(script_type, member, mangled)?;
                self.add_function(function);
            }
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                let name = self.member_ident(member)?;
                let private_name = is_private_name_member(ast, member);
                let visibility = member_visibility(ast, member);
                let (mut params, return_type, body) = self.lower_member_body(member)?;
                let abstract_member = is_abstract_member_declaration(ast, member);
                let accessor = if member.kind(ast) == SyntaxKind::GetAccessor {
                    TypedClassAccessor::Getter {
                        abstract_member,
                        private_name,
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
                        abstract_member,
                        private_name,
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

    /// The initializer of the field `member` (of the signature `sig`) in
    /// the tree: its own, lowered in the member; else `undefined` where it
    /// is optional (JavaScript's field definition, TypeScript's emit at
    /// ESNext: `in` and the keys see it), but an abstract one, which
    /// defines nothing (CD-023); else none.
    fn field_initializer(
        &mut self,
        member: Node,
        sig: &FieldSig,
    ) -> Step<Option<submilli_front_end::ExprId>> {
        let ast = self.ast;
        match present(member.initializer(ast)) {
            Some(initializer) => {
                self.enter(member)?;
                let value = self.in_member(member, |lowerer| {
                    lowerer.lower_member_initializer(initializer)
                });
                self.leave();
                Ok(Some(value?))
            }
            None if sig.optional && !sig.abstract_property => {
                let span = self.span(member.name(ast))?;
                self.enter(member)?;
                let value = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined);
                self.leave();
                Ok(Some(value?))
            }
            None => Ok(None),
        }
    }

    /// The properties the class `entry` declares as an accessor of a getter
    /// alone where the nearest class above it along its chain that declares
    /// the property declares a setter of it, each with that setter's
    /// parameter's type, in the order of their names: JavaScript's write of
    /// such a property throws (the class's setter,
    /// [`Self::lower_class_declaration`]), naming the class that declares
    /// the getter, the one a subclass inherits.
    fn getter_only_properties(&mut self, entry: &TypeSymbol) -> Vec<(String, Type)> {
        let TypeKind::Class {
            accessors, extends, ..
        } = &entry.kind
        else {
            return Vec::new();
        };
        let mut halves: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
        // (An abstract half defines nothing, CD-030: the base's pair is
        // the prototype's still.)
        for accessor in accessors.iter().filter(|half| !half.abstract_member()) {
            let half = halves.entry(accessor.name()).or_default();
            match accessor {
                AccessorSig::Getter { .. } => half.0 = true,
                AccessorSig::Setter { .. } => half.1 = true,
            }
        }
        let parent = extends.as_ref().map(|extends| extends.parent.clone());
        let mut properties = Vec::new();
        for (name, halves) in halves {
            if halves != (true, false) {
                continue;
            }
            if let Some(ty) = self.nearest_setter(parent.clone(), name) {
                properties.push((name.to_string(), ty));
            }
        }
        properties
    }

    /// The type of the setter's parameter of the property `name` of the
    /// nearest class from `next` up its chain that declares the name, where
    /// it declares it as an accessor with a setter; `None` otherwise.
    fn nearest_setter(&mut self, mut next: Option<MangledName>, name: &str) -> Option<Type> {
        let mut seen = std::collections::BTreeSet::new();
        while let Some(mangled) = next.take() {
            if !seen.insert(mangled.clone()) {
                return None;
            }
            let (class, _) = self.library.type_by_mangled(&mangled)?;
            let TypeKind::Class {
                fields,
                methods,
                accessors,
                extends,
                ..
            } = &class.kind
            else {
                return None;
            };
            // (A getter alone above has its own setter that throws, or
            // inherits the pair's: the nearest setter is further up.)
            let mut getter = false;
            for accessor in accessors.iter().filter(|accessor| accessor.name() == name) {
                match accessor {
                    AccessorSig::Setter { param, .. } => return Some(param.ty.clone()),
                    AccessorSig::Getter { .. } => getter = true,
                }
            }
            // (An accessor's property is a field of the entry too.)
            if !getter && (fields.contains_key(name) || methods.contains_key(name)) {
                return None;
            }
            next = extends.as_ref().map(|extends| extends.parent.clone());
        }
        None
    }

    /// The name of the member `member` as an `Ident`, at its name.
    pub(super) fn member_ident(&mut self, member: Node) -> Step<submilli_front_end::Ident> {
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
    pub(super) fn in_member<T>(
        &mut self,
        member: Node,
        lower: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Step<T> {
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
    /// instance: the contract's constructor gives its instance (CD-029,
    /// rejected for now, D-450: owner EXT-001), noted with the operator's
    /// repair, a static factory method.
    pub(super) fn refuse_constructor_return(&mut self, node: Node) -> Stop {
        let ast = self.ast;
        // The class of the walk's context, or, in the search of a class left
        // out (no context), the class the constructor is of.
        let declaration = self.class_context.as_ref().map_or_else(
            || {
                let mut at = node;
                while !at.is_nil()
                    && !matches!(
                        at.kind(ast),
                        SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
                    )
                {
                    at = at.parent(ast);
                }
                at
            },
            |context| context.declaration,
        );
        let class = (!declaration.is_nil())
            .then(|| declaration.name(ast))
            .filter(|name| name.is_some())
            .map(|name| crate::sources::literal_text(name.text(ast)))
            .unwrap_or_default();
        let construct = format!("a `return` of a value in the constructor of the class `{class}`");
        let factory = if class.is_empty() {
            "C"
        } else {
            class.as_str()
        };
        let note = format!(
            "Submilli does not take a constructor's `return` of a value, which JavaScript's `new` gives in the place of the instance (the operator's decision on CD-029, owner EXT-001): return nothing from the constructor, and give the value from a static factory method (`static create(): {factory} {{ … }}`)"
        );
        self.refuse_with_note(node, &construct, note)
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
                    match lowerer.lower_annotated_type_at(
                        ret,
                        member,
                        super::script::return_site(ast, member),
                    ) {
                        Ok(ret) => ret,
                        // The entry's build took the type, which is an
                        // error's now: of a result that leads to itself
                        // (TS7023), the checker's answer after the error is
                        // another than the one inside it (I-2310). The class
                        // keeps its place in a tree with errors.
                        Err(Stop::Refused | Stop::Covered) if lowerer.has_errors() => Type::Error,
                        Err(stop) => return Err(stop),
                    }
                }
            };
            lowerer.collect_shapes(&return_type);
            let body = member.body(ast);
            // An abstract method or accessor, which JavaScript's class
            // does not have: the contract's `abstract_member` defines
            // nothing on the prototype and ignores the body, an empty
            // block of its own (CD-030, SUB-2507). Any other member of
            // no body is one the tree does not flag: an accessor that is
            // not abstract (the pin's TS1005), static or not. Its call
            // throws, as before
            // CD-030 (D-423; an empty block would end a getter with no
            // value of its type). (A static abstract member is
            // refused where the class's entry is built.)
            if body.is_nil() {
                let thrown = if is_abstract_member_declaration(ast, member) {
                    None
                } else {
                    // A defence: a class of the script has a name, and
                    // its member's entry was built of its name.
                    let class = lowerer
                        .class_context
                        .as_ref()
                        .map(|context| context.declaration.name(ast))
                        .filter(|name| name.is_some())
                        .map(|name| crate::sources::literal_text(name.text(ast)));
                    let (Some(class), Some(name)) = (class, lowerer.class_member_name(member))
                    else {
                        return Err(lowerer.refuse_kind(member));
                    };
                    Some(format!("{class}.prototype.{name} is not a function"))
                };
                // A defaulted or a pattern's parameter is initialized
                // first, as every function's is (the validator's
                // prologue): no call runs it.
                lowerer.enter(member)?;
                let body = lowerer
                    .lower_parameter_prologue(&headers)
                    .and_then(|prologue| {
                        let below = u32::from(!prologue.is_empty());
                        let block = lowerer.below(member, below, |lowerer| match thrown {
                            Some(message) => lowerer.throw_type_error(member, message),
                            None => lowerer.empty_block(member),
                        })?;
                        if prologue.is_empty() {
                            return Ok(block);
                        }
                        lowerer.wrap_in_prologue(prologue, block, member)
                    });
                lowerer.leave();
                return Ok((params, return_type, body?));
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

    /// A block of no statement at `node`.
    fn empty_block(&mut self, node: Node) -> Step<submilli_front_end::StmtId> {
        use submilli_front_end::typed_ast::TypedStmtKind;
        let span = self.span(node)?;
        self.push_stmt(TypedStmtKind::Block(Vec::new()), span)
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

impl Lowerer<'_, '_> {
    /// The function of the tree named `mangled` that the static method or
    /// accessor's half `member` of the class `script_type` is (its own, or
    /// a copy, `static_copies`): its parameters, its result's type and its
    /// body, lowered in the class context the walk is in; a method's with
    /// its type predicate.
    pub(super) fn lower_static_function(
        &mut self,
        script_type: &ScriptType,
        member: Node,
        mangled: MangledName,
    ) -> Step<submilli_front_end::typed_ast::TypedFunction> {
        let ast = self.ast;
        let name = self.member_ident(member)?;
        // Each lowering of the member (its own function and each copy,
        // `static_copies`) names a held call's arguments by their place in
        // the source, so that the call's authored list, kept under a span
        // they share, names each one's own (I-424).
        let around = std::mem::replace(&mut self.in_static_member, true);
        let body = self.lower_member_body(member);
        self.in_static_member = around;
        let (params, return_type, body) = body?;
        let generics = self.type_parameters_of(member)?;
        let (label, type_predicate) = match member.kind(ast) {
            SyntaxKind::MethodDeclaration => {
                let signature = self.checker.get_signature_from_declaration(member);
                let symbol = self.checker.get_symbol_of_declaration(member);
                let own = self.checker.get_type_of_symbol(symbol);
                let type_predicate = self.function_predicate(
                    member,
                    signature,
                    super::script::return_site(ast, member),
                    (member.name(ast), own),
                )?;
                (
                    format!("{}.{}", script_type.name(), name.name),
                    type_predicate,
                )
            }
            SyntaxKind::GetAccessor => (format!("{}.get {}", script_type.name(), name.name), None),
            _ => (format!("{}.set {}", script_type.name(), name.name), None),
        };
        Ok(submilli_front_end::typed_ast::TypedFunction {
            name: submilli_front_end::Ident {
                name: label,
                span: name.span,
            },
            mangled_name: mangled,
            generics,
            params,
            return_type,
            type_predicate,
            body,
            doc: None,
            span: self.span(member)?,
        })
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

/// The static accessors `accessors` of the class `class`, each with its
/// halves' functions (`static_names`). Beside them, each half as the
/// class's entry holds it (CD-038): its signature, its function and its
/// visibility and doc, by the property's name, the getter first.
fn named_static_accessors(
    accessors: BTreeMap<String, StaticHalves>,
    class: &MangledName,
) -> (
    BTreeMap<String, StaticAccessor>,
    Vec<submilli_front_end::StaticAccessorSig>,
) {
    use super::static_names;
    let mut sigs = Vec::new();
    let accessors = accessors
        .into_iter()
        .map(|(name, halves)| {
            let functions = [true, false].map(|is_getter| {
                static_names::marked(class, &name, &[static_names::half(is_getter)])
            });
            let accessor = StaticAccessor {
                getter: halves.getter,
                setter: halves.setter,
                functions,
                private_name: halves.private_name,
                reads_this: [false; 2],
                inherited_from: None,
            };
            let [getter_reads, setter_reads] = halves.reads_this;
            let mut halves = halves.sigs;
            halves.sort_by_key(|(half, ..)| matches!(half, AccessorSig::Setter { .. }));
            sigs.extend(halves.into_iter().map(|(half, visibility, doc)| {
                let is_getter = matches!(half, AccessorSig::Getter { .. });
                submilli_front_end::StaticAccessorSig {
                    function: accessor.function(is_getter).clone(),
                    accessor: half,
                    visibility,
                    inherited_from: None,
                    reads_this: if is_getter {
                        getter_reads
                    } else {
                        setter_reads
                    },
                    doc,
                }
            }));
            (name, accessor)
        })
        .collect();
    (accessors, sigs)
}

/// The halves of the auto-accessor `name` of the type `ty` (a private name
/// where `private_name` says, abstract where `abstract_member` does): its
/// getter, then its setter of one parameter (`auto_accessors::VALUE`).
fn auto_accessor_halves(
    name: &str,
    ty: &Type,
    private_name: bool,
    abstract_member: bool,
) -> [AccessorSig; 2] {
    [
        AccessorSig::Getter {
            name: name.to_string(),
            ret_ty: ty.clone(),
            private_name,
            abstract_member,
        },
        AccessorSig::Setter {
            name: name.to_string(),
            param: Param {
                name: super::auto_accessors::VALUE.to_string(),
                ty: ty.clone(),
                default: None,
                optional: false,
                rest: false,
            },
            private_name,
            abstract_member,
        },
    ]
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
    /// For a static, the class it is reached through where a route named
    /// one (its name, the `this` of a static member, `super`'s running
    /// class), which a static method or accessor runs on: that class's
    /// copy of it is called where it has one (`static_copies`).
    pub(super) runs_on: Option<&'l TypeSymbol>,
    /// For a static that a copy's `this` reaches below the class the
    /// checker read it at (a class it runs on redeclares it,
    /// `static_copies`' `resolved_static`), the member the checker
    /// resolved, its class and kind, at whose types the program was
    /// checked.
    pub(super) declared: Option<(&'l TypeSymbol, ClassMemberKind<'l>)>,
    /// The checker's symbol of [`Self::declared`], where that is a static of
    /// a built-in's constructor, which no class's declaration holds
    /// (`host_statics`).
    pub(super) declared_symbol: Option<crate::prelude::SymbolId>,
}

/// What a receiver that is no one class's instance is to a route of a
/// class's member (`Lowerer::view_class_receiver`).
pub(super) enum ClassReceiver {
    /// Viewed as an instance of a class that declares or inherits it.
    Viewed,
    /// A value whose type the contract writes as an object type holding
    /// the member as its own field (an intersection with the instance).
    Own,
    /// Neither.
    Other,
}

/// The class whose instance a value of `ty` is: of a class's instance
/// (`ClassRef`), or of one refined by an object type (a value of `this &
/// { … }`, I-341), whose properties the class's are.
fn instance_class(ty: &Type) -> Option<&MangledName> {
    let ty = match super::elements::unlabeled(ty) {
        Type::Refined { original, .. } => original.as_ref(),
        other => other,
    };
    match ty.peel() {
        Type::ClassRef { mangled, .. } => Some(mangled),
        _ => None,
    }
}

/// The classes whose property a `FieldAccess` of a receiver of the type
/// `ty` names, as the validator reads it (`field_of`, the refinement's
/// class and then the class the type peels to): the class of
/// [`instance_class`], and the class the receiver's type is (a type
/// parameter's value refined by its bound's class, `T extends
/// Set<number>`; a `this` narrowed to a built-in class, `this & RegExp`,
/// whose original is the script's class). Empty where it is no class's.
fn field_classes(ty: &Type) -> Vec<&MangledName> {
    let mut classes: Vec<&MangledName> = instance_class(ty).into_iter().collect();
    if let Type::ClassRef { mangled, .. } = ty.peel()
        && !classes.contains(&mangled)
    {
        classes.push(mangled);
    }
    classes
}

/// The parts of `ty` where it is an intersection, under its labels.
fn unlabeled_intersection(ty: &Type) -> Option<&[Type]> {
    match ty.peel() {
        Type::Intersection(parts) => Some(parts),
        _ => None,
    }
}

/// How a value that is no one class's instance may hold one
/// (`Lowerer::may_hold_class_instance`).
pub(super) enum Holding {
    None,
    /// A union of instances of several classes: decided by the value's
    /// class (`dispatch`'s `Reading::Class`, INT-065).
    Classes,
    /// A union of a class's instance with other values: decided so too.
    Mixed,
    /// An intersection with a class's instance (one of the class that
    /// declares the member is viewed, `view_class_receiver`).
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
    /// A static accessor's property, each half a function of its own
    /// (`static_names`).
    StaticAccessor(&'l str, &'l StaticAccessor),
}

impl<'l> ClassMember<'l> {
    /// The member of the kind `kind` of the class `owner`, reached through
    /// no class.
    pub(super) fn new(owner: &'l TypeSymbol, kind: ClassMemberKind<'l>) -> Self {
        Self {
            owner,
            kind,
            runs_on: None,
            declared: None,
            declared_symbol: None,
        }
    }

    /// Of a static that a dependency's class lists though it inherits it,
    /// the class its declaration says declares it (`inherited_from`,
    /// CD-046).
    pub(super) fn inherited_from(&self) -> Option<&'l MangledName> {
        match self.kind {
            ClassMemberKind::StaticMethod(_, sig) => sig.inherited_from.as_ref(),
            ClassMemberKind::StaticField(_, sig) => sig.inherited_from.as_ref(),
            ClassMemberKind::StaticAccessor(_, accessor) => accessor.inherited_from.as_ref(),
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => None,
        }
    }

    /// The member reached through the class `named`.
    pub(super) fn reached_through(self, named: &'l TypeSymbol) -> Self {
        Self {
            runs_on: Some(named),
            ..self
        }
    }

    /// Its name.
    pub(super) fn name(&self) -> &'l str {
        match self.kind {
            ClassMemberKind::Field(name, _)
            | ClassMemberKind::Method(name, _)
            | ClassMemberKind::StaticField(name, _)
            | ClassMemberKind::StaticMethod(name, _)
            | ClassMemberKind::StaticAccessor(name, _) => name,
        }
    }

    /// Whether the member is a static (of the class, not its instance).
    pub(super) fn is_static(&self) -> bool {
        matches!(
            self.kind,
            ClassMemberKind::StaticField(..)
                | ClassMemberKind::StaticMethod(..)
                | ClassMemberKind::StaticAccessor(..)
        )
    }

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
        // (A class the global file renders as an interface beside its
        // value has signatures for members, `declared`'s
        // `rendered_class_interface_member`.)
        let kind = match (kind, is_static) {
            (SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature, false) => match methods
                .get_key_value(name)
            {
                Some((name, sig)) => ClassMemberKind::Method(name, sig),
                // A bodyless optional method, a field (`m?(): T;`).
                None => {
                    let (name, sig) = fields.get_key_value(name).filter(|(_, sig)| sig.method)?;
                    ClassMemberKind::Field(name, sig)
                }
            },
            (SyntaxKind::MethodDeclaration, true) => match statics.get_key_value(name) {
                Some((name, sig)) => ClassMemberKind::StaticMethod(name, sig),
                // A bodyless optional static method (`static m?(): T;`) or
                // one a write names (`C.sm = f`), a static field.
                None => {
                    let (name, sig) = static_fields.get_key_value(name)?;
                    ClassMemberKind::StaticField(name, sig)
                }
            },
            (SyntaxKind::PropertyDeclaration, true) => {
                let (name, sig) = static_fields.get_key_value(name)?;
                ClassMemberKind::StaticField(name, sig)
            }
            (
                SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertySignature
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
        Some(Self::new(owner, kind))
    }
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the value `receiver` is an instance of the class `owner` or
    /// of a class of the global scope that extends it: the checker's
    /// apparent type of the value is that class's (no union, no other
    /// type that holds the member).
    pub(super) fn is_class_instance(&mut self, receiver: Node, owner: &TypeSymbol) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let symbol = self.checker.ty(apparent).symbol;
        let Some(mut class) = self.class_of_symbol(symbol) else {
            return false;
        };
        // Up the `extends` chain of the global scope's classes, each class
        // once.
        self.entry_extends_asked(class, owner, &mut rustc_hash::FxHashMap::default())
    }

    /// [`Self::entry_extends`], each class that the walk passes kept in `asked`
    /// with the answer, which holds for `owner` alone.
    pub(super) fn entry_extends_asked(
        &mut self,
        class: &'l TypeSymbol,
        owner: &TypeSymbol,
        asked: &mut rustc_hash::FxHashMap<&'l MangledName, bool>,
    ) -> bool {
        let mut passed = Vec::new();
        let answer = self.walk_extends(class, owner, asked, &mut passed);
        for class in passed {
            asked.insert(class, answer);
        }
        answer
    }

    /// Whether the walk from `class` up its chain meets `owner`; the classes
    /// `passed` on the way.
    fn walk_extends(
        &mut self,
        mut class: &'l TypeSymbol,
        owner: &TypeSymbol,
        asked: &rustc_hash::FxHashMap<&'l MangledName, bool>,
        passed: &mut Vec<&'l MangledName>,
    ) -> bool {
        let mut seen = rustc_hash::FxHashSet::default();
        loop {
            if class.mangled_name == owner.mangled_name {
                return true;
            }
            if let Some(answer) = asked.get(&class.mangled_name) {
                return *answer;
            }
            passed.push(&class.mangled_name);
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
    pub(super) fn named_class_extending(
        &mut self,
        node: Node,
        owner: &TypeSymbol,
    ) -> Option<&'l TypeSymbol> {
        let node = skip_parentheses_and_assertions(self.ast, node);
        // By its name, or through an own module's namespace import
        // (`m.Cell`, INT-007).
        if node.kind(self.ast) != SyntaxKind::Identifier && !self.is_own_namespace_name(node) {
            return None;
        }
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        let symbol = self.resolved_alias(symbol);
        let super::declared::TypeDeclaration::Declared(named, _) = self.type_declaration(symbol)
        else {
            return None;
        };
        self.class_extending(named, owner)
    }

    /// The class `named`, where it is the class `owner` or a class of the
    /// script that extends it.
    pub(super) fn class_extending(
        &mut self,
        named: &'l TypeSymbol,
        owner: &TypeSymbol,
    ) -> Option<&'l TypeSymbol> {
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

    /// Whether the tree declares `class` (a class of the script or of the
    /// package being compiled), not a caller's package or the global
    /// scope.
    pub(super) fn is_script_entry(&self, class: &TypeSymbol) -> bool {
        self.library
            .script()
            .and_then(|script| script.of_entry(class))
            .is_some()
    }

    /// Notes that the static `member` is read or called at `node` through
    /// the class `subclass`, which inherits it (`D.s`, `D.m()`): the read,
    /// or the call it is the callee of, is an entry of
    /// `inherited_static_receivers` with the subclass, as upstream's front
    /// end writes it (a use of the subclass, which may not be initialized
    /// yet, as JavaScript reads it).
    pub(super) fn note_static_receiver(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
        subclass: &'l TypeSymbol,
    ) -> Step<()> {
        use super::static_copies::Half;
        let ast = self.ast;
        if let Some(stop) = self.refuse_dependency_static(node, member, subclass) {
            return Err(stop);
        }
        // (A dependency's class is defined before the tree runs; a class's
        // own `name` is no read of the static, `class_own_names`.)
        if !self.is_script_entry(subclass)
            || super::class_own_names::is_own_of_every_class(member.name())
        {
            return Ok(());
        }
        let class = &member.owner.mangled_name;
        let mangled = match member.kind {
            ClassMemberKind::StaticField(name, _) => {
                submilli_front_end::mangle::static_member(class, name)
            }
            // (A copy the subclass has is its own static.)
            ClassMemberKind::StaticMethod(..) if self.is_copy(member, Half::Method) => {
                return Ok(());
            }
            ClassMemberKind::StaticMethod(name, _) => {
                self.static_method_function(member.owner, name)
            }
            // A static accessor's property: the call of either half, at the
            // access (a read's getter, a write's setter), but a copy's.
            ClassMemberKind::StaticAccessor(_, accessor) => {
                let span = self.span(node)?;
                for half in [Half::Getter, Half::Setter] {
                    if !self.is_copy(member, half) {
                        self.static_receivers.insert(
                            (span, accessor.function(half == Half::Getter).clone()),
                            subclass.mangled_name.clone(),
                        );
                    }
                }
                if self.is_copy(member, Half::Getter) {
                    return Ok(());
                }
                accessor.function(true).clone()
            }
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => return Ok(()),
        };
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
    /// read of its global, a static method its function. A method read as
    /// a value is JavaScript's unbound method, refused with the repair
    /// (D-433: as CD-020 (a), rejected for now, D-358; owner EXT-001).
    pub(super) fn lower_class_member_read_named(
        &mut self,
        node: Node,
        left: Node,
        name: submilli_front_end::Ident,
        member: ClassMember<'l>,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        // A static a copy's `this` reached below the checker's (a class
        // the copy runs on redeclares it), at the checker's type
        // (`static_copies`).
        if member.declared.is_some() {
            use super::static_copies::StaticUse;
            let view = self.redeclared_static(node, member, StaticUse::Read)?;
            let found = ClassMember {
                declared: None,
                ..member
            };
            return match view {
                None => self.lower_class_member_read_named(node, left, name, found, ty),
                Some(expected) => self.view_redeclared(node, |lowerer| {
                    let read =
                        lowerer.lower_class_member_read_named(node, left, name, found, ty)?;
                    Ok((read, expected))
                }),
            };
        }
        if super::class_own_names::is_own_of_every_class(member.name()) {
            if let Some(own) = self.own_name_read(node, member) {
                return own;
            }
            if let Some(thrown) = self.own_name_thrown(node, member) {
                return thrown;
            }
        }
        let class = member.owner.name.clone();
        match member.kind {
            ClassMemberKind::Field(..) => {
                let ty = self.access_type(node, ty)?;
                let (receiver, receiver_ty) = self.lower_receiver(left)?;
                // Of the receiver's class, which the validator reads (of a
                // type parameter's value, its bound's class, which the
                // value's refinement is: `t.size` of a `T extends Map<…>`);
                // of a receiver the lowering replaced (a placeholder, in a
                // program with errors, INT-026), a field read by name, as
                // an interface's.
                // (A private name is its declaring class's member alone,
                // `private_names`.)
                let private_name = super::private_names::private_owner(&member);
                if let Some(owner) = &private_name {
                    self.externals
                        .class_fields
                        .insert((owner.clone(), name.name.clone()));
                } else {
                    let classes = field_classes(&receiver_ty);
                    if classes.is_empty() {
                        self.externals.fields.insert(name.name.clone());
                    }
                    for mangled in classes {
                        self.externals
                            .class_fields
                            .insert((mangled.clone(), name.name.clone()));
                    }
                }
                Ok((
                    TypedExprKind::FieldAccess {
                        private_name,
                        receiver,
                        name,
                    },
                    ty,
                ))
            }
            ClassMemberKind::StaticField(field, sig) => {
                // A static method a write names, held in its field, read as
                // a value (not called), where it reads `this`: as a static
                // method's value (below).
                if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol)
                    && !self.is_callee(node)
                    && let Some(reads) = self.static_method_reads_this(symbol)
                {
                    let construct = format!(
                        "the static method `{class}.{field}`, which {reads}, read as a value"
                    );
                    return Err(self.refuse(node, &construct));
                }
                let mangled =
                    submilli_front_end::mangle::static_member(&member.owner.mangled_name, field);
                // The global's own type, whatever the read's: a step of an
                // optional chain (`C?.["s"]`) is of the chain's type, with
                // its `undefined`, which the chain's hold reads it at
                // (`narrowing`).
                let ty =
                    submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
                // A field its class's code may read before its initializer
                // has run, where it redeclares an inherited static: its
                // getter, which reads the inherited one until then
                // (`static_shadows`, I-354).
                // (Inside its class's body alone: outside, JavaScript's
                // binding of the class is not initialized until the class
                // is, and a read throws there, as the field's guard does.)
                if let Some(script_type) = self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(member.owner))
                    && let Some((_, shadow)) = script_type.static_shadow(field)
                    && shadow.over == super::declarations::ShadowOver::Own
                    && crate::ast::is_node_descendant_of(self.ast, node, script_type.declaration)
                {
                    let mangled = shadow.accessor.function(true).clone();
                    return Ok((
                        TypedExprKind::Call {
                            mangled,
                            args: Vec::new(),
                            type_predicate: None,
                        },
                        ty,
                    ));
                }
                // Of a package's class, a global of the global scope: the
                // package exports it under its own name (INT-007). One that
                // is not `readonly` is one the caller's code can rebind,
                // which the engine's rules read named by the class that
                // declares it (`rebindable_globals`, INT-008; upstream's
                // `note_rebindable_static`).
                if self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(member.owner))
                    .is_none()
                {
                    self.externals.values.insert(mangled.clone());
                    if !sig.readonly {
                        self.typed_ast
                            .rebindable_globals
                            .entry(mangled.clone())
                            .or_insert_with(|| format!("{}.{field}", member.owner.name));
                    }
                }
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
                // calls with its receiver, where the call's route takes no
                // class's member (`lower_class_keyed_call` takes the rest).
                let ast = self.ast;
                let mut callee = node;
                while callee.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                    callee = callee.parent(ast);
                }
                let parent = callee.parent(ast);
                if node.kind(ast) == SyntaxKind::ElementAccessExpression
                    && parent.kind(ast) == SyntaxKind::CallExpression
                    && parent.expression(ast) == callee
                {
                    let construct = format!(
                        "the method `{method}` of the class `{class}` called by a key that is no string literal"
                    );
                    return Err(self.refuse(node, &construct));
                }
                if self.is_tested_builtin_method(node, &member) {
                    // A key of one name that is no literal (`typeof m[k]` of
                    // a `const k = "get"`, I-270) runs after the receiver.
                    let key = self.take_held_key(left);
                    return self.lower_method_value_at(node, left, member.owner, method, key, ty);
                }
                Err(self.refuse_class_method_value(node, &class, method))
            }
            // A static accessor's property is its getter's call (a
            // property of no getter, which JavaScript reads `undefined`
            // where TypeScript types the setter's value, is refused: row
            // `setter-only-read`, O-120, whose error covers the refusal).
            ClassMemberKind::StaticAccessor(property, accessor) => {
                // Of the getter's result, whatever the read's: a step of an
                // optional chain (`C?.["p"]`) is of the chain's type, which
                // the chain's hold reads it at, as a static field's global.
                let Some(ty) = accessor.getter.clone() else {
                    if self.is_rejected_static_setter(member.owner, property)? {
                        return Err(self.refused_elsewhere());
                    }
                    let construct =
                        format!("the static accessor `{class}.{property}` of no getter, read");
                    return Err(self.refuse(node, &construct));
                };
                let mangled =
                    self.called_static_function(member, super::static_copies::Half::Getter);
                Ok((
                    TypedExprKind::Call {
                        mangled,
                        args: Vec::new(),
                        type_predicate: None,
                    },
                    ty,
                ))
            }
            // A static method read as a value is its function, the same
            // value at every read, as JavaScript's, where the method reads
            // no `this` (nor `super`, whose call passes it): the value's
            // call runs it with no receiver (`this` is `undefined`), where
            // the tree's function reads the class it names (`receivers`'
            // `static_this_class`). One that does is refused, which the
            // rule of row `static-method-value-this` rejects (O-157,
            // `class_rules`), its error covering the refusal. A call
            // through a cast of it to its own type is its call (`(C.m as
            // () => number)()`, `expressions`' `lower_call`, I-340); so is one
            // through a cast to a type its own is assignable to, its result
            // viewed as the cast's (I-340).
            ClassMemberKind::StaticMethod(method, _) => {
                // (The method reached, which a copy's `this` may reach below
                // the checker's: its own symbol, `static_copies`.)
                let symbol = match self.static_symbol(member.owner, method) {
                    Some(symbol) => Some(symbol),
                    None => self.expression_facts(node).and_then(|facts| facts.symbol),
                };
                if let Some(symbol) = symbol
                    && let Some(reads) = self.static_method_reads_this(symbol)
                {
                    let construct = format!(
                        "the static method `{class}.{method}`, which {reads}, read as a value"
                    );
                    return Err(self.refuse(node, &construct));
                }
                // (Of a dependency's class, as its declaration says.)
                if let Some(stop) = self.refuse_dependency_method_value(node, member) {
                    return Err(stop);
                }
                // Of the function's own type, whatever the read's: a step
                // of an optional chain (`C?.["m"]`) is of the chain's type,
                // with its `undefined`, which the chain's hold reads it at
                // (`narrowing`), as a static field's global is.
                let own = symbol.map(|symbol| self.checker.get_type_of_symbol(symbol));
                // (An optional static method's, `static m?() {…}`, is the
                // function's, which is defined: without TypeScript's
                // `undefined`.)
                let ty = match own {
                    Some(own) => without_undefined(self.lower_type_at(own, node)?),
                    None => self.access_type(node, ty)?,
                };
                let mangled =
                    self.called_static_function(member, super::static_copies::Half::Method);
                // A static method of a class of the runtime's packages is a
                // function of the global scope read as a value, as a
                // package's function is (`function_values`).
                if self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(member.owner))
                    .is_none()
                {
                    self.externals.function_values.insert(mangled.clone());
                }
                let ident = submilli_front_end::Ident {
                    name: format!("{class}.{method}"),
                    span: name.span,
                };
                Ok((
                    TypedExprKind::FunctionRef {
                        mangled,
                        name: ident,
                    },
                    ty,
                ))
            }
        }
    }

    /// The class of the global scope that `node` names (a name, or a
    /// member of a namespace by name or by a literal key, in parentheses
    /// too, or an alias of one) whose objects the host makes: the prelude's interfaces SUB-489
    /// and SUB-2580..2582 made classes (`Map`, `Set`, `RegExp`, the
    /// `Temporal` types, `TextEncoder`, `TextDecoder`), which `instanceof`
    /// tests and a class of the script extends (INT-071, D-730, D-732), as
    /// a class the prelude declares on its own. Such a class is a
    /// built-in's that holds an internal slot
    /// (SUB-2592's `[[MapData]]`) or that a value of its name stands
    /// beside (`TextEncoder`'s `TextEncoderConstructor`, which constructs
    /// it), so the name's value is no class to the checker; a class the
    /// prelude declares on its own (`Error` and its subclasses, `Map`
    /// where it is named as a type's class) is found by its name
    /// ([`Self::constructed_class`]).
    pub(super) fn host_slot_class(&mut self, node: Node) -> Option<&'l TypeSymbol> {
        let ast = self.ast;
        let node = super::expressions::skip_parentheses(ast, node);
        // The node the checker reads the name's symbol at: the name, or
        // the literal key of a namespace's member (`Temporal["PlainDate"]`,
        // which TypeScript reads as `Temporal.PlainDate`).
        let named = if crate::prelude::is_entity_name_expression(ast, node) {
            node
        } else if node.kind(ast) == SyntaxKind::ElementAccessExpression
            && crate::prelude::is_entity_name_expression(
                ast,
                super::expressions::skip_parentheses(ast, node.expression(ast)),
            )
            && matches!(
                node.argument_expression(ast).kind(ast),
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
            )
        {
            node.argument_expression(ast)
        } else {
            return None;
        };
        let symbol = self.symbol_at(named);
        if symbol.is_nil() {
            return None;
        }
        let symbol = self.resolved_alias(symbol);
        let super::declared::TypeDeclaration::Declared(entry, _) = self.type_declaration(symbol)
        else {
            return None;
        };
        let TypeKind::Class { fields, .. } = &entry.kind else {
            return None;
        };
        let beside_value = submilli_front_end::mangle::is_builtin(&entry.mangled_name)
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::VARIABLE);
        (beside_value
            || fields
                .iter()
                .any(|(name, field)| is_internal_slot(entry.mangled_name.as_str(), name, field)))
        .then_some(entry)
    }

    /// Whether the method `member` is a built-in's, of a class of the
    /// global scope (the prelude's `Map` since SUB-489), read at `node`
    /// where its value is only tested: JavaScript reads it off the
    /// prototype unbound, and with no receiver it throws `TypeError`, as
    /// a built-in interface's method read so does (`function_values`,
    /// INT-052): the function of its type that throws if called. (Each
    /// caller has matched the member as a method.) A class of the script or
    /// of a caller's package is no built-in: its method read so is refused
    /// (D-433).
    pub(super) fn is_tested_builtin_method(&self, node: Node, member: &ClassMember<'_>) -> bool {
        submilli_front_end::mangle::is_builtin(&member.owner.mangled_name)
            && self.is_only_tested(node)
    }

    /// The refusal of the method `method` of the class `class` read as a
    /// value at `node`: JavaScript's unbound method, with the repair (D-433:
    /// as CD-020 (a), rejected for now, D-358; owner EXT-001).
    pub(super) fn refuse_class_method_value(
        &mut self,
        node: Node,
        class: &str,
        method: &str,
    ) -> Stop {
        let construct = class_method_value(class, method);
        self.refuse_with_note(node, &construct, unbound_method_note())
    }

    /// How many arguments the call `node` (in parentheses too) is the callee
    /// of passes; `None` where it is no callee.
    fn argument_count_of_call(&self, node: Node) -> Option<usize> {
        let ast = self.ast;
        let mut callee = node;
        while callee.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            callee = callee.parent(ast);
        }
        let parent = callee.parent(ast);
        (parent.kind(ast) == SyntaxKind::CallExpression && parent.expression(ast) == callee)
            .then(|| parent.arguments(ast).len())
    }

    /// Whether `node` (in parentheses too) is the callee of a call.
    pub(super) fn is_callee(&self, node: Node) -> bool {
        self.argument_count_of_call(node).is_some()
    }

    /// What of its own the static method `symbol` (its declaration of a
    /// body) reads that its call passes (`class_rules::reads_this_of_its_own`),
    /// as the words a refusal names it by: "reads `this`" where it reads
    /// `this`, "calls through `super`" where it calls through `super`
    /// alone; `None` for neither. One walk of its parameters and body.
    pub(super) fn static_method_reads_this(
        &mut self,
        symbol: crate::prelude::SymbolId,
    ) -> Option<&'static str> {
        let ast = self.ast;
        let Some(declaration) =
            self.checker
                .sym(symbol)
                .declarations
                .iter()
                .copied()
                .find(|declaration| {
                    declaration.kind(ast) == SyntaxKind::MethodDeclaration
                        && declaration.body(ast).is_some()
                })
        else {
            return None;
        };
        if let Some(&reads) = self.static_methods_reading_this.get(&declaration) {
            return reads;
        }
        let reads = crate::class_rules::reads_this_of_its_own(self.checker, ast, declaration)
            .map(crate::class_rules::ThisRead::phrase);
        self.static_methods_reading_this.insert(declaration, reads);
        reads
    }

    /// Whether `node` reads a method of a class off an instance of it
    /// (`c.m`, `c["m"]`), which the class's prototype holds whatever its
    /// type says: one of a body (an optional method's of the script, `m?()
    /// { … }`, whose type has `undefined`: its call by name finds an own
    /// property a write gave the instance first, CD-022 (1); its call
    /// through `?.` or `!` reads the property's value, `own_calls`, I-387,
    /// before this is asked); or a static method of a script's class
    /// through its class. Not off a value of another type that names
    /// the method's declaration (`Partial<C>`'s `m`, which may be absent),
    /// nor a caller's optional method.
    pub(super) fn is_class_method(&mut self, node: Node) -> bool {
        let ast = self.ast;
        // (By a key of one literal type too, which its call runs:
        // `lower_class_keyed_call`.)
        let named = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => true,
            SyntaxKind::ElementAccessExpression => {
                self.names_member_by_key(node) || matches!(self.member_key(node), Ok(Some(_)))
            }
            _ => false,
        };
        if !named {
            return false;
        }
        let Some(member) = self
            .expression_facts(node)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| self.class_member(symbol))
        else {
            return false;
        };
        // Of a value that holds instances of several classes, each of which
        // has the method on its prototype (`dispatch`'s `Reading::Class`).
        if matches!(member.kind, ClassMemberKind::Method(..))
            && self.every_class_has_the_method(node)
        {
            return true;
        }
        let sig = match member.kind {
            ClassMemberKind::Method(_, sig) => sig,
            // A static method of a script's class has a body (a bodyless
            // optional one is a static field): it is defined where the
            // class is, through the class or a subclass of it.
            ClassMemberKind::StaticMethod(..) => {
                let of_script = self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(member.owner))
                    .is_some();
                return of_script
                    && self
                        .static_receiver_class(node.expression(ast), member.owner)
                        .is_some();
            }
            _ => return false,
        };
        let of_script = self
            .library
            .script()
            .and_then(|script| script.of_entry(member.owner))
            .is_some();
        // (Past a `?.` of the access itself, `w?.m?.()` of a `w: A |
        // undefined`, the receiver is no nullish value.)
        let tested = node.question_dot_token(ast).is_some();
        (!sig.optional || of_script)
            && self.holds_instances_of(node.expression(ast), member.owner, tested)
    }

    /// Whether every value of the receiver of the member access `node`
    /// (past its `?.`, the values it lets pass) is an instance of a class
    /// that has the member as a method on its prototype: one of the
    /// script's (a bodyless optional method is a field, `undefined`), or a
    /// required one of the global scope's; and the values are instances of
    /// several classes (one class's is [`Self::is_class_method`]'s route).
    fn every_class_has_the_method(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        let name = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                crate::sources::literal_text(node.name(ast).text(ast))
            }
            _ => match self.member_key(node) {
                Ok(Some((name, _))) => name.name,
                _ => return false,
            },
        };
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        let ty = if node.question_dot_token(ast).is_some() {
            self.checker.get_non_nullable_type(ty)
        } else {
            ty
        };
        let values = self.values_of(ty);
        if values.len() < 2 {
            return false;
        }
        let mut classes = Vec::with_capacity(values.len());
        for (value, _) in values {
            let Some((class, member)) = self.class_reading(value, &name) else {
                return false;
            };
            let ClassMemberKind::Method(_, sig) = member.kind else {
                return false;
            };
            let of_script = self
                .library
                .script()
                .and_then(|script| script.of_entry(member.owner))
                .is_some();
            if sig.optional && !of_script {
                return false;
            }
            if !classes.contains(&class.mangled_name) {
                classes.push(class.mangled_name.clone());
            }
        }
        classes.len() > 1
    }

    /// Whether every value of `left` is an instance of the class `owner`
    /// (or of a class that extends it): the class's instance, or a union of
    /// such instances, which the member's route views as the class's
    /// (`view_class_receiver`).
    fn holds_instances_of(&mut self, left: Node, owner: &TypeSymbol, tested: bool) -> bool {
        if self.is_class_instance(left, owner) {
            return true;
        }
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        let ty = if tested {
            self.checker.get_non_nullable_type(ty)
        } else {
            ty
        };
        if self.is_instance_extending(ty, owner) {
            return true;
        }
        let apparent = self.checker.get_apparent_type_exported(ty);
        match &self.checker.ty(apparent).data {
            crate::prelude::TypeData::Union(union) => {
                let parts = union.union_or_intersection.types.to_vec();
                parts
                    .into_iter()
                    .all(|part| self.is_instance_extending(part, owner))
            }
            // An intersection with such an instance (`C & { extra?: number
            // }`, a narrowed `this`, `this & B`) is one.
            crate::prelude::TypeData::Intersection(intersection) => {
                let parts = intersection.union_or_intersection.types.to_vec();
                parts
                    .into_iter()
                    .any(|part| self.is_instance_extending(part, owner))
            }
            _ => false,
        }
    }

    /// Refuses the element access `node` of a class's instance by a key
    /// that names no member of the class or several (`class_keys` reads a
    /// key of several string literals' names): a key of a `string` or a
    /// number type, the pin's TS7053, which covers the refusal (D-427; a
    /// key of a type parameter, row
    /// `class-generic-key`, is lowered: `generic_classes`).
    pub(super) fn refuse_class_element(&mut self, node: Node) -> Step<()> {
        let left = node.expression(self.ast);
        if !self.is_class_value(left) {
            return Ok(());
        }
        if self.is_of_refused_class(left) {
            return Err(self.refused_elsewhere());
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

    /// Whether `left` is a class of the script (or its instance) whose
    /// declaration was refused: for a member no name of its declares, an
    /// index signature (`static [name: string]: number`) or one of a
    /// computed name, which is what an access that names no member reads.
    fn is_of_refused_class(&mut self, left: Node) -> bool {
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        let symbol = self.checker.ty(ty).symbol;
        let Some(script) = self.library.script() else {
            return false;
        };
        !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .filter_map(|class| script.of_declaration(*class))
                .any(|class| class.is_refused())
    }

    /// Whether the checker's type of `left` is a class's constructor (the
    /// class read as a value, `typeof C`), not its instance.
    pub(super) fn is_class_constructor(&mut self, left: Node) -> bool {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        // An instance is the class's declared type or an instantiation of
        // it (a generic class's, `G<number>`); `this` is one through its
        // apparent type.
        let apparent = self.checker.get_apparent_type_exported(ty);
        let symbol = self.checker.ty(apparent).symbol;
        symbol.is_some()
            && self.checker.get_declared_type_of_symbol(symbol)
                != self.checker.get_target_type(apparent)
    }

    /// Whether the checker's apparent type of `left` is a class's instance:
    /// a script's class, or a built-in class whatever its symbol's flags
    /// (`class_of_symbol`: `RegExp` and `Temporal.*` rendered as an
    /// interface beside their value, D-703; a read-only view
    /// `ReadonlySet<T>`).
    pub(super) fn is_class_value(&mut self, left: Node) -> bool {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let symbol = self.checker.ty(apparent).symbol;
        symbol.is_some()
            && (self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::CLASS)
                || self.class_of_symbol(symbol).is_some())
    }

    /// The member `symbol` of a class read, written or called through
    /// `left` (`left.m`), where the class route takes it: a property or a
    /// method of an instance of the class, a static named through the
    /// class. `None` where `left` holds no class's instance (an object type
    /// a spread of an instance gave, whose property is declared by the
    /// class): the member is the value's own; and where `left` holds
    /// instances of several classes, or a class's beside other values, that
    /// no one class's view reads: the value decides it, each class's
    /// instances told apart by `instanceof` (`dispatch`'s `Reading::Class`,
    /// `class_writes`, INT-065). A member of an intersection with a class's
    /// instance that no part's view reads, and a static through a value that
    /// holds the class (row `class-values`, EXT-001), are refused.
    pub(super) fn class_member_at(
        &mut self,
        node: Node,
        left: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Step<Option<ClassMember<'l>>> {
        // A class refused after its entry was built (for a declaration it
        // names): its refusal is the root of every use.
        if self.is_member_of_refused_class(symbol) {
            return Err(self.refused_member_stop(node, left, symbol));
        }
        let Some(member) = self.class_member(symbol) else {
            // (A static of a built-in's constructor, which a class a copy
            // runs on redeclares, `host_statics`.)
            return self.redeclared_host_static(node, left, symbol);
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
                    // (One refused for a use rooted at a refused alias
                    // alone: its read is such a use, as `reference` takes
                    // it; `d.b` of a `d: D` whose class `D` is a root
                    // inheriting `b`, I-542.)
                    if self.is_rooted_declaration(symbol)? {
                        return Err(match self.reference(receiver) {
                            Err(stop) => stop,
                            // A defence: a refused declaration is bound to
                            // nothing.
                            Ok(_) => self.refused_elsewhere(),
                        });
                    }
                    return Err(self.refused_elsewhere());
                }
                if self.may_hold_refused_class(left) {
                    return Err(self.refused_receiver_stop(node, left, false));
                }
                // A union of instances of classes that each inherit the
                // member, or an intersection with one (I-328).
                match self.view_class_receiver(left, symbol, member.owner)? {
                    ClassReceiver::Viewed => return Ok(Some(member)),
                    ClassReceiver::Own => return Ok(None),
                    ClassReceiver::Other => {}
                }
                // A union of instances of classes that each redeclare the
                // member over one class's (`u.m()` of a `B | C` that each
                // override `A`'s `m`, I-333): viewed as the instance of
                // the nearest class of the first's chain that declares it
                // and that every class of the union extends, whose member
                // the back end dispatches by the value, as JavaScript reads
                // the value's own.
                if let Some(common) = self.common_declaring_class(node, left, member)? {
                    return Ok(Some(common));
                }
                // A union of instances of classes that declare it apart, or
                // of a class's instances beside other values: decided by
                // the value, each class's instances told apart by
                // `instanceof` (`dispatch`'s `Reading::Class`, INT-065).
                let text = self.source_text(node);
                let construct = match self.may_hold_class_instance(left) {
                    Holding::None | Holding::Classes | Holding::Mixed => return Ok(None),
                    Holding::Intersection => {
                        format!("the member `{text}` of an intersection with a class's instance")
                    }
                };
                Err(self.refuse(node, &construct))
            }
            ClassMemberKind::StaticField(..)
            | ClassMemberKind::StaticMethod(..)
            | ClassMemberKind::StaticAccessor(..) => {
                if let Some(named) = self.static_receiver_class(left, member.owner) {
                    // Through its class, or a subclass that inherits it
                    // (`inheritance`: the base's static, read at the
                    // subclass), or the `this` of a static member, which
                    // is the class it runs on (`receivers`); through a
                    // class with an own property over it, or that
                    // redeclares it below the class the checker read it
                    // at (a copy's `this`), that one's; a static method or
                    // accessor that class has a copy of, the copy
                    // (`static_copies`).
                    let member = self.resolved_static(member, named);
                    if named.mangled_name != member.owner.mangled_name {
                        self.note_static_receiver(node, member, named)?;
                    }
                    Ok(Some(member))
                } else if super::expressions::skip_parentheses(self.ast, left).kind(self.ast)
                    == SyntaxKind::ThisKeyword
                {
                    // `this` of a held static method that is no one class
                    // (row `class-values`, EXT-001, D-435), or of a static
                    // block or initializer of a subclass that does not
                    // inherit the member: refused as `this`.
                    Err(match self.lower_this(left) {
                        Err(stop) => stop,
                        // A defence: a static's `this` is no instance.
                        Ok(_) => self.refuse_kind(left),
                    })
                } else if self.may_hold_refused_class(left) {
                    // Through a refused subclass (`D.s` of a `D` refused,
                    // `inheritance`): its refusal is the root.
                    Err(self.refused_receiver_stop(node, left, true))
                } else if let Some(subclass) = self.package_subclass_named(left, member.owner) {
                    // A dependency's subclass: its own entry of the static,
                    // or the declaring class's where that gives the same
                    // (`dependency_statics`).
                    let member = self.resolved_static(member, subclass);
                    match self.refuse_dependency_static(node, member, subclass) {
                        Some(stop) => Err(stop),
                        None => Ok(Some(member)),
                    }
                } else {
                    let text = self.source_text(left);
                    let construct = format!("the class `{text}` read as a value");
                    Err(self.refuse(left, &construct))
                }
            }
        }
    }

    /// The member of the nearest class above `member`'s class along its
    /// chain that declares a member of its name and kind (a field, a
    /// method) and that every class of the union `left` is a value of
    /// extends, with `left` viewed as that class's instance (an upcast,
    /// [`Lowerer::view_as_class`]); `None` where there is no such class
    /// (`left` is no union of class instances, or of classes of no common
    /// declaring class, which the value decides: INT-065).
    pub(super) fn common_declaring_class(
        &mut self,
        access: Node,
        left: Node,
        member: ClassMember<'l>,
    ) -> Step<Option<ClassMember<'l>>> {
        let (name, is_method) = match member.kind {
            ClassMemberKind::Field(name, _) => (name, false),
            ClassMemberKind::Method(name, _) => (name, true),
            _ => return Ok(None),
        };
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return Ok(None);
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let crate::prelude::TypeData::Union(union) = &self.checker.ty(apparent).data else {
            return Ok(None);
        };
        let parts = union.union_or_intersection.types.to_vec();
        let mut next = match &member.owner.kind {
            TypeKind::Class { extends, .. } => {
                extends.as_ref().map(|extends| extends.parent.clone())
            }
            _ => None,
        };
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(mangled) = next.take() {
            if !seen.insert(mangled.clone()) {
                return Ok(None);
            }
            let Some((class, _)) = self.library.type_by_mangled(&mangled) else {
                return Ok(None);
            };
            let TypeKind::Class {
                fields,
                methods,
                extends,
                ..
            } = &class.kind
            else {
                return Ok(None);
            };
            let declared = if is_method {
                // (Called with more arguments than that class's method
                // takes, an override's own parameters: the call is of the
                // overrides, which no one method's call expresses: decided
                // by the value's class, INT-065.)
                let arguments = self.argument_count_of_call(access);
                methods
                    .get_key_value(name)
                    .filter(|(_, sig)| arguments.is_none_or(|count| count <= sig.params.len()))
                    .map(|(name, sig)| ClassMemberKind::Method(name, sig))
            } else {
                fields
                    .get_key_value(name)
                    .map(|(name, sig)| ClassMemberKind::Field(name, sig))
            };
            // (A class that declares it but that not every part extends is
            // passed for the next above, which they may all extend.)
            if let Some(kind) = declared
                && parts
                    .iter()
                    .all(|part| self.is_instance_extending(*part, class))
            {
                // A class of the script, whose declared type the view is.
                let Some(symbol) = self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(class))
                    .map(|script_type| script_type.symbol)
                else {
                    return Ok(None);
                };
                // Of a generic class, its instance the parts are.
                let Some(view) = self.class_view_of_parts(&parts, symbol) else {
                    return Ok(None);
                };
                for part in &parts {
                    self.note_global_class_of(*part);
                }
                self.view_as_class(left, view);
                return Ok(Some(ClassMember::new(class, kind)));
            }
            next = extends.as_ref().map(|extends| extends.parent.clone());
        }
        Ok(None)
    }

    /// Has the next lowering of the receiver `left` view it as an instance
    /// of a class that declares or inherits the member `symbol` of the
    /// class `owner`, where the checker's apparent type of `left` is no
    /// one class's instance: a union of instances of classes that each
    /// are `owner` or extend it (`u.m()` of a `B | C` whose `m` is `A`'s,
    /// I-328), viewed as `owner`'s instance (an upcast,
    /// [`Lowerer::view_as_class`]), whose method the back end dispatches
    /// through the vtable as JavaScript reads the value's own; or an
    /// intersection with such an instance (`x.n` of a `C & { extra?:
    /// number }`, a `this` narrowed by `instanceof`), viewed as that part
    /// ([`Lowerer::view_as_part`]). [`ClassReceiver::Other`] for any other
    /// receiver.
    pub(super) fn view_class_receiver(
        &mut self,
        left: Node,
        symbol: crate::prelude::SymbolId,
        owner: &TypeSymbol,
    ) -> Step<ClassReceiver> {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return Ok(ClassReceiver::Other);
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        match &self.checker.ty(apparent).data {
            crate::prelude::TypeData::Union(union) => {
                let parts = union.union_or_intersection.types.to_vec();
                let Some(view) = self.union_class_view(&parts, symbol, owner) else {
                    return Ok(ClassReceiver::Other);
                };
                self.view_as_class(left, view);
                Ok(ClassReceiver::Viewed)
            }
            crate::prelude::TypeData::Intersection(intersection) => {
                let parts = intersection.union_or_intersection.types.to_vec();
                // A property of a narrowed `this` held (TypeScript's `this &
                // Other & Third`): through the part that declares it at a
                // type TypeScript's read holds, as a pattern reads it
                // (`receivers`' `class_this_part`, I-476).
                let name = self.member_symbol_name(symbol);
                // (A write's part, by its writability: `class_this_part`.)
                let access = self
                    .out_of_parentheses_and_assertions(left)
                    .parent(self.ast);
                let write = crate::ast::is_assignment_target(self.ast, access);
                let fitting = match self.class_this_part(ty, &name, write) {
                    Some(super::receivers::ClassThisPart::Property(part)) => Some(part),
                    Some(super::receivers::ClassThisPart::Method(_)) | None => None,
                };
                let Some(part) = fitting.or_else(|| {
                    parts
                        .iter()
                        .copied()
                        .find(|part| self.is_instance_extending(*part, owner))
                }) else {
                    // A field a copy of an instance of `owner` holds
                    // (`Object.assign(new P(), new Q()).y`, a `P & { y:
                    // number }` whose `y` `Q` declares) is the object
                    // part's own.
                    return Ok(if self.is_field_of_copy(&parts, symbol) {
                        ClassReceiver::Own
                    } else {
                        ClassReceiver::Other
                    });
                };
                // An intersection the contract writes as one object type
                // (the class's members with the other parts', `types`)
                // holds the member as its own field, read by name; one it
                // writes as an intersection is viewed as the class's part.
                // A narrowed `this` (`this & B` of a `this instanceof B`)
                // is written as the class's instance refined: the class's
                // route reads it as it is.
                let whole = self.lower_type_at(ty, left)?;
                // (A `this` narrowed twice, `this & B & C`, is the most
                // derived class's instance, `receivers`.)
                let whole = self.most_derived_class(&whole).unwrap_or(whole);
                // (A `this` narrowed to no subclass, `"z" in this`, and a
                // value of `this & { … }`, are the class's instance
                // refined by what is no class: the instance as it is,
                // `receivers`; I-341.)
                if let Type::Refined { original, .. } = &whole
                    && let Type::ClassRef { mangled, .. } = original.peel()
                    && let Some((class, _)) = self.library.type_by_mangled(mangled)
                    && self.entry_extends(class, owner)
                {
                    return Ok(ClassReceiver::Viewed);
                }
                if let Type::ClassRef { mangled, .. } = whole.peel()
                    && let Some((class, _)) = self.library.type_by_mangled(mangled)
                    && self.entry_extends(class, owner)
                {
                    return Ok(ClassReceiver::Viewed);
                }
                if !matches!(unlabeled_intersection(&whole), Some(parts) if parts.len() > 1) {
                    return Ok(ClassReceiver::Own);
                }
                self.view_as_part(left, part);
                Ok(ClassReceiver::Viewed)
            }
            _ => Ok(ClassReceiver::Other),
        }
    }

    /// Whether an anonymous object type or a mapped type among `parts`, of an
    /// intersection, has the property `symbol`: a copy's, whose fields the
    /// class of the value copied declares, or a type over a class's instance
    /// (`C & Readonly<Set<number>>`, I-598), whose value need not be one.
    fn is_field_of_copy(
        &mut self,
        parts: &[crate::prelude::TypeId],
        symbol: crate::prelude::SymbolId,
    ) -> bool {
        let name = self.checker.sym(symbol).name;
        parts.iter().any(|&part| {
            self.checker.ty(part).object_flags.intersects(
                crate::prelude::ObjectFlags::ANONYMOUS | crate::prelude::ObjectFlags::MAPPED,
            ) && self.checker.get_property_of_type(part, &name).is_some()
        })
    }

    /// The view of a value of the union of the instances `parts` through
    /// which it reaches the member `symbol` of the class `owner`, where
    /// every part is `owner`'s instance or a subclass's: the instance of
    /// the class that declares the member (of a union's property, which
    /// the checker synthesizes, its first declaration's: `class_member`'s)
    /// that every part is (`generic_classes`' `class_view_of_parts`), each
    /// class of the global scope among the parts noted for the validator
    /// (`inheritance`). `None` where not every part extends `owner`, or no
    /// one instance holds them. The read by name and a pattern's read
    /// (`generic_classes`' `pattern_class_view`) share it.
    pub(super) fn union_class_view(
        &mut self,
        parts: &[crate::prelude::TypeId],
        symbol: crate::prelude::SymbolId,
        owner: &TypeSymbol,
    ) -> Option<crate::prelude::TypeId> {
        if !parts
            .iter()
            .all(|part| self.is_instance_extending(*part, owner))
        {
            return None;
        }
        // (Of a class the global scope renders as an interface beside a
        // value of its name, `Error`, that interface.)
        let class = match self.class_member_declaration(symbol) {
            Some((_, holder)) => self.checker.get_symbol_of_declaration(holder),
            None => {
                let declaration = self.checker.sym(symbol).declarations.first().copied()?;
                self.checker
                    .get_symbol_of_declaration(declaration.parent(self.ast))
            }
        };
        if !self.checker.is_class_symbol(class) {
            return None;
        }
        let view = self.class_view_of_parts(parts, class)?;
        for part in parts {
            self.note_global_class_of(*part);
        }
        Some(view)
    }

    /// Has the receiver of the access `node` (`u.v = 1`, a branch of
    /// `class_keys`' chain) viewed as the instance of the class that
    /// declares the property or method `symbol`, where it is no one
    /// class's instance ([`Self::view_class_receiver`]).
    pub(super) fn view_member_receiver(
        &mut self,
        node: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Step<()> {
        let Some(member) = self.class_member(symbol) else {
            return Ok(());
        };
        if !matches!(
            member.kind,
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..)
        ) {
            return Ok(());
        }
        let left = node.expression(self.ast);
        if !self.is_class_instance(left, member.owner)
            && matches!(
                self.view_class_receiver(left, symbol, member.owner)?,
                ClassReceiver::Other
            )
        {
            // A union of subclasses that each redeclare it over one
            // class's (I-333): viewed as that class's instance. (Where no
            // view applies, the write is the value's own field's, or its
            // route's refusal.)
            self.common_declaring_class(node, left, member)?;
        }
        Ok(())
    }

    /// Notes the chain of the class of the global scope whose instance
    /// `ty` is, for the validator (`inheritance`'s `note_global_chain`); a
    /// class of the script's chain is the tree's.
    pub(super) fn note_global_class_of(&mut self, ty: crate::prelude::TypeId) {
        let symbol = self.checker.ty(ty).symbol;
        if symbol.is_nil() {
            return;
        }
        let super::declared::TypeDeclaration::Declared(class, _) = self.type_declaration(symbol)
        else {
            return;
        };
        let of_script = self
            .library
            .script()
            .and_then(|script| script.of_entry(class))
            .is_some();
        if !of_script {
            self.note_global_chain(class);
        }
    }

    /// Whether `ty` is the instance of a class (a class's symbol, of the
    /// script or of the global scope) that is the class `owner` or extends
    /// it.
    pub(super) fn is_instance_extending(
        &mut self,
        ty: crate::prelude::TypeId,
        owner: &TypeSymbol,
    ) -> bool {
        // (Of an intersection, any of its classes' parts: a value of it is
        // a value of each.)
        self.instance_class_entries(ty)
            .into_iter()
            .any(|class| self.entry_extends(class, owner))
    }

    /// The entry of the class (of the script or of the global scope) whose
    /// instance `ty` is: the type's symbol is a class's (a class's `this`
    /// type's is its class's), or `ty` is an intersection with such a type
    /// (`this & { extra?: number }`, I-371: a value of it is a value of each
    /// part). `None` for any other type, and for a class of the script that
    /// was refused.
    pub(super) fn instance_class_entry(
        &mut self,
        ty: crate::prelude::TypeId,
    ) -> Option<&'l TypeSymbol> {
        self.instance_class_entries(ty).into_iter().next()
    }

    /// The entries of the classes whose instance `ty` is: its class's, or
    /// of an intersection each class's part's, where the contract writes it
    /// as a class's instance (`dispatch`'s `lowers_to_class_instance`: an
    /// intersection it writes as one object type holds the class's members
    /// as its own fields, and is no class's instance to the tree). The one
    /// criterion of the class routes (`is_instance_extending`) and of the
    /// dispatch by class (`class_reading`).
    pub(super) fn instance_class_entries(
        &mut self,
        ty: crate::prelude::TypeId,
    ) -> Vec<&'l TypeSymbol> {
        if let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(ty).data {
            let parts = intersection.union_or_intersection.types.to_vec();
            if !self.lowers_to_class_instance(ty) {
                return Vec::new();
            }
            return parts
                .into_iter()
                .filter_map(|part| self.instance_class_entry_of_symbol(part))
                .collect();
        }
        self.instance_class_entry_of_symbol(ty)
            .into_iter()
            .collect()
    }

    /// [`Self::instance_class_entry`] of a type that is no intersection.
    fn instance_class_entry_of_symbol(
        &mut self,
        ty: crate::prelude::TypeId,
    ) -> Option<&'l TypeSymbol> {
        let symbol = self.checker.ty(ty).symbol;
        self.class_of_symbol(symbol)
    }

    /// The class whose instance a value of the class or interface `symbol`
    /// is: a class's entry; a class of the global scope beside a value of
    /// its name (`RegExp`, `TextEncoder`, the `Temporal` types), which the
    /// global file renders as an interface beside a `declare var` (D-703);
    /// and a read-only view of a collection that is a class (`ReadonlyMap`,
    /// SUB-489), whose values are the class's instances and whose members
    /// are the class's. `None` for any other symbol. The one criterion of
    /// [`Self::is_class_instance`] and [`Self::instance_class_entries`].
    pub(super) fn class_of_symbol(
        &mut self,
        symbol: crate::prelude::SymbolId,
    ) -> Option<&'l TypeSymbol> {
        if symbol.is_nil()
            || !self.checker.sym(symbol).flags.intersects(
                crate::prelude::SymbolFlags::CLASS | crate::prelude::SymbolFlags::INTERFACE,
            )
        {
            return None;
        }
        let class = match self.type_declaration(symbol) {
            super::declared::TypeDeclaration::Declared(class, _) => class,
            super::declared::TypeDeclaration::View(collection) => {
                self.library.prelude_type(collection)?
            }
            super::declared::TypeDeclaration::Script
            | super::declared::TypeDeclaration::Unrendered => return None,
        };
        // The prelude's alias of such a view (`type ReadonlyMap<K, V> =
        // readonly Map<K, V>`), which the internal file declares as an
        // interface of its own: the class it views.
        let class = match &class.kind {
            TypeKind::Alias {
                ty: Type::Readonly(viewed),
                ..
            } => match &**viewed {
                Type::ClassRef { mangled, .. } => self.library.type_by_mangled(mangled)?.0,
                _ => return None,
            },
            _ => class,
        };
        matches!(class.kind, TypeKind::Class { .. }).then_some(class)
    }

    /// How many classes the class `class` extends, up its `extends` chain
    /// (each class once): a subclass is deeper than each of its bases.
    pub(super) fn class_depth(&mut self, mut class: &'l TypeSymbol) -> usize {
        let mut seen = rustc_hash::FxHashSet::default();
        let mut depth = 0usize;
        while let TypeKind::Class {
            extends: Some(extends),
            ..
        } = &class.kind
        {
            if !seen.insert(&class.mangled_name) {
                break;
            }
            match self.library.type_by_mangled(&extends.parent) {
                Some((parent, _)) => {
                    class = parent;
                    depth = depth.saturating_add(1);
                }
                None => break,
            }
        }
        depth
    }

    /// Whether the class `class` is `owner` or extends it, up its
    /// `extends` chain (each class once).
    pub(super) fn entry_extends(&mut self, mut class: &'l TypeSymbol, owner: &TypeSymbol) -> bool {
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

    /// How a value of the checker's type of `left` may be an instance of a
    /// class: a part of its apparent type's union (or the type itself), or
    /// a part of its intersection, is one.
    pub(super) fn may_hold_class_instance(&mut self, left: Node) -> Holding {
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
            if self.checker.is_class_symbol(symbol) {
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

    /// The call `node` of a method or a static method of a class named by
    /// the key of the element access `callee` of one literal type that is
    /// no string literal (`c[k]()` of a `k: "m"`, `c[1]()`, `C[k]()`): the
    /// call its property access is, with the key run where JavaScript
    /// runs it, after the receiver (an instance's, held while it runs)
    /// and before the arguments. `None` where `callee` names no such
    /// member (a string literal's key is the member route's).
    pub(super) fn lower_class_keyed_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Option<Step<(TypedExprKind, Type)>> {
        let ast = self.ast;
        let symbol = self.expression_facts(callee)?.symbol?;
        let named = self.class_member(symbol)?;
        if !matches!(
            named.kind,
            ClassMemberKind::Method(..) | ClassMemberKind::StaticMethod(..)
        ) || self.names_member_by_key(callee)
        {
            return None;
        }
        let key = match self.member_key(callee) {
            Ok(Some((_, key))) => key,
            Ok(None) => return None,
            Err(stop) => return Some(Err(stop)),
        };
        let left = callee.expression(ast);
        let member = match self.class_member_at(callee, left, symbol) {
            Ok(Some(member)) => member,
            Ok(None) => return None,
            Err(stop) => return Some(Err(stop)),
        };
        let Some(key) = key else {
            return self.lower_class_member_call(node, callee, member);
        };
        Some(match member.kind {
            // A static's class is named, with no value: the key alone runs
            // before the call.
            ClassMemberKind::StaticMethod(..) => {
                self.after_receiver_effects(node, &[key], |lowerer| {
                    lowerer
                        .lower_class_member_call(node, callee, member)
                        .unwrap_or_else(|| Err(lowerer.refuse_kind(node)))
                })
            }
            _ => {
                self.held_key(left, key);
                let call = self
                    .lower_class_member_call(node, callee, member)
                    .unwrap_or_else(|| Err(self.refuse_kind(node)));
                // A call that lowered no receiver would skip the key.
                let left_behind = self.drop_held_key();
                match call {
                    Ok(_) if left_behind => Err(self.refuse_kind(key)),
                    call => call,
                }
            }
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
                    overload: None,
                    at: self.member_name(callee),
                };
                Some(self.lower_method_call(node, left, &method))
            }
            ClassMemberKind::StaticMethod(_, sig) => {
                if let Some(thrown) = self.own_name_thrown(node, member) {
                    return Some(thrown);
                }
                // (Of a method a copy's `this` reached below the checker's,
                // at parameters the call's arguments were checked at, its
                // result viewed at the call's type, `static_copies`.)
                let view = match self.redeclared_static(
                    callee,
                    member,
                    super::static_copies::StaticUse::Call,
                ) {
                    Ok(view) => view,
                    Err(stop) => return Some(Err(stop)),
                };
                let mangled =
                    self.called_static_function(member, super::static_copies::Half::Method);
                let below = member.declared.is_some();
                Some(match view {
                    None => self.lower_static_call(node, (member.owner, mangled), sig, below),
                    // The call's result, of the method's own type, viewed at
                    // the call's (the checker's).
                    Some(_) => self.view_redeclared(node, |lowerer| {
                        let (kind, ty) =
                            lowerer.lower_static_call(node, (member.owner, mangled), sig, below)?;
                        Ok(((kind, sig.ret.clone()), ty))
                    }),
                })
            }
            // A property that holds a function, or a value of an interface
            // with a call signature (`m.f(x)` of an `f: BooleanConstructor`,
            // I-617): its value called (`calls`).
            ClassMemberKind::Field(..)
            | ClassMemberKind::StaticField(..)
            | ClassMemberKind::StaticAccessor(..) => Some(self.lower_value_call(node, callee)),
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
    /// The value runs first; the class is named, with no effect. `x
    /// instanceof Uint8Array`, of the prelude's constructor itself, is the
    /// contract's `InstanceOf` of `Type::Uint8Array` (the pinned back end's
    /// `ref.test $Uint8Array`, SUB-663), and `x instanceof Array` the
    /// prelude's `Array.isArray(x)`, the host's test of an array (which the
    /// prelude's `ArrayConstructor`, of no construct signature, makes the
    /// pin's TS2359 for now: lowered in a program with that error, I-560;
    /// INT-120, D-666). A class the host makes the objects of (`Map`,
    /// `RegExp`, a `Temporal` type) is tested as any class, at `unknown`
    /// for each of its type parameters (INT-071, D-730), and `x instanceof
    /// Object` is the value's `typeof` test (`conditions`'
    /// `lower_instance_of_object`, D-731). Any other right operand (a
    /// value that is no class) is refused: a global value that is no
    /// class (`Number`, row `class-forms`), a function or a constructor
    /// held in a variable CD-027 (b)'s (rejected for now, D-450: owner
    /// EXT-001, I-067).
    pub(super) fn lower_instance_of(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let right = super::expressions::skip_parentheses(ast, node.right(ast));
        let tested = match self.constructed_class(right) {
            Some(entry) => Tested::Class(entry),
            // A class the global scope renders as an interface beside the
            // value of its name (`RegExp`, `TextEncoder`, a `Temporal`
            // type, D-703): the value is the class's constructor, whose
            // `prototype` JavaScript tests.
            None if let Some(entry) = self.host_slot_class(right) => Tested::Class(entry),
            None if let Some(built_in) = self.built_in_constructor(right) => built_in,
            None => {
                // A class of the script whose declaration was refused is
                // that error's.
                let refused = self
                    .expression_facts(right)
                    .and_then(|facts| facts.symbol)
                    .filter(|&symbol| self.is_refused(symbol));
                if let Some(symbol) = refused {
                    return Err(self.refused_class_stop(node, symbol));
                }
                let text = self.source_text(right);
                let construct = format!("`instanceof` of the value `{text}` that is no class");
                // A value of the global scope that is no class (`x
                // instanceof Number`) is refused as it is (row
                // `class-forms`); any other value (a function, a
                // constructor held in a variable) is CD-027 (b)'s, rejected
                // for now (D-450).
                let global = crate::prelude::is_entity_name_expression(ast, right)
                    && self
                        .expression_facts(right)
                        .and_then(|facts| facts.symbol)
                        .is_some_and(|symbol| self.declared_value(symbol).is_some());
                if global {
                    return Err(self.refuse(node, &construct));
                }
                let note = "Submilli does not take `instanceof` of a value that is no class, such as a function or a constructor held in a variable (the operator's decision on CD-027 (b), owner EXT-001): test the class by its name (`x instanceof C`), or tell the values apart by a field of their own".to_string();
                return Err(self.refuse_with_note(node, &construct, note));
            }
        };
        // A left operand of primitive values alone (the pin's TS2358, by
        // its criterion, `allTypesAssignableToKind`): `false` in
        // JavaScript, and no value of an object the run-time test reads.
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
        let entry = match tested {
            Tested::Class(entry) => entry,
            Tested::Bytes => {
                let (value, _) = self.lower_expression(node.left(ast))?;
                return Ok((
                    TypedExprKind::InstanceOf {
                        value,
                        class: Type::Uint8Array,
                    },
                    Type::Boolean,
                ));
            }
            Tested::Object => return self.lower_instance_of_object(node),
            // (The value first, as JavaScript evaluates it; the global
            // `Array` has no effect.)
            Tested::Array => {
                let (value, _) = self.lower_expression(node.left(ast))?;
                let span = self.span(node)?;
                let call = self.is_array_call(node, span)?;
                return Ok((call.of(value, span), Type::Boolean));
            }
        };
        let Some(symbol) = self.expression_facts(right).and_then(|facts| facts.symbol) else {
            return Err(self.refuse_kind(node));
        };
        let symbol = self.resolved_alias(symbol);
        let used = self.outer_use_at(right);
        // (Guarded, the test is a level below the `Ternary` it stands in,
        // its value two.)
        let (value, _) = if used.is_some() {
            self.enter(node)?;
            let value = self.lower_expression(node.left(ast));
            self.leave();
            value?
        } else {
            self.lower_expression(node.left(ast))?
        };
        let mut declared = self.checker.get_declared_type_of_symbol(symbol);
        // A generic class of a package or of the global scope (`Map`): at
        // `unknown` for each of its type parameters, which name nothing
        // outside the class's own declaration (a script's class keeps its
        // own, set below).
        if !self.is_script_entry(entry) {
            let count = self
                .checker
                .ty(declared)
                .data
                .as_interface_type()
                .map_or(0, |interface| interface.type_parameters().len());
            if count > 0 {
                let unknown = vec![self.checker.unknown_type; count];
                declared = self.checker.create_type_reference(declared, &unknown);
            }
        }
        let mut class = self.lower_type_at(declared, right)?;
        let Type::ClassRef { args, .. } = &mut class else {
            return Err(self.refuse_kind(node));
        };
        // A generic class is tested whatever its type arguments, which
        // the run-time test does not read: at `unknown` for each, as
        // upstream's front end writes the class of a bare `x instanceof
        // Box` (its declared type names the class's own parameters, in
        // scope nowhere outside its body).
        for argument in args.iter_mut() {
            *argument = Type::Unknown;
        }
        self.externals.classes.insert(entry.mangled_name.clone());
        // A use of the class's outer binding that may run while the class
        // is defined: its guard read after the value (`outer_bindings`,
        // I-425).
        if let Some(used) = used {
            let span = self.span(node)?;
            self.enter(node)?;
            let test = self.push_expr(
                TypedExprKind::InstanceOf { value, class },
                span,
                Type::Boolean,
            );
            self.leave();
            return self.guard_outer_instance_of(node, &used, test?);
        }
        Ok((TypedExprKind::InstanceOf { value, class }, Type::Boolean))
    }

    /// What the right operand `right` of an `instanceof` tests where it
    /// names the prelude's `Uint8Array` or `Array` constructor itself
    /// (through an import's alias too): JavaScript tests the value's
    /// prototype chain for the constructor's `prototype`, which only the
    /// prelude's byte arrays reach, and the host's arrays (a regex match
    /// array too), which `Array.isArray` tells. A value of the
    /// constructor's interface held elsewhere (a parameter, a local) may be
    /// another object of its shape, whose test that is not.
    fn built_in_constructor(&mut self, right: Node) -> Option<Tested<'static>> {
        if !crate::prelude::is_entity_name_expression(self.ast, right) {
            return None;
        }
        let symbol = self
            .expression_facts(right)
            .and_then(|facts| facts.symbol)?;
        let value = self.declared_value(symbol)?;
        if value.mangled_name == submilli_front_end::mangle::prelude("Uint8Array") {
            Some(Tested::Bytes)
        } else if value.mangled_name == submilli_front_end::mangle::prelude("Array") {
            Some(Tested::Array)
        } else if value.mangled_name == submilli_front_end::mangle::prelude("Object") {
            Some(Tested::Object)
        } else {
            None
        }
    }
}

/// What an `instanceof` tests ([`Lowerer::lower_instance_of`]).
enum Tested<'l> {
    /// The instances of a class, the contract's `InstanceOf` of it.
    Class(&'l TypeSymbol),
    /// The prelude's byte arrays: `InstanceOf` of `Type::Uint8Array`.
    Bytes,
    /// The host's arrays: `Array.isArray`.
    Array,
    /// Every object and function: the value's `typeof`
    /// (`conditions`' `lower_instance_of_object`).
    Object,
}

impl Lowerer<'_, '_> {
    /// Refuses the store `node` of the property `name` of a value of
    /// `receiver_ty`, an instance of a class of the script, where the class
    /// declares no property `name` to write: a member it does not declare
    /// that is no member of every object (`Object`'s interface), or a
    /// property of a getter alone (the pin's TS2540, which covers the
    /// refusal: JavaScript throws a `TypeError`). A member of every
    /// object written (`c.toString = f`), and a method of an instance of a
    /// class of the global scope (`e.toString = f` of an `Error`), give the
    /// instance an own property over the prototype's member, as
    /// JavaScript's write does (CD-022 (2)): noted for the validator.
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
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol);
        // The nearest class along the chain that declares the property
        // (`inheritance`).
        let construct = match self.class_declaring_property(mangled, name) {
            // A method of the class or of a class it extends.
            None if self.class_declares_method(mangled, name) => return Ok(()),
            None if symbol.is_some_and(|symbol| self.is_object_symbol(symbol)) =>
            {
                self.externals
                    .own_properties
                    .insert((mangled.clone(), name.to_string()));
                return Ok(());
            }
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

    /// The refusal of the write `node` (`C.nope = 1`, `C["nope"] = 1`) of a
    /// member that no class declares, through a class named
    /// (`names_class`): JavaScript gives the class an own property (D-427),
    /// at the access, which the pin's TS2339 at its name covers.
    pub(super) fn refuse_undeclared_static_write(&mut self, node: Node) -> Stop {
        let ast = self.ast;
        if self.is_of_refused_class(node.expression(ast)) {
            return self.refused_elsewhere();
        }
        let text = self.source_text(node);
        let construct = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                let name = crate::sources::literal_text(node.name(ast).text(ast));
                format!("the static member `{name}` that no class declares, written as `{text}`")
            }
            _ => format!("the static member that no class declares, written as `{text}`"),
        };
        self.refuse(node, &construct)
    }

    /// Notes, for the validator, the property `name` of an instance of a
    /// class of `receiver_ty` written (`inheritance`): one a class of the
    /// global scope that the class extends declares is admitted by it.
    pub(super) fn note_class_field(&mut self, receiver_ty: &Type, name: &str) {
        // (By the classes the validator's `field_of` reads: of a type
        // parameter's value refined by its bound's class too, `T extends
        // Set<number>`, as the field read notes them.)
        for mangled in field_classes(receiver_ty) {
            self.externals
                .class_fields
                .insert((mangled.clone(), name.to_string()));
        }
    }

    /// The refusal of the static field or auto-accessor named by `name`,
    /// which has no initializer: row `static-field-init`'s error at the
    /// name is its root (O-08), and the root of every use of the class,
    /// which is refused for it (no error covers a part of the class alone).
    fn refuse_static_without_value(&mut self, name: Node, construct: &str) -> Stop {
        match self.is_reported_at_node(name) {
            Ok(true) => self.refused_elsewhere(),
            Ok(false) => self.refuse(name, construct),
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// Whether `symbol` is an optional static field the caller declares,
    /// which row `static-field-init` (O-08) rejects at its declaration.
    fn is_reported_optional_static(&self, symbol: crate::prelude::SymbolId) -> bool {
        let ast = self.ast;
        self.has_errors()
            && self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .any(|declaration| {
                    declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                        && declaration.question_token(ast).is_some()
                        && self.library.file_of(ast, *declaration).is_none()
                })
    }

    /// The refusal of the class named by `node` (`C`), read as the
    /// receiver of its own static member (`C.sm`, `C[k]`), by what the
    /// access does: the class routes read, call and write a static with
    /// its class named (`static_named`, `class_keys`), so such a receiver
    /// is read only where a static method is written (as a target of any
    /// form, of a method no write the walk found names: `static_shadows`),
    /// a static deleted (`delete C.s`: row `static-field-init`, O-08 with
    /// O-77, D-428, whose error at the field covers it), or a static field through a subclass that
    /// has no own property of it (none: `static_shadows` notes each such
    /// write; a static field by a key that is no literal on a route that
    /// lowers its class as a value, which none does, is named so too).
    /// `None` where the class is no such receiver (`const K = C`, row
    /// `class-values`).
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
        // the base's: the subclass's own property's (`static_shadows`), so
        // a defence here.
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
            ClassMemberKind::StaticField(..)
                if deleted && self.is_reported_optional_static(symbol) =>
            {
                return Some(self.refused_elsewhere());
            }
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

    /// Refuses the write `node` of the member `symbol` where it is a
    /// static method of a class (`C.sm = f`), which a write names and so
    /// holds in a static field (`static_shadows`): a defence. An
    /// instance's method written (`c.m = f`) gives the instance an own
    /// property over the prototype's method, as JavaScript's does, the
    /// write of its name (CD-022 (2)).
    pub(super) fn refuse_class_method_write(
        &mut self,
        node: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Step<()> {
        if self.is_member_of_refused_class(symbol) {
            return Err(self.refused_member_stop(node, node.expression(self.ast), symbol));
        }
        let Some(member) = self.class_member(symbol) else {
            return Ok(());
        };
        let class = member.owner.name.clone();
        let construct = match member.kind {
            ClassMemberKind::StaticMethod(method, _) => {
                format!("the static method `{class}.{method}` written")
            }
            ClassMemberKind::Method(..)
            | ClassMemberKind::Field(..)
            | ClassMemberKind::StaticField(..)
            | ClassMemberKind::StaticAccessor(..) => return Ok(()),
        };
        Err(self.refuse(node, &construct))
    }
}

/// How a static of a class that is no global named by its name is written
/// (`Lowerer::static_written`).
pub(super) enum StaticWritten {
    /// A static field by a key that is no literal (`C[k]` of a `k: "s"`):
    /// its global, the key held before (`member_writes`).
    Global {
        ident: submilli_front_end::Ident,
        mangled: MangledName,
        target_ty: Type,
    },
    /// A static accessor's property: its setter's call.
    Setter { mangled: MangledName },
    /// A write JavaScript rejects at run time: `throw new
    /// TypeError(message)` after the value (a base's field written through
    /// `super` on a class with an accessor of the name of its own, or a
    /// copy's write of a static the running class redeclares as a getter
    /// alone, I-352). A write of a class's own `name` or `length` uses the
    /// class of the instance type `used` before it throws
    /// (`class_own_names`).
    Throws { message: String, used: Option<Type> },
}

impl<'l> Lowerer<'l, '_> {
    /// The static member of a class that the access `node` names through
    /// its class (or a subclass, the `this` of a static member, or `super`
    /// in a static member, `static_through`), as reached through it.
    fn static_named(&mut self, node: Node) -> Option<ClassMember<'l>> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return None;
        }
        let symbol = self.expression_facts(node)?.symbol?;
        let member = self.class_member(symbol)?;
        if !member.is_static() {
            return None;
        }
        self.static_through(node.expression(ast), member)
    }

    /// The static `member` as the receiver `left` of a write of it reaches
    /// it, reached through the class `left` names (`ClassMember::runs_on`):
    /// through its class, a subclass or the `this` of a static member, the
    /// static of its name nearest to that class (`resolved_static`);
    /// through `super` in a static member, of a static field the running
    /// class's own property (JavaScript's `[[Set]]` from the base's
    /// prototype writes its receiver's own: the class's own field, or its
    /// own property over the field, `static_shadows`; with neither, the
    /// field itself, refused where it is written), of an accessor's
    /// property the base's accessor, its setter run on the running class.
    /// `None` where `left` names no class.
    fn static_through(&mut self, left: Node, member: ClassMember<'l>) -> Option<ClassMember<'l>> {
        let ast = self.ast;
        if skip_parentheses_and_assertions(ast, left).kind(ast) == SyntaxKind::SuperKeyword {
            let running = self.running_class()?;
            // (Reached through it already: as it is.)
            if member.owner.mangled_name == running.mangled_name
                || member
                    .runs_on
                    .is_some_and(|on| on.mangled_name == running.mangled_name)
            {
                return Some(member.reached_through(running));
            }
            if let ClassMemberKind::StaticField(..) = member.kind
                && let Some(own) = self.own_static(running, member.name())
                && matches!(
                    own.kind,
                    ClassMemberKind::StaticField(..) | ClassMemberKind::StaticAccessor(..)
                )
                && (matches!(own.kind, ClassMemberKind::StaticField(..))
                    || self.is_static_shadow(running, member.name()))
            {
                // (At the base's types, which the write was checked at:
                // the running class's own field may be narrower.)
                return Some(ClassMember {
                    declared: Some((member.owner, member.kind)),
                    ..own.reached_through(running)
                });
            }
            // (Of a dependency's class, what its subclass lists: an
            // accessor's half, over the checker's field too,
            // `dependency_statics`.)
            return Some(self.static_of_base(member).reached_through(running));
        }
        let named = match self.static_receiver_class(left, member.owner) {
            Some(named) => named,
            None => self.package_subclass_named(left, member.owner)?,
        };
        Some(self.resolved_static(member, named))
    }

    /// The function that defines the own property `member` of its class
    /// over a static accessor it inherits (`ShadowOver::Accessor`), where
    /// `member` is one.
    pub(super) fn shadow_define(&self, member: ClassMember<'l>) -> Option<MangledName> {
        let (_, shadow) = self
            .library
            .script()?
            .of_entry(member.owner)?
            .static_shadow(member.name())?;
        match &shadow.over {
            super::declarations::ShadowOver::Accessor { define, .. } => Some(define.clone()),
            super::declarations::ShadowOver::Field | super::declarations::ShadowOver::Own => None,
        }
    }

    /// Whether the class `class` has an own property named `name` over a
    /// static field it inherits (`static_shadows`).
    fn is_static_shadow(&self, class: &TypeSymbol, name: &str) -> bool {
        self.library
            .script()
            .and_then(|script| script.of_entry(class))
            .is_some_and(|script_type| script_type.static_shadow(name).is_some())
    }

    /// The class `left` names where it is the class `owner` or a class of
    /// the script that extends it: by its name (in parentheses or under
    /// `!` too), or as the `this` of its static block or static field's
    /// initializer (`receivers`).
    pub(super) fn static_receiver_class(
        &mut self,
        left: Node,
        owner: &TypeSymbol,
    ) -> Option<&'l TypeSymbol> {
        if let Some(named) = self.named_class_extending(left, owner) {
            return Some(named);
        }
        let named = self.static_this_class(left)?;
        self.class_extending(named, owner)
    }

    /// Whether the target `node` is a static that `member_writes` writes
    /// ([`Self::static_written`]): a static accessor's property, or a
    /// static field of its own class by a key that is no literal (one
    /// by its name or a literal key is its global's, a name's write,
    /// `static_field_target`), or a static field through a subclass
    /// (refused there).
    pub(super) fn is_static_written(&mut self, node: Node) -> bool {
        self.static_written_member(node).is_some()
    }

    /// The static member the target `node` writes where `member_writes`
    /// writes it ([`Self::is_static_written`]).
    fn static_written_member(&mut self, node: Node) -> Option<ClassMember<'l>> {
        let ast = self.ast;
        let member = self.static_named(node)?;
        let through_super = skip_parentheses_and_assertions(ast, node.expression(ast)).kind(ast)
            == SyntaxKind::SuperKeyword;
        let written = match member.kind {
            // One a copy's `this` reached below the checker's, of any
            // kind (`static_member_written` takes it or refuses it).
            _ if member.declared.is_some() => true,
            // An own property's, which its setter writes inside its class's
            // body (`own_shadow_setter`, I-423).
            ClassMemberKind::StaticField(field, _)
                if !through_super
                    && self.own_shadow_setter(node, member.owner, field).is_some() =>
            {
                true
            }
            ClassMemberKind::StaticAccessor(..) => true,
            // Through `super`, whose receiver is no class's name: its
            // global, of the running class's own field.
            ClassMemberKind::StaticField(..) if through_super => true,
            // Through a subclass, to be refused (`static_member_written`).
            ClassMemberKind::StaticField(..)
                if member
                    .runs_on
                    .is_some_and(|named| named.mangled_name != member.owner.mangled_name) =>
            {
                true
            }
            ClassMemberKind::StaticField(..) => {
                node.kind(ast) == SyntaxKind::ElementAccessExpression
                    && !crate::element_keys::is_literal_key(ast, node.argument_expression(ast))
            }
            _ => false,
        };
        written.then_some(member)
    }

    /// How the target `node` is written where it is a static that
    /// `member_writes` writes ([`Self::is_static_written`]); `None` for any
    /// other target.
    pub(super) fn static_written(&mut self, node: Node) -> Step<Option<StaticWritten>> {
        let Some(member) = self.static_written_member(node) else {
            return Ok(None);
        };
        let at = match node.kind(self.ast) {
            SyntaxKind::ElementAccessExpression => node.argument_expression(self.ast),
            _ => node.name(self.ast),
        };
        let name = self.member_ident_at(member, at)?;
        self.static_member_written(node, member, &name)
    }

    /// The name of the static `member` as an `Ident` at `at`.
    fn member_ident_at(
        &mut self,
        member: ClassMember<'l>,
        at: Node,
    ) -> Step<submilli_front_end::Ident> {
        let name = match member.kind {
            ClassMemberKind::Field(name, _)
            | ClassMemberKind::Method(name, _)
            | ClassMemberKind::StaticField(name, _)
            | ClassMemberKind::StaticMethod(name, _)
            | ClassMemberKind::StaticAccessor(name, _) => name,
        };
        Ok(submilli_front_end::Ident {
            name: name.to_string(),
            span: self.span(at)?,
        })
    }

    /// How the target `node` writes the static `member` of its class named
    /// `name` (at the key or the name), named through the class or the
    /// class a static's `this` is (`None` for an instance's member): a
    /// static field's global, of its own class, or through a subclass its
    /// own property's setter (`static_shadows`);
    /// a static accessor's setter (one of no setter, the pin's TS2540,
    /// throws a `TypeError` in JavaScript),
    /// through a subclass too, which JavaScript's setter is called for. A
    /// static method a write names is a static field (`static_shadows`).
    pub(super) fn static_member_written(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
        name: &submilli_front_end::Ident,
    ) -> Step<Option<StaticWritten>> {
        if !member.is_static() {
            return Ok(None);
        }
        let left = node.expression(self.ast);
        // Through a class with an own property over it, that property's
        // setter (`static_shadows`); a static accessor's setter that the
        // class has a copy of, the copy's (`static_copies`).
        let Some(member) = self.static_through(left, member) else {
            return Err(self.refuse_kind(node));
        };
        let Some(named) = member.runs_on else {
            return Err(self.refuse_kind(node));
        };
        // (Through `super` in a held static method: the class it runs on's
        // own field or own property over the field, `static_through`'s
        // member of that class, or a setter that reads `this` of it,
        // `static_copies`.)
        let through_super = skip_parentheses_and_assertions(self.ast, left).kind(self.ast)
            == SyntaxKind::SuperKeyword;
        if through_super
            && (named.mangled_name == member.owner.mangled_name
                || self.is_copy(member, super::static_copies::Half::Setter))
            && let Some(stop) = self.refuse_held_super(node)
        {
            return Err(stop);
        }
        if let Some(message) = self.own_name_write(member, through_super) {
            let used = self.class_named_before(node, named)?;
            return Ok(Some(StaticWritten::Throws { message, used }));
        }
        // (Of a static a copy's `this` reached below the checker's, at the
        // type the written value was checked at, `static_copies`.)
        self.redeclared_static(node, member, super::static_copies::StaticUse::Write)?;
        let owner = &member.owner.name;
        let class = &member.owner.mangled_name;
        let through = named.mangled_name != member.owner.mangled_name;
        match member.kind {
            ClassMemberKind::StaticAccessor(property, accessor) => {
                if accessor.setter.is_none() {
                    // A copy's write reaching the running class's getter
                    // alone (TypeScript checked it at the base's field):
                    // JavaScript throws a `TypeError` in the strict code a
                    // class is, after the value (I-352).
                    if member.declared.is_some() {
                        return Ok(Some(StaticWritten::Throws {
                            message: format!(
                                "Cannot set property {property} of class {owner} which has only a getter"
                            ),
                            used: None,
                        }));
                    }
                    let construct = format!(
                        "the static accessor `{owner}.{property}` that only a getter declares, written"
                    );
                    return Err(self.refuse(node, &construct));
                }
                // Through `super`, the running class's own property over an
                // accessor it inherits: defined (`static_shadows`), not
                // written through the accessor's setter.
                if through_super && let Some(define) = self.shadow_define(member) {
                    return Ok(Some(StaticWritten::Setter { mangled: define }));
                }
                if through {
                    self.note_static_receiver(node, member, named)?;
                }
                Ok(Some(StaticWritten::Setter {
                    mangled: self
                        .called_static_function(member, super::static_copies::Half::Setter),
                }))
            }
            ClassMemberKind::StaticField(field, sig) => {
                // Inside its class's body, an own property its class's code
                // may write before the field's initializer has run: its
                // setter (I-423).
                if !through_super
                    && !through
                    && let Some(mangled) = self.own_shadow_setter(node, member.owner, field)
                {
                    return Ok(Some(StaticWritten::Setter { mangled }));
                }
                // Through `super`, of a class that has a static accessor of
                // the name of its own: JavaScript's `[[Set]]` from the base's
                // field cannot define the receiver's own property over its
                // accessor, and throws a `TypeError` in the strict code a
                // class is (I-352). (Its own field, a method a write names,
                // held as a field, and an own property over what it
                // inherits are its own static, `static_through`.)
                if through && through_super {
                    if let Some(own) = self.own_static(named, field)
                        && let ClassMemberKind::StaticAccessor(..) = own.kind
                    {
                        return Ok(Some(StaticWritten::Throws {
                            message: format!("Cannot redefine property: {field}"),
                            used: None,
                        }));
                    }
                    // Below an accessor of no getter, the class's own
                    // property, read before the write (by a copy's `this`,
                    // which the checker types at the base's field), is
                    // JavaScript's `undefined` at the field's type, which no
                    // own property holds: refused, which the rule of row
                    // `super-write-below-setter` rejects at the setter's
                    // name (O-166, with O-156 and O-159 over a getter,
                    // `class_rules`), its error covering the refusal.
                    if let Some(parent) = self.parent_class(named)
                        && let Some(nearest) = self.declared_static_along(parent, field)
                        && let ClassMemberKind::StaticAccessor(property, accessor) = nearest.kind
                        && accessor.getter.is_none()
                    {
                        if self.is_rejected_static_setter(nearest.owner, property)? {
                            return Err(self.refused_elsewhere());
                        }
                        let construct = format!(
                            "the static field `{owner}.{field}` written through `super` in a static member run on the class `{}`, below the static accessor `{}.{property}` of no getter",
                            named.name, nearest.owner.name
                        );
                        let note = format!(
                            "the write gives `{}` an own property `{field}`, which a read before it gives as `undefined` (the accessor has no getter), typed `{owner}.{field}`'s by a copy's `this`: TypeScript's unsoundness, row `super-write-below-setter` (O-166): declare a getter beside the setter",
                            named.name
                        );
                        return Err(self.refuse_with_note(node, &construct, note));
                    }
                    // A defence: the walk gives every class the member runs
                    // on that has none of its own an own property.
                    return Err(self.refuse_kind(node));
                }
                if through {
                    let construct = format!(
                        "the static field `{owner}.{field}` written through the class `{}`",
                        named.name
                    );
                    return Err(self.refuse(node, &construct));
                }
                Ok(Some(StaticWritten::Global {
                    ident: submilli_front_end::Ident {
                        name: format!("{owner}.{field}"),
                        span: name.span,
                    },
                    mangled: submilli_front_end::mangle::static_member(class, field),
                    target_ty: submilli_front_end::ObjectField::widen_optional(
                        sig.optional,
                        sig.ty.clone(),
                    ),
                }))
            }
            // A defence: a method a copy's write reaches on the class it
            // runs on is held in a static field (`static_shadows`'
            // `is_written_static_method`).
            ClassMemberKind::StaticMethod(..) if member.declared.is_some() => {
                Err(self.refuse_kind(node))
            }
            ClassMemberKind::StaticMethod(method, _) => {
                let construct = format!("the static method `{owner}.{method}` written");
                Err(self.refuse(node, &construct))
            }
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => Ok(None),
        }
    }

    /// Whether `node` names a class as [`Self::names_class`] does, or a
    /// class by an import (whose symbol is the import's alias): a class of
    /// the global scope (`import { C } from "p"`), or a class of another
    /// module of the package (`import { C } from "./m"`): the receiver of
    /// its statics,
    /// which a search under a placeholder (`expressions`' `search_under`)
    /// searches, not walks as a value (the walk reads no package's class
    /// as a value), and through which a static no class declares is
    /// written (`elements`).
    pub(super) fn names_class_searched(&mut self, node: Node) -> bool {
        if self.names_class(node) {
            return true;
        }
        let node = skip_parentheses_and_assertions(self.ast, node);
        if node.kind(self.ast) != SyntaxKind::Identifier || !self.is_class_constructor(node) {
            return false;
        }
        let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return false;
        };
        let resolved = self.resolved_alias(symbol);
        resolved != symbol
            && self
                .checker
                .sym(resolved)
                .flags
                .intersects(crate::prelude::SymbolFlags::CLASS)
    }

    /// Whether `node` names a class with no value of its own (its name, in
    /// parentheses or under `!` too, or the `this` of its static block or
    /// static field's initializer): the receiver of its statics.
    pub(super) fn names_class(&mut self, node: Node) -> bool {
        if self.static_this_class(node).is_some() {
            return true;
        }
        let node = skip_parentheses_and_assertions(self.ast, node);
        node.kind(self.ast) == SyntaxKind::Identifier
            && self.is_class_constructor(node)
            && self
                .expression_facts(node)
                .and_then(|facts| facts.symbol)
                .is_some_and(|symbol| {
                    self.checker
                        .sym(symbol)
                        .flags
                        .intersects(crate::prelude::SymbolFlags::CLASS)
                })
    }

    /// The statement that writes the value held in `assigned` to the
    /// static `written` that the target `target` is, at `span` (the
    /// write's), after `member_writes` held the target's key: the global's
    /// `AssignGlobal`, or the setter's `Call` at the access (a level below
    /// the statement, its argument two).
    pub(super) fn write_static(
        &mut self,
        target: Node,
        written: StaticWritten,
        assigned: &super::dispatch::Temporary,
        span: submilli_front_end::Span,
    ) -> Step<submilli_front_end::StmtId> {
        use submilli_front_end::typed_ast::TypedStmtKind;
        match written {
            StaticWritten::Global {
                ident,
                mangled,
                target_ty,
            } => {
                self.enter(target)?;
                let value = self.read_temporary(span, assigned);
                self.leave();
                self.push_stmt(
                    TypedStmtKind::AssignGlobal {
                        ident,
                        mangled,
                        target_ty,
                        value: value?,
                    },
                    span,
                )
            }
            // (The value is held: JavaScript evaluates it before the write
            // throws.)
            StaticWritten::Throws { message, used } => {
                self.throw_error_after(target, "TypeError", message, used)
            }
            StaticWritten::Setter { mangled } => {
                let at = self.span(target)?;
                self.enter(target)?;
                let call = self
                    .enter(target)
                    .and_then(|()| {
                        let value = self.read_temporary(span, assigned);
                        self.leave();
                        value
                    })
                    .and_then(|value| {
                        self.push_expr(
                            TypedExprKind::Call {
                                mangled,
                                args: vec![value],
                                type_predicate: None,
                            },
                            at,
                            Type::Void,
                        )
                    });
                self.leave();
                self.push_stmt(TypedStmtKind::Expr(call?), span)
            }
        }
    }
}

impl Lowerer<'_, '_> {
    /// Of the reference `node`, where it is a static field of a class of
    /// the script named through the class (`C.x`, or by a literal key,
    /// `C["x"]`): its global's mangled name, its type and its name
    /// (`C.x`), which a write of it writes as a global's (`assignments`).
    pub(super) fn static_field_target(
        &mut self,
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
        // (A static method a write names is held in a static field,
        // `static_shadows`.)
        let field = match declaration.kind(ast) {
            // (An auto-accessor is a static accessor.)
            SyntaxKind::PropertyDeclaration => {
                !super::auto_accessors::is_auto_accessor(ast, declaration)
            }
            // A bodyless optional static method is a static field, and so
            // is one a write names (`static_shadows`).
            SyntaxKind::MethodDeclaration => {
                is_method_signature(ast, declaration) || self.is_written_static_method(declaration)
            }
            _ => false,
        };
        if !field
            || !declaration
                .modifier_flags(ast)
                .intersects(ModifierFlags::STATIC)
        {
            return None;
        }
        let holder = declaration.parent(ast);
        let Some(mut script_type) = self
            .library
            .script()
            .and_then(|script| script.of_declaration(holder))
        else {
            return self.package_static_field_target(node, symbol, holder, at);
        };
        // A class refused after its entry was built declares no global:
        // the write is the member route's, which roots it at the refusal.
        if script_type.is_refused() {
            return None;
        }
        let mut entry = script_type.built()?;
        let name = self.member_symbol_name(symbol);
        // Named through the class, with no value of its own, or through
        // the `this` of its own static member (`receivers`): of a copy
        // that runs on a class that declares a static field of the name
        // below the one the checker read, that class's (`static_copies`).
        let left = skip_parentheses_and_assertions(ast, node.expression(ast));
        let mut through_this = false;
        if let Some(named) = self.static_this_class(left) {
            // A private static is its declaring class's alone: through the
            // `this` of another class, JavaScript throws (the member
            // route's, `private_names`).
            if is_private_name_member(ast, declaration) && named.mangled_name != entry.mangled_name
            {
                return None;
            }
            if named.mangled_name != entry.mangled_name
                && let Some(member) = self.class_member(symbol)
                && let resolved = self.resolved_static(member, named)
                && resolved.owner.mangled_name == named.mangled_name
                && let ClassMemberKind::StaticField(..) = resolved.kind
                && resolved.declared.is_some_and(|(_, declared)| {
                    super::static_copies::same_write_type(resolved.kind, declared)
                })
                && let Some(running) = self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(named))
            {
                script_type = running;
                entry = named;
            }
            through_this = named.mangled_name == entry.mangled_name;
        }
        let TypeKind::Class { static_fields, .. } = &entry.kind else {
            return None;
        };
        let sig = static_fields.get(&name)?;
        // (An own property its setter writes, `own_shadow_setter`: the
        // member route's.)
        if self.own_shadow_setter(node, entry, &name).is_some() {
            return None;
        }
        if !through_this {
            let named = self.expression_facts(left)?.symbol?;
            if (left.kind(ast) != SyntaxKind::Identifier && !self.is_own_namespace_name(left))
                || named != script_type.symbol
                || self
                    .checker
                    .sym(named)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::ALIAS)
            {
                return None;
            }
        }
        Some((
            submilli_front_end::mangle::static_member(&entry.mangled_name, &name),
            submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone()),
            format!("{}.{name}", script_type.name()),
            at,
        ))
    }

    /// [`Self::static_field_target`] of a static field `symbol` of a
    /// package's class (the class declaration `holder` of the global
    /// scope) named through the class itself, by its import or its own
    /// name: the global the package exports under its own name, which the
    /// tree names as one of the global scope (INT-007). Through a subclass
    /// (`D.x` of a `D extends C`), JavaScript's write gives the subclass an
    /// own property: the member route's.
    fn package_static_field_target(
        &mut self,
        node: Node,
        symbol: crate::prelude::SymbolId,
        holder: Node,
        at: Node,
    ) -> Option<(MangledName, Type, String, Node)> {
        let ast = self.ast;
        let member = self.class_member(symbol)?;
        if !matches!(member.kind, ClassMemberKind::StaticField(..)) {
            return None;
        }
        let left = skip_parentheses_and_assertions(ast, node.expression(ast));
        if left.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let named = self.symbol_at(left);
        let named = self.resolved_alias(named);
        let class = self.checker.get_symbol_of_declaration(holder);
        if !named.is_some() {
            return None;
        }
        // Through a subclass, only the field its package lists as its own
        // (a `readonly` one, whose write is the pin's TS2540).
        let member = if named == class {
            member
        } else {
            let subclass = self.package_subclass_named(left, member.owner)?;
            self.resolved_static(member, subclass)
        };
        let ClassMemberKind::StaticField(field, sig) = member.kind else {
            return None;
        };
        if member
            .runs_on
            .is_some_and(|on| on.mangled_name != member.owner.mangled_name)
        {
            return None;
        }
        let mangled = submilli_front_end::mangle::static_member(&member.owner.mangled_name, field);
        self.externals.values.insert(mangled.clone());
        // (One the caller's code can rebind, as a read of it records,
        // INT-008.)
        if !sig.readonly {
            self.typed_ast
                .rebindable_globals
                .entry(mangled.clone())
                .or_insert_with(|| format!("{}.{field}", member.owner.name));
        }
        Some((
            mangled,
            submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone()),
            format!("{}.{field}", member.owner.name),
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

    /// Whether the class `mangled`, or a class it extends, declares the
    /// method `name`.
    pub(super) fn class_declares_method(&mut self, mangled: &MangledName, name: &str) -> bool {
        let mut next = Some(mangled.clone());
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(mangled) = next.take() {
            if !seen.insert(mangled.clone()) {
                return false;
            }
            let Some((entry, _)) = self.library.type_by_mangled(&mangled) else {
                return false;
            };
            let TypeKind::Class {
                methods, extends, ..
            } = &entry.kind
            else {
                return false;
            };
            if methods.contains_key(name) {
                return true;
            }
            next = extends.as_ref().map(|extends| extends.parent.clone());
        }
        false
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
            crate::sources::literal_text(name.text(ast))
        )
    }
}

/// Whether the computed name `name` (`[…]`) is a literal's, which names its
/// member with no effect, by the name JavaScript gives it: a string, a
/// template of no substitution, a number, or a negative number (`[-1]`;
/// not `[-0]` nor `[+1]`, which the pin's binder names otherwise). A name
/// of an expression JavaScript evaluates where the class is defined
/// (`[k]`, `[o.k]`) is not.
fn is_literal_name(ast: &crate::ast::Ast, name: Node) -> bool {
    let expression = super::expressions::skip_parentheses(ast, name.expression(ast));
    match expression.kind(ast) {
        SyntaxKind::StringLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::NumericLiteral => true,
        // The pin names a signed one by its operator's text and the
        // number's (`binder.go`, `GetPropertyNameForPropertyNameNode`):
        // `[-1]` is JavaScript's `"-1"`, but `[+1]` is the pin's `"+1"`
        // and JavaScript's `"1"`, and `[-0]` the pin's `"-0"` and
        // JavaScript's `"0"`: no such name.
        SyntaxKind::PrefixUnaryExpression => {
            let operand = expression.operand(ast);
            operand.kind(ast) == SyntaxKind::NumericLiteral
                && expression.operator(ast) == SyntaxKind::MinusToken
                && crate::sources::literal_text(operand.text(ast)) != "0"
        }
        _ => false,
    }
}

/// Whether the method or accessor `member` is the contract's abstract
/// member (CD-030, `abstract_member`): `abstract` and of no body, which
/// defines nothing on the prototype. One with a body (the pin's TS1245)
/// is a member the prototype has, as JavaScript's class has it.
pub(super) fn is_abstract_member_declaration(ast: &crate::ast::Ast, member: Node) -> bool {
    member
        .modifier_flags(ast)
        .intersects(ModifierFlags::ABSTRACT)
        && member.body(ast).is_nil()
}

/// Whether the class `declaration` declares an overload's signature: a
/// method's or a constructor's of no body, neither abstract nor a bodyless
/// optional method ([`is_method_signature`]).
fn has_overload_signature(ast: &crate::ast::Ast, declaration: Node) -> bool {
    declaration.members(ast).iter().any(|member| {
        matches!(
            member.kind(ast),
            SyntaxKind::MethodDeclaration | SyntaxKind::Constructor
        ) && member.body(ast).is_nil()
            && !member
                .modifier_flags(ast)
                .intersects(ModifierFlags::ABSTRACT)
            && !is_method_signature(ast, member)
    })
}

/// Whether the method declaration `member` is a bodyless optional one
/// (`m?(): T;`, an abstract one too, `abstract m?(): T;`, which the
/// contract reads as no abstract member, CD-030), which declares a
/// property of the method's type and defines nothing.
pub(super) fn is_method_signature(ast: &crate::ast::Ast, member: Node) -> bool {
    member.kind(ast) == SyntaxKind::MethodDeclaration
        && member.question_token(ast).is_some()
        && member.body(ast).is_nil()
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

/// The method `method` of the class `class` read as a value, as a refusal names
/// it.
fn class_method_value(class: &str, method: &str) -> String {
    format!("the method `{method}` of the class `{class}` read as a value")
}

/// The note of the STC0025 error of a class's method read as a value,
/// JavaScript's unbound method (D-433; owner EXT-001).
pub(super) fn unbound_method_note() -> String {
    "JavaScript reads a method off its object unbound: a call of it runs the method on the \
     receiver the call gives (with none, `this` is `undefined`), which the runtime's typed AST \
     has no form for yet (as the operator's decision on CD-020, owner EXT-001); call the method \
     where it is read, or pass an arrow function that calls it on its object \
     (`(x) => c.m(x)`)"
        .to_string()
}

/// Whether the operator `operator` gives its target the value on its right.
fn is_giving(operator: SyntaxKind) -> bool {
    matches!(
        operator,
        SyntaxKind::EqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken
    )
}
