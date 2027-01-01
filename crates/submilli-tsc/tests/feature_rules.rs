//! The forms of the Cargo features only the checker tells (PRF-013,
//! `feature_rules`): with a feature off, its form is rejected with the
//! feature's code, the note that this build has it off and the row's
//! repair, and the lowering's refusal of it is that error's; with it on,
//! the check is the pin's, and the lowering's refusal, where it has one,
//! notes that the construct is not run yet. `intersections` (O-50,
//! STC0056), `enum-forms` (O-66, STC0057), `class-values` (O-64, STC0058),
//! `tuple-rest` (O-65, STC0059) `record-keys` (O-46, STC0090, PRF-007) and
//! `intrinsic-values` (O-97, STC0024, PRF-009). TypeScript accepts each
//! program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::{Feature, Features};

const FILE: FileId = FileId(0);

const INTERSECTION: &str =
    "Intersections of types that are not all object types are deferred in this language profile.";
const INTERSECTION_REPAIR: &str = "write one object type of the members of both, or keep a branded value in an object (`{ id: string }`)";
const MIXED_ENUM: &str =
    "Enums of number and string members are deferred in this language profile.";
const MIXED_ENUM_REPAIR: &str = "give every member a number, or every member a string";
const REVERSE: &str = "Reverse mappings of enums are deferred in this language profile.";
const REVERSE_REPAIR: &str =
    "read a member by its name (`E.A`), or keep a `Map` from the values to their names";
const CLASS_VALUE: &str = "Classes read as values are deferred in this language profile.";
const CLASS_VALUE_REPAIR: &str = "pass a factory function (`() => new C()`), or use the class by its name (`new C()`, `C.member`)";
const CONSTRUCTOR_TYPE: &str =
    "Construct signatures and constructor types are deferred in this language profile.";
const TUPLE_REST: &str = "Rest elements in tuple types are deferred in this language profile.";

const RECORD_KEY: &str =
    "`Record` keys that rest on a type parameter are deferred in this language profile.";
const RECORD_KEY_REPAIR: &str = "write a key type the declaration knows (`string`, `number`, a union of literals), or use a `Map<K, V>`";

const INTRINSIC: &str = "Compiler intrinsics read as values are deferred in this language profile.";
const INTRINSIC_REPAIR: &str =
    "call it directly, or pass a function that calls it (`(text) => JSON.parse(text)`)";

const REFUSAL: &str = "this compiler cannot lower ";

