//! What a guard's body may write a member by (D-1012, D-1269): the proofs of
//! `members` and `every` hold a test where the body returns only if nothing
//! it runs in between writes what the test showed (`writes`). So the search
//! follows every call that is written: to a function or a class of the
//! program by the declaration its name always holds, to a method by the
//! class it is called on and those that override it, to the prelude's own by
//! what is called (a global function, a method of a global object, of a
//! primitive, of an array, or of a `Set`, `Map` or `RegExp` made where the
//! name is declared). A call it cannot follow so (a method of a value that
//! the program may implement, as an `Iterator`'s `next`; a function held by
//! a parameter) may write anything.
//!
//! A function's own body is read once ([`Rules::acts_of`]), and what it and
//! all it runs write is one list ([`Rules::effects_of`]): each member's name
//! and the type of the value written, whatever the object.
//!
//! What it does not own: what runs with no call written (a getter, an
//! iterator, a `toString`), which TypeScript's own narrowing asks nothing
//! of either (row `implicit-calls`), and which test a write undoes
//! (`writes`).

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::Rules;
use super::members::{past_marks, past_written};
use super::missing::{
    Added, Answers, Apart, Ends, Fields, Given, Held, Hidden, Implicit, Lacks, Lengths,
    OwnShortened, Reached, Runs, Shortened, Shorteners, Steps, Stores, Unshown,
};
use super::stale::Stale;
use super::throws::Within;
use crate::ast::{
    Ast, get_class_extends_heritage_element, get_combined_modifier_flags, get_containing_function,
    get_function_flags, get_immediately_invoked_function_expression, get_source_file_of_node,
    get_this_container, is_access_expression, is_assignment_expression, is_class_like,
    is_external_module, is_function_like, is_node_descendant_of, is_static, is_var_const,
    skip_parentheses,
};
use crate::prelude::{
    ModifierFlags, Name, Node, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
    TypePredicateId, TypePredicateKind,
};

/// The prelude's methods that write the object they are called on, or the
/// one they are given.
const WRITERS: [&str; 11] = [
    "assign",
    "copyWithin",
    "defineProperty",
    "fill",
    "pop",
    "push",
    "reverse",
    "shift",
    "sort",
    "splice",
    "unshift",
];

/// The methods of a `Map` or a `Set` that run no function they are given; the
/// first change how many it has.
const COLLECTION: [&str; 9] = [
    "add", "clear", "delete", "set", "entries", "get", "has", "keys", "values",
];
const RESIZES: usize = 4;

/// Whether a method of the name `method` may change the array or the collection it is called on.
pub(super) fn may_change_its_own(method: &str) -> bool {
    WRITERS.contains(&method)
        || COLLECTION
            .iter()
            .take(RESIZES)
            .any(|&resizing| resizing == method)
}

/// Whether `method` is one of [`WRITERS`].
pub(super) fn is_writer(method: &str) -> bool {
    WRITERS.contains(&method)
}

/// The writes that are told apart of one function and all it runs: past
/// them it may write anything.
const EFFECTS: usize = 64;
/// The overriding methods one call is followed to, and the names a function
/// is followed through.
const FOLLOWED: usize = 16;

/// The methods of an array, a `Set` or a `Map` that return the object they
/// are called on.
pub(super) const RETURNS_ITSELF: [&str; 7] = [
    "add",
    "copyWithin",
    "fill",
    "reverse",
    "set",
    "sort",
    "valueOf",
];

/// The types of the values that are no object.
pub(super) const PRIMITIVE: TypeFlags = TypeFlags::STRING_LIKE
    .union(TypeFlags::NUMBER_LIKE)
    .union(TypeFlags::BIG_INT_LIKE)
    .union(TypeFlags::BOOLEAN_LIKE)
    .union(TypeFlags::NULLABLE)
    .union(TypeFlags::VOID);

/// Which member a write is of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Key {
    /// The one of this name.
    Named(Name),
    /// An element of an array, whichever.
    Element,
    /// Any.
    Any,
}

/// What a write puts in a member.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Value {
    /// A value of this type.
    Told(TypeId),
    /// What another element of the array was, or nothing where it was the
    /// last.
    Moved,
    /// Nothing: the member is deleted.
    Removed,
    /// It is not told.
    Unknown,
}

/// A write of a member of an object, whichever it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Effect {
    pub(super) key: Key,
    pub(super) value: Value,
    /// The type the member is declared with where it is written, if it is
    /// told.
    pub(super) target: Option<TypeId>,
    /// Whether it is written through a cast, which may give the object a type
    /// that it was not declared with.
    pub(super) through_cast: bool,
    /// The name whose value it is written into, `NIL` for `this`, where a cast
    /// gives that value another type, in place or by a `const` of the cast.
    pub(super) cast_from: Option<SymbolId>,
    /// What the array whose `length` it writes is declared to hold, if it
    /// writes one's.
    pub(super) cut: Option<TypeId>,
    /// Whether it adds an element at the end of an array, and leaves the others.
    pub(super) adds: bool,
}

impl Effect {
    /// Whether it is written through a cast of the value that `name` holds.
    pub(super) fn is_cast_of(&self, name: Option<SymbolId>) -> bool {
        self.cast_from.is_some() && self.cast_from == name
    }
}

/// What a function and all it runs write.
#[derive(Clone, Default)]
pub(super) struct Effects {
    pub(super) writes: Vec<Effect>,
    /// Whether it may write anything else.
    pub(super) unknown: bool,
}

impl Effects {
    fn add(&mut self, effect: Effect) {
        if self.unknown || self.writes.contains(&effect) {
            return;
        }
        if self.writes.len() >= EFFECTS {
            self.unknown = true;
            self.writes.clear();
            return;
        }
        self.writes.push(effect);
    }

    fn join(&mut self, other: &Self) {
        self.unknown |= other.unknown;
        for &effect in &other.writes {
            self.add(effect);
        }
        if self.unknown {
            self.writes.clear();
        }
    }
}

/// What a place in a body does.
#[derive(Clone, Copy)]
pub(super) enum Doing {
    Writes(Effect),
    /// It runs this function or class of the program.
    Runs(Node),
    /// It may write anything.
    Unknown,
}

/// A place in a body that writes, or runs what may.
#[derive(Clone, Copy)]
pub(super) struct Act {
    /// The write, or the call.
    pub(super) node: Node,
    /// Where it is done: itself, or the outermost call that is given the
    /// function it is in; none where the flow of the body has no node for
    /// it.
    pub(super) at: Option<Node>,
    /// Whether a function given to the call does it, not the called one.
    pub(super) given: bool,
    /// The name whose value, or a part of it, it writes, `NIL` for `this`, where
    /// no cast is on the way from it and the body itself writes it.
    pub(super) of: Option<SymbolId>,
    /// The member written, where the body itself assigns it.
    pub(super) target: Option<Node>,
    /// Whether it is a call that is given a value through a cast, so that what
    /// it runs may write the value at a type it was not declared with.
    pub(super) through_cast: bool,
    pub(super) doing: Doing,
}

