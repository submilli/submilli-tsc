//! The work of the rule's walks over types that name each other (I-633,
//! D-1248): each type and each pair of types explored once, whatever the
//! number of paths to it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::fmt::Write as _;

use super::{FLOW_BUDGET, Rule, WalkMemo, Walked};
use crate::front_end::submilli_options;
use crate::profile_hook_tests::with_probes;

/// `count` interfaces `<prefix>0`, `<prefix>1`, …, each with a method that
/// takes and returns each of them, and `members` of its own in the last.
fn dense(prefix: &str, count: usize, members: &str) -> String {
    let mut source = String::new();
    for at in 0..count {
        writeln!(source, "interface {prefix}{at} {{").unwrap();
        for to in 0..count {
            writeln!(source, "  m{to}(x: {prefix}{to}): {prefix}{to};").unwrap();
        }
        if at + 1 == count {
            writeln!(source, "  {members}").unwrap();
        }
        source.push_str("}\n");
    }
    source
}

/// What the rule finds of a value of the type of `source`'s first probe,
/// received as its second's, with a budget of one flow, and what it spent.
fn walked(source: &str) -> (Walked, usize) {
    with_probes(source, submilli_options(), |checker, ast, _, probes| {
        let mut rule = Rule::with_memo(checker, ast, WalkMemo::default().for_one_flow());
        let outcome = rule.walk_outcome(probes[0], probes[1]);
        (outcome, FLOW_BUDGET - rule.budget)
    })
}

/// What the types of `source`'s probes hold (a call signature, a generic
/// one, a walk cut short), each asked after the ones before it, and what
/// the walks spent.
fn held(source: &str) -> (Vec<(bool, bool, bool)>, usize) {
    with_probes(source, submilli_options(), |checker, ast, _, probes| {
        let mut rule = Rule::with_memo(checker, ast, WalkMemo::default().for_one_flow());
        let holds = probes
            .into_iter()
            .map(|probe| {
                let holds = rule.holds(probe);
                (holds.signature, holds.generic, holds.cut)
            })
            .collect();
        (holds, FLOW_BUDGET - rule.budget)
    })
}

const PLAIN: (bool, bool, bool) = (true, false, false);
const GENERIC: (bool, bool, bool) = (true, true, false);

#[test]
fn a_dense_cycle_of_types_is_explored_once_per_type() {
    // Each interface has `count` methods, each a type that names two: some
    // `3 * count * count` types and names of types, by more paths than any
    // budget holds.
    for count in [10, 20, 40] {
        let source = format!(
            "{}declare const probe: D0;\nnamespace N {{ declare const probe: D1; }}\n",
            dense("D", count, "")
        );
        let (holds, spent) = held(&source);
        assert_eq!(holds, [PLAIN, PLAIN], "{count}");
        assert!(spent <= 8 * count * count, "{count}: {spent}");
    }
}

#[test]
fn a_generic_function_in_a_dense_cycle_of_types_is_found() {
    let source = format!(
        "{}declare const probe: D0;\nnamespace N {{ declare const probe: D1; }}\n",
        dense("D", 40, "g: <T>(x: T) => T;")
    );
    assert_eq!(held(&source).0, [GENERIC, GENERIC]);
}

#[test]
fn a_long_cycle_of_types_is_within_the_walks_depth() {
    // The shortest path to a type counts, not the one a walk takes: 400
    // interfaces, each naming the next and the first ones, are two levels
    // deep from the first that names them all.
    let mut source = String::new();
    let count = 400;
    for at in 0..count {
        writeln!(
            source,
            "interface D{at} {{ next(): D{}; first(): All; }}",
            (at + 1) % count
        )
        .unwrap();
    }
    let all: Vec<String> = (0..count).map(|at| format!("d{at}: D{at};")).collect();
    writeln!(source, "interface All {{ {} }}", all.join(" ")).unwrap();
    source.push_str("declare const probe: All;\n");
    assert_eq!(held(&source).0, [PLAIN]);
}

#[test]
fn what_a_type_of_a_cycle_holds_is_its_own() {
    // `Data` holds no function; the cycle that names it does; and a type
    // that names the cycle holds what it does.
    let source = "interface Data { a: Data | null; b: number; }\ninterface A { b: B; data: Data; }\ninterface B { a: A; f: () => void; }\ninterface Holder { a: A; }\ndeclare const probe: Holder;\nnamespace N { declare const probe: Data; }\nnamespace M { declare const probe: B; }\n";
    assert_eq!(held(source).0, [PLAIN, (false, false, false), PLAIN]);
}

#[test]
fn the_temporal_types_hold_no_generic_function() {
    let source = "declare const probe: Temporal.PlainDate;\nnamespace A { declare const probe: Temporal.Duration; }\nnamespace B { declare const probe: Temporal.ZonedDateTime; }\nnamespace C { declare const probe: Temporal.Instant; }\n";
    let (holds, spent) = held(source);
    assert_eq!(holds, [PLAIN; 4]);
    assert!(spent < 4_000, "{spent}");
}

