//! The writes of members the layer after the check rejects (PRF-021,
//! D-935): rows `union-member-write` (the operator's O-25, STC0075) and
//! `branded-primitive-object-view`'s writes (O-28, STC0076), and row
//! `method-slot-write` (O-192, STC0078; PRF-024, D-949) with row
//! `method-write-by-call` (O-595; PRF-158), rules of the layer (D-231),
//! which only add their errors in `submilli` mode, each with its repair.
//!
//! A write's target is a property or an element access that TypeScript's
//! assignment targets name (`checkReferenceExpression`, through
//! parentheses, `!`, `as`, `<T>` and `satisfies`): an assignment's, a
//! compound or logical assignment's, the operand of `++` and `--`, a
//! destructuring assignment's elements (their defaults aside, `[o.p = 1] =
//! xs` writes `o.p`) and a `for…in` or `for…of` loop's target; and a
//! `delete`'s operand, which removes a member (INT-035, D-310). Its
//! receiver is typed as the check recorded it (narrowed where it reads),
//! out of `null` and `undefined`, at its apparent type or its base
//! constraint (a type parameter's constraint's, a mapped type's over it):
//!
//! - a union (`A | B`, a type parameter of a union constraint): Submilli's
//!   members of a union have no one field layout, and TypeScript checks
//!   the written value against the union of the members' types, so
//!   `u.p = 1` of a `{ p: number } | { p: string }` holds a number where
//!   the second member's `p` is a string (the operator: "reject every
//!   write through a union receiver"). The repair narrows the receiver to
//!   one member first.
//! - a brand (an intersection of a primitive and an object type, `string
//!   & { __brand: "UserId" }`): its values are the primitive's, and the
//!   object type's members are phantom; TypeScript accepts `u.__brand =
//!   …`, which writes a member of a string.
//!
//! And by the member a write (not a `delete`, which removes an optional
//! member and leaves no value of another type in it) names: a method
//! (O-192), a member some declaration of which is a method or a method
//! signature (a class's, an interface's, an object literal's, the
//! prelude's; through a mapped type, `Partial<A>`, or a union's or an
//! intersection's synthetic member, whose declarations are its members'),
//! the symbol the checker resolved the target to, or each member a key of
//! a union of literal types names (`o[k]` of a `k: "m" | "n"`, at a type
//! parameter's base constraint; `namespace_rules::written_members`).
//! TypeScript relates methods bivariantly and keeps them writable, and the
//! variance rows exempt methods (their calls dispatch, D-933), so `b.m =
//! () => "s"` through a `b: { m(): number | string }` that holds an `A`
//! whose `m(): number` makes `a.m()` return a string. The repair declares a
//! field of a function type where the member must be replaceable; a method
//! no caller's source declares (the prelude's, a package's) has none, so
//! its repair keeps the function elsewhere. A write through a union whose
//! members' member is a method gets both rows' errors: narrowing the
//! receiver leaves the method's.
//!
//! A call of `Object.assign` writes the members its sources' own properties
//! name: where the target's type has a method of such a name
//! (`copy_rules::replaced_method`), the source has the method's error (row
//! `method-write-by-call`). Not where the target is an object literal
//! written there, which nothing else holds, nor of a class's `prototype`.
//!
//! What it does not own: a write the pin reports an error at or inside (a
//! member no member declares, a readonly one, a value of the wrong type);
//! a receiver typed `any` (row `any-ban`'s); a write of a variable (no
//! receiver); a brand's relation to an object type (the strict check's
//! hooks of the row, `profile/primitive_views.rs` of the checker); a
//! `delete` with its feature off, whose one error is the gate's (STC0599,
//! PRF-366); one the row `delete` rejects besides (STC0008,
//! `delete_rules`), whose two errors name each its row; a method written through a key of no
//! literal type (a generic setter's `o[k] = v` of a `K extends keyof T`),
//! which names no member: TypeScript's behavior is kept (O-595).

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

