//! The detectors of the run-time causes (INT-027, D-238;
//! `submilli_tsc::causes`), held to the programs `docs/divergences.md` §7
//! records:
//!
//! - each row's programs are the scripts of `tests/causes/<row>/`, each
//!   stating JavaScript's result (node's, which a test checks), and the
//!   parity scripts the row names as programs of its cause that run as
//!   JavaScript ([`NAMED`]);
//! - the row's detector fires on every one of them, and no other detector
//!   fires on a script of `tests/causes/<row>/`, at exactly the lines its
//!   `// sites:` comment lists (the reads or values the row is about);
//! - no detector fires on a script of `tests/quiet/`, each near a cause and
//!   on the other side of one of a detector's tests (its comment says
//!   which), and each runs as node does;
//! - on a parity script that runs as JavaScript (one the ledger of
//!   upstream defects does not list), exactly the detectors of the rows
//!   that name it fire: none on the others;
//! - every script of `tests/causes/` runs otherwise through the back end
//!   at the pin, and the fuzz's verdict on it (`common::fuzz`) is its
//!   row's cause, and an unexplained cause once its row's detector is
//!   removed.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use common::back_end::stdlib;
use common::fuzz::{Verdict, observe};
use common::ledger::Ledger;
use common::node::run_under_node;
use common::on_big_stack;
use common::stated::Stated;
use submilli_tsc::causes::{self, Cause};
use submilli_tsc_contract_parity::up;

const RECORDED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/causes");
const QUIET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/quiet");
const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/lowering");