fn diagnostics(features: Features, source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(features, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// Each diagnostic of `source`: the text it spans, its message and help.
fn found(features: Features, source: &str) -> Vec<(String, String, Vec<String>)> {
    diagnostics(features, source)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// The note of a feature that is off, with why where the runtime lacks it.
fn off(feature: Feature) -> String {
    let why = match feature {
        Feature::EnumForms => {
            ": the runtime does not run enums of number and string members and reverse mappings yet"
        }
        Feature::TupleRest => ": the runtime does not run rest elements of tuple types yet",
        _ => "",
    };
    format!(
        "this build of the compiler has the Cargo feature `{}` off{why} (`docs/divergences.md` §3)",
        feature.name()
    )
}

fn error(at: &str, message: &str, feature: Feature, repair: &str) -> (String, String, Vec<String>) {
    (
        at.to_string(),
        message.to_string(),
        vec![off(feature), repair.to_string()],
    )
}

fn without(feature: Feature) -> Features {
    Features::ALL.without(feature)
}

/// Whether a refusal of the lowering is among `source`'s diagnostics.
fn refuses(features: Features, source: &str) -> bool {
    diagnostics(features, source)
        .iter()
        .any(|d| d.message.starts_with(REFUSAL))
}

#[test]
fn an_intersection_of_no_object_type_is_rejected_with_the_feature_off() {
    let source = "type Id = string & { __brand: \"Id\" };\nfunction f<T, U>(t: T, u: U): (T & U) | undefined { return undefined; }\ntype X = (number & { a: 1 }) & { b: 2 };\nconst i = \"x\" as Id;\nlet x: X | undefined;\nconsole.log(i.length, f(1, 2), x);\n";
    let feature = Feature::Intersections;
    assert_eq!(
        found(without(feature), source),
        [
            error(
                "string & { __brand: \"Id\" }",
                INTERSECTION,
                feature,
                INTERSECTION_REPAIR
            ),
            error("T & U", INTERSECTION, feature, INTERSECTION_REPAIR),
            error(
                "(number & { a: 1 }) & { b: 2 }",
                INTERSECTION,
                feature,
                INTERSECTION_REPAIR
            ),
        ]
    );
    // On (the default, D-866), the check is the pin's and the lowering
    // lowers it.
    assert_eq!(found(Features::ALL, source), []);
}

#[test]
fn an_intersection_the_pin_reports_or_reduces_is_no_error_of_the_row() {
    let feature = Feature::Intersections;
    // An error inside it: the pin's alone.
    let all = found(
        without(feature),
        "type Id = string & { __brand: Missing };\n",
    );
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].1, "Cannot find name 'Missing'.");
    // One the checker reduces to `never` is none; a part of one that it
    // types as an intersection is.
    assert_eq!(
        found(
            without(feature),
            "type N = (string & { a: 1 }) & number;\ntype M = string & number;\n"
        ),
        [error(
            "string & { a: 1 }",
            INTERSECTION,
            feature,
            INTERSECTION_REPAIR
        )]
    );
}

#[test]
fn an_intersection_the_checker_distributes_over_a_union_is_rejected_with_the_feature_off() {
    // The checker types each as a union of intersections, one of a member
    // that is no object type (a literal, a primitive, an enum's member).
    let feature = Feature::Intersections;
    for (source, written) in [
        (
            "type S = (\"on\" | \"off\") & { __brand: \"S\" };\nlet s: S | undefined;\nconsole.log(s);\n",
            "(\"on\" | \"off\") & { __brand: \"S\" }",
        ),
        (
            "type U = (string | number) & { __b: 1 };\nlet u: U | undefined;\nconsole.log(u);\n",
            "(string | number) & { __b: 1 }",
        ),
        (
            "type T = string & ({ a: 1 } | { b: 2 });\nlet t: T | undefined;\nconsole.log(t);\n",
            "string & ({ a: 1 } | { b: 2 })",
        ),
        (
            "enum E { A = 1, B = 2 }\ntype X = E & { t: 1 };\nlet x: X | undefined;\nconsole.log(x);\n",
            "E & { t: 1 }",
        ),
        (
            "type B = boolean & { t: 1 };\nlet b: B | undefined;\nconsole.log(b);\n",
            "boolean & { t: 1 }",
        ),
    ] {
        assert_eq!(
            found(without(feature), source),
            [error(written, INTERSECTION, feature, INTERSECTION_REPAIR)],
            "{source}"
        );
        assert_eq!(found(Features::ALL, source), [], "{source}");
    }
    // A union of object types alone, and one the checker reduces to
    // `never`, are none.
    let source = "type T = ({ a: 1 } | { b: 2 }) & { c: 3 };\ntype N = (\"a\" | \"b\") & number;\nlet t: T | undefined;\nlet n: N | undefined;\nconsole.log(t, n);\n";
    assert_eq!(found(without(feature), source), []);
}

#[test]
fn an_intersection_of_object_types_alone_is_accepted_with_the_feature_off() {
    let source = "type AB = { a: number } & { b: string };\ninterface P { p: number }\nconst x: AB & P = { a: 1, b: \"s\", p: 2 };\nconsole.log(x.a);\n";
    assert_eq!(found(without(Feature::Intersections), source), []);
}

#[test]
fn an_enum_of_number_and_string_members_is_rejected_with_the_feature_off() {
    let source = "enum E { A = 1, B = \"b\" }\nenum M { C = 1 }\nenum M { D = \"d\" }\nconsole.log(E.A, M.C);\n";
    let feature = Feature::EnumForms;
    assert_eq!(
        found(without(feature), source),
        [
            error("E", MIXED_ENUM, feature, MIXED_ENUM_REPAIR),
            error("M", MIXED_ENUM, feature, MIXED_ENUM_REPAIR),
        ]
    );
    // On: the lowering refuses each, noting the runtime does not run it.
    let on = diagnostics(Features::ALL, source);
    assert_eq!(on.len(), 2, "{on:?}");
    for refusal in &on {
        assert!(refusal.message.starts_with(REFUSAL), "{refusal:?}");
        assert!(
            refusal.help.contains(&common::runtime_note(
                "enums of number and string members and reverse mappings",
                "enum-forms"
            )),
            "{refusal:?}"
        );
    }
}

#[test]
fn a_reverse_mapping_is_rejected_at_the_access_with_the_feature_off() {
    let source = "enum E { A, B }\nlet n: number = 1;\nfunction name(e: E): string { return E[e]; }\nconsole.log(E[0], E[E.A], (E)[n], name(E.B));\n";
    let feature = Feature::EnumForms;
    assert_eq!(
        found(without(feature), source),
        [
            error("E[e]", REVERSE, feature, REVERSE_REPAIR),
            error("E[0]", REVERSE, feature, REVERSE_REPAIR),
            error("E[E.A]", REVERSE, feature, REVERSE_REPAIR),
            error("(E)[n]", REVERSE, feature, REVERSE_REPAIR),
        ]
    );
    // On: the lowering's refusal of the enum's object, at the first of
    // each statement (`E[e]`, `E[0]`).
    let on = diagnostics(Features::ALL, source);
    assert_eq!(on.len(), 2, "{on:?}");
    assert!(
        on.iter()
            .all(|refusal| refusal.help.contains(&common::runtime_note(
                "enums of number and string members and reverse mappings",
                "enum-forms"
            )))
    );
}

#[test]
fn a_reverse_mapping_by_a_numeric_string_key_is_rejected() {
    // TypeScript reads `E["0"]` through the enum's number index signature
    // (`isNumericLiteralName`).
    let feature = Feature::EnumForms;
    let source = "enum E { A, B }\nconst k: \"1\" = \"1\";\nconsole.log(E[\"0\"], E[`1`], E[k]);\n";
    assert_eq!(
        found(without(feature), source),
        [
            error("E[\"0\"]", REVERSE, feature, REVERSE_REPAIR),
            error("E[`1`]", REVERSE, feature, REVERSE_REPAIR),
            error("E[k]", REVERSE, feature, REVERSE_REPAIR),
        ]
    );
}

#[test]
fn a_read_by_a_key_of_member_names_is_no_reverse_mapping() {
    // `keyof typeof E` names members (the lowering's refusal of the enum's
    // object beside is its own).
    let source = "enum E { A, B }\nlet k: keyof typeof E = \"A\";\nconsole.log(E[k]);\n";
    let all = found(without(Feature::EnumForms), source);
    assert!(
        all.iter().all(|(_, message, _)| message != REVERSE),
        "{all:?}"
    );
}

#[test]
fn an_enum_of_one_kind_and_a_read_by_a_members_name_are_accepted() {
    let source =
        "enum E { A = 1, B = 2 }\nenum S { A = \"a\" }\nconsole.log(E.A, E[\"B\"], S.A);\n";
    assert_eq!(found(without(Feature::EnumForms), source), []);
}

#[test]
fn a_class_read_as_a_value_is_rejected_at_the_read_with_the_feature_off() {
    let source = "class C { static s = 1; }\nconst K = C;\nfunction f(k: unknown): void {}\nf(C);\nconst a = [C];\nconst o = { C };\nfunction g() { return C; }\nconsole.log(K, a, o, g(), typeof C);\n";
    let feature = Feature::ClassValues;
    assert_eq!(
        found(without(feature), source),
        [
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
        ]
    );
    // On: the lowering refuses each, and a refusal at the read notes that
    // this compiler does not lower it yet.
    let on = diagnostics(Features::ALL, source);
    assert!(on.iter().all(|d| d.message.starts_with(REFUSAL)), "{on:?}");
    let note = common::runtime_note(
        "construct signatures and classes read as values",
        "class-values",
    );
    let source_at = |d: &Diagnostic| {
        &source[usize::try_from(d.span.start).unwrap()..usize::try_from(d.span.end).unwrap()]
    };
    let at_reads: Vec<&Diagnostic> = on.iter().filter(|d| source_at(d) == "C").collect();
    // (`K = C` and `f(C)`; the array's, the object's and `g`'s result are
    // refusals of their types, at them.)
    assert_eq!(at_reads.len(), 2, "{on:?}");
    assert!(at_reads.iter().all(|d| d.help.contains(&note)), "{on:?}");
}

#[test]
fn a_class_read_as_an_argument_an_operand_or_an_instantiation_is_rejected() {
    let feature = Feature::ClassValues;
    let source = "class C {}\nclass W { constructor(c: unknown) {} }\nclass G<T> { constructor(x: T) {} }\nconsole.log(new W(C), C instanceof W, new (G<number>)(8));\nconst K = G<number>;\nconsole.log(K);\n";
    assert_eq!(
        found(without(feature), source),
        [
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
            error("G", CLASS_VALUE, feature, CLASS_VALUE_REPAIR),
        ]
    );
    // A type query and a qualified name in one: no read of a value (the
    // query's constructor type is the other form's).
    let source = "class C { static s = 1; }\nlet c: typeof C | undefined;\nlet d: typeof C.s = 1;\nconsole.log(c, d);\n";
    assert_eq!(
        found(without(feature), source),
        [error(
            "typeof C",
            CONSTRUCTOR_TYPE,
            feature,
            "pass a factory function"
        )]
    );
}

#[test]
fn a_refusal_far_from_the_read_is_covered_by_a_declared_classs_alone() {
    // With the feature off, the refusal of `g`'s result is the rule's
    // error's for a class the script declares, but stays for the
    // prelude's `typeof Map` and a class expression's `typeof K`, which
    // no read the rule reports makes.
    let off = without(Feature::ClassValues);
    let source = "class C {}\nconst k = C;\nfunction g() { return C; }\nconsole.log(k, g());\n";
    assert_eq!(
        found(off, source),
        [
            error("C", CLASS_VALUE, Feature::ClassValues, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, Feature::ClassValues, CLASS_VALUE_REPAIR),
        ]
    );
    for (source, refused) in [
        (
            "class C {}\nconst k = C;\nfunction g() { return Map; }\nconsole.log(k, g());\n",
            "the type `typeof Map`",
        ),
        (
            "class C {}\nconst k = C;\nconst K = class { x = 1; };\nfunction g() { return K; }\nconsole.log(k, g());\n",
            "the type `typeof K`",
        ),
    ] {
        let all = found(off, source);
        assert!(
            all.iter()
                .any(|(at, message, _)| at == "g" && message.contains(refused)),
            "{source}\n{all:?}"
        );
    }
}

#[test]
fn a_refusal_of_a_class_no_reported_form_makes_stays_the_lowerings() {
    // `this` in a static method makes `typeof C`, which no form the rule
    // reports makes: the refusal of `self` stays beside the error of
    // another class's read, or of the prelude's `typeof Map` (D-867).
    let off = without(Feature::ClassValues);
    for (source, error_at) in [
        (
            "class C { static self() { return this; } }\nconst k = C.self();\nclass D {}\nconst K2 = D;\nconsole.log(k, K2);\n",
            "D",
        ),
        (
            "let m: typeof Map | undefined;\nclass C { static self() { return this; } }\nconst k = C.self();\nconsole.log(m, k);\n",
            "typeof Map",
        ),
    ] {
        let all = found(off, source);
        assert_eq!(all.len(), 2, "{source}\n{all:?}");
        assert_eq!(all[0].0, error_at, "{all:?}");
        assert!(
            all.iter().any(|(at, message, _)| at == "self"
                && message.starts_with(REFUSAL)
                && message.contains("the type `typeof C`")),
            "{source}\n{all:?}"
        );
    }
    // Where the class is read as a value too, the refusal is that
    // error's.
    let all = found(
        off,
        "class C { static self() { return this; } }\nconst k = C.self();\nconst K2 = C;\nconsole.log(k, K2);\n",
    );
    assert_eq!(
        all,
        [error(
            "C",
            CLASS_VALUE,
            Feature::ClassValues,
            CLASS_VALUE_REPAIR
        )]
    );
}

#[test]
fn an_export_default_of_a_class_is_no_read_as_a_value() {
    // `export default C` is row `default-exports`' refusal alone; a read
    // beside it is the rule's.
    let off = without(Feature::ClassValues);
    let source = "class C { static s = 1; }\nexport default C;\n";
    let all = found(off, source);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].0, "export default");
    assert_eq!(all[0].1, common::DEFAULT_EXPORT);
    let all = found(
        off,
        "class C { static s = 1; }\nconst K = C;\nconsole.log(K);\nexport default C;\n",
    );
    assert_eq!(
        all.iter()
            .filter(|(_, message, _)| message == CLASS_VALUE)
            .map(|(at, _, _)| at.as_str())
            .collect::<Vec<_>>(),
        ["C"],
        "{all:?}"
    );
    // On: no token of the feature, so the refusal has no note of it.
    let note = common::runtime_note(
        "construct signatures and classes read as values",
        "class-values",
    );
    let on = diagnostics(Features::ALL, source);
    assert_eq!(on.len(), 1, "{on:?}");
    assert!(!on[0].help.contains(&note), "{on:?}");
}

