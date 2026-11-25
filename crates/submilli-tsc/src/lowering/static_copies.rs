//! A static method's or accessor's body for each class it runs on
//! (INT-069, D-429, D-435).
//!
//! JavaScript runs a static method or accessor with `this` the class it is
//! called through: `D.m()` runs `B`'s `m` with `this` `D`, and so do
//! `this.m()` of a static member that runs on `D`, and `super.m()` of a
//! static of `D`. Upstream's contract has each static method as one
//! function of its class (`<class>#static#<key>`), with no class as a
//! value, so a body that reads `this` (`this.s`, `this.k()`, `this.s =
//! v`) or passes it on through `super` (`super.m()`, `super.p`, `super.s =
//! v`) can mean one class in each function of the tree. Where a class of
//! the script has subclasses in it, each of its static methods and
//! accessors' halves that reads `this` so
//! (`class_rules::reads_this_of_its_own`) has a copy in each of them: a
//! static method of the subclass (listed with its statics under a key
//! apart from every other: a method's own key with `#<copy>` after it, an
//! accessor's half's `<p>#<copy>#<get>` or `#<set>`),
//! whose body is the member's, lowered with `this` the subclass
//! (`ClassContext::running`, which `receivers`' `static_this_class`
//! reads). The member's own function then runs on its own class alone.
//!
//! A static that a class names (by its name, as the `this` of its static
//! member or of a copy, or as `super`'s receiver where a static of it
//! runs) is reached through that class (`ClassMember::runs_on`): the
//! nearest class from it up to the member's that has a static of the name
//! has it (`resolved_static`: a copy reads the statics the running class
//! redeclares or owns, as JavaScript's `this` does), and a method or an
//! accessor's half it has a copy of is the copy's function
//! (`static_function`), every other the member's own, read at the class
//! (`inherited_static_receivers`).
//!
//! A static method a write names (`static_shadows`) has no copies: its
//! class's field holds the function, which a class it is read through
//! calls with itself as `this`; where that `this` means another class for
//! a class it may run on, it stays refused as the class read as a value
//! (row `class-values`, EXT-001, D-435).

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

use std::collections::{BTreeMap, BTreeSet};

use submilli_front_end::{MangledName, TypeKind, TypeSymbol};

use super::classes::{ClassMember, ClassMemberKind};
use super::declarations::ScriptType;
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

/// The mark of a copy's key among its class's statics, written after the
/// copied method's own key, or before an accessor's half's suffix (again
/// while the key is taken).
const COPY_SUFFIX: &str = "#<copy>";

/// What a copy is a copy of: a static method, or a half of a static
/// accessor's property, of a class of the script.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Copied {
    /// The class that declares it.
    pub(super) owner: MangledName,
    /// Its name.
    pub(super) name: String,
    /// Which function of the member it is.
    pub(super) half: Half,
}

/// Which function of a static member a copy is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Half {
    /// A static method's.
    Method,
    /// A static accessor's getter.
    Getter,
    /// A static accessor's setter.
    Setter,
}

impl Half {
    /// The half the static member `member` (a declaration of a class) is,
    /// where it is a static method or accessor of a body.
    fn of(ast: &crate::ast::Ast, member: Node) -> Option<Self> {
        if !member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
            || member.body(ast).is_nil()
        {
            return None;
        }
        match member.kind(ast) {
            SyntaxKind::MethodDeclaration => Some(Half::Method),
            SyntaxKind::GetAccessor => Some(Half::Getter),
            SyntaxKind::SetAccessor => Some(Half::Setter),
            _ => None,
        }
    }
}

/// The copies each class of the script is to have, by its mangled name
/// (`Lowerer::plan_static_copies`).
pub(super) type CopyPlan = BTreeMap<MangledName, BTreeSet<Copied>>;

