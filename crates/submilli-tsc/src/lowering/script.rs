//! The lowering of a script (D-154): the walk's state ([`Lowerer`]), the
//! script's top level (its imports, functions and globals), and what every
//! node of the walk shares: spans, names, the bindings a reference can
//! name, the bound on the typed tree's height, and how a construct outside
//! the subset stops the walk (an STC0025 error, D-157), and what an error
//! reported before the lowering covers (`covering`, INT-026).

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::diagnostic::{Diagnostic, Help, Stc};
use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::mangle;
use submilli_front_end::narrowing::ScopeId;
use submilli_front_end::typed_ast::{
    GlobalKind, TypedExpr, TypedExprKind, TypedFunction, TypedGlobal, TypedParam, TypedStmt,
    TypedStmtKind,
};
use submilli_front_end::{
    ExprId, GenericParameters, Ident, MangledName, PredicateSubject, Shape, Span, StmtId, Type,
    TypePredicate, TypedAst,
};

use super::alias_roots::{Application, Rooting};
use super::covering::Covering;
use super::declarations::ScriptTypes;
use super::declared::Library;
use super::kept_memory::{
    bytes_of, bytes_of_declared, bytes_of_names, bytes_of_statement_names,
    bytes_of_statement_types, bytes_of_texts, bytes_of_types,
};
use super::module_set::ModuleSet;
use super::parameters::{HeaderParameters, PastStop};
use super::structures::SignaturePredicate;
use super::validate::Externals;

use crate::ast::Ast;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{
    Checker, ExpressionFacts, ModifierFlags, Node, NodeFlags, SymbolFlags, SymbolId, SyntaxKind,
    TypeFlags, TypeId, is_declaration,
};
use crate::scanner_util::{get_error_range_for_node, get_token_pos_of_node, is_white_space_like};
use crate::sources::{Files, literal_text};

/// The most levels a typed tree has: the bound of the lowering's own
/// recursion over the syntax tree and of the validator's over the typed
/// one. It is the contract's measure and number (`tree_height`,
/// `MAX_TYPED_HEIGHT`, which the back end's `capture`, `desugar` and
/// `codegen` hold a tree to as they walk it recursively), so a tree the
/// lowering returns is one the contract admits.
pub(super) const MAX_TYPED_HEIGHT: u32 = 1024;

/// Who owns a tuple of a rest element, as a refusal's note names them:
/// the contract form is EXT-001's, and the Cargo feature lifts only the
/// rejection of a written one, the gate's and `feature_rules`' (row
/// `tuple-rest`, O-65; D-867).
pub(super) const TUPLE_REST_NOTE: &str = "row `tuple-rest`, the operator's O-65: its contract form is EXT-001's, and the Cargo feature `tuple-rest` lifts only this compiler's rejection of a written one (a tuple type, or a reference an instantiation makes one)";

/// The levels of the tree above an unevaluated module's top-level
/// statement (`evaluations`): the `if (false)` and its block, and in a build
/// for the package's tests the assignment of the evaluation function, the
/// function and its block.
const UNEVALUATED_LEVELS: u32 = 2;
const EVALUATION_LEVELS: u32 = 3;

/// The most parts of a type [`Lowerer::names_only_rooted_declarations`]
/// takes in.
const MAX_ROOTED_TYPE_PARTS: usize = 256;

/// Why a function's own type is outside the subset though its signature's
/// types are in it.
#[derive(Clone, Copy)]
pub(super) enum OwnType {
    /// It is no function type the subset has (an expando, a parameter that
    /// is not required, a predicate).
    Outside(TypeId),
}

/// Why the walk of a construct stopped.
pub(super) enum Stop {
    /// It is outside the subset; its STC0025 error is recorded. The walk
    /// goes on with the next statement, so every such construct is
    /// reported, and the statement's place in the tree is a placeholder.
    Refused,
    /// An error reported before the lowering covers it (INT-026): it is
    /// refused with no error of its own, and the expression that holds it
    /// is a placeholder (`covering`).
    Covered,
    /// An internal failure or a limit: the whole lowering stops.
    Failed(CompilerFailure),
}

impl From<CompilerFailure> for Stop {
    fn from(failure: CompilerFailure) -> Self {
        Stop::Failed(failure)
    }
}

pub(super) type Step<T> = Result<T, Stop>;

/// What a reference names.
#[derive(Clone, Debug)]
pub(super) enum Binding {
    /// A parameter or a function-local `let` or `const`, with its declared
    /// type, which it shares with the tree's shapes where it is one of them, and
    /// the scope that declares it.
    Local(Rc<Type>, ScopeId),
    /// A top-level `let` or `const`, with its mangled name and declared
    /// type.
    Global(MangledName, Type),
    /// A top-level function, with its mangled name.
    Function(MangledName),
}

/// The signature of a generic function of the script as its calls read
/// it: how many type parameters it has, and its parameters' and result's
/// declared types, which name them (`Type::TypeVar`).
pub(super) struct GenericSignature {
    pub(super) type_parameters: usize,
    /// The parameters' slots (`parameters`).
    pub(super) params: Vec<Type>,
    /// How many of the fixed parameters a call may leave out, and whether
    /// the last is a rest parameter.
    pub(super) optional: usize,
    pub(super) has_rest: bool,
    pub(super) ret: Type,
}

/// An entry given to a side table of the tree keyed by span, with what the
/// key held before.
enum Kept {
    AuthoredArguments(
        (u32, u32, u32),
        Option<Vec<submilli_front_end::typed_ast::TypedArrayElement>>,
    ),
    AuthoredParameterType((u32, u32, u32), Option<Type>),
    /// A call noted in `rest_packed_calls`, and whether it was before.
    RestPackedCall((u32, u32, u32), bool),
    PostfixOperandType((u32, u32, u32), Option<Type>),
    /// A closure's entries in the side tables keyed by its expression
    /// (`closures`): its receiver, its own name, the nested function it
    /// is, or that it is a placeholder.
    ClosureThis(ExprId),
    ClosureName(ExprId),
    NestedFunctionName(ExprId),
    PlaceholderClosure(ExprId),
    /// A function's parameter initialization (`parameters`): its
    /// statement, a read of an argument it makes, the body it wraps.
    ParameterInitialization(StmtId),
    ParameterInput(ExprId),
    ParameterPrologue(StmtId),
    /// A call's spread argument (`spreads`, INT-044): the source of a
    /// spread into the rest parameter, the array of a call's arguments
    /// bound by position, a read of it.
    CallSpreadValue(ExprId),
    TupleCallSpreadSource(ExprId),
    CallSpreadIndexRead(ExprId),
    /// The function of the tree of an intrinsic read as a value
    /// (`function_values`, INT-052), the latest in `intrinsic_values`:
    /// a placeholder's walk reads none.
    IntrinsicValue,
    /// The function of the tree of a virtual package's function read as
    /// a value (`function_values`, INT-008), the latest in
    /// `virtual_values`.
    VirtualValue,
    /// The discriminant of a `switch` that leaves nothing unmatched
    /// (`exhaustive_switches`, `switches`, INT-055).
    ExhaustiveSwitch(ExprId),
    /// The source of an object rest (`patterns`, INT-057): its fields'
    /// mask and the names it leaves out.
    ObjectRestSource(ExprId),
    /// A static read or called through a subclass that inherits it
    /// (`inherited_static_receivers`, `inheritance`, INT-063).
    InheritedStaticReceiver(ExprId),
    /// A structural type first met (`collect_shapes`): it is no longer
    /// `shaped`, and the tree's shapes are again those before it, so a
    /// type met only in a walk a placeholder replaces brings no shape
    /// (I-531), and one met again after it brings its own.
    Shaped(Rc<Type>, usize),
}

/// The state of the walk of one script.
pub(super) struct Lowerer<'l, 'a> {
    pub(super) ast: &'a Ast,
    pub(super) checker: &'l mut Checker<'a>,
    pub(super) files: &'l Files<'l>,
    /// The global scope's rendered files (`declared`).
    pub(super) library: Library<'l>,
    /// The modules it lowers: the script's one, or a package's
    /// (`module_set`, INT-007).
    pub(super) modules: &'l ModuleSet,
    package: &'l str,
    /// The errors reported before the lowering, with those of row
    /// `missing-read-storage`'s rule (`stored_reads`), which the walk
    /// decides first.
    covering: Covering,
    pub(super) typed_ast: TypedAst,
    /// Of a package, each module's surface, in the evaluation order
    /// (`exports`, `package_declaration`).
    pub(super) surfaces: Vec<super::package_declaration::ModuleSurface>,
    /// Of a package built for its tests, the function that evaluates each
    /// module its load does not, by the module's source file, and of a test,
    /// the evaluations its imports run (`evaluations`).
    pub(super) evaluations: FxHashMap<Node, submilli_front_end::ValueSymbol>,
    pub(super) import_evaluations: super::evaluations::ImportEvaluations,
    /// The interfaces the package exports read for a class's non-public
    /// member (`package_declaration`'s `refuse_exported_class_bases`),
    /// each once for the whole package however many modules export it.
    pub(super) surface_interfaces: FxHashSet<SymbolId>,
    /// Of a package, the statics each class lists as its own for a
    /// consumer (`inherited_statics`), noted before the exports.
    pub(super) inherited_statics: super::inherited_statics::Listings,
    /// Those statics as decided before any static is lowered.
    pub(super) listing_plan: super::inherited_statics::ListingPlan<'l>,
    /// The places of the uses of a value that no build links
    /// (`hidden_uses`), and their refusals.
    pub(super) hidden_uses: Vec<Span>,
    pub(super) hidden_refusals: Vec<Diagnostic>,
    refusals: Vec<Diagnostic>,
    /// Whether a static setter alone a rule rejects is the class's (its
    /// declaration) of the name (`is_rejected_static_setter`), each
    /// class's members searched once per name.
    pub(super) rejected_static_setters: FxHashMap<(Node, String), bool>,
    /// The names each literal a pattern reads spreads (`pattern_reads`).
    pub(super) spread_names: crate::absent_member_rules::SpreadNames,
    /// The bindings by symbol: the script's functions and globals from the
    /// start, each local from its declaration on.
    bindings: FxHashMap<SymbolId, Binding>,
    /// The symbols a refused statement declares: a read of one is no new
    /// error, the declaration's is the root (no cascade).
    refused: FxHashSet<SymbolId>,
    /// The functions whose signature is in the subset but whose own type is
    /// not (an expando, a `void` parameter), by symbol: their declaration
    /// is refused at the name.
    refused_function_types: FxHashMap<SymbolId, OwnType>,
    /// The bindings whose slot is wider than the checker's declared type,
    /// whose reads are viewed as the checker's type: a defaulted
    /// parameter's (`parameters`), which holds no `undefined` once the
    /// default ran, and a `let` without an initializer whose type holds no
    /// `undefined` (`T | undefined` until it is assigned, INT-022).
    pub(super) widened_slots: FxHashSet<SymbolId>,
    /// The rest parameters held as the base of the interface they are declared
    /// at (`calls`' `rest_base`), whose members the base has are read off it.
    pub(super) based_rests: FxHashSet<SymbolId>,
    /// The script's generic functions, by symbol.
    generic_functions: FxHashMap<SymbolId, Rc<GenericSignature>>,
    /// The signature of each of the script's functions of no type
    /// parameter whose rest parameter is of a tuple's type, which its
    /// calls bind by and its value's type has (INT-044, D-315, D-316): the
    /// rest parameter as its declaration writes it.
    tuple_rest_functions: FxHashMap<SymbolId, Rc<GenericSignature>>,
    /// The signature of each of the script's functions of no type
    /// parameter whose parameter or result is of a generic function type
    /// (INT-038), which its calls bind by, as they bind by a declaration
    /// (its own type, which holds that type inside it, lowers since
    /// INT-049).
    generic_valued_functions: FxHashMap<SymbolId, Rc<GenericSignature>>,
    /// What the tree names outside itself, for the validator.
    pub(super) externals: Externals,
    /// The intrinsics read as values so far, each the function of the
    /// tree that calls it (`function_values`, INT-052).
    pub(super) intrinsic_values: Vec<super::function_values::IntrinsicValue>,
    /// The virtual packages' functions read as values so far, each the
    /// function of the tree that calls it (`function_values`, INT-008).
    pub(super) virtual_values: Vec<super::function_values::VirtualValue<'l>>,
    /// The adapters' names of `virtual_values`, by which a read finds its
    /// adapter in one lookup.
    pub(super) virtual_value_names: BTreeSet<MangledName>,
    /// The mangled names of the tree's globals and functions so far, which
    /// share one namespace: a declaration the pin reports as a
    /// redeclaration (TS2451, TS2393, TS2300) is not a second of its name
    /// (INT-026).
    /// Each with the span of the name that declared it.
    declared_values: FxHashMap<MangledName, Span>,
    /// Whether a `main` was left out of the tree.
    left_out_main: bool,
    /// What the side tables keyed by span were given, in order, with what
    /// each key held before: a placeholder takes back what the walk it
    /// replaces gave them (`discard_since`).
    kept: Vec<Kept>,
    /// The structural types whose shapes are the tree's (`typed_ast.shapes`).
    pub(super) shaped: BTreeSet<Rc<Type>>,
    /// Those of `shaped`, in the order they were first met: the tree has its own
    /// copies once the walks, which share these, are done (`write_shapes`).
    shape_types: Vec<Rc<Type>>,
    /// The runtime tests of the interfaces of the global scope asked for
    /// (`interfaces`).
    pub(super) interfaces: super::interfaces::InterfaceTests<'l>,
    /// The height of the typed tree at the node being lowered.
    depth: u32,
    /// The greatest height the walk has entered since [`Self::reach`]
    /// began to measure it.
    deepest: u32,
    /// Whether the walk is in a function's body (not at the top level).
    pub(super) in_function: bool,
    /// What the script's jumps need of the tree, found at the first
    /// statement that asks (`labels`, INT-058).
    pub(super) jumps: Option<Rc<super::labels::Jumps>>,
    /// The name of each flag of the jumps, once given (`labels`).
    pub(super) flag_names: FxHashMap<super::labels::Flag, Ident>,
    /// The names the `case` clauses of the `switch`es lowered so far
    /// declare, with their clause's text (`switches`).
    pub(super) clause_scopes: super::switches::ClauseScopes,
    /// The guarded locals and the constructs that need them (`guarded`).
    pub(super) guards: super::guarded::Guards,
    /// The declarations of enums lowered so far: a later declaration of a
    /// merged enum sets its members when it runs (`members`).
    pub(super) declared_enum_parts: FxHashSet<Node>,
    /// The constructs under placeholders reported as not lowered
    /// (`report_unlowered_under`), each once.
    pub(super) unlowered_reported: FxHashSet<Node>,
    /// Whether the search under a placeholder walks an expression no error
    /// is in: not in a function left out, whose parameters bind nothing.
    pub(super) search_walks: bool,
    /// The spans of the placeholders and of the functions and classes left
    /// out, whose records the lowering does not read (the audit's, D-230).
    unread: Vec<Span>,
    /// The binding elements refused for their own type under a covered
    /// value (`patterns`' `refuse_mixed_element`, I-543): a later search
    /// of their pattern does not reach their defaults, as the fixed
    /// program does not.
    pub(super) typed_out_elements: FxHashSet<Node>,
    /// The class expressions whose instance a type the lowering asked of
    /// met (`declared`' `type_declaration`), in the order met, each once
    /// (`class_expressions_seen`): where a construct was rooted at a
    /// refused declaration, those no walk or search reached are refused at
    /// the end of the lowering, as the root
    /// (`refuse_unvisited_class_expressions`, I-465).
    pub(super) class_expressions_met: Vec<Node>,
    pub(super) class_expressions_seen: FxHashSet<Node>,
    /// How many of [`Self::class_expressions_met`] the declarations of the
    /// script's types met, before its values.
    classes_met_by_types: usize,
    /// The class expressions the walk refused (`expressions`).
    pub(super) class_expressions_walked: FxHashSet<Node>,
    /// What each operand asked is ([`Lowerer::are_refused_operands_covered`]),
    /// since the parts of their own were last settled.
    operand_covers: FxHashMap<Node, OperandCover>,
    /// Each checker type lowered so far (`None`: outside the subset).
    pub(super) lowered_types: FxHashMap<TypeId, Result<Type, super::types::Outside>>,
    /// Whether each intersection asked is written with its generic mapped
    /// part (`structures`' `is_mapped_intersection`).
    pub(super) mapped_intersections: FxHashMap<TypeId, bool>,
    /// What the written form of each type asked holds (`structures`'
    /// `mapped_parts`).
    pub(super) mapped_parts:
        FxHashMap<TypeId, Result<super::structures::MappedParts, super::structures::Endless>>,
    /// The intersections whose question is being answered, and whether the
    /// lowering of their members met them again (`structures`'
    /// `is_mapped_intersection`).
    pub(super) open_intersections: FxHashMap<TypeId, bool>,
    /// How many types deep the open questions are asked, one in another
    /// (`structures`' `members_lower`).
    pub(super) levels_around: u32,
    /// How many generic signatures are around the place, whose type
    /// parameters are written by names of their own
    /// (`with_named_type_parameters`).
    pub(super) signatures_around: usize,
    /// Whether what a run-time test compares is being written: with no
    /// intersection kept with its generic mapped part (`known_members`).
    pub(super) members_only: bool,
    /// The interfaces and the classes whose members were asked for by the
    /// members TypeScript knows (`known_members`).
    pub(super) known_declarations: super::known_members::KnownDeclarations,
    /// How each type parameter met is a variadic element beside fixed
    /// ones (`variadic_uses`, INT-091).
    pub(super) variadic_uses: super::variadic_uses::VariadicUses,
    /// The checker types of one call signature with type parameters met
    /// so far (`structures`): generic function types, wherever they are
    /// (INT-038, INT-049).
    pub(super) generic_function_types: FxHashSet<TypeId>,
    /// While a conditional callee with a generic branch is lowered
    /// (`callees`, INT-048): each generic branch, with the call's type
    /// arguments and the checker's instance of its signature at them, at
    /// which it is instantiated (`generic_values`).
    pub(super) callee_instances: FxHashMap<Node, (Vec<TypeId>, TypeId)>,
    /// Each written argument a call packs into the member of its rest
    /// parameter's union that the arguments are of (`calls`'
    /// `member_packing`), by its expression (in no parentheses): the
    /// checker's type of that member's element it flows into, where a
    /// generic function value is converted (I-412, D-485).
    pub(super) packed_argument_slots: FxHashMap<Node, TypeId>,
    /// While such a callee is lowered: the type of each of its conditionals,
    /// the union of its branches' instances (`recorded_type`).
    pub(super) retyped: FxHashMap<Node, TypeId>,
    /// The calls through a cast of a member being lowered as the member's
    /// own call (`casts`' `cast_call_view`, I-340), whose signature and
    /// type [`Self::expression_facts`] reads as the member's.
    pub(super) cast_calls: FxHashMap<Node, super::casts::CastCallView>,
    /// Whether a static member's body is being lowered (`classes`'
    /// `lower_static_function`): its own function and each copy
    /// (`static_copies`) name a held call's arguments by their place in
    /// the source (`dispatch`'s `hold_arguments`), the names the call's
    /// authored list, kept under the span they share, reads (I-424).
    pub(super) in_static_member: bool,
    /// What of each checked cast's target the back end cannot test
    /// (`casts`, INT-023), by the target.
    pub(super) untested_parts: std::collections::BTreeMap<Type, Option<super::casts::Untested>>,
    /// Why each type asked of a model has no JSON Schema a request carries,
    /// and what to write (`host_generics`, PRF-009), by the type.
    pub(super) schema_problems: FxHashMap<TypeId, Option<(String, &'static str)>>,
    /// Of each class a cast's target names at type arguments, its type
    /// parameters and those the back end's test of an instance compares
    /// (`casts`' `fields_name_every_parameter`, INT-120), by the class.
    pub(super) compared_parameters: std::collections::BTreeMap<
        submilli_front_end::MangledName,
        (Vec<String>, std::collections::BTreeSet<String>),
    >,
    /// The right operands of the `=` whose value is read and whose write
    /// converts them (`assignments`, INT-048): lowered as the generic
    /// value they are.
    pub(super) deferred_conversions: FxHashSet<Node>,
    /// Of a package, the types of the sets of `Array.from` and
    /// `Object.assign` its types hold (`ruled_values`).
    pub(super) ruled_sets: Vec<(super::ruled_values::Ruled, Type)>,
    /// The function type the call last asked about views its callee as
    /// (`overload_sets`), which the view takes.
    pub(super) call_view: Option<(Node, Type)>,
    /// The aliases that each kept lowering writes out with their bodies
    /// (`Type::Alias`, or a synthesized one's type), for the kept types that
    /// write any (`types`).
    pub(super) lowered_labels: FxHashMap<TypeId, Vec<super::types::Label>>,
    /// The types of the tree's expressions, each with the span of its
    /// first expression: what the runtime tests are built for
    /// (`runtime_tests`).
    pub(super) tested_types: std::collections::BTreeMap<Rc<Type>, Span>,
    /// The references whose test was recorded inside a test of their own
    /// interface or class, so that what they hold was not followed
    /// (`runtime_tests`).
    pub(super) unfollowed_tests: std::collections::BTreeSet<Type>,
    /// The checker's text of each type a refusal named, and how many
    /// times the checker printed one.
    type_texts: FxHashMap<TypeId, Rc<str>>,
    /// Whether each alias of the script asked about names itself
    /// ([`Self::is_application_of_own_body`]).
    recursive_aliases: FxHashMap<Node, bool>,
    /// The names a refusal quotes of the type each placeholder asked
    /// about stands for, shortened: the type's own and its package's
    /// (`None`: the placeholder stands for no type of a package).
    unsupplied_names: FxHashMap<SymbolId, Option<Rc<(String, String)>>>,
    printed_types: usize,
    /// The first token's start of each node start asked for.
    token_starts: PositionMemo,
    /// The first name each first declarator of a `let` or `const`
    /// statement declares, asked for its doc (`docs`).
    pub(super) first_bindings: FxHashMap<Node, Option<Node>>,
    /// How many constructs were refused without an error of their own, as
    /// ones whose root is the error of a declaration of the script (less
    /// those of a declaration built again that then stood,
    /// `declare_types`).
    rooted_elsewhere: usize,
    /// The aliases synthesized for utility types applied inside their own
    /// argument's definition (`declarations`), and each one's by the
    /// checker's type of the application.
    pub(super) synthesized: Vec<super::declarations::Synthesized>,
    /// The indexes of `synthesized` by name.
    pub(super) synthesized_names: FxHashMap<MangledName, usize>,
    /// Those whose references may not pass every type parameter yet: the
    /// ones made since each was last complete (`settle_synthesized`).
    pub(super) unsettled: Vec<usize>,
    pub(super) synthesized_by_type: FxHashMap<TypeId, usize>,
    /// Those that name a type parameter a generic signature writes by a name
    /// of its own, by the names written there (`put_synthesized_aside`).
    pub(super) synthesized_by_names:
        FxHashMap<super::declarations::WrittenNames, FxHashMap<TypeId, usize>>,
    /// The names a declaration that renames the type parameters it lifts
    /// writes them by, while it is built (`declarations`).
    pub(super) renamed_type_parameters: FxHashMap<TypeId, String>,
    /// While higher-order calls are lowered at their instances
    /// (`higher_order`, INT-051): each type parameter of their generic
    /// results with its type argument (the innermost call's first), and
    /// the checker's mapper of them, which instantiates every type the
    /// lowering meets there (`types::lower_type_within`).
    pub(super) instance_mapping: Vec<(TypeId, TypeId)>,
    pub(super) instance_mapper: Option<crate::prelude::MapperId>,
    /// The mappers of `instance_mapping` without the type parameters a
    /// generic function type or closure inside the call binds again, by
    /// those (`higher_order::at_instance`).
    pub(super) bound_instance_mappers: FxHashMap<Vec<TypeId>, Option<crate::prelude::MapperId>>,
    /// Whether each call asked about is held at a generic function type
    /// whose own type parameters its type arguments name
    /// (`crate::generic_conversions::higher_order::free_contextual_type`), asked once.
    pub(super) free_contextual_calls: FxHashMap<Node, bool>,
    /// What those questions may still look at, and the types they found
    /// closed (`generic_conversions::higher_order::HeldWalks`).
    pub(super) held_walks: crate::generic_conversions::higher_order::HeldWalks,
    /// The higher-order calls being lowered at their instances, whose type
    /// arguments name no type parameter free there (`higher_order`).
    pub(super) instantiated_calls: FxHashSet<Node>,
    /// The fresh name of each type parameter of a generic function type
    /// or a generic closure, once given (`generic_values`).
    pub(super) generic_parameter_names: FxHashMap<TypeId, String>,
    /// The arguments' positions of the calls the conversions ask about
    /// (`generic_conversions::ArgumentPositions`).
    pub(super) argument_positions: crate::generic_conversions::ArgumentPositions,
    /// The memo of the rule's walks the lowering's checks run
    /// (`generic_conversions::flow_outcome`).
    pub(super) rule_memo: crate::generic_conversions::WalkMemo,
    /// The memo of what the values of named types may hold
    /// (`generic_conversions::may_hold_generic`).
    pub(super) held_memo: crate::generic_conversions::WalkMemo,
    /// The names of the type variables that mapped types and `infer` bind
    /// (`operators`), by the checker's type parameter, and the names of the
    /// script's own type parameters they avoid, found once.
    pub(super) binder_names: FxHashMap<TypeId, String>,
    /// Whether an `infer` name's constraint that a place implies, or in a
    /// script one that a dependency's declaration writes, is written
    /// (`operators`), and the nodes of those written, each counted wherever
    /// it is built: they are left out of a program that meets a limit with
    /// them, which is lowered again without.
    pub(super) states_implied_constraints: bool,
    pub(super) implied_constraint_nodes: u64,
    /// Whose name each of `binder_names` is.
    pub(super) binders: FxHashMap<String, TypeId>,
    pub(super) script_type_parameters: std::cell::OnceCell<super::operators::ScriptNames>,
    /// The names the lowering gave type variables (`operators`), and the
    /// next suffix to try for each own name.
    pub(super) generated_names: FxHashSet<String>,
    pub(super) next_name_suffix: FxHashMap<String, u32>,
    /// The names of an inherited method's type parameters while its
    /// signature is lowered (`declarations`), which a type variable bound
    /// inside it avoids: a base of the global scope declares them, so
    /// the script's names do not hold them.
    pub(super) inherited_names: FxHashSet<String>,
    /// For each alias of the internal file met, whether its declaration
    /// names it inside its own body (`named`).
    pub(super) aliases_naming_themselves: FxHashMap<SymbolId, bool>,
    /// The narrowed reads' state (`narrowing`).
    pub(super) narrowing: super::narrowing::Narrowing,
    /// The state of the dispatches by a value's run-time tag (INT-030).
    pub(super) dispatch_state: super::dispatch::DispatchState,
    /// The receivers and keys of the writes of properties and elements
    /// being lowered, each with the temporary that holds it, innermost
    /// last (`member_writes`, INT-034).
    pub(super) held_operands: Vec<(Node, super::dispatch::Temporary)>,
    /// The optional chains being lowered (`chains`, INT-062).
    pub(super) chains: super::chains::ChainState,
    /// The closures of the walk (`closures`).
    pub(super) closure_state: super::closures::ClosureState,
    /// The top-level function whose body is being lowered (or the class
    /// member, `classes`).
    pub(super) current_function: Option<Node>,
    /// The class whose member's body or static field the walk is in
    /// (`classes`).
    pub(super) class_context: Option<super::classes::ClassContext>,
    /// Whether the walk is in a constructor's own body (not in a closure
    /// of it), where `return` of a value would replace the instance
    /// (`classes`).
    pub(super) in_constructor: bool,
    /// The `this` type of each class of the script that was built, with
    /// the class's declared type, which the walk reads it as in the
    /// class's members (`classes`): a subclass's instance is one of the
    /// class's, and a member's result of the `this` type is read at the
    /// type its call's receiver gives it (`inheritance`).
    pub(super) class_this_types: FxHashMap<TypeId, TypeId>,
    /// The `this` of an instance's member in a branch no value reaches
    /// (`receivers`' `ThisNarrowing::Unreached`, I-431, I-433), by its
    /// node: the checker's type of the class's instance or of the part of
    /// the narrowing it is viewed as, which [`Self::expression_facts`]
    /// gives it (`note_unreached_this`).
    pub(super) unreached_this: FxHashMap<Node, super::receivers::UnreachedThis>,
    /// The member accesses whose receiver is such a `this`, viewed as a part
    /// that declares the member where TypeScript's record is of no one part
    /// (several parts declare it, I-448), by the access's node: the part's
    /// member, and its type where TypeScript's is no type of it, which
    /// [`Self::expression_facts`] gives the access (`note_unreached_this`).
    pub(super) unreached_members: FxHashMap<Node, super::receivers::ViewedMember>,
    /// Such `this`s whose pattern's names no one candidate has, read as the
    /// instance and each name off its own (`receivers`'
    /// `unreached_pattern_candidates`, I-448).
    pub(super) unreached_pattern_values: FxHashSet<Node>,
    /// The temporaries that hold such a value, by name: the candidates each
    /// name is read off (`patterns`' `unreached_pattern_view`).
    pub(super) unreached_held: FxHashMap<String, super::patterns::UnreachedHeld>,
    /// The narrowed reads of getters lowered at their type before the test,
    /// and the operators and members around them (`note_getter_reads`).
    pub(super) getter_reads: FxHashMap<Node, crate::getter_reads::Taken>,
    /// The types of the expressions that may have a value TypeScript rules out
    /// (`note_ruled_out`).
    pub(super) ruled_out: super::ruled_out::RuledOut,
    /// The view of each utility type over a type parameter
    /// (`named`' `utility_view`), found once each.
    pub(super) utility_views: FxHashMap<TypeId, Option<TypeId>>,
    /// The utility types of [`Self::utility_views`] whose view is of the
    /// members a name reads only (`named`' `named_members_view`): an element
    /// by a generic key is read of the value as it is.
    pub(super) named_member_views: FxHashSet<TypeId>,
    /// Of the utility types of [`Self::utility_views`] whose view tells a
    /// primitive from an object, though the checker relates the type to the
    /// primitive alone: that primitive, which a member every value has of
    /// `Object` is read through (`named`' `receiver_view_of`).
    pub(super) object_member_views: FxHashMap<TypeId, TypeId>,
    /// The declarations of the static methods of the script's classes that
    /// a write names (`C.sm = f`), found by one walk of the script the
    /// first time a class is built (`static_shadows`): each is held in a
    /// static field of its own.
    pub(super) written_static_methods: Option<rustc_hash::FxHashSet<Node>>,
    /// The classes of the script that extend each class, by its mangled
    /// name, as `receivers` asks of a static's `this`, found once each.
    pub(super) script_subclasses: FxHashMap<MangledName, Vec<&'l submilli_front_end::TypeSymbol>>,
    /// Whether each static method (its declaration) reads `this` or
    /// `super`, found once each (`classes`' `static_method_reads_this`).
    pub(super) static_methods_reading_this: FxHashMap<Node, Option<&'static str>>,
    /// The declarations of the static methods and accessors' halves that
    /// each class extending their class has a copy of (`static_copies`),
    /// noted once before any static is lowered.
    pub(super) copied_declarations: FxHashSet<Node>,
    /// The private name of each auto-accessor's storage, decided per class
    /// (`auto_accessors`).
    pub(super) auto_accessor_storages: FxHashMap<Node, String>,
    /// The private names each class declares, with whether each is static
    /// (`private_names`' `declaring_class`).
    pub(super) private_declarations: FxHashMap<Node, FxHashMap<String, bool>>,
    /// The places of each class's static members that decide whether a
    /// body run on it may read a static field before the field's
    /// initializer has run, by the class (`static_copies`), found once each.
    pub(super) early_reads: FxHashMap<MangledName, super::static_copies::StaticPlaces>,
    /// The arguments of calls that a static member's copies share
    /// (`shared_arguments`).
    pub(super) sharing: super::shared_arguments::Sharing,
    /// The targets of an assignment pattern being written, each with its
    /// element and the checker's type of the element's read
    /// (`assignment_patterns`), which the type of the value written to a
    /// redeclared static is asked of (`static_copies`, I-356).
    pub(super) pattern_targets:
        FxHashMap<Node, (super::patterns::PatternElement, crate::prelude::TypeId)>,
    /// The errors the copies' bodies reported (`static_copies`), reported
    /// once at each place by `sorted_refusals`.
    copy_refusals: Vec<Diagnostic>,
    /// What the tree cannot tell of the reads that may find no value
    /// (`missing_reads`, row `missing-value`).
    pub(super) missing_facts: super::missing_reads::MissingFacts,
    /// The reads that may find an element of an empty array (`held_elements`).
    pub(super) held_reads: super::held_elements::HeldReads,
    /// Whether a prototype has each class member asked of so far, or may
    /// (`super_fields`).
    pub(super) on_prototypes: FxHashMap<SymbolId, bool>,
    /// The rule of row `missing-read-storage` over the program
    /// (`stored_reads`, STC0041).
    pub(super) stored_reads: super::stored_reads::StoredReads,
    /// The statics read or called through a subclass that inherits them
    /// (`D.s`, `D.m()` of a static of `B`), by the span of the read or of
    /// the call and the static's mangled name, with the subclass: the
    /// expression pushed at it is an entry of `inherited_static_receivers`
    /// (`inheritance`).
    pub(super) static_receivers: FxHashMap<(Span, MangledName), MangledName>,
    /// The declaration of the script whose entry is being built.
    pub(super) building: Option<SymbolId>,
    /// The aliases of the script that failures met while the current
    /// declaration is built were left to (`leave_to_alias`), and the
    /// interfaces an inherited member's failure was left to
    /// (`unbuilt_base_declaring`, I-206). A
    /// lowering that failed after one was left is not kept: whose failure
    /// it is depends on what is being built.
    pub(super) left_to_aliases: Vec<SymbolId>,
    /// Why each type whose failure was not kept for that reason is
    /// outside the subset, while the current declaration is built.
    pub(super) unkept_outside: FxHashMap<TypeId, super::types::Outside>,
    /// Whether such a failure is left to the alias; off while a
    /// declaration is built again to report its own (`declare_types`).
    pub(super) leave_to_aliases: bool,
    /// What the uses' types are written of, as far as a refused alias
    /// goes, once the script's types are declared (`alias_roots`).
    pub(super) alias_causes: super::alias_roots::AliasCauses,
    /// The search under the uses rooted at a refused alias (D-626 (5)).
    pub(super) rooted_search: super::expressions::RootedSearch,
    /// What holds a part of its own refused for itself, which no error
    /// covers (`covering`'s `Mixed`, I-524): asked of no lowering while
    /// the script's types are declared, then of the lowering's own question
    /// ([`Self::settle_mixed`]).
    mixed: super::covering::Mixed,
    /// The closures whose body was walked whole, or past their header's
    /// stop (D-617 (4), I-529, I-534, `closures`' `lower_closure_expression`):
    /// a search that meets one again takes its syntax alone, its walk's
    /// refusals reported (`expressions`' `search_under`).
    pub(super) walked_bodies: FxHashSet<Node>,
    /// The functions whose syntax a search reported
    /// (`closures`' `report_unlowered_in_closure`): each is searched once,
    /// so that nested ones a walk and the searches around it meet are not
    /// searched again at each level. (As `unlowered_reported`, it keeps a
    /// function a question's search met, whose refusals the question takes
    /// back, `take_back_refusals`: those questions, `own_calls`' and an
    /// interface's inherited members', lower types alone.)
    pub(super) searched_functions: FxHashSet<Node>,
    /// The classes of the script whose build a member an error covers, or
    /// one rooted at a refused alias, stopped (`classes`' `build_class`),
    /// each with the members the build left to a stopped one's (of its
    /// name, or typed by its type): refused, their members' bodies are
    /// walked all the same for the refusals of their own the fixed program
    /// reports there (I-529, I-534, D-629), those members' parameters set
    /// aside, nothing of them kept.
    pub(super) classes_past_stop: FxHashMap<Node, FxHashSet<Node>>,
    /// The class whose bodies such a walk is in: a use of it the fixed
    /// program lowers is its stop's (`classes`' `PastClass`).
    pub(super) past_class: Option<super::classes::PastClass>,
    /// Whether a class of the script has the global of whether it is
    /// defined (`outer_bindings`, I-425): noted with the classes' copies.
    pub(super) outer_guarded: bool,
    /// The identifier each expression met starts with, where one does
    /// (`outer_bindings`' `use_head`).
    pub(super) use_heads: FxHashMap<Node, Option<Node>>,
    /// The names of classes whose outer binding's guard a lowering around
    /// them reads first (`outer_bindings`).
    pub(super) guarding: FxHashSet<Node>,
    /// For the tests that lower the types of the global scope's own
    /// declarations: a type parameter of any declaration lowers by its
    /// name.
    #[cfg(test)]
    pub(super) any_type_parameter: bool,
}

/// A memo of source positions by file and position (a package's modules
/// share positions): one owner, never borrowed across a call, so the
/// borrow cannot fail (a failed one recomputes).
#[derive(Default)]
struct PositionMemo(std::cell::RefCell<FxHashMap<(Node, i32), i32>>);

impl PositionMemo {
    fn get(&self, root: Node, key: i32) -> Option<i32> {
        self.0.try_borrow().ok()?.get(&(root, key)).copied()
    }

