//! The generic function values whose type arguments cannot reach them (row
//! `generic-value-conversions`, the operator's O-141, D-314; INT-048,
//! D-325): one rule of the layer after the check (D-231), which only adds
//! its errors (STC0036) in `submilli` mode, and the reading of a generic
//! value's conversion that the lowering shares with it.
//!
//! The runtime passes a generic function its type arguments at each call
//! and tests them (`InstantiateFunction`, `CallClosure.type_args`): where
//! a generic function value reaches a call that has none to pass, the
//! function runs with poisoned ones (upstream's back end), and a body that
//! tests one of its type parameters throws. TypeScript accepts such
//! programs; until upstream runs them as erased instances (SUB-2406,
//! INT-047), the forms the row names are rejected here, each with its
//! repair:
//!
//! - **G1**, a generic function inside a value (an object's property or
//!   method, an array's element, a union's member, a function's parameter
//!   or result, a type argument) where the type that receives the value
//!   holds a function type of no type parameters there;
//! - **G2**, a generic function at a generic function type whose type
//!   parameters differ by position (count, order or bounds), at the
//!   value's root or inside it;
//! - **G3**, a generic method that overrides a method of no type
//!   parameters;
//! - **G4**, a generic function or method at a type of several call
//!   signatures of no type parameters (an interface's overloads, an
//!   intersection of function types), or a generic method that implements
//!   an interface's method of no type parameters;
//! - a call in an optional chain of a value of a generic function type
//!   (the contract's chain call has no type arguments);
//! - a call of a value of a union type with a generic member (the
//!   runtime cannot tell which member to pass them to), but a conditional
//!   that chooses between functions in the call itself, which the
//!   lowering instantiates in its generic branch;
//! - a generic iterator the host reads: a spread or an array pattern of a
//!   value whose `[Symbol.iterator]` is generic.
//!
//! What the runtime runs exactly is no part of the rule: a generic value
//! converted at its root to a plain function type (`InstantiateFunction`
//! at TypeScript's own type arguments, INT-038), to an interface of one
//! call signature, to a union of function types (at the member TypeScript
//! relates it to), or at a generic type of its own type parameters by
//! position, which [`root_conversion`] reads for the rule and the lowering
//! alike.
//!
//! Where a value flows is TypeScript's ([`slot_type`]): the expression's
//! contextual type (an argument's parameter, an annotated initializer, an
//! assignment's target, a return, a default, a cast's type), or the type
//! of what holds it, which TypeScript wrote from it and may have reduced
//! to another. The walk of a value's type against that slot ([`Walk`])
//! pairs what TypeScript's relation pairs: properties by name, index
//! signatures, call signatures' parameters (the receiving side's, which
//! the value's function receives) and results, type arguments of one
//! generic type by their variances, union members with the member the
//! relation relates them to. It decides nothing of assignability, which
//! the checker decided (a flow it rejected is its error's); it finds the
//! row's pairs. Each pair explored in full is kept for every later flow,
//! a pair whose recursion identity recurs on the path as the checker's
//! `isDeeplyNestedType` stops it is taken as related, and the program's
//! walks share one budget (`MAX_DEPTH`, `MAX_NESTING`, `PROGRAM_BUDGET`):
//! a pair past them goes unreported: the lowering refuses a script's
//! generic function type inside another type (INT-049), and a prelude
//! method's type argument is unobservable at the pin (I-234).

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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Diagnostic, Severity};

use crate::ast::Ast;
use crate::prelude::{
    Checker, ContextFlags, Node, ObjectFlags, SignatureId, SignatureKind, SymbolFlags, SymbolId,
    SyntaxKind, TypeData, TypeFlags, TypeId, VarianceFlags, get_containing_function,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, text_of};

/// How deep a walk goes in a type, at most.
const MAX_DEPTH: usize = 64;

/// How many times a type of one recursion identity may recur on a walk's
/// path, by newer instantiations: the checker's `isDeeplyNestedType` (three,
/// its `maxDepth`), past which TypeScript's relation takes the pair as
/// related (`Maybe`) and the walk stops.
const MAX_NESTING: i32 = 3;

/// How many pairs and types (each with what it fans out to) all the walks
/// of one program explore, at most; past it the rule walks nothing more
/// (a pair it misses is the lowering's refusal, INT-049).
const PROGRAM_BUDGET: usize = 1 << 20;

/// The STC0036 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut rule = Rule {
        checker,
        ast,
        walked: FxHashMap::default(),
        clean: FxHashSet::default(),
        holds: FxHashMap::default(),
        budget: PROGRAM_BUDGET,
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if let Some((at, finding)) = rule.finding(node) {
                found.push((
                    get_token_pos_of_node(ast, at, root, false),
                    at.end(ast),
                    finding,
                ));
            }
        }
        found.sort_by_key(|(start, end, _)| (*start, *end));
        for (start, end, finding) in found {
            let (message, help) = rule.message(&finding);
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                span: files.span(root, start, end)?,
                message,
                help,
                notes: Vec::new(),
            });
        }
    }
    Ok(diagnostics)
}

/// A form the row rejects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rejection {
    /// G1: the generic function type `generic` inside the value is
    /// received as the function type `plain`, of no type parameters.
    Nested { generic: TypeId, plain: TypeId },
    /// G2: the generic function type `generic` is received as the generic
    /// function type `other`, whose type parameters differ by position.
    OtherPositions { generic: TypeId, other: TypeId },
    /// G4: the generic function type `generic` is received as `slot`, of
    /// several call signatures.
    Overloads { generic: TypeId, slot: TypeId },
}

/// What the rule found at a node.
#[derive(Clone, Copy, Debug)]
enum Finding {
    /// A value of the type `value` received as `slot`.
    Flow {
        value: TypeId,
        slot: TypeId,
        rejection: Rejection,
    },
    /// G3 (or G2): the generic method `method` overrides the method of its
    /// name of the class `owner`, which differs from it so.
    Override {
        method: Node,
        owner: TypeId,
        mismatch: Mismatch,
    },
    /// G4 (or G2): the generic method `method` implements the method of its
    /// name of the interface `interface`, which differs from it so.
    Implements {
        method: Node,
        interface: TypeId,
        mismatch: Mismatch,
    },
    /// A call in an optional chain of a value of the generic function type
    /// `callee`.
    ChainCall { callee: TypeId },
    /// A call of a value of the union type `callee`, which has the generic
    /// member `generic`.
    UnionCallee { callee: TypeId, generic: TypeId },
    /// The iterator of a value of the type `iterated` is generic, and the
    /// host reads it.
    HostIterator { iterated: TypeId },
}

