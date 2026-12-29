//! The receiver's declaration, lifted (`Help::Declaration`; the runtime's
//! `format_definition`): an interface's, a class's or an alias's object
//! type written out as it is declared (its type parameters, not the
//! receiver's arguments, which the pin's message names), each member
//! after its doc summary.
//!
//! ```text
//! interface Map<K, V> {
//!   /** The number of entries. */
//!   readonly size: number;
//!   /** Removes every entry. */
//!   clear(): void;
//!   …
//! }
//! ```
//!
//! Index signatures come first, then properties, then call and construct
//! signatures, then methods (each call signature of one), each group in
//! declaration order; a namespace's type is named by its qualified name
//! (`Temporal.ZonedDateTime`); a class's static side is written `class C`
//! with its construct signatures that take parameters and its statics
//! (`static`), then its instance's members; a type of no declaration of its own (an anonymous
//! object type, a mapped type, a union, a primitive's literal) is not
//! lifted, as the message prints it already. A doc summary is the
//! member's documentation comment's (upstream's `parse_doc_comment`): of
//! a caller's source, the comment before the declaration; of the
//! runtime's declarations, which the global scope renders without
//! comments, the entry's (`global_scope::Entries`). The text is cut at
//! [`LIFT_BYTES`] with `…`, its header (the `extends` list) at
//! [`HEADER_BYTES`].
//!
//! The declaration, not the instance, is lifted (D-830): a lift is made
//! once per declaration and side, and the member types it writes are the
//! declared ones the check resolved when it checked the declaration, so
//! that no lift instantiates a member type per receiver. What work a
//! lift still does (each instantiation the checker counts and each type,
//! symbol, signature and mapper it makes, each byte the lift writes or
//! scans, each member and signature) is spent from the program's budget,
//! line by line: a lift that spends the rest of it stops, and is none.
//! Each use of a lift charges its bytes again: the use that the budget
//! cannot hold gets no declaration.

use std::fmt::Write as _;
use std::rc::Rc;

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::doc_comment::{RawDoc, parse_doc_comment};
use submilli_front_end::{FileId, Span, TypeKind};

use super::Hinter;
use super::rank::count;
use crate::diagnostic::Help;
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::{Meaning, RESERVED_PREFIX, Symbol, path_of};
use crate::prelude::{
    IndexInfoId, ModifierFlags, Node, ObjectFlags, SignatureId, SignatureKind, SymbolFlags,
    SymbolId, SyntaxKind, TypeData, TypeFlags, TypeFormatFlags, TypeId,
};
use crate::sources::text_of;

/// The most bytes of a lifted declaration (upstream's render limit of a
/// help, 64 KiB).
pub(super) const LIFT_BYTES: usize = 64 * 1024;

/// The most bytes of a lifted declaration's header, its `extends` list
/// cut with `…` past it.
pub(super) const HEADER_BYTES: usize = 4 * 1024;

/// The most characters of a doc summary in a lifted declaration.
const SUMMARY_CHARS: usize = 160;

/// The units each instantiation the checker makes for a lift costs.
const INSTANTIATION: u64 = 64;

/// The units each type, symbol, signature or mapper the checker makes
/// for a lift or a lookup costs (a mapped type the check never resolved
/// makes one a key when written): about its time (some 120 ns and 130
/// bytes, measured, D-838) at the budget's 2.5 ns a unit.
const MADE: u64 = 48;

/// The most items of one list (parts, arguments, properties, signatures,
/// parameters) the walk that prices a printed type goes on to: more than
/// the printer writes of one before it cuts its text.
const LIST_ROOM: usize = 256;

/// The units of one step of that walk: a type, a signature or an index
/// signature the node builder writes, about its time (some 50 to 600 ns
/// a level of nesting, measured, D-841) at the budget's 2.5 ns a unit.
const PRINT_STEP: u64 = 128;

/// How many times the walk writes out the instances of one type literal
/// (a generic one's instantiations, each a type of its own): the printer
/// cuts its text once one nests in itself more than 10 deep, and writes
/// fewer than this before its text is cut.
const SYMBOL_EXPANSIONS: u32 = 256;

/// The units of an item the walk puts aside to visit (a part, a member):
/// the stack it waits on is bounded by the budget.
const PUSHED: u64 = 8;

/// What opens a lifted declaration's body after its header.
const OPEN: &str = " {\n";

/// The units each byte of a lifted declaration costs each time a
/// diagnostic shows it.
const SHOWN_BYTE: u64 = 2;

/// The flags a lift writes a type with: an interface's own name
/// (`Array<T>`, not `T[]`), a namespace's type by its qualified name.
const WRITTEN: TypeFormatFlags = TypeFormatFlags::ALLOW_UNIQUE_ES_SYMBOL_TYPE
    .union(TypeFormatFlags::USE_ALIAS_DEFINED_OUTSIDE_CURRENT_SCOPE)
    .union(TypeFormatFlags::WRITE_ARRAY_AS_GENERIC_TYPE)
    .union(TypeFormatFlags::USE_FULLY_QUALIFIED_TYPE);

/// A lifted declaration: its text and where the type is declared.
#[derive(Debug)]
pub(super) struct Lifted {
    text: String,
    span: Option<Span>,
}

