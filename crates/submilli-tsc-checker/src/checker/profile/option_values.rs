//! What `Object.values` and `Object.entries` list of a member that may be left
//! out (row `optional-member-values`, O-1136; PRF-471, D-2122).
//!
//! TypeScript relates an object type to a type of index signatures member by
//! member, and infers the signature's type from them, with the `undefined` of an
//! optional one left out: a member that is not there has no value. One that is
//! there may hold `undefined` all the same (`{ a: undefined, b: 1 }` is a
//! `{ a?: number; b: number }`), and the two calls list it. So at the index
//! signatures that their declarations write, and at no other, such a member
//! counts with its `undefined`: the values of an `o: { a?: number; b: number }`
//! are a `(number | undefined)[]`.
//!
//! What it does not own: an object at a `Record<string, number>`, which is
//! TypeScript's, as a read by a key throws there (row `missing-value`); and what
//! an index signature of the object's own gives, which has its `undefined`
//! written.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use crate::prelude::*;

/// The prelude's methods that list an object's values, by the names of their
/// owner's type and their own.
const LISTS_VALUES: [(&str, &str); 2] = [
    ("ObjectConstructor", "values"),
    ("ObjectConstructor", "entries"),
];

impl Checker<'_> {
    /// Row `optional-member-values` (O-1136), in the inference from an object's
    /// members to the index signatures of `target`: the type that an optional
    /// member of the type `held` counts with. That is `present`, the one without
    /// its `undefined`, at every type but one whose values `Object.values` or
    /// `Object.entries` lists.
    pub(crate) fn hook_option_inferred_from(
        &mut self,
        target: TypeId,
        held: TypeId,
        present: TypeId,
    ) -> TypeId {
        if held != present && self.is_listed(target) {
            held
        } else {
            present
        }
    }

    /// The row in the relation of an object or an intersection, `source`, to an object
    /// type, `target`, which the pin answers with `related`: where the values of
    /// `target` are listed, its signature takes the `undefined` of each optional
    /// member of `source` too (`Object.values<number>(o)`). It is asked of the whole
    /// of an intersection, which the pin relates by one of its parts. What else a
    /// member may be is the pin's to ask.
    pub(crate) fn hook_options_listed(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target): (TypeId, TypeId),
        related: Ternary,
        (report_errors, intersection_state): (bool, IntersectionState),
    ) -> Ternary {
        if related == Ternary::FALSE || !self.is_listed(target) {
            return related;
        }
        let mut result = related;
        for at in self.get_index_infos_of_type(target) {
            let (key_type, value_type) = {
                let info = self.index_info(at);
                (info.key_type, info.value_type)
            };
            let Some(option) = self.option_listed(source, key_type) else {
                continue;
            };
            let taken = self.is_related_to_ex(
                r,
                self.undefined_type,
                value_type,
                RecursionFlags::BOTH,
                report_errors,
                None, /*headMessage*/
                intersection_state,
            );
            if taken == Ternary::FALSE {
                if report_errors {
                    let option = self.symbol_to_string(option);
                    self.report_error(
                        r,
                        diag::Property_0_is_incompatible_with_index_signature,
                        args![option],
                    );
                }
                return Ternary::FALSE;
            }
            result &= taken;
        }
        result
    }

    /// An optional member of `source` whose value is listed by a signature of the key
    /// `key_type`, and may be `undefined`.
    fn option_listed(&mut self, source: TypeId, key_type: TypeId) -> Option<SymbolId> {
        // (An object at the signature of an array's elements, by its `length`, has all
        // its members listed; an array has its elements.)
        let has_elements = key_type == self.number_type
            && self.get_applicable_index_info(source, key_type).is_some();
        self.get_properties_of_type(source)
            .into_iter()
            .find(|&member| {
                if !self.sym(member).flags.intersects(SymbolFlags::OPTIONAL) {
                    return false;
                }
                if !has_elements {
                    return true;
                }
                let name = self.get_literal_type_from_property(
                    member,
                    TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                    false,
                );
                self.is_applicable_index_type(name, key_type)
            })
    }

    /// Whether `ty` is a type of index signatures that a parameter of a method of
    /// [`LISTS_VALUES`] writes, in `submilli` mode. (By its declaration alone: a loop
    /// prices each read of a type, and every relation of two objects asks this.)
    fn is_listed(&mut self, ty: TypeId) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return false;
        }
        let ast = self.ast;
        // (The prelude's `obj: { readonly [key in string]: T } | { readonly length:
        // number; readonly [key: number]: T }`.)
        let symbol = self.ty(ty).symbol;
        if symbol.is_nil() {
            return false;
        }
        let Some(&written) = self.sym(symbol).declarations.first() else {
            return false;
        };
        let mut method = written;
        while method.is_some()
            && matches!(
                method.kind(ast),
                SyntaxKind::MappedType
                    | SyntaxKind::TypeLiteral
                    | SyntaxKind::UnionType
                    | SyntaxKind::Parameter
            )
        {
            method = method.parent(ast);
        }
        method != written && self.listing_method(method).is_some()
    }

    /// The method, `"values"` or `"entries"`, of a call resolved to `signature` that
    /// is of the prelude's `Object.values` or `Object.entries`, for the help of an
    /// error that the row is the cause of.
    pub fn listing_of_an_objects_values(&mut self, signature: SignatureId) -> Option<&'static str> {
        let method = self.declared_as(signature);
        self.listing_method(method)
    }

    /// Whether an object type `given` is refused at the index signatures of a listing
    /// method by the row alone: TypeScript relates it to a `Record` of the written
    /// type argument `listed`.
    pub fn is_refused_for_its_options(&mut self, given: TypeId, listed: TypeId) -> bool {
        let info = self.new_index_info(self.string_type, listed, true, Node::NIL, &[]);
        let record =
            self.new_anonymous_type(SymbolId::NIL, SymbolTable::default(), &[], &[], &[info]);
        self.is_type_assignable_to(given, record)
    }

    /// The name of the declaration `method`, where it is one of [`LISTS_VALUES`].
    fn listing_method(&mut self, method: Node) -> Option<&'static str> {
        if method.is_nil() || method.kind(self.ast) != SyntaxKind::MethodSignature {
            return None;
        }
        let names = self.names_of_a_librarys(method)?;
        let (_, name) = LISTS_VALUES.into_iter().find(|&listed| listed == names)?;
        self.is_prelude_declaration(method).then_some(name)
    }
}