/// Whether a generic method overrides or implements the method it
/// differs from.
#[derive(Clone, Copy, Debug)]
enum Role {
    Overrides,
    Implements,
}

/// How a generic method differs from the method it overrides or
/// implements.
#[derive(Clone, Copy, Debug)]
enum Mismatch {
    /// That method has no type parameters.
    Plain,
    /// That method's type parameters differ by position.
    OtherPositions,
}

/// How a value of a generic function type flows at its root, as the
/// checker reads the expression ([`root_conversion`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RootConversion {
    /// To no function type (or its own type): passed as it is, or nowhere.
    None,
    /// To `member`, a member of the slot (or the slot), a plain function
    /// type of the one call signature `signature`: instantiated there.
    Instantiate {
        member: TypeId,
        signature: SignatureId,
    },
    /// To `member`, a generic function type of the value's type parameters
    /// by position: passed as it is.
    Same { member: TypeId },
    /// A form the row rejects.
    Rejected(Rejection),
    /// To the union `slot` of function types the value is assignable to
    /// more than one of: no one instance is what the program means.
    Ambiguous { slot: TypeId },
    /// To the function type `slot` the value is not assignable to: the
    /// checker's error (hidden, under a suppression directive, or
    /// reported), no conversion of the tree's.
    Unrelated { slot: TypeId },
}

struct Rule<'c, 'a, 's> {
    checker: &'c mut Checker<'a>,
    ast: &'s Ast,
    /// The finding of each pair a flow's walk started from.
    walked: FxHashMap<(TypeId, TypeId), Option<Rejection>>,
    /// The pairs explored in full with no finding below them, which no
    /// later walk explores again.
    clean: FxHashSet<(TypeId, TypeId)>,
    /// What each type explored in full holds.
    holds: FxHashMap<TypeId, Holds>,
    /// What the program's walks may still explore ([`PROGRAM_BUDGET`]).
    budget: usize,
}