/// What a lifted type declares, and how its header names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Shape {
    /// An interface's or a class's instance: `interface Map<K, V>`,
    /// `class Box<T>`.
    Instance { class: bool },
    /// A class's static side: `class C`, its construct signatures and
    /// statics, then its instance's members.
    Statics,
    /// An alias of an object type literal: `type Point =`.
    Alias,
}

/// What the walk that prices a printed line visits (`print_cost`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Reach {
    Type(TypeId),
    Signature(SignatureId),
    Index(IndexInfoId),
}

/// One piece of a lifted declaration: a base of its header, or a line
/// group (a member, a signature or an index signature).
enum Line {
    /// A base the header `extends`.
    Base(TypeId),
    Member {
        property: SymbolId,
        is_static: bool,
    },
    Call(crate::prelude::SignatureId),
    Construct(crate::prelude::SignatureId),
    /// A class's constructor, as the class declares it.
    Constructor(crate::prelude::SignatureId),
    Index(crate::prelude::IndexInfoId),
}

impl Hinter<'_, '_, '_, '_> {
    /// The lifted declaration of `ty` as a help, when it has one; each
    /// use charged its bytes, which fails too once the lift's own work
    /// spent the budget.
    pub(super) fn lifted_help(&mut self, ty: TypeId) -> Result<Option<Help>, CompilerFailure> {
        let Some(lifted) = self.lifted(ty)? else {
            return Ok(None);
        };
        if !self.work.charge_each(lifted.text.len(), SHOWN_BYTE) {
            return Ok(None);
        }
        Ok(Some(Help::Declaration {
            text: lifted.text.clone(),
            span: lifted.span,
        }))
    }

    /// The lifted declaration of `ty`'s declaration, made once per
    /// declaration and side.
    fn lifted(&mut self, ty: TypeId) -> Result<Option<Rc<Lifted>>, CompilerFailure> {
        let Some((shape, symbol)) = self.shape(ty) else {
            return Ok(None);
        };
        if let Some(known) = self.lifted.get(&(symbol, shape)) {
            return Ok(known.clone());
        }
        let made = self.lift(shape, symbol)?.map(Rc::new);
        self.lifted.insert((symbol, shape), made.clone());
        Ok(made)
    }

    /// What the checker has made so far, in units: its instantiations,
    /// types, symbols, signatures and mappers. What it makes for a lift
    /// is the lift's work, which no count of the lift's own measures (the
    /// members a type the lift writes resolves).
    pub(super) fn made(&self) -> u64 {
        let checker = &*self.checker;
        let things = u64::from(checker.type_count)
            .saturating_add(u64::from(checker.symbol_count))
            .saturating_add(u64::from(checker.signature_count))
            .saturating_add(count(checker.mappers.len()));
        u64::from(checker.total_instantiation_count)
            .saturating_mul(INSTANTIATION)
            .saturating_add(things.saturating_mul(MADE))
    }

    /// Spends `units` and what the checker made since `before` (`made`):
    /// the work of a lift, which its cuts bound ([`HEADER_BYTES`],
    /// [`LIFT_BYTES`]) and whose use (`lifted_help`) is charged after it.
    pub(super) fn spend_made(&mut self, units: u64, before: u64) {
        let made = self.made().saturating_sub(before);
        self.work.spend(made.saturating_add(units));
    }

