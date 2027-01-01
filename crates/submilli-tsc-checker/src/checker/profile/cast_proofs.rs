//! What a cast's proof asks of the members a cast adds (rows `checked-as`, the
//! operator's O-40, D-1892, and `cast-adds-optional-member`, O-992, D-2062).
//!
//! A cast that the types prove has no test at run time (D-399), and what
//! proves one is TypeScript's assignability (`Checker::is_cast_proven`,
//! D-919). It relates a type that says nothing of its members to any type
//! whose members are all optional (`object`, `{}` and a type parameter bounded
//! by one have no member to break one of `{ s?: string }`), and a type that
//! declares some member to one that has others. Nothing is proven of what the
//! source does not declare, so in a cast's proof, wherever the relation meets
//! the pair (at the cast itself, at a member, an element, a type argument, a
//! function's parameter or result):
//!
//! - an **empty object type** (`object`, `{}`, `Object`, an empty interface or
//!   class) is not of a type that has an optional member, or an index
//!   signature, that it does not declare;
//! - **a type that declares some member** is not of a type that has another
//!   optional one, or an index signature that it has not (`{ a: number }` as `{ a:
//!   number; s?: string }` and as `Record<string, number>`), unless any value is
//!   of that one's type (`unknown`). A primitive has its type's members alone;
//! - an **index signature** is what its type declares of a member it does not
//!   name: a `Record<string, unknown>` is not a `{ s?: string }`, and a
//!   `Record<string, string>` is one. So is a literal's of a computed name
//!   (`{ [k]: 7 }`), and one of numbers alone (`{ [index: number]: unknown }`)
//!   says nothing of a name.
//!
//! The relation asks a function's parameters the other way: a function of a `{
//! s?: string }` is not one of an `object`.
//!
//! A literal written in the cast holds the members its type lists and no other
//! (`{} as Options`, `{ a: 1 } as Options`; an arrow or a function expression
//! or a method too, and an array literal), so TypeScript's answer stands, unless
//! an object literal spreads, or a literal stands beside, a value that may have
//! more (`{ ...v } as Options`, `(v || {}) as Options` of a `v: object`), at the
//! same path where it is held deeper (`[{ m: {} }, { m: v }]`). The type of an
//! array literal says that it is one, but not which (`WrittenArrays`), so those
//! of a cast are found from its operand (`Checker::is_written_cast_proven`).
//!
//! What it leaves as TypeScript has it: a mapped type over a type parameter
//! (`Partial<T>`), whose members are not known (O-610).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; Go: none.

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

use std::cell::RefCell;
use std::rc::Rc;

use super::relations::RunOf;
use crate::prelude::*;

/// The most types that `types_in` follows at one step of a path. A generic type
/// that holds two new ones of itself doubles them at each step, and past this
/// many nothing is proven of the cast.
const TYPES_AT_A_STEP: usize = 4_096;