use std::collections::hash_map::Entry;

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{
    Ast, get_source_file_of_node, is_assignment_operator, skip_outer_expressions, skip_parentheses,
};
use crate::copy_rules::{Replaced, replaced_method, replaced_methods};
use crate::diagnostic::{Diagnostic, Stc};
use crate::features::{Feature, Features};
use crate::namespace_rules::{Missing, keyed_members};
use crate::prelude::{
    Checker, Node, OuterExpressionKinds, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The repair of a write through a union.
const UNION_REPAIR: &str = "narrow the value to one member of the union first (a test of its `kind`, `instanceof` or `in`: `if (v.kind === \"a\") v.p = …`), then write the member; or declare the value with one object type";

/// The repair of a write through a brand.
const BRAND_REPAIR: &str = "a brand's object members are phantom and hold no value: keep the data in an object of its own (`{ id: UserId; label: string }`) and write that";

/// The repair of a write to a method a caller's source declares, of the
/// member's field as declared (`get: () => T`, `m?: () => number`).
fn method_repair(field: &str) -> String {
    format!(
        "declare it as a field of a function type where it must be replaceable (`{field}`, with an initializer in a class), and write the field; a method is not replaced"
    )
}

/// The repair of a write to a method no caller's source declares (the
/// prelude's, a package's).
const FOREIGN_METHOD_REPAIR: &str = "the method is declared outside this program and is not replaced: keep the function in a variable or in a field of a function type of your own, and call that";

/// Row `method-slot-write` (O-192).
const SLOT_WRITE: &str = "method-slot-write";
/// Row `method-write-by-call` (O-595).
const WRITE_BY_CALL: &str = "method-write-by-call";

/// What a write's receiver is that the rules reject, with the type it is
/// read as: its own, or its base constraint or apparent type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Receiver {
    /// A union (O-25).
    Union(TypeId),
    /// A brand (O-28).
    Brand(TypeId),
}

/// How a target is reached: written (an assignment's, an update's, a
/// loop's), or removed (a `delete`'s operand).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Write,
    Delete,
}

/// What a rule found at a target: a receiver it rejects (with the
/// receiver's type as recorded), or a method a write replaces (O-192).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Finding {
    Receiver(Receiver, TypeId),
    Method(SymbolId),
    /// The method a source of `Object.assign`, the node it is at, replaces of
    /// the target at the node here (O-595).
    MethodByCall {
        onto: Node,
        method: SymbolId,
    },
}

impl Finding {
    /// Its row, where its code reports several.
    fn row(self) -> Option<&'static str> {
        match self {
            Finding::Receiver(..) => None,
            Finding::Method(_) => Some(SLOT_WRITE),
            Finding::MethodByCall { .. } => Some(WRITE_BY_CALL),
        }
    }

    /// The finding's code, which orders two findings at one target.
    fn code(self) -> Stc {
        match self {
            Finding::Receiver(Receiver::Union(_), _) => Stc::UnionMemberWrite,
            Finding::Receiver(Receiver::Brand(_), _) => Stc::BrandedMemberWrite,
            Finding::Method(_) | Finding::MethodByCall { .. } => Stc::MethodSlotWrite,
        }
    }
}

/// The kinds of expression TypeScript's `checkReferenceExpression` sees a
/// write's target through.
pub(crate) fn reference_kinds() -> OuterExpressionKinds {
    OuterExpressionKinds::OEK_PARENTHESES
        | OuterExpressionKinds::OEK_TYPE_ASSERTIONS
        | OuterExpressionKinds::OEK_NON_NULL_ASSERTIONS
        | OuterExpressionKinds::OEK_SATISFIES
}

