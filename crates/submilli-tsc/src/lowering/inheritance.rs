//! Class inheritance (INT-063, D-419): a class of the script that extends
//! a class of the script or of the global scope (`class E extends Error`;
//! since INT-071, D-732, a class the host makes the objects of too,
//! `class Counter extends Map<string, number>`, whose constructor,
//! methods and accessors `super` reaches as a package's class's),
//! as upstream's front end writes one (`typechecker/infer/classes.rs`).
//!
//! - **The base.** The `extends` clause names a class, by its name: its
//!   entry is the parent of the class's entry and declaration
//!   (`ClassExtends`, with the type arguments of a generic base, INT-064:
//!   the checker's base type's, defaults filled in).
//!   The entry holds the class's own members; a member it inherits is read
//!   up the chain (`classes::ClassMember`). A class with no constructor of
//!   its own takes its base's parameters (the base's entry holds its own
//!   or the ones it took in turn): the entry's `constructor` and the
//!   declaration's `inherited_ctor_params`, upstream's
//!   `resolve_implicit_constructors`.
//! - **`super`.** `super(…)` is the `SuperCtorCall` of the parent, its
//!   arguments bound to the parent's constructor, a value of `void`;
//!   `super.m(…)` the `SuperMethodCall` of the class that declares `m`
//!   (the nearest along the chain, whose body the back end calls with the
//!   instance), its arguments bound to the method's and, of a method with
//!   type parameters of its own, the call's type arguments (CD-026,
//!   INT-071); of a static member,
//!   the `Call` of the base's static method, run on the class the member
//!   runs on (that class's copy of it, `static_copies`, INT-069); a base's
//!   static accessor's property read or written through `super` in a
//!   static member, its getter's or setter's call so run; a base's static
//!   field written through it, the running class's own property (D-435);
//!   `super.toString()` of a chain
//!   of the script's classes that declares none, `Object.prototype`'s
//!   `"[object Object]"` (D-428); through a base of the global scope
//!   (`Error`, or a prelude class extending it), the `SuperMethodCall` of
//!   that base (CD-021 (c), INT-070). A base's accessor's property through
//!   `super` (INT-070, CD-021): read, its getter's `SuperGet` (called, the
//!   call of its value); written, its setter's `SuperSet`, which every
//!   write route takes as any target's store (a compound, an update, a
//!   logical write, a value used, a pattern's or a loop's target,
//!   `member_writes`), the owner the nearest class of the base's chain
//!   whose prototype has the property ([`Lowerer::super_accessor`]). A
//!   method written through `super` (`super.m = f`) is the instance's own
//!   property, written on `this` (CD-022 (2)). Any other `super` is
//!   refused with its owner: an instance's field read through it (the
//!   pin's TS2855, which covers the refusal; a static field's read in a static member is
//!   the base's property, `lower_super_static_read`), an abstract
//!   accessor's or method's (TS2513, which covers it: the contract's abstract
//!   member has no body, CD-030), an accessor of no getter read (row
//!   `setter-only-read`, O-120, whose error covers it) or of no setter written (TS2540,
//!   which covers it), a method read as a value (D-433, owner EXT-001), another
//!   method every object has that no class of the chain declares
//!   (`super.toJson()`: CD-021 (c) calls `toString` alone, EXT-001); and
//!   refused where a rule of `class_rules` rejects it, its error covering
//!   the refusal: `super` of an object literal's method (row
//!   `super-object-literal`, O-154) and the value of `super(…)`
//!   (JavaScript's instance, the checker's `void`: row `super-call-value`,
//!   O-152).
//! - **What a subclass redeclares.** A field of the kind of the base's
//!   member of its name is the subclass's field: one whose type narrows
//!   the one its ancestors declare carries upstream's
//!   `FieldNarrowingCheck`, whose read throws a `TypeError` naming the
//!   field where the value is not of its type (row
//!   `field-redeclaration-narrowing`, the operator's O-163, `field_checks`,
//!   INT-121, superseding D-421's read of the value). A
//!   method over a base's bodyless optional method is upstream's own form
//!   (D-428). A getter alone over a base's pair has a setter that throws,
//!   as JavaScript's write of the property does (`classes`, D-428). What
//!   TypeScript accepts of another kind (INT-070, CD-022): a field or a
//!   parameter property over a method, the instance's own property over
//!   the prototype's member, flagged `over_prototype` wherever a class of
//!   the chain declares the name as a method or an accessor
//!   ([`Lowerer::is_over_prototype`]); an accessor over an abstract
//!   property, which defines no own property; a field or a parameter
//!   property over an abstract method or accessor, the instance's own
//!   property too (CD-030, INT-071, D-733: the abstract member defines
//!   nothing). Any other member of another kind is refused (D-422): the
//!   pin's errors (TS2423, TS2425, TS2426, TS2610, TS2611, TS2416, which
//!   cover the refusals, as no suppression directive hides one since
//!   PRF-002) and a bodyless optional method over a
//!   base's optional method (which the pin accepts: I-386, EXT-001). A
//!   setter
//!   alone over a base's getter is refused too, and a rule of
//!   `class_rules` rejects it, its error covering the refusal: over a
//!   pair row `accessor-half-redefinition` (O-156), over a getter alone,
//!   an abstract getter or an abstract pair row `setter-over-getter`
//!   (O-159). An abstract setter defines nothing and hides no getter.
//! - **`abstract`.** An abstract method or accessor is the contract's
//!   `abstract_member` (CD-030, SUB-2507; INT-071, D-733, superseding
//!   D-427's bodies that throw): it defines nothing on the prototype, as
//!   JavaScript's class has no member for it, so a base's member of the
//!   name stays the prototype's and a call before a subclass's field is
//!   set throws JavaScript's `TypeError`. What would reach one otherwise
//!   (an abstract class constructed, a class that leaves one
//!   unimplemented, a `super` call of one, a private one, each the pin's
//!   error, which covers the refusal since PRF-002) is refused. An
//!   abstract property defines no storage (CD-023's `abstract_property`,
//!   INT-070): an instance has no own property until a subclass's field,
//!   parameter property or write defines it.
//!
//! What a subclass inherits otherwise needs nothing of its own: a field, a
//! method and an accessor of a base are read, written and called through
//! the subclass's instance as through the base's (upstream's form, whose
//! layout puts the base's fields first), and a static of a base through
//! the subclass is the base's global or function, read at the subclass
//! (`inherited_static_receivers`).

use submilli_front_end::typed_ast::{TypedExprKind, TypedParam};
use submilli_front_end::{
    ClassExtends, Ident, MangledName, Param, Span, Type, TypeKind, TypeSymbol,
};

use super::alias_roots::RefusedArgument;
use super::classes::ClassMemberKind;
use super::declarations::ScriptType;
use super::script::{Lowerer, Step, Stop};
use super::spreads::GenericDefaults;
use super::validate::MethodKey;
use crate::prelude::{ModifierFlags, Node, SymbolFlags, SyntaxKind};

/// A base's accessor whose property an access through `super` reads or
/// writes (`Lowerer::super_accessor`, CD-021).
#[derive(Clone, Copy)]
pub(super) struct SuperAccessor<'l> {
    /// The class that declares it, the nearest of the base's chain whose
    /// prototype has the property.
    owner: &'l TypeSymbol,
    /// The property's name.
    name: &'l str,
    /// Whether it has a getter.
    getter: bool,
    /// Whether it has a setter.
    setter: bool,
}

/// The name the tree's class holds an accessor of the property `name` by that
/// is behind the instance's own data property of the name
/// ([`Lowerer::is_behind_own_data`]): one that no read of an instance asks for
/// (a class that declares it beside is refused, as one of two members of a
/// name is).
pub(super) fn name_behind_own_data(name: &str) -> String {
    format!("{name} of the prototype")
}

/// The base a class's `extends` clause names: a class's entry.
pub(super) struct ClassBase<'l> {
    /// The base's entry.
    pub(super) entry: &'l TypeSymbol,
    /// The base's type arguments.
    args: Vec<Type>,
    /// Its constructor's parameters: its own, or the ones it took in turn,
    /// at the type arguments the `extends` clause passes it.
    constructor: Vec<Param>,
    /// That constructor's visibility.
    constructor_visibility: submilli_front_end::Visibility,
}

impl ClassBase<'_> {
    /// The parent of the class's entry and declaration.
    pub(super) fn extends(&self) -> ClassExtends {
        ClassExtends {
            parent: self.entry.mangled_name.clone(),
            args: self.args.clone(),
        }
    }

    /// The parameters of the constructor a class with none of its own
    /// takes from this base.
    pub(super) fn constructor(&self) -> Vec<Param> {
        self.constructor.clone()
    }

    /// The visibility of that constructor.
    pub(super) fn constructor_visibility(&self) -> submilli_front_end::Visibility {
        self.constructor_visibility
    }
}

/// The declaration's `inherited_ctor_params` of a class with no
/// constructor of its own, whose entry's `constructor` holds the ones it
/// takes from its base, each named at the class (`span`, its name's), as
/// upstream's front end writes them, of the slot a constructor's own
/// parameter has (`parameters::typed_param`): one a call may leave out
/// holds `undefined` too.
pub(super) fn inherited_ctor_params(constructor: &[Param], span: Span) -> Vec<TypedParam> {
    constructor
        .iter()
        .map(|param| TypedParam {
            name: Ident {
                name: param.name.clone(),
                span,
            },
            ty: submilli_front_end::ObjectField::widen_optional(
                param.optional && !param.rest,
                param.ty.clone(),
            ),
            boxed: false,
            rest: param.rest,
            optional: param.optional,
            default: param.default.clone(),
        })
        .collect()
}

