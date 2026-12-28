//! Row `shared-contextual-type-parameters` (the operator's O-143, D-381;
//! PRF-017, D-899): a function literal of no type parameters of its own
//! that a generic contextual signature types (`const b: typeof id = (y) =>
//! …`) takes that signature's type parameters themselves
//! (`assignContextualParameterTypes`), the same checker types as the
//! function whose signature it is (`id`, where the literal is inside it)
//! and as every other literal it types (an enclosing `const a: typeof id =
//! (x) => …`). Inside the literal, a type parameter it so shares stands for
//! the literal's own type argument, yet a value of the enclosing function's
//! or literal's instance reaches it under the same type: `(y) => x` returns
//! `a`'s `x` as `b`'s `T`, and `b("s")` is typed `string` and holds `3`.
//! A rule of the layer after the check (D-231), STC0073, at each reference
//! in such a literal's body (or a function nested in it) to a value
//! declared outside it, a name or `this`, whose type holds free one of the
//! type parameters the literal shares (read, as `x` above, or written, as
//! `x = y` hands the literal's value to the enclosing one's `x`).
//!
//! A type parameter is held free where no signature in the type binds it:
//! a value of the generic type `typeof id` itself (`id`, or another
//! literal it types) binds its own type parameters, each call
//! instantiating them anew, so reading it is no finding. A name in a type
//! query (`typeof x` in a type) reads no value, and is none either.
//!
//! What it does not own: a literal of type parameters of its own
//! (`<U,>(y: U): U => …`), whose type parameters are new, so a value of
//! the enclosing function's is TypeScript's error there (TS2322).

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

pub(crate) mod limits;

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, get_source_file_of_node, is_part_of_type_query};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    Checker, Node, ObjectFlags, SignatureId, SignatureKind, SyntaxKind, TypeData, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The repair of a reference to a value of a shared type parameter.
const REPAIR: &str = "give the function its own type parameters (`<U,>(y: U): U => …`), or a type of no type parameter, so that the value keeps the enclosing function's type";

/// A step of the walk of a source: a node entered (its children pushed
/// after it) or left (its children all walked).
enum Step {
    Enter(Node),
    Leave(Node),
}

/// The work the walks of the rule's free type parameters may do in one
/// program: the parts they expand (every part is walked once in the
/// program), the type arguments of an instantiated one, each reach of a
/// part, the size of each union of sets they make (a set held whole is
/// shared, not copied), and of a cycle through a binding signature, its
/// parts and links once per type parameter bound in it that a part holds.
/// Past it a type is undecided (D-899): the fail-safe, which takes it to
/// hold the innermost literal's shared type parameters. Reaching it takes
/// about a million parts, or as many type parameters joined (many distinct
/// types each joining many type parameters from two or more parts), or a
/// cycle of about a thousand parts each binding its own type parameter,
/// held by a part.
const FREE_BUDGET: usize = 1 << 20;

/// The free type parameters of a type, sorted, or none decided: the
/// program's walks went past [`FREE_BUDGET`].
enum Free {
    Parameters(Rc<[TypeId]>),
    Undecided,
}

/// A reference's finding: the shared type parameter its value holds, or
/// the one the fail-safe takes it to hold.
#[derive(Clone, Copy)]
enum Shared {
    Held(TypeId),
    Undecided(TypeId),
}

/// Of the sorted free type parameters `free` of a value whose declaration
/// the first `holding` of `literals` hold, one a literal that does not
/// hold it shares (the innermost literal sharing it is past `holding`).
/// From the smaller side: the free type parameters, each asked of
/// `sharing`, or the type parameters the literals past `holding` share,
/// each looked for in `free`.
fn held_shared(
    free: &[TypeId],
    literals: &[(Node, Vec<TypeId>)],
    sharing: &FxHashMap<TypeId, Vec<usize>>,
    holding: usize,
) -> Option<TypeId> {
    let outside = literals.get(holding..).unwrap_or_default();
    let open = outside.iter().fold(0usize, |count, (_, shared)| {
        count.saturating_add(shared.len())
    });
    if open < free.len() {
        outside
            .iter()
            .flat_map(|(_, shared)| shared.iter().copied())
            .find(|parameter| free.binary_search(parameter).is_ok())
    } else {
        free.iter().copied().find(|parameter| {
            sharing
                .get(parameter)
                .and_then(|around| around.last())
                .is_some_and(|place| *place >= holding)
        })
    }
}

