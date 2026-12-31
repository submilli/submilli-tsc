//! The instantiations that make a tuple of a rest element of a variadic
//! one (INT-091's review, round 1): `[string, ...A]` at `A = number[]` is
//! `[string, ...number[]]`, which upstream's substitution writes as the
//! contract's variadic tuple of an array (its normalization keeps the
//! prefix), a packed rest where it is a function's rest parameter. A value
//! TypeScript holds there may be a function of the parameters it reads the
//! tuple as (`(s: string, ...xs: number[]) => …`, D-316's form), which runs
//! with the arguments packed otherwise: no tree converts one to the other.
//! Such a tuple is row `tuple-rest`'s (the operator's O-65, owner PRF-013),
//! whose note the refusal gives, as the tuple's own type gets it.
//!
//! A type argument is asked about where the lowering binds it to its
//! type parameter: a call's (whose own rest parameter's tuple its call
//! packs as the instance does, so that use is no mismatch), an
//! `InstantiateFunction`'s (every use), and a reference to a generic
//! interface, class or alias (every use). It is refused where it may make
//! a rest element ([`makes_rest_element`]) and its type parameter is a
//! variadic element beside fixed ones in its declaration
//! ([`Lowerer::variadic_use`]).
//!
//! Each declaration's syntax is read once for all its type parameters
//! ([`Lowerer::scan_container`]): the variadic elements each parameter is
//! named in, and the type parameters of other declarations it is passed
//! to as a type argument. A use is *by shape* where the parameter is the
//! whole of the element or of the argument passed on (`...A`, `B<A>`), or
//! what a tuple there, or an alias of one, spreads as its one variadic
//! element (`B<[0, ...A]>`, `B<W<A>>` of a `type W<U> = [0, ...U]`;
//! [`Lowerer::shaping_parameter`]): it makes a rest element only of an
//! argument that is an array ([`Lowerer::makes_rest_element`]). It is
//! *whatever the argument* where the parameter is only a part of it
//! (`...P["a"]`, `B<Wrap<A>>`), whose instance no shape of the argument
//! decides here. A node that passes type arguments to no declaration read
//! here (a type query `typeof f<A>` or `typeof import("p").f<A>`, an
//! instantiation expression, a declaration not found) is *undecided*: a
//! use by shape, its refusal saying so. The rest parameter of a class's
//! constructor is no use: a `new` packs its arguments as the instance
//! does, and an instance has no constructor.
//!
//! A parameter's answer is its own uses and those of the parameters it
//! reaches, read once for the program by the components of the graph of
//! passes ([`Lowerer::reach_of`]), so a cycle of declarations (`interface
//! A<T> { b?: B<T> }`, `interface B<U> { a: A<U> }`) is read whole, in
//! time linear in the passes. A declaration's read has an allowance of its own
//! ([`MIN_EXTRA`]); past it its parameters are undecided.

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

use super::script::{Lowerer, TUPLE_REST_NOTE};
use crate::prelude::{
    ElementFlags, Node, SignatureId, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
};

/// The longest chain of signature targets (instances of instances) that
/// [`Lowerer::signature_targets`] follows (a signature's target is the one
/// it was instantiated from: a chain as long as the instantiations nested
/// in the program's types).
const MAX_SIGNATURE_TARGETS: usize = 64;

/// The work a declaration's read does beyond one visit of each of its
/// nodes (the type arguments and variadic elements read again for the
/// parameters they name) is allowed this much, and [`EXTRA_PER_NODE`]
/// more per node. Past it the declaration's parameters are undecided (a
/// use by shape, fail-safe).
const MIN_EXTRA: u64 = 1 << 16;

/// See [`MIN_EXTRA`].
const EXTRA_PER_NODE: u64 = 32;

/// How many tuples and alias references [`Lowerer::standing_of`] climbs out of,
/// each nested in the next (`N<N<N<A>>>`).
const MAX_PLACE_CLIMB: usize = 64;

/// How a type parameter is a variadic element beside fixed ones
/// (`[string, ...A]`) in its declaration.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct VariadicUse {
    /// In the tuple of its own signature's rest parameter (`function f<A
    /// extends unknown[]>(...a: [string, ...A])`), which a call of the
    /// signature packs as the instance does.
    pub(super) own_rest: bool,
    /// In the tuple that is the whole type of the alias that declares it
    /// (`type W<U extends unknown[]> = [0, ...U]`): the alias's instance,
    /// which is a signature's own rest where that is written through the
    /// alias (`...a: W<A>`).
    pub(super) alias: bool,
    /// Anywhere else: another parameter's or the result's type, a member
    /// of an interface or a class, an alias's body, or through a type
    /// argument of another declaration that uses its own so.
    pub(super) elsewhere: bool,
}

impl VariadicUse {
    const EVERY: VariadicUse = VariadicUse {
        own_rest: true,
        alias: true,
        elsewhere: true,
    };

    /// The use of a tuple at `place`.
    fn at(place: TuplePlace) -> VariadicUse {
        VariadicUse {
            own_rest: place == TuplePlace::OwnRest,
            alias: place == TuplePlace::Alias,
            elsewhere: place == TuplePlace::Elsewhere,
        }
    }

    fn any(self) -> bool {
        self.own_rest || self.alias || self.elsewhere
    }

    fn join(&mut self, other: VariadicUse) {
        self.own_rest |= other.own_rest;
        self.alias |= other.alias;
        self.elsewhere |= other.elsewhere;
    }

    /// Whether the use counts at `site`.
    fn counts_at(self, site: TypeArgumentSite) -> bool {
        match site {
            TypeArgumentSite::Call => self.alias || self.elsewhere,
            TypeArgumentSite::Instance => self.any(),
        }
    }
}

/// Where the checker binds type arguments to a signature's type
/// parameters, which decides which of their uses count.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TypeArgumentSite {
    /// A call: it packs its own rest parameter's tuple as the instance
    /// does, so that use is no mismatch.
    Call,
    /// An `InstantiateFunction` or a generic reference: the instance is a
    /// value's type, every use counts.
    Instance,
}