    fn lift(&mut self, shape: Shape, symbol: SymbolId) -> Result<Option<Lifted>, CompilerFailure> {
        let before = self.made();
        // The declared type: the instance's of a class or an interface,
        // the alias's object type.
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        let name = self
            .checker
            .type_to_string_ex(declared, Node::NIL, WRITTEN, None);
        let (mut header, bases) = match shape {
            Shape::Instance { class } => {
                let keyword = if class { "class" } else { "interface" };
                let bases = self.checker.get_base_types(declared);
                (format!("{keyword} {name}"), bases)
            }
            Shape::Statics => (format!("class {name}"), Vec::new()),
            Shape::Alias => (format!("type {name} ="), Vec::new()),
        };
        // What to write, in its order: index signatures, fields, call and
        // construct signatures, methods. A class's static side writes its
        // construct signatures and statics, then its instance's members.
        let mut indexes = Vec::new();
        let mut signatures = Vec::new();
        let mut listed: Vec<(SymbolId, bool)> = Vec::new();
        match shape {
            Shape::Statics => {
                // A public constructor of no parameter says nothing
                // `new C()` does not (upstream's `write_constructor`
                // writes one that takes some or is not public).
                let statics = self.checker.get_type_of_symbol(symbol);
                let constructs = self
                    .checker
                    .get_signatures_of_type(statics, SignatureKind::CONSTRUCT)
                    .to_vec();
                for signature in constructs {
                    let shown = !self.checker.sig(signature).parameters.is_empty()
                        || !self.constructor_access(signature).is_empty();
                    if shown {
                        signatures.push(Line::Constructor(signature));
                    }
                }
                let properties = self.checker.get_properties_of_type(statics).to_vec();
                listed.extend(properties.into_iter().map(|member| (member, true)));
                let members = self.checker.get_properties_of_type(declared).to_vec();
                listed.extend(members.into_iter().map(|member| (member, false)));
            }
            Shape::Instance { .. } | Shape::Alias => {
                indexes.extend(
                    self.checker
                        .get_index_infos_of_type(declared)
                        .iter()
                        .map(|&info| Line::Index(info)),
                );
                signatures.extend(
                    self.checker
                        .get_signatures_of_type(declared, SignatureKind::CALL)
                        .iter()
                        .map(|&signature| Line::Call(signature)),
                );
                signatures.extend(
                    self.checker
                        .get_signatures_of_type(declared, SignatureKind::CONSTRUCT)
                        .iter()
                        .map(|&signature| Line::Construct(signature)),
                );
                let members = self.checker.get_properties_of_type(declared).to_vec();
                listed.extend(members.into_iter().map(|member| (member, false)));
            }
        }
        // The header's name, each base and line read, and what the
        // checker made for them.
        let lines_count = listed
            .len()
            .saturating_add(signatures.len())
            .saturating_add(indexes.len())
            .saturating_add(bases.len());
        let units = count(lines_count)
            .saturating_mul(64)
            .saturating_add(count(header.len()));
        self.spend_made(units, before);
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        for (property, is_static) in listed {
            let is_key = self.symbol_key(property).is_some();
            let data = self.checker.sym(property);
            if data.name.is_internal() && !is_key {
                continue;
            }
            let member_name = text_of(self.ast.names.text(&data.name));
            if (!is_key && member_name.starts_with(RESERVED_PREFIX))
                || (is_static && member_name == "prototype")
            {
                continue;
            }
            let line = Line::Member {
                property,
                is_static,
            };
            if data.flags.intersects(SymbolFlags::METHOD) {
                methods.push(line);
            } else {
                fields.push(line);
            }
        }
        // The bases written until the header's limit, then the lines
        // until the declaration's; a lift whose work spends the budget
        // stops, and is none.
        let mut body = String::new();
        let mut header_cut = false;
        let mut written_bases = 0_usize;
        let pieces = bases
            .into_iter()
            .map(Line::Base)
            .chain(indexes)
            .chain(fields)
            .chain(signatures)
            .chain(methods);
        for piece in pieces {
            let base = matches!(piece, Line::Base(_));
            if base && header.len() > HEADER_BYTES {
                if !header_cut {
                    header.push_str(", …");
                    header_cut = true;
                }
                continue;
            }
            // What printing it walks, spent as it is walked, before it is
            // printed.
            self.piece_cost(&piece);
            if self.work.spent() {
                return Ok(None);
            }
            let before = self.made();
            let written = self.line(&piece, shape, symbol)?;
            let bytes = count(written.len());
            self.spend_made(bytes, before);
            if self.work.spent() {
                return Ok(None);
            }
            if base {
                header.push_str(if written_bases == 0 {
                    " extends "
                } else {
                    ", "
                });
                header.push_str(&written);
                written_bases = written_bases.saturating_add(1);
                continue;
            }
            let length = header
                .len()
                .saturating_add(OPEN.len())
                .saturating_add(body.len())
                .saturating_add(written.len());
            if length > LIFT_BYTES {
                body.push_str("  …\n");
                break;
            }
            body.push_str(&written);
        }
        let mut text = header;
        text.push_str(OPEN);
        text.push_str(&body);
        text.push('}');
        let span = match self.checker.sym(symbol).declarations.first().copied() {
            Some(declaration) => self.span_of(declaration)?,
            None => None,
        };
        Ok(Some(Lifted { text, span }))
    }

    /// The key of `property` as a program writes it, `[k]`, where a symbol
    /// the program declares is it (I-743); none of a name, a private name,
    /// the checker's own names and the runtime's `[Symbol.iterator]`, which
    /// no program writes (`Symbol` is not available).
    fn symbol_key(&mut self, property: SymbolId) -> Option<String> {
        let name = self.checker.sym(property).name;
        if !name.is_internal() || !self.ast.names.text(&name).contains('@') {
            return None;
        }
        let shown = self.checker.symbol_to_string(property);
        (shown.starts_with('[') && !shown.starts_with("[Symbol.")).then_some(shown)
    }

    /// Spends the work of printing `piece`'s types (`print_cost`). An
    /// optional member's type is filtered of its `undefined` part by
    /// part, for the walk and for the line (`removeMissingOrUndefinedType`).
    fn piece_cost(&mut self, piece: &Line) {
        let mark = self.made();
        match *piece {
            Line::Base(base) => self.print_cost(vec![Reach::Type(base)], mark),
            Line::Index(info) => self.print_cost(vec![Reach::Index(info)], mark),
            Line::Call(signature) | Line::Construct(signature) | Line::Constructor(signature) => {
                self.signature_cost(signature, mark);
            }
            Line::Member { property, .. } => {
                let ty = self.checker.get_type_of_symbol(property);
                let flags = self.checker.sym(property).flags;
                if flags.intersects(SymbolFlags::OPTIONAL) {
                    let parts = self.flattened(ty);
                    self.work.spend(parts.saturating_mul(2));
                }
                if flags.intersects(SymbolFlags::METHOD) {
                    // Each overload is a line of its own, printed in full.
                    let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
                    let mut mark = mark;
                    for &signature in signatures.iter() {
                        if self.work.spent() {
                            return;
                        }
                        self.signature_cost(signature, mark);
                        mark = self.made();
                    }
                } else {
                    self.print_cost(vec![Reach::Type(ty)], mark);
                }
            }
        }
    }