/// The errors of row `shared-contextual-type-parameters` over the caller's
/// sources, by position in each, in the caller's order of the files. An
/// error at a reference (the pin's TS18048 at a value that may be
/// `undefined`) leaves its value of the shared type parameter once fixed:
/// the reference is a finding still.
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
    // (Once for the rule: each question is a walk of a type the check
    // made, or a signature it resolved.)
    checker.begin_query();
    let mut walk = FreeWalk {
        known: FxHashMap::default(),
        budget: FREE_BUDGET,
    };
    // (Of a type, at a state of the literals around (`version`), and for
    // the number of them that hold the reference's declaration, the shared
    // type parameter it holds of a literal that does not.)
    let mut answers: FxHashMap<(TypeId, u64, usize), Option<Shared>> = FxHashMap::default();
    let mut version: u64 = 0;
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, String)> = Vec::new();
        // The literals that share type parameters around the walk, the
        // innermost last, and for each shared type parameter the literals
        // around that share it (their places in `literals`), the innermost
        // last.
        let mut literals: Vec<(Node, Vec<TypeId>)> = Vec::new();
        let mut sharing: FxHashMap<TypeId, Vec<usize>> = FxHashMap::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![Step::Enter(root)];
        while let Some(step) = stack.pop() {
            let node = match step {
                Step::Enter(node) => node,
                Step::Leave(node) => {
                    if literals.last().is_some_and(|(literal, _)| *literal == node)
                        && let Some((_, shared)) = literals.pop()
                    {
                        for parameter in shared {
                            if let Some(around) = sharing.get_mut(&parameter) {
                                around.pop();
                            }
                        }
                        version = version.wrapping_add(1);
                    }
                    continue;
                }
            };
            stack.push(Step::Leave(node));
            let mut children = Vec::new();
            node.for_each_child(ast, |child| {
                children.push(child);
                false
            });
            stack.extend(children.into_iter().rev().map(Step::Enter));
            if let Some(shared) = shared_type_parameters(ast, checker, node) {
                let place = literals.len();
                for parameter in &shared {
                    sharing.entry(*parameter).or_default().push(place);
                }
                literals.push((node, shared));
                version = version.wrapping_add(1);
                continue;
            }
            if literals.is_empty() {
                continue;
            }
            let Some(reference) = Reference::of(ast, checker, node) else {
                continue;
            };
            // (The literals that hold the declaration are the outermost
            // ones: each literal holds those inside it.)
            let holding =
                literals.partition_point(|(literal, _)| reference.is_inside(ast, *literal));
            let shared = match answers.get(&(reference.ty, version, holding)) {
                Some(answer) => *answer,
                None => {
                    let answer = match walk.free(checker, reference.ty) {
                        Free::Parameters(free) => {
                            held_shared(&free, &literals, &sharing, holding).map(Shared::Held)
                        }
                        // (The fail-safe: of the innermost literal, where
                        // the declaration is outside it.)
                        Free::Undecided => literals
                            .last()
                            .filter(|_| literals.len() > holding)
                            .and_then(|(_, shared)| shared.first().copied())
                            .map(Shared::Undecided),
                    };
                    answers.insert((reference.ty, version, holding), answer);
                    answer
                }
            };
            let Some(shared) = shared else {
                continue;
            };
            let start = get_token_pos_of_node(ast, node, root, false);
            let end = node.end(ast);
            let (parameter, verb) = match shared {
                Shared::Held(parameter) => (parameter, "holds"),
                Shared::Undecided(parameter) => {
                    (parameter, "may hold (its type is too large to decide)")
                }
            };
            let message = format!(
                "'{}' {verb} a value of the enclosing function's type parameter '{}', which this function takes from its contextual type and reads as its own; this is excluded from this language profile.",
                crate::quoting::quoted_source(ast, root, node),
                crate::quoting::shortened(&checker.type_to_string(parameter)),
            );
            found.push((start, end, message));
        }
        found.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        for (start, end, message) in found {
            diagnostics.push(
                Diagnostic::stc(
                    Stc::SharedTypeParameter,
                    files.span(root, start, end)?,
                    message,
                )
                .with_note(REPAIR),
            );
        }
    }
    Ok(diagnostics)
}

