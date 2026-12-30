//! How far what a type says is taken for what is there, where nothing else of the program is asked
//! (PRF-293): a row that is told of by one call, a chain, a number, a copy, a `filter`, a pattern
//! or a key of a union is one that its type says is there. So nothing of the program may say more
//! than is so, or store what may be missing where that is read ([`Rules::are_types_kept`]).
//!
//! What it does not own: what a mark or a cast in the way of a read hides (`marks`), and what a
//! store of what is missing leaves (`stored`).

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

use super::bounds::method_of;
use super::runs::Runs;
use super::stored::{Place, Store};
use crate::ast::{
    Ast, get_combined_modifier_flags, is_assignment_target, is_class_like, is_const_assertion,
    is_function_like, is_string_literal_like, skip_parentheses,
};
use crate::predicate_rules::members::past_casts;
use crate::predicate_rules::throws::Within;
use crate::predicate_rules::{Rules, WORK};
use crate::prelude::{
    ModifierFlags, Name, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
};

/// The runs of one function that are told apart, each by the calls that it is within.
const RUNS: usize = 128;
/// The work of asking whether the types are kept, beside the program's own: past it they are not.
const ASKED: usize = WORK / 4;
/// The work of asking of the calls that are told, beside the program's own: past it none more is.
const TOLD_WORK: usize = WORK / 4;