#[test]
fn a_dense_cycle_of_pairs_is_explored_once_per_pair() {
    // Two dense cycles that the relation compares by their members: a pair
    // for each interface with each, whose function pairs name two more.
    for count in [10, 20, 40] {
        let source = format!(
            "{}{}declare const probe: V0;\nnamespace N {{ declare const probe: S0; }}\n",
            dense("V", count, "g: <T>(x: T) => T;"),
            dense("S", count, "g: <T>(x: T) => T;")
        );
        let (outcome, spent) = walked(&source);
        assert_eq!(outcome, Walked::Clean, "{count}");
        assert!(spent <= 16 * count * count, "{count}: {spent}");
    }
}

#[test]
fn a_generic_function_in_a_dense_cycle_of_pairs_is_found() {
    // Where the receiving side holds a plain function there, by a path
    // within the walk's depth.
    let source = format!(
        "{}{}declare const probe: V0;\nnamespace N {{ declare const probe: S0; }}\n",
        dense("V", 40, "g: <T>(x: T) => T;"),
        dense("S", 40, "g: (x: number) => number;")
    );
    assert!(matches!(walked(&source).0, Walked::Found(_)));
}

/// `count` namespaces, each a probe of an interface `<body>` of its own (its
/// number for `#`), after `shared`.
fn probes_of(shared: &str, count: usize, body: &str) -> String {
    let mut source = String::from(shared);
    for at in 0..count {
        let body = body.replace('#', &at.to_string());
        writeln!(source, "namespace N{at} {{ {body} }}").unwrap();
    }
    source
}

/// An interface `Big` of `count` plain interfaces, three levels of them.
fn plain_graph(count: usize) -> String {
    let mut source = String::new();
    for at in 0..count {
        writeln!(source, "interface P{at} {{ q: Q{at}; }}").unwrap();
        writeln!(
            source,
            "interface Q{at} {{ r: {{ s: {{ v{at}: string }} }}; }}"
        )
        .unwrap();
    }
    let all: Vec<String> = (0..count).map(|at| format!("p{at}: P{at};")).collect();
    writeln!(source, "interface Big {{ {} }}", all.join(" ")).unwrap();
    source
}

#[test]
fn a_plain_type_shared_by_types_of_a_generic_function_is_explored_once() {
    // Whether the generic function is less or more deep than the shared
    // type's own, and beside a type the checker's nesting stops the walk at.
    let (wide, count) = (300, 100);
    let shared = format!("{}interface Box<T> {{ v: T; }}\n", plain_graph(wide));
    for generic in [
        "g: <T>(x: T) => T",
        "g: { a: { b: { c: { d: { e: { f: <T>(x: T) => T } } } } } }",
        "c: Box<Box<Box<Box<Box<number>>>>>; g: { a: { b: { c: { d: { e: { f: <T>(x: T) => T } } } } } }",
    ] {
        let body = format!(
            "export interface R {{ big: Big; {generic}; n#: number }} declare const probe: R;"
        );
        let source = probes_of(&shared, count, &body);
        let (holds, spent) = held(&source);
        assert!(holds.iter().all(|holds| *holds == GENERIC), "{generic}");
        assert!(spent <= 20 * (wide + count), "{generic}: {spent}");
    }
}

#[test]
fn the_clean_pairs_beside_a_finding_are_explored_once() {
    // The finding is below a chain the depth-first walk leaves by its bound.
    let (wide, count, long) = (400, 60, 70);
    let mut source = plain_graph(wide);
    source.push_str(
        &plain_graph(wide)
            .replace(['P', 'Q'], "W")
            .replace("Big", "Large"),
    );
    let mut spent_by = Vec::new();
    for generic in ["(x: number) => number", "<T>(x: T) => T"] {
        let side = if spent_by.is_empty() { "S" } else { "V" };
        for at in 0..long {
            writeln!(
                source,
                "interface {side}{at} {{ n: {side}{}; g: {side}G; }}",
                (at + 1) % long
            )
            .unwrap();
        }
        writeln!(source, "interface {side}G {{ g: {generic}; }}").unwrap();
        spent_by.push(side);
    }
    let one = |count: usize| {
        let body = "export interface A { big: Big; c: V0; n#: number } export interface B { big: Large; c: S0; n#: number } declare const probe: A; namespace M { declare const probe: B; }";
        let source = probes_of(&source, count, body);
        with_probes(&source, submilli_options(), |checker, ast, _, probes| {
            let mut rule = Rule::with_memo(checker, ast, WalkMemo::default().for_one_flow());
            for flow in probes.chunks(2) {
                let outcome = rule.walk_outcome(flow[0], flow[1]);
                assert!(matches!(outcome, Walked::Found(_)), "{outcome:?}");
            }
            FLOW_BUDGET - rule.budget
        })
    };
    let (first, all) = (one(1), one(count));
    assert!(
        // (The chain's own pairs, which each finding is below.)
        all - first <= 4 * long * count,
        "{first} for one flow, {all} for {count}"
    );
}
