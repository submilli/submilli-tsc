//! Member and name hints (DIA-002, `docs/diagnostics.md`, "Hint
//! catalog"; parity rows of the runtime's unknown-member and unknown-name
//! families, `docs/diagnostics-parity.tsv`): typed help added to the
//! pin's diagnostics of an unknown member (TS2339, TS2551, TS2550,
//! TS2812, TS2576, TS7053) and of an unknown name (TS2304, TS2552, TS2503, TS2833 and the pin's
//! `lib` and `@types` advice codes) in `submilli` mode. The pin's code,
//! message and span are unchanged (D-013, CD-002); the help is the
//! model's (`diagnostic::Help`), which the renderers and the projection
//! show.
//!
//! The facts are captured where the diagnostic is made (principle 7,
//! D-830): right after the check, while the checker that reported it
//! holds its records, from the pin's diagnostic itself (its code, its
//! node, its message arguments: the pin's own suggestion), the types the
//! check recorded at the node's receiver, and checker queries of them. A
//! renderer never calls the checker.
//!
//! - **Members** (`members`): the receiver's members, ranked by their
//!   similarity to the missing name and capped at [`CANDIDATES`] with the
//!   total, methods first; the near miss (`DidYouMean`): the pin's, else
//!   an equivalent the receiver has (`add` → `set` of a `Map`), else the
//!   runtime's; the receiver's declaration lifted with its members and
//!   their doc summaries (`lift`); the runtime's repairs where they apply
//!   (a union receiver to narrow, `X.new` to construct, an instance
//!   member read on its class, a static read through an instance, the
//!   pin's `lib` advice).
//! - **Names** (`names`): the names in scope of the reference's meaning,
//!   ranked and capped the same way, without the names only the checker
//!   may use (`global_scope::CHECKER_ONLY`, the renderer's reserved
//!   names); the near miss; the runtime's import suggestions (a loaded
//!   package that exports the name) as rewrites; the runtime's
//!   replacement of a global it lacks (`Date` → `Temporal`) and the pin's
//!   `lib` and `@types` advice answered.
//!
//! - **Calls** (`calls`, DIA-003): the callee's signature as declared
//!   (every overload where none matched), the parameter the failing
//!   argument is passed to, the missing arguments as placeholders.
//! - **Assignments** (`assign`, DIA-003): the field-level difference of
//!   the value the check recorded and the type it was checked against,
//!   the expected type's declaration, an excess field's near miss and the
//!   valid fields.
//! - **Possibly `null` or `undefined`** (`nullable`, DIA-003): the
//!   expression named, with the runtime-checked `!`, a `??` fallback and a
//!   guard.
//!
//! - **Earlier checks** (`earlier_checks`, DIA-008): why a check that the
//!   program makes of such a value does not hold at the read.
//!
//! - **Values of no member** (`no_value`, DIA-008), **places of a fixed
//!   type** (`fixed_places`, DIA-008: a tuple's `length`, the right of `in`)
//!   and **read-only members** (`read_only`, DIA-008).
//!
//! - **Conversions** (`conversions`, DIA-005): of an assignment's and an
//!   argument's value that is no object, the conversion, the fallback or the
//!   test that gives it the expected type.
//! - **Advice** (`advice`, DIA-005): of every other code, a note of what to
//!   do, and the edit where one is certain.
//! - **Syntax errors** (`syntax`, DIA-005): how the construct is written,
//!   and the token or the word to write, as the parser confirms.
//!
//! - **Values typed `void`** (`void_values`, PRF-052): why a test leaves
//!   `void` in a type, with the declared result that repairs it.
//!
//! - **Values of `Object.assign`** (`assigned_values`, PRF-061): why a
//!   member of a source is none of the call's value.
//!
//! - **Arrays made and filled** (`filled_arrays`, PRF-065): the type argument
//!   of a `new Array(n).fill(v)` or an `Array(n).fill(v)`, where the program
//!   stores or asks for elements of another type than `v`'s.
//!
//! - **Members that may be left out** (`listed_options`, PRF-471): the
//!   `undefined` that `Object.values` and `Object.entries` list of one, left
//!   out.
//!
//! All the hints of one program share one budget of work ([`WORK`],
//! `rank::Work`, D-830): a program that spends it gets no more hints. The
//! notes of DIA-008 that walk have one of their own ([`FACTS`]).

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