impl Rules<'_, '_, '_> {
    /// What `ask` says of `call`, where what is told before it alone may tell of what `function`
    /// reads as it runs that within `within`; none past the work that such questions have.
    pub(in crate::predicate_rules) fn where_told<T>(
        &mut self,
        function: Node,
        call: Node,
        within: &Within,
        ask: impl FnOnce(&mut Self, Node) -> T,
    ) -> Option<T> {
        if within.is_of_any() || !self.are_types_kept() {
            return None;
        }
        if self.writers.is_apart {
            return self
                .call_told(function, call, within)
                .map(|call| ask(self, call));
        }
        let left = self.writers.told_left.unwrap_or(TOLD_WORK);
        if left == 0 {
            return None;
        }
        // (What is remembered as the work runs out may be what was given up on: it is kept apart,
        // and what is asked of any call has its own work, whatever these take.)
        let mut apart = match self.writers.apart.take() {
            Some(apart) => apart,
            None => Box::new(self.writers.new_apart()),
        };
        let thrower = self.writers.thrower;
        self.writers.hand_over(&mut apart);
        std::mem::swap(self.writers, &mut *apart);
        let allowance = std::mem::replace(self.allowance, left);
        let said = self
            .call_told(function, call, within)
            .map(|call| ask(self, call));
        let left = std::mem::replace(self.allowance, allowance);
        std::mem::swap(self.writers, &mut *apart);
        apart.hand_over(self.writers);
        self.writers.told_left = Some(left);
        if left == 0 {
            self.writers.thrower = thrower;
            return None;
        }
        self.writers.apart = Some(apart);
        said
    }

    /// `call`, where it is one of the at most [`RUNS`] of `function` that are told apart.
    fn call_told(&mut self, function: Node, call: Node, within: &Within) -> Option<Node> {
        let ast = self.ast;
        let run = within.runs.within(ast, function, Some(call));
        let told = self.writers.runs_told.entry(function).or_default();
        let is_told = told.contains(&run) || told.len() < RUNS && told.insert(run);
        is_told.then_some(call)
    }

    /// Whether each value of the program is one of its type, as far as that says that it is there:
    /// nothing says more of one than is so ([`Self::says_more`]), no function is run that nothing
    /// tells, by a call or without one ([`Self::may_run_given_unshown`]), and none stores what may
    /// be missing ([`Self::is_lost`]).
    pub(in crate::predicate_rules) fn are_types_kept(&mut self) -> bool {
        if let Some(known) = self.writers.types_kept {
            return known;
        }
        // (What is told on the way supposes what is asked, or was given up on: none of it is kept,
        // nor is it of the program's allowance.)
        let allowance = std::mem::replace(self.allowance, ASKED);
        let told = std::mem::take(self.writers);
        self.writers.types_kept = Some(true);
        let texts = if self.is_more_said() {
            None
        } else {
            self.texts_if_kept()
        };
        let texts = texts.filter(|_| *self.allowance > 0);
        let stores = self.writers.stores.remove(&Node::NIL);
        *self.writers = told;
        *self.allowance = allowance;
        let are_kept = texts.is_some();
        self.writers.types_kept = Some(are_kept);
        if let Some((texts, stores)) = texts.zip(stores) {
            self.writers.texts_stored = texts;
            self.writers.stores.insert(Node::NIL, stores);
        }
        are_kept
    }

    fn is_more_said(&mut self) -> bool {
        let ast = self.ast;
        // Each node, with the class that it makes an instance of, or the members of.
        let roots = self.files.roots();
        let mut stack: Vec<(Node, Option<Made>)> = roots.map(|root| (root, None)).collect();
        while let Some((node, made)) = stack.pop() {
            if self.says_more(node)
                || self.may_run_given_unshown(node)
                || self.copies_optional(node)
                || made.is_some_and(|made| self.leaks(node, made))
            {
                return true;
            }
            let made = match node.kind(ast) {
                SyntaxKind::PropertyDeclaration
                | SyntaxKind::Constructor
                | SyntaxKind::ClassStaticBlockDeclaration => Some(Made {
                    class: node.parent(ast).symbol(ast),
                    is_static: node.kind(ast) == SyntaxKind::ClassStaticBlockDeclaration
                        || get_combined_modifier_flags(ast, node).intersects(ModifierFlags::STATIC),
                }),
                _ if is_class_like(ast, node) => None,
                _ => made,
            };
            node.for_each_child(ast, |child| {
                stack.push((child, made));
                false
            });
        }
        false
    }

    /// The types of the texts that the program stores, where no store of it may leave what a type
    /// says is there missing, supposing that of what is stored before it.
    fn texts_if_kept(&mut self) -> Option<Vec<(Option<Name>, TypeId)>> {
        let stores = self.stores_of_program();
        let is_lost = stores.is_untold() || {
            let missing: Vec<Store> = stores.missing.iter().copied().collect();
            let lacking: Vec<Store> = stores.lacking.iter().copied().collect();
            missing.into_iter().any(|store| self.is_lost(&store))
                || lacking
                    .into_iter()
                    .any(|store| !self.is_of_a_literal(&store) && self.is_lost(&store))
        };
        if is_lost {
            return None;
        }
        let mut texts = Vec::new();
        for store in stores.assigned.iter() {
            let Some(ty) = self.type_stored(store.stored) else {
                continue;
            };
            let place = match store.place {
                Place::Member(name) => Some(name),
                _ => None,
            };
            let parts = self.parts_of(ty, TypeFlags::UNION);
            let is_text = |part: &TypeId| {
                let flags = self.checker.ty(*part).flags;
                flags.intersects(TypeFlags::STRING_LIKE)
            };
            if parts.iter().any(is_text) && !texts.contains(&(place, ty)) {
                texts.push((place, ty));
            }
        }
        Some(texts)
    }

    /// Whether `store`, of what may be missing, may leave a row, or a key that a type names,
    /// missing where one is read: not a number or a text alone.
    fn is_lost(&mut self, store: &Store) -> bool {
        let ast = self.ast;
        let is_length = store.target.is_some_and(|target| {
            self.place_read(target) == Place::Member(ast.names.intern("length"))
        });
        let ty = match store.target {
            Some(target) => self.type_of(target),
            None => self.type_stored(store.stored),
        };
        let plain = TypeFlags::STRING
            | TypeFlags::NUMBER_LIKE
            | TypeFlags::BIG_INT_LIKE
            | TypeFlags::BOOLEAN_LIKE;
        is_length
            || ty.is_none_or(|ty| {
                let parts = self.parts_of(ty, TypeFlags::UNION);
                let mut held = parts
                    .into_iter()
                    .filter(|&part| !self.checker.ty(part).flags.intersects(TypeFlags::NULLABLE))
                    .peekable();
                held.peek().is_none()
                    || held.any(|part| !self.checker.ty(part).flags.intersects(plain))
            })
    }

    /// Whether `store` is of a literal, whose own type says what it stores.
    fn is_of_a_literal(&self, store: &Store) -> bool {
        store.target.is_none()
            && store.into.is_some_and(|into| {
                matches!(
                    into.kind(self.ast),
                    SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
                )
            })
    }

    /// Whether `node` says more of a value than is told of it: a cast, but to a primitive, or to an
    /// object or a list of what is unknown; a mark of what is not there; an optional chain of
    /// what the type says is there; a function or a class of any type, whose stores name none;
    /// a call of what is read by brackets; a write through `satisfies`; or a length that is written
    /// of what is no list.
    fn says_more(&mut self, node: Node) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                !is_const_assertion(ast, node) && self.is_cast_down(node)
            }
            SyntaxKind::NonNullExpression => self.type_of(node.expression(ast)).is_none_or(|ty| {
                let parts = self.parts_of(ty, TypeFlags::UNION);
                let absent = TypeFlags::NULLABLE | TypeFlags::VOID;
                parts
                    .iter()
                    .all(|&part| self.checker.ty(part).flags.intersects(absent))
            }),
            SyntaxKind::TypeParameter => {
                let of = node.parent(ast);
                is_function_like(ast, of) || is_class_like(ast, of)
            }
            SyntaxKind::SatisfiesExpression => is_assignment_target(ast, node),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let of = node.expression(ast);
                let is_link = node.question_dot_token(ast).is_some() && !self.is_nullable(of);
                let mut is_length = || {
                    let length = ast.names.intern("length");
                    is_assignment_target(ast, node)
                        && self.place_read(node) == Place::Member(length)
                        && !self.is_array_value(of)
                };
                is_link || is_length()
            }
            SyntaxKind::CallExpression => {
                let callee = node.expression(ast);
                // (Which method `xs["push"]` is, no question asks.)
                skip_parentheses(ast, callee).kind(ast) == SyntaxKind::ElementAccessExpression
                    || node.question_dot_token(ast).is_some() && !self.is_nullable(callee)
            }
            _ => false,
        }
    }

    /// Whether `node` is a call of `Object.assign` that is given an object with an optional member:
    /// what it gives has that by the type of another, though it copies an `undefined`.
    fn copies_optional(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if method_of(ast, node) != Some("assign")
            || !self.is_builtin_member(skip_parentheses(ast, node.expression(ast)))
        {
            return false;
        }
        let sources: Vec<Node> = node.arguments(ast).iter().skip(1).collect();
        sources.into_iter().any(|from| {
            self.type_of(from).is_none_or(|ty| {
                self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
                    let members = self.checker.get_properties_of_type(part).to_vec();
                    !self.pay(members.len() / 64)
                        || members.into_iter().any(|member| {
                            let flags = self.checker.sym(member).flags;
                            flags.intersects(SymbolFlags::OPTIONAL)
                        })
                })
            })
        })
    }

    /// Whether the cast `node` says more than the type of what it is written on.
    fn is_cast_down(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let (Some(from), Some(to)) = (self.type_of(node.expression(ast)), self.type_of(node))
        else {
            return true;
        };
        from != to && !self.is_of(from, to) && !self.is_untold(to)
    }

    /// Whether `ty` says nothing of what a value holds: a primitive, `unknown`, or a list or a
    /// record of `unknown`.
    fn is_untold(&mut self, ty: TypeId) -> bool {
        let plain = TypeFlags::UNKNOWN
            | TypeFlags::STRING
            | TypeFlags::NUMBER
            | TypeFlags::BIG_INT
            | TypeFlags::BOOLEAN_LIKE
            | TypeFlags::NON_PRIMITIVE;
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            let flags = self.checker.ty(part).flags;
            if flags.intersects(plain) {
                return true;
            }
            if !flags.intersects(TypeFlags::OBJECT) || !self.pay(1) {
                return false;
            }
            let is_unknown = |rules: &Self, ty: TypeId| {
                rules.checker.ty(ty).flags.intersects(TypeFlags::UNKNOWN)
            };
            if let Some((_, of_all)) = self.elements_of(part) {
                return is_unknown(self, of_all);
            }
            let infos = self.checker.get_index_infos_of_type(part).to_vec();
            self.checker.get_properties_of_type(part).is_empty()
                && !infos.is_empty()
                && infos.into_iter().all(|info| {
                    let value = self.checker.index_info(info).value_type;
                    is_unknown(self, value)
                })
        })
    }

    /// Whether the access `node` is by a key whose type names each string that it may be, which
    /// is there itself, and each a member that its object has (`o[k]` of a `k: "a" | "b"`).
    pub(in crate::predicate_rules) fn is_by_key_of_union(
        &mut self,
        node: Node,
        names: usize,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let key = node.argument_expression(ast);
        let of = node.expression(ast);
        self.type_of(key).is_some_and(|of_key| {
            let keys = self.parts_of(of_key, TypeFlags::UNION);
            self.has_each_member(of, &keys)
        }) && self.are_types_kept()
            && !self.may_be_another_text(key, within)
            && names
                .checked_sub(1)
                .is_some_and(|names| !self.lacks_by(key, names, within).any())
    }

    /// Whether the type of `of` names each member that `keys` are the names of, none of which may
    /// be left out, or is given by a getter.
    fn has_each_member(&mut self, of: Node, keys: &[TypeId]) -> bool {
        let Some(of) = self.type_of(of) else {
            return false;
        };
        let of = self.checker.get_non_nullable_type(of);
        let of = self.parts_of(of, TypeFlags::UNION);
        !keys.is_empty()
            && !of.is_empty()
            && keys.iter().all(|&key| {
                let is_told = self
                    .checker
                    .ty(key)
                    .flags
                    .intersects(TypeFlags::STRING_LITERAL);
                is_told && self.pay(1) && {
                    let name = self.checker.get_property_name_from_type_as_name(key);
                    self.implicit().getters_of(Some(name)).is_empty()
                        && of.iter().all(|&part| {
                            let member = self.checker.get_property_of_type(part, &name);
                            let flags = self.checker.sym(member).flags;
                            member != SymbolId::NIL
                                && !flags.intersects(SymbolFlags::OPTIONAL | SymbolFlags::ACCESSOR)
                        })
                }
            })
    }

    /// Whether the key `key` may hold a text that its type does not name, which a wider name of
    /// what it is read from stored: not a parameter of the guard.
    fn may_be_another_text(&mut self, key: Node, within: &Within) -> bool {
        let ast = self.ast;
        let mut at = past_casts(ast, key);
        for _ in 0..super::NAMES {
            let value = self
                .symbol_named(at)
                .and_then(|symbol| self.value_of_const(symbol));
            match value {
                Some(value) => at = past_casts(ast, value),
                None => break,
            }
        }
        if is_string_literal_like(ast, at) {
            return false;
        }
        if let Some(symbol) = self.symbol_named(at) {
            let declaration = self.checker.sym(symbol).value_declaration;
            let is_given = declaration.kind(ast) == SyntaxKind::Parameter
                && within
                    .first()
                    .is_some_and(|&(guard, _)| declaration.parent(ast) == guard)
                && !self.checker.is_symbol_assigned(symbol);
            if is_given {
                return false;
            }
        }
        let read = (at.kind(ast) == SyntaxKind::PropertyAccessExpression)
            .then(|| self.place_read(at))
            .and_then(|place| match place {
                Place::Member(name) => Some(name),
                _ => None,
            });
        let Some(ty) = self.type_of(key) else {
            return true;
        };
        let texts = self.writers.texts_stored.clone();
        texts.into_iter().any(|(place, stored)| {
            let is_there = read.is_none() || place.is_none() || place == read;
            is_there && !self.is_of(stored, ty)
        })
    }

    /// Whether `node`, which is run as `made` is, may run something of it before each of its
    /// members is given its value: it names `this`, or `super`, but to give a member a value or to
    /// run the constructor of its base; or, of what is static, the class, or runs a function.
    fn leaks(&mut self, node: Node, made: Made) -> bool {
        let ast = self.ast;
        let around = node.parent(ast);
        match node.kind(ast) {
            SyntaxKind::ThisKeyword => {
                let is_given = around.kind(ast) == SyntaxKind::PropertyAccessExpression
                    && !self.implicit().has_setters()
                    && {
                        let write = around.parent(ast);
                        write.kind(ast) == SyntaxKind::BinaryExpression
                            && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                            && write.left(ast) == around
                    };
                !is_given
            }
            SyntaxKind::SuperKeyword => around.kind(ast) != SyntaxKind::CallExpression,
            SyntaxKind::Identifier if made.is_static => self.symbol_named(node) == Some(made.class),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression if made.is_static => {
                !self.doings_of_call(node).is_empty()
            }
            _ => false,
        }
    }
}

/// What is made where a node is run: an instance of a class, or what is static of it.
#[derive(Clone, Copy)]
struct Made {
    class: SymbolId,
    is_static: bool,
}

/// Whether what `callee`, a function or a method, is read of is a name, `this` or a member of one:
/// nothing is run to read it but a getter.
pub(super) fn is_plain_callee(ast: &Ast, callee: Node) -> bool {
    let mut at = skip_parentheses(ast, callee);
    while at.kind(ast) == SyntaxKind::PropertyAccessExpression {
        at = past_casts(ast, at.expression(ast));
    }
    matches!(
        at.kind(ast),
        SyntaxKind::Identifier | SyntaxKind::ThisKeyword
    )
}
