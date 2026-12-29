//! The uses rooted at a refused alias (I-456, I-482, I-526): a type
//! outside the subset written through an alias of the script whose
//! declaration was refused (`x: S` of a `type S = symbol`, `S[]`, a cast
//! `as S`) is the alias's type, whose refusal is its root, though the
//! checker labels no such type with the alias (an intrinsic, an array or a
//! union it builds at the use). The use is the alias's only where the
//! alias is its whole cause: what stays refused once the alias is fixed is
//! refused for itself too (`S | symbol` is `number | symbol` of a `type S
//! = number`).
//!
//! - **Where the type is written.** A use's type is followed to where it
//!   is written ([`Lowerer::is_rooted_at_refused_alias`]): a type node, a
//!   cast's type, a read's declaration, a call's declaration, the parts of
//!   a literal and of an `&&`, `||` or `??` (`alias_values` has the values'
//!   forms: binding elements, `for…of` variables, evolving variables,
//!   closures' returns, an instance's member and a generic call's
//!   arguments and receiver).
//! - **Parts.** A type built of its parts (a union, an array, a tuple of
//!   no rest element, an object type of members and one call signature at
//!   most, a function type of no `this`, an application of an interface or
//!   a class, a literal of values) is the alias's where a part is, and
//!   refused for itself where another part is (asked of the part's own
//!   type, with the lowering's question); where no part is the alias's,
//!   its own type decides. A type an operator builds of its parts (`keyof
//!   S`, `S["k"]`, a mapped type, an intersection, a conditional type, an
//!   application of a generic alias) is the alias's where a part is, and
//!   refused for itself where a part that reaches its result is
//!   (`alias_operators`: a conditional's branches, a generic alias's
//!   arguments its body keeps, a part of its own in the body, an
//!   intersection's members and shape). Any other (a tuple of a rest
//!   element, a constructor type, an object type of a construct signature
//!   or of a call signature beside members, a `this` parameter: no
//!   lowering whatever their parts are) is asked of its own type.
//! - **Type parameters.** A type parameter whose declaration encloses the
//!   use is asked of its own type, which has an answer there (`Uppercase<T
//!   & string>` of the use's function's `T`), and nothing so asked is kept
//!   for another use; any other (of a generic function type, of an
//!   instance's declaration, `infer U`) is no part of its own, and a
//!   composite holding one is decided by its parts.
//! - **When.** The walk asks the lowering only where its answers are
//!   kept: once the script's types are declared, and out of a generic
//!   signature's names and a higher-order call's instance (whose answers
//!   are theirs). While the types are declared, a build's reading of a
//!   failure (left to an alias it has not reached, `leave_to_alias`, or its
//!   own) depends on what it met before, and a question asked then would
//!   change it; anywhere nothing is kept, a question would cost its type
//!   at each use. There each part is told by the checker's type alone
//!   (D-626): a `symbol` is refused for itself (it has no lowering
//!   anywhere, row `symbols`), and so is a shape of no lowering
//!   (`built_types`: a class's value), a primitive or a literal, an
//!   `unknown` and an `object` are not; any other
//!   is refused for itself in a value the walk weighs, and, in a type that
//!   writes the alias, the alias's (the base's rule, I-456), as it is in an
//!   application of a generic alias an error stops (INT-116). An object
//!   literal type, an array and a tuple of required elements are told by
//!   their parts (INT-111).
//! - **A type that lowers.** One the alias decides (a conditional, an
//!   `Exclude`) may drop a part of its own the fixed program keeps
//!   (`Exclude<S | symbol, S>`): an annotation and a cast that write a
//!   refused alias are asked of their type though it lowers
//!   ([`Lowerer::is_decided_by_refused_alias`], I-536).
//! - **An application of a refused declaration.** A use rooted at a
//!   declaration of the script refused through the alias (`I<symbol>` of
//!   an `interface I<T> { a: S; b: T }`) is weighed by its arguments too
//!   (`WalkMode::Applying`, I-539): one of its own is refused for itself.
//!   So is one of a generic declaration that is a root (`G<number>` of a
//!   `class G<T> { a: S; t: T }`), wherever it is written: a `new`, an
//!   `extends`, a call's type argument, a literal's part (INT-114).
//! - **A declaration refused otherwise.** A part that names a declaration
//!   of the script refused for its own (`Q` of an `interface Q { s: symbol
//!   }`) is refused through it, by its one error ([`Cause::through`]): of
//!   such a part and one of its own, the first the lowering meets decides
//!   which the fixed program reports, so the parts of a union are read in
//!   the checker's order (INT-114, D-1428).
//! - **A part an error makes.** A part of an `any` an error decides
//!   (`typeof f` of an `f` of an implicit `any`) is no part of its own, and
//!   roots nothing ([`Cause::made`]): what applies a declaration that is a
//!   root to one is covered by that error ([`Application::Covered`]), and
//!   what applies one refused for its own is refused through it (I-551,
//!   D-1492).
//! - **Bounds.** Each node met is weighed once for the whole lowering
//!   ([`AliasCauses`]), but a type parameter's and what holds one; a node
//!   met again inside itself (a circular `typeof`) adds nothing to the
//!   type it is met in, which is what its other parts make. All walks of a
//!   lowering together enter at most [`WALK_BUDGET`] nodes, each member,
//!   element, statement or property they read charged: past it a use is
//!   the base's rule's.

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
use submilli_front_end::{FileId, Span};

use super::alias_operators::skip_parenthesized_types;
use super::contextual::{argument_count, returns_argument};
use super::declarations::{DeclarationKind, ScriptType};
use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step, Stop, present};
use super::types::Outside;
use crate::ast::is_type_node;
use crate::prelude::{
    ElementFlags, Node, ObjectFlags, SignatureFlags, SignatureKind, SymbolId, SyntaxKind, TypeData,
    TypeFlags, TypeId,
};

/// What makes a use's type refused, as far as a refused alias goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cause {
    /// It is, or holds, a type written through a refused alias.
    pub(super) alias: bool,
    /// It holds a part refused for itself, which fixing the alias leaves
    /// refused.
    pub(super) own: bool,
    /// It holds a type parameter written by its name out of the use's
    /// scope, which the lowering writes only in its own: a question of its
    /// type has no answer here, so its parts decide it.
    pub(super) generic: bool,
    /// It was asked of a type that names a type parameter in the use's
    /// scope: its answer holds there alone, and is kept for no other use.
    pub(super) scoped: bool,
    /// It holds a written `any` that is a conditional type's branch, a
    /// part of its own only where the type built holds `any` (as the
    /// covering walk's written `any`s, D-618): decided by the conditional's
    /// own type, or by the instance of the alias whose body it is in.
    pub(super) any_branch: bool,
    /// It is, or holds, a type an operator builds that lowers and that a
    /// refused alias decides beside a part of its own: the alias fixed,
    /// it is refused for that part (`S extends number ? symbol : 1`, `1`
    /// here; I-549). Found where the walk asks the lowering.
    pub(super) decided: bool,
    /// It holds a type of a declaration of the script refused for itself,
    /// or through such a one: the fixed program refuses it through that
    /// declaration, with no error of its own (I-551).
    pub(super) through: bool,
    /// Its type is that declaration's itself, or a union that holds it: an
    /// operator that takes its members (`Partial<Q>`, `I & Q`) builds a
    /// type of them, refused for itself ([`Cause::opened`]). Not of an
    /// interface that writes its `this` type
    /// ([`Lowerer::writes_this_type`]).
    whole: bool,
    /// It holds a part an error makes (`typeof f` of an `f` of an implicit
    /// `any`), which the fixed program lowers: none of its own beside the
    /// alias (I-551).
    made: bool,
}

impl Cause {
    /// Refused for itself (fail-safe: no root hidden).
    const OWN: Cause = Cause {
        alias: false,
        own: true,
        generic: false,
        scoped: false,
        any_branch: false,
        decided: false,
        through: false,
        whole: false,
        made: false,
    };

    /// The cause of a type made of `parts`, as each is, in the order the
    /// lowering takes them: it stops at the first refused with no alias, so
    /// that a part refused for itself after one refused through another
    /// declaration is not reported, nor the reverse (`{ q: Q; s: symbol }`
    /// of a refused `interface Q`, I-551).
    fn of_all(parts: impl IntoIterator<Item = Cause>) -> Cause {
        parts.into_iter().fold(Cause::default(), |all, part| Cause {
            alias: all.alias || part.alias,
            own: all.own || (part.own && !all.through),
            generic: all.generic || part.generic,
            scoped: all.scoped || part.scoped,
            any_branch: all.any_branch || part.any_branch,
            decided: all.decided || part.decided,
            through: all.through || (part.through && !all.own),
            whole: all.whole || part.whole,
            made: all.made || part.made,
        })
    }

    /// The cause of a type that is one of `branches`, which is not told: a
    /// part of its own of any is one of its own (fail-safe), and it is
    /// refused through another declaration only where each is.
    fn of_either(branches: impl IntoIterator<Item = Cause>) -> Cause {
        let mut own = false;
        let mut through = true;
        let all = Cause::of_all(branches.into_iter().inspect(|branch| {
            own |= branch.own;
            through &= branch.through;
        }));
        let through = through && all.through && !own;
        Cause {
            own,
            through,
            whole: all.whole && through,
            ..all
        }
    }

    /// The cause of what an operator builds of the members of the type of
    /// this one: of a declaration refused otherwise, their types are its
    /// own (`{ q: symbol }` of a refused `interface Q { q: symbol }`).
    fn opened(self) -> Cause {
        if !self.whole {
            return self;
        }
        Cause {
            own: true,
            through: false,
            whole: false,
            ..self
        }
    }

    /// Whether the cause may be kept for a later use: of no type parameter
    /// asked in the use's scope (one holding type parameters out of scope
    /// is kept with their scopes, for a use in none of them).
    fn is_kept(self) -> bool {
        !self.scoped
    }
}

/// How a refused alias is the root of a type's refusal
/// ([`Lowerer::rooting`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rooting {
    /// It is not, or a part of the type's own is refused beside it.
    None,
    /// It is, or an error that makes a part of it is, beside a declaration
    /// of the script refused otherwise: the fixed program refuses the type
    /// through that declaration (I-551).
    BesideDeclaration,
    /// It is the only one.
    Alone,
}

impl Rooting {
    /// The rooting of a type of the cause `cause`.
    fn of(cause: Cause) -> Rooting {
        if !(cause.alias || cause.made) || cause.own || cause.any_branch {
            Rooting::None
        } else if cause.through {
            Rooting::BesideDeclaration
        } else if cause.alias {
            Rooting::Alone
        } else {
            Rooting::None
        }
    }
}

/// How a type that names a refused declaration of the script is refused
/// ([`Lowerer::own_application`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Application {
    /// Through that declaration, whose refusal is its root.
    Elsewhere,
    /// For a part an error makes, which covers it.
    Covered,
    /// For itself, for a part refused so.
    Own,
}

/// How the fixed program refuses a type argument of a class refused
/// through a refused alias ([`Lowerer::refused_type_argument`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RefusedArgument {
    /// For itself, this one.
    Own(Node),
    /// Through a declaration of the script refused otherwise.
    Elsewhere,
}

/// How many declarations of type parameters out of scope a kept cause
/// holds at most (past it, kept for no other use).
const MAX_SCOPES: usize = 8;

/// The scopes `left` and `right` hold together, `None` past
/// [`MAX_SCOPES`].
fn merge_scopes(left: Option<Vec<Node>>, right: Option<Vec<Node>>) -> Option<Vec<Node>> {
    let (mut left, right) = (left?, right?);
    for scope in right {
        if !left.contains(&scope) {
            if left.len() >= MAX_SCOPES {
                return None;
            }
            left.push(scope);
        }
    }
    Some(left)
}

/// How many levels of an object literal's, an array's or a tuple's parts
/// [`Lowerer::told`] reads.
const MAX_TOLD_DEPTH: u32 = 32;

/// How many nodes the walks of one lowering enter at most, together.
const WALK_BUDGET: usize = 1 << 20;

/// The [`Cause`] of each node weighed once the script's types are
/// declared, for every later use: then nothing it is made of changes (the
/// aliases' refusals, the checker's types, the lowering's answers outside
/// a higher-order call's instance or a generic signature's names, where
/// nothing is kept), but an alias the lowering declares later (none it
/// reads as a refused one yet, a use reported as at the base). A walk that
/// met a node again inside itself keeps nothing: what it found of the
/// nodes of the cycle depends on where it entered it. And the nodes all
/// walks entered so far ([`WALK_BUDGET`]).
#[derive(Debug, Default)]
pub(super) struct AliasCauses {
    /// Each with the declarations of the type parameters out of scope it
    /// holds: kept for a use in the scope of none of them.
    weighed: FxHashMap<Node, (Cause, Vec<Node>)>,
    /// The answers of the walks that ask nothing (whether a use reaches a
    /// refused alias, and where no answer is kept, what the checker's
    /// types tell), kept once the script's types are declared: they
    /// depend on no question, so on no instance or names.
    reached: FxHashMap<Node, Cause>,
    /// Whether the lowering refuses each type asked of for itself
    /// (`own_cause`), or through a declaration refused otherwise, kept as
    /// the causes are.
    own_by_type: FxHashMap<TypeId, Cause>,
    /// Whether each object type of the checker's is one the lowering has
    /// no form for whatever its parts are (`is_callable_object`'s
    /// question of the checker alone, kept for the whole lowering).
    callable_by_type: FxHashMap<TypeId, bool>,
    /// Whether each refused declaration of the script asked of writes a
    /// refused alias ([`Lowerer::writes_refused_alias_in`]).
    through_alias: FxHashMap<SymbolId, bool>,
    /// Whether each interface of the script asked of has members of written
    /// names alone ([`Lowerer::is_interface_of_written_names`]), found once.
    of_written_names: FxHashMap<SymbolId, bool>,
    /// Whether each interface of the script refused otherwise writes its
    /// `this` type ([`Lowerer::writes_this_type`]), found once.
    of_this_type: FxHashMap<SymbolId, bool>,
    /// Whether each alias asked of writes a refused alias, there or
    /// through another it names ([`Lowerer::writes_alias_through`]).
    writes_through: FxHashMap<SymbolId, bool>,
    /// Whether each type node, or a node below it, writes an `infer` or
    /// the alias ([`Lowerer::written_below`]).
    written: FxHashMap<(Node, Written), bool>,
    /// The type nodes the I-536 gate met where no answer was kept, of the
    /// alias and of no part of its own by the checker's types alone: not
    /// decided, an answer that stands for the rest of the lowering
    /// ([`Lowerer::is_decided_by_refused_alias`]), each asked again at the
    /// end in the order met.
    undecided: FxHashSet<Node>,
    undecided_order: Vec<Node>,
    /// Whether an alias of the script of no type parameters was refused
    /// so far: noted where its declaration is refused
    /// ([`Lowerer::note_refused_script_type`]), so asked in constant time
    /// while the script's types are declared.
    any_refused_alias: bool,
    /// Whether the script writes a type a refused alias may decide beside
    /// a part of its own ([`Lowerer::is_value_decided`]), asked once.
    any_decided: Option<bool>,
    /// The types told lowered wherever they are ([`Lowerer::told`]).
    told_lowered: FxHashSet<TypeId>,
    /// What the walk reads of the script once for the whole lowering
    /// (`alias_values`, `alias_operators`).
    pub(super) values: super::alias_values::ValueIndex,
    pub(super) operators: super::alias_operators::OperatorIndex,
    /// The scope of each type parameter met ([`Lowerer::is_in_scope_of`]).
    scopes: FxHashMap<TypeId, Option<(Node, Node, i32, i32)>>,
    /// The use the current walk weighs.
    root: Node,
    /// The file of the last use whose scope was asked.
    root_file: Option<(Node, Node)>,
    /// The scope of each declaration of type parameters met
    /// ([`Lowerer::container_scope`]).
    containers: FxHashMap<Node, (Node, Node, i32, i32)>,
    settled: bool,
    entered: usize,
    /// How the current walk tells the parts' types ([`WalkMode`]).
    mode: WalkMode,
}

