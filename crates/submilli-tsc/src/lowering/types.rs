//! The checker's types as the runtime's `Type` (INT-005): the walk of a
//! type, its limits and its memo, the primitives and literals, a script
//! function's type parameters and the operators over them (`keyof T`,
//! `T[K]`); the structural types are `structures`', the named types of
//! the global scope `named`'s.
//!
//! A type lowers once per checker type and is copied at each later use.
//! Every part built or copied counts to the contract's type limits, which
//! bound the walk whatever the checker shares; what the copies hold is
//! the program's memory (`kept_memory`, D-2112). TypeScript's evolving
//! markers lower as their slots' types, `unknown` and `unknown[]`
//! (D-665). What the lowering does
//! not express is an STC0025 error at the
//! node whose type it is, each a planned refusal or a form the contract
//! lacks:
//!
//! - a type the script declares (an `interface`, a `type`, an `enum`:
//!   INT-016; a `class`: INT-024 and after) that is refused at its
//!   declaration, so a type that names it is no error of its own;
//! - `any` (row `any-ban`), a symbol (row `symbols`), a generic closure,
//!   a class's constructor value, a tuple's rest element (the Cargo
//!   features of CD-008), an overload set of the program's own, a function type with
//!   a `this` parameter or an assertion signature (CD-012, approved: lowered
//!   after the re-pin that brings SUB-2276), an object type with index
//!   signatures of different values (CD-013, approved: lowered after the
//!   re-pin that brings SUB-2110);
//! - what stays generic and `Type` cannot express: a mapped or
//!   conditional type a program writes over a type parameter, an
//!   intersection that does not normalize, a `Record` of generic keys
//!   (CD-004, approved: lowered after the re-pin that brings SUB-2265).

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::compiler_limits::{MAX_TYPE_DEPTH, MAX_TYPE_NODES};
use submilli_front_end::type_size::{TypeTooLarge, measure};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{Span, Type};

use super::declarations::Open;
use super::kept_memory::{STEPS_PER_PART, bytes_of};
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{
    ElementFlags, LiteralValue, Node, ObjectFlags, SignatureKind, SymbolId, SyntaxKind, TypeData,
    TypeFlags, TypeId,
};
use crate::type_parts::{HeldWalk, held_parts};

/// The limit of the contract's types (`type_size`: nodes, depth) that a
/// type met, which bounds the lowering's own walks of a type and those of
/// its runtime tests and of the validator.
#[derive(Clone, Copy, Debug)]
pub(super) struct TypeLimit(TypeTooLarge);

impl From<TypeTooLarge> for TypeLimit {
    fn from(exceeded: TypeTooLarge) -> Self {
        TypeLimit(exceeded)
    }
}

impl TypeLimit {
    /// The failure at `span`.
    pub(super) fn into_failure(self, span: Option<Span>) -> CompilerFailure {
        self.0.into_failure(CompilerStage::Infer, span)
    }
}

/// Why a type has no lowering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outside {
    /// The lowering does not express it (STC0025, "the type `<T>`"), for
    /// the part of it that is [`Cause`].
    Unexpressed(Cause),
    /// It names a type the script declares (an `interface`, a `type`, an
    /// `enum`, a `class`) whose declaration was refused, and its error is
    /// the root.
    ScriptDeclaration,
    /// It names a type that no supplied package declares (I-048): the
    /// symbol is the placeholder the global scope declares for it.
    Unsupplied(SymbolId),
    /// It names an alias of the global scope that is circular, which
    /// TypeScript reads as `any` (row `any-ban`): the symbol is the
    /// placeholder the global scope declares for it.
    Circular(SymbolId),
    /// It is or holds the type of the `arguments` object (`IArguments`),
    /// which `submilli` mode rejects (O-59, `refused`).
    ArgumentsObject,
    /// It is or holds the type of a tagged template's strings
    /// (`TemplateStringsArray`), which the contract has no type for
    /// (CD-016, `templates`).
    TemplateStrings,
    /// It is or holds a tuple of two variadic elements or of an optional
    /// element after one (`[...T, ...U]`, `[...U, number?]`), which the
    /// contract's tuple (one variadic element and required ones after it,
    /// CD-032) has no form for (CD-034, rejected for now, D-728: owner
    /// EXT-001).
    VariadicTuple,
    /// It is or holds a tuple of a rest element (`[...number[], boolean]`),
    /// which row `tuple-rest` puts behind a Cargo feature, off (O-65,
    /// PRF-001).
    RestTuple,
    /// It is an instance of a generic interface, class or alias that binds
    /// a type parameter its declaration writes as a variadic element
    /// beside fixed ones to a type argument that makes that element a rest
    /// element (`Box<number[]>` of a `[string, ...A]`), row `tuple-rest`'s
    /// as the tuple would be (D-693).
    RestElementInstance,
    /// It is or holds an object type of several call signatures and
    /// nothing else (a program's own overloaded function's value, a type
    /// literal of repeated call signatures), which row `overloads` puts
    /// behind a Cargo feature, off (O-48, PRF-001). (A package's
    /// overloaded function's is lowered, `overload_sets`.)
    Overloads,
    /// It is or holds the checker's error type where a question the
    /// lowering asked reached the checker's instantiation depth or count
    /// (TS2589, I-108, D-907): the checker's error is reported at the
    /// construct, which row `relation-depth`'s O-121 rejects.
    InstantiationLimit,
}

/// The part that leaves a type with no lowering, where a decided row rejects
/// that part: the refusal names the row, since the type's own text may not
/// (an alias's name, `typeof C`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cause {
    /// No row decides it.
    Unnamed,
    /// A construct signature: a class's value (`typeof C`), a constructor
    /// type.
    ClassValue,
    /// `symbol` or a unique symbol.
    Symbol,
    /// `any`.
    Any,
    /// A call signature beside other members (`{ (): void; p: number }`).
    FunctionWithMembers,
    /// A `this` parameter of a function type.
    ThisParameter,
    /// The constraint of an `infer` name that names a type variable bound
    /// inside the `extends` type.
    InferConstraint,
    /// A tuple of a rest element, beside an `any` ([`Outside::RestTuple`]
    /// where the lowering stops at it).
    RestElement,
    /// Several call signatures, beside an `any` ([`Outside::Overloads`]
    /// where the lowering stops at it).
    Overloads,
    /// A generic function under a name JavaScript calls on its own
    /// (`toString`), or under a key that may be one.
    ImplicitlyCalled,
    /// A type of no name that holds itself through a generic signature: its
    /// alias inside the signature would name the signature's type parameters
    /// where they are bound otherwise (D-1857).
    HeldThroughGenericSignature,
    /// The `this` type of an interface that a package declares (D-1863).
    ThisOfPackage,
    /// No part of a type: the `declare` of a value in a module of a package
    /// (D-1934).
    AmbientValue,
}

