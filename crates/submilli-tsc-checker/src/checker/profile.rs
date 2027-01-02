//! The profile hooks of `submilli` mode (`AGENTS.md`, "Two modes";
//! `docs/refactor-rules.md` §6): one named site per row of
//! `docs/divergences.md` that changes what the checker computes, each
//! inert in `pin` mode (`CompilerOptions::profile`). The hook table of
//! `docs/divergences.md` lists them. The import rows, both `relax`, are
//! the operator's decisions (D-173):
//!
//! - `hook_default_import_namespace` (row `default-import-namespace`,
//!   O-74, a package only, D-176): a default import of a package binds its
//!   namespace, as `import * as` does: a package has no default export. A
//!   default import of a relative module, a TypeScript module of the
//!   package, is TypeScript's (TS1192 without an `export default`).
//! - `hook_prelude_import_noop` (row `prelude-import-noop`, O-110): an
//!   import of prelude namespaces under their own names from a specifier
//!   that resolves to nothing is a no-op: each of its names is the global
//!   of its name, and its specifier is resolved by nobody.
//!
//! The rows of PRF-012, the operator's too:
//!
//! - `hook_catch_clause_class` (row `typed-multi-catch`, O-96): a catch
//!   variable's annotation of a class derived from the global `Error`, of
//!   no type parameter, is accepted (the pin's TS1196 otherwise), and
//!   binds the errors of that class; the grammar's later catch clauses are
//!   `submilli` mode's parse (`Grammar::Submilli`).
//! - `hook_catch_binding_error` and `hook_catch_variable_initialized` (row
//!   `catch-binding-error`, O-19): an unannotated catch variable is an
//!   `Error` (the pin's `unknown` under `strict`), assigned by its clause.
//! - `hook_named_iterator_protocol`, `hook_mixed_iteration_protocols` and
//!   `hook_iteration_cache_flags` (row `named-iterator-protocol`, O-95): a
//!   `for…of` and a spread iterate an `Iterator<T>` value by its `next()`
//!   and a value whose `iterator()` gives one, where the pin finds no
//!   `[Symbol.iterator]`; a `for…of` of a union of an `Iterator` and
//!   another iterable is rejected (TS2488), as no one protocol iterates
//!   it; a spread's iteration is cached apart from a destructuring's,
//!   which the row leaves the pin's.
//! - `hook_iterable_member` and `hook_iterable_inferred_member` (the same
//!   row; INT-186, D-1288; `iterable_members`): an array, a tuple and an
//!   `Iterator<T>` value are the prelude's `Iterable`, whose `iterator`
//!   the prelude does not declare on them.
//!
//! The rows of PRF-015:
//!
//! - `hook_held_evolving_array` and `hook_undetermined_evolving` (row
//!   `no-evolving-any`, O-05 and O-177): an array declared empty that a
//!   reference off the row's closed lists holds (D-884: another flow
//!   container, a write off a statement's own spine, a use before a later
//!   write) is declared `unknown[]` (`held_arrays`), where the pin's flow
//!   walk types it by the writes it sees alone; and a read the walk cannot type (the
//!   pin's TS7034 and TS7005) is of the operator's fallback: `unknown[]`
//!   for an array, and for a variable of no other assignment than its
//!   declaration's its initializer's `null` or `undefined` (D-881).
//!
//! The row of PRF-003:
//!
//! - `hook_loose_eq_as_strict` (row `loose-eq-as-strict`, O-11): `==` and
//!   `!=` narrow as `===` and `!==` do, as the runtime compares them
//!   (D-887), but where the compared value is all `null` and `undefined`
//!   (row `eq-null`'s comparison, an error after the check).
//!
//! The rows of PRF-016, the operator's truthiness decisions (D-232, D-234):
//!
//! - `hook_and_falsy_operand` (row `and-falsy-operand`, O-129): `a && b`
//!   keeps whole a member of `a`'s type that may be falsy where the pin
//!   gives it no falsy part, and `number` (whose `0` leaves `NaN` out), so
//!   it has both operands' types, as upstream types it.
//! - `hook_object_type_truthiness` (row `object-type-truthiness`, O-131):
//!   an object type, or an intersection of object types, that a primitive
//!   is assignable to (TypeScript's relation, D-893) has `{}`'s
//!   type facts, so `!`, `||`, `&&`, a condition and `typeof` take its
//!   value as the primitive it may be.
//!
//! The row of PRF-010 (`empty_object_route`):
//!
//! - `hook_type_parameter_intersection` and `hook_truth_in_walk` (row
//!   `empty-object-route-truthiness`, O-190, D-1209), beside
//!   `hook_object_type_truthiness`: an object type that a primitive reaches
//!   through `{}` or a type parameter may be falsy too, but where a type
//!   predicate's body is asked what it shows.
//!
//! The type row of PRF-007 (`match_arrays`):
//!
//! - `hook_match_array_spread` (row `match-array-elements`, O-122): an
//!   array literal's spread of a regex match gives the match's elements,
//!   `string | undefined`, not the `string` of its index signature.
//!
//! The type row of PRF-009 (`json_slots`):
//!
//! - `hook_json_slot` (row `typed-json-slot`, O-114): an annotated `const`
//!   or `let` that a direct `JSON.parse` call initializes takes the call's
//!   `unknown`, which the lowering tests against the annotation.
//!
//! The type rows of PRF-061 (`object_assign`):
//!
//! - `hook_object_assign` (rows `object-assign-primitive-source`, O-215,
//!   `object-assign-nullish-source`, O-216, and
//!   `object-assign-instance-source`, O-217): a call of the prelude's
//!   `Object.assign` has its target's type and what each source adds to
//!   it: nothing of a primitive, `undefined` or `null`, and the own
//!   properties alone of an instance, an array or a function.
//!
//! The type rows of PRF-065 and PRF-321 (`filled_arrays`):
//!
//! - `hook_filled_array` (rows `filled-array-element`, O-592, and
//!   `filled-array-call`, O-885): the `new Array(n)` or the `Array(n)` of a
//!   `.fill(v)`, with no type argument, makes an array of the widened type of
//!   `v`, where the pin infers `unknown` from the prelude's signature.
//!
//! The type rows of PRF-027:
//!
//! - `hook_nan_literal` (row `nan-literal-truthiness`, O-191): a number
//!   literal type of the value `NaN` has `number`'s type facts;
//! - `hook_automatic_non_null_start`, `hook_undetermined_variable`,
//!   `hook_undetermined_member` and `hook_undetermined_element` (row
//!   `evolving-variable-fallback`, O-186; `undetermined`): a read of a
//!   `let` typed by its assignments that the flow walk cannot type, by its
//!   name or off its module's namespace, is `unknown`;
//! - `hook_brand_member`, `hook_brand_property_access`,
//!   `hook_brand_element` and `hook_phantom_key` (row `brand-member`, O-135; `brand_members`): a
//!   member of a branded primitive's other part that the primitive lacks
//!   reads as `undefined`.
//!
//! The relation hooks of PRF-004 (D-906), in a strict check that runs
//! beside the pin's relation at the sites that report it (`relations`):
//!
//! - `hook_simple_relation` (rows `nominal-enums`, O-31, and
//!   `empty-object-type`, O-26), `hook_relation_depth` (row
//!   `relation-depth`, O-121) and `hook_cast_call_missing_argument` (row
//!   `cast-call-missing-argument`, O-172), each turning a relation of the
//!   strict check false where the pin's holds; `strict_check_related`,
//!   `strict_check_call` and `strict_check_assertion` run the check and
//!   report its errors, each naming its row.
//!
//! The narrowing row of PRF-005 (D-955), from the analysis of which
//! containers assign a variable and which calls may run a function again
//! (`stability`):
//!
//! - `hook_call_endings` (row `narrowing-across-own-calls`, O-132): the
//!   flow walk of a read of a variable of the top level that only the
//!   reading function assigns ends at a call that may run that function.
//!
//! The narrowing rows of PRF-052:
//!
//! - `hook_void_facts` and `hook_void_kept` (row `void-member-narrowing`,
//!   O-254; `void_members`): a test for `undefined` or by truth leaves
//!   `void` in a type, as its value may be any;
//! - `hook_equal_objects` (row `narrowing-equality-overlap`, O-253;
//!   `equal_objects`): the equal branch of `===` keeps an object member that
//!   TypeScript leaves out where the other side's object may be of both, and
//!   an `unknown` that equals a value a primitive may be.
//!
//! The type row of INT-147 (`stored_reads`):
//!
//! - `hook_undefined_read` (row `missing-read-storage`, O-137): in a program
//!   checked again for the reads the lowering's rule of the row found, each
//!   is `T | undefined`, so that what TypeScript infers from one is too.
//!
//! The rows of PRF-112, of a guard and of what `{}` is related to:
//!
//! - `is_given_by_guards_alone` (row `guard-constraint-variance`, O-434;
//!   `guard_constraints`): a type parameter that a signature's guards alone
//!   give is held to its constraint by the pin's relation;
//! - `hook_walk_before_tests` and `hook_type_before_test` (row
//!   `narrowed-reference-own-type`, O-435; `before_tests`): a name a test
//!   narrowed is related by the type it had before;
//! - `hook_members_of_guard` (row `guard-drops-member`, O-437;
//!   `guard_members`): a guard's `true` leaves each member of a union that may
//!   be of its type;
//! - `hook_empty_object_at_index` (row `routed-primitive-view`, O-597;
//!   `empty_object_route`): `{}`, which may hold a primitive, is not of a type
//!   of index signatures.
//!
//! The narrowing rows of PRF-159:
//!
//! - `hook_boolean_comparison` (row `boolean-comparison-truthiness`, O-587;
//!   `case_truth`): a value that is not `true` may be another truthy one, and
//!   one that is not `false` another falsy one;
//! - `left_side_is_silent` (row `later-operand-write`, O-588;
//!   `later_writes`): an operand of a condition tells nothing of what a later
//!   one writes;
//! - `narrow_type_by_switch_in` and `narrow_type_by_property_switch_in` (row
//!   `switch-equality-overlap`, O-585; `equal_objects`): a `case` keeps the
//!   object members that `===` does;
//! - `hook_void_of_type_name` and `hook_beside_void` (row `void-object-test`,
//!   O-586; `void_members`): a test that an object may pass leaves `void`.
//!
//! And of PRF-229: `hook_void_value_test` (row `void-value-test`, O-661;
//! `void_members`): a `typeof` for the name of a primitive type leaves that
//! type in the place of its literal types beside `void`; and
//! `hook_past_void_test`, `hook_joined_void_tests` and `hook_loop_void_tests`:
//! where `void` is there again, the type is TypeScript's.
//!
//! And of INT-491 and PRF-396: `hook_members_a_cast_adds` (rows `checked-as`,
//! O-40, and `cast-adds-optional-member`, O-992; `cast_proofs`): a type proves no
//! cast to a type of an optional member, or an index signature, that it does not
//! declare.
//!
//! And of PRF-471: `hook_option_inferred_from` and `hook_options_listed` (row
//! `optional-member-values`, O-1136; `option_values`): what `Object.values` and
//! `Object.entries` list has the `undefined` of a member that may be left out.
//!
//! And of PRF-481: `hook_loop_call_circularity` (row `loop-call-circularity`,
//! O-1150; `loop_calls`): a `const` in a loop, of a conditional of calls, has the
//! calls' types where a circle could ask for it.
//!
//! (Row `negated-chain-condition-narrowing`, O-589, is the binder's.) And of
//! PRF-112's rows: what a function or a class gives back is read from its body
//! where its type does not tell (`given_values`, O-434).
//!
//! What a hook decides it decides from the syntax and the profile's
//! scope ([`SubmilliScope`]); the checker's algorithms around it are the
//! pin's.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; each hook's call site in the pin's code is
//! marked and listed in `docs/interventions.md`; Go: none.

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

