//! A pattern's object rests (INT-057, D-373; INT-061, D-389, D-393), in
//! binding and assignment patterns alike (`patterns`,
//! `assignment_patterns`).
//!
//! JavaScript's rest is a new object of the value's own enumerable
//! properties less the names the pattern's other elements read
//! (CopyDataProperties with the excluded names), whatever its type says.
//! It is built as upstream's `object_rest` builds one: an object literal
//! that copies the value by name (`Spread { by_name: true }`), leaving out
//! the names (`spread_omitted_fields`, whatever their values) and keeping
//! every other run-time field, of TypeScript's rest type (`getRestType`):
//!
//! - of an object type, its fields and its index signatures (a record's
//!   rest is the record less the names);
//! - of a union or of a type parameter's value (`Omit<T, "a">`), the
//!   literal of the type `{}` viewed as TypeScript's type (a `Cast` with no
//!   check), as an object literal of a spread of such a value is
//!   (`literals`, INT-032): its fields are found at run time;
//! - beside a computed key of literal types, the name the key has at run
//!   time left out: a `Ternary` on the key's value over its literals, one
//!   rest each ([`Lowerer::literal_chain`]), at most [`MAX_KEYED_RESTS`];
//! - beside a computed key of no literal type, or keys of literals past
//!   that, a copy entry by entry, viewed as TypeScript's rest type (a
//!   `Narrowed`): `const #rest = {}` of a dictionary of `unknown` values,
//!   then `for (const #e of Object.entries(#p)) { if (#e[0] === "a")
//!   continue; …; #rest[#e[0]] = #e[1]; }`, each key's name at run time
//!   skipped (D-393, D-395).

use std::collections::{BTreeMap, BTreeSet};

use submilli_front_end::typed_ast::{
    GlobalKind, TypedExprKind, TypedObjectFieldOrigin, TypedObjectFieldSource, TypedObjectMember,
    TypedStmtKind,
};
use submilli_front_end::types::TupleType;
use submilli_front_end::{
    BinOp, BindingKind, ExprId, ForOfKind, Ident, ObjectField, StmtId, Type, ValueKind,
};

use super::calls::Method;
use super::kept_memory::bytes_of_layout;
use super::patterns::{
    Declared, Held, PATTERN_TEMPORARY, PatternElement, Read, pattern_elements, slot_read,
};
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SyntaxKind, TypeData, TypeFlags, TypeId};

/// The most rests an object rest beside computed keys of literal types
/// builds (one for each choice of a literal of each key, D-389): the
/// chains multiply the keys' literals.
const MAX_KEYED_RESTS: usize = 64;

/// A literal of a key's union type: its value, its type and the name of
/// the property it names.
#[derive(Clone)]
pub(super) struct KeyLiteral {
    value: TypedExprKind,
    ty: Type,
    pub(super) name: String,
}

/// What an object rest leaves out: the names its pattern's other elements
/// read, the computed keys of literal types (each held, with its
/// literals), and the computed keys of no literal type (each held, with
/// its type).
struct RestOmitted {
    names: BTreeSet<String>,
    keyed: Vec<(Held, Vec<KeyLiteral>)>,
    dynamic: Vec<(Held, TypeId)>,
}

/// The literal an object rest is built as: its type and its fields (each
/// copied by name), and, of a union's or a type parameter's rest, the
/// type the literal (of the type `{}`) is viewed as.
struct RestLayout {
    ty: Type,
    fields: BTreeMap<String, ObjectField>,
    viewed_as: Option<Type>,
}

impl RestLayout {
    /// The type of the rest's read: its literal's, or the view's.
    fn read_type(&self) -> &Type {
        self.viewed_as.as_ref().unwrap_or(&self.ty)
    }
}