/// Of a function literal `node` of no type parameters of its own (an arrow
/// function, a function expression, a method of an object literal: the
/// forms a contextual signature types), the type parameters its signature
/// took from its contextual signature (`assignContextualParameterTypes`),
/// or, of one that took none, its generic contextual signature's.
fn shared_type_parameters(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<Vec<TypeId>> {
    let literal = match node.kind(ast) {
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => true,
        SyntaxKind::MethodDeclaration => {
            node.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
        }
        _ => false,
    };
    if !literal || !node.type_parameters(ast).is_empty() {
        return None;
    }
    let signature = checker.get_signature_from_declaration(node);
    let mut shared = checker.sig(signature).type_parameters.clone();
    if shared.is_empty() {
        // (A literal that is not context sensitive, its parameters
        // annotated, `(y: T): T => x`, is related to its generic contextual
        // signature with that signature's type parameters themselves, so
        // its `T` is the signature's: it shares them as well.)
        let contextual = checker.get_contextual_signature(node);
        if contextual.is_some() {
            shared = checker.sig(contextual).type_parameters.clone();
        }
    }
    (!shared.is_empty()).then_some(shared)
}

/// A reference to a value: a name's, or `this`.
struct Reference {
    /// Where the value is declared: the name's declaration, or the
    /// function or class whose `this` it is.
    declaration: Node,
    /// The type the check gave the reference.
    ty: TypeId,
}

impl Reference {
    /// The reference `node`, where the check recorded it: a name of a
    /// value (a variable, a parameter, a function, a class), read or
    /// written, or `this`.
    fn of(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<Self> {
        let facts = *checker.typed_facts().expression(node)?;
        // (A name in a type query, `typeof x` in a type, `typeof this.v`,
        // reads no value.)
        let queried = match node.kind(ast) {
            SyntaxKind::ThisKeyword => node.parent(ast),
            _ => node,
        };
        if is_part_of_type_query(ast, queried) {
            return None;
        }
        let declaration = match node.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = facts.symbol?;
                let symbol = checker.sym(symbol);
                if symbol.value_declaration.is_some() {
                    symbol.value_declaration
                } else {
                    symbol.declarations.first().copied()?
                }
            }
            SyntaxKind::ThisKeyword => checker.get_this_container(node, false, false),
            _ => return None,
        };
        declaration.is_some().then_some(Reference {
            declaration,
            ty: facts.ty,
        })
    }

    /// Whether the value is declared inside `literal`: in its file, within
    /// its range (its parameters, its locals, its own `this`).
    fn is_inside(&self, ast: &Ast, literal: Node) -> bool {
        get_source_file_of_node(ast, self.declaration) == get_source_file_of_node(ast, literal)
            && self.declaration.pos(ast) >= literal.pos(ast)
            && self.declaration.end(ast) <= literal.end(ast)
    }
}

/// A part of a type the walk of its free type parameters reaches: a type; a
/// signature, which binds its own type parameters; or, of an instantiated
/// type, its declared one, which the instantiation binds in the type
/// parameters it maps to other types.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Type(TypeId),
    Signature(SignatureId),
    DeclaredOf(TypeId),
}

/// A part being walked: the parts it holds, the next one to walk, its
/// index (the order the walk entered it in), the lowest index of a part
/// still open that a part below it reached back to, its own type
/// parameter (of a type parameter) and the sets of those walked, shared,
/// how many parts waited for their cycle's root when it was entered, and
/// the type parameters it binds, sorted.
struct Frame {
    part: Part,
    bound: Vec<TypeId>,
    parts: Vec<Part>,
    next: usize,
    index: usize,
    low: usize,
    gathered: Vec<TypeId>,
    sets: Vec<Rc<[TypeId]>>,
    waiting: usize,
}

/// A part walked whose cycle's root is still being walked: its set so far
/// (without what reaches it back through the cycle), the lowest index it
/// reached back to, and itself, for its cycle's closure.
struct Waiting {
    set: Rc<[TypeId]>,
    low: usize,
    member: Member,
}

/// A part of a cycle, for its closure: the part, the parts it holds, its own
/// type parameter and those it binds, sorted.
struct Member {
    part: Part,
    parts: Vec<Part>,
    own: Vec<TypeId>,
    bound: Vec<TypeId>,
}

/// The free type parameters of the types the rule's references read: of
/// each part a type holds, each type parameter no signature between binds
/// (`typeof id`'s own `T`). The parts: a union's or an intersection's
/// members, a reference's type arguments, a declared anonymous or mapped
/// object type's members, signatures and index signatures, an indexed
/// access's, an index type's, a declared conditional type's, a template
/// literal's, a string mapping's and a substitution's types; a signature's
/// return type, parameters' types, type predicate's type and its own type
/// parameters' constraints; a type parameter's constraint. An instantiated
/// type (an anonymous or a mapped object type, a deferred reference or a
/// conditional type the checker made with a mapper) is never expanded: its
/// parts are the types its mapper gives its declaration's outer type
/// parameters (`getObjectTypeInstantiation`'s key), so the walk makes no
/// type. Of a type parameter it maps to itself (an enclosing function's, of a
/// type declared in its body, which is given every one in scope, held or not)
/// its declared type tells whether it is held ([`Part::DeclaredOf`]). Each
/// part's set is kept once final, so every part is walked once in the program,
/// the work charged to [`FREE_BUDGET`].
struct FreeWalk {
    /// Each part's free type parameters, sorted, where final.
    known: FxHashMap<Part, Rc<[TypeId]>>,
    /// The work left.
    budget: usize,
}