impl<'l> Lowerer<'l, '_> {
    /// The copies each class of the script is to have, and the
    /// declarations they copy (noted in `copied_declarations`): of each
    /// class with subclasses the script lowers, each static method (but a
    /// held one) and each static accessor's half, of a body, that reads
    /// `this` or passes it on through `super`, one for each such subclass.
    /// One walk of each such member.
    pub(super) fn plan_static_copies(&mut self) -> CopyPlan {
        let mut plan = CopyPlan::new();
        let Some(script) = self.library.script() else {
            return plan;
        };
        let ast = self.ast;
        for script_type in script.classes() {
            if script_type.is_refused() {
                continue;
            }
            let Some(entry) = script_type.built() else {
                continue;
            };
            let runs_on = self.lowered_subclasses(entry);
            if runs_on.is_empty() {
                continue;
            }
            for member in script_type.declaration.members(ast).iter() {
                let Some(half) = Half::of(ast, member) else {
                    continue;
                };
                if half == Half::Method && self.is_written_static_method(member) {
                    continue;
                }
                if crate::class_rules::reads_this_of_its_own(self.checker, ast, member).is_none() {
                    continue;
                }
                let Some(name) = self.class_member_name(member) else {
                    continue;
                };
                self.copied_declarations.insert(member);
                for subclass in &runs_on {
                    plan.entry(subclass.mangled_name.clone())
                        .or_default()
                        .insert(Copied {
                            owner: entry.mangled_name.clone(),
                            name: name.clone(),
                            half,
                        });
                }
            }
        }
        plan
    }

    /// The classes of the script, not refused, that extend the class
    /// `class` (each once).
    pub(super) fn lowered_subclasses(&mut self, class: &'l TypeSymbol) -> Vec<&'l TypeSymbol> {
        let Some(script) = self.library.script() else {
            return Vec::new();
        };
        self.script_subclasses(class)
            .into_iter()
            .filter(|subclass| {
                script
                    .of_entry(subclass)
                    .is_some_and(|script_type| !script_type.is_refused())
            })
            .collect()
    }

    /// Notes each class's copies of `plan`, each with its key among the
    /// class's statics: the copied method's own key with [`COPY_SUFFIX`]
    /// after it, or an accessor's half's property name with it and the
    /// half's suffix (`p#<copy>#<set>`), the mark written again while the
    /// key is taken (a static's name, a static method's or an accessor's
    /// half's key, an own property's keys, an instance's method
    /// `static#<key>`, or a copy's before it), in the order of the copies.
    /// After the own properties (`static_shadows`), whose keys these keys
    /// keep apart from.
    pub(super) fn note_static_copies(&mut self, plan: &CopyPlan) {
        let Some(script) = self.library.script() else {
            return;
        };
        for script_type in script.classes() {
            let copies = match (
                script_type.built(),
                plan.get(&script_type.entry().mangled_name),
            ) {
                (Some(entry), Some(copied)) => {
                    let mut taken = taken_static_keys(script_type, entry);
                    copied
                        .iter()
                        .map(|copied| {
                            let (mut stem, tail) = self.copied_key(copied);
                            stem.push_str(COPY_SUFFIX);
                            let mut key = format!("{stem}{tail}");
                            while taken.contains(&key) {
                                stem.push_str(COPY_SUFFIX);
                                key = format!("{stem}{tail}");
                            }
                            taken.insert(key.clone());
                            (copied.clone(), key)
                        })
                        .collect()
                }
                _ => BTreeMap::new(),
            };
            script_type.note_static_copies(copies);
        }
    }

    /// The key of `copied`'s own function among its class's statics, as
    /// the stem a copy's key writes [`COPY_SUFFIX`] after and the tail it
    /// ends with: a static method's key (`static_function_keys`) and
    /// nothing; an accessor's half's property name and the half's suffix
    /// (`#<get>`, `#<set>`), which a copy's key ends with too (the
    /// validator knows a setter's call by it).
    fn copied_key(&self, copied: &Copied) -> (String, String) {
        match copied.half {
            Half::Method => {
                let key = self
                    .library
                    .script()
                    .and_then(|script| script.of_mangled(&copied.owner))
                    .and_then(|owner| owner.static_key(&copied.name))
                    .unwrap_or(&copied.name);
                (key.to_string(), String::new())
            }
            Half::Getter | Half::Setter => (
                copied.name.clone(),
                super::classes::static_accessor_suffix(copied.half == Half::Getter),
            ),
        }
    }

    /// The copies of the class `script_type` (built as `entry`), each a
    /// function of the tree of the copied member's parameters and body,
    /// lowered with `this` the class, its key in `static_methods` with
    /// the member's visibility.
    pub(super) fn lower_static_copies(
        &mut self,
        script_type: &ScriptType,
        entry: &TypeSymbol,
        static_methods: &mut BTreeMap<String, submilli_front_end::Visibility>,
    ) -> Step<()> {
        let Some(copies) = script_type.static_copies() else {
            return Ok(());
        };
        let Some(script) = self.library.script() else {
            return Ok(());
        };
        for (copied, key) in copies {
            let Some(owner) = script.of_mangled(&copied.owner) else {
                return Err(Stop::Failed(internal(
                    "a copied static's class is not the script's",
                )));
            };
            let Some(member) = self.copied_declaration(owner, copied) else {
                return Err(Stop::Failed(internal("a copied static has no declaration")));
            };
            let instance = self.class_instance_type(owner)?;
            let around = self.class_context.replace(super::classes::ClassContext {
                declaration: owner.declaration,
                instance,
                in_static: true,
                running: Some(entry.mangled_name.clone()),
            });
            // The tables a body's lowering fills by the span of its
            // nodes, which the member's own body and its other copies
            // share: a static read through a subclass, and the errors,
            // reported once at each place (`script`'s `sorted_refusals`).
            let receivers = std::mem::take(&mut self.static_receivers);
            let reported = self.errors_reported();
            let mangled = submilli_front_end::mangle::static_member(&entry.mangled_name, key);
            let lowered = self.lower_static_function(owner, member, mangled);
            self.set_aside_copy_refusals(reported);
            self.static_receivers = receivers;
            self.class_context = around;
            self.typed_ast.functions.push(lowered?);
            static_methods.insert(
                key.clone(),
                super::classes::visibility_of(member.modifier_flags(self.ast)),
            );
        }
        Ok(())
    }

    /// The declaration of the class `owner` that `copied` copies: its first
    /// static member of the name and the half's kind, of a body.
    fn copied_declaration(&mut self, owner: &ScriptType, copied: &Copied) -> Option<Node> {
        let ast = self.ast;
        owner.declaration.members(ast).iter().find(|&member| {
            Half::of(ast, member) == Some(copied.half)
                && self.class_member_name(member).as_deref() == Some(copied.name.as_str())
        })
    }

    /// The static `member` as the class `named` reaches it, where `named`
    /// is its class or extends it: the static of its name of the nearest
    /// class from `named` up to the member's (not included) that has one
    /// (an own property over a static field, `static_shadows`; a static
    /// it declares), or `member` itself; reached through `named`
    /// (`ClassMember::runs_on`). A static named through its class or a
    /// subclass by name is the nearest the checker resolved, past which
    /// only an own property can be; one named through `this` of a copy
    /// (or of a static of the running class) may be redeclared between,
    /// as JavaScript's `this` reads it.
    pub(super) fn resolved_static(
        &mut self,
        member: ClassMember<'l>,
        named: &'l TypeSymbol,
    ) -> ClassMember<'l> {
        let name = member.name();
        let mut class = named;
        let mut seen = rustc_hash::FxHashSet::default();
        while class.mangled_name != member.owner.mangled_name {
            if !seen.insert(&class.mangled_name) {
                break;
            }
            if let Some(found) = self.own_static(class, name) {
                return ClassMember {
                    declared: Some((member.owner, member.kind)),
                    ..found.reached_through(named)
                };
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &class.kind
            else {
                break;
            };
            let Some((parent, _)) = self.library.type_by_mangled(&extends.parent) else {
                break;
            };
            class = parent;
        }
        member.reached_through(named)
    }

    /// The static named `name` that the class `class` has of its own: an
    /// own property over a static field it inherits (`static_shadows`), a
    /// static accessor's property, a static method or a static field it
    /// declares (a held static method's or a bodyless optional one's).
    pub(super) fn own_static(&self, class: &'l TypeSymbol, name: &str) -> Option<ClassMember<'l>> {
        let script_type = self
            .library
            .script()
            .and_then(|script| script.of_entry(class));
        if let Some(script_type) = script_type {
            if let Some((name, shadow)) = script_type.static_shadow(name) {
                return Some(ClassMember::new(
                    class,
                    ClassMemberKind::StaticAccessor(name, &shadow.accessor),
                ));
            }
            if let Some((name, accessor)) = script_type.static_accessor(name) {
                return Some(ClassMember::new(
                    class,
                    ClassMemberKind::StaticAccessor(name, accessor),
                ));
            }
        }
        let TypeKind::Class {
            statics,
            static_fields,
            ..
        } = &class.kind
        else {
            return None;
        };
        if let Some((name, sig)) = statics.get_key_value(name) {
            return Some(ClassMember::new(
                class,
                ClassMemberKind::StaticMethod(name, sig),
            ));
        }
        static_fields
            .get_key_value(name)
            .map(|(name, sig)| ClassMember::new(class, ClassMemberKind::StaticField(name, sig)))
    }

    /// The function of the tree that the static method or accessor's half
    /// `half` of `member` is where it is reached (`ClassMember::runs_on`):
    /// the running class's copy of it where it has one, the member's own
    /// function otherwise.
    pub(super) fn static_function(&self, member: ClassMember<'l>, half: Half) -> MangledName {
        if let Some(key) = self.copy_key(member, half) {
            if let Some(runs_on) = member.runs_on {
                return submilli_front_end::mangle::static_member(&runs_on.mangled_name, key);
            }
        }
        match (member.kind, half) {
            (ClassMemberKind::StaticAccessor(_, accessor), Half::Getter | Half::Setter) => {
                super::classes::static_accessor_function(
                    &member.owner.mangled_name,
                    accessor,
                    half == Half::Getter,
                )
            }
            _ => self.static_method_function(member.owner, member.name()),
        }
    }

    /// The key of the copy of the half `half` of the static `member` that
    /// the class it runs on has (none where it runs on its own class).
    fn copy_key(&self, member: ClassMember<'l>, half: Half) -> Option<&'l str> {
        let runs_on = member.runs_on?;
        if runs_on.mangled_name == member.owner.mangled_name {
            return None;
        }
        self.library
            .script()?
            .of_entry(runs_on)?
            .static_copy(&Copied {
                owner: member.owner.mangled_name.clone(),
                name: member.name().to_string(),
                half,
            })
    }

    /// Whether the static `member`, reached through the class it runs on,
    /// is that class's copy of its half `half` (no read of a subclass's
    /// static: the copy is the class's own static).
    pub(super) fn is_copy(&self, member: ClassMember<'l>, half: Half) -> bool {
        self.copy_key(member, half).is_some()
    }

    /// The class whose static member's body the walk is in, where it is a
    /// static member: the class a copy runs on, or the member's own.
    pub(super) fn running_class(&mut self) -> Option<&'l TypeSymbol> {
        let context = self.class_context.as_ref()?;
        if !context.in_static {
            return None;
        }
        let declaration = context.declaration;
        if let Some(running) = context.running.clone() {
            return self
                .library
                .type_by_mangled(&running)
                .map(|(class, _)| class);
        }
        self.library.script()?.of_declaration(declaration)?.built()
    }

    /// The refusal of the `super` access `node` in a held static method (one
    /// a write names, which has no copies, `static_shadows`) of a class with
    /// subclasses the script lowers, where what it does depends on the
    /// class the method runs on (a field written through `super`, the
    /// running class's own property; a method or an accessor's half that
    /// reads `this`): its field's function runs on the class it is read
    /// through, which only a class's value passes (row `class-values`,
    /// EXT-001, D-435). `None` elsewhere.
    pub(super) fn refuse_held_super(&mut self, node: Node) -> Option<Stop> {
        let ast = self.ast;
        let context = self.class_context.as_ref()?;
        if context.running.is_some() || !context.in_static {
            return None;
        }
        let declaration = context.declaration;
        let container = crate::ast::get_this_container(ast, node, false, false);
        if container.kind(ast) != SyntaxKind::MethodDeclaration
            || container.parent(ast) != declaration
            || !self.is_written_static_method(container)
        {
            return None;
        }
        let class = self
            .library
            .script()?
            .of_declaration(declaration)?
            .built()?;
        if self.lowered_subclasses(class).is_empty() {
            return None;
        }
        let method = self.class_member_name(container).unwrap_or_default();
        let construct = format!(
            "`super` in the static method `{}.{method}`, which a write replaces, run on a class that extends it",
            class.name
        );
        Some(self.refuse(node, &construct))
    }
}

/// What a use of a static that a copy's `this` reached below the member
/// the checker resolved does with it (`Lowerer::redeclared_static`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StaticUse {
    /// Reads its value (a field's, a getter's result, a method's function).
    Read,
    /// Writes it (a field's global, a setter's call).
    Write,
    /// Calls the static method.
    Call,
}