mod absorbed;
mod assigned_members;
mod before_tests;
mod brand_members;
pub(crate) use absorbed::JoinedWays;
pub(crate) use brand_members::BrandReads;
mod case_truth;
mod case_writes;
mod cast_proofs;
mod cast_values;
mod context_places;
mod empty_arrays;
mod empty_calls;
mod empty_members;
mod empty_object_route;
mod empty_patterns;
mod empty_reads;
mod empty_uses;
mod ends_of_calls;
mod equal_objects;
mod filled_arrays;
mod finished_loops;
mod fresh_values;
mod functions_called;
mod given_by_calls;
mod given_on;
mod given_values;
mod guard_constraints;
mod guard_members;
mod held_arrays;
mod held_empties;
mod held_reads;
mod held_values;
mod inferred_from;
mod iterable_members;
mod joint_types;
mod json_slots;
mod later_writes;
mod left_out_tests;
mod left_ways;
mod listed_elements;
mod literal_members;
mod loop_calls;
mod map_values;
mod mapped_views;
mod match_arrays;
mod member_variance;
mod met_values;
mod moved_elements;
mod named_types;
mod object_assign;
mod object_declared;
mod object_places;
mod object_rewrites;
mod object_uses;
mod only_read;
mod only_read_walk;
mod operator_uses;
mod option_values;
mod other_names;
mod overloads;
mod passed_overloads;
mod pattern_values;
mod plain_values;
mod primitive_views;
mod put_values;
mod read_by_keys;
mod read_once;
mod record_makers;
mod record_uses;
mod relations;
mod second_names;
mod shared_parts;
mod shared_type_parameters;
mod stability;
mod stated_types;
mod stored_reads;
mod sure_functions;
mod texts_of_keys;
mod told_again;
mod told_walks;
mod undetermined;
mod values_apart;
mod void_members;
mod walk_ends;
mod writes_by_keys;
mod written_aliases;
mod written_nevers;
mod written_records;
mod written_types;
mod written_values;