mod advice;
mod assign;
mod assigned_values;
mod body_ends;
mod bounds;
mod calls;
mod casts;
mod conversions;
mod definite;
mod earlier_checks;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod evaluation;
mod exports;
mod filled_arrays;
mod fixed_places;
mod flow;
mod lift;
mod listed_options;
mod members;
mod names;
mod narrowing;
mod no_value;
mod nullable;
mod packages;
mod rank;
mod read_only;
mod rendered;
mod repairs;
mod repeats;
mod rows;
mod syntax;
mod targets;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests_calls;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests_checks;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests_facts;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests_modules;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests_narrowing;
mod void_values;

use std::collections::BTreeMap;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{FileId, Span};

use crate::ast::Ast;
use crate::diagnostic::{CandidateKind, Diagnostic, Help, Related};
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::{GlobalScope, LIBRARY_DIRECTORY, RESERVED_PREFIX};
use crate::modules::Resolution;
use crate::prelude::{Checker, Node, SymbolFlags, SymbolId, SyntaxKind, TypeId};
use crate::program::{CheckerPool, Program};
use crate::sources::{Files, text_of};

use rank::{Work, count};

/// Row `cast-call-missing-argument` (O-172), whose cast error has its own
/// repair note.
const CAST_CALL_MISSING_ARGUMENT: &str = "cast-call-missing-argument";
/// Row `cast-call-absent-argument` (O-189, D-935), whose cast error has
/// O-172's repair note.
const CAST_CALL_ABSENT_ARGUMENT: &str = "cast-call-absent-argument";

/// The row of the relation's errors of a property with only a setter at one
/// that reads (O-120).
const SETTER_ONLY_READ: &str = "setter-only-read";

/// The repair of those errors.
const SETTER_ONLY_REPAIR: &str = "a property with only a setter reads as `undefined`: declare a getter of its name beside the setter";

/// The most candidates a list names (`docs/diagnostics.md`, "Hint
/// catalog"); the help names the total beside them.
const CANDIDATES: usize = 20;

/// The work all the hints of one program may do (D-830): about a tenth
/// of a second.
const WORK: u64 = 40_000_000;

/// The work of the notes that say why a value is what it is at a read
/// (`earlier_checks`, `read_only`, `calls`; DIA-008). It is apart from
/// [`WORK`], so that a program that spends it keeps each error's repairs.
const FACTS: u64 = 10_000_000;

/// The codes of an unknown member: TS2339, TS2551 (with the pin's
/// suggestion), TS2550 and TS2812 (with the pin's `lib` advice), TS2576
/// (a static read through an instance), TS7053 (an element access by a
/// literal key the receiver has not, under `noImplicitAny`).
const MEMBER_CODES: [i32; 6] = [2339, 2551, 2550, 2812, 2576, 7053];

/// TS7053 (an element access by a key that names no member), whose key of
/// no literal gets the receiver's keys (DIA-007).
const DYNAMIC_KEY_CODE: i32 = 7053;

/// The codes of an unknown name: TS2304, TS2552 (with the pin's
/// suggestion), TS2503 and TS2833 (a namespace, the second with the pin's
/// suggestion), and the pin's advice to change the `lib` option or
/// install `@types` packages. The pin advises `@types` by TS2580, TS2581,
/// TS2582 and TS2867 only under a wildcard `types` option
/// (`getCannotFindNameDiagnosticForName`), which `submilli` mode never
/// sets (`front_end::submilli_options`): it gives TS2591, TS2592, TS2593
/// and TS2868 instead, so those four are not listed.
const NAME_CODES: [i32; 10] = [2304, 2552, 2503, 2833, 2583, 2584, 2591, 2592, 2593, 2868];

/// The codes whose message advises a `lib` option or an `@types` package,
/// which Submilli has not (I-028).
const ADVICE_CODES: [i32; 8] = [2550, 2812, 2583, 2584, 2591, 2592, 2593, 2868];

/// The codes of an unknown export (DIA-006): TS2305 (no exported member),
/// TS2724 (with the pin's suggestion), TS2614 (with its default import),
/// TS2459 and TS2460 (a name the module declares, unexported or exported
/// under another name), TS2694 (a namespace's or an enum's member named
/// in a type).
const EXPORT_CODES: [i32; 6] = [2305, 2724, 2614, 2459, 2460, 2694];

/// The codes of a module specifier that names nothing (DIA-006): TS2307
/// and TS6137 (an `@types` package). TS2591 (and TS2580, under a wildcard
/// `types`, which `submilli` mode never sets) at a module specifier, the
/// pin's for a Node.js module's name, is a name code the name family
/// hands over by its node.
const PACKAGE_CODES: [i32; 2] = [2307, 6137];