#[test]
fn an_exported_class_or_enum_read_in_its_module_is_rejected() {
    // The read resolves to the export's local symbol: the declaration's
    // is its export symbol.
    let source =
        "export class C {}\nconst K = C;\nfunction g() { return C; }\nconsole.log(K, g());\n";
    assert_eq!(
        found(without(Feature::ClassValues), source),
        [
            error("C", CLASS_VALUE, Feature::ClassValues, CLASS_VALUE_REPAIR),
            error("C", CLASS_VALUE, Feature::ClassValues, CLASS_VALUE_REPAIR),
        ]
    );
    let note = common::runtime_note(
        "construct signatures and classes read as values",
        "class-values",
    );
    let on = diagnostics(Features::ALL, source);
    assert!(
        on.iter()
            .any(|d| d.message.contains("the class `C` read as a value") && d.help.contains(&note)),
        "{on:?}"
    );
    let source = "export enum F { X, Y }\nconsole.log(F[0]);\n";
    assert_eq!(
        found(without(Feature::EnumForms), source),
        [error("F[0]", REVERSE, Feature::EnumForms, REVERSE_REPAIR)]
    );
    let on = diagnostics(Features::ALL, source);
    assert_eq!(on.len(), 1, "{on:?}");
    assert!(
        on[0].help.contains(&common::runtime_note(
            "enums of number and string members and reverse mappings",
            "enum-forms"
        )),
        "{on:?}"
    );
}