impl<'l> Lowerer<'l, '_> {
    /// The base of the class `script_type`, or `None` where it has no
    /// `extends` clause; refused where the base is no class this part
    /// lowers: a value that is no class's name
    /// (row `class-values`, EXT-001), a class of the script that is
    /// refused (its error's) or of a cycle of bases (the pin's TS2506).
    pub(super) fn class_base(&mut self, script_type: &ScriptType) -> Step<Option<ClassBase<'l>>> {
        let ast = self.ast;
        let declaration = script_type.declaration;
        let class = script_type.name();
        let Some(clause) = declaration
            .heritage_clauses(ast)
            .nodes(ast)
            .iter()
            .find(|clause| clause.token(ast) == SyntaxKind::ExtendsKeyword)
        else {
            return Ok(None);
        };
        // One base (more is the pin's TS1174, which covers them; none, its
        // TS1097, which stands past the clause's end: `extends {`).
        let Some(base) = clause.types(ast).nodes(ast).first() else {
            return Err(if self.has_errors() {
                Stop::Covered
            } else {
                self.refuse_kind(clause)
            });
        };
        let text = self.source_text(base);
        // Its name, in parentheses too (`extends (B)`).
        let expression = super::expressions::skip_parentheses(ast, base.expression(ast));
        // A class an import names is the class it imports (`import { B }
        // from "pkg"`): TypeScript's base is the alias's target.
        let symbol = self.symbol_at(expression);
        let symbol = self.resolved_alias(symbol);
        // A class of the script that is refused is the root; one refused
        // for a covered or rooted stop alone is a rooted use, which the
        // fixed program lowers (I-542): the class is built past it.
        if symbol.is_some() && self.is_refused(symbol) {
            if self.rooted_search.is_rooted_type_declaration(symbol) {
                // (Applied to a type argument refused for itself, the
                // fixed program refuses it there, I-549.)
                let arguments: Vec<Node> = base.type_arguments(ast).iter().collect();
                match self.refused_type_argument(symbol, &arguments) {
                    Some(RefusedArgument::Own(argument)) => {
                        let ty = self.checker.get_type_from_type_node(argument);
                        return Err(self.refuse_type_for_itself(base, ty));
                    }
                    Some(RefusedArgument::Elsewhere) => return Err(self.refused_elsewhere()),
                    None => {}
                }
                return Err(self.refuse_rooted(expression));
            }
            return Err(self.refused_elsewhere());
        }
        // A class the host makes the objects of (`Map`, `TextEncoder`,
        // since SUB-489 and SUB-2580..2582), which the global scope may
        // render as an interface beside the value of its name (`RegExp`,
        // D-703): the class is the base, as JavaScript's constructor is.
        let host = self.host_slot_class(expression);
        // By its name, or through an own module's namespace import
        // (`extends m.Cell`, INT-007).
        let named = symbol.is_some()
            && (expression.kind(ast) == SyntaxKind::Identifier
                || self.is_own_namespace_name(expression))
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS);
        let entry = if host.is_some() {
            host
        } else if named {
            match self.type_declaration(symbol) {
                super::declared::TypeDeclaration::Declared(entry, _)
                    if matches!(entry.kind, TypeKind::Class { .. }) =>
                {
                    Some(entry)
                }
                super::declared::TypeDeclaration::Script => return Err(self.refused_elsewhere()),
                _ => None,
            }
        } else {
            None
        };
        let Some(entry) = entry else {
            // A value of the global scope that the prelude declares as an
            // interface and its constructor (`RegExp`, `Uint8Array`), no
            // class (CD-025, rejected for now, D-430: owner EXT-001, with
            // the operator's repair).
            if expression.kind(ast) == SyntaxKind::Identifier
                && symbol.is_some()
                && self.declared_value(symbol).is_some()
            {
                let construct = format!(
                    "the base `{text}` of the class `{class}`, which the global scope declares as no class"
                );
                let note = format!(
                    "Submilli does not take a class that extends a built-in the global scope \
                     declares as no class (the operator's decision on CD-025, owner EXT-001): \
                     hold a `{text}` in a field and forward the methods the class needs to it"
                );
                return Err(self.refuse_with_note(base, &construct, note));
            }
            let construct =
                format!("the base `{text}` of the class `{class}`, which names no class");
            return Err(self.refuse(base, &construct));
        };
        let TypeKind::Class {
            generics,
            constructor,
            constructor_visibility,
            ..
        } = &entry.kind
        else {
            // A defence: the entry was matched as a class's above.
            return Err(self.refuse_kind(base));
        };
        // A class of the script that is not built yet is of a cycle of
        // bases (the pin's TS2506, at the name of each class of it), or
        // extends one: a class's bases are built before it otherwise
        // (`declarations::bases_first`), one declared after it too (the
        // pin's TS2449). The cycle's first class in the source is
        // refused at its name, which the pin's error covers; every other
        // class of it, and one that extends it, is rooted there.
        if let Some(parent) = self
            .library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            && parent.built().is_none()
        {
            if !self.is_first_of_base_cycle(declaration) {
                return Err(self.refused_elsewhere());
            }
            let name = declaration.name(ast);
            let at = if name.is_some() { name } else { base };
            let construct = format!("the class `{class}`, of a cycle of bases");
            return Err(self.refuse(at, &construct));
        }
        // A class of the global scope is one the validator admits as a
        // base, and its chain the one it follows past the tree's classes.
        if self
            .library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .is_none()
        {
            self.note_global_chain(entry);
        }
        let base_args = self.base_type_arguments(script_type, base, generics.len())?;
        // A generic base's constructor, as a class with none of its own
        // takes it: at the type arguments the clause passes (upstream's
        // `resolve_implicit_constructors`, which substitutes them).
        let bindings: std::collections::BTreeMap<&str, &Type> = generics
            .names
            .iter()
            .map(String::as_str)
            .zip(base_args.iter())
            .collect();
        let mut substituted = Vec::with_capacity(constructor.len());
        for param in constructor {
            let ty = match self.substituted(&param.ty, &bindings) {
                Ok(ty) => ty,
                Err(exceeded) => {
                    let span = self.span(base)?;
                    return Err(Stop::Failed(exceeded.into_failure(Some(span))));
                }
            };
            substituted.push(Param {
                ty,
                ..param.clone()
            });
        }
        Ok(Some(ClassBase {
            entry,
            args: base_args,
            constructor: substituted,
            constructor_visibility: *constructor_visibility,
        }))
    }

    /// The type arguments the `extends` clause `base` of the class
    /// `script_type` passes its base of `count` type parameters: those of
    /// the checker's base type of the class (TypeScript's
    /// `getBaseTypes`, which fills in a parameter's default), lowered.
    /// Refused where the clause writes more than the base declares or the
    /// checker gives no instance of the base of that many (the pin's
    /// TS2314 or TS2315, which covers it).
    fn base_type_arguments(
        &mut self,
        script_type: &ScriptType,
        base: Node,
        count: usize,
    ) -> Step<Vec<Type>> {
        let ast = self.ast;
        let written = base.type_arguments(ast).len();
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        let reference = self.checker.get_base_types(declared).first().copied();
        // (The base type of a class the global scope renders as an
        // interface, `RegExp`, is no reference: it has no type arguments.)
        let arguments = reference
            .and_then(|reference| self.type_arguments_of(reference))
            .unwrap_or_default();
        let (Some(arguments), true) = (arguments.get(..count), written <= count) else {
            let construct = format!(
                "the base `{}` of the class `{}`, of other type arguments than its type parameters",
                self.source_text(base),
                script_type.name()
            );
            return Err(self.refuse(base, &construct));
        };
        let mut lowered = Vec::with_capacity(count);
        for argument in arguments.iter().copied() {
            lowered.push(self.lower_type_at(argument, base)?);
        }
        Ok(lowered)
    }

    /// Notes the class `entry` of the global scope and the chain of the
    /// classes it extends (`externals.classes`, `externals.class_parents`),
    /// each class once.
    pub(super) fn note_global_chain(&mut self, entry: &'l TypeSymbol) {
        let mut class = entry;
        loop {
            let TypeKind::Class {
                extends, generics, ..
            } = &class.kind
            else {
                return;
            };
            // Its count of type parameters, whether or not a route noted the
            // class before (`instanceof` notes it alone, `classes`).
            self.externals
                .class_generics
                .insert(class.mangled_name.clone(), generics.len());
            self.externals.classes.insert(class.mangled_name.clone());
            let Some(extends) = extends else {
                return;
            };
            let Some((parent, _)) = self.library.type_by_mangled(&extends.parent) else {
                return;
            };
            // (Its parent, by which a chain noted before is told: `instanceof`
            // notes the class without one.)
            let noted = self
                .externals
                .class_parents
                .insert(class.mangled_name.clone(), parent.mangled_name.clone());
            if noted.is_some() {
                return;
            }
            class = parent;
        }
    }
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the class `declaration` is on a cycle of the script's
    /// classes' bases and is its first in the source.
    fn is_first_of_base_cycle(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        // (By file first: a package's modules' offsets are each their
        // file's.)
        let start = self.source_place(declaration);
        let mut first = start;
        let mut seen = rustc_hash::FxHashSet::default();
        let mut next = super::declarations::class_base_expression(ast, declaration);
        while let Some(expression) = next.take() {
            let symbol = self.symbol_at(expression);
            let Some(base) = self
                .library
                .script()
                .and_then(|script| script.of_symbol(symbol))
                .map(|script_type| script_type.declaration)
            else {
                return false;
            };
            if base == declaration {
                return first == start;
            }
            if !seen.insert(base) {
                // A cycle this class is not on.
                return false;
            }
            first = first.min(self.source_place(base));
            next = super::declarations::class_base_expression(ast, base);
        }
        false
    }

    /// The base's entry of the class whose member's body the walk is in.
    pub(super) fn current_base(&mut self) -> Option<&'l TypeSymbol> {
        let context = self.class_context.as_ref()?;
        let entry = self
            .library
            .script()?
            .of_declaration(context.declaration)?
            .built()?;
        let TypeKind::Class {
            extends: Some(extends),
            ..
        } = &entry.kind
        else {
            return None;
        };
        self.library
            .type_by_mangled(&extends.parent)
            .map(|(parent, _)| parent)
    }

    /// `super(…)`, the call `node` in the constructor of a class with a
    /// base: the `SuperCtorCall` of the base, its arguments bound to the
    /// base's constructor's parameters, a `void`. Anywhere else (the
    /// pin's TS2335, TS2337, TS17005) refused, which the checker's error
    /// covers.
    pub(super) fn lower_super_call(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let base = self.current_base().filter(|_| {
            self.in_constructor
                && self
                    .class_context
                    .as_ref()
                    .is_some_and(|context| !context.in_static)
        });
        let Some(base) = base else {
            return Err(self.refuse(node, "`super(…)` outside a derived class's constructor"));
        };
        // Its value, which JavaScript's is the instance (the checker's
        // `void`), is used: the rule of row `super-call-value` (O-152,
        // `class_rules`) rejects it, and its error covers this refusal (in
        // a parameter's default, the pin's TS2336 too). It is discarded
        // where it is a statement, a `for` loop's initializer or
        // incrementor (I-329), `void`'s operand, a comma's left operand,
        // or the right operand of a comma that is discarded in turn.
        if crate::class_rules::is_super_call_value_used(ast, node) {
            // A `return`'s value is the pin's TS2409 at the statement, which
            // covers it there.
            let at = crate::class_rules::returning_statement(ast, node).unwrap_or(node);
            return Err(self.refuse(at, "the value of `super(…)`"));
        }
        let TypeKind::Class { constructor, .. } = &base.kind else {
            return Err(self.refuse_kind(node));
        };
        self.refuse_type_arguments(node)?;
        let facts = self.parameter_facts(constructor);
        let args =
            self.bind_arguments(node, constructor, &facts, None, GenericDefaults::Refused)?;
        let mangled = submilli_front_end::mangle::extend(&base.mangled_name, "constructor");
        self.externals
            .functions
            .entry(mangled)
            .or_default()
            .insert(facts.arity(constructor, 0, false));
        Ok((
            TypedExprKind::SuperCtorCall {
                parent: base.mangled_name.clone(),
                args,
            },
            Type::Void,
        ))
    }

    /// `super.m(…)` (or `super["m"](…)`), the call `node` of the member
    /// `callee` read through `super`: of a method, the `SuperMethodCall`
    /// of the class that declares it (the back end calls its body with
    /// the instance), its arguments bound to the method's; of a static
    /// method, in a static member, the `Call` of the base's function; any
    /// other member is refused as its read is
    /// ([`Self::refuse_super_member`]).
    ///
    /// A key that is no literal (`super[key("m")](…)`, whose literal type
    /// names the member) is evaluated first, as JavaScript evaluates it
    /// before the member's read and the arguments: the key's
    /// `EffectThen` the call (I-403).
    pub(super) fn lower_super_method_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A base's field by its key, which no prototype has: the call of what
        // the read gives, which runs the key itself (`super_fields`).
        if self.absent_super_field(callee).is_some() {
            return self.lower_function_value_call(node, node.expression(ast), None);
        }
        if callee.kind(ast) != SyntaxKind::ElementAccessExpression
            || crate::element_keys::is_literal_key(ast, callee.argument_expression(ast))
        {
            return self.lower_super_named_call(node, callee);
        }
        let (effect, _) = self.lower_expression(callee.argument_expression(ast))?;
        let span = self.span(node)?;
        self.enter(node)?;
        let call = self
            .lower_super_named_call(node, callee)
            .and_then(|(kind, ty)| Ok((self.push_expr(kind, span, ty.clone())?, ty)));
        self.leave();
        let (result, ty) = call?;
        Ok((TypedExprKind::EffectThen { effect, result }, ty))
    }

    /// [`Self::lower_super_method_call`] of the member the callee names,
    /// its key's evaluation aside.
    fn lower_super_named_call(&mut self, node: Node, callee: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // An object literal's method's `super` is its prototype's, in a
        // class's member too.
        if self.is_in_object_literal_method(callee) {
            return Err(self.refuse_super_member(callee));
        }
        let symbol = self.expression_facts(callee).and_then(|facts| facts.symbol);
        if symbol.is_some_and(|symbol| self.is_member_of_refused_class(symbol)) {
            return Err(self.refused_elsewhere());
        }
        let member = symbol.and_then(|symbol| self.class_member(symbol));
        let in_class = self.current_base().is_some();
        // `toString` through a base of the global scope, whose prototype's
        // is `Error.prototype.toString` (no class of the chain declares
        // one): the `SuperMethodCall` of that base, the first class of the
        // chain the script does not declare (CD-021 (c)).
        if member.is_none()
            && in_class
            && symbol.is_some_and(|symbol| self.is_object_to_string(symbol))
            && self.call_arguments(node).is_empty()
            && let Some(owner) = self.error_base()
        {
            return self.lower_super_error_to_string(callee, owner);
        }
        match member.map(|member| (member.owner, member.kind)) {
            Some((owner, ClassMemberKind::Method(name, sig))) if in_class => {
                // An abstract method, which JavaScript's class does not
                // define (the pin's TS2513, which covers the refusal): the
                // contract's `abstract_member` has no body a `super` call
                // runs (CD-030, as an abstract accessor read through `super`
                // is).
                if sig.abstract_member {
                    let construct = format!(
                        "the call through `super` of the abstract method `{name}` of the class `{}`",
                        owner.name
                    );
                    return Err(self.refuse(node, &construct));
                }
                // A method of type parameters of its own is called with
                // the call's type arguments, which its body's run-time
                // tests read (`SuperMethodCall.type_args`, CD-026,
                // SUB-2501): lowered after the arguments, as a method
                // call's are.
                let method = super::calls::Method {
                    owner,
                    key: submilli_front_end::MemberKey::Named(name),
                    sig,
                    overload: None,
                    at: callee,
                };
                let signature = self.resolved_signature(node);
                let method = self.called_method(node, &method, signature)?;
                if method.generics().is_empty() {
                    self.refuse_type_arguments(node)?;
                }
                let facts = self.parameter_facts(method.params());
                let args = self.bind_arguments(
                    node,
                    method.params(),
                    &facts,
                    None,
                    GenericDefaults::Refused,
                )?;
                let type_args = self.method_type_arguments(node, &method, signature)?;
                self.externals
                    .methods
                    .entry((
                        owner.mangled_name.clone(),
                        MethodKey::Named(name.to_string()),
                    ))
                    .or_default()
                    .insert(facts.arity(method.params(), type_args.len(), false));
                let at = match callee.kind(ast) {
                    SyntaxKind::PropertyAccessExpression => callee.name(ast),
                    _ => callee.argument_expression(ast),
                };
                let name = Ident {
                    name: name.to_string(),
                    span: self.span(at)?,
                };
                let ty = self.recorded_type(node)?;
                Ok((
                    TypedExprKind::SuperMethodCall {
                        type_args,
                        owner: owner.mangled_name.clone(),
                        name,
                        args,
                    },
                    ty,
                ))
            }
            // Run on the class the static member runs on (`this`): its
            // copy of the base's method where it has one
            // (`static_copies`).
            Some((_, ClassMemberKind::StaticMethod(_, sig))) if in_class => {
                // (Of a dependency's class, the entry its subclass below
                // lists, `dependency_statics`.)
                let member = member.map(|member| self.static_of_base(member));
                let sig = match member.map(|member| member.kind) {
                    Some(ClassMemberKind::StaticMethod(_, found)) => found,
                    _ => sig,
                };
                let below = member.is_some_and(|member| member.declared.is_some());
                let member = match (member, self.running_class()) {
                    (Some(member), Some(running)) => member.reached_through(running),
                    // A defence: a static's `super` is in a static member,
                    // of a class.
                    (Some(member), None) => member,
                    (None, _) => return Err(self.refuse_kind(node)),
                };
                if let Some(running) = member.runs_on
                    && let Some(stop) = self.refuse_dependency_static(callee, member, running)
                {
                    return Err(stop);
                }
                // (In a held static method, a method that reads `this` runs
                // on a class it is no one of, `static_copies`.)
                if self.is_copy(member, super::static_copies::Half::Method)
                    && let Some(stop) = self.refuse_held_super(callee)
                {
                    return Err(stop);
                }
                let mangled =
                    self.called_static_function(member, super::static_copies::Half::Method);
                // (A static `super` names the base's method as JavaScript
                // binds it, by the class that declares the call, so the
                // call takes that method's parameters: never a copy's
                // redeclaration below the checker's, D-918.)
                self.lower_static_call(node, (member.owner, mangled), sig, below)
            }
            // A static method a write names, held in a static field (or a
            // static field of a function's type): the call of the value
            // `super.s` reads (`lower_super_static_read`).
            Some((_, ClassMemberKind::StaticField(..)))
                if in_class
                    && self
                        .class_context
                        .as_ref()
                        .is_some_and(|context| context.in_static) =>
            {
                self.lower_function_value_call(node, callee, None)
            }
            // A base's accessor's property called (`super.f()` of a getter
            // that gives a function): the call of the value its getter
            // gives (`SuperGet`, CD-021 (a)).
            Some((_, ClassMemberKind::Field(..))) if self.super_accessor(callee).is_some() => {
                // (As written: `super.f!()` is of the function.)
                self.lower_function_value_call(node, node.expression(ast), None)
            }
            // An optional method of no body (`super.m && super.m()`), which
            // no prototype has: the call of what `super.m` reads.
            Some((_, ClassMemberKind::Field(..))) if self.is_absent_super_method(callee) => {
                self.lower_function_value_call(node, node.expression(ast), None)
            }
            // A static of a built-in's constructor (`super.from(s)`).
            None if in_class && self.is_super_host_static(callee) => {
                match self.super_host_static_method(callee) {
                    Some((receiver, method)) => self.lower_method_call(node, receiver, &method),
                    // A property that holds a function: its value called.
                    None => self.lower_function_value_call(node, callee, None),
                }
            }
            // `Object`'s `toString`, which no class of the chain declares,
            // called through `super` in an instance's member of a class
            // whose chain is the script's: `Object.prototype.toString`
            // run on the instance, `"[object Object]"` (a class of the
            // script has no `Symbol.toStringTag`).
            None if in_class
                && symbol.is_some_and(|symbol| self.is_object_to_string(symbol))
                && self.call_arguments(node).is_empty()
                && self.chain_is_the_scripts() =>
            {
                Ok((
                    TypedExprKind::String("[object Object]".to_string()),
                    Type::String,
                ))
            }
            // Another method every object has, which no class of the
            // chain declares (`super.toJson()`), or `toString` with
            // arguments or through a base of no prelude's: the contract
            // calls the prototype's own `toString()` of a prelude's base
            // alone through `super` (CD-021 (c); owner EXT-001).
            None if in_class && symbol.is_some() => {
                let text = self.source_text(callee);
                let construct =
                    format!("the call of `{text}`, a method no class of the chain declares");
                Err(self.refuse(callee, &construct))
            }
            _ => Err(self.refuse_super_member(callee)),
        }
    }

    /// `super.toString()` (the callee `callee`) through the base of the
    /// global scope `owner` (`Self::error_base`): the `SuperMethodCall` of
    /// its prototype's `toString`, a `string`.
    fn lower_super_error_to_string(
        &mut self,
        callee: Node,
        owner: MangledName,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let at = match callee.kind(ast) {
            SyntaxKind::PropertyAccessExpression => callee.name(ast),
            _ => callee.argument_expression(ast),
        };
        let name = Ident {
            name: "toString".to_string(),
            span: self.span(at)?,
        };
        self.externals.prototype_to_strings.insert(owner.clone());
        self.externals
            .methods
            .entry((owner.clone(), MethodKey::Named("toString".to_string())))
            .or_default()
            .insert(super::validate::Arity {
                params: 0,
                packs_rest: false,
                type_arguments: 0,
                predicate: false,
                defaults_to_array: false,
            });
        Ok((
            TypedExprKind::SuperMethodCall {
                type_args: Vec::new(),
                owner,
                name,
                args: Vec::new(),
            },
            Type::String,
        ))
    }

    /// Whether `symbol` is the `toString` of the global scope's `Object`.
    fn is_object_to_string(&mut self, symbol: crate::prelude::SymbolId) -> bool {
        let name = self.checker.sym(symbol).name;
        crate::sources::literal_text(self.ast.names.text(&name)) == "toString"
            && self.is_object_symbol(symbol)
    }

    /// Whether `symbol` is a member of the global scope's `Object`, which
    /// every object has (the prelude's `toString` and `toJson`).
    pub(super) fn is_object_symbol(&mut self, symbol: crate::prelude::SymbolId) -> bool {
        let parent = self.checker.sym(symbol).parent;
        if parent.is_nil() {
            return false;
        }
        let parent_name = self.checker.sym(parent).name;
        // (Declared by the global scope: a declaration of a file of the
        // library.)
        crate::sources::literal_text(self.ast.names.text(&parent_name)) == "Object"
            && self
                .checker
                .sym(symbol)
                .declarations
                .first()
                .is_some_and(|&declaration| !self.is_script_declaration(declaration))
    }

    /// Whether every class of the chain of the class whose instance's
    /// member the walk is in is a class of the script, which declares no
    /// `Symbol.toStringTag` (no base of the global scope).
    fn chain_is_the_scripts(&mut self) -> bool {
        let Some(context) = self.class_context.as_ref() else {
            return false;
        };
        if context.in_static {
            return false;
        }
        let Some(script) = self.library.script() else {
            return false;
        };
        let Some(mut entry) = script
            .of_declaration(context.declaration)
            .and_then(super::declarations::ScriptType::built)
        else {
            return false;
        };
        let mut seen = rustc_hash::FxHashSet::default();
        loop {
            if !seen.insert(&entry.mangled_name) {
                return false;
            }
            let TypeKind::Class { extends, .. } = &entry.kind else {
                return false;
            };
            let Some(extends) = extends else {
                return true;
            };
            match script
                .of_mangled(&extends.parent)
                .and_then(|base| base.built())
            {
                Some(base) => entry = base,
                None => return false,
            }
        }
    }

    /// The first class of the global scope along the chain of the class
    /// whose instance's member the walk is in, where it is `Error` or a
    /// class of the prelude that extends it (`TypeError`), whose
    /// prototype's `toString` is `Error.prototype.toString`: the owner
    /// upstream's back end calls a `SuperMethodCall` of `toString` on.
    /// `None` in a static member, for a chain the script alone declares,
    /// and for one through another class of the global scope (a package's).
    fn error_base(&mut self) -> Option<MangledName> {
        let context = self.class_context.as_ref()?;
        if context.in_static {
            return None;
        }
        let script = self.library.script()?;
        let mut entry = script
            .of_declaration(context.declaration)
            .and_then(super::declarations::ScriptType::built)?;
        let mut seen = rustc_hash::FxHashSet::default();
        // Up the script's classes, to the first base it does not declare.
        let first = loop {
            if !seen.insert(entry.mangled_name.clone()) {
                return None;
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &entry.kind
            else {
                return None;
            };
            match script.of_mangled(&extends.parent) {
                Some(base) => entry = base.built()?,
                None => break extends.parent.clone(),
            }
        };
        // Up the prelude's classes, to `Error`.
        let error = submilli_front_end::mangle::prelude("Error");
        let mut next = Some(first.clone());
        while let Some(current) = next.take() {
            if !submilli_front_end::mangle::is_builtin(&current) || !seen.insert(current.clone()) {
                return None;
            }
            if current == error {
                return Some(first);
            }
            let (class, _) = self.library.type_by_mangled(&current)?;
            let TypeKind::Class { extends, .. } = &class.kind else {
                return None;
            };
            next = extends.as_ref().map(|extends| extends.parent.clone());
        }
        None
    }

    /// `super.s` read (not written) in a static member of a derived class,
    /// of a static field of the base's chain (a held static method's too,
    /// `static_shadows`): JavaScript reads the base's own property or its
    /// chain's, which is the class's above, its own property over the field
    /// where it has one (`inherited_static_read_kind`), at the field's type.
    /// `None` for any other access.
    pub(super) fn lower_super_static_read(
        &mut self,
        node: Node,
    ) -> Step<Option<(TypedExprKind, Type)>> {
        let ast = self.ast;
        let in_static = self
            .class_context
            .as_ref()
            .is_some_and(|context| context.in_static);
        if !in_static
            || (crate::ast::is_assignment_target(ast, node) && !is_read_target(ast, node))
            || self.is_in_object_literal_method(node)
            || self.current_base().is_none()
        {
            return Ok(None);
        }
        let Some(member) = self
            .expression_facts(node)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| self.class_member(symbol))
        else {
            return Ok(None);
        };
        // A dependency's subclass of the class that declares it lists it
        // as its own (`super.s` in a static of `Mine extends Sub`): its
        // entry, or a refusal where the use has no lowering
        // (`dependency_statics`).
        let member = self.static_of_base(member);
        if let Some(running) = self.running_class()
            && let Some(stop) = self.refuse_dependency_half(
                node,
                super::static_copies::Half::Getter,
                member,
                running,
            )
        {
            return Err(stop);
        }
        // (The base's own `name`, where the static is of a class above it.)
        if super::class_own_names::is_own_of_every_class(member.name())
            && let Some(base) = self.current_base()
            && base.mangled_name != member.owner.mangled_name
            && let Some(own) = self.own_name_of(member, base)
        {
            return self.own_name_value(node, own, None).map(Some);
        }
        // A static accessor's property: its getter's call, run on the
        // class the static member runs on (`this`), that class's copy of
        // it where it has one (`static_copies`). One of no getter reads
        // `undefined` in JavaScript, where TypeScript types the setter's
        // value (row `setter-only-read`, O-120, its error).
        if let ClassMemberKind::StaticAccessor(property, accessor) = member.kind {
            let Some(ty) = accessor.getter.clone() else {
                if self.is_rejected_static_setter(member.owner, property)? {
                    return Err(self.refused_elsewhere());
                }
                let construct = format!(
                    "the static accessor `{}.{property}` of no getter, read",
                    member.owner.name
                );
                return Err(self.refuse(node, &construct));
            };
            // A defence: `in_static` holds, so a class runs it.
            let Some(running) = self.running_class() else {
                return Ok(None);
            };
            let member = member.reached_through(running);
            if self.is_copy(member, super::static_copies::Half::Getter)
                && let Some(stop) = self.refuse_held_super(node)
            {
                return Err(stop);
            }
            let mangled = self.called_static_function(member, super::static_copies::Half::Getter);
            let kind = TypedExprKind::Call {
                mangled,
                args: Vec::new(),
                type_predicate: None,
            };
            return Ok(Some((kind, ty)));
        }
        let ClassMemberKind::StaticField(name, sig) = member.kind else {
            return Ok(None);
        };
        let Some(entry) = self.class_context.as_ref().and_then(|context| {
            self.library
                .script()?
                .of_declaration(context.declaration)?
                .built()
        }) else {
            return Ok(None);
        };
        let ty = submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
        let span = self.span(node)?;
        let kind = self.inherited_static_read_kind(entry, name, span)?;
        Ok(Some((kind, ty)))
    }

    /// The base's accessor whose property the access `access` through
    /// `super` (`super.x`, `super["x"]`: a key of a literal) reads or
    /// writes, in an instance's member of a derived class (not an object
    /// literal's method): the checker's member, a property that its class
    /// (the nearest of the base's chain whose prototype has it) declares
    /// as an accessor, with its concrete halves (an abstract half defines
    /// nothing, CD-030: an accessor of abstract halves alone is none).
    /// `None` for any other access.
    pub(super) fn super_accessor(&mut self, access: Node) -> Option<SuperAccessor<'l>> {
        let ast = self.ast;
        if !crate::class_rules::is_super_access(ast, access)
            || self.is_in_object_literal_method(access)
            || self
                .class_context
                .as_ref()
                .is_none_or(|context| context.in_static)
            || self.current_base().is_none()
            || (access.kind(ast) == SyntaxKind::ElementAccessExpression
                && !crate::element_keys::is_literal_key(ast, access.argument_expression(ast)))
        {
            return None;
        }
        let symbol = self.expression_facts(access)?.symbol?;
        // (`super.lastIndex` below an accessor of the name calls the accessor
        // on the prototype, which the tree's class holds by another name.)
        let behind = crate::class_rules::own_data_property(self.checker, ast, symbol).is_some();
        let (owner, name) = if behind {
            let (_, holder) = self.class_member_declaration(symbol)?;
            let owner = self.library.script()?.of_declaration(holder)?.built()?;
            (
                owner,
                name_behind_own_data(&self.member_symbol_name(symbol)),
            )
        } else {
            let member = self.class_member(symbol)?;
            let ClassMemberKind::Field(name, _) = member.kind else {
                return None;
            };
            (member.owner, name.to_string())
        };
        let TypeKind::Class { accessors, .. } = &owner.kind else {
            return None;
        };
        // An abstract half defines nothing on the prototype (CD-030): of
        // an accessor whose halves are all abstract none is called (the
        // pin's TS2513 through `super`, which covers its refusal as its
        // member), and beside a concrete half
        // (the pin's TS2676) the abstract one is a half the class does
        // not have, as JavaScript's.
        let (mut getter, mut setter) = (None, None);
        for accessor in accessors
            .iter()
            .filter(|accessor| accessor.name() == name && !accessor.abstract_member())
        {
            match accessor {
                submilli_front_end::AccessorSig::Getter { .. } => getter = Some(accessor.name()),
                submilli_front_end::AccessorSig::Setter { .. } => setter = Some(accessor.name()),
            }
        }
        Some(SuperAccessor {
            owner,
            name: getter.or(setter)?,
            getter: getter.is_some(),
            setter: setter.is_some(),
        })
    }

    /// Whether the accessor `member` of a class of the script is behind the
    /// instance's own data property of its name (`get lastIndex()` of a
    /// subclass of `RegExp`, [`crate::class_rules::own_data_property`]): no
    /// read or write of an instance reaches it, only one through `super`, so
    /// the tree's class holds it as [`name_behind_own_data`] (I-629).
    pub(super) fn is_behind_own_data(&mut self, member: Node) -> bool {
        if !matches!(
            member.kind(self.ast),
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
        ) {
            return false;
        }
        let symbol = self.checker.get_symbol_of_declaration(member);
        !symbol.is_nil()
            && crate::class_rules::own_data_property(self.checker, self.ast, symbol).is_some()
    }

    /// Whether the access `access` through `super`, in an instance's member
    /// of a class, names an optional method of no body (`m?(): number`) of
    /// its base: `super.m` reads the base's prototype, where none is (a class
    /// above that gave it one would make the method required, the pin's
    /// error, and a write of `prototype` is row `prototype-mutation`'s).
    pub(super) fn is_absent_super_method(&mut self, access: Node) -> bool {
        let ast = self.ast;
        let in_instance = crate::class_rules::is_super_access(ast, access)
            && !self.is_in_object_literal_method(access)
            && self
                .class_context
                .as_ref()
                .is_some_and(|context| !context.in_static)
            && self.current_base().is_some()
            && !crate::ast::is_assignment_target(ast, access)
            && (access.kind(ast) != SyntaxKind::ElementAccessExpression
                || crate::element_keys::is_literal_key(ast, access.argument_expression(ast)));
        in_instance
            && self
                .expression_facts(access)
                .and_then(|facts| facts.symbol)
                .and_then(|symbol| self.class_member_declaration(symbol))
                .is_some_and(|(declaration, _)| {
                    super::classes::is_method_signature(ast, declaration)
                })
    }

    /// The read `node` of an optional method that no prototype has
    /// ([`Self::is_absent_super_method`]): `undefined`, or, where TypeScript
    /// proved it a function (after a test, which fails, or by `!`, before a
    /// call), the `TypeError` JavaScript's call of it throws.
    pub(super) fn lower_absent_super_method(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ty = self.access_type(node, None)?;
        let message = format!("{} is not a function", self.source_text(node));
        if !ty.holds_undefined() {
            return self.thrown_value(node, message, ty);
        }
        if self.starts_chain_at(node) {
            // (The value a chain tests, `super.m?.()`, is of the type whose
            // present part it calls.)
            let span = self.span(node)?;
            let (cond, then_, else_) = self.below(node, 1, |lowerer| {
                let cond = lowerer.push_expr(TypedExprKind::Boolean(false), span, Type::Boolean)?;
                let present = super::structures::without_undefined(ty.clone());
                let (thrown, present) = lowerer.thrown_value(node, message, present)?;
                let then_ = lowerer.push_expr(thrown, span, present)?;
                let else_ = lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
                Ok((cond, then_, else_))
            })?;
            return Ok((TypedExprKind::Ternary { cond, then_, else_ }, ty));
        }
        Ok((TypedExprKind::Undefined, Type::Undefined))
    }

    /// Whether the access `node` is what an optional chain tests
    /// (`super.m?.()`), in parentheses too.
    fn starts_chain_at(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut parent = node.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            parent = parent.parent(ast);
        }
        parent.question_dot_token(ast).is_some()
    }

    /// The name of the accessor the access `access` through `super` names,
    /// at its name or its literal key.
    fn super_member_name(&mut self, access: Node, name: &str) -> Step<Ident> {
        let ast = self.ast;
        let at = match access.kind(ast) {
            SyntaxKind::PropertyAccessExpression => access.name(ast),
            _ => access.argument_expression(ast),
        };
        Ok(Ident {
            name: name.to_string(),
            span: self.span(at)?,
        })
    }

    /// The read `node` of the base's accessor `accessor` through `super`,
    /// of the type `ty` (`None`: the checker's type of the read): its
    /// getter's call on the instance, `SuperGet` (CD-021 (a)). One of no
    /// getter reads `undefined` in JavaScript where TypeScript types the
    /// setter's value (row `setter-only-read`, O-120, its error).
    pub(super) fn lower_super_get(
        &mut self,
        node: Node,
        accessor: SuperAccessor<'l>,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        if !accessor.getter {
            let text = self.source_text(node);
            let construct = format!("the accessor `{text}` of no getter, read");
            return Err(self.refuse(node, &construct));
        }
        let ty = self.access_type(node, ty)?;
        let name = self.super_member_name(node, accessor.name)?;
        self.note_dependency_accessor(accessor, true);
        Ok((
            TypedExprKind::SuperGet {
                owner: accessor.owner.mangled_name.clone(),
                name,
            },
            ty,
        ))
    }

    /// The store of the base's accessor `accessor` that the target `node`
    /// writes through `super`: its setter's call on the instance with the
    /// value, `SuperSet` (CD-021 (b)). One of no setter is the pin's
    /// TS2540, which covers its refusal (JavaScript throws a
    /// `TypeError`).
    pub(super) fn super_written(
        &mut self,
        node: Node,
        accessor: SuperAccessor<'l>,
    ) -> Step<super::elements::Written> {
        if !accessor.setter {
            let construct = format!(
                "the property `{}` of the class `{}` that only a getter declares, written",
                accessor.name, accessor.owner.name
            );
            return Err(self.refuse(node, &construct));
        }
        let name = self.super_member_name(node, accessor.name)?;
        self.note_dependency_accessor(accessor, false);
        Ok(super::elements::Written::SuperSetter {
            owner: accessor.owner.mangled_name.clone(),
            name,
        })
    }

    /// Notes the half (`getter`) of `accessor` called through `super`
    /// where its class is not of the tree (a package's, or one of the
    /// global scope a class of the tree extends, `Map`): the back end
    /// imports it with the class's declaration (the validator's
    /// `super_accessors`).
    fn note_dependency_accessor(&mut self, accessor: SuperAccessor<'_>, getter: bool) {
        let owner = &accessor.owner.mangled_name;
        if !self.is_own_mangled(owner) {
            self.externals.super_accessors.insert((
                owner.clone(),
                accessor.name.to_string(),
                getter,
            ));
        }
    }

    /// The refusal of the member `node` (`super.x`, `super["x"]`) read
    /// through `super` and not called as a method, where it is no base's
    /// accessor ([`Self::super_accessor`]): a method read as a value
    /// (D-433, owner EXT-001), a base's field (the pin's TS2855) or
    /// abstract accessor (TS2513), each covered by its error, or a `super` outside a
    /// derived class's member (the pin's TS2335, TS2660), which the
    /// checker's error covers.
    pub(super) fn refuse_super_member(&mut self, node: Node) -> Stop {
        let text = self.source_text(node);
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol);
        if symbol.is_some_and(|symbol| self.is_member_of_refused_class(symbol)) {
            return self.refused_elsewhere();
        }
        let member = symbol.and_then(|symbol| self.class_member(symbol));
        let construct = match member.map(|member| member.kind) {
            // An object literal's method reads its prototype's (row
            // `super-object-literal`, whose rule rejects it, O-154,
            // `class_rules`), in a class's member too.
            _ if self.is_in_object_literal_method(node) => {
                "`super` in an object literal's method".to_string()
            }
            _ if self.current_base().is_none() => {
                "`super` outside a derived class's member".to_string()
            }
            // Written (`super.x = 1`, a pattern's or a loop's target).
            _ if crate::ast::is_assignment_target(self.ast, node) => {
                format!("the member `{text}` of a base written through `super`")
            }
            Some(ClassMemberKind::Method(..) | ClassMemberKind::StaticMethod(..)) => {
                let construct = format!("the method `{text}` read as a value");
                let note = super::classes::unbound_method_note();
                return self.refuse_with_note(node, &construct, note);
            }
            _ => format!("the member `{text}` of a base read through `super`"),
        };
        self.refuse(node, &construct)
    }
}