/// The functions and classes of the program whose search has an answer.
#[derive(Default)]
pub(super) struct Writers {
    /// What each itself does: its body is read once.
    acts: FxHashMap<Node, Rc<[Act]>>,
    /// What each that was asked about writes, with all it runs.
    effects: FxHashMap<Node, Rc<Effects>>,
    /// The members of the program's classes that are functions, or may hold
    /// one, by name: read once a method is called.
    methods: Option<Rc<FxHashMap<Name, Vec<Node>>>>,
    /// The names of the members that the program gives by a getter, once they
    /// are asked for; none where one has no name that is written.
    getters: Option<Option<Rc<FxHashSet<Name>>>>,
    /// Whether nothing but its name holds the object that the `const` of each
    /// symbol asked about is given.
    alone: FxHashMap<SymbolId, bool>,
    /// [`Rules::held_alone_by`], by the name.
    pub(super) kept: FxHashMap<SymbolId, bool>,
    /// What each object that a guard reads may be, by what declares it or reads it, and the guard.
    pub(super) makers: FxHashMap<(Node, Node), Option<Rc<Reached>>>,
    /// Whether what an expression is, or copies, may hold what no type says, for the same guards;
    /// none where what it copies is not told.
    pub(super) hiding: FxHashMap<(Node, Node), Option<bool>>,
    /// The functions that throw nothing, of those asked about (`throws`), each
    /// with what it is given that may be missing.
    pub(super) quiet: FxHashSet<(Node, Given)>,
    /// The calls of each function asked about that may shorten an array that is held so,
    /// or give another in its place (`missing`).
    pub(super) shorteners: FxHashMap<(Node, Held, Apart), Option<Shortened>>,
    /// Those that shorten what one name alone holds, by how what is read of it is held.
    pub(super) own_shorteners: FxHashMap<(SymbolId, Held), Option<OwnShortened>>,
    /// Where each function runs what may shorten an array with no call, what each runs so,
    /// and whether what it calls does.
    pub(super) hidden: FxHashMap<(Node, Held), Option<Hidden>>,
    pub(super) unshown: FxHashMap<Node, Rc<[Unshown]>>,
    pub(super) runs_hidden: FxHashMap<(Node, Held), bool>,
    /// Whether each function asked about runs anything with no call.
    pub(super) runs_unshown: FxHashMap<Node, bool>,
    /// The calls of each function asked about, where nothing else is done with it.
    pub(super) calls: FxHashMap<Node, Option<Rc<[Node]>>>,
    /// Whether each call asked about is given what is evaluated with nothing run.
    pub(super) plain_calls: FxHashMap<Node, bool>,
    /// The names that each function asked about writes a member or an element of.
    pub(super) roots_written: FxHashMap<Node, Option<Rc<FxHashSet<SymbolId>>>>,
    /// How the functions within the one that declares each name asked about step it.
    pub(super) steps: FxHashMap<SymbolId, Option<Rc<Steps>>>,
    /// The arrays whose lengths others are compared with.
    pub(super) lengths: Lengths,
    /// The functions of the program that are run with no call.
    pub(super) implicit: Option<Rc<Implicit>>,
    /// Whether each function asked about, called where it is written, calls itself.
    pub(super) runs_itself: FxHashMap<Node, bool>,
    /// The calls of each function past which an array may be longer.
    pub(super) growers:
        FxHashMap<(Node, Held, Option<SymbolId>, Option<TypeId>), Option<Shorteners>>,
    /// Whether each function asked about is run by the one around it alone.
    pub(super) run_within: FxHashMap<Node, bool>,
    /// Whether each variable asked about holds whole numbers alone, and what is told of
    /// the indices and the lengths asked about (`missing`).
    pub(super) whole: FxHashMap<SymbolId, bool>,
    /// Those of them that may grow until they are no number a list has as many of (`i += i`).
    pub(super) grown: FxHashSet<SymbolId>,
    /// Those of them that something is taken from.
    pub(super) falls: FxHashSet<SymbolId>,
    /// And those that may be `NaN`, of what grew.
    pub(super) no_number: FxHashSet<SymbolId>,
    /// Whether a name of any number is told to be no `NaN` where something is read.
    pub(super) numbers_told: FxHashMap<(Node, SymbolId), bool>,
    /// The condition that each call that stands alone asserts, if it is followed
    /// (`asserted`).
    pub(super) asserted: FxHashMap<Node, Option<Node>>,
    /// What the conditions asserted anywhere test that may change since (`stale`).
    pub(super) stale: Option<Rc<Stale>>,
    /// The values that each such variable is given.
    pub(super) given: FxHashMap<SymbolId, Option<Rc<[Added]>>>,
    pub(super) least: Answers,
    pub(super) ends: Ends,
    /// Whether a limit, or a question that asks itself, may have made the last answer `false`.
    pub(super) is_cut: bool,
    /// What the value of each name, or what each function gives back, may be that is
    /// missing, of those asked about: through so many names more, in the functions
    /// that are being run (`missing`).
    pub(super) missing: FxHashMap<(Node, usize, Within), Lacks>,
    /// As `missing`, of each value that a mark or a cast is written on.
    pub(super) marked: FxHashMap<(Node, usize, Within), Lacks>,
    /// Whether a mark or a cast of the program may hide a `null`.
    pub(super) hides_null: Option<bool>,
    /// Whether an object may be of each two types asked about, by how deep they are compared.
    pub(super) both: FxHashMap<(TypeId, TypeId, usize), bool>,
    /// What each field of a class asked about is given where it is declared that is missing.
    pub(super) fields: FxHashMap<Node, Lacks>,
    /// How many of them, each given by the one before it, are being asked of.
    pub(super) fields_open: usize,
    /// Whether what each copy asked about is of may be missing, and how many of them, each of what the
    /// one before it copies, are being asked of.
    pub(super) copies: FxHashMap<(Node, Node, Within), Option<bool>>,
    pub(super) copies_open: usize,
    /// Whether one of them was asked of while it was, and taken not to be.
    pub(super) is_copy_assumed: bool,
    /// The uses of `this` of a function, or none where it reads its base's by `super`.
    pub(super) uses_of_this: FxHashMap<Node, Option<Rc<[Node]>>>,
    /// Whether a function is given to nothing that keeps it, or that is not told.
    pub(super) called_alone: FxHashMap<Node, bool>,
    /// The types that what is given to each parameter is cast from.
    pub(super) casts_given: Option<Rc<FxHashMap<SymbolId, Vec<TypeId>>>>,
    /// The fields of the program's classes that are given no literal, by their names (`missing`).
    pub(super) fields_marked: Option<Rc<Fields>>,
    /// Whether what a type of the program says is there is (`trusted`), and the types of the texts
    /// that it stores, each by the name of the member, if one is told.
    pub(super) types_kept: Option<bool>,
    pub(super) texts_stored: Vec<(Option<Name>, TypeId)>,
    /// The calls that each function asked about is told to be run by.
    pub(super) runs_told: FxHashMap<Node, FxHashSet<Runs>>,
    /// What is told of those alone, and whether this is that; and the work left of what asking of
    /// them has, once it was begun.
    pub(super) apart: Option<Box<Writers>>,
    pub(super) is_apart: bool,
    pub(super) told_left: Option<usize>,
    /// Whether the functions of the literal that each `const` asked about is given are those
    /// that it is written with.
    pub(super) keeps_functions: FxHashMap<SymbolId, bool>,
    /// What a member of an object that the guard, or what it runs, stores where one of the type is
    /// read may be that is missing.
    pub(super) another: FxHashMap<(Node, TypeId, Option<Name>), Lacks>,
    /// The functions whose values are being asked about, each with what it is given that may be
    /// missing, how many around it are not, and what runs it; and whether one was taken to give
    /// what is there as it was asked again.
    pub(super) asked_returns: Vec<(Node, Given, usize, Runs)>,
    pub(super) is_assumed: bool,
    /// Which of what each read asked about may be that is missing the ways to it leave untold.
    pub(super) told: FxHashMap<(Node, usize, Lacks, Within), Lacks>,
    /// Where each guard asked about stores what may be missing (`missing`), and where the whole
    /// program does (`NIL`); and whether that is what is being asked.
    pub(super) stores: FxHashMap<Node, Stores>,
    pub(super) is_whole: bool,
    /// Whether the block of each `try` asked about throws nothing.
    pub(super) quiet_tries: FxHashMap<Node, bool>,
    /// What may throw in the block of each `try` that is none of them, and what it reads that
    /// may be missing.
    pub(super) loud_tries: FxHashMap<Node, Thrower>,
    /// The last of it that was found.
    pub(super) thrower: Option<Thrower>,
}

impl Writers {
    /// What is told of the calls that are told apart, before any is asked of.
    pub(super) fn new_apart(&self) -> Self {
        Self {
            is_apart: true,
            types_kept: self.types_kept,
            texts_stored: self.texts_stored.clone(),
            stores: self.stores.clone(),
            ..Self::default()
        }
    }

    /// Keeps what is known so far of the stores that `key` asks of, for what is told of one call too:
    /// they are found while such calls are asked of, and one of these may store what is missing.
    pub(super) fn keep_stores(&mut self, key: Node, stores: &Stores) {
        self.stores.insert(key, stores.clone());
        if let Some(apart) = &mut self.apart {
            apart.stores.insert(key, stores.clone());
        }
    }