#[test]
fn a_call_of_a_class_is_the_pins_error_alone() {
    // TS2348, whose repair (`new C()`) is a use by name.
    let all = found(without(Feature::ClassValues), "class C {}\nC();\n(C)!();\n");
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(
        all.iter()
            .all(|(_, message, _)| message.contains("Did you mean to include 'new'?")),
        "{all:?}"
    );
}

#[test]
fn a_type_past_the_walks_bound_is_the_lowerings_refusal() {
    // A union of more than 512 parts that holds `typeof C`: the rule asks
    // no further (`holds_part`), and the lowering refuses the type.
    let mut source = String::from("class C {}\nlet v: typeof C");
    for index in 0..600 {
        write!(source, " | \"m{index}\"").unwrap();
    }
    source.push_str(" | undefined;\nconsole.log(v);\n");
    let all = found(without(Feature::ClassValues), &source);
    assert_eq!(all.len(), 1, "{:?}", all.first());
    assert!(all[0].1.starts_with(REFUSAL), "{:?}", all[0]);
}

#[test]
fn a_refusal_that_holds_tokens_of_the_gate_and_of_the_layer_notes_the_feature_once() {
    // A written rest tuple (the gate's token) beside one an instantiation
    // makes (the layer's), in one refused type.
    let source = "function f(...r: number[]): void {}\nconst p: [number, ...number[]] | Parameters<typeof f> = [1];\nconsole.log(p);\n";
    let note = common::runtime_note("rest elements of tuple types", "tuple-rest");
    let all = diagnostics(Features::ALL, source);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(
        all[0].help.iter().filter(|help| **help == note).count(),
        1,
        "{all:?}"
    );
}