/// How a walk tells the parts' types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum WalkMode {
    /// By the lowering's question, where answers are kept (else as
    /// `Reaching` does).
    #[default]
    Asking,
    /// By the checker's type alone, a part it does not tell refused for
    /// itself: whether a use reaches a refused alias at all, and its cause
    /// where no answer is kept.
    Reaching,
    /// By the checker's type alone, a part it does not tell the alias's
    /// (the base's rule, in a type that writes the alias where no answer
    /// is kept): such a walk keeps nothing and reads no kept answer.
    Lenient,
    /// As `Lenient`, a reference to a refused declaration of the script
    /// made of the arguments it is applied to alone (that declaration's
    /// refusal is the root of the rest): whether a use of one applies it
    /// to a part refused for itself (I-539).
    Applying,
}

impl AliasCauses {
    /// The script's types are declared: what is weighed from now on is
    /// kept.
    pub(super) fn settle(&mut self) {
        self.settled = true;
        // (Asked again of the refusals all known: an answer kept while
        // they were declared may miss one.)
        self.writes_through.clear();
        self.written.clear();
    }
}

/// What [`Lowerer::written_below`] asks a type node writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Written {
    /// An `infer`.
    Infer,
    /// A refused alias of the script, or an alias that writes one.
    Alias,
    /// An `any`.
    Any,
}

/// The spans of refusals, ordered, each with the greatest end of those of
/// its file ordered before it: whether one overlaps a span is a binary
/// search ([`Self::overlaps`]).
pub(super) struct RefusalSpans {
    /// Each refusal's file and start, and the greatest end so far.
    by_start: Vec<(FileId, u32, u32)>,
}

impl RefusalSpans {
    /// The spans `spans`, ordered.
    pub(super) fn of(spans: impl Iterator<Item = Span>) -> Self {
        let mut by_start: Vec<(FileId, u32, u32)> = spans
            .map(|span| (span.file, span.start, span.end))
            .collect();
        by_start.sort_unstable();
        let mut reach: Option<(FileId, u32)> = None;
        for (file, _, end) in &mut by_start {
            let farthest = match reach {
                Some((at, farthest)) if at == *file => farthest.max(*end),
                _ => *end,
            };
            *end = farthest;
            reach = Some((*file, farthest));
        }
        Self { by_start }
    }

    /// Whether one of the spans is at `span`, around it or inside it: of
    /// those of its file that start before it ends, the last reaches
    /// farthest.
    pub(super) fn overlaps(&self, span: Span) -> bool {
        let before = self
            .by_start
            .partition_point(|(file, start, _)| (*file, *start) < (span.file, span.end));
        before
            .checked_sub(1)
            .and_then(|last| self.by_start.get(last))
            .is_some_and(|(file, _, reach)| *file == span.file && span.start < *reach)
    }
}

/// How a node's [`Cause`] is made of what it is written of.
pub(super) enum Parts {
    /// A reference to a refused alias of no type parameters.
    Alias,
    /// A reference to a declaration of the script refused for itself, or
    /// through such a one ([`Cause::through`]).
    Through,
    /// An application of a generic declaration of the script that is a root
    /// ([`Lowerer::is_generic_root`]): the alias's, and of these parts, its
    /// arguments that reach the instance (I-551).
    Root(Vec<Node>),
    /// A reference to a type parameter out of the use's scope: no part of
    /// its own; with the declaration of its scope, where the use is out of
    /// it (none for `infer U` or a mapped type's key, in no use's scope).
    TypeParameter(Option<Node>),
    /// A reference to a type parameter whose declaration encloses the use:
    /// its own type decides, asked there.
    ScopedParameter,
    /// A type or a value whose type is made of these parts: the alias's
    /// where one is, refused for itself where one is; where none is the
    /// alias's, the node's own type decides.
    Made(Vec<Node>),
    /// A type an operator builds of these parts, each of which may reach
    /// its result: the alias's where one is, refused for itself where one
    /// is; otherwise the node's own type decides.
    Built(Vec<Node>),
    /// A conditional type: of `all` (its check and extends types decide
    /// which branch it is, `deciding`), its result one of `branches`;
    /// `any_branch` where a branch is a written `any`, left out of
    /// `branches`.
    Branches {
        all: Vec<Node>,
        deciding: Vec<Node>,
        branches: Vec<Node>,
        any_branch: bool,
    },
    /// An application of a generic alias: of its `arguments`, of which
    /// `reaching` (or their members the instance keeps) reach the
    /// instance, and `deciding` decide which branch of a conditional body
    /// it is (a function type among them where `functions_decide`); and of
    /// the parts of its own in the alias's `body` (and, of a conditional
    /// one nothing decides, its branches after it).
    Applied {
        arguments: Vec<Node>,
        reaching: Vec<Node>,
        deciding: Vec<Node>,
        functions_decide: bool,
        body: Vec<Node>,
        /// The parts of `reaching` it takes by their members.
        opened: Vec<Node>,
    },
    /// An intersection of these parts (its members' members): the alias's
    /// where one is, refused for itself where one is; otherwise its own
    /// type decides.
    Intersection(Vec<Node>),
    /// A part of a type of no type of its own (a member of a type
    /// literal, a parameter or a type parameter of a signature): of these
    /// parts alone.
    Of(Vec<Node>),
    /// A reference to an alias of the script of no type parameters that
    /// writes a refused alias: of its body, which the alias may decide, a
    /// part of its own refused at the body, not at the use (I-536, I-551).
    Body(Node),
    /// Anything else: its own type decides.
    Own,
    /// A form the lowering refuses whatever its type is (a literal's
    /// accessor, an async function's or a generator's value): refused for
    /// itself.
    Refused,
}

impl Parts {
    /// The nodes weighed before the node of these parts.
    fn inner(&self) -> Vec<Node> {
        match self {
            Parts::Made(inner) | Parts::Built(inner) | Parts::Of(inner) | Parts::Root(inner) => {
                inner.clone()
            }
            Parts::Branches { all, .. } => all.clone(),
            Parts::Applied {
                arguments,
                reaching,
                deciding,
                body,
                ..
            } => arguments
                .iter()
                .chain(reaching)
                .chain(deciding)
                .chain(body)
                .copied()
                .collect(),
            Parts::Intersection(parts) => parts.clone(),
            Parts::Body(body) => vec![*body],
            Parts::Alias
            | Parts::Through
            | Parts::TypeParameter(_)
            | Parts::ScopedParameter
            | Parts::Own
            | Parts::Refused => Vec::new(),
        }
    }
}

/// Where in a member of a class a node is
/// ([`Lowerer::class_member_around`]).
#[derive(Clone, Copy, Debug)]
enum PlaceInMember {
    /// In one of the member's parameters.
    Parameter,
    /// In a `return` of the member's own body.
    Returned,
    Other,
}

/// Whether the type `node` writes may be a part's own, or a union that
/// holds it ([`Cause::whole`]), not one that holds it as a member.
fn keeps_whole_type(ast: &crate::ast::Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::TypeReference
        | SyntaxKind::ParenthesizedType
        | SyntaxKind::UnionType
        | SyntaxKind::ConditionalType
        | SyntaxKind::IndexedAccessType => true,
        SyntaxKind::TypeOperator => node.operator(ast) == SyntaxKind::ReadonlyKeyword,
        _ => false,
    }
}

/// A step of the walk.
enum Visit {
    /// Find the node's parts and weigh them first.
    Enter(Node),
    /// Weigh the node of these parts, each weighed before.
    Exit(Node, Parts),
}

/// How the checker's type of a part no question is asked of tells it.
enum Told {
    /// Refused for itself wherever it is (a `symbol`, row `symbols`; a
    /// class's value, `typeof C`).
    Own,
    /// Lowered wherever it is (a primitive or a literal).
    Lowered,
    /// Not told.
    Untold,
}

impl Lowerer<'_, '_> {
    /// Whether the refusal of `node` for its type is rooted at an alias of
    /// the script whose declaration was refused, and at nothing of its own
    /// (the module documentation). An application of a generic alias is
    /// no such use (its instance is the checker's, which the alias's
    /// refusal need not be the cause of).
    pub(super) fn is_rooted_at_refused_alias(&mut self, node: Node) -> bool {
        self.rooting(node) == Rooting::Alone
    }

    /// How a refused alias of the script is the root of the refusal of
    /// `node` for its type ([`Rooting`]).
    pub(super) fn rooting(&mut self, node: Node) -> Rooting {
        if self.library.script().is_none() {
            return Rooting::None;
        }
        // (While the script's types are declared, and wherever no answer is
        // kept, a type that writes the alias is the alias's, the base's
        // rule, but where a part the checker's type tells is refused for
        // itself.)
        if !self.keeps_answers() && self.writes_refused_alias(node) {
            let mode = std::mem::replace(&mut self.alias_causes.mode, WalkMode::Lenient);
            let cause = self.cause_of(node);
            self.alias_causes.mode = mode;
            if self.alias_causes.entered >= WALK_BUDGET {
                return Rooting::Alone;
            }
            // (It writes the alias, whatever the walk reached of it.)
            return Rooting::of(Cause {
                alias: true,
                ..cause
            });
        }
        // Whether the use reaches a refused alias at all is asked first,
        // with no question of the lowering's: a use of none is no alias's,
        // whatever its parts are.
        let mode = std::mem::replace(&mut self.alias_causes.mode, WalkMode::Reaching);
        let reached = self.cause_of(node);
        self.alias_causes.mode = mode;
        let cause = if reached.alias && self.keeps_answers() {
            self.cause_of(node)
        } else if reached.alias && reached.own && self.has_errors() {
            // (An application of a generic alias an error stops, `J<{ a:
            // number }>` of a `type J<O> = { a: typeof f; o: O }`: what the
            // checker's type does not tell of an argument is no part of its
            // own, as of the alias's written name.)
            let mode = std::mem::replace(&mut self.alias_causes.mode, WalkMode::Lenient);
            let cause = self.cause_of(node);
            self.alias_causes.mode = mode;
            cause
        } else {
            reached
        };
        // (Past the walks' budget, the base's rule.)
        if self.alias_causes.entered >= WALK_BUDGET {
            return if self.writes_refused_alias(node) {
                Rooting::Alone
            } else {
                Rooting::None
            };
        }
        // (A written `any` of a branch no type decided stays its own.)
        Rooting::of(cause)
    }

    /// Whether the type node `node`, whose type lowers, writes a refused
    /// alias of the script that an operator of it is decided by, beside a
    /// part refused for itself the fixed program would keep (`Exclude<S |
    /// symbol, S>`, `S extends number ? any : 1`): the fixed program, the
    /// alias fixed, refuses it there (I-536). Asked only of a type that
    /// writes such an alias (or applies a generic alias that does), by the
    /// walk's mode where it is asked. Where no answer is kept (while the
    /// script's types are declared, in a generic signature's names), by
    /// the checker's types alone, and the same answer later (a class's
    /// entry and its body agree); a type the alias reaches there is asked
    /// again once the script is lowered ([`Self::report_undecided_types`]).
    pub(super) fn is_decided_by_refused_alias(&mut self, node: Node) -> bool {
        if !is_type_node(self.ast, node) || self.alias_causes.undecided.contains(&node) {
            return false;
        }
        let of_alias = self.has_refused_alias()
            && (self.writes_refused_alias(node) || self.applies_alias_writing_alias(node));
        if self.keeps_answers() {
            return of_alias && self.decided_cause_of(node, self.alias_causes.mode) == Some(true);
        }
        // (A declaration it names may be refused only later: `C` of a member
        // of a class before it.)
        if of_alias && self.decided_cause_of(node, WalkMode::Lenient) == Some(true) {
            return true;
        }
        self.alias_causes.undecided.insert(node);
        self.alias_causes.undecided_order.push(node);
        false
    }

    /// Whether the walk in `mode` finds the type node `node` decided by a
    /// refused alias beside a part of its own (`Some(true)`), of the alias
    /// and of none of its own (`None`: asked again where answers are
    /// kept), or of no alias, or past the walks' budget (`Some(false)`,
    /// the base's rule: the type lowers).
    fn decided_cause_of(&mut self, node: Node, mode: WalkMode) -> Option<bool> {
        let mode = std::mem::replace(&mut self.alias_causes.mode, mode);
        let cause = self.cause_of(node);
        self.alias_causes.mode = mode;
        if self.alias_causes.entered >= WALK_BUDGET || !cause.alias {
            return Some(false);
        }
        (cause.own || cause.any_branch).then_some(true)
    }

    /// Whether the script declares a refused alias of no type parameters,
    /// of those refused so far.
    fn has_refused_alias(&self) -> bool {
        self.alias_causes.any_refused_alias
    }

    /// Notes that the declaration of the script's type `script_type` was
    /// refused: an alias of no type parameters is one the I-536 gate
    /// reads ([`Self::has_refused_alias`]).
    pub(super) fn note_refused_script_type(&mut self, script_type: &ScriptType) {
        if script_type.kind() == DeclarationKind::Alias
            && script_type.declaration.type_parameters(self.ast).is_empty()
        {
            self.alias_causes.any_refused_alias = true;
        }
    }