pub(crate) use case_writes::CaseWrites;
pub(crate) use equal_objects::{EqualObjects, Equality};
pub use filled_arrays::{only_argument, value_that_fills};
pub use finished_loops::FlowDependency;
pub(crate) use finished_loops::{FinishedLoops, KeptLoop, LoopEntry, RunningWalk};
pub(crate) use fresh_values::FreshReturn;
pub use held_values::HeldElements;
pub use left_out_tests::LeftOutTests;
pub(crate) use left_ways::{LeftWays, Outcome};
pub(crate) use member_variance::ReadonlyHeld;
pub(crate) use primitive_views::Comparison;
pub(crate) use read_by_keys::ReadByKeys;
pub(crate) use relations::{
    CastValue, Generic, IndexConstrained, IndexConstraintSite, MeasuredVariances, PairPlace,
    StaticSide, StrictCheck, Variances,
};
pub use relations::{SignatureHooks, Strictness};
pub(crate) use stability::{CallNodeSkips, Stability};
pub use stability::{RefusedNarrowing, call_node_antecedent};
pub(crate) use stability::{own_call_in, ran_own_call, written_target};
pub use told_again::ToldValues;
pub use void_members::VoidTests;
pub(crate) use walk_ends::WalkNote;
pub use walk_ends::{EndKind, SettledWalks, WalkEnds, WalkKind};
pub(crate) use written_types::WrittenNames;

use self::empty_object_route::MappedInstance;
use super::types::iteration::{IterationTypes, IterationTypesResolver};
use crate::prelude::*;
use submilli_tsc_core::literal_text::literal_text;
use submilli_tsc_core::options::SubmilliScope;