impl Cause {
    /// The note of a refusal for this part.
    pub(super) const fn note(self) -> Option<&'static str> {
        match self {
            Self::Unnamed => None,
            Self::ClassValue => Some(
                "a constructor type, or the type of a class's own value (`typeof C`), has no form \
                 in the runtime's typed AST (row `construct-signatures`, the operator's O-64: \
                 its contract form is EXT-001's); pass a function that makes the instance \
                 (`() => C`)",
            ),
            Self::Symbol => Some(
                "`symbol` has no form in the runtime's typed AST (row `symbols`, the Cargo \
                 feature `symbols`: its contract form is EXT-001's); use a string",
            ),
            Self::Any => Some(
                "`any` has no form in the runtime's typed AST (row `any-ban`, the operator's \
                 O-04); use `unknown`, or the type the value has",
            ),
            // (The row names interfaces alone, I-753.)
            Self::FunctionWithMembers => Some(
                "a call signature beside other members (`{ (): void; p: number }`) has no form in \
                 the runtime's typed AST (row `function-expando`, the operator's O-84: its \
                 contract form is EXT-001's); declare an interface of the fields with the \
                 function as a method beside them, or a function type of the call signature alone",
            ),
            Self::HeldThroughGenericSignature => Some(
                "the type has no name and holds itself inside a generic function type \
                 (`{ on: <K>(key: K) => … }` whose method returns the object), which the lowering \
                 does not write yet (owner INT-488); declare an interface or a type alias for it \
                 and annotate the value or the function's result with it",
            ),
            Self::ThisOfPackage => Some(
                "the `this` type of an interface has no form in a package's declaration (CD-375, \
                 owner INT-487); write the interface's own name, or make the interface generic in \
                 the type its members give",
            ),
            Self::AmbientValue => Some(
                "`declare` says that the value is made elsewhere, and nothing makes one for a \
                 package but its configuration, for the parameters of `src/config.ts` \
                 (`export declare const name: string;`) when the package is built with one (row \
                 `ambient-declarations`, the operator's O-86); define the value here, import it \
                 from the module that defines it, or make it such a parameter",
            ),
            Self::ThisParameter => Some(
                "a `this` parameter has no form in the runtime's typed AST (row \
                 `this-outside-class`, the operator's O-60); pass the value as a parameter of \
                 its own",
            ),
            Self::InferConstraint => Some(
                "the constraint of an `infer` name (`infer U extends P`) names a type variable \
                 that the `extends` type binds inside itself, which has no form in the runtime's \
                 typed AST (the operator's decision on CD-163, owner EXT-001); write the \
                 constraint without that name",
            ),
            Self::RestElement => Some(
                "it holds a tuple of a rest element (`[string, ...number[]]`), which has no form \
                 in the runtime's typed AST (row `tuple-rest`, the operator's O-65: its contract \
                 form is EXT-001's); give that tuple the array type its elements are of",
            ),
            Self::Overloads => Some(
                "it holds a type of several call signatures, which has no form in the runtime's \
                 typed AST (row `overloads`, the operator's O-48: its contract form is \
                 EXT-001's); use a function type of one signature",
            ),
            Self::ImplicitlyCalled => Some(
                "a generic function under a string key, or named `toString`, `valueOf`, \
                 `toLocaleString` or `toJSON`, may be called by JavaScript itself, which passes no \
                 type arguments (row `generic-value-conversions`, the operator's O-141, owner \
                 INT-047); use a `Map` of the functions, or a function type of no type parameter",
            ),
        }
    }
}

/// Why the lowering of a type stopped.
#[derive(Clone, Copy, Debug)]
pub(super) enum NotLowered {
    Outside(Outside),
    Limit(TypeLimit),
}

impl From<Outside> for NotLowered {
    fn from(outside: Outside) -> Self {
        NotLowered::Outside(outside)
    }
}

impl From<TypeLimit> for NotLowered {
    fn from(limit: TypeLimit) -> Self {
        NotLowered::Limit(limit)
    }
}

impl From<TypeTooLarge> for NotLowered {
    fn from(exceeded: TypeTooLarge) -> Self {
        NotLowered::Limit(exceeded.into())
    }
}

/// A lowered type, or why there is none.
pub(super) type Lowered = Result<Type, NotLowered>;

/// The state of the lowering of one type, root to leaves.
#[derive(Default)]
pub(super) struct Walk {
    /// The nodes of the type built so far (`MAX_TYPE_NODES`).
    nodes: u64,
    /// The checker types being lowered, outermost first: a type met again
    /// inside itself holds itself.
    active: Vec<Active>,
    /// The aliases of the global scope whose bodies are being lowered,
    /// outermost first (`named`).
    pub(super) aliases: Vec<SymbolId>,
    /// The outermost of `aliases` that a back-edge written since the
    /// current type was entered names (its index), if one was written: a
    /// type that holds a back-edge to an alias around it is lowered for
    /// that place only, and is not kept.
    pub(super) outermost_back_edge: Option<usize>,
    /// The outermost of `active` that a reference written since the current
    /// type was entered names (its index), if one was written: a type of no
    /// name met inside itself is the alias synthesized for it
    /// ([`Lowerer::self_reference`]), and what is lowered between the two is
    /// that place's, as with `outermost_back_edge`.
    outermost_self_edge: Option<usize>,
    /// How many times each alias's body is being lowered around this
    /// place: `aliases` as a set.
    alias_counts: FxHashMap<SymbolId, u32>,
    /// The aliases written out with their bodies so far (`Type::Alias`),
    /// in the order written: what a kept type writes out is what was
    /// written since it was entered.
    pub(super) labels: Vec<Label>,
    /// The aliases no declaration of the contract holds (the internal
    /// file's, `TypeDeclaration::Unrendered`) whose bodies are being
    /// lowered around this place: one met again inside itself has no
    /// reference to end at (`FlatArray`, whose conditional body applies
    /// it again at growing arguments).
    pub(super) unrendered: Vec<SymbolId>,
}

/// An alias that a type writes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Label {
    /// One the global scope declares.
    Declared(SymbolId),
    /// The one synthesized of this index.
    Synthesized(usize),
}

/// A type being lowered.
struct Active {
    ty: TypeId,
    /// How many aliases were around it where it was entered.
    aliases: usize,
    /// The alias synthesized for it, by its index, once it has one: known
    /// where it is entered, since the memo of a generic signature inside it
    /// leaves out the aliases that memo cannot name
    /// ([`Lowerer::put_synthesized_aside`]).
    synthesized: Option<usize>,
    /// How many generic signatures were around it where it was entered
    /// (`signatures_around`).
    signatures: usize,
}

impl Walk {
    fn new() -> Self {
        Self::default()
    }

    /// The nodes of the type built so far.
    pub(super) fn nodes(&self) -> u64 {
        self.nodes
    }

    /// Whether the checker's type `t` is being lowered around this place.
    pub(super) fn is_active(&self, t: TypeId) -> bool {
        self.active.iter().any(|active| active.ty == t)
    }

    /// The alias synthesized for `t`, which is being lowered around this
    /// place: the innermost lowering's.
    pub(super) fn synthesized_mut(&mut self, t: TypeId) -> Option<&mut Option<usize>> {
        self.active
            .iter_mut()
            .rev()
            .find(|active| active.ty == t)
            .map(|active| &mut active.synthesized)
    }

    /// The index among the types being lowered of the one whose synthesized
    /// alias is `synthesized`: the innermost.
    pub(super) fn place_of_synthesized(&self, synthesized: usize) -> Option<usize> {
        self.active
            .iter()
            .rposition(|active| active.synthesized == Some(synthesized))
    }

    /// The synthesized aliases of the types being lowered.
    pub(super) fn synthesized_around(&self) -> impl Iterator<Item = usize> {
        self.active.iter().filter_map(|active| active.synthesized)
    }