    /// Reports each type node the walk met where no answer was kept, of a
    /// refused alias and no part of its own by the checker's types alone,
    /// that the walk now finds decided by the alias beside a part of its
    /// own, where no refusal is at it, around it or inside it: the fixed
    /// program refuses it there (I-536). Its construct was lowered as the
    /// base lowers it (the script is refused for the alias either way).
    /// Then the body of each alias of the script that lowered, asked the
    /// same (a generic alias's at its own type parameters).
    pub(super) fn report_undecided_types(&mut self) -> Step<()> {
        if !self.has_refused_alias() || !self.keeps_answers() {
            return Ok(());
        }
        let ast = self.ast;
        let mut asked = std::mem::take(&mut self.alias_causes.undecided_order);
        let bodies: Vec<Node> = self
            .library
            .script()
            .map(|script| {
                script
                    .types()
                    .iter()
                    .filter(|script_type| {
                        script_type.kind() == DeclarationKind::Alias && !script_type.is_refused()
                    })
                    .map(|script_type| script_type.declaration.type_(ast))
                    .collect()
            })
            .unwrap_or_default();
        asked.extend(bodies);
        let mut spans = Vec::new();
        for node in asked {
            if is_type_node(ast, node)
                && (self.writes_refused_alias(node) || self.applies_alias_writing_alias(node))
            {
                spans.push((self.span(node)?, node));
            }
        }
        // (By end, an inner node before the one around it: one refused
        // here overlaps a later one exactly where it ends past that one's
        // start.)
        spans.sort_by_key(|(span, _)| (span.file, span.end, std::cmp::Reverse(span.start)));
        let reported = self.refusal_spans();
        let mut refused_here: Option<Span> = None;
        for (span, node) in spans {
            if reported.overlaps(span)
                || refused_here.is_some_and(|last| last.file == span.file && span.start < last.end)
                || self.decided_cause_of(node, WalkMode::Asking) != Some(true)
            {
                continue;
            }
            let refused = match self.interface_of_index_value(node) {
                Some((interface, signature)) => self.refuse_index_signatures(&interface, signature),
                None => {
                    let t = self.checker.get_type_from_type_node(node);
                    self.refuse_written_type(node, node, t)
                }
            };
            if let Stop::Failed(failure) = refused {
                return Err(Stop::Failed(failure));
            }
            refused_here = Some(span);
        }
        Ok(())
    }

    /// Whether the type node `node` names an alias (generic or not) whose
    /// declaration writes a refused alias of the script, there or through
    /// another alias it names (`type F<T> = T extends S ? 1 : [T]`, whose
    /// `S` decides the branch `F<symbol>` is; `type Q = S extends number ?
    /// 1 : 2`, which lowers and decides `Q extends 1 ? symbol : 1`, I-536).
    /// A walk of the type as written (as [`Self::writes_refused_alias`]'s),
    /// each alias's answer found once for the whole lowering: no charge to
    /// the walks' budget, which a program of many annotations would spend.
    fn applies_alias_writing_alias(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(written) = pending.pop() {
            if written.kind(ast) == SyntaxKind::TypeReference {
                let symbol = self.symbol_at(written.type_name(ast));
                if self.writes_alias_through(symbol) {
                    return true;
                }
            }
            written.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Whether the declaration of the alias `symbol` writes a refused
    /// alias of the script, there or through another alias it names
    /// ([`Self::applies_alias_writing_alias`]). Each
    /// alias's declaration is read once: the aliases met from `symbol` and
    /// the ones each applies are found, and each answered (and kept) at
    /// once, by the ones that write such an alias themselves.
    fn writes_alias_through(&mut self, symbol: SymbolId) -> bool {
        if let Some(known) = self.alias_causes.writes_through.get(&symbol) {
            return *known;
        }
        let ast = self.ast;
        // The aliases met, in order; of each, the aliases it applies.
        let mut met: Vec<SymbolId> = Vec::new();
        let mut applied: FxHashMap<SymbolId, Vec<SymbolId>> = FxHashMap::default();
        let mut writes: FxHashSet<SymbolId> = FxHashSet::default();
        let mut found = vec![symbol];
        while let Some(at) = found.pop() {
            if applied.contains_key(&at) || self.alias_causes.writes_through.contains_key(&at) {
                continue;
            }
            met.push(at);
            let mut targets = Vec::new();
            if let Some(declaration) = self.declared_alias(at) {
                let mut pending = vec![declaration.type_(ast)];
                while let Some(written) = pending.pop() {
                    if written.kind(ast) == SyntaxKind::TypeReference {
                        if self.is_refused_alias_reference(written) {
                            writes.insert(at);
                        } else {
                            targets.push(self.symbol_at(written.type_name(ast)));
                        }
                    }
                    written.for_each_child(ast, |child| {
                        pending.push(child);
                        false
                    });
                }
            }
            found.extend(targets.iter().copied());
            applied.insert(at, targets);
        }
        // (An alias writes one where an alias it applies does: from each
        // that writes one, back to the aliases that apply it, each met
        // once.)
        let mut users: FxHashMap<SymbolId, Vec<SymbolId>> = FxHashMap::default();
        let mut reached: Vec<SymbolId> = Vec::new();
        for at in &met {
            let targets = applied.get(at).map(Vec::as_slice).unwrap_or_default();
            for target in targets {
                users.entry(*target).or_default().push(*at);
            }
            let known = targets
                .iter()
                .any(|target| self.alias_causes.writes_through.get(target) == Some(&true));
            if writes.contains(at) || (known && writes.insert(*at)) {
                reached.push(*at);
            }
        }
        while let Some(at) = reached.pop() {
            for user in users.get(&at).map(Vec::as_slice).unwrap_or_default() {
                if writes.insert(*user) {
                    reached.push(*user);
                }
            }
        }
        for at in met {
            self.alias_causes
                .writes_through
                .insert(at, writes.contains(&at));
        }
        self.alias_causes
            .writes_through
            .get(&symbol)
            .copied()
            .unwrap_or(false)
    }

    /// The declaration of the alias `symbol`, generic or not.
    pub(super) fn declared_alias(&self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::TYPE_ALIAS)
        {
            return None;
        }
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration)
    }

    /// Whether the node `node` (a type node, or a value of a type written
    /// elsewhere, `[new B<symbol>()]`, I-549), refused for a type that names
    /// a refused declaration of the script (whose refusal is its root),
    /// applies a generic declaration of the script to a part refused for
    /// itself, or holds one beside it: the fixed program, that declaration
    /// fixed, refuses it there (I-539). By the checker's types alone, as
    /// the base's rule tells them (`WalkMode::Applying`). A part an error
    /// makes (`[I, typeof f]`) is one too, whose refusal that error covers
    /// ([`Application::Covered`]), unless the fixed program refuses the
    /// whole through another declaration.
    pub(super) fn own_application(&mut self, node: Node) -> Application {
        if self.library.script().is_none() {
            return Application::Elsewhere;
        }
        let writes = if is_type_node(self.ast, node) {
            self.writes_declaration_through_alias(node)
        } else {
            self.has_refused_alias()
        };
        if !writes {
            return Application::Elsewhere;
        }
        let cause = self.applying_cause(node);
        if cause.own {
            Application::Own
        } else if cause.made
            && !cause.through
            && self
                .own_type_of_part(node)
                .is_some_and(|ty| self.names_only_rooted_declarations(ty))
        {
            Application::Covered
        } else {
            Application::Elsewhere
        }
    }