#[test]
fn a_class_used_by_its_name_is_accepted_with_the_feature_off() {
    let source = "class C { static s = 1; static make(): C { return new C(); } }\nclass D extends (C) {}\nlet x: unknown = new D();\nconsole.log(new C(), new (C)(), C.s, (C)!.s, C[\"s\"], C.make(), x instanceof C);\n";
    assert_eq!(found(without(Feature::ClassValues), source), []);
}

#[test]
fn a_type_query_of_a_constructor_type_is_rejected_where_its_type_holds_it() {
    let source = "class C { static s = 1; }\nfunction mk(c: typeof C): C { return new c(); }\nlet m: typeof Map | undefined;\nlet n: (typeof C)[\"s\"] = 1;\nconsole.log(mk, m, n);\n";
    let feature = Feature::ClassValues;
    let repair = "pass a factory function";
    assert_eq!(
        found(without(feature), source)
            .into_iter()
            .filter(|(_, message, _)| message != CLASS_VALUE)
            .collect::<Vec<_>>(),
        [
            error("typeof C", CONSTRUCTOR_TYPE, feature, repair),
            error("typeof Map", CONSTRUCTOR_TYPE, feature, repair),
        ]
    );
    assert!(!refuses(without(feature), source));
}

#[test]
fn a_rest_tuple_an_instantiation_makes_is_rejected_with_the_feature_off() {
    let source = "function f(x: string, ...r: number[]): void {}\nconst p: Parameters<typeof f> = [\"a\", 1];\nconst q: { a: Parameters<typeof f> } = { a: [\"b\"] };\nconsole.log(p, q);\n";
    let feature = Feature::TupleRest;
    let made = |text: &str| {
        (
            text.to_string(),
            TUPLE_REST.to_string(),
            vec![
                format!("the checker makes `{text}` a tuple of a rest element by instantiation"),
                off(feature),
                "use an object with an array field".to_string(),
            ],
        )
    };
    assert_eq!(
        found(without(feature), source),
        [made("Parameters<typeof f>"), made("Parameters<typeof f>")]
    );
    // On: the lowering's refusal of each type notes the runtime does not
    // run it.
    let on = diagnostics(Features::ALL, source);
    assert_eq!(on.len(), 2, "{on:?}");
    assert!(
        on.iter()
            .all(|refusal| refusal.help.contains(&common::runtime_note(
                "rest elements of tuple types",
                "tuple-rest"
            )))
    );
}

#[test]
fn a_use_of_an_alias_of_a_reported_rest_tuple_is_that_errors() {
    // The refusal of `P`'s uses is covered by the error at the reference
    // the alias writes (D-867): one root diagnostic.
    let feature = Feature::TupleRest;
    for source in [
        "function f(a: string, ...r: number[]) {}\ntype P = Parameters<typeof f>;\nfunction h(p: P): number { return p.length; }\nconsole.log(h);\n",
        "function f(a: string, ...r: number[]) {}\ntype P = Parameters<typeof f>;\nlet p: P | undefined;\nconsole.log(p);\n",
    ] {
        let all = found(without(feature), source);
        assert_eq!(all.len(), 1, "{source}\n{all:?}");
        assert_eq!(all[0].0, "Parameters<typeof f>");
        assert_eq!(all[0].1, TUPLE_REST);
    }
    // A rest tuple no reported reference is (a function's inferred
    // parameters through a generic) stays the lowering's refusal beside
    // the error of another reference.
    let source = "function f(a: string, ...r: number[]) {}\nfunction g(a: number, ...r: string[]) {}\ntype P = Parameters<typeof f>;\nlet p: P | undefined;\nfunction args<F>(fn: F): (F extends (...a: infer A) => void ? A : never) | undefined { return undefined; }\nconst q = args(g);\nconsole.log(p, q);\n";
    let all = found(without(feature), source);
    assert!(
        all.iter()
            .any(|(at, message, _)| at == "args(g)" && message.starts_with(REFUSAL)),
        "{all:?}"
    );
}