    /// The parts of `ty` flattened, one of a type that is no union.
    fn flattened(&self, ty: TypeId) -> u64 {
        let data = self.checker.ty(ty);
        if data.flags.intersects(TypeFlags::UNION) {
            count(data.types().len())
        } else {
            1
        }
    }

    /// `signature` as `signature_to_string` writes it, its printing
    /// priced first (`signature_cost`) and what the printer made after:
    /// `None` once the budget is spent.
    pub(super) fn written_signature(&mut self, signature: SignatureId) -> Option<String> {
        let mark = self.made();
        self.signature_cost(signature, mark);
        if self.work.spent() {
            return None;
        }
        let before = self.made();
        let written = self.checker.signature_to_string(signature);
        self.spend_made(count(written.len()), before);
        (!self.work.spent()).then_some(written)
    }

    /// `ty` as `type_to_string` writes it, its printing priced first
    /// (`print_cost`) and what the printer made after: `None` once the
    /// budget is spent.
    pub(super) fn written_type(&mut self, ty: TypeId) -> Option<String> {
        let mark = self.made();
        self.print_cost(vec![Reach::Type(ty)], mark);
        if self.work.spent() {
            return None;
        }
        let before = self.made();
        let written = self.checker.type_to_string(ty);
        self.spend_made(count(written.len()), before);
        (!self.work.spent()).then_some(written)
    }

    /// Spends the work of printing `signature` as a line, which writes
    /// its type parameters and parameters in full: each parameter asked
    /// whether it is optional (`isOptionalParameter`, which finds its
    /// index among them: the count squared), filtered of its `undefined`
    /// when it is (its parts), and each type walked on its own
    /// (`print_cost`), the walk stopping once the budget is spent.
    fn signature_cost(&mut self, signature: SignatureId, mark: u64) {
        let listed = count(self.checker.sig(signature).parameters.len());
        self.work.spend(listed.saturating_mul(listed));
        if self.work.spent() {
            return;
        }
        let data = self.checker.sig(signature);
        let this = data.this_parameter;
        let parameters = data.parameters.clone();
        let type_parameters = data.type_parameters.clone();
        let mut mark = mark;
        for parameter in type_parameters {
            let constraint = self.checker.get_constraint_of_type_parameter(parameter);
            let default = self.checker.get_default_from_type_parameter(parameter);
            self.print_cost(vec![Reach::Type(constraint), Reach::Type(default)], mark);
            if self.work.spent() {
                return;
            }
            mark = self.made();
        }
        let symbols = (!this.is_nil())
            .then_some(this)
            .into_iter()
            .chain(parameters);
        for parameter in symbols {
            let ty = self.checker.get_type_of_symbol(parameter);
            let parts = self.flattened(ty);
            self.work.spend(parts);
            self.print_cost(vec![Reach::Type(ty)], mark);
            if self.work.spent() {
                return;
            }
            mark = self.made();
        }
        let mut last = vec![Reach::Type(
            self.checker.get_return_type_of_signature(signature),
        )];
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if !predicate.is_nil() {
            last.push(Reach::Type(self.checker.pred(predicate).t));
        }
        self.print_cost(last, mark);
    }