    /// Notes that a reference written here names the alias of the type being
    /// lowered at `place`.
    fn note_self_edge(&mut self, place: usize) {
        self.outermost_self_edge = Some(
            self.outermost_self_edge
                .map_or(place, |outermost| outermost.min(place)),
        );
    }

    /// Enters the body of the alias `alias`.
    pub(super) fn enter_alias(&mut self, alias: SymbolId) {
        self.aliases.push(alias);
        let count = self.alias_counts.entry(alias).or_insert(0);
        *count = count.saturating_add(1);
    }

    /// Leaves the body of the alias entered last. (A count left too high
    /// would only make a kept type be lowered again where it could be
    /// reused.)
    pub(super) fn leave_alias(&mut self) {
        if let Some(alias) = self.aliases.pop()
            && let Some(count) = self.alias_counts.get_mut(&alias)
        {
            *count = count.saturating_sub(1);
        }
    }

    /// Whether the body of the alias `alias` is being lowered around this
    /// place.
    pub(super) fn is_inside_alias(&self, alias: SymbolId) -> bool {
        self.alias_counts
            .get(&alias)
            .is_some_and(|count| *count > 0)
    }

    /// Notes a back-edge to the alias at `index` of `aliases`.
    pub(super) fn note_back_edge(&mut self, index: usize) {
        self.outermost_back_edge = Some(
            self.outermost_back_edge
                .map_or(index, |outermost| outermost.min(index)),
        );
    }
}

impl Lowerer<'_, '_> {
    /// `t` lowered, or the STC0025 error of its type at `node`, or the type
    /// limit it meets there.
    pub(super) fn lower_type_at(&mut self, t: TypeId, node: Node) -> Step<Type> {
        self.lower_annotated_type_at(t, node, None)
    }

    /// The type `t` of the value `node`, as [`lower_type_at`](Self::lower_type_at)
    /// lowers it. One that names a type parameter out of scope there is the
    /// error's: the checker gives a call that fits no signature the type of its
    /// candidate, where a default is written by another of the callee's type
    /// parameters (`f<number>("a")` of an `f<T, U = T>`, I-2126) and an
    /// argument's own type parameter stays (`pipe(id)`, I-2095).
    pub(super) fn lower_value_type_at(&mut self, t: TypeId, node: Node) -> Step<Type> {
        let lowered = self.lower_annotated_type_at(t, node, None)?;
        Ok(self.in_scope_or_error(t, lowered))
    }

    /// The type `t` of the variable or the pattern `declaration`, inferred
    /// from its initializer `initializer`, where it is located, as
    /// [`lower_value_type_at`](Self::lower_value_type_at) lowers an expression's.
    pub(super) fn lower_inferred_type_at(
        &mut self,
        t: TypeId,
        declaration: Node,
        initializer: Node,
    ) -> Step<Type> {
        let lowered = self.lower_annotated_type_at(t, declaration, Some(initializer))?;
        Ok(self.in_scope_or_error(t, lowered))
    }

    /// `lowered`, the type `t` of a value where the lowering is, or the
    /// error's where it names a type parameter out of scope there beside an
    /// error.
    pub(super) fn in_scope_or_error(&mut self, t: TypeId, lowered: Type) -> Type {
        if self.covering().has_errors()
            && self.checker.could_contain_type_variables(t)
            && !self.names_type_parameters_in_scope(&lowered)
        {
            return Type::Error;
        }
        lowered
    }