/// The STC0075, STC0076 and STC0078 errors of the caller's sources, in
/// the caller's order and by position in each (two at one target in code
/// order); those of a `delete` only with its feature among `features` (off,
/// the gate rejects it).
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    features: Features,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let mut rules = Rules {
        checker,
        ast,
        files,
        decided: FxHashMap::default(),
        printed: FxHashMap::default(),
        methods: FxHashMap::default(),
        keyed: FxHashMap::default(),
        printed_methods: FxHashMap::default(),
        replaced: FxHashMap::default(),
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut targets = Vec::new();
        let mut calls = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            written(ast, node, &mut targets);
            if node.kind(ast) == SyntaxKind::CallExpression {
                calls.push(node);
            }
        }
        let mut found: Vec<(i32, i32, Stc, Node, Finding)> = Vec::new();
        for call in calls {
            let replaced = rules.methods_replaced_by(call);
            if replaced.is_empty() {
                continue;
            }
            let start = get_token_pos_of_node(ast, call, root, false);
            if pin_errors.any_within(files.span(root, start, call.end(ast))?) {
                continue;
            }
            for Replaced { onto, at, method } in replaced {
                let start = get_token_pos_of_node(ast, at, root, false);
                let finding = Finding::MethodByCall { onto, method };
                found.push((start, at.end(ast), finding.code(), at, finding));
            }
        }
        for (target, access) in targets {
            // (Off, the gate rejects every `delete`: its one error.)
            if access == Access::Delete && !features.has(Feature::Delete) {
                continue;
            }
            let target = skip_outer_expressions(ast, target, reference_kinds());
            if !matches!(
                target.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
                continue;
            }
            let start = get_token_pos_of_node(ast, target, root, false);
            if pin_errors.any_within(files.span(root, start, target.end(ast))?) {
                continue;
            }
            for finding in rules.findings(target, access) {
                found.push((start, target.end(ast), finding.code(), target, finding));
            }
        }
        found.sort_unstable_by_key(|(start, end, code, ..)| (*start, *end, *code));
        // (A target reached twice, a defence: each finding is one error.)
        found.dedup_by_key(|(start, end, code, ..)| (*start, *end, *code));
        for (start, end, code, target, finding) in found {
            let text = crate::quoting::quoted_source(ast, root, target);
            let (message, repair) = rules.message(root, &text, finding);
            let mut diagnostic = Diagnostic::stc(code, files.span(root, start, end)?, message);
            if let Some(row) = finding.row() {
                diagnostic = diagnostic.with_rule(row);
            }
            diagnostics.push(diagnostic.with_note(repair));
        }
    }
    Ok(diagnostics)
}

/// The rules over one program's check, with what they decided and printed
/// once however many writes meet it.
struct Rules<'c, 'a, 's> {
    checker: &'c mut Checker<'a>,
    ast: &'s Ast,
    files: &'s Files<'s>,
    /// Each receiver's type, decided once.
    decided: FxHashMap<TypeId, Option<Receiver>>,
    /// Each rejected receiver's type, printed once (its text and repair).
    printed: FxHashMap<TypeId, Printed>,
    /// Whether each written member is a method, decided once (a union's
    /// synthetic member has a declaration per member).
    methods: FxHashMap<SymbolId, bool>,
    /// The method an element access by a key of no one member writes, of
    /// each receiver's and key's types, decided once (a key of a wide
    /// union names a member per literal).
    keyed: FxHashMap<(TypeId, TypeId), Option<SymbolId>>,
    /// Each written method's name and repair, printed once.
    printed_methods: FxHashMap<SymbolId, (String, String)>,
    /// The method of each target's type that each source's replaces, asked
    /// once ([`Self::methods_replaced_by`]).
    replaced: FxHashMap<(TypeId, TypeId), Option<SymbolId>>,
}