impl Checker<'_> {
    /// Whether the relater `r` relates for a cast's proof
    /// (`Checker::is_cast_proven`).
    pub(super) fn proves_a_cast(&self, r: &Rc<RefCell<Relater>>) -> bool {
        self.strict_check.proving_cast
            && r.try_borrow().is_ok_and(|relater| {
                relater.strictness == Strictness::Strict && relater.kind == RelationKind::Assignable
            })
    }

    /// Rows `checked-as` (O-40, D-1892) and `cast-adds-optional-member` (O-992,
    /// D-2062): in a cast's proof, how what `source` declares of the members of
    /// `target` that it does not name relates to them, where the pin asks
    /// nothing of an optional one: `FALSE` where `target` has such a member, or an
    /// index signature, of which `source` says nothing and is no literal written
    /// in the cast, or where `source`'s index signature is of another type than
    /// the member's.
    pub(crate) fn hook_members_a_cast_adds(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Ternary {
        if !self.proves_a_cast(r) {
            return Ternary::TRUE;
        }
        // (`{}` may be of a primitive too, so an `unknown` member is asked of it.)
        if source == self.global_object_type || self.is_empty_object_type(source) {
            let adds_a_member = self
                .get_unmatched_property(source, target, true, false)
                .is_some()
                || !self.get_index_infos_of_type(target).is_empty();
            return if adds_a_member {
                self.values_written_as(r, source, target)
            } else {
                Ternary::TRUE
            };
        }
        // (A primitive has the members of its type and no other.)
        if self.is_primitive_apparent_type(source) {
            return Ternary::TRUE;
        }
        let mut result = Ternary::TRUE;
        let mut adds_an_unknown_one = self.adds_an_index(source, target);
        for member in self.get_unmatched_properties(source, target, true, false) {
            let asked = self.get_type_of_symbol(member);
            if self.is_any_value(asked) {
                continue;
            }
            let name = self.sym(member).name;
            let name = self.ast.names.text(&name).to_string();
            let info = self.get_applicable_index_info_for_name(source, &name);
            if info.is_nil() {
                adds_an_unknown_one = true;
                continue;
            }
            let held = self.index_info(info).value_type;
            result &= self.is_related_to(r, held, asked, RecursionFlags::BOTH, false);
            if result == Ternary::FALSE {
                return result;
            }
        }
        if adds_an_unknown_one {
            result &= self.values_written_as(r, source, target);
        }
        result
    }

    /// How the values of the type `source`, which leaves out a member of `target`,
    /// relate to it: `FALSE` but where they are literals written in the cast and
    /// values beside them that relate to it by their own types (`(v ?? { a: 1 }) as
    /// Options` of a `v?: Options`).
    fn values_written_as(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Ternary {
        let Some(beside) = self.values_beside(source) else {
            return Ternary::FALSE;
        };
        let mut result = Ternary::TRUE;
        for given in beside {
            result &= self.is_related_to(r, given, target, RecursionFlags::BOTH, false);
            if result == Ternary::FALSE {
                break;
            }
        }
        result
    }

    /// Whether the cast of `operand`, a value of the type `source`, is proven of
    /// its type `target`: as [`Checker::is_cast_proven`] has it, where an array
    /// literal that the operand holds has the members of its type and no other.
    /// (Its answer is the operand's alone, so it has a cache of its own.)
    pub fn is_written_cast_proven(
        &mut self,
        operand: Node,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if self.is_cast_proven(source, target) {
            return true;
        }
        if self.compiler_options.submilli_scope().is_none()
            || !self.is_type_assignable_to(source, target)
        {
            return false;
        }
        let Some(written) = self.arrays_written_in(operand) else {
            return false;
        };
        let saved = std::mem::replace(&mut self.strict_check.written_arrays, Some(written));
        let saved_proofs = self.strict_check.replace_cast_proofs(Rc::default());
        let is_proven = self
            .strict_assignable(source, target, RunOf::CastProof)
            .unwrap_or(false);
        self.strict_check.replace_cast_proofs(saved_proofs);
        self.strict_check.written_arrays = saved;
        is_proven
    }

    /// The first optional member of `target` that `source` does not declare, where
    /// TypeScript takes the cast all the same: the type that leaves it out, and its
    /// name. Else one of what a function of them returns or takes, or of their type
    /// arguments.
    pub fn member_a_cast_adds(
        &mut self,
        source: TypeId,
        target: TypeId,
    ) -> Option<(TypeId, String)> {
        if !self.is_type_assignable_to(source, target) {
            return None;
        }
        let mut pairs = vec![(source, target)];
        let signatures = [source, target].map(|ty| {
            let is_object = self.ty(ty).flags.intersects(TypeFlags::OBJECT);
            is_object.then(|| self.get_single_call_signature(ty))
        });
        if let [Some(given), Some(asked)] = signatures
            && given.is_some()
            && asked.is_some()
        {
            pairs.push((
                self.get_return_type_of_signature(given),
                self.get_return_type_of_signature(asked),
            ));
            let given = self.sig(given).parameters.clone();
            let asked = self.sig(asked).parameters.clone();
            for (&given, &asked) in given.iter().zip(asked.iter()) {
                pairs.push((
                    self.get_type_of_symbol(asked),
                    self.get_type_of_symbol(given),
                ));
            }
        }
        let are_references = [source, target].iter().all(|&ty| {
            let flags = self.ty(ty).object_flags;
            flags.intersects(ObjectFlags::REFERENCE)
        });
        if are_references && self.ty(source).target() == self.ty(target).target() {
            let given = self.get_type_arguments(source).to_vec();
            let asked = self.get_type_arguments(target).to_vec();
            pairs.extend(given.into_iter().zip(asked));
        }
        for (source, target) in pairs {
            for target in self.union_members(target) {
                for member in self.get_unmatched_properties(source, target, true, false) {
                    let asked = self.get_type_of_symbol(member);
                    if !self.is_any_value(asked) {
                        let name = self.sym(member).name;
                        return Some((source, self.ast.names.text(&name).to_string()));
                    }
                }
            }
        }
        None
    }

    /// The array literals whose values the operand `operand` of a cast gives, by
    /// their types; `None` where no array of it is known for a literal. What a
    /// function returns is widened, so the types of those in one are not marked as a
    /// literal's; the other values that the operand gives tell whether an array may
    /// be theirs. Each node is looked at once, and each type.
    fn arrays_written_in(&mut self, operand: Node) -> Option<WrittenArrays> {
        let ast = self.ast;
        let mut of_type: FxHashMap<TypeId, Vec<Node>> = FxHashMap::default();
        let mut others = OtherValues::default();
        // (Each value, and whether a function gives it.)
        let mut pending = vec![(operand, false)];
        while let Some((value, is_returned)) = pending.pop() {
            match value.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => {
                    pending.push((value.expression(ast), is_returned));
                }
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                    if is_const_assertion(ast, value) =>
                {
                    pending.push((value.expression(ast), is_returned));
                }
                SyntaxKind::ConditionalExpression => {
                    pending.push((value.when_true(ast), is_returned));
                    pending.push((value.when_false(ast), is_returned));
                }
                SyntaxKind::BinaryExpression
                    if is_logical_or_coalescing_binary_operator(
                        value.operator_token(ast).kind(ast),
                    ) =>
                {
                    pending.push((value.left(ast), is_returned));
                    pending.push((value.right(ast), is_returned));
                }
                SyntaxKind::BinaryExpression
                    if value.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
                {
                    pending.push((value.right(ast), is_returned));
                }
                SyntaxKind::ArrayLiteralExpression => {
                    if !is_returned {
                        let ty = self.typed_facts().expression(value)?.ty;
                        of_type.entry(ty).or_default().push(value);
                    }
                    pending.extend(value.elements(ast).iter().map(|value| (value, is_returned)));
                }
                SyntaxKind::OmittedExpression => {}
                SyntaxKind::ObjectLiteralExpression => {
                    let properties = value.properties(ast);
                    pending.extend(properties.iter().map(|value| (value, is_returned)));
                }
                SyntaxKind::PropertyAssignment => {
                    pending.push((value.initializer(ast), is_returned));
                }
                SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor => {
                    let symbol = self.get_symbol_of_declaration(value);
                    let held = self.get_type_of_symbol(symbol);
                    self.add_arrays_of(held, false, &mut others);
                }
                SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration => {
                    for parameter in value.parameters(ast).iter() {
                        let symbol = self.get_symbol_of_declaration(parameter);
                        let taken = self.get_type_of_symbol(symbol);
                        others.holds_an_array |= self.may_leave_a_member_out(taken);
                    }
                    let flags = get_function_flags(ast, value);
                    let body = value.body(ast);
                    if body.is_nil()
                        || flags.intersects(FunctionFlags::GENERATOR | FunctionFlags::ASYNC)
                    {
                        others.holds_an_array = true;
                    } else if body.kind(ast) == SyntaxKind::Block {
                        for_each_return_statement(ast, body, |statement| {
                            let returned = statement.expression(ast);
                            if returned.is_some() {
                                pending.push((returned, true));
                            }
                            false
                        });
                    } else {
                        pending.push((body, true));
                    }
                }
                _ => {
                    let ty = self.typed_facts().expression(value)?.ty;
                    let reads_literals = self.reads_an_array_literal(value);
                    self.add_arrays_of(ty, reads_literals, &mut others);
                }
            }
        }
        if others.may_read_any {
            return None;
        }
        // (`[[1], xs][0]` has the type of `[1]`, and may be `xs`.)
        of_type.retain(|ty, _| !others.seen.contains(ty));
        let are_all = !others.holds_an_array;
        (are_all || !of_type.is_empty()).then_some(WrittenArrays { of_type, are_all })
    }

    /// Adds to `others` the types that the type `ty` of a value holds: those of
    /// its members, of what its functions return, and of its elements. Each type is
    /// looked at once, up to [`TYPES_AT_A_STEP`] (the methods of a `Set<T>` give sets
    /// of ever more types). Only the type of a value that reads array literals
    /// (`reads_literals`) may hold one that is marked as theirs, so of any other the
    /// first array is enough.
    fn add_arrays_of(&mut self, ty: TypeId, reads_literals: bool, others: &mut OtherValues) {
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if others.holds_an_array && !reads_literals {
                return;
            }
            // (The relation takes no `unknown`, and no `any` of an error, apart.)
            if self.is_of_primitives(ty) || self.is_any_value(ty) || !others.seen.insert(ty) {
                continue;
            }
            if others.seen.len() > TYPES_AT_A_STEP {
                others.holds_an_array = true;
                others.may_read_any |= reads_literals;
                return;
            }
            let flags = self.ty(ty).flags;
            if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
                pending.extend_from_slice(&self.ty(ty).types_list());
            } else if !flags.intersects(TypeFlags::OBJECT) {
                others.holds_an_array = true;
            } else if self.is_array_or_tuple_type(ty) {
                others.holds_an_array = true;
                pending.extend_from_slice(&self.get_type_arguments(ty));
            } else {
                for &member in self.get_properties_of_type(ty).iter() {
                    pending.push(self.get_type_of_symbol(member));
                }
                for &info in self.get_index_infos_of_type(ty).iter() {
                    pending.push(self.index_info(info).value_type);
                }
                for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                    for &signature in self.get_signatures_of_type(ty, kind).iter() {
                        pending.push(self.get_return_type_of_signature(signature));
                        let parameters = self.sig(signature).parameters.clone();
                        for &parameter in parameters.iter() {
                            let taken = self.get_type_of_symbol(parameter);
                            others.holds_an_array |= self.may_leave_a_member_out(taken);
                        }
                    }
                }
            }
        }
    }

    /// Whether an array literal is written in the expression `value`, but for the
    /// arguments of a call, which give its type arguments widened. Each node is looked
    /// at once.
    fn reads_an_array_literal(&self, value: Node) -> bool {
        let mut pending = vec![value];
        while let Some(node) = pending.pop() {
            match node.kind(self.ast) {
                SyntaxKind::ArrayLiteralExpression => return true,
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    pending.push(node.expression(self.ast));
                }
                _ => {
                    node.for_each_child(self.ast, |child| {
                        pending.push(child);
                        false
                    });
                }
            }
        }
        false
    }

    /// Whether a value of another type, which the relation compares with the
    /// type `taken` of a parameter, may leave out a member of it: of any type but
    /// `unknown`, one of primitives, and one of an object whose members are all
    /// required and are primitives.
    fn may_leave_a_member_out(&mut self, taken: TypeId) -> bool {
        self.union_members(taken).into_iter().any(|member| {
            if self.is_of_primitives(member) || self.is_any_value(member) {
                return false;
            }
            !self.ty(member).flags.intersects(TypeFlags::OBJECT)
                || self.is_array_or_tuple_type(member)
                || self.type_has_call_or_construct_signatures(member)
                || !self.get_index_infos_of_type(member).is_empty()
                || self.get_properties_of_type(member).iter().any(|&held| {
                    let is_optional = self.sym(held).flags.intersects(SymbolFlags::OPTIONAL);
                    let held = self.get_type_of_symbol(held);
                    is_optional || !self.is_of_primitives(held)
                })
        })
    }

    /// Whether each member of `ty` is a type of primitives.
    fn is_of_primitives(&self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            self.ty(member).flags.intersects(
                TypeFlags::STRING_LIKE
                    | TypeFlags::NUMBER_LIKE
                    | TypeFlags::BIG_INT_LIKE
                    | TypeFlags::BOOLEAN_LIKE
                    | TypeFlags::ES_SYMBOL_LIKE
                    | TypeFlags::VOID_LIKE
                    | TypeFlags::NULL
                    | TypeFlags::NEVER,
            )
        })
    }

    /// Whether `target` has an index signature, of a type that not every value
    /// is of, for names of which `source` has none: TypeScript asks it of the
    /// members that `source` declares, and its value may have others.
    fn adds_an_index(&mut self, source: TypeId, target: TypeId) -> bool {
        self.get_index_infos_of_type(target).iter().any(|&info| {
            let (key, asked) = {
                let info = self.index_info(info);
                (info.key_type, info.value_type)
            };
            !self.is_any_value(asked) && self.get_applicable_index_info(source, key).is_nil()
        })
    }

    /// Whether every value is of the type `ty`.
    fn is_any_value(&self, ty: TypeId) -> bool {
        self.ty(ty)
            .flags
            .intersects(TypeFlags::ANY | TypeFlags::UNKNOWN)
    }

    /// The types of the values of the object type `source` that are no literals,
    /// where it is that of literals written in the cast (object literals, functions,
    /// arrays; the type they are widened to as well, as what a function returns is),
    /// whose values have the members that their type lists and no other. A type of a
    /// union keeps a literal's where TypeScript takes another type for the same (`v
    /// || {}` of a `v: {}`, `c ? { a: 1 } : v` of a `v: { a: number }`), so each value
    /// written beside it is asked too. `None` where `source` is no literal's; where a
    /// value beside it is not known; and where a literal spreads one that may have
    /// more, of which its type lists every member that is known (`{ ...(c ? { a: 1 } :
    /// v) }`). Each type is looked at once, and each node once at each path.
    fn values_beside(&mut self, source: TypeId) -> Option<Vec<TypeId>> {
        let ast = self.ast;
        let mut seen: FxHashSet<Source> = FxHashSet::default();
        // (A literal is asked of what is beside it once for each question.)
        let mut passed_to_copy = FxHashSet::default();
        let mut passed_beside = FxHashSet::default();
        let mut beside = Vec::new();
        let mut pending = vec![Source::Spread(source)];
        while let Some(at) = pending.pop() {
            if !seen.insert(at) {
                continue;
            }
            let (Source::Spread(ty) | Source::Beside(ty)) = at;
            let literals = match self.literals_of(ty) {
                Some(literals) => literals,
                None if at == Source::Beside(ty) => {
                    beside.push(ty);
                    continue;
                }
                None => return None,
            };
            let is_copied = at == Source::Spread(ty) && ty != source;
            let passed = if is_copied {
                &mut passed_to_copy
            } else {
                &mut passed_beside
            };
            for literal in literals {
                for given in self.types_beside(literal, passed)? {
                    if self.stands_for(ty, &given) {
                        pending.push(if is_copied {
                            Source::Spread(given.ty)
                        } else {
                            Source::Beside(given.ty)
                        });
                    }
                }
                if literal.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                    continue;
                }
                for property in literal.properties(ast).iter() {
                    if property.kind(ast) == SyntaxKind::SpreadAssignment {
                        for given in self.types_at(property.expression(ast), &[])? {
                            if self.is_of_objects(given) && self.is_copied_into(given, ty) {
                                pending.push(Source::Spread(given));
                            }
                        }
                    }
                }
            }
        }
        Some(beside)
    }

    /// The literals written in the cast that may be of the object type `ty`, which
    /// is theirs (none, where each array is one); `None` where it is no literal's.
    fn literals_of(&self, ty: TypeId) -> Option<Vec<Node>> {
        if !self.is_array_or_tuple_type(ty) {
            return self.literal_of(ty).map(|literal| vec![literal]);
        }
        let written = self.strict_check.written_arrays.as_ref()?;
        if written.are_all {
            return Some(Vec::new());
        }
        written.of_type.get(&ty).cloned()
    }

    /// The object literal, the function expression, the arrow function or the
    /// object literal's method whose own type `ty` is.
    fn literal_of(&self, ty: TypeId) -> Option<Node> {
        self.object_literal_of(ty).or_else(|| {
            let symbol = self.ty(ty).symbol;
            if symbol.is_nil() {
                return None;
            }
            let declaration = self.sym(symbol).value_declaration;
            let is_written = declaration.is_some()
                && match declaration.kind(self.ast) {
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => true,
                    SyntaxKind::MethodDeclaration => {
                        let holder = declaration.parent(self.ast);
                        holder.kind(self.ast) == SyntaxKind::ObjectLiteralExpression
                    }
                    _ => false,
                };
            is_written.then_some(declaration)
        })
    }

    /// Whether `ty` is a type of objects, or of functions.
    fn is_of_objects(&self, ty: TypeId) -> bool {
        self.ty(ty)
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION | TypeFlags::NON_PRIMITIVE)
    }

    /// Whether a literal of the type `copy` may be one that a value of the type
    /// `given` is spread into: a literal that spreads a value of a union has a type
    /// for each of its types (`{ ...(c ? { a: 1 } : v) }`), with every member of
    /// the one copied that a spread's type keeps.
    fn is_copied_into(&mut self, given: TypeId, copy: TypeId) -> bool {
        let members = self.get_properties_of_type(given);
        members.iter().all(|&member| {
            let name = self.sym(member).name;
            let is_hidden = self
                .get_declaration_modifier_flags_from_symbol(member)
                .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED);
            is_hidden
                || !self.is_spreadable_property(member)
                || self.get_property_of_type(copy, &name).is_some()
        })
    }

    /// Whether a union may keep the type `literal` of a literal for the type of the
    /// value `beside` it. TypeScript drops no type for an object literal's that
    /// lacks one of its members, so where both have the same, but for those that
    /// `literal` need not have; but it does for a function's, whatever more members
    /// the other or its result has (`g`'s in `c ? () => ({ a: 1 }) : g`), and for an
    /// array's. What stands for a type stands for what that one stands for, so a
    /// literal beside another that has been passed has nothing more to add.
    fn stands_for(&mut self, literal: TypeId, beside: &Beside) -> bool {
        let other = beside.ty;
        if !self.is_of_objects(other) {
            return false;
        }
        if self.is_array_or_tuple_type(literal) {
            let length = self.ast.names.intern("length");
            return self.get_property_of_type(other, &length).is_some();
        }
        if self.type_has_call_or_construct_signatures(literal) {
            return self.type_has_call_or_construct_signatures(other);
        }
        if self.is_empty_object_type(literal) {
            return beside.is_of_a_result || self.is_empty_object_type(other);
        }
        let members = self.get_properties_of_type(other);
        let is_listed = beside.is_of_a_result
            || members.iter().all(|&member| {
                let name = self.sym(member).name;
                self.get_property_of_type(literal, &name).is_some()
            });
        is_listed
            && self.get_properties_of_type(literal).iter().all(|&member| {
                let (name, flags) = (self.sym(member).name, self.sym(member).flags);
                if flags.intersects(SymbolFlags::OPTIONAL) {
                    return true;
                }
                let held = self.get_property_of_type(other, &name);
                held.is_some() && !self.sym(held).flags.intersects(SymbolFlags::OPTIONAL)
            })
    }

    /// The types of the values that TypeScript may make one type with the
    /// literal `literal`, at each place up from it to the cast that holds
    /// it: a conditional's other branch, a logical operator's other operand, an
    /// array literal's other elements, what a function returns elsewhere, a
    /// spread of the same member. Where the place holds the literal deeper (`{ m:
    /// {} }` beside `{ m: v }`), the union drops one of the two whole, so it is
    /// the other's value at the same path (`m`) that counts. `None` where a
    /// type at the path is not known, or where no cast holds the literal alone,
    /// but a variable or a call, whose other values it may stand for. No node
    /// of `passed` is passed again at the same path, nor what is above it.
    fn types_beside(
        &mut self,
        literal: Node,
        passed: &mut FxHashSet<(Node, Vec<Step>)>,
    ) -> Option<Vec<Beside>> {
        let ast = self.ast;
        let mut beside = Vec::new();
        // The way from `value` down to the literal, its last step first.
        let mut path: Vec<Step> = Vec::new();
        let mut value = literal;
        loop {
            let mut parent = value.parent(ast);
            if parent.is_some() && parent.kind(ast) == SyntaxKind::ReturnStatement {
                parent = get_containing_function(ast, parent);
            }
            if parent.is_nil() {
                return None;
            }
            // (An object's members are each at a path of its own, which begins there, but
            // those of computed names.)
            let is_passed = if parent.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                !passed.insert((parent, path.clone()))
            } else if value.kind(ast) != SyntaxKind::SpreadAssignment
                && has_dynamic_name(ast, value)
            {
                let mut at = path.clone();
                at.push(Step::AnyMember);
                !passed.insert((parent, at))
            } else {
                false
            };
            if is_passed {
                return Some(beside);
            }
            match parent.kind(ast) {
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                    if !is_const_assertion(ast, parent) {
                        return Some(beside);
                    }
                }
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::PropertyAssignment => {}
                SyntaxKind::ConditionalExpression => {
                    for branch in [parent.when_true(ast), parent.when_false(ast)] {
                        if branch != value {
                            beside.extend(self.beside_at(branch, &path)?);
                        }
                    }
                }
                SyntaxKind::BinaryExpression => {
                    let (left, right) = (parent.left(ast), parent.right(ast));
                    let operator = parent.operator_token(ast).kind(ast);
                    if is_logical_or_coalescing_binary_operator(operator) {
                        let other = if value == left { right } else { left };
                        beside.extend(self.beside_at(other, &path)?);
                    } else if operator != SyntaxKind::CommaToken || value != right {
                        // (An assignment's variable holds the literal too.)
                        return None;
                    }
                }
                SyntaxKind::ArrayLiteralExpression => {
                    // (A tuple's elements have a type each.)
                    let array = self.typed_facts().expression(parent)?.ty;
                    if !self.is_tuple_type(array) {
                        for element in parent.elements(ast).iter() {
                            if element == value {
                                continue;
                            }
                            if element.kind(ast) == SyntaxKind::SpreadElement {
                                path.push(Step::Iterated);
                                let given = self.beside_at(element.expression(ast), &path);
                                path.pop();
                                beside.extend(given?);
                            } else {
                                beside.extend(self.beside_at(element, &path)?);
                            }
                        }
                    }
                    path.push(Step::Element);
                }
                SyntaxKind::SpreadElement => {
                    // (Of an array literal spread itself, the elements count alone.)
                    if path.is_empty() {
                        return Some(beside);
                    }
                    if path.pop() != Some(Step::Element) {
                        return None;
                    }
                }
                SyntaxKind::SpreadAssignment => {
                    // (Of a literal spread itself, the members count alone,
                    // and it has none.)
                    if path.is_empty() {
                        return Some(beside);
                    }
                }
                SyntaxKind::ObjectLiteralExpression => {
                    self.members_beside(parent, value, &mut path, &mut beside)?;
                }
                // What a function written in the cast returns is a value of the
                // call's alone.
                SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration => {
                    // (A generator's result, and the promise of an `async`
                    // function's, are held by another type.)
                    let flags = get_function_flags(ast, parent);
                    if flags.intersects(FunctionFlags::GENERATOR | FunctionFlags::ASYNC) {
                        return None;
                    }
                    let mut returned = Vec::new();
                    let body = parent.body(ast);
                    if body.is_some() && body.kind(ast) == SyntaxKind::Block {
                        for_each_return_statement(ast, body, |statement| {
                            returned.push(statement.expression(ast));
                            false
                        });
                    }
                    for other in returned {
                        if other.is_some() && other != value {
                            let given = self.types_at(other, &path)?;
                            beside.extend(given.into_iter().map(|ty| Beside {
                                ty,
                                is_of_a_result: true,
                            }));
                        }
                    }
                    path.push(Step::Result);
                }
                _ => return None,
            }
            value = parent;
        }
    }

    /// `types_beside` at the object literal `object`, whose property
    /// `property` holds the literal: a spread after it may give the same member
    /// another value, a member that a spread gives is made one with that of
    /// what is before it, and members of computed names are made one index
    /// signature.
    fn members_beside(
        &mut self,
        object: Node,
        property: Node,
        path: &mut Vec<Step>,
        beside: &mut Vec<Beside>,
    ) -> Option<()> {
        let ast = self.ast;
        let is_spread = property.kind(ast) == SyntaxKind::SpreadAssignment;
        if !is_spread {
            let step = self.member_step(property);
            path.push(step);
        }
        let step = *path.last()?;
        if !matches!(step, Step::Member(_) | Step::AnyMember) {
            return None;
        }
        let mut is_after = is_spread;
        for other in object.properties(ast).iter() {
            if other == property {
                is_after = true;
                continue;
            }
            if other.kind(ast) == SyntaxKind::SpreadAssignment {
                if is_after || step == Step::AnyMember {
                    beside.extend(self.beside_at(other.expression(ast), path)?);
                }
                continue;
            }
            if !is_spread && step != Step::AnyMember {
                continue;
            }
            let named = self.member_step(other);
            if named != step && named != Step::AnyMember && step != Step::AnyMember {
                continue;
            }
            let given = if other.kind(ast) == SyntaxKind::PropertyAssignment {
                self.typed_facts().expression(other.initializer(ast))?.ty
            } else {
                let symbol = self.get_symbol_of_declaration(other);
                self.get_type_of_symbol(symbol)
            };
            let inner = path.split_last().map_or(&[][..], |(_, inner)| inner);
            let is_of_a_result = inner.contains(&Step::Result);
            let given = self.types_in(given, inner)?;
            beside.extend(given.into_iter().map(|ty| Beside { ty, is_of_a_result }));
        }
        Some(())
    }

    /// The step to the member that the object literal's `property` declares.
    fn member_step(&mut self, property: Node) -> Step {
        if has_dynamic_name(self.ast, property) {
            return Step::AnyMember;
        }
        let symbol = self.get_symbol_of_declaration(property);
        Step::Member(self.sym(symbol).name)
    }

    /// The values beside a literal that the expression `value` holds at `path`.
    fn beside_at(&mut self, value: Node, path: &[Step]) -> Option<Vec<Beside>> {
        let is_of_a_result = path.contains(&Step::Result);
        let given = self.types_at(value, path)?;
        let beside = given.into_iter();
        Some(beside.map(|ty| Beside { ty, is_of_a_result }).collect())
    }

    /// `types_in` of the type recorded for the expression `value`.
    fn types_at(&mut self, value: Node, path: &[Step]) -> Option<Vec<TypeId>> {
        let given = skip_parentheses(self.ast, value);
        let given = self.typed_facts().expression(given)?.ty;
        self.types_in(given, path)
    }

    /// The types of the values that one of type `given` holds at `path` (its
    /// last step first), a union's each, of a type parameter its bound's;
    /// `None` where one of them says nothing, or they are too many
    /// ([`TYPES_AT_A_STEP`]). What has no such place adds none:
    /// no union drops it for a type that has.
    fn types_in(&mut self, given: TypeId, path: &[Step]) -> Option<Vec<TypeId>> {
        let mut held = self.known_types(vec![given])?;
        for &step in path.iter().rev() {
            let mut next = Vec::new();
            for ty in held {
                let flags = self.ty(ty).flags;
                if step == Step::Iterated
                    || flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                {
                    self.step_into(ty, step, &mut next)?;
                }
            }
            if next.len() > TYPES_AT_A_STEP {
                return None;
            }
            held = self.known_types(next)?;
        }
        Some(held)
    }

    /// Adds to `next` the types that `ty` has at `step`: `None` where a spread
    /// one's elements are not known.
    fn step_into(&mut self, ty: TypeId, step: Step, next: &mut Vec<TypeId>) -> Option<()> {
        match step {
            Step::Element => {
                let number = self.number_type;
                let element = self.get_index_type_of_type(ty, number);
                if element.is_some() {
                    next.push(element);
                }
            }
            Step::Iterated => {
                let sent = self.undefined_type;
                let element = self.get_iterated_type_or_element_type(
                    IterationUse::SPREAD,
                    ty,
                    sent,
                    Node::NIL,
                    false,
                );
                if element.is_nil() {
                    return None;
                }
                next.push(element);
            }
            Step::Member(name) => {
                let member = self.get_type_of_property_or_index_signature_of_type(ty, &name);
                if member.is_some() {
                    next.push(member);
                }
            }
            Step::AnyMember => {
                for &member in self.get_properties_of_type(ty).iter() {
                    next.push(self.get_type_of_symbol(member));
                }
                for &info in self.get_index_infos_of_type(ty).iter() {
                    next.push(self.index_info(info).value_type);
                }
            }
            Step::Result => {
                for &signature in self.get_signatures_of_type(ty, SignatureKind::CALL).iter() {
                    next.push(self.get_return_type_of_signature(signature));
                }
            }
        }
        Some(())
    }

    /// The members of `types`, each once, those of a type parameter's bound for
    /// it (`T & {}` too); `None` where one of them says nothing.
    fn known_types(&mut self, types: Vec<TypeId>) -> Option<Vec<TypeId>> {
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut known = Vec::new();
        for ty in types {
            for member in self.union_members(ty) {
                if !seen.insert(member) {
                    continue;
                }
                let flags = self.ty(member).flags;
                let bound = if flags.intersects(TypeFlags::INSTANTIABLE | TypeFlags::INTERSECTION) {
                    self.get_base_constraint_of_type(member)
                } else {
                    member
                };
                if bound.is_nil() {
                    return None;
                }
                for part in self.union_members(bound) {
                    if self
                        .ty(part)
                        .flags
                        .intersects(TypeFlags::ANY | TypeFlags::UNKNOWN)
                    {
                        return None;
                    }
                    known.push(part);
                }
            }
        }
        Some(known)
    }
}