impl FreeWalk {
    /// The free type parameters of `ty`. A depth-first walk with an
    /// explicit stack: a part reached again while it is on the stack (a
    /// recursive type) adds nothing to it, so a part's set is final where
    /// nothing below it reached back to a part entered before it (the root
    /// of its cycle, Tarjan's criterion, by the order of entry: a depth on
    /// the stack is no part's own, as a part left makes room for another).
    /// The other parts of a cycle wait for its root, a reach of one
    /// meanwhile taking its set so far, and are final with the root. Of a
    /// cycle no signature of which binds a type parameter, each part holds
    /// what the root holds (each reaches the root and the root each); of
    /// one that binds, a type parameter is free in a part only along a path
    /// past no binder of it, so the cycle's sets are its least fixed point
    /// (`close`).
    fn free(&mut self, checker: &mut Checker<'_>, ty: TypeId) -> Free {
        let root = Part::Type(ty);
        if let Some(known) = self.known.get(&root) {
            return Free::Parameters(known.clone());
        }
        let mut on_stack: FxHashMap<Part, usize> = FxHashMap::default();
        let mut waiting: Vec<Waiting> = Vec::new();
        let mut waiting_at: FxHashMap<Part, usize> = FxHashMap::default();
        let Some(frame) = self.frame(checker, root, 0, 0) else {
            return Free::Undecided;
        };
        on_stack.insert(root, 0);
        let mut entered: usize = 1;
        let mut frames = vec![frame];
        while let Some(top) = frames.last_mut() {
            if let Some(part) = top.parts.get(top.next).copied() {
                top.next = top.next.saturating_add(1);
                if let Some(index) = on_stack.get(&part).copied() {
                    top.low = top.low.min(index);
                    continue;
                }
                let reached = match self.known.get(&part) {
                    Some(known) => Some((known.clone(), None)),
                    None => waiting_at
                        .get(&part)
                        .and_then(|index| waiting.get(*index))
                        .map(|part| (part.set.clone(), Some(part.low))),
                };
                if let Some((set, low)) = reached {
                    if !self.charge(1) {
                        return Free::Undecided;
                    }
                    if let Some(top) = frames.last_mut() {
                        top.sets.push(set);
                        if let Some(low) = low {
                            top.low = top.low.min(low);
                        }
                    }
                    continue;
                }
                let index = entered;
                entered = entered.saturating_add(1);
                let Some(frame) = self.frame(checker, part, index, waiting.len()) else {
                    return Free::Undecided;
                };
                on_stack.insert(part, index);
                frames.push(frame);
                continue;
            }
            let Some(done) = frames.pop() else {
                break;
            };
            let Frame {
                part: done_part,
                bound,
                parts: done_parts,
                index,
                low,
                gathered,
                sets,
                waiting: mark,
                ..
            } = done;
            on_stack.remove(&done_part);
            let member = Member {
                part: done_part,
                parts: done_parts,
                own: gathered.clone(),
                bound,
            };
            let Some(mut set) = self.settle(&member.bound, gathered, sets) else {
                return Free::Undecided;
            };
            if low >= index {
                // (The root of its cycle: it and the parts waiting for it
                // are final.)
                // (A part waits behind every frame below it: `waiting` is
                // never shorter than a frame's mark while it is walked.)
                let mut cycle: Vec<Member> = vec![member];
                while waiting.len() > mark
                    && let Some(Waiting { member, .. }) = waiting.pop()
                {
                    waiting_at.remove(&member.part);
                    cycle.push(member);
                }
                if cycle.iter().any(|member| !member.bound.is_empty()) {
                    let Some(closed) = self.close(&cycle) else {
                        return Free::Undecided;
                    };
                    for (member, closed) in cycle.iter().zip(closed) {
                        if member.part == done_part {
                            set = closed.clone();
                        }
                        self.known.insert(member.part, closed);
                    }
                } else {
                    for member in cycle.iter().skip(1) {
                        if !self.charge(1) {
                            return Free::Undecided;
                        }
                        self.known.insert(member.part, set.clone());
                    }
                }
                self.known.insert(done_part, set.clone());
                match frames.last_mut() {
                    Some(parent) => {
                        if !self.charge(1) {
                            return Free::Undecided;
                        }
                        parent.sets.push(set);
                    }
                    None => return Free::Parameters(set),
                }
            } else {
                let Some(parent) = frames.last_mut() else {
                    return Free::Undecided;
                };
                parent.sets.push(set.clone());
                parent.low = parent.low.min(low);
                if !self.charge(1) {
                    return Free::Undecided;
                }
                waiting_at.insert(done_part, waiting.len());
                waiting.push(Waiting { set, low, member });
            }
        }
        Free::Undecided
    }