#[test]
fn a_type_predicate_or_a_conditional_branch_is_the_type_a_form_is_written_in() {
    // A type predicate's type is `boolean`, and a conditional type's
    // branch is deferred where the check is generic: neither hides the
    // form.
    let mut all = found(
        without(Feature::TupleRest),
        "function f(x: string, ...r: number[]) {}\nfunction isP(v: unknown): v is Parameters<typeof f> { return true; }\nconsole.log(isP);\n",
    );
    // (A guard that need not keep its predicate: another row's error.)
    all.retain(|(_, message, _)| !common::is_unkept_predicate(message));
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(
        (all[0].0.as_str(), all[0].1.as_str()),
        ("Parameters<typeof f>", TUPLE_REST)
    );
    let all = found(
        without(Feature::ClassValues),
        "class C {}\ntype F<X> = X extends unknown ? typeof C : never;\nlet g: F<number> | undefined;\nconsole.log(g);\n",
    );
    assert_eq!(
        all,
        [error(
            "typeof C",
            CONSTRUCTOR_TYPE,
            Feature::ClassValues,
            "pass a factory function"
        )]
    );
    // The condition's own operands stay inside the conditional type,
    // whose result holds no constructor type: no error of the rule.
    let all = found(
        without(Feature::ClassValues),
        "class C {}\ntype F<X> = X extends typeof C ? 1 : 2;\nlet g: F<number> | undefined;\nconsole.log(g);\n",
    );
    assert!(
        all.iter()
            .all(|(_, message, _)| message != CONSTRUCTOR_TYPE && message != CLASS_VALUE),
        "{all:?}"
    );
}

#[test]
fn nested_references_of_a_rest_tuple_are_one_error_at_the_outermost() {
    let feature = Feature::TupleRest;
    for (source, outermost) in [
        (
            "function f(x: string, ...r: number[]): void {}\nlet p: Readonly<Parameters<typeof f>> | undefined;\nconsole.log(p);\n",
            "Readonly<Parameters<typeof f>>",
        ),
        (
            "type Id<T> = T;\nfunction f(a: string, ...r: number[]) {}\nlet p: Id<Id<Id<Parameters<typeof f>>>> | undefined;\nconsole.log(p);\n",
            "Id<Id<Id<Parameters<typeof f>>>>",
        ),
    ] {
        let all = found(without(feature), source);
        assert_eq!(all.len(), 1, "{source}\n{all:?}");
        assert_eq!(
            (all[0].0.as_str(), all[0].1.as_str()),
            (outermost, TUPLE_REST)
        );
    }
}

#[test]
fn a_reference_of_a_written_rest_tuple_is_the_gates_error_alone() {
    // The gate rejects the written tuple (STC0052); the reference's rest
    // tuple is that one's.
    for (source, written) in [
        (
            "let x: Readonly<[number, ...number[]]> = [1];\nconsole.log(x);\n",
            "[number, ...number[]]",
        ),
        (
            "type W<T extends unknown[]> = [...T];\nlet w: W<[string, ...number[]]> | undefined;\nconsole.log(w);\n",
            "[string, ...number[]]",
        ),
    ] {
        let all = found(without(Feature::TupleRest), source);
        assert_eq!(all.len(), 1, "{source}\n{all:?}");
        assert_eq!(all[0].0, written, "{all:?}");
        assert!(
            all[0]
                .2
                .iter()
                .all(|note| !note.contains("by instantiation")),
            "{all:?}"
        );
    }
}

#[test]
fn an_inferred_rest_tuple_identical_to_a_reported_one_is_covered_by_it() {
    // The checker interns the tuple: `args(f)`'s inferred `A` is the type
    // `Parameters<typeof f>` is, so its refusal is covered while that
    // reference's error stands, and shows once the reference is fixed
    // (D-867, I-756).
    let feature = Feature::TupleRest;
    let source = "function f(a: string, ...r: number[]) {}\nfunction args<F>(fn: F): (F extends (...a: infer A) => void ? A : never) | undefined { return undefined; }\nconst q = args(f);\nlet p: Parameters<typeof f> | undefined;\nconsole.log(q, p);\n";
    let all = found(without(feature), source);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].0, "Parameters<typeof f>");
    let fixed = source.replace(
        "let p: Parameters<typeof f> | undefined;",
        "let p: [string] | undefined;",
    );
    let all = found(without(feature), &fixed);
    assert!(
        all.iter()
            .any(|(at, message, _)| at == "args(f)" && message.starts_with(REFUSAL)),
        "{all:?}"
    );
}