impl Rule<'_, '_, '_> {
    /// The finding at `node`, with the node it is reported at.
    fn finding(&mut self, node: Node) -> Option<(Node, Finding)> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::CallExpression => {
                if let Some(finding) = self.call_finding(node) {
                    return Some((node, finding));
                }
            }
            SyntaxKind::MethodDeclaration if !node.type_parameters(ast).is_empty() => {
                return self
                    .method_finding(node)
                    .map(|finding| (node.name(ast), finding));
            }
            SyntaxKind::SpreadElement => {
                let iterated = self
                    .checker
                    .typed_facts()
                    .expression(node.expression(ast))?
                    .ty;
                return self.host_iterator(iterated).map(|finding| (node, finding));
            }
            SyntaxKind::ArrayBindingPattern => {
                return self.pattern_iterator(node).map(|finding| (node, finding));
            }
            SyntaxKind::ArrayLiteralExpression if is_assignment_pattern(ast, node) => {
                return self.pattern_iterator(node).map(|finding| (node, finding));
            }
            _ => {}
        }
        self.flow_finding(node).map(|finding| (node, finding))
    }

    /// The finding of the value of the expression `node` where it flows.
    fn flow_finding(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        let own = self.checker.typed_facts().expression(node)?.ty;
        // (Parentheses, and the operand of a `satisfies`, flow where the
        // expression around them does, which is classified itself.)
        if node.kind(ast) == SyntaxKind::ParenthesizedExpression || is_satisfies_operand(ast, node)
        {
            return None;
        }
        if is_generic_function_type(self.checker, own) {
            return match root_conversion(self.checker, ast, node) {
                RootConversion::Rejected(rejection) => Some(Finding::Flow {
                    value: own,
                    slot: rejection.slot(),
                    rejection,
                }),
                _ => None,
            };
        }
        if !is_flow_leaf(ast, node) {
            return None;
        }
        self.checker.begin_query();
        // A function literal's type is its symbol's, as the lowering
        // types the closure (`closures`).
        let own = if matches!(
            node.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) {
            let symbol = self.checker.get_symbol_of_declaration(node);
            if symbol.is_nil() {
                own
            } else {
                self.checker.get_type_of_symbol(symbol)
            }
        } else {
            own
        };
        if !self.holds(own).signature {
            return None;
        }
        let slot = slot_type(self.checker, ast, node)?;
        if slot == own || !(self.holds(own).generic || self.holds(slot).generic) {
            return None;
        }
        // A flow the checker rejected is its error's.
        if !self.checker.is_type_assignable_to(own, slot) {
            return None;
        }
        let rejection = self.walk(own, slot)?;
        Some(Finding::Flow {
            value: own,
            slot,
            rejection,
        })
    }

    /// The finding of the walk of a value of `own` received as `slot`,
    /// once per pair: a depth-first walk of the relation's pairs
    /// ([`pairs`]) from them, each pair explored in full with no finding
    /// below it, and reaching back to no pair above it, kept clean for
    /// every later walk; a pair on the path related as it is (TypeScript's
    /// relation assumes it); one deeply nested on both sides (the checker's
    /// `isDeeplyNestedType`, [`MAX_NESTING`]) taken as related, as the
    /// checker takes it, with the pairs above it kept out of `clean`. The
    /// first of the row's pairs found is the finding.
    fn walk(&mut self, own: TypeId, slot: TypeId) -> Option<Rejection> {
        if let Some(found) = self.walked.get(&(own, slot)) {
            return *found;
        }
        let found = self.walk_pairs(own, slot);
        self.walked.insert((own, slot), found);
        found
    }

    fn walk_pairs(&mut self, own: TypeId, slot: TypeId) -> Option<Rejection> {
        let mut frames: Vec<PairFrame> = Vec::new();
        let children = self.pairs_within_budget(own, slot);
        frames.push(PairFrame::new((own, slot), children, 0));
        while let Some(frame) = frames.last_mut() {
            let Some(child) = frame.children.get(frame.next).copied() else {
                let done = frames.pop()?;
                let index = frames.len();
                if !done.truncated && done.reaches >= index {
                    self.clean.insert(done.pair);
                }
                if let Some(parent) = frames.last_mut() {
                    parent.truncated |= done.truncated;
                    parent.reaches = parent.reaches.min(done.reaches);
                }
                continue;
            };
            frame.next = frame.next.saturating_add(1);
            let (value, receiver) = child;
            if value == receiver || self.clean.contains(&child) {
                continue;
            }
            if let Some(on_path) = frames.iter().position(|frame| frame.pair == child) {
                if let Some(frame) = frames.last_mut() {
                    frame.reaches = frame.reaches.min(on_path);
                }
                continue;
            }
            // Both sides deeply nested (the checker's `isDeeplyNestedType`
            // on the path's sources and targets): TypeScript's relation
            // takes the pair as related (`Maybe`), and the walk stops there,
            // a cut that keeps the pairs above it out of `clean`.
            let sources: Vec<TypeId> = frames.iter().map(|frame| frame.pair.0).collect();
            let targets: Vec<TypeId> = frames.iter().map(|frame| frame.pair.1).collect();
            let deeply_nested = self
                .checker
                .is_deeply_nested_type(value, &sources, MAX_NESTING)
                && self
                    .checker
                    .is_deeply_nested_type(receiver, &targets, MAX_NESTING);
            if deeply_nested || frames.len() > MAX_DEPTH || self.budget == 0 {
                if let Some(frame) = frames.last_mut() {
                    frame.truncated = true;
                }
                continue;
            }
            self.budget = self.budget.saturating_sub(1);
            // A generic function inside the value: received as TypeScript
            // relates it there (the root is `root_conversion`'s).
            if is_generic_function_type(self.checker, value) {
                match conversion_at(self.checker, value, receiver) {
                    RootConversion::Instantiate { member, .. } => {
                        return Some(Rejection::Nested {
                            generic: value,
                            plain: member,
                        });
                    }
                    RootConversion::Rejected(rejection) => return Some(rejection),
                    // (A generic function inside the value at a union of
                    // plain function types it fits more than once: G1.)
                    RootConversion::Ambiguous { slot } => {
                        return Some(Rejection::Nested {
                            generic: value,
                            plain: slot,
                        });
                    }
                    RootConversion::None
                    | RootConversion::Unrelated { .. }
                    | RootConversion::Same { .. } => {
                        self.clean.insert(child);
                        continue;
                    }
                }
            }
            let children = self.pairs_within_budget(value, receiver);
            let index = frames.len();
            frames.push(PairFrame {
                pair: child,
                children,
                next: 0,
                reaches: index,
                truncated: false,
            });
        }
        None
    }

    /// The pairs below `value` received as `receiver` ([`pairs`]), each
    /// counted against the program's budget.
    fn pairs_within_budget(&mut self, value: TypeId, receiver: TypeId) -> Vec<(TypeId, TypeId)> {
        if self.budget == 0 {
            return Vec::new();
        }
        let found = pairs(self.checker, self.ast, value, receiver);
        self.budget = self.budget.saturating_sub(found.len());
        found
    }

    /// What `t` holds within [`MAX_DEPTH`] levels (its call signatures'
    /// parameters and results, its properties, index signatures, union
    /// members, type arguments, a type parameter's constraint): a value of
    /// no call signature, or a flow of two types of no generic one, has no
    /// pair to find. A depth-first walk, each type explored in full kept
    /// for every later one, as [`Self::walk`]'s pairs are.
    fn holds(&mut self, t: TypeId) -> Holds {
        if let Some(holds) = self.holds.get(&t) {
            return *holds;
        }
        let mut frames: Vec<HoldsFrame> = Vec::new();
        let root = self.holds_frame(t, 0);
        frames.push(root);
        let mut result = Holds::default();
        while let Some(frame) = frames.last_mut() {
            // A generic signature found: every type on the path holds one.
            if frame.holds.generic {
                for frame in &frames {
                    self.holds.insert(
                        frame.t,
                        Holds {
                            signature: true,
                            generic: true,
                        },
                    );
                }
                return Holds {
                    signature: true,
                    generic: true,
                };
            }
            let Some(child) = frame.children.get(frame.next).copied() else {
                let Some(done) = frames.pop() else {
                    break;
                };
                let index = frames.len();
                if done.complete(index) || frames.is_empty() {
                    self.holds.insert(done.t, done.holds);
                }
                match frames.last_mut() {
                    Some(parent) => parent.absorb(&done),
                    None => result = done.holds,
                }
                continue;
            };
            frame.next = frame.next.saturating_add(1);
            if let Some(known) = self.holds.get(&child).copied() {
                frame.holds.merge(known);
                continue;
            }
            if let Some(on_path) = frames.iter().position(|frame| frame.t == child) {
                if let Some(frame) = frames.last_mut() {
                    frame.reaches = frame.reaches.min(on_path);
                }
                continue;
            }
            let path: Vec<TypeId> = frames.iter().map(|frame| frame.t).collect();
            let deeply_nested = self
                .checker
                .is_deeply_nested_type(child, &path, MAX_NESTING);
            if deeply_nested || frames.len() > MAX_DEPTH || self.budget == 0 {
                if let Some(frame) = frames.last_mut() {
                    frame.truncated = true;
                }
                continue;
            }
            self.budget = self.budget.saturating_sub(1);
            let index = frames.len();
            let next = self.holds_frame(child, index);
            frames.push(next);
        }
        result
    }

    /// The frame of [`Self::holds`]'s walk for `t` at the path's `index`.
    fn holds_frame(&mut self, t: TypeId, index: usize) -> HoldsFrame {
        let mut holds = Holds::default();
        let children = type_children(self.checker, t, &mut holds);
        self.budget = self.budget.saturating_sub(children.len());
        HoldsFrame {
            t,
            children,
            next: 0,
            holds,
            reaches: index,
            truncated: false,
        }
    }

    /// The finding of the call `node`: a call in an optional chain of a
    /// value of a generic function type, or a call of a value of a union
    /// type with a generic member.
    fn call_finding(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, node.expression(ast));
        if crate::ast::is_optional_chain(ast, node) && !self.is_method(callee) {
            let ty = self.checker.typed_facts().expression(callee)?.ty;
            let ty = self.checker.get_non_nullable_type(ty);
            let generic = self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .iter()
                .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty());
            return generic.then_some(Finding::ChainCall { callee: ty });
        }
        if self.is_method(callee) {
            return None;
        }
        let leaf = self.union_callee(callee)?;
        let callee = self.checker.typed_facts().expression(leaf)?.ty;
        let generic = generic_member(self.checker, callee)?;
        Some(Finding::UnionCallee { callee, generic })
    }

    /// Whether the callee `callee` names a method, which a chain calls with
    /// its type arguments (the contract's `MethodCall` part).
    fn is_method(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        if !matches!(
            callee.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return false;
        }
        let Some(symbol) = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol)
        else {
            return false;
        };
        // (A member of a union's receivers is a synthetic property of its
        // members' declarations.)
        let member = self.checker.sym(symbol);
        member.flags.intersects(SymbolFlags::METHOD)
            || (!member.declarations.is_empty()
                && member.declarations.iter().all(|declaration| {
                    matches!(
                        declaration.kind(ast),
                        SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature
                    )
                }))
    }

    /// The part of the callee `callee` that is a value of a union type
    /// with a generic member: the callee, or a branch of a conditional
    /// that chooses between functions in the call (which the lowering
    /// instantiates where a branch is generic, `callee_parts`).
    fn union_callee(&mut self, callee: Node) -> Option<Node> {
        let ast = self.ast;
        let mut pending = vec![callee];
        while let Some(part) = pending.pop() {
            let part = skip_parentheses(ast, part);
            if part.kind(ast) == SyntaxKind::ConditionalExpression {
                pending.push(part.when_false(ast));
                pending.push(part.when_true(ast));
                continue;
            }
            let Some(facts) = self.checker.typed_facts().expression(part).copied() else {
                continue;
            };
            if generic_member(self.checker, facts.ty).is_some() {
                return Some(part);
            }
        }
        None
    }

    /// G3 or G4 at the generic method `method` of a class: the method of
    /// its name that it overrides (of the base class, or of the base
    /// constructor for a static one), or that it implements, has no type
    /// parameters.
    fn method_finding(&mut self, method: Node) -> Option<Finding> {
        let ast = self.ast;
        let class = method.parent(ast);
        if !matches!(
            class.kind(ast),
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
        ) {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(method);
        if symbol.is_nil() {
            return None;
        }
        let name = self.checker.sym(symbol).name.clone();
        let class_symbol = self.checker.get_symbol_of_declaration(class);
        if class_symbol.is_nil() {
            return None;
        }
        let instance = self.checker.get_declared_type_of_symbol(class_symbol);
        let bases: Vec<TypeId> = if crate::ast::is_static(ast, method) {
            let base = self.checker.get_base_constructor_type_of_class(instance);
            if base.is_nil() {
                Vec::new()
            } else {
                vec![base]
            }
        } else {
            self.checker.get_base_types(instance)
        };
        for owner in bases {
            if let Some(mismatch) = self.mismatch(owner, &name, method) {
                return Some(Finding::Override {
                    method,
                    owner,
                    mismatch,
                });
            }
        }
        if crate::ast::is_static(ast, method) {
            return None;
        }
        for element in crate::ast::get_heritage_elements(ast, class, SyntaxKind::ImplementsKeyword)
        {
            let interface = self.checker.get_type_from_type_node(element);
            if let Some(mismatch) = self.mismatch(interface, &name, method) {
                return Some(Finding::Implements {
                    method,
                    interface,
                    mismatch,
                });
            }
        }
        None
    }

    /// How the generic method `method` differs from `owner`'s member of
    /// the name `name`, which it overrides or implements: the member's
    /// call signatures have no type parameters (G3, G4), or its one generic
    /// signature has others by position (G2, [`same_positions`]).
    fn mismatch(
        &mut self,
        owner: TypeId,
        name: &crate::prelude::Name,
        method: Node,
    ) -> Option<Mismatch> {
        if owner.is_nil() {
            return None;
        }
        // (The owner's own members, not its apparent type's: an
        // interface's or a class's, not `Object`'s, which TypeScript's
        // check of an `implements` does not read either.)
        // (`getPropertyOfType` falls back to `Object`'s members: its
        // properties are the owner's own and inherited ones.)
        let member = self
            .checker
            .get_properties_of_type(owner)
            .iter()
            .copied()
            .find(|property| self.checker.sym(*property).name == *name)?;
        let ty = self.checker.get_type_of_symbol(member);
        let ty = self.checker.get_non_nullable_type(ty);
        let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
        if signatures.is_empty() {
            return None;
        }
        if signatures
            .iter()
            .all(|signature| self.checker.sig(*signature).type_parameters.is_empty())
        {
            return Some(Mismatch::Plain);
        }
        let [target] = signatures.as_ref() else {
            return None;
        };
        let source = self.checker.get_signature_from_declaration(method);
        (!same_positions(self.checker, source, *target)).then_some(Mismatch::OtherPositions)
    }

    /// The finding of an array pattern `pattern` (a binding or an
    /// assignment's): the value it takes apart is iterated by the host.
    fn pattern_iterator(&mut self, pattern: Node) -> Option<Finding> {
        let ast = self.ast;
        let parent = pattern.parent(ast);
        let iterated = match parent.kind(ast) {
            // (What a declaration's pattern takes apart: its declared or
            // inferred type, a parameter's or a nested element's too,
            // `getTypeForBindingElementParent`.)
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement
                if parent.name(ast) == pattern =>
            {
                self.checker
                    .get_type_for_binding_element_parent(parent, crate::prelude::CheckMode::NORMAL)
            }
            SyntaxKind::BinaryExpression if parent.left(ast) == pattern => {
                self.checker.typed_facts().expression(parent.right(ast))?.ty
            }
            _ => return None,
        };
        if iterated.is_nil() {
            return None;
        }
        self.host_iterator(iterated)
    }

    /// The finding of the value `iterated`, which the host iterates: its
    /// type's `[Symbol.iterator]` has a call signature with type
    /// parameters.
    fn host_iterator(&mut self, ty: TypeId) -> Option<Finding> {
        let apparent = self.checker.get_apparent_type(ty);
        let name = self
            .checker
            .get_property_name_for_known_symbol_name("iterator");
        // (A name no declaration has is no member: looked up, not interned.)
        let name = self.ast.names.find(&name)?;
        let member = self.checker.get_property_of_type(apparent, &name);
        if member.is_nil() {
            return None;
        }
        let member_ty = self.checker.get_type_of_symbol(member);
        let generic = self
            .checker
            .get_signatures_of_type(member_ty, SignatureKind::CALL)
            .iter()
            .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty());
        generic.then_some(Finding::HostIterator { iterated: ty })
    }

    /// The message and help of `finding`.
    fn message(&mut self, finding: &Finding) -> (String, Vec<String>) {
        match *finding {
            Finding::Flow {
                value,
                slot,
                rejection,
            } => self.flow_message(value, slot, rejection),
            Finding::Override {
                method,
                owner,
                mismatch,
            } => {
                let owner = self.owner_name(owner);
                self.method_message(method, &owner, Role::Overrides, mismatch)
            }
            Finding::Implements {
                method,
                interface,
                mismatch,
            } => {
                let interface = self.owner_name(interface);
                self.method_message(method, &interface, Role::Implements, mismatch)
            }
            Finding::ChainCall { callee } => {
                let callee = self.checker.type_to_string(callee);
                (
                    format!("a call in an optional chain of a value of the generic function type `{callee}`"),
                    vec![
                        "an optional chain calls a function value with no type arguments, and the runtime gives a generic function its type arguments at each call".to_string(),
                        "call the value outside the chain, where it is no `undefined` (after a test of it, or with `!`), which passes the call's type arguments".to_string(),
                    ],
                )
            }
            Finding::UnionCallee { callee, generic } => {
                let callee = self.checker.type_to_string(callee);
                let generic = self.checker.type_to_string(generic);
                (
                    format!(
                        "a call of a value of the union type `{callee}`, which has the generic member `{generic}`"
                    ),
                    vec![
                        "the runtime cannot pass the call's type arguments to whichever function the value holds".to_string(),
                        "choose between the functions in the call itself, `(flag ? f : g)(x)`, which instantiates the generic one there, or call each function where it is known".to_string(),
                    ],
                )
            }
            Finding::HostIterator { iterated } => {
                let iterated = self.checker.type_to_string(iterated);
                (
                    format!("the iterator of a value of the type `{iterated}` is generic"),
                    vec![
                        "a spread or an array pattern iterates the value with no type arguments, and the runtime gives a generic method its type arguments at each call".to_string(),
                        "declare `[Symbol.iterator]` without type parameters".to_string(),
                    ],
                )
            }
        }
    }

    /// The message and help of a flow of a value of `value` received as
    /// `slot` that the row rejects.
    fn flow_message(
        &mut self,
        value: TypeId,
        slot: TypeId,
        rejection: Rejection,
    ) -> (String, Vec<String>) {
        let value_text = self.checker.type_to_string(value);
        let slot_text = self.checker.type_to_string(slot);
        match rejection {
            Rejection::Nested { generic, plain } => {
                let generic = self.checker.type_to_string(generic);
                let plain = self.checker.type_to_string(plain);
                (
                    format!(
                        "a value of the type `{value_text}` is used as `{slot_text}`: it holds the generic function type `{generic}` where `{slot_text}` holds `{plain}`, which takes no type arguments"
                    ),
                    vec![
                        "a generic function becomes a function type without type parameters only where it is assigned, passed, returned or cast itself, which fixes its type arguments there; inside an object, an array, a union or a function's parameter or result it keeps its own, and the runtime would call it without them".to_string(),
                        format!(
                            "hold there a function of the type `{plain}` that calls the generic one, which passes it the type arguments its call infers, or declare the place with the generic type `{generic}`"
                        ),
                    ],
                )
            }
            Rejection::OtherPositions { generic, other } => {
                let generic = self.checker.type_to_string(generic);
                let other = self.checker.type_to_string(other);
                (
                    format!(
                        "the generic function type `{generic}` is used as the generic function type `{other}`, whose type parameters differ by position"
                    ),
                    vec![
                        "a generic function takes its type arguments by position: a call through the other type would pass them in its order, count and bounds".to_string(),
                        format!(
                            "declare the place with the type parameters of `{generic}`, in the same order and with the same bounds, or hold there a generic function of the type `{other}` that calls this one with its own type arguments"
                        ),
                    ],
                )
            }
            Rejection::Overloads { generic, slot } => {
                let generic = self.checker.type_to_string(generic);
                let slot = self.checker.type_to_string(slot);
                (
                    format!(
                        "the generic function type `{generic}` is used as `{slot}`, which has several call signatures"
                    ),
                    vec![
                        "TypeScript instantiates the generic function once for each signature, and one function value cannot hold the instances".to_string(),
                        format!(
                            "declare the place with the generic function's own type `{generic}`, or with one call signature; where the signatures are a parameter's of a method of a union (`(xs: A[] | B[]).map`), pass a function whose parameters take every signature's arguments and that calls the generic one"
                        ),
                    ],
                )
            }
        }
    }

    /// The name a class or an interface `owner` is written by in a message:
    /// its symbol's (`Base`, not the `typeof Base` of a static member's
    /// owner), or its text where it has none.
    fn owner_name(&mut self, owner: TypeId) -> String {
        let symbol = self.checker.ty(owner).symbol;
        if symbol.is_nil() {
            return self.checker.type_to_string(owner);
        }
        text_of(self.ast.names.text(&self.checker.sym(symbol).name))
    }

    /// The message and help of a generic method `method` that differs so
    /// from `owner`'s method of its name, which it overrides or implements.
    fn method_message(
        &mut self,
        method: Node,
        owner: &str,
        role: Role,
        mismatch: Mismatch,
    ) -> (String, Vec<String>) {
        let name = self.method_name(method);
        let other = match role {
            Role::Overrides => format!("the method it overrides, `{owner}.{name}`"),
            Role::Implements => format!("`{owner}.{name}`, which it implements"),
        };
        let why = format!(
            "a call through `{owner}` passes the type arguments of `{owner}.{name}`, and the runtime gives a generic method its type arguments at each call, by position"
        );
        match mismatch {
            Mismatch::Plain => (
                format!("method `{name}` declares type parameters, but {other}, does not"),
                vec![
                    why,
                    format!(
                        "declare the same type parameters on `{owner}.{name}`, or declare this method without them, with the types it takes"
                    ),
                ],
            ),
            Mismatch::OtherPositions => (
                format!(
                    "the type parameters of method `{name}` differ by position from those of {other}"
                ),
                vec![
                    why,
                    format!(
                        "declare this method with the type parameters of `{owner}.{name}`, in the same order and with the same bounds"
                    ),
                ],
            ),
        }
    }

    /// The name of the method declaration `method`, as written.
    fn method_name(&self, method: Node) -> String {
        let name = method.name(self.ast);
        if name.is_nil() {
            return String::new();
        }
        text_of(&get_text_of_node(self.ast, name))
    }
}

