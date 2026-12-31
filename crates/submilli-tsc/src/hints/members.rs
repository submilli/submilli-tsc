//! The hints of an unknown member (TS2339, TS2551, TS2550, TS2812,
//! TS2576, TS7053): the runtime's unknown-member family (F1 of `docs/diagnostics-parity.tsv`).
//!
//! The receiver is what the check read the member of, by the node the
//! pin reports at: the object of a property access or of an element
//! access by a literal key, the left of a qualified name, the object type
//! of an indexed access type, the pattern a binding element names a
//! property of. Its type is the one the check recorded for that
//! expression (a narrowed reference's narrowed type), or the checker's
//! type of the type node; without `null` and `undefined` (which the
//! check removes before it reads a member), and its apparent type (a
//! primitive's interface, a type parameter's constraint). A receiver that
//! has no value here, or one of type `unknown`, has no members to offer:
//! `no_value` says why.

use std::rc::Rc;

use submilli_front_end::compiler_error::CompilerFailure;

use super::rank::{COMPARED_BYTES, count};
use super::{CANDIDATES, Hinter, advises_lib, candidates, is_name_like, shown_name};
use crate::ast::{skip_parentheses, try_get_property_name_text};
use crate::diagnostic::{CandidateKind, Help};
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::{CHECKER_ONLY, RESERVED_PREFIX};
use crate::prelude::{
    ModifierFlags, Node, ObjectFlags, SignatureFlags, SignatureKind, SymbolFlags, SymbolId,
    SyntaxKind, TypeData, TypeFacts, TypeFlags, TypeId,
};
use crate::sources::text_of;

/// The most construct signatures whose instance an instance-member note
/// looks in.
const CONSTRUCTS: usize = 20;

/// The methods of an array that change it.
const ARRAY_CHANGES: [&str; 9] = [
    "copyWithin",
    "fill",
    "pop",
    "push",
    "reverse",
    "shift",
    "sort",
    "splice",
    "unshift",
];

/// The methods of a `Map` or a `Set` that change it.
const COLLECTION_CHANGES: [&str; 4] = ["add", "clear", "delete", "set"];

/// The most patterns a destructuring assignment's member hint looks out
/// through (`({ a: { b: { zz } } } = v)`): deeper ones get none.
const ASSIGNED_DEPTH: usize = 32;

/// The most types a destructuring assignment's pattern is read from
/// (each default on its way adds one).
const ASSIGNED_TYPES: usize = 8;

/// One member of a receiver.
#[derive(Clone, Debug)]
pub(super) struct Member {
    pub(super) name: String,
    pub(super) method: bool,
    pub(super) symbol: SymbolId,
}

/// Names a model may reach for from another language, with the members
/// the runtime's built-ins name the same operation by (D-830): a near
/// miss edit distance cannot find (`add` of a `Map` is `set`). The first
/// the receiver has is the suggestion.
const EQUIVALENTS: &[(&str, &[&str])] = &[
    ("add", &["push", "set"]),
    ("append", &["push", "add"]),
    ("insert", &["push", "add", "set"]),
    ("put", &["set"]),
    ("push", &["add"]),
    ("contains", &["includes", "has"]),
    ("containsKey", &["has"]),
    ("remove", &["delete"]),
    ("erase", &["delete"]),
    ("size", &["length"]),
    ("length", &["size"]),
    ("count", &["length", "size"]),
    ("len", &["length", "size"]),
    ("toLower", &["toLowerCase"]),
    ("toUpper", &["toUpperCase"]),
    ("lower", &["toLowerCase"]),
    ("upper", &["toUpperCase"]),
    ("strip", &["trim"]),
    ("get", &["at"]),
    ("sorted", &["toSorted"]),
    ("reversed", &["toReversed"]),
    ("items", &["entries"]),
];