impl Checker<'_> {
    /// Row `default-import-namespace` (O-74, D-176): whether the module
    /// that the alias declaration `node` (an import clause, or an import or
    /// export specifier of `default`) names by `specifier`, whose file is
    /// `module_file` (none for an ambient module), has a synthetic
    /// default, where `pin` is the pin's answer.
    ///
    /// In `submilli` mode a default import (an import clause) of a package
    /// binds the package's namespace, whatever it exports, and `{ default
    /// as d }` names an export `default` only (with none, the pin's
    /// TS2305): the pin gives every declaration file a synthetic default,
    /// assuming a CommonJS module, and a package is a declaration file only
    /// as the global scope renders it (D-171). A relative specifier names a
    /// TypeScript module of the package, which has TypeScript's answer:
    /// the pin's for a source file, and none for a package test's module,
    /// which is rendered as a declaration of the source module it stands
    /// for (row `test-visibility`). (A relative specifier names a file: an
    /// ambient module of a relative name is the pin's error, TS2436, so
    /// "none" for no file is a defence.)
    pub(crate) fn hook_default_import_namespace(
        &self,
        node: Node,
        specifier: Node,
        module_file: Option<Node>,
        pin: bool,
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return pin;
        }
        if is_relative_specifier(self.ast, specifier) {
            let source_module = module_file.is_some_and(|file| {
                !with_source_file_info(self.ast, file, |info| info.is_declaration_file)
            });
            return pin && source_module;
        }
        is_import_clause(self.ast, node)
    }

    /// Row `prelude-import-noop`: the global symbol that the alias
    /// declaration `node` (an import clause, namespace import or import
    /// specifier) of a forgiven prelude import binds: the global of its
    /// local name, which [`is_prelude_import_noop`] makes a prelude
    /// namespace's. `None` for any other declaration, and in `pin` mode.
    pub(crate) fn hook_prelude_import_noop_target(&mut self, node: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let declaration = match node.kind(ast) {
            SyntaxKind::ImportClause => node.parent(ast),
            SyntaxKind::NamespaceImport => node.parent(ast).parent(ast),
            SyntaxKind::ImportSpecifier => node.parent(ast).parent(ast).parent(ast),
            _ => return None,
        };
        if !self.hook_prelude_import_noop(declaration) {
            return None;
        }
        let name = node.name(ast);
        if name.is_nil() {
            return None;
        }
        // A prelude namespace of no global (a caller's declaration whose
        // key no identifier spells) binds nothing: the unknown symbol, as an
        // alias of nothing resolves.
        let global = self
            .symbols
            .get_text(&self.ast.names, self.globals, name.text(ast));
        Some(if global.is_nil() {
            self.unknown_symbol
        } else {
            global
        })
    }

    /// Row `prelude-import-noop`: whether the import declaration
    /// `declaration` is forgiven ([`is_prelude_import_noop`]), in
    /// `submilli` mode; decided once per declaration, as each of its names
    /// asks.
    pub(crate) fn hook_prelude_import_noop(&mut self, declaration: Node) -> bool {
        let Some(scope) = self.compiler_options.submilli_scope() else {
            return false;
        };
        if let Some(noop) = self.prelude_import_noops.get(&declaration) {
            return *noop;
        }
        let noop = is_prelude_import_noop(self.ast, declaration, scope);
        self.prelude_import_noops.insert(declaration, noop);
        noop
    }

    /// Row `typed-multi-catch` (O-96): whether a catch clause variable
    /// annotated with the type `t` filters the caught errors by it, in
    /// `submilli` mode: `t` is the instance type of the global `Error`
    /// class or of a class derived from it, not generic (an instance of a
    /// generic class is told from another only by its type arguments,
    /// which no run-time test of the class sees). The pin accepts only
    /// `any` and `unknown` there (TS1196), which stay a clause of every
    /// error; any other annotation stays the pin's TS1196.
    pub(crate) fn hook_catch_clause_class(&mut self, t: TypeId) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return false;
        }
        let Some(error) = self.global_error_class() else {
            return false;
        };
        let ty = self.ty(t);
        if !ty.object_flags.intersects(ObjectFlags::CLASS)
            || !ty
                .data
                .as_interface_type()
                .is_some_and(|class| class.type_parameters().is_empty())
        {
            return false;
        }
        self.has_base_type(t, error)
    }

    /// Row `catch-binding-error` (O-19): the type of a catch clause
    /// variable of no annotation, where `pin` is the pin's (`unknown`, or
    /// `any`, as `useUnknownInCatchVariables` decides): in `submilli` mode
    /// the instance type of the global `Error` class, as only an `Error`
    /// is thrown there (row `throw-error-only`, O-19).
    pub(crate) fn hook_catch_binding_error(&mut self, pin: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() {
            return pin;
        }
        self.global_error_class().unwrap_or(pin)
    }

    /// Rows `catch-binding-error` (O-19) and `typed-multi-catch` (O-96):
    /// whether a read of the variable `declaration` declares (a catch
    /// clause's variable, or a name of its pattern) starts from the
    /// variable's type, in `submilli` mode. The pin assumes so of a type
    /// that is `any` or `unknown` only (`checkIdentifier`'s
    /// `assumeInitialized`), which are the types it gives a catch
    /// variable; `submilli` mode gives it a class, and the binder makes no
    /// assignment of the caught error to it, which the clause makes before
    /// its block runs.
    pub(crate) fn hook_catch_variable_initialized(&self, declaration: Node) -> bool {
        self.compiler_options.submilli_scope().is_some()
            && is_catch_clause_variable_declaration_or_binding_element(self.ast, declaration)
    }

    /// The instance type of the global `Error` class, which `submilli`
    /// mode's prelude declares; `None` where the global scope has no such
    /// class (a caller's prelude of none, a defence).
    fn global_error_class(&mut self) -> Option<TypeId> {
        let error = self.get_global_type("Error", 0, false);
        self.ty(error)
            .object_flags
            .intersects(ObjectFlags::CLASS)
            .then_some(error)
    }

    /// Row `named-iterator-protocol` (O-95): the iteration types of a
    /// value of the type `t` by the prelude's named protocol, for a
    /// `for…of` or a spread (`use_`) of a value of no `[Symbol.iterator]`
    /// member, which the pin finds no iterator of, in `submilli` mode and
    /// for a synchronous iteration (`resolver`'s); none (the pin's TS2488
    /// then) where the protocol does not iterate it either, and for the
    /// other uses: an array pattern of such a value is TypeScript's error,
    /// and upstream's (I-032).
    ///
    /// The protocol is upstream's (`classify_for_of_source`): a value of
    /// the prelude's `Iterator<T>` is iterated by its `next()`; a value
    /// with a method `iterator()` of no parameter and no type parameter
    /// that returns an `Iterator<T>`, by the iterator it returns (a user
    /// class implementing `Iterable<T>`). A type parameter's value is
    /// asked of its apparent type, as the pin asks of its members. The
    /// iteration types of the `Iterator<T>` are the pin's of an iterator
    /// (`getIterationTypesOfIteratorWorker`: its `next()`'s
    /// `IteratorResult<T>`).
    pub(crate) fn hook_named_iterator_protocol(
        &mut self,
        t: TypeId,
        use_: IterationUse,
        resolver: &IterationTypesResolver,
        error_node: Node,
    ) -> IterationTypes {
        // The caller asks with the synchronous resolver alone, after the
        // pin's synchronous resolution (an asynchronous iteration tries
        // it after its own).
        if self.compiler_options.submilli_scope().is_none()
            || !use_.intersects(IterationUse::FOR_OF_FLAG | IterationUse::SPREAD_FLAG)
        {
            return IterationTypes::default();
        }
        let symbol_name = self.get_property_name_for_known_symbol_name("iterator");
        let symbol_method = self.get_property_of_type(t, &self.ast.names.intern(&symbol_name));
        if symbol_method.is_some()
            && !self
                .sym(symbol_method)
                .flags
                .intersects(SymbolFlags::OPTIONAL)
        {
            return IterationTypes::default();
        }
        let iterator = self.get_global_type("Iterator", 1, false);
        let apparent = self.get_apparent_type(t);
        let iterated = if self.is_reference_to_type(apparent, iterator) {
            t
        } else {
            let method = self.get_property_of_type(t, &self.ast.names.intern("iterator"));
            if method.is_nil() || self.sym(method).flags.intersects(SymbolFlags::OPTIONAL) {
                return IterationTypes::default();
            }
            let method_type = self.get_type_of_symbol(method);
            let signatures = self
                .get_signatures_of_type(method_type, SignatureKind::CALL)
                .to_vec();
            let mut return_types = Vec::new();
            for signature in signatures {
                if self.get_min_argument_count(signature) == 0
                    && self.sig(signature).type_parameters.is_empty()
                {
                    return_types.push(self.get_return_type_of_signature(signature));
                }
            }
            if return_types.is_empty() {
                return IterationTypes::default();
            }
            let returned = self.get_intersection_type(&return_types);
            let apparent = self.get_apparent_type(returned);
            if !self.is_reference_to_type(apparent, iterator) {
                return IterationTypes::default();
            }
            returned
        };
        // The prelude's `Iterator<T>`, whose `next()` the worker reads,
        // gives it nothing to report.
        self.get_iteration_types_of_iterator_worker(iterated, resolver, error_node, None)
    }

    /// Row `named-iterator-protocol` (O-95): whether a `for…of` (`use_`)
    /// of a union of the members `types` mixes the named protocol's
    /// iterators with other iterables, in `submilli` mode: a member is a
    /// value of the prelude's `Iterator<T>` (its apparent type), which the
    /// loop iterates by its `next()`, and another is not, which it iterates
    /// by its iterator. No one protocol iterates such a value: upstream's
    /// `classify_for_of_source` rejects it, as TypeScript does (TS2488). A
    /// spread of it collects each member's elements by its own protocol.
    pub(crate) fn hook_mixed_iteration_protocols(
        &mut self,
        types: &[TypeId],
        use_: IterationUse,
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none()
            || !use_.intersects(IterationUse::FOR_OF_FLAG)
        {
            return false;
        }
        let iterator = self.get_global_type("Iterator", 1, false);
        let mut iterators = 0usize;
        for &member in types {
            let apparent = self.get_apparent_type(member);
            if self.is_reference_to_type(apparent, iterator) {
                iterators = iterators.saturating_add(1);
            }
        }
        iterators != 0 && iterators != types.len()
    }

    /// Row `named-iterator-protocol` (O-95): the uses whose iteration
    /// types `getIterationTypesOfIterable` caches apart. The pin's
    /// (`IterationUseCacheFlags`) put a spread and an array pattern
    /// together, which the named protocol tells apart in `submilli` mode
    /// ([`Self::hook_named_iterator_protocol`]).
    pub(crate) fn hook_iteration_cache_flags(&self) -> IterationUse {
        if self.compiler_options.submilli_scope().is_none() {
            return IterationUse::CACHE_FLAGS;
        }
        IterationUse::CACHE_FLAGS | IterationUse::SPREAD_FLAG
    }
}

/// Whether the module specifier `specifier` is a string literal naming a
/// relative module (`./x`, `../x`): a module of the package, never a
/// package. The specifier's own text is asked, not its literal text
/// (`literal_text`), which is a copy of the whole specifier and begins as
/// it does: the literal text changes no `.` or `/` and makes none.
fn is_relative_specifier(ast: &Ast, specifier: Node) -> bool {
    specifier.kind(ast) == SyntaxKind::StringLiteral && is_relative_module_name(specifier.text(ast))
}

/// Whether `module` is a relative module name.
fn is_relative_module_name(module: &str) -> bool {
    module.starts_with("./") || module.starts_with("../")
}