impl Rules<'_, '_, '_> {
    /// What the rules find at the target `target`, reached by `access`:
    /// its receiver's kind, and the method a write replaces.
    fn findings(&mut self, target: Node, access: Access) -> Vec<Finding> {
        let ast = self.ast;
        let mut findings = Vec::new();
        let receiver = skip_parentheses(ast, target.expression(ast));
        if let Some(ty) = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
        {
            let kind = match self.decided.get(&ty) {
                Some(&kind) => kind,
                None => {
                    let kind = receiver_kind(self.checker, ty);
                    self.decided.insert(ty, kind);
                    kind
                }
            };
            if let Some(kind) = kind {
                findings.push(Finding::Receiver(kind, ty));
            }
        }
        // (A write through a class's `prototype` has the error of the
        // prototype's read, STC0126.)
        if access == Access::Write
            && crate::prototype_rules::prototype_of(ast, self.checker, receiver).is_none()
            && let Some(method) = self.written_method(target)
        {
            findings.push(Finding::Method(method));
        }
        findings
    }

    /// The methods that the sources of `call` replace of its target, where it
    /// is a call of `Object.assign`.
    fn methods_replaced_by(&mut self, call: Node) -> Vec<Replaced> {
        let ast = self.ast;
        let Some(signature) = self
            .checker
            .typed_facts()
            .expression(call)
            .and_then(|facts| facts.signature)
        else {
            return Vec::new();
        };
        if !self.checker.is_object_assign(signature) {
            return Vec::new();
        }
        // (A write onto a class's `prototype` has the error of the
        // prototype's read, STC0126.)
        let onto = call.arguments(ast).first();
        if onto.is_some_and(|onto| {
            let onto = skip_parentheses(ast, onto);
            crate::prototype_rules::prototype_of(ast, self.checker, onto).is_some()
        }) {
            return Vec::new();
        }
        let known = &mut self.replaced;
        replaced_methods(
            self.checker,
            ast,
            call,
            signature,
            |checker, target, source| {
                *known
                    .entry((target, source))
                    .or_insert_with(|| replaced_method(checker, ast, target, source))
            },
        )
    }

    /// The first method among the members the write target `target` names
    /// (as `written_members` reads them, by `keyed_members`): the symbol the checker resolved it to, or each
    /// member a key of a union of literal types names, in the key's order
    /// (a part that is no literal or names none, which the receiver's
    /// index signature takes, left out).
    fn written_method(&mut self, target: Node) -> Option<SymbolId> {
        let ast = self.ast;
        if let Some(member) = crate::namespace_rules::resolved_symbol(self.checker, target) {
            return self.is_method(member).then_some(member);
        }
        if target.kind(ast) != SyntaxKind::ElementAccessExpression {
            return None;
        }
        let facts = self.checker.typed_facts();
        // (A defence: the checker records an element access's key and
        // receiver, each with a type.)
        let key = facts.expression(target.argument_expression(ast))?.ty;
        let receiver = facts.expression(target.expression(ast))?.ty;
        if let Some(&method) = self.keyed.get(&(receiver, key)) {
            return method;
        }
        let method = keyed_members(self.checker, receiver, key, Missing::Skipped)
            .and_then(|(members, _)| members.into_iter().find(|&member| self.is_method(member)));
        self.keyed.insert((receiver, key), method);
        method
    }

    /// [`is_method`], asked once of each member.
    fn is_method(&mut self, member: SymbolId) -> bool {
        if let Some(&method) = self.methods.get(&member) {
            return method;
        }
        let method = is_method(self.checker, self.ast, member);
        self.methods.insert(member, method);
        method
    }

    /// The message and the repair of `finding` at the target, or the source
    /// of a call, of `root` whose text is `text`.
    fn message(&mut self, root: Node, text: &str, finding: Finding) -> (String, String) {
        match finding {
            Finding::Receiver(kind, ty) => {
                let Printed { typed, repair } = match self.printed.entry(ty) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(print_receiver(self.checker, ty, kind)),
                };
                let message = match kind {
                    Receiver::Union(_) => format!(
                        "'{text}' writes a member of a value of {typed}; a write through a union is excluded from this language profile."
                    ),
                    Receiver::Brand(_) => format!(
                        "'{text}' writes a member of a value of {typed}, whose values are primitives with no such member; a write through a brand is excluded from this language profile."
                    ),
                };
                (message, repair.clone())
            }
            Finding::Method(method) => {
                let (name, repair) = self.printed_method(method);
                (
                    format!(
                        "'{text}' writes the method '{name}'; a write to a method is excluded from this language profile."
                    ),
                    repair,
                )
            }
            Finding::MethodByCall { onto, method } => {
                let (name, repair) = self.printed_method(method);
                let onto = crate::quoting::quoted_source(self.ast, root, onto);
                // (Of a method declared elsewhere the repair is a sentence.)
                let joint = if repair == FOREIGN_METHOD_REPAIR {
                    ";"
                } else {
                    ", or"
                };
                (
                    format!(
                        "`Object.assign` writes the method '{name}' of '{onto}' with a property of '{text}'; a write to a method is excluded from this language profile."
                    ),
                    format!(
                        "leave '{name}' out of the source (out of a type: `Omit<T, \"{name}\">`){joint} {repair}"
                    ),
                )
            }
        }
    }

    /// The name and the repair of the written method `method`, printed once.
    fn printed_method(&mut self, method: SymbolId) -> (String, String) {
        match self.printed_methods.entry(method) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                entry.insert(print_method(self.checker, self.ast, self.files, method))
            }
        }
        .clone()
    }
}

/// Whether the member `member` is a method: of the flag, or a declaration
/// that is a method or a method signature (a union's, an intersection's or a
/// mapped type's member, whose declarations are its members').
pub(crate) fn is_method(checker: &Checker<'_>, ast: &Ast, member: SymbolId) -> bool {
    let data = checker.sym(member);
    data.flags.intersects(SymbolFlags::METHOD)
        || data.declarations.iter().any(|declaration| {
            matches!(
                declaration.kind(ast),
                SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature
            )
        })
}