/// A type parameter's uses: its own (its declarations' facts) or its
/// answer (with those of the parameters it reaches).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Uses {
    /// Uses where the parameter is the whole element or argument: they
    /// count where the argument may make a rest element.
    pub(super) by_shape: VariadicUse,
    /// Uses where it is a part: they count whatever the argument.
    pub(super) whatever: VariadicUse,
    /// Whether a use came from a node or a walk this read could not
    /// decide (the refusal says so).
    pub(super) undecided: bool,
}

impl Uses {
    /// The fail-safe answer: undecided, a use of every kind everywhere (a
    /// part use too, which counts whatever the argument).
    const UNDECIDED: Uses = Uses {
        by_shape: VariadicUse::EVERY,
        whatever: VariadicUse::EVERY,
        undecided: true,
    };

    fn any(self) -> bool {
        self.by_shape.any() || self.whatever.any()
    }

    /// Whether the uses count at `site` for an argument of the shape
    /// `argument`: a use by shape where it may make a rest element, any
    /// other where it is not a type variable (whose instance stays
    /// generic, its variadic elements variadic).
    fn count_at(self, site: TypeArgumentSite, argument: ArgumentShape) -> bool {
        (argument.rest_element && self.by_shape.counts_at(site))
            || (!argument.type_variable && self.whatever.counts_at(site))
    }
}

/// What a type argument is, for [`Uses::count_at`].
#[derive(Clone, Copy, Debug)]
struct ArgumentShape {
    /// It may make a rest element ([`Lowerer::makes_rest_element`]).
    rest_element: bool,
    /// It is a type variable (a type parameter, an indexed access of
    /// one).
    type_variable: bool,
}

/// What a type parameter's declarations say of it.
#[derive(Clone, Default, Debug)]
struct Facts {
    /// Its own uses.
    uses: Uses,
    /// The type parameters of other declarations it is passed to as a type
    /// argument.
    passed: Vec<Pass>,
}

/// A use of the type parameters a type node names, as it is recorded.
#[derive(Clone, Copy, Debug)]
struct NamedUse {
    /// Where the node makes its element.
    use_: VariadicUse,
    /// The one parameter whose argument decides the node's shape, if one
    /// does.
    shaped_by: Option<SymbolId>,
    /// Whether the read cannot tell what the node makes of them.
    undecided: bool,
}

/// A type parameter passed to another declaration's as a type argument.
#[derive(Clone, Copy, Debug)]
struct Pass {
    /// The type parameter it is passed to.
    to: SymbolId,
    /// Whether it is the whole argument, or decides its shape
    /// ([`Lowerer::shaping_parameter`]).
    whole: bool,
    /// Where the reference is written (`...a: W<A>`).
    place: TuplePlace,
}

/// Where a tuple of a variadic element is written in the declaration
/// `container` ([`tuple_place`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TuplePlace {
    /// The type of the declaration's own rest parameter (a signature's).
    OwnRest,
    /// The type of a rest parameter of the class's constructor: no use of
    /// the class's type parameters, as a `new` (and a `super(...)`) packs
    /// its arguments as the instance does and an instance's type
    /// (`K<number[]>`) has no constructor.
    ConstructorsRest,
    /// The whole type of an alias.
    Alias,
    /// Anywhere else.
    Elsewhere,
}

/// What the uses a parameter reaches count as ([`Lowerer::reach_of`]).
#[derive(Clone, Copy, Default, Debug)]
struct Reach {
    /// A use by shape, reached whole all the way.
    by_shape: bool,
    /// A use that counts whatever the argument.
    whatever: bool,
    /// An undecided one.
    undecided: bool,
}

impl Reach {
    const UNDECIDED: Reach = Reach {
        by_shape: true,
        whatever: true,
        undecided: true,
    };

    fn join(&mut self, other: Reach) {
        self.by_shape |= other.by_shape;
        self.whatever |= other.whatever;
        self.undecided |= other.undecided;
    }
}

/// A parameter's frame in [`Lowerer::reach_of`]'s walk.
struct ReachFrame {
    symbol: SymbolId,
    /// Its order of visit.
    visit: usize,
    /// The least visit its walk reached still on the stack.
    low: usize,
    /// What it and the walk below it reach so far.
    reach: Reach,
    /// The passes it has left to follow.
    next: Vec<SymbolId>,
}

/// The reads' state, per program.
#[derive(Default)]
pub(super) struct VariadicUses {
    /// Each type parameter's facts, from every declaration scanned.
    facts: rustc_hash::FxHashMap<SymbolId, Facts>,
    /// The declarations scanned, each with whether its read finished
    /// within its allowance.
    scanned_containers: rustc_hash::FxHashMap<Node, bool>,
    /// Whether each alias's type parameter asked about is used in its tuple
    /// alone ([`Lowerer::is_alias_tuples_alone`]).
    aliases_alone: rustc_hash::FxHashMap<SymbolId, bool>,
    /// Each type parameter's answer, once read whole.
    answers: rustc_hash::FxHashMap<SymbolId, Uses>,
    /// The position of the type parameter that decides each alias's shape
    /// ([`Lowerer::shaping_index`]); none while it is read.
    shaping: rustc_hash::FxHashMap<SymbolId, Option<usize>>,
    /// The type parameter of a declaration (the second) that decides the
    /// shape of a type node in it (the first), once read
    /// ([`Lowerer::shaping_parameter`]).
    shaped: rustc_hash::FxHashMap<(Node, Node), Option<SymbolId>>,
    /// Each parameter's reach passed whole, and passed as a part.
    whole_reaches: rustc_hash::FxHashMap<SymbolId, Reach>,
    part_reaches: rustc_hash::FxHashMap<SymbolId, Reach>,
}

impl VariadicUses {
    fn reaches(&self, whole: bool) -> &rustc_hash::FxHashMap<SymbolId, Reach> {
        if whole {
            &self.whole_reaches
        } else {
            &self.part_reaches
        }
    }

    fn reaches_mut(&mut self, whole: bool) -> &mut rustc_hash::FxHashMap<SymbolId, Reach> {
        if whole {
            &mut self.whole_reaches
        } else {
            &mut self.part_reaches
        }
    }
}

/// What decides whether a type node may make a rest element
/// ([`Lowerer::shaping_step`]).
enum ShapingStep {
    /// The node it holds.
    Into(Node),
    /// The type argument of the alias it names.
    Alias(SymbolId),
    /// No one type parameter.
    Other,
}