impl<'l> Lowerer<'l, '_> {
    /// The rest element `element` of an object pattern of `held` (see the
    /// module documentation), beside the computed keys held so far
    /// (`keys`), bound.
    pub(super) fn bind_object_rest(
        &mut self,
        pattern_element: &PatternElement,
        held: &Held,
        keys: &[(Node, Held)],
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let element = pattern_element.node;
        let checked = self.rest_type(pattern_element, held, 0)?;
        let ty = self.lower_type_at(checked, element)?;
        let generic = self.checker.is_generic_object_type(checked);
        let layout = match ty.peel() {
            Type::Object { fields, .. } if !generic => RestLayout {
                ty: ty.clone(),
                fields: fields.clone(),
                viewed_as: None,
            },
            Type::Union(_) | Type::Object { .. } => empty_viewed_as(ty.clone()),
            _ if generic => empty_viewed_as(ty.clone()),
            _ => {
                let text = self.type_text(checked);
                return Err(self.refuse(element, &format!("an object rest of the type `{text}`")));
            }
        };
        let omitted = self.rest_omitted(pattern_element, keys)?;
        // Beside a key of no literal type, or keys of literals past
        // `MAX_KEYED_RESTS` rests, the rest is copied entry by entry and
        // viewed as its type (D-395).
        let read = if omitted.dynamic.is_empty() && keyed_rests(&omitted) <= MAX_KEYED_RESTS {
            self.rest_read(element, held, &layout, omitted.names, &omitted.keyed)?
        } else {
            self.copied_rest(element, held, checked, &omitted, into)?
        };
        let read = self.read_as(element, read, checked, into)?;
        self.bind_read(pattern_element, read, held.checked, into)
    }

    /// The read of the object rest at `at` of `held` of the layout
    /// `layout`, which leaves out the names `omitted` and, of each computed
    /// key of `keyed`, the name it has at run time (one of its literals),
    /// its parts below the current level: one literal, or a `Ternary` on
    /// the first key's value, `#k === "a" ? <rest less "a"> : …`, its last
    /// literal the chain's end. A recursion of one call a key, each a
    /// level of the tree (bounded by [`MAX_KEYED_RESTS`]).
    fn rest_read(
        &mut self,
        at: Node,
        held: &Held,
        layout: &RestLayout,
        omitted: BTreeSet<String>,
        keyed: &[(Held, Vec<KeyLiteral>)],
    ) -> Step<Read> {
        let Some(((key, literals), later)) = keyed.split_first() else {
            return self.rest_literal(at, held, layout, omitted);
        };
        let Some((last, tested)) = literals.split_last() else {
            return Err(self.refuse_kind(at));
        };
        let ty = layout.read_type().clone();
        let kind = self.literal_chain(at, key, tested, &ty, &mut |lowerer, name| {
            let mut names = omitted.clone();
            names.insert(name.unwrap_or(&last.name).to_string());
            lowerer.rest_read(at, held, layout, names, later)
        })?;
        Ok(Read {
            kind,
            ty,
            checked: held.checked,
        })
    }

    /// `#k === l1 ? b1 : #k === l2 ? b2 : … b`, unpushed, of the type
    /// `ty`, its parts below the current level: of the held key `key`,
    /// each branch `branch` of a literal of `tested` (`Some` of its name),
    /// the chain's end `branch` of `None`, with no test (the key's value
    /// is none of `tested`'s there); each branch a read whose parts are
    /// two levels below the level it is built at. Built from the end: the
    /// end as deep as the last test's other branch, then each literal's
    /// `Ternary` a level above the one after it, the first's the chain.
    pub(super) fn literal_chain(
        &mut self,
        at: Node,
        key: &Held,
        tested: &[KeyLiteral],
        ty: &Type,
        branch: &mut dyn FnMut(&mut Self, Option<&str>) -> Step<Read>,
    ) -> Step<TypedExprKind> {
        let span = self.span(at)?;
        let mut pushed = |lowerer: &mut Self, name: Option<&str>| -> Step<ExprId> {
            let read = branch(lowerer, name)?;
            lowerer.below(at, 1, |lowerer| lowerer.push_expr(read.kind, span, read.ty))
        };
        // The chain's end, the last test's `else_`: as deep as that test's
        // `then_`, a level below the test's `Ternary`.
        let depth = u32::try_from(tested.len()).map_err(|_| self.refuse_kind(at))?;
        if depth == 0 {
            return Ok(branch(self, None)?.kind);
        }
        let end = self.below(at, depth, |lowerer| pushed(lowerer, None));
        let mut chain = Ternaries {
            otherwise: end?,
            kind: None,
        };
        for (level, literal) in (1..depth.saturating_add(1)).zip(tested).rev() {
            let kind = self.below(at, level, |lowerer| {
                let then_ = pushed(lowerer, Some(&literal.name))?;
                let cond = lowerer.below(at, 1, |lowerer| {
                    let (value, written) = lowerer.below(at, 1, |lowerer| {
                        let value = lowerer.read_pattern_value(at, key)?;
                        let written =
                            lowerer.push_expr(literal.value.clone(), span, literal.ty.clone())?;
                        Ok((value, written))
                    })?;
                    lowerer.push_expr(
                        TypedExprKind::Binary {
                            op: BinOp::Eq,
                            lhs: value,
                            rhs: written,
                        },
                        span,
                        Type::Boolean,
                    )
                })?;
                Ok(TypedExprKind::Ternary {
                    cond,
                    then_,
                    else_: chain.otherwise,
                })
            })?;
            // (The first test's is the chain, a level above the others.)
            if level > 1 {
                chain.otherwise = self.below(at, level, |lowerer| {
                    lowerer.push_expr(kind, span, ty.clone())
                })?;
            } else {
                chain.kind = Some(kind);
            }
        }
        chain.kind.ok_or_else(|| self.refuse_kind(at))
    }

    /// The object literal of the rest at `at` of `held` of the layout
    /// `layout`, which leaves out the names `omitted` whatever their
    /// values (`spread_omitted_fields`), its parts below the current
    /// level.
    fn rest_literal(
        &mut self,
        at: Node,
        held: &Held,
        layout: &RestLayout,
        omitted: BTreeSet<String>,
    ) -> Step<Read> {
        let span = self.span(at)?;
        // The fields are found by name in the value (upstream's
        // `object_rest`), of the rest's type.
        // (Collected at once, so the nodes of the map, and of each copy of it
        // below, are full: one grown a field at a time takes twice the room.)
        let source_ty = Type::Object {
            fields: layout.fields.clone().into_iter().collect(),
            index: None,
            more_indexes: Vec::new(),
        };
        // (Each field holds the whole type it is read of.)
        self.charge_bytes(bytes_of_layout(&source_ty).saturating_mul(layout.fields.len()));
        self.check_budget()?;
        // (A view's literal is a level below it.)
        let levels = if layout.viewed_as.is_some() { 3 } else { 2 };
        let source = self.below(at, levels, |lowerer| lowerer.read_pattern_value(at, held))?;
        self.keep_object_rest_source(source, omitted);
        let origins: Vec<TypedObjectFieldOrigin> = layout
            .fields
            .iter()
            .map(
                |(name, field): (&String, &ObjectField)| TypedObjectFieldOrigin {
                    name: Ident {
                        name: name.clone(),
                        span,
                    },
                    source: TypedObjectFieldSource::Spread {
                        source_index: 0,
                        field_name: name.clone(),
                        source_ty: source_ty.clone(),
                        fallback: None,
                    },
                    optional: field.optional,
                    ty: field.ty.clone(),
                },
            )
            .collect();
        let literal = TypedExprKind::ObjectLiteral {
            members: vec![TypedObjectMember::Spread {
                source,
                by_name: true,
            }],
            fields: origins,
        };
        let Some(viewed) = &layout.viewed_as else {
            return Ok(Read {
                kind: literal,
                ty: layout.ty.clone(),
                checked: held.checked,
            });
        };
        let value = self.below(at, 2, |lowerer| {
            lowerer.push_expr(literal, span, layout.ty.clone())
        })?;
        // A generic rest the tree types as an object type (a narrowed
        // `this`'s whose class's member is typed by its `this`, I-476),
        // built as a generic literal is (`literals`'
        // `lower_generic_object`).
        if matches!(viewed, Type::Object { .. }) {
            self.externals.generic_objects.insert(value);
        }
        Ok(Read {
            kind: TypedExprKind::Cast {
                value,
                target_ty: viewed.clone(),
                check: None,
            },
            ty: viewed.clone(),
            checked: held.checked,
        })
    }

    /// The rest at `at` of `held` (of TypeScript's type `checked`) that
    /// leaves out a name the tree does not fix (a key of no literal type,
    /// or one of many keys of literals): `const #rest = {}`, a dictionary
    /// of `unknown` values, then a loop over `Object.entries(#p)` that
    /// copies each entry whose name is none `omitted` leaves out (the
    /// names, and each key's name at run time, a number by `ToString`),
    /// statements in `into`; the read is of `#rest`, which the binding
    /// views as the rest's type (`read_as`). The entries' order is
    /// JavaScript's own-key order (the back end's sorted order is row
    /// `sorted-keys`, SUB-2168).
    fn copied_rest(
        &mut self,
        at: Node,
        held: &Held,
        checked: TypeId,
        omitted: &RestOmitted,
        into: &mut Declared<'_>,
    ) -> Step<Read> {
        let span = self.span(at)?;
        let empty = self.below(at, 1, |lowerer| {
            lowerer.push_expr(
                TypedExprKind::ObjectLiteral {
                    members: Vec::new(),
                    fields: Vec::new(),
                },
                span,
                empty_object(),
            )
        })?;
        let copy = self.hold(at, empty, dictionary_of_unknown(), checked, into)?;
        let entry_ty = Type::Tuple(TupleType {
            variadic: None,
            elements: vec![Type::String, Type::Unknown],
            optional: 0,
        });
        let iter = self.below(at, 1, |lowerer| lowerer.entries_call(at, held))?;
        self.enter_scope();
        let built = self.copy_loop_body(at, &copy, omitted, &entry_ty);
        self.leave_scope();
        let (name, body) = built?;
        let statement = self.push_stmt(
            TypedStmtKind::ForOf {
                binding_kind: BindingKind::Const,
                name,
                element_ty: entry_ty,
                iter,
                body,
                kind: ForOfKind::Array,
            },
            span,
        )?;
        into.push_statement(statement);
        Ok(Read {
            kind: slot_read(&copy, span),
            ty: copy.slot.clone(),
            checked,
        })
    }

    /// The loop's binding and its body, a level below the current one (its
    /// statements a level below the body), in the loop's scope: `{ if
    /// (#e[0] === n) continue; …; #rest[#e[0]] = #e[1]; }`.
    fn copy_loop_body(
        &mut self,
        at: Node,
        copy: &Held,
        omitted: &RestOmitted,
        entry_ty: &Type,
    ) -> Step<(Ident, StmtId)> {
        let span = self.span(at)?;
        let name = self.temporary(PATTERN_TEMPORARY, span);
        let entry = Held {
            name: name.clone(),
            slot: entry_ty.clone(),
            ty: entry_ty.clone(),
            checked: self.checker.unknown_type,
            global: None,
            scope: self.current_scope(),
        };
        let body = self.below(at, 1, |lowerer| {
            let statements = lowerer.below(at, 1, |lowerer| {
                lowerer.copy_statements(at, copy, omitted, &entry)
            })?;
            lowerer.push_stmt(TypedStmtKind::Block(statements), span)
        })?;
        Ok((name, body))
    }

    /// The statements of the copy's loop at the current level (see
    /// [`Self::copy_loop_body`]).
    fn copy_statements(
        &mut self,
        at: Node,
        copy: &Held,
        omitted: &RestOmitted,
        entry: &Held,
    ) -> Step<Vec<StmtId>> {
        let span = self.span(at)?;
        let mut statements = Vec::new();
        // `if (#e[0] === n) continue;` for each name left out.
        for name in &omitted.names {
            statements.push(self.skip_entry(at, entry, &mut |lowerer| {
                lowerer.push_expr(TypedExprKind::String(name.clone()), span, Type::String)
            })?);
        }
        let keys: Vec<&Held> = omitted
            .keyed
            .iter()
            .map(|(key, _)| key)
            .chain(omitted.dynamic.iter().map(|(key, _)| key))
            .collect();
        for key in keys {
            statements
                .push(self.skip_entry(at, entry, &mut |lowerer| lowerer.held_key_name(at, key))?);
        }
        // `#rest[#e[0]] = #e[1]`.
        let (receiver, index, value) = self.below(at, 1, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, copy)?;
            let index = lowerer.entry_part(at, entry, 0)?;
            let value = lowerer.entry_part(at, entry, 1)?;
            Ok((receiver, index, value))
        })?;
        statements.push(self.push_stmt(
            TypedStmtKind::AssignIndex {
                receiver,
                index,
                value,
                elem_ty: Type::Unknown,
            },
            span,
        )?);
        Ok(statements)
    }

    /// `#e[position]` of the entry `entry`, at the current level, its
    /// parts a level below: its name (a string) or its value (`unknown`).
    fn entry_part(&mut self, at: Node, entry: &Held, position: u32) -> Step<ExprId> {
        let span = self.span(at)?;
        let (receiver, index) = self.below(at, 1, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, entry)?;
            let index = lowerer.push_expr(
                TypedExprKind::Number(f64::from(position)),
                span,
                Type::Number,
            )?;
            Ok((receiver, index))
        })?;
        let ty = if position == 0 {
            Type::String
        } else {
            Type::Unknown
        };
        self.push_expr(TypedExprKind::IndexAccess { receiver, index }, span, ty)
    }

    /// `if (#e[0] === <name>) continue;` of the entry `entry`, a statement
    /// at the current level, whose `name` is pushed three levels below.
    fn skip_entry(
        &mut self,
        at: Node,
        entry: &Held,
        name: &mut dyn FnMut(&mut Self) -> Step<ExprId>,
    ) -> Step<StmtId> {
        let span = self.span(at)?;
        let condition = self.below(at, 1, |lowerer| {
            let (lhs, rhs) = lowerer.below(at, 1, |lowerer| {
                let lhs = lowerer.entry_part(at, entry, 0)?;
                Ok((lhs, name(lowerer)?))
            })?;
            lowerer.push_expr(
                TypedExprKind::Binary {
                    op: BinOp::Eq,
                    lhs,
                    rhs,
                },
                span,
                Type::Boolean,
            )
        })?;
        let then_block = self.below(at, 1, |lowerer| {
            let jump = lowerer.below(at, 1, |lowerer| {
                lowerer.push_stmt(TypedStmtKind::Continue, span)
            })?;
            lowerer.push_stmt(TypedStmtKind::Block(vec![jump]), span)
        })?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: None,
            },
            span,
        )
    }

    /// `Object.entries(#p)` of `held`, at the current level, its parts a
    /// level below: the prelude's `ObjectConstructor#entries`, called on
    /// the global scope's `Object`, by its signature of any object, whose
    /// entries hold `unknown` (the other infers one type for them all).
    fn entries_call(&mut self, at: Node, held: &Held) -> Step<ExprId> {
        let span = self.span(at)?;
        let method = self.prelude_method(at, "ObjectConstructor", "entries", "an object rest")?;
        let method = Method {
            overload: method
                .sig
                .overloads
                .iter()
                .find(|overload| overload.generics.is_empty()),
            ..method
        };
        let Some(object) = self.library.prelude_value("Object") else {
            return Err(
                self.refuse_syntax(at, "an object rest with no `Object` in the global scope")
            );
        };
        let ValueKind::Const { ty: object_ty, .. } = &object.kind else {
            return Err(self.refuse_kind(at));
        };
        let (receiver, value) = self.below(at, 1, |lowerer| {
            let receiver = lowerer.push_expr(
                TypedExprKind::GlobalRef {
                    mangled: object.mangled_name.clone(),
                    name: Ident {
                        name: "Object".into(),
                        span,
                    },
                },
                span,
                object_ty.clone(),
            )?;
            Ok((receiver, lowerer.read_pattern_value(at, held)?))
        })?;
        self.externals.values.insert(object.mangled_name.clone());
        let entries_ty = Type::Array(Box::new(Type::Tuple(TupleType {
            variadic: None,
            elements: vec![Type::String, Type::Unknown],
            optional: 0,
        })));
        let facts = self.parameter_facts(method.params());
        let call = self.method_call(
            at,
            &method,
            None,
            receiver,
            vec![value],
            &facts,
            (Vec::new(), entries_ty.clone()),
        )?;
        self.push_expr(call, span, entries_ty)
    }

    /// What the object rest `element` leaves out (see [`RestOmitted`]):
    /// the property names of the pattern's other elements (TypeScript's
    /// `getRestType` of them), each whatever its value, and its computed
    /// keys, each held in `keys`.
    fn rest_omitted(
        &mut self,
        element: &PatternElement,
        keys: &[(Node, Held)],
    ) -> Step<RestOmitted> {
        let ast = self.ast;
        let pattern = element.node.parent(ast);
        let mut omitted = RestOmitted {
            names: BTreeSet::new(),
            keyed: Vec::new(),
            dynamic: Vec::new(),
        };
        for other in pattern_elements(ast, pattern).iter().flatten() {
            if other.node == element.node || other.rest {
                continue;
            }
            if let Some(key) = other.key
                && key.kind(ast) == SyntaxKind::ComputedPropertyName
            {
                self.checker.begin_query();
                let key_type = self.checker.get_literal_type_from_property_name(key);
                // (A key the checker could not type, or rejects, TS2464, is
                // its error's.)
                if self.covering().has_errors()
                    && (key_type == self.checker.error_type
                        || !self.is_string_or_number_key(key_type))
                {
                    return Err(Stop::Covered);
                }
                let single = self.checker.is_type_usable_as_property_name(key_type)
                    && self
                        .checker
                        .ty(key_type)
                        .flags
                        .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL);
                // A key of one literal type leaves out its name.
                if single {
                    omitted.names.insert(crate::sources::literal_text(
                        &self.checker.get_property_name_from_type(key_type),
                    ));
                    continue;
                }
                // (A key whose read is refused is refused where it is.)
                let Some((_, held_key)) = keys.iter().find(|(node, _)| *node == key) else {
                    return Err(self.refused_elsewhere());
                };
                if self.is_literal_key_type(key_type) {
                    let literals = self.key_literals(key_type);
                    omitted.keyed.push((held_key.clone(), literals));
                } else {
                    omitted.dynamic.push((held_key.clone(), key_type));
                }
                continue;
            }
            // (An element of no key is refused where it is.)
            let Some(name) = self.key_text(other) else {
                return Err(self.refused_elsewhere());
            };
            omitted.names.insert(name);
        }
        Ok(omitted)
    }

    /// The literals of the key type `key_type`, a string or a number
    /// literal or a union of them: each its value, its type and its
    /// property name.
    pub(super) fn key_literals(&mut self, key_type: TypeId) -> Vec<KeyLiteral> {
        let members: Vec<TypeId> = match &self.checker.ty(key_type).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![key_type],
        };
        members
            .into_iter()
            .filter_map(|member| {
                // (A member of no literal type has no property name: the
                // checker's `getPropertyNameFromType` is asked of a
                // literal's alone.)
                let flags = self.checker.ty(member).flags;
                if !flags.intersects(TypeFlags::NUMBER_LITERAL | TypeFlags::STRING_LITERAL) {
                    return None;
                }
                let name =
                    crate::sources::literal_text(&self.checker.get_property_name_from_type(member));
                Some(if flags.intersects(TypeFlags::NUMBER_LITERAL) {
                    let number = submilli_tsc_core::jsnum::from_string(&name).0;
                    KeyLiteral {
                        value: TypedExprKind::Number(number),
                        ty: Type::NumberLiteral(submilli_front_end::types::LiteralF64(number)),
                        name,
                    }
                } else {
                    KeyLiteral {
                        value: TypedExprKind::String(name.clone()),
                        ty: Type::StringLiteral(name.clone()),
                        name,
                    }
                })
            })
            .collect()
    }
}