/// The code of a value a package exports as a type alone (I-649).
const TYPE_ONLY_CODE: i32 = 1362;

/// The codes of a call (DIA-003): TS2554 and TS2555 (the argument
/// count), TS2575 (a count no overload takes), TS2556 (a spread argument
/// of no tuple type), TS2345 (an argument's type), TS2769 (no overload
/// matches).
const CALL_CODES: [i32; 6] = [2554, 2555, 2575, 2556, 2345, 2769];

/// The codes of an assignment (DIA-003): TS2322 (a type not assignable),
/// TS2741 (a property missing), TS2739 and TS2740 (several missing),
/// TS2353 and TS2561 (an object literal's excess property, the second
/// with the pin's suggestion).
const ASSIGN_CODES: [i32; 6] = [2322, 2741, 2739, 2740, 2353, 2561];

/// The codes of a value possibly `null` or `undefined` (DIA-003): of an
/// expression (TS2531 `null`, TS2532 `undefined`, TS2533 both), of a
/// name or a property path (TS18047, TS18048, TS18049) and of a callee
/// (TS2721, TS2722, TS2723).
const NULLABLE_CODES: [i32; 9] = [2531, 2532, 2533, 18047, 18048, 18049, 2721, 2722, 2723];

/// The codes of a tuple's bounds (DIA-007): TS2493 (no element at the
/// index, of an element access or a destructuring) and TS2514 (a
/// negative index).
const BOUNDS_CODES: [i32; 2] = [2493, 2514];

/// The code of an index of no `number` type, of a receiver of `number`
/// indexes (DIA-007).
const INDEX_TYPE_CODE: i32 = 7015;

/// The codes of definite assignment (DIA-007): TS2454 (a variable read
/// before it is assigned) and TS2564 (a property neither initialized nor
/// assigned in the constructor).
const DEFINITE_CODES: [i32; 2] = [2454, 2564];

/// The codes of a `this` of no type (PRF-008): TS2683 (implicitly `any`)
/// and TS7041 (an arrow function's of the module).
const THIS_CODES: [i32; 2] = [2683, 7041];

/// The code of a count of type arguments, whose span is their list
/// (DIA-005).
const TYPE_ARGUMENTS_CODE: i32 = 2558;

/// The code of a cast of no overlap (DIA-007).
const CAST_CODE: i32 = 2352;

pub(crate) use repairs::repair;
pub(crate) use repeats::drop_repeats;
pub(crate) use syntax::attach_syntax;
pub(crate) use targets::{Misfit, targets};

/// Which family of hints a code takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Member,
    Name,
    Export,
    Package,
    TypeOnly,
    Call,
    Assign,
    Nullable,
    Bounds,
    IndexType,
    Definite,
    Cast,
    This,
    Flow,
    /// A code of no family of its own (`advice`).
    Advice,
}

impl Family {
    fn of(code: i32) -> Option<Self> {
        if MEMBER_CODES.contains(&code) {
            Some(Self::Member)
        } else if NAME_CODES.contains(&code) {
            Some(Self::Name)
        } else if EXPORT_CODES.contains(&code) {
            Some(Self::Export)
        } else if PACKAGE_CODES.contains(&code) {
            Some(Self::Package)
        } else if code == TYPE_ONLY_CODE {
            Some(Self::TypeOnly)
        } else if CALL_CODES.contains(&code) {
            Some(Self::Call)
        } else if ASSIGN_CODES.contains(&code) {
            Some(Self::Assign)
        } else if NULLABLE_CODES.contains(&code) {
            Some(Self::Nullable)
        } else if BOUNDS_CODES.contains(&code) {
            Some(Self::Bounds)
        } else if code == INDEX_TYPE_CODE {
            Some(Self::IndexType)
        } else if DEFINITE_CODES.contains(&code) {
            Some(Self::Definite)
        } else if code == CAST_CODE {
            Some(Self::Cast)
        } else if THIS_CODES.contains(&code) {
            Some(Self::This)
        } else if flow::CODES.contains(&code) {
            Some(Self::Flow)
        } else if advice::advises(code) {
            Some(Self::Advice)
        } else {
            None
        }
    }
}

/// Whether the pin's message of `code` advises a `lib` option or an
/// `@types` package.
fn advises_lib(code: i32) -> bool {
    ADVICE_CODES.contains(&code)
}