    /// [`lower_type_at`](Self::lower_type_at) of the type of the
    /// declaration `node`, located (its refusal or its type limit) at
    /// `annotation` when it has one, where the type is written, at `node`
    /// otherwise.
    pub(super) fn lower_annotated_type_at(
        &mut self,
        t: TypeId,
        node: Node,
        annotation: Option<Node>,
    ) -> Step<Type> {
        // A type the subset lacks is located where it is written.
        let at = annotation.unwrap_or(node);
        // A type that holds the checker's error type where what decides it
        // holds a part of its own (`covering`'s `Mixed`: a class
        // expression's value, a type of no form):
        // the fixed program reads the error type there as `any`, refused for
        // itself, where this one would lower the contract's `Error`
        // (I-543). Covered as such a refusal is (`covers_type_refusal`).
        self.refuse_hidden_error_type(t, at)?;
        match self.lower_type(t) {
            // (One written of a refused alias that decides it, beside a part
            // of its own the fixed program keeps, is refused there, I-536.)
            Ok(Some(_))
                if annotation.is_some_and(|written| self.is_decided_by_refused_alias(written)) =>
            {
                Err(self.refuse_written_type(at, at, t))
            }
            // (So is a value of such a type, I-549.)
            Ok(Some(_)) if self.is_value_decided(at, t) => Err(self.refuse_decided_value(at, t)),
            Ok(Some(lowered)) => Ok(lowered),
            Ok(None) => {
                let stop = self.refuse_type(at, t);
                if matches!(stop, Stop::Covered)
                    && self.checker.ty(t).flags.intersects(TypeFlags::ANY)
                    && annotation.is_some_and(|written| self.takes_in_rooted_elsewhere(written))
                {
                    return Err(self.stop_elsewhere());
                }
                Err(stop)
            }
            Err(exceeded) => {
                let span = self.span(at)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// The refusal at `at` of the checker's type `t`, which holds its error
    /// type where what decides `at` holds a part of its own
    /// (`is_mixed_error_type`): the fixed program refuses `at` for that
    /// part, where this one would lower the contract's `Error` (I-543);
    /// covered as such a refusal is (`covers_type_refusal`).
    pub(super) fn refuse_hidden_error_type(&mut self, t: TypeId, at: Node) -> Step<()> {
        if self.hides_own_part(t, at)? {
            return Err(self.refuse_type_for_itself(at, t));
        }
        Ok(())
    }

    /// Whether [`Self::refuse_hidden_error_type`] refuses `t` at `at`: what a
    /// function's signature is foreseen by, before its declaration is lowered.
    pub(super) fn hides_own_part(&mut self, t: TypeId, at: Node) -> Result<bool, CompilerFailure> {
        Ok(self.covering().has_errors()
            && self.is_mixed_error_type(t, at)?
            && !self.is_refused_through_declaration(t)
            && !self.covers_type_refusal(at, t)?)
    }

    /// Whether the lowering of `t` stops at a refused declaration of the
    /// script it names, as the fixed program's does: that refusal's question
    /// ([`Self::refuse_type`]), whatever else `t` holds.
    fn is_refused_through_declaration(&mut self, t: TypeId) -> bool {
        matches!(self.lower_type(t), Ok(None))
            && matches!(self.outside(t), Outside::ScriptDeclaration)
    }

    /// `t`, a part of the body of the alias that labels `around`, lowered
    /// as the lowering of `around` writes its parts: inside the alias's
    /// body, where the alias met again is its back-edge (`AliasRef`),
    /// whatever was lowered before. A dispatch's view of a value of
    /// `type T = string | T[]` is the `T[]` of `T`'s own body (INT-030).
    /// `t` is lowered on its own where `around` is no alias's.
    pub(super) fn lower_type_inside_alias_at(
        &mut self,
        t: TypeId,
        around: TypeId,
        node: Node,
    ) -> Step<Type> {
        let Some(alias) = self.alias_of(around) else {
            return self.lower_type_at(t, node);
        };
        self.checker.begin_query();
        // As `lower_type_within` enters `around` (with no alias around
        // it) and `lower_aliased_type` its alias's body: `t` is a member
        // of the body, two levels below the root.
        let mut walk = Walk::new();
        walk.active.push(self.entered(around, 0));
        walk.enter_alias(alias.symbol);
        match self.lower_type_within(t, 3, &mut walk) {
            Ok(lowered) => Ok(lowered),
            Err(NotLowered::Outside(_)) => Err(self.refuse_type(node, t)),
            Err(NotLowered::Limit(exceeded)) => {
                let span = self.span(node)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// [`lower_type`](Self::lower_type) of a part of a type inside the
    /// bodies of the aliases of the types `around`, outermost first: an
    /// alias of them named again is its reference, as where the whole was
    /// lowered.
    pub(super) fn lower_type_inside_aliases(
        &mut self,
        t: TypeId,
        around: &[TypeId],
    ) -> Result<Option<Type>, TypeLimit> {
        let mut walk = Walk::new();
        for outer in around {
            if let Some(alias) = self.alias_of(*outer) {
                walk.active.push(self.entered(*outer, walk.aliases.len()));
                walk.enter_alias(alias.symbol);
            }
        }
        self.lower_root_type(t, walk)
    }

    /// `t` lowered, once per type: a later use copies it. `None` for a
    /// type outside the subset
    /// ([`outside`](Self::outside) says which way).
    pub(super) fn lower_type(&mut self, t: TypeId) -> Result<Option<Type>, TypeLimit> {
        self.lower_root_type(t, Walk::new())
    }

    /// `t` lowered as the root of `walk`.
    fn lower_root_type(&mut self, t: TypeId, mut walk: Walk) -> Result<Option<Type>, TypeLimit> {
        // What the lowering asks of the checker for a type (its members,
        // its type arguments) is a question of its own.
        self.checker.begin_query();
        match self.lower_type_within(t, 1, &mut walk) {
            Ok(lowered) => Ok(Some(lowered)),
            Err(NotLowered::Outside(_)) => Ok(None),
            Err(NotLowered::Limit(limit)) => Err(limit),
        }
    }

    /// What `build` makes of a walk of its own, as
    /// [`lower_type`](Self::lower_type) makes a type: a part of a type that the checker
    /// holds apart from a type (a signature, an index signature). `None`
    /// where the part is outside the subset.
    pub(super) fn lower_part<T>(
        &mut self,
        build: impl FnOnce(&mut Self, &mut Walk) -> Result<T, NotLowered>,
    ) -> Result<Option<T>, TypeLimit> {
        Ok(self.lower_part_or_why(build)?.ok())
    }

    /// [`lower_part`](Self::lower_part), with why the part is outside the
    /// subset where it is.
    pub(super) fn lower_part_or_why<T>(
        &mut self,
        build: impl FnOnce(&mut Self, &mut Walk) -> Result<T, NotLowered>,
    ) -> Result<Result<T, Outside>, TypeLimit> {
        // As `lower_type` starts its question (the callers ask for the
        // members of an instance just before, which starts one too).
        self.checker.begin_query();
        let mut walk = Walk::new();
        match build(self, &mut walk) {
            Ok(part) => Ok(Ok(part)),
            Err(NotLowered::Outside(outside)) => Ok(Err(outside)),
            Err(NotLowered::Limit(limit)) => Err(limit),
        }
    }

    /// Whether `t` has a lowering, as [`lower_type`](Self::lower_type)
    /// answers it, with no copy made of a kept one (a kept type was built
    /// within the limits, so it fits at a root too): `Ok(false)` where it
    /// is outside the subset ([`Self::kept_outside`] says why).
    ///
    /// # Errors
    ///
    /// The type limit a lowering of `t` met.
    pub(super) fn lowers(&mut self, t: TypeId) -> Result<bool, TypeLimit> {
        let at = self.at_instance(t);
        match self.lowered_types.get(&at) {
            Some(Ok(_)) => Ok(true),
            Some(Err(_)) => Ok(false),
            None => Ok(self.lower_type(t)?.is_some()),
        }
    }

    /// Why `t`, which [`lower_type`](Self::lower_type) gave no lowering
    /// of, is outside the subset, as [`lower_type_within`] said it: a
    /// failure left to an alias of the script is that alias's
    /// (`leave_to_alias`).
    ///
    /// [`lower_type_within`]: Self::lower_type_within
    pub(super) fn outside(&mut self, t: TypeId) -> Outside {
        let outside = self.kept_outside(t);
        let t = self.at_instance(t);
        self.leave_to_alias(t, outside)
    }

    /// Why `t`, which [`lower_type`](Self::lower_type) gave no lowering
    /// of, is outside the subset, as [`lower_type_within`] kept it, with
    /// no failure left to an alias here ([`Self::outside`] leaves it).
    ///
    /// [`lower_type_within`]: Self::lower_type_within
    pub(super) fn kept_outside(&mut self, t: TypeId) -> Outside {
        let t = self.at_instance(t);
        match self.lowered_types.get(&t) {
            Some(Err(outside)) => *outside,
            // A failure left to an alias of the script, not kept
            // (`lower_type_within`); a defence otherwise: a type with no
            // lowering is kept with its reason.
            Some(Ok(_)) | None => self
                .unkept_outside
                .get(&t)
                .copied()
                .unwrap_or(Outside::Unexpressed(Cause::Unnamed)),
        }
    }

    /// The part that leaves the type `t`, refused for itself, with no
    /// lowering ([`Cause`]). Where the lowering stopped at an `any`, or at a
    /// declaration of the script refused elsewhere, a part of `t` that a row
    /// rejects beside it, if there is one: the type stays refused for that
    /// part once the other is fixed (D-1855).
    pub(super) fn cause_of_type(&mut self, t: TypeId) -> Cause {
        let kept = match self.kept_outside(t) {
            Outside::Unexpressed(cause) => cause,
            _ => Cause::Unnamed,
        };
        if matches!(kept, Cause::Any | Cause::Unnamed) {
            self.part_with_a_cause(t).unwrap_or(kept)
        } else {
            kept
        }
    }

    /// The first part of `t` found that a row but `any-ban` rejects, among
    /// the parts [`held_parts`] walks, in its bound.
    pub(super) fn part_with_a_cause(&mut self, t: TypeId) -> Option<Cause> {
        let mut seen = FxHashSet::default();
        let mut walk = HeldWalk {
            pending: vec![t],
            reached: 1,
        };
        while let Some(part) = walk.pending.pop() {
            if !seen.insert(part) {
                continue;
            }
            if let Some(cause) = self.cause_of_part(part) {
                return Some(cause);
            }
            held_parts(self.checker, part, &mut walk)?;
            if self
                .checker
                .ty(part)
                .object_flags
                .intersects(ObjectFlags::ANONYMOUS)
            {
                for (named, _) in super::ruled_out::types_of_signatures(self.checker, part) {
                    walk.reach()?;
                    walk.pending.push(named);
                }
            }
        }
        None
    }

    /// The cause `t` is by itself, whatever its parts are.
    fn cause_of_part(&mut self, t: TypeId) -> Option<Cause> {
        let flags = self.checker.ty(t).flags;
        if flags.intersects(TypeFlags::ES_SYMBOL_LIKE) {
            return Some(Cause::Symbol);
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        if let TypeData::TypeReference(reference) = &self.checker.ty(t).data
            && let TypeData::Tuple(tuple) = &self.checker.ty(reference.object.target).data
        {
            return tuple
                .element_infos
                .iter()
                .any(|info| info.flags.intersects(ElementFlags::REST))
                .then_some(Cause::RestElement);
        }
        let object_flags = self.checker.ty(t).object_flags;
        let of_mapped =
            object_flags.intersects(ObjectFlags::MAPPED) && !self.checker.is_generic_mapped_type(t);
        // (`{ [k in string | symbol]: V }`: an index signature of symbols.)
        if (of_mapped || object_flags.intersects(ObjectFlags::ANONYMOUS))
            && self.checker.get_index_infos_of_type(t).iter().any(|info| {
                let key = self.checker.index_info(*info).key_type;
                self.checker
                    .ty(key)
                    .flags
                    .intersects(TypeFlags::ES_SYMBOL_LIKE)
            })
        {
            return Some(Cause::Symbol);
        }
        if !object_flags.intersects(ObjectFlags::ANONYMOUS) {
            return None;
        }
        let constructs = self
            .checker
            .get_signatures_of_type(t, SignatureKind::CONSTRUCT);
        if !constructs.is_empty() {
            return Some(Cause::ClassValue);
        }
        let calls = self.checker.get_signatures_of_type(t, SignatureKind::CALL);
        if calls.is_empty() {
            return None;
        }
        let has_members = !self.checker.get_properties_of_type(t).is_empty()
            || !self.checker.get_index_infos_of_type(t).is_empty();
        match (calls.len(), has_members) {
            (_, true) => Some(Cause::FunctionWithMembers),
            (1, false) => None,
            (_, false) => (!self.is_package_function_type(t)).then_some(Cause::Overloads),
        }
    }

    /// `t` lowered as a part at `depth` (the root at 1) of the type `walk`
    /// builds. The contract's limits hold, `MAX_TYPE_NODES` nodes and
    /// `MAX_TYPE_DEPTH` levels, for every part built or copied; so the
    /// checker's shared types cannot make the copy grow past them (`typeof
    /// f` of a function of two `typeof g` parameters doubles at each
    /// level).
    pub(super) fn lower_type_within(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        // The recursion's bound: past it the descent has only `MAX_TYPE_NODES`
        // to stop it; the memo's own check meets a copy placed too deep.
        // (A question asked inside a type's lowering, `structures`'
        // `is_mapped_intersection`, is as deep as its place.)
        if depth.saturating_add(self.levels_around) > MAX_TYPE_DEPTH {
            return Err(TypeTooLarge::Depth.into());
        }
        // Inside a higher-order call lowered at its instance, the checker's
        // instance of the type (`higher_order`).
        let t = self.at_instance(t);
        // (How a key reads the value of `Object.assign` is the checker's.)
        let t = self.checker.type_without_mark(t);
        // Before the memo: inside an alias's body, a type the alias names
        // again is the back-edge, whatever was lowered before.
        if let Some(back_edge) = self.alias_back_edge(t, depth, walk)? {
            return Ok(back_edge);
        }
        // Inside a type it holds, a type of no name written before is its
        // alias.
        if !walk.is_active(t)
            && let Some((reference, place)) = self.known_synthesized(t, walk)
        {
            let remaining = MAX_TYPE_NODES.saturating_sub(walk.nodes);
            let extent = measure(&reference, remaining, MAX_TYPE_DEPTH)?;
            self.charge_nodes(walk, extent.nodes)?;
            if let Some(place) = place {
                walk.note_self_edge(place);
            }
            return Ok(reference);
        }
        let remaining = MAX_TYPE_NODES.saturating_sub(walk.nodes);
        let remaining_depth = MAX_TYPE_DEPTH.saturating_sub(depth.saturating_sub(1));
        // A kept type that writes out an alias whose body is being
        // lowered around this place is not this place's: here the alias
        // is a back-edge. The type is lowered again, so that its form
        // does not depend on what was lowered first.
        let kept_elsewhere = self.kept_writes_out_an_alias_around(t, walk);
        let memo = match self.lowered_types.get(&t) {
            Some(Err(outside)) => {
                let outside = *outside;
                return Err(self.leave_to_alias(t, outside).into());
            }
            Some(Ok(_)) if kept_elsewhere => None,
            // Measured before it is copied.
            Some(Ok(memo)) => Some(measure(memo, remaining, remaining_depth)?),
            None => None,
        };
        if let Some(extent) = memo {
            if depth.saturating_sub(1).saturating_add(extent.depth) > MAX_TYPE_DEPTH {
                return Err(TypeTooLarge::Depth.into());
            }
            self.charge_nodes(walk, extent.nodes)?;
            if let Some(labels) = self.lowered_labels.get(&t) {
                walk.labels.extend(labels.iter().copied());
            }
            return match self.lowered_types.get(&t).cloned() {
                Some(Ok(copy)) => Ok(copy),
                // A defence: the memo held the type a moment ago.
                Some(Err(outside)) => Err(outside.into()),
                None => Err(Outside::Unexpressed(Cause::Unnamed).into()),
            };
        }
        // A type met inside itself. Only an alias of the global scope
        // names its own body (`named`, a back-edge): where the body of
        // one was entered since the type was (`List | null`, whose `List`
        // holds a `List | null`), the walk goes on to that alias's
        // back-edge, a level deeper each time. Met again with no alias
        // between, the type holds itself with no name to end at (a
        // function that returns itself): it ends at the alias synthesized
        // for it, or for the object it is met again through
        // ([`goes_on_past`](Self::goes_on_past)).
        let aliases_around = walk.aliases.len();
        let entered = walk
            .active
            .iter()
            .rposition(|active| active.ty == t)
            .filter(|index| !self.goes_on_past(t, *index, walk))
            .filter(|index| {
                walk.active
                    .get(*index)
                    .is_some_and(|active| active.aliases >= aliases_around)
            });
        self.charge_nodes(walk, 1)?;
        if let Some(entered) = entered {
            // (Inside a generic signature, a type parameter that the type
            // names is bound otherwise than where it was entered.)
            if self.is_inside_signature_since(entered, walk) {
                return Err(Outside::Unexpressed(Cause::HeldThroughGenericSignature).into());
            }
            walk.note_self_edge(entered);
            return self.self_reference(t, walk);
        }
        let place = walk.active.len();
        let back_edge_around = walk.outermost_back_edge.take();
        let self_edge_around = walk.outermost_self_edge.take();
        let labels_before = walk.labels.len();
        self.drop_stopped_synthesized(t, walk);
        walk.active.push(self.entered(t, aliases_around));
        let left_before = self.left_to_aliases.len();
        let mut lowered = self.lower_type_kind(t, depth, walk);
        let left = walk.active.pop();
        if lowered.is_err()
            && let Some(index) = left.and_then(|active| active.synthesized)
        {
            self.forget_stopped_synthesized(t, index);
        }
        let own_self_edge = walk.outermost_self_edge;
        // (A reference to this type ends here.)
        walk.outermost_self_edge = [self_edge_around, own_self_edge.filter(|edge| *edge < place)]
            .into_iter()
            .flatten()
            .min();
        let own_back_edge = walk.outermost_back_edge;
        let names_alias_around = own_back_edge.is_some_and(|index| index < aliases_around);
        if let Some(edge) = own_self_edge
            && let Ok(body) = lowered
        {
            // The type around that this one holds, whose alias it names.
            let around = (edge < place)
                .then(|| walk.active.get(edge))
                .flatten()
                .and_then(|active| Some((active.ty, active.synthesized?)));
            lowered = match around {
                Some((outer, around)) if !names_alias_around && self.is_named_inside(t, outer) => {
                    // (What its body writes out is that alias's.)
                    walk.labels.truncate(labels_before);
                    self.name_synthesized(t, body, around, walk)
                }
                _ => {
                    self.note_open(
                        t,
                        match around {
                            _ if names_alias_around => Open::Elsewhere,
                            Some((_, around)) => Open::On(around),
                            None => Open::Closed,
                        },
                    );
                    self.complete_synthesized(t, body)
                }
            };
        }
        if own_self_edge.is_none_or(|edge| edge >= place)
            && let Some(index) = self.synthesized_by_type.get(&t)
        {
            walk.labels.push(Label::Synthesized(*index));
        }
        walk.outermost_back_edge = match (back_edge_around, own_back_edge) {
            (Some(around), Some(own)) => Some(around.min(own)),
            (around, own) => around.or(own),
        };
        match &lowered {
            // A type that names an alias around it by a back-edge is this
            // place's: elsewhere the alias is written out. It is built
            // again wherever it is met, and not kept.
            Ok(_) if names_alias_around || own_self_edge.is_some_and(|edge| edge < place) => {}
            Ok(lowered) => {
                // The memo keeps a copy, and the aliases it writes out
                // (no more of them than the copy has nodes).
                let labels: FxHashSet<Label> = walk
                    .labels
                    .get(labels_before..)
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .collect();
                self.charge_bytes(bytes_of(lowered));
                self.lowered_types.insert(t, Ok(lowered.clone()));
                if !labels.is_empty() {
                    self.lowered_labels.insert(t, labels.into_iter().collect());
                }
            }
            // A failure left to an alias of the script is this build's
            // reading (`leave_to_alias`), not the type's.
            Err(NotLowered::Outside(outside)) if self.left_to_aliases.len() > left_before => {
                self.unkept_outside.insert(t, *outside);
            }
            Err(NotLowered::Outside(outside)) => {
                self.lowered_types.insert(t, Err(*outside));
            }
            Err(NotLowered::Limit(_)) => {}
        }
        // The type's own failure is kept; whose it is, is this build's.
        match lowered {
            Err(NotLowered::Outside(outside)) => Err(self.leave_to_alias(t, outside).into()),
            lowered => lowered,
        }
    }

    /// Whether `t`, met inside itself, entered at `index` of the types being
    /// lowered, goes on to a type met again inside it that is named better:
    /// a union to its members (a union and its member by itself are written
    /// alike then, `{ next: typeof v } | null` and what a test for `null`
    /// leaves), and a function type to an object entered since that it is
    /// a member of (each method of a wide object that returns the object
    /// writes the one alias, where the object would be written out again for
    /// each). What was entered between is met again in the same order, so
    /// the walk ends there.
    fn goes_on_past(&mut self, t: TypeId, index: usize, walk: &Walk) -> bool {
        if self.checker.ty(t).flags.intersects(TypeFlags::UNION) {
            return true;
        }
        self.is_function_alone(t)
            && walk
                .active
                .iter()
                .skip(index)
                .any(|active| self.is_object_of_members(active.ty))
    }

    /// Whether `t`, inside `outer`, which it holds, is written by the name of
    /// its alias: an object type of no name (a union, an array or a tuple is
    /// written out, and so is a function type but where `outer` is one: a
    /// function's object is named in its place, as in
    /// [`goes_on_past`](Self::goes_on_past)).
    fn is_named_inside(&mut self, t: TypeId, outer: TypeId) -> bool {
        let ty = self.checker.ty(t);
        if ty.flags.intersects(TypeFlags::INTERSECTION) {
            return true;
        }
        if !ty
            .object_flags
            .intersects(ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED)
        {
            return false;
        }
        !self.is_function_alone(t) || self.is_function_alone(outer)
    }

    /// Whether `t` is an anonymous object type of properties.
    fn is_object_of_members(&mut self, t: TypeId) -> bool {
        self.is_anonymous(t) && !self.checker.get_properties_of_type(t).is_empty()
    }

    /// Whether `t` is an anonymous object type of a call signature alone.
    fn is_function_alone(&mut self, t: TypeId) -> bool {
        self.is_anonymous(t)
            && self.checker.get_properties_of_type(t).is_empty()
            && !self
                .checker
                .get_signatures_of_type(t, SignatureKind::CALL)
                .is_empty()
    }

    fn is_anonymous(&self, t: TypeId) -> bool {
        self.checker
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::ANONYMOUS)
    }

    /// The entry of `t`, lowered with `aliases` aliases around it.
    fn entered(&self, t: TypeId, aliases: usize) -> Active {
        Active {
            ty: t,
            aliases,
            synthesized: self.synthesized_by_type.get(&t).copied(),
            signatures: self.signatures_around,
        }
    }

    /// Whether a generic signature was entered since the type at `place` of
    /// those being lowered.
    fn is_inside_signature_since(&self, place: usize, walk: &Walk) -> bool {
        walk.active
            .get(place)
            .is_some_and(|active| active.signatures < self.signatures_around)
    }

    /// Whether the kept lowering of `t` writes out an alias whose body is
    /// being lowered around this place. Each alias the kept type writes
    /// out is looked up among the aliases around: no more lookups than
    /// the kept type has nodes.
    fn kept_writes_out_an_alias_around(&mut self, t: TypeId, walk: &Walk) -> bool {
        let around: FxHashSet<usize> = if walk.synthesized_around().next().is_some() {
            self.groups_around(walk)
        } else {
            FxHashSet::default()
        };
        if walk.aliases.is_empty() && around.is_empty() {
            return false;
        }
        let Some(labels) = self.lowered_labels.get(&t).cloned() else {
            return false;
        };
        labels.into_iter().any(|label| match label {
            Label::Declared(alias) => walk.is_inside_alias(alias),
            Label::Synthesized(index) => self
                .group_of(index, walk)
                .is_some_and(|group| around.contains(&group)),
        })
    }

    /// Each of `types` lowered, as parts at `depth`.
    pub(super) fn lower_types_within(
        &mut self,
        types: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Result<Vec<Type>, NotLowered> {
        let mut lowered = Vec::with_capacity(types.len());
        for t in types {
            lowered.push(self.lower_type_within(*t, depth, walk)?);
        }
        Ok(lowered)
    }

    /// One more `count` nodes of the type `walk` builds, against its limit.
    pub(super) fn charge_nodes(&mut self, walk: &mut Walk, count: u64) -> Result<(), TypeLimit> {
        walk.nodes = walk.nodes.saturating_add(count);
        if walk.nodes > MAX_TYPE_NODES {
            return Err(TypeTooLarge::Nodes.into());
        }
        // (What is kept of the type is charged where it is: `kept_memory`.)
        self.checker.spend(
            usize::try_from(count)
                .unwrap_or(usize::MAX)
                .saturating_mul(STEPS_PER_PART),
        );
        // (The program's own failure is reported in this one's place.)
        if self.checker.out_of_work() {
            return Err(TypeTooLarge::Work.into());
        }
        Ok(())
    }

    /// The type `t` by its kind: an alias of the global scope that names
    /// it first (`named`), then what the type is.
    fn lower_type_kind(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        // The checker's error type (an unresolved name, the type of what
        // it typed through its error recovery), in a program with an
        // error: the contract's `Error`, "diagnostic already reported"
        // (INT-026). Asked before the alias: an unresolved alias is one.
        if self.covering().has_errors() && self.checker.is_error_type(t) {
            return Ok(Type::Error);
        }
        // In a program with no error, the error type is the one a question
        // of the lowering's met past the checker's instantiation limit
        // (I-108): that error was reported after the program's were
        // collected, so the construct reports it (D-907). (In a program
        // with errors it is read as above: the error type there may be an
        // error's, and the program fails on its errors either way.)
        if self.checker.is_error_type(t) && self.checker.instantiation_limit_after_check().is_some()
        {
            return Err(Outside::InstantiationLimit.into());
        }
        // An instance of a generic declaration whose type parameter is a
        // variadic element beside fixed ones, at an argument that makes a
        // rest element of it: row `tuple-rest`'s (`variadic_uses`).
        if self.instantiates_rest_element(t) {
            return Err(Outside::RestElementInstance.into());
        }
        let alias = self.alias_of(t);
        match alias {
            Some(alias) => self.lower_aliased_type(t, &alias, depth, walk),
            None => self.lower_unaliased_type(t, depth, walk),
        }
    }

    /// The type `t` without the alias that names it.
    pub(super) fn lower_unaliased_type(
        &mut self,
        t: TypeId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let flags = self.checker.ty(t).flags;
        // TypeScript's evolving markers, the declared type of `let x;`
        // (`autoType`) and of an array declared empty (`autoArrayType`),
        // and the type of the reads it types at the marker (`xs.push(…)`'s
        // receiver, `xs.length`, `xs[i] = v`'s target): the slot's types,
        // `unknown` and `unknown[]`, upstream's own evolving storage, from
        // which every other read is viewed at the type the flow analysis
        // evolved (`Narrowed`, D-665).
        if t == self.checker.auto_type {
            return Ok(Type::Unknown);
        }
        if t == self.checker.auto_array_type {
            let element =
                self.lower_type_within(self.checker.auto_type, depth.saturating_add(1), walk)?;
            return Ok(Type::Array(Box::new(element)));
        }
        // `any` is no type of the language's (row `any-ban`), and a symbol
        // is behind a flag (row `symbols`).
        if flags.intersects(TypeFlags::ANY) {
            return Err(Outside::Unexpressed(Cause::Any).into());
        }
        if flags.intersects(TypeFlags::ES_SYMBOL_LIKE) {
            return Err(Outside::Unexpressed(Cause::Symbol).into());
        }
        if flags.intersects(TypeFlags::ENUM_LIKE) {
            return self.lower_enum_type(t);
        }
        let primitive = if flags.intersects(TypeFlags::UNKNOWN) {
            Some(Type::Unknown)
        } else if flags.intersects(TypeFlags::BOOLEAN) {
            Some(Type::Boolean)
        } else if flags.intersects(TypeFlags::NUMBER) {
            Some(Type::Number)
        } else if flags.intersects(TypeFlags::STRING) {
            Some(Type::String)
        } else if flags.intersects(TypeFlags::BIG_INT) {
            Some(Type::BigInt)
        } else if flags.intersects(TypeFlags::VOID) {
            Some(Type::Void)
        } else if flags.intersects(TypeFlags::UNDEFINED) {
            Some(Type::Undefined)
        } else if flags.intersects(TypeFlags::NULL) {
            Some(Type::Null)
        } else if flags.intersects(TypeFlags::NEVER) {
            Some(Type::Never)
        } else if flags.intersects(TypeFlags::NON_PRIMITIVE) {
            Some(Type::NonPrimitive)
        } else {
            None
        };
        if let Some(primitive) = primitive {
            return Ok(primitive);
        }
        if flags.intersects(TypeFlags::LITERAL) {
            return self
                .lower_literal_type(t)
                .ok_or(NotLowered::Outside(Outside::Unexpressed(Cause::Unnamed)));
        }
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            // The `this` type of a class of the script is the class: no
            // class of the script has a subclass (`classes`, INT-024). That
            // of an interface is the interface: the checker gives a read of
            // a member the type at its receiver, and an interface that
            // extends it holds the member at its own.
            let of = self.class_of_this_type(t);
            if of.is_none()
                && self.modules.root_module().is_some()
                && self.interface_of_this_type(t).is_some()
            {
                // (A consumer's interface that extends it holds the member
                // at its own type, which the declaration cannot say.)
                return Err(Outside::Unexpressed(Cause::ThisOfPackage).into());
            }
            if let Some(of) = of.or_else(|| self.interface_of_this_type(t)) {
                return self.lower_type_within(of, depth.saturating_add(1), walk);
            }
            return self
                .lower_type_parameter(t)
                .ok_or(NotLowered::Outside(Outside::Unexpressed(Cause::Unnamed)));
        }
        if flags.intersects(TypeFlags::INDEX) {
            return self.lower_key_of(t, depth, walk);
        }
        if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            return self.lower_indexed_access(t, depth, walk);
        }
        if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            return self.lower_template_literal_type(t, depth, walk);
        }
        if flags.intersects(TypeFlags::STRING_MAPPING) {
            return self.lower_string_mapping(t, depth, walk);
        }
        // A union or an intersection is the type the checker reduces it
        // to: an intersection of object types whose members cannot hold
        // together (`{ a: 1 } & { a: 2 }`) is `never`, and no member of a
        // union.
        if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
            let reduced = self.checker.get_reduced_type(t);
            if reduced != t {
                return self.lower_unaliased_type(reduced, depth, walk);
            }
        }
        if flags.intersects(TypeFlags::UNION) {
            return self.lower_union_type(t, depth, walk);
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            return self.lower_intersection_type(t, depth, walk);
        }
        if flags.intersects(TypeFlags::OBJECT) {
            return self.lower_object_type(t, depth, walk);
        }
        // A substitution type: `NoInfer<T>`, a mark on a place that
        // inference skips, and a conditional type's check type where its
        // true branch names it (`T extends string ? T : never`, the
        // checker's `getConditionalFlowTypeOfType`, which narrows it for
        // checking only). A value there is of its base type, as
        // TypeScript writes it (upstream's `NoInfer` gives its operand).
        if let TypeData::Substitution(substitution) = &self.checker.ty(t).data {
            let base = substitution.base_type;
            return self.lower_type_within(base, depth.saturating_add(1), walk);
        }
        // A conditional type that stays generic (CD-004).
        if flags.intersects(TypeFlags::CONDITIONAL) {
            return self.lower_conditional_type(t, depth, walk);
        }
        Err(Outside::Unexpressed(Cause::Unnamed).into())
    }

    /// `keyof T` while its operand names a type parameter (the checker
    /// resolves any other): the contract's `KeyOf`.
    fn lower_key_of(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        let TypeData::Index(index) = &self.checker.ty(t).data else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let target = index.target;
        let operand = self.lower_type_within(target, depth.saturating_add(1), walk)?;
        Ok(Type::KeyOf(Box::new(operand)))
    }

    /// `T[K]` while an operand names a type parameter: the contract's
    /// `IndexedAccess`.
    fn lower_indexed_access(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        let TypeData::IndexedAccess(access) = &self.checker.ty(t).data else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let (object, index) = (access.object_type, access.index_type);
        let below = depth.saturating_add(1);
        let object = self.lower_type_within(object, below, walk)?;
        let index = self.lower_type_within(index, below, walk)?;
        Ok(Type::indexed_access(object, index))
    }

    /// A type parameter of a function of the script, by its name: the
    /// contract's signature form, which the back end's erased slot holds
    /// (the body form, `GenericParam`, is the back end's own: upstream
    /// writes the signature form into every type of a finished tree).
    /// Any other type parameter (a `this` type, one of a declaration the
    /// script does not lower) is outside the subset.
    fn lower_type_parameter(&self, t: TypeId) -> Option<Type> {
        // A conditional type whose check type is a bare type parameter
        // reads it, inside, as a distributed copy of it
        // (`getDistributedTypeParameter`), which the checker's printer
        // and mapper read as the original
        // (`getNonDistributedTypeParameter`): so does the lowering.
        let t = self.checker.get_non_distributed_type_parameter(t);
        // A lifted parameter that the declaration being built renames.
        if let Some(name) = self.renamed_type_parameters.get(&t) {
            return Some(Type::TypeVar(name.clone()));
        }
        // A mapped type's key or a name `infer` declares, inside the type
        // that binds it (`operators`).
        if let Some(name) = self.binder_names.get(&t) {
            return Some(Type::TypeVar(name.clone()));
        }
        let ast = self.ast;
        let symbol = self.checker.ty(t).symbol;
        if symbol.is_nil() {
            return None;
        }
        let declaration = *self.checker.sym(symbol).declarations.first()?;
        #[cfg(test)]
        if self.any_type_parameter && declaration.kind(ast) == SyntaxKind::TypeParameter {
            return Some(Type::TypeVar(crate::sources::literal_text(
                declaration.name(ast).text(ast),
            )));
        }
        let owner = declaration.parent(ast);
        // A defence: no other type parameter reaches a type of the subset.
        // A generic function type and a generic closure name theirs
        // (`renamed_type_parameters`, `generic_values`), and a declaration
        // the script does not lower is refused before its type parameters
        // are met.
        let of_script_function = self.is_top_level_function_type_parameter(t);
        // A type parameter of a type the script declares, or of a method
        // or the call signature of one of its interfaces (`declarations`);
        // or of the declaration being built, refused and rebuilt past the
        // roots it was left to (`build_past_roots`), or of the class whose
        // bodies are walked past its stop, whose parts are walked as the
        // fixed program's.
        let of_script_type = self.library.script().is_some_and(|script| {
            let declares = |declaration: Node| {
                script.declares(declaration)
                    || self
                        .past_class
                        .as_ref()
                        .is_some_and(|past| past.declaration() == declaration)
                    || self.building.is_some_and(|building| {
                        script
                            .of_declaration(declaration)
                            .is_some_and(|script_type| script_type.symbol == building)
                    })
            };
            declares(owner)
                || (matches!(
                    owner.kind(ast),
                    SyntaxKind::MethodSignature
                        | SyntaxKind::CallSignature
                        | SyntaxKind::MethodDeclaration
                ) && declares(owner.parent(ast)))
        });
        (declaration.kind(ast) == SyntaxKind::TypeParameter
            && (of_script_function || of_script_type))
            .then(|| {
                Type::TypeVar(crate::sources::literal_text(
                    declaration.name(ast).text(ast),
                ))
            })
    }

    /// The declared type of the class whose `this` type `t` is, where `t`
    /// is the `this` type of a class of the script that was built, or of
    /// the class whose bodies the walk past its stop is in
    /// (`classes`' `PastClass`).
    pub(super) fn class_of_this_type(&mut self, t: TypeId) -> Option<TypeId> {
        let data = self.checker.ty(t);
        let TypeData::TypeParameter(parameter) = &data.data else {
            return None;
        };
        if !parameter.is_this_type {
            return None;
        }
        let symbol = data.symbol;
        let script_type = self.library.script()?.of_symbol(symbol)?;
        // (In the bodies of a class refused for a covered or rooted member
        // alone, walked past its stop, the class too, whose type then
        // fails as its declaration: `classes`' `PastClass`, INT-110.)
        let walked = self
            .past_class
            .as_ref()
            .is_some_and(|past| past.declaration() == script_type.declaration);
        if script_type.kind() != super::declarations::DeclarationKind::Class
            || (script_type.is_refused() && !walked)
        {
            return None;
        }
        Some(self.checker.get_declared_type_of_symbol(symbol))
    }

    /// The declared type of the interface whose `this` type `t` is, where the
    /// script declares it (`interface A { add(n: number): this }`).
    pub(super) fn interface_of_this_type(&mut self, t: TypeId) -> Option<TypeId> {
        let data = self.checker.ty(t);
        let TypeData::TypeParameter(parameter) = &data.data else {
            return None;
        };
        if !parameter.is_this_type {
            return None;
        }
        let symbol = data.symbol;
        let script_type = self.library.script()?.of_symbol(symbol)?;
        (script_type.kind() == super::declarations::DeclarationKind::Interface)
            .then(|| self.checker.get_declared_type_of_symbol(symbol))
    }

    /// Whether `t` is a type parameter that a function of the script's top
    /// level declares, which its body and signature write by its own name:
    /// the declaration's own, not a copy the checker makes of it (an
    /// instantiation's, higher-order inference's `pipe(id)`), which keeps
    /// its symbol.
    pub(super) fn is_top_level_function_type_parameter(&self, t: TypeId) -> bool {
        let ast = self.ast;
        let data = self.checker.ty(t);
        // (A copy is the checker's `cloneTypeParameter`, of a target.)
        let copied = match &data.data {
            TypeData::TypeParameter(parameter) => parameter.target.is_some(),
            _ => true,
        };
        if data.symbol.is_nil() || copied {
            return false;
        }
        let symbol = data.symbol;
        let Some(declaration) = self.checker.sym(symbol).declarations.first().copied() else {
            return false;
        };
        let owner = declaration.parent(ast);
        declaration.kind(ast) == SyntaxKind::TypeParameter
            && owner.kind(ast) == SyntaxKind::FunctionDeclaration
            && self.modules.is_root(owner.parent(ast))
    }

    /// A number, string, boolean or bigint literal type.
    fn lower_literal_type(&self, t: TypeId) -> Option<Type> {
        let TypeData::Literal(literal) = &self.checker.ty(t).data else {
            return None;
        };
        match literal.value.as_ref()? {
            LiteralValue::Number(number) => {
                // A defence: the contract's literal types compare by bits, and
                // the pin already types `-0` as `0`
                // (`a_negative_zero_literal_type_is_zeros`).
                let canonical = if number.0 == 0.0 { 0.0 } else { number.0 };
                Some(Type::NumberLiteral(LiteralF64(canonical)))
            }
            LiteralValue::String(value) => {
                Some(Type::StringLiteral(crate::sources::literal_text(value)))
            }
            LiteralValue::Bool(value) => Some(Type::BooleanLiteral(*value)),
            LiteralValue::PseudoBigInt(value) => {
                let digits = if value.negative {
                    format!("-{}", value.base10_value)
                } else {
                    value.base10_value.clone()
                };
                Some(submilli_front_end::types::bigint_literal_type(&digits))
            }
        }
    }
}