    /// Forgets each value that is told not to be missing, or to be one of the two alone.
    pub(super) fn forget_what_is_there(&mut self) {
        let is_kept = |lacks: Lacks| lacks == Lacks::EITHER;
        self.missing.retain(|_, &mut lacks| is_kept(lacks));
        self.marked.retain(|_, &mut lacks| is_kept(lacks));
        self.fields.retain(|_, &mut lacks| is_kept(lacks));
        self.copies.retain(|_, &mut is_one| is_one != Some(false));
        self.told
            .retain(|(_, _, asked, _), &mut lacks| lacks == *asked);
    }

    /// Gives `other` what is of the question that is being asked, not of the program.
    pub(super) fn hand_over(&mut self, other: &mut Self) {
        other.asked_returns = std::mem::take(&mut self.asked_returns);
        other.is_assumed = std::mem::take(&mut self.is_assumed);
        other.is_cut = std::mem::take(&mut self.is_cut);
        other.is_whole = self.is_whole;
        other.fields_open = self.fields_open;
        other.copies_open = self.copies_open;
        other.is_copy_assumed = std::mem::take(&mut self.is_copy_assumed);
        other.thrower = self.thrower.take();
    }
}

/// What may throw, and the row that it reads of where that may be missing.
#[derive(Clone, Copy)]
pub(in crate::predicate_rules) struct Thrower {
    pub(in crate::predicate_rules) at: Node,
    pub(in crate::predicate_rules) row: Option<Node>,
    /// What that may be there.
    pub(in crate::predicate_rules) lacks: Lacks,
    /// Whether it is a name that a `try` declares.
    pub(in crate::predicate_rules) is_made_there: bool,
}

/// The targets that an assignment to `written` writes: itself, or those of the
/// pattern it is, in order, each with whether it is one of a pattern.
pub(super) fn members_assigned(ast: &Ast, written: Node) -> Vec<(Node, bool)> {
    let mut targets = Vec::new();
    let mut stack = vec![(written, false)];
    while let Some((node, in_pattern)) = stack.pop() {
        if node.is_nil() {
            continue;
        }
        // (`(o.r satisfies T) = e`; of a name, what writes it so is not told.)
        let node = Some(past_written(ast, node))
            .filter(|&node| is_access_expression(ast, node))
            .unwrap_or_else(|| past_marks(ast, node));
        let first = stack.len();
        match node.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                stack.extend(node.elements(ast).iter().map(|part| (part, true)));
            }
            SyntaxKind::ObjectLiteralExpression => {
                for part in node.properties(ast).iter() {
                    match part.kind(ast) {
                        SyntaxKind::PropertyAssignment => {
                            stack.push((part.initializer(ast), true));
                        }
                        SyntaxKind::SpreadAssignment => stack.push((part.expression(ast), true)),
                        // (`{ a } = b` writes a variable.)
                        _ => {}
                    }
                }
            }
            SyntaxKind::SpreadElement => stack.push((node.expression(ast), true)),
            // (A default, of a part of a pattern.)
            SyntaxKind::BinaryExpression if in_pattern => stack.push((node.left(ast), true)),
            SyntaxKind::OmittedExpression => {}
            _ => targets.push((node, in_pattern)),
        }
        if let Some(added) = stack.get_mut(first..) {
            added.reverse();
        }
    }
    targets
}

/// The expression that `write`, an assignment to the pattern `written`, gives
/// to its element `target`, where both sides are arrays written there.
pub(super) fn given_at(ast: &Ast, written: Node, write: Node, target: Node) -> Option<Node> {
    if write.kind(ast) != SyntaxKind::BinaryExpression {
        return None;
    }
    let given = skip_parentheses(ast, write.right(ast));
    if [written, given]
        .iter()
        .any(|side| side.kind(ast) != SyntaxKind::ArrayLiteralExpression)
    {
        return None;
    }
    for (part, value) in written.elements(ast).iter().zip(given.elements(ast).iter()) {
        if [part, value]
            .iter()
            .any(|side| side.kind(ast) == SyntaxKind::SpreadElement)
        {
            return None;
        }
        if skip_parentheses(ast, part) == target {
            return Some(value);
        }
    }
    None
}

/// Whether the access `target` is of a value through a cast.
fn is_through_cast(ast: &Ast, target: Node) -> bool {
    let mut at = target;
    loop {
        at = match at.kind(ast) {
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => return true,
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => at.expression(ast),
            _ => return false,
        };
    }
}

/// Whether `declaration` is of a package of the runtime's own: of an ambient
/// module `submilli:…`, a name that no other package has.
fn is_in_host_package(ast: &Ast, declaration: Node) -> bool {
    let mut at = declaration.parent(ast);
    while at.is_some() {
        if at.kind(ast) == SyntaxKind::ModuleDeclaration {
            return is_host_module(ast, at);
        }
        at = at.parent(ast);
    }
    false
}

/// Whether the ambient module `module` is a package of the runtime's own.
pub(super) fn is_host_module(ast: &Ast, module: Node) -> bool {
    let name = module.name(ast);
    name.kind(ast) == SyntaxKind::StringLiteral && name.text(ast).starts_with("submilli:")
}