    /// The set of a part, sorted, of its own type parameter `gathered` and
    /// the sets of the parts it holds, less those it binds, `bound`; `None` past
    /// the budget. Shared where one set is all of it (a part that binds
    /// none and holds one set of type parameters, any other empty, takes
    /// it as is): a set of many type parameters held by many types is
    /// kept once, and only a union is charged, by its size.
    fn settle(
        &mut self,
        bound: &[TypeId],
        gathered: Vec<TypeId>,
        sets: Vec<Rc<[TypeId]>>,
    ) -> Option<Rc<[TypeId]>> {
        if gathered.is_empty() && bound.is_empty() {
            let mut held = sets.iter().filter(|set| !set.is_empty());
            match held.next() {
                None => return Some(Rc::from([])),
                Some(first) if held.all(|set| Rc::ptr_eq(set, first)) => {
                    return Some(first.clone());
                }
                Some(_) => {}
            }
        }
        let size = sets
            .iter()
            .fold(gathered.len(), |size, set| size.saturating_add(set.len()));
        if !self.charge(size) {
            return None;
        }
        let mut all = gathered;
        for set in &sets {
            all.extend(set.iter().copied());
        }
        unbind(bound, &mut all);
        all.sort_unstable();
        all.dedup();
        Some(all.into())
    }

    /// The sets of a cycle's `members`, by member: the least fixed point of
    /// each one's own type parameter and the sets of the parts it holds,
    /// less those it binds (the parts outside the cycle final, in `known`).
    /// A type parameter no member binds is free in every member (each
    /// reaches each, past no binder of it): one set, shared. A type
    /// parameter a member binds is free in a member reaching, past no
    /// member binding it, one whose own or outside parts hold it: one
    /// backward search per such type parameter some part holds. The work
    /// charged; `None` past the budget, or of a part neither in the cycle
    /// nor final (none: a part reaching an open one is in its cycle).
    fn close(&mut self, members: &[Member]) -> Option<Vec<Rc<[TypeId]>>> {
        let at: FxHashMap<Part, usize> = members
            .iter()
            .enumerate()
            .map(|(index, member)| (member.part, index))
            .collect();
        // (Of each member, what its own and outside parts hold, less what
        // it binds; and which members hold it.)
        let mut bases: Vec<Vec<TypeId>> = Vec::with_capacity(members.len());
        let mut holders: Vec<Vec<usize>> = vec![Vec::new(); members.len()];
        let mut edges: usize = 0;
        for (index, member) in members.iter().enumerate() {
            let mut base = member.own.clone();
            for child in &member.parts {
                if let Some(member) = at.get(child).copied() {
                    holders.get_mut(member)?.push(index);
                    edges = edges.saturating_add(1);
                } else {
                    let known = self.known.get(child)?.clone();
                    if !self.charge(known.len().saturating_add(1)) {
                        return None;
                    }
                    base.extend(known.iter().copied());
                }
            }
            unbind(&member.bound, &mut base);
            base.sort_unstable();
            base.dedup();
            bases.push(base);
        }
        let mut bound: Vec<TypeId> = members
            .iter()
            .flat_map(|member| member.bound.iter().copied())
            .collect();
        bound.sort_unstable();
        bound.dedup();
        // (What the bases hold: a type parameter no member binds, in every
        // member's set; a bound one, to be searched. A bound type parameter
        // no base holds is free in none.)
        let mut common: Vec<TypeId> = Vec::new();
        let mut searched: Vec<TypeId> = Vec::new();
        for parameter in bases.iter().flatten().copied() {
            if bound.binary_search(&parameter).is_ok() {
                searched.push(parameter);
            } else {
                common.push(parameter);
            }
        }
        if !self.charge(common.len().saturating_add(searched.len())) {
            return None;
        }
        common.sort_unstable();
        common.dedup();
        searched.sort_unstable();
        searched.dedup();
        let common: Rc<[TypeId]> = common.into();
        let mut extra: Vec<Vec<TypeId>> = vec![Vec::new(); members.len()];
        for parameter in searched {
            if !self.charge(members.len().saturating_add(edges)) {
                return None;
            }
            let mut free = vec![false; members.len()];
            let mut found: Vec<usize> = Vec::new();
            for (index, base) in bases.iter().enumerate() {
                if base.binary_search(&parameter).is_ok() {
                    *free.get_mut(index)? = true;
                    found.push(index);
                }
            }
            while let Some(member) = found.pop() {
                for holder in holders.get(member)? {
                    let binding = members
                        .get(*holder)?
                        .bound
                        .binary_search(&parameter)
                        .is_ok();
                    let seen = free.get_mut(*holder)?;
                    if !*seen && !binding {
                        *seen = true;
                        found.push(*holder);
                    }
                }
            }
            for (index, is_free) in free.into_iter().enumerate() {
                if is_free {
                    extra.get_mut(index)?.push(parameter);
                }
            }
        }
        let mut sets = Vec::with_capacity(members.len());
        for more in extra {
            if more.is_empty() {
                sets.push(common.clone());
                continue;
            }
            if !self.charge(common.len().saturating_add(more.len())) {
                return None;
            }
            let mut set = common.to_vec();
            set.extend(more);
            set.sort_unstable();
            set.dedup();
            sets.push(set.into());
        }
        Some(sets)
    }