#[test]
fn a_class_a_static_method_gives_is_covered_by_the_error_at_the_class() {
    // The same of a class's constructor type, by the class (I-756): that of
    // `this` in `self` shows once `C` is no value.
    let source = "class C { static self() { return this; } }\nconst k = C.self();\nconst K2 = C;\nconsole.log(k, K2);\n";
    let all = found(without(Feature::ClassValues), source);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!((all[0].0.as_str(), all[0].1.as_str()), ("C", CLASS_VALUE));
    let fixed = source.replace("const K2 = C;", "const K2 = () => new C();");
    let all = found(without(Feature::ClassValues), &fixed);
    assert!(
        !all.is_empty()
            && all
                .iter()
                .all(|(_, message, _)| message.starts_with(REFUSAL)),
        "{all:?}"
    );
}

#[test]
fn a_reference_of_no_rest_tuple_where_it_is_written_is_accepted() {
    // An element of the tuple, a function of fixed parameters, and an
    // alias whose written tuple is the gate's (STC0052), not this rule's.
    let source = "function f(x: string, ...r: number[]): void {}\nfunction g(x: string, y: number): void {}\nconst p: Parameters<typeof f>[0] = \"a\";\nconst q: Parameters<typeof g> = [\"a\", 1];\nconsole.log(p, q);\n";
    assert_eq!(found(without(Feature::TupleRest), source), []);
    let all = found(
        without(Feature::TupleRest),
        "type R<T> = [string, ...T[]];\nconst r: R<number> = [\"a\", 1];\nconsole.log(r);\n",
    );
    assert!(
        all.iter().all(|(_, message, help)| message != TUPLE_REST
            || !help.iter().any(|note| note.contains("by instantiation"))),
        "{all:?}"
    );
}

/// The errors of `source` with `record-keys` alone off: each one's text.
fn record_keys(source: &str) -> Vec<String> {
    let all = found(without(Feature::RecordKeys), source);
    for one in &all {
        assert_eq!(
            *one,
            error(&one.0, RECORD_KEY, Feature::RecordKeys, RECORD_KEY_REPAIR),
            "{source}"
        );
    }
    all.into_iter().map(|(at, ..)| at).collect()
}

#[test]
fn a_records_key_that_rests_on_a_type_parameter_is_rejected_with_the_feature_off() {
    for (source, at) in [
        (
            "function f<K extends string, V>(r: Record<K, V>, k: K): V { return r[k]; }",
            "Record<K, V>",
        ),
        (
            "function f<K extends number>(r: Record<K, string>, k: K): string { return r[k]; }",
            "Record<K, string>",
        ),
        // One error for a reference around it.
        (
            "function f<K extends string>(r: Partial<Record<K, number>>): void {}",
            "Partial<Record<K, number>>",
        ),
        (
            "function f<K extends string>(r: Record<string, Record<K, number>>): void {}",
            "Record<K, number>",
        ),
        // A union's member, `keyof`, a template's.
        (
            "function f<K extends string>(r: Record<K | \"a\", number>): void {}",
            "Record<K | \"a\", number>",
        ),
        (
            "function f<T extends object>(r: Record<keyof T, number>): void {}",
            "Record<keyof T, number>",
        ),
        (
            "function f<K extends string>(r: Record<`x${K}`, number>): void {}",
            "Record<`x${K}`, number>",
        ),
        // Of a class, a method and an arrow function.
        (
            "class C<K extends string> {\n  r?: Record<K, number>;\n}",
            "Record<K, number>",
        ),
        (
            "class C {\n  m<K extends string>(r: Record<K, number>): void {}\n}",
            "Record<K, number>",
        ),
        // An alias's own type parameter, given one where it is used.
        (
            "type M<K extends string> = Record<K, number>;\nfunction f<K extends string>(r: M<K>): void {}",
            "M<K>",
        ),
    ] {
        let source = format!("{source}\n");
        assert_eq!(record_keys(&source), [at], "{source}");
        assert_eq!(found(Features::ALL, &source), [], "{source}");
    }
}

#[test]
fn a_records_key_the_declaration_knows_is_accepted_with_the_feature_off() {
    // (Row `record-key-normalization`: `string`, `number`, unions of
    // literals, enums and template patterns, D-082.)
    let source = "enum E { A = \"a\", B = \"b\" }\nenum N { A, B }\nconst r: Record<string, number> = { a: 1 };\nconst n: Record<number, string> = { 1: \"a\" };\nconst l: Record<\"a\" | \"b\", number> = { a: 1, b: 2 };\nconst d: Record<1 | 2, number> = { 1: 1, 2: 2 };\nconst e: Record<E, number> = { [E.A]: 1, [E.B]: 2 };\nconst c: Record<N, number> = { [N.A]: 1, [N.B]: 2 };\nconst t: Record<`x-${string}`, number> = { \"x-a\": 1 };\nfunction f<T>(r: Record<string, T>, k: string): T { return r[k]; }\nfunction o<T>(r: Record<keyof { a: 1 }, T>): T { return r.a; }\nfunction own<K extends string>(r: { [P in K]: number }, k: K): number { return r[k]; }\ntype M<K extends string> = Record<K, number>;\ninterface I<K extends string> { r: Record<K, number>; }\nconst m: M<\"a\"> = { a: 1 };\nconst i: I<\"a\"> = { r: m };\nfunction main(): number { return i.r.a + r.a + f(r, \"a\"); }\n";
    assert_eq!(record_keys(source), [] as [&str; 0]);
}