    /// The work of printing `start`: a step a type, a signature or an
    /// index signature, and each part of a union, an intersection or a
    /// template literal, which the printer lists in full before it cuts
    /// its text. Walked as the node builder reaches them, each list to
    /// [`LIST_ROOM`] items: an alias's type arguments (its name is
    /// written); a union's origin, written in its stead, or else its parts;
    /// a reference's type arguments; an object literal type's properties,
    /// signatures and index signatures, a mapped type's constraint, name
    /// and template; a signature's type parameters (constraints and
    /// defaults), `this`, parameters, return type and predicate; the
    /// parts of `keyof`, an indexed access, a template literal, a string
    /// mapping, a substitution and a conditional type (its branches as
    /// the checker instantiates them), and an `infer` type parameter's
    /// constraint. A class, an interface or another type parameter is
    /// written by its name.
    ///
    /// Each step costs [`PRINT_STEP`] units and each item put aside
    /// [`PUSHED`]; a type is written out once (met again, the printer's
    /// text is cut by then, a step), the instances of one type literal to
    /// [`SYMBOL_EXPANSIONS`] times. A step may resolve
    /// what the check did not (an instantiation's members): each step
    /// spends its units and what the checker made for it since `mark`,
    /// and the walk stops once the budget is spent: the budget bounds it.
    fn print_cost(&mut self, start: Vec<Reach>, mut mark: u64) {
        let mut seen: rustc_hash::FxHashSet<Reach> = rustc_hash::FxHashSet::default();
        let mut literals: rustc_hash::FxHashMap<SymbolId, u32> = rustc_hash::FxHashMap::default();
        let mut pending = start;
        while let Some(at) = pending.pop() {
            let literal = match at {
                Reach::Type(ty) if !ty.is_nil() => self.literal_symbol(ty),
                _ => None,
            };
            let instances = literal.map(|symbol| literals.entry(symbol).or_insert(0));
            if !seen.insert(at)
                || instances
                    .as_ref()
                    .is_some_and(|instances| **instances >= SYMBOL_EXPANSIONS)
            {
                self.work.spend(PRINT_STEP);
                if self.work.spent() {
                    break;
                }
                continue;
            }
            if let Some(instances) = instances {
                *instances = instances.saturating_add(1);
            }
            let before = count(pending.len());
            let parts = match at {
                Reach::Type(ty) if !ty.is_nil() => self.printed_parts(ty, LIST_ROOM, &mut pending),
                Reach::Signature(signature) if !signature.is_nil() => {
                    self.signature_parts(signature, LIST_ROOM, &mut pending)
                }
                Reach::Index(info) if !info.is_nil() => {
                    let info = self.checker.index_info(info);
                    pending.push(Reach::Type(info.key_type));
                    pending.push(Reach::Type(info.value_type));
                    0
                }
                Reach::Type(_) | Reach::Signature(_) | Reach::Index(_) => 0,
            };
            let waiting = count(pending.len());
            let pushed = waiting.saturating_sub(before);
            let made = self.made();
            self.work.spend(
                made.saturating_sub(mark)
                    .saturating_add(parts)
                    .saturating_add(PRINT_STEP)
                    .saturating_add(pushed.saturating_mul(PUSHED)),
            );
            mark = made;
            if self.work.spent() {
                break;
            }
        }
    }

    /// The symbol of the type literal `ty` is an instance of (written out
    /// by its members, no alias): none of another type.
    fn literal_symbol(&self, ty: TypeId) -> Option<SymbolId> {
        let data = self.checker.ty(ty);
        (data.alias.is_none()
            && !data.symbol.is_nil()
            && data.object_flags.intersects(
                ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED | ObjectFlags::REVERSE_MAPPED,
            ))
        .then_some(data.symbol)
    }