/// Whether the write target `node` is read too, before its write: out of
/// its parentheses, the left operand of a compound or a logical
/// assignment (`super.s += 1`, `super.s ??= 1`), or the operand of `++` or
/// `--`.
pub(super) fn is_read_target(ast: &crate::ast::Ast, node: Node) -> bool {
    let mut target = node;
    while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        target = target.parent(ast);
    }
    let parent = target.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::BinaryExpression => {
            parent.left(ast) == target
                && crate::ast::is_compound_assignment(parent.operator_token(ast).kind(ast))
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => matches!(
            parent.operator(ast),
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
        ),
        _ => false,
    }
}

impl Lowerer<'_, '_> {
    /// Whether the access `access` through `super` (`super.x`,
    /// `super["x"]`), a write's target (`=`, a pattern's or a loop's;
    /// TypeScript's TS2855), writes
    /// the instance's own property as `this.x` would: in an instance's
    /// member of a derived class, of a field the chain declares (no
    /// accessor's property), where no class of the base's chain declares
    /// an accessor or a method of the name, or of a method, where the
    /// nearest class of the base's chain that declares the name on its
    /// prototype declares that method (CD-022 (2)), so that JavaScript's
    /// `[[Set]]` from the base's prototype finds a data property or none
    /// and writes the receiver's own (`__proto__`, `Object.prototype`'s
    /// accessor, is no such name), or of a member of every object no class
    /// of the chain declares (`super.toString = f`, CD-022 (2)). A compound
    /// write reads it too, which is refused (a field's read is the pin's
    /// TS2855, a method's a method read as a value, D-433, EXT-001).
    pub(super) fn super_write_is_this(&mut self, access: Node) -> bool {
        let ast = self.ast;
        if !crate::ast::is_assignment_target(ast, access)
            || self.is_in_object_literal_method(access)
            || self
                .class_context
                .as_ref()
                .is_none_or(|context| context.in_static)
        {
            return false;
        }
        let Some(base) = self.current_base() else {
            return false;
        };
        let Some(symbol) = self.expression_facts(access).and_then(|facts| facts.symbol) else {
            return false;
        };
        // A field or a method of the chain; or a member of every object
        // (`super.toString = f`), `Object.prototype`'s data property past
        // the chain, which `[[Set]]` writes as the receiver's own too.
        let (name, method, of_object) = match self.class_member(symbol).map(|member| member.kind) {
            Some(ClassMemberKind::Field(name, _)) => (name.to_string(), false, false),
            Some(ClassMemberKind::Method(name, _)) => (name.to_string(), true, false),
            Some(_) => return false,
            None if self.is_object_symbol(symbol) => {
                let name = self.checker.sym(symbol).name;
                (
                    crate::sources::literal_text(self.ast.names.text(&name)),
                    true,
                    true,
                )
            }
            None => return false,
        };
        let name = name.as_str();
        if name == "__proto__" {
            return false;
        }
        // Up the base's chain, to the nearest class whose prototype has
        // the name: of a field, none; of a method, its method, a data
        // property, which `[[Set]]` writes as the receiver's own (CD-022
        // (2)); of a member of every object, none (the global scope's
        // `Object`'s past the chain).
        let mut next = Some(base);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(class) = next.take() {
            if !seen.insert(class.mangled_name.clone()) {
                return false;
            }
            let TypeKind::Class {
                methods,
                accessors,
                extends,
                ..
            } = &class.kind
            else {
                return false;
            };
            let accessor = accessors.iter().any(|accessor| accessor.name() == name);
            if accessor || methods.contains_key(name) {
                return method && !accessor;
            }
            next = match extends {
                Some(extends) => match self.library.type_by_mangled(&extends.parent) {
                    Some((parent, _)) => Some(parent),
                    None => return false,
                },
                None => None,
            };
        }
        !method || of_object
    }