impl<'l> Lowerer<'l, '_> {
    /// Of the static `member` at `node`, where a copy's `this` reached it
    /// below the member the checker resolved (`ClassMember::declared`: a
    /// class the copy runs on redeclares it, or owns a property over it),
    /// how its use `used` meets the types the program was checked at; the
    /// type a read's or a call's value is viewed at, where it is.
    ///
    /// - A redeclaration TypeScript does not assign to the base's static
    ///   (the pin's TS2417 at the class) is that error's: rooted at the
    ///   program's errors, or, where a suppression directive hides it,
    ///   refused (PRF-002, row `suppression-directives`).
    /// - A read of the same type, of another kind too, is the
    ///   redeclaration's as it is; one of another type is viewed at the
    ///   checker's where the view is an upcast the tree holds
    ///   (`validate::is_upcast`: a union's member, a literal's primitive, a
    ///   subclass's instance), and refused otherwise (I-352, INT-025).
    /// - A write of a value TypeScript assigns to the redeclared static is
    ///   its (the back end converts it); another is refused, row
    ///   `field-redeclaration-narrowing` (`Proposed`, PRF-008), as an
    ///   instance's field's.
    /// - A call: of a method that declares fewer parameters, refused, row
    ///   `rest-and-overrides` (O-35, PRF-004); of one whose parameter
    ///   TypeScript does not assign the base's argument to (method
    ///   bivariance), refused, row `method-parameter-variance` (O-23,
    ///   PRF-004); of a static of another kind, the redeclaration's where it
    ///   is of the same type, refused otherwise (I-352, INT-025); its result
    ///   viewed at the checker's as a read's.
    pub(super) fn redeclared_static(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
        used: StaticUse,
    ) -> Step<Option<submilli_front_end::Type>> {
        let Some((declared_owner, declared)) = member.declared else {
            return Ok(None);
        };
        let name = member.name();
        let found_symbol = self.static_symbol(member.owner, name);
        let declared_symbol = self.static_symbol(declared_owner, name);
        if let (Some(found), Some(expected)) = (found_symbol, declared_symbol) {
            let found_ty = self.checker.get_type_of_symbol(found);
            let expected_ty = self.checker.get_type_of_symbol(expected);
            if !self.checker.is_type_assignable_to(found_ty, expected_ty) {
                if self.is_error_within_class(member.owner)? {
                    return Err(self.refused_elsewhere());
                }
                let construct = format!(
                    "the static `{name}` that a class redeclares at a type TypeScript does not assign to `{}.{name}`'s (TS2417 under a suppression directive), through `this` of a static member run on it",
                    declared_owner.name
                );
                return Err(self.refuse(node, &construct));
            }
        }
        // A static field the class it runs on redeclares, which code of its
        // own may reach before the field's initializer has run (JavaScript
        // reads the base's there: the class has no own property yet,
        // I-354).
        if let ClassMemberKind::StaticField(..) = member.kind
            && member
                .runs_on
                .is_some_and(|running| running.mangled_name == member.owner.mangled_name)
            && self.may_run_before_initializer(member.owner, name)
        {
            let construct = format!(
                "the static field `{}.{name}`, which the class `{}` redeclares, through {} of a static member that its class's static initializers may run before the field's",
                member.owner.name,
                member.owner.name,
                self.receiver_word(node)
            );
            return Err(self.refuse(node, &construct));
        }
        match used {
            StaticUse::Read => {
                // A setter alone over the base's pair: JavaScript reads
                // `undefined` (row `setter-only-read`, PRF-008), its rule
                // O-156's form (`class_rules`).
                if let ClassMemberKind::StaticAccessor(property, accessor) = member.kind
                    && accessor.getter.is_none()
                {
                    let construct = format!(
                        "the static accessor `{}.{property}` of no getter, read",
                        member.owner.name
                    );
                    return Err(self.refuse(node, &construct));
                }
                let found = self.static_value_type(member.kind)?;
                let expected = self.static_value_type(declared)?;
                if found == expected || same_method(member.kind, declared) {
                    return Ok(None);
                }
                if let ClassMemberKind::StaticMethod(..) = member.kind {
                    // (A method's value is typed by the checker's symbol.)
                    return Err(self.refuse_redeclared(node, member));
                }
                match (found, expected) {
                    (Some(found), Some(expected))
                        if !is_function(&found)
                            && !is_function(&expected)
                            && self.is_upcast(&found, &expected) =>
                    {
                        Ok(Some(expected))
                    }
                    _ => Err(self.refuse_redeclared(node, member)),
                }
            }
            StaticUse::Write => {
                if same_write_type(member.kind, declared) {
                    return Ok(None);
                }
                let written = self.written_value_type(node);
                let target = found_symbol.map(|found| self.checker.get_write_type_of_symbol(found));
                let source = written.or_else(|| {
                    declared_symbol.map(|expected| self.checker.get_write_type_of_symbol(expected))
                });
                if let (Some(source), Some(target)) = (source, target)
                    && self.checker.is_type_assignable_to(source, target)
                {
                    return Ok(None);
                }
                let construct = format!(
                    "the static `{name}`, which the class `{}` redeclares at a narrower type than `{}.{name}`, written through {} of a static member run on it",
                    self.declaring_class_name(member),
                    declared_owner.name,
                    self.receiver_word(node)
                );
                Err(self.refuse(node, &construct))
            }
            StaticUse::Call => {
                // A defence: the call route asks of a static method only.
                let ClassMemberKind::StaticMethod(_, found) = member.kind else {
                    return Err(self.refuse_redeclared(node, member));
                };
                let ClassMemberKind::StaticMethod(_, expected) = declared else {
                    // A method over a static of another kind: of the same
                    // type, called as it is.
                    let found = self.static_value_type(member.kind)?;
                    if found == self.static_value_type(declared)? {
                        return Ok(None);
                    }
                    return Err(self.refuse_redeclared(node, member));
                };
                let running = member
                    .runs_on
                    .map_or(member.owner.name.as_str(), |class| class.name.as_str());
                let rest = |params: &[submilli_front_end::Param]| {
                    params.last().is_some_and(|param| param.rest)
                };
                if rest(&found.params) != rest(&expected.params) {
                    let construct = format!(
                        "the static method `{}.{name}`, whose rest parameter is not `{}.{name}`'s, called through `this` of a static member run on the class `{running}`",
                        member.owner.name, declared_owner.name
                    );
                    return Err(self.refuse(node, &construct));
                }
                if found.params != expected.params {
                    match self.accepts_parameters(member, declared_owner) {
                        Parameters::Accepted => {}
                        Parameters::Fewer => {
                            let construct = format!(
                                "the static method `{}.{name}`, which declares fewer parameters than `{}.{name}`, called through `this` of a static member run on the class `{running}`",
                                member.owner.name, declared_owner.name
                            );
                            return Err(self.refuse(node, &construct));
                        }
                        Parameters::Narrower => {
                            let construct = format!(
                                "the static method `{}.{name}`, whose parameters are narrower than `{}.{name}`'s, called through `this` of a static member run on the class `{running}`",
                                member.owner.name, declared_owner.name
                            );
                            return Err(self.refuse(node, &construct));
                        }
                    }
                }
                if found.ret == expected.ret {
                    return Ok(None);
                }
                if !is_function(&found.ret)
                    && !is_function(&expected.ret)
                    && self.is_upcast(&found.ret, &expected.ret)
                {
                    return Ok(Some(expected.ret.clone()));
                }
                Err(self.refuse_redeclared(node, member))
            }
        }
    }

    /// Whether a static member's body run on the class `class` may read
    /// its static field `name` before the field's initializer has run,
    /// where JavaScript reads the base's (`class` has no own property of
    /// the name yet, I-354): a static block, or a static field's initializer
    /// that may run code (`may_run_code`), declared before the field or the
    /// field's own. Each class's members are read once (`early_reads`: the
    /// place of its first member that may run code, and its static fields'
    /// places).
    fn may_run_before_initializer(&mut self, class: &TypeSymbol, name: &str) -> bool {
        if !self.early_reads.contains_key(&class.mangled_name) {
            let places = self.static_places(class);
            self.early_reads.insert(class.mangled_name.clone(), places);
        }
        self.early_reads
            .get(&class.mangled_name)
            .is_some_and(
                |places| match (places.first_code, places.fields.get(name)) {
                    (Some(first), Some(&field)) => first <= field,
                    _ => false,
                },
            )
    }

    /// The places among the static members of the class `class` of its
    /// first static block or static field's initializer that may run code,
    /// and of each static field it declares (its first declaration).
    fn static_places(&mut self, class: &TypeSymbol) -> StaticPlaces {
        let ast = self.ast;
        let mut places = StaticPlaces::default();
        let Some(script_type) = self
            .library
            .script()
            .and_then(|script| script.of_entry(class))
        else {
            return places;
        };
        for (place, member) in script_type.declaration.members(ast).iter().enumerate() {
            match member.kind(ast) {
                SyntaxKind::ClassStaticBlockDeclaration => {
                    places.first_code.get_or_insert(place);
                }
                SyntaxKind::PropertyDeclaration
                    if member.modifier_flags(ast).intersects(ModifierFlags::STATIC) =>
                {
                    if let Some(field) = self.class_member_name(member) {
                        places.fields.entry(field).or_insert(place);
                    }
                    if let Some(initializer) = super::script::present(member.initializer(ast))
                        && self.may_run_code(initializer)
                    {
                        places.first_code.get_or_insert(place);
                    }
                }
                _ => {}
            }
        }
        places
    }

    /// Whether the expression `node`, a static field's initializer, may run
    /// code of the program, which may read a static of its class (I-354):
    /// anything but a literal of a primitive, a name, a closure (created,
    /// not called), a prefix operator on a primitive's literal, an object or
    /// an array literal of such values (no spread, no computed name that
    /// may run code; a method or an accessor is created, not run), or a
    /// call or a `new` of a function or class of the global scope by its
    /// name (`function_values`' `names_the_global_scope`) whose arguments
    /// are primitives' literals or names (no object or function it would
    /// convert or call). An
    /// operator on an object, a template's span, a member access and a
    /// spread call the program's methods or getters. A work list over the
    /// expression.
    fn may_run_code(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(next) = pending.pop() {
            let next = super::expressions::skip_parentheses(ast, next);
            match next.kind(ast) {
                SyntaxKind::NumericLiteral
                | SyntaxKind::BigIntLiteral
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword
                | SyntaxKind::Identifier
                | SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionExpression => {}
                SyntaxKind::PrefixUnaryExpression => {
                    let operand = super::expressions::skip_parentheses(ast, next.operand(ast));
                    if !matches!(
                        operand.kind(ast),
                        SyntaxKind::NumericLiteral
                            | SyntaxKind::BigIntLiteral
                            | SyntaxKind::StringLiteral
                            | SyntaxKind::TrueKeyword
                            | SyntaxKind::FalseKeyword
                    ) {
                        return true;
                    }
                }
                SyntaxKind::ArrayLiteralExpression => {
                    pending.extend(next.elements(ast).iter());
                }
                SyntaxKind::ObjectLiteralExpression => {
                    for property in next.properties(ast).iter() {
                        let name = property.name(ast);
                        if name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName {
                            pending.push(name.expression(ast));
                        }
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                pending.push(property.initializer(ast));
                            }
                            SyntaxKind::ShorthandPropertyAssignment
                            | SyntaxKind::MethodDeclaration
                            | SyntaxKind::GetAccessor
                            | SyntaxKind::SetAccessor => {}
                            _ => return true,
                        }
                    }
                }
                // A global's call converts or calls an argument that is an
                // object or a function (`String({ toString })`,
                // `Array.from(xs, f)`); a primitive's literal or a name
                // (which cannot reach the class's own binding while it is
                // defined) runs nothing of the program.
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    let callee = super::expressions::skip_parentheses(ast, next.expression(ast));
                    if !self.names_the_global_scope(callee) {
                        return true;
                    }
                    for argument in next.arguments(ast).iter() {
                        let argument = super::expressions::skip_parentheses(ast, argument);
                        let plain = matches!(
                            argument.kind(ast),
                            SyntaxKind::NumericLiteral
                                | SyntaxKind::BigIntLiteral
                                | SyntaxKind::StringLiteral
                                | SyntaxKind::NoSubstitutionTemplateLiteral
                                | SyntaxKind::TrueKeyword
                                | SyntaxKind::FalseKeyword
                                | SyntaxKind::NullKeyword
                                | SyntaxKind::Identifier
                        );
                        if !plain {
                            return true;
                        }
                    }
                }
                _ => return true,
            }
        }
        false
    }

    /// How a message names the receiver of the access `node`: "`super`" or
    /// "`this`".
    fn receiver_word(&self, node: Node) -> &'static str {
        let ast = self.ast;
        let receiver = super::classes::skip_parentheses_and_assertions(ast, node.expression(ast));
        if receiver.kind(ast) == SyntaxKind::SuperKeyword {
            "`super`"
        } else {
            "`this`"
        }
    }

    /// Whether the program has an error reported within the declaration of
    /// the class `class` of the script (TS2417 at its name or heritage).
    fn is_error_within_class(&mut self, class: &TypeSymbol) -> Step<bool> {
        let Some(declaration) = self
            .library
            .script()
            .and_then(|script| script.of_entry(class))
            .map(|script_type| script_type.declaration)
        else {
            return Ok(false);
        };
        let span = self.span(declaration)?;
        Ok(self.covering().is_within(span))
    }

    /// Whether every value of `value` is one of `target`'s as the tree holds
    /// it (`validate::is_upcast`), a class's ancestry read up the chain.
    pub(super) fn is_upcast(
        &mut self,
        value: &submilli_front_end::Type,
        target: &submilli_front_end::Type,
    ) -> bool {
        super::validate::is_upcast(value, target, &mut |class, owner| {
            self.mangled_extends(class, owner)
        })
    }

    /// Whether the class `class` extends the class `owner` (not itself).
    /// A class of the global scope's chain is noted for the validator
    /// (`note_global_chain`), which reads ancestry from the chains noted.
    fn mangled_extends(&mut self, class: &MangledName, owner: &MangledName) -> bool {
        let start = self.library.type_by_mangled(class).map(|(entry, _)| entry);
        let mut next = start;
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return false;
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &entry.kind
            else {
                return false;
            };
            if extends.parent == *owner {
                if let Some(start) = start
                    && self
                        .library
                        .script()
                        .and_then(|script| script.of_entry(start))
                        .is_none()
                {
                    self.note_global_chain(start);
                }
                return true;
            }
            next = self
                .library
                .type_by_mangled(&extends.parent)
                .map(|(parent, _)| parent);
        }
        false
    }

    /// The checker's type of the value the write whose target is `node`
    /// (out of its parentheses) writes: an assignment's right operand, a
    /// compound assignment's or an update's result; `None` for a pattern's
    /// or a loop's target (I-356, INT-025).
    fn written_value_type(&mut self, node: Node) -> Option<crate::prelude::TypeId> {
        let ast = self.ast;
        let mut target = node;
        while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            target = target.parent(ast);
        }
        let write = target.parent(ast);
        let value = match write.kind(ast) {
            // `=` and a logical assignment write the right operand's value;
            // a compound one the operator's result, the assignment's.
            SyntaxKind::BinaryExpression if write.left(ast) == target => {
                match write.operator_token(ast).kind(ast) {
                    SyntaxKind::EqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken => {
                        super::expressions::skip_parentheses(ast, write.right(ast))
                    }
                    _ => write,
                }
            }
            // `++` and `--` write the operator's result.
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => write,
            _ => return None,
        };
        self.expression_facts(value).map(|facts| facts.ty)
    }

    /// The name of the class that declares the static `member`, or, for an
    /// own property over a field (`static_shadows`), the class that
    /// declares the field: the one whose declaration TypeScript checked.
    fn declaring_class_name(&mut self, member: ClassMember<'l>) -> String {
        match self.static_declaring_class(member.owner, member.name()) {
            Some(class) => class.name.clone(),
            None => member.owner.name.clone(),
        }
    }

    /// The read `read` (its kind and type) at `node` viewed at the type
    /// `expected` of the static the checker resolved
    /// ([`Self::redeclared_static`]): the read a level below a `Cast` to
    /// it with no check, an upcast, which the validator admits of such a
    /// read alone (`Externals::redeclared_reads`).
    pub(super) fn view_redeclared_read(
        &mut self,
        node: Node,
        (kind, ty): (
            submilli_front_end::typed_ast::TypedExprKind,
            submilli_front_end::Type,
        ),
        expected: submilli_front_end::Type,
    ) -> Step<(
        submilli_front_end::typed_ast::TypedExprKind,
        submilli_front_end::Type,
    )> {
        let span = self.span(node)?;
        self.enter(node)?;
        let read = self.push_expr(kind, span, ty);
        self.leave();
        let read = read?;
        self.externals.redeclared_reads.insert(read);
        Ok((
            submilli_front_end::typed_ast::TypedExprKind::Cast {
                value: read,
                target_ty: expected.clone(),
                check: None,
            },
            expected,
        ))
    }

    /// The refusal of a use of the static `member` that a copy's `this`
    /// reached below `declared_owner`'s, at another type it does not read
    /// as (INT-025).
    pub(super) fn refuse_redeclared(&mut self, node: Node, member: ClassMember<'l>) -> Stop {
        let name = member.name();
        let declared = member
            .declared
            .map_or(member.owner.name.as_str(), |(owner, _)| owner.name.as_str())
            .to_string();
        let construct = format!(
            "the static `{name}`, which the class `{}` redeclares at another type or of another kind than `{declared}.{name}`, through `this` of a static member run on it",
            self.declaring_class_name(member)
        );
        self.refuse(node, &construct)
    }

    /// The type of the value a read of a static of the kind `kind` gives:
    /// a field's global's (with `undefined` where it is optional), a
    /// getter's result, a method's function type; `None` for an
    /// accessor's property of no getter.
    fn static_value_type(
        &mut self,
        kind: ClassMemberKind<'l>,
    ) -> Step<Option<submilli_front_end::Type>> {
        Ok(match kind {
            ClassMemberKind::StaticField(_, sig) | ClassMemberKind::Field(_, sig) => Some(
                submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone()),
            ),
            ClassMemberKind::StaticAccessor(_, accessor) => accessor.getter.clone(),
            ClassMemberKind::StaticMethod(_, sig) | ClassMemberKind::Method(_, sig) => Some(
                self.method_type(sig, &BTreeMap::new())
                    .map_err(|limit| Stop::Failed(limit.into_failure(None)))?,
            ),
        })
    }

    /// How the parameters of the static method `member` meet those of the
    /// method of `declared_owner` named as it, which a call through `this`
    /// was checked at: TypeScript assigns each declared parameter's type
    /// to the type of the parameter at its position of `member`
    /// (contravariance: it takes every argument such a call passes; a
    /// parameter past them is optional, or TypeScript's TS2417 would hold),
    /// or `member` declares fewer, or one is narrower.
    fn accepts_parameters(
        &mut self,
        member: ClassMember<'l>,
        declared_owner: &TypeSymbol,
    ) -> Parameters {
        let name = member.name();
        let (Some(found), Some(expected)) = (
            self.static_declaration(member.owner, name),
            self.static_declaration(declared_owner, name),
        ) else {
            return Parameters::Narrower;
        };
        let found = self.checker.get_signature_from_declaration(found);
        let expected = self.checker.get_signature_from_declaration(expected);
        let count = self.checker.get_parameter_count(expected);
        if self.checker.get_parameter_count(found) < count {
            return Parameters::Fewer;
        }
        let accepted = (0..count).all(|position| {
            let source = self.checker.get_type_at_position(expected, position);
            let target = self.checker.get_type_at_position(found, position);
            self.checker.is_type_assignable_to(source, target)
        });
        if accepted {
            Parameters::Accepted
        } else {
            Parameters::Narrower
        }
    }

    /// The checker's symbol of the static named `name` that the class
    /// `class` of the script, or the nearest class it extends, declares
    /// (an own property over a field is the field's).
    fn static_symbol(
        &mut self,
        class: &'l TypeSymbol,
        name: &str,
    ) -> Option<crate::prelude::SymbolId> {
        let class = self.static_declaring_class(class, name)?;
        let declaration = self.static_declaration(class, name)?;
        Some(self.checker.get_symbol_of_declaration(declaration))
    }

    /// The class of the script, `class` or the nearest one it extends,
    /// that declares a static named `name`.
    fn static_declaring_class(
        &mut self,
        class: &'l TypeSymbol,
        name: &str,
    ) -> Option<&'l TypeSymbol> {
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return None;
            }
            if self.static_declaration(entry, name).is_some() {
                return Some(entry);
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &entry.kind
            else {
                return None;
            };
            next = self
                .library
                .type_by_mangled(&extends.parent)
                .map(|(parent, _)| parent);
        }
        None
    }

    /// The first declaration of a static named `name` of the class `class`
    /// of the script.
    fn static_declaration(&mut self, class: &TypeSymbol, name: &str) -> Option<Node> {
        let ast = self.ast;
        let script_type = self.library.script()?.of_entry(class)?;
        script_type
            .declaration
            .members(ast)
            .iter()
            .find(|&candidate| {
                candidate
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::STATIC)
                    && self.class_member_name(candidate).as_deref() == Some(name)
            })
    }
}