/// Whether the import declaration `declaration` is a forgiven import of
/// prelude namespaces (row `prelude-import-noop`: the operator's O-110,
/// upstream's behavior as D-170 narrows it to the rule upstream documents,
/// "Importing a prelude namespace under its own name (…, any unresolved
/// specifier) is accepted as a no-op"):
///
/// - its specifier resolves to nothing: it names no package of the compile
///   (`scope.packages`, the type-only ones included) and is not relative,
///   as a relative specifier names a module of the package (a script has
///   none), which the pin resolves or reports (TS2307);
/// - and every name it binds is a prelude namespace's under its own name:
///   each named import unaliased (`{ Temporal }`, `{ Temporal as
///   Temporal }`), or the namespace import's or default import's local
///   name. Any other import from an unresolved specifier is the pin's
///   TS2307.
///
/// An import of both a default and named bindings, a side-effect import
/// or an empty list binds no prelude namespace under its own name alone,
/// so it is not forgiven: the pin's TS2307.
pub fn is_prelude_import_noop(ast: &Ast, declaration: Node, scope: &SubmilliScope) -> bool {
    if declaration.kind(ast) != SyntaxKind::ImportDeclaration {
        return false;
    }
    let specifier = declaration.module_specifier(ast);
    if specifier.is_nil() || specifier.kind(ast) != SyntaxKind::StringLiteral {
        return false;
    }
    let module = literal_text(specifier.text(ast));
    if is_relative_module_name(&module) || scope.packages.contains(&module) {
        return false;
    }
    let clause = declaration.import_clause(ast);
    if clause.is_nil() {
        return false;
    }
    let names = &scope.prelude_namespaces;
    let default_name = clause.name(ast);
    let bindings = clause.named_bindings(ast);
    match (default_name.is_some(), bindings.is_some()) {
        (true, true) | (false, false) => false,
        (true, false) => names.contains(default_name.text(ast)),
        (false, true) if is_namespace_import(ast, bindings) => {
            names.contains(bindings.name(ast).text(ast))
        }
        (false, true) => {
            let elements = bindings.elements(ast);
            !elements.is_empty()
                && elements.iter().all(|element| {
                    let property = element.property_name(ast);
                    let local = element.name(ast).text(ast);
                    let imported = if property.is_nil() {
                        local.to_string()
                    } else {
                        literal_text(property.text(ast))
                    };
                    imported == local && names.contains(local)
                })
        }
    }
}

/// The bytes of type text a checker prints in full by `noErrorTruncation`
/// in `submilli` mode before it prints types at the pin's default length
/// (D-827): 1 MiB, the most of a list of diagnostics the text renderer shows
/// (upstream's `RenderLimits`). A message prints a type up to the pin's
/// cutoff of 1,000,000 characters, so without it a short program whose
/// types double at each declaration prints megabytes at each error.
pub const UNTRUNCATED_TYPE_TEXT: usize = 1 << 20;

impl Checker<'_> {
    /// Whether `noErrorTruncation` still prints a type in full: always in
    /// `pin` mode; in `submilli` mode while this checker has printed less
    /// than [`UNTRUNCATED_TYPE_TEXT`] bytes of types in full (D-827).
    pub(crate) fn may_print_in_full(&self) -> bool {
        self.compiler_options.submilli_scope().is_none()
            || self.untruncated_type_text < UNTRUNCATED_TYPE_TEXT
    }

    /// Counts `printed`, a type text printed in full by `noErrorTruncation`,
    /// against [`UNTRUNCATED_TYPE_TEXT`] (D-827).
    pub(crate) fn note_printed_in_full(&mut self, printed: usize) {
        self.untruncated_type_text = self.untruncated_type_text.saturating_add(printed);
    }
}

impl Checker<'_> {
    /// Row `loose-eq-as-strict` (O-11, D-887): the operator a narrowing by
    /// the equality `operator` reads, where the compared value is of the
    /// type `value`: in `submilli` mode `===` for `==` and `!==` for `!=`,
    /// as the runtime compares them, so that `x == y` of a `y: number`
    /// narrows an `x: string | number` to a number as `===` does (the pin
    /// keeps the `string`, which its `==` coerces). A value all `null` and
    /// `undefined` keeps the pin's `==` (row `eq-null`'s comparison,
    /// rejected after the check, whose error is then its only one), and so
    /// does `pin` mode.
    pub(crate) fn hook_loose_eq_as_strict(
        &self,
        operator: SyntaxKind,
        value: TypeId,
    ) -> SyntaxKind {
        if self.compiler_options.submilli_scope().is_none() {
            return operator;
        }
        let strict = match operator {
            SyntaxKind::EqualsEqualsToken => SyntaxKind::EqualsEqualsEqualsToken,
            SyntaxKind::ExclamationEqualsToken => SyntaxKind::ExclamationEqualsEqualsToken,
            _ => return operator,
        };
        if self.nullish_values(value).is_some() {
            operator
        } else {
            strict
        }
    }

    /// Row `eq-null`'s operand (O-11, D-887), shared by its rule after the
    /// check and by [`Self::hook_loose_eq_as_strict`], so that the two
    /// decide the same comparisons: where every member of `ty` is `null` or
    /// `undefined` by its flags (the pin's nullish branch of
    /// `narrowTypeByEquality` tests one such type; a union of the two is
    /// counted too; a `void` or a type parameter's value is none, its `==`
    /// narrowing as `===`), whether it holds `null` and whether it holds
    /// `undefined`.
    pub fn nullish_values(&self, ty: TypeId) -> Option<NullishValues> {
        let mut values = NullishValues {
            null: false,
            undefined: false,
        };
        let mut note = |flags: TypeFlags| {
            values.null |= flags.intersects(TypeFlags::NULL);
            values.undefined |= flags.intersects(TypeFlags::UNDEFINED);
            flags.intersects(TypeFlags::NULLABLE)
        };
        let t = self.ty(ty);
        let all = if t.flags.intersects(TypeFlags::UNION) {
            t.types().iter().all(|&member| note(self.ty(member).flags))
        } else {
            note(t.flags)
        };
        all.then_some(values)
    }
}

/// The nullish values a type of row `eq-null`'s operand holds
/// ([`Checker::nullish_values`]); at least one is `true`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NullishValues {
    pub null: bool,
    pub undefined: bool,
}