    /// The refusal of `node`, an access or a call, where the chain of
    /// receivers it reads ends at the `super` of an object literal's
    /// method (`super.toString().length`): "`super` in an object literal's
    /// method" (row `super-object-literal`, whose rule's error, O-154,
    /// `class_rules`, covers it). `None` otherwise.
    pub(super) fn refuse_object_literal_super_root(&mut self, node: Node) -> Option<Stop> {
        let ast = self.ast;
        let mut root = node;
        loop {
            root = match root.kind(ast) {
                SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::ParenthesizedExpression => root.expression(ast),
                _ => break,
            };
        }
        // At the access through `super`, as its read's refusal is.
        let access = root.parent(ast);
        (root.kind(ast) == SyntaxKind::SuperKeyword
            && crate::class_rules::is_super_access(ast, access)
            && self.is_in_object_literal_method(root))
        .then(|| self.refuse(access, "`super` in an object literal's method"))
    }

    /// Whether the `super` of `node` is of an object literal's method (the
    /// container TypeScript reads it by, `getSuperContainer`, past arrow
    /// functions).
    fn is_in_object_literal_method(&self, node: Node) -> bool {
        let ast = self.ast;
        let container = crate::ast::get_super_container(ast, node, false);
        container.is_some()
            && matches!(
                container.kind(ast),
                SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
            )
            && container.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
    }
}