/// The parity scripts a row of §7 names as programs of its cause, which
/// run as JavaScript (or, listed in the ledger, run otherwise for an
/// upstream defect), by row.
const NAMED: &[(&str, &[&str])] = &[
    // (The reads of a `let` without an initializer are a narrowing of its
    // slot's `undefined` to TypeScript's type, which a closure called
    // before them may assign: each does, and the script runs as
    // JavaScript, INT-022.)
    (
        "narrowing-across-calls",
        &[
            "185_narrowing_across_calls.ts",
            "187_narrowing_undone_by_a_call.ts",
            "508_let_without_initializer.ts",
            // (The module-level `G`, narrowed by the stores of each
            // function that reads it and assigned by the others; no call
            // between the store and the read, so the script runs as
            // JavaScript, INT-010, INT-141.)
            "958_missing_reads_into_places_typescript_narrows.ts",
            // (Likewise `G` of `971`, `973`, `974` and `975`, narrowed by
            // the stores of each function that reads it, INT-141.)
            "971_stored_reads_reached_through_the_flow.ts",
            "973_checks_of_stored_reads_in_more_forms.ts",
            "974_stored_reads_checked_through_conditionals_and_satisfies.ts",
            "975_stored_reads_in_literals_under_a_cast_and_type_queries.ts",
            // (Likewise the module-level `G`, `O` and `L` of `996` to
            // `999`, INT-144.)
            "996_destructuring_stores_of_a_missing_read_take_undefined.ts",
            "997_stored_reads_discarded_tested_or_deleted.ts",
            "998_stored_reads_through_operands_casts_and_defaults.ts",
            "999_stored_reads_by_symbol_after_finally_and_held_chains.ts",
            // (Likewise `G`, `H` and `K` of `1000` and `1001`, INT-145.)
            "1000_stored_reads_taken_where_typescript_takes_undefined.ts",
            "1001_stored_reads_from_iterated_patterns_and_copy_cycles.ts",
        ],
    ),
    (
        "loop-incomplete-narrowing",
        &[
            "194_operands_checked_again.ts",
            "196_records_of_questions.ts",
            "197_checks_first_reached_by_a_question.ts",
            "198_one_check.ts",
            // (An evolving array's reads in loops, INT-119: each is of
            // the type the finished analysis gives, and the script runs as
            // JavaScript; and the silent `never` of an `&&`, whose operands
            // are both kept, D-665.)
            "814_evolving_arrays.ts",
            "819_and_of_a_silent_never.ts",
        ],
    ),
    // (The narrowing script of INT-023 holds strings and arrays at an
    // interface, and no value it tests the truth of is a falsy primitive:
    // it runs as JavaScript.)
    (
        "object-type-truthiness",
        &[
            "191_falsy_primitive_at_an_object_type.ts",
            "546_narrowing_to_interfaces.ts",
        ],
    ),
    // (The writes through `!` of INT-023, and the optional chains of
    // fields of INT-062 (a chain's test narrows its path), read a path
    // after a call of `check`, which writes nothing the path holds: they
    // run as JavaScript.)
    // (So does INT-075's narrowed `this` writes script: `o.z`, narrowed to
    // `number` by its write, is read after a call that writes it through
    // `this`, another `number`: it runs as JavaScript.)
    (
        "path-narrowing-across-calls",
        &[
            "547_non_null_write_targets.ts",
            "554_optional_chain_fields.ts",
            "741_narrowed_this_writes.ts",
            "786_narrowed_this_delete_prototype_members.ts",
        ],
    ),
    // (INT-119's `never` values: a `number[]` viewed as `never[]`, whose
    // reads each operator and template takes as JavaScript does, D-665;
    // INT-091's variadic tuple held as `unknown[]` and only read.)
    (
        "array-invariance",
        &[
            "121_generic_operators.ts",
            "817_never_values.ts",
            "861_variadic_tuple_values.ts",
        ],
    ),
    // (A `never` path or element of the false branch, the left operand of
    // an `||` that keeps both operands, D-665: they run as JavaScript.)
    (
        "coalesce-condition-narrowing",
        &[
            "820_else_branch_of_a_coalescing_condition_on_a_path.ts",
            "821_else_branch_of_a_coalescing_condition_on_an_element.ts",
        ],
    ),
    // (Each assertion of these tells the truth: they run as JavaScript.)
    (
        "assertion-predicates",
        &["357_assertion_signatures.ts", "358_assertion_that_fails.ts"],
    ),
    // (Its guards `defined` and `isPoint` are not the tests TypeScript
    // infers from their bodies; each tells the truth for the values the
    // script passes: it runs as JavaScript.)
    // (So is `isI` of the two scripts of a brand's method (INT-042), the
    // only way the subset makes a branded value without `as`; it runs as
    // JavaScript, its `TypeError`.)
    // (So is `isOptional` of the `delete` script (INT-035), which tells
    // the truth for the parsed value it is given; and the guards of `this`
    // of the predicates script, `yes` and `no`, which TypeScript infers
    // from no body, and those of the narrowed callables script, which test
    // only that a value is a function, which each argument is, and whose
    // `tag` no read reads (INT-054); and `isBranded` of the loops' views
    // script, the only way the subset makes a branded string without
    // `as`, which tells the truth for the string it is given (INT-022);
    // and `isSized` of the narrowing script of INT-023, which tells the
    // truth for each value it is given; and the class's method `isBig` of
    // INT-024's defaults script, whose false branch no read of the script
    // narrows; and the class's method `isNamed` of INT-067's narrowed
    // `this` script, a `this is Named` guard whose body tests the member's
    // name, which tells the truth for each instance it is given; and
    // `isGreeter` of INT-065's narrowed `this` scripts, which tells the
    // truth (`this instanceof D`) in the one and returns true for every
    // instance in the other, whose call of the member the instance lacks
    // throws JavaScript's `TypeError`, and whose false branch no read of
    // either narrows; and INT-075's (D-499): `isGreeter` of the generic and
    // own-property script (`"greet" in this`, which tells the truth), `isZ`
    // of the writes script and `isGreeter` of the throwing script, which
    // return true for every instance (a member of `undefined` in the one;
    // the call JavaScript's `TypeError` in the other), and the guards of
    // the more-forms script (`isZ`, `isN`, true for every instance, of
    // members of `undefined`; `isG`, `"greet" in this`), whose false
    // branches no read narrows; and INT-084's (D-502): `isG` of the union
    // members script, true for every instance, whose member of `undefined`
    // its `?.` reads, and whose false branch no read narrows; and INT-123's
    // `isR` and `isE` of the built-in classes' narrowed `this` script
    // (`!(x instanceof C)`, which tells the truth for each instance it is
    // given), whose false branches no read narrows.)
    (
        "guard-false-branch",
        &[
            "356_type_guards.ts",
            "371_call_of_a_brands_method.ts",
            "372_call_of_a_brands_method_in_a_union.ts",
            "389_delete_optional_property.ts",
            "501_predicates_of_this.ts",
            "503_narrowed_callables_of_the_global_scope.ts",
            "510_for_of_views.ts",
            "546_narrowing_to_interfaces.ts",
            "581_class_defaults_guards_and_handlers.ts",
            "617_class_narrowed_this_forms.ts",
            "642_narrowed_this_members.ts",
            "644_narrowed_this_throws.ts",
            "740_narrowed_this_generic_and_own.ts",
            "741_narrowed_this_writes.ts",
            "744_narrowed_this_own_call_throws.ts",
            "745_narrowed_this_more_forms.ts",
            "747_union_member_property_calls.ts",
            "763_narrowed_this_delete.ts",
            "765_narrowed_this_literal_keys.ts",
            "786_narrowed_this_delete_prototype_members.ts",
            "787_this_narrowed_to_parts_patterns.ts",
            "803_unreached_this_forms_left.ts",
            "882_this_and_keyed_writes_of_built_in_classes.ts",
            "980_generic_function_types_by_source_names.ts",
        ],
    ),
    // (Its read after `delete o["a"]` is converted by `String(…)`, which
    // reads the value: it runs as JavaScript.)
    (
        "delete-element-narrowing",
        &["391_delete_by_a_key_keeps_a_narrowing.ts"],
    ),
    // (Its `bounded<A extends unknown[]>(a: A)` flattens a receiver of a
    // type parameter's type, which a caller may give elements that hold
    // arrays at no array type; the script gives it `number[][]`: it runs
    // as JavaScript.)
    ("flat-static-type", &["355_array_flat.ts"]),
    // (Their `a && b` of a type parameter's value that `typeof` narrowed
    // to `boolean`, `number`, leaves `T & false`'s and `T & number`'s
    // falsy values out of its type (the pin types it `string`, `boolean`);
    // each converts it with `String(…)`, which reads the value: they run
    // as JavaScript since the back end's fix at `fe70ef28`, SUB-2363.
    // INT-140's script of each check and place: `if (M && M > 0)` of a
    // chain `M` of a `number`, whose `NaN` the pin's falsy part leaves
    // out, in a test, where only its truth is read: it runs as
    // JavaScript.)
    (
        "and-falsy-operand",
        &[
            "289_and_of_a_narrowed_type_parameter.ts",
            "299_and_of_a_number_narrowed_type_parameter.ts",
            "967_a_chain_on_a_read_that_may_find_no_value_at_each_check_and_place.ts",
            // (`G && G > 0` in a test of `973`, whose `&&` the test reads
            // for its truth alone, INT-141.)
            "973_checks_of_stored_reads_in_more_forms.ts",
            // (`G && h` of `998`, a `number` on the left whose `NaN` the
            // pin's falsy part leaves out, of values that are no `NaN`:
            // it runs as JavaScript, INT-144.)
            "998_stored_reads_through_operands_casts_and_defaults.ts",
        ],
    ),
];

fn name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string()
}

fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    paths
}

/// Each script of `tests/causes/`, with the cause its directory names.
fn recorded() -> Vec<(Cause, PathBuf)> {
    let mut rows: Vec<PathBuf> = std::fs::read_dir(RECORDED)
        .expect("the recorded programs")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.is_dir())
        .collect();
    rows.sort();
    rows.into_iter()
        .flat_map(|dir| {
            let row = name_of(&dir);
            let cause = Cause::of_row(&row)
                .unwrap_or_else(|| panic!("tests/causes/{row} names no cause of §7"));
            scripts_in(&dir).into_iter().map(move |path| (cause, path))
        })
        .collect()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The causes the detectors find in each of `sources`, on a big stack.
fn detected(sources: Vec<String>) -> Vec<BTreeSet<Cause>> {
    sites(sources)
        .into_iter()
        .map(|found| found.into_iter().map(|(cause, _)| cause).collect())
        .collect()
}