/// A pair on the path of [`Rule::walk`].
struct PairFrame {
    pair: (TypeId, TypeId),
    children: Vec<(TypeId, TypeId)>,
    next: usize,
    /// The lowest index of the path that the pair's walk reached back to.
    reaches: usize,
    /// Whether a bound cut the pair's walk short.
    truncated: bool,
}

impl PairFrame {
    fn new(pair: (TypeId, TypeId), children: Vec<(TypeId, TypeId)>, index: usize) -> Self {
        PairFrame {
            pair,
            children,
            next: 0,
            reaches: index,
            truncated: false,
        }
    }
}

/// A type on the path of [`Rule::holds`].
struct HoldsFrame {
    t: TypeId,
    children: Vec<TypeId>,
    next: usize,
    holds: Holds,
    reaches: usize,
    truncated: bool,
}

impl HoldsFrame {
    /// Whether the type's walk, at the path's `index`, is complete: no
    /// bound cut it, and it reached back to no type above it.
    fn complete(&self, index: usize) -> bool {
        !self.truncated && self.reaches >= index
    }

    /// What a child's walk `done` found, taken into this one.
    fn absorb(&mut self, done: &HoldsFrame) {
        self.holds.merge(done.holds);
        self.truncated |= done.truncated;
        self.reaches = self.reaches.min(done.reaches);
    }
}