/// What a class's member is, by the slot the contract's class layout gives
/// it: a field (a data property), an accessor's property, or a method.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotKind {
    Field,
    Accessor,
    Method,
}

impl SlotKind {
    fn noun(self) -> &'static str {
        match self {
            SlotKind::Field => "field",
            SlotKind::Accessor => "accessor",
            SlotKind::Method => "method",
        }
    }

    /// The kind of the instance member `name` that the class `entry`
    /// declares, if it declares one. A private name (`#x`) is the class's
    /// own member, which no member of a subclass named by its text (`"#x"`)
    /// redeclares (`private_names`).
    pub(super) fn of(entry: &TypeSymbol, name: &str) -> Option<Self> {
        let TypeKind::Class {
            fields,
            methods,
            accessors,
            ..
        } = &entry.kind
        else {
            return None;
        };
        if methods.get(name).is_some_and(|method| !method.private_name) {
            Some(SlotKind::Method)
        } else if accessors.iter().any(|accessor| {
            accessor.name() == name
                && !matches!(
                    accessor,
                    submilli_front_end::AccessorSig::Getter {
                        private_name: true,
                        ..
                    } | submilli_front_end::AccessorSig::Setter {
                        private_name: true,
                        ..
                    }
                )
        }) {
            Some(SlotKind::Accessor)
        } else if fields.get(name).is_some_and(|field| {
            // An internal slot of a class Submilli declares (`[[MapData]]`)
            // is no member TypeScript sees: a subclass's member of the
            // name redeclares nothing.
            !field.private_name
                && !submilli_front_end::package_declaration::is_internal_slot(
                    entry.mangled_name.as_str(),
                    name,
                    field,
                )
        }) {
            Some(SlotKind::Field)
        } else {
            None
        }
    }
}