/// The name of the method `method` in its errors (as the checker prints
/// a symbol), and their repair: a field of a function type where a
/// caller's source declares the method, else the function kept elsewhere.
fn print_method(
    checker: &mut Checker<'_>,
    ast: &Ast,
    files: &Files<'_>,
    method: SymbolId,
) -> (String, String) {
    let name = checker.symbol_to_string(method);
    let own = checker
        .sym(method)
        .declarations
        .iter()
        .any(|&declaration| files.is_source(get_source_file_of_node(ast, declaration)));
    let repair = if own {
        // The member's own type (of an optional method, out of the
        // `undefined` its optionality adds), as the field declares it.
        let optional = checker.sym(method).flags.intersects(SymbolFlags::OPTIONAL);
        let ty = checker.get_type_of_symbol_exported(method);
        let ty = if optional {
            checker.remove_missing_or_undefined_type_exported(ty)
        } else {
            ty
        };
        let printed = checker.type_to_string_exported(ty);
        let mark = if optional { "?" } else { "" };
        method_repair(&format!("{}{mark}: {printed}", member_name(&name)))
    } else {
        FOREIGN_METHOD_REPAIR.to_string()
    };
    (name, repair)
}

/// The member's name as a repair writes it: its printed name where that
/// is an identifier, else `m` (a computed, quoted or symbol name).
fn member_name(name: &str) -> &str {
    let mut chars = name.chars();
    let identifier = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if identifier { name } else { "m" }
}

/// A receiver type's texts in its errors.
struct Printed {
    /// The type as written, and the union or brand it is read as where
    /// that is another (a type parameter's constraint).
    typed: String,
    /// The error's repair.
    repair: String,
}

/// The texts of the errors of writes through `ty`, a receiver of `kind`.
fn print_receiver(checker: &mut Checker<'_>, ty: TypeId, kind: Receiver) -> Printed {
    let (Receiver::Union(viewed) | Receiver::Brand(viewed)) = kind;
    let kind_name = match kind {
        Receiver::Union(_) => "union",
        Receiver::Brand(_) => "branded",
    };
    let written = checker.type_to_string_exported(ty);
    let typed = if viewed == ty {
        format!("the {kind_name} type '{written}'")
    } else {
        let viewed = checker.type_to_string_exported(viewed);
        format!("the type '{written}', read as the {kind_name} type '{viewed}'")
    };
    let repair = match kind {
        Receiver::Union(viewed) => match one_member_type(checker, viewed) {
            // No test tells such members apart.
            Some(member) => format!(
                "every member of the union is the type '{}': declare the value with that one type, then write its member",
                checker.type_to_string_exported(member)
            ),
            None => UNION_REPAIR.to_string(),
        },
        Receiver::Brand(_) => BRAND_REPAIR.to_string(),
    };
    Printed { typed, repair }
}

/// What the receiver of the type `ty` is that the rules reject: out of
/// `null` and `undefined`, a union at its base constraint (a type
/// parameter's constraint), at its apparent type (a mapped type over an
/// array's or a tuple's), or at the constraint of a homomorphic mapped
/// type's type variable (`Partial<T>` of a `T extends A | B`), but one of
/// a single primitive's members (`boolean`); a brand at its base
/// constraint (the apparent type views a brand's primitive as its object
/// type, `String`); none of an `any`.
fn receiver_kind(checker: &mut Checker<'_>, ty: TypeId) -> Option<Receiver> {
    if checker.ty(ty).flags.intersects(TypeFlags::ANY) {
        return None;
    }
    let present = checker.get_non_nullable_type(ty);
    let base = checker.get_base_constraint_or_type(present);
    let flags = checker.ty(base).flags;
    let apparent = checker.get_apparent_type(present);
    // Named as written where that is the union or brand itself.
    let named = |viewed: TypeId| if viewed == present { ty } else { viewed };
    if flags.intersects(TypeFlags::UNION) && !of_one_primitive(checker, base) {
        return Some(Receiver::Union(named(base)));
    }
    if checker.ty(apparent).flags.intersects(TypeFlags::UNION)
        && !of_one_primitive(checker, apparent)
    {
        return Some(Receiver::Union(named(apparent)));
    }
    // A homomorphic mapped type over a type parameter (`Partial<T>` of a
    // `T extends A | B`), whose values are each the mapped value of one of
    // the constraint's members: the union of its type variable's
    // constraint (the apparent type resolves only an array's or a tuple's).
    if checker.is_generic_mapped_type(present) {
        let variable = checker.get_homomorphic_type_variable(present);
        if !variable.is_nil() {
            let constraint = checker.get_base_constraint_or_type(variable);
            if checker.ty(constraint).flags.intersects(TypeFlags::UNION)
                && !of_one_primitive(checker, constraint)
            {
                return Some(Receiver::Union(constraint));
            }
        }
    }
    if flags.intersects(TypeFlags::INTERSECTION) && checker.is_brand(base) {
        return Some(Receiver::Brand(named(base)));
    }
    None
}