/// Whether the statics of the kinds `found` and `declared` are methods of
/// one signature, whose function the read of either is.
fn same_method(found: ClassMemberKind<'_>, declared: ClassMemberKind<'_>) -> bool {
    matches!(
        (found, declared),
        (ClassMemberKind::StaticMethod(_, found), ClassMemberKind::StaticMethod(_, declared))
            if found == declared
    )
}

/// The places among a class's static members that decide whether a body
/// run on it may read a static field before its initializer
/// (`Lowerer::may_run_before_initializer`).
#[derive(Default)]
pub(super) struct StaticPlaces {
    /// Of its first static block or static field's initializer that may run
    /// code.
    first_code: Option<usize>,
    /// Of each static field it declares.
    fields: rustc_hash::FxHashMap<String, usize>,
}

/// How a redeclared static method's parameters meet the base's
/// (`Lowerer::accepts_parameters`).
enum Parameters {
    /// It takes every argument a call checked at the base's passes.
    Accepted,
    /// It declares fewer.
    Fewer,
    /// One of them does not take the base's argument.
    Narrower,
}

/// Whether a write of the statics of the kinds `found` and `declared` takes
/// values of one type.
pub(super) fn same_write_type(found: ClassMemberKind<'_>, declared: ClassMemberKind<'_>) -> bool {
    static_write_type(found) == static_write_type(declared)
}