impl Checker<'_> {
    /// Row `no-evolving-any` (O-177, D-881, D-884): the declared type of
    /// the variable `declaration`, of an array declared empty, where the
    /// pin's is `autoArrayType`: in `submilli` mode `unknown[]` where a
    /// reference off the row's closed lists holds the array
    /// (`held_arrays`), each source file asked once; `None` otherwise, and
    /// in `pin` mode (the pin's evolving array).
    pub(crate) fn hook_held_evolving_array(&mut self, declaration: Node) -> Option<TypeId> {
        self.compiler_options.submilli_scope()?;
        if !self.is_held_evolving_array(declaration) {
            return None;
        }
        let unknown = self.unknown_type;
        Some(self.create_array_type(unknown))
    }

    /// Row `no-evolving-any` (O-177, D-881, D-884): the type the flow walk gives
    /// the assignment of an empty array literal to `reference`, a variable
    /// TypeScript types by its assignments (`autoType`: `let x;`, `let x =
    /// null`), where the pin's is an evolving array: in `submilli` mode
    /// `unknown[]` where a reference off the row's closed lists holds the
    /// variable (`held_arrays`); `None` otherwise, and in `pin`
    /// mode.
    pub(crate) fn hook_held_evolving_assignment(&mut self, reference: Node) -> Option<TypeId> {
        self.compiler_options.submilli_scope()?;
        if reference.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.get_resolved_symbol(reference);
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() || !self.is_held_evolving_array(declaration) {
            return None;
        }
        let unknown = self.unknown_type;
        Some(self.create_array_type(unknown))
    }

    /// Whether the variable `declaration` is one `held_arrays` finds held,
    /// each source file walked once.
    fn is_held_evolving_array(&mut self, declaration: Node) -> bool {
        let root = get_source_file_of_node(self.ast, declaration);
        match self.held_evolving_arrays.get(&root) {
            Some(held) => held.contains(&declaration),
            None => {
                let held = held_arrays::held_arrays(self.ast, &self.symbols, root);
                let is_held = held.contains(&declaration);
                self.held_evolving_arrays.insert(root, held);
                is_held
            }
        }
    }

    /// Row `no-evolving-any` (O-05, D-881): the type of a read of the
    /// evolving variable `symbol` (declared by `declaration`) whose type
    /// the flow walk cannot determine (`flow_type`, an evolving marker:
    /// the pin's TS7034 and TS7005 and an `any`): in `submilli` mode
    /// `unknown[]` for an array declared empty; for a `let` of no
    /// initializer, or of `null` or `undefined`, that nothing assigns
    /// after its declaration, the type of the one value it holds, `null`
    /// or `undefined`. `None` otherwise (a `var`'s keeps the pin's errors;
    /// a `let` that something assigns is row `evolving-variable-fallback`'s,
    /// `undetermined`), and in `pin` mode.
    /// Not at the read `node` an element's assignment writes through
    /// (`xs[k] = v`) that the walk does not take as the array's write (its
    /// key no number, `getTypeAtFlowArrayMutation`): there the write would
    /// go unseen by the later reads, so the pin's errors stay.
    pub(crate) fn hook_undetermined_evolving(
        &mut self,
        node: Node,
        symbol: SymbolId,
        declaration: Node,
        flow_type: TypeId,
    ) -> Option<TypeId> {
        self.compiler_options.submilli_scope()?;
        if flow_type == self.auto_array_type {
            let root = self.get_reference_root(node);
            let access = root.parent(self.ast);
            let assignment = access.parent(self.ast);
            if is_element_access_expression(self.ast, access)
                && access.expression(self.ast) == root
                && is_binary_expression(self.ast, assignment)
                && assignment.operator_token(self.ast).kind(self.ast) == SyntaxKind::EqualsToken
                && assignment.left(self.ast) == access
            {
                return None;
            }
            let unknown = self.unknown_type;
            return Some(self.create_array_type(unknown));
        }
        // (A `let`'s: the pin marks no assignments of a `var`,
        // `isMutableLocalVariableDeclaration`.)
        if flow_type != self.auto_type
            || !is_variable_declaration(self.ast, declaration)
            || !get_combined_node_flags(self.ast, declaration).intersects(NodeFlags::LET)
            || self.is_symbol_assigned(symbol)
        {
            return None;
        }
        let initializer = declaration.initializer(self.ast);
        let null = initializer.is_some()
            && skip_parentheses(self.ast, initializer).kind(self.ast) == SyntaxKind::NullKeyword;
        Some(if null {
            self.null_type
        } else {
            self.undefined_type
        })
    }
}