    /// Takes `work` from the budget: `false` past it.
    fn charge(&mut self, work: usize) -> bool {
        match self.budget.checked_sub(work) {
            Some(left) => {
                self.budget = left;
                true
            }
            None => {
                self.budget = 0;
                false
            }
        }
    }

    /// The frame of `part`, entered `index`th, its parts listed (a
    /// type parameter's own set gathered: the type parameter, the one a
    /// distributive conditional type's distributed copy stands for);
    /// `None` past the budget, or of an instantiated type whose
    /// declaration is not found (the fail-safe).
    fn frame(
        &mut self,
        checker: &mut Checker<'_>,
        part: Part,
        index: usize,
        waiting: usize,
    ) -> Option<Frame> {
        let mut parts: Vec<Part> = Vec::new();
        let mut gathered: Vec<TypeId> = Vec::new();
        let mut bound: Vec<TypeId> = Vec::new();
        match part {
            Part::Type(t) if checker.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) => {
                gathered.push(checker.get_non_distributed_type_parameter(t));
                let constraint = checker.get_constraint_of_type_parameter(t);
                if constraint.is_some() {
                    parts.push(Part::Type(constraint));
                }
            }
            Part::Type(t) => match instantiated_arguments(checker, t) {
                Instantiated::No => type_parts(checker, t, &mut parts),
                Instantiated::Arguments(arguments) => {
                    if !self.charge(arguments.len()) {
                        return None;
                    }
                    let is_declared = declared(checker, t).is_some();
                    let (kept, mapped): (Vec<_>, Vec<_>) = arguments
                        .into_iter()
                        .partition(|(parameter, argument)| is_declared && parameter == argument);
                    parts.extend(mapped.into_iter().map(|(_, argument)| Part::Type(argument)));
                    if !kept.is_empty() {
                        parts.push(Part::DeclaredOf(t));
                    }
                }
                Instantiated::Unknown => return None,
            },
            Part::DeclaredOf(t) => {
                match declared(checker, t)? {
                    Declared::Type(declared) => parts.push(Part::Type(declared)),
                    Declared::Members(declared) => member_parts(checker, declared, &mut parts),
                }
                // (It binds those the instantiation maps to other types.)
                if let Instantiated::Arguments(arguments) = instantiated_arguments(checker, t) {
                    if !self.charge(arguments.len()) {
                        return None;
                    }
                    let mapped = arguments
                        .into_iter()
                        .filter(|(parameter, argument)| argument != parameter);
                    bound.extend(mapped.map(|(parameter, _)| parameter));
                }
            }
            Part::Signature(signature) => {
                parts.push(Part::Type(checker.get_return_type_of_signature(signature)));
                let parameters = checker.sig(signature).parameters.clone();
                for parameter in parameters {
                    parts.push(Part::Type(checker.get_type_of_symbol(parameter)));
                }
                let predicate = checker.get_type_predicate_of_signature(signature);
                if predicate.is_some() && predicate != checker.no_type_predicate {
                    let predicate_type = checker.pred(predicate).t;
                    if predicate_type.is_some() {
                        parts.push(Part::Type(predicate_type));
                    }
                }
                // (Its own type parameters, whose constraints may hold
                // another's: `<U extends T>`; `unbind` takes the own ones
                // out.)
                bound.clone_from(&checker.sig(signature).type_parameters);
                parts.extend(bound.iter().copied().map(Part::Type));
            }
        }
        bound.sort_unstable();
        bound.dedup();
        self.charge(parts.len().saturating_add(1)).then_some(Frame {
            part,
            bound,
            parts,
            next: 0,
            index,
            low: index,
            gathered,
            sets: Vec::new(),
            waiting,
        })
    }
}