/// The pairs the relation relates below a value of `value` received
/// as `receiver`, each as (the type a value comes from, the type that
/// receives it).
fn pairs(
    checker: &mut Checker<'_>,
    ast: &Ast,
    value: TypeId,
    receiver: TypeId,
) -> Vec<(TypeId, TypeId)> {
    let value_flags = checker.ty(value).flags;
    let receiver_flags = checker.ty(receiver).flags;
    // A union's every member is received.
    if value_flags.intersects(TypeFlags::UNION) {
        return union_members(checker, value)
            .into_iter()
            .map(|member| (member, receiver))
            .collect();
    }
    // A value received by a union is related to its first member it is
    // assignable to, in the union's order (`typeRelatedToSomeType`).
    if receiver_flags.intersects(TypeFlags::UNION) {
        let members = union_members(checker, receiver);
        if members.contains(&value) {
            return Vec::new();
        }
        return members
            .into_iter()
            .find(|member| checker.is_type_assignable_to(value, *member))
            .map(|member| vec![(value, member)])
            .unwrap_or_default();
    }
    // A type parameter's value is received through its constraint.
    if value_flags.intersects(TypeFlags::TYPE_PARAMETER) {
        let constraint = checker.get_base_constraint_of_type(value);
        return if constraint.is_nil() {
            Vec::new()
        } else {
            vec![(constraint, receiver)]
        };
    }
    if !value_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
        || !receiver_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
    {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    // Two references to one generic type: their type arguments, by
    // their variances (`structuredTypeRelatedTo`).
    if let (Some(target), Some(receiver_target)) = (
        reference_target(checker, value),
        reference_target(checker, receiver),
    ) && target == receiver_target
        && !checker.is_tuple_type(value)
    {
        let variances = checker.get_variances(target);
        let arguments = checker.get_type_arguments(value);
        let receiver_arguments = checker.get_type_arguments(receiver);
        for ((variance, argument), receiver_argument) in variances
            .iter()
            .zip(arguments.iter())
            .zip(receiver_arguments.iter())
        {
            let variance = *variance & VarianceFlags::VARIANCE_MASK;
            if variance == VarianceFlags::INDEPENDENT {
                continue;
            }
            if variance != VarianceFlags::CONTRAVARIANT {
                pairs.push((*argument, *receiver_argument));
            }
            if variance != VarianceFlags::COVARIANT {
                pairs.push((*receiver_argument, *argument));
            }
        }
        return pairs;
    }
    let value_apparent = checker.get_apparent_type(value);
    let receiver_apparent = checker.get_apparent_type(receiver);
    // Call signatures: the receiver's parameters are what the value's
    // function receives; its result what it gives.
    let value_signatures = checker.get_signatures_of_type(value_apparent, SignatureKind::CALL);
    let receiver_signatures =
        checker.get_signatures_of_type(receiver_apparent, SignatureKind::CALL);
    if let [value_signature] = value_signatures.as_ref() {
        for receiver_signature in receiver_signatures.iter() {
            let count = checker
                .get_parameter_count(*receiver_signature)
                .max(checker.get_parameter_count(*value_signature));
            for position in 0..count {
                let received = checker.get_type_at_position(*receiver_signature, position);
                let parameter = checker.get_type_at_position(*value_signature, position);
                pairs.push((received, parameter));
            }
            pairs.push((
                checker.get_return_type_of_signature(*value_signature),
                checker.get_return_type_of_signature(*receiver_signature),
            ));
        }
    }
    // Properties by name.
    for property in checker.get_properties_of_type(receiver_apparent).iter() {
        let name = checker.sym(*property).name.clone();
        let own = checker.get_property_of_type(value_apparent, &name);
        if own.is_nil() {
            continue;
        }
        pairs.push((
            checker.get_type_of_symbol(own),
            checker.get_type_of_symbol(*property),
        ));
    }
    // Index signatures (`typeRelatedToIndexInfo`): the value's index
    // signature that applies to the key, or where it has none its
    // properties whose names the key takes (`membersRelatedToIndexer`).
    for index in checker.get_index_infos_of_type(receiver_apparent).iter() {
        let (key, received) = {
            let info = checker.index_info(*index);
            (info.key_type, info.value_type)
        };
        let own = checker.get_applicable_index_info(value_apparent, key);
        if own.is_some() {
            pairs.push((checker.index_info(own).value_type, received));
            continue;
        }
        let numeric = key == checker.number_type;
        for property in checker.get_properties_of_type(value_apparent).iter() {
            let name = text_of(ast.names.text(&checker.sym(*property).name));
            let applies = if numeric {
                crate::checker::is_numeric_literal_name(&name)
            } else {
                key == checker.string_type && !name.starts_with("__@")
            };
            if applies {
                pairs.push((checker.get_type_of_symbol(*property), received));
            }
        }
    }
    pairs
}

/// How a value of the generic function type `own` flows into `slot`, as
/// the relation reads it (`compareSignaturesRelated`): its one call
/// signature (of `slot`, or of the callable member of a union that the
/// relation relates the value to) is the target's.
fn conversion_at(checker: &mut Checker<'_>, own: TypeId, slot: TypeId) -> RootConversion {
    if own == slot {
        return RootConversion::None;
    }
    let members = if checker.ty(slot).flags.intersects(TypeFlags::UNION) {
        union_members(checker, slot)
    } else {
        vec![slot]
    };
    if members.contains(&own) {
        return RootConversion::None;
    }
    let mut callable = Vec::new();
    for member in members {
        let apparent = checker.get_apparent_type(member);
        let signatures = checker.get_signatures_of_type(apparent, SignatureKind::CALL);
        if !signatures.is_empty() {
            callable.push((member, signatures));
        }
    }
    // The member the value is converted to: the only callable one, or the
    // one callable member the value is assignable to; none where it is
    // assignable to none (the checker's error). Where it is assignable to
    // several, TypeScript's relation holds by each, and no one instance is
    // what the program means: the union's order (the first member,
    // `typeRelatedToSomeType`) is no fact of the program (review round 2).
    let chosen = match callable.as_slice() {
        [] => return RootConversion::None,
        [only] => only.clone(),
        _ => {
            let mut fitting = callable
                .into_iter()
                .filter(|(member, _)| checker.is_type_assignable_to(own, *member));
            match (fitting.next(), fitting.next()) {
                (Some(one), None) => one,
                (None, _) => return RootConversion::Unrelated { slot },
                (Some(_), Some(_)) => return RootConversion::Ambiguous { slot },
            }
        }
    };
    let (member, signatures) = chosen;
    let [target] = signatures.as_ref() else {
        return RootConversion::Rejected(Rejection::Overloads {
            generic: own,
            slot: member,
        });
    };
    let target = *target;
    if checker.sig(target).type_parameters.is_empty() {
        return RootConversion::Instantiate {
            member,
            signature: target,
        };
    }
    let Some(source) = sole_generic_signature(checker, own) else {
        return RootConversion::None;
    };
    if same_positions(checker, source, target) {
        RootConversion::Same { member }
    } else {
        RootConversion::Rejected(Rejection::OtherPositions {
            generic: own,
            other: member,
        })
    }
}

/// How the value of the expression `node`, of a generic function type,
/// flows where it is ([`slot_type`]).
pub(crate) fn root_conversion(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> RootConversion {
    checker.begin_query();
    let Some(own) = checker.typed_facts().expression(node).map(|facts| facts.ty) else {
        return RootConversion::None;
    };
    let Some(slot) = slot_type(checker, ast, node) else {
        return RootConversion::None;
    };
    let conversion = conversion_at(checker, own, slot);
    // A flow the checker rejected is its error's, no form of the row's.
    if matches!(conversion, RootConversion::Rejected(_))
        && !checker.is_type_assignable_to(own, slot)
    {
        return RootConversion::Unrelated { slot };
    }
    conversion
}

impl Rejection {
    /// The type that receives the generic function the rejection names.
    pub(crate) fn slot(self) -> TypeId {
        match self {
            Rejection::Nested { plain, .. } => plain,
            Rejection::OtherPositions { other, .. } => other,
            Rejection::Overloads { slot, .. } => slot,
        }
    }
}

/// Whether a value of the generic signature `source` runs at the generic
/// signature `target` as it is: the runtime passes a call's type arguments
/// by position, so `source`'s type parameters must be `target`'s by
/// position, of the same count and bounds (`compareTypeParametersIdentical`),
/// and `source` instantiated at `target`'s type parameters, in order, must
/// be assignable to `target` instantiated at its own (TypeScript's
/// relation of the two then holds by position, whatever its inference maps
/// a type parameter that no parameter or result names to).
pub(crate) fn same_positions(
    checker: &mut Checker<'_>,
    source: SignatureId,
    target: SignatureId,
) -> bool {
    let source_parameters = checker.sig(source).type_parameters.to_vec();
    let target_parameters = checker.sig(target).type_parameters.to_vec();
    if !checker.compare_type_parameters_identical(&source_parameters, &target_parameters) {
        return false;
    }
    let by_position = checker.get_signature_instantiation(source, &target_parameters, &[], 0);
    let own = checker.get_signature_instantiation(target, &target_parameters, &[], 0);
    let by_position = checker.get_or_create_type_from_signature(by_position);
    let own = checker.get_or_create_type_from_signature(own);
    checker.is_type_assignable_to(by_position, own)
}

/// The one call signature, with type parameters, of the checker's type `t`.
fn sole_generic_signature(checker: &mut Checker<'_>, t: TypeId) -> Option<SignatureId> {
    match checker
        .get_signatures_of_type(t, SignatureKind::CALL)
        .as_ref()
    {
        [signature] if !checker.sig(*signature).type_parameters.is_empty() => Some(*signature),
        _ => None,
    }
}

/// Whether the checker's type `t` is a generic function type: an object
/// type of one call signature with type parameters, and nothing else (no
/// member, index or construct signature), as the lowering writes one
/// (`lowering::structures`).
pub(crate) fn is_generic_function_type(checker: &mut Checker<'_>, t: TypeId) -> bool {
    if !checker.ty(t).flags.intersects(TypeFlags::OBJECT) {
        return false;
    }
    if !checker
        .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
        .is_empty()
        || !checker.get_properties_of_type(t).is_empty()
        || !checker.get_index_infos_of_type(t).is_empty()
    {
        return false;
    }
    sole_generic_signature(checker, t).is_some()
}

/// A member of the union type `t` that is a generic function type, where
/// `t` (its apparent type) is a union.
fn generic_member(checker: &mut Checker<'_>, t: TypeId) -> Option<TypeId> {
    let apparent = checker.get_apparent_type(t);
    if !checker.ty(apparent).flags.intersects(TypeFlags::UNION) {
        return None;
    }
    union_members(checker, apparent)
        .into_iter()
        .find(|member| is_generic_function_type(checker, *member))
}

/// The members of the union type `t`, in its order.
fn union_members(checker: &Checker<'_>, t: TypeId) -> Vec<TypeId> {
    match &checker.ty(t).data {
        TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
        _ => vec![t],
    }
}

/// The generic type that the reference type `t` instantiates.
fn reference_target(checker: &Checker<'_>, t: TypeId) -> Option<TypeId> {
    checker
        .ty(t)
        .object_flags
        .intersects(ObjectFlags::REFERENCE)
        .then(|| checker.get_target_type(t))
        .filter(|target| *target != t)
}

/// Whether a type holds call signatures, and one with type parameters
/// ([`Rule::holds`]).
#[derive(Clone, Copy, Debug, Default)]
struct Holds {
    signature: bool,
    generic: bool,
}

impl Holds {
    /// What `other` holds, added to this.
    fn merge(&mut self, other: Holds) {
        self.signature |= other.signature;
        self.generic |= other.generic;
    }
}

/// The types [`Rule::holds`] looks into below `t`; records in `holds` a
/// call signature of `t`, and one with type parameters.
fn type_children(checker: &mut Checker<'_>, t: TypeId, holds: &mut Holds) -> Vec<TypeId> {
    let flags = checker.ty(t).flags;
    if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
        return match &checker.ty(t).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => Vec::new(),
        };
    }
    // A type parameter's value is used as its constraint.
    if flags.intersects(TypeFlags::TYPE_PARAMETER) {
        let constraint = checker.get_base_constraint_of_type(t);
        return if constraint.is_nil() {
            Vec::new()
        } else {
            vec![constraint]
        };
    }
    if !flags.intersects(TypeFlags::OBJECT) {
        return Vec::new();
    }
    let mut children = Vec::new();
    if reference_target(checker, t).is_some() {
        children.extend(checker.get_type_arguments(t).iter().copied());
    }
    let apparent = checker.get_apparent_type(t);
    for signature in checker
        .get_signatures_of_type(apparent, SignatureKind::CALL)
        .iter()
    {
        holds.signature = true;
        if !checker.sig(*signature).type_parameters.is_empty() {
            holds.generic = true;
            return Vec::new();
        }
        let count = checker.get_parameter_count(*signature);
        for position in 0..count {
            children.push(checker.get_type_at_position(*signature, position));
        }
        children.push(checker.get_return_type_of_signature(*signature));
    }
    for property in checker.get_properties_of_type(apparent).iter() {
        children.push(checker.get_type_of_symbol(*property));
    }
    for index in checker.get_index_infos_of_type(apparent).iter() {
        children.push(checker.index_info(*index).value_type);
    }
    children
}