/// The array literals of the operand of the cast that is being proven. An array's
/// type is its elements', so a literal has the same as another, and, widened, as an
/// array that is none.
pub(super) struct WrittenArrays {
    /// The literals of each type that TypeScript marks as a literal's.
    of_type: FxHashMap<TypeId, Vec<Node>>,
    /// Whether the operand gives no array but literals.
    are_all: bool,
}

/// What the values that the operand of a cast gives beside its literals hold.
#[derive(Default)]
struct OtherValues {
    /// Each type of theirs.
    seen: FxHashSet<TypeId>,
    /// Whether one may be an array, or a function that is given one.
    holds_an_array: bool,
    /// Whether one reads array literals and holds more types than are looked at.
    may_read_any: bool,
}

/// A type that `values_beside` asks of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    /// One whose values a literal copies, or that of the literals themselves: it is
    /// to be a literal's.
    Spread(TypeId),
    /// That of a value beside a literal.
    Beside(TypeId),
}

/// The type of a value that stands beside a literal.
struct Beside {
    ty: TypeId,
    /// Whether a function gives the value, so that it is the two functions' types
    /// that a union makes one.
    is_of_a_result: bool,
}

/// A step from a value to one that it holds, as `types_beside` climbs from a
/// literal and reads the types beside it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Step {
    /// The member of a name.
    Member(Name),
    /// A member of a computed name, which may be any.
    AnyMember,
    /// An element of an array or a tuple.
    Element,
    /// An element of what an array literal spreads, which may be of another
    /// iterable.
    Iterated,
    /// What a function returns.
    Result,
}