impl Rules<'_, '_, '_> {
    /// What `function`, or a class that is constructed, writes with all it
    /// runs. (Each function read costs the program's allowance one; past it,
    /// it may write anything.)
    pub(super) fn effects_of(&mut self, function: Node) -> Rc<Effects> {
        if let Some(known) = self.writers.effects.get(&function) {
            return Rc::clone(known);
        }
        let mut effects = Effects::default();
        // (Each as it is run: through a cast of what it is given, or not.)
        let mut met: FxHashSet<(Node, bool)> = FxHashSet::default();
        met.insert((function, false));
        let mut functions = vec![(function, false)];
        while let Some((at, through_cast)) = functions.pop() {
            if let Some(known) = self.writers.effects.get(&at).filter(|_| !through_cast) {
                effects.join(known);
                continue;
            }
            if !self.pay(1) {
                effects.unknown = true;
            }
            if effects.unknown {
                break;
            }
            for act in self.acts_of(at).iter() {
                match act.doing {
                    Doing::Writes(effect) => effects.add(Effect {
                        through_cast: effect.through_cast || through_cast,
                        ..effect
                    }),
                    Doing::Unknown => effects.unknown = true,
                    Doing::Runs(function) => {
                        let next = (function, through_cast || act.through_cast);
                        if met.insert(next) {
                            functions.push(next);
                        }
                    }
                }
            }
        }
        if effects.unknown {
            effects.writes.clear();
        } else if effects.writes.is_empty() {
            // (Each function met reaches only functions met.)
            let none = Rc::new(Effects::default());
            for (function, _) in met {
                self.writers.effects.insert(function, Rc::clone(&none));
            }
        }
        let effects = Rc::new(effects);
        self.writers.effects.insert(function, Rc::clone(&effects));
        effects
    }

    /// What `run`, a function or a class that is constructed, itself writes
    /// and runs, in no order. What a function within it does is done where
    /// that one is called: by a call it is given to, here; by its name,
    /// where the name is called.
    pub(super) fn acts_of(&mut self, run: Node) -> Rc<[Act]> {
        if let Some(known) = self.writers.acts.get(&run) {
            return Rc::clone(known);
        }
        let acts: Rc<[Act]> = Rc::from(self.read_acts(run));
        self.writers.acts.insert(run, Rc::clone(&acts));
        acts
    }

    fn read_acts(&mut self, run: Node) -> Vec<Act> {
        let ast = self.ast;
        let class = is_class_like(ast, run).then_some(run);
        let mut acts = Vec::new();
        let unknown = |node, at| Act {
            node,
            at,
            given: true,
            of: None,
            target: None,
            through_cast: false,
            doing: Doing::Unknown,
        };
        // Each node, and the outermost call it is an argument of.
        let mut stack: Vec<(Node, Option<Node>)> = Vec::new();
        if class.is_some() {
            let base = get_class_extends_heritage_element(ast, run);
            if base.is_some() {
                match self.class_named(base.expression(ast)) {
                    Some(class) => acts.extend(class.map(|class| Act {
                        node: base,
                        at: Some(base),
                        given: false,
                        of: None,
                        target: None,
                        through_cast: false,
                        doing: Doing::Runs(class),
                    })),
                    None => return vec![unknown(base, None)],
                }
            }
            for member in run.members(ast).iter() {
                if member.kind(ast) == SyntaxKind::Constructor {
                    stack.push((member.body(ast), None));
                    stack.extend(member.parameters(ast).iter().map(|part| (part, None)));
                } else if member.kind(ast) == SyntaxKind::PropertyDeclaration
                    && !is_static(ast, member)
                {
                    stack.push((member.initializer(ast), None));
                }
            }
        } else {
            stack.push((run.body(ast), None));
            stack.extend(run.parameters(ast).iter().map(|part| (part, None)));
        }
        while let Some((node, call)) = stack.pop() {
            if node.is_nil() || is_function_like(ast, node) && call.is_none() {
                continue;
            }
            let mut call = call;
            let written = match node.kind(ast) {
                SyntaxKind::BinaryExpression if is_assignment_expression(ast, node, false) => {
                    Some(node.left(ast))
                }
                SyntaxKind::PostfixUnaryExpression => Some(node.operand(ast)),
                SyntaxKind::PrefixUnaryExpression
                    if matches!(
                        node.operator(ast),
                        SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
                    ) =>
                {
                    Some(node.operand(ast))
                }
                SyntaxKind::DeleteExpression => Some(node.expression(ast)),
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
                    if node.await_modifier(ast).is_nil() && !self.declares_its_values(node) =>
                {
                    self.write_all(
                        &mut acts,
                        node.initializer(ast),
                        None,
                        (run, class),
                        |doing, target| Act {
                            node,
                            at: call.or(target),
                            given: call.is_some(),
                            of: None,
                            target: None,
                            through_cast: false,
                            doing,
                        },
                    );
                    None
                }
                SyntaxKind::AwaitExpression
                | SyntaxKind::YieldExpression
                | SyntaxKind::TaggedTemplateExpression
                | SyntaxKind::ForOfStatement
                | SyntaxKind::ForInStatement
                | SyntaxKind::ClassExpression
                | SyntaxKind::ClassDeclaration
                    if !self.declares_its_values(node) =>
                {
                    acts.push(unknown(node, call));
                    continue;
                }
                // (A constructor that returns an object makes another
                // `this` of a class that extends it.)
                SyntaxKind::ReturnStatement
                    if class.is_some() && call.is_none() && node.expression(ast).is_some() =>
                {
                    acts.push(unknown(node, None));
                    continue;
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    let within = call.is_some();
                    // (What a function does that is called where it is written
                    // is done there, by the body's own flow.)
                    if let Some(called) = self.called_where_written(node).filter(|_| !within) {
                        stack.push((called.body(ast), None));
                        stack.extend(called.parameters(ast).iter().map(|part| (part, None)));
                        stack.extend(node.arguments(ast).iter().map(|argument| (argument, None)));
                        continue;
                    }
                    call = call.or(Some(node));
                    let of_call = self.acts_of_call(node);
                    let through_cast = !of_call.is_empty() && self.is_given_through_cast(node);
                    acts.extend(of_call.into_iter().map(|(doing, given)| Act {
                        node,
                        at: call,
                        given: given || within,
                        of: None,
                        target: None,
                        through_cast,
                        doing,
                    }));
                    if !within {
                        // (What is called is evaluated first.)
                        stack.push((node.expression(ast), None));
                        if node.argument_list(ast).is_some() {
                            stack.extend(
                                node.arguments(ast).iter().map(|argument| (argument, call)),
                            );
                        }
                        continue;
                    }
                    None
                }
                _ => None,
            };
            if let Some(written) = written {
                self.write_all(&mut acts, written, Some(node), (run, class), |doing, _| {
                    Act {
                        node,
                        at: Some(call.unwrap_or(node)),
                        given: call.is_some(),
                        of: None,
                        target: None,
                        through_cast: false,
                        doing,
                    }
                });
            }
            node.for_each_child(ast, |child| {
                stack.push((child, call));
                false
            });
        }
        acts
    }

    /// The function that `call` calls where it is written, if the flow of the
    /// body goes through it.
    fn called_where_written(&self, call: Node) -> Option<Node> {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        (matches!(
            callee.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) && get_immediately_invoked_function_expression(ast, callee).is_some()
            && get_function_flags(ast, callee).is_empty())
        .then_some(callee)
    }

    /// Adds to `acts` what the write of the target `written`, or of each of a
    /// pattern, in `run` (`class`, where that is one) does, as `act` places it,
    /// given the target where it is written whole; `write` is the expression
    /// that writes, where one does.
    fn write_all(
        &mut self,
        acts: &mut Vec<Act>,
        written: Node,
        write: Option<Node>,
        (run, class): (Node, Option<Node>),
        act: impl Fn(Doing, Option<Node>) -> Act,
    ) {
        let ast = self.ast;
        let written = past_marks(ast, written);
        for (target, in_pattern) in members_assigned(ast, written) {
            if self.is_written_apart(target, run, class) {
                continue;
            }
            let mut doing = self.write_of(write.filter(|_| !in_pattern), target);
            if in_pattern
                && let Doing::Writes(effect) = &mut doing
                && let Some(value) = write.and_then(|write| given_at(ast, written, write, target))
            {
                effect.value = self.type_of(value).map_or(Value::Unknown, Value::Told);
            }
            if let Doing::Writes(effect) = &mut doing
                && write.is_none()
                && !in_pattern
            {
                effect.value = self.value_of_each(target.parent(ast));
            }
            let mut act = act(doing, (!in_pattern).then_some(target));
            act.target = Some(target);
            act.of = self
                .written_into(target)
                .filter(|&(_, is_cast)| !is_cast && get_containing_function(ast, target) == run)
                .map(|(name, _)| name);
            acts.push(act);
        }
    }

    /// What each turn of `over`, a loop that gives a member its values, writes.
    fn value_of_each(&mut self, over: Node) -> Value {
        let ast = self.ast;
        match over.kind(ast) {
            SyntaxKind::ForInStatement => Value::Told(self.checker.string_type),
            SyntaxKind::ForOfStatement => self
                .type_of(over.expression(ast))
                .and_then(|array| self.elements_of(array))
                .map_or(Value::Unknown, |(_, of_all)| Value::Told(of_all)),
            _ => Value::Unknown,
        }
    }

    /// Whether the target `written` is no member of a value made before `run`
    /// (`class`, where that is one) runs: a variable, a member of the object a
    /// constructor makes, or of one that only a name of `run` holds.
    fn is_written_apart(&mut self, written: Node, run: Node, class: Option<Node>) -> bool {
        let ast = self.ast;
        if written.kind(ast) == SyntaxKind::Identifier {
            return true;
        }
        class.is_some_and(|class| self.is_own_member(written, class))
            || is_access_expression(ast, written)
                && self.is_held_here(skip_parentheses(ast, written.expression(ast)), run)
    }

    /// What the write `node` of the member `target` writes; none where a
    /// pattern or a loop writes it.
    fn write_of(&mut self, node: Option<Node>, target: Node) -> Doing {
        let ast = self.ast;
        if !is_access_expression(ast, target) {
            return Doing::Unknown;
        }
        let (name, known) = self.checker.get_accessed_property_name(target);
        let key = if known {
            Key::Named(name)
        } else {
            let index = self.type_of(target.argument_expression(ast));
            let is_number = index.is_some_and(|index| {
                self.checker
                    .ty(index)
                    .flags
                    .intersects(TypeFlags::NUMBER_LIKE)
            });
            if is_number { Key::Element } else { Key::Any }
        };
        let value = match node {
            None => None,
            Some(node) => match node.kind(ast) {
                SyntaxKind::DeleteExpression => {
                    return Doing::Writes(Effect {
                        key,
                        value: Value::Removed,
                        target: None,
                        through_cast: is_through_cast(ast, target),
                        cast_from: self.cast_from(target),
                        cut: None,
                        adds: false,
                    });
                }
                SyntaxKind::BinaryExpression
                    if matches!(
                        node.operator_token(ast).kind(ast),
                        SyntaxKind::EqualsToken
                            | SyntaxKind::AmpersandAmpersandEqualsToken
                            | SyntaxKind::BarBarEqualsToken
                            | SyntaxKind::QuestionQuestionEqualsToken
                    ) =>
                {
                    self.type_of(node.right(ast))
                }
                _ => self.type_of(node),
            },
        };
        Doing::Writes(Effect {
            key,
            value: value.map_or(Value::Unknown, Value::Told),
            target: self.declared_at(target),
            through_cast: is_through_cast(ast, target),
            cast_from: self.cast_from(target),
            cut: self
                .type_of(target.expression(ast))
                .filter(|_| matches!(key, Key::Named(name) if ast.names.text(&name) == "length"))
                .and_then(|array| self.elements_of(array))
                .map(|(_, of_all)| of_all),
            adds: false,
        })
    }

    /// The name whose value, or a part of it, the access `target` is of, where a
    /// cast is on the way from it: `NIL` for `this`.
    fn cast_from(&mut self, target: Node) -> Option<SymbolId> {
        self.written_into(target)
            .filter(|&(_, is_cast)| is_cast)
            .map(|(name, _)| name)
    }

    /// The name whose value, or a part of it, the access `target` is of, and
    /// whether a cast is on the way from it: `NIL` for `this`.
    fn written_into(&mut self, target: Node) -> Option<(SymbolId, bool)> {
        let ast = self.ast;
        let mut at = target;
        let mut is_cast = false;
        let mut names = 0;
        loop {
            at = match at.kind(ast) {
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                    is_cast = true;
                    at.expression(ast)
                }
                SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => at.expression(ast),
                SyntaxKind::ThisKeyword => return Some((SymbolId::NIL, is_cast)),
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(at);
                    match self.value_of_const(symbol).filter(|_| names < FOLLOWED) {
                        Some(value) => {
                            names = names.saturating_add(1);
                            value
                        }
                        None => return Some((symbol, is_cast)),
                    }
                }
                _ => return None,
            };
        }
    }

    /// The type that the member `target` is declared with.
    pub(super) fn declared_at(&mut self, target: Node) -> Option<TypeId> {
        let ast = self.ast;
        let symbol = self
            .checker
            .typed_facts()
            .expression(target)
            .and_then(|facts| facts.symbol)
            .filter(|&symbol| symbol != SymbolId::NIL);
        if let Some(symbol) = symbol {
            return Some(self.checker.get_type_of_symbol(symbol));
        }
        let object = self.type_of(target.expression(ast))?;
        if let Some((_, of_all)) = self.elements_of(object) {
            return Some(of_all);
        }
        // (An index signature does not tell: an object held at one may have a
        // member of another type that its own type did not name.)
        None
    }

    /// The type the check gave the expression `node`.
    pub(super) fn type_of(&self, node: Node) -> Option<TypeId> {
        self.checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty)
    }

    /// Whether `object` is a name of an object that nothing else holds: a
    /// `const` of a literal or a `new` that `run` makes, of which it only
    /// reads and calls members, or returns it; or one made outside of it
    /// ([`Self::is_held_alone`]).
    pub(super) fn is_held_here(&mut self, object: Node, run: Node) -> bool {
        let ast = self.ast;
        if object.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(object);
        let Some(value) = self.value_of_const(symbol) else {
            return false;
        };
        if !matches!(
            value.kind(ast),
            SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::NewExpression
        ) || !self.pay_walk(run)
            || self.gives_itself(value)
        {
            return false;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if !is_node_descendant_of(ast, declaration, run) {
            return self.is_held_alone(symbol, declaration, value);
        }
        let spelled = object.text_name(ast);
        let mut is_declared = false;
        let mut stack = vec![run.body(ast)];
        while let Some(node) = stack.pop() {
            if node == declaration {
                is_declared = true;
            }
            if node.kind(ast) == SyntaxKind::Identifier
                && node.text_name(ast) == spelled
                && node.parent(ast) != declaration
                && !(node.parent(ast).kind(ast) == SyntaxKind::ReturnStatement
                    && get_containing_function(ast, node) == run)
                && !self.is_only_read_of(node)
                && self.checker.get_resolved_symbol(node) == symbol
            {
                return false;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        is_declared
    }

    /// Whether nothing but the `const` `declaration` of `symbol`, which is no
    /// function's own that asks, holds the object `value` it is given
    /// (`const errors: string[] = []` of a module, that its functions push to
    /// and read): a literal, or an object of the prelude's, that is not
    /// exported, and of which the program only reads members, calls methods
    /// that give it to nothing, and takes the elements.
    pub(super) fn is_held_alone(
        &mut self,
        symbol: SymbolId,
        declaration: Node,
        value: Node,
    ) -> bool {
        if let Some(&known) = self.writers.alone.get(&symbol) {
            return known;
        }
        let ast = self.ast;
        let mut scope = get_containing_function(ast, declaration);
        let mut is_shared = false;
        if scope.is_nil() {
            scope = get_source_file_of_node(ast, declaration);
            // (Other files name what a file that is no module declares.)
            is_shared = !self.is_script && !is_external_module(ast, scope);
        }
        let is_exported =
            get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::EXPORT);
        let mut is_alone = !is_exported && !is_shared && self.pay_walk(scope);
        let spelled = declaration.name(ast).text_name(ast);
        let mut stack = vec![scope];
        while is_alone && let Some(node) = stack.pop() {
            if node.kind(ast) == SyntaxKind::Identifier
                && node.text_name(ast) == spelled
                && node.parent(ast) != declaration
                && !self.is_only_read_of(node)
            {
                is_alone = false;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        self.writers.alone.insert(symbol, is_alone);
        is_alone
    }

    /// Whether `node`, a name spelled as one of an object is, gives that object
    /// to nothing: a member's name, or what a member is read or called of, or
    /// the elements are taken of.
    pub(super) fn is_only_read_of(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let parent = node.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::PropertyAssignment => return parent.name(ast) == node,
            SyntaxKind::ForOfStatement | SyntaxKind::SpreadElement => {
                return parent.expression(ast) == node;
            }
            SyntaxKind::PropertyAccessExpression if parent.name(ast) == node => return true,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if parent.expression(ast) == node => {}
            _ => return false,
        }
        let call = parent.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression || call.expression(ast) != parent {
            return true;
        }
        if parent.kind(ast) != SyntaxKind::PropertyAccessExpression
            || RETURNS_ITSELF.contains(&parent.name(ast).text(ast))
                && call.parent(ast).kind(ast) != SyntaxKind::ExpressionStatement
        {
            return false;
        }
        // (A callback's third parameter is the array.)
        call.arguments(ast).iter().all(|argument| {
            let argument = skip_parentheses(ast, argument);
            match argument.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                    argument.parameters(ast).len() <= 2
                        && argument
                            .parameters(ast)
                            .iter()
                            .all(|parameter| parameter.dot_dot_dot_token(ast).is_nil())
                }
                _ => self.type_of(argument).is_some_and(|ty| {
                    self.checker
                        .get_signatures_of_type(ty, SignatureKind::CALL)
                        .is_empty()
                }),
            }
        })
    }

    /// Whether the object that `value` makes (a literal, or a `new`) may be
    /// given to another by its own code: a `this` that is no member's in a
    /// method or in its class, or another object that a constructor returns.
    fn gives_itself(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let mut stack = vec![value];
        if value.kind(ast) == SyntaxKind::NewExpression {
            if self.is_made(value) {
                return false;
            }
            stack.clear();
            let mut callee = skip_parentheses(ast, value.expression(ast));
            for _ in 0..FOLLOWED {
                match self.class_named(callee) {
                    Some(Some(class)) => {
                        stack.push(class);
                        let base = get_class_extends_heritage_element(ast, class);
                        if base.is_nil() {
                            callee = Node::NIL;
                            break;
                        }
                        callee = base.expression(ast);
                    }
                    Some(None) => {
                        callee = Node::NIL;
                        break;
                    }
                    None => return true,
                }
            }
            if callee.is_some() {
                return true;
            }
        }
        if !stack.iter().all(|&part| self.pay_walk(part)) {
            return true;
        }
        while let Some(node) = stack.pop() {
            let parent = node.parent(ast);
            let is_given = match node.kind(ast) {
                SyntaxKind::ThisKeyword => {
                    !(is_access_expression(ast, parent) && parent.expression(ast) == node)
                }
                SyntaxKind::ReturnStatement => {
                    node.expression(ast).is_some()
                        && get_containing_function(ast, node).kind(ast) == SyntaxKind::Constructor
                }
                _ => false,
            };
            if is_given {
                return true;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// Whether `written` is a member of the object that a constructor or a
    /// field's initializer of `class` makes (`this.code`), which is no value
    /// made before it.
    fn is_own_member(&self, written: Node, class: Node) -> bool {
        let ast = self.ast;
        if written.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return false;
        }
        let this = skip_parentheses(ast, written.expression(ast));
        this.kind(ast) == SyntaxKind::ThisKeyword
            && get_this_container(ast, this, false, false).parent(ast) == class
    }

    /// Whether `node` is a loop over values that declares the variable each
    /// is held by, and so writes no member.
    fn declares_its_values(&self, node: Node) -> bool {
        let ast = self.ast;
        matches!(
            node.kind(ast),
            SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
        ) && node.initializer(ast).kind(ast) == SyntaxKind::VariableDeclarationList
            && node.await_modifier(ast).is_nil()
    }

    /// What the call (or `new`) `call` does: it runs functions and classes of the program (the
    /// one it calls, those it is given by name), writes, as a method of an
    /// array, or may write anything.
    pub(super) fn doings_of_call(&mut self, call: Node) -> Vec<Doing> {
        let acts = self.acts_of_call(call).into_iter();
        acts.map(|(doing, _)| doing).collect()
    }

    /// [`Self::doings_of_call`], each with whether a function given to it does it.
    fn acts_of_call(&mut self, call: Node) -> Vec<(Doing, bool)> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        let mut acts = Vec::new();
        if call.kind(ast) == SyntaxKind::NewExpression {
            match self.class_named(callee) {
                Some(class) => acts.extend(class.map(|class| (Doing::Runs(class), false))),
                None => return vec![(Doing::Unknown, false)],
            }
        } else if callee.kind(ast) != SyntaxKind::SuperKeyword && !self.is_builtin_call(callee) {
            // (`super(...)` runs the base, which the class has added.)
            if let Some(writes) = self.writes_of_builtin(call, callee) {
                acts.extend(
                    writes
                        .into_iter()
                        .map(|write| (Doing::Writes(write), false)),
                );
            } else if let Some(functions) = self.functions_called(callee) {
                acts.extend(
                    functions
                        .into_iter()
                        .map(|function| (Doing::Runs(function), false)),
                );
            } else if let Some(of_collection) = self.acts_of_collection(call, callee) {
                acts.extend(of_collection.into_iter().map(|doing| (doing, false)));
            } else if !self.is_of_host(call, callee) && !self.is_guard(callee) {
                return vec![(Doing::Unknown, false)];
            }
        }
        if call.kind(ast) == SyntaxKind::NewExpression && call.argument_list(ast).is_nil() {
            return acts;
        }
        // (A function given to the call is run by it: one written there is
        // within the function that is read.)
        for argument in call.arguments(ast).iter() {
            let argument = skip_parentheses(ast, argument);
            if matches!(
                argument.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            ) {
                continue;
            }
            let Some(ty) = self.type_of(argument) else {
                return vec![(Doing::Unknown, true)];
            };
            // (A global function of the prelude's, `map(String)`, writes
            // none, as where it is called.)
            if !self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .is_empty()
                && !self.is_global(argument)
            {
                match self.functions_called(argument) {
                    Some(functions) => acts.extend(
                        functions
                            .into_iter()
                            .map(|function| (Doing::Runs(function), true)),
                    ),
                    None if self.is_guard(argument) => {}
                    None => return vec![(Doing::Unknown, true)],
                }
            }
        }
        acts
    }

    /// Whether each signature of the function `node` is a type guard's, which
    /// is taken to write nothing where no search can follow it (row
    /// `guard-by-unknown-function`, O-436).
    fn is_guard(&mut self, node: Node) -> bool {
        let Some(ty) = self.type_of(node) else {
            return false;
        };
        let signatures = self
            .checker
            .get_signatures_of_type(ty, SignatureKind::CALL)
            .to_vec();
        !signatures.is_empty()
            && signatures.into_iter().all(|signature| {
                let predicate = self.checker.get_type_predicate_of_signature(signature);
                predicate != TypePredicateId::NIL
                    && matches!(
                        self.checker.pred(predicate).kind,
                        TypePredicateKind::IDENTIFIER | TypePredicateKind::THIS
                    )
            })
    }

    /// What the call `call` of `callee`, one of [`WRITERS`] of an array or of a
    /// global object, writes; none of any other.
    fn writes_of_builtin(&mut self, call: Node, callee: Node) -> Option<Vec<Effect>> {
        let ast = self.ast;
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let method = callee.name(ast).text(ast);
        if !WRITERS.contains(&method) {
            return None;
        }
        let object = skip_parentheses(ast, callee.expression(ast));
        if self.is_global(object) {
            // (Into an object written there, it writes none that was.)
            let into_new = call.arguments(ast).first().is_some_and(|into| {
                matches!(
                    skip_parentheses(ast, into).kind(ast),
                    SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
                )
            });
            return Some(if into_new {
                Vec::new()
            } else {
                self.copied_members(call, method).unwrap_or_else(|| {
                    vec![Effect {
                        key: Key::Any,
                        value: Value::Unknown,
                        target: None,
                        through_cast: false,
                        cast_from: None,
                        cut: None,
                        adds: false,
                    }]
                })
            });
        }
        if !self.is_builtin_value(callee.expression(ast)) || !self.is_builtin_member(callee) {
            return None;
        }
        if let Some(run) = self.run_around(call)
            && self.is_held_here(object, run)
        {
            return Some(Vec::new());
        }
        // (The arguments that are elements; every one of these moves or
        // takes out others.)
        let from = match method {
            "push" | "unshift" => 0,
            "splice" => 2,
            "fill" => 0,
            _ => usize::MAX,
        };
        let elements = if method == "fill" { 1 } else { usize::MAX };
        let target = self
            .type_of(callee.expression(ast))
            .and_then(|array| self.elements_of(array))
            .map(|(_, of_all)| of_all);
        let through_cast = is_through_cast(ast, callee);
        let cast_from = self.cast_from(callee);
        let mut writes = vec![Effect {
            key: Key::Element,
            value: Value::Moved,
            target,
            through_cast,
            cast_from,
            cut: None,
            adds: method == "push",
        }];
        for (index, argument) in call.arguments(ast).iter().enumerate() {
            let is_spread = argument.kind(ast) == SyntaxKind::SpreadElement;
            if is_spread || index >= from && index < elements {
                writes.push(Effect {
                    key: Key::Element,
                    value: self
                        .type_of(argument)
                        .filter(|_| !is_spread)
                        .map_or(Value::Unknown, Value::Told),
                    target,
                    through_cast,
                    cast_from,
                    cut: None,
                    adds: method == "push",
                });
            }
        }
        Some(writes)
    }

    /// What `call`, of the global object's `method`, writes, where it is an
    /// `Object.assign` of object literals: their members.
    fn copied_members(&mut self, call: Node, method: &str) -> Option<Vec<Effect>> {
        let ast = self.ast;
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let (&into, sources) = arguments.split_first()?;
        if method != "assign" {
            return None;
        }
        let of = self.type_of(into)?;
        let through_cast = is_through_cast(ast, into);
        let cast_from = self.cast_from(into);
        let mut writes = Vec::new();
        for &source in sources {
            let source = skip_parentheses(ast, source);
            if source.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                return None;
            }
            for part in source.properties(ast).iter() {
                let symbol = part.symbol(ast);
                if !matches!(
                    part.kind(ast),
                    SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
                ) || symbol == SymbolId::NIL
                    || part.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName
                {
                    return None;
                }
                let name = self.checker.sym(symbol).name;
                let own = self.checker.get_property_of_type(of, &name);
                let value = if part.kind(ast) == SyntaxKind::PropertyAssignment {
                    self.type_of(part.initializer(ast))
                } else {
                    None
                };
                writes.push(Effect {
                    key: Key::Named(name),
                    value: value.map_or(Value::Unknown, Value::Told),
                    target: (own != SymbolId::NIL).then(|| self.checker.get_type_of_symbol(own)),
                    through_cast,
                    cast_from,
                    cut: None,
                    adds: false,
                });
            }
        }
        Some(writes)
    }

    /// The function `node` is in, those written in its calls aside.
    fn run_around(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut at = node.parent(ast);
        while at.is_some() {
            if is_function_like(ast, at)
                && !matches!(
                    at.kind(ast),
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                )
                || is_function_like(ast, at)
                    && at.parent(ast).kind(ast) != SyntaxKind::CallExpression
            {
                return Some(at);
            }
            at = at.parent(ast);
        }
        None
    }

    /// The functions of the program that a call of `callee` may run, where
    /// that is told: the one the name always holds, or a method and those
    /// that override it.
    pub(super) fn functions_called(&mut self, callee: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        match callee.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.held_symbol(callee);
                self.function_held(symbol).map(|function| vec![function])
            }
            SyntaxKind::PropertyAccessExpression => self.methods_called(callee),
            _ => None,
        }
    }

    /// [`Self::functions_called`] of the member `callee`: of a namespace or
    /// an imported module, of a class by its name, or of an instance.
    fn methods_called(&mut self, callee: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let of = skip_parentheses(ast, callee.expression(ast));
        let mut member = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol)?;
        if of.kind(ast) == SyntaxKind::Identifier {
            let holder = self.held_symbol(of);
            if self
                .checker
                .sym(holder)
                .flags
                .intersects(SymbolFlags::NAMESPACE)
            {
                if self
                    .checker
                    .sym(member)
                    .flags
                    .intersects(SymbolFlags::ALIAS)
                {
                    member = self.checker.resolve_alias(member);
                }
                return self.function_held(member).map(|function| vec![function]);
            }
        }
        let method = self.checker.sym(member).value_declaration;
        if method.is_nil() || method.kind(ast) != SyntaxKind::MethodDeclaration {
            return None;
        }
        let class = method.parent(ast);
        if !is_class_like(ast, class) {
            return None;
        }
        let method = self.with_body(member)?;
        // (The class's own by its name; a private one, which no class
        // overrides; the base's by `super`.)
        if of.kind(ast) == SyntaxKind::SuperKeyword
            || is_static(ast, method) && self.class_named(of).is_some()
            || crate::ast::has_syntactic_modifier(ast, method, ModifierFlags::PRIVATE)
            || method.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
        {
            return Some(vec![method]);
        }
        // (A class that a package exports is extended by others.)
        if !self.is_script {
            return None;
        }
        let name = self.checker.sym(member).name;
        let of_name = self.methods().get(&name)?.clone();
        let class = self.checker.get_symbol_of_declaration(class);
        let base = self.checker.get_declared_type_of_symbol(class);
        let mut methods = vec![method];
        for other in of_name {
            if other == method {
                continue;
            }
            if !self.pay(1) {
                return None;
            }
            let class = self.checker.get_symbol_of_declaration(other.parent(ast));
            let extended = self.checker.get_declared_type_of_symbol(class);
            if !self.checker.has_base_type(extended, base) {
                continue;
            }
            if other.kind(ast) != SyntaxKind::MethodDeclaration || methods.len() >= FOLLOWED {
                return None;
            }
            // (An overload's signature, or an abstract one, runs nothing.)
            if other.body(ast).is_some() {
                methods.push(other);
            }
        }
        Some(methods)
    }

    /// The members of the kind `kind` that the program's classes name `name`, those that
    /// have a body.
    pub(super) fn members_named(&mut self, name: Name, kind: SyntaxKind) -> Vec<Node> {
        let ast = self.ast;
        let named = self.methods().get(&name).cloned().unwrap_or_default();
        named
            .into_iter()
            .filter(|member| member.kind(ast) == kind && member.body(ast).is_some())
            .collect()
    }

    /// Whether a class of the program has a member that is named as the one `callee`
    /// reads.
    pub(super) fn is_method_of_program(&mut self, callee: Node) -> bool {
        let name = callee.name(self.ast).text_name(self.ast);
        self.methods().contains_key(&name)
    }

    /// The members of the program's classes by name, but their constructors.
    fn methods(&mut self) -> Rc<FxHashMap<Name, Vec<Node>>> {
        if let Some(known) = &self.writers.methods {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut methods: FxHashMap<Name, Vec<Node>> = FxHashMap::default();
        for root in self.files.roots() {
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                if is_class_like(ast, node) {
                    for member in node.members(ast).iter() {
                        let symbol = member.symbol(ast);
                        if member.kind(ast) != SyntaxKind::Constructor && symbol != SymbolId::NIL {
                            let name = self.checker.sym(symbol).name;
                            methods.entry(name).or_default().push(member);
                        }
                    }
                }
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
            }
        }
        let methods = Rc::new(methods);
        self.writers.methods = Some(Rc::clone(&methods));
        methods
    }

    /// Whether the read of the member that `node` names may run a getter of the
    /// program's, whatever type it is read at; one of a package's may be run
    /// wherever there is one, and one of another program's in a package.
    pub(super) fn may_run_getter(&mut self, node: Node) -> bool {
        let (name, is_known) = self.checker.get_accessed_property_name(node);
        self.may_have_getter(Some(name).filter(|_| is_known))
    }

    /// [`Self::may_run_getter`], of a member of the name `name`, or of any.
    pub(super) fn may_have_getter(&mut self, name: Option<Name>) -> bool {
        if !self.is_script || self.has_packages {
            return true;
        }
        self.getters()
            .is_none_or(|getters| name.map_or(!getters.is_empty(), |name| getters.contains(&name)))
    }

    fn getters(&mut self) -> Option<Rc<FxHashSet<Name>>> {
        if let Some(known) = &self.writers.getters {
            return known.clone();
        }
        let ast = self.ast;
        let mut getters: FxHashSet<Name> = FxHashSet::default();
        let mut are_named = true;
        for root in self.files.roots() {
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                if node.kind(ast) == SyntaxKind::GetAccessor {
                    let symbol = node.symbol(ast);
                    are_named &= symbol != SymbolId::NIL
                        && node.name(ast).kind(ast) != SyntaxKind::ComputedPropertyName;
                    if symbol != SymbolId::NIL {
                        getters.insert(self.checker.sym(symbol).name);
                    }
                }
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
            }
        }
        let getters = are_named.then(|| Rc::new(getters));
        self.writers.getters = Some(getters.clone());
        getters
    }

    /// The declaration of `symbol` that has a body.
    fn with_body(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| {
                matches!(
                    declaration.kind(ast),
                    SyntaxKind::FunctionDeclaration | SyntaxKind::MethodDeclaration
                ) && declaration.body(ast).is_some()
            })
    }

    /// Whether `callee` is a function of the prelude's own that writes no
    /// object: a global one, or a method of a global object or of a value
    /// that is surely the prelude's.
    fn is_builtin_call(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        if callee.kind(ast) == SyntaxKind::Identifier {
            return self.is_global(callee);
        }
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || WRITERS.contains(&callee.name(ast).text(ast))
        {
            return false;
        }
        let of = skip_parentheses(ast, callee.expression(ast));
        self.is_global(of)
            || self.is_builtin_value(callee.expression(ast)) && self.is_builtin_member(callee)
            || self.is_made(of)
    }

    /// What the call `call` of `callee`, a method of a `Map` or a `Set` that is
    /// given no function, does: it runs those of the program's classes that
    /// override it, and may change the `size`; none of any other, nor where a
    /// package, or another program, may have a class of its own that does.
    fn acts_of_collection(&mut self, call: Node, callee: Node) -> Option<Vec<Doing>> {
        let ast = self.ast;
        if !self.is_script
            || self.has_packages
            || callee.kind(ast) != SyntaxKind::PropertyAccessExpression
        {
            return None;
        }
        let method = callee.name(ast).text(ast);
        let index = COLLECTION.iter().position(|&known| known == method)?;
        if !self.is_builtin_member(callee) || self.is_given_function(call) {
            return None;
        }
        let name = ast.names.intern(method);
        let overriding = self.methods().get(&name).cloned().unwrap_or_default();
        let mut acts = Vec::new();
        for other in overriding {
            if get_class_extends_heritage_element(ast, other.parent(ast)).is_nil() {
                continue;
            }
            if other.kind(ast) != SyntaxKind::MethodDeclaration
                || acts.len() >= FOLLOWED
                || !self.pay(1)
            {
                return None;
            }
            if other.body(ast).is_some() {
                acts.push(Doing::Runs(other));
            }
        }
        if index < RESIZES {
            let number = self.checker.number_type;
            acts.push(Doing::Writes(Effect {
                key: Key::Named(ast.names.intern("size")),
                value: Value::Told(number),
                target: Some(number),
                through_cast: false,
                cast_from: None,
                cut: None,
                adds: false,
            }));
        }
        Some(acts)
    }

    /// Whether an argument of `call` may be a function.
    fn is_given_function(&mut self, call: Node) -> bool {
        call.arguments(self.ast).iter().any(|argument| {
            self.type_of(argument).is_none_or(|ty| {
                let calls = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
                !calls.is_empty()
            })
        })
    }

    /// Whether `call` calls a function of a package of the runtime's own
    /// (`submilli:uuid`) that is given primitives alone: the host runs it, and
    /// has no object of the program.
    fn is_of_host(&mut self, call: Node, callee: Node) -> bool {
        let ast = self.ast;
        let member = match callee.kind(ast) {
            SyntaxKind::Identifier => self.held_symbol(callee),
            SyntaxKind::PropertyAccessExpression
                if skip_parentheses(ast, callee.expression(ast)).kind(ast)
                    == SyntaxKind::Identifier =>
            {
                let facts = self.checker.typed_facts().expression(callee);
                match facts.and_then(|facts| facts.symbol) {
                    Some(member) => member,
                    None => return false,
                }
            }
            _ => return false,
        };
        let declarations = self.checker.sym(member).declarations.clone();
        !declarations.is_empty()
            && declarations.iter().all(|&declaration| {
                declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                    && is_in_host_package(ast, declaration)
            })
            && call.arguments(ast).iter().all(|argument| {
                argument.kind(ast) != SyntaxKind::SpreadElement && self.is_primitive_value(argument)
            })
    }

    /// Whether `call` is given a value that may be an object through a cast, in
    /// place or by a `const` of one, whole or within an object written there.
    fn is_given_through_cast(&mut self, call: Node) -> bool {
        let ast = self.ast;
        let mut stack = vec![call.expression(ast)];
        if call.argument_list(ast).is_some() {
            stack.extend(call.arguments(ast).iter());
        }
        let mut met = 0_usize;
        while let Some(node) = stack.pop() {
            met = met.saturating_add(1);
            if met % 64 == 0 && !self.pay(1) {
                return true;
            }
            match node.kind(ast) {
                _ if is_function_like(ast, node) => continue,
                // (No name of a member is a value's.)
                SyntaxKind::PropertyAccessExpression => {
                    stack.push(node.expression(ast));
                    continue;
                }
                SyntaxKind::PropertyAssignment => {
                    stack.push(node.initializer(ast));
                    continue;
                }
                SyntaxKind::ShorthandPropertyAssignment => {
                    let symbol = self.checker.get_shorthand_assignment_value_symbol(node);
                    if let Some(value) = self.value_of_const(symbol)
                        && self.cast_from(value).is_some()
                        && !self.is_primitive_value(value)
                    {
                        return true;
                    }
                    continue;
                }
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                    if !self.is_primitive_value(node) =>
                {
                    return true;
                }
                SyntaxKind::Identifier
                    if self.cast_from(node).is_some() && !self.is_primitive_value(node) =>
                {
                    return true;
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// Whether the prelude alone declares the member that `callee` names: not
    /// one that the program adds to an array by an intersection.
    pub(super) fn is_builtin_member(&mut self, callee: Node) -> bool {
        let member = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol);
        member.is_some_and(|member| self.is_prelude_symbol(member))
    }

    /// Whether `name` is a name the prelude declares.
    pub(super) fn is_global(&mut self, name: Node) -> bool {
        if name.kind(self.ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        self.is_prelude_symbol(symbol)
    }

    pub(super) fn is_prelude_symbol(&mut self, symbol: SymbolId) -> bool {
        let declarations = self.checker.sym(symbol).declarations.clone();
        !declarations.is_empty()
            && declarations
                .iter()
                .all(|&declaration| self.checker.is_prelude_declaration(declaration))
    }

    /// Whether every value of the expression `node` is a primitive or an
    /// array, whose methods no program implements (it has no class that
    /// extends `Array`).
    fn is_builtin_value(&mut self, node: Node) -> bool {
        self.is_each_value(node, |rules, ty| {
            rules.checker.ty(ty).flags.intersects(PRIMITIVE)
                || rules.checker.is_array_or_tuple_type(ty)
        })
    }

    /// Whether every value of the expression `node` is a primitive.
    pub(super) fn is_primitive_value(&mut self, node: Node) -> bool {
        self.is_each_value(node, |rules, ty| {
            rules.checker.ty(ty).flags.intersects(PRIMITIVE)
        })
    }

    /// Whether every value of the expression `node` is of a type that `is_one`
    /// tells, by the type the check gave it.
    fn is_each_value(&mut self, node: Node, is_one: impl Fn(&Self, TypeId) -> bool) -> bool {
        let Some(facts) = self.checker.typed_facts().expression(node) else {
            return false;
        };
        let mut ty = facts.ty;
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            ty = self.checker.get_base_constraint_of_type(ty);
            if ty.is_nil() {
                return false;
            }
        }
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            self.parts_of(part, TypeFlags::INTERSECTION)
                .into_iter()
                .any(|member| is_one(self, member))
        })
    }

    /// Whether `node` is an object made by a class of the prelude's (`new
    /// Set([...])`) or a regular expression, or a `const` of one: not one of
    /// a class of the program's that extends it.
    fn is_made(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut made = node;
        if node.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.held_symbol(node);
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            made = value;
        }
        while matches!(
            made.kind(ast),
            SyntaxKind::AsExpression | SyntaxKind::SatisfiesExpression
        ) {
            made = skip_parentheses(ast, made.expression(ast));
        }
        made.kind(ast) == SyntaxKind::RegularExpressionLiteral
            || made.kind(ast) == SyntaxKind::NewExpression
                && self.is_global(skip_parentheses(ast, made.expression(ast)))
    }

    /// The symbol the name `name` holds: an imported one's own (its
    /// module's, which no other writes).
    pub(super) fn held_symbol(&mut self, name: Node) -> SymbolId {
        let symbol = self.checker.get_resolved_symbol(name);
        if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            return self.checker.resolve_alias(symbol);
        }
        symbol
    }

    /// The value the `const` of `symbol` is given, if it is one.
    pub(super) fn value_of_const(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || !is_var_const(ast, declaration)
        {
            return None;
        }
        let value = declaration.initializer(ast);
        value.is_some().then(|| skip_parentheses(ast, value))
    }

    /// The class that `callee` always names: of the program, or none for
    /// one of the prelude's.
    #[expect(
        clippy::option_option,
        reason = "no class to follow is not a name that may hold any"
    )]
    pub(super) fn class_named(&mut self, callee: Node) -> Option<Option<Node>> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, callee);
        if callee.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.held_symbol(callee);
        if self.is_prelude_symbol(symbol) {
            return Some(None);
        }
        // The name of an exported class is, in its own module, a symbol
        // without the declaration.
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        let declaration = self.checker.sym(symbol).value_declaration;
        (declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::ClassDeclaration
            && !self.checker.is_symbol_assigned(symbol))
        .then_some(Some(declaration))
    }

    /// The function of the program that the name of `symbol` always holds: a
    /// function declaration's, the one a `const` is given, or that of the
    /// name it is given.
    pub(super) fn function_held(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let mut symbol = symbol;
        for _ in 0..FOLLOWED {
            if let Some(function) = self.with_body(symbol) {
                return (!self.checker.is_symbol_assigned(symbol)).then_some(function);
            }
            let value = self.value_of_const(symbol)?;
            match value.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => return Some(value),
                SyntaxKind::Identifier => symbol = self.held_symbol(value),
                _ => return None,
            }
        }
        None
    }
}