/// Adds the hints of each of `reported` (the pin's diagnostics, in the
/// order the front end projected them) to its projection in `projected`,
/// the same index of it: its helps, and the related locations a hint
/// names (the expected type's declaration, DIA-003). Each is located at
/// its node in the caller's file; one of no file of the caller's, or of
/// a node it has no hint for, is left as it is. A message of any code
/// that names a name the renderer makes gets a note of what it stands
/// for (DIA-006, `rendered`).
///
/// # Errors
///
/// An internal failure when a span of a hint is outside its file.
pub(crate) fn attach(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    resolution: &Resolution,
    reported: &[crate::prelude::Diagnostic],
    projected: &mut [Diagnostic],
) -> Result<(), CompilerFailure> {
    let ast = program.ast();
    // (The relation's errors of row `setter-only-read`, whatever their code:
    // an assignment's, an argument's, an `implements` clause's.)
    for (diagnostic, target) in reported.iter().zip(projected.iter_mut()) {
        if diagnostic.submilli_rule == Some(SETTER_ONLY_READ) {
            target.help.push(Help::Note {
                text: SETTER_ONLY_REPAIR.to_string(),
            });
        }
    }
    // The reads whose narrowing a row refused (`narrowing`), of the files a
    // diagnostic is in.
    let files_reported = reported.iter().map(|diagnostic| diagnostic.file).collect();
    let settled = pool.checker().settle_walk_notes(&files_reported);
    narrowing::note_reads_by_order(program, pool.checker(), &settled.grown, reported);
    narrowing::note_pattern_reads(ast, pool.checker());
    let refused = narrowing::Refused::new(ast, pool.checker(), &settled.pinned);
    // The diagnostics of each file to hint, by index.
    let mut by_file: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    for (index, diagnostic) in reported.iter().enumerate() {
        let renders = projected
            .get(index)
            .is_some_and(|diagnostic| names_rendered(diagnostic, &[]));
        if (Family::of(diagnostic.code).is_some()
            || diagnostic.submilli_rule.is_some()
            || void_values::may_be_of_void(diagnostic.code)
            || renders
            || refused.holds(diagnostic.file))
            && files.is_source(diagnostic.file)
        {
            by_file.entry(diagnostic.file).or_default().push(index);
        }
    }
    if by_file.is_empty() {
        return Ok(());
    }
    let mut hinter = Hinter::new(program, pool, files, scope, resolution);
    for (root, indexes) in by_file {
        let Located { nodes, enclosing } = locate(ast, root, reported, &indexes);
        for index in indexes {
            if hinter.work.spent() {
                return Ok(());
            }
            let Some(diagnostic) = reported.get(index) else {
                continue;
            };
            let mut related = Vec::new();
            let mut helps = match (Family::of(diagnostic.code), nodes.get(&index)) {
                // A member that the holder of an empty array has not: those of
                // TypeScript's type of the value are no repair (D-2012).
                (Some(Family::Member), _) if diagnostic.is_of_an_empty_array => Vec::new(),
                // A `this` outside a class, which row `this-outside-class`
                // leaves to the pin's error at it (O-60): the row's repair,
                // or a program would be given a `this` parameter.
                (Some(Family::This | Family::Nullable), Some(&node))
                    if node.kind(ast) == SyntaxKind::ThisKeyword
                        && !crate::class_declaration_rules::is_of_a_class(ast, node) =>
                {
                    vec![Help::Note {
                        text: crate::class_declaration_rules::THIS_OUTSIDE_CLASS_REPAIR.to_string(),
                    }]
                }
                // TS7053 of an element access by a key of no literal
                // (DIA-007); TS2576 there is a static member's, as of a
                // literal key.
                (Some(Family::Member), Some(&node))
                    if diagnostic.code == DYNAMIC_KEY_CODE && is_dynamic_access(ast, node) =>
                {
                    hinter.dynamic_key(node)
                }
                (Some(Family::Member), Some(&node)) => hinter.member(diagnostic, root, node)?,
                // The pin's advice to install Node.js's types for a module
                // specifier is a package's.
                (Some(Family::Name), Some(&node)) if is_specifier_like(ast, node) => {
                    hinter.package(diagnostic, root, node)?
                }
                (Some(Family::Name), Some(&node)) => hinter.name(diagnostic, root, node)?,
                (Some(Family::Export), Some(&node)) => hinter.export(diagnostic, node)?,
                (Some(Family::Package), Some(&node)) => hinter.package(diagnostic, root, node)?,
                (Some(Family::TypeOnly), Some(&node)) => {
                    hinter.type_only_export(node).into_iter().collect()
                }
                (Some(Family::Call), Some(&node)) => {
                    hinter.call(diagnostic, root, At::Exact(node), &mut related)?
                }
                // Excess arguments: a span no node ends at exactly.
                (Some(Family::Call), None) => match enclosing.get(&index) {
                    Some(&node) => {
                        hinter.call(diagnostic, root, At::Enclosing(node), &mut related)?
                    }
                    None => Vec::new(),
                },
                (Some(Family::Assign), Some(&node)) => {
                    hinter.assignment(diagnostic, node, &mut related)?
                }
                // A `return`'s keyword: the statement holds it.
                (Some(Family::Assign), None) => match enclosing.get(&index) {
                    Some(&node) if node.kind(ast) == SyntaxKind::ReturnStatement => {
                        hinter.assignment(diagnostic, node, &mut related)?
                    }
                    _ => Vec::new(),
                },
                (Some(Family::Nullable), Some(&node)) => {
                    hinter.nullable(diagnostic, root, node, &mut related)?
                }
                (Some(Family::Bounds), Some(&node)) => {
                    hinter.tuple_bounds(diagnostic, root, node)?
                }
                (Some(Family::IndexType), Some(&node)) => hinter.index_type(node),
                (Some(Family::Definite), Some(&node)) if diagnostic.code == 2454 => {
                    hinter.unassigned(node, &mut related)?
                }
                (Some(Family::Definite), Some(&node)) => hinter.uninitialized(root, node)?,
                // A relation hook's cast error (D-907): a cast through
                // `unknown` steers around the row, so no such rewrite; row
                // `cast-call-missing-argument`'s repair is its note, and
                // `cast-call-absent-argument`'s too.
                (Some(Family::Cast), Some(_))
                    if matches!(
                        diagnostic.submilli_rule,
                        Some(CAST_CALL_MISSING_ARGUMENT | CAST_CALL_ABSENT_ARGUMENT)
                    ) =>
                {
                    vec![Help::Note {
                        text: "pass every argument the function requires: cast to a function type whose parameters it requires too, or call the function where it is named".to_string(),
                    }]
                }
                (Some(Family::Cast), Some(_)) if diagnostic.submilli_rule.is_some() => Vec::new(),
                (Some(Family::Cast), Some(&node)) => hinter.cast(root, node)?,
                // (A clause's span is its `case x:`, a `return`'s its keyword.)
                (Some(Family::Flow), at) => match at.or_else(|| enclosing.get(&index)) {
                    Some(&node) => hinter.flow(diagnostic.code, root, node)?,
                    None => Vec::new(),
                },
                (Some(Family::Advice), at) => {
                    let at = at.or_else(|| enclosing.get(&index)).copied();
                    hinter.advice(diagnostic, root, at)?
                }
                _ => Vec::new(),
            };
            if let Some(&node) = nodes.get(&index).or_else(|| enclosing.get(&index))
                && !is_of_form(diagnostic.code)
            {
                let mut causes = hinter.refused_narrowings(&refused, node, &mut related)?;
                causes.extend(hinter.void_note(diagnostic, node));
                causes.extend(hinter.assigned_note(diagnostic, node));
                causes.extend(hinter.filled_array_repair(diagnostic, node)?);
                causes.extend(hinter.listed_option_repair(diagnostic, node)?);
                // Why the value has its type is the repair, and not what the
                // notes alone say to do of the error, nor a conversion.
                if !causes.is_empty()
                    && (are_notes(&helps)
                        || Family::of(diagnostic.code) == Some(Family::Assign)
                            && !helps
                                .iter()
                                .any(|help| matches!(help, Help::FieldDiff { .. })))
                {
                    helps.clear();
                }
                helps.extend(causes);
                // (Beside what the code's note says to do: a `return` at the
                // end is a repair too.)
                helps.extend(hinter.refused_at_end(
                    &refused,
                    diagnostic.code,
                    node,
                    &mut related,
                )?);
            }
            let mut named = None;
            if let Some(row) = diagnostic.submilli_rule
                && let Some(&node) = nodes.get(&index).or_else(|| enclosing.get(&index))
            {
                let (repairs, row) = hinter.row_repairs(diagnostic, row, node)?;
                // (The row's repair, in place of the code's note.)
                if !repairs.is_empty()
                    && Family::of(diagnostic.code) == Some(Family::Advice)
                    && are_notes(&helps)
                {
                    helps.clear();
                }
                helps.extend(repairs);
                named = row;
            }
            if let Some(target) = projected.get(index)
                && names_rendered(target, &helps)
            {
                let texts = shown_texts(target, &helps);
                let notes = hinter.rendered_names(texts);
                helps.extend(notes);
            }
            // What the diagnostic's own family found nothing to say of.
            if helps.is_empty()
                && projected
                    .get(index)
                    .is_some_and(|target| target.help.is_empty())
            {
                let text = advice::note(diagnostic.code, &diagnostic.message_args);
                helps.extend(text.map(|text| Help::Note { text }));
            }
            // A diagnostic whose hints the budget cut off gets none.
            if hinter.work.spent() {
                return Ok(());
            }
            if let Some(target) = projected.get_mut(index) {
                target.help.extend(helps);
                target.related.extend(related);
                target.rule = named.or(target.rule);
            }
        }
    }
    Ok(())
}