    fn insert(&self, root: Node, key: i32, position: i32) {
        if let Ok(mut memo) = self.0.try_borrow_mut() {
            memo.insert((root, key), position);
        }
    }
}

/// The typed AST of the modules `modules` (a script's one, or a
/// package's), and the STC0025 errors of what it cannot express, whose
/// places in the tree are placeholders, beside the STC0041 errors of row
/// `missing-read-storage`'s rule (`stored_reads`). `covering` holds the
/// errors reported before the lowering, which cover what they are in
/// (INT-026); the walk adds the rule's to them before it lowers anything,
/// then finds what they cover ([`Covering::add_recovered`]).
///
/// # Errors
///
/// An internal failure, or a limit: a tree taller than
/// [`MAX_TYPED_HEIGHT`] or a type past the contract's type limits, each a
/// bound of this compiler's own work; with the errors reported before it.
pub(super) fn lower_script<'a>(
    ast: &'a Ast,
    checker: &mut Checker<'a>,
    files: &Files<'_>,
    library: Library<'_>,
    modules: &ModuleSet,
    covering: Covering,
    check_again: super::CheckAgain,
) -> Result<Lowered, LoweringFailure> {
    lower_script_counting(ast, checker, files, library, modules, covering, check_again)
        .map(|(lowered, _)| lowered)
}

/// What a lowering gives: the tree, what it names of the global scope, its
/// errors, the spans of what it left out, and of a package its
/// declaration (`package_declaration`).
pub(super) struct Lowered {
    pub(super) typed_ast: TypedAst,
    pub(super) externals: Externals,
    pub(super) refusals: Vec<Diagnostic>,
    pub(super) unread: Vec<Span>,
    pub(super) declaration: Option<submilli_front_end::PackageDeclaration>,
    /// Whether an error was reported before the lowering or by its rule
    /// of row `missing-read-storage`.
    pub(super) with_errors: bool,
    /// The reads the program is checked again for (`retyped`): with any,
    /// nothing is lowered.
    pub(super) undefined_reads: super::UndefinedReads,
    /// The reads another check may be tried with (`trials`).
    pub(super) tried: super::TriedReads,
}

/// What a lowering did that its bounds are stated in.
#[derive(Clone, Debug, Default)]
pub(super) struct Work {
    /// How many times it asked the checker's text of a type, for its
    /// refusals.
    pub(super) printed_types: usize,
    /// How many times it looked a declaration's entry up by its path.
    pub(super) entry_lookups: usize,
    /// How many declarations its walks of the lists of more than one
    /// declaration read.
    pub(super) listed_declarations: usize,
    /// How many runtime tests of interfaces it built.
    pub(super) interface_tests_built: usize,
    /// How many questions it asked the checker's relation.
    pub(super) relations_asked: usize,
    /// How many expressions its questions whether a value may be stale went
    /// through (`stale_reads`' `may_be_stale`).
    pub(super) stale_steps: usize,
    /// The entries of the script's own types it built.
    #[cfg(test)]
    pub(super) entries: Vec<submilli_front_end::TypeSymbol>,
}

/// What an operand of an operator is, the least first: the operator is of the
/// greatest of its operands' ([`Lowerer::are_refused_operands_covered`]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OperandCover {
    /// Of a type that lowers.
    Lowered,
    /// Refused for its type, which an error covers.
    Covered,
    /// Refused for its type, or of none known.
    Refused,
}

/// What a walk of the program by a rule of `shared_arguments` gives: what it
/// lowered, or the rule to lower the program again by; or that the program
/// met a limit with constraints written that places imply
/// (`states_implied_constraints`), to lower it again without them.
enum Walked {
    Lowered(Box<(Lowered, Work)>),
    Again(super::shared_arguments::Rule),
    WithoutImpliedConstraints,
}

/// [`lower_script`], with the work it did.
pub(super) fn lower_script_counting<'a>(
    ast: &'a Ast,
    checker: &mut Checker<'a>,
    files: &Files<'_>,
    library: Library<'_>,
    modules: &ModuleSet,
    covering: Covering,
    check_again: super::CheckAgain,
) -> Result<(Lowered, Work), LoweringFailure> {
    // (Three times at most: only the walk by the first rule asks for
    // another, and only one with implied constraints for one without.)
    let mut rule = super::shared_arguments::Rule::default();
    let mut states_implied_constraints = true;
    loop {
        let (library, covering) = (library.unread(), covering.clone());
        match lower_script_by(
            rule,
            states_implied_constraints,
            ast,
            checker,
            files,
            library,
            modules,
            covering,
            check_again,
        )? {
            Walked::Lowered(lowered) => return Ok(*lowered),
            Walked::Again(next) => rule = next,
            Walked::WithoutImpliedConstraints => states_implied_constraints = false,
        }
    }
}

/// [`lower_script_counting`] by the rule `rule`, with the constraints that
/// places imply written or not.
fn lower_script_by<'a>(
    rule: super::shared_arguments::Rule,
    states_implied_constraints: bool,
    ast: &'a Ast,
    checker: &mut Checker<'a>,
    files: &Files<'_>,
    library: Library<'_>,
    modules: &ModuleSet,
    covering: Covering,
    check_again: super::CheckAgain,
) -> Result<Walked, LoweringFailure> {
    // The types the script declares, found before anything is lowered so
    // that any type can name any of them (INT-016).
    let mut script_types =
        ScriptTypes::find(ast, checker, files, modules).map_err(LoweringFailure::from)?;
    script_types.note_declared_static_accessors(library.types().map(|(symbol, _)| symbol));
    let library = library.with_script(&script_types);
    let mut lowerer = Lowerer::new(ast, checker, files, library, modules, covering);
    lowerer.stored_reads.check_again = check_again == super::CheckAgain::Allowed;
    lowerer.sharing = super::shared_arguments::Sharing::of(rule);
    lowerer.states_implied_constraints = states_implied_constraints;
    let walked = lowerer.lower_root();
    // A call whose arguments the bodies of a copied static member cannot
    // share decides how the whole program shares them.
    if let Some(rule) = lowerer.sharing.lowered_again_by() {
        return Ok(Walked::Again(rule));
    }
    // (A type asked about for a check of the lowering's own may meet the
    // limit with no failure.)
    let meets_a_limit = matches!(walked, Err(CompilerFailure::Limit { .. }))
        || lowerer.implied_constraint_nodes > super::operators::MAX_IMPLIED_CONSTRAINT_NODES;
    if meets_a_limit && lowerer.implied_constraint_nodes > 0 {
        return Ok(Walked::WithoutImpliedConstraints);
    }
    // A failure keeps the errors the lowering reported before it.
    if let Err(failure) = walked {
        return Err(LoweringFailure {
            failure,
            diagnostics: lowerer.sorted_refusals(),
        });
    }
    if !lowerer.stored_reads.undefined_reads.is_empty() {
        let with_errors = lowerer.covering.has_errors();
        return Ok(Walked::Lowered(Box::new((
            Lowered {
                typed_ast: lowerer.typed_ast,
                externals: lowerer.externals,
                refusals: Vec::new(),
                unread: Vec::new(),
                declaration: None,
                with_errors,
                undefined_reads: lowerer.stored_reads.undefined_reads,
                tried: super::TriedReads::default(),
            },
            Work::default(),
        ))));
    }
    let work = Work {
        printed_types: lowerer.printed_types,
        entry_lookups: lowerer.library.entry_lookups(),
        listed_declarations: lowerer.library.listed_declarations(),
        interface_tests_built: lowerer.interfaces.built(),
        relations_asked: lowerer.interfaces.related(),
        stale_steps: lowerer.narrowing.stale_steps,
        #[cfg(test)]
        entries: script_types.built_entries(),
    };
    // A defence: a construct refused for a declaration of the script has
    // that declaration's error, the lowering's or one reported before.
    if lowerer.refusals.is_empty()
        && lowerer.copy_refusals.is_empty()
        && !lowerer.covering.has_errors()
        && lowerer.rooted_elsewhere > 0
    {
        return Err(LoweringFailure::from(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "lowering: a construct was refused for a declaration that has no error"
                .to_string(),
        }));
    }
    let declaration = match lowerer.package_declaration() {
        Ok(declaration) => declaration,
        Err(CompilerFailure::Limit { .. }) if lowerer.implied_constraint_nodes > 0 => {
            return Ok(Walked::WithoutImpliedConstraints);
        }
        Err(failure) => {
            return Err(LoweringFailure {
                failure,
                diagnostics: lowerer.sorted_refusals(),
            });
        }
    };
    let refusals = lowerer.sorted_refusals();
    let with_errors = lowerer.covering.has_errors();
    Ok(Walked::Lowered(Box::new((
        Lowered {
            typed_ast: lowerer.typed_ast,
            externals: lowerer.externals,
            refusals,
            unread: lowerer.unread,
            declaration,
            with_errors,
            undefined_reads: super::UndefinedReads::default(),
            tried: lowerer.stored_reads.tried,
        },
        work,
    ))))
}

/// A failure of the lowering (an internal failure or a limit), with the
/// errors it reported before it.
#[derive(Debug)]
pub(crate) struct LoweringFailure {
    pub(crate) failure: CompilerFailure,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

impl From<CompilerFailure> for LoweringFailure {
    fn from(failure: CompilerFailure) -> Self {
        LoweringFailure {
            failure,
            diagnostics: Vec::new(),
        }
    }
}

impl Lowerer<'_, '_> {
    /// The walk of the script: its types, its functions' names, its
    /// top-level statements, its functions, then the runtime tests of the
    /// tree's types and the aliases synthesized for it.
    fn lower_root(&mut self) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        // Row `missing-read-storage`'s rule (INT-141, D-779), whose errors
        // join those reported before the lowering, then what they all
        // cover. A program it checks again is lowered from that check.
        let stored = self.decide_stored_reads()?;
        if !self.stored_reads.undefined_reads.is_empty() {
            return Ok(());
        }
        self.covering.add_errors(&stored);
        self.refusals.extend(stored);
        let roots: Vec<Node> = self.modules.roots().collect();
        self.covering
            .add_recovered(self.checker, self.files, &roots)?;
        self.note_getter_reads();
        self.note_ruled_out();
        self.settle_mixed(false)?;
        self.declare_types()?;
        self.alias_causes.settle();
        self.classes_met_by_types = self.class_expressions_met.len();
        self.settle_mixed(true)?;
        self.note_class_this_types();
        self.note_static_shadows();
        self.refuse_hidden_uses()?;
        self.declare_functions()?;
        self.note_pending_globals()?;
        let roots: Vec<Node> = self.modules.roots().collect();
        for root in &roots {
            self.refuse_labeled_declarations(*root);
        }
        // The top-level statements but the functions first, in order, a
        // package's modules in their evaluation order (`module_set`), so
        // that a function's body, lowered after them, can read every
        // global wherever it is declared (the script's scope is one).
        // A module the package's load does not evaluate comes after those
        // it does (`module_set`): its statements are lowered, then left out
        // of the tree's body (`evaluations`).
        let (functions, others): (Vec<(Node, Node)>, Vec<(Node, Node)>) = roots
            .iter()
            .flat_map(|root| {
                root.statements(ast)
                    .iter()
                    .map(move |statement| (*root, statement))
            })
            .partition(|(_, statement)| statement.kind(ast) == SyntaxKind::FunctionDeclaration);
        let mut unevaluated: Vec<super::evaluations::Unevaluated> = Vec::new();
        for (root, statement) in others {
            let evaluated = self
                .modules
                .of_root(root)
                .is_none_or(|module| module.evaluated);
            if !evaluated && unevaluated.last().is_none_or(|module| module.root != root) {
                unevaluated.push(super::evaluations::Unevaluated {
                    root,
                    first: statement,
                    from: self.typed_ast.top_level_statements.len(),
                });
            }
            let mark = self.kept_mark();
            let uses = self.rooted_search.uses_mark();
            let plain = self.rooted_search.plain_mark();
            // An unevaluated module's statement is lowered at the height it
            // has in the tree (`leave_out_unevaluated`).
            let around = match evaluated {
                true => 0,
                false if self.modules.is_test_build() => EVALUATION_LEVELS,
                false => UNEVALUATED_LEVELS,
            };
            self.depth = self.depth.saturating_add(around);
            let lowered = self.lower_top_level(statement);
            self.depth = self.depth.saturating_sub(around);
            match lowered {
                Ok(()) => self.rooted_search.forget_uses(uses),
                Err(stop @ (Stop::Refused | Stop::Covered)) => {
                    // (Searched past a use rooted at a refused alias it
                    // stopped at, as a block's statement is.)
                    let rooted = self.is_stopped_at_rooted(&stop, uses, statement);
                    self.refuse_declarations(statement);
                    if matches!(stop, Stop::Covered) || rooted {
                        let searched = self.refusal_mark();
                        self.report_in_left_out(statement)?;
                        self.note_rooted_declarators(statement, (searched, plain), rooted)?;
                    }
                    if let Some(placeholder) = self.statement_placeholder(statement, mark)? {
                        self.typed_ast.top_level_statements.push(placeholder);
                    }
                    // A global of it that a closure read before is still
                    // one of the tree (`closures`).
                    self.go_on(|lowerer| lowerer.declare_globals_read_ahead(statement))?;
                }
                Err(Stop::Failed(failure)) => return Err(failure),
            }
        }
        self.go_on(|lowerer| lowerer.leave_out_unevaluated(&unevaluated))?;
        self.go_on(Lowerer::evaluate_imports)?;
        for (_, function) in functions {
            let mark = self.kept_mark();
            match self.lower_function(function) {
                Ok(lowered) => self.add_function(lowered),
                Err(Stop::Refused) => self.leave_out_function(function, mark)?,
                Err(Stop::Covered) => {
                    self.report_in_left_out_function(function)?;
                    self.leave_out_function(function, mark)?;
                }
                Err(Stop::Failed(failure)) => return Err(failure),
            }
        }
        // The classes' declarations, with their members' bodies, which
        // read every global and function as a function's body does.
        self.go_on(Lowerer::lower_class_bodies)?;
        // The functions of the intrinsics read as values, after the
        // script's own, and before the runtime tests of their types.
        self.go_on(Lowerer::declare_intrinsic_values)?;
        self.go_on(Lowerer::declare_virtual_values)?;
        // The entries of what the script exports, once every declaration
        // is lowered (`exports`).
        self.note_inherited_statics();
        self.go_on(Lowerer::collect_exports)?;
        if self.left_out_main
            && !self
                .typed_ast
                .functions
                .iter()
                .any(|function| function.name.name == super::runtime_entries::MAIN)
        {
            self.typed_ast.unparsed_main = true;
        }
        // The reads that may find no value, decided over the whole tree
        // (row `missing-value`), before the runtime tests of the types it
        // writes `T | undefined`.
        self.decide_missing_reads()?;
        self.go_on(Lowerer::carry_held_reads)?;
        // A generic `main`'s entry type arguments, tested as a generic
        // call's (`runtime_entries`).
        self.go_on(Lowerer::record_entry_type_arguments)?;
        // The runtime tests of the tree's types, built now that every type
        // of the script is lowered, then the aliases synthesized for the
        // applications met inside themselves. A script with errors has its
        // whole tree too (INT-026).
        self.go_on(Lowerer::build_runtime_tests)?;
        // After the tests, whose interfaces' members may meet an
        // application inside itself too.
        self.go_on(Lowerer::declare_synthesized_aliases)?;
        // The types a refused alias decides that were met where no answer
        // was kept (I-536).
        self.go_on(Lowerer::report_undecided_types)?;
        self.refuse_unvisited_class_expressions()?;
        self.go_on(Lowerer::write_shapes)
    }

    /// Writes the shapes of the types met to the tree, once nothing takes one
    /// back any more: each copy takes the place of the lowering's own.
    fn write_shapes(&mut self) -> Step<()> {
        self.kept.clear();
        self.shaped.clear();
        for ty in std::mem::take(&mut self.shape_types) {
            self.check_budget()?;
            let bytes = bytes_of(&ty);
            self.checker.free_memory(bytes);
            self.charge_bytes(bytes);
            self.typed_ast.shapes.extend(Shape::from_type(&ty));
        }
        Ok(())
    }

    /// Refuses each class expression, and each class declared below the
    /// top level, whose instance a type met (row `nested-classes`) and that
    /// no walk or search reached, at its place,
    /// as the walk refuses it there: a use of its instance's type is rooted
    /// at that refusal (`Outside::ScriptDeclaration`), which a walk that
    /// stops before the expression (a pattern's later default, whose
    /// initializer's type holds the instance, I-465) would leave with no
    /// error at all. Only where a construct was rooted so
    /// (`note_rooted_elsewhere`): a class expression whose instance only
    /// constructs refused with errors of their own name (a `new` of it)
    /// has those errors alone.
    fn refuse_unvisited_class_expressions(&mut self) -> Result<(), CompilerFailure> {
        let mut met = std::mem::take(&mut self.class_expressions_met);
        if self.has_errors() {
            // (What asks which parts are refused for themselves meets the
            // classes it asks of before any statement does: past those the
            // script's types met, the classes of the first statement
            // are asked first, as once it is fixed, those of one statement in
            // the order they were met.)
            if let Some(past_types) = met.get_mut(self.classes_met_by_types..) {
                past_types.sort_by_cached_key(|class| {
                    let statement = self.outermost_statement(*class);
                    self.span(statement)
                        .ok()
                        .map(|span| (span.file, span.start))
                });
            }
        }
        if self.rooted_elsewhere == 0 {
            return Ok(());
        }
        for class in met {
            // (One the search reported is `report_once`'s.)
            if self.class_expressions_walked.contains(&class) {
                continue;
            }
            let construct = if class.kind(self.ast) == SyntaxKind::ClassDeclaration {
                // (Only where the script has no refusal otherwise: that of a
                // construct that holds it, a namespace's or a function's
                // refused before its body, is the root; no cascade. The
                // checker's errors are none: once they are fixed, the class
                // is refused so.)
                // (But one of a `declare namespace`, whose own error is at the
                // statement.)
                if !self.refusals.is_empty()
                    || !self.copy_refusals.is_empty()
                    || class.flags(self.ast).intersects(NodeFlags::AMBIENT)
                {
                    continue;
                }
                super::classes::nested_class_construct(self.ast, class)
            } else {
                "a class expression".to_string()
            };
            self.go_on(|lowerer| {
                lowerer.report_once(class, |lowerer| lowerer.refuse_syntax(class, &construct))
            })?;
        }
        Ok(())
    }

    /// The statement of the file that `node` is in.
    fn outermost_statement(&self, node: Node) -> Node {
        let ast = self.ast;
        let mut statement = node;
        // Up the source: bounded by its depth.
        loop {
            let around = statement.parent(ast);
            if around.is_nil() || around.kind(ast) == SyntaxKind::SourceFile {
                return statement;
            }
            statement = around;
        }
    }

    /// What in the function `declaration`, left out as covered, the walk
    /// would refuse for its syntax: its header, each parameter that is not
    /// a name and a type, and its body's statements, searched with no walk
    /// (its parameters bind nothing).
    fn report_in_left_out_function(&mut self, declaration: Node) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        let searched = self.report_in_header(declaration);
        match searched {
            Ok(()) => {}
            Err(Stop::Failed(failure)) => return Err(failure),
            Err(Stop::Refused | Stop::Covered) => {
                return Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: the search of a function left out was refused".to_string(),
                });
            }
        }
        // (A body walked past its header's stop, D-617 (4), is searched
        // too: the search reports every construct the walk refuses for
        // its syntax, where the walk stops at a statement's first; one
        // reported by both is reported once, `sorted_refusals`.)
        let body = declaration.body(ast);
        if body.is_nil() {
            return Ok(());
        }
        let walks = std::mem::replace(&mut self.search_walks, false);
        // Its parameters' defaults, then its body (INT-037).
        let defaults = match self.report_unlowered_in_defaults(declaration) {
            Ok(()) => Ok(()),
            Err(Stop::Failed(failure)) => Err(failure),
            // A defence: the search refuses nothing.
            Err(Stop::Refused | Stop::Covered) => Err(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: the search of a function's defaults was refused".to_string(),
            }),
        };
        let searched = defaults.and_then(|()| self.report_in_left_out(body));
        self.search_walks = walks;
        searched
    }

    /// The header and parameters of `declaration` in
    /// [`report_in_left_out_function`](Self::report_in_left_out_function).
    fn report_in_header(&mut self, declaration: Node) -> Step<()> {
        let ast = self.ast;
        if !self.header_but_modifiers_is_lowerable(declaration) {
            return self.report_unlowered(declaration, &super::kind_phrase(declaration.kind(ast)));
        }
        if !self.only_exported(declaration) {
            return self.report_once(declaration, |lowerer| lowerer.refuse_modifiers(declaration));
        }
        for parameter in declaration.parameters(ast).iter() {
            self.report_unlowered_parameter(parameter)?;
        }
        Ok(())
    }

    /// Reports the parameter `parameter` of a function's header that a
    /// search meets, where the walk refuses it for its syntax: a `this`
    /// parameter as O-60 rejects it (`receivers`), any other of a form the
    /// lowering does not take by its kind, where no error of the pin's at a
    /// modifier covers it.
    pub(super) fn report_unlowered_parameter(&mut self, parameter: Node) -> Step<()> {
        let ast = self.ast;
        if crate::ast::is_this_parameter(ast, parameter) {
            return self.report_this_parameter(parameter);
        }
        if !parameter_is_lowerable(ast, parameter) && !self.is_modifier_reported(parameter)? {
            self.report_unlowered(parameter, &super::kind_phrase(parameter.kind(ast)))?;
        }
        Ok(())
    }

    /// [`report_unlowered_in`](Self::report_unlowered_in) of a statement
    /// left out at the top level, whose failure stops the lowering.
    fn report_in_left_out(&mut self, statement: Node) -> Result<(), CompilerFailure> {
        match self.report_unlowered_in(statement) {
            Ok(()) => Ok(()),
            Err(Stop::Failed(failure)) => Err(failure),
            // A defence: the search refuses nothing.
            Err(Stop::Refused | Stop::Covered) => Err(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: the search of a statement left out was refused".to_string(),
            }),
        }
    }

    /// The lowering's last error so far.
    pub(super) fn last_refusal(&self) -> Option<&Diagnostic> {
        self.refusals.last()
    }

    /// The lowering's errors so far, by their spans.
    fn sorted_refusals(&mut self) -> Vec<Diagnostic> {
        let mut refusals = std::mem::take(&mut self.refusals);
        // The errors of the copies of statics (`static_copies`), each where
        // no error is yet at its place: a copy repeats its member's body.
        let mut places: FxHashSet<Span> = refusals.iter().map(|refusal| refusal.span).collect();
        for refusal in std::mem::take(&mut self.copy_refusals) {
            if places.insert(refusal.span) {
                refusals.push(refusal);
            }
        }
        // Each within a use that no build links, whose refusal is its one
        // error (`hidden_uses`), a copy's too.
        let mut refusals = self.without_refusals_in_hidden_uses(refusals);
        // (By file first: a package's modules' places are apart.)
        refusals.sort_by_key(|diagnostic| span_key(diagnostic.span));
        // Each once at its place: a walk past a stop (a body after its
        // header's, `parameters`' `PastStop`; a statement's search past a
        // rooted use) and the search of what it stopped may meet one
        // construct both.
        let mut seen: FxHashSet<((u32, u32, u32), String)> = FxHashSet::default();
        refusals.retain(|refusal| seen.insert((span_key(refusal.span), refusal.message.clone())));
        refusals
    }
}