/// A read's allowance ([`MIN_EXTRA`]).
struct Allowance {
    /// The nodes the declaration's read visits ([`read_nodes`]).
    nodes: u64,
    /// The steps charged beyond them so far.
    extra: u64,
}

impl Allowance {
    /// Charges one step beyond the visits: `false` past the allowance.
    fn charge(&mut self) -> bool {
        self.extra = self.extra.saturating_add(1);
        self.extra <= MIN_EXTRA.saturating_add(self.nodes.saturating_mul(EXTRA_PER_NODE))
    }
}

impl<'l> Lowerer<'l, '_> {
    /// Refuses (row `tuple-rest`) the call or instantiation `node` whose
    /// callee's signature is `signature` (the checker's resolved one, an
    /// instance of its declaration's) at the checker's `arguments` for its
    /// type parameters, where one may make a rest element of a variadic
    /// element its type parameter is ([`Uses::count_at`]): outside the
    /// callee's own rest parameter at a [`TypeArgumentSite::Call`],
    /// anywhere at a [`TypeArgumentSite::Instance`].
    pub(super) fn refuse_rest_element_arguments(
        &mut self,
        node: Node,
        signature: SignatureId,
        arguments: &[TypeId],
        site: TypeArgumentSite,
    ) -> super::script::Step<()> {
        let parameters = self
            .signature_targets(signature)
            .map(|targets| targets.last().copied().unwrap_or(signature))
            .map(|declared| self.checker.sig(declared).type_parameters.to_vec());
        for (index, argument) in arguments.iter().enumerate() {
            let parameter = parameters.as_ref().and_then(|all| all.get(index)).copied();
            let uses = match parameter {
                Some(parameter) => self.uses_of_type(parameter),
                None if parameters.is_none() => Uses::UNDECIDED,
                // (An argument past the declared signature's parameters
                // binds none of them: `new this(1)` in a static method,
                // whose signature the checker binds for a generic
                // subclass's parameters too, `class_rules.rs`'
                // `a_subclass_constructor_that_takes_the_base_s_arguments_lowers`.)
                None => continue,
            };
            if !uses.any() {
                continue;
            }
            let shape = self.argument_shape(*argument);
            if uses.count_at(site, shape) {
                return Err(self.refuse_rest_element_argument(
                    node,
                    *argument,
                    parameter,
                    uses,
                    shape.rest_element,
                ));
            }
        }
        Ok(())
    }

    /// The refusal at `node` of the type argument `argument` for the type
    /// parameter `parameter` (when the declaration was found), of the
    /// uses `uses`, for an argument that may make a rest element or not
    /// (`rest_element`), D-693: the note says how the use was found.
    fn refuse_rest_element_argument(
        &mut self,
        node: Node,
        argument: TypeId,
        parameter: Option<TypeId>,
        uses: Uses,
        rest_element: bool,
    ) -> super::script::Stop {
        let argument = self.type_text(argument);
        let name = match parameter {
            Some(parameter) => format!("`{}`", self.type_text(parameter)),
            None => "its type parameter".to_string(),
        };
        let construct = format!("the type argument `{argument}` for {name}");
        let how = if uses.undecided {
            format!(
                "this compiler could not decide whether {name} is a variadic element beside \
                 fixed ones (`[string, ...A]`): its declaration passes it where this compiler \
                 reads no declaration (a type query, an instantiation expression, a \
                 declaration not found) or past what it reads of it, so the type argument \
                 `{argument}` may make a tuple of a rest element (fail-safe)"
            )
        } else if rest_element && uses.by_shape.any() {
            format!(
                "{name} is a variadic element beside fixed ones in a tuple of its declaration \
                 (`[string, ...A]`), which the type argument `{argument}` makes a tuple of a \
                 rest element"
            )
        } else {
            format!(
                "{name} is named in a variadic element beside fixed ones in its declaration \
                 (`[string, ...P[\"a\"]]`), whose instance at the type argument `{argument}` \
                 may be a tuple of a rest element"
            )
        };
        let note = format!(
            "{how}, whose values a function of its elements as parameters is not called as; a \
             tuple of a rest element has no form in the runtime's typed AST \
             ({TUPLE_REST_NOTE}); give {name} a tuple of fixed elements as its type argument"
        );
        self.refuse_shape(node, &construct, note)
    }

    /// Whether the reference `t` to a generic interface, class or alias
    /// (the checker's instance) binds a type parameter that is a variadic
    /// element beside fixed ones to an argument that may make a rest
    /// element of it ([`Self::refuse_rest_element_arguments`]'s criterion
    /// at a [`TypeArgumentSite::Instance`]).
    pub(super) fn instantiates_rest_element(&mut self, t: TypeId) -> bool {
        let mut pairs: Vec<(TypeId, TypeId)> = Vec::new();
        if let Some(alias) = self.alias_of(t)
            && !alias.type_arguments.is_empty()
        {
            let parameters = self
                .checker
                .get_local_type_parameters_of_class_or_interface_or_type_alias(alias.symbol);
            pairs.extend(
                parameters
                    .into_iter()
                    .zip(alias.type_arguments.iter().copied()),
            );
        }
        if let TypeData::TypeReference(reference) = &self.checker.ty(t).data {
            let target = reference.object.target;
            if !self.checker.is_tuple_type(t)
                && let TypeData::Interface(interface) = &self.checker.ty(target).data
                // (The checker lists the type's own `this` type after its
                // type parameters, and its argument after theirs.)
                && let Some((_, parameters)) = interface.all_type_parameters.split_last()
            {
                let parameters = parameters.to_vec();
                let arguments = self.checker.get_type_arguments(t).to_vec();
                pairs.extend(parameters.into_iter().zip(arguments));
            }
        }
        pairs.into_iter().any(|(parameter, argument)| {
            let shape = self.argument_shape(argument);
            self.uses_of_type(parameter)
                .count_at(TypeArgumentSite::Instance, shape)
        })
    }

    /// The chain of targets of `signature` (the signatures it is an
    /// instance of, the declaration's last), empty for a declaration's
    /// own; `None` past [`MAX_SIGNATURE_TARGETS`].
    pub(super) fn signature_targets(&self, signature: SignatureId) -> Option<Vec<SignatureId>> {
        let mut targets = Vec::new();
        let mut at = signature;
        for _ in 0..MAX_SIGNATURE_TARGETS {
            let target = self.checker.sig(at).target;
            if target.is_nil() {
                return Some(targets);
            }
            targets.push(target);
            at = target;
        }
        None
    }

    /// The shape of the checker's type argument `t` ([`ArgumentShape`]).
    fn argument_shape(&mut self, t: TypeId) -> ArgumentShape {
        ArgumentShape {
            rest_element: self.makes_rest_element(t),
            type_variable: self
                .checker
                .ty(t)
                .flags
                .intersects(TypeFlags::TYPE_VARIABLE),
        }
    }

    /// Whether the checker's type argument `t` may make a rest element of
    /// a variadic element it is substituted for: an array (read-only or
    /// not), a tuple of a rest element, an array-like object type, or a
    /// union or an intersection with such a member; not a tuple of fixed
    /// elements (spliced in) nor a type variable (still variadic).
    fn makes_rest_element(&mut self, t: TypeId) -> bool {
        let mut pending = vec![t];
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(at) = pending.pop() {
            if !seen.insert(at) {
                continue;
            }
            match &self.checker.ty(at).data {
                TypeData::Union(union) => {
                    pending.extend(union.union_or_intersection.types.iter().copied());
                    continue;
                }
                TypeData::Intersection(intersection) => {
                    pending.extend(intersection.union_or_intersection.types.iter().copied());
                    continue;
                }
                _ => {}
            }
            if self
                .checker
                .ty(at)
                .flags
                .intersects(TypeFlags::TYPE_VARIABLE)
            {
                continue;
            }
            if self.checker.is_tuple_type(at) {
                if self
                    .checker
                    .target_tuple_type(at)
                    .combined_flags
                    .intersects(ElementFlags::REST)
                {
                    return true;
                }
                continue;
            }
            if self.checker.is_array_like_type(at) {
                return true;
            }
        }
        false
    }

    /// The answer for the type parameter `symbol` ([`Uses`]): its own
    /// uses, and those of the parameters it reaches through the type
    /// arguments its declarations pass ([`Self::reach_of`]), a use reached
    /// through a part of an argument counting whatever the argument.
    pub(super) fn uses_of(&mut self, symbol: SymbolId) -> Uses {
        if let Some(answer) = self.variadic_uses.answers.get(&symbol) {
            return *answer;
        }
        let root = self.facts_of(symbol);
        let mut answer = root.uses;
        for pass in root.passed {
            if self.is_rests_alias(pass) {
                answer.by_shape.own_rest |= pass.place == TuplePlace::OwnRest;
                continue;
            }
            let reach = self.reach_of(pass.to, pass.whole);
            answer.by_shape.elsewhere |= reach.by_shape;
            answer.whatever.elsewhere |= reach.whatever;
            answer.undecided |= reach.undecided;
        }
        self.variadic_uses.answers.insert(symbol, answer);
        answer
    }

    /// Whether `pass` is a rest parameter's type written through an alias
    /// of a tuple (`...a: W<A>` of a `type W<U> = [string, ...U]`, or of a
    /// `type W<U> = V<U>` of such a `V`, I-1884) that uses the parameter it is
    /// passed to in that tuple alone: the use the tuple written there would
    /// be, a signature's own rest or none, a constructor's.
    fn is_rests_alias(&mut self, pass: Pass) -> bool {
        pass.whole
            && matches!(
                pass.place,
                TuplePlace::OwnRest | TuplePlace::ConstructorsRest
            )
            && self.is_alias_tuples_alone(pass.to)
    }

    /// Whether the alias that declares the type parameter `symbol` uses it in
    /// the tuple that is its whole type alone, its own or that of the aliases
    /// it passes the parameter on to (each once). Kept for the program.
    fn is_alias_tuples_alone(&mut self, symbol: SymbolId) -> bool {
        if let Some(alone) = self.variadic_uses.aliases_alone.get(&symbol) {
            return *alone;
        }
        let mut seen = rustc_hash::FxHashSet::default();
        let mut pending = vec![symbol];
        let mut found = false;
        let mut alone = true;
        while alone && let Some(at) = pending.pop() {
            if !seen.insert(at) {
                continue;
            }
            if !self.read_declarations(at) {
                alone = false;
                break;
            }
            let Some(alias) = self.variadic_uses.facts.get(&at) else {
                continue;
            };
            found |= alias.uses.by_shape.alias;
            alone = !alias.uses.undecided
                && !alias.uses.whatever.any()
                && !alias.uses.by_shape.own_rest
                && !alias.uses.by_shape.elsewhere
                && alias
                    .passed
                    .iter()
                    .all(|pass| pass.whole && pass.place == TuplePlace::Alias);
            pending.extend(alias.passed.iter().map(|pass| pass.to));
        }
        let alone = alone && found;
        self.variadic_uses.aliases_alone.insert(symbol, alone);
        alone
    }

    /// Where the type node `tuple` stands in `container` ([`tuple_place`]):
    /// a node spread as the one variadic element of a tuple (`[string,
    /// ...V<A>]`), or passed to an alias as the argument that decides its
    /// tuple (`N<N<A>>`), stands where that tuple or that alias's reference
    /// does. Past [`MAX_PLACE_CLIMB`] steps, anywhere else (fail-safe).
    fn standing_of(&mut self, tuple: Node, container: Node) -> TuplePlace {
        let ast = self.ast;
        let mut at = tuple;
        for _ in 0..MAX_PLACE_CLIMB {
            let place = tuple_place(ast, at, container);
            if place != TuplePlace::Elsewhere {
                return place;
            }
            let mut child = at;
            let mut holder = at.parent(ast);
            while matches!(
                holder.kind(ast),
                SyntaxKind::TypeOperator | SyntaxKind::ParenthesizedType
            ) {
                child = holder;
                holder = holder.parent(ast);
            }
            if self.is_variadic_element(holder) {
                holder = holder.parent(ast);
            }
            // (The holder's shape is decided by what `shaping_step` goes into:
            // the node climbed from, or it is another's.)
            let decided_by = match self.shaping_step(holder) {
                ShapingStep::Into(next) => Some(next),
                ShapingStep::Alias(alias) => self
                    .shaping_index(alias)
                    .and_then(|index| holder.type_arguments(ast).iter().nth(index)),
                ShapingStep::Other => None,
            };
            if decided_by != Some(child) {
                return TuplePlace::Elsewhere;
            }
            at = holder;
        }
        TuplePlace::Elsewhere
    }

    /// What the uses of `symbol` and of every parameter it reaches count
    /// as, `symbol` passed whole (`whole`) or as a part of an argument (a
    /// part's every pass is a part). Each mode's graph of passes is read
    /// once for the program: its strongly connected components (Tarjan's
    /// walk, on a heap stack) share one reach, memoized for every member,
    /// so a cycle of declarations (`interface A<T> { b?: B<T> }`,
    /// `interface B<U> { a?: A<U> }`) is read whole and the work is linear
    /// in the passes. A whole walk asks the part one of its part passes,
    /// which asks no whole walk.
    fn reach_of(&mut self, symbol: SymbolId, whole: bool) -> Reach {
        if let Some(reach) = self.variadic_uses.reaches(whole).get(&symbol) {
            return *reach;
        }
        // (Each visited parameter's order of visit; a parameter visited
        // and not memoized is on the stack.)
        let mut order: rustc_hash::FxHashMap<SymbolId, usize> = rustc_hash::FxHashMap::default();
        let mut stack: Vec<SymbolId> = Vec::new();
        let mut frames: Vec<ReachFrame> = Vec::new();
        let first = self.reach_frame(symbol, whole, &mut order, &mut stack);
        frames.push(first);
        while let Some(top) = frames.last_mut() {
            if let Some(next) = top.next.pop() {
                if let Some(reach) = self.variadic_uses.reaches(whole).get(&next) {
                    top.reach.join(*reach);
                } else if let Some(visit) = order.get(&next) {
                    // (Visited and not memoized: on the stack, a member of
                    // a component still read.)
                    top.low = top.low.min(*visit);
                } else {
                    let frame = self.reach_frame(next, whole, &mut order, &mut stack);
                    frames.push(frame);
                }
                continue;
            }
            let Some(done) = frames.pop() else {
                break;
            };
            if done.low == done.visit {
                // (The component's root: every member is on the stack above
                // it, and its reach is the root's.)
                while let Some(member) = stack.pop() {
                    self.variadic_uses
                        .reaches_mut(whole)
                        .insert(member, done.reach);
                    if member == done.symbol {
                        break;
                    }
                }
            }
            match frames.last_mut() {
                Some(parent) => {
                    parent.low = parent.low.min(done.low);
                    parent.reach.join(done.reach);
                }
                None => return done.reach,
            }
        }
        // (Unreached: the root's frame returns; fail-safe.)
        Reach::UNDECIDED
    }

    /// The walk's frame of `symbol` in [`Self::reach_of`]'s mode `whole`:
    /// its own uses' count, its visit, and the passes the mode follows (a
    /// whole walk's part passes joined at once from the part walk).
    fn reach_frame(
        &mut self,
        symbol: SymbolId,
        whole: bool,
        order: &mut rustc_hash::FxHashMap<SymbolId, usize>,
        stack: &mut Vec<SymbolId>,
    ) -> ReachFrame {
        let facts = self.facts_of(symbol);
        let visit = order.len();
        order.insert(symbol, visit);
        stack.push(symbol);
        let uses = facts.uses;
        let mut reach = Reach {
            by_shape: false,
            whatever: uses.whatever.any() || (!whole && uses.by_shape.any()),
            undecided: uses.undecided,
        };
        reach.by_shape = !reach.whatever && uses.by_shape.any();
        let mut next = Vec::new();
        for pass in facts.passed {
            // (Of a class: a signature's type parameter is passed to by no
            // other declaration.)
            if self.is_rests_alias(pass) {
                continue;
            }
            if !whole || pass.whole {
                next.push(pass.to);
            } else {
                let part = self.reach_of(pass.to, false);
                reach.join(part);
            }
        }
        ReachFrame {
            symbol,
            visit,
            low: visit,
            reach,
            next,
        }
    }

    /// [`Self::uses_of`] the checker's type parameter `parameter`.
    fn uses_of_type(&mut self, parameter: TypeId) -> Uses {
        let symbol = self.checker.ty(parameter).symbol;
        if symbol.is_nil() {
            return Uses::UNDECIDED;
        }
        self.uses_of(symbol)
    }

    /// The facts of the type parameter `symbol`, each declaration of it
    /// read; undecided where it has none, or a declaration's read went past
    /// its allowance.
    fn facts_of(&mut self, symbol: SymbolId) -> Facts {
        if !self.read_declarations(symbol) {
            return Facts {
                uses: Uses::UNDECIDED,
                passed: Vec::new(),
            };
        }
        self.variadic_uses
            .facts
            .get(&symbol)
            .cloned()
            .unwrap_or_default()
    }

    /// Reads each declaration of the type parameter `symbol` that no walk
    /// read yet: `false` where it has none, or a declaration's read went past
    /// its allowance.
    fn read_declarations(&mut self, symbol: SymbolId) -> bool {
        if symbol.is_nil() {
            return false;
        }
        // (A value of its name in its scope shares its symbol: `<T>(T: T)`,
        // `class C<data> { data: data; }`.)
        let declarations: Vec<Node> = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .filter(|declaration| declaration.kind(self.ast) == SyntaxKind::TypeParameter)
            .collect();
        if declarations.is_empty() {
            return false;
        }
        for declaration in declarations {
            let container = declaration.parent(self.ast);
            let finished = match self.variadic_uses.scanned_containers.get(&container) {
                Some(finished) => *finished,
                None => {
                    let finished = self.scan_container(container).is_some();
                    self.variadic_uses
                        .scanned_containers
                        .insert(container, finished);
                    finished
                }
            };
            if !finished {
                return false;
            }
        }
        true
    }

    /// Reads the declaration `container` once for all the type parameters
    /// it declares (bodies apart: what a body holds is of its own
    /// instance's types): a tuple's variadic element that names one, of two
    /// elements or more; a type argument naming one, passed to the type
    /// parameter of the reference's declaration at its position (a
    /// declaration not found, undecided); a conditional type naming one
    /// whose branches hold a variadic element (an `infer` it gives may be
    /// one, fail-safe); any other node's type arguments that name one (a
    /// type query, an `import()` type's `typeof` too, an instantiation
    /// expression), undecided. `None` past its allowance.
    fn scan_container(&mut self, container: Node) -> Option<()> {
        let ast = self.ast;
        let mut allowance = Allowance {
            nodes: read_nodes(ast, container),
            extra: 0,
        };
        let mut pending = vec![container];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            match at.kind(ast) {
                // (A body's types are its instance's.)
                SyntaxKind::Block => continue,
                SyntaxKind::TupleType => {
                    let elements = at.elements(ast).to_vec();
                    let place = self.standing_of(at, container);
                    if elements.len() >= 2 && place != TuplePlace::ConstructorsRest {
                        for element in elements {
                            if self.is_variadic_element(element) {
                                let spread = element.type_(ast);
                                let shaped_by = self.shaping_parameter(spread, container);
                                let recorded = NamedUse {
                                    use_: VariadicUse::at(place),
                                    shaped_by,
                                    undecided: false,
                                };
                                self.record_named(spread, container, recorded, &mut allowance)?;
                            }
                        }
                    }
                }
                SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments => {
                    self.scan_reference(at, container, &mut allowance)?;
                }
                // (`import("p").Item<T>` names a declaration as a type
                // reference does: the scope writes a class's reference to
                // another package's, or to its own from the scope's global
                // files, so, I-877.)
                SyntaxKind::ImportType if !at.is_type_of(ast) => {
                    self.scan_reference(at, container, &mut allowance)?;
                }
                SyntaxKind::ConditionalType => {
                    if self.holds_variadic_element(at.true_type(ast), &mut allowance)?
                        || self.holds_variadic_element(at.false_type(ast), &mut allowance)?
                    {
                        // (Whatever part of it the `infer` takes.)
                        let check = at.check_type(ast);
                        let recorded = NamedUse {
                            use_: VariadicUse::at(TuplePlace::Elsewhere),
                            shaped_by: self.whole_parameter(check, container),
                            undecided: false,
                        };
                        self.record_named(check, container, recorded, &mut allowance)?;
                    }
                }
                _ => {
                    // (A type query's, an instantiation expression's:
                    // passed to no declaration read here.)
                    let arguments = at.type_arguments(ast).to_vec();
                    for argument in arguments {
                        self.record_undecided(argument, container, &mut allowance)?;
                    }
                }
            }
            // (A function's body, an expression one too, is its instance's.)
            let body = at.body(ast);
            at.for_each_child(ast, |child| {
                if body.is_nil() || child != body {
                    pending.push(child);
                }
                false
            });
        }
        Some(())
    }

    /// Records `recorded` for each of `container`'s type parameters the type
    /// node `node` names: by shape for the one that decides `node`'s,
    /// whatever the argument for any other.
    fn record_named(
        &mut self,
        node: Node,
        container: Node,
        recorded: NamedUse,
        allowance: &mut Allowance,
    ) -> Option<()> {
        for parameter in self.named_parameters(node, container, allowance)? {
            let uses = &mut self.variadic_uses.facts.entry(parameter).or_default().uses;
            if recorded.shaped_by == Some(parameter) {
                uses.by_shape.join(recorded.use_);
            } else {
                uses.whatever.join(recorded.use_);
            }
            uses.undecided |= recorded.undecided;
        }
        Some(())
    }

    /// Records an undecided use for each of `container`'s type parameters
    /// the type argument `argument` names, passed where this read finds no
    /// declaration.
    fn record_undecided(
        &mut self,
        argument: Node,
        container: Node,
        allowance: &mut Allowance,
    ) -> Option<()> {
        let recorded = NamedUse {
            use_: VariadicUse::at(TuplePlace::Elsewhere),
            shaped_by: self.whole_parameter(argument, container),
            undecided: true,
        };
        self.record_named(argument, container, recorded, allowance)
    }

    /// Records the type arguments of the reference `reference` (in
    /// `container`) that name `container`'s type parameters: each passed
    /// to the type parameter of the reference's declaration at its
    /// position, or an undecided use where that declaration is not found.
    fn scan_reference(
        &mut self,
        reference: Node,
        container: Node,
        allowance: &mut Allowance,
    ) -> Option<()> {
        let ast = self.ast;
        let arguments = reference.type_arguments(ast).to_vec();
        let mut passed: Vec<(usize, Node, Vec<SymbolId>)> = Vec::new();
        for (index, argument) in arguments.into_iter().enumerate() {
            let named = self.named_parameters(argument, container, allowance)?;
            if !named.is_empty() {
                passed.push((index, argument, named));
            }
        }
        if passed.is_empty() {
            return Some(());
        }
        let name = match reference.kind(ast) {
            SyntaxKind::TypeReference => reference.type_name(ast),
            SyntaxKind::ImportType => reference.qualifier(ast),
            _ => reference.expression(ast),
        };
        // (`import("p")<T>`, an error: it names a module, no type.)
        let mut target = if name.is_nil() {
            SymbolId::NIL
        } else {
            self.symbol_at(name)
        };
        if !target.is_nil()
            && self
                .checker
                .sym(target)
                .flags
                .intersects(SymbolFlags::ALIAS)
        {
            target = self.checker.resolve_alias(target);
        }
        // (A class's `extends` names a value whose construct signatures
        // make the base, `extends kit.Holder<T>` or a package's
        // `__submilli_parent_N<T>`: the declaration of the class's base
        // type, as the checker resolves it.)
        if !self.declares_a_type(target)
            && let Some(base) = self.extended_class(reference)
        {
            target = base;
        }
        let targets = if self.declares_a_type(target) {
            self.checker
                .get_local_type_parameters_of_class_or_interface_or_type_alias(target)
        } else {
            Vec::new()
        };
        let place = self.standing_of(reference, container);
        for (index, argument, named) in passed {
            let receiver = targets
                .get(index)
                .map(|parameter| self.checker.ty(*parameter).symbol)
                .filter(|symbol| !symbol.is_nil());
            let Some(receiver) = receiver else {
                // (A reference the checker gives the error type, an unknown
                // name or too many type arguments, which it reports: its
                // instance is that type whatever the arguments.)
                if self.is_error_reference(reference) {
                    return Some(());
                }
                self.record_undecided(argument, container, allowance)?;
                continue;
            };
            let whole = self.shaping_parameter(argument, container);
            for parameter in named {
                self.variadic_uses
                    .facts
                    .entry(parameter)
                    .or_default()
                    .passed
                    .push(Pass {
                        to: receiver,
                        whole: whole == Some(parameter),
                        place,
                    });
            }
        }
        Some(())
    }

    /// Whether the tuple element `element` is a variadic one (`...A`,
    /// `...rest: A`).
    fn is_variadic_element(&self, element: Node) -> bool {
        match element.kind(self.ast) {
            SyntaxKind::RestType => true,
            SyntaxKind::NamedTupleMember => !element.dot_dot_dot_token(self.ast).is_nil(),
            _ => false,
        }
    }

    /// Whether the checker gives the type reference `reference` (an
    /// `import()` type too) the error type (a name it cannot find, a wrong
    /// count of type arguments: an error it reports).
    fn is_error_reference(&mut self, reference: Node) -> bool {
        if !matches!(
            reference.kind(self.ast),
            SyntaxKind::TypeReference | SyntaxKind::ImportType
        ) {
            return false;
        }
        self.checker.begin_query();
        let t = self.checker.get_type_from_type_node(reference);
        // (`isErrorType`: the error type, or the `any` of an alias's
        // reference to an unknown name.)
        self.checker.is_error_type(t)
    }

    /// The declaration of the base type of the class whose `extends`
    /// clause `reference` is, as the checker resolves it (its first base
    /// type's target), if it is one.
    fn extended_class(&mut self, reference: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let clause = reference.parent(ast);
        let class = clause.parent(ast);
        if clause.kind(ast) != SyntaxKind::HeritageClause
            || clause.token(ast) != SyntaxKind::ExtendsKeyword
            || !matches!(
                class.kind(ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
        {
            return None;
        }
        self.checker.begin_query();
        let symbol = self.checker.get_symbol_of_declaration(class);
        if symbol.is_nil() {
            return None;
        }
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        let base = self.checker.get_base_types(declared).first().copied()?;
        let TypeData::TypeReference(base) = &self.checker.ty(base).data else {
            return None;
        };
        let target = base.object.target;
        Some(self.checker.ty(target).symbol).filter(|symbol| !symbol.is_nil())
    }

    /// Whether `symbol` declares a type of type parameters: an alias, a
    /// class or an interface.
    fn declares_a_type(&self, symbol: SymbolId) -> bool {
        !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::TYPE_ALIAS | SymbolFlags::CLASS | SymbolFlags::INTERFACE)
    }

    /// The type parameter of `container` that the type node `node` is,
    /// whole (a reference to it of no type arguments), if any.
    fn whole_parameter(&mut self, node: Node, container: Node) -> Option<SymbolId> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::TypeReference || !node.type_arguments(ast).is_empty() {
            return None;
        }
        let symbol = self.symbol_at(node.type_name(ast));
        (!symbol.is_nil() && self.declares_parameter(container, symbol)).then_some(symbol)
    }

    /// The type parameter of `container` whose argument alone decides
    /// whether the type node `node` may make a rest element, if there is
    /// one: the parameter `node` is, or the one it holds as the one
    /// variadic element of a tuple (`[boolean, ...A]`), through a reference
    /// to an alias of such a tuple too (`W<A>` of a `type W<U> = [0,
    /// ...U]`, `W<W<A>>`; I-589). Passed on, such a node's instance makes a
    /// rest element where the parameter's does, as the parameter passed
    /// whole would. Read once for each node of the declaration, so in time
    /// linear in it.
    fn shaping_parameter(&mut self, node: Node, container: Node) -> Option<SymbolId> {
        let mut read = Vec::new();
        let mut at = node;
        let found = loop {
            if let Some(known) = self.variadic_uses.shaped.get(&(at, container)) {
                break *known;
            }
            read.push(at);
            if let Some(parameter) = self.whole_parameter(at, container) {
                break Some(parameter);
            }
            let next = match self.shaping_step(at) {
                ShapingStep::Into(next) => Some(next),
                ShapingStep::Alias(alias) => self
                    .shaping_index(alias)
                    .and_then(|index| at.type_arguments(self.ast).iter().nth(index)),
                ShapingStep::Other => None,
            };
            let Some(next) = next else {
                break None;
            };
            at = next;
        };
        for node in read {
            self.variadic_uses.shaped.insert((node, container), found);
        }
        found
    }

    /// What decides whether the type node `node`, no type parameter whole,
    /// may make a rest element ([`Self::shaping_parameter`]).
    fn shaping_step(&mut self, node: Node) -> ShapingStep {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ParenthesizedType => ShapingStep::Into(node.type_(ast)),
            SyntaxKind::TypeOperator if node.operator(ast) == SyntaxKind::ReadonlyKeyword => {
                ShapingStep::Into(node.type_(ast))
            }
            SyntaxKind::TupleType => {
                let elements = node.elements(ast).to_vec();
                let mut variadic = elements
                    .into_iter()
                    .filter(|element| self.is_variadic_element(*element));
                match (variadic.next(), variadic.next()) {
                    (Some(element), None) => ShapingStep::Into(element.type_(ast)),
                    _ => ShapingStep::Other,
                }
            }
            SyntaxKind::TypeReference => {
                let mut alias = self.symbol_at(node.type_name(ast));
                if !alias.is_nil() && self.checker.sym(alias).flags.intersects(SymbolFlags::ALIAS) {
                    alias = self.checker.resolve_alias(alias);
                }
                if !alias.is_nil()
                    && self
                        .checker
                        .sym(alias)
                        .flags
                        .intersects(SymbolFlags::TYPE_ALIAS)
                {
                    ShapingStep::Alias(alias)
                } else {
                    ShapingStep::Other
                }
            }
            _ => ShapingStep::Other,
        }
    }

    /// The position of the type parameter of the alias `alias` that decides
    /// whether its instance may make a rest element
    /// ([`Self::shaping_parameter`] of its type), if one does. Read once for
    /// the program, so in time linear in its aliases, whichever is asked
    /// first; the aliases it goes through are on a heap stack (`type A<T> =
    /// B<T>`, as long a chain as the program writes). One that goes through
    /// itself has none.
    fn shaping_index(&mut self, alias: SymbolId) -> Option<usize> {
        // (Each alias still read, its declaration and the node its read is
        // at.)
        let mut reading: Vec<(SymbolId, Node, Node)> = Vec::new();
        let mut asked = alias;
        loop {
            // (An alias not read yet is read first; one being read is in a
            // cycle, which the checker reports.)
            if !self.variadic_uses.shaping.contains_key(&asked) {
                self.variadic_uses.shaping.insert(asked, None);
                if let Some(declaration) = self.alias_declaration(asked) {
                    let body = declaration.type_(self.ast);
                    reading.push((asked, declaration, body));
                }
            }
            let Some((symbol, declaration, at)) = reading.last().copied() else {
                return self.variadic_uses.shaping.get(&alias).copied().flatten();
            };
            let found = if let Some(parameter) = self.whole_parameter(at, declaration) {
                self.parameter_position(declaration, parameter)
            } else {
                let next = match self.shaping_step(at) {
                    ShapingStep::Into(next) => Some(next),
                    ShapingStep::Alias(inner) => match self.variadic_uses.shaping.get(&inner) {
                        None => {
                            asked = inner;
                            continue;
                        }
                        Some(index) => {
                            index.and_then(|index| at.type_arguments(self.ast).iter().nth(index))
                        }
                    },
                    ShapingStep::Other => None,
                };
                if let (Some(next), Some(top)) = (next, reading.last_mut()) {
                    top.2 = next;
                    continue;
                }
                None
            };
            self.variadic_uses.shaping.insert(symbol, found);
            reading.pop();
        }
    }

    /// The declaration of the type alias `alias`, where it has one alone.
    fn alias_declaration(&self, alias: SymbolId) -> Option<Node> {
        let mut declarations = self
            .checker
            .sym(alias)
            .declarations
            .iter()
            .copied()
            .filter(|declaration| declaration.kind(self.ast) == SyntaxKind::TypeAliasDeclaration);
        match (declarations.next(), declarations.next()) {
            (Some(declaration), None) => Some(declaration),
            _ => None,
        }
    }

    /// The position of the type parameter `parameter` among those the
    /// alias declaration `declaration` declares.
    fn parameter_position(&self, declaration: Node, parameter: SymbolId) -> Option<usize> {
        let declared = &self.checker.sym(parameter).declarations;
        declaration
            .type_parameters(self.ast)
            .iter()
            .position(|node| declared.contains(&node))
    }

    /// The type parameters of `container` that the type node `node` names
    /// anywhere in it, once each; `None` past the allowance.
    fn named_parameters(
        &mut self,
        node: Node,
        container: Node,
        allowance: &mut Allowance,
    ) -> Option<Vec<SymbolId>> {
        let ast = self.ast;
        let mut named: Vec<SymbolId> = Vec::new();
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            allowance.charge().then_some(())?;
            if at.kind(ast) == SyntaxKind::TypeReference {
                let symbol = self.symbol_at(at.type_name(ast));
                if !symbol.is_nil()
                    && !named.contains(&symbol)
                    && self.declares_parameter(container, symbol)
                {
                    named.push(symbol);
                }
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Some(named)
    }

    /// Whether `symbol` is a type parameter that `container` declares.
    fn declares_parameter(&self, container: Node, symbol: SymbolId) -> bool {
        let symbol = self.checker.sym(symbol);
        symbol.flags.intersects(SymbolFlags::TYPE_PARAMETER)
            && symbol.declarations.iter().any(|declaration| {
                declaration.kind(self.ast) == SyntaxKind::TypeParameter
                    && declaration.parent(self.ast) == container
            })
    }

    /// Whether the type node `node` holds a variadic element beside fixed
    /// ones (a tuple of two elements or more, as the `TupleType` arm of
    /// [`Self::scan_container`] reads one); `None` past the allowance.
    fn holds_variadic_element(&mut self, node: Node, allowance: &mut Allowance) -> Option<bool> {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            allowance.charge().then_some(())?;
            if at.kind(ast) == SyntaxKind::TupleType {
                let elements = at.elements(ast).to_vec();
                if elements.len() >= 2
                    && elements
                        .into_iter()
                        .any(|element| self.is_variadic_element(element))
                {
                    return Some(true);
                }
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Some(false)
    }
}

/// The nodes of the declaration `container` that its read
/// ([`Lowerer::scan_container`]) visits: all but its function bodies, a
/// walk of the tree once.
fn read_nodes(ast: &crate::ast::Ast, container: Node) -> u64 {
    let mut count: u64 = 0;
    let mut pending = vec![container];
    while let Some(at) = pending.pop() {
        if at.is_nil() {
            continue;
        }
        count = count.saturating_add(1);
        if at.kind(ast) == SyntaxKind::Block {
            continue;
        }
        let body = at.body(ast);
        at.for_each_child(ast, |child| {
            if body.is_nil() || child != body {
                pending.push(child);
            }
            false
        });
    }
    count
}

/// Where the type node `tuple` (a tuple, or a reference to an alias of
/// one), written in the declaration `container`, stands: through
/// `readonly` and parentheses, which leave a tuple its elements. The own
/// rest parameter is that of a signature that declares the type parameter:
/// a function, a method, a function type, a call signature.
fn tuple_place(ast: &crate::ast::Ast, tuple: Node, container: Node) -> TuplePlace {
    let mut holder = tuple.parent(ast);
    while matches!(
        holder.kind(ast),
        SyntaxKind::TypeOperator | SyntaxKind::ParenthesizedType
    ) {
        holder = holder.parent(ast);
    }
    if holder == container && container.kind(ast) == SyntaxKind::TypeAliasDeclaration {
        return TuplePlace::Alias;
    }
    if holder.kind(ast) != SyntaxKind::Parameter || holder.dot_dot_dot_token(ast).is_nil() {
        return TuplePlace::Elsewhere;
    }
    let signature = holder.parent(ast);
    if signature == container
        && matches!(
            container.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::MethodSignature
                | SyntaxKind::FunctionType
                | SyntaxKind::CallSignature
        )
    {
        TuplePlace::OwnRest
    } else if signature.kind(ast) == SyntaxKind::Constructor && signature.parent(ast) == container {
        TuplePlace::ConstructorsRest
    } else {
        TuplePlace::Elsewhere
    }
}