    /// Whether the type node `node` names a refused declaration of the
    /// script that writes a refused alias ([`Self::is_refused_through_alias`])
    /// anywhere in it, each node charged to the walks' budget.
    fn writes_declaration_through_alias(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(written) = pending.pop() {
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return false;
            }
            if written.kind(ast) == SyntaxKind::TypeReference {
                // (One refused for a part of its own as well: a member of it
                // may be of the alias, `W<symbol>["m"]`.)
                let symbol = self.symbol_at(written.type_name(ast));
                if self.is_refused_through_alias(symbol)
                    || (self.is_refused_declaration(symbol) && self.writes_refused_alias_in(symbol))
                {
                    return true;
                }
            }
            written.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// The first of the written type arguments `arguments` of a `new` or an
    /// `extends` of the refused class `class` of the script that the fixed
    /// program refuses, where the class is refused through a refused alias
    /// (I-539).
    pub(super) fn refused_type_argument(
        &mut self,
        class: SymbolId,
        arguments: &[Node],
    ) -> Option<RefusedArgument> {
        if arguments.is_empty() || !self.is_refused_through_alias(class) {
            return None;
        }
        arguments.iter().copied().find_map(|argument| {
            let cause = self.applying_cause(argument);
            if cause.own {
                Some(RefusedArgument::Own(argument))
            } else {
                cause.through.then_some(RefusedArgument::Elsewhere)
            }
        })
    }

    /// The refusal of the call `node` that writes a type argument refused
    /// for itself, of a function refused for a rooted use alone or of a
    /// member of a class that is a root: the fixed program, which lowers
    /// what it calls, refuses the call for it (`f<symbol>(null!)`, I-549).
    pub(super) fn refuse_own_argument_of_rooted(&mut self, node: Node, callee: Node) -> Step<()> {
        let ast = self.ast;
        let arguments: Vec<Node> = node.type_arguments(ast).iter().collect();
        if arguments.is_empty() || !self.has_refused_alias() {
            return Ok(());
        }
        let Some(symbol) = self.expression_facts(callee).and_then(|facts| facts.symbol) else {
            return Ok(());
        };
        let holder = self
            .class_member_declaration(symbol)
            .map(|(_, holder)| self.checker.get_symbol_of_declaration(holder));
        let rooted = match holder {
            Some(class) => self.rooted_search.is_rooted_type_declaration(class),
            None => self.is_rooted_declaration(symbol)?,
        };
        if !rooted {
            return Ok(());
        }
        for argument in arguments {
            if self.applying_cause(argument).own {
                let ty = self.checker.get_type_from_type_node(argument);
                return Err(self.refuse_type_for_itself(node, ty));
            }
        }
        Ok(())
    }

    /// The [`Cause`] of `node` in the `Applying` mode; past the walks'
    /// budget, none, as no part is told to be refused for itself.
    pub(super) fn applying_cause(&mut self, node: Node) -> Cause {
        let mode = std::mem::replace(&mut self.alias_causes.mode, WalkMode::Applying);
        let cause = self.cause_of(node);
        self.alias_causes.mode = mode;
        if self.is_alias_walk_spent() {
            return Cause::default();
        }
        cause
    }

    /// Whether `symbol` names a declaration of the script that was refused.
    pub(super) fn is_refused_declaration(&self, symbol: SymbolId) -> bool {
        self.library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .is_some_and(super::declarations::ScriptType::is_refused)
    }

    /// Whether `symbol` names a declaration of the script that is a root:
    /// a refused alias, or one refused for a covered or rooted stop alone or
    /// only through such declarations, generic or not. Its applications are
    /// weighed by their arguments (I-539, I-549); one refused for a part of
    /// its own keeps the base's one error, `leave_to_alias`. While the
    /// script's types are declared, a declaration of a component is noted
    /// so only once the others are: there, one that writes a refused alias
    /// anywhere in it ([`Self::writes_refused_alias_in`]).
    pub(super) fn is_refused_through_alias(&mut self, symbol: SymbolId) -> bool {
        self.is_generic_root(symbol)
            || self.is_root_declaration(symbol)
            || (!self.alias_causes.settled && self.writes_refused_alias_in(symbol))
    }

    /// Whether the interface `symbol` of the script writes its `this` type,
    /// which is another type in one built of its members (`I & { a: 1 }`):
    /// what it is refused for may be no part of that one. Found once per
    /// interface, its nodes charged to the walks' budget.
    fn writes_this_type(&mut self, symbol: SymbolId) -> bool {
        if let Some(known) = self.alias_causes.of_this_type.get(&symbol) {
            return *known;
        }
        let writes = self
            .interface_declaration(symbol)
            .is_some_and(|declaration| self.names_this_type(declaration));
        self.alias_causes.of_this_type.insert(symbol, writes);
        writes
    }

    /// Whether the refused declaration `symbol` of the script writes a
    /// reference to a refused alias of it: found once per declaration, its
    /// nodes charged to the walks' budget; past it, none.
    fn writes_refused_alias_in(&mut self, symbol: SymbolId) -> bool {
        if let Some(known) = self.alias_causes.through_alias.get(&symbol) {
            return *known;
        }
        let declaration = self
            .library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .filter(|script_type| script_type.is_refused())
            .map(|script_type| script_type.declaration);
        let Some(declaration) = declaration else {
            return false;
        };
        let ast = self.ast;
        let mut writes = false;
        let mut pending = vec![declaration];
        while let Some(node) = pending.pop() {
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                writes = false;
                break;
            }
            if node.kind(ast) == SyntaxKind::TypeReference && self.is_refused_alias_reference(node)
            {
                writes = true;
                break;
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        self.alias_causes.through_alias.insert(symbol, writes);
        writes
    }

    /// Where the type of the parameter `parameter` of a closure (of no
    /// written type, not an implicit `any` it reports) is written, as TypeScript
    /// types it by the closure's context (`getContextuallyTypedParameterType`):
    /// for an argument of a call, the type the resolved signature's
    /// declaration writes its parameter of ([`Self::written_parameter_type`]),
    /// else the other arguments and a member's callee (an instance's, of
    /// what infers its type arguments and of its receiver); the annotation of
    /// the declaration it initializes; an assignment's target; a closure's
    /// written result, of which it is the returned value; the type a cast or
    /// a `satisfies` writes; through a value it
    /// is a part of (an object literal's property, an array literal's
    /// element, a conditional's branch, a returned value), that value's
    /// context (the whole of the type written there).
    fn contextual_source(&mut self, parameter: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        if parameter.kind(ast) != SyntaxKind::Parameter {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(parameter);
        let ty = self.checker.get_type_of_symbol(symbol);
        // (An implicit `any` is an error at the parameter; another is its
        // context's, a refused alias's.)
        if self.checker.ty(ty).flags.intersects(TypeFlags::ANY)
            && !matches!(self.is_error_at(parameter), Ok(false))
        {
            return None;
        }
        let function = parameter.parent(ast);
        // (An object literal's method too, its literal's property.)
        let method = function.kind(ast) == SyntaxKind::MethodDeclaration
            && function.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression;
        if !method
            && !matches!(
                function.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            )
        {
            return None;
        }
        let index = function
            .parameters(ast)
            .iter()
            .position(|each| each == parameter)?;
        let mut inferred = None;
        self.written_context(function, index, &mut inferred)
            .or(inferred)
    }

    /// Where the context of the closure `function` writes the type of its
    /// parameter of index `index` ([`Self::contextual_source`]): the
    /// closure, then each value it is a part of whose type TypeScript takes
    /// from that value's context (an object literal's property, an array
    /// literal's element, a conditional's branch, a closure's returned
    /// value, the argument of a call that returns it, `id(…)`), out to the
    /// context that writes it: a work loop up the parents, as deep as the
    /// source nests. Past a part, the context's whole type. `inferred`
    /// takes what such a call's own arguments are, or the left operand of a
    /// `??`, for one in no context.
    fn written_context(
        &mut self,
        function: Node,
        index: usize,
        inferred: &mut Option<Vec<Node>>,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        // (Of a function type written for the closure itself, the parameter
        // it writes there.)
        let rest = function
            .parameters(ast)
            .iter()
            .nth(index)
            .is_some_and(|parameter| !parameter.dot_dot_dot_token(ast).is_nil());
        let of_written = |written: Node, nested: bool| -> Option<Vec<Node>> {
            let written = present(written)?;
            let parameter = Some(skip_parenthesized_types(ast, written))
                .filter(|written| !nested && !rest && written.kind(ast) == SyntaxKind::FunctionType)
                // (Its own type parameters' bounds are its parameters' too.)
                .filter(|written| written.type_parameters(ast).is_empty())
                .filter(|written| {
                    [*written, function].into_iter().all(|node| {
                        !node
                            .parameters(ast)
                            .iter()
                            .any(|parameter| crate::ast::is_this_parameter(ast, parameter))
                    })
                })
                .and_then(|written| written.parameters(ast).iter().nth(index))
                .filter(|parameter| parameter.dot_dot_dot_token(ast).is_nil())
                .and_then(|parameter| present(parameter.type_(ast)));
            Some(vec![parameter.unwrap_or(written)])
        };
        let mut value = function;
        let mut nested = false;
        loop {
            while value.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                value = value.parent(ast);
            }
            let holder = value.parent(ast);
            match holder.kind(ast) {
                SyntaxKind::PropertyAssignment if holder.initializer(ast) == value => {
                    value = holder.parent(ast);
                    nested = true;
                }
                // (An object literal's method is its literal's property.)
                SyntaxKind::ObjectLiteralExpression
                    if value.kind(ast) == SyntaxKind::MethodDeclaration =>
                {
                    value = holder;
                    nested = true;
                }
                SyntaxKind::ArrayLiteralExpression => {
                    value = holder;
                    nested = true;
                }
                SyntaxKind::ConditionalExpression if holder.condition(ast) != value => {
                    value = holder;
                }
                // (A function called where it is written: of the argument at
                // its parameter's index, or, past a spread or for a rest
                // parameter, of all of them.)
                SyntaxKind::CallExpression if holder.expression(ast) == value => {
                    let arguments: Vec<Node> = holder.arguments(ast).iter().collect();
                    let spread = |each: &Node| each.kind(ast) == SyntaxKind::SpreadElement;
                    return match arguments.get(index) {
                        Some(argument) if !rest && !arguments.iter().any(spread) => {
                            Some(vec![*argument])
                        }
                        _ => Some(arguments),
                    };
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    // (Its position in the signature, past a spread as the
                    // checker counts it.)
                    let mut argument = 0_usize;
                    for each in holder.arguments(ast).iter() {
                        if each == value {
                            break;
                        }
                        let count = argument_count(ast, self.checker, each);
                        argument = argument.saturating_add(count);
                    }
                    let written = if nested {
                        self.written_argument_type(holder, argument)
                    } else {
                        self.written_parameter_type(holder, argument, index)
                    };
                    // (Else of the other arguments, which instantiate a
                    // generic signature, and of a member's callee, whose
                    // receiver instantiates its type's; a function named as
                    // the callee is no value the parameter's type is of.)
                    if let Some(written) = written {
                        return Some(vec![written]);
                    }
                    let callee = holder.expression(ast);
                    let member = matches!(
                        skip_parentheses(ast, callee).kind(ast),
                        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    );
                    // (A spread's elements are of what it spreads.)
                    let mut sources: Vec<Node> = holder
                        .arguments(ast)
                        .iter()
                        .filter(|each| *each != value)
                        .map(|each| match each.kind(ast) {
                            SyntaxKind::SpreadElement => each.expression(ast),
                            _ => each,
                        })
                        .collect();
                    if member || sources.is_empty() {
                        sources.push(callee);
                    }
                    let returned = self.resolved_signature(holder).is_some_and(|signature| {
                        returns_argument(ast, self.checker, holder, signature, argument)
                    });
                    if !returned {
                        return Some(sources);
                    }
                    inferred.get_or_insert(sources);
                    value = holder;
                }
                // (A cast's operand, or a `satisfies`'s: of the type it
                // writes, but a `const` assertion's.)
                SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => {
                    if !super::covering::is_const_assertion(ast, holder) {
                        return of_written(holder.type_(ast), nested);
                    }
                    value = holder;
                }
                SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
                    if holder.initializer(ast) == value =>
                {
                    return of_written(holder.type_(ast), nested);
                }
                // An assignment's value: of its target's type.
                SyntaxKind::BinaryExpression
                    if matches!(
                        holder.operator_token(ast).kind(ast),
                        SyntaxKind::EqualsToken
                            | SyntaxKind::QuestionQuestionEqualsToken
                            | SyntaxKind::BarBarEqualsToken
                            | SyntaxKind::AmpersandAmpersandEqualsToken
                    ) && holder.right(ast) == value =>
                {
                    return Some(vec![holder.left(ast)]);
                }
                // An operand of `??`, `||` or `&&`: of the operator's
                // context; a right one of no such, of the left's type.
                SyntaxKind::BinaryExpression
                    if matches!(
                        holder.operator_token(ast).kind(ast),
                        SyntaxKind::QuestionQuestionToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::AmpersandAmpersandToken
                    ) =>
                {
                    if holder.right(ast) == value
                        && holder.operator_token(ast).kind(ast)
                            != SyntaxKind::AmpersandAmpersandToken
                    {
                        inferred.get_or_insert_with(|| vec![holder.left(ast)]);
                    }
                    value = holder;
                }
                // A closure's returned value (its expression body or a
                // `return`'s): of the function's written result, else of
                // its own context (a closure's, an object literal's
                // method's; a declaration's has none).
                SyntaxKind::ArrowFunction if holder.body(ast) == value => {
                    if let Some(result) = present(holder.type_(ast)) {
                        return Some(vec![result]);
                    }
                    value = holder;
                    nested = true;
                }
                SyntaxKind::ReturnStatement => {
                    let returning = enclosing_function(ast, holder)?;
                    if let Some(result) = present(returning.type_(ast)) {
                        return Some(vec![result]);
                    }
                    value = returning;
                    nested = true;
                }
                _ => return None,
            }
        }
    }

    /// The type node the declaration of the signature `call` resolved to
    /// writes for the parameter of index `index` of its closure argument of
    /// index `argument`: of the function type its own parameter is written
    /// of, the parameter's (`(x: S) => void`'s `S`), else the whole; none
    /// for a generic signature (its instance decides), a rest parameter or
    /// one of no written type; a member of a generic type is such an
    /// instance too.
    fn written_parameter_type(&self, call: Node, argument: usize, index: usize) -> Option<Node> {
        let ast = self.ast;
        let written = self.written_argument_type(call, argument)?;
        let mut inner = written;
        while inner.kind(ast) == SyntaxKind::ParenthesizedType {
            inner = inner.type_(ast);
        }
        if inner.kind(ast) == SyntaxKind::FunctionType {
            let own = inner.parameters(ast).iter().nth(index)?;
            return present(own.type_(ast));
        }
        Some(written)
    }

    /// The type node the declaration of the signature `call` resolved to
    /// writes for its parameter of index `argument`; none for a generic
    /// signature (its instance decides; a member of a generic type is read
    /// at its receiver's type arguments, `Array<T>`'s `forEach`) or a
    /// parameter of no written type; for a rest parameter, its written
    /// array's element.
    fn written_argument_type(&self, call: Node, argument: usize) -> Option<Node> {
        let ast = self.ast;
        let signature = self.resolved_signature(call)?;
        let declaration = self.checker.sig(signature).declaration;
        if declaration.is_nil()
            || !declaration.type_parameters(ast).is_empty()
            || !declaration.parent(ast).type_parameters(ast).is_empty()
        {
            return None;
        }
        let parameters: Vec<Node> = declaration.parameters(ast).iter().collect();
        // (An argument at or past a rest parameter is of its array type's
        // element, `...cbs: ((s: S) => void)[]`'s `(s: S) => void`, or
        // `Array<…>`'s; of no such written array, none.)
        let rest = parameters
            .last()
            .copied()
            .filter(|last| last.dot_dot_dot_token(ast).is_some());
        let rest_index = parameters.len().saturating_sub(1);
        if let Some(rest) = rest
            && argument >= rest_index
        {
            let written = skip_parenthesized_types(ast, present(rest.type_(ast))?);
            return match written.kind(ast) {
                SyntaxKind::ArrayType => Some(written.element_type(ast)),
                // (`Array<CB>`, `ReadonlyArray<CB>`: its element.)
                SyntaxKind::TypeReference => {
                    let name = written.type_name(ast);
                    let arguments: Vec<Node> = written.type_arguments(ast).iter().collect();
                    let array = name.kind(ast) == SyntaxKind::Identifier
                        && matches!(
                            crate::sources::literal_text(name.text(ast)).as_str(),
                            "Array" | "ReadonlyArray"
                        );
                    match arguments.as_slice() {
                        [element] if array => Some(*element),
                        _ => None,
                    }
                }
                _ => None,
            };
        }
        let parameter = parameters.get(argument).copied()?;
        present(parameter.type_(ast))
    }

    /// Charges `count` reads to the walks' budget.
    pub(super) fn charge_alias_walk(&mut self, count: usize) {
        self.alias_causes.entered = self.alias_causes.entered.saturating_add(count);
    }

    /// Whether the walks' budget is spent.
    pub(super) fn is_alias_walk_spent(&self) -> bool {
        self.alias_causes.entered >= WALK_BUDGET
    }

    /// The [`Cause`] of `root`'s type: a work list in post-order, each
    /// node weighed once; refused for itself past the walks' budget.
    fn cause_of(&mut self, root: Node) -> Cause {
        self.alias_causes.root = root;
        let asking = self.is_asking();
        let lenient = matches!(
            self.alias_causes.mode,
            WalkMode::Lenient | WalkMode::Applying
        );
        if !lenient && let Some((cause, _)) = self.kept_cause(root, asking) {
            return cause;
        }
        let mut weighed: FxHashMap<Node, Cause> = FxHashMap::default();
        // The declarations of the type parameters out of scope each node
        // holds, `None` past [`MAX_SCOPES`] (then kept for no other use).
        let mut scopes: FxHashMap<Node, Option<Vec<Node>>> = FxHashMap::default();
        let mut pending = vec![Visit::Enter(root)];
        // The nodes entered and not weighed yet: one met again inside
        // itself (a circular initializer or `typeof`) adds nothing to the
        // causes of the type it is met in.
        let mut entered: FxHashSet<Node> = FxHashSet::default();
        let mut circular = false;
        while let Some(visit) = pending.pop() {
            match visit {
                Visit::Enter(node) => {
                    if weighed.contains_key(&node) {
                        continue;
                    }
                    if !lenient && let Some((cause, held)) = self.kept_cause(node, asking) {
                        weighed.insert(node, cause);
                        scopes.insert(node, Some(held));
                        continue;
                    }
                    if !entered.insert(node) {
                        circular = true;
                        continue;
                    }
                    if self.alias_causes.entered >= WALK_BUDGET {
                        return Cause::OWN;
                    }
                    // (The node, and each member or child its parts are
                    // found among, are charged: `parts_of` reads no more
                    // but what it charges itself.)
                    let read = self.read_children(node);
                    self.charge_alias_walk(read.saturating_add(1));
                    let parts = self.parts_of(node, root, asking);
                    let inner = parts.inner();
                    pending.push(Visit::Exit(node, parts));
                    pending.extend(inner.into_iter().rev().map(Visit::Enter));
                }
                Visit::Exit(node, parts) => {
                    // (Its scopes: its own type parameter's, and its parts'.)
                    let mut held: Option<Vec<Node>> = Some(match &parts {
                        Parts::TypeParameter(Some(container)) => vec![*container],
                        _ => Vec::new(),
                    });
                    for part in parts.inner() {
                        let part = scopes.get(&part).cloned().unwrap_or(Some(Vec::new()));
                        held = merge_scopes(held, part);
                    }
                    self.charge_alias_walk(held.as_ref().map_or(0, Vec::len));
                    let operated = matches!(
                        parts,
                        Parts::Built(_)
                            | Parts::Branches { .. }
                            | Parts::Applied { .. }
                            | Parts::Intersection(_)
                    );
                    let mut cause = self.weigh(node, parts, &weighed);
                    cause.whole &= keeps_whole_type(self.ast, node);
                    let cause = self.with_decided(node, cause, operated);
                    entered.remove(&node);
                    weighed.insert(node, cause);
                    scopes.insert(node, held);
                }
            }
        }
        let cause = weighed.get(&root).copied().unwrap_or_default();
        // (Nothing is kept of a walk at a higher-order call's instance or
        // under a generic signature's names, whose answers are theirs, nor
        // of a lenient one.)
        if !circular && !lenient {
            if asking {
                for (node, cause) in weighed {
                    if let (true, Some(Some(held))) = (cause.is_kept(), scopes.remove(&node)) {
                        self.alias_causes.weighed.insert(node, (cause, held));
                    }
                }
            } else if self.alias_causes.settled {
                self.alias_causes.reached.extend(weighed);
            }
        }
        cause
    }

    /// The [`Cause`] of `node` of `parts`, each weighed before (a part not
    /// weighed yet is a node met again inside itself: the type being
    /// weighed, whose causes are those of its other parts).
    fn weigh(&mut self, node: Node, parts: Parts, weighed: &FxHashMap<Node, Cause>) -> Cause {
        let cause_of = |part: &Node| weighed.get(part).copied().unwrap_or_default();
        let of = |inner: &[Node]| Cause::of_all(inner.iter().map(cause_of));
        match parts {
            Parts::Alias => Cause {
                alias: true,
                ..Cause::default()
            },
            // (An alias's own type may not keep its name, `type A<T =
            // symbol> = T`, whose `A` is a `symbol`: refused for itself.)
            Parts::Through => {
                let symbol = self.symbol_at(node.type_name(self.ast));
                let ty = self.checker.get_type_from_type_node(node);
                let named = self
                    .checker
                    .ty(ty)
                    .alias
                    .as_ref()
                    .is_some_and(|alias| alias.symbol == symbol);
                let own =
                    !named && self.declared_alias(symbol).is_some() && self.own_cause(node).own;
                Cause {
                    own,
                    through: !own,
                    whole: !own && !self.writes_this_type(symbol),
                    ..Cause::default()
                }
            }
            Parts::Root(arguments) => Cause {
                alias: true,
                ..of(&arguments)
            },
            Parts::TypeParameter(_) => Cause {
                generic: true,
                ..Cause::default()
            },
            Parts::ScopedParameter => Cause {
                scoped: true,
                ..self.own_cause(node)
            },
            // (A value made only of nodes met again inside themselves, a
            // recursive call of a function of no written result, is what
            // their other parts make: nothing of its own, I-535.)
            Parts::Made(inner)
                if !inner.is_empty() && inner.iter().all(|part| !weighed.contains_key(part)) =>
            {
                Cause::default()
            }
            Parts::Made(inner) => {
                let all = of(&inner);
                if all.alias || all.generic {
                    all
                } else {
                    self.own_beside(node, all)
                }
            }
            Parts::Built(inner) => {
                let all = of(&inner);
                if all.alias || (all.generic && !self.is_resolved_conditional(node)) {
                    all
                } else {
                    self.own_beside(node, all)
                }
            }
            Parts::Branches {
                all,
                deciding,
                branches,
                any_branch,
            } => {
                let all = of(&all);
                // (One of a type parameter is lowered with both, in order.)
                let branches = if all.generic && !self.is_resolved_conditional(node) {
                    of(&branches)
                } else {
                    Cause::of_either(branches.iter().map(cause_of))
                };
                if !all.alias && !(all.generic && !self.is_resolved_conditional(node)) {
                    let scoped = all.scoped;
                    return self.own_beside(node, Cause { scoped, ..branches });
                }
                let cause = Cause {
                    own: branches.own,
                    through: branches.through,
                    whole: branches.whole,
                    any_branch: any_branch || branches.any_branch,
                    ..all
                };
                // (A function type decides it where no `infer` takes its
                // parts whatever they are; asked only where the deciding
                // types reach the alias.)
                let by_alias = of(&deciding).alias && {
                    let functions_decide = !deciding
                        .iter()
                        .any(|node| self.written_below(*node, Written::Infer));
                    self.is_the_alias(&deciding, functions_decide)
                };
                self.decide_any_branch(node, cause, by_alias)
            }
            Parts::Applied {
                arguments,
                reaching,
                deciding,
                functions_decide,
                body,
                opened,
            } => {
                let all = of(&arguments);
                let body = Self::applied_body_cause(&body, weighed);
                // (Applying: a part of its own the alias writes is refused
                // at the alias, not at the application.)
                let body = if self.alias_causes.mode == WalkMode::Applying && body.own {
                    Cause {
                        own: false,
                        through: true,
                        ..body
                    }
                } else {
                    body
                };
                let taken = Cause::of_all(reaching.iter().map(|part| {
                    let cause = cause_of(part);
                    if opened.contains(part) {
                        cause.opened()
                    } else {
                        cause
                    }
                }));
                if !all.alias
                    && !taken.alias
                    && !body.alias
                    && !(all.generic && !self.is_resolved_conditional(node))
                {
                    // (Of what reaches its instance: `Exclude<number,
                    // symbol>` holds no `symbol`.)
                    return self.own_beside(
                        node,
                        Cause {
                            scoped: all.scoped || body.scoped,
                            ..Cause::of_all([taken, body])
                        },
                    );
                }
                let reaching = taken;
                let cause = Cause {
                    alias: all.alias || reaching.alias || body.alias,
                    own: reaching.own || body.own,
                    generic: all.generic,
                    scoped: all.scoped || body.scoped,
                    any_branch: reaching.any_branch || body.any_branch,
                    decided: all.decided || reaching.decided || body.decided,
                    through: reaching.through || body.through,
                    whole: false,
                    made: reaching.made || body.made,
                };
                let by_alias =
                    of(&deciding).alias && self.is_the_alias(&deciding, functions_decide);
                self.decide_any_branch(node, cause, by_alias)
            }
            Parts::Intersection(parts) => {
                // (One no value is of, `{ k: 1 } & { k: 2 }`: `never`,
                // which lowers, of none of its parts.)
                let ty = self.checker.get_type_from_type_node(node);
                let reduced = self.checker.get_reduced_type(ty);
                if self.checker.ty(reduced).flags.intersects(TypeFlags::NEVER) {
                    let all = of(&parts);
                    return Cause {
                        alias: all.alias,
                        scoped: all.scoped,
                        ..Cause::default()
                    };
                }
                let all = Cause::of_all(parts.iter().map(|part| cause_of(part).opened()));
                if all.alias || all.generic {
                    all
                } else {
                    self.own_beside(node, all)
                }
            }
            Parts::Of(inner) => of(&inner),
            Parts::Body(body) => {
                let of_body = of(&[body]);
                // (One an operator builds may be of a type that keeps no name
                // of its alias, `symbol` of a `type D = S extends number ?
                // symbol : 1`: the use's own there, not that declaration's.)
                // (Where no question is asked, a part not told is no part known
                // to be refused.)
                let told = self.is_asking() || self.alias_causes.mode != WalkMode::Reaching;
                let named = !matches!(
                    skip_parenthesized_types(self.ast, body).kind(self.ast),
                    SyntaxKind::ConditionalType
                        | SyntaxKind::IndexedAccessType
                        | SyntaxKind::TypeReference
                );
                let through = of_body.through || (told && named && of_body.own);
                Cause {
                    own: false,
                    any_branch: false,
                    decided: false,
                    through,
                    whole: through && (named || of_body.whole),
                    // (Of a part an error makes beside no alias, what names
                    // the declaration is refused for the error's.)
                    made: of_body.made && !of_body.alias,
                    ..of_body
                }
            }
            Parts::Own => self.own_cause(node),
            Parts::Refused => Cause::OWN,
        }
    }

    /// The [`Cause`] of the alias body an application is of, `body` its
    /// parts weighed ([`Self::body_parts`]): of a conditional, which the
    /// instance takes one branch of, as of either ([`Cause::of_either`]).
    fn applied_body_cause(body: &[Node], weighed: &FxHashMap<Node, Cause>) -> Cause {
        let cause_of = |part: &Node| weighed.get(part).copied().unwrap_or_default();
        let Some((root, branches)) = body.split_first() else {
            return Cause::default();
        };
        let cause = cause_of(root);
        if branches.is_empty() || !cause.through {
            return cause;
        }
        let either = Cause::of_either(branches.iter().map(cause_of));
        Cause {
            own: either.own,
            through: either.through,
            whole: either.whole,
            ..cause
        }
    }

    /// `cause` of `node`, noted [`Cause::decided`] where `node` is a type
    /// an operator builds (`operated`), of the alias and of a part of its
    /// own, that lowers; a read narrowed from its declared type is of the
    /// type it narrows to, decided by nothing its declaration writes.
    /// Asked only where the walk asks the lowering.
    fn with_decided(&mut self, node: Node, cause: Cause, operated: bool) -> Cause {
        if !self.is_asking() {
            return Cause {
                decided: false,
                ..cause
            };
        }
        if operated {
            let decided = cause.decided
                || (cause.alias && (cause.own || cause.any_branch) && {
                    let ty = self.checker.get_type_from_type_node(node);
                    matches!(self.lowers(ty), Ok(true))
                });
            return Cause { decided, ..cause };
        }
        let narrowed = cause.decided
            && !is_type_node(self.ast, node)
            && !self.is_evolving_read(node)
            && self
                .expression_facts(node)
                .is_some_and(|facts| facts.declared.is_some_and(|declared| declared != facts.ty));
        Cause {
            decided: cause.decided && !narrowed,
            ..cause
        }
    }

    /// Whether the value `node` (an expression, a declaration or its name),
    /// whose type `t` lowers, is of a type a refused alias decides beside a
    /// part refused for itself ([`Cause::decided`]): the fixed program, the
    /// alias fixed, refuses the value there (`[null! as (S extends number ?
    /// symbol : 1)]`, I-549). Not where `t` is no type of the node's (a
    /// view of it), nor where no answer is kept (the base's rule: the
    /// written type is refused at its place).
    pub(super) fn is_value_decided(&mut self, node: Node, t: TypeId) -> bool {
        if !self.has_refused_alias()
            || !self.keeps_answers()
            || is_type_node(self.ast, node)
            || !self.writes_decided_type()
        {
            return false;
        }
        let node = if self.own_type_of_part(node) == Some(t) {
            node
        } else if let Some(body) = self.body_of_result(node, t) {
            body
        } else {
            return false;
        };
        self.is_asked_decided(node) && !self.is_left_to_its_class(node, t)
    }

    /// Whether the value `node` of the type `t` that a refused alias decides is
    /// left to where a class of the script writes the type that decides it
    /// ([`Self::deciding_type_of`]), the base's rule: a member of a declared
    /// class or a parameter of one, whose entry took it before any answer was
    /// kept; a use in a class's member of what another one makes
    /// (`[this.m()]`), or outside of the class (`new C().x`); a name a
    /// parameter's pattern binds, and a use of a parameter in the member; and
    /// what a member of no written result returns, which the fixed program
    /// refuses at the member.
    fn is_left_to_its_class(&mut self, node: Node, t: TypeId) -> bool {
        let ast = self.ast;
        let is_member = |node: Node| {
            present(node.parent(ast))
                .is_some_and(|class| class.kind(ast) == SyntaxKind::ClassDeclaration)
        };
        let of_member = present(node.parent(ast)).is_some_and(|holder| {
            is_member(holder)
                && (node.kind(ast) == SyntaxKind::Parameter || holder.name(ast) == node)
        });
        if is_member(node) || of_member {
            return true;
        }
        let around = self.class_member_around(node, None);
        let Some(deciding) = self.deciding_type_of(node, t) else {
            return false;
        };
        let Some((of, written_in)) = self.class_member_around(deciding, Some(node)) else {
            return false;
        };
        // (A read outside of the class, `new C().x`: covered by the class.)
        let Some((member, place)) = around else {
            return true;
        };
        of != member
            || matches!(written_in, PlaceInMember::Parameter)
            || match place {
                PlaceInMember::Parameter => true,
                PlaceInMember::Returned => member.type_(ast).is_nil(),
                PlaceInMember::Other => false,
            }
    }

    /// The member of the innermost class around `node`, and where in it
    /// `node` is; `None` where it is in none, or in the node `within`. Each
    /// parent read charged; past the walks' budget, none.
    fn class_member_around(
        &mut self,
        node: Node,
        within: Option<Node>,
    ) -> Option<(Node, PlaceInMember)> {
        let ast = self.ast;
        let mut at = node;
        let mut place = PlaceInMember::Other;
        while let Some(parent) = present(at.parent(ast)) {
            self.charge_alias_walk(1);
            if within == Some(at) || self.is_alias_walk_spent() {
                return None;
            }
            if crate::ast::is_class_like(ast, parent) {
                return Some((at, place));
            }
            match at.kind(ast) {
                SyntaxKind::ReturnStatement => place = PlaceInMember::Returned,
                SyntaxKind::Parameter => place = PlaceInMember::Parameter,
                // (Of a function in the member, not of the member.)
                _ if crate::ast::is_function_like(ast, at) => place = PlaceInMember::Other,
                _ => {}
            }
            at = parent;
        }
        None
    }

    /// Whether `node`'s type, asked of the lowering, is one a refused alias
    /// decides beside a part refused for itself ([`Cause::decided`]).
    fn is_asked_decided(&mut self, node: Node) -> bool {
        let mode = std::mem::replace(&mut self.alias_causes.mode, WalkMode::Asking);
        let cause = self.cause_of(node);
        self.alias_causes.mode = mode;
        cause.alias && cause.decided && !self.is_alias_walk_spent()
    }

    /// The type written in what the value `node` is of that a refused alias
    /// decides ([`Self::is_value_decided`] of `t`), as its error names it:
    /// the first of its parts, in their order, that the walk found so, each
    /// read charged to the walks' budget; `None` past it.
    pub(super) fn deciding_type_of(&mut self, node: Node, t: TypeId) -> Option<Node> {
        let ast = self.ast;
        let root = self.body_of_result(node, t).unwrap_or(node);
        let mut seen: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if !seen.insert(node) || !self.is_asked_decided(node) {
                continue;
            }
            if is_type_node(ast, node) {
                return Some(node);
            }
            let read = self.read_children(node);
            self.charge_alias_walk(read.saturating_add(1));
            if self.is_alias_walk_spent() {
                return None;
            }
            let mode = std::mem::replace(&mut self.alias_causes.mode, WalkMode::Asking);
            let parts = self.parts_of(node, root, true).inner();
            self.alias_causes.mode = mode;
            pending.extend(parts.into_iter().rev());
        }
        None
    }

    /// Whether the value `node`, so decided, reads or calls a function, a
    /// method or a getter of the script whose own type is: refused where it
    /// is declared, or in its body, so that a use of it has no error of its
    /// own.
    pub(super) fn reads_decided_function(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let Some(facts) = self.expression_facts(node) else {
            return false;
        };
        let declaration = match node.kind(ast) {
            SyntaxKind::CallExpression => facts
                .signature
                .map(|signature| self.checker.sig(signature).declaration),
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => facts
                .symbol
                .map(|symbol| self.checker.sym(symbol).value_declaration),
            _ => None,
        };
        let Some(declaration) = declaration.and_then(present) else {
            return false;
        };
        matches!(
            declaration.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
        ) && self.is_asked_decided(declaration)
    }

    /// The name of the interface of the script an index signature of whose
    /// writes the value `node`, and that signature, at which the lowering
    /// refuses it.
    fn interface_of_index_value(&self, node: Node) -> Option<(String, Node)> {
        let ast = self.ast;
        let signature = present(node.parent(ast))?;
        let interface = present(signature.parent(ast))?;
        (signature.kind(ast) == SyntaxKind::IndexSignature
            && interface.kind(ast) == SyntaxKind::InterfaceDeclaration)
            .then(|| (self.source_text(interface.name(ast)), signature))
    }

    /// The body of the function `node` is, or the name of, where it writes
    /// no result and `t` is the one its body's values give it (not an
    /// `async` function's or a generator's, whose result is built of them;
    /// nor a method's, whose class is declared before any answer is kept:
    /// the values of its body are refused there).
    fn body_of_result(&mut self, node: Node, t: TypeId) -> Option<Node> {
        let ast = self.ast;
        let function = if crate::ast::is_function_like(ast, node) {
            node
        } else {
            let holder = present(node.parent(ast))?;
            (crate::ast::is_function_like(ast, holder) && holder.name(ast) == node)
                .then_some(holder)?
        };
        if !matches!(
            function.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
        ) || function.type_(ast).is_some()
            || function.asterisk_token(ast).is_some()
            || crate::ast::has_syntactic_modifier(
                ast,
                function,
                crate::prelude::ModifierFlags::ASYNC,
            )
        {
            return None;
        }
        let body = present(function.body(ast))?;
        let signature = self.checker.get_signature_from_declaration(function);
        (self.checker.get_return_type_of_signature(signature) == t).then_some(body)
    }

    /// Whether the script writes a type an operator builds that a refused
    /// alias reaches beside a part of its own: found once, by a walk of its
    /// files, each such outermost type weighed. (Of none, no value is asked
    /// of, [`Self::is_value_decided`].)
    fn writes_decided_type(&mut self) -> bool {
        if let Some(known) = self.alias_causes.any_decided {
            return known;
        }
        let ast = self.ast;
        let mut pending: Vec<Node> = self.modules.roots().collect();
        let mut found = false;
        while let Some(node) = pending.pop() {
            if is_type_node(ast, node) {
                if self.is_decided_by_refused_alias(node) {
                    found = true;
                    break;
                }
                continue;
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        self.alias_causes.any_decided = Some(found);
        found
    }

    /// The [`Cause`] of `node` by its own type, beside parts `all` of no
    /// alias: where no question is asked, a part the checker's type tells
    /// is refused for itself makes `node` so too, whatever its own type
    /// tells.
    fn own_beside(&mut self, node: Node, all: Cause) -> Cause {
        let asking = self.is_asking();
        let own = self.own_cause(node);
        let of_part = !asking && all.own;
        Cause {
            own: own.own || of_part,
            through: !of_part && (own.through || (!asking && all.through)),
            scoped: all.scoped,
            made: own.made || (!asking && all.made),
            ..own
        }
    }

    /// `cause` of the operator type `node`, its written `any` branches
    /// decided where its own type is of no type variable: a part of its
    /// own where that type holds `any` (or where `holds_any` cannot tell,
    /// fail-safe), none where it holds none. Where the alias decides which
    /// branch it is (`by_alias`: a check or extends type of its value,
    /// [`Self::is_the_alias`]), the branch its fix takes is not this
    /// type's: a written `any` branch is a part of its own (fail-safe,
    /// I-536, D-649).
    fn decide_any_branch(&mut self, node: Node, cause: Cause, by_alias: bool) -> Cause {
        if !cause.any_branch {
            return cause;
        }
        if by_alias {
            return Cause {
                own: true,
                any_branch: false,
                ..cause
            };
        }
        // (Of no type parameter written, its type holds none, whatever a
        // function type may be asked. An `any` a literal's type holds may
        // be a part's, not the branch's: left open.)
        let ty = self.checker.get_type_from_type_node(node);
        let varies = self.checker.could_contain_type_variables(ty);
        if varies && (cause.generic || cause.scoped) {
            return cause;
        }
        let holds = super::covering::holds_any(self.checker, ty) != Some(false);
        if varies && holds {
            return cause;
        }
        Cause {
            own: cause.own || holds,
            any_branch: false,
            ..cause
        }
    }

    /// Whether one of the type nodes `deciding` (a conditional's check or
    /// extends type, or the argument of a parameter one names) is of the
    /// value of a refused alias of the script: the alias itself, or a
    /// union, an intersection, a tuple, an array, a type literal's member,
    /// an indexed access or a type operator of it, or a conditional, an
    /// application or an alias that writes it in any form (`W<S>`, `IsNum<S>`,
    /// `ReturnType<() => S>`, `Q` of `type Q = S extends number ? 1 :
    /// 2`): the alias decides the branch taken (`S extends number ? any :
    /// 1`). A function type's (a constructor type's, a method's)
    /// parameters and result decide it only where `functions_decide` (a
    /// conditional whose extends type has no `infer`, `(() => S) extends
    /// (() => number) ? any : 1`): an `infer` may take them whatever they
    /// are (`ReturnType<(y: symbol) => S>`, an application whose
    /// conditional is not read here). Each node charged to the walks'
    /// budget.
    fn is_the_alias(&mut self, deciding: &[Node], functions_decide: bool) -> bool {
        let ast = self.ast;
        let mut pending: Vec<Node> = deciding.to_vec();
        while let Some(node) = pending.pop() {
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return true;
            }
            // (A member of no written type, `{ b; }`.)
            if node.is_nil() {
                continue;
            }
            match node.kind(ast) {
                // (An application, or an alias that writes it: the alias in
                // any form below, each node's answer kept.)
                SyntaxKind::TypeReference => {
                    if self.names_alias_written(node) {
                        return true;
                    }
                    for argument in node.type_arguments(ast).iter() {
                        if self.written_below(argument, Written::Alias) {
                            return true;
                        }
                    }
                }
                SyntaxKind::ParenthesizedType
                | SyntaxKind::NamedTupleMember
                | SyntaxKind::OptionalType
                | SyntaxKind::RestType
                | SyntaxKind::TypeOperator
                | SyntaxKind::PropertySignature => pending.push(node.type_(ast)),
                SyntaxKind::ArrayType => pending.push(node.element_type(ast)),
                SyntaxKind::UnionType | SyntaxKind::IntersectionType => {
                    pending.extend(node.types(ast).nodes(ast).iter());
                }
                SyntaxKind::TupleType => pending.extend(node.elements(ast).iter()),
                SyntaxKind::TypeLiteral => pending.extend(node.members(ast).iter()),
                SyntaxKind::IndexedAccessType => {
                    pending.push(node.object_type(ast));
                    pending.push(node.index_type(ast));
                }
                SyntaxKind::FunctionType
                | SyntaxKind::ConstructorType
                | SyntaxKind::MethodSignature
                | SyntaxKind::CallSignature
                | SyntaxKind::ConstructSignature
                    if functions_decide =>
                {
                    if self.written_below(node, Written::Alias) {
                        return true;
                    }
                }
                // (A conditional the alias decides is of its value: `(S
                // extends number ? 1 : 2) extends 1 ? any : 1`.)
                SyntaxKind::ConditionalType => {
                    if self.written_below(node, Written::Alias) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Whether the type reference `node` names a refused alias of the
    /// script, or an alias that writes one ([`Self::writes_alias_through`]).
    fn names_alias_written(&mut self, node: Node) -> bool {
        if self.is_refused_alias_reference(node) {
            return true;
        }
        let symbol = self.symbol_at(node.type_name(self.ast));
        self.writes_alias_through(symbol)
    }

    /// Whether the type node `root`, or a node below it, writes `what`
    /// (an `infer`, an `any`, or a reference [`Self::names_alias_written`]). Each
    /// node's answer is kept for the lowering (a nested conditional is
    /// read once, whichever conditionals around it ask), each node charged
    /// to the walks' budget once; past it, it is taken to write one.
    pub(super) fn written_below(&mut self, root: Node, what: Written) -> bool {
        let ast = self.ast;
        let mut pending = vec![(root, false)];
        while let Some((node, children_known)) = pending.pop() {
            if self.alias_causes.written.contains_key(&(node, what)) {
                continue;
            }
            if children_known {
                let written = &self.alias_causes.written;
                let mut any = false;
                node.for_each_child(ast, |child| {
                    any = any || written.get(&(child, what)) == Some(&true);
                    false
                });
                self.alias_causes.written.insert((node, what), any);
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return true;
            }
            let itself = match what {
                Written::Infer => node.kind(ast) == SyntaxKind::InferType,
                Written::Any => node.kind(ast) == SyntaxKind::AnyKeyword,
                Written::Alias => {
                    node.kind(ast) == SyntaxKind::TypeReference && self.names_alias_written(node)
                }
            };
            if itself {
                self.alias_causes.written.insert((node, what), true);
                continue;
            }
            pending.push((node, true));
            node.for_each_child(ast, |child| {
                pending.push((child, false));
                false
            });
        }
        self.alias_causes
            .written
            .get(&(root, what))
            .copied()
            .unwrap_or(true)
    }

    /// Whether the type operator `node` is a conditional type the checker
    /// resolved to a type of no type variable (`P extends { k: infer U } ?
    /// U : never` of a `P` of no type parameter, whose `U` is bound inside
    /// it): its own type has an answer, which decides it.
    fn is_resolved_conditional(&mut self, node: Node) -> bool {
        if node.kind(self.ast) != SyntaxKind::ConditionalType {
            return false;
        }
        let ty = self.checker.get_type_from_type_node(node);
        !self.checker.could_contain_type_variables(ty)
    }

    /// A kept answer for `node`, with the scopes it holds: of a walk that
    /// asked, where this one asks, for a use in none of its scopes; where it
    /// asks nothing, of a walk that asked nothing (a walk that asked found
    /// the same alias, but told its other parts by the lowering).
    fn kept_cause(&mut self, node: Node, asking: bool) -> Option<(Cause, Vec<Node>)> {
        if !asking {
            return self
                .alias_causes
                .reached
                .get(&node)
                .map(|cause| (*cause, Vec::new()));
        }
        let (cause, held) = self.alias_causes.weighed.get(&node)?.clone();
        let root = self.alias_causes.root;
        for container in &held {
            let scope = self.container_scope(*container);
            if self.encloses(scope, root) {
                return None;
            }
        }
        Some((cause, held))
    }

    /// Whether the current walk asks the lowering: in its asking mode,
    /// where answers are kept.
    fn is_asking(&self) -> bool {
        self.alias_causes.mode == WalkMode::Asking && self.keeps_answers()
    }

    /// Whether answers are kept for later walks: once the script's types
    /// are declared, out of a higher-order call's instance and a generic
    /// signature's names, whose answers are theirs.
    pub(super) fn keeps_answers(&self) -> bool {
        self.alias_causes.settled
            && self.instance_mapper.is_none()
            && self.renamed_type_parameters.is_empty()
    }

    /// The [`Cause`] of `node` by its own type, with no alias: refused for
    /// itself where the lowering has none of it for a reason of its own
    /// (outside the subset, unsupplied, circular), not where it names a
    /// refused declaration of the script, which is that declaration's.
    /// A type node is of the checker's type from it; an expression of the
    /// type the check recorded; a declaration of its symbol's (refused for
    /// itself where it has none). Where no question is asked, as the
    /// checker's type tells it ([`Told`]).
    fn own_cause(&mut self, node: Node) -> Cause {
        let ty = self.own_type_of_part(node);
        let asking = self.is_asking();
        let Some(ty) = ty else {
            return Cause::OWN;
        };
        // (Of the checker's error type: an error covers it, in the fixed
        // program too, which walks past it as past a rooted use.)
        if self.checker.is_error_type(ty) {
            return Cause::default();
        }
        if !asking {
            let own = match self.told(ty) {
                Told::Own => true,
                Told::Lowered => false,
                Told::Untold => !matches!(
                    self.alias_causes.mode,
                    WalkMode::Lenient | WalkMode::Applying
                ),
            };
            let made = own && self.is_made_by_error(node, ty);
            return Cause {
                own: own && !made,
                made,
                ..Cause::default()
            };
        }
        // (Asked once per type, of the memo with no copy made.)
        if let Some(cause) = self.alias_causes.own_by_type.get(&ty) {
            return *cause;
        }
        let (own, through) = match self.lowers(ty) {
            Ok(true) => (false, false),
            Ok(false) if self.kept_outside(ty) == Outside::ScriptDeclaration => {
                (false, !self.names_only_rooted_declarations(ty))
            }
            Ok(false) | Err(_) => (true, false),
        };
        let cause = Cause {
            own,
            through,
            ..Cause::default()
        };
        self.alias_causes.own_by_type.insert(ty, cause);
        cause
    }

    /// Whether an error makes the type `ty` of the part `node` what the
    /// lowering has none of: it holds an `any` and no `symbol`, and the
    /// error, or a read of a type one made, is in the part or decides what
    /// it declares.
    fn is_made_by_error(&mut self, node: Node, ty: TypeId) -> bool {
        if !self.has_errors() {
            return false;
        }
        let Ok(span) = self.node_span(node) else {
            return false;
        };
        let covering = self.covering();
        let is_symbol = |checker: &crate::prelude::Checker<'_>, part: TypeId| {
            checker.ty(part).flags.intersects(TypeFlags::ES_SYMBOL_LIKE)
        };
        (covering.is_within(span)
            || covering.is_tainted_within(span)
            || covering.is_tainted_declaration(span))
            && super::covering::holds_any(self.checker, ty) == Some(true)
            && crate::type_parts::holds_part(self.checker, ty, is_symbol) == Some(false)
    }

    /// The checker's type of the part `node` ([`Self::own_cause`]).
    fn own_type_of_part(&mut self, node: Node) -> Option<TypeId> {
        let ast = self.ast;
        if is_type_node(ast, node) {
            return Some(self.checker.get_type_from_type_node(node));
        }
        if let Some(facts) = self.expression_facts(node) {
            return Some(facts.ty);
        }
        // (A declaration's name or pattern, `x` of a `for (const x of …)`:
        // its declaration's.)
        let node = if matches!(
            node.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::ObjectBindingPattern
                | SyntaxKind::ArrayBindingPattern
        ) {
            node.parent(ast)
        } else {
            node
        };
        // (An interface's declaration: its declared type.)
        if node.kind(ast) == SyntaxKind::InterfaceDeclaration {
            let symbol = self.checker.get_symbol_of_declaration(node);
            return (!symbol.is_nil()).then(|| self.checker.get_declared_type_of_symbol(symbol));
        }
        // (A declaration: a parameter of no written type, typed by its
        // context; a literal's method or accessor. A `this` parameter has
        // no lowering whatever its type is, O-60.)
        if crate::ast::is_this_parameter(ast, node) {
            return None;
        }
        if matches!(
            node.kind(ast),
            SyntaxKind::Parameter
                | SyntaxKind::VariableDeclaration
                | SyntaxKind::BindingElement
                | SyntaxKind::FunctionDeclaration
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor
        ) {
            let symbol = self.checker.get_symbol_of_declaration(node);
            if !symbol.is_nil() {
                return Some(self.checker.get_type_of_symbol(symbol));
            }
        }
        None
    }

    /// How the checker's type `ty` tells a part where no question is
    /// asked: a `symbol` or an `any` has no lowering anywhere (rows
    /// `symbols`, `any-ban`), an `unknown`, an `object`, a
    /// primitive or a literal one everywhere, and so does an object
    /// literal's type of properties alone, an array, a tuple, a function
    /// type of one plain signature or a union of one of these beside
    /// primitives, each of parts so told (I-535), to [`MAX_TOLD_DEPTH`]
    /// levels, each part charged to the walks' budget, a type told lowered
    /// kept.
    fn told(&mut self, ty: TypeId) -> Told {
        self.told_within(ty, 0)
    }

    /// The types a value of the function type `ty` is lowered by, where it
    /// is one of one plain call signature alone (of no type parameter, no
    /// rest or `this` parameter and no predicate, and no property): its
    /// parameters' and its result.
    fn parts_of_plain_function(&mut self, ty: TypeId) -> Option<Vec<TypeId>> {
        let calls = self
            .checker
            .get_signatures_of_type(ty, SignatureKind::CALL)
            .to_vec();
        let [signature] = calls.as_slice() else {
            return None;
        };
        let signature = *signature;
        let sig = self.checker.sig(signature);
        let parameters = sig.parameters.to_vec();
        let plain = sig.type_parameters.is_empty() && sig.this_parameter.is_nil();
        let plain = plain
            && !sig.flags.intersects(SignatureFlags::HAS_REST_PARAMETER)
            && matches!(
                self.signature_predicate(signature),
                super::structures::SignaturePredicate::Absent
            )
            && self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CONSTRUCT)
                .is_empty()
            && self.checker.get_properties_of_type(ty).is_empty()
            && self.checker.get_index_infos_of_type(ty).is_empty();
        if !plain {
            return None;
        }
        let mut parts = Vec::with_capacity(parameters.len().saturating_add(1));
        for parameter in parameters {
            parts.push(self.checker.get_type_of_symbol(parameter));
        }
        parts.push(self.checker.get_return_type_of_signature(signature));
        Some(parts)
    }

    /// [`Self::told`] of `ty`, `depth` levels below the part's type.
    fn told_within(&mut self, ty: TypeId, depth: u32) -> Told {
        if self.alias_causes.told_lowered.contains(&ty) {
            return Told::Lowered;
        }
        let told = self.tell(ty, depth);
        if matches!(told, Told::Lowered) {
            self.alias_causes.told_lowered.insert(ty);
        }
        told
    }

    /// [`Self::told_within`], unkept.
    fn tell(&mut self, ty: TypeId, depth: u32) -> Told {
        let flags = self.checker.ty(ty).flags;
        if flags.intersects(TypeFlags::ES_SYMBOL_LIKE | TypeFlags::ANY) {
            return Told::Own;
        }
        let lowered = TypeFlags::UNKNOWN
            | TypeFlags::NON_PRIMITIVE
            | TypeFlags::UNDEFINED
            | TypeFlags::NULL
            | TypeFlags::VOID
            | TypeFlags::STRING
            | TypeFlags::NUMBER
            | TypeFlags::BIG_INT
            | TypeFlags::BOOLEAN
            | TypeFlags::LITERAL
            | TypeFlags::NEVER;
        // (An enum's member is a literal; an enum of computed members is
        // not told.)
        if flags.intersects(lowered) && !flags.intersects(TypeFlags::ENUM) {
            return Told::Lowered;
        }
        // (An enum of literal members is the union of them.)
        if flags.intersects(TypeFlags::UNION)
            && flags.intersects(TypeFlags::ENUM_LITERAL)
            && let TypeData::Union(union) = &self.checker.ty(ty).data
            && union.union_or_intersection.types.iter().all(|member| {
                self.checker
                    .ty(*member)
                    .flags
                    .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
            })
        {
            return Told::Lowered;
        }
        if depth >= MAX_TOLD_DEPTH {
            return Told::Untold;
        }
        // (A union of one object type at most beside primitives, `number |
        // undefined`: of its members.)
        let union: Option<Vec<TypeId>> = match &self.checker.ty(ty).data {
            TypeData::Union(union) => Some(union.union_or_intersection.types.to_vec()),
            _ => None,
        };
        if let Some(members) = &union {
            self.charge_alias_walk(members.len());
            let objects = members.iter().filter(|member| {
                self.checker
                    .ty(**member)
                    .flags
                    .intersects(TypeFlags::OBJECT)
            });
            if objects.count() > 1 {
                return Told::Untold;
            }
        } else if !flags.intersects(TypeFlags::OBJECT) {
            return Told::Untold;
        } else if super::built_types::is_refused_shape_type(self.checker, ty) {
            return Told::Own;
        }
        let parts: Vec<TypeId> = if let Some(members) = union {
            members
        } else if self.checker.is_array_type(ty) || self.is_tuple_of_plain_elements(ty) {
            self.checker
                .get_type_arguments(ty)
                .iter()
                .copied()
                .collect()
        } else if self
            .checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL)
            && self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .is_empty()
            && self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CONSTRUCT)
                .is_empty()
            && self.checker.get_index_infos_of_type(ty).is_empty()
        {
            let properties = self.checker.get_properties_of_type(ty);
            properties
                .iter()
                .map(|property| self.checker.get_type_of_symbol(*property))
                .collect()
        } else if let Some(parts) = self.parts_of_plain_function(ty) {
            parts
        } else {
            return Told::Untold;
        };
        self.charge_alias_walk(parts.len());
        for part in parts {
            if self.is_alias_walk_spent()
                || !matches!(
                    self.told_within(part, depth.saturating_add(1)),
                    Told::Lowered
                )
            {
                return Told::Untold;
            }
        }
        Told::Lowered
    }

    /// Whether `ty` is a tuple of required and optional elements alone (one
    /// of a rest or a variadic element is not told).
    fn is_tuple_of_plain_elements(&self, ty: TypeId) -> bool {
        if !self.checker.is_tuple_type(ty) {
            return false;
        }
        let TypeData::TypeReference(reference) = &self.checker.ty(ty).data else {
            return false;
        };
        let TypeData::Tuple(tuple) = &self.checker.ty(reference.object.target).data else {
            return false;
        };
        tuple.element_infos.iter().all(|info| {
            info.flags == ElementFlags::REQUIRED || info.flags == ElementFlags::OPTIONAL
        })
    }

    /// What `node`'s type is written of ([`Parts`]), for the use `root`;
    /// `asking` where the walk asks the lowering.
    fn parts_of(&mut self, node: Node, root: Node, asking: bool) -> Parts {
        let ast = self.ast;
        match node.kind(ast) {
            // A type node.
            SyntaxKind::TypeReference => self.reference_parts(node, root, asking),
            // A tuple of a rest element (`[S, ...number[]]`), a constructor
            // type, and an object type of a construct signature or of a
            // call signature beside members have no lowering whatever their
            // parts are: refused for themselves, wherever they are (no
            // question needed, D-626 (4)).
            SyntaxKind::TupleType if super::covering::has_rest_element(self.checker, node) => {
                Parts::Refused
            }
            SyntaxKind::TupleType => Parts::Made(self.type_parts(node)),
            SyntaxKind::ConstructorType => Parts::Refused,
            SyntaxKind::TypeLiteral if self.is_callable_object(node) => Parts::Refused,
            SyntaxKind::TypeLiteral => Parts::Made(self.type_parts(node)),
            // (The lowering takes a union's members in the checker's order,
            // its primitive ones before the object ones declared later.)
            SyntaxKind::UnionType => {
                let parts = self.type_parts(node);
                Parts::Made(self.in_union_order(parts))
            }
            SyntaxKind::ArrayType
            | SyntaxKind::ParenthesizedType
            | SyntaxKind::OptionalType
            | SyntaxKind::RestType
            | SyntaxKind::NamedTupleMember
            | SyntaxKind::FunctionType => Parts::Made(self.type_parts(node)),
            SyntaxKind::TypeParameter => Parts::Of(self.type_parts(node)),
            SyntaxKind::TypeOperator if node.operator(ast) == SyntaxKind::ReadonlyKeyword => {
                Parts::Made(self.type_parts(node))
            }
            // A `this` parameter (O-60) is refused for itself.
            SyntaxKind::Parameter if crate::ast::is_this_parameter(ast, node) => Parts::Refused,
            // The members of a type literal and the parameters of a
            // signature: of the type each writes, refused for itself where
            // it writes none (an implicit `any`).
            // (A set accessor's type is its parameter's.)
            SyntaxKind::SetAccessor if node.body(ast).is_nil() => Parts::Of(self.type_parts(node)),
            SyntaxKind::Parameter
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodSignature
            | SyntaxKind::GetAccessor
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::IndexSignature
                if node.kind(ast) != SyntaxKind::GetAccessor || node.body(ast).is_nil() =>
            {
                if node.type_(ast).is_some() {
                    Parts::Of(self.type_parts(node))
                } else if node.kind(ast) == SyntaxKind::Parameter && node.initializer(ast).is_some()
                {
                    // (A parameter of no written type is of its default's.)
                    Parts::Of(vec![node.initializer(ast)])
                } else if let Some(source) = self.contextual_source(node) {
                    // (A closure's parameter of no written type, typed by
                    // the closure's context, is made of where the checker
                    // reads that type from, I-534.)
                    // (Each source charged to the walks' budget: a call's
                    // other arguments may be many, for each of many
                    // closures.)
                    self.charge_alias_walk(source.len());
                    Parts::Made(source)
                } else {
                    Parts::Own
                }
            }
            // `infer U` declares a type parameter: no part of its own.
            SyntaxKind::InferType => Parts::TypeParameter(None),
            // A type predicate is of the type it asserts (`y is symbol`).
            SyntaxKind::TypePredicate => Parts::Of(self.type_parts(node)),
            SyntaxKind::IntersectionType => self.intersection_parts(node),
            SyntaxKind::ConditionalType => self.conditional_parts(node),
            SyntaxKind::IndexedAccessType => self.indexed_access_parts(node),
            // `keyof` of a type literal of members of written names is a
            // union of those names, whatever the members' types are: of
            // its own type (I-535).
            SyntaxKind::TypeOperator
                if node.operator(ast) == SyntaxKind::KeyOfKeyword
                    && self.is_of_written_names(node.type_(ast)) =>
            {
                Parts::Own
            }
            // (Of an intersection of others, `keyof (Q & S)`: of what its
            // members are of, not of a type it builds of theirs.)
            SyntaxKind::TypeOperator => {
                let operand = skip_parenthesized_types(ast, node.type_(ast));
                if operand.kind(ast) == SyntaxKind::IntersectionType {
                    Parts::Built(self.type_parts(operand))
                } else {
                    Parts::Built(self.type_parts(node))
                }
            }
            SyntaxKind::MappedType
            | SyntaxKind::TemplateLiteralType
            | SyntaxKind::TemplateLiteralTypeSpan => Parts::Built(self.type_parts(node)),
            // `typeof v`, `typeof o.k`: of where `v`'s or the member's type
            // is written.
            SyntaxKind::TypeQuery => {
                let name = node.expr_name(ast);
                if !matches!(
                    name.kind(ast),
                    SyntaxKind::Identifier | SyntaxKind::QualifiedName
                ) || node.type_arguments(ast).len() > 0
                {
                    return Parts::Own;
                }
                Parts::Made(vec![name])
            }
            // A name of a type query (`o` and `o.k` of `typeof o.k`): of its
            // declaration, or of a member's and its receiver's.
            SyntaxKind::QualifiedName => {
                let symbol = self.symbol_at(node.right(ast));
                self.member_parts(symbol, node.left(ast), None)
            }
            SyntaxKind::Identifier
                if node.parent(ast).kind(ast) == SyntaxKind::TypeQuery
                    || node.parent(ast).kind(ast) == SyntaxKind::QualifiedName =>
            {
                let symbol = self.symbol_at(node);
                self.declared_parts(symbol, None)
            }
            // An interface's own declaration: of its members and of what it
            // extends.
            SyntaxKind::InterfaceDeclaration if self.is_callable_interface(node) => Parts::Refused,
            SyntaxKind::InterfaceDeclaration => Parts::Made(self.interface_parts(node)),
            // An interface it extends (`extends Q`): as a reference to it.
            // (At type arguments, of these too.)
            SyntaxKind::ExpressionWithTypeArguments => {
                let symbol = self.symbol_at(node.expression(ast));
                match self.script_interface(symbol) {
                    Some(declaration) => {
                        let mut parts = vec![declaration];
                        parts.extend(node.type_arguments(ast).iter());
                        Parts::Made(parts)
                    }
                    // (A class's base: of the type arguments it is given,
                    // `extends P<S | symbol>`.)
                    None if node.type_arguments(ast).len() > 0 => {
                        Parts::Made(node.type_arguments(ast).iter().collect())
                    }
                    None => Parts::Own,
                }
            }
            // The `extends` of an interface refused for an inherited
            // member's type: of its bases (I-551).
            SyntaxKind::HeritageClause => Parts::Of(node.types(ast).nodes(ast).iter().collect()),
            // A value.
            _ => {
                let parts = self.value_parts(node);
                self.of_alias_members(parts, root)
            }
        }
    }

    /// The members `parts` of a union, those of no object type first: the
    /// order the checker's union keeps them in, which decides the one the
    /// lowering stops at ([`Cause::of_all`]). A union in parentheses is one
    /// with the union around it: of its members, each charged.
    pub(super) fn in_union_order(&mut self, parts: Vec<Node>) -> Vec<Node> {
        let ast = self.ast;
        let mut flat = Vec::new();
        let mut pending: Vec<Node> = parts.into_iter().rev().collect();
        while let Some(part) = pending.pop() {
            let written = skip_parenthesized_types(ast, part);
            if written.kind(ast) == SyntaxKind::UnionType {
                let members = written.types(ast).nodes(ast);
                self.charge_alias_walk(members.len());
                pending.extend(members.iter().rev());
            } else {
                flat.push(part);
            }
        }
        let mut parts: Vec<(bool, Node)> = flat
            .into_iter()
            .map(|part| {
                let object = self
                    .own_type_of_part(part)
                    .is_some_and(|ty| self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT));
                (object, part)
            })
            .collect();
        parts.sort_by_key(|(object, _)| *object);
        parts.into_iter().map(|(_, part)| part).collect()
    }

    /// `parts` of a value, one that a refused alias of the script writes in
    /// its body (`v.b` of a `v: S` and a `type S = { b: symbol }`) as the
    /// alias's: the fixed program writes another there. Not for a use in
    /// that body.
    fn of_alias_members(&mut self, parts: Parts, root: Node) -> Parts {
        let (Parts::Made(inner) | Parts::Of(inner)) = &parts else {
            return parts;
        };
        let (of_alias, others): (Vec<Node>, Vec<Node>) = inner
            .iter()
            .partition(|part| self.is_written_in_refused_alias(**part, root));
        if of_alias.is_empty() {
            parts
        } else {
            Parts::Root(others)
        }
    }

    /// Whether the type node or type member `part` is written in the body
    /// of a refused alias of the script that is a root, and `root` is not:
    /// each parent on the way charged to the walks' budget.
    pub(super) fn is_written_in_refused_alias(&mut self, part: Node, root: Node) -> bool {
        let ast = self.ast;
        let mut at = part;
        while is_type_node(ast, at)
            || matches!(
                at.kind(ast),
                SyntaxKind::PropertySignature
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::IndexSignature
                    | SyntaxKind::CallSignature
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor
                    | SyntaxKind::Parameter
            )
        {
            self.charge_alias_walk(1);
            at = at.parent(ast);
            if at.is_nil() || self.is_alias_walk_spent() {
                return false;
            }
        }
        if at.kind(ast) != SyntaxKind::TypeAliasDeclaration {
            return false;
        }
        let symbol = self.checker.get_symbol_of_declaration(at);
        if !self.is_root_declaration(symbol) {
            return false;
        }
        let scope = self.container_scope(at);
        !self.encloses(scope, root)
    }

    /// The parts of the type reference `node` ([`Self::parts_of`]).
    fn reference_parts(&mut self, node: Node, root: Node, asking: bool) -> Parts {
        let ast = self.ast;
        if self.is_refused_alias_reference(node) {
            return Parts::Alias;
        }
        // A type parameter is no part of its own out of the use's scope:
        // the lowering writes it by its name where it is in scope, which a
        // question asked of its type alone is not; in the use's scope its
        // own type has an answer.
        // (In a conditional's true branch it is of the check type narrowed to
        // the extends type, `T` of `T extends U ? T : never`: a parameter
        // all the same.)
        let written = self.checker.get_type_from_type_node(node);
        let ty = match &self.checker.ty(written).data {
            TypeData::Substitution(substitution) => substitution.base_type,
            _ => written,
        };
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return if asking && self.is_in_scope_of(ty, root) {
                Parts::ScopedParameter
            } else {
                Parts::TypeParameter(self.cached_scope(ty).map(|scope| scope.0))
            };
        }
        // An application of a generic interface or class is of its type
        // arguments; of a generic alias, a type the alias builds of them
        // (`Partial<{ a: S }>`, `Pick<…>`, a conditional alias).
        let arguments: Vec<Node> = node.type_arguments(ast).iter().collect();
        let symbol = self.symbol_at(node.type_name(ast));
        // (An application of one refused for a covered or rooted stop
        // alone, which the fixed program lowers: a root, as a reference to
        // one of no type parameters is, I-551.)
        if self.alias_causes.mode != WalkMode::Applying && self.is_generic_root(symbol) {
            return match self.application_parts(node, symbol, arguments) {
                Parts::Applied { reaching, .. } => Parts::Root(reaching),
                Parts::Built(arguments) => Parts::Root(arguments),
                _ => Parts::Refused,
            };
        }
        // (Applying: a refused declaration of the script is of the
        // arguments that reach its instance alone.)
        let through_alias = self.is_refused_through_alias(symbol);
        if self.alias_causes.mode == WalkMode::Applying
            && through_alias
            && self.is_refused_declaration(symbol)
        {
            return match self.application_parts(node, symbol, arguments) {
                Parts::Applied { reaching, .. } => Parts::Of(reaching),
                Parts::Built(arguments) => Parts::Of(arguments),
                _ => Parts::Of(Vec::new()),
            };
        }
        let of_alias = !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::TYPE_ALIAS);
        // (A generic alias of no argument is applied to its defaults.)
        // (A reference to a declaration refused otherwise: that refusal's,
        // the root of the use's in the fixed program too; an application of
        // such an alias is a type it builds of its arguments, read below.)
        // (Applying: but of a conditional alias that writes the refused one,
        // whose branch its arguments decide, alone.)
        let builds = match self.applied_alias(symbol) {
            Some(declaration) if self.alias_causes.mode == WalkMode::Applying => {
                let body = skip_parenthesized_types(ast, declaration.type_(ast));
                body.kind(ast) == SyntaxKind::ConditionalType
                    && self.writes_refused_alias_in(symbol)
            }
            Some(_) => true,
            None => {
                of_alias && !arguments.is_empty() && self.alias_causes.mode != WalkMode::Applying
            }
        };
        if self.is_refused_declaration(symbol) && !builds && !through_alias {
            return Parts::Through;
        }
        if arguments.is_empty() && !(of_alias && self.applied_alias(symbol).is_some()) {
            // (An alias of no type parameters that writes the refused alias,
            // there or through another it names: of its body, which the alias
            // may decide, I-536; a part of the body's own is refused there,
            // so that the use is of a declaration refused otherwise, I-551.)
            if let Some(declaration) = self.declared_alias(symbol)
                && (self.is_refused_declaration(symbol) || self.writes_alias_through(symbol))
            {
                return Parts::Body(declaration.type_(ast));
            }
            // (An interface of the script: of its members, which may write
            // the alias.)
            return match self.script_interface(symbol) {
                Some(declaration) => Parts::Made(vec![declaration]),
                None => Parts::Own,
            };
        }
        if of_alias {
            self.application_parts(node, symbol, arguments)
        } else {
            Parts::Made(arguments)
        }
    }

    /// Whether the type parameter `ty` is declared by a node that encloses
    /// `root` (the use is lowered in its scope). Each type parameter's
    /// scope is found once, and the use's file once per use.
    fn is_in_scope_of(&mut self, ty: TypeId, root: Node) -> bool {
        match self.cached_scope(ty) {
            Some((container, file, start, end)) => {
                self.encloses((container, file, start, end), root)
            }
            None => false,
        }
    }

    /// [`Self::scope_of`] of `ty`, found once per type parameter.
    fn cached_scope(&mut self, ty: TypeId) -> Option<(Node, Node, i32, i32)> {
        match self.alias_causes.scopes.get(&ty) {
            Some(scope) => *scope,
            None => {
                let scope = self.scope_of(ty);
                self.alias_causes.scopes.insert(ty, scope);
                scope
            }
        }
    }

    /// Whether the scope `scope` (a declaration, its file and extent)
    /// encloses the use `root`: in it, and not the declaration itself (a
    /// generic closure's own value is out of its scope). The use's file is
    /// found once per use.
    fn encloses(&mut self, scope: (Node, Node, i32, i32), root: Node) -> bool {
        let ast = self.ast;
        let (container, file, start, end) = scope;
        // (Nor its own name, refused for a nested function's type, I-551.)
        if root == container || container.name(ast) == root {
            return false;
        }
        let root_file = match self.alias_causes.root_file {
            Some((cached, root_file)) if cached == root => root_file,
            _ => {
                let root_file = crate::ast::get_source_file_of_node(ast, root);
                self.alias_causes.root_file = Some((root, root_file));
                root_file
            }
        };
        root_file == file && start <= root.pos(ast) && root.end(ast) <= end
    }

    /// The scope of the declaration `container` of type parameters, found
    /// once per declaration ([`Self::encloses`]).
    fn container_scope(&mut self, container: Node) -> (Node, Node, i32, i32) {
        let ast = self.ast;
        if let Some(scope) = self.alias_causes.containers.get(&container) {
            return *scope;
        }
        let scope = (
            container,
            crate::ast::get_source_file_of_node(ast, container),
            container.pos(ast),
            container.end(ast),
        );
        self.alias_causes.containers.insert(container, scope);
        scope
    }

    /// The declaration of the type parameter `ty`'s scope, its file and
    /// its extent: the signature, the function, the class or the alias
    /// that declares it (not a type node's own, `infer U` or a mapped
    /// type's key, bound inside a type).
    fn scope_of(&mut self, ty: TypeId) -> Option<(Node, Node, i32, i32)> {
        let ast = self.ast;
        let symbol = self.checker.ty(ty).symbol;
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(symbol).declarations.first().copied()?;
        if declaration.kind(ast) != SyntaxKind::TypeParameter {
            return None;
        }
        let container = declaration.parent(ast);
        if container.is_nil() || is_type_node(ast, container) {
            return None;
        }
        let file = crate::ast::get_source_file_of_node(ast, container);
        Some((container, file, container.pos(ast), container.end(ast)))
    }

    /// Whether the type node `node` is written in the scope the current
    /// walk's use is in: inside the declaration of type parameters nearest
    /// around `node`, or one of none.
    pub(super) fn is_written_in_scope(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let root = self.alias_causes.root;
        let mut around = node.parent(ast);
        while around.is_some() {
            self.charge_alias_walk(1);
            if !around.type_parameters(ast).is_empty() {
                let scope = self.container_scope(around);
                return self.encloses(scope, root);
            }
            around = around.parent(ast);
        }
        true
    }

    /// How many members, elements or children `parts_of` reads to find
    /// `node`'s parts (the walk's budget charges them).
    fn read_children(&self, node: Node) -> usize {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => node.properties(ast).len(),
            SyntaxKind::ArrayLiteralExpression => node.elements(ast).len(),
            SyntaxKind::TypeLiteral => node.members(ast).len().saturating_mul(2),
            _ => {
                let mut children = 0usize;
                node.for_each_child(ast, |_| {
                    children = children.saturating_add(1);
                    false
                });
                children
            }
        }
    }

    /// Whether the type literal `node` has a construct signature, a call
    /// signature beside other members, or a generic member the runtime
    /// calls itself (`toString`, `valueOf`, D-339, `structures`'
    /// `calls_a_generic_member_implicitly`): an object
    /// type the lowering has no form for whatever its parts are (a function
    /// type is one call signature alone).
    fn is_callable_object(&mut self, node: Node) -> bool {
        let literal = super::covering::is_callable_literal(self.ast, node);
        let ty = self.checker.get_type_from_type_node(node);
        self.is_callable_shape(ty, literal)
    }

    /// Whether the interface `declaration` is of a generic member the
    /// runtime calls itself (`toString`, `valueOf`, D-339): the criterion
    /// of a type literal's shape that an interface shares (an interface of
    /// a call signature beside members lowers, a literal of one does not),
    /// of its declared type, its bases' members too.
    pub(super) fn is_callable_interface(&mut self, declaration: Node) -> bool {
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        if symbol.is_nil() {
            return false;
        }
        let ty = self.checker.get_declared_type_of_symbol(symbol);
        self.is_callable_shape(ty, false)
    }

    /// The shape of no lowering whatever its parts are, of an object type
    /// written as a literal (a construct signature, a call signature beside
    /// other members: `literal`, `covering`'s `is_callable_literal`) or
    /// declared as an interface too (a generic member the runtime calls
    /// itself: `toString`, `valueOf`, D-339, `structures`'
    /// `calls_a_generic_member_implicitly`, of the checker's type `ty`,
    /// asked once per type).
    fn is_callable_shape(&mut self, ty: TypeId, literal: bool) -> bool {
        let implicit_generic = match self.alias_causes.callable_by_type.get(&ty) {
            Some(answer) => *answer,
            None => {
                let answer = self.calls_a_generic_member_implicitly(ty);
                self.alias_causes.callable_by_type.insert(ty, answer);
                answer
            }
        };
        literal || implicit_generic
    }

    /// Whether the type node `node` is a type literal of properties and
    /// methods alone, each of a name written literally (whose keys are
    /// those names), each member read charged.
    pub(super) fn is_literal_of_written_names(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let literal = skip_parenthesized_types(ast, node);
        if literal.kind(ast) != SyntaxKind::TypeLiteral {
            return false;
        }
        let members = literal.members(ast);
        self.charge_alias_walk(members.len());
        members.iter().all(|member| {
            matches!(
                member.kind(ast),
                SyntaxKind::PropertySignature | SyntaxKind::MethodSignature
            ) && super::alias_values::literal_name(ast, member.name(ast)).is_some()
        })
    }

    /// Whether the keys of the type node `node` are names written in it: a
    /// type literal, an interface or an intersection of these.
    fn is_of_written_names(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(node) = pending.pop() {
            let object = skip_parenthesized_types(ast, node);
            if object.kind(ast) == SyntaxKind::IntersectionType {
                let parts = self.type_parts(object);
                self.charge_alias_walk(parts.len());
                pending.extend(parts);
            } else if !self.is_literal_of_written_names(object)
                && !self.is_interface_of_written_names(object)
            {
                return false;
            }
        }
        true
    }

    /// Whether the type node `node` names an interface of the script that
    /// extends none, of properties and methods of written names alone, at
    /// whatever type arguments ([`Self::is_literal_of_written_names`]).
    fn is_interface_of_written_names(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let object = skip_parenthesized_types(ast, node);
        if object.kind(ast) != SyntaxKind::TypeReference {
            return false;
        }
        let symbol = self.symbol_at(object.type_name(ast));
        if let Some(known) = self.alias_causes.of_written_names.get(&symbol) {
            return *known;
        }
        let Some(declaration) = self.interface_declaration(symbol) else {
            return false;
        };
        let written = self.interface_parts(declaration).into_iter().all(|member| {
            matches!(
                member.kind(ast),
                SyntaxKind::PropertySignature | SyntaxKind::MethodSignature
            ) && super::alias_values::literal_name(ast, member.name(ast)).is_some()
        });
        self.alias_causes.of_written_names.insert(symbol, written);
        written
    }

    /// The type nodes `node` is written of: its children that are type
    /// nodes, members or parameters of signatures, or type parameters.
    pub(super) fn type_parts(&self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let mut parts = Vec::new();
        node.for_each_child(ast, |child| {
            if is_type_node(ast, child)
                || matches!(
                    child.kind(ast),
                    SyntaxKind::Parameter
                        | SyntaxKind::PropertySignature
                        | SyntaxKind::MethodSignature
                        | SyntaxKind::GetAccessor
                        | SyntaxKind::SetAccessor
                        | SyntaxKind::CallSignature
                        | SyntaxKind::ConstructSignature
                        | SyntaxKind::IndexSignature
                        | SyntaxKind::TypeParameter
                )
            {
                parts.push(child);
            }
            false
        });
        parts
    }

    /// Whether the type `node` writes names an alias of the script whose
    /// declaration was refused anywhere in it (I-456), the base's rule,
    /// while the script's types are declared, where the walk asks no
    /// question of the lowering's (its answers then depend on what the
    /// build met before): of a cast or a `satisfies`, the type it writes;
    /// of a call or a `new`, its type arguments; any other node that is no
    /// type writes none. Bounded by the size of the types written.
    fn writes_refused_alias(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending: Vec<Node> = match node.kind(ast) {
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression => vec![node.type_(ast)],
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression => node.type_arguments(ast).iter().collect(),
            _ if is_type_node(ast, node) => vec![node],
            _ => return false,
        };
        pending.retain(|written| !written.is_nil());
        while let Some(written) = pending.pop() {
            if written.kind(ast) == SyntaxKind::TypeReference
                && self.is_refused_alias_reference(written)
            {
                return true;
            }
            written.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Whether the type reference `node` names an alias of the script, of
    /// no type parameters, whose declaration was refused (I-456). (Of an
    /// alias that declares type parameters, a reference is an
    /// application, of the checker's instance, which the alias's refusal
    /// need not be the cause of: `First<[symbol, string]>` of a
    /// conditional `First` is `symbol`, and so is `G` of a `G<T =
    /// symbol>`. One a function's block declares is read at the
    /// function's own type parameters: its body.)
    ///
    /// So is a reference to a declaration of no type parameters refused for
    /// a covered or rooted stop alone, or only through such declarations
    /// (`RootedSearch::note_type`, I-542): the fixed program lowers it.
    pub(super) fn is_refused_alias_reference(&mut self, node: Node) -> bool {
        let symbol = self.symbol_at(node.type_name(self.ast));
        self.is_root_declaration(symbol)
    }
}

/// The function a `return` statement `statement` returns from: the
/// innermost function-like declaration around it.
fn enclosing_function(ast: &crate::ast::Ast, statement: Node) -> Option<Node> {
    let mut node = statement.parent(ast);
    while !node.is_nil() {
        if matches!(
            node.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor
                | SyntaxKind::Constructor
        ) {
            return Some(node);
        }
        node = node.parent(ast);
    }
    None
}
