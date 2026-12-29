//! What the program's calls give for a type parameter (row
//! `object-assign-held-instance`, O-582): `Object.assign({}, t)` of a `t: T`
//! is typed with all that `T` has, and a call `g(new P())` makes it a `P`,
//! whose methods the copy lacks. Read from the calls the check resolved; a
//! function that is passed on as a value is called by none of them.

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

use std::rc::Rc;

use indexmap::IndexSet;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use crate::ast::Ast;
use crate::prelude::{Checker, MapperId, Node, SignatureId, SyntaxKind, TypeId};

/// The mappers of a call, from the declared signature's instantiation out to
/// the call's own.
type Call = Rc<[MapperId]>;

/// By a type parameter, the calls of the caller's sources that give a type
/// for it, in their order: of those that give all the same, the first.
#[derive(Default)]
pub(super) struct Instantiations {
    calls: FxHashMap<TypeId, Vec<Call>>,
    seen: FxHashSet<(SignatureId, Vec<TypeId>)>,
}

impl Instantiations {
    /// Those of the calls in the sources `roots`.
    pub(super) fn of(checker: &mut Checker<'_>, ast: &Ast, roots: &[Node]) -> Self {
        let mut found = Self::default();
        for &root in roots {
            let mut calls = Vec::new();
            // An explicit stack: a source nests as deep as the parser allows.
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
                if matches!(
                    node.kind(ast),
                    SyntaxKind::CallExpression | SyntaxKind::NewExpression
                ) {
                    calls.push(node);
                }
            }
            calls.sort_unstable_by_key(|call| (call.pos(ast), call.end(ast)));
            for call in calls {
                let facts = checker.typed_facts().expression(call);
                if let Some(signature) = facts.and_then(|facts| facts.signature) {
                    found.record(checker, signature);
                }
            }
        }
        found
    }

    /// Records the call resolved to `signature` for each type parameter of the
    /// declared signature it instantiates, by way of each one between them (a
    /// method's of an instance of a generic class).
    fn record(&mut self, checker: &mut Checker<'_>, signature: SignatureId) {
        let mut mappers = Vec::new();
        let mut declared = signature;
        while checker.sig(declared).target.is_some() {
            mappers.push(checker.sig(declared).mapper);
            declared = checker.sig(declared).target;
        }
        mappers.reverse();
        let call: Call = mappers.into();
        let parameters = checker.sig(declared).type_parameters.to_vec();
        let mut given = Vec::with_capacity(parameters.len());
        for &parameter in &parameters {
            given.push(given_by(checker, &call, parameter));
        }
        // (A class's type arguments too tell two calls of its method apart.)
        if call.is_empty() || call.len() == 1 && !self.seen.insert((declared, given.clone())) {
            return;
        }
        for (parameter, given) in parameters.into_iter().zip(given) {
            if given != parameter {
                self.calls.entry(parameter).or_default().push(call.clone());
            }
        }
    }

    /// What each of `types` is in the calls that give a type for the type
    /// parameter `parameter`, once for the calls in which all are the same.
    pub(super) fn given_for(
        &self,
        checker: &mut Checker<'_>,
        parameter: TypeId,
        types: &[TypeId],
    ) -> IndexSet<Vec<TypeId>, FxBuildHasher> {
        let mut found = IndexSet::default();
        for call in self.calls.get(&parameter).into_iter().flatten() {
            let given = types.iter().map(|&ty| given_by(checker, call, ty));
            found.insert(given.collect());
        }
        found
    }
}

/// The type `ty` of a generic function's declaration in the call `call`.
fn given_by(checker: &mut Checker<'_>, call: &[MapperId], ty: TypeId) -> TypeId {
    checker.begin_query();
    call.iter()
        .fold(ty, |given, &mapper| checker.instantiate_type(given, mapper))
}