/// Takes out of `set` the type parameters `bound`, sorted.
fn unbind(bound: &[TypeId], set: &mut Vec<TypeId>) {
    if !bound.is_empty() {
        set.retain(|parameter| bound.binary_search(parameter).is_err());
    }
}

/// What tells the type parameters an instantiated type holds as declared.
enum Declared {
    /// Its declared type.
    Type(TypeId),
    /// The members of its class or interface, whose declared type lists its
    /// type parameters, held or not.
    Members(TypeId),
}

/// What an instantiated type `t` ([`instantiated_arguments`]) is an instance
/// of, where the checker keeps it: a class or an interface, an anonymous or a
/// mapped object type, the array, tuple or conditional type a node writes.
/// None of an instantiation expression's type. (It makes no type.)
fn declared(checker: &Checker<'_>, t: TypeId) -> Option<Declared> {
    let ty = checker.ty(t);
    let node = if ty.object_flags.intersects(ObjectFlags::REFERENCE) {
        let reference = ty.data.as_type_reference()?;
        if reference.node.is_nil() {
            return Some(Declared::Members(ty.target()));
        }
        reference.node
    } else if let TypeData::Conditional(conditional) = &ty.data {
        conditional.root.try_borrow().ok()?.node
    } else if ty
        .object_flags
        .intersects(ObjectFlags::INSTANTIATION_EXPRESSION_TYPE)
    {
        return None;
    } else {
        let declared = ty.data.as_object_type()?.target;
        return (declared.is_some() && declared != t).then_some(Declared::Type(declared));
    };
    let declared = checker.type_node_links.try_get(node)?.resolved_type;
    (declared.is_some() && declared != t).then_some(Declared::Type(declared))
}

/// Of a type, whether the checker made it by instantiation, with its
/// declaration's outer type parameters, each beside the type its mapper gives
/// it.
enum Instantiated {
    No,
    Arguments(Vec<(TypeId, TypeId)>),
    /// Instantiated, of no declaration found.
    Unknown,
}

/// Of `t`, an object type of no mapper, its type arguments where it is of a
/// class or an interface declared within a generic function (its declared type
/// too), whose type parameters are those of the function and its own.
fn enclosed_reference(checker: &mut Checker<'_>, t: TypeId) -> Instantiated {
    let ty = checker.ty(t);
    if !ty.object_flags.intersects(ObjectFlags::REFERENCE)
        || ty
            .data
            .as_type_reference()
            .is_none_or(|reference| reference.node.is_some())
    {
        return Instantiated::No;
    }
    let Some(target) = checker.ty(ty.target()).data.as_interface_type() else {
        return Instantiated::No;
    };
    if target.outer_type_parameters().is_empty() {
        return Instantiated::No;
    }
    let mut parameters = target.outer_type_parameters().to_vec();
    parameters.extend(target.local_type_parameters());
    let arguments = checker.get_type_arguments(t);
    Instantiated::Arguments(
        parameters
            .into_iter()
            .zip(arguments.iter().copied())
            .collect(),
    )
}