/// Whether the expression `node` is a flow the walk relates on its own:
/// not a value made of parts that flow themselves (parentheses, a
/// conditional, `&&`, `||`, `??`, a comma, `!`, an object or an array
/// literal), and not the operand of a `satisfies`, whose value flows on
/// at its own type.
fn is_flow_leaf(ast: &Ast, node: Node) -> bool {
    let composite = match node.kind(ast) {
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::ConditionalExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::ArrayLiteralExpression => true,
        SyntaxKind::BinaryExpression => matches!(
            node.operator_token(ast).kind(ast),
            SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::CommaToken
        ),
        _ => false,
    };
    if composite {
        return false;
    }
    !is_satisfies_operand(ast, node)
}

/// Whether `node` (in parentheses or not) is the operand of a `satisfies`.
fn is_satisfies_operand(ast: &Ast, node: Node) -> bool {
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        parent = parent.parent(ast);
    }
    parent.kind(ast) == SyntaxKind::SatisfiesExpression
}

/// Whether the array literal `node` is the target of a destructuring
/// assignment.
fn is_assignment_pattern(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.left(ast) == node
        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
}

/// `node` out of its parentheses.
fn skip_parentheses(ast: &Ast, mut node: Node) -> Node {
    while node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = node.expression(ast);
    }
    node
}