impl Checker<'_> {
    /// Row `and-falsy-operand` (O-129, D-232): the part of `t`, the type of
    /// the left operand of `a && b` (or `a &&= b`), that the expression may
    /// evaluate to, where the pin's is `extractDefinitelyFalsyTypes`. In
    /// `submilli` mode a member that may be falsy (its type facts hold
    /// `Falsy`) but has no falsy part to the pin
    /// (`getDefinitelyFalsyPartOfType` is `never`: a type parameter's type,
    /// `{}`, a string mapping, an intersection with a primitive, a numeric
    /// enum of computed members, an object type of row
    /// `object-type-truthiness`) is kept whole, and so is `number`, whose
    /// falsy part `0` leaves `NaN` out: the expression then has the union
    /// of both operands' types, as upstream types it.
    /// (Public: the lowering types an operator of wider operands so.)
    pub fn hook_and_falsy_operand(&mut self, t: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() {
            return self.extract_definitely_falsy_types(t);
        }
        self.map_type(t, &mut |c: &mut Checker, member: TypeId| {
            if member == c.number_type {
                return member;
            }
            let falsy = c.get_definitely_falsy_part_of_type(member);
            if c.ty(falsy).flags.intersects(TypeFlags::NEVER)
                && c.has_type_facts(member, TypeFacts::FALSY)
            {
                member
            } else {
                falsy
            }
        })
    }

    /// Row `nan-literal-truthiness` (O-191, D-985): whether `t`, of `flags`,
    /// is a number literal type of the value `NaN` in `submilli` mode, which
    /// has `number`'s type facts (it may be falsy); never in `pin` mode.
    pub(crate) fn hook_nan_literal(&self, t: TypeId, flags: TypeFlags) -> bool {
        flags.intersects(TypeFlags::NUMBER_LITERAL)
            && self.compiler_options.submilli_scope().is_some()
            && self.get_number_literal_value(t).0.is_nan()
    }

    /// Row `no-function-type` (O-18, I-778): whether `t` is the global
    /// `Function` or an intersection with it, narrowed again by the test
    /// that made it (`implied`, `Function`): the pin tells its own
    /// `Function` a function by its `bind`, which the runtime's has not, so
    /// the second narrowing of a member (inside its indexed access, then as
    /// a whole) gave `never`. In `submilli` mode only.
    pub(crate) fn hook_function_again(&self, t: TypeId, implied: TypeId) -> bool {
        let function = self.global_function_type;
        implied == function
            && self.compiler_options.submilli_scope().is_some()
            && (t == function
                || matches!(&self.ty(t).data, TypeData::Intersection(intersection)
                    if intersection.union_or_intersection.types.contains(&function)))
    }

    /// Rows `object-type-truthiness` (O-131, D-234, D-893) and
    /// `empty-object-route-truthiness` (O-190, D-920, D-1209): the type facts
    /// in `submilli` mode of the object type `t` (not `{}`, nor a function
    /// type, whose facts the pin's arms give first), or of the intersection
    /// `t` of object types, where a value of it may be a primitive; none where
    /// the pin's `ObjectStrictFacts`, which take it as always truthy and an
    /// object, hold.
    ///
    /// It may be one by O-131 where a `number`, a `string`, a `boolean` or a
    /// `bigint` is assignable to `t` (TypeScript's relation): the facts are
    /// those of `{}`. It may by O-190 where `{}`, which holds any of them, is,
    /// or where a primitive is in an instance of `t`
    /// (`profile::empty_object_route`): the value may then be falsy, and to
    /// `typeof` it stays an object, as TypeScript has it. The second is not
    /// told a caller that asks `OF_PREDICATE` (`hook_truth_in_walk`).
    ///
    /// An intersection is related as the relation relates an intersection
    /// target: each member without its own weak-type check (`isRelatedTo`'s
    /// common-property check is skipped under `IntersectionStateTarget`,
    /// `typeRelatedToEachType`), and the weak-type check of the whole. Each
    /// member's answers are kept (`primitive_fit`), so intersections that
    /// share a member relate it once. A member that is not an object type
    /// (a type parameter, a primitive) leaves the intersection the pin's,
    /// and so does an evolving array, which is an array that no relation
    /// takes (`resolveStructuredTypeMembers` has no case of it). Where the
    /// intersection is not related so, the pin's walk of it takes each
    /// object member's facts as the pin's (D-897).
    // Go: checker/relater.go:isRelatedTo (isPerformingCommonPropertyChecks),
    // checker/relater.go:structuredTypeRelatedToWorker (an intersection target)
    pub(crate) fn hook_object_type_truthiness(
        &mut self,
        t: TypeId,
        caller_only_needs: TypeFacts,
    ) -> Option<TypeFacts> {
        let held = self.held_primitive(t)?;
        if held != HeldPrimitive::Assigned && caller_only_needs.intersects(TypeFacts::OF_PREDICATE)
        {
            return None;
        }
        Some(self.facts_of_held(held))
    }

    /// The type facts of an object type that may hold a primitive as `held`
    /// says: those of `{}`, or an object's, which may be falsy.
    fn facts_of_held(&self, held: HeldPrimitive) -> TypeFacts {
        let (of_empty_object, of_object) = if self.strict_null_checks {
            (
                TypeFacts::EMPTY_OBJECT_STRICT_FACTS,
                TypeFacts::OBJECT_STRICT_FACTS,
            )
        } else {
            (TypeFacts::EMPTY_OBJECT_FACTS, TypeFacts::OBJECT_FACTS)
        };
        match held {
            HeldPrimitive::Assigned => of_empty_object,
            HeldPrimitive::ThroughEmptyObject | HeldPrimitive::ThroughTypeParameter => {
                of_object | TypeFacts::FALSY
            }
        }
    }

    /// Whether a caller of `get_type_facts` that needs `caller_only_needs`
    /// needs a fact an object may have (the `possible_facts` with which
    /// `type_facts_of_flags` asks of an object).
    pub(crate) fn needs_facts_of_an_object(&self, caller_only_needs: TypeFacts) -> bool {
        caller_only_needs.intersects(if self.strict_null_checks {
            TypeFacts::EMPTY_OBJECT_STRICT_FACTS
                | TypeFacts::FUNCTION_STRICT_FACTS
                | TypeFacts::OBJECT_STRICT_FACTS
        } else {
            TypeFacts::EMPTY_OBJECT_FACTS | TypeFacts::FUNCTION_FACTS | TypeFacts::OBJECT_FACTS
        })
    }

    /// How a value of the object type or intersection `t` may be a primitive
    /// (`hook_object_type_truthiness`).
    fn held_primitive(&mut self, t: TypeId) -> Option<HeldPrimitive> {
        self.compiler_options.submilli_scope()?;
        if !self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            // A member of an intersection takes the pin's facts in the
            // pin's walk of it, the intersection being related as a whole;
            // asked again while its own members resolve, it is a cycle
            // (D-896, D-897).
            if self.facts_of_intersection_member == Some(t)
                && !self.members_resolving.contains_key(&t)
            {
                self.facts_of_intersection_member = None;
                return None;
            }
            if !self.is_related_object(t) {
                return None;
            }
            let fit = self.primitive_fit(t);
            return if fit.assignable != 0 {
                Some(HeldPrimitive::Assigned)
            } else if fit.empty_object {
                Some(HeldPrimitive::ThroughEmptyObject)
            } else {
                (fit.instance != 0).then_some(HeldPrimitive::ThroughTypeParameter)
            };
        }
        let members = self.ty(t).types().to_vec();
        if !members.iter().all(|&m| self.is_related_object(m)) {
            return None;
        }
        self.primitive_held_by_all(&members, None)
    }

    /// How a value of the intersection of the object types `members`, and of
    /// type variables that may be at the primitives `variables`, may be a
    /// primitive.
    fn primitive_held_by_all(
        &mut self,
        members: &[TypeId],
        variables: Option<u8>,
    ) -> Option<HeldPrimitive> {
        let fits: Vec<PrimitiveFit> = members.iter().map(|&m| self.primitive_fit(m)).collect();
        let all_weak = variables.is_none() && fits.iter().all(|fit| fit.weak);
        let takes = |bits: fn(&PrimitiveFit) -> u8| {
            PRIMITIVE_BITS.into_iter().any(|bit| {
                let shares = |fit: &PrimitiveFit| fit.common & bit != 0;
                variables.is_none_or(|held| held & bit != 0)
                    && fits
                        .iter()
                        .all(|fit| bits(fit) & bit != 0 || (fit.weak && !shares(fit)))
                    && !(all_weak && !fits.iter().any(shares))
            })
        };
        if variables.is_none() && takes(|fit| fit.assignable) {
            Some(HeldPrimitive::Assigned)
        } else if variables.is_none() && fits.iter().all(|fit| fit.empty_object) {
            Some(HeldPrimitive::ThroughEmptyObject)
        } else {
            takes(|fit| fit.assignable | fit.instance)
                .then_some(HeldPrimitive::ThroughTypeParameter)
        }
    }

    /// Whether `hook_object_type_truthiness` relates the type `t`: an
    /// object type that is not an evolving array.
    fn is_related_object(&self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::OBJECT)
            && !self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::EVOLVING_ARRAY)
    }

    /// What `hook_object_type_truthiness` asks of the object type `t`, by
    /// primitive (`number`, `string`, `boolean`, `bigint`): whether it is
    /// assignable to `t`, whether its apparent type shares a property with
    /// `t` (`hasCommonProperties`), and whether `t` is weak (`isWeakType`).
    /// The answer is kept per type.
    ///
    /// While the relation runs, `t`'s answer is pending: the relation's
    /// structural step, which reads no member's type and holds wherever the
    /// relation does (`primitive_has_members_of` and the weak-type check).
    /// A relation that asks for `t`'s facts again (a member's type inferred
    /// from a narrowing of a value of `t`) is a cycle: every resolution
    /// begun since the relation began is circular
    /// (`mark_primitive_fit_cycle`), as a push that finds its own entry
    /// makes the entries above it, so each reports TypeScript's circularity
    /// error (TS7023, TS2310) and keeps no value computed from the pending
    /// answer (D-894). A computation the stack does not hold (a member
    /// resolution, a loop's flow cache) keeps the pending answer, which is
    /// never narrower than the final one.
    ///
    /// While `t`'s own member resolution is in progress, its members may be
    /// partial (`resolveObjectTypeMembers` sets them before it resolves
    /// index signatures and bases), and a relation of a partial type would
    /// be kept in the relation's cache: `t`'s facts asked then are a cycle,
    /// as a fit asked again while its relation runs: the resolutions begun
    /// since `t`'s member resolution began are circular, and the answer,
    /// that every primitive may be assigned (`{}`'s facts, possibly falsy),
    /// relates nothing and is not kept (D-895, D-896). Every other type is
    /// related as it is, with the pin's own view of a type whose members
    /// resolve, as any relation the pin runs then has.
    fn primitive_fit(&mut self, t: TypeId) -> PrimitiveFit {
        if let Some(&fit) = self.primitive_object_types.get(&t) {
            if let Some(start) = fit.relating_from {
                self.mark_primitive_fit_cycle(start);
            }
            return fit;
        }
        if let Some(&start) = self.members_resolving.get(&t) {
            self.mark_primitive_fit_cycle(start);
            return PrimitiveFit::WHILE_MEMBERS_RESOLVE;
        }
        let primitives = self.primitives();
        let apparent = primitives.map(|primitive| self.get_apparent_type(primitive));
        let mut fit = PrimitiveFit {
            weak: self.is_weak_type(t),
            common: 0,
            assignable: 0,
            instance: 0,
            empty_object: self.takes_empty_object(t),
            relating_from: None,
        };
        let mapped = self.mapped_instance(t);
        for (apparent, bit) in apparent.into_iter().zip(PRIMITIVE_BITS) {
            if self.has_common_properties(apparent, t) {
                fit.common |= bit;
            }
            if self.primitive_has_members_of(apparent, t) && !(fit.weak && fit.common & bit == 0) {
                fit.assignable |= bit;
            }
        }
        let pending = PrimitiveFit {
            instance: mapped.map_or(0, |_| 0b1111),
            relating_from: Some(self.type_resolutions.len()),
            ..fit
        };
        self.primitive_object_types.insert(t, pending);
        fit.instance = match mapped {
            Some(MappedInstance::Of(parameter)) => self.primitives_an_instance_holds(parameter, t),
            Some(MappedInstance::Held(held)) => held,
            None => 0,
        };
        // (`Readonly<T>` is the primitive at one, which is no weak type,
        // though its members are optional where `T`'s constraint's are.)
        if fit.instance != 0 && matches!(mapped, Some(MappedInstance::Of(_))) {
            fit.weak = false;
        }
        for (primitive, bit) in primitives.into_iter().zip(PRIMITIVE_BITS) {
            if fit.assignable & bit != 0 && !self.is_type_assignable_to(primitive, t) {
                fit.assignable &= !bit;
                if self.is_assignable_to_an_instance(primitive, t) {
                    fit.instance |= bit;
                }
            }
        }
        if fit.empty_object {
            let empty_object = self.empty_type_literal_type;
            fit.empty_object = self.is_type_assignable_to(empty_object, t);
        }
        self.primitive_object_types.insert(t, fit);
        fit
    }

    /// A fit asked again while its relation runs: every resolution begun
    /// since the stack held `start` entries is circular, as
    /// `pushTypeResolution` makes the entries from a cycle's start (and it
    /// marks `const_type_variable_memo` as that does). The work is the
    /// entries above `start`, a push's own cycle search.
    // Go: checker/checker.go:pushTypeResolution (a cycle found)
    fn mark_primitive_fit_cycle(&mut self, start: usize) {
        self.const_type_variable_memo.mark = self.const_type_variable_memo.mark.wrapping_add(1);
        for resolution in self.type_resolutions.iter_mut().skip(start) {
            resolution.result = false;
        }
    }

    /// Whether the apparent type `apparent` of a primitive has what the
    /// object type `t` requires of its members, the relation's structural
    /// step before it reads a member's type (`structuredTypeRelatedTo`): no
    /// required property of `t` is missing from it (`getUnmatchedProperty`),
    /// it has an index signature that applies to each of `t`'s keys
    /// (`getApplicableIndexInfo`), and `t` has no call or construct
    /// signature.
    fn primitive_has_members_of(&mut self, apparent: TypeId, t: TypeId) -> bool {
        if self
            .get_unmatched_property(apparent, t, false, false)
            .is_some()
            || self.type_has_call_or_construct_signatures(t)
        {
            return false;
        }
        let infos = self.get_index_infos_of_type(t);
        infos.iter().all(|&info| {
            let key_type = self.index_info(info).key_type;
            self.get_applicable_index_info(apparent, key_type).is_some()
        })
    }
}