/// The type a write of a static of the kind `kind` takes: a field's (with
/// `undefined` where it is optional), a setter's parameter's.
fn static_write_type(kind: ClassMemberKind<'_>) -> Option<submilli_front_end::Type> {
    match kind {
        ClassMemberKind::StaticField(_, sig) => Some(
            submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone()),
        ),
        ClassMemberKind::StaticAccessor(_, accessor) => accessor.setter.clone(),
        _ => None,
    }
}

/// Whether `ty` is a function type (a value a read of no other type can be
/// viewed as, nor the other way).
fn is_function(ty: &submilli_front_end::Type) -> bool {
    matches!(ty.peel(), submilli_front_end::Type::Function { .. })
}

/// The keys the class `script_type` (built as `entry`) takes among its
/// statics before its copies: its statics' names, an instance's method's
/// `static#<key>` name, its static methods' keys, its static accessors'
/// halves' keys, and its own properties' keys (their halves', their
/// value's and their presence's globals').
fn taken_static_keys(script_type: &ScriptType, entry: &TypeSymbol) -> BTreeSet<String> {
    let mut taken = BTreeSet::new();
    let TypeKind::Class {
        methods,
        statics,
        static_fields,
        ..
    } = &entry.kind
    else {
        return taken;
    };
    let instance_static = format!("static{}", submilli_front_end::mangle::SEP);
    taken.extend(statics.keys().cloned());
    taken.extend(static_fields.keys().cloned());
    taken.extend(
        methods
            .keys()
            .filter_map(|name| name.strip_prefix(instance_static.as_str()))
            .map(str::to_string),
    );
    if let Some(keys) = script_type.static_keys() {
        taken.extend(keys.values().cloned());
    }
    if let Some(accessors) = script_type.static_accessors() {
        for accessor in accessors.values() {
            taken.extend(accessor.keys.iter().cloned());
        }
    }
    if let Some(shadows) = script_type.static_shadows() {
        let prefix = submilli_front_end::mangle::static_member(&entry.mangled_name, "");
        for shadow in shadows.values() {
            taken.extend(shadow.accessor.keys.iter().cloned());
            for global in [&shadow.value, &shadow.present] {
                if let Some(key) = global.as_str().strip_prefix(prefix.as_str()) {
                    taken.insert(key.to_string());
                }
            }
        }
    }
    taken
}

/// An internal failure of the lowering of a static's copies.
fn internal(message: &str) -> submilli_front_end::compiler_error::CompilerFailure {
    submilli_front_end::compiler_error::CompilerFailure::Internal {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}