/// Whether the errors of `code` are of how the program is written, which no
/// type of a value causes: the grammar's (TS1xxx), and `??` beside `||`.
const fn is_of_form(code: i32) -> bool {
    matches!(code, 1000..=1999 | 5076)
}

/// Whether `helps` are notes alone: they say what to do, or why, and give no
/// edit and no declaration, so they give way to the cause of the error.
pub(crate) fn are_notes(helps: &[Help]) -> bool {
    helps.iter().all(|help| matches!(help, Help::Note { .. }))
}

/// The texts of `diagnostic` that may name a declaration by a name the
/// renderer makes: its message, its chain, and the declarations its `helps`
/// show.
fn shown_texts<'t>(diagnostic: &'t Diagnostic, helps: &'t [Help]) -> impl Iterator<Item = &'t str> {
    std::iter::once(diagnostic.message.as_str())
        .chain(
            diagnostic
                .chain
                .iter()
                .map(|chained| chained.message.as_str()),
        )
        .chain(helps.iter().filter_map(|help| match help {
            Help::Declaration { text, .. } => Some(text.as_str()),
            _ => None,
        }))
}

/// Whether one of the [`shown_texts`] names a name the renderer makes
/// (`rendered`).
fn names_rendered(diagnostic: &Diagnostic, helps: &[Help]) -> bool {
    shown_texts(diagnostic, helps)
        .any(|text| text.contains(RESERVED_PREFIX) || text.contains(LIBRARY_DIRECTORY))
}

