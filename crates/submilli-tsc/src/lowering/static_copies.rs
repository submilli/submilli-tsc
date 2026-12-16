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
//! (`called_static_function`), every other the member's own, read at the class
//! (`inherited_static_receivers`).
//!
//! A static a copy's `this` reaches below the checker's (a class it runs
//! on redeclares it) is read at its own type and held at the checker's in
//! a declaration, which the back end converts it at (`view_redeclared`,
//! INT-074, D-492).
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

/// A read's kind and its type, not yet pushed.
pub(super) type ViewedRead = (
    submilli_front_end::typed_ast::TypedExprKind,
    submilli_front_end::Type,
);

/// The role of the temporary that holds a static's read a copy's `this`
/// reached below the checker's, at the checker's type
/// (`Lowerer::view_redeclared`).
pub(super) const REDECLARED_TEMPORARY: &str = "redeclared";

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
    /// The halves the static member `member` (a declaration of a class)
    /// is: of a static method or accessor of a body, the one; of a static
    /// auto-accessor, both of its own (`auto_accessors`).
    fn of(ast: &crate::ast::Ast, member: Node) -> &'static [Self] {
        if !member.modifier_flags(ast).intersects(ModifierFlags::STATIC) {
            return &[];
        }
        if super::auto_accessors::is_auto_accessor(ast, member) {
            return &[Half::Getter, Half::Setter];
        }
        if member.body(ast).is_nil() {
            return &[];
        }
        match member.kind(ast) {
            SyntaxKind::MethodDeclaration => &[Half::Method],
            SyntaxKind::GetAccessor => &[Half::Getter],
            SyntaxKind::SetAccessor => &[Half::Setter],
            _ => &[],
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
                let halves = Half::of(ast, member);
                if halves.is_empty()
                    || (halves.contains(&Half::Method) && self.is_written_static_method(member))
                {
                    continue;
                }
                // A private static is its declaring class's alone: no
                // subclass's `this` reaches it (JavaScript throws,
                // `private_names`).
                if super::classes::is_private_name_member(ast, member) {
                    continue;
                }
                // (An auto-accessor's halves read `this`'s storage.)
                if !super::auto_accessors::is_auto_accessor(ast, member)
                    && crate::class_rules::reads_this_of_its_own(self.checker, ast, member)
                        .is_none()
                {
                    continue;
                }
                let Some(name) = self.class_member_name(member) else {
                    continue;
                };
                self.copied_declarations.insert(member);
                for subclass in &runs_on {
                    let copies = plan.entry(subclass.mangled_name.clone()).or_default();
                    for &half in halves {
                        copies.insert(Copied {
                            owner: entry.mangled_name.clone(),
                            name: name.clone(),
                            half,
                        });
                    }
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
        // The names that code run when called uses, where a class may need
        // the global of whether it is defined (`outer_bindings`, I-425).
        let ast = self.ast;
        let used = script
            .classes()
            .any(|script_type| {
                super::outer_bindings::needs_outer_guard(ast, script_type.declaration)
            })
            .then(|| super::outer_bindings::names_used_when_called(ast, self.modules.roots()));
        for script_type in script.classes() {
            let Some(entry) = script_type.built() else {
                script_type.note_static_copies(BTreeMap::new());
                script_type.note_outer_guard(None);
                continue;
            };
            let mut taken = taken_static_keys(script_type, entry);
            let copies = match plan.get(&entry.mangled_name) {
                Some(copied) => copied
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
                    .collect(),
                None => BTreeMap::new(),
            };
            script_type.note_static_copies(copies);
            // The global of whether the class is defined, apart from every
            // key above (`outer_bindings`, I-425).
            let guard = used
                .as_ref()
                .filter(|used| {
                    super::outer_bindings::needs_outer_guard(ast, script_type.declaration)
                        && super::outer_bindings::is_used_when_called(
                            ast,
                            script_type.declaration,
                            used,
                        )
                })
                .map(|_| {
                    let mut key = super::outer_bindings::DEFINED_KEY.to_string();
                    while taken.contains(&key) {
                        key.push_str(super::outer_bindings::DEFINED_KEY);
                    }
                    submilli_front_end::mangle::static_member(&entry.mangled_name, &key)
                });
            self.outer_guarded |= guard.is_some();
            script_type.note_outer_guard(guard);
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
            let lowered = if super::auto_accessors::is_auto_accessor(self.ast, member) {
                self.auto_accessor_function(owner, member, copied.half == Half::Getter, mangled)
            } else {
                self.lower_static_function(owner, member, mangled)
            };
            self.set_aside_copy_refusals(reported);
            self.static_receivers = receivers;
            self.class_context = around;
            self.typed_ast.functions.push(lowered?);
            static_methods.insert(
                key.clone(),
                super::classes::member_visibility(self.ast, member),
            );
        }
        Ok(())
    }

    /// The declaration of the class `owner` that `copied` copies: its first
    /// static member of the name and the half's kind, of a body.
    fn copied_declaration(&mut self, owner: &ScriptType, copied: &Copied) -> Option<Node> {
        let ast = self.ast;
        owner.declaration.members(ast).iter().find(|&member| {
            Half::of(ast, member).contains(&copied.half)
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
        } else if let Some((name, accessor)) = self
            .library
            .script()
            .and_then(|script| script.declared_static_accessor(&class.mangled_name, name))
        {
            // A package's class's (CD-038), an own property it lists over
            // an inherited field too (`inherited_statics`).
            return Some(ClassMember::new(
                class,
                ClassMemberKind::StaticAccessor(name, accessor),
            ));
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
    /// function otherwise, for a call the tree makes of it. A half of a
    /// package's class's static accessor is a function of the global scope
    /// (CD-038): this notes it for the validator (`Externals`), a getter's
    /// call of no argument, a setter's of one and a write.
    pub(super) fn called_static_function(
        &mut self,
        member: ClassMember<'l>,
        half: Half,
    ) -> MangledName {
        if let Some(key) = self.copy_key(member, half) {
            if let Some(runs_on) = member.runs_on {
                return submilli_front_end::mangle::static_member(&runs_on.mangled_name, key);
            }
        }
        match (member.kind, half) {
            (ClassMemberKind::StaticAccessor(_, accessor), Half::Getter | Half::Setter) => {
                let is_getter = half == Half::Getter;
                let mangled = super::classes::static_accessor_function(
                    &member.owner.mangled_name,
                    accessor,
                    is_getter,
                );
                let of_script = self
                    .library
                    .script()
                    .is_some_and(|script| script.of_entry(member.owner).is_some());
                if !of_script {
                    if !is_getter {
                        self.externals.static_setters.insert(mangled.clone());
                    }
                    self.externals
                        .functions
                        .entry(mangled.clone())
                        .or_default()
                        .insert(super::validate::Arity {
                            params: usize::from(!is_getter),
                            packs_rest: false,
                            type_arguments: 0,
                            predicate: false,
                            defaults_to_array: false,
                        });
                }
                mangled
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
    /// type a read's or a call's value is viewed at, where it is
    /// ([`Self::view_redeclared`], I-352).
    ///
    /// - A redeclaration TypeScript does not assign to the base's static
    ///   (the pin's TS2417 at the class) is that error's: rooted at the
    ///   program's errors (no suppression directive hides it, row
    ///   `suppression-directives`).
    /// - A read of the same type, of another kind too, is the
    ///   redeclaration's as it is; one of another type is viewed at the
    ///   checker's (TypeScript assigns it, as no TS2417 says); a function's
    ///   value whose parameters do not take a method's the checker
    ///   resolved (method bivariance) is the error of row
    ///   `method-parameter-variance` (O-23, PRF-018) at the static side of
    ///   the class that redeclares it, or of one between
    ///   ([`Self::is_error_between`]; refused where none is, a defence);
    ///   an accessor of no getter, row `setter-only-read`'s.
    /// - A write of a value TypeScript assigns to the redeclared static is
    ///   its (the back end converts it); another is refused, as the
    ///   static's global holds the field's narrower type, where an
    ///   instance's one slot holds the widest and its reads are checked
    ///   (row `field-redeclaration-narrowing`, O-163; the static's form,
    ///   I-577, owner PRF-008).
    /// - A call of a method over the checker's method or function: of one
    ///   that declares fewer parameters, or none of the checker's rest
    ///   parameter, the error of row `rest-and-overrides` (O-35, PRF-018:
    ///   STC0074 at the method, the strict check's TS2417 at the static
    ///   side) of the class that redeclares it, or of one between; of one
    ///   whose parameter TypeScript does not assign the base's argument to
    ///   (method bivariance), row `method-parameter-variance`'s (O-23) so;
    ///   each refused where no such error is (a defence). A rest parameter
    ///   over fixed ones takes the call's arguments. Its result viewed at
    ///   the checker's as a read's.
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
                    "the static `{name}` that a class redeclares at a type TypeScript does not assign to `{}.{name}`'s (the pin's TS2417), through `this` of a static member run on it",
                    declared_owner.name
                );
                return Err(self.refuse(node, &construct));
            }
        }
        match used {
            StaticUse::Read => {
                // A setter alone over the base's pair: JavaScript reads
                // `undefined` (row `setter-only-read`, PRF-008), its rule
                // O-156's form (`class_rules`).
                if let ClassMemberKind::StaticAccessor(property, accessor) = member.kind
                    && accessor.getter.is_none()
                {
                    if self.is_rejected_static_setter(member.owner, property)? {
                        return Err(self.refused_elsewhere());
                    }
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
                let Some(expected) = expected else {
                    // The checker's static an accessor of no getter: its
                    // read is row `setter-only-read`'s (PRF-008).
                    let construct = format!(
                        "the static accessor `{}.{name}` of no getter, read",
                        declared_owner.name
                    );
                    return Err(self.refuse(node, &construct));
                };
                // A generic function's value, or a value of a type a type
                // parameter names, at another type: converted only once
                // generic values run with their type arguments (I-426).
                if let Some(found) = &found
                    && (is_generic_value(found) || is_generic_value(&expected))
                {
                    return Err(self.refuse_generic_redeclared(node, member, declared_owner));
                }
                // A function the checker's static is a method of, whose
                // parameters it does not take (method bivariance): row
                // `method-parameter-variance`'s, as a call of it is.
                if let (Some(found), Some(expected)) = (found_symbol, declared_symbol)
                    && let Parameters::Narrower = self.accepts_parameters(found, expected)
                    && matches!(declared, ClassMemberKind::StaticMethod(..))
                {
                    // (Row `method-parameter-variance`'s error at the
                    // static side of a class between: a defence where none
                    // is.)
                    if self.is_error_between(member.owner, declared_owner)? {
                        return Err(self.refused_elsewhere());
                    }
                    let construct = format!(
                        "the static `{}.{name}`, whose parameters are narrower than `{}.{name}`'s, read through {} of a static member run on the class `{}`",
                        self.declaring_class_name(member),
                        declared_owner.name,
                        self.receiver_word(node),
                        running_name(member)
                    );
                    return Err(self.refuse(node, &construct));
                }
                Ok(Some(expected))
            }
            StaticUse::Write => {
                if same_write_type(member.kind, declared) {
                    return Ok(None);
                }
                let written = self.written_value_type(node);
                // (An own property over an inherited accessor holds what its
                // reads give: of the getter's type, `static_shadows`.)
                let over_accessor = self.shadow_define(member).is_some();
                let target = found_symbol.map(|found| {
                    if over_accessor {
                        self.checker.get_type_of_symbol(found)
                    } else {
                        self.checker.get_write_type_of_symbol(found)
                    }
                });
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
                    return Err(self.refuse_kind(node));
                };
                let running = running_name(member);
                // (Each static's call signature as the checker has it: a
                // method's, a function's a field holds or a getter gives,
                // an intersection's function part's.)
                // (A rest parameter over the checker's fixed ones takes
                // every argument, as a call of it by name does; the
                // parameters it declares are compared below.)
                let found_rest = found.params.last().is_some_and(|param| param.rest);
                let expected_rest = declared_symbol
                    .and_then(|symbol| self.call_signature_has_rest(symbol))
                    .unwrap_or(found_rest);
                let covered = |lowerer: &mut Self| -> Step<Option<Stop>> {
                    Ok(lowerer
                        .is_error_between(member.owner, declared_owner)?
                        .then(|| lowerer.refused_elsewhere()))
                };
                if expected_rest && !found_rest {
                    if let Some(stop) = covered(self)? {
                        return Err(stop);
                    }
                    let construct = format!(
                        "the static method `{}.{name}`, which declares no rest parameter where `{}.{name}` declares one, called through `this` of a static member run on the class `{running}`",
                        member.owner.name, declared_owner.name
                    );
                    return Err(self.refuse(node, &construct));
                }
                if let (Some(found_symbol), Some(declared_symbol)) = (found_symbol, declared_symbol)
                {
                    match self.accepts_parameters(found_symbol, declared_symbol) {
                        Parameters::Accepted => {}
                        Parameters::Fewer => {
                            if let Some(stop) = covered(self)? {
                                return Err(stop);
                            }
                            let construct = format!(
                                "the static method `{}.{name}`, which declares fewer parameters than `{}.{name}`, called through `this` of a static member run on the class `{running}`",
                                member.owner.name, declared_owner.name
                            );
                            return Err(self.refuse(node, &construct));
                        }
                        Parameters::Narrower => {
                            if let Some(stop) = covered(self)? {
                                return Err(stop);
                            }
                            let construct = format!(
                                "the static method `{}.{name}`, whose parameters are narrower than `{}.{name}`'s, called through `this` of a static member run on the class `{running}`",
                                member.owner.name, declared_owner.name
                            );
                            return Err(self.refuse(node, &construct));
                        }
                    }
                }
                // A generic method's call takes the type arguments the
                // checker inferred for the checker's static, by position:
                // of a signature identical to it (its type parameters
                // renamed), its result the checker's; any other is
                // converted only once generic values run with their type
                // arguments (I-426).
                if !found.generics.is_empty() {
                    let identical = match (found_symbol, declared_symbol) {
                        (Some(found), Some(expected)) => {
                            let found = self.checker.get_type_of_symbol(found);
                            let expected = self.checker.get_type_of_symbol(expected);
                            self.checker.is_type_identical_to(found, expected)
                        }
                        _ => false,
                    };
                    if !identical {
                        return Err(self.refuse_generic_redeclared(node, member, declared_owner));
                    }
                    return Ok(None);
                }
                // The result viewed at the call's (the checker's) type where
                // the checker's static's differs, or is not a function's
                // own (an intersection's part).
                let expected_ret = match declared {
                    ClassMemberKind::StaticMethod(_, expected) => Some(expected.ret.clone()),
                    _ => match self.static_value_type(declared)? {
                        Some(submilli_front_end::Type::Function { ret, .. }) => Some(*ret),
                        _ => None,
                    },
                };
                if expected_ret.as_ref() == Some(&found.ret) {
                    return Ok(None);
                }
                Ok(Some(found.ret.clone()))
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
    pub(super) fn may_run_before_initializer(&mut self, class: &TypeSymbol, name: &str) -> bool {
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
    /// name (`function_values`' `names_the_global_scope`; no class or
    /// function of the script, `names_the_script`) whose arguments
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
                    if !self.names_the_global_scope(callee) || self.names_the_script(callee) {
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

    /// Whether the entity name `node` (a name, or a member of one) begins
    /// with a name the script declares (a class's, whose static methods are
    /// the program's code; `names_the_global_scope` takes it for one of no
    /// binding).
    fn names_the_script(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut root = node;
        while root.kind(ast) == SyntaxKind::PropertyAccessExpression {
            root = root.expression(ast);
        }
        self.expression_facts(root)
            .and_then(|facts| facts.symbol)
            .is_some_and(|symbol| {
                self.checker
                    .sym(symbol)
                    .declarations
                    .iter()
                    .any(|&declaration| self.is_script_declaration(declaration))
            })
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
    /// a class of the script from `class`, which a copy's `this` reached a
    /// static of, up to the class below `declared_owner`, whose static the
    /// checker resolved: where the static `class`'s takes fewer or other
    /// parameters than `declared_owner`'s, one of those classes redeclares
    /// it so against its base's, and the rules of rows
    /// `method-parameter-variance` and `rest-and-overrides` (O-23, O-35)
    /// reject that class (the strict check's TS2417 at it, or STC0074 at
    /// its method). Each class once.
    fn is_error_between(
        &mut self,
        class: &'l TypeSymbol,
        declared_owner: &TypeSymbol,
    ) -> Step<bool> {
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if entry.mangled_name == declared_owner.mangled_name
                || !seen.insert(&entry.mangled_name)
            {
                return Ok(false);
            }
            if self.is_error_within_class(entry)? {
                return Ok(true);
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &entry.kind
            else {
                return Ok(false);
            };
            next = self
                .library
                .type_by_mangled(&extends.parent)
                .map(|(parent, _)| parent);
        }
        Ok(false)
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

    /// The checker's type of the value the write whose target is `node`
    /// (out of its parentheses, `!`s and `satisfies`) writes: an
    /// assignment's right operand, a compound assignment's or an update's
    /// result; an assignment
    /// pattern's element's, TypeScript's type of what the element writes
    /// (`assignment_patterns`' `element_written_type`), with its default's
    /// where it has one; a `for…of`'s head's, the type it iterates (I-356).
    pub(super) fn written_value_type(&mut self, node: Node) -> Option<crate::prelude::TypeId> {
        let ast = self.ast;
        if let Some(&(element, read)) = self.pattern_targets.get(&node) {
            let written = self.element_written_type(&element, read);
            let Some(default) = element.default else {
                return Some(written);
            };
            let default =
                self.expression_facts(super::expressions::skip_parentheses(ast, default))?;
            self.checker.begin_query();
            return Some(self.checker.get_union_type(&[written, default.ty]));
        }
        // (Out of the parentheses, `!`s and `satisfies` a target may be
        // written through, `assignments`' `written_reference`.)
        let mut target = node;
        while matches!(
            target.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
        ) {
            target = target.parent(ast);
        }
        let write = target.parent(ast);
        if write.kind(ast) == SyntaxKind::ForOfStatement && write.initializer(ast) == target {
            return self.iterated_type(write).ok();
        }
        // A `for…in`'s head takes the keys, strings.
        if write.kind(ast) == SyntaxKind::ForInStatement && write.initializer(ast) == target {
            return Some(self.checker.string_type);
        }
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

    /// The read of a static at `node` that a copy's `this` reached below
    /// the checker's ([`Self::redeclared_static`]), viewed at the type
    /// `expected` of the static the checker resolved: `Sequence { const
    /// #redeclared_<n>: expected = <read> } #redeclared_<n>`, the
    /// declaration a level below the sequence and the read (`read`, run at
    /// its level, its parts below it, which gives the read and `expected`)
    /// two, the temporary's read one. The
    /// back end converts a value to the type of the declaration it is held
    /// at, as it does an argument to its parameter's (an array, an object
    /// or a function kept as the same value), so every type TypeScript
    /// assigns to the checker's is viewed so (I-352).
    pub(super) fn view_redeclared(
        &mut self,
        node: Node,
        read: impl FnOnce(&mut Self) -> Step<(ViewedRead, submilli_front_end::Type)>,
    ) -> Step<(
        submilli_front_end::typed_ast::TypedExprKind,
        submilli_front_end::Type,
    )> {
        let span = self.span(node)?;
        self.enter(node)?;
        let held = self.below(node, 1, |lowerer| {
            let ((kind, ty), expected) = read(lowerer)?;
            Ok((lowerer.push_expr(kind, span, ty)?, expected))
        });
        let declared = held.and_then(|(value, expected)| {
            let mut stmts = Vec::with_capacity(1);
            let temporary = self.declare_temporary(
                REDECLARED_TEMPORARY,
                value,
                expected.clone(),
                span,
                &mut stmts,
            )?;
            let result = self.read_temporary(span, &temporary)?;
            Ok((stmts, result, expected))
        });
        self.leave();
        let (stmts, result, expected) = declared?;
        Ok((
            submilli_front_end::typed_ast::TypedExprKind::Sequence { stmts, result },
            expected,
        ))
    }

    /// The type of the value a read of a static of the kind `kind` gives:
    /// a field's global's (with `undefined` where it is optional), a
    /// getter's result, a method's function type; `None` for an
    /// accessor's property of no getter.
    pub(super) fn static_value_type(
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

    /// Whether the first call signature of the static `symbol`'s type (a
    /// method's, a function's value's, an intersection's function part's)
    /// has a rest parameter; `None` where it has no call signature.
    fn call_signature_has_rest(&mut self, symbol: crate::prelude::SymbolId) -> Option<bool> {
        let ty = self.checker.get_type_of_symbol(symbol);
        let apparent = self.checker.get_apparent_type(ty);
        let signature = self
            .checker
            .get_signatures_of_type(apparent, crate::prelude::SignatureKind::CALL)
            .first()
            .copied()?;
        Some(self.checker.has_effective_rest_parameter(signature))
    }

    /// The refusal of a use of the static `member` that a copy's `this`
    /// reached below `declared_owner`'s, where one of them is generic (a
    /// generic method or function's value, a value of a type a type
    /// parameter names) at another type (I-426, owner INT-047).
    fn refuse_generic_redeclared(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
        declared_owner: &TypeSymbol,
    ) -> Stop {
        let name = member.name();
        let construct = format!(
            "the static `{}.{name}`, which redeclares `{}.{name}` at another generic type, through {} of a static member run on the class `{}`",
            self.declaring_class_name(member),
            declared_owner.name,
            self.receiver_word(node),
            running_name(member)
        );
        let note = "the copy reads the subclass's static, a generic function or a value of a type its type parameters name, where TypeScript checked the base's: converted to the base's type only once generic values run with their type arguments (I-426, row `generic-value-conversions`, owner INT-047); redeclare the static at the base's type".to_string();
        self.refuse_with_note(node, &construct, note)
    }

    /// How the parameters of the function the static `found` is (a
    /// method's, a field's value's, a getter's result's) meet those of the
    /// function the static `expected` is, which a call or a read through
    /// `this` was checked at: TypeScript assigns each of `expected`'s
    /// parameter types to the type of the parameter at its position of
    /// `found` (contravariance: it takes every argument such a call
    /// passes; a parameter past them is optional, or TypeScript's TS2417
    /// would hold), or `found` declares fewer, or one is narrower. Of
    /// several signatures, each of `expected`'s must be accepted by one of
    /// `found`'s; a static of no call signature takes no argument. A
    /// generic `found` is instantiated in the context of `expected` first,
    /// as TypeScript's relation of signatures does.
    fn accepts_parameters(
        &mut self,
        found: crate::prelude::SymbolId,
        expected: crate::prelude::SymbolId,
    ) -> Parameters {
        use crate::prelude::SignatureKind;
        let found_ty = self.checker.get_type_of_symbol(found);
        let expected_ty = self.checker.get_type_of_symbol(expected);
        let found = self
            .checker
            .get_signatures_of_type(found_ty, SignatureKind::CALL);
        let expected = self
            .checker
            .get_signatures_of_type(expected_ty, SignatureKind::CALL);
        let mut outcome = Parameters::Accepted;
        for expected in expected.iter().copied() {
            let mut best = Parameters::Narrower;
            for found in found.iter().copied() {
                // A generic signature in the context of the other, as the
                // checker's relation instantiates it
                // (`compareSignaturesRelated`): each of its type parameters
                // inferred from the other's parameters.
                let (found, expected) = if !self.checker.sig(found).type_parameters.is_empty()
                    && !self.checker.same_signature_type_parameters(found, expected)
                {
                    let canonical = self.checker.get_canonical_signature(expected);
                    let compare = self.checker.compare_types_assignable.clone();
                    let instance = self.checker.instantiate_signature_in_context_of(
                        found,
                        canonical,
                        crate::prelude::InferenceContextId::NIL,
                        Some(compare),
                    );
                    (instance, canonical)
                } else {
                    (found, expected)
                };
                match self.signature_takes(found, expected) {
                    Parameters::Accepted => {
                        best = Parameters::Accepted;
                        break;
                    }
                    Parameters::Fewer => {
                        if let Parameters::Narrower = best {
                            best = Parameters::Fewer;
                        }
                    }
                    Parameters::Narrower => {}
                }
            }
            match best {
                Parameters::Accepted => {}
                Parameters::Fewer => {
                    if let Parameters::Accepted = outcome {
                        outcome = Parameters::Fewer;
                    }
                }
                Parameters::Narrower => return Parameters::Narrower,
            }
        }
        outcome
    }

    /// How the signature `found` takes the arguments of a call checked at
    /// the signature `expected`, position by position as TypeScript's
    /// relation of signatures compares them (`compareSignaturesRelated`:
    /// up to the longer list where `expected` has a rest parameter, whose
    /// arguments may reach any position, and up to `expected`'s count
    /// otherwise; `getTypeAtPosition` reads a rest's element past its
    /// place): each of `expected`'s types assignable to `found`'s at the
    /// position; `Fewer` where `found`, of no rest parameter, declares no
    /// parameter at a position a call may pass; `Narrower` where one does
    /// not take its argument.
    pub(super) fn signature_takes(
        &mut self,
        found: crate::prelude::SignatureId,
        expected: crate::prelude::SignatureId,
    ) -> Parameters {
        crate::this_construct::signature_takes(self.checker, found, expected)
    }

    /// The checker's symbol of the static named `name` that the class
    /// `class` of the script, or the nearest class it extends, declares
    /// (an own property over a field is the field's).
    pub(super) fn static_symbol(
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

    /// Whether the static accessor `name` of the class `class`, of no
    /// getter, is a setter alone that a rule after the check rejects at its
    /// name (rows `accessor-half-redefinition`, `setter-over-getter`,
    /// `super-write-below-setter`: O-156, O-159, O-166, `class_rules`, by
    /// the rule's own criterion, `class_rules::rejects_setter`, and its
    /// error there): a read of it, or a write through `super` below it,
    /// has that error as its root (`refused_elsewhere`), as the fixed
    /// program, whose setter has its getter, lowers them.
    pub(super) fn is_rejected_static_setter(
        &mut self,
        class: &TypeSymbol,
        name: &str,
    ) -> Result<bool, submilli_front_end::compiler_error::CompilerFailure> {
        // (No rule's error, no member searched: a program of no error is
        // the most of them.)
        if !self.has_errors() {
            return Ok(false);
        }
        let Some(declaration) = self
            .library
            .script()
            .and_then(|script| script.of_entry(class))
            .map(|script_type| script_type.declaration)
        else {
            return Ok(false);
        };
        let key = (declaration, name.to_string());
        if let Some(&known) = self.rejected_static_setters.get(&key) {
            return Ok(known);
        }
        let rejected = match self.static_declaration(class, name) {
            Some(setter) => {
                self.is_reported_at_node(setter.name(self.ast))?
                    && crate::class_rules::rejects_setter(self.checker, self.ast, setter)
            }
            None => false,
        };
        self.rejected_static_setters.insert(key, rejected);
        Ok(rejected)
    }

    /// The first declaration of a static named `name` of the class `class`
    /// of the script.
    pub(super) fn static_declaration(&mut self, class: &TypeSymbol, name: &str) -> Option<Node> {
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

/// Whether the value type `ty` is a generic function's, or names a type
/// parameter (a value a redeclared static's view does not convert, I-426).
pub(super) fn is_generic_value(ty: &submilli_front_end::Type) -> bool {
    super::literals::holds_generic_function(ty) || super::calls::names_type_variable(ty)
}

/// The name of the class the static `member` is reached through, or its
/// own class's.
fn running_name<'m>(member: ClassMember<'m>) -> &'m str {
    member
        .runs_on
        .map_or(member.owner.name.as_str(), |class| class.name.as_str())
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
/// (`Lowerer::accepts_parameters`, `Lowerer::signature_takes`).
pub(super) use crate::this_construct::Parameters;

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
            if let super::declarations::ShadowOver::Accessor { define, .. } = &shadow.over {
                taken.insert(define.clone());
            }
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