impl<'l, 'a> Lowerer<'l, 'a> {
    /// The function of the tree of a virtual package's function read as a
    /// value, `value`, kept until a placeholder takes back the walk that
    /// reads it.
    pub(super) fn keep_virtual_value(&mut self, value: super::function_values::VirtualValue<'l>) {
        self.virtual_value_names.insert(value.mangled.clone());
        self.virtual_values.push(value);
        self.kept.push(Kept::VirtualValue);
    }

    /// The walk of the modules `modules`, at its start.
    pub(super) fn new(
        ast: &'a Ast,
        checker: &'l mut Checker<'a>,
        files: &'l Files<'l>,
        library: Library<'l>,
        modules: &'l ModuleSet,
        covering: Covering,
    ) -> Self {
        let package = modules.package_name();
        Lowerer {
            ast,
            checker,
            files,
            library,
            modules,
            package,
            covering,
            typed_ast: TypedAst::with_package(package),
            surfaces: Vec::new(),
            evaluations: FxHashMap::default(),
            import_evaluations: super::evaluations::ImportEvaluations::default(),
            surface_interfaces: FxHashSet::default(),
            inherited_statics: super::inherited_statics::Listings::default(),
            listing_plan: super::inherited_statics::ListingPlan::default(),
            hidden_uses: Vec::new(),
            hidden_refusals: Vec::new(),
            refusals: Vec::new(),
            rejected_static_setters: FxHashMap::default(),
            spread_names: crate::absent_member_rules::SpreadNames::default(),
            bindings: FxHashMap::default(),
            refused: FxHashSet::default(),
            refused_function_types: FxHashMap::default(),
            widened_slots: FxHashSet::default(),
            based_rests: FxHashSet::default(),
            generic_functions: FxHashMap::default(),
            tuple_rest_functions: FxHashMap::default(),
            generic_valued_functions: FxHashMap::default(),
            externals: Externals::default(),
            intrinsic_values: Vec::new(),
            virtual_values: Vec::new(),
            virtual_value_names: BTreeSet::new(),
            declared_values: FxHashMap::default(),
            left_out_main: false,
            kept: Vec::new(),
            shaped: BTreeSet::new(),
            shape_types: Vec::new(),
            interfaces: super::interfaces::InterfaceTests::default(),
            depth: 0,
            deepest: 0,
            in_function: false,
            jumps: None,
            flag_names: FxHashMap::default(),
            clause_scopes: super::switches::ClauseScopes::default(),
            guards: super::guarded::Guards::default(),
            declared_enum_parts: FxHashSet::default(),
            unlowered_reported: FxHashSet::default(),
            search_walks: true,
            unread: Vec::new(),
            typed_out_elements: FxHashSet::default(),
            class_expressions_met: Vec::new(),
            class_expressions_seen: FxHashSet::default(),
            classes_met_by_types: 0,
            class_expressions_walked: FxHashSet::default(),
            operand_covers: FxHashMap::default(),
            lowered_types: FxHashMap::default(),
            mapped_intersections: FxHashMap::default(),
            mapped_parts: FxHashMap::default(),
            open_intersections: FxHashMap::default(),
            levels_around: 0,
            signatures_around: 0,
            members_only: false,
            known_declarations: super::known_members::KnownDeclarations::default(),
            variadic_uses: super::variadic_uses::VariadicUses::default(),
            generic_function_types: FxHashSet::default(),
            callee_instances: FxHashMap::default(),
            packed_argument_slots: FxHashMap::default(),
            retyped: FxHashMap::default(),
            cast_calls: FxHashMap::default(),
            in_static_member: false,
            untested_parts: std::collections::BTreeMap::new(),
            schema_problems: FxHashMap::default(),
            compared_parameters: std::collections::BTreeMap::new(),
            deferred_conversions: FxHashSet::default(),
            ruled_sets: Vec::new(),
            call_view: None,
            lowered_labels: FxHashMap::default(),
            tested_types: std::collections::BTreeMap::new(),
            unfollowed_tests: std::collections::BTreeSet::new(),
            type_texts: FxHashMap::default(),
            recursive_aliases: FxHashMap::default(),
            unsupplied_names: FxHashMap::default(),
            printed_types: 0,
            token_starts: PositionMemo::default(),
            first_bindings: FxHashMap::default(),
            rooted_elsewhere: 0,
            synthesized: Vec::new(),
            synthesized_names: FxHashMap::default(),
            unsettled: Vec::new(),
            synthesized_by_type: FxHashMap::default(),
            synthesized_by_names: FxHashMap::default(),
            renamed_type_parameters: FxHashMap::default(),
            instance_mapping: Vec::new(),
            instance_mapper: None,
            bound_instance_mappers: FxHashMap::default(),
            free_contextual_calls: FxHashMap::default(),
            held_walks: crate::generic_conversions::higher_order::HeldWalks::default(),
            instantiated_calls: FxHashSet::default(),
            generic_parameter_names: FxHashMap::default(),
            argument_positions: crate::generic_conversions::ArgumentPositions::default(),
            rule_memo: crate::generic_conversions::WalkMemo::of_the_lowering(),
            held_memo: crate::generic_conversions::WalkMemo::of_held_values(),
            binder_names: FxHashMap::default(),
            states_implied_constraints: true,
            implied_constraint_nodes: 0,
            binders: FxHashMap::default(),
            script_type_parameters: std::cell::OnceCell::new(),
            generated_names: FxHashSet::default(),
            next_name_suffix: FxHashMap::default(),
            inherited_names: FxHashSet::default(),
            aliases_naming_themselves: FxHashMap::default(),
            narrowing: super::narrowing::Narrowing::default(),
            dispatch_state: super::dispatch::DispatchState::default(),
            held_operands: Vec::new(),
            chains: super::chains::ChainState::default(),
            closure_state: super::closures::ClosureState::default(),
            current_function: None,
            class_context: None,
            in_constructor: false,
            class_this_types: FxHashMap::default(),
            unreached_this: FxHashMap::default(),
            unreached_members: FxHashMap::default(),
            unreached_pattern_values: FxHashSet::default(),
            unreached_held: FxHashMap::default(),
            getter_reads: FxHashMap::default(),
            ruled_out: super::ruled_out::RuledOut::default(),
            utility_views: FxHashMap::default(),
            named_member_views: FxHashSet::default(),
            object_member_views: FxHashMap::default(),
            written_static_methods: None,
            script_subclasses: FxHashMap::default(),
            static_methods_reading_this: FxHashMap::default(),
            copied_declarations: FxHashSet::default(),
            sharing: super::shared_arguments::Sharing::default(),
            auto_accessor_storages: FxHashMap::default(),
            private_declarations: FxHashMap::default(),
            copy_refusals: Vec::new(),
            missing_facts: super::missing_reads::MissingFacts::default(),
            held_reads: super::held_elements::HeldReads::default(),
            on_prototypes: FxHashMap::default(),
            stored_reads: super::stored_reads::StoredReads::default(),
            early_reads: FxHashMap::default(),
            pattern_targets: FxHashMap::default(),
            static_receivers: FxHashMap::default(),
            building: None,
            left_to_aliases: Vec::new(),
            unkept_outside: FxHashMap::default(),
            leave_to_aliases: true,
            alias_causes: super::alias_roots::AliasCauses::default(),
            rooted_search: super::expressions::RootedSearch::default(),
            mixed: super::covering::Mixed::default(),
            walked_bodies: FxHashSet::default(),
            searched_functions: FxHashSet::default(),
            classes_past_stop: FxHashMap::default(),
            past_class: None,
            outer_guarded: false,
            use_heads: FxHashMap::default(),
            guarding: FxHashSet::default(),
            #[cfg(test)]
            any_type_parameter: false,
        }
    }

    /// What the errors cover, beside the checker a walk of its own asks.
    pub(super) fn covering_and_checker(&mut self) -> (&Covering, &mut Checker<'a>) {
        (&self.covering, &mut *self.checker)
    }
}

impl Lowerer<'_, '_> {
    /// Every top-level function is in scope everywhere in the script,
    /// whatever its place. A function whose signature the subset cannot
    /// express still binds its name, so a read or call of it is no new
    /// error (its declaration's is the root); its STC0025 error comes when
    /// it is lowered.
    fn declare_functions(&mut self) -> Result<(), CompilerFailure> {
        let roots: Vec<Node> = self.modules.roots().collect();
        for root in roots {
            self.declare_functions_of(root)?;
        }
        Ok(())
    }