/// Whether `node` is an element access whose key is no literal (`o[k]`),
/// at which the pin reports TS7053 of a key that names no member it can
/// see (a literal key's is at the access too, and is a member's).
fn is_dynamic_access(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ElementAccessExpression
        && !members::is_literal_key(ast, node.argument_expression(ast))
}

/// Whether the statement of the file `root` that ends at `end` ends in its
/// own `;` or `}`: another may follow it on its line.
fn is_ended(ast: &Ast, root: Node, end: i32) -> bool {
    let text = crate::frontend::diagnosticwriter::FileLike::Source(root).text(ast);
    usize::try_from(end)
        .ok()
        .and_then(|end| text.get(..end))
        .is_some_and(|before| before.ends_with([';', '}']))
}

/// The offset of the `)` that closes the parameters of `function` in the
/// file `root`; `None` of an arrow function that writes none.
fn parameters_close(ast: &Ast, root: Node, function: Node) -> Option<usize> {
    let text = crate::frontend::diagnosticwriter::FileLike::Source(root).text(ast);
    let mut at = match function.parameters(ast).last() {
        Some(last) => last.end(ast),
        None => {
            // After the `(`, the first past the name and the type parameters.
            let name = Some(function.name(ast)).filter(|name| name.is_some());
            let before = function.type_parameters(ast).last().or(name);
            let from = before.map_or_else(
                || crate::scanner_util::get_token_pos_of_node(ast, function, root, false),
                |node| node.end(ast),
            );
            let from = usize::try_from(from).ok()?;
            let until = usize::try_from(function.end(ast)).ok()?;
            let open = text.get(from..until)?.find('(')?;
            i32::try_from(from.checked_add(open)?.checked_add(1)?).ok()?
        }
    };
    let mut after = |at: i32| {
        let at = crate::scanner_util::skip_trivia(&text, at);
        let rest = text.get(usize::try_from(at).ok()?..)?;
        Some((at, rest.chars().next()?))
    };
    let (mut close, mut found) = after(at)?;
    if found == ',' {
        at = close.checked_add(1)?;
        (close, found) = after(at)?;
    }
    if found != ')' {
        return None;
    }
    usize::try_from(close).ok()
}