/// The bits of the primitives `hook_object_type_truthiness` asks about in
/// [`PrimitiveFit`]: `number`, `string`, `boolean`, `bigint`.
const PRIMITIVE_BITS: [u8; 4] = [1, 2, 4, 8];

impl PrimitiveFit {
    /// The answer while the type's own member resolution is in progress:
    /// every primitive may be assigned (see `Checker::primitive_fit`,
    /// D-895, D-896).
    const WHILE_MEMBERS_RESOLVE: Self = Self {
        weak: false,
        common: 0b1111,
        assignable: 0b1111,
        instance: 0,
        empty_object: true,
        relating_from: None,
    };
}

/// How a value of an object type may be a primitive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldPrimitive {
    /// A primitive is assignable to the type (O-131).
    Assigned,
    /// None is, but `{}`, which holds one, is (O-190).
    ThroughEmptyObject,
    /// None is, but one is assignable to an instance of the type (O-190).
    ThroughTypeParameter,
}

/// What an object type is to each primitive (see
/// `Checker::primitive_fit`): each primitive's bit of `common`, `assignable`
/// and `instance` is its [`PRIMITIVE_BITS`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct PrimitiveFit {
    /// The type is weak (`isWeakType`).
    weak: bool,
    /// The primitive's apparent type shares a property with the type.
    common: u8,
    /// The primitive is assignable to the type.
    assignable: u8,
    /// The primitive, which is not, is in an instance of the type at types
    /// for the type parameters it names (`profile::empty_object_route`).
    instance: u8,
    /// `{}` is assignable to the type, in `submilli` mode's assignability.
    empty_object: bool,
    /// While the relation runs: how many entries the type-resolution stack
    /// held when it began.
    relating_from: Option<usize>,
}