/// The type of the place the expression `node`'s value flows to, as
/// TypeScript relates it there: its contextual type (an argument's
/// parameter, an annotated initializer, an assignment's target, a return
/// of a function of a declared or contextual result, a default, a cast's
/// type); where it has none, the type of what holds it, which TypeScript
/// wrote from the value's type and may have reduced to another (`c ? load
/// : loadNum` of a plain `loadNum` a generic `load` is a subtype of, by
/// the relation): an array literal's element, an object literal's
/// property, the result of a function whose result TypeScript infers, an
/// unannotated variable. A part of a value of its own (a branch of a
/// conditional, an operand of `&&`, `||`, `??`, `!` or the last of a
/// comma, in parentheses or not) flows to its parent's type: where that
/// is a generic function type, the parent is the value converted, once
/// (`None` here); otherwise to the part's contextual type, or the
/// parent's type. The operand of a `satisfies` flows where the
/// `satisfies` does, which TypeScript types as its operand. `None` where
/// the value flows nowhere (a callee, an operand, a statement).
pub(crate) fn slot_type(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> Option<TypeId> {
    let mut child = node;
    let mut parent = node.parent(ast);
    while matches!(
        parent.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
    ) {
        child = parent;
        parent = parent.parent(ast);
    }
    let contextual = checker.get_contextual_type(child, ContextFlags::NONE);
    if is_part_of(ast, parent, child) {
        let whole = checker.typed_facts().expression(parent)?.ty;
        let own = checker.typed_facts().expression(node)?.ty;
        // A part of the whole's own generic type: the whole is converted.
        // One of another (TypeScript reduced the whole to one of its parts
        // by the subtype relation, `c ? k1 : k2`) is related to the
        // whole's, as any value at a generic slot.
        if is_generic_function_type(checker, whole) {
            return (own != whole).then_some(whole);
        }
        return Some(if contextual.is_some() {
            contextual
        } else {
            whole
        });
    }
    if contextual.is_some() {
        return Some(contextual);
    }
    match parent.kind(ast) {
        SyntaxKind::ArrayLiteralExpression => {
            let array = checker.typed_facts().expression(parent)?.ty;
            if checker.is_tuple_type(array) {
                let position = parent
                    .elements(ast)
                    .iter()
                    .position(|element| element == child)?;
                return checker.get_type_arguments(array).get(position).copied();
            }
            if checker.is_array_type(array) {
                return Some(checker.get_element_type_of_array_type(array));
            }
            None
        }
        // (A binding pattern declares no symbol of its own.)
        SyntaxKind::PropertyAssignment | SyntaxKind::VariableDeclaration
            if parent.initializer(ast) == child =>
        {
            let symbol = checker.get_symbol_of_declaration(parent);
            (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol))
        }
        SyntaxKind::ReturnStatement => {
            result_type_of(checker, get_containing_function(ast, parent))
        }
        SyntaxKind::ArrowFunction if parent.body(ast) == child => result_type_of(checker, parent),
        _ => None,
    }
}

/// The result's type of the function `function`, as the checker reads its
/// signature (inferred from its returns where it declares none).
fn result_type_of(checker: &mut Checker<'_>, function: Node) -> Option<TypeId> {
    if function.is_nil() {
        return None;
    }
    let signature = checker.get_signature_from_declaration(function);
    Some(checker.get_return_type_of_signature(signature))
}

/// Whether `child` is a part of `parent` whose value is the parent's (a
/// branch of a conditional, an operand of `&&`, `||`, `??` or `!`, the
/// last operand of a comma).
pub(crate) fn is_part_of(ast: &Ast, parent: Node, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::ConditionalExpression => parent.condition(ast) != child,
        SyntaxKind::NonNullExpression => true,
        SyntaxKind::BinaryExpression => {
            matches!(
                parent.operator_token(ast).kind(ast),
                SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
            ) || (parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && parent.right(ast) == child)
        }
        _ => false,
    }
}