/// Whether `node` is a string literal, as a module specifier is.
fn is_specifier_like(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
    )
}

/// Where a diagnostic of the call family is reported (`calls`).
#[derive(Clone, Copy, Debug)]
enum At {
    /// The node whose span is the diagnostic's.
    Exact(Node),
    /// The deepest node that holds the diagnostic's span, which no node
    /// has exactly (the pin's span of excess arguments, from the first
    /// one's token to the last one's end).
    Enclosing(Node),
}

/// The nodes the diagnostics of one file are reported at.
struct Located {
    /// The deepest node that holds a diagnostic's start and ends at its
    /// end, by the diagnostic's index.
    nodes: FxHashMap<usize, Node>,
    /// For a diagnostic of no such node, the deepest node that holds its
    /// span (a `return`'s keyword, excess arguments).
    enclosing: FxHashMap<usize, Node>,
}

/// The node each of the diagnostics `indexes` of `reported` (all in the
/// file `root`) is reported at: the deepest node that holds its start
/// and ends at its end, else the deepest node that holds its span. A
/// walk of the file's nodes for each, an explicit stack; the second walk
/// finds the diagnostics a node holds by a binary search of their starts.
fn locate(
    ast: &Ast,
    root: Node,
    reported: &[crate::prelude::Diagnostic],
    indexes: &[usize],
) -> Located {
    let mut by_end: FxHashMap<i32, Vec<(usize, i32)>> = FxHashMap::default();
    for &index in indexes {
        if let Some(diagnostic) = reported.get(index) {
            by_end
                .entry(diagnostic.end)
                .or_default()
                .push((index, diagnostic.pos));
        }
    }
    let mut nodes = FxHashMap::default();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node != root
            && let Some(targets) = by_end.get(&node.end(ast))
        {
            let pos = node.pos(ast);
            for &(index, start) in targets {
                // A parent is met before its children: the last is the
                // deepest.
                if pos <= start {
                    nodes.insert(index, node);
                }
            }
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    // The others, by start: of the families that read a node holding
    // the span (a call's excess arguments, a `return`'s keyword).
    let mut unmatched: Vec<(i32, i32, usize)> = indexes
        .iter()
        .filter(|index| !nodes.contains_key(index))
        .filter_map(|&index| {
            let diagnostic = reported.get(index)?;
            (matches!(
                Family::of(diagnostic.code),
                Some(Family::Call | Family::Assign | Family::Flow)
            ) || diagnostic.code == TYPE_ARGUMENTS_CODE)
                .then_some((diagnostic.pos, diagnostic.end, index))
        })
        .collect();
    let mut enclosing = FxHashMap::default();
    if unmatched.is_empty() {
        return Located { nodes, enclosing };
    }
    unmatched.sort_unstable();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node != root {
            let (pos, end) = (node.pos(ast), node.end(ast));
            let first = unmatched.partition_point(|&(start, _, _)| start < pos);
            // A node that holds no start holds no span, nor do its
            // children.
            if unmatched
                .get(first)
                .is_none_or(|&(start, _, _)| start > end)
            {
                continue;
            }
            for &(start, stop, index) in unmatched.get(first..).unwrap_or(&[]) {
                if start > end {
                    break;
                }
                // The nodes that hold a span are a chain met from the
                // outermost: the last is the deepest.
                if stop <= end {
                    enclosing.insert(index, node);
                }
            }
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    Located { nodes, enclosing }
}

/// The state of the hints of one program.
struct Hinter<'h, 'c, 'p, 'd> {
    checker: &'h mut Checker<'c>,
    ast: &'p Ast,
    program: &'p Program,
    files: &'h Files<'p>,
    scope: &'h GlobalScope<'d>,
    /// The modules a relative specifier may name (`packages`).
    resolution: &'h Resolution,
    work: Work,
    /// [`FACTS`].
    facts: Work,
    /// The members of each receiver type, read once (`members`).
    members: FxHashMap<TypeId, Rc<[members::Member]>>,
    /// The lifted declaration of each declaration and side, made once
    /// (`lift`).
    lifted: FxHashMap<(SymbolId, lift::Shape), Option<Rc<lift::Lifted>>>,
    /// Where an import goes in each file, found once (`names`).
    starts: FxHashMap<Node, i32>,
    /// The index of each runtime declaration file among the rendered
    /// ones, found once (`lift`).
    library_files: FxHashMap<Node, Option<usize>>,
    /// The steps of the checker's walk of each class's or interface's
    /// bases, counted once (`members`).
    base_walks: FxHashMap<TypeId, u64>,
    /// The declarations of each module's exports, counted once
    /// (`names`).
    export_declarations: FxHashMap<Node, usize>,
    /// The packages that export each name, read once (`names`).
    exporters: Option<names::Exporters>,
    /// The names of the renderer's forms the caller's files write
    /// themselves, read once (`rendered`).
    caller_tokens: Option<std::collections::BTreeSet<String>>,
    /// Whether each class has a constructor with a body, found once
    /// (`definite`).
    constructed: FxHashMap<Node, bool>,
}

impl<'h, 'c, 'p, 'd> Hinter<'h, 'c, 'p, 'd> {
    /// A hinter of the program that `pool` checked, with its whole allowance.
    fn new(
        program: &'p Program,
        pool: &'h mut CheckerPool<'c>,
        files: &'h Files<'p>,
        scope: &'h GlobalScope<'d>,
        resolution: &'h Resolution,
    ) -> Self {
        Self {
            checker: pool.checker(),
            ast: program.ast(),
            program,
            files,
            scope,
            resolution,
            work: Work::new(WORK),
            facts: Work::new(FACTS),
            members: FxHashMap::default(),
            lifted: FxHashMap::default(),
            starts: FxHashMap::default(),
            library_files: FxHashMap::default(),
            base_walks: FxHashMap::default(),
            export_declarations: FxHashMap::default(),
            exporters: None,
            caller_tokens: None,
            constructed: FxHashMap::default(),
        }
    }
}

impl Hinter<'_, '_, '_, '_> {
    /// Whether `symbol` is a class of no name a program may write (an
    /// `export default class {}`'s is `default`).
    fn nameless_class(&self, symbol: SymbolId) -> bool {
        let data = self.checker.sym(symbol);
        if data.name.is_internal() {
            return true;
        }
        if !data.flags.intersects(SymbolFlags::CLASS) {
            return false;
        }
        let declaration = data.value_declaration;
        !declaration.is_nil()
            && matches!(
                declaration.kind(self.ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
            && declaration.name(self.ast).is_nil()
    }

    /// The caller's text of `node` when it is short enough to quote in a
    /// help: one line of at most 60 bytes (upstream's `short_source`).
    /// Its bytes and trivia are spent from the budget: a receiver many
    /// diagnostics share (a binding pattern) is read for each.
    fn short_source(&mut self, root: Node, node: Node) -> Option<String> {
        let ast = self.ast;
        let pos = usize::try_from(node.pos(ast)).ok()?;
        let end = usize::try_from(node.end(ast)).ok()?;
        self.work.spend(count(end.saturating_sub(pos)));
        let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
        let start = usize::try_from(start).ok()?;
        if end.saturating_sub(start) > 60 {
            return None;
        }
        let text = FileLike::Source(root).text(ast);
        let source = text_of(text.get(start..end)?);
        (!source.is_empty() && !source.contains(['\n', '\r'])).then_some(source)
    }

    /// The span of `node` (from its first token), or `None` when it is in
    /// no file the caller's spans name.
    fn span_of(&self, node: Node) -> Result<Option<Span>, CompilerFailure> {
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, node);
        if root.is_nil() {
            return Ok(None);
        }
        let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
        let span = self.files.span(root, start, node.end(ast))?;
        Ok((span.file != FileId::COMPILER).then_some(span))
    }
}

/// The candidates help of `names`, ranked, of which the first
/// [`CANDIDATES`] are named with the total.
fn candidates(kind: CandidateKind, items: Vec<String>, total: usize) -> Option<Help> {
    (!items.is_empty()).then_some(Help::Candidates { kind, items, total })
}

/// A name as a list or a help shows it: as written when it is an
/// identifier, else quoted as a string literal.
fn shown_name(name: &str) -> String {
    if crate::scanner_util::is_identifier_text(name, crate::prelude::LanguageVariant::STANDARD) {
        name.to_string()
    } else {
        format!("{name:?}")
    }
}

/// Whether `node` is of the kinds a name or a member is reported at.
fn is_name_like(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Identifier
            | SyntaxKind::PrivateIdentifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    )
}