#[test]
fn many_forms_are_checked_within_a_time_bound() {
    let mut source = String::from(
        "class C { static s = 1; }\nenum E { A, B }\nfunction f(x: string, ...r: number[]): void {}\n",
    );
    for index in 0..1_000 {
        writeln!(
            source,
            "type I{index} = string & {{ b{index}: 1 }};\nconst k{index} = C;\nconsole.log(E[{index}]);\nlet p{index}: Parameters<typeof f> | undefined;\nfunction r{index}<K extends string>(r: Record<K, number>): void {{}}"
        )
        .unwrap();
    }
    let started = Instant::now();
    let all = found(Features::NONE, &source);
    assert_eq!(all.len(), 5_000, "{:?}", all.first());
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

/// The errors of `source` with `intrinsic-values` alone off: each one's
/// text.
fn intrinsic_values(source: &str) -> Vec<String> {
    let all = found(without(Feature::IntrinsicValues), source);
    for one in &all {
        assert_eq!(
            *one,
            error(
                &one.0,
                INTRINSIC,
                Feature::IntrinsicValues,
                INTRINSIC_REPAIR
            ),
            "{source}"
        );
    }
    all.into_iter().map(|(at, ..)| at).collect()
}

#[test]
fn an_intrinsic_read_as_a_value_is_rejected_with_the_feature_off() {
    for (source, at) in [
        (
            "const f = JSON.parse;\nconsole.log(f(\"1\"));",
            "JSON.parse",
        ),
        (
            "const f = JSON[\"stringify\"];\nconsole.log(f(1));",
            "JSON[\"stringify\"]",
        ),
        ("console.log([\"1\"].map(JSON.parse).length);", "JSON.parse"),
        (
            "const f = (BigInt.fromString)!;\nconsole.log(f(\"1\"));",
            "BigInt.fromString",
        ),
        (
            "const check = true ? assert : null;\nconsole.log(check === null);",
            "assert",
        ),
        (
            "const o: { assert: (ok: boolean) => void } = { assert };\no.assert(true);",
            "assert",
        ),
        ("console.log(typeof JSON.parse);", "JSON.parse"),
        ("console.log(JSON.parse.length);", "JSON.parse"),
    ] {
        let source = format!("{source}\n");
        assert_eq!(intrinsic_values(&source), [at], "{source}");
        assert!(
            !diagnostics(Features::ALL, &source)
                .iter()
                .any(|d| d.message == INTRINSIC),
            "{source}"
        );
    }
}

#[test]
fn a_call_of_an_intrinsic_and_a_name_of_the_programs_own_are_accepted() {
    let source = "interface P { parse(text: string): number }\nconst own: P = { parse: (text) => text.length };\nfunction f(assert: (x: boolean) => void): void { const g = assert; g(true); }\nf((x) => assert(x));\nconst p = own.parse;\nassert(true);\n(assert)(true, \"m\");\nconsole.log(p(\"1\"), JSON.stringify(JSON.parse!(\"1\")), JSON[\"parse\"](\"2\"), BigInt.fromString(\"1\"), own.parse.length);\ntype Q = typeof JSON.parse;\nconst q: Q = (text) => text;\nconsole.log(q(\"\"));\n";
    assert_eq!(intrinsic_values(source), [] as [&str; 0]);
}

/// Row `empty-object-type` (O-26, PRF-403) where the feature `async` is on: what an
/// `await` gives is told as its operand. (Submilli declares no `Promise` and no
/// `PromiseLike`, which each `await` reports.)
#[test]
fn a_number_beside_a_literal_is_rejected_through_an_await() {
    let is_refused_at_object = |body: &str| -> bool {
        let source = format!("const h: {{ n?: {{}} }} = {{ n: 5 }};\n{body}\n");
        let found = found(Features::ALL, &source);
        let refused: Vec<bool> = found
            .iter()
            .filter(|(_, message, _)| {
                !message.starts_with(REFUSAL) && !message.contains("'PromiseLike'")
            })
            .map(|(_, message, help)| {
                message.contains("is not assignable to")
                    && help
                        .iter()
                        .any(|line| line.contains("typeof v === \"object\""))
            })
            .collect();
        assert!(refused.iter().all(|&refused| refused), "{body}: {found:?}");
        !refused.is_empty()
    };
    for (body, is_refused) in [
        ("const o: { q: object } = { q: await (h.n ??= {}) };", true),
        ("const o: { q: object } = { q: await {} };", false),
        (
            "let x;\nx = h.n ?? {};\nconst o: { q: object } = { q: await x };",
            true,
        ),
        (
            "let x;\nx = {};\nconst o: { q: object } = { q: await x };",
            false,
        ),
    ] {
        assert_eq!(is_refused_at_object(body), is_refused, "{body}");
    }
}