/// The ternaries of a chain built so far: the branch after the next test,
/// and the chain once its first test is built.
struct Ternaries {
    otherwise: ExprId,
    kind: Option<TypedExprKind>,
}

/// The layout of a rest built as `{}` and viewed as its type `ty`.
fn empty_viewed_as(ty: Type) -> RestLayout {
    RestLayout {
        ty: empty_object(),
        fields: BTreeMap::new(),
        viewed_as: Some(ty),
    }
}

/// The type `{}`.
fn empty_object() -> Type {
    Type::Object {
        fields: BTreeMap::new(),
        index: None,
        more_indexes: Vec::new(),
    }
}

/// The dictionary of `unknown` values that holds a rest's copy.
fn dictionary_of_unknown() -> Type {
    Type::Object {
        fields: BTreeMap::new(),
        index: Some(submilli_front_end::types::IndexSignature {
            string_keyof_includes_number: false,
            key: Box::new(Type::String),
            value: Box::new(Type::Unknown),
            readonly: false,
        }),
        more_indexes: Vec::new(),
    }
}

/// The rests the chains build for the keys of literal types of
/// `omitted`: the product of their literals' counts.
fn keyed_rests(omitted: &RestOmitted) -> usize {
    omitted.keyed.iter().fold(1usize, |rests, (_, literals)| {
        rests.saturating_mul(literals.len())
    })
}