impl<'l> Lowerer<'l, '_> {
    /// Refuses the accessor `at` (`name`) of the class `class` where the
    /// class declares the setter of the property alone and `base`, the
    /// nearest class of its chain that declares it, a getter: JavaScript's
    /// property of the subclass has no getter (a read is `undefined`),
    /// where the contract's layout keeps the base's getter (its vtable's
    /// slot), and no form of the contract reads `undefined` at the
    /// property's type. A rule of `class_rules` rejects it, and its error
    /// covers this refusal: over a base's pair row
    /// `accessor-half-redefinition` (O-156), over a getter alone or an
    /// abstract pair (which defines no getter) row `setter-over-getter`
    /// (O-159).
    fn refuse_half_accessor(
        &mut self,
        class: &str,
        base: &'l TypeSymbol,
        at: Node,
        name: &str,
    ) -> Step<()> {
        let ast = self.ast;
        let halves = |kinds: &mut dyn Iterator<Item = bool>| {
            let (mut getter, mut setter) = (false, false);
            for is_getter in kinds {
                if is_getter {
                    getter = true;
                } else {
                    setter = true;
                }
            }
            (getter, setter)
        };
        // An abstract setter defines nothing in JavaScript: the base's
        // getter stays the property's, as the contract's layout keeps it.
        if at.modifier_flags(ast).intersects(ModifierFlags::ABSTRACT) {
            return Ok(());
        }
        // (No read of an instance asks for one behind its own data, and a read
        // through `super` finds the halves its class declares, I-629.)
        if self.is_behind_own_data(at) {
            return Ok(());
        }
        let declaration = at.parent(ast);
        let own = halves(&mut declaration.members(ast).iter().filter_map(|member| {
            let kind = member.kind(ast);
            (matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor)
                && !member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
                && self.class_member_name(member).as_deref() == Some(name))
            .then_some(kind == SyntaxKind::GetAccessor)
        }));
        // (Past the classes that declare an abstract setter alone, which
        // hides no getter above it.)
        let mut base = base;
        let mut seen = rustc_hash::FxHashSet::default();
        let inherited = loop {
            let TypeKind::Class {
                accessors, extends, ..
            } = &base.kind
            else {
                return Ok(());
            };
            let mut declared = accessors.iter().filter(|accessor| accessor.name() == name);
            let is_above = declared.clone().all(|accessor| {
                accessor.abstract_member()
                    && matches!(accessor, submilli_front_end::AccessorSig::Setter { .. })
            });
            if !is_above {
                break halves(&mut declared.by_ref().map(|accessor| {
                    matches!(accessor, submilli_front_end::AccessorSig::Getter { .. })
                }));
            }
            let above = extends
                .as_ref()
                .filter(|_| seen.insert(&base.mangled_name))
                .and_then(|extends| self.library.type_by_mangled(&extends.parent));
            let Some((above, _)) = above else {
                return Ok(());
            };
            base = above;
        };
        // (A getter over a pair is lowered with a setter that throws, as
        // JavaScript's write of a property of a getter alone does:
        // `classes`' `getter_only_properties`.)
        let missing = match (own, inherited) {
            ((false, true), (true, _)) => "getter",
            _ => return Ok(()),
        };
        let construct = format!(
            "the accessor `{name}` of the class `{class}` with no {missing}, over `{}`'s, which has one",
            base.name
        );
        Err(self.refuse(at, &construct))
    }

    /// Refuses each instance member of the class `script_type` that
    /// redeclares a member of its base's chain of another kind where
    /// TypeScript rejects it (TS2423, TS2425, TS2426, TS2610, TS2611,
    /// TS2416, which cover the refusal) or the contract has
    /// no form for it (a bodyless optional method over a base's method,
    /// I-386). What TypeScript accepts is lowered (CD-022, CD-030): a
    /// field over a concrete method (`over_prototype`), over an abstract
    /// method or accessor (the instance's own property, D-733) or over an
    /// accessor of a class rendered beside a value of its name (I-637), an
    /// accessor over an abstract property; and a method over a base's
    /// bodyless optional method is upstream's own form.
    pub(super) fn refuse_redeclared_kinds(
        &mut self,
        script_type: &ScriptType,
        base: &ClassBase<'l>,
    ) -> Step<()> {
        let ast = self.ast;
        let class = script_type.name().to_string();
        for member in script_type.declaration.members(ast).iter() {
            let flags = member.modifier_flags(ast);
            let (kind, at, name) = match member.kind(ast) {
                _ if flags.intersects(ModifierFlags::STATIC) => continue,
                // A private name is its class's own member, over nothing
                // (`private_names`).
                _ if super::classes::is_private_name_member(ast, member) => continue,
                // An auto-accessor is an accessor (`auto_accessors`).
                SyntaxKind::PropertyDeclaration
                    if super::auto_accessors::is_auto_accessor(ast, member) =>
                {
                    (SlotKind::Accessor, member, None)
                }
                SyntaxKind::PropertyDeclaration => (SlotKind::Field, member, None),
                SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                    (SlotKind::Accessor, member, None)
                }
                // A bodyless optional method is a field of the entry
                // (`classes`).
                SyntaxKind::MethodDeclaration
                    if super::classes::is_method_signature(ast, member) =>
                {
                    (SlotKind::Field, member, None)
                }
                SyntaxKind::MethodDeclaration => (SlotKind::Method, member, None),
                SyntaxKind::Constructor => {
                    for parameter in member.parameters(ast).iter() {
                        if !parameter
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
                        {
                            continue;
                        }
                        let name = parameter.name(ast);
                        if name.kind(ast) != SyntaxKind::Identifier {
                            continue;
                        }
                        let name = crate::sources::literal_text(name.text(ast));
                        self.refuse_redeclared_kind(
                            &class,
                            base,
                            SlotKind::Field,
                            parameter,
                            &name,
                        )?;
                    }
                    continue;
                }
                _ => continue,
            };
            let name = match name {
                Some(name) => name,
                None => match self.class_member_name(member) {
                    Some(name) => name,
                    None => continue,
                },
            };
            self.refuse_redeclared_kind(&class, base, kind, at, &name)?;
        }
        Ok(())
    }

    /// Refuses the class `script_type`, of no `abstract` modifier, where
    /// an abstract method or accessor of its own (the pin's TS1244) or of
    /// an abstract class it extends (of `base`, the class's) is
    /// implemented by no class between (the pin's TS2515 and TS2654):
    /// JavaScript's instance has no member
    /// of the name (`"m" in c` is `false`, a getter's read `undefined`),
    /// where the contract's base gives it the abstract one's slot (row
    /// `suppression-directives`, O-10: the pin's error covers the refusal
    /// since PRF-002, D-427). The walk goes up
    /// through the abstract classes of the
    /// script alone: a class of no `abstract` modifier was refused had it
    /// left one unimplemented.
    pub(super) fn refuse_unimplemented_abstract(
        &mut self,
        script_type: &ScriptType,
        base: Option<&ClassBase<'l>>,
    ) -> Step<()> {
        let ast = self.ast;
        let is_abstract = |declaration: Node| {
            declaration
                .modifier_flags(ast)
                .intersects(ModifierFlags::ABSTRACT)
        };
        if is_abstract(script_type.declaration) {
            return Ok(());
        }
        let class = script_type.name().to_string();
        let mut implemented = rustc_hash::FxHashSet::default();
        let mut declaration = script_type.declaration;
        // The class whose members the walk is at: `None` for the class
        // itself (its entry is not built yet), whose base is `base`.
        let mut entry: Option<&'l TypeSymbol> = None;
        let mut seen = rustc_hash::FxHashSet::default();
        loop {
            for member in declaration.members(ast).iter() {
                let flags = member.modifier_flags(ast);
                if flags.intersects(ModifierFlags::STATIC) {
                    continue;
                }
                if member.kind(ast) == SyntaxKind::Constructor {
                    for parameter in member.parameters(ast).iter() {
                        let name = parameter.name(ast);
                        if parameter
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
                            && name.kind(ast) == SyntaxKind::Identifier
                        {
                            implemented.insert(crate::sources::literal_text(name.text(ast)));
                        }
                    }
                    continue;
                }
                if !matches!(
                    member.kind(ast),
                    SyntaxKind::PropertyDeclaration
                        | SyntaxKind::MethodDeclaration
                        | SyntaxKind::GetAccessor
                        | SyntaxKind::SetAccessor
                ) {
                    continue;
                }
                let Some(name) = self.class_member_name(member) else {
                    continue;
                };
                // A bodyless optional method defines nothing
                // (`classes`), so it implements no abstract member. (One
                // TypeScript rejects over the base's, TS2416 at its name, is
                // that error's.)
                if super::classes::is_method_signature(ast, member) {
                    let at = self.node_span(member.name(ast))?;
                    if entry.is_none() && self.covering().is_at(at) {
                        implemented.insert(name);
                    }
                    continue;
                }
                if !flags.intersects(ModifierFlags::ABSTRACT) {
                    implemented.insert(name);
                } else if !implemented.contains(&name) {
                    let construct = match entry {
                        Some(entry) => format!(
                            "the class `{class}`, which implements no `{name}` of the abstract class `{}`",
                            entry.name
                        ),
                        None => {
                            format!(
                                "the abstract member `{name}` of the class `{class}`, which is not abstract"
                            )
                        }
                    };
                    let name_node = script_type.declaration.name(ast);
                    let at = match entry {
                        Some(_) if name_node.is_some() => name_node,
                        Some(_) => script_type.declaration,
                        None => member,
                    };
                    return Err(self.refuse(at, &construct));
                }
            }
            let parent = match entry {
                None => match base {
                    Some(base) => base.entry,
                    None => return Ok(()),
                },
                Some(entry) => {
                    let TypeKind::Class {
                        extends: Some(extends),
                        ..
                    } = &entry.kind
                    else {
                        return Ok(());
                    };
                    let Some((parent, _)) = self.library.type_by_mangled(&extends.parent) else {
                        return Ok(());
                    };
                    parent
                }
            };
            let Some(parent_type) = self
                .library
                .script()
                .and_then(|script| script.of_entry(parent))
            else {
                return Ok(());
            };
            if !is_abstract(parent_type.declaration) || !seen.insert(&parent.mangled_name) {
                return Ok(());
            }
            declaration = parent_type.declaration;
            entry = Some(parent);
        }
    }

    /// Whether a class of `base`'s chain (the base, and each class it
    /// extends, of the script or of the global scope) declares the
    /// instance member `name` as a method or an accessor: a data property
    /// of the name is then the instance's own property over the
    /// prototype's member (CD-022's `over_prototype`).
    pub(super) fn is_over_prototype(&mut self, base: &ClassBase<'l>, name: &str) -> bool {
        let mut next = Some(base.entry);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return false;
            }
            if matches!(
                SlotKind::of(entry, name),
                Some(SlotKind::Method | SlotKind::Accessor)
            ) {
                return true;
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

    /// Whether the method `name` (`method`) of the class `entry`, or every
    /// half of its accessor `name`, is abstract (TypeScript's
    /// `arePropertiesAbstractOrInterface` of a base's member): its entry's
    /// `abstract_member` (CD-030), of a class of the script, of a caller's
    /// package or of the global scope.
    pub(super) fn is_abstract_member(&self, entry: &TypeSymbol, name: &str, method: bool) -> bool {
        let TypeKind::Class {
            methods, accessors, ..
        } = &entry.kind
        else {
            return false;
        };
        if method {
            return methods.get(name).is_some_and(|sig| sig.abstract_member);
        }
        let mut halves = accessors
            .iter()
            .filter(|accessor| accessor.name() == name)
            .peekable();
        halves.peek().is_some() && halves.all(submilli_front_end::AccessorSig::abstract_member)
    }

    /// Whether the accessor `name` of the class `entry` of the script is an
    /// abstract one the pin rejects, for a body of its own (TS1318) or for
    /// its other half's being concrete (TS2676): each fix leaves an
    /// accessor a member of another kind over it is TypeScript's to judge
    /// (an abstract one, which any may redeclare, or a concrete one,
    /// TS2610), so the error is the root of what redeclares it (I-760).
    fn is_rejected_abstract_accessor(&mut self, entry: &'l TypeSymbol, name: &str) -> bool {
        let ast = self.ast;
        let Some(declaration) = self
            .library
            .script()
            .and_then(|script| script.of_entry(entry))
            .map(|script_type| script_type.declaration)
        else {
            return false;
        };
        let (mut declares_abstract, mut defines) = (false, false);
        for member in declaration.members(ast).iter() {
            let flags = member.modifier_flags(ast);
            if !matches!(
                member.kind(ast),
                SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
            ) || flags.intersects(ModifierFlags::STATIC)
                || self.class_member_name(member).as_deref() != Some(name)
            {
                continue;
            }
            declares_abstract |= flags.intersects(ModifierFlags::ABSTRACT);
            defines |= member.body(ast).is_some();
        }
        declares_abstract && defines
    }

    /// Whether the class `entry` of the script declares the instance member
    /// `name` `private`.
    fn is_private_member(&mut self, entry: &'l TypeSymbol, name: &str) -> bool {
        let ast = self.ast;
        let Some(declaration) = self
            .library
            .script()
            .and_then(|script| script.of_entry(entry))
            .map(|script_type| script_type.declaration)
        else {
            return false;
        };
        declaration.members(ast).iter().any(|member| {
            // (A parameter property too.)
            if member.kind(ast) == SyntaxKind::Constructor {
                return member.parameters(ast).iter().any(|parameter| {
                    parameter
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::PRIVATE)
                        && super::script::present(parameter.name(ast)).is_some_and(|named| {
                            named.kind(ast) == SyntaxKind::Identifier
                                && crate::sources::literal_text(named.text(ast)) == name
                        })
                });
            }
            let flags = member.modifier_flags(ast);
            flags.intersects(ModifierFlags::PRIVATE)
                && !flags.intersects(ModifierFlags::STATIC)
                && self.class_member_name(member).as_deref() == Some(name)
        })
    }

    /// Refuses each bodyless optional method of the class `script_type`
    /// over a method or an accessor of its stopped base's chain, whose
    /// entry is not built, as [`Self::refuse_redeclared_kinds`] does once
    /// it is: the one redeclared kind TypeScript accepts and the contract
    /// has no form for (I-386), asked of the checker's property of the
    /// base (I-551).
    pub(super) fn refuse_past_redeclared_kinds(&mut self, script_type: &ScriptType) -> Step<()> {
        let ast = self.ast;
        let signatures: Vec<Node> = script_type
            .declaration
            .members(ast)
            .iter()
            .filter(|member| {
                super::classes::is_method_signature(ast, *member)
                    && !member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
            })
            .collect();
        if signatures.is_empty() {
            return Ok(());
        }
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        let Some(base) = self.checker.get_base_types(declared).first().copied() else {
            return Ok(());
        };
        for member in signatures {
            let own = self.checker.get_symbol_of_declaration(member);
            if own.is_nil() {
                continue;
            }
            let key = self.checker.sym(own).name.clone();
            let inherited = self.checker.get_property_of_type(base, &key);
            if inherited.is_nil() {
                continue;
            }
            let Some((declaration, owner)) = self.class_member_declaration(inherited) else {
                continue;
            };
            let kind = match declaration.kind(ast) {
                SyntaxKind::MethodDeclaration
                    if !super::classes::is_method_signature(ast, declaration) =>
                {
                    SlotKind::Method
                }
                SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => SlotKind::Accessor,
                _ => continue,
            };
            let Some(name) = self.class_member_name(member) else {
                continue;
            };
            // (A default export's class of no name is `default`.)
            let owner = super::script::present(owner.name(ast)).map_or_else(
                || "default".to_string(),
                |name| crate::sources::literal_text(name.text(ast)),
            );
            let construct = format!(
                "the bodyless optional method `{name}` of the class `{}` over the {} `{name}` of `{owner}`",
                script_type.name(),
                kind.noun()
            );
            return Err(self.refuse(member, &construct));
        }
        Ok(())
    }

    /// Refuses the member `name` of the class `class`, of the kind `kind`
    /// at `at`, where the nearest class of `base`'s chain that declares the
    /// name declares it as a member of another kind.
    fn refuse_redeclared_kind(
        &mut self,
        class: &str,
        base: &ClassBase<'l>,
        kind: SlotKind,
        at: Node,
        name: &str,
    ) -> Step<()> {
        let mut next = Some(base.entry);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return Ok(());
            }
            if let Some(inherited) = SlotKind::of(entry, name) {
                if inherited == kind && kind == SlotKind::Accessor {
                    return self.refuse_half_accessor(class, entry, at, name);
                }
                if inherited == kind {
                    return Ok(());
                }
                let own_signature = at.kind(self.ast) == SyntaxKind::MethodDeclaration
                    && super::classes::is_method_signature(self.ast, at);
                // A field over an abstract method or accessor, which
                // TypeScript accepts (`checkKindsOfPropertyMemberOverrides`:
                // a base's abstract member needs no kind to match):
                // JavaScript's class defines nothing for the abstract
                // member, as the contract's `abstract_member` does
                // (CD-030, SUB-2507), so the field is the instance's own
                // property, flagged `over_prototype` as one over a
                // concrete method is (`is_over_prototype`).
                if kind == SlotKind::Field
                    && !own_signature
                    && matches!(inherited, SlotKind::Method | SlotKind::Accessor)
                    && self.is_abstract_member(entry, name, inherited == SlotKind::Method)
                {
                    return Ok(());
                }
                // A field over a method (TypeScript's method overridden by
                // a property): the instance's own property over the
                // prototype's method, its `over_prototype` (CD-022).
                if kind == SlotKind::Field && !own_signature && inherited == SlotKind::Method {
                    return Ok(());
                }
                // A field over an accessor of a class the global scope
                // renders as an interface beside the value of its name
                // (`RegExp`'s `source`, a `Temporal` type's `year`, D-703):
                // TypeScript sees a property of an interface there, which
                // a field may redeclare, where a class's accessor is its
                // TS2610 (`Map`'s `size`). JavaScript defines the
                // instance's own property over the prototype's accessor,
                // the field's `over_prototype` (I-637).
                if kind == SlotKind::Field
                    && !own_signature
                    && inherited == SlotKind::Accessor
                    && self.library.value_by_mangled(&entry.mangled_name).is_some()
                {
                    return Ok(());
                }
                // (A base's field of a bodyless optional method is named
                // as the source declares it, `classes`.)
                let (method_signature, abstract_property) = match &entry.kind {
                    TypeKind::Class { fields, .. } => {
                        fields.get(name).map_or((false, false), |field| {
                            (field.method, field.abstract_property)
                        })
                    }
                    _ => (false, false),
                };
                // An accessor over an abstract property, which defines no
                // own property: the prototype's accessor is found (CD-022
                // (4)).
                if kind == SlotKind::Accessor && abstract_property {
                    return Ok(());
                }
                // A method over a base's bodyless optional method, which
                // TypeScript accepts: upstream's own form (its front end's
                // `check_optional_method_override`; its back end fills the
                // base's field with the method where the instance is
                // made).
                if method_signature
                    && kind == SlotKind::Method
                    && !(at.kind(self.ast) == SyntaxKind::MethodDeclaration
                        && super::classes::is_method_signature(self.ast, at))
                {
                    return Ok(());
                }
                let inherited = if method_signature {
                    "bodyless optional method"
                } else {
                    inherited.noun()
                };
                let own = if own_signature {
                    "bodyless optional method"
                } else {
                    kind.noun()
                };
                let construct = format!(
                    "the {own} `{name}` of the class `{class}` over the {inherited} `{name}` of `{}`",
                    entry.name
                );
                if self.is_rejected_abstract_accessor(entry, name) {
                    return Err(Stop::Covered);
                }
                // (A private member redeclared, or a member redeclared
                // private: the pin's TS2415 at the class, whose fix leaves
                // no member of one name.)
                if at
                    .modifier_flags(self.ast)
                    .intersects(ModifierFlags::PRIVATE)
                    || self.is_private_member(entry, name)
                {
                    return Err(self.refused_elsewhere());
                }
                return Err(self.refuse(at, &construct));
            }
            let TypeKind::Class {
                extends: Some(extends),
                ..
            } = &entry.kind
            else {
                return Ok(());
            };
            next = self
                .library
                .type_by_mangled(&extends.parent)
                .map(|(parent, _)| parent);
        }
        Ok(())
    }
}