/// The access a member is missing from.
struct Access {
    /// The receiver's type, as the check read the member of it.
    receiver: TypeId,
    /// The receiver's node (an expression or a type node).
    object: Node,
    /// The access node of an expression's access; `None` for a type's
    /// and a destructuring's.
    access: Option<Node>,
    /// Where the members' accessibility is asked: the access, a `typeof`
    /// query's name or a destructuring's binding element (as the check
    /// asks it); `None` for a type's.
    place: Option<Node>,
    is_super: bool,
    /// The other types the check read the member of at the same node (a
    /// pattern under a default, read from the outer property's type and
    /// from the default's); the diagnostic's message names which.
    others: Vec<TypeId>,
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the unknown member `diagnostic` reports at `node`.
    pub(super) fn member(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        // The pin reports some at an element access (TS2576): its key.
        let node = if node.kind(ast) == SyntaxKind::ElementAccessExpression {
            node.argument_expression(ast)
        } else {
            node
        };
        if !is_name_like(ast, node) {
            return Ok(Vec::new());
        }
        self.checker.begin_query();
        let Some(access) = self.access(node) else {
            return Ok(Vec::new());
        };
        let missing = text_of(node.text(ast));
        let receiver = self.reported_receiver(diagnostic, &access);
        if let Some(at) = access.access
            && let Some(text) = self.no_value(at.expression(ast), receiver)
        {
            return Ok(vec![Help::Note { text }]);
        }
        let receiver = self.checker.get_non_nullable_type(receiver);
        // A receiver only the checker may name (`Symbol`'s, STC0027 says
        // so) has no members to offer.
        if self.checker_only(receiver) {
            return Ok(Vec::new());
        }
        // A static read through an instance: the pin's message names the
        // repair; the rewrite is it, by the class's bare name (no type
        // arguments, which a static's read does not take).
        if diagnostic.code == 2576 {
            return self.static_rewrite(receiver, &access, &missing);
        }
        let members = self.members_of(receiver, &access);
        let mut helps = Vec::new();
        // The near miss: the pin's, an equivalent, the runtime's.
        let pins = (diagnostic.code == 2551)
            .then(|| diagnostic.message_args.get(2).cloned())
            .flatten();
        // A private name's near miss would be another, which the members
        // leave out: none but the pin's (TypeScript gives no other).
        let private = node.kind(ast) == SyntaxKind::PrivateIdentifier;
        // `submilli:fs`'s namespace: Node.js's name's equivalent first,
        // as of an import (`fs.readFileSync` → `readText`).
        let equivalent = super::exports::fs_equivalent(&missing)
            .filter(|_| self.is_fs_namespace(receiver))
            .filter(|name| members.iter().any(|member| member.name == *name))
            .map(str::to_string);
        let readonly = self.of_readonly(receiver, &missing);
        let near = match equivalent.or(pins) {
            Some(name) => Some(name),
            // (`set` of a `ReadonlyMap` is no misspelled `get`.)
            None if private || readonly.is_some() => None,
            None => self.near_miss(&missing, &members),
        };
        // Quoted where it is no identifier, as the list shows it; a
        // private name as written.
        // A module's namespace (`import * as fs from "submilli:fs"`): the
        // near miss's declaration (DIA-006, the runtime's "module
        // declarations").
        let module_export = near
            .as_ref()
            .filter(|_| self.is_module_namespace(receiver))
            .and_then(|near| members.iter().find(|member| member.name == *near))
            .map(|member| (member.name.clone(), member.symbol));
        if let Some(name) = near {
            let name = if private { name } else { shown_name(&name) };
            helps.push(Help::DidYouMean { name });
        }
        // The runtime's repairs.
        let receiver_text = diagnostic.message_args.get(1).cloned().unwrap_or_default();
        if advises_lib(diagnostic.code) {
            helps.push(Help::Note {
                text: format!(
                    "Submilli has no `lib` option: no library adds `{missing}` to {receiver_text_code}, whose members are those its declarations give it", receiver_text_code = crate::quoting::code(&receiver_text)
                ),
            });
        }
        helps.extend(readonly.map(|text| Help::Note { text }));
        // A constructor named by a name (`Box`, `ns.Box`), not an
        // abstract class's: `new` it. Not a union's or an intersection's:
        // their combined signatures (parameters intersected, instances
        // reduced by subtype) are no work of the check's, whose read
        // looked up one member (D-836).
        let apparent = self.checker.get_reduced_apparent_type(receiver);
        let constructs = if self
            .checker
            .ty(apparent)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            Vec::new()
        } else {
            self.checker
                .get_signatures_of_type(apparent, SignatureKind::CONSTRUCT)
                .to_vec()
        };
        if !self.work.charge_each(constructs.len(), 64) {
            return Ok(Vec::new());
        }
        // Nor a class whose constructor is `private` or `protected`.
        let unconstructed = constructs.iter().any(|&signature| {
            self.checker
                .sig(signature)
                .flags
                .intersects(SignatureFlags::ABSTRACT)
                || !self.constructor_access(signature).is_empty()
        });
        let constructor =
            if !constructs.is_empty() && !unconstructed && self.runs_nothing(access.object) {
                self.short_source(root, access.object)
            } else {
                None
            };
        if let Some(shown) = &constructor {
            if missing == "new" {
                helps.push(Help::Note {
                    text: format!("`{shown}.new` is not a member; construct with `new {shown}(…)`"),
                });
            } else if self.instance_member(&constructs, &missing) {
                // Only a class of the caller's may take a `static`.
                let own_class = self.own_class(receiver);
                let declare = if own_class {
                    ", or declare it `static`"
                } else {
                    ""
                };
                helps.push(Help::Note {
                    text: format!(
                        "`{missing}` is an instance member of `{shown}`, not a static: read it through an instance (`new {shown}(…).{missing}`){declare}"
                    ),
                });
            }
        }
        let lacking = self.union_lacking(receiver, &missing);
        if let Some((lacking, objects)) = lacking {
            // A receiver whose narrowing a row refused (PRF-005, D-956) is
            // narrowed by no test of its own: the repair narrows a `const`.
            let object = skip_parentheses(ast, access.object);
            let first = if self
                .checker
                .refused_narrowings
                .get(&object)
                .is_some_and(|cause| cause.refuses_every_test())
            {
                let name = super::narrowing::read_text(ast, object)
                    .unwrap_or_else(|| receiver_text.clone());
                format!("read `{name}` into a `const` and narrow that to one member first")
            } else {
                format!(
                    "narrow {receiver_text_code} to one member first",
                    receiver_text_code = crate::quoting::code(&receiver_text)
                )
            };
            // `"x" in value` narrows a union of object types only.
            let text = if objects {
                format!("{first}: `instanceof`, a discriminant field, or `{missing:?} in value`")
            } else {
                format!("{first}: `typeof`, `instanceof` or a discriminant field")
            };
            helps.push(Help::Note { text });
            if let Some(help) = self.lifted_help(lacking)? {
                helps.push(help);
            }
        }
        // The members, methods first.
        let total = members.len();
        let ranked = super::rank::ranked(
            &missing,
            members.to_vec(),
            |member| &member.name,
            &mut self.work,
        );
        let top: Vec<&Member> = ranked.iter().take(CANDIDATES).collect();
        let items = top
            .iter()
            .filter(|member| member.method)
            .map(|member| format!("{}()", shown_name(&member.name)))
            .chain(
                top.iter()
                    .filter(|member| !member.method)
                    .map(|member| shown_name(&member.name)),
            )
            .collect();
        helps.extend(candidates(CandidateKind::Members, items, total));
        if let Some((name, symbol)) = module_export
            && let Some(help) = self.export_declaration(&name, symbol)?
        {
            helps.push(help);
        }
        // The receiver's declaration, of a receiver that is no union.
        if lacking.is_none() && !self.checker.ty(receiver).flags.intersects(TypeFlags::UNION) {
            let apparent = self.checker.get_apparent_type(receiver);
            if let Some(help) = self.lifted_help(apparent)? {
                helps.push(help);
            }
        }
        Ok(helps)
    }

    /// The hints of TS7053 at the element access `access` by a key of no
    /// literal (`o[k]`, DIA-007): the runtime's record-read facts and
    /// repairs, beside the pin's message, which names the key's type and
    /// the receiver's. A receiver of index signatures gets their key
    /// types; one of none gets its keys and the runtime's repairs (index
    /// it by one of them, or give it a type of arbitrary keys).
    pub(super) fn dynamic_key(&mut self, access: Node) -> Vec<Help> {
        let ast = self.ast;
        let object = access.expression(ast);
        self.checker.begin_query();
        let Some(receiver) = self.recorded_type(object) else {
            return Vec::new();
        };
        if let Some(text) = self.no_value(object, receiver) {
            return vec![Help::Note { text }];
        }
        let receiver = self.checker.get_non_nullable_type(receiver);
        if self.checker_only(receiver) {
            return Vec::new();
        }
        let apparent = self.checker.get_apparent_type(receiver);
        let infos = self.checker.get_index_infos_of_type(apparent).to_vec();
        if !self.work.charge_each(infos.len(), 512) {
            return Vec::new();
        }
        if !infos.is_empty() {
            let mut keys = Vec::with_capacity(infos.len());
            for info in infos {
                let key_type = self.checker.index_info(info).key_type;
                let Some(written) = self.written_type(key_type) else {
                    return Vec::new();
                };
                keys.push(crate::quoting::code(&written));
            }
            return vec![Help::Note {
                text: format!("its index signatures take keys of type {}", keys.join(", ")),
            }];
        }
        let members = self.members_of(
            receiver,
            &Access {
                receiver,
                object,
                access: Some(access),
                place: Some(access),
                is_super: object.kind(ast) == SyntaxKind::SuperKeyword,
                others: Vec::new(),
            },
        );
        let items = members
            .iter()
            .take(CANDIDATES)
            .map(|member| shown_name(&member.name))
            .collect();
        let mut helps: Vec<Help> = candidates(CandidateKind::Members, items, members.len())
            .into_iter()
            .collect();
        // A type of arbitrary keys that takes the key: `string` for a
        // string or number key (a number names a string key), else every
        // property key (a `symbol`), written out: the prelude has no
        // `PropertyKey`.
        let string_number = {
            let (string, number) = (self.checker.string_type, self.checker.number_type);
            self.checker.get_union_type(&[string, number])
        };
        let named = self.work.charge(512)
            && self
                .recorded_type(access.argument_expression(ast))
                .is_none_or(|key| self.checker.is_type_assignable_to(key, string_number));
        let key = if named {
            "string"
        } else {
            "string | number | symbol"
        };
        helps.push(Help::Note {
            text: format!("the key may name a key it does not have, and it has no index signature: index it by one of its keys, or give it a type of arbitrary keys (`Record<{key}, V>`, or a `Map<{key}, V>`)"),
        });
        helps
    }

    /// The rewrite of the instance `access` reads the static `missing`
    /// through: its receiver's expression replaced by the class's name.
    fn static_rewrite(
        &mut self,
        receiver: TypeId,
        access: &Access,
        missing: &str,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let symbol = self.checker.ty(receiver).symbol;
        let Some(at) = access.access else {
            return Ok(Vec::new());
        };
        if access.is_super || symbol.is_nil() {
            return Ok(Vec::new());
        }
        let data = self.checker.sym(symbol);
        if !data.flags.intersects(SymbolFlags::CLASS) || self.nameless_class(symbol) {
            return Ok(Vec::new());
        }
        let class = text_of(self.ast.names.text(&data.name));
        let label =
            format!("`{missing}` is a static member of `{class}`: read it through the class");
        // The rewrite names the class by its name only where that name is
        // the class's (no shadow, no alias, no class expression's own
        // name), and replaces a receiver that runs nothing.
        let ast = self.ast;
        let named = self
            .checker
            .resolve_name(at, &class, SymbolFlags::VALUE, None, false, false);
        let named =
            if !named.is_nil() && self.checker.sym(named).flags.intersects(SymbolFlags::ALIAS) {
                self.checker.resolve_alias(named)
            } else {
                named
            };
        if named != symbol {
            return Ok(vec![Help::Note {
                text: format!("{label}, by a name of it in scope here"),
            }]);
        }
        // A `private` or `protected` static outside where it may be read
        // (the query's walks charged first).
        let statics = self.checker.get_type_of_symbol(symbol);
        let work = self.access_work(at, statics, 1);
        if !self.work.charge(work) {
            return Ok(Vec::new());
        }
        if !self
            .checker
            .is_valid_property_access_with_type(at, false, missing, statics)
        {
            return Ok(vec![Help::Note {
                text: format!("{label}, where it is accessible"),
            }]);
        }
        if !self.runs_nothing(access.object) {
            return Ok(vec![Help::Note {
                text: format!("{label}: `{class}.{}`", shown_name(missing)),
            }]);
        }
        // The whole access with the class for its receiver (`Box.kind`),
        // when the rest of it is short; else the receiver alone.
        let root = crate::ast::get_source_file_of_node(ast, at);
        let rest = (!root.is_nil())
            .then(|| {
                let text = FileLike::Source(root).text(ast);
                let from = usize::try_from(access.object.end(ast)).ok()?;
                let to = usize::try_from(at.end(ast)).ok()?;
                text.get(from..to).map(text_of)
            })
            .flatten()
            .filter(|rest| rest.len() <= 60 && !rest.contains(['\n', '\r']));
        let (node, replacement) = match rest {
            Some(rest) => (at, format!("{class}{}", rest.trim_start())),
            None => (access.object, class),
        };
        let Some(span) = self.span_of(node)? else {
            return Ok(Vec::new());
        };
        Ok(vec![Help::Rewrite {
            span,
            replacement,
            label,
        }])
    }

    /// Whether `receiver`'s apparent type is one only the checker may
    /// name (`global_scope::CHECKER_ONLY`: `SymbolConstructor`, …).
    fn checker_only(&mut self, receiver: TypeId) -> bool {
        let apparent = self.checker.get_apparent_type(receiver);
        let symbol = self.checker.ty(apparent).symbol;
        if symbol.is_nil() {
            return false;
        }
        let name = text_of(self.ast.names.text(&self.checker.sym(symbol).name));
        CHECKER_ONLY.contains(&name.as_str())
    }

    /// The access the member name `node` is read in, and its receiver.
    fn access(&mut self, node: Node) -> Option<Access> {
        let ast = self.ast;
        let parent = node.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::PropertyAccessExpression if parent.name(ast) == node => {
                let object = parent.expression(ast);
                Some(Access {
                    receiver: self.recorded_type(object)?,
                    object,
                    access: Some(parent),
                    place: Some(parent),
                    is_super: object.kind(ast) == SyntaxKind::SuperKeyword,
                    others: Vec::new(),
                })
            }
            // By a literal key only: `o[k]` names no member.
            SyntaxKind::ElementAccessExpression
                if parent.argument_expression(ast) == node && is_literal_key(ast, node) =>
            {
                let object = parent.expression(ast);
                Some(Access {
                    receiver: self.recorded_type(object)?,
                    object,
                    access: Some(parent),
                    place: Some(parent),
                    is_super: object.kind(ast) == SyntaxKind::SuperKeyword,
                    others: Vec::new(),
                })
            }
            // The check reports a member of a qualified name only where it
            // reads the name as a value, a `typeof` query's
            // (`checkQualifiedName`), and asks its members' accessibility
            // at the name, as of a property access.
            SyntaxKind::QualifiedName if parent.right(ast) == node => {
                let object = parent.left(ast);
                let receiver = match self.recorded_type(object) {
                    Some(receiver) => receiver,
                    None => self.checker.get_type_at_location(object),
                };
                (!receiver.is_nil()).then_some(Access {
                    receiver,
                    object,
                    access: None,
                    place: Some(parent),
                    is_super: false,
                    others: Vec::new(),
                })
            }
            SyntaxKind::LiteralType => {
                let indexed = parent.parent(ast);
                if indexed.kind(ast) != SyntaxKind::IndexedAccessType
                    || indexed.index_type(ast) != parent
                {
                    return None;
                }
                let object = indexed.object_type(ast);
                let receiver = self.checker.get_type_from_type_node(object);
                (!receiver.is_nil()).then_some(Access {
                    receiver,
                    object,
                    access: None,
                    place: None,
                    is_super: false,
                    others: Vec::new(),
                })
            }
            SyntaxKind::BindingElement
                if parent.property_name(ast) == node
                    || (parent.property_name(ast).is_nil() && parent.name(ast) == node) =>
            {
                self.destructured(parent)
            }
            // A destructuring's computed literal key (`{ ["a"]: x }`);
            // `{ [k]: x }` names no member (its text is the key's).
            SyntaxKind::ComputedPropertyName
                if parent.expression(ast) == node
                    && is_literal_key(ast, node)
                    && parent.parent(ast).kind(ast) == SyntaxKind::BindingElement
                    && parent.parent(ast).property_name(ast) == parent =>
            {
                self.destructured(parent.parent(ast))
            }
            // A destructuring assignment's property (`({ zz: y } = v)`,
            // `({ zz } = v)`, `({ ["zz"]: y } = v)`; I-739).
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
                if parent.name(ast) == node =>
            {
                self.assigned(parent)
            }
            SyntaxKind::ComputedPropertyName
                if parent.expression(ast) == node
                    && is_literal_key(ast, node)
                    && parent.parent(ast).kind(ast) == SyntaxKind::PropertyAssignment
                    && parent.parent(ast).name(ast) == parent =>
            {
                self.assigned(parent.parent(ast))
            }
            _ => None,
        }
    }

    /// The access of the property `property` of an object literal that is
    /// a destructuring assignment's target (I-739): the type of the value
    /// it destructures, which the check recorded for the assignment's
    /// right operand, or, for a pattern nested in a property of an outer
    /// one (`({ a: { zz } } = v)`), the type of that property of the outer
    /// pattern's; its members' accessibility asked at the property.
    fn assigned(&mut self, property: Node) -> Option<Access> {
        let ast = self.ast;
        let pattern = property.parent(ast);
        if pattern.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return None;
        }
        let mut types = self.assigned_types(pattern, 0).into_iter();
        let receiver = types.next()?;
        Some(Access {
            receiver,
            others: types.collect(),
            object: pattern,
            access: None,
            place: Some(property),
            is_super: false,
        })
    }

    /// Why a `readonly` collection has no member `missing`, where it is one
    /// that changes the collection and the changeable type has it
    /// (DIA-005).
    fn of_readonly(&mut self, receiver: TypeId, missing: &str) -> Option<String> {
        let (changed, copy) = if self.checker.is_readonly_array_type(receiver)
            || (self.checker.is_tuple_type(receiver)
                && self.checker.is_array_or_tuple_type(receiver))
        {
            (
                ARRAY_CHANGES.contains(&missing),
                "`[...value]`, or `value.concat(item)` for one more item",
            )
        } else {
            let symbol = self.checker.ty(receiver).symbol;
            if symbol.is_nil() {
                return None;
            }
            let name = self.checker.sym(symbol).name;
            match self.ast.names.text(&name) {
                "ReadonlyMap" => (
                    COLLECTION_CHANGES.contains(&missing) && missing != "add",
                    "`new Map(value)`",
                ),
                "ReadonlySet" => (
                    COLLECTION_CHANGES.contains(&missing) && missing != "set",
                    "`new Set(value)`",
                ),
                _ => return None,
            }
        };
        changed.then(|| {
            format!(
                "`{missing}` changes the collection, and its type is `readonly`: change a copy ({copy}), or declare it without `readonly`"
            )
        })
    }

    /// The types of the value the object literal `pattern` destructures
    /// as an assignment's target (see [`Self::assigned`]), at most
    /// [`ASSIGNED_TYPES`]: the check reads a pattern under a default
    /// twice, from the outer property's type and from the default's, and
    /// reports a missing member of each (the outer's first here). Empty
    /// where it is no target, or nested past [`ASSIGNED_DEPTH`].
    fn assigned_types(&mut self, pattern: Node, depth: usize) -> Vec<TypeId> {
        let ast = self.ast;
        if depth > ASSIGNED_DEPTH {
            return Vec::new();
        }
        self.work.spend(1);
        // A parenthesized pattern is no target (TS2364), so the pattern's
        // parent is the assignment or the outer property.
        let parent = pattern.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::BinaryExpression
                if parent.left(ast) == pattern
                    && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
            {
                // The assigned value: the whole assignment's right operand,
                // or a default (`d`) where the pattern is an outer one's.
                let right = self.recorded_type(skip_parentheses(ast, parent.right(ast)));
                // `{ a: <pattern> = d }` of an outer pattern: the check
                // reads the pattern from `a`'s type, less `undefined` under
                // `strictNullChecks` (`checkDestructuringAssignment`), and,
                // checking the assignment `<pattern> = d` itself, from
                // `d`'s.
                let mut types = self.outer_types(parent, depth);
                if self.checker.strict_null_checks {
                    for ty in &mut types {
                        *ty = self
                            .checker
                            .get_type_with_facts(*ty, TypeFacts::NE_UNDEFINED);
                    }
                }
                if let Some(right) = right
                    && !types.contains(&right)
                    && types.len() < ASSIGNED_TYPES
                {
                    types.push(right);
                }
                types
            }
            _ => self.outer_types(pattern, depth),
        }
    }

    /// The types the target `target` (a pattern, or one with its default)
    /// reads from what is around it: of `{ a: <target> }`, those of the
    /// outer pattern's `a`; of `[<target>]`, those of the outer pattern's
    /// element; of `for (<target> of values)`, the iterated one (I-740).
    fn outer_types(&mut self, target: Node, depth: usize) -> Vec<TypeId> {
        let ast = self.ast;
        let parent = target.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == target => {
                self.outer_property_types(parent, depth)
            }
            SyntaxKind::ArrayLiteralExpression => self.outer_element_types(parent, target, depth),
            SyntaxKind::ForOfStatement if parent.initializer(ast) == target => self
                .recorded_type(skip_parentheses(ast, parent.expression(ast)))
                .and_then(|values| crate::array_rules::iterated_type(self.checker, values))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The types of the element `element` of the outer array pattern
    /// `outer`: a tuple's at its index, else the iterated type
    /// (`checkArrayLiteralDestructuringElementAssignment`).
    fn outer_element_types(&mut self, outer: Node, element: Node, depth: usize) -> Vec<TypeId> {
        let ast = self.ast;
        let elements = outer.elements(ast);
        self.work.spend(count(elements.len()));
        let Some(index) = elements.iter().position(|own| own == element) else {
            return Vec::new();
        };
        let name = ast.names.find(&index.to_string());
        let mut types = Vec::new();
        for outer_type in self.assigned_types(outer, depth.saturating_add(1)) {
            self.work.spend(1);
            let outer_type = self.checker.get_non_nullable_type(outer_type);
            let at_index = name
                .filter(|_| self.checker.is_tuple_type(outer_type))
                .map(|name| self.checker.get_type_of_property_of_type(outer_type, &name));
            let ty = match at_index {
                Some(ty) if !ty.is_nil() => Some(ty),
                _ => crate::array_rules::iterated_type(self.checker, outer_type),
            };
            if let Some(ty) = ty
                && !types.contains(&ty)
            {
                types.push(ty);
            }
        }
        types
    }

    /// The types of the property `property` (`a: …`, `["a"]: …`) of an
    /// outer pattern that is an assignment's target, one per type of the
    /// outer's ([`Self::assigned_types`]); empty where the outer literal is
    /// no target or its key no literal.
    fn outer_property_types(&mut self, property: Node, depth: usize) -> Vec<TypeId> {
        let ast = self.ast;
        let outer = property.parent(ast);
        if outer.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return Vec::new();
        }
        let Some(key) = try_get_property_name_text(ast, property.name(ast)) else {
            return Vec::new();
        };
        // A key no program names is no interned name: no such property.
        let Some(name) = ast.names.find(&text_of(&key)) else {
            return Vec::new();
        };
        let mut types = Vec::new();
        for outer_type in self.assigned_types(outer, depth.saturating_add(1)) {
            self.work.spend(1);
            let outer_type = self.checker.get_non_nullable_type(outer_type);
            let apparent = self.checker.get_apparent_type(outer_type);
            let ty = self.checker.get_type_of_property_of_type(apparent, &name);
            if !ty.is_nil() && !types.contains(&ty) {
                types.push(ty);
            }
        }
        types
    }

    /// The type of `access` whose member `diagnostic` reports missing:
    /// of several the check read at the node, the one its message names
    /// (`type '{1}'`), else the first.
    fn reported_receiver(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        access: &Access,
    ) -> TypeId {
        if access.others.is_empty() {
            return access.receiver;
        }
        let Some(named) = diagnostic.message_args.get(1) else {
            return access.receiver;
        };
        for &ty in std::iter::once(&access.receiver).chain(&access.others) {
            let shown = self.checker.type_to_string(ty);
            self.work.spend(count(shown.len()));
            if shown == *named {
                return ty;
            }
        }
        access.receiver
    }

    /// The access of the binding element `element` of an object
    /// destructuring: its pattern's type, whose members' accessibility the
    /// check asks at the element.
    fn destructured(&mut self, element: Node) -> Option<Access> {
        let pattern = element.parent(self.ast);
        if pattern.kind(self.ast) != SyntaxKind::ObjectBindingPattern {
            return None;
        }
        let receiver = self.checker.get_type_at_location(pattern);
        (!receiver.is_nil()).then_some(Access {
            receiver,
            object: pattern,
            access: None,
            place: Some(element),
            is_super: false,
            others: Vec::new(),
        })
    }

    /// Whether `receiver` is a module's namespace object (`typeof
    /// import("submilli:fs")`).
    fn is_module_namespace(&self, receiver: TypeId) -> bool {
        let symbol = self.checker.ty(receiver).symbol;
        !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::VALUE_MODULE)
    }

    /// Whether `receiver` is `submilli:fs`'s namespace object: its
    /// symbol is the module `declare module "submilli:fs"` declares.
    fn is_fs_namespace(&mut self, receiver: TypeId) -> bool {
        if !self.is_module_namespace(receiver) {
            return false;
        }
        let ast = self.ast;
        let symbol = self.checker.ty(receiver).symbol;
        let declarations = &self.checker.sym(symbol).declarations;
        self.work.spend(count(declarations.len()));
        declarations.iter().any(|declaration| {
            declaration.kind(ast) == SyntaxKind::ModuleDeclaration && {
                let name = declaration.name(ast);
                name.kind(ast) == SyntaxKind::StringLiteral
                    && name.text(ast) == super::exports::FS_PACKAGE
            }
        })
    }

    /// The type the check recorded for the expression `node`.
    pub(super) fn recorded_type(&self, node: Node) -> Option<TypeId> {
        self.checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())
    }

    /// The members of `receiver` a program may name at `access`: the
    /// properties of its apparent type (of a union, those of every
    /// member), but the checker's internal names (a private name is
    /// one), the renderer's reserved ones and those the access may not
    /// reach (a `private` member outside
    /// its class). Read once per type and access kind.
    fn members_of(&mut self, receiver: TypeId, access: &Access) -> Rc<[Member]> {
        // The accessible ones depend on the place: only a type's are kept.
        if access.place.is_none()
            && let Some(members) = self.members.get(&receiver)
        {
            return Rc::clone(members);
        }
        let ast = self.ast;
        let apparent = self.checker.get_apparent_type(receiver);
        if !self.properties_affordable(apparent) {
            return Rc::from(Vec::new());
        }
        let properties = self.checker.get_properties_of_type(apparent).to_vec();
        if !self.work.charge_each(properties.len(), 64) {
            return Rc::from(Vec::new());
        }
        // Whether a member outside the public may be reached walks the
        // access's ancestors and its enclosing classes' bases: counted
        // once.
        let mut reach: Option<u64> = None;
        let mut members = Vec::new();
        for symbol in properties {
            let data = self.checker.sym(symbol);
            if data.name.is_internal() {
                continue;
            }
            let flags = data.flags;
            let name = text_of(ast.names.text(&data.name));
            // A class's `prototype` is no member a program reaches for (a
            // union of classes has one of its own, declared nowhere); a
            // name past the compared length is no near miss and no list's.
            self.work.spend(count(name.len()));
            if name.len() > COMPARED_BYTES
                || name.starts_with(RESERVED_PREFIX)
                || flags.intersects(SymbolFlags::PROTOTYPE)
                || (name == "prototype" && data.declarations.is_empty())
            {
                continue;
            }
            if let Some(at) = access.place {
                let modifiers = self
                    .checker
                    .get_declaration_modifier_flags_from_symbol(symbol);
                if access.is_super
                    || modifiers.intersects(
                        ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER | ModifierFlags::ABSTRACT,
                    )
                {
                    let work = match reach {
                        Some(work) => work,
                        None => {
                            let leaves = self.leaves(receiver);
                            let work = self.access_work(at, receiver, leaves);
                            reach = Some(work);
                            work
                        }
                    };
                    // Through `super`, each declaration is read too.
                    let declarations = if access.is_super {
                        count(self.checker.sym(symbol).declarations.len())
                    } else {
                        0
                    };
                    if !self.work.charge(work.saturating_add(declarations)) {
                        return Rc::from(Vec::new());
                    }
                }
                if !self.checker.is_valid_property_access_with_type(
                    at,
                    access.is_super,
                    &name,
                    receiver,
                ) {
                    continue;
                }
            }
            let method = self.is_method(symbol);
            members.push(Member {
                name,
                method,
                symbol,
            });
        }
        let members: Rc<[Member]> = Rc::from(members);
        if access.place.is_none() {
            self.members.insert(receiver, Rc::clone(&members));
        }
        members
    }

    /// The work of asking whether a member of `receiver` outside the
    /// public may be read at `at` (`checkPropertyAccessibilityAtLocation`):
    /// its ancestors; for each class around it, and for the class of a
    /// `this` parameter (the question's route when no class around it
    /// derives from the member's), the steps of the checker's walk of its
    /// bases, once per constituent of a combined member (`leaves`,
    /// `isClassDerivedFromDeclaringClasses`); and the walk of the
    /// receiver's bases, as the checker takes it (`hasBaseType`), for
    /// each such class. What the checker makes for the `this` parameter's
    /// class is spent.
    fn access_work(&mut self, at: Node, receiver: TypeId, leaves: u64) -> u64 {
        let ast = self.ast;
        let mut work: u64 = 0;
        let mut classes: u64 = 0;
        let mut node = at.parent(ast);
        while !node.is_nil() {
            work = work.saturating_add(1);
            if matches!(
                node.kind(ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            ) {
                let symbol = self.checker.get_symbol_of_declaration_exported(node);
                if !symbol.is_nil() {
                    let declared = self.checker.get_declared_type_of_symbol(symbol);
                    let walk = self.base_walk(declared);
                    work = work.saturating_add(walk.saturating_mul(leaves));
                    classes = classes.saturating_add(1);
                }
            }
            node = node.parent(ast);
        }
        let before = self.made();
        let this_class = self.checker.get_enclosing_class_from_this_parameter(at);
        self.spend_made(0, before);
        if !this_class.is_nil() {
            let walk = self.base_walk(this_class);
            work = work.saturating_add(walk.saturating_mul(leaves));
            classes = classes.saturating_add(1);
        }
        work.saturating_add(self.base_walk(receiver).saturating_mul(classes.max(1)))
    }

    /// The constituents of a member of `receiver` the accessibility
    /// question reads (`forEachProperty`): one, or each part of its
    /// reduced apparent union or intersection, an inner one's each.
    fn leaves(&mut self, receiver: TypeId) -> u64 {
        let reduced = self.checker.get_reduced_apparent_type(receiver);
        let Some(parts) = self.combined_parts(reduced) else {
            return 1;
        };
        parts.iter().fold(0, |leaves: u64, &part| {
            let inner = self
                .combined_parts(part)
                .map_or(1, |inner| count(inner.len()));
            leaves.saturating_add(inner)
        })
    }

    /// The parts of a union or an intersection `ty`.
    fn combined_parts(&self, ty: TypeId) -> Option<Vec<TypeId>> {
        let data = self.checker.ty(ty);
        data.data
            .as_union_or_intersection_type()
            .map(|_| data.types().to_vec())
    }

    /// The steps of the checker's walk of `ty`'s bases (`hasBaseType`,
    /// which takes each path of them, with no memo): one, and those of
    /// each base. A type parameter is walked as the question reads it:
    /// a `this` type by its constraint, another by its base constraint.
    /// Counted once per type, with no recursion; a type met again on its
    /// own path (no circular bases resolve) counts one.
    fn base_walk(&mut self, ty: TypeId) -> u64 {
        let ty = match &self.checker.ty(ty).data {
            TypeData::TypeParameter(parameter) if parameter.is_this_type => {
                self.checker.get_constraint_of_type_parameter(ty)
            }
            TypeData::TypeParameter(_) => self.checker.get_base_constraint_of_type(ty),
            _ => ty,
        };
        if ty.is_nil() {
            return 1;
        }
        let start = self.checker.get_target_type(ty);
        if let Some(&steps) = self.base_walks.get(&start) {
            return steps;
        }
        let mut open: rustc_hash::FxHashSet<TypeId> = rustc_hash::FxHashSet::default();
        let mut pending = vec![(start, false)];
        while let Some((at, expanded)) = pending.pop() {
            if self.base_walks.contains_key(&at) {
                continue;
            }
            let bases = self.bases_of(at);
            if expanded {
                let steps = bases.iter().fold(1_u64, |steps, base| {
                    steps.saturating_add(self.base_walks.get(base).copied().unwrap_or(1))
                });
                self.base_walks.insert(at, steps);
            } else if open.insert(at) {
                pending.push((at, true));
                pending.extend(
                    bases
                        .into_iter()
                        .filter(|base| !open.contains(base))
                        .map(|base| (base, false)),
                );
            }
        }
        self.base_walks.get(&start).copied().unwrap_or(1)
    }

    /// What the checker's walk goes on to from `ty` (`hasBaseType`): the
    /// targets of the bases of a class or an interface, or of the parts
    /// of an intersection; nothing from another type.
    fn bases_of(&mut self, ty: TypeId) -> Vec<TypeId> {
        let data = self.checker.ty(ty);
        let bases = if data.flags.intersects(TypeFlags::INTERSECTION) {
            data.types().to_vec()
        } else if data
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE)
        {
            self.checker.get_base_types(ty)
        } else {
            return Vec::new();
        };
        bases
            .into_iter()
            .map(|base| self.checker.get_target_type(base))
            .collect()
    }

    /// Whether the budget holds the resolution of `ty`'s properties,
    /// charged: of a union or an intersection the check has not resolved
    /// (a destructuring's or a type's receiver, whose one member the
    /// check looked up, resolving each part's own), each of the parts'
    /// names combined across the parts. The apparent type is a union of
    /// intersections at most (it distributes an intersection over a
    /// union and flattens both, its type parameters' constraints
    /// substituted): a union's intersection is combined, and charged,
    /// first.
    fn properties_affordable(&mut self, ty: TypeId) -> bool {
        let reduced = self.checker.get_reduced_apparent_type(ty);
        let Some(parts) = self.unresolved_parts(reduced) else {
            return true;
        };
        let mut names: u64 = 0;
        for &part in &parts {
            if let Some(inner) = self.unresolved_parts(part) {
                let inner_names = self.names_of(&inner);
                if !self
                    .work
                    .charge(inner_names.saturating_mul(count(inner.len())))
                {
                    return false;
                }
            }
            names = names.saturating_add(self.names_of(&[part]));
        }
        self.work.charge(names.saturating_mul(count(parts.len())))
    }

    /// The parts of `ty` when it is a union or an intersection whose
    /// properties the check has not resolved.
    fn unresolved_parts(&self, ty: TypeId) -> Option<Vec<TypeId>> {
        let data = self.checker.ty(ty);
        let combined = data.data.as_union_or_intersection_type()?;
        combined
            .resolved_properties
            .is_nil()
            .then(|| data.types().to_vec())
    }

    /// The number of properties of `parts`, together.
    fn names_of(&mut self, parts: &[TypeId]) -> u64 {
        parts.iter().fold(0, |names: u64, &part| {
            names.saturating_add(count(self.checker.get_properties_of_type_count(part)))
        })
    }

    /// The near miss of `missing` among `members` when the pin has none:
    /// an equivalent the receiver has, else the runtime's.
    fn near_miss(&mut self, missing: &str, members: &[Member]) -> Option<String> {
        let has = |name: &str| members.iter().any(|member| member.name == name);
        let equivalent = EQUIVALENTS
            .iter()
            .find(|(asked, _)| *asked == missing)
            .and_then(|(_, names)| names.iter().find(|name| has(name)));
        if let Some(name) = equivalent {
            return Some((*name).to_string());
        }
        super::rank::closest_match(
            missing,
            members
                .iter()
                .map(|member| member.name.as_str())
                .filter(|name| *name != missing),
            &mut self.work,
        )
        .map(str::to_string)
    }

    /// Whether an instance that one of the construct signatures
    /// `constructs` (already charged) returns has `missing`.
    fn instance_member(
        &mut self,
        constructs: &[crate::prelude::SignatureId],
        missing: &str,
    ) -> bool {
        // A name no declaration has is no member of any instance.
        let Some(name) = self.ast.names.find(missing) else {
            return false;
        };
        // Each instance's declaration, as the lift reads it (D-831): the
        // generic class's or interface's own, whose members are resolved
        // once, not each instantiation's; of the first signatures only (a
        // class's are its overloads, of one instance).
        let mut seen = rustc_hash::FxHashSet::default();
        for &signature in constructs.iter().take(CONSTRUCTS) {
            // The instance's resolution (a conditional return type
            // evaluated, which the check of a member read never asks) and
            // its lookup resolve what the check need not have: what the
            // checker makes for them is spent, the walk stopping once the
            // budget is.
            let before = self.made();
            let mut instance = self.checker.get_return_type_of_signature(signature);
            if self
                .checker
                .ty(instance)
                .object_flags
                .intersects(ObjectFlags::REFERENCE)
            {
                instance = self.checker.get_target_type(instance);
            }
            if !seen.insert(instance) {
                self.spend_made(0, before);
                if self.work.spent() {
                    return false;
                }
                continue;
            }
            // A union's or an intersection's lookup reads each part, and
            // keeps nothing of a name none has: charged.
            let data = self.checker.ty(instance);
            if data.flags.intersects(TypeFlags::UNION_OR_INTERSECTION)
                && !self.work.charge_each(data.types().len(), 64)
            {
                return false;
            }
            let found = !self.checker.get_property_of_type(instance, &name).is_nil();
            self.spend_made(0, before);
            if self.work.spent() {
                return false;
            }
            if found {
                return true;
            }
        }
        false
    }

    /// Whether the receiver `node` runs nothing when read, and names what
    /// it reads: an identifier, `this`, or a property access of one
    /// (`ns.Box`) that reads no accessor (whose getter would run).
    fn runs_nothing(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut node = node;
        loop {
            match node.kind(ast) {
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword => return true,
                SyntaxKind::PropertyAccessExpression
                    if node.name(ast).kind(ast) == SyntaxKind::Identifier
                        && node.question_dot_token(ast).is_nil() =>
                {
                    // The member the check recorded the link reading (none
                    // through an index signature, which has no getter);
                    // not asked again, which would check the chain again.
                    let read = self
                        .checker
                        .typed_facts()
                        .expression(node)
                        .and_then(|facts| facts.symbol);
                    if let Some(read) = read
                        && self
                            .checker
                            .sym(read)
                            .flags
                            .intersects(SymbolFlags::ACCESSOR)
                    {
                        return false;
                    }
                    node = node.expression(ast);
                }
                _ => return false,
            }
        }
    }

    /// Whether `receiver` is a class the caller declares (one a
    /// `static` may be added to).
    fn own_class(&mut self, receiver: TypeId) -> bool {
        let symbol = self.checker.ty(receiver).symbol;
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
        {
            return false;
        }
        let ast = self.ast;
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .any(|&declaration| {
                let root = crate::ast::get_source_file_of_node(ast, declaration);
                !root.is_nil() && self.files.is_source(root)
            })
    }

    /// Whether the member `symbol` is a method: a method's or a
    /// namespace's function (`Math.max`), or a member every declaration
    /// of which is a method's or a property's of a function type written
    /// (`readonly parse: (text: string) => unknown`; a union's member
    /// reads its members' declarations). Read from the declarations, not
    /// the member's type, which an instance would instantiate.
    fn is_method(&mut self, symbol: SymbolId) -> bool {
        let data = self.checker.sym(symbol);
        if data
            .flags
            .intersects(SymbolFlags::METHOD | SymbolFlags::FUNCTION)
        {
            return true;
        }
        if !data.flags.intersects(SymbolFlags::PROPERTY) || data.declarations.is_empty() {
            return false;
        }
        let ast = self.ast;
        // Its declarations, read per diagnostic, spent.
        self.work.spend(count(data.declarations.len()));
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .all(|&declaration| match declaration.kind(ast) {
                SyntaxKind::MethodDeclaration
                | SyntaxKind::MethodSignature
                | SyntaxKind::FunctionDeclaration => true,
                SyntaxKind::PropertySignature | SyntaxKind::PropertyDeclaration => {
                    // (An unannotated property has no type node.)
                    let written = declaration.type_(ast);
                    !written.is_nil() && written.kind(ast) == SyntaxKind::FunctionType
                }
                _ => false,
            })
    }

    /// Of a union receiver some of whose members have `missing`, the
    /// first member that lacks it, and whether every member is an object
    /// type (which `"x" in value` narrows).
    fn union_lacking(&mut self, receiver: TypeId, missing: &str) -> Option<(TypeId, bool)> {
        if !self.checker.ty(receiver).flags.intersects(TypeFlags::UNION) {
            return None;
        }
        let name = self.ast.names.find(missing)?;
        let parts = self.checker.ty(receiver).types().to_vec();
        // Its parts, read per diagnostic, spent.
        self.work.spend(count(parts.len()).saturating_mul(64));
        let mut lacking = None;
        let mut having = false;
        let mut objects = true;
        for part in parts {
            objects &= self.checker.ty(part).flags.intersects(TypeFlags::OBJECT);
            let apparent = self.checker.get_apparent_type(part);
            if self.checker.get_property_of_type(apparent, &name).is_nil() {
                lacking = lacking.or(Some(part));
            } else {
                having = true;
            }
        }
        lacking.filter(|_| having).map(|lacking| (lacking, objects))
    }
}

/// Whether the key `node` names its member by its text: a string, a
/// template without substitutions or a number literal.
pub(super) fn is_literal_key(ast: &crate::ast::Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    )
}