/// The causes the detectors find in each of `sources`, each with the line
/// (from 1) its site starts at, on a big stack.
fn sites(sources: Vec<String>) -> Vec<BTreeSet<(Cause, usize)>> {
    on_big_stack(move || {
        let stdlib = stdlib();
        let declarations: Vec<&up::PackageDeclaration> = stdlib.iter().collect();
        let request = up::script_request(&declarations);
        sources
            .iter()
            .map(|source| {
                let found = causes::detect(source, &request).expect("the detectors");
                assert!(
                    !found.type_errors,
                    "a recorded program type checks: {}",
                    source.chars().take(300).collect::<String>()
                );
                found
                    .detections
                    .iter()
                    .map(|detection| {
                        let start = usize::try_from(detection.span.start).expect("an offset");
                        let line = source
                            .get(..start)
                            .map_or(0, |before| before.lines().count());
                        (detection.cause, line.max(1))
                    })
                    .collect()
            })
            .collect()
    })
}

#[test]
fn every_cause_has_recorded_programs() {
    let recorded = recorded();
    for cause in Cause::ALL {
        assert!(
            recorded.iter().any(|(of, _)| *of == cause),
            "tests/causes/{} has no program",
            cause.row()
        );
    }
    for (row, _) in NAMED {
        assert!(Cause::of_row(row).is_some(), "{row} names no cause");
    }
}