/// The one type every member of the union `ty` is identical to (`{ p:
/// number } | { p: number }`, of two aliases' members), if any.
fn one_member_type(checker: &mut Checker<'_>, ty: TypeId) -> Option<TypeId> {
    let members = checker.ty(ty).types_list();
    let (&first, rest) = members.split_first()?;
    if rest.is_empty() {
        return None;
    }
    rest.iter()
        .all(|&member| checker.is_type_identical_to(member, first))
        .then_some(first)
}

/// Whether every member of the union `ty` is of one primitive (`boolean`,
/// a union of string, number or bigint literals, an enum's): one type of
/// values with no layout of fields to tell apart, which O-25 is not about.
fn of_one_primitive(checker: &Checker<'_>, ty: TypeId) -> bool {
    [
        TypeFlags::BOOLEAN_LIKE,
        TypeFlags::STRING_LIKE,
        TypeFlags::NUMBER_LIKE,
        TypeFlags::BIG_INT_LIKE,
    ]
    .into_iter()
    .any(|kind| {
        checker
            .ty(ty)
            .types_list()
            .iter()
            .all(|&member| checker.ty(member).flags.intersects(kind))
    })
}

/// Adds to `targets` what `node` writes, each target as written (with the
/// parentheses, casts and assertions around the reference): an assignment's target (of `=`,
/// each target of its pattern, [`pattern_targets`]), the operand of `++`,
/// `--` or `delete`, a `for…in` or `for…of` loop's target.
pub(crate) fn written(ast: &Ast, node: Node, targets: &mut Vec<(Node, Access)>) {
    match node.kind(ast) {
        SyntaxKind::BinaryExpression => {
            let operator = node.operator_token(ast).kind(ast);
            if !is_assignment_operator(operator) {
                return;
            }
            let left = node.left(ast);
            if operator == SyntaxKind::EqualsToken {
                pattern_targets(ast, left, targets);
            } else {
                targets.push((left, Access::Write));
            }
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            if matches!(
                node.operator(ast),
                SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
            ) {
                targets.push((node.operand(ast), Access::Write));
            }
        }
        SyntaxKind::DeleteExpression => targets.push((node.expression(ast), Access::Delete)),
        SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
            let initializer = node.initializer(ast);
            if initializer.is_some() && initializer.kind(ast) != SyntaxKind::VariableDeclarationList
            {
                pattern_targets(ast, initializer, targets);
            }
        }
        _ => {}
    }
}

/// Adds to `targets` the targets of the assignment target `target`: itself,
/// or of an array or object literal (a destructuring assignment) each of
/// its elements', but an element that is itself an assignment (`[o.p = 1]`,
/// a default), whose target the walk of that assignment adds ([`written`]):
/// each pattern is walked once.
fn pattern_targets(ast: &Ast, target: Node, targets: &mut Vec<(Node, Access)>) {
    let mut stack = vec![target];
    while let Some(written) = stack.pop() {
        let node = skip_outer_expressions(ast, written, reference_kinds());
        let mut element = |element: Node, stack: &mut Vec<Node>| {
            let is_default = element.kind(ast) == SyntaxKind::BinaryExpression
                && element.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken;
            if !is_default {
                stack.push(element);
            }
        };
        match node.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                for item in node.elements(ast).iter() {
                    match item.kind(ast) {
                        SyntaxKind::OmittedExpression => {}
                        SyntaxKind::SpreadElement => element(item.expression(ast), &mut stack),
                        _ => element(item, &mut stack),
                    }
                }
            }
            SyntaxKind::ObjectLiteralExpression => {
                for property in node.properties(ast).iter() {
                    match property.kind(ast) {
                        SyntaxKind::PropertyAssignment => {
                            element(property.initializer(ast), &mut stack);
                        }
                        SyntaxKind::SpreadAssignment => {
                            element(property.expression(ast), &mut stack);
                        }
                        // (A shorthand writes a variable.)
                        _ => {}
                    }
                }
            }
            _ => targets.push((written, Access::Write)),
        }
    }
}