    /// Adds to `pending` (at most `room` of each list) what the printer
    /// reaches from the type `ty`; returns the parts it lists in full.
    fn printed_parts(&mut self, ty: TypeId, room: usize, pending: &mut Vec<Reach>) -> u64 {
        let types = |list: &[TypeId], pending: &mut Vec<Reach>| {
            pending.extend(list.iter().take(room).copied().map(Reach::Type));
            count(list.len())
        };
        let data = self.checker.ty(ty);
        if let Some(alias) = data.alias.as_ref() {
            return types(alias.type_arguments(), pending);
        }
        let object_flags = data.object_flags;
        match &data.data {
            // The printer writes a union's origin in its stead.
            TypeData::Union(union) if !union.origin.is_nil() => types(&[union.origin], pending),
            TypeData::Union(union) => types(&union.union_or_intersection.types, pending),
            TypeData::Intersection(intersection) => {
                types(&intersection.union_or_intersection.types, pending)
            }
            TypeData::TemplateLiteral(template) => types(&template.types, pending),
            TypeData::Index(index) => types(&[index.target], pending),
            TypeData::StringMapping(mapping) => types(&[mapping.target], pending),
            TypeData::Substitution(substitution) => types(&[substitution.base_type], pending),
            TypeData::IndexedAccess(access) => {
                types(&[access.object_type, access.index_type], pending)
            }
            TypeData::Conditional(conditional) => {
                let (check, extends) = (conditional.check_type, conditional.extends_type);
                let truthy = self.checker.get_true_type_from_conditional_type(ty);
                let falsy = self.checker.get_false_type_from_conditional_type(ty);
                types(&[check, extends, truthy, falsy], pending)
            }
            TypeData::TypeParameter(_) => {
                let declaration = self
                    .checker
                    .sym(data.symbol)
                    .declarations
                    .first()
                    .copied()
                    .unwrap_or(Node::NIL);
                let ast = self.ast;
                if declaration.is_nil()
                    || declaration.parent(ast).kind(ast) != SyntaxKind::InferType
                {
                    return 0;
                }
                let constraint = self.checker.get_constraint_of_type_parameter(ty);
                types(&[constraint], pending)
            }
            TypeData::Mapped(_) => {
                let constraint = self.checker.get_constraint_type_from_mapped_type(ty);
                let name = self.checker.get_name_type_from_mapped_type(ty);
                let template = self.checker.get_template_type_from_mapped_type(ty);
                types(&[constraint, name, template], pending)
            }
            _ if object_flags.intersects(ObjectFlags::REFERENCE) => {
                let arguments = self.checker.get_type_arguments(ty);
                types(&arguments, pending)
            }
            _ if object_flags.intersects(ObjectFlags::ANONYMOUS | ObjectFlags::REVERSE_MAPPED) => {
                let properties = self.checker.get_properties_of_type(ty);
                for &property in properties.iter().take(room) {
                    pending.push(Reach::Type(self.checker.get_type_of_symbol(property)));
                }
                for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                    let signatures = self.checker.get_signatures_of_type(ty, kind);
                    pending.extend(signatures.iter().take(room).copied().map(Reach::Signature));
                }
                let infos = self.checker.get_index_infos_of_type(ty);
                pending.extend(infos.iter().take(room).copied().map(Reach::Index));
                0
            }
            _ => 0,
        }
    }

    /// Adds to `pending` what the printer reaches from `signature`;
    /// returns its parameters' count squared, which the printer's
    /// question whether each is optional walks (`isOptionalParameter`).
    fn signature_parts(
        &mut self,
        signature: SignatureId,
        room: usize,
        pending: &mut Vec<Reach>,
    ) -> u64 {
        let data = self.checker.sig(signature);
        let count = count(data.parameters.len());
        let this = data.this_parameter;
        let parameters: Vec<SymbolId> = data.parameters.iter().take(room).copied().collect();
        let type_parameters: Vec<TypeId> =
            data.type_parameters.iter().take(room).copied().collect();
        for parameter in type_parameters {
            let constraint = self.checker.get_constraint_of_type_parameter(parameter);
            let default = self.checker.get_default_from_type_parameter(parameter);
            pending.push(Reach::Type(constraint));
            pending.push(Reach::Type(default));
        }
        let symbols = (!this.is_nil())
            .then_some(this)
            .into_iter()
            .chain(parameters);
        for parameter in symbols.take(room) {
            pending.push(Reach::Type(self.checker.get_type_of_symbol(parameter)));
        }
        pending.push(Reach::Type(
            self.checker.get_return_type_of_signature(signature),
        ));
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if !predicate.is_nil() {
            pending.push(Reach::Type(self.checker.pred(predicate).t));
        }
        count.saturating_mul(count)
    }

    /// The text of one piece (`line`) of the lifted declaration of
    /// `owner`.
    fn line(
        &mut self,
        line: &Line,
        shape: Shape,
        owner: SymbolId,
    ) -> Result<String, CompilerFailure> {
        let mut out = String::new();
        match *line {
            Line::Base(base) => {
                out = self
                    .checker
                    .type_to_string_ex(base, Node::NIL, WRITTEN, None);
            }
            Line::Index(info) => {
                let info = self.checker.index_info(info);
                let (key, value, readonly) = (info.key_type, info.value_type, info.is_readonly);
                let key = self
                    .checker
                    .type_to_string_ex(key, Node::NIL, WRITTEN, None);
                let value = self
                    .checker
                    .type_to_string_ex(value, Node::NIL, WRITTEN, None);
                let readonly = if readonly { "readonly " } else { "" };
                let _ = writeln!(out, "  {readonly}[key: {key}]: {value};");
            }
            Line::Call(signature) => {
                let written = self.checker.signature_to_string(signature);
                let _ = writeln!(out, "  {written};");
            }
            Line::Construct(signature) => {
                // `new (…): T`, the construct signature's own form.
                let written = self.checker.signature_to_string(signature);
                let _ = writeln!(out, "  {written};");
            }
            Line::Constructor(signature) => {
                // `private constructor(x: number);`, as a class writes it.
                let access = self.constructor_access(signature);
                let parameters = self.checker.sig(signature).parameters.clone();
                let mut written = Vec::with_capacity(parameters.len());
                for (index, parameter) in parameters.into_iter().enumerate() {
                    let declaration = self.checker.sym(parameter).value_declaration;
                    let name = &self.checker.sym(parameter).name;
                    // A destructured parameter's name is the binder's.
                    let written_name = if declaration.is_nil() {
                        Node::NIL
                    } else {
                        declaration.name(self.ast)
                    };
                    let pattern = !written_name.is_nil()
                        && crate::ast::is_binding_pattern(self.ast, written_name);
                    let name = if pattern || name.is_internal() {
                        format!("arg{index}")
                    } else {
                        text_of(self.ast.names.text(name))
                    };
                    let (rest, optional) = if declaration.is_nil() {
                        (false, false)
                    } else {
                        (
                            declaration.dot_dot_dot_token(self.ast).is_some(),
                            self.checker.is_optional_parameter(declaration),
                        )
                    };
                    let mut ty = self.checker.get_type_of_symbol(parameter);
                    if optional {
                        ty = self.checker.remove_missing_or_undefined_type(ty);
                    }
                    let ty = self.checker.type_to_string(ty);
                    written.push(format!(
                        "{}{name}{}: {ty}",
                        if rest { "..." } else { "" },
                        if optional { "?" } else { "" }
                    ));
                }
                let _ = writeln!(out, "  {access}constructor({});", written.join(", "));
            }
            Line::Member {
                property,
                is_static,
            } => {
                // What a program outside the class may not reach says so.
                let modifiers = self
                    .checker
                    .get_declaration_modifier_flags_from_symbol(property);
                let access = if modifiers.intersects(ModifierFlags::PRIVATE) {
                    "private "
                } else if modifiers.intersects(ModifierFlags::PROTECTED) {
                    "protected "
                } else {
                    ""
                };
                let prefix = format!("{access}{}", if is_static { "static " } else { "" });
                if let Some(summary) = self.summary(property)? {
                    let _ = writeln!(out, "  /** {summary} */");
                }
                let data = self.checker.sym(property);
                let flags = data.flags;
                let shown = match self.symbol_key(property) {
                    Some(key) => key,
                    None => {
                        let data = self.checker.sym(property);
                        super::shown_name(&text_of(self.ast.names.text(&data.name)))
                    }
                };
                let from = match shape {
                    Shape::Alias => String::new(),
                    _ => self
                        .inherited_from(property, owner)
                        .map(|owner| format!("  // from {owner}"))
                        .unwrap_or_default(),
                };
                let optional = flags.intersects(SymbolFlags::OPTIONAL);
                let question = if optional { "?" } else { "" };
                let mut member_type = self.checker.get_type_of_symbol(property);
                if optional {
                    // As TypeScript writes an optional member: its type
                    // without the `undefined` the `?` adds.
                    member_type = self.checker.remove_missing_or_undefined_type(member_type);
                }
                if flags.intersects(SymbolFlags::METHOD) {
                    // Its overloads, each a declaration of the member's.
                    let signatures = self
                        .checker
                        .get_signatures_of_type(member_type, SignatureKind::CALL)
                        .to_vec();
                    for signature in signatures {
                        let written = self.checker.signature_to_string(signature);
                        let _ = writeln!(out, "  {prefix}{shown}{question}{written};{from}");
                    }
                } else {
                    // A `readonly` property, a getter of no setter.
                    let readonly = if self.checker.is_readonly_symbol(property) {
                        "readonly "
                    } else {
                        ""
                    };
                    let written =
                        self.checker
                            .type_to_string_ex(member_type, Node::NIL, WRITTEN, None);
                    let _ = writeln!(
                        out,
                        "  {prefix}{readonly}{shown}{question}: {written};{from}"
                    );
                }
            }
        }
        Ok(out)
    }

    /// `private ` or `protected ` of a constructor `signature` that is
    /// one, else nothing.
    pub(super) fn constructor_access(
        &self,
        signature: crate::prelude::SignatureId,
    ) -> &'static str {
        let declaration = self.checker.sig(signature).declaration;
        if declaration.is_nil() || declaration.kind(self.ast) != SyntaxKind::Constructor {
            return "";
        }
        let flags = crate::ast::get_combined_modifier_flags(self.ast, declaration);
        if flags.intersects(ModifierFlags::PRIVATE) {
            "private "
        } else if flags.intersects(ModifierFlags::PROTECTED) {
            "protected "
        } else {
            ""
        }
    }

    /// The name of the class or interface `member` is declared in, when
    /// it is not `owner`'s own (an inherited member; a parameter
    /// property's class is its constructor's).
    fn inherited_from(&mut self, member: SymbolId, owner: SymbolId) -> Option<String> {
        let ast = self.ast;
        let declaration = self.checker.sym(member).declarations.first().copied()?;
        let parent = if declaration.kind(ast) == SyntaxKind::Parameter {
            declaration.parent(ast).parent(ast)
        } else {
            declaration.parent(ast)
        };
        if !matches!(
            parent.kind(ast),
            SyntaxKind::ClassDeclaration
                | SyntaxKind::ClassExpression
                | SyntaxKind::InterfaceDeclaration
        ) {
            return None;
        }
        let declaring = self.checker.get_symbol_of_declaration(parent);
        if declaring.is_nil() || declaring == owner {
            return None;
        }
        Some(text_of(
            self.ast.names.text(&self.checker.sym(declaring).name),
        ))
    }

    /// What `ty` declares, with the symbol of its declaration.
    fn shape(&mut self, ty: TypeId) -> Option<(Shape, SymbolId)> {
        let data = self.checker.ty(ty);
        if !data.flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        let object_flags = data.object_flags;
        if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE) {
            let target = self.checker.get_target_type(ty);
            let target_flags = self.checker.ty(target).object_flags;
            if !target_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE) {
                // A tuple's or an array literal's reference of no interface.
                return None;
            }
            let symbol = self.checker.ty(target).symbol;
            if symbol.is_nil() {
                return None;
            }
            let class = target_flags.intersects(ObjectFlags::CLASS);
            // A class of no name has no header to write.
            if class && self.nameless_class(symbol) {
                return None;
            }
            return Some((Shape::Instance { class }, symbol));
        }
        let symbol = data.symbol;
        if !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
        {
            return (!self.nameless_class(symbol)).then_some((Shape::Statics, symbol));
        }
        let alias = data.alias.as_ref().map(|alias| alias.symbol)?;
        if alias.is_nil() {
            return None;
        }
        // An alias of a type literal; a mapped type's alias (`Partial`)
        // declares no members of its own.
        let declared = self.checker.get_declared_type_of_symbol(alias);
        let declared = self.checker.ty(declared);
        (declared.flags.intersects(TypeFlags::OBJECT)
            && declared.object_flags.intersects(ObjectFlags::ANONYMOUS)
            && !declared.object_flags.intersects(ObjectFlags::MAPPED))
        .then_some((Shape::Alias, alias))
    }

    /// The doc summary of `member`'s first declaration, one line.
    fn summary(&mut self, member: SymbolId) -> Result<Option<String>, CompilerFailure> {
        let Some(declaration) = self.checker.sym(member).declarations.first().copied() else {
            return Ok(None);
        };
        self.declaration_summary(declaration)
    }

    /// The doc summary of `declaration` (an overload's own, DIA-003), one
    /// line.
    pub(super) fn declaration_summary(
        &mut self,
        declaration: Node,
    ) -> Result<Option<String>, CompilerFailure> {
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, declaration);
        if root.is_nil() {
            return Ok(None);
        }
        let summary = if self.files.is_source(root) {
            self.source_summary(root, declaration)?
        } else {
            self.library_summary(root, declaration)
        };
        Ok(summary
            .map(|summary| one_line(&summary))
            .filter(|line| !line.is_empty()))
    }

    /// The summary of the documentation comment before `declaration` in
    /// the caller's file `root` (the last one before its first token).
    fn source_summary(
        &mut self,
        root: Node,
        declaration: Node,
    ) -> Result<Option<String>, CompilerFailure> {
        let ast = self.ast;
        let start = crate::scanner_util::get_token_pos_of_node(ast, declaration, root, false);
        let text = FileLike::Source(root).text(ast);
        let (Ok(pos), Ok(start)) = (
            usize::try_from(declaration.pos(ast)),
            usize::try_from(start),
        ) else {
            return Ok(None);
        };
        let Some(trivia) = text.get(pos..start) else {
            return Ok(None);
        };
        self.work.spend(count(trivia.len()));
        let Some((from, to)) = crate::sources::last_doc_comment(trivia) else {
            return Ok(None);
        };
        let Some(comment) = trivia.get(from..to) else {
            return Ok(None);
        };
        // The parser takes the comment's own span, which its text fills.
        let at = |offset: usize| i32::try_from(pos.saturating_add(offset)).ok();
        let (Some(from), Some(to)) = (at(from), at(to)) else {
            return Ok(None);
        };
        let raw = RawDoc {
            text: text_of(comment),
            span: self.files.span(root, from, to)?,
        };
        Ok(parse_doc_comment(&raw).ok().map(|doc| doc.summary))
    }

    /// The summary the runtime's declaration entry gives the member
    /// `declaration` of an interface or a class the global scope rendered.
    fn library_summary(&mut self, root: Node, declaration: Node) -> Option<String> {
        let ast = self.ast;
        let owner = declaration.parent(ast);
        // A call or construct signature has no name to look its doc up by
        // (a signature help's, DIA-003).
        let named = declaration.name(ast);
        if named.is_nil()
            || !matches!(
                owner.kind(ast),
                SyntaxKind::InterfaceDeclaration | SyntaxKind::ClassDeclaration
            )
        {
            return None;
        }
        // The rendered file's index, found once per file.
        let file = match self.library_files.get(&root) {
            Some(file) => *file,
            None => {
                let file = self
                    .scope
                    .file_index(&FileLike::Source(root).file_name(ast));
                self.library_files.insert(root, file);
                file
            }
        }?;
        let (path, meaning) = path_of(ast, owner)?;
        if meaning != Meaning::Type {
            return None;
        }
        let entry = self.scope.entries().at(file, &path, meaning)?;
        let Symbol::Type(symbol) = entry.symbol else {
            return None;
        };
        let name = text_of(named.text(ast));
        let doc = match &symbol.kind {
            TypeKind::Interface {
                methods,
                properties,
                ..
            } => methods
                .get(&name)
                .and_then(|method| method.doc.as_ref())
                .or_else(|| {
                    properties
                        .get(&name)
                        .and_then(|property| property.doc.as_ref())
                }),
            TypeKind::Class {
                methods,
                fields,
                statics,
                static_fields,
                ..
            } => methods
                .get(&name)
                .or_else(|| statics.get(&name))
                .and_then(|method| method.doc.as_ref())
                .or_else(|| {
                    fields
                        .get(&name)
                        .or_else(|| static_fields.get(&name))
                        .and_then(|field| field.doc.as_ref())
                }),
            _ => None,
        };
        doc.map(|doc| doc.summary.clone())
    }
}

/// `summary` as one line: its whitespace runs one space, cut at
/// [`SUMMARY_CHARS`] with `…`, and no `*/` (which would end the comment
/// it is shown in).
fn one_line(summary: &str) -> String {
    let joined = summary
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("*/", "* /");
    if joined.chars().count() <= SUMMARY_CHARS {
        return joined;
    }
    let mut cut: String = joined.chars().take(SUMMARY_CHARS).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_is_one_line_that_ends_no_comment() {
        assert_eq!(one_line("  One\n * two\tthree  "), "One * two three");
        // `*/` would end the comment the declaration shows it in.
        assert_eq!(one_line("a */ b"), "a * / b");
        // Cut at the limit, by characters.
        let long = "é".repeat(SUMMARY_CHARS + 5);
        let cut = one_line(&long);
        assert_eq!(cut.chars().count(), SUMMARY_CHARS + 1);
        assert!(cut.ends_with('…'));
        assert_eq!(
            one_line(&"é".repeat(SUMMARY_CHARS)).chars().count(),
            SUMMARY_CHARS
        );
    }
}