    /// [`Self::declare_functions`] of the module `root`, whose scope is its
    /// own.
    fn declare_functions_of(&mut self, root: Node) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        // The names the top-level `let`s and `const`s declare, which are
        // lowered first and so keep the name a function shares with one
        // (TS2300; INT-026).
        let mut variables: FxHashSet<String> = FxHashSet::default();
        for statement in root.statements(ast).iter() {
            if statement.kind(ast) == SyntaxKind::VariableStatement {
                // (Each name of a pattern too, `patterns`.)
                let list = statement.declaration_list(ast);
                for declaration in super::patterns::named_declarations(ast, list) {
                    variables.insert(literal_text(declaration.name(ast).text(ast)));
                }
            }
        }
        // Each function name's symbol, and whether a declaration of it so
        // far has a body (an implementation, not an overload's signature).
        let mut functions: FxHashMap<String, (SymbolId, bool)> = FxHashMap::default();
        for statement in root.statements(ast).iter() {
            if statement.kind(ast) != SyntaxKind::FunctionDeclaration {
                continue;
            }
            let name = statement.name(ast);
            if name.is_nil() {
                // A default export of no name (`export default function ()
                // {}`), O-74's refusal (`lower_function`): its import's
                // reads are rooted at it.
                if statement
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::DEFAULT)
                {
                    let symbol = self.checker.get_symbol_of_declaration(statement);
                    if symbol.is_some() {
                        self.refused.insert(symbol);
                    }
                }
                continue;
            }
            let symbol = self.checker.get_symbol_of_declaration(statement);
            let text = literal_text(name.text(ast));
            let mangled = self.modules.top_symbol(root, &text);
            self.charge_bytes(bytes_of_declared(&mangled));
            if self.checker.out_of_work() {
                return Err(super::kept_memory::failure_of_budget(ast));
            }
            self.bindings.insert(symbol, Binding::Function(mangled));
            // A function whose name a variable or a function of another
            // symbol takes is left out (`lower_function`): its calls are
            // refused, with the redeclaration as the root.
            // A second implementation of one symbol (TS2393) registers
            // nothing: the first is the tree's, and calls name it. One
            // after an overload's signatures registers as the first.
            let has_body = statement.body(ast).is_some();
            if let Some((first, implemented)) = functions.get(&text).copied() {
                if first != symbol {
                    self.refused.insert(symbol);
                    continue;
                }
                if implemented {
                    continue;
                }
            }
            functions.insert(text.clone(), (symbol, has_body));
            if variables.contains(&text) {
                self.refused.insert(symbol);
                continue;
            }
            // A function `lower_function` refuses is no function of the
            // tree, whose reads and calls are refused with its error as
            // the root: each of its refusals is foreseen here.
            let Some((params, ret)) = self.lowerable_signature(statement)? else {
                self.refused.insert(symbol);
                continue;
            };
            let type_parameters = statement.type_parameters(ast);
            let tuple_rest = params
                .last()
                .is_some_and(|rest| matches!(rest.peel(), Type::Tuple(_)));
            let generic_valued =
                ret.is_generic_function() || params.iter().any(Type::is_generic_function);
            if !type_parameters.is_empty() || tuple_rest || generic_valued {
                let forms: Vec<super::parameters::Form> = statement
                    .parameters(ast)
                    .iter()
                    .filter_map(|parameter| super::parameters::parameter_form(ast, parameter))
                    .collect();
                let has_rest = super::parameters::has_rest(&forms);
                let signature = Rc::new(GenericSignature {
                    type_parameters: type_parameters.len(),
                    params,
                    optional: super::parameters::omittable_count(&forms),
                    has_rest,
                    ret,
                });
                if !type_parameters.is_empty() {
                    self.generic_functions.insert(symbol, signature);
                } else if tuple_rest && has_rest {
                    self.tuple_rest_functions.insert(symbol, signature);
                } else if generic_valued {
                    self.generic_valued_functions.insert(symbol, signature);
                }
            }
            // The function's own type, which its reads have, outside the
            // subset though its signature's types are in it.
            let own = self.checker.get_type_of_symbol(symbol);
            if let Some(refusal) = self.own_type_refusal(own) {
                self.refused.insert(symbol);
                self.refused_function_types.insert(symbol, refusal);
            }
        }
        Ok(())
    }

    /// Whether the refused declaration `symbol` is refused for a use rooted
    /// at a refused alias, or a header's part an error covers, and nothing
    /// of its own (I-529, I-534): a statement's declarator, a parameter, a
    /// nested function or a closure's own name so refused
    /// (`RootedSearch::note_declarations`), or a
    /// top-level function whose signature has no lowering only for such
    /// parts ([`Self::is_rooted_function`], asked once: its calls may be
    /// lowered before it is). A read of one is such a use too, which the
    /// fixed program lowers.
    pub(super) fn is_rooted_declaration(&mut self, symbol: SymbolId) -> Step<bool> {
        if self.rooted_search.is_rooted_declaration(symbol) {
            return Ok(true);
        }
        if !matches!(self.bindings.get(&symbol), Some(Binding::Function(_))) {
            return Ok(false);
        }
        if let Some(rooted) = self.rooted_search.rooted_function(symbol) {
            return Ok(rooted);
        }
        // (Not one with properties, O-84: that refusal is its own, which
        // the fixed program reports, `lower_function`.)
        let own = self.checker.get_type_of_symbol(symbol);
        let declaration = self.checker.sym(symbol).value_declaration;
        let rooted = declaration.is_some()
            && declaration.kind(self.ast) == SyntaxKind::FunctionDeclaration
            && !self.has_function_properties(own)
            && self.is_rooted_function(declaration)?;
        self.rooted_search.note_function(symbol, rooted);
        Ok(rooted)
    }

    /// Whether the signature of the top-level function `declaration` has no
    /// lowering for parts rooted at a refused alias, or refused for an
    /// error that covers them (I-551), alone: of a header of the subset,
    /// each of its parameters' and its result's types lowered or so
    /// refused, and one so refused (`lower_function` stops at that part,
    /// with no error of its own), its type parameters' bounds and defaults, and the type its
    /// predicate asserts, too.
    fn is_rooted_function(&mut self, declaration: Node) -> Step<bool> {
        let ast = self.ast;
        if !self.header_is_lowerable(declaration) {
            return Ok(false);
        }
        let mut parts = Vec::new();
        for type_parameter in declaration.type_parameters(ast).iter() {
            // (Its bound and its default, CD-036.)
            for written in [
                present(type_parameter.constraint(ast)),
                present(type_parameter.default_type(ast)),
            ]
            .into_iter()
            .flatten()
            {
                let t = self.checker.get_type_from_type_node(written);
                parts.push((t, written));
            }
        }
        for parameter in declaration.parameters(ast).iter() {
            if !parameter_is_lowerable(ast, parameter) {
                return Ok(false);
            }
            let symbol = self.checker.get_symbol_of_declaration(parameter);
            let declared = self.checker.get_type_of_symbol(symbol);
            parts.push((declared, present(parameter.type_(ast)).unwrap_or(parameter)));
        }
        let signature = self.checker.get_signature_from_declaration(declaration);
        let site = return_site(ast, declaration).unwrap_or(declaration);
        // (A type guard's, or an assertion's, asserted type is a part, at
        // the predicate written, I-551; a malformed one is the pin's error.)
        match self.signature_predicate(signature) {
            SignaturePredicate::Absent => {}
            SignaturePredicate::OfParameter { asserted, .. }
            | SignaturePredicate::OfThis { asserted, .. } => {
                parts.extend(asserted.map(|asserted| (asserted, site)));
            }
            SignaturePredicate::Malformed => return Ok(false),
        }
        let result = self.result_type(declaration);
        parts.push((result, site));
        // (A type limit fails at its part, as `lowerable_signature`'s and
        // the fixed program's lowering of it do.)
        let mut rooted = false;
        for (t, at) in parts {
            match self.lower_type(t) {
                Ok(Some(_)) => {}
                Ok(None) => {
                    let outside = self.outside(t);
                    if !self.is_rooted_type(t, outside, at) && !self.covers_type_refusal(at, t)? {
                        return Ok(false);
                    }
                    rooted = true;
                }
                Err(exceeded) => {
                    let span = self.span(at)?;
                    return Err(Stop::Failed(exceeded.into_failure(Some(span))));
                }
            }
        }
        Ok(rooted)
    }

    /// The parameters' and the result's types of the function
    /// `declaration` when its signature is in the subset, deciding nothing
    /// else and reporting nothing: its types are lowered (and kept) here,
    /// and a type limit fails at its annotation.
    fn lowerable_signature(
        &mut self,
        declaration: Node,
    ) -> Result<Option<(Vec<Type>, Type)>, CompilerFailure> {
        let ast = self.ast;
        let parameters = declaration.parameters(ast);
        if !self.header_is_lowerable(declaration)
            || !parameters
                .iter()
                .all(|parameter| parameter_is_lowerable(ast, parameter))
        {
            return Ok(None);
        }
        let mut lowerable = true;
        for type_parameter in declaration.type_parameters(ast).iter() {
            // (Its bound and its default, CD-036.)
            for written in [
                present(type_parameter.constraint(ast)),
                present(type_parameter.default_type(ast)),
            ]
            .into_iter()
            .flatten()
            {
                let t = self.checker.get_type_from_type_node(written);
                // Lowered here for its type limit, which fails at the
                // bound or the default. One outside the subset is refused
                // where the function is lowered.
                if self
                    .signature_type(t, type_parameter, Some(written))?
                    .is_none()
                {
                    lowerable = false;
                }
            }
        }
        let mut params = Vec::with_capacity(parameters.len());
        let count = parameters.len();
        for (index, parameter) in parameters.iter().enumerate() {
            let last = index.saturating_add(1) == count;
            let symbol = self.checker.get_symbol_of_declaration(parameter);
            let declared = self.slot_type(symbol);
            match self.signature_value_type(declared, parameter, present(parameter.type_(ast)))? {
                // Its slot (`parameters`): with `undefined` where a call
                // may leave it out. A rest parameter whose type is no array
                // the callee sees is refused where the function is lowered
                // (`lower_parameter_header`).
                Some(ty) => {
                    let form = super::parameters::parameter_form(ast, parameter);
                    let rest = form == Some(super::parameters::Form::Rest);
                    let initialized = parameter.initializer(ast).is_some();
                    if rest && (!last || initialized || !self.is_rest_slot_of(declared, &ty)) {
                        lowerable = false;
                    }
                    let omittable = form.is_some_and(super::parameters::Form::is_omittable);
                    params.push(submilli_front_end::ObjectField::widen_optional(
                        omittable, ty,
                    ));
                }
                None => lowerable = false,
            }
        }
        let signature = self.checker.get_signature_from_declaration(declaration);
        let return_type = self.result_type(declaration);
        let ret =
            self.signature_value_type(return_type, declaration, return_site(ast, declaration))?;
        // The type a guard or an assertion asserts, as `function_predicate`
        // lowers it.
        match self.signature_predicate(signature) {
            SignaturePredicate::Absent
            | SignaturePredicate::OfParameter { asserted: None, .. }
            | SignaturePredicate::OfThis { asserted: None, .. } => {}
            SignaturePredicate::OfParameter {
                asserted: Some(asserted),
                ..
            }
            | SignaturePredicate::OfThis {
                asserted: Some(asserted),
                ..
            } => {
                if self
                    .signature_type(asserted, declaration, return_site(ast, declaration))?
                    .is_none()
                {
                    lowerable = false;
                }
            }
            SignaturePredicate::Malformed => lowerable = false,
        }
        Ok(match ret {
            Some(ret) if lowerable => Some((params, ret)),
            _ => None,
        })
    }

    /// The predicate of the function `declaration` (a function of the top
    /// level or of a block, an arrow function or a function expression),
    /// of the signature `signature`: a type guard's or an assertion's
    /// (CD-012), written or inferred by TypeScript (`(x) => x === 2`),
    /// whose asserted type is located at `site`, of a parameter or of
    /// `this` (`function f(x: unknown): this is string`, which TypeScript
    /// takes on any function; CD-037, D-751). One that names
    /// no parameter is the pin's error (TS1225) at the
    /// predicate: the type is refused there, under that error, which
    /// covers the refusal (no error of the lowering's beside it,
    /// INT-026). Such a function is no function of the tree,
    /// and its reads and calls have that refusal as their root.
    pub(super) fn function_predicate(
        &mut self,
        declaration: Node,
        signature: crate::prelude::SignatureId,
        site: Option<Node>,
        (at, own): (Node, TypeId),
    ) -> Step<Option<TypePredicate>> {
        let (kind, (subject, parameter_index), asserted) = match self.signature_predicate(signature)
        {
            SignaturePredicate::Absent => return Ok(None),
            SignaturePredicate::Malformed => {
                return Err(self.refuse_type(site.unwrap_or(at), own));
            }
            SignaturePredicate::OfParameter {
                kind,
                parameter_index,
                asserted,
            } => (
                kind,
                (PredicateSubject::Parameter, parameter_index),
                asserted,
            ),
            SignaturePredicate::OfThis { kind, asserted } => {
                (kind, (PredicateSubject::This, 0), asserted)
            }
        };
        let asserted_type = match asserted {
            Some(asserted) => self.lower_annotated_type_at(asserted, declaration, site)?,
            None => Type::Unknown,
        };
        Ok(Some(TypePredicate {
            parameter_index,
            asserted_type,
            kind,
            subject,
        }))
    }

    /// Why `own`, the type of the function `declaration` whose signature is
    /// in the subset, is not a function type the subset has, if it is not:
    /// it has a property (an expando, `f.x = 1`). Decided from its shape,
    /// never by lowering it: its size is met where it is read.
    fn own_type_refusal(&mut self, own: TypeId) -> Option<OwnType> {
        if !self.checker.get_properties_of_type(own).is_empty() {
            return Some(OwnType::Outside(own));
        }
        None
    }

    /// `t`, a type of a signature written at `annotation` of `node`,
    /// lowered when it is in the subset; its type limit fails there.
    fn signature_type(
        &mut self,
        t: TypeId,
        node: Node,
        annotation: Option<Node>,
    ) -> Result<Option<Type>, CompilerFailure> {
        let lowered = self.lower_type(t);
        self.signature_type_located((t, lowered), node, annotation)
    }

    /// [`signature_type`](Self::signature_type) of the type of a
    /// parameter or a result (a generic function type is written there,
    /// INT-038, as anywhere since INT-049).
    fn signature_value_type(
        &mut self,
        t: TypeId,
        node: Node,
        annotation: Option<Node>,
    ) -> Result<Option<Type>, CompilerFailure> {
        let lowered = self.lower_type(t);
        self.signature_type_located((t, lowered), node, annotation)
    }

    /// `lowered`, with its type limit failing at `annotation` of `node`;
    /// none where the I-536 gate refuses the annotation or an error type hides
    /// a part of its own ([`Self::hides_own_part`]), as
    /// `lower_annotated_type_at` does where `lower_function` lowers it.
    fn signature_type_located(
        &mut self,
        (t, lowered): (TypeId, Result<Option<Type>, super::types::TypeLimit>),
        node: Node,
        annotation: Option<Node>,
    ) -> Result<Option<Type>, CompilerFailure> {
        match lowered {
            Ok(Some(_))
                if annotation.is_some_and(|written| self.is_decided_by_refused_alias(written)) =>
            {
                Ok(None)
            }
            Ok(Some(_)) if self.hides_own_part(t, annotation.unwrap_or(node))? => Ok(None),
            Ok(lowered) => Ok(lowered),
            Err(exceeded) => {
                let at = annotation.unwrap_or(node);
                let span = self.node_span(at)?;
                Err(exceeded.into_failure(Some(span)))
            }
        }
    }

    /// Whether the function `declaration` has a name, a body, no modifier
    /// but `export` alone at the top level (`exports::only_exported`) and
    /// no `*`, and each of its type parameters is a name. (The
    /// `*` is a defence: a generator does not check without the iterator
    /// types the prelude lacks.)
    fn header_is_lowerable(&self, declaration: Node) -> bool {
        self.only_exported(declaration) && self.header_but_modifiers_is_lowerable(declaration)
    }

    /// [`Self::header_is_lowerable`] but for its modifiers, which are
    /// refused apart (`refuse_modifiers`) once the rest of the header is
    /// lowerable.
    fn header_but_modifiers_is_lowerable(&self, declaration: Node) -> bool {
        let ast = self.ast;
        // A defence: a function declaration has a name at the top level.
        // (One of no body is `declare`'s, a modifier refused apart.)
        let ambient = declaration
            .modifier_flags(ast)
            .intersects(ModifierFlags::AMBIENT);
        declaration.name(ast).is_some()
            && (declaration.body(ast).is_some() || ambient)
            && declaration.asterisk_token(ast).is_nil()
            && declaration
                .type_parameters(ast)
                .iter()
                .all(|parameter| type_parameter_is_lowerable(ast, parameter))
    }

    /// Runs `step`; a refused or covered construct lets the walk go on.
    fn go_on(&mut self, step: impl FnOnce(&mut Self) -> Step<()>) -> Result<(), CompilerFailure> {
        match step(self) {
            Ok(()) | Err(Stop::Refused | Stop::Covered) => Ok(()),
            Err(Stop::Failed(failure)) => Err(failure),
        }
    }

    /// One statement of the script's top level, but a function.
    fn lower_top_level(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        match statement.kind(ast) {
            SyntaxKind::VariableStatement => self.lower_globals(statement),
            SyntaxKind::ImportDeclaration => self.lower_import(statement),
            SyntaxKind::ExportDeclaration => self.lower_export_declaration(statement),
            SyntaxKind::ExportAssignment => self.lower_export_assignment(statement),
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => self.lower_type_declaration(statement),
            SyntaxKind::ClassDeclaration => self.lower_class_statement(statement),
            _ => {
                for lowered in self.lower_statement(statement)? {
                    self.typed_ast.top_level_statements.push(lowered);
                }
                Ok(())
            }
        }
    }

    /// A top-level function declaration.
    fn lower_function(&mut self, declaration: Node) -> Step<TypedFunction> {
        let ast = self.ast;
        let name = declaration.name(ast);
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        // A second declaration of a name the tree has, first, so that it is
        // left out whatever else it holds (no refusal of its own beside the
        // redeclaration).
        if let Some(Binding::Function(mangled)) = self.bindings.get(&symbol)
            && let Some(first) = self.declared_values.get(mangled).copied()
        {
            return Err(self.redeclared(name, first));
        }
        self.refuse_default_export_of(declaration)?;
        if !self.header_but_modifiers_is_lowerable(declaration) {
            return Err(self.refuse_syntax_kind(declaration));
        }
        if !self.only_exported(declaration) {
            return Err(self.refuse_modifiers(declaration));
        }
        match self.refused_function_types.get(&symbol).copied() {
            // A function with properties (O-84, `refused`), a symbol's key
            // among them.
            Some(OwnType::Outside(own)) => {
                return Err(self.refuse_function_with_properties(name, own));
            }
            None => {}
        }
        let Some(Binding::Function(mangled)) = self.bindings.get(&symbol).cloned() else {
            return Err(self.refuse_kind(declaration));
        };
        // A second declaration of a name is the pin's error at it (TS2393,
        // TS2300): the first is the tree's, and calls of this one were
        // refused (`declare_functions`) or name the first.
        if let Some(first) = self.declare_value(&mangled, name)? {
            return Err(self.redeclared(name, first));
        }
        // One whose signature has no lowering only for parts rooted at a
        // refused alias (`declare_functions` asks no own type of it) is
        // refused for its properties (O-84) as the fixed program refuses
        // it, at its name, before its header (I-540).
        let own = self.checker.get_type_of_symbol(symbol);
        if self.refused.contains(&symbol)
            && self.has_function_properties(own)
            && self.is_rooted_function(declaration)?
        {
            return Err(self.refuse_function_with_properties(name, own));
        }
        let signature = self.checker.get_signature_from_declaration(declaration);
        // (A bound an error covers, or one rooted at a refused alias, stops
        // the function past the rest of its header and its body, I-540.)
        let (generics, past) = self
            .header_type_parameters(declaration, super::parameters::TypeParameterNaming::Written)?;
        // The parameters' scope, around the body's.
        self.enter_scope();
        let lowered = self.lower_signature_and_body(declaration, signature, past);
        self.leave_scope();
        let (params, return_type, type_predicate, body) = lowered?;
        Ok(TypedFunction {
            name: self.ident(name)?,
            mangled_name: mangled,
            generics,
            params,
            return_type,
            type_predicate,
            body,
            doc: self.doc_of(declaration)?,
            span: self.span(declaration)?,
        })
    }

    /// The parameters, the result's type and the body of the top-level
    /// function `declaration`, of the signature `signature`. The body opens
    /// with the initializations of its parameters where one is defaulted
    /// (`parameters`). `past` is the stop of its type parameters' bounds
    /// (`header_type_parameters`).
    fn lower_signature_and_body(
        &mut self,
        declaration: Node,
        signature: crate::prelude::SignatureId,
        past: Option<PastStop>,
    ) -> Step<(Vec<TypedParam>, Type, Option<TypePredicate>, StmtId)> {
        let ast = self.ast;
        let body = declaration.body(ast);
        // A part an error covers, or one rooted at a refused alias, stops
        // the function, but after the rest of its header and its body are
        // walked for refusals of their own (`x = f(1)` beside a result of
        // `symbol`, `const a = []` beside a result of the error's `any`,
        // I-524; a body after such a parameter, I-529, I-534): what is
        // refused there stays once the error is fixed, or the alias is.
        let HeaderParameters {
            lowered: headers,
            stopped,
            stop: mut past,
        } = self.lower_header_parameters(declaration, past)?;
        let params = self.bind_parameters(&headers)?;
        self.set_aside_parameters(&stopped)?;
        let return_type = self.result_type(declaration);
        let mark = self.part_mark();
        let return_type = match self.lower_annotated_type_at(
            return_type,
            declaration,
            return_site(ast, declaration),
        ) {
            Ok(lowered) => lowered,
            Err(stop) => {
                past = Some(self.past_stop(past, stop, mark)?);
                Type::Error
            }
        };
        self.collect_shapes(&return_type);
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let own = self.checker.get_type_of_symbol(symbol);
        let type_predicate = self.function_predicate(
            declaration,
            signature,
            return_site(ast, declaration),
            (declaration.name(ast), own),
        )?;
        self.in_function = true;
        self.current_function = Some(declaration);
        let lowered_body = self.lower_function_body(&headers, body);
        self.in_function = false;
        self.current_function = None;
        if let Some(past) = past {
            // (Walked whole: what it refuses is reported; the search of a
            // covered function's syntax follows, `report_in_left_out_function`.)
            if let Err(Stop::Failed(failure)) = lowered_body {
                return Err(Stop::Failed(failure));
            }
            return Err(past.stop());
        }
        let lowered_body = lowered_body?;
        Ok((params, return_type, type_predicate, lowered_body))
    }

    /// The block `body` of a function of the parameters `params`, bound: a
    /// level of the typed tree, and a level below the block that opens
    /// with the parameters' initializations where there are any.
    pub(super) fn lower_function_body(
        &mut self,
        params: &[super::parameters::Parameter],
        body: Node,
    ) -> Step<StmtId> {
        self.enter(body)?;
        let lowered = self.lower_parameter_prologue(params).and_then(|prologue| {
            if prologue.is_empty() {
                return self.lower_block(body);
            }
            let block = self.below(body, 1, |lowerer| lowerer.lower_block(body))?;
            self.wrap_in_prologue(prologue, block, body)
        });
        self.leave();
        lowered
    }

    /// A top-level `let` or `const` statement: each declarator a global, its
    /// initializer an `AssignGlobal` of the top-level statements.
    fn lower_globals(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let list = statement.declaration_list(ast);
        let kind = binding_kind(ast, list).ok_or_else(|| self.refuse_syntax_kind(statement))?;
        if !self.only_exported(statement) {
            return Err(self.refuse_modifiers(statement));
        }
        // All or nothing: the statement's globals reach the tree once every
        // declarator is lowered, so a refused or covered one leaves its
        // statement a placeholder alone (INT-026). A declarator reads the
        // ones before it through their bindings, taken back on a stop.
        let mut globals = Vec::new();
        let mut bound: Vec<(SymbolId, MangledName)> = Vec::new();
        let lowered = self.lower_global_declarators(list, kind, &mut globals, &mut bound);
        if let Err(stop) = lowered {
            for (symbol, mangled) in bound {
                self.bindings.remove(&symbol);
                self.declared_values.remove(&mangled);
            }
            return Err(stop);
        }
        for (global, assignment) in globals {
            // (A pattern's statement of no global, its iteration's step,
            // is a top-level statement in its place, `pattern_steps`.)
            let Some(global) = global else {
                self.typed_ast.top_level_statements.push(assignment);
                continue;
            };
            // (A pattern's temporary is a `const`, `patterns`.)
            if global.kind == GlobalKind::Let {
                self.typed_ast
                    .rebindable_globals
                    .insert(global.mangled_name.clone(), global.name.name.clone());
            }
            self.add_global(global);
            self.typed_ast.top_level_statements.push(assignment);
        }
        Ok(())
    }

    /// The declarators of the top-level list `list` of `kind`: each its
    /// global and its `AssignGlobal`, in `globals`, bound as it is lowered
    /// (each binding in `bound`).
    fn lower_global_declarators(
        &mut self,
        list: Node,
        kind: GlobalKind,
        globals: &mut Vec<(Option<TypedGlobal>, StmtId)>,
        bound: &mut Vec<(SymbolId, MangledName)>,
    ) -> Step<()> {
        let ast = self.ast;
        for declaration in list.declarations(ast).nodes(ast).iter() {
            // A pattern's statements take its value apart (`patterns`),
            // each a level of the typed tree.
            if super::patterns::is_pattern(ast, declaration.name(ast)) {
                self.enter(declaration)?;
                let mut into = super::patterns::Declared::Globals {
                    kind,
                    globals,
                    bound,
                };
                let lowered = self.lower_pattern_declaration(declaration, &mut into);
                self.leave();
                lowered?;
                continue;
            }
            // The `AssignGlobal` is a level of the typed tree.
            self.enter(declaration)?;
            let lowered = self.lower_declarator(declaration);
            self.leave();
            let (name, symbol, ty, value) = lowered?;
            let span = self.span(declaration)?;
            let name_node = declaration.name(ast);
            let mangled = self.declare_global(
                kind,
                (name, Some((symbol, name_node))),
                (ty, value),
                span,
                globals,
            )?;
            bound.push((symbol, mangled));
        }
        Ok(())
    }

    /// The global `name` of `kind` and the type `ty`, which the top-level
    /// statement `AssignGlobal` gives `value`, in `globals`: of the source's
    /// name `symbol` (at its node), bound from here on, or of a temporary
    /// (a pattern's, `patterns`). Gives its mangled name.
    pub(super) fn declare_global(
        &mut self,
        kind: GlobalKind,
        (name, symbol): (Ident, Option<(SymbolId, Node)>),
        (ty, value): (Type, ExprId),
        span: Span,
        globals: &mut Vec<(Option<TypedGlobal>, StmtId)>,
    ) -> Step<MangledName> {
        self.collect_shapes(&ty);
        // (A temporary's name is of the module its span is in.)
        let mangled = self.modules.top_symbol_in_file(name.span.file, &name.name);
        self.charge_bytes(bytes_of(&ty).saturating_add(bytes_of_declared(&mangled)));
        // A second declaration of a name is the pin's error at it
        // (TS2451, TS2300): the first is the tree's.
        if let Some((_, name_node)) = symbol
            && let Some(first) = self.declare_value(&mangled, name_node)?
        {
            return Err(self.redeclared(name_node, first));
        }
        let doc = match symbol {
            Some((_, name_node)) => self.binding_doc(name_node.parent(self.ast))?,
            None => None,
        };
        let global = TypedGlobal {
            name: name.clone(),
            mangled_name: mangled.clone(),
            ty: ty.clone(),
            kind,
            doc,
            span,
        };
        let assignment = self.push_stmt(
            TypedStmtKind::AssignGlobal {
                ident: name,
                mangled: mangled.clone(),
                target_ty: ty.clone(),
                value,
            },
            span,
        )?;
        globals.push((Some(global), assignment));
        if let Some((symbol, _)) = symbol {
            self.bindings
                .insert(symbol, Binding::Global(mangled.clone(), ty));
        }
        Ok(mangled)
    }

    /// A declarator of a `let` or `const`: an identifier, an initializer,
    /// maybe an annotation. Gives its name, symbol, declared type and the
    /// lowered initializer.
    pub(super) fn lower_declarator(
        &mut self,
        declaration: Node,
    ) -> Step<(Ident, SymbolId, Type, ExprId)> {
        let ast = self.ast;
        let name = declaration.name(ast);
        let initializer = declaration.initializer(ast);
        if name.kind(ast) != SyntaxKind::Identifier {
            return Err(self.refuse_syntax_kind(declaration));
        }
        if initializer.is_nil() {
            // A `const` without one is the pin's error at its name
            // (TS1155), which covers it.
            let list = declaration.parent(ast);
            if binding_kind(ast, list) == Some(GlobalKind::Const) {
                return Err(self.refuse_kind(declaration));
            }
            return self.lower_uninitialized(declaration);
        }
        // A defence: `!` with an initializer is the pin's error (TS1263).
        if declaration.exclamation_token(ast).is_some() {
            return Err(self.refuse_kind(declaration));
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let declared = self.slot_type(symbol);
        // In source order: an annotation, then the initializer. Without one
        // the declared type comes from the initializer and is located there,
        // after it, so a name a refused declaration declares is no new error.
        // A value the checker rejected is a placeholder (INT-026).
        let rejected = self.is_rejected_value(declaration, initializer)?;
        let lower_value = |lowerer: &mut Self| -> Step<(ExprId, Type)> {
            let before = (lowerer.refusal_mark(), lowerer.rooted_search.plain_mark());
            let (value, ty) = if rejected {
                lowerer.rejected_placeholder(initializer)?
            } else {
                lowerer.lower_expression(initializer)?
            };
            // (A placeholder whose search refused a part of the value: the fixed
            // program refuses it, and so each read of the name.)
            if (rejected || ty == Type::Error) && lowerer.is_stopped_since(initializer, before)? {
                lowerer.rooted_search.note_hiding(symbol);
            }
            Ok((value, ty))
        };
        let (ty, value) = match present(declaration.type_(ast)) {
            Some(annotation) => {
                let ty = self.lower_annotated_type_at(declared, declaration, Some(annotation))?;
                let value = if !rejected && self.checker.hook_json_slot(declaration) {
                    self.lower_json_slot(declaration, declared, &ty)?.0
                } else {
                    lower_value(self)?.0
                };
                (ty, value)
            }
            None => {
                let (value, value_ty) = lower_value(self)?;
                // A `let` of `null` or `undefined` (no annotation) is
                // TypeScript's evolving variable, as one of no initializer
                // (`autoType`, `getTypeForVariableLikeDeclaration`): its
                // slot holds any value (`unknown`), the initializer is of
                // its own type, and each read is of the type the flow walk
                // gives it there (I-485).
                let ty = if declared == self.checker.auto_type {
                    Type::Unknown
                // Typed from a placeholder, the declared type is what the
                // checker's error recovery gave (a failed call's
                // candidate): where it has no lowering it is `Error`, no
                // refusal of its own (INT-026).
                } else if value_ty == Type::Error {
                    match self.lower_type(declared) {
                        Ok(Some(ty)) => self.in_scope_or_error(declared, ty),
                        Ok(None) => Type::Error,
                        Err(exceeded) => {
                            let span = self.span(initializer)?;
                            return Err(Stop::Failed(exceeded.into_failure(Some(span))));
                        }
                    }
                } else {
                    self.lower_inferred_type_at(declared, declaration, initializer)?
                };
                (ty, value)
            }
        };
        Ok((self.ident(name)?, symbol, ty, value))
    }

    /// A `let` without an initializer (INT-022, D-360): its value is
    /// `undefined` until it is assigned, as in JavaScript. Its slot is the
    /// declared type where that holds `undefined`, else the declared type
    /// with `undefined` (upstream's `insert_uninitialized`), whose reads
    /// are viewed as the checker's type at each (`widened_slots`): a read
    /// TypeScript's flow walk proves assigned is of the declared type. A
    /// `let` of no annotation (`let x;`) is TypeScript's evolving
    /// variable, of no declared type of its own (`autoType`): its slot
    /// holds any value (`unknown`), and each read is of the type the flow
    /// walk gives it there.
    fn lower_uninitialized(&mut self, declaration: Node) -> Step<(Ident, SymbolId, Type, ExprId)> {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let declared = self.slot_type(symbol);
        let slot = if declared == self.checker.auto_type {
            Type::Unknown
        } else {
            let annotation = present(declaration.type_(ast));
            let ty = self.lower_annotated_type_at(declared, declaration, annotation)?;
            self.uninitialized_slot(symbol, ty)
        };
        let span = self.span(declaration.name(ast))?;
        // The value is a level below the declaration, as an initializer is.
        self.enter(declaration)?;
        let value = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined);
        self.leave();
        Ok((self.ident(declaration.name(ast))?, symbol, slot, value?))
    }

    /// The slot of the `let` without an initializer `symbol`, of the
    /// lowered declared type `declared` ([`Self::lower_uninitialized`]):
    /// the type where it holds `undefined`, else the type with `undefined`,
    /// whose reads are viewed as the checker's type (`widened_slots`). A
    /// closure's read before the declaration is lowered binds it so too
    /// (`closures`' `ahead`).
    pub(super) fn uninitialized_slot(&mut self, symbol: SymbolId, declared: Type) -> Type {
        if declared.holds_undefined() {
            return declared;
        }
        self.widened_slots.insert(symbol);
        Type::union(vec![declared, Type::Undefined])
    }

    /// An import of a package of the compile (`import { f } from "pkg"`,
    /// `import * as p from "pkg"`, `import p from "pkg"`, `import "pkg"`):
    /// no statement, and the package among the tree's `imported_packages`
    /// where TypeScript's emit keeps the import (`load_of`: one whose names
    /// no value reads, or `import {} from "pkg"`, loads nothing, I-385).
    /// Its names are read through their declarations (`declared`). An
    /// import of prelude namespaces from a specifier that names nothing
    /// binds the globals (row `prelude-import-noop`) and imports no
    /// package. An import of a relative module is a package test's
    /// (INT-007).
    fn lower_import(&mut self, statement: Node) -> Step<()> {
        let load = self.load_of(statement);
        let specifier = statement.module_specifier(self.ast);
        self.note_dependency(statement, specifier, load)
    }

    /// The script's package.
    pub(super) fn package_name(&self) -> &str {
        self.package
    }

    /// The mangled name of the top-level name `name` declared at `at`, of
    /// its module (`module_set`).
    pub(super) fn top_symbol(&self, at: Node, name: &str) -> MangledName {
        self.modules.top_symbol(self.root_of(at), name)
    }

    /// The symbol at `node` (`getSymbolAtLocation`), of the declaration
    /// it names where it is the alias an import of the package's own
    /// module binds (`module_set`'s `bind_imports`).
    pub(super) fn symbol_at(&mut self, node: Node) -> SymbolId {
        let symbol = self.checker.get_symbol_at_location(node, true);
        self.modules.own_symbol(symbol)
    }

    /// Whether `node` is a function or a variable that is a member of the
    /// namespace import of one of the package's own modules (`m.add` of an
    /// `import * as m from "./m"`), by name: it names the module's
    /// declaration, as an import of it by name would (`module_set`'s
    /// `bind_imports`), and the namespace's object is no value of it
    /// (TypeScript's `m.add` reads the binding). (A class, an enum or a
    /// type it names is read by its symbol, as any is.)
    pub(super) fn is_own_namespace_member(&mut self, node: Node) -> bool {
        self.is_own_namespace_name(node)
            && self
                .expression_facts(node)
                .and_then(|facts| facts.symbol)
                .is_some_and(|member| {
                    self.checker.sym(member).flags.intersects(
                        crate::prelude::SymbolFlags::FUNCTION
                            | crate::prelude::SymbolFlags::VARIABLE,
                    )
                })
    }

    /// Whether `node` names a member of the namespace import of one of the
    /// package's own modules (`m.Cell`), by name: of an `import * as m`
    /// (an `import m = require(…)`, TS1202 under ES modules, is no such
    /// import).
    pub(super) fn is_own_namespace_name(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if self.modules.root_module().is_none()
            || node.kind(ast) != SyntaxKind::PropertyAccessExpression
            || node.question_dot_token(ast).is_some()
            || node.name(ast).kind(ast) != SyntaxKind::Identifier
        {
            return false;
        }
        let left = node.expression(ast);
        if left.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let named = self.checker.get_symbol_at_location(left, true);
        if !named.is_some()
            || !self
                .checker
                .sym(named)
                .flags
                .intersects(crate::prelude::SymbolFlags::ALIAS)
            || !self
                .checker
                .sym(named)
                .declarations
                .iter()
                .any(|declaration| declaration.kind(ast) == SyntaxKind::NamespaceImport)
        {
            return false;
        }
        let module = self.checker.resolve_alias(named);
        self.modules.is_module_symbol(self.checker, module)
    }

    /// The place of `node` in the order of the lowering's files and then
    /// of their text: its file's id and its start (a package's modules'
    /// offsets are each their file's, so a comparison of two nodes' places
    /// compares the files first).
    pub(super) fn source_place(&self, node: Node) -> (u32, i32) {
        let root = crate::ast::get_source_file_of_node(self.ast, node);
        let file = self
            .modules
            .of_root(root)
            .map_or(u32::MAX, |module| module.file.0);
        (file, node.pos(self.ast))
    }

    /// `symbol`, or of an alias the symbol it resolves to (nil stays nil).
    pub(super) fn resolved_alias(&mut self, symbol: SymbolId) -> SymbolId {
        if symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        }
    }

    /// Whether `mangled` is a name of the lowering's package (a script's,
    /// or any module's of a package).
    pub(super) fn is_own_mangled(&self, mangled: &MangledName) -> bool {
        self.modules.is_own(mangled.as_str())
    }

    /// The signature of the script's generic function `symbol`.
    pub(super) fn generic_function(&self, symbol: SymbolId) -> Option<Rc<GenericSignature>> {
        self.generic_functions.get(&symbol).cloned()
    }

    /// The signature of the script's function `symbol` of no type
    /// parameter whose rest parameter is of a tuple's type.
    pub(super) fn tuple_rest_function(&self, symbol: SymbolId) -> Option<Rc<GenericSignature>> {
        self.tuple_rest_functions.get(&symbol).cloned()
    }

    /// The declaration's signature of the script's function `symbol` of
    /// no type parameter, where its calls bind by it: one whose rest
    /// parameter is of a tuple's type ([`Self::tuple_rest_function`]), or
    /// one whose parameter or result is of a generic function type (INT-038;
    /// its own type, which holds that type inside it, lowers since
    /// INT-049).
    pub(super) fn declared_signature_function(
        &self,
        symbol: SymbolId,
    ) -> Option<Rc<GenericSignature>> {
        self.tuple_rest_functions
            .get(&symbol)
            .or_else(|| self.generic_valued_functions.get(&symbol))
            .cloned()
    }

    /// Adds the shapes of `ty`, the type of an expression or of a
    /// declaration at `span`, to the tree's `shapes`: the anonymous
    /// structural types (arrays, tuples, objects, unions) the back end
    /// needs a representation of, each once, in the order they are first
    /// met, from the types upstream collects them from (`infer/shapes.rs`:
    /// the globals', the parameters' and results', the local
    /// declarations' and every expression's). A structural type met
    /// before brought its shapes and those of the types it holds, so it
    /// is not walked again.
    pub(super) fn collect_shapes(&mut self, ty: &Type) {
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if is_shaped(ty) {
                // Asked before anything of the type is copied.
                if self.shaped.contains(ty) {
                    continue;
                }
                // (One copy, which the runtime tests share.)
                self.charge_bytes(bytes_of(ty));
                let shared = Rc::new(ty.clone());
                self.kept
                    .push(Kept::Shaped(Rc::clone(&shared), self.shape_types.len()));
                self.shape_types.push(Rc::clone(&shared));
                self.shaped.insert(shared);
            }
            match ty {
                // A function's predicate and an index signature's key are
                // no values of the tree.
                Type::Function { params, ret, .. } => {
                    pending.extend(params.iter());
                    pending.push(ret);
                }
                Type::Object {
                    fields,
                    index,
                    more_indexes,
                } => {
                    pending.extend(fields.values().map(|field| &field.ty));
                    pending.extend(
                        submilli_front_end::stored_index_signatures(index, more_indexes)
                            .map(|index| index.value.as_ref()),
                    );
                }
                _ => submilli_front_end::type_size::for_each_child(ty, |child| {
                    pending.push(child);
                }),
            }
        }
    }

    /// Registers the local `symbol`, declared in the current scope, with
    /// its declared type.
    pub(super) fn bind_local(&mut self, symbol: SymbolId, ty: Type) {
        let scope = self.current_scope();
        let ty = if let Some(shaped) = self.shaped.get(&ty) {
            Rc::clone(shaped)
        } else {
            self.charge_bytes(bytes_of(&ty));
            Rc::new(ty)
        };
        self.bindings.insert(symbol, Binding::Local(ty, scope));
    }

    /// What the reference resolved to `symbol` names, if the subset can
    /// name it.
    pub(super) fn binding(&self, symbol: SymbolId) -> Option<&Binding> {
        self.bindings.get(&symbol)
    }

    /// Whether `symbol` is declared by a refused statement.
    pub(super) fn is_refused(&self, symbol: SymbolId) -> bool {
        self.refused.contains(&symbol)
    }

    /// The stop of a construct refused for a declaration of the script
    /// that was refused: no error of its own, the declaration's is the
    /// root.
    pub(super) fn refused_elsewhere(&mut self) -> Stop {
        self.note_rooted_elsewhere();
        self.rooted_search.note_plain_stop();
        Stop::Refused
    }

    /// Notes that a construct was refused for a declaration of the script
    /// that was refused, with that declaration's error as its root.
    pub(super) fn note_rooted_elsewhere(&mut self) {
        self.rooted_elsewhere = self.rooted_elsewhere.saturating_add(1);
    }

    /// The count of constructs refused without an error of their own
    /// ([`note_rooted_elsewhere`](Self::note_rooted_elsewhere)).
    pub(super) fn rooted_elsewhere(&self) -> usize {
        self.rooted_elsewhere
    }

    /// Takes back `count` constructs refused without an error of their
    /// own: those of a declaration that was built again and stood.
    pub(super) fn take_back_rooted_elsewhere(&mut self, count: usize) {
        self.rooted_elsewhere = self.rooted_elsewhere.saturating_sub(count);
    }

    /// Sets aside the errors reported since there were `reported` (as
    /// [`Self::errors_reported`] counts them), a copy's (`static_copies`):
    /// each is reported once the walk is done, where no error is at its
    /// place yet (a copy's body repeats its member's, which may be lowered
    /// after it, a class declared before its base).
    pub(super) fn set_aside_copy_refusals(&mut self, reported: usize) {
        let earlier = reported.saturating_sub(self.copy_refusals.len());
        if self.refusals.len() <= earlier {
            return;
        }
        let refusals = std::mem::take(&mut self.refusals);
        for (index, diagnostic) in refusals.into_iter().enumerate() {
            if index < earlier {
                self.refusals.push(diagnostic);
            } else {
                self.copy_refusals.push(diagnostic);
            }
        }
    }

    /// The count of errors reported so far.
    pub(super) fn errors_reported(&self) -> usize {
        self.refusals.len().saturating_add(self.copy_refusals.len())
    }

    /// Notes that `symbol` is declared by a refused declaration.
    pub(super) fn refuse_symbol(&mut self, symbol: SymbolId) {
        self.refused.insert(symbol);
    }

    /// Notes the names the refused `statement` declares: each declarator of
    /// a `let`, `const` or `var` (each name of a destructuring pattern), of
    /// a declaration list too (a loop's head), each binding of an import,
    /// or the declaration's own name; of a labeled statement, its
    /// statement's (`labels`).
    pub(super) fn refuse_declarations(&mut self, statement: Node) {
        for (_, symbol) in self.declared_symbols(statement) {
            self.refused.insert(symbol);
        }
    }

    /// Notes the names `statement` declares, refused and stopped at a use
    /// rooted at a refused alias (`rooted`), as refused for it alone where a
    /// declarator the use lies in declares them and the search past the use
    /// (begun when `searched` refusals were reported) reported nothing in
    /// the statement: a read of one is such a use too (I-534). So, past
    /// a stop an error covers, is one of a type the error made, which the
    /// fixed program lowers what is beside a read of (`h = (t, u) => …` of a
    /// `let h: (t: typeof f, u: number) => number`, I-551). One of
    /// another declarator, never walked, is not, nor any of a statement
    /// the fixed program refuses: it declares none of its names. So is one
    /// that reads a name whose declaration is refused for a part of its own
    /// (`t = [v]` of a `v = f(1) || Map`), of the reads met since `plain` were.
    /// Linear in the statement and its names.
    pub(super) fn note_rooted_declarators(
        &mut self,
        statement: Node,
        (searched, plain): (usize, usize),
        rooted: bool,
    ) -> Result<(), CompilerFailure> {
        if self.is_stopped_since(statement, (searched, plain))? {
            return Ok(());
        }
        for (declaration, symbol) in self.declared_symbols(statement) {
            let declarator = declarator_of(self.ast, declaration);
            let reached = rooted
                && (self.rooted_search.reaches(declaration)
                    || self.rooted_search.reaches(declarator));
            // (A namespace, a class or an enum is no value of a type an
            // error made: what refuses its reads is its own.)
            let noted = reached
                || (matches!(
                    declaration.kind(self.ast),
                    SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
                ) && {
                    let declared = self.checker.get_type_of_symbol(symbol);
                    self.covers_type_refusal(declaration, declared)?
                });
            if noted {
                self.rooted_search.note_declarations([symbol]);
            }
        }
        Ok(())
    }

    /// Whether a refusal reported since `searched` refusals were is of the
    /// statement `statement` itself ([`Self::is_any_of_statement`]).
    pub(super) fn is_refused_since(
        &self,
        statement: Node,
        searched: usize,
    ) -> Result<bool, CompilerFailure> {
        let refused: Vec<Span> = self
            .refusals
            .get(searched..)
            .unwrap_or_default()
            .iter()
            .map(|refusal| refusal.span)
            .collect();
        self.is_any_of_statement(statement, &refused)
    }

    /// Whether the fixed program stops at the statement or the value `node`
    /// itself: a refusal reported since `refusals` were is of it, or a read met
    /// since `plain` were of a name whose declaration is refused for a part of
    /// its own ([`Self::is_any_of_statement`]).
    pub(super) fn is_stopped_since(
        &self,
        node: Node,
        (refusals, plain): (usize, usize),
    ) -> Result<bool, CompilerFailure> {
        if self.is_refused_since(node, refusals)? {
            return Ok(true);
        }
        let mut read = Vec::new();
        for name in self.rooted_search.plain_reads_since(plain) {
            read.push(self.node_span(*name)?);
        }
        self.is_any_of_statement(node, &read)
    }

    /// Whether one of `spans` is of the statement `statement` itself: in it,
    /// but in no block under it (a closure's body, a loop's), whose statements
    /// are refused alone, nor in a parameter's or a binding's default, which
    /// its declaration outlives. The walk enters none of these, so a node is
    /// walked for one statement.
    fn is_any_of_statement(
        &self,
        statement: Node,
        spans: &[Span],
    ) -> Result<bool, CompilerFailure> {
        let span = self.node_span(statement)?;
        let within = |inner: Span, outer: Span| {
            inner.file == outer.file && inner.start >= outer.start && inner.end <= outer.end
        };
        let refused: Vec<Span> = spans
            .iter()
            .copied()
            .filter(|refusal| within(*refusal, span))
            .collect();
        if refused.is_empty() {
            return Ok(false);
        }
        let mut apart: Vec<Span> = Vec::new();
        let mut pending = vec![statement];
        while let Some(node) = pending.pop() {
            if node.kind(self.ast) == SyntaxKind::Block {
                apart.push(self.node_span(node)?);
                continue;
            }
            let default = matches!(
                node.kind(self.ast),
                SyntaxKind::Parameter | SyntaxKind::BindingElement
            )
            .then(|| present(node.initializer(self.ast)))
            .flatten();
            if let Some(default) = default {
                apart.push(self.node_span(default)?);
            }
            node.for_each_child(self.ast, |child| {
                if Some(child) != default {
                    pending.push(child);
                }
                false
            });
        }
        // (No two of them overlap.)
        apart.sort_unstable_by_key(|part| part.start);
        Ok(refused.iter().any(|refusal| {
            let after = apart.partition_point(|part| part.start <= refusal.start);
            !after
                .checked_sub(1)
                .and_then(|index| apart.get(index))
                .is_some_and(|part| within(*refusal, *part))
        }))
    }

    /// [`refuse_declarations`](Self::refuse_declarations) of `declaration`
    /// (a parameter, a nested function, a closure's own name) whose header a
    /// covered or rooted part stopped, which the fixed program lowers: a
    /// read of one of its names is a rooted use (I-529, I-534).
    pub(super) fn refuse_stopped_declarations(&mut self, declaration: Node) {
        for (_, symbol) in self.declared_symbols(declaration) {
            self.refused.insert(symbol);
            self.rooted_search.note_declarations([symbol]);
        }
    }

    /// The names `statement` declares, each with its declaration
    /// ([`refuse_declarations`](Self::refuse_declarations)).
    fn declared_symbols(&mut self, statement: Node) -> Vec<(Node, SymbolId)> {
        let ast = self.ast;
        let statement = super::labels::construct_of(ast, statement);
        let mut pending: Vec<Node> = match statement.kind(ast) {
            SyntaxKind::VariableStatement => statement
                .declaration_list(ast)
                .declarations(ast)
                .nodes(ast)
                .iter()
                .collect(),
            SyntaxKind::VariableDeclarationList => {
                statement.declarations(ast).nodes(ast).iter().collect()
            }
            SyntaxKind::ImportDeclaration => import_bindings(ast, statement),
            _ => vec![statement],
        };
        let mut symbols = Vec::new();
        // A work list: a pattern nests as deep as the parser allows.
        while let Some(declaration) = pending.pop() {
            if !is_declaration(ast, declaration) {
                continue;
            }
            // A default export of no name (`export default function () {}`)
            // declares the module's `default`, which an import reads.
            if declaration.name(ast).is_nil() {
                let symbol = self.checker.get_symbol_of_declaration(declaration);
                if symbol.is_some()
                    && declaration
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::DEFAULT)
                {
                    symbols.push((declaration, symbol));
                }
                continue;
            }
            let name = declaration.name(ast);
            if matches!(
                name.kind(ast),
                SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
            ) {
                pending.extend(name.elements(ast).iter());
                continue;
            }
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            if symbol.is_some() {
                symbols.push((declaration, symbol));
            }
        }
        symbols
    }

    // ------------------------------------------------------------------
    // Placeholders (INT-026)
    // ------------------------------------------------------------------

    /// The placeholder of the expression `node`, which an error covers or
    /// which the checker typed through its error recovery: `null` typed
    /// `Type::Error` at its span (upstream's own form, "diagnostic already
    /// reported"). What a walk of `node` lowered before is no part of the
    /// tree: its caller takes back what that walk kept (`discard_since`).
    pub(super) fn expression_placeholder(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let span = self.span(node)?;
        self.unread.push(span);
        let id = self.push_expr(TypedExprKind::Null, span, Type::Error)?;
        Ok((id, Type::Error))
    }

    /// The placeholder of the statement `statement`, refused or covered,
    /// whose walk started at `mark` (`kept_mark`): the expression statement
    /// of a placeholder at its span, where the statement would run; none
    /// for a declaration of types or an import, which run nothing. What
    /// the walk kept is taken back.
    pub(super) fn statement_placeholder(
        &mut self,
        statement: Node,
        mark: usize,
    ) -> Result<Option<StmtId>, CompilerFailure> {
        self.discard_since(mark);
        if matches!(
            statement.kind(self.ast),
            SyntaxKind::InterfaceDeclaration
                | SyntaxKind::TypeAliasDeclaration
                | SyntaxKind::EnumDeclaration
                | SyntaxKind::ImportDeclaration
        ) {
            return Ok(None);
        }
        let built = self
            .expression_placeholder(statement)
            .and_then(|(value, _)| {
                let span = self.span(statement)?;
                self.push_stmt(TypedStmtKind::Expr(value), span)
            });
        match built {
            Ok(placeholder) => Ok(Some(placeholder)),
            Err(Stop::Failed(failure)) => Err(failure),
            // A defence: a placeholder refuses nothing.
            Err(Stop::Refused | Stop::Covered) => Err(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: a placeholder was refused".to_string(),
            }),
        }
    }

    /// The class statement `statement`, refused or covered, left out of the
    /// tree with none of its bodies walked (`lower_class_statement`): the
    /// lowering reads no record in it (I-550).
    pub(super) fn leave_out_class(&mut self, statement: Node) -> Step<()> {
        let span = self.span(statement)?;
        self.unread.push(span);
        Ok(())
    }

    /// The top-level function `declaration`, refused or covered, left out
    /// of the tree: its reads and calls were refused (`declare_functions`
    /// foresees each refusal), or name the first of its name. A `main` left
    /// out, where the tree has none, is the tree's `unparsed_main`, a
    /// `main` whose error is reported, so the engine's rule of a missing
    /// `main` reports none of its own.
    fn leave_out_function(
        &mut self,
        declaration: Node,
        mark: usize,
    ) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        self.discard_since(mark);
        let span = self.node_span(declaration)?;
        self.unread.push(span);
        let name = declaration.name(ast);
        if name.is_some() && literal_text(name.text(ast)) == super::runtime_entries::MAIN {
            self.left_out_main = true;
        }
        Ok(())
    }

    /// The spans of the refusals reported so far, which tell whether one
    /// is at a span, around it or inside it.
    pub(super) fn refusal_spans(&self) -> super::alias_roots::RefusalSpans {
        super::alias_roots::RefusalSpans::of(self.refusals.iter().map(|refusal| refusal.span))
    }

    /// How many refusals have been reported ([`Self::take_back_refusals`]'s
    /// mark).
    pub(super) fn refusal_mark(&self) -> usize {
        self.refusals.len()
    }

    /// Whether every refusal reported since `mark` is within `span`.
    pub(super) fn are_refusals_within(&self, mark: usize, span: Span) -> bool {
        self.refusals.get(mark..).is_some_and(|reported| {
            reported.iter().all(|diagnostic| {
                diagnostic.span.file == span.file
                    && diagnostic.span.start >= span.start
                    && diagnostic.span.end <= span.end
            })
        })
    }

    /// Takes back the refusals reported since `mark`, the errors of a walk
    /// made to answer a question (`own_calls`), which the route's own walk
    /// reports where it is taken.
    pub(super) fn take_back_refusals(&mut self, mark: usize) {
        self.refusals.truncate(mark);
    }

    /// The level of the typed tree the walk is at.
    pub(super) fn level(&self) -> u32 {
        self.depth
    }

    /// How much the side tables keyed by span were given so far: where a
    /// walk that a placeholder may replace starts.
    pub(super) fn kept_mark(&self) -> usize {
        self.kept.len()
    }

    /// Takes back what the side tables keyed by span were given since
    /// `mark`, the nodes of a walk a placeholder replaces, which are no part
    /// of the tree; each key holds again what it held before. Each entry is
    /// taken back once.
    pub(super) fn discard_since(&mut self, mark: usize) {
        // The latest first, so that a key given twice holds again what it
        // held before the first.
        while self.kept.len() > mark {
            let Some(kept) = self.kept.pop() else {
                break;
            };
            match kept {
                Kept::AuthoredArguments(key, before) => {
                    let table = &mut self.typed_ast.authored_arguments;
                    match before {
                        Some(before) => table.insert(key, before),
                        None => table.remove(&key),
                    };
                }
                Kept::RestPackedCall(key, before) => {
                    if !before {
                        self.typed_ast.rest_packed_calls.remove(&key);
                    }
                }
                Kept::AuthoredParameterType(key, before) => {
                    let table = &mut self.typed_ast.authored_parameter_types;
                    match before {
                        Some(before) => table.insert(key, before),
                        None => table.remove(&key),
                    };
                }
                Kept::PostfixOperandType(key, before) => {
                    let table = &mut self.typed_ast.postfix_operand_types;
                    match before {
                        Some(before) => table.insert(key, before),
                        None => table.remove(&key),
                    };
                }
                Kept::ClosureThis(closure) => {
                    self.typed_ast.closure_this.remove(&closure);
                }
                Kept::ClosureName(closure) => {
                    self.typed_ast.closure_names.remove(&closure);
                }
                Kept::NestedFunctionName(closure) => {
                    self.typed_ast.nested_function_names.remove(&closure);
                }
                Kept::PlaceholderClosure(closure) => {
                    self.typed_ast.placeholder_closures.remove(&closure);
                }
                Kept::ParameterInitialization(statement) => {
                    self.typed_ast.parameter_initializations.remove(&statement);
                }
                Kept::ParameterInput(input) => {
                    self.typed_ast.parameter_inputs.remove(&input);
                }
                Kept::ParameterPrologue(body) => {
                    self.typed_ast.parameter_default_prologues.remove(&body);
                }
                Kept::CallSpreadValue(source) => {
                    self.typed_ast.call_spread_values.remove(&source);
                }
                Kept::TupleCallSpreadSource(source) => {
                    self.typed_ast.tuple_call_spread_sources.remove(&source);
                }
                Kept::CallSpreadIndexRead(read) => {
                    self.typed_ast.call_spread_index_reads.remove(&read);
                }
                Kept::IntrinsicValue => {
                    self.intrinsic_values.pop();
                }
                Kept::VirtualValue => {
                    if let Some(value) = self.virtual_values.pop() {
                        self.virtual_value_names.remove(&value.mangled);
                    }
                }
                Kept::ExhaustiveSwitch(discriminant) => {
                    self.typed_ast.exhaustive_switches.remove(&discriminant);
                }
                Kept::ObjectRestSource(source) => {
                    self.typed_ast.spread_mask_fields.remove(&source);
                    self.typed_ast.spread_omitted_fields.remove(&source);
                }
                Kept::InheritedStaticReceiver(read) => {
                    self.typed_ast.inherited_static_receivers.remove(&read);
                }
                Kept::Shaped(ty, shapes) => {
                    self.shaped.remove(&ty);
                    self.checker.free_memory(bytes_of(&ty));
                    self.shape_types.truncate(shapes);
                }
            }
        }
    }

    /// The function of the tree of an intrinsic read as a value, `value`,
    /// kept until a placeholder takes back the walk that reads it.
    pub(super) fn keep_intrinsic_value(&mut self, value: super::function_values::IntrinsicValue) {
        self.intrinsic_values.push(value);
        self.kept.push(Kept::IntrinsicValue);
    }

    /// The discriminant `discriminant` of a `switch` that leaves nothing
    /// unmatched (`exhaustive_switches`), kept until a placeholder takes
    /// back the walk that lowered it.
    pub(super) fn keep_exhaustive_switch(&mut self, discriminant: ExprId) {
        self.typed_ast.exhaustive_switches.insert(discriminant);
        self.kept.push(Kept::ExhaustiveSwitch(discriminant));
    }

    /// The source `source` of an object rest, read by name, which checks
    /// no field's value (`spread_mask_fields`, empty: every run-time field
    /// is copied) and leaves out the names `omitted` whatever their values
    /// (`spread_omitted_fields`), as upstream's `object_rest` records it.
    pub(super) fn keep_object_rest_source(&mut self, source: ExprId, omitted: BTreeSet<String>) {
        self.typed_ast
            .spread_mask_fields
            .insert(source, std::collections::BTreeMap::new());
        self.typed_ast.spread_omitted_fields.insert(source, omitted);
        self.kept.push(Kept::ObjectRestSource(source));
    }

    /// Notes that the call at `span` packs its rest arguments.
    pub(super) fn keep_rest_packed_call(&mut self, span: Span) {
        let key = (span.file.0, span.start, span.end);
        let before = !self.typed_ast.rest_packed_calls.insert(key);
        self.kept.push(Kept::RestPackedCall(key, before));
    }

    /// The written arguments of the call `node`, kept by its span; `held`
    /// where they are reads of the temporaries that hold them.
    ///
    /// A copy of a static member (`static_copies`) shares its calls' spans
    /// with the member's own body and the other copies, and the list is one
    /// for all of them. Where the lists say the same, as an argument that reads
    /// `this` or `super` is held so that they do (`shared_arguments`), the one
    /// of the body lowered first stays: the back end walks that body first for
    /// the names a closure captures, and reads an expression once, so that a
    /// later list's reads, met there, would be no captures of the closure they
    /// are in (D-1252). Where they do not (`Rule::LastBody`), the last
    /// list stays, which is right for one of the bodies (I-1585).
    pub(super) fn keep_authored_arguments(
        &mut self,
        node: Node,
        held: bool,
        authored: Vec<submilli_front_end::typed_ast::TypedArrayElement>,
    ) -> Step<()> {
        let span = self.span(node)?;
        let key = (span.file.0, span.start, span.end);
        if !held
            && !self.sharing.keeps_the_last()
            && self.in_static_copy()
            && self.typed_ast.authored_arguments.contains_key(&key)
            && self.arguments_say_the_same(node)
        {
            return Ok(());
        }
        self.keep_authored_list(span, authored);
        Ok(())
    }

    /// The written arguments of the call at `span`, kept by its span.
    pub(super) fn keep_authored_list(
        &mut self,
        span: Span,
        authored: Vec<submilli_front_end::typed_ast::TypedArrayElement>,
    ) {
        let key = (span.file.0, span.start, span.end);
        let before = self.typed_ast.authored_arguments.insert(key, authored);
        self.kept.push(Kept::AuthoredArguments(key, before));
    }

    /// Takes back the written arguments the walk kept since `mark` under
    /// the span `at`, the key holding again what it held before: a call
    /// whose arguments are held and evaluated before it (`calls`'
    /// `lower_class_new_dropping`), which the back end needs no list for,
    /// and whose span a static member's copies share (`static_copies`), so
    /// that another copy's call would read the list's held temporaries.
    pub(super) fn drop_authored_arguments_since(&mut self, mark: usize, at: Span) {
        let key = (at.file.0, at.start, at.end);
        let Some(before) = self.authored_arguments_before(mark, at) else {
            return;
        };
        match before.cloned() {
            Some(before) => {
                self.typed_ast.authored_arguments.insert(key, before);
            }
            None => {
                self.typed_ast.authored_arguments.remove(&key);
            }
        }
    }

    /// The written arguments that the span `at` had at `mark`, where the walk
    /// since then kept some there: `None` for a span that had none.
    pub(super) fn authored_arguments_before(
        &self,
        mark: usize,
        at: Span,
    ) -> Option<Option<&Vec<submilli_front_end::typed_ast::TypedArrayElement>>> {
        let key = (at.file.0, at.start, at.end);
        self.kept.iter().skip(mark).find_map(|kept| match kept {
            Kept::AuthoredArguments(kept, before) if *kept == key => Some(before.as_ref()),
            _ => None,
        })
    }

    /// The receiver `ty` of the function expression `closure`
    /// (`closure_this`), kept by its expression.
    pub(super) fn keep_closure_this(&mut self, closure: ExprId, ty: Type) {
        self.typed_ast.closure_this.insert(closure, ty);
        self.kept.push(Kept::ClosureThis(closure));
    }

    /// The name `name` that the closure `closure` binds in its body
    /// (`closure_names`), kept by its expression.
    pub(super) fn keep_closure_name(&mut self, closure: ExprId, name: Ident) {
        self.typed_ast.closure_names.insert(closure, name);
        self.kept.push(Kept::ClosureName(closure));
    }

    /// The name `name` of the nested function that the closure `closure`
    /// is (`nested_function_names`), kept by its expression.
    pub(super) fn keep_nested_function_name(&mut self, closure: ExprId, name: Ident) {
        self.typed_ast.nested_function_names.insert(closure, name);
        self.kept.push(Kept::NestedFunctionName(closure));
    }

    /// Notes that `closure` holds a nested function's binding until its
    /// closure is created (`placeholder_closures`).
    pub(super) fn keep_placeholder_closure(&mut self, closure: ExprId) {
        self.typed_ast.placeholder_closures.insert(closure);
        self.kept.push(Kept::PlaceholderClosure(closure));
    }

    /// Notes that `statement` initializes a parameter before its
    /// function's body (`parameter_initializations`).
    pub(super) fn keep_parameter_initialization(&mut self, statement: StmtId) {
        self.typed_ast.parameter_initializations.insert(statement);
        self.kept.push(Kept::ParameterInitialization(statement));
    }

    /// Notes that `input` reads the argument a call passed for a parameter
    /// before the parameter is initialized (`parameter_inputs`).
    pub(super) fn keep_parameter_input(&mut self, input: ExprId) {
        self.typed_ast.parameter_inputs.insert(input);
        self.kept.push(Kept::ParameterInput(input));
    }

    /// Notes that the block `body` opens with `count` initializations of
    /// its function's parameters (`parameter_default_prologues`).
    pub(super) fn keep_parameter_prologue(&mut self, body: StmtId, count: usize) {
        self.typed_ast
            .parameter_default_prologues
            .insert(body, count);
        self.kept.push(Kept::ParameterPrologue(body));
    }

    /// Notes that `source` is spread into a call's rest parameter
    /// (`call_spread_values`).
    pub(super) fn keep_call_spread_value(&mut self, source: ExprId) {
        self.typed_ast.call_spread_values.insert(source);
        self.kept.push(Kept::CallSpreadValue(source));
    }

    /// Notes that `source`, the array of a call's arguments bound by
    /// position, is evaluated once (`tuple_call_spread_sources`).
    pub(super) fn keep_tuple_call_spread_source(&mut self, source: ExprId) {
        self.typed_ast.tuple_call_spread_sources.insert(source);
        self.kept.push(Kept::TupleCallSpreadSource(source));
    }

    /// Notes that `read`, of a position of the array of a call's
    /// arguments, gives `undefined` past its end
    /// (`call_spread_index_reads`).
    pub(super) fn keep_call_spread_index_read(&mut self, read: ExprId) {
        self.typed_ast.call_spread_index_reads.insert(read);
        self.kept.push(Kept::CallSpreadIndexRead(read));
    }

    /// The declared type of the parameter named at `name`, kept by its
    /// span.
    pub(super) fn keep_authored_parameter_type(&mut self, name: Span, ty: Type) {
        let key = (name.file.0, name.start, name.end);
        let before = self.typed_ast.authored_parameter_types.insert(key, ty);
        self.kept.push(Kept::AuthoredParameterType(key, before));
    }

    /// The type of the read of the binding a postfix `++` or `--` named
    /// at `name` updates, kept by the name's span (INT-020).
    pub(super) fn keep_postfix_operand_type(&mut self, name: Span, ty: Type) {
        let key = span_key(name);
        let before = self.typed_ast.postfix_operand_types.insert(key, ty);
        self.kept.push(Kept::PostfixOperandType(key, before));
    }

    // ------------------------------------------------------------------
    // Nodes, spans and names
    // ------------------------------------------------------------------

    /// The start of `node`'s first token. Memoized by the node's start:
    /// the nodes of a left-deep chain share it, and each would rescan the
    /// trivia before it.
    pub(super) fn token_start(&self, node: Node) -> i32 {
        let pos = node.pos(self.ast);
        // A missing node (of no width, the parser's recovery) starts at its
        // position, not where a node of its position starts: not memoized
        // (INT-026 lowers programs with such nodes).
        let root = self.root_of(node);
        if node.end(self.ast) <= pos {
            return get_token_pos_of_node(self.ast, node, root, false);
        }
        if let Some(start) = self.token_starts.get(root, pos) {
            return start;
        }
        let start = get_token_pos_of_node(self.ast, node, root, false);
        self.token_starts.insert(root, pos, start);
        start
    }

    /// What the check recorded of the expression `node`, read as the walk
    /// reads it: inside an optional chain being lowered, a step's type is
    /// the one its route reads (`chains`: TypeScript's
    /// `getOptionalExpressionType` of a receiver, a step's type without
    /// the chain's `undefined`), and an expression that may have a value
    /// TypeScript rules out is of the type that holds it (`ruled_out`); the
    /// facts as recorded everywhere else.
    pub(super) fn expression_facts(&self, node: Node) -> Option<ExpressionFacts> {
        self.read_facts(node, true)
    }

    /// [`Self::expression_facts`] with no value TypeScript rules out.
    pub(super) fn recorded_facts(&self, node: Node) -> Option<ExpressionFacts> {
        self.read_facts(node, false)
    }

    /// `ty`, or the `T` of the `NoInfer<T>` it is, which a narrowing may leave
    /// of a union: the pin reads a value declared so as a `T`. (A mark's own
    /// type is no mark: the pin makes none of one.)
    pub(super) fn without_no_infer(&self, ty: TypeId) -> TypeId {
        if self.checker.is_no_infer_type(ty) {
            self.checker.ty(ty).as_substitution_type().base_type
        } else {
            ty
        }
    }

    fn read_facts(&self, node: Node, holds_ruled_out: bool) -> Option<ExpressionFacts> {
        let mut facts = self.checker.typed_facts().expression(node).copied()?;
        // A reference to an exported declaration resolves to its local
        // symbol, whose export symbol is the declaration's (the symbol the
        // lowering binds it by): TypeScript's `checkIdentifier` reads the
        // export symbol (`getExportSymbolOfValueSymbolIfExported`; I-197).
        // A name an import of the package's own module binds is the
        // declaration it names (`module_set`'s `bind_imports`). TypeScript
        // narrows no read of an alias (`checkIdentifier` narrows a
        // variable's alone): the read is at the declaration's type.
        if let Some(symbol) = facts.symbol {
            let own = self.modules.own_value_symbol(self.checker, symbol);
            if own != symbol && facts.declared.is_none() {
                facts.declared = Some(facts.ty);
            }
            facts.symbol = Some(
                self.checker
                    .get_export_symbol_of_value_symbol_if_exported(own),
            );
        }
        if let Some(taken) = self.getter_reads.get(&node) {
            facts.ty = taken.ty;
            facts.narrowed_inside = false;
            if facts.declared.is_some() {
                facts.declared = Some(taken.ty);
            }
            if let Some(member) = taken.member {
                facts.symbol = Some(member);
            }
        }
        if holds_ruled_out {
            self.set_ruled_out(node, &mut facts);
        }
        // A class's `this` type is the class (`classes`).
        if let Some(class) = self.class_this_types.get(&facts.ty) {
            facts.ty = *class;
        }
        // A `this` in a branch no value reaches is of the instance it is
        // viewed as (`receivers`, I-431).
        if let Some(viewed) = self.unreached_this.get(&node) {
            facts.ty = viewed.ty();
        }
        // So is a member of it that several parts declare: the part's
        // (I-448).
        if let Some(member) = self.unreached_members.get(&node) {
            if let Some(symbol) = member.symbol {
                facts.symbol = Some(symbol);
            }
            if let Some(ty) = member.ty {
                facts.ty = ty;
                if facts.declared.is_some() {
                    facts.declared = Some(ty);
                }
            }
        }
        if let Some(class) = facts
            .declared
            .and_then(|declared| self.class_this_types.get(&declared))
        {
            facts.declared = Some(*class);
        }
        if let Some(ty) = self.chains.step_type(node) {
            facts.ty = ty;
        }
        if let Some(declared) = self.chains.step_declared(node) {
            facts.declared = Some(declared);
        }
        // A call through a cast lowered as the member's own call (I-340),
        // while it is (not where the rest of its chain reads its held
        // value, a chain's hole, I-394).
        if let Some(view) = self.cast_calls.get(&node)
            && !self.is_chain_hole(node)
        {
            facts.signature = Some(view.signature);
            facts.ty = view.ret;
        }
        facts.ty = self.without_no_infer(facts.ty);
        Some(facts)
    }

    /// The contract's span of `node`, from its first token to its end.
    pub(super) fn span(&self, node: Node) -> Step<Span> {
        Ok(self.node_span(node)?)
    }

    /// The source file of `node`: the file of a module of the lowering, or
    /// of the global scope's.
    pub(super) fn root_of(&self, node: Node) -> Node {
        crate::ast::get_source_file_of_node(self.ast, node)
    }

    /// The contract's span of the range `pos..end` of `node`'s file.
    pub(super) fn span_of_range(
        &self,
        node: Node,
        pos: i32,
        end: i32,
    ) -> Result<Span, CompilerFailure> {
        self.files.span(self.root_of(node), pos, end)
    }

    /// The identifier `node` as the contract's `Ident`.
    pub(super) fn ident(&self, node: Node) -> Step<Ident> {
        Ok(Ident {
            name: literal_text(node.text(self.ast)),
            span: self.span(node)?,
        })
    }

    pub(super) fn push_expr(&mut self, kind: TypedExprKind, span: Span, ty: Type) -> Step<ExprId> {
        self.charge_bytes(
            bytes_of_names(&kind)
                .saturating_add(bytes_of_texts(&kind))
                .saturating_add(bytes_of_types(&kind)),
        );
        self.charge_kept(Some(&ty))?;
        self.collect_shapes(&ty);
        // The tree's `runtime_type_tests` hold a test for the type of every
        // expression, which the back end reads where it tests a value.
        self.record_runtime_type_test(&ty, span)?;
        // An object literal is built with its layout, which its type need
        // not be (a method's field is no method in it, INT-039), as
        // upstream's `infer/shapes.rs` collects it.
        if let TypedExprKind::ObjectLiteral { fields, .. } = &kind
            && !fields.is_empty()
        {
            let layout = submilli_front_end::typed_ast::object_literal_layout(&ty, fields);
            self.collect_shapes(&layout);
        }
        // A static read or called through a subclass that inherits it.
        let subclass = if self.static_receivers.is_empty() {
            None
        } else {
            static_use(&kind)
                .and_then(|mangled| self.static_receivers.get(&(span, mangled.into_owned())))
                .cloned()
        };
        let carried = self.carrying(&kind, (span, &ty))?;
        let id = self
            .typed_ast
            .try_push_expr(TypedExpr { kind, span, ty })
            .map_err(|error| Stop::Failed(error.into_compiler_failure(CompilerStage::Infer)))?;
        if let Some(carried) = carried {
            self.held_reads.carried.push((id, carried));
        }
        if let Some(subclass) = subclass {
            self.typed_ast
                .inherited_static_receivers
                .insert(id, subclass);
            self.kept.push(Kept::InheritedStaticReceiver(id));
        }
        Ok(id)
    }

    /// The expression `id` of the tree.
    pub(super) fn expression(&self, id: ExprId) -> Step<&TypedExpr> {
        self.typed_ast
            .try_expr(id)
            .map_err(|error| Stop::Failed(error.into_compiler_failure(CompilerStage::Infer)))
    }

    /// The type of the expression `id` of the tree.
    pub(super) fn expression_type(&self, id: ExprId) -> Step<Type> {
        Ok(self.expression(id)?.ty.clone())
    }

    pub(super) fn push_stmt(&mut self, kind: TypedStmtKind, span: Span) -> Step<StmtId> {
        let types = bytes_of_statement_types(&kind);
        self.charge_bytes(bytes_of_statement_names(&kind).saturating_add(types));
        self.charge_kept(None)?;
        if let TypedStmtKind::Let { ty, .. }
        | TypedStmtKind::Const { ty, .. }
        | TypedStmtKind::ForOf { element_ty: ty, .. } = &kind
        {
            self.collect_shapes(ty);
        }
        self.typed_ast
            .try_push_stmt(TypedStmt { kind, span })
            .map_err(|error| Stop::Failed(error.into_compiler_failure(CompilerStage::Infer)))
    }

    /// One more level of the typed tree at `node`: past `MAX_TYPED_HEIGHT`,
    /// the limit, at the start of `node`. It bounds this walk's recursion,
    /// which takes a level per node of the typed tree, and the
    /// validator's; the measure and the number are the contract's
    /// (`tree_height::check_typed`).
    pub(super) fn enter(&mut self, node: Node) -> Step<()> {
        self.checker.work_at(node);
        self.check_budget()?;
        if self.depth >= MAX_TYPED_HEIGHT {
            let span = self.span(node)?;
            return Err(Stop::Failed(CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: Some(Span {
                    end: span.start,
                    ..span
                }),
                message: format!(
                    "lowered expression nesting exceeds the compiler limit of {MAX_TYPED_HEIGHT} levels"
                ),
                help: vec![
                    "split long operator chains, template literals or spreads into intermediate declarations"
                        .into(),
                ],
            }));
        }
        self.depth = self.depth.saturating_add(1);
        self.deepest = self.deepest.max(self.depth);
        Ok(())
    }

    pub(super) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Runs `step` and gives, with its result, how many levels below the
    /// current one it entered at most: a subtree built here and later
    /// placed deeper ([`Self::sink`]) is held to the bound it would have
    /// met there.
    pub(super) fn reach<T>(&mut self, step: impl FnOnce(&mut Self) -> Step<T>) -> Step<(T, u32)> {
        let around = std::mem::replace(&mut self.deepest, self.depth);
        let result = step(self);
        let reached = self.deepest.saturating_sub(self.depth);
        self.deepest = around.max(self.deepest);
        Ok((result?, reached))
    }

    /// Checks that a subtree built at the current level, which entered
    /// `reached` levels below it ([`Self::reach`]), may sit `levels` levels
    /// deeper: the bound [`Self::enter`] would have met there, at `node`.
    pub(super) fn sink(&mut self, node: Node, reached: u32, levels: u32) -> Step<()> {
        let at = self.depth;
        self.depth = at.saturating_add(reached);
        let mut entered = 0u32;
        let mut checked = Ok(());
        while entered < levels {
            if let Err(stop) = self.enter(node) {
                checked = Err(stop);
                break;
            }
            entered = entered.saturating_add(1);
        }
        self.depth = at;
        checked
    }

    /// Runs `view`, which may put a view above a value entered `reached` levels
    /// below the current one ([`Self::sink`]), and gives with its result how
    /// many the value it gives is: a level more for a view it made.
    pub(super) fn reach_view<T>(
        &mut self,
        reached: u32,
        view: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Step<(T, u32)> {
        let (viewed, under) = self.reach(view)?;
        Ok((viewed, reached.max(under)))
    }

    // ------------------------------------------------------------------
    // Refusals (STC0025, D-157)
    // ------------------------------------------------------------------

    /// Records the STC0025 error of `construct` at `node` and stops its
    /// walk; refused for the facts the checker recorded, it is covered by
    /// an error reported inside it before the lowering, and records
    /// nothing ([`Stop::Covered`], INT-026).
    pub(super) fn refuse(&mut self, node: Node, construct: &str) -> Stop {
        if let Some(stop) = self.covered_stop(node) {
            return stop;
        }
        self.refuse_syntax(node, construct)
    }

    /// [`refuse`](Self::refuse) of a construct for its syntax alone, which
    /// no error of the checker's causes: its STC0025 error is reported
    /// beside the program's errors, never covered by an error inside it,
    /// only by one reported at the construct itself.
    pub(super) fn refuse_syntax(&mut self, node: Node, construct: &str) -> Stop {
        self.refuse_syntax_for(node, construct, super::types::Cause::Unnamed)
    }

    /// [`refuse_syntax`](Self::refuse_syntax) with the note of `cause`, the
    /// part of a type that a decided row rejects.
    pub(super) fn refuse_syntax_for(
        &mut self,
        node: Node,
        construct: &str,
        cause: super::types::Cause,
    ) -> Stop {
        match self.is_reported_at_construct(node) {
            Ok(true) => return Stop::Covered,
            Ok(false) => {}
            Err(failure) => return Stop::Failed(failure),
        }
        match super::not_lowered(self.files, node, construct, self.checked()) {
            Ok(mut diagnostic) => {
                if let Some(note) = cause.note() {
                    let at = diagnostic.span;
                    diagnostic = diagnostic.with_related(at, note.to_string());
                }
                self.refusals.push(diagnostic);
                self.rooted_search.note_refused(node);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// [`refuse_syntax`](Self::refuse_syntax) naming `node`'s syntax kind:
    /// a construct of a kind the lowering does not take.
    pub(super) fn refuse_syntax_kind(&mut self, node: Node) -> Stop {
        let construct = super::kind_phrase(node.kind(self.ast));
        self.refuse_syntax(node, &construct)
    }

    /// Whether an error reported before the lowering is at the statement
    /// `node`: one that starts where it starts and lies within it, at its
    /// span or its first token (the pin's grammar errors of a statement,
    /// `grammarErrorOnFirstToken`, and of a `break` or `continue` with no
    /// loop to end). No other construct is covered so: an error at an
    /// expression the lowering does not take is about its value, and the
    /// construct stays unlowerable once it is fixed.
    pub(super) fn is_reported_at_construct(&self, node: Node) -> Result<bool, CompilerFailure> {
        if !self.covering.has_errors() || !crate::ast::is_statement(self.ast, node) {
            return Ok(false);
        }
        let span = self.node_span(node)?;
        Ok(self.covering.starts_at_within(span))
    }

    /// Whether an error of a rule after the check or of a gate (of no
    /// code, not the checker's: `covering::is_beside_at`) is reported at
    /// exactly the node `node`, at the span a rule reports a finding at
    /// (`class_rules`): a rule that rejects a
    /// form at one node (a subclass's constructor, a static setter, a
    /// spread) whose refusal the lowering meets at another (a `new` of
    /// `this`, a write through `super`, the spread's value), so that the
    /// rule's error is the refusal's root (`refused_elsewhere`). Each
    /// caller asks it where the rule's criterion, shared with the
    /// lowering, names that node.
    pub(super) fn is_reported_at_node(&self, node: Node) -> Result<bool, CompilerFailure> {
        if !self.has_errors() {
            return Ok(false);
        }
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, node);
        let span = self.files.span(
            root,
            get_token_pos_of_node(ast, node, root, false),
            node.end(ast),
        )?;
        Ok(self.covering.is_beside_at(span))
    }

    /// Whether an error was reported before the lowering (a refusal may
    /// have a root only then).
    pub(super) fn has_errors(&self) -> bool {
        self.covering.has_errors()
    }

    /// The refusal of the statement `node` for a modifier but `export`
    /// alone at the top level (`exports::only_exported`)
    /// ([`Self::refuse_modifiers_but`]).
    pub(super) fn refuse_modifiers(&mut self, node: Node) -> Stop {
        let allowed = if self.modules.is_root(node.parent(self.ast)) {
            ModifierFlags::EXPORT
        } else {
            ModifierFlags::NONE
        };
        self.refuse_modifiers_but(node, allowed)
    }

    /// The refusal of the declaration `node`, a statement or a class's
    /// member, for a modifier outside `allowed`: covered where an error is
    /// reported at a modifier of it (a gate's STC0032 at `declare` after
    /// `export`, I-383; the pin's TS1031 at the `export` of a class's
    /// member, D-1935). (At any one: TypeScript reports the first fault of a
    /// declaration's modifiers alone, `async export function`'s at the
    /// `export`.) A `declare` of a value is refused as one
    /// ([`Cause::AmbientValue`](super::types::Cause), D-1934), any other as
    /// [`Self::refuse_syntax_kind`].
    pub(super) fn refuse_modifiers_but(&mut self, node: Node, allowed: ModifierFlags) -> Stop {
        let ast = self.ast;
        if self.has_errors() {
            for modifier in node.modifiers(ast).nodes(ast).iter() {
                match self.is_modifier_error(node, modifier) {
                    Ok(false) => {}
                    Ok(true) => return Stop::Covered,
                    Err(failure) => return Stop::Failed(failure),
                }
            }
        }
        if node.modifier_flags(ast).intersects(ModifierFlags::AMBIENT)
            && !allowed.intersects(ModifierFlags::AMBIENT)
            && crate::ast::is_statement(ast, node)
        {
            return self.refuse_syntax_for(
                node,
                "an ambient declaration of a value",
                super::types::Cause::AmbientValue,
            );
        }
        self.refuse_syntax_kind(node)
    }

    /// Whether an error was reported at the modifier `modifier` of `node`,
    /// or, of a member's `const` (the pin's TS1248), where the pin places an
    /// error of the member itself.
    fn is_modifier_error(&self, node: Node, modifier: Node) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        if modifier.kind(ast) == SyntaxKind::ConstKeyword && !crate::ast::is_statement(ast, node) {
            let range = get_error_range_for_node(ast, self.root_of(node), node);
            let span = self.span_of_range(node, range.pos(), range.end())?;
            if self.covering.is_at(span) {
                return Ok(true);
            }
        }
        self.is_error_at(modifier)
    }

    /// Whether an error reported before the lowering is at exactly the
    /// node `node`.
    pub(super) fn is_error_at(&self, node: Node) -> Result<bool, CompilerFailure> {
        if !self.covering.has_errors() {
            return Ok(false);
        }
        let span = self.node_span(node)?;
        Ok(self.covering.is_at(span))
    }

    /// The contract's span of `node`, from its first token to its end.
    pub(super) fn node_span(&self, node: Node) -> Result<Span, CompilerFailure> {
        self.span_of_range(node, self.token_start(node), node.end(self.ast))
    }

    /// `Stop::Covered` where an error covers the refusal of `node` for its
    /// facts ([`is_covered`](Self::is_covered)), the failure of its span,
    /// or `None`.
    pub(super) fn covered_stop(&mut self, node: Node) -> Option<Stop> {
        match self.is_covered(node) {
            Ok(true) => Some(Stop::Covered),
            Ok(false) => None,
            Err(failure) => Some(Stop::Failed(failure)),
        }
    }

    /// Declares the value `mangled`, named at `name`: `None`, or the span
    /// of the name that declared it first.
    fn declare_value(
        &mut self,
        mangled: &MangledName,
        name: Node,
    ) -> Result<Option<Span>, CompilerFailure> {
        if let Some(first) = self.declared_values.get(mangled) {
            return Ok(Some(*first));
        }
        let span = self.node_span(name)?;
        self.declared_values.insert(mangled.clone(), span);
        Ok(None)
    }

    /// Declares the global `mangled`, named at `name`, where the tree
    /// declares no value of that name yet: whether it did.
    pub(super) fn declare_global_name(
        &mut self,
        mangled: &MangledName,
        name: Node,
    ) -> Result<bool, CompilerFailure> {
        Ok(self.declare_value(mangled, name)?.is_none())
    }

    /// The stop of a declaration of a name the tree already declares,
    /// whose name is `name` and was first declared at `first`: the pin
    /// reports the conflict at each declaration (TS2393, TS2451, TS2300),
    /// and an error at either covers it (no suppression directive hides
    /// one, row `suppression-directives`); where neither is within an
    /// error, a defence, it is an STC0025 error of its own, never a tree of
    /// two declarations of one name.
    pub(super) fn redeclared(&mut self, name: Node, first: Span) -> Stop {
        if self.covering.is_within(first) {
            return Stop::Covered;
        }
        if let Some(stop) = self.covered_stop(name) {
            return stop;
        }
        let text = literal_text(name.text(self.ast));
        self.refuse_syntax(name, &format!("a second declaration of `{text}`"))
    }

    /// Whether an error reported before the lowering lies inside `node`,
    /// or an expression the checker typed with its error type, so that a
    /// refusal of `node` for its facts is no error of its own. A call is
    /// refused for its callee or the signature it resolved to, an operator
    /// for its operands' types: an error that lies inside an argument or
    /// an operand but is not at it is that expression's own, no cause of
    /// the refusal (one at an operand, or an operand of the error type, is
    /// what the operator's refusal reads; one at an argument the call
    /// rejects is a call that matched no signature, a placeholder before).
    ///
    /// Beside those, a read inside it of a name whose declaration holds an
    /// error (`covering`'s tainted reads: a value of a type the error made,
    /// I-200, I-264, I-366), outside the operands and arguments as an error
    /// is, or inside an operand the checker typed `any`; such a declaration
    /// or its name itself (what it declares is of that type); and an error
    /// at an expression that only wraps `node` as a call's callee
    /// (parentheses, a cast, `satisfies`, `!`), which is about the value
    /// `node` gives the call (I-436, I-440).
    pub(super) fn is_covered(&mut self, node: Node) -> Result<bool, CompilerFailure> {
        if !self.covering.has_errors() {
            return Ok(false);
        }
        // (A `||` or a `??` of its left operand's type is refused for that one:
        // an error in the right one, `Map || nope`, covers nothing.)
        let mut node = node;
        while super::covering::is_left_alone(self.ast, self.checker, node) {
            if self.covering.is_at(self.node_span(node)?) || self.is_reported_at_wrapper(node)? {
                return Ok(true);
            }
            node = crate::ast::skip_parentheses(self.ast, node.left(self.ast));
        }
        let span = self.node_span(node)?;
        if self.is_reported_at_wrapper(node)?
            || self.covering.is_tainted_declaration(span)
            || self.reads_through_error_bound(node)
        {
            return Ok(true);
        }
        let ast = self.ast;
        let Some(Holes {
            operands,
            holes,
            operator,
            reads_inside,
        }) = self.holes(node)?
        else {
            return Ok(self.covering.is_within(span) || self.covering.is_tainted_within(span));
        };
        let tainted_holes: &[Span] = if reads_inside { &[] } else { &holes };
        if self.covering.is_within_outside(span, &holes, operator)
            || self.covering.is_tainted_within_outside(span, tainted_holes)
        {
            return Ok(true);
        }
        // An operand of `any` that holds such a read: the `any` the error
        // made, which the operator's refusal reads (I-200). And an operand
        // that is a closure of a type that holds an `any` (`() => any[]`)
        // whose type an error decides, which made it (`f ?? (() =>
        // [...5])`, `h ?? (() => [f(1)])`, I-491).
        // (The operand of a logical operator, whose type the operator's is
        // made of, wherever it holds the `any`: `h ?? (() => 1)` of an `h`
        // of a cast's `() => any`, I-761.)
        if operator {
            let logical = node.kind(ast) == SyntaxKind::BinaryExpression
                && matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::BarBarToken
                        | SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::QuestionQuestionToken
                );
            for (operand, hole) in operands.iter().zip(&holes) {
                let Some(ty) = self
                    .expression_facts(crate::ast::skip_parentheses(ast, *operand))
                    .map(|facts| facts.ty)
                else {
                    continue;
                };
                let any = self.checker.ty(ty).flags.intersects(TypeFlags::ANY);
                let holding =
                    any || (logical && super::covering::holds_any(self.checker, ty) == Some(true));
                // (An `any` a narrowing makes, `x.v` of an `x` narrowed to
                // `Sub<any>`, is the error's at the narrowed read: I-761.)
                if holding && self.covering.is_tainted_within(*hole)
                    || any && self.covering.is_within(*hole)
                {
                    return Ok(true);
                }
                // (A closure the error's `any` holds is one an error decides
                // the type of: of what it returns or its parameters, not an
                // error elsewhere in its body, `() => { nope; return 1 as any;
                // }`.)
                let inner = crate::ast::skip_parentheses(ast, *operand);
                let closure = matches!(
                    inner.kind(ast),
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                ) && self.covering.is_tainted_declaration(self.node_span(inner)?);
                if closure && super::covering::holds_any(self.checker, ty) == Some(true) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether what the refusal of `node` for its facts reads (a member's or
    /// an element's receiver, a call's callee and its receiver, an
    /// operator's operands) is a value of a type parameter whose bound is
    /// the checker's error type (`T extends Nope`), or of a union of one:
    /// the error at the bound decides what the value has (I-599).
    fn reads_through_error_bound(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let node = crate::ast::skip_parentheses(ast, node);
        // (An object pattern's element, or its name: of the value taken
        // apart.)
        let element = if node.kind(ast) == SyntaxKind::BindingElement {
            node
        } else {
            node.parent(ast)
        };
        if element.is_some()
            && element.kind(ast) == SyntaxKind::BindingElement
            && (element == node || element.name(ast) == node)
        {
            let holder = element.parent(ast).parent(ast);
            let value = self
                .checker
                .get_type_for_binding_element_parent(holder, crate::prelude::CheckMode::NORMAL);
            return value.is_some() && self.is_of_error_bound(value);
        }
        let read = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                vec![node.expression(ast)]
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                let callee = crate::ast::skip_parentheses(ast, node.expression(ast));
                let receiver = matches!(
                    callee.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                )
                .then(|| callee.expression(ast));
                std::iter::once(callee).chain(receiver).collect()
            }
            SyntaxKind::BinaryExpression => vec![node.left(ast), node.right(ast)],
            SyntaxKind::PrefixUnaryExpression => vec![node.operand(ast)],
            _ => return false,
        };
        read.into_iter().any(|read| {
            let read = crate::ast::skip_parentheses(ast, read);
            self.expression_facts(read)
                .map(|facts| facts.ty)
                .is_some_and(|ty| self.is_of_error_bound(ty))
        })
    }

    /// Whether `t` is a type parameter whose bound, or the bound of the one
    /// it is bounded by, is the checker's error type, or a union or an
    /// intersection of one.
    fn is_of_error_bound(&mut self, t: TypeId) -> bool {
        let parts = match &self.checker.ty(t).data {
            crate::prelude::TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            crate::prelude::TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => vec![t],
        };
        let mut seen = FxHashSet::default();
        for mut part in parts {
            while self
                .checker
                .ty(part)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
                && seen.insert(part)
            {
                let bound = self.checker.get_constraint_of_type_parameter(part);
                if bound.is_nil() {
                    break;
                }
                if self.checker.is_error_type(bound) {
                    return true;
                }
                part = bound;
            }
        }
        false
    }

    /// Whether a read of a type an error made lies within `node`, as
    /// [`is_covered`](Self::is_covered) takes it (outside its operands and
    /// arguments, but a call's that infers its type arguments).
    fn is_tainted_cover(&mut self, node: Node, span: Span) -> Result<bool, CompilerFailure> {
        Ok(match self.holes(node)? {
            Some(Holes {
                reads_inside: false,
                holes,
                ..
            }) => self.covering.is_tainted_within_outside(span, &holes),
            _ => self.covering.is_tainted_within(span),
        })
    }

    /// The operands or arguments of the call or operator `node`, whose
    /// errors inside are their own ([`is_covered`](Self::is_covered)),
    /// with their spans; `None` for any other node.
    fn holes(&mut self, node: Node) -> Result<Option<Holes>, CompilerFailure> {
        let ast = self.ast;
        let operands: Vec<Node> = match node.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                node.arguments(ast).iter().collect()
            }
            // A tagged template's arguments are its template and what is
            // in it (`templates`).
            SyntaxKind::TaggedTemplateExpression => vec![node.template(ast)],
            SyntaxKind::BinaryExpression => vec![node.left(ast), node.right(ast)],
            SyntaxKind::PrefixUnaryExpression => vec![node.operand(ast)],
            // A conditional's condition is no part of its value (I-524).
            SyntaxKind::ConditionalExpression => vec![node.condition(ast)],
            // A member of a cast is read of the type the cast writes,
            // whatever its operand is (`(f(1) as any).x`, I-543): the
            // operand's errors are its own.
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let receiver = crate::ast::skip_parentheses(ast, node.expression(ast));
                if !self.is_cast(receiver) || super::covering::is_const_assertion(ast, receiver) {
                    return Ok(None);
                }
                vec![receiver.expression(ast)]
            }
            // An object literal's property a later member writes again is
            // no part of its type (`{ a: s, ...{ a: f(1) } }`, I-543).
            SyntaxKind::ObjectLiteralExpression => {
                let mut overwritten = Vec::new();
                for property in node.properties(ast).iter() {
                    if self.covering.is_overwritten(self.node_span(property)?) {
                        overwritten.push(property);
                    }
                }
                if overwritten.is_empty() {
                    return Ok(None);
                }
                overwritten
            }
            _ => return Ok(None),
        };
        let operator = matches!(
            node.kind(ast),
            SyntaxKind::BinaryExpression | SyntaxKind::PrefixUnaryExpression
        );
        let mut holes = Vec::with_capacity(operands.len());
        for operand in &operands {
            holes.push(self.node_span(*operand)?);
        }
        // A generic call whose type arguments the checker infers: its
        // arguments decide its type, and a read inside one of a type an
        // error made may be what the call's type holds (I-458: `new Map([[1,
        // f(1)]])`, `xs.map(() => f(1))` of an `f` of an implicit `any`).
        let reads_inside =
            !operator && super::covering::infers_type_arguments(ast, self.checker, node);
        Ok(Some(Holes {
            operands,
            holes,
            operator,
            reads_inside,
        }))
    }

    /// Whether an error is reported at an expression that only wraps
    /// `node` (parentheses, a cast `as` or `<T>`, `satisfies` or `!` whose
    /// operand is the wrapped expression) where the outermost is a call's
    /// callee: the call's error at its callee (TS2352, a cast of it
    /// TypeScript rejects) is about the value `node` gives it, which the
    /// call reads (I-440). (Of a value the program uses otherwise, `const f
    /// = (c.m as F)`, the wrapper's error is not what refuses `node`: it
    /// stays refused once the error is fixed.) An error of a callee that may
    /// be `undefined` (TS2722) covers nothing: its call is lowered as the
    /// error's fix writes it, and what that refuses stays refused once the
    /// error is fixed (I-436, I-455), nor does an error of another code
    /// beside it at the same wrapper (TS2532 of the chain's `undefined`).
    /// Bounded by the source's size.
    fn is_reported_at_wrapper(&self, node: Node) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        let mut wrappers = Vec::new();
        let mut inner = node;
        loop {
            let outer = inner.parent(ast);
            let wraps = matches!(
                outer.kind(ast),
                SyntaxKind::ParenthesizedExpression
                    | SyntaxKind::AsExpression
                    | SyntaxKind::TypeAssertionExpression
                    | SyntaxKind::SatisfiesExpression
                    | SyntaxKind::NonNullExpression
            ) && outer.expression(ast) == inner;
            if !wraps {
                break;
            }
            wrappers.push(outer);
            inner = outer;
        }
        let call = inner.parent(ast);
        if wrappers.is_empty()
            || call.kind(ast) != SyntaxKind::CallExpression
            || call.expression(ast) != inner
        {
            return Ok(false);
        }
        // (A call of a value that may be `undefined` is lowered as its fix
        // writes it, whose refusals are the call's own: `chains`'
        // `parenthesized_member_chain`, I-455.)
        for wrapper in wrappers {
            let span = self.node_span(wrapper)?;
            if self.covering.is_other_than_nullish_call_at(span)
                && !self.covering.is_nullish_call_at(span)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The errors reported before the lowering.
    pub(super) fn covering(&self) -> &Covering {
        &self.covering
    }

    /// The caller's files of the program.
    pub(super) fn files(&self) -> &Files<'_> {
        self.files
    }

    /// Whether the check before the lowering reported an error.
    pub(super) fn checked(&self) -> super::Checked {
        super::Checked::of(&self.covering)
    }

    /// [`refuse`](Self::refuse) with a `note`, at the construct, of the facts
    /// behind it.
    pub(super) fn refuse_with_note(&mut self, node: Node, construct: &str, note: String) -> Stop {
        self.refuse_noted(node, construct, None, (None, note))
    }

    /// [`refuse_with_note`](Self::refuse_with_note) of a construct whose
    /// refusal no read of a type an error made covers (one that holds the
    /// error's `any` beside the part that decides it), only an error
    /// inside it.
    pub(super) fn refuse_unless_within_with_note(
        &mut self,
        node: Node,
        construct: &str,
        note: String,
    ) -> Stop {
        if self.covering.has_errors() {
            match self.node_span(node) {
                Ok(span) if self.covering.is_within(span) => return Stop::Covered,
                Ok(_) => {}
                Err(failure) => return Stop::Failed(failure),
            }
        }
        self.report_noted(node, construct, None, (None, note))
    }

    /// [`refuse_with_note`](Self::refuse_with_note) of the member access
    /// `node`, refused for the member it names: covered by an error reported
    /// at it, past its receiver or at a cast that wraps it as a callee
    /// ([`Self::is_reported_at_wrapper`]), not by one in the receiver nor by
    /// what an error makes of its type.
    pub(super) fn refuse_unless_at_member(
        &mut self,
        node: Node,
        construct: &str,
        note: String,
    ) -> Stop {
        if self.covering.has_errors() {
            let spans = self
                .node_span(node)
                .and_then(|span| Ok((span, self.node_span(node.expression(self.ast))?)));
            match spans {
                Ok((span, receiver)) if self.covering.is_within_but_not(span, receiver) => {
                    return Stop::Covered;
                }
                Ok(_) => {}
                Err(failure) => return Stop::Failed(failure),
            }
            match self.is_reported_at_wrapper(node) {
                Ok(true) => return Stop::Covered,
                Ok(false) => {}
                Err(failure) => return Stop::Failed(failure),
            }
        }
        self.report_noted(node, construct, None, (None, note))
    }

    /// [`refuse`](Self::refuse) with a `note` at `note_at` (the
    /// construct's span where none), and `help` in the place of the
    /// lowering's own where one is given.
    fn refuse_noted(
        &mut self,
        node: Node,
        construct: &str,
        help: Option<String>,
        (note_at, note): (Option<Span>, String),
    ) -> Stop {
        if let Some(stop) = self.covered_stop(node) {
            return stop;
        }
        self.report_noted(node, construct, help, (note_at, note))
    }

    /// The STC0025 error of `construct` at `node`, with `help` in the place
    /// of the lowering's own where one is given and a `note` at `note_at`
    /// (the construct's span where none), whatever covers it.
    fn report_noted(
        &mut self,
        node: Node,
        construct: &str,
        help: Option<String>,
        (note_at, note): (Option<Span>, String),
    ) -> Stop {
        match super::not_lowered(self.files, node, construct, self.checked()) {
            Ok(mut diagnostic) => {
                if let Some(help) = help {
                    diagnostic.help = vec![Help::Note { text: help }];
                }
                let at = note_at.unwrap_or(diagnostic.span);
                diagnostic = diagnostic.with_related(at, note);
                self.refusals.push(diagnostic);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The STC0025 error of a construct the operator rejects in `submilli`
    /// mode (an O-row whose rule is not built yet) at `node`, with the
    /// row's `help` in the place of the lowering's own, and a `note` at
    /// `note_at` (the place that makes the construct, its repair).
    pub(super) fn refuse_rejected(
        &mut self,
        node: Node,
        construct: &str,
        help: String,
        (note_at, note): (Span, String),
    ) -> Stop {
        self.refuse_noted(node, construct, Some(help), (Some(note_at), note))
    }

    /// The error of `code`, a rule of a row the lowering decides, at `node`:
    /// `message`, with the rule's `help` and a `note` of the repair at
    /// `note_at`; covered as [`refuse`](Self::refuse)'s is.
    pub(super) fn reject(
        &mut self,
        node: Node,
        code: Stc,
        message: String,
        help: String,
        (note_at, note): (Span, String),
    ) -> Stop {
        if let Some(stop) = self.covered_stop(node) {
            return stop;
        }
        self.reject_past_cover(node, code, message, help, (note_at, note))
    }

    /// [`Self::reject`] of what no error inside `node` made: one at `node`
    /// itself alone covers it.
    pub(super) fn reject_past_cover(
        &mut self,
        node: Node,
        code: Stc,
        message: String,
        help: String,
        (note_at, note): (Span, String),
    ) -> Stop {
        match self.node_span(node) {
            Ok(span) if self.covering.is_at(span) => Stop::Covered,
            Ok(span) => {
                self.refusals.push(
                    Diagnostic::stc(code, span, message)
                        .with_note(help)
                        .with_related(note_at, note),
                );
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// [`refuse`](Self::refuse) naming `node`'s syntax kind.
    pub(super) fn refuse_kind(&mut self, node: Node) -> Stop {
        // (A read of a property written onto a function, `f.p` or `f["p"]`
        // of a closure: row `function-expando`'s error at the write is its
        // root, as the function's own refusal is, O-84.)
        match self.is_reported_function_property_read(node) {
            Ok(true) => return Stop::Covered,
            Ok(false) => {}
            Err(failure) => return Stop::Failed(failure),
        }
        // An enum's object read off what holds it (`Def.E` of a `static E =
        // E`), or a member of one: the enum as a value (row `enum-forms`).
        let ast = self.ast;
        let read = [
            Some(node),
            (node.kind(ast) == SyntaxKind::PropertyAccessExpression).then(|| node.expression(ast)),
        ];
        let held = read
            .into_iter()
            .flatten()
            .find_map(|read| self.enum_object_of(read));
        let construct = match held {
            Some(name) => format!("the enum `{name}` as a value"),
            None => super::kind_phrase(node.kind(ast)),
        };
        self.refuse(node, &construct)
    }

    /// The name of the enum whose object the expression `node` gives.
    fn enum_object_of(&mut self, node: Node) -> Option<String> {
        let ty = self.expression_facts(node)?.ty;
        let ty = self.checker.ty(ty);
        if ty.symbol.is_nil() || !ty.flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        let symbol = self.checker.sym(ty.symbol);
        symbol
            .flags
            .intersects(crate::prelude::SymbolFlags::ENUM)
            .then(|| literal_text(self.ast.names.text(&symbol.name)))
    }

    /// [`refuse`](Self::refuse) naming the checker's type `t`. A type that
    /// names a type the script declares is no new error: the declaration's
    /// statement is refused, and its error is the root.
    pub(super) fn refuse_type(&mut self, node: Node, t: TypeId) -> Stop {
        let outside = self.outside(t);
        self.refuse_type_outside(node, t, outside)
    }

    /// Whether `t` is the type of a package's function or method
    /// (`generic_conversions::is_package_function_type`): an overloaded
    /// one's value (`ask`, `Array.from`) is lowered (`overload_sets`,
    /// CD-035); a program's own overloads, and a type of several call
    /// signatures written as one, are not.
    pub(super) fn is_package_function_type(&mut self, t: TypeId) -> bool {
        crate::generic_conversions::is_package_function_type(self.checker, self.ast, t)
    }

    /// Whether the written type `written`, an `any` an error makes, takes in a
    /// union a member that applies a declaration of the script refused
    /// elsewhere (`J<number> | X` of a refused `type J<O = symbol>`): the fixed
    /// program stops at it, with that one's error (I-2307).
    pub(super) fn takes_in_rooted_elsewhere(&mut self, written: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![written];
        while let Some(next) = pending.pop() {
            let next = super::alias_operators::skip_parenthesized_types(ast, next);
            if next.kind(ast) == SyntaxKind::UnionType {
                pending.extend(next.types(ast).nodes(ast).iter());
                continue;
            }
            if next == written || !crate::ast::is_type_node(ast, next) {
                continue;
            }
            let ty = self.checker.get_type_from_type_node(next);
            // (A union an alias names is taken in by its members, which keep no
            // name of the alias's, `A | X` of a `type A = J<number> | null`; of
            // one the checker names by no alias, `{ a: symbol | 1 }["a"]`, the
            // first refused decides, a type of its own for itself.)
            let named = self.checker.ty(ty).alias.is_some();
            let members = match &self.checker.ty(ty).data {
                crate::prelude::TypeData::Union(union) => {
                    Some(union.union_or_intersection.types.to_vec())
                }
                _ => None,
            };
            let refused = match members {
                Some(members) => members
                    .into_iter()
                    .find(|member| matches!(self.lower_type(*member), Ok(None)))
                    .is_some_and(|member| {
                        named
                            || matches!(
                                self.outside(member),
                                super::types::Outside::ScriptDeclaration
                            )
                    }),
                None => {
                    let outside = self.outside(ty);
                    matches!(outside, super::types::Outside::ScriptDeclaration)
                        && matches!(self.lower_type(ty), Ok(None))
                        && !self.is_rooted_type(ty, outside, next)
                        && !self.names_past_class(ty)
                }
            };
            if refused && self.own_application(next) == Application::Elsewhere {
                return true;
            }
        }
        false
    }

    /// The stop of a use of a declaration of the script refused elsewhere, whose
    /// error is its root.
    pub(super) fn stop_elsewhere(&mut self) -> Stop {
        self.note_rooted_elsewhere();
        self.rooted_search.note_refused_through();
        Stop::Refused
    }

    /// [`refuse_type`](Self::refuse_type) of `t`, which is outside the
    /// subset as `outside` says.
    pub(super) fn refuse_type_outside(
        &mut self,
        node: Node,
        t: TypeId,
        outside: super::types::Outside,
    ) -> Stop {
        match outside {
            // (A cast to a declaration of the script refused through the
            // alias, applied to a part refused for itself, `null! as
            // I<symbol>`, as an annotation of it, I-539.)
            super::types::Outside::ScriptDeclaration
                if matches!(
                    node.kind(self.ast),
                    SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                ) && self.own_application(node.type_(self.ast)) != Application::Elsewhere => {}
            // (The type of a refused alias of the script, one of a type of
            // its own, `type F = (x: S) => S`, whose use is the alias's
            // too: as below, I-534.)
            super::types::Outside::ScriptDeclaration if self.is_rooted_type(t, outside, node) => {
                return self.refuse_rooted(node);
            }
            // (A type of the class whose bodies are walked past its stop,
            // which the fixed program lowers: its stop's, INT-110.)
            super::types::Outside::ScriptDeclaration if self.names_past_class(t) => {
                return self.refuse_rooted(node);
            }
            // (One that applies a declaration of the script to a part
            // refused for itself is refused for itself too, I-539.)
            super::types::Outside::ScriptDeclaration => match self.own_application(node) {
                Application::Own => {}
                Application::Covered => return Stop::Covered,
                Application::Elsewhere => return self.stop_elsewhere(),
            },
            super::types::Outside::Unsupplied(placeholder) => {
                if let Some(stop) = self.refuse_unsupplied(node, placeholder) {
                    return stop;
                }
            }
            super::types::Outside::Circular(placeholder) => {
                if let Some(stop) = self.refuse_circular(node, placeholder) {
                    return stop;
                }
            }
            super::types::Outside::ArgumentsObject => return self.refuse_arguments_object(node),
            // (Written through an alias of the script whose own type reached
            // the limit, reported there: the alias's, as below.)
            super::types::Outside::InstantiationLimit if self.is_rooted_type(t, outside, node) => {
                return self.refuse_rooted(node);
            }
            super::types::Outside::InstantiationLimit => {
                return self.report_instantiation_limit(node);
            }
            super::types::Outside::TemplateStrings => {
                return self.refuse_template_strings_type(node);
            }
            super::types::Outside::VariadicTuple
            | super::types::Outside::RestTuple
            | super::types::Outside::RestElementInstance
            | super::types::Outside::Overloads => {
                // (A tuple of a rest element a reference row `tuple-rest`'s
                // rule reported is, a use of an alias of it far from the
                // reference: that error's, D-867.)
                if matches!(outside, super::types::Outside::RestTuple)
                    && self.is_made_by_reported_form(t)
                {
                    return Stop::Covered;
                }
                let text = self.type_text(t);
                let construct = format!("the type `{text}`");
                let note = match outside {
                    super::types::Outside::Overloads => {
                        "a type of several call signatures (an overloaded function's value, or a \
                         type literal of repeated call signatures) has no form in the runtime's \
                         typed AST (row `overloads`, the operator's O-48: its contract form is \
                         EXT-001's, and the Cargo feature `overloads` lifts the syntax gate \
                         only); call an overloaded function where it is named, or use a \
                         function type of one signature"
                            .to_string()
                    }
                    super::types::Outside::RestElementInstance => format!(
                        "`{text}` binds a type parameter that its declaration writes as a \
                         variadic element beside fixed ones (`[string, ...A]`), or passes where \
                         this compiler cannot decide whether it is one, to a type argument that \
                         may make that element a rest element; a tuple of a rest element has \
                         no form in the runtime's typed AST ({TUPLE_REST_NOTE}); give that \
                         type parameter a tuple of fixed elements"
                    ),
                    super::types::Outside::RestTuple if self.checker.is_tuple_type(t) => {
                        let elements = self.elements_text(t);
                        format!(
                            "a tuple of a rest element (`{text}`, as an array makes a variadic \
                             element) has no form in the runtime's typed AST \
                             ({TUPLE_REST_NOTE}); give the value the array type its elements \
                             are of (`{elements}`), or a tuple of fixed elements"
                        )
                    }
                    // (A type that holds one: the tuple is a part of it.)
                    super::types::Outside::RestTuple => format!(
                        "`{text}` holds a tuple of a rest element (`[string, ...number[]]`, as \
                         an array makes a variadic element), which has no form in the \
                         runtime's typed AST ({TUPLE_REST_NOTE}); give that tuple the array \
                         type its elements are of (`(string | number)[]`), or a tuple of fixed \
                         elements"
                    ),
                    _ => "the runtime's typed AST has a tuple of one variadic element with \
                          required elements alone after it (`[string, ...U, boolean]`), and no \
                          form for two variadic elements or an optional element after one \
                          (`[...T, ...U]`, `[...U, number?]`; the operator's decision on \
                          CD-034, owner EXT-001); give the value the array type its elements are of \
                          (`unknown[]`), or one variadic element"
                        .to_string(),
                };
                return self.refuse_shape(node, &construct, note);
            }
            // Written through an alias that was refused, the alias's where
            // the alias is its whole cause (`alias_roots`, I-456, I-482).
            // (Beside a declaration of the script refused otherwise, that
            // refusal's, as in the fixed program, I-551.)
            super::types::Outside::Unexpressed(_) => match self.rooting(node) {
                Rooting::Alone => return self.refuse_rooted(node),
                Rooting::BesideDeclaration => return self.refused_elsewhere(),
                Rooting::None => {}
            },
        }
        self.refuse_type_for_itself(node, t)
    }

    /// The checker's error of its instantiation limit, which a question
    /// of the lowering's reached on a type at `node` (I-108, D-907),
    /// reported at `node` under the checker's code and text: the type
    /// holds the error type that limit gave, a type nested past the
    /// checker's depth, which row `relation-depth` rejects (O-121).
    fn report_instantiation_limit(&mut self, node: Node) -> Stop {
        let Some((code, text)) = self.checker.instantiation_limit_after_check() else {
            return Stop::Failed(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: an instantiation limit's refusal with no limit reached"
                    .to_string(),
            });
        };
        let message = crate::sources::text_of(text);
        let span = match self.node_span(node) {
            Ok(span) => span,
            Err(failure) => return Stop::Failed(failure),
        };
        self.refusals.push(Diagnostic {
            code: crate::diagnostic::Code::Ts(code),
            severity: crate::diagnostic::Severity::Error,
            span,
            message,
            chain: Vec::new(),
            related: Vec::new(),
            help: Vec::new(),
            rule: Some("relation-depth"),
        });
        Stop::Refused
    }

    /// The text of the array type of `t`'s elements (`(number | boolean)[]`
    /// of a `[...number[], boolean]`): the type of a read of `t` by a
    /// number, as an array of it.
    fn elements_text(&mut self, t: TypeId) -> String {
        self.checker.begin_query();
        let number = self.checker.number_type;
        let element = self.checker.get_indexed_access_type_or_undefined(
            t,
            number,
            crate::prelude::AccessFlags::NONE,
            Node::NIL,
            None,
        );
        let element = if element.is_nil() {
            self.checker.unknown_type
        } else {
            element
        };
        let array = self.checker.create_array_type(element);
        self.type_text(array)
    }

    /// The refusal at `node` of `construct`, a shape of no lowering
    /// whatever its parts are (I-528), with `note`: the stop of an error
    /// that covers it, or its diagnostic.
    pub(super) fn refuse_shape(&mut self, node: Node, construct: &str, note: String) -> Stop {
        match self.mixed_cover(node) {
            Ok(Some(true)) => Stop::Covered,
            Ok(Some(false)) => self.report_noted(node, construct, None, (None, note)),
            Ok(None) => self.refuse_with_note(node, construct, note),
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The refusal at `node` of `t`, refused for itself: its error, or the
    /// stop of an error that covers it.
    pub(super) fn refuse_type_for_itself(&mut self, node: Node, t: TypeId) -> Stop {
        if self.holds_reported_this_parameter(t) {
            return self.refused_elsewhere();
        }
        let construct = format!("the type `{}`", self.type_text(t));
        match self.covers_type_refusal(node, t) {
            Ok(true) => Stop::Covered,
            Ok(false) => {
                let cause = self.cause_of_type(t);
                self.refuse_syntax_for(node, &construct, cause)
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The refusal at `node` of the type `t` for its syntax
    /// ([`Self::refuse_syntax`]): no error covers it.
    pub(super) fn refuse_type_uncovered(&mut self, node: Node, t: TypeId) -> Stop {
        let construct = format!("the type `{}`", self.type_text(t));
        let cause = self.cause_of_type(t);
        self.refuse_syntax_for(node, &construct, cause)
    }

    /// The refusal at `node` of the type `t` written `written`, which
    /// lowers but which a refused alias of the script decides (I-536): its
    /// error, naming the type as written, or the stop of an error that
    /// covers it.
    pub(super) fn refuse_written_type(&mut self, node: Node, written: Node, t: TypeId) -> Stop {
        let construct = format!("the type `{}`", self.source_text(written));
        match self.covers_type_refusal(node, t) {
            Ok(true) => Stop::Covered,
            Ok(false) => self.refuse_syntax(node, &construct),
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The refusal of the value `node` of the type `t`, which lowers but
    /// which a refused alias of the script decides ([`Self::is_value_decided`]):
    /// its error, naming the value and the type written of the alias
    /// ([`Self::deciding_type_of`]), or the stop of an error that covers it;
    /// a use of a function so decided is its declaration's
    /// ([`Self::reads_decided_function`]).
    pub(super) fn refuse_decided_value(&mut self, node: Node, t: TypeId) -> Stop {
        if self.reads_decided_function(node) {
            return self.refuse_rooted(node);
        }
        let value = self.source_text(node);
        let construct = match self.deciding_type_of(node, t) {
            Some(written) => format!(
                "the type of `{value}`, which the refused type alias in `{}` decides,",
                self.source_text(written)
            ),
            None => format!("the type of `{value}`"),
        };
        match self.covers_type_refusal(node, t) {
            Ok(true) => Stop::Covered,
            Ok(false) => self.refuse_syntax(node, &construct),
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The stop of `node`, refused for a type written through an alias of
    /// the script that was refused, the alias its whole cause
    /// (`alias_roots`, I-456, I-482): no error of its own; the use is
    /// noted, so that a walk it stops is searched past it (I-534).
    pub(super) fn refuse_rooted(&mut self, node: Node) -> Stop {
        // (An expression's refusals of their own under it are
        // reported, and a declaration's initializer's: the fixed
        // program lowers what is inside, D-626.)
        let ast = self.ast;
        // Each with whether it is walked as a value: a variable's value is,
        // as the fixed program walks it where it is declared (its closure's
        // body too, I-534); the rooted expression itself is gone through.
        // (Not a class field's value: the class is refused, and its bodies
        // are walked past its stop (`classes`' `walk_past_class_members`),
        // its field's value with its class context; where they are not, the
        // fixed program refuses the class for a refusal of its own and
        // lowers no field's value, I-549.)
        let under = if crate::ast::is_expression_node(ast, node) {
            Some((node, false))
        } else if node.kind(ast) == SyntaxKind::VariableDeclaration
            && node.initializer(ast).is_some()
        {
            Some((node.initializer(ast), true))
        } else if crate::ast::is_type_node(ast, node)
            && node.parent(ast).kind(ast) == SyntaxKind::VariableDeclaration
            && node.parent(ast).type_(ast) == node
            && node.parent(ast).initializer(ast).is_some()
        {
            // (A declaration refused at its annotation: its value.)
            Some((node.parent(ast).initializer(ast), true))
        } else {
            None
        };
        if let Some((under, walk)) = under
            && let Err(failure) = self.search_under_rooted(under, walk)
        {
            return Stop::Failed(failure);
        }
        // (After its search: what that reports is no refusal of the stop's,
        // `RootedSearch::is_rooted_stop`.)
        self.note_rooted_elsewhere();
        let refusals = self.refusal_mark();
        self.rooted_search.note_rooted(node, refusals);
        Stop::Refused
    }

    /// Whether the refusal at `node` of `t`, outside the subset as
    /// `outside` says, is rooted at a refused alias of the script alone: a
    /// type of no lowering written through one (`alias_roots`), or the
    /// alias's own type (`type F = (x: S) => S`, I-534).
    pub(super) fn is_rooted_type(
        &mut self,
        t: TypeId,
        outside: super::types::Outside,
        node: Node,
    ) -> bool {
        match outside {
            super::types::Outside::Unexpressed(_) | super::types::Outside::InstantiationLimit => {
                self.is_rooted_at_refused_alias(node)
            }
            // (Of a refused alias, or of declarations refused for a covered
            // or rooted stop alone, I-542.)
            super::types::Outside::ScriptDeclaration => {
                (self.is_refused_alias_type(t) || self.names_only_rooted_declarations(t))
                    && self.is_rooted_at_refused_alias(node)
            }
            _ => false,
        }
    }

    /// Whether every declaration of the script that the type `t` names and
    /// that was refused is a root (`is_root_declaration`: a refused alias
    /// of no type parameters, or one refused for a covered or rooted stop
    /// alone, or only through such declarations, I-542; or an application
    /// of a generic one so refused, `is_generic_root`, I-551), and one is:
    /// as a part of a union or an intersection, the operand of `keyof` or
    /// of an indexed access, a type argument, or an anonymous object
    /// type's member, the value of its index signatures, or a parameter or
    /// the result of its signatures, at most [`MAX_ROOTED_TYPE_PARTS`] parts taken in (past them,
    /// no: the refusal is the declarations', as at the base).
    pub(super) fn names_only_rooted_declarations(&mut self, t: TypeId) -> bool {
        use crate::prelude::{ObjectFlags, SignatureKind, TypeData, TypeFlags};
        let Some(script) = self.library.script() else {
            return false;
        };
        let mut seen = FxHashSet::default();
        let mut pending = vec![t];
        let mut taken = 1usize;
        let mut found = false;
        while let Some(t) = pending.pop() {
            if !seen.insert(t) {
                continue;
            }
            // A refused declaration it names: an alias's label first, its
            // body no part of the use.
            let alias = self.checker.ty(t).alias.as_ref().map(|alias| alias.symbol);
            let symbol = self.checker.ty(t).symbol;
            let named = [alias, Some(symbol)]
                .into_iter()
                .flatten()
                .find_map(|symbol| {
                    script
                        .of_symbol(symbol)
                        .filter(|script_type| script_type.is_refused())
                });
            if let Some(script_type) = named {
                let symbol = script_type.symbol;
                let generic = self.is_generic_root(symbol);
                if !generic && !self.is_root_declaration(symbol) {
                    return false;
                }
                found = true;
                // (Of a generic alias, the arguments applied.)
                if alias.is_some() {
                    let arguments = self
                        .checker
                        .ty(t)
                        .alias
                        .as_ref()
                        .filter(|_| generic)
                        .map(|alias| alias.type_arguments.to_vec())
                        .unwrap_or_default();
                    taken = taken.saturating_add(arguments.len());
                    pending.extend(arguments);
                    continue;
                }
            }
            let flags = self.checker.ty(t).flags;
            let object_flags = self.checker.ty(t).object_flags;
            let parts: Vec<TypeId> = if let Some(data) =
                self.checker.ty(t).data.as_union_or_intersection_type()
            {
                data.types.to_vec()
            } else if let TypeData::Index(index) = &self.checker.ty(t).data {
                vec![index.target]
            } else if let TypeData::IndexedAccess(access) = &self.checker.ty(t).data {
                vec![access.object_type, access.index_type]
            } else if object_flags.intersects(ObjectFlags::REFERENCE) {
                self.checker.get_type_arguments(t).to_vec()
            } else if flags.intersects(TypeFlags::OBJECT)
                && object_flags.intersects(ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED)
            {
                let properties = self.checker.get_properties_of_type(t);
                let room = MAX_ROOTED_TYPE_PARTS.saturating_sub(taken);
                let mut types = Vec::new();
                for property in properties.iter().take(room.saturating_add(1)) {
                    types.push(self.checker.get_type_of_symbol(*property));
                }
                // (Its index signatures' too, `{ [k: string]: S }`, I-549.)
                for index in self.checker.get_index_infos_of_type(t).to_vec() {
                    types.push(self.checker.index_info(index).value_type);
                }
                // (Its signatures' too, `(i: I) => number`, I-551.)
                for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                    for signature in self.checker.get_signatures_of_type(t, kind).to_vec() {
                        if types.len() > room {
                            break;
                        }
                        let parameters = self.checker.sig(signature).parameters.to_vec();
                        for parameter in parameters {
                            types.push(self.checker.get_type_of_symbol(parameter));
                        }
                        // (And the bounds of its type parameters.)
                        let own = self.checker.sig(signature).type_parameters.to_vec();
                        for parameter in own {
                            let bound = self.checker.get_constraint_of_type_parameter(parameter);
                            if !bound.is_nil() {
                                types.push(bound);
                            }
                        }
                        types.push(self.checker.get_return_type_of_signature(signature));
                    }
                }
                types
            } else {
                Vec::new()
            };
            taken = taken.saturating_add(parts.len());
            if taken > MAX_ROOTED_TYPE_PARTS {
                return false;
            }
            pending.extend(parts);
        }
        found
    }

    /// Whether `t` is the type of an alias of the script that was
    /// refused (one of a type of its own, which carries the alias).
    fn is_refused_alias_type(&self, t: TypeId) -> bool {
        let Some(alias) = self.checker.ty(t).alias.as_ref() else {
            return false;
        };
        self.library
            .script()
            .and_then(|script| script.of_symbol(alias.symbol))
            .is_some_and(|script_type| {
                script_type.kind() == super::declarations::DeclarationKind::Alias
                    && script_type.is_refused()
            })
    }

    /// Finds what holds a part of its own refused for itself (`covering`'s
    /// `Mixed`), in a program with errors: each part no error decides is
    /// asked whether its type is refused for itself. With `asking` (once
    /// the script's types are declared, where the lowering's answers are
    /// kept), by the lowering's question: a type with no lowering for a
    /// reason of its own (not a refused declaration of the script's, whose
    /// refusal is its root), of no type variable (whose scope the question
    /// is out of) and no error type; without it (while the types are
    /// declared, where a question would change what the builds read), by
    /// the checker's alone: a `symbol`, which has no lowering anywhere
    /// (row `symbols`), or a type that holds one or another shape of none
    /// (`built_types`' `keeps_refused_shape`), so that a class is not built
    /// with a member's result the second pass refuses. Each type is asked once, at most
    /// `MAX_OWN_QUESTIONS` of them.
    fn settle_mixed(&mut self, mut asking: bool) -> Result<(), CompilerFailure> {
        if !self.covering.has_errors() {
            return Ok(());
        }
        let parts: Vec<(usize, Vec<Node>)> = self
            .covering
            .own_parts()
            .map(|(index, nodes)| (index, nodes.to_vec()))
            .collect();
        let asks = asking;
        let mut answers: FxHashMap<TypeId, bool> = FxHashMap::default();
        let mut refused = Vec::new();
        for (index, nodes) in &parts {
            let (index, nodes) = (*index, nodes.as_slice());
            let mut own = false;
            for node in nodes {
                // (A value an error is in or at is the error's, whatever
                // its type: `x = Symbol` of a gate's error.)
                // (Of a `||` or a `??` its left operand alone decides, that one's.)
                let mut value = *node;
                while super::covering::is_left_alone(self.ast, self.checker, value) {
                    value = crate::ast::skip_parentheses(self.ast, value.left(self.ast));
                }
                if self.covering.is_within(self.node_span(value)?) {
                    continue;
                }
                let ty = self.own_type_of(*node);
                let Some(ty) = ty else {
                    continue;
                };
                let answer = match answers.get(&ty) {
                    Some(answer) => *answer,
                    None if answers.len() >= super::covering::MAX_OWN_QUESTIONS => continue,
                    None => {
                        // (Past a type limit the pass asks no more: each
                        // type past it would walk the limit again.)
                        let answer = match self.is_refused_for_itself(ty, asking) {
                            Ok(answer) => answer,
                            Err(_) => {
                                asking = false;
                                false
                            }
                        };
                        answers.insert(ty, answer);
                        answer
                    }
                };
                // (Written through a refused alias of the script, whose
                // refusal is its root, I-482: the alias's.)
                if answer
                    && !self.is_written_through_alias(*node, asking)
                    && !self.is_class_value_of_no_part(*node, ty)?
                {
                    own = true;
                }
            }
            if own {
                refused.push(index);
            }
        }
        // (A value of no written type, whose own type is asked: one made of a
        // refused alias is the alias's, whose refusal is its root.)
        let mut values = Vec::new();
        for (index, node) in self.covering.decided_values() {
            if super::covering::is_of_its_callee(self.ast, self.checker, node) {
                values.push((index, node, node));
            }
        }
        values.extend(self.covering.contextual_reads(self.ast));
        let mut shapes: FxHashMap<TypeId, bool> = FxHashMap::default();
        for (index, node, declared) in values {
            let Some(ty) = self.own_type_of(node) else {
                continue;
            };
            let checker = &mut *self.checker;
            let shaped = *shapes
                .entry(ty)
                .or_insert_with(|| super::built_types::keeps_refused_shape(checker, ty));
            if shaped && !self.is_written_through_alias(declared, asks) {
                refused.push(index);
            }
        }
        let clean = self.clean_uses(&mut answers, asks, asks && !asking)?;
        self.mixed = self.covering.mixed(self.ast, &refused, &clean);
        self.operand_covers.clear();
        Ok(())
    }

    /// The uses (`covering`'s [`Covering::uses`](super::covering::Covering::uses))
    /// of a type of no part refused for itself, whatever the value they read
    /// is of (I-548): `ReturnType<typeof g>`, `number`, of a `g(v: new () =>
    /// number): number`. Asked as [`Self::settle_mixed`] asks a part, with
    /// its `answers` and its bound; a type past a bound is none of these,
    /// nor one not asked yet once a type was past a limit (`limited`).
    fn clean_uses(
        &mut self,
        answers: &mut FxHashMap<TypeId, bool>,
        asking: bool,
        mut limited: bool,
    ) -> Result<FxHashSet<Node>, CompilerFailure> {
        let uses: Vec<(Node, bool)> = self.covering.uses(self.ast).collect();
        let mut kept: FxHashMap<(TypeId, bool), bool> = FxHashMap::default();
        let mut clean = FxHashSet::default();
        for (node, called) in uses {
            let called = called && self.may_give_any(node)?;
            let Some(ty) = self.own_type_of(node) else {
                continue;
            };
            let is_clean = match kept.get(&(ty, called)) {
                Some(answer) => *answer,
                None => {
                    let made = super::covering::holds_any(self.checker, ty) != Some(false);
                    let answer = if called && made {
                        super::built_types::holds_refused_shape(self.checker, ty) == Some(false)
                    } else {
                        !made && self.is_clean_use(ty, answers, asking, &mut limited)
                    };
                    kept.insert((ty, called), answer);
                    answer
                }
            };
            if is_clean {
                clean.insert(node);
            }
        }
        Ok(clean)
    }

    /// Whether an argument of a call of the chain `chain` of members' reads
    /// may give its value an `any`: a closure, by what it returns, or one an
    /// error is in or made; not `[f(1), s].at(0)`'s, whose elements do.
    fn may_give_any(&mut self, chain: Node) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        let mut link = chain;
        loop {
            match link.kind(ast) {
                SyntaxKind::CallExpression => {
                    for argument in link.arguments(ast).iter() {
                        let span = self.node_span(argument)?;
                        if crate::ast::is_function_like(
                            ast,
                            crate::ast::skip_parentheses(ast, argument),
                        ) || self.covering.is_within(span)
                            || self.covering.is_tainted_within(span)
                        {
                            return Ok(true);
                        }
                    }
                }
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression => {}
                _ => return Ok(false),
            }
            link = link.expression(ast);
        }
    }

    /// Whether the type `ty` of a use, of no `any` (which a part refused
    /// for itself may have joined: an element of `[f(1), s]`, an `any[]`),
    /// holds no such part ([`Self::clean_uses`]): no shape the lowering has
    /// no form for (`built_types`), all of them [`Self::settle_mixed`]
    /// finds without `asking`; and with it, a type that lowers.
    fn is_clean_use(
        &mut self,
        ty: TypeId,
        answers: &mut FxHashMap<TypeId, bool>,
        asking: bool,
        limited: &mut bool,
    ) -> bool {
        if super::built_types::holds_refused_shape(self.checker, ty) != Some(false) {
            return false;
        }
        if !asking {
            return true;
        }
        if self.checker.could_contain_type_variables(ty) {
            return false;
        }
        match answers.get(&ty) {
            Some(answer) => !answer,
            None if *limited || answers.len() >= super::covering::MAX_OWN_QUESTIONS => false,
            None => {
                let answer = self.is_refused_for_itself(ty, true).unwrap_or_else(|_| {
                    *limited = true;
                    true
                });
                answers.insert(ty, answer);
                !answer
            }
        }
    }

    /// The checker's type of a part's node (`covering`'s own questions): a
    /// type node's, else the expression's recorded type.
    fn own_type_of(&mut self, node: Node) -> Option<TypeId> {
        if crate::ast::is_type_node(self.ast, node) {
            Some(self.checker.get_type_from_type_node(node))
        } else if node.kind(self.ast) == SyntaxKind::SpreadElement {
            // (A spread element, an array literal's branch, is of what it
            // spreads: `[...nope2]`, I-543.)
            let spread = crate::ast::skip_parentheses(self.ast, node.expression(self.ast));
            self.expression_facts(spread).map(|facts| facts.ty)
        } else {
            self.expression_facts(node).map(|facts| facts.ty)
        }
    }

    /// Whether the part `node` is written through an alias of the script
    /// whose refusal is its root: with `asking`, as the alias-root walk
    /// decides (`alias_roots`); without it, while the aliases are being
    /// declared, where `node` names one (`x: S`).
    fn is_written_through_alias(&mut self, node: Node, asking: bool) -> bool {
        if asking {
            return self.rooting(node) != Rooting::None;
        }
        let ast = self.ast;
        let mut named = node;
        while named.kind(ast) == SyntaxKind::ParenthesizedType {
            named = named.type_(ast);
        }
        if named.kind(ast) != SyntaxKind::TypeReference {
            return false;
        }
        let symbol = self.symbol_at(named.type_name(ast));
        !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::TYPE_ALIAS)
            && self
                .library
                .script()
                .is_some_and(|script| script.of_symbol(symbol).is_some())
    }

    /// Whether the context of the expression `node` holds an `any`: of the
    /// right operand of a `||` or a `??`, the operator's context (TypeScript
    /// gives one of none the left operand's type, which takes nothing).
    fn is_given_to_any(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut given = node;
        loop {
            let around = given.parent(ast);
            let steps = !around.is_nil()
                && match around.kind(ast) {
                    SyntaxKind::ParenthesizedExpression => true,
                    SyntaxKind::BinaryExpression => {
                        around.right(ast) == given
                            && matches!(
                                around.operator_token(ast).kind(ast),
                                SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken
                            )
                    }
                    _ => false,
                };
            if !steps {
                break;
            }
            given = around;
        }
        let contextual = self
            .expression_facts(crate::ast::skip_parentheses(ast, given))
            .and_then(|facts| facts.contextual);
        contextual.is_some_and(|ty| super::covering::holds_any(self.checker, ty) == Some(true))
    }

    /// Whether the value `node`, of the type `ty`, is a class's own (`Map`)
    /// that makes nothing around it refused: one of a type its place does not
    /// take, whose error is at the name of the property it is of
    /// (`elaborateError`, `{ a: Map }` of an `{ a: number }`), or one an operator
    /// takes in beside a written `any` ([`Self::is_beside_written_any`]).
    fn is_class_value_of_no_part(
        &mut self,
        node: Node,
        ty: TypeId,
    ) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        let mut around = node.parent(ast);
        while !around.is_nil() && around.kind(ast) == SyntaxKind::ParenthesizedExpression {
            around = around.parent(ast);
        }
        Ok(!around.is_nil()
            && around.kind(ast) == SyntaxKind::PropertyAssignment
            && super::built_types::holds_class_value(self.checker, ty)
            && self.covering.is_at(self.node_span(around.name(ast))?)
            || super::built_types::is_class_value(self.checker, ty)
                && self.is_beside_written_any(node)?)
    }

    /// Whether the checker's type `t` of a part no error decides is refused
    /// for itself ([`Self::settle_mixed`]).
    /// A type past the contract's limits is no part of its own; the
    /// limit is returned, after which the pass asks no more (the lowering
    /// reports it where it lowers the type).
    fn is_refused_for_itself(
        &mut self,
        t: TypeId,
        asking: bool,
    ) -> Result<bool, super::types::TypeLimit> {
        let flags = self.checker.ty(t).flags;
        if flags.intersects(TypeFlags::ES_SYMBOL_LIKE) {
            return Ok(true);
        }
        if self.checker.is_error_type(t) {
            return Ok(false);
        }
        // (The checker says so of any object type written or made in the
        // script: a shape of no lowering in it is one whatever they are. But
        // a function's, a callback's, is its parameters' too, which the call
        // that takes it keeps nothing of; and a class's value, `{ a: Map }`,
        // is refused where it is lowered, unless an error is at its place. The
        // checker alone tells it, so both passes do: a class built with a
        // result of such a part would be refused once its body is lowered.)
        if self.checker.could_contain_type_variables(t) {
            let calls = crate::prelude::SignatureKind::CALL;
            return Ok(self.checker.get_signatures_of_type(t, calls).is_empty()
                && super::built_types::keeps_refused_shape(self.checker, t));
        }
        if !asking {
            return Ok(super::built_types::keeps_refused_shape(self.checker, t));
        }
        Ok(match self.lowers(t)? {
            true => false,
            false => self.kept_outside(t) != super::types::Outside::ScriptDeclaration,
        })
    }

    /// Whether the checker's type `t` of `node` holds its error type where
    /// what decides `node` holds a part of its own (`is_mixed_within`: a
    /// class expression's value, a type of no form): the fixed program
    /// refuses that part, whatever the error's type is (I-543).
    pub(super) fn is_mixed_error_type(
        &mut self,
        t: TypeId,
        node: Node,
    ) -> Result<bool, CompilerFailure> {
        if super::covering::holds_error_type(self.checker, t) != Some(true) {
            return Ok(false);
        }
        let span = self.node_span(node)?;
        self.is_mixed_within(node, span)
    }

    /// [`Self::is_mixed_within`] of `node` at its own span.
    pub(super) fn is_mixed_node(&mut self, node: Node) -> Result<bool, CompilerFailure> {
        let span = self.node_span(node)?;
        self.is_mixed_within(node, span)
    }

    /// Whether `node`, of `span`, holds a part of its own refused for
    /// itself (`covering`'s `Mixed`): it is such a declaration or part, or
    /// such a part of a type (a parameter of a function type, a member of
    /// an object literal) or a read of one lies within it, outside its
    /// operands and arguments as [`is_covered`](Self::is_covered) takes
    /// them, nor in the body of a function inside it (whose statements are
    /// no part of its type, I-541). Its refusal stays once
    /// the program's errors are fixed, and no error inside it covers it
    /// (I-524).
    fn is_mixed_within(&mut self, node: Node, span: Span) -> Result<bool, CompilerFailure> {
        if self.mixed.is_declaration(span) {
            return Ok(true);
        }
        let holes = match self.holes(node)? {
            Some(Holes {
                reads_inside: false,
                holes,
                ..
            }) => holes,
            _ => Vec::new(),
        };
        Ok(self.mixed.is_within_outside(span, &holes))
    }

    /// Whether an error reported before the lowering covers the refusal of
    /// `node` for the checker's type `t` (INT-026's rule, by what decides
    /// the type, I-486): an error inside `node` covers it only where it
    /// may have made `t`, which then holds an `any` or the error type
    /// (`covering::holds_any`; undecided past its bound, as made), and,
    /// at a declaration the covering walk met, where the walk found an
    /// error that decides its type (a method signature's implicit `any`
    /// is no error of its type parameter's constraint). Else an error at
    /// `node` itself or at an expression that only wraps it as a callee
    /// covers it ([`is_covered`](Self::is_covered)'s first rules), and,
    /// but at such a declaration, an error inside it in an argument of a
    /// call that infers its type arguments (`{ r: g(nope) }` of a `g<T>(x:
    /// T): (keyof T)[]`, the error's `any` instantiated), a read inside it
    /// of a name whose type an error made (the walk's tainted reads, of a
    /// type of no `any` where an
    /// instantiation maps the error's `any` to one: `(keyof T)[]` of a
    /// `g(f(1))`, or a predicate of no parameter), and an error inside it
    /// that makes a type of no `any` (a rule's or a gate's, or the
    /// checker's in a type node: `keyof Nope`,
    /// `covering`'s `is_writing_error_within`): a value's type of no `any`
    /// is no type an error made (`(x = nope) => s`'s `symbol`, I-490; `{
    /// g: () => symbol }` of a `g` whose body holds an error, I-484), and
    /// the refusal stays once the error is fixed.
    pub(super) fn covers_type_refusal(
        &mut self,
        node: Node,
        t: TypeId,
    ) -> Result<bool, CompilerFailure> {
        if !self.covering.has_errors() {
            return Ok(false);
        }
        // (A type written with a name the check resolves to nothing is that
        // name's error's, wherever it is: `React.X<A>` of a module that is
        // not found.)
        let unresolved =
            node.kind(self.ast) == SyntaxKind::TypeReference && self.checker.is_error_type(t);
        if unresolved
            || self.is_made_by_reported_form(t)
            || self.is_covered_in_own_header(node, t)?
            || self.is_covered_in_applied_alias(node, t)?
        {
            return Ok(true);
        }
        if self.is_application_of_own_body(node, t)? {
            return Ok(false);
        }
        let span = self.node_span(node)?;
        // (A cast's type is the type it writes, whatever its operand is: it
        // stays refused once an error in the operand is fixed, covered by an
        // error in what it writes (or a read there of a type an error made,
        // `as typeof v`) or at the cast but its conversion, I-524, I-532. A
        // `const` assertion's type is its operand's.)
        if self.is_cast(node)
            && !super::covering::is_const_assertion(self.ast, node)
            && self.expression_facts(node).map(|facts| facts.ty) == Some(t)
        {
            let written_type = node.type_(self.ast);
            let written = self.node_span(written_type)?;
            // (One that writes a shape of no lowering whatever its parts
            // are, `as [number, ...T[]]`, stays refused once an error in a
            // part is fixed, I-528.)
            if self.is_mixed_within(written_type, written)? {
                return Ok(self.covering.is_other_than_conversion_at(span)
                    || self.is_reported_at_wrapper(node)?);
            }
            return Ok(self.covering.is_other_than_conversion_at(span)
                || self.is_reported_at_wrapper(node)?
                || self.covering.is_within(written)
                || self.covering.is_tainted_within(written));
        }
        // (An `any` a circular read made on its value's way, or that a call
        // of one gives, a callback of it too, whose declaration has no error
        // of its own.)
        if (self.covering.is_on_circular_way(node) || self.covering.is_of_circular_call(span))
            && super::covering::holds_any(self.checker, t) == Some(true)
        {
            return Ok(true);
        }
        if let Some(covered) = self.mixed_cover(node)? {
            return Ok(covered);
        }
        let undecided = self.covering.is_undecided_declaration(span);
        let made = super::covering::holds_any(self.checker, t) != Some(false);
        // (A type that holds itself through a generic signature has no
        // lowering whatever its parts are, the `any` an error made among
        // them: it stays refused once the errors are fixed, covered by an
        // error at it or at its callee's wrapper alone, I-528.)
        if made
            && !undecided
            && matches!(
                self.kept_outside(t),
                super::types::Outside::Unexpressed(
                    super::types::Cause::HeldThroughGenericSignature
                )
            )
        {
            return Ok((self.covering.is_at(span) && !self.is_cast(node))
                || self.is_reported_at_wrapper(node)?);
        }
        if made && !undecided {
            // (An assignment's type is its value's, `(o = c)`.)
            // (One that a context of an `any` takes, `take(x)` of an `x: any`,
            // where row `any-ban` reports the context's alone.)
            let valued = assigned_value(self.ast, node);
            return Ok(self.is_covered(node)?
                || (valued != node && self.is_covered(valued)?)
                || self.is_given_to_any(node));
        }
        // (A cast's type is written: TS2352 at it is about the conversion,
        // and the type it writes stays refused once that is fixed, I-524.)
        let at = if self.is_cast(node) {
            self.covering.is_other_than_conversion_at(span)
        } else {
            self.covering.is_at(span)
        };
        if at || self.is_reported_at_wrapper(node)? {
            return Ok(true);
        }
        // (A declaration an error decides the type of, through what it
        // returns or its annotation, is of a type the error made: `x:
        // Function` beside a gate's error, then `return x`.)
        Ok(!undecided
            && (self.covering.is_tainted_declaration(span)
                || self.covering.is_writing_error_within(span)
                || self.covering.is_inferred_argument_error_within(span)
                || self.is_tainted_cover(node, span)?
                || self.are_refused_operands_covered(node)?))
    }

    /// Whether the operator `node` is refused for operands whose own refusals
    /// an error covers, each of them (`isK(u) && [u]` of an `isK(u): u is keyof
    /// Nope`): what its type is made of. Each operand is asked once
    /// (`operand_covers`), for each operator of a chain asks those below it.
    fn are_refused_operands_covered(&mut self, node: Node) -> Result<bool, CompilerFailure> {
        // (An operator of its own type, `typeof u === "string"`, has none.)
        if node.kind(self.ast) != SyntaxKind::BinaryExpression
            || super::covering::branches(self.ast, self.checker, node).is_empty()
        {
            return Ok(false);
        }
        let mut pending = vec![(node, false)];
        while let Some((operand, are_asked)) = pending.pop() {
            if self.operand_covers.contains_key(&operand) {
                continue;
            }
            let made_of = if matches!(
                operand.kind(self.ast),
                SyntaxKind::BinaryExpression
                    | SyntaxKind::ConditionalExpression
                    | SyntaxKind::ParenthesizedExpression
            ) {
                super::covering::branches(self.ast, self.checker, operand)
            } else {
                Vec::new()
            };
            let covers = if made_of.is_empty() {
                self.operand_cover(operand)?
            } else if are_asked {
                made_of
                    .iter()
                    .filter_map(|part| self.operand_covers.get(part).copied())
                    .max()
                    .unwrap_or(OperandCover::Refused)
            } else {
                pending.push((operand, true));
                pending.extend(made_of.into_iter().map(|part| (part, false)));
                continue;
            };
            self.operand_covers.insert(operand, covers);
        }
        Ok(self.operand_covers.get(&node) == Some(&OperandCover::Covered))
    }

    /// Whether the operand `operand`, no operator of others, is refused for its
    /// type, and an error covers it.
    fn operand_cover(&mut self, operand: Node) -> Result<OperandCover, CompilerFailure> {
        let Some(ty) = self.expression_facts(operand).map(|facts| facts.ty) else {
            return Ok(OperandCover::Refused);
        };
        if matches!(self.lowers(ty), Ok(true)) {
            return Ok(OperandCover::Lowered);
        }
        Ok(if self.covers_type_refusal(operand, ty)? {
            OperandCover::Covered
        } else {
            OperandCover::Refused
        })
    }

    /// Whether the type `t` holds what a form the rules of features
    /// reported makes (`Covering::is_made_class`,
    /// `Covering::is_made_rest_tuple`, D-867): the constructor type of a
    /// class declared in the script or in a package (`typeof C`, not the
    /// prelude's `typeof Map`, nor a class expression's, which is read
    /// through the variable that holds it, no read the rule reports) that
    /// a reported read or type query made, or a tuple of a rest element a
    /// reported reference is. The rule's error at the form is the root,
    /// wherever the type is refused (a function's inferred result, a call
    /// of it, a use of an alias of it).
    pub(super) fn is_made_by_reported_form(&mut self, t: TypeId) -> bool {
        if !self.covering.has_made() {
            return false;
        }
        let ast = self.ast;
        let library = &self.library;
        let covering = &self.covering;
        let is_made = |checker: &crate::prelude::Checker<'_>, part: TypeId| {
            if covering.is_made_rest_tuple(part) {
                return true;
            }
            crate::feature_rules::is_class_constructor(checker, part)
                && covering.is_made_class(checker.ty(part).symbol)
                && checker
                    .sym(checker.ty(part).symbol)
                    .declarations
                    .iter()
                    .any(|declaration| {
                        declaration.kind(ast) == SyntaxKind::ClassDeclaration
                            && library
                                .file_of(ast, *declaration)
                                .is_none_or(|file| library.is_package_file(file))
                    })
        };
        crate::type_parts::holds_part(self.checker, t, is_made) == Some(true)
    }

    /// Whether the type `t` holds a function type with a `this` parameter
    /// the script declares, whose error is row `this-outside-class`' at the
    /// parameter (O-60), wherever a value of the type is refused.
    fn holds_reported_this_parameter(&mut self, t: TypeId) -> bool {
        if !self.has_errors() {
            return false;
        }
        let library = &self.library;
        let ast = self.ast;
        let is_reported = |checker: &Checker<'_>, part: TypeId| {
            let symbol = checker.ty(part).symbol;
            !symbol.is_nil()
                && checker.sym(symbol).declarations.iter().any(|declaration| {
                    crate::ast::is_function_like(ast, *declaration)
                        && crate::ast::get_this_parameter(ast, *declaration).is_some()
                        && library.file_of(ast, *declaration).is_none()
                })
        };
        crate::type_parts::holds_part(self.checker, t, is_reported) == Some(true)
    }

    /// Whether an error covers the refusal of `node` where its type holds a
    /// part of its own refused for itself (a class
    /// expression's value, a shape of no lowering whatever its parts are,
    /// I-524, I-528): it stays refused once the errors are fixed, so an
    /// error at it or at its callee's wrapper alone covers it. `None` where
    /// it holds no such part, or the program has no error.
    fn mixed_cover(&mut self, node: Node) -> Result<Option<bool>, CompilerFailure> {
        if !self.covering.has_errors() {
            return Ok(None);
        }
        let span = self.node_span(node)?;
        if !self.is_mixed_within(node, span)? {
            return Ok(None);
        }
        Ok(Some(
            (self.covering.is_at(span) && !self.is_cast(node))
                || self.is_reported_at_wrapper(node)?,
        ))
    }

    /// Whether the type `t` of `node`, a bound or a default of the alias being
    /// built (`type J<O, C extends J<O, string> | string> = { a: Nope }`), or
    /// the body of one asked for it (`type K<O> = { a: J<O> }` of a `C =
    /// K<O>`), has no lowering for an application of an alias of the script
    /// whose body an error is in alone: the failure is that body's, which is
    /// asked after the header (I-551, I-2307).
    fn is_covered_in_own_header(&mut self, node: Node, t: TypeId) -> Result<bool, CompilerFailure> {
        const MAX_ALIASES: usize = 1 << 6;
        let ast = self.ast;
        let around = node.parent(ast);
        let in_header = around.kind(ast) == SyntaxKind::TypeParameter
            && around.parent(ast).kind(ast) == SyntaxKind::TypeAliasDeclaration
            && self.is_building(around.parent(ast));
        let is_body = around.kind(ast) == SyntaxKind::TypeAliasDeclaration
            && around.type_(ast) == node
            && self.building.is_some();
        if !(in_header || is_body) {
            return Ok(false);
        }
        if super::covering::holds_any(self.checker, t) != Some(true) {
            return Ok(in_header && self.is_covered_own_application(around.parent(ast), t)?);
        }
        let mut applied: Vec<SymbolId> = Vec::new();
        crate::type_parts::holds_part(self.checker, t, |checker, part| {
            if let Some(alias) = &checker.ty(part).alias
                && !applied.contains(&alias.symbol)
            {
                applied.push(alias.symbol);
            }
            applied.len() > MAX_ALIASES
        });
        let mut covered = false;
        for symbol in applied {
            let Some(alias) = self.declared_alias(symbol) else {
                continue;
            };
            // (One that holds a part of its own is refused in the header, once
            // fixed too.)
            let written = alias.type_(ast);
            if written != node && self.is_covered_alone(written)? {
                covered = true;
                break;
            }
        }
        let span = self.node_span(node)?;
        Ok(covered
            && !super::built_types::keeps_refused_shape(self.checker, t)
            && !self.is_mixed_within(node, span)?)
    }

    /// Whether the type `t`, in the header of the alias `declaration` declares,
    /// is that alias's own application to arguments that lower, whose body an
    /// error alone covers: one whose parts the checker has not made yet, a mapped
    /// type of a type parameter's keys (`type J<T, U extends J<T, U>> = { [P in
    /// keyof T]: Nope }`).
    fn is_covered_own_application(
        &mut self,
        declaration: Node,
        t: TypeId,
    ) -> Result<bool, CompilerFailure> {
        let Some(alias) = self.checker.ty(t).alias.clone() else {
            return Ok(false);
        };
        if Some(alias.symbol) != self.building
            || !self.is_covered_alone(declaration.type_(self.ast))?
        {
            return Ok(false);
        }
        for argument in alias.type_arguments.iter().copied() {
            if !matches!(self.lowers(argument), Ok(true)) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether the alias being built is the one `declaration` declares.
    fn is_building(&mut self, declaration: Node) -> bool {
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        !symbol.is_nil() && self.building == Some(symbol)
    }

    /// Whether an error covers the type `written` and no part of its own is
    /// refused beside it.
    fn is_covered_alone(&mut self, written: Node) -> Result<bool, CompilerFailure> {
        let span = self.node_span(written)?;
        let covered = self.covering.is_within(span) || self.covering.is_tainted_within(span);
        Ok(covered && !self.is_mixed_within(written, span)?)
    }

    /// Whether the type node `node` applies an alias of the script whose body
    /// is refused for itself: the type `t` it builds holds that part, which the
    /// fixed program refuses there too (`J<typeof f>` of a `type J<O> = { a:
    /// symbol }`), and no error in an argument covers it.
    fn is_application_of_own_body(
        &mut self,
        node: Node,
        t: TypeId,
    ) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        // (Of a conditional body, the branch it takes alone.)
        if node.kind(ast) != SyntaxKind::TypeReference
            || !super::built_types::keeps_refused_shape(self.checker, t)
        {
            return Ok(false);
        }
        let symbol = self.symbol_at(node.type_name(ast));
        let Some(alias) = self.declared_alias(symbol) else {
            return Ok(false);
        };
        let body = alias.type_(ast);
        let span = self.node_span(body)?;
        // (In the alias's own header, asked before its body.)
        let in_header = node.parent(ast).parent(ast) == alias && self.is_building(alias);
        if alias.type_parameters(ast).len() == 0
            || !(in_header || self.is_refused_declaration(symbol))
            || !self.is_mixed_within(body, span)?
        {
            return Ok(false);
        }
        if in_header {
            return Ok(true);
        }
        // (One that names itself keeps its name in what its application is
        // of: the alias's refusal is the root of that one, but for an
        // argument.)
        let names_itself = *self.recursive_aliases.entry(alias).or_insert_with(|| {
            super::built_types::names_of_alias(ast, alias).contains(&*alias.name(ast).text(ast))
        });
        Ok(!names_itself || self.applies_own_argument(node))
    }

    /// Whether the type reference `node` writes a type argument refused for
    /// itself.
    fn applies_own_argument(&mut self, node: Node) -> bool {
        let arguments: Vec<Node> = node.type_arguments(self.ast).iter().collect();
        arguments
            .into_iter()
            .any(|argument| self.applying_cause(argument).own)
    }

    /// Whether the type `t` of `node`, made by an error, is an application of
    /// an alias of the script that is refused for its own header, whose body
    /// that error is in (`J<string>` of a `type J<O = symbol> = { a: Nope }`):
    /// the fixed program lowers what the body writes, unless the application
    /// holds a part of its own. So is one of a conditional alias, refused or
    /// not, that an `any` in an argument makes an `any` (`F<any>` of a `type
    /// F<T> = T extends [1] ? T : symbol`).
    fn is_covered_in_applied_alias(
        &mut self,
        node: Node,
        t: TypeId,
    ) -> Result<bool, CompilerFailure> {
        if node.kind(self.ast) != SyntaxKind::TypeReference
            || super::covering::holds_any(self.checker, t) != Some(true)
        {
            return Ok(false);
        }
        let symbol = self.symbol_at(node.type_name(self.ast));
        let Some(alias) = self.declared_alias(symbol) else {
            return Ok(false);
        };
        // (A conditional body is refused for its other branch.)
        let written = alias.type_(self.ast);
        let decided = super::covering::is_decided_conditional(self.ast, self.checker, node, alias);
        // (An `any` an error writes in an argument takes every branch: which one
        // the fixed program's takes, the application does not tell.)
        if decided && self.checker.ty(t).flags.intersects(TypeFlags::ANY) {
            for argument in node.type_arguments(self.ast).iter() {
                let span = self.node_span(argument)?;
                if self.covering.is_within(span) || self.covering.is_tainted_within(span) {
                    return Ok(!self.applies_own_argument(node));
                }
            }
        }
        let covered = if decided {
            let body = self.node_span(written)?;
            self.covering.is_within(body) || self.covering.is_tainted_within(body)
        } else {
            self.is_covered_alone(written)?
        };
        if !covered || !self.is_refused_declaration(symbol) {
            return Ok(false);
        }
        let span = self.node_span(node)?;
        // (One of a branch of a part of its own, `Cd<string | number>`, is
        // refused for that.)
        let own = if decided {
            super::built_types::keeps_refused_shape(self.checker, t)
        } else {
            self.is_mixed_within(node, span)?
        };
        Ok(!own && !self.applies_own_argument(node))
    }

    /// Whether `node` is a cast (`as`, `<T>`).
    pub(super) fn is_cast(&self, node: Node) -> bool {
        matches!(
            node.kind(self.ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        )
    }

    /// The error at `node` of a type that names the type `placeholder`
    /// stands for, which no supplied package declares (I-048): the type's
    /// own name and its package, which the host must supply. `None` where
    /// the placeholder stands for no such type.
    fn refuse_unsupplied(&mut self, node: Node, placeholder: SymbolId) -> Option<Stop> {
        let names = self.unsupplied_names(placeholder)?;
        Some(self.refuse_unsupplied_type(node, &names))
    }

    /// The error at `node` of a type that no supplied package declares
    /// (I-048), whose own name and package's `names` are, as a message
    /// quotes them.
    pub(super) fn refuse_unsupplied_type(&mut self, node: Node, names: &(String, String)) -> Stop {
        if let Some(stop) = self.covered_stop(node) {
            return stop;
        }
        let (own, package) = names;
        let construct = format!("the type `{own}` of the package `{package}`");
        match super::not_lowered(self.files, node, &construct, self.checked()) {
            Ok(mut diagnostic) => {
                diagnostic.message = format!(
                    "{construct} cannot be compiled: the declaration of `{package}` was not supplied"
                );
                diagnostic.help = vec![Help::Note {
                    text: format!(
                        "the host must supply the declaration of `{package}` with the packages that use its types; no change of the script supplies it"
                    ),
                }];
                self.refusals.push(diagnostic);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The error at `node` of a type that names the circular alias that
    /// `placeholder` stands for (an alias whose body names itself where
    /// TypeScript resolves it at once, TS2456 in the rendered
    /// declaration): TypeScript reads it as `any`, which has no type in
    /// the tree (row `any-ban`). `None` where the placeholder stands for
    /// no such alias.
    fn refuse_circular(&mut self, node: Node, placeholder: SymbolId) -> Option<Stop> {
        if let Some(stop) = self.covered_stop(node) {
            return Some(stop);
        }
        let name = literal_text(self.ast.names.text(&self.checker.sym(placeholder).name));
        let (own, package) = self
            .library
            .circular(&name)
            .and_then(super::declared::quoted_names)?;
        let construct = format!("the type `{own}` of the package `{package}`");
        Some(
            match super::not_lowered(self.files, node, &construct, self.checked()) {
                Ok(mut diagnostic) => {
                    diagnostic.message = format!(
                        "{construct} cannot be compiled: it is an alias that refers to itself, which TypeScript reads as `any`"
                    );
                    diagnostic.help = vec![Help::Note {
                        text: format!(
                            "the declaration of `{package}` must give `{own}` a type that does not refer to itself at once; no change of the script gives it one"
                        ),
                    }];
                    self.refusals.push(diagnostic);
                    Stop::Refused
                }
                Err(failure) => Stop::Failed(failure),
            },
        )
    }

    /// The names of the type that `placeholder` stands for, as a refusal
    /// quotes them: its own (the names of its namespaces before it) and
    /// its package's, each shortened. A declaration's names are as long
    /// as the declaration wrote, and a script names the type at each
    /// refused use: they are read once per placeholder.
    fn unsupplied_names(&mut self, placeholder: SymbolId) -> Option<Rc<(String, String)>> {
        if let Some(names) = self.unsupplied_names.get(&placeholder) {
            return names.clone();
        }
        let name = literal_text(self.ast.names.text(&self.checker.sym(placeholder).name));
        let names = self
            .library
            .unsupplied(&name)
            .and_then(super::declared::quoted_names)
            .map(Rc::new);
        self.unsupplied_names.insert(placeholder, names.clone());
        names
    }

    /// The checker's text of the type `t`, which it shortens, for a
    /// refusal's message, in the literal encoding as the names beside it
    /// are ([`crate::quoting::as_literal`], I-737); printed once per type (a
    /// declaration's type costs its size to print, and a script names it at
    /// each refused use).
    pub(super) fn type_text(&mut self, t: TypeId) -> String {
        if let Some(text) = self.type_texts.get(&t) {
            return text.to_string();
        }
        // The pin's default truncation, though `submilli` mode prints the
        // types of its messages in full (`noErrorTruncation`, DIA-001): the
        // lowering names a type at each refused use, and before it knows
        // whether an error covers the use, so a type in full would cost
        // its size at each (D-822). The checker's own form of `typeToString`
        // with a verbosity context of its default length.
        let default_length = crate::checker::DEFAULT_MAXIMUM_TRUNCATION_LENGTH;
        let truncated = crate::checker::VerbosityContext {
            level: -1,
            max_truncation_length: default_length,
            can_increase_verbosity: Rc::default(),
            truncated: Rc::default(),
        };
        let text = crate::quoting::as_literal(self.checker.type_to_string_ex(
            t,
            Node::NIL,
            crate::flags::TypeFormatFlags::ALLOW_UNIQUE_ES_SYMBOL_TYPE
                | crate::flags::TypeFormatFlags::USE_ALIAS_DEFINED_OUTSIDE_CURRENT_SCOPE,
            Some(&truncated),
        ));
        self.printed_types = self.printed_types.saturating_add(1);
        self.type_texts.insert(t, Rc::from(text.as_str()));
        text
    }
}

/// The static an expression of the tree reads or calls, as
/// `inherited_static_receivers` lists one named through a subclass: a static
/// of a class by its function or its global, or a method of a built-in's
/// constructor (`host_statics`) by its interface. `None` for any other
/// expression.
pub(super) fn static_use(kind: &TypedExprKind) -> Option<std::borrow::Cow<'_, MangledName>> {
    use std::borrow::Cow;
    match kind {
        TypedExprKind::GlobalRef { mangled, .. }
        | TypedExprKind::Call { mangled, .. }
        | TypedExprKind::FunctionRef { mangled, .. } => Some(Cow::Borrowed(mangled)),
        TypedExprKind::MethodCall {
            iface,
            member: submilli_front_end::Member::Named(name),
            private_name: None,
            ..
        }
        | TypedExprKind::GenericMethodCall {
            iface,
            member: submilli_front_end::Member::Named(name),
            private_name: None,
            ..
        } => Some(Cow::Owned(submilli_front_end::mangle::extend(
            iface, &name.name,
        ))),
        _ => None,
    }
}

/// Where the return type of the function `declaration` is located: its
/// annotation, or its name when the type is inferred.
pub(super) fn return_site(ast: &Ast, declaration: Node) -> Option<Node> {
    present(declaration.type_(ast)).or_else(|| present(declaration.name(ast)))
}

/// The declarations of the names the import `statement` binds: its default
/// name, its namespace, or each of its named imports.
fn import_bindings(ast: &Ast, statement: Node) -> Vec<Node> {
    let mut bindings = Vec::new();
    let Some(clause) = present(statement.import_clause(ast)) else {
        return bindings;
    };
    if clause.name(ast).is_some() {
        bindings.push(clause);
    }
    match present(clause.named_bindings(ast)) {
        Some(named) if named.kind(ast) == SyntaxKind::NamespaceImport => bindings.push(named),
        Some(named) => bindings.extend(named.elements(ast).iter()),
        None => {}
    }
    bindings
}

/// The key of a side table of the tree keyed by `span` (the contract's
/// `(file, start, end)`).
pub(super) fn span_key(span: Span) -> (u32, u32, u32) {
    (span.file.0, span.start, span.end)
}

/// `node`, a child the pin's accessor gives nil when absent, as an option.
pub(super) fn present(node: Node) -> Option<Node> {
    (!node.is_nil()).then_some(node)
}

/// Whether `parameter` is a parameter the lowering takes: a name, with
/// no modifier, and no `this` (`parameters`).
pub(super) fn parameter_is_lowerable(ast: &Ast, parameter: Node) -> bool {
    super::parameters::parameter_form(ast, parameter).is_some()
}

/// Whether `ty` is a structural type that has a shape (`Shape::from_type`).
fn is_shaped(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Object { .. } | Type::Array(_) | Type::Tuple(_) | Type::Union(_)
    )
}

/// Whether the type parameter `parameter` is a name. (A defence: the
/// parser gives a type parameter an identifier.) Its default and a `const`
/// modifier are the checker's: they decide a call's type arguments, which
/// the lowering reads from the call's resolved signature.
fn type_parameter_is_lowerable(ast: &Ast, parameter: Node) -> bool {
    parameter.name(ast).kind(ast) == SyntaxKind::Identifier
}

/// Whether the declaration list `list` is a `let` (`Let`) or `const`
/// (`Const`); `None` for `var`, `using` and `await using`.
pub(super) fn binding_kind(ast: &Ast, list: Node) -> Option<GlobalKind> {
    let flags = list.flags(ast) & NodeFlags::BLOCK_SCOPED;
    if flags == NodeFlags::LET {
        Some(GlobalKind::Let)
    } else if flags == NodeFlags::CONST {
        Some(GlobalKind::Const)
    } else {
        None
    }
}

/// The operands or arguments of a call or an operator
/// ([`Lowerer::holes`]): their spans, whether the node is an operator,
/// and whether a read inside its arguments decides its type (a call that
/// infers its type arguments).
struct Holes {
    operands: Vec<Node>,
    holes: Vec<Span>,
    operator: bool,
    reads_inside: bool,
}

/// The declarator a declaration of a name is part of: a binding element's
/// variable declaration or parameter, out of the patterns around it;
/// `declaration` itself otherwise.
fn declarator_of(ast: &Ast, declaration: Node) -> Node {
    let mut node = declaration;
    while matches!(
        node.kind(ast),
        SyntaxKind::BindingElement
            | SyntaxKind::ObjectBindingPattern
            | SyntaxKind::ArrayBindingPattern
    ) {
        node = node.parent(ast);
    }
    node
}

/// The value whose type is that of the expression `node`, past the
/// assignments (`o = c`) and the commas it is the last operand of; `node`
/// where it is none of these. A loop down its right operands.
fn assigned_value(ast: &Ast, node: Node) -> Node {
    let mut value = node;
    loop {
        let inner = crate::ast::skip_parentheses(ast, value);
        let passes = inner.kind(ast) == SyntaxKind::BinaryExpression
            && matches!(
                inner.operator_token(ast).kind(ast),
                SyntaxKind::EqualsToken | SyntaxKind::CommaToken
            );
        if !passes {
            return if value == node { node } else { inner };
        }
        value = inner.right(ast);
    }
}