/// The lines a recorded program's `// sites:` comment lists.
fn stated_sites(source: &str) -> BTreeSet<usize> {
    source
        .lines()
        .take_while(|line| line.starts_with("//"))
        .find_map(|line| line.strip_prefix("// sites:"))
        .map(|lines| {
            lines
                .split(',')
                .map(|line| line.trim().parse().expect("a line number"))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn each_detector_fires_on_every_program_its_row_records_and_on_no_other_cause() {
    let recorded = recorded();
    let sources: Vec<String> = recorded.iter().map(|(_, path)| read(path)).collect();
    let mut failures = Vec::new();
    for (((cause, path), source), found) in
        recorded.iter().zip(&sources).zip(sites(sources.clone()))
    {
        let causes: BTreeSet<Cause> = found.iter().map(|(cause, _)| *cause).collect();
        let lines: BTreeSet<usize> = found.iter().map(|(_, line)| *line).collect();
        if causes != BTreeSet::from([*cause]) || lines != stated_sites(source) {
            failures.push(format!(
                "{}: {found:?}, its sites {:?}",
                path.display(),
                stated_sites(source)
            ));
        }
    }
    let named: Vec<(Cause, PathBuf)> = NAMED
        .iter()
        .flat_map(|(row, scripts)| {
            let cause = Cause::of_row(row).expect("a cause");
            scripts
                .iter()
                .map(move |script| (cause, Path::new(SCRIPTS).join(script)))
        })
        .collect();
    let sources = named.iter().map(|(_, path)| read(path)).collect();
    for ((cause, path), found) in named.iter().zip(detected(sources)) {
        if !found.contains(cause) {
            failures.push(format!(
                "{}: {found:?}, not {}",
                path.display(),
                cause.row()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn no_detector_fires_on_a_parity_script_that_runs_as_javascript_but_its_rows() {
    let ledger = Ledger::read();
    let paths: Vec<PathBuf> = scripts_in(Path::new(SCRIPTS))
        .into_iter()
        .filter(|path| {
            let name = name_of(path);
            !ledger.tests().any(|test| test == name)
        })
        .collect();
    assert!(paths.len() > 150, "the parity scripts");
    let sources = paths.iter().map(|path| read(path)).collect();
    let mut failures = Vec::new();
    for (path, found) in paths.iter().zip(detected(sources)) {
        let name = name_of(path);
        let named: BTreeSet<Cause> = NAMED
            .iter()
            .filter(|(_, scripts)| scripts.contains(&name.as_str()))
            .filter_map(|(row, _)| Cause::of_row(row))
            .collect();
        if found != named {
            failures.push(format!("{name}: {found:?}, its rows name {named:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn an_assertion_of_a_package_is_its_declarations_and_one_of_the_script_a_cause() {
    // `assertion-predicates`: the row's rule would hold a script's
    // assertion to its signature; one a package declares is the
    // declaration's, as every declared type is, and no site.
    const CHECKS: &str = "@acme/checks";
    let mut package = up::PackageDeclaration::with_package(CHECKS);
    package.values.insert(
        "must".to_string(),
        up::ValueSymbol {
            name: "must".to_string(),
            mangled_name: up::mangle::package_symbol(CHECKS, "must"),
            declaration_span: up::Span::at(up::FileId(0)),
            kind: up::ValueKind::Function {
                overloads: Vec::new(),
                generics: up::GenericParameters::default(),
                params: vec![up::Param::new("x", up::Type::Unknown)],
                ret: up::Type::Void,
                type_predicate: Some(up::TypePredicate {
                    parameter_index: 0,
                    asserted_type: up::Type::String,
                    kind: up::PredicateKind::Asserts,
                    subject: submilli_front_end::PredicateSubject::Parameter,
                }),
                doc: None,
            },
        },
    );
    let found = on_big_stack(move || {
        let stdlib = stdlib();
        let declarations: Vec<&up::PackageDeclaration> = stdlib.iter().collect();
        let request = up::ScriptRequest {
            dependencies: &[&package],
            ..up::script_request(&declarations)
        };
        [
            "import { must } from \"@acme/checks\";\nfunction f(x: unknown): number {\n  must(x);\n  return x.length;\n}\nfunction main(): number {\n  return 0;\n}\n",
            "function must(x: unknown): asserts x is string {}\nfunction f(x: unknown): number {\n  must(x);\n  return x.length;\n}\nfunction main(): number {\n  return 0;\n}\n",
        ]
        .map(|source| {
            let found = causes::detect(source, &request).expect("the detectors");
            assert!(!found.type_errors, "{source}");
            found
                .detections
                .iter()
                .map(|detection| detection.cause)
                .collect::<Vec<_>>()
        })
    });
    assert_eq!(found, [vec![], vec![Cause::AssertionPredicates]]);
}

#[test]
fn a_written_guard_is_a_site_unless_it_is_the_test_of_its_body() {
    // `guard-false-branch`: a function of the script whose guard is not
    // the predicate TypeScript infers from its body, at the predicate it
    // writes; `assertion-predicates`: one whose signature is an
    // assertion. A signature with no body is no site (its value is a
    // function that is one, or is not the script's).
    let lines: &[(&str, Option<Cause>)] = &[
        // The test of its body.
        (
            "function exact(x: string | number): x is string { return typeof x === \"string\"; }",
            None,
        ),
        // False for some strings.
        (
            "function partial(x: string | number): x is string { return typeof x === \"string\" && x.length < 3; }",
            Some(Cause::GuardFalseBranch),
        ),
        // The test of another parameter.
        (
            "function other(a: unknown, b: unknown): b is string { return typeof a === \"string\"; }",
            Some(Cause::GuardFalseBranch),
        ),
        // A wider type than its test.
        (
            "function wide(x: string | number | boolean): x is string | number { return typeof x === \"string\"; }",
            Some(Cause::GuardFalseBranch),
        ),
        // No test (true for a number: row `user-predicates` too).
        (
            "function lying(x: string | number): x is string { return true; }",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const arrow = (x: string | number): x is string => typeof x === \"string\" && x.length < 3;",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const expression = function (x: string | number): x is string { return typeof x === \"string\" && x.length < 3; };",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const exactArrow = (x: unknown): x is number => typeof x === \"number\";",
            None,
        ),
        (
            "const o = { m(x: string | number): x is string { return typeof x === \"string\" && x.length < 3; } };",
            Some(Cause::GuardFalseBranch),
        ),
        // Inferred by TypeScript: the test itself, and one that calls a
        // written guard (found by that guard, line 2).
        (
            "const inferred = (x: string | number) => typeof x === \"string\";",
            None,
        ),
        ("const wrapper = (x: string | number) => partial(x);", None),
        // Two returns: TypeScript infers no predicate from such a body.
        (
            "function two(x: string | number): x is string { if (typeof x === \"string\") { return true; } return false; }",
            Some(Cause::GuardFalseBranch),
        ),
        // Signatures with no body.
        (
            "interface I { g(x: unknown): x is string; a(x: unknown): asserts x is string }",
            None,
        ),
        ("type F = (x: unknown) => x is string;", None),
        // Assertions, which TypeScript holds to nothing.
        (
            "function asserted(x: unknown): asserts x is string { if (typeof x !== \"string\") { throw new Error(\"no\"); } }",
            Some(Cause::AssertionPredicates),
        ),
        (
            "const truthy = (x: unknown): asserts x => {};",
            Some(Cause::AssertionPredicates),
        ),
        // Predicates of `this` (the lowering writes such a function with
        // none, D-357): an assertion, and a guard, which TypeScript infers
        // from no body.
        (
            "function assertsThis(this: unknown, x: number): asserts this is string {}",
            Some(Cause::AssertionPredicates),
        ),
        (
            "function guardsThis(this: unknown, x: number): this is string { return true; }",
            Some(Cause::GuardFalseBranch),
        ),
        ("function main(): number { return 0; }", None),
    ];
    let source = lines
        .iter()
        .map(|(line, _)| *line)
        .collect::<Vec<_>>()
        .join("\n");
    let expected: BTreeSet<(Cause, usize)> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, (_, cause))| cause.map(|cause| (cause, index + 1)))
        .collect();
    assert_eq!(sites(vec![source]), [expected]);
}

#[test]
fn a_guard_taken_at_a_guard_of_another_type_is_a_site() {
    // `guard-false-branch`: TypeScript takes a guard of a narrower type
    // at a function type whose guard asserts a wider one, and a call
    // through that type takes the wider type out where the guard
    // returned false. The site is the expression so taken: a name or a
    // function, at a declared type, a member (an optional one too), a
    // parameter, an assignment, an array's element and a `return`.
    let lines: &[(&str, Option<Cause>)] = &[
        (
            "function exact(x: string | number): x is string { return typeof x === \"string\"; }",
            None,
        ),
        (
            "function narrow(x: string | number): x is \"a\" { return x === \"a\"; }",
            None,
        ),
        (
            "interface Wide { isStr(x: string | number): x is string }",
            None,
        ),
        (
            "interface Opt { isStr?: (x: string | number) => x is string }",
            None,
        ),
        (
            "function takes(g: (x: string | number) => x is string): number { return g(1) ? 1 : 0; }",
            None,
        ),
        (
            "function gives(): (x: string | number) => x is string { return narrow; }",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const held: (x: string | number) => x is string = narrow;",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const heldArrow: (x: string | number) => x is string = (x: string | number) => x === \"a\";",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const member: Wide = { isStr: (x: string | number) => x === \"a\" };",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const optional: Opt = { isStr: narrow };",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const passed = takes(narrow);",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "let later: (x: string | number) => x is string = exact;",
            None,
        ),
        ("later = narrow;", Some(Cause::GuardFalseBranch)),
        (
            "const list: ((x: string | number) => x is string)[] = [exact, narrow];",
            Some(Cause::GuardFalseBranch),
        ),
        // A guard of the same type, a function type of no guard, a
        // method that takes the guard's own type (`filter`), a call.
        (
            "const same: (x: string | number) => x is string = exact;",
            None,
        ),
        ("const sameMember: Wide = { isStr: exact };", None),
        (
            "const plain: (x: string | number) => boolean = narrow;",
            None,
        ),
        (
            "const filtered = [1, \"a\"].filter(narrow).length + [1, \"a\"].filter(exact).length;",
            None,
        ),
        ("const called = narrow(1) || exact(1);", None),
        // The same type written twice (two types of one form).
        (
            "const shaped = (x: unknown): x is { a: number } => typeof x === \"object\" && x !== null && \"a\" in x && typeof x.a === \"number\";",
            Some(Cause::GuardFalseBranch),
        ),
        (
            "const heldShaped: (x: unknown) => x is { a: number } = shaped;",
            None,
        ),
        // An assertion of a narrower type taken at one of a wider: what
        // it asserts holds (the function is `assertion-predicates`').
        (
            "function assertA(x: string | number): asserts x is \"a\" { if (x !== \"a\") { throw new Error(\"no\"); } }",
            Some(Cause::AssertionPredicates),
        ),
        (
            "const heldAssertion: (x: string | number) => asserts x is string = assertA;",
            None,
        ),
        ("function main(): number { return 0; }", None),
    ];
    let source = lines
        .iter()
        .map(|(line, _)| *line)
        .collect::<Vec<_>>()
        .join("\n");
    let expected: BTreeSet<(Cause, usize)> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, (_, cause))| cause.map(|cause| (cause, index + 1)))
        .collect();
    assert_eq!(sites(vec![source]), [expected]);
}

#[test]
fn a_flat_whose_type_may_differ_from_its_run_by_the_depth_is_a_site() {
    // `flat-static-type`, by the depth: its type argument holds the literal `-1`
    // (the literal, a `const` of it, a union with it; the callee through
    // `!` and parentheses too), is a type parameter a caller may give
    // `-1`, or is not sure to be `1`'s where the call may run with no
    // depth (none passed, a spread, a depth that may be `undefined`).
    // No site for another depth, for a depth of type `number`, for a
    // type parameter whose bound holds no `-1`, for a method `flat` the
    // script declares, or for another callee of the global scope.
    let lines: &[(&str, bool)] = &[
        ("const xs: number[][] = [[1, 2], [3]];", false),
        ("const a = xs.flat(-1);", true),
        ("const minus = -1;", false),
        ("const b = xs.flat(minus);", true),
        (
            "function f(d: -1 | 1): number { return xs.flat(d).length; }",
            true,
        ),
        ("const c = xs.flat!(-1);", true),
        ("const e = (xs.flat)(-1);", true),
        ("const g = xs.flat();", false),
        ("const h = xs.flat(0);", false),
        ("const i = xs.flat(1);", false),
        ("let n = -1;", false),
        ("const j = xs.flat(n);", false),
        ("interface Own { flat(depth: -1): number }", false),
        ("const own: Own = { flat: (depth: -1) => 5 };", false),
        ("const k = own.flat(-1);", false),
        ("const flatten = (depth: -1): number => depth;", false),
        ("const l = flatten(-1);", false),
        // Another method and a function of the global scope given `-1`.
        ("const m = xs.at(-1);", false),
        ("const s = String(-1);", false),
        // A type parameter's depth: one a caller may give `-1` (a bound
        // of `number`, a bound with `-1`), one no caller can.
        (
            "function generic<D extends number>(d: D): number { return xs.flat(d).length; }",
            true,
        ),
        (
            "function bounded<D extends -1 | 1>(d: D): number { return xs.flat(d).length; }",
            true,
        ),
        (
            "function safe<D extends 0 | 1>(d: D): number { return xs.flat(d).length; }",
            false,
        ),
        // A written depth's type with no depth passed: flattened once.
        ("const w0 = xs.flat<number[][], 0>();", true),
        ("const w1 = xs.flat<number[][], 1>();", false),
        ("const w2 = xs.flat<number[][], 2>();", true),
        ("const wm = xs.flat<number[][], -1>();", true),
        ("const wn = xs.flat<number[][], number>();", false),
        ("const wu = xs.flat<number[][], 0 | 1>();", false),
        ("const wp = xs.flat<number[][], 0>(0);", false),
        // A type parameter's depth with none passed: any type of its
        // bound is the caller's to give, so only a bound of `1` is sure.
        (
            "function once<D extends 0 | 1>(): number { return xs.flat<number[][], D>().length; }",
            true,
        ),
        (
            "function only<D extends 1>(): number { return xs.flat<number[][], D>().length; }",
            false,
        ),
        // A depth that may be `undefined` runs as none passed.
        (
            "function pick(n: number): 0 | undefined { return n > 0 ? 0 : undefined; }",
            false,
        ),
        ("const u0 = xs.flat(pick(0));", true),
        (
            "function pick1(n: number): 1 | undefined { return n > 0 ? 1 : undefined; }",
            false,
        ),
        ("const u1 = xs.flat(pick1(0));", false),
        ("const u2 = xs.flat<number[][], 0>(undefined);", true),
        // A spread may give no depth.
        ("const none: [] = [];", false),
        ("const s0 = xs.flat<number[][], 0>(...none);", true),
        ("const one: [1] = [1];", false),
        ("const s1 = xs.flat(...one);", false),
        // A literal depth that is no integer of the table's (JavaScript
        // truncates it), and a branded `-1`.
        ("const fr = xs.flat(0.5);", true),
        ("const hi = xs.flat(21);", true),
        ("const lo = xs.flat(-2);", true),
        ("const top = xs.flat(20);", false),
        ("type Minus = -1 & { brand?: true };", false),
        (
            "function branded(d: Minus): number { return xs.flat(d).length; }",
            true,
        ),
        ("type One = 1 & { brand?: true };", false),
        (
            "function brandedOne(d: One | undefined): number { return xs.flat(d).length; }",
            false,
        ),
        (
            "function fraction<D extends 0 | 0.5>(d: D): number { return xs.flat(d).length; }",
            true,
        ),
        // (A depth of `any`, a type that is no number's, is row `any-ban`'s
        // error, STC0065: no program that type checks.)
        // A method `flat` of the script with a depth's type parameter.
        (
            "interface Own2 { flat<A, D extends number>(depth?: D): number }",
            false,
        ),
        (
            "const own2: Own2 = { flat: <A, D extends number>(depth?: D): number => 1 };",
            false,
        ),
        ("const z = own2.flat<number[], -1>(-1);", false),
        ("function main(): number { return 0; }", false),
    ];
    let source = lines
        .iter()
        .map(|(line, _)| *line)
        .collect::<Vec<_>>()
        .join("\n");
    let expected: BTreeSet<(Cause, usize)> = lines
        .iter()
        .enumerate()
        .filter(|(_, (_, site))| *site)
        .map(|(index, _)| (Cause::FlatStaticType, index + 1))
        .collect();
    assert_eq!(sites(vec![source]), [expected]);
}

/// The sites the detectors find in `source` checked with `package`
/// beside the runtime's declarations, each with its text; a program with
/// errors is looked at too.
fn sites_with(
    source: &'static str,
    package: Option<up::PackageDeclaration>,
) -> Vec<(Cause, &'static str)> {
    on_big_stack(move || {
        let stdlib = stdlib();
        let declarations: Vec<&up::PackageDeclaration> = stdlib.iter().collect();
        let dependencies: Vec<&up::PackageDeclaration> = package.iter().collect();
        let request = up::ScriptRequest {
            dependencies: &dependencies,
            ..up::script_request(&declarations)
        };
        let found = causes::detect(source, &request).expect("the detectors");
        found
            .detections
            .iter()
            .map(|detection| {
                let (start, end) = (
                    usize::try_from(detection.span.start).expect("an offset"),
                    usize::try_from(detection.span.end).expect("an offset"),
                );
                (detection.cause, &source[start..end])
            })
            .collect()
    })
}

#[test]
fn a_flat_whose_type_may_differ_from_its_run_by_an_element_is_a_site() {
    // `flat-static-type`, by the array: an element the run may flatten
    // whose type is no array type and that an array or a tuple may be a
    // value of (no required member but an array's own, `length` and
    // indexes among them), or a type parameter's, or a receiver the
    // detector does not read (a type parameter's, an interface over an
    // array). No site for elements that are arrays, primitives,
    // `unknown`, objects with a required member no array has, or that
    // the depth does not reach.
    let lines: &[(&str, bool)] = &[
        ("interface HasLength { length: number }", false),
        ("interface Point { x: number }", false),
        (
            "interface Tagged extends Array<number> { tag?: string }",
            false,
        ),
        ("const sized: HasLength[] = [[1, 2], [3]];", false),
        ("const a = sized.flat();", true),
        ("const b = sized.flat(0);", false),
        ("const objects: object[] = [[1]];", false),
        ("const c = objects.flat();", true),
        ("const either: (number | HasLength)[] = [1, [2]];", false),
        ("const d = either.flat();", true),
        ("const nested: HasLength[][] = [[[1]]];", false),
        ("const e = nested.flat();", false),
        ("const f = nested.flat(2);", true),
        ("const g = nested.flat(Number(\"2\"));", true),
        ("const tuple: [number, HasLength] = [1, [2]];", false),
        ("const h = tuple.flat();", true),
        (
            "function generic<T>(ts: T[]): number { return ts.flat().length; }",
            true,
        ),
        (
            "function inner<T>(ts: T[][]): number { return ts.flat().length; }",
            false,
        ),
        (
            "function receiver<A extends unknown[]>(a: A): number { return a.flat().length; }",
            true,
        ),
        (
            "function over(t: Tagged): number { return t.flat().length; }",
            true,
        ),
        // Object types a tuple is a value of, and one of optional
        // members only.
        ("interface Pair { length: 2 }", false),
        ("const duo: [number, number] = [1, 2];", false),
        ("const pairs: Pair[] = [duo];", false),
        ("const q = pairs.flat();", true),
        ("interface First { 0: number }", false),
        ("const firsts: First[] = [[1, 2]];", false),
        ("const r = firsts.flat();", true),
        ("interface Loose { a?: number }", false),
        ("const looses: Loose[] = [{}];", false),
        ("const s = looses.flat();", true),
        (
            "interface Mapped { map: number; length: number; 0: number }",
            false,
        ),
        (
            "function mapped(ms: Mapped[]): number { return ms.flat().length; }",
            true,
        ),
        // An object with a required member no array has, beside others.
        (
            "interface Named { name: string; length: number; a?: number }",
            false,
        ),
        (
            "const named: Named[] = [{ name: \"n\", length: 1 }];",
            false,
        ),
        ("const t = named.flat();", false),
        ("const bytes: Uint8Array[] = [new Uint8Array(2)];", false),
        ("const u = bytes.flat();", false),
        // (A member of an empty name is no index.)
        ("interface Blank { \"\": number }", false),
        ("const blanks: Blank[] = [{ \"\": 1 }];", false),
        ("const v = blanks.flat();", false),
        // Elements the type and the run agree on.
        ("const numbers: number[][] = [[1], [2]];", false),
        ("const i = numbers.flat();", false),
        ("const mixed: (number | number[])[] = [1, [2]];", false),
        ("const j = mixed.flat();", false),
        ("const points: Point[][] = [[{ x: 1 }]];", false),
        ("const k = points.flat(2);", false),
        ("const unknowns: unknown[] = [[1]];", false),
        ("const l = unknowns.flat();", false),
        (
            "const fixed: readonly [number[], string[]] = [[1], [\"a\"]];",
            false,
        ),
        ("const m = fixed.flat();", false),
        ("const texts: string[] = [\"ab\"];", false),
        ("const n = texts.flat(Number(\"3\"));", false),
        // An array's type argument written as a union of array types.
        (
            "const o = numbers.flat<number[][] | string[][], 1>();",
            false,
        ),
        (
            "const p = numbers.flat<number[][] | HasLength[], 1>();",
            true,
        ),
        ("function main(): number { return 0; }", false),
    ];
    let source = lines
        .iter()
        .map(|(line, _)| *line)
        .collect::<Vec<_>>()
        .join("\n");
    let expected: BTreeSet<(Cause, usize)> = lines
        .iter()
        .enumerate()
        .filter(|(_, (_, site))| *site)
        .map(|(index, _)| (Cause::FlatStaticType, index + 1))
        .collect();
    assert_eq!(sites(vec![source]), [expected]);
}

#[test]
fn another_callee_of_the_global_scope_with_a_second_type_argument_is_no_flat() {
    // `flat-static-type` reads the type arguments of a method named
    // `flat`: a caller's function and its interface's method of two type
    // parameters, given `-1` for the second, are no site.
    const KIT: &str = "@acme/kit";
    let two = || up::GenericParameters::unconstrained(vec!["T".to_string(), "U".to_string()]);
    let params = || {
        vec![
            up::Param::new("a", up::Type::TypeVar("T".to_string())),
            up::Param::new("b", up::Type::TypeVar("U".to_string())),
        ]
    };
    let mut package = up::PackageDeclaration::with_package(KIT);
    package.values.insert(
        "second".to_string(),
        up::ValueSymbol {
            name: "second".to_string(),
            mangled_name: up::mangle::package_symbol(KIT, "second"),
            declaration_span: up::Span::at(up::FileId(0)),
            kind: up::ValueKind::Function {
                overloads: Vec::new(),
                generics: two(),
                params: params(),
                ret: up::Type::Number,
                type_predicate: None,
                doc: None,
            },
        },
    );
    let tool = up::Type::InterfaceRef {
        mangled: up::mangle::package_symbol(KIT, "Tool"),
        package: up::Package(KIT.to_string()),
        name: "Tool".to_string(),
        args: Vec::new(),
    };
    package.values.insert(
        "tool".to_string(),
        up::ValueSymbol {
            name: "tool".to_string(),
            mangled_name: up::mangle::package_symbol(KIT, "tool"),
            declaration_span: up::Span::at(up::FileId(0)),
            kind: up::ValueKind::Const {
                ty: tool,
                doc: None,
            },
        },
    );
    package.types.insert(
        "Tool".to_string(),
        up::TypeSymbol {
            name: "Tool".to_string(),
            mangled_name: up::mangle::package_symbol(KIT, "Tool"),
            declaration_span: up::Span::at(up::FileId(0)),
            kind: up::TypeKind::Interface {
                call: None,
                construct: None,
                extends: Vec::new(),
                more_indexes: Vec::new(),
                generics: up::GenericParameters::default(),
                methods: [(
                    "pair".to_string(),
                    up::MethodSig {
                        abstract_member: false,
                        private_name: false,
                        overloads: Vec::new(),
                        optional: false,
                        generics: two(),
                        params: params(),
                        ret: up::Type::Number,
                        predicate: None,
                        doc: None,
                    },
                )]
                .into_iter()
                .collect(),
                properties: std::collections::BTreeMap::new(),
                index: None,
                dispatch: up::Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        },
    );
    let source = "import { second, tool } from \"@acme/kit\";\nconst a = second<number, -1>(1, -1);\nconst b = tool.pair<number, -1>(1, -1);\nconst c = second<number, 0>(1, 0);\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(sites_with(source, Some(package)), []);
}

#[test]
fn a_guards_overload_signature_is_no_site() {
    // (Overloads are an error in a script, row `overloads`; the
    // detectors look at such a program too.) The implementation is the
    // function: the test of its body here.
    let source = "function over(x: string): x is string;\nfunction over(x: unknown): x is string {\n  return typeof x === \"string\";\n}\nfunction main(): number {\n  return over(\"a\") ? 1 : 0;\n}\n";
    assert_eq!(sites_with(source, None), []);
}

#[test]
fn a_function_of_the_script_held_at_a_packages_predicate_is_a_site() {
    // A caller's interface declares a guard and an assertion, and the
    // script supplies the functions: the calls resolve to the package's
    // signatures, and the functions that write the predicates are the
    // script's (node: `short:ab,5,long1` and `none1`; the back end: `cast
    // failure`, each; review round 2).
    const CHECKS: &str = "@acme/checks";
    let method = |ret: up::Type, asserted_type: up::Type, kind: up::PredicateKind| up::MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: up::GenericParameters::default(),
        params: vec![up::Param::new(
            "x",
            up::Type::union(vec![up::Type::String, up::Type::Number]),
        )],
        ret,
        predicate: Some(up::TypePredicate {
            parameter_index: 0,
            asserted_type,
            kind,
            subject: submilli_front_end::PredicateSubject::Parameter,
        }),
        doc: None,
    };
    let mut package = up::PackageDeclaration::with_package(CHECKS);
    package.types.insert(
        "Checks".to_string(),
        up::TypeSymbol {
            name: "Checks".to_string(),
            mangled_name: up::mangle::package_symbol(CHECKS, "Checks"),
            declaration_span: up::Span::at(up::FileId(0)),
            kind: up::TypeKind::Interface {
                call: None,
                construct: None,
                extends: Vec::new(),
                more_indexes: Vec::new(),
                generics: up::GenericParameters::default(),
                methods: [
                    (
                        "isShort".to_string(),
                        method(
                            up::Type::Boolean,
                            up::Type::String,
                            up::PredicateKind::Guard,
                        ),
                    ),
                    (
                        "must".to_string(),
                        method(up::Type::Void, up::Type::Number, up::PredicateKind::Asserts),
                    ),
                ]
                .into_iter()
                .collect(),
                properties: std::collections::BTreeMap::new(),
                index: None,
                dispatch: up::Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        },
    );
    let source = "import type { Checks } from \"@acme/checks\";\nfunction describe(c: Checks, v: string | number): string {\n  if (c.isShort(v)) {\n    return \"short:\" + v;\n  }\n  c.must(v);\n  return String(v + 1);\n}\nfunction main(): string {\n  const c: Checks = {\n    isShort: (x: string | number): x is string => typeof x === \"string\" && x.length < 3,\n    must: (x: string | number): asserts x is number => {},\n  };\n  return describe(c, \"ab\") + \",\" + describe(c, 4);\n}\n";
    assert_eq!(
        sites_with(source, Some(package)),
        [
            (Cause::GuardFalseBranch, "x is string"),
            (Cause::AssertionPredicates, "asserts x is number"),
        ]
    );
}

#[test]
fn no_detector_fires_on_a_quiet_program_and_each_runs_as_node_does() {
    let paths = scripts_in(Path::new(QUIET));
    assert!(paths.len() >= 11, "the quiet programs");
    let sources: Vec<String> = paths.iter().map(|path| read(path)).collect();
    let observed = observe(&sources, "causes-quiet");
    let mut failures = Vec::new();
    for ((path, found), observation) in paths.iter().zip(detected(sources.clone())).zip(&observed) {
        let verdict = observation.verdict(&[]);
        if !found.is_empty() || verdict != (Verdict::Same { reached: false }) {
            failures.push(format!("{}: {found:?}, {verdict:?}", path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_recorded_program_states_what_node_gives() {
    let recorded = recorded();
    let sources: Vec<String> = recorded.iter().map(|(_, path)| read(path)).collect();
    let runs = run_under_node(&sources, "causes-node");
    let mut failures = Vec::new();
    for (((_, path), source), run) in recorded.iter().zip(&sources).zip(runs) {
        assert_eq!(run.unloaded, None, "node strips {}", path.display());
        let stated = Stated::of(source);
        assert!(stated.is_complete(), "{} states its run", path.display());
        let agrees = match (&run.outcome, &stated.result, &stated.throws) {
            (Ok(value), Some(result), None) => value == result,
            (Err(failure), None, Some(text)) => failure.contains(text.as_str()),
            _ => false,
        };
        if !agrees || run.console != stated.console {
            failures.push(format!("{}: node gives {run:?}", path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn removing_a_detector_makes_the_fuzz_report_its_rows_programs() {
    let recorded = recorded();
    let sources: Vec<String> = recorded.iter().map(|(_, path)| read(path)).collect();
    let observed = observe(&sources, "causes-fuzz");
    let mut failures = Vec::new();
    for ((cause, path), observation) in recorded.iter().zip(&observed) {
        let with_all = observation.verdict(&[]);
        if with_all != Verdict::Explained(BTreeSet::from([*cause])) {
            failures.push(format!(
                "{}: {with_all:?} (a program that now runs as JavaScript leaves its row's record)",
                path.display()
            ));
        }
        let without = observation.verdict(&[*cause]);
        if !matches!(without, Verdict::Unexplained(_)) {
            failures.push(format!(
                "{}: without `{}`, {without:?}",
                path.display(),
                cause.row()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_detectors_walk_the_flow_of_a_try() {
    // A `finally`'s flow passes the binder's reduce label, which keeps the
    // label it reduces among its antecedent words (INT-056): the walk of
    // the flow before a narrowed read in and after a `try` reaches only
    // flow nodes, and the detectors run. (The catch variable is annotated
    // `unknown`: an unannotated one is an `Error`, row
    // `catch-binding-error`, PRF-012.)
    let sources = [
        "function f(x: number | string, xs: number[]): number {\n  let t = 0;\n  for (const v of xs) {\n    try {\n      if (v > 1) continue;\n      if (typeof x === \"number\") t += x;\n    } catch (e: unknown) {\n      if (typeof e === \"string\") t += e.length;\n    } finally {\n      if (typeof x === \"string\") t += x.length;\n    }\n  }\n  return typeof x === \"number\" ? t + x : t;\n}\nfunction main(): number { return f(1, [1, 3]); }\n",
        "function g(): number { throw new Error(\"g\"); }\nfunction f(): number {\n  let y: number | undefined;\n  try {\n    try { y = g(); } finally { y = y ?? 2; }\n  } catch {\n    y = y === undefined ? 3 : y;\n  }\n  return y ?? 0;\n}\nfunction main(): number { return f(); }\n",
    ];
    for found in detected(sources.map(str::to_string).to_vec()) {
        assert!(found.is_empty(), "{found:?}");
    }
}

#[test]
fn the_detectors_walk_the_flow_of_a_pattern() {
    // A pattern's names are assigned by the binder's flow at each element
    // (INT-057, INT-059): the walk of the flow before a narrowed read of
    // one, in a declaration, a parameter's pattern, an assignment's and a
    // loop's head, reaches only flow nodes, and the detectors run.
    let sources = [
        "function f(o: { a: number | string; b?: number }, xs: [string | number, number][]): number {\n  const { a, b = 1 } = o;\n  let t = typeof a === \"number\" ? a + b : a.length;\n  for (const [k, v] of xs) {\n    if (typeof k === \"string\") t += k.length + v;\n  }\n  return t;\n}\nfunction main(): number { return f({ a: 1 }, [[\"k\", 2]]); }\n",
        "function g({ x, y = x }: { x: number | null; y?: number | null }): number {\n  if (x === null || y === null) return 0;\n  return x + y;\n}\nfunction main(): number { return g({ x: 1 }); }\n",
        // (An assignment pattern's targets, INT-059: as a statement, as a
        // value and as a loop's head, a property as one too.)
        "function h(o: { a: number | string; b?: number }, xs: [string | number, number][]): number {\n  let a: number | string = 0;\n  let b = 0;\n  ({ a, b = 1 } = o);\n  let t = typeof a === \"number\" ? a + b : a.length;\n  let k: string | number = \"\";\n  let v = 0;\n  for ([k, v] of xs) {\n    if (typeof k === \"string\") t += k.length + v;\n  }\n  const r = ([k] = [\"s\"]);\n  const holder = { n: 0 };\n  for (holder.n of [1, 2]) t += holder.n;\n  return t + k.length + r.length;\n}\nfunction main(): number { return h({ a: 1 }, [[\"k\", 2]]); }\n",
    ];
    for found in detected(sources.map(str::to_string).to_vec()) {
        assert!(found.is_empty(), "{found:?}");
    }
}

#[test]
fn the_detectors_walk_the_flow_of_a_switch() {
    // A `switch` clause's flow node keeps its clause range where another
    // keeps its antecedents (INT-055's review, round 1): the walk of the
    // flow before a narrowed read passes it by its one antecedent, and
    // the detectors run. (No clause runs into the next: that is
    // TypeScript's TS7029 in submilli mode, INT-008.)
    let sources = [
        "let log = \"\";\nfunction k(n: number): number { return n; }\nfunction f(x: number): string {\n  switch (x) {\n    default:\n      for (let j = 0; j < 2; j++) {}\n      break;\n    case 4:\n      switch (x) {\n        case -(-2):\n        default:\n        case k(3):\n        case -(-1):\n          if (x > 2) {}\n          break;\n        case k(4):\n          switch (k(x)) {}\n      }\n  }\n  return log;\n}\nfunction main(): string { return f(4); }\n",
        "function f(x: number | string, xs: number[]): number {\n  let t = 0;\n  for (const v of xs) {\n    switch (v) {\n      case 1:\n      case 2:\n        t++;\n        break;\n      default:\n        if (typeof x === \"number\") t += x;\n    }\n  }\n  return t;\n}\nfunction main(): number { return f(1, [1, 3]); }\n",
    ];
    for found in detected(sources.map(str::to_string).to_vec()) {
        assert!(found.is_empty(), "{found:?}");
    }
}