/// Of `t`, the type arguments of its instantiation (`Instantiated`): an
/// object type with a mapper (an instantiated anonymous or mapped type, a
/// deferred reference, an instantiation expression's type) by the outer
/// type parameters of its declaration (`getObjectTypeInstantiation`'s,
/// recorded when it was made; or, unrecorded, every one in scope), one of a
/// class or an interface declared within a generic function
/// ([`enclosed_reference`]), a conditional type with a mapper by its root's.
fn instantiated_arguments(checker: &mut Checker<'_>, t: TypeId) -> Instantiated {
    let flags = checker.ty(t).flags;
    let (mapper, outer) = if flags.intersects(TypeFlags::OBJECT) {
        let object_flags = checker.ty(t).object_flags;
        if object_flags.intersects(ObjectFlags::REVERSE_MAPPED) {
            return Instantiated::No;
        }
        let data = &checker.ty(t).data;
        let Some(object) = data.as_object_type() else {
            return Instantiated::Unknown;
        };
        let mapper = object.mapper;
        if mapper.is_nil() {
            return enclosed_reference(checker, t);
        }
        let declaration = if object_flags.intersects(ObjectFlags::REFERENCE) {
            match data.as_type_reference() {
                Some(reference) => reference.node,
                None => return Instantiated::Unknown,
            }
        } else if object_flags.intersects(ObjectFlags::INSTANTIATION_EXPRESSION_TYPE) {
            match data {
                TypeData::InstantiationExpression(expression) => expression.node,
                _ => return Instantiated::Unknown,
            }
        } else {
            let symbol = checker.ty(t).symbol;
            if symbol.is_nil() {
                return Instantiated::Unknown;
            }
            checker
                .sym(symbol)
                .declarations
                .first()
                .copied()
                .unwrap_or(Node::NIL)
        };
        if declaration.is_nil() {
            return Instantiated::Unknown;
        }
        let recorded = checker
            .type_node_links
            .try_get(declaration)
            .and_then(|links| links.outer_type_parameters.clone());
        let outer: Vec<TypeId> = match recorded {
            Some(list) => list.iter().copied().collect(),
            None => checker.get_outer_type_parameters(declaration, true),
        };
        (mapper, outer)
    } else if flags.intersects(TypeFlags::CONDITIONAL) {
        let TypeData::Conditional(conditional) = &checker.ty(t).data else {
            return Instantiated::Unknown;
        };
        let mapper = conditional.mapper;
        if mapper.is_nil() {
            return Instantiated::No;
        }
        // (No checker work runs while the rule reads it, so it is never
        // held mutably here; were it, the walk takes the fail-safe.)
        let Ok(root) = conditional.root.try_borrow() else {
            return Instantiated::Unknown;
        };
        let outer: Vec<TypeId> = root.outer_type_parameters.iter().copied().collect();
        (mapper, outer)
    } else {
        return Instantiated::No;
    };
    Instantiated::Arguments(
        outer
            .into_iter()
            .map(|parameter| (parameter, checker.get_mapped_type(parameter, mapper)))
            .collect(),
    )
}

/// Lists the parts of the type `t` (no type parameter, no instantiation)
/// into `parts`.
fn type_parts(checker: &mut Checker<'_>, t: TypeId, parts: &mut Vec<Part>) {
    let mut types: Vec<TypeId> = Vec::new();
    match &checker.ty(t).data {
        TypeData::Union(data) => types.extend(data.union_or_intersection.types.iter()),
        TypeData::Intersection(data) => types.extend(data.union_or_intersection.types.iter()),
        TypeData::Index(data) => types.push(data.target),
        TypeData::IndexedAccess(data) => types.extend([data.object_type, data.index_type]),
        TypeData::TemplateLiteral(data) => types.extend(data.types.iter()),
        TypeData::StringMapping(data) => types.push(data.target),
        TypeData::Substitution(data) => types.extend([data.base_type, data.constraint]),
        TypeData::Conditional(data) => types.extend([data.check_type, data.extends_type]),
        _ => {}
    }
    if checker.ty(t).flags.intersects(TypeFlags::CONDITIONAL) {
        types.push(checker.get_true_type_from_conditional_type(t));
        types.push(checker.get_false_type_from_conditional_type(t));
    }
    if checker.ty(t).flags.intersects(TypeFlags::OBJECT) {
        let object_flags = checker.ty(t).object_flags;
        if object_flags.intersects(ObjectFlags::REFERENCE) {
            types.extend(checker.get_type_arguments(t).iter().copied());
        } else if object_flags.intersects(ObjectFlags::REVERSE_MAPPED) {
            if let TypeData::ReverseMapped(data) = &checker.ty(t).data {
                types.extend([data.source, data.mapped_type, data.constraint_type]);
            }
        } else if object_flags.intersects(ObjectFlags::MAPPED) && checker.is_generic_mapped_type(t)
        {
            let constraint = checker.get_constraint_type_from_mapped_type(t);
            let template = checker.get_template_type_from_mapped_type(t);
            let name = checker.get_name_type_from_mapped_type(t);
            types.extend(
                [constraint, template, name]
                    .into_iter()
                    .filter(|part| part.is_some()),
            );
        } else if object_flags.intersects(ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED) {
            member_parts(checker, t, parts);
        }
    }
    parts.extend(types.into_iter().map(Part::Type));
}

/// Lists the members of the object type `t` into `parts`: its properties'
/// types, its signatures, its index signatures' types.
fn member_parts(checker: &mut Checker<'_>, t: TypeId, parts: &mut Vec<Part>) {
    for property in checker.get_properties_of_type(t).iter() {
        parts.push(Part::Type(checker.get_type_of_symbol(*property)));
    }
    for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
        for signature in checker.get_signatures_of_type(t, kind).iter() {
            parts.push(Part::Signature(*signature));
        }
    }
    for info in checker.get_index_infos_of_type(t).iter() {
        let info = checker.index_info(*info);
        parts.extend([info.key_type, info.value_type].map(Part::Type));
    }
}
