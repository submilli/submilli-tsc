//! The error roots outside the covering walk left of INT-094, INT-096 and
//! INT-100 (INT-103, D-600, D-607): a use rooted at a refused alias only
//! where the alias is its whole cause (I-482); STC0036's argument check of
//! a call the pin rejects for a callee that may be `undefined` (I-483); the
//! rule's error at a wrapper of a generic value covering what is inside
//! (I-514); a generic call of an excess property, whose arguments the pin
//! checks again for its candidate (I-519); an instantiation expression the
//! checker instantiated nothing of, under a directive (I-521). Each case is
//! held to what stays refused once its cause is fixed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(at, message)| ((*at).to_string(), (*message).to_string()))
        .collect()
}

fn program(body: &str) -> String {
    format!("{body}\nfunction main(): void {{}}\n")
}

const SYMBOL: &str = "type S = symbol;\n";
const NUMBER: &str = "type S = number;\n";

/// The refusal of the alias `S` of `symbol`, at its body.
fn alias_refusal() -> (String, String) {
    ("symbol".to_string(), not_lowered("the type `symbol`"))
}

/// Row `generic-limits`' error (STC0077, PRF-021, D-935) at `typeof a`
/// written inside `a`'s own annotation.
fn self_query() -> (String, String) {
    (
        "typeof a".to_string(),
        "'typeof a' names 'a' inside its own type; this is excluded from this language profile."
            .to_string(),
    )
}

/// Asserts that `body` beside a refused `type S = symbol` gives the
/// alias's refusal alone: the alias is the whole cause of every use's
/// refusal, and none stays once it is fixed (`type S = number`).
fn rooted_at_alias(body: &str) {
    let source = program(&format!("{SYMBOL}{body}"));
    assert_eq!(located(&source), [alias_refusal()], "{source}");
    let fixed = program(&format!("{NUMBER}{body}"));
    assert_eq!(located(&fixed), [], "{fixed}");
}

/// Asserts that `body` beside a refused `type S = symbol` gives the
/// alias's refusal and the use's at `at`, the use's of the type `ty`: a
/// part of its own stays refused once the alias is fixed, where the fixed
/// program refuses the use at `at` too.
fn rooted_at_alias_and_use(body: &str, at: &str, ty: &str) {
    let source = program(&format!("{SYMBOL}{body}"));
    assert_eq!(
        located(&source),
        [
            alias_refusal(),
            (at.to_string(), not_lowered(&format!("the type `{ty}`")))
        ],
        "{source}"
    );
    let fixed = program(&format!("{NUMBER}{body}"));
    let found = located(&fixed);
    assert!(found.len() == 1 && found[0].0 == at, "{fixed}\n{found:#?}");
}

// ---------------------------------------------------------------------
// I-482: a use rooted at a refused alias
// ---------------------------------------------------------------------

#[test]
fn a_type_written_of_the_alias_and_parts_lowered_is_the_aliases() {
    for body in [
        "function f(x: S | number): void {}",
        "function f(x: S[]): void {}",
        "function f(x: readonly S[]): void {}",
        "function f(x: { a: S; b: number }): void {}",
        "function f(x: { a: S; b: S }): void {}",
        "function f(x: { [k: string]: S }): void {}",
        "function f(x: (y: S) => number): void {}",
        "function f(x: Array<S>): void {}",
        "function f(x: Set<S>): void {}",
        "function f(x: Partial<{ a: S }>): void {}",
        "function f(x: S & {}): void {}",
        "function f(x: { a?: S }): void {}",
        "function f(x: () => S): void {}",
        "function f(x: [S?]): void {}",
        "function f(x: [a: S]): void {}",
        "function f(x: readonly [S]): void {}",
        // A spread of a tuple of fixed elements is no rest (`[S, S]`).
        "type T0 = [S];\nfunction f(x: [...T0, S]): void {}",
        "function f(x: [...S[]]): void {}",
        "function f(x: { (y: S): number }): void {}",
        "function f(x: { a: S; get b(): number }): void {}",
        "function f(x: (a: S, y: unknown) => y is number): void {}",
        "function f(x: { a: S; toString(): string }): void {}",
        // An intersection is the checker's, taken whole (behavior's fix
        // check of round 2): its part asked alone is not.
        "function f(x: { a: S } & { toString<T>(): string }): void {}",
        // A class's property of an initializer through the alias.
        "class C {\n  a = 1 as unknown as S;\n}",
        "const s = 1 as unknown as S;\nclass C {\n  a = s;\n}",
        // Under a generic signature's names and a class's type parameters
        // (no answer kept there).
        "class C<T> {\n  m<T>(x: T): number {\n    const v = [1 as unknown as S];\n    return 0;\n  }\n}",
        // A type parameter is no part of its own (written by its name in
        // its scope), nor is its constraint where it is the alias's.
        "function f(x: <T extends S>(y: T) => number): void {}",
        "function f<T>(x: [S, (y: T) => T]): void {}",
        "function f<T>(x: [S, Set<T>]): void {}",
        // (Round 5's rust review.) A part holding a generic function type's
        // type parameter is decided by its parts (its own type has no
        // answer out of their scope), and so inside a generic closure.
        "function f(x: <T>(y: T[], z: S) => number): void {}",
        // `infer U` declares a type parameter bound in its conditional
        // (round 6's rust review).
        "function f(x: [S, number extends infer U ? U : never]): void {}",
        "function f<T>(x: [S, T extends (infer U)[] ? 1 : 2]): void {}",
        "const g = <T,>(x: { a: T[]; b: S }): number => {\n  const v = [x];\n  return 1;\n};",
        // A type an operator builds of the alias is the alias's (I-456).
        "function f(x: keyof S): void {}",
        "function f(x: S extends string ? 1 : S): void {}",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_type_written_of_the_alias_and_a_part_of_its_own_is_refused_too() {
    for (body, at, ty) in [
        ("function f(x: S | symbol): void {}", "S | symbol", "symbol"),
        (
            "function f(x: [S, symbol]): void {}",
            "[S, symbol]",
            "[symbol, symbol]",
        ),
        (
            "function f(x: { a: S; b: symbol }): void {}",
            "{ a: S; b: symbol }",
            "{ a: symbol; b: symbol; }",
        ),
        (
            "function f(x: { a: S; b(): symbol }): void {}",
            "{ a: S; b(): symbol }",
            "{ a: symbol; b(): symbol; }",
        ),
        (
            "function f(x: (y: S) => symbol): void {}",
            "(y: S) => symbol",
            "(y: symbol) => symbol",
        ),
        (
            "function f(x: <T extends symbol>(y: S) => T): void {}",
            "<T extends symbol>(y: S) => T",
            "<T extends symbol>(y: symbol) => T",
        ),
        (
            "function f(x: Array<S> | symbol): void {}",
            "Array<S> | symbol",
            "symbol | symbol[]",
        ),
        // A tuple of a rest element and a constructor type have no
        // lowering whatever their parts are.
        (
            "function f(x: [S, ...number[]]): void {}",
            "[S, ...number[]]",
            "[symbol, ...number[]]",
        ),
        (
            "function f(x: new (y: S) => object): void {}",
            "new (y: S) => object",
            "new (y: symbol) => object",
        ),
        (
            "function g(): void {\n  const m = new Map<string, S | symbol>();\n}",
            "new Map<string, S | symbol>()",
            // (A class's type argument since SUB-489, refused as itself.)
            "symbol",
        ),
    ] {
        rooted_at_alias_and_use(body, at, ty);
    }
}

#[test]
fn an_alias_of_the_alias_and_a_part_of_its_own_is_refused_at_its_body() {
    // While the script's types are declared, a type that writes the alias
    // is the alias's (the base's rule, D-610) but where a part the
    // checker's type tells is refused for itself (a `symbol`, D-626,
    // I-526): `U`'s body is refused for its `symbol`, which stays once `S`
    // is fixed; and `U`'s use is `U`'s.
    let source = program(&format!(
        "{SYMBOL}type U = S | symbol;\nfunction f(x: U): void {{}}"
    ));
    assert_eq!(
        located(&source),
        [
            alias_refusal(),
            ("S | symbol".to_string(), not_lowered("the type `symbol`"))
        ]
    );
    // `U` the alias's alone: a use of `U` beside a part of its own is
    // refused for that part.
    rooted_at_alias_and_use(
        "type U = S[];\nfunction f(x: U | symbol): void {}",
        "U | symbol",
        "symbol | U",
    );
}

#[test]
fn a_value_written_through_the_alias_is_the_aliases() {
    for body in [
        // A cast, in a literal, in parentheses, under `satisfies` or `as
        // const`.
        "const o = { k: 1 as unknown as S };",
        "const o = { k: (1 as unknown as S) };",
        "const o = { k: 1 as unknown as S satisfies S };",
        "const o = { k: 1 as unknown as S } as const;",
        "function g(c: boolean): void {\n  const o = [c ? 1 as unknown as S : 2 as unknown as S];\n}",
        // A read of a variable of no annotation, through its initializer;
        // of a member or a parameter, through its annotation; a spread.
        "const s = 1 as unknown as S;\nconst o = [s];",
        "const s = 1 as unknown as S;\nconst t = s;\nconst o = { t };",
        "function g(o: { k: S }): void {\n  const v = [o.k];\n}",
        "function g(o: { k: S } | undefined): void {\n  const v = [o!.k];\n}",
        "function g(arr: S[]): void {\n  const o = [...arr];\n}",
        "function g(o: { k: S }): void {\n  const p = { ...o };\n}",
        // A call, through the return type its declaration writes.
        "function mk(): S {\n  return 1 as unknown as S;\n}\nconst t = mk();\nconst o = { t };",
        "function mk(): S {\n  return 1 as unknown as S;\n}\nconst o = [mk()];",
        "const mk = (): S => 1 as unknown as S;\nconst o = [mk()];",
        "class C {\n  k: S = 1 as unknown as S;\n}\nfunction g(c: C): void {\n  const v = [c.k];\n}",
        "function g(o: { k: S }): void {\n  const v = [o[\"k\"]];\n}",
        // `typeof v`, through `v`'s initializer.
        "const s = 1 as unknown as S;\ntype Q = typeof s;\nconst q: Q = 1 as unknown as S;",
    ] {
        let source = program(&format!("{SYMBOL}{body}"));
        assert_eq!(located(&source), [alias_refusal()], "{source}");
    }
}

#[test]
fn a_value_written_through_the_alias_and_a_part_of_its_own_is_refused_too() {
    for (body, at, ty) in [
        (
            "const o = { k: 1 as unknown as S, j: 1 as unknown as symbol };",
            "{ k: 1 as unknown as S, j: 1 as unknown as symbol }",
            "{ k: symbol; j: symbol; }",
        ),
        (
            "const s = 1 as unknown as S;\nconst o = [s, 1 as unknown as symbol];",
            "[s, 1 as unknown as symbol]",
            "symbol[]",
        ),
        (
            "function g(c: boolean): void {\n  const o = [c ? 1 as unknown as S : 1 as unknown as symbol];\n}",
            "[c ? 1 as unknown as S : 1 as unknown as symbol]",
            "symbol[]",
        ),
    ] {
        let source = program(&format!("{SYMBOL}{body}"));
        assert_eq!(
            located(&source),
            [
                alias_refusal(),
                (at.to_string(), not_lowered(&format!("the type `{ty}`")))
            ],
            "{source}"
        );
    }
}

#[test]
fn a_value_whose_type_is_written_elsewhere_than_the_walk_follows_is_refused_too() {
    // A value of a type written with no lowering whatever its parts are:
    // refused for itself, its use too, as once the alias is fixed.
    let body = "function mk(): new (y: S) => object {\n  return 1 as unknown as new (y: S) => object;\n}\nconst v = [mk()];";
    let source = program(&format!("{SYMBOL}{body}"));
    let found = located(&source);
    let fixed = located(&program(&format!("{NUMBER}{body}")));
    assert_eq!(
        found.len(),
        fixed.len() + 1,
        "{source}\n{found:#?}\n{fixed:#?}"
    );
    assert!(
        found.iter().any(|(at, _)| at == "[mk()]"),
        "{source}\n{found:#?}"
    );
    // The use refused beside the alias: a read of a member of an
    // instance (`Box<symbol>`'s `k`, whose declaration writes `T`: of its
    // receiver, whose `symbol` stays once the alias is fixed). (A call of
    // a generic signature and a literal's method are followed since
    // INT-106: `lowering_alias_roots.rs`' `a_closures_and_a_calls_values_are_of_their_returns_and_instances`.)
    for (body, at) in [
        (
            "interface Box<T> {\n  k: T;\n}\nfunction wrap<T>(x: T): Box<T> {\n  return { k: x };\n}\nconst o = { a: wrap(1 as unknown as symbol).k, c: 1 as unknown as S };",
            "{ a: wrap(1 as unknown as symbol).k, c: 1 as unknown as S }",
        ),
        // (Round 4's rust review.) A call of an instance's method, whose
        // declaration writes `T`: of its own type, `symbol`, which stays.
        (
            "interface Box<T> {\n  get(): T;\n}\nfunction wrap<T>(x: T): Box<T> {\n  return { get: () => x };\n}\nconst o = { a: wrap(1 as unknown as symbol).get(), c: 1 as unknown as S };",
            "{ a: wrap(1 as unknown as symbol).get(), c: 1 as unknown as S }",
        ),
        // Fail-safe, `typeof` of an instantiation expression.
        (
            "const f: <T>(x: T) => T | S = null!;\ntype Q = typeof f<number>;\nfunction h(q: Q): void {}",
            "typeof f<number>",
        ),
    ] {
        let source = program(&format!("{SYMBOL}{body}"));
        let found = located(&source);
        assert_eq!(found.len(), 2, "{source}\n{found:#?}");
        assert_eq!(found[0], alias_refusal(), "{source}");
        assert_eq!(found[1].0, at, "{source}");
    }
}

#[test]
fn a_member_of_no_written_type_is_a_part_of_its_own() {
    // `b`'s implicit `any` (TS7008) is no part the alias makes.
    let source = program(&format!("{SYMBOL}function f(x: {{ a: S; b }}): void {{}}"));
    assert_eq!(
        located(&source),
        pairs(&[
            ("b", "Member 'b' implicitly has an 'any' type."),
            ("symbol", &not_lowered("the type `symbol`")),
        ])
    );
}

#[test]
fn a_circular_type_query_ends() {
    // `typeof a` in `a`'s own annotation: the walk meets the annotation
    // again inside itself, which adds nothing to it; the type TypeScript
    // makes of it (`{ k: symbol; readonly r: ...; }`, recursive) is
    // refused for itself, as once the alias is fixed. (`r` is readonly: the
    // cast's `never` at a writable `r` would be row
    // `writable-member-invariance`'s error, O-21, PRF-020, D-933.)
    // (PRF-021, D-935: `typeof a` names `a` inside its own type, row
    // `generic-limits`' error first, in each program.)
    let body = "const a: { k: S; readonly r: typeof a } = 1 as unknown as { k: S; r: never };";
    let at = "{ k: S; readonly r: typeof a }";
    let source = program(&format!("{SYMBOL}{body}"));
    assert_eq!(
        located(&source),
        [
            self_query(),
            alias_refusal(),
            (
                at.to_string(),
                not_lowered("the type `{ k: symbol; readonly r: ...; }`")
            )
        ],
        "{source}"
    );
    let fixed = program(&format!("{NUMBER}{body}"));
    let found = located(&fixed);
    assert!(
        found.len() == 2 && found[0] == self_query() && found[1].0 == at,
        "{fixed}\n{found:#?}"
    );
}

#[test]
fn the_walk_of_where_a_type_is_written_is_bounded() {
    // Once the script's types are declared each node is weighed once for
    // the whole lowering: a chain of variables each read through the one
    // before, many uses of its last, and a union of the alias many times
    // over, in bounded time.
    let mut body = String::from("const s0 = 1 as unknown as S;\n");
    for i in 1..20_000 {
        let _ = writeln!(body, "const s{i} = s{};", i - 1);
    }
    for i in 0..2_000 {
        let _ = writeln!(body, "const o{i} = [s19999];");
    }
    let mut union = String::from("S");
    for _ in 0..2_000 {
        union.push_str(" | S");
    }
    let _ = writeln!(body, "function f(x: {union}): void {{}}");
    let source = program(&format!("{SYMBOL}{body}"));
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(found, [alias_refusal()]);
}

#[test]
fn the_walks_before_the_types_are_declared_and_through_a_cycle_are_bounded() {
    // (Round 1's rust review.) While the script's types are declared, and
    // where a walk meets a cycle, nothing is kept across walks: all walks
    // of a lowering share a budget, past which a use is refused for itself
    // (no root hidden). Interfaces each reading the end of a long chain,
    // and many uses of a value whose annotation names itself.
    let n = 16_000;
    let mut body = String::from("const s0 = 1 as unknown as S;\n");
    for i in 1..n {
        let _ = writeln!(body, "const s{i} = s{};", i - 1);
    }
    for i in 0..n {
        let _ = writeln!(
            body,
            "interface I{i} {{\n  k: [typeof s{}, number];\n}}",
            n - 1
        );
    }
    let source = program(&format!("{SYMBOL}{body}"));
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(found.first(), Some(&alias_refusal()));
    let mut members = String::new();
    for i in 0..n {
        let _ = write!(members, " b{i}: number;");
    }
    let mut body = format!(
        "const a: {{ k: S; readonly r: typeof a;{members} }} = 1 as unknown as {{ k: S; r: never;{members} }};\n"
    );
    for i in 0..n {
        let _ = writeln!(body, "const v{i} = [a];");
    }
    let source = program(&format!("{SYMBOL}{body}"));
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // (PRF-021, D-935: `typeof a` names `a` inside its own type, row
    // `generic-limits`' error first.)
    assert_eq!(found.get(..2), Some(&[self_query(), alias_refusal()][..]));
}

#[test]
fn the_walks_reads_of_members_are_charged_and_past_its_budget_the_base_rule_decides() {
    // (Round 3's rust review.) A literal of many members ending in a method
    // and a type literal of a call signature, read at many uses through a
    // cycle that keeps nothing: each member read is charged to the walks'
    // budget, in bounded time.
    let n = 16_000;
    let mut members = String::new();
    for i in 0..n {
        let _ = write!(members, "p{i}: 1, ");
    }
    let mut body = format!(
        "const big = {{ {members}m() {{\n  return 1;\n}} }};\nconst a: {{ k: S; readonly r: typeof a; c: typeof big }} = 1 as unknown as {{ k: S; r: never; c: typeof big }};\n"
    );
    for i in 0..n {
        let _ = writeln!(body, "const v{i} = [a];");
    }
    let source = program(&format!("{SYMBOL}{body}"));
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // (PRF-021, D-935: `typeof a` names `a` inside its own type, row
    // `generic-limits`' error first.)
    assert_eq!(found.get(..2), Some(&[self_query(), alias_refusal()][..]));
    // Past the budget (interfaces each reading the end of a long chain,
    // before the types are declared), each use is the base's rule's: no
    // value through the alias is refused for it (the casts, the chain's
    // reads), only the uses the base refuses.
    let mut body = String::from("const s0 = 1 as unknown as S;\n");
    for i in 1..n {
        let _ = writeln!(body, "const s{i} = s{};", i - 1);
    }
    for i in 0..200 {
        let _ = writeln!(body, "interface I{i} {{\n  k: typeof s{};\n}}", n - 1);
    }
    let source = program(&format!("{SYMBOL}{body}"));
    let found = located(&source);
    assert_eq!(found.first(), Some(&alias_refusal()));
    assert!(
        found
            .iter()
            .skip(1)
            .all(|(at, _)| at == &format!("typeof s{}", n - 1)),
        "{:#?}",
        found.iter().take(5).collect::<Vec<_>>()
    );
}

#[test]
fn the_walks_questions_of_large_types_where_nothing_is_kept_are_bounded() {
    // (Round 4's rust review.) Inside a generic closure (a generic
    // signature's names) and through a cycle nothing is kept across walks:
    // each use asks of a large member's type again, of the memo with no
    // copy, and an object type's generic `toString` once per type.
    let n = 20_000;
    let mut fields = String::new();
    for i in 0..n {
        let _ = write!(fields, " p{i}: number;");
    }
    let mut literals = String::from("\"l0\"");
    for i in 1..n {
        let _ = write!(literals, " | \"l{i}\"");
    }
    let mut uses = String::new();
    for i in 0..n {
        let _ = writeln!(uses, "  const v{i} = [a];");
    }
    // (PRF-021, D-935: the second program's `typeof a` names `a` inside
    // its own type, row `generic-limits`' error first.)
    for (body, queries_itself) in [
        (
            format!(
                "type Big = {{{fields} }};\nconst a: {{ k: S; c: Big }} = 1 as unknown as {{ k: S; c: Big }};\nconst g = <T,>(x: T): number => {{\n{uses}  return 1;\n}};"
            ),
            false,
        ),
        (
            format!(
                "type Big = {{{fields} }};\nconst a: {{ k: S; readonly r: typeof a; c: Big }} = 1 as unknown as {{ k: S; r: never; c: Big }};\n{uses}"
            ),
            true,
        ),
        (
            format!(
                "type Big = {literals};\nconst a: {{ k: S; c: {{ toString: Big }} }} = 1 as unknown as {{ k: S; c: {{ toString: Big }} }};\nconst g = <T,>(x: T): number => {{\n{uses}  return 1;\n}};"
            ),
            false,
        ),
    ] {
        let source = program(&format!("{SYMBOL}{body}"));
        let started = Instant::now();
        let mut found = located(&source);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
        // (Row `to-string-shape`'s warning at the member `toString`.)
        found.retain(|(at, _)| at != "toString");
        let found = if queries_itself {
            assert_eq!(found.first(), Some(&self_query()));
            &found[1..]
        } else {
            &found[..]
        };
        assert_eq!(found.first(), Some(&alias_refusal()));
    }
}

#[test]
fn the_walk_asks_nothing_where_its_answers_are_not_kept() {
    // (Round 5's rust review.) Inside a generic closure no answer is kept,
    // and no question is asked: uses of a value of a type past the type
    // limit, which no memo keeps, are the base's rule's in bounded time.
    let mut body =
        String::from("const sy = 1 as unknown as symbol;\nconst g = <T,>(t: T): number => {\n");
    for i in 0..2_000 {
        let _ = writeln!(body, "  const v{i} = [sy, a17];");
    }
    body.push_str("  return 1;\n};\nconst a0 = 1;\n");
    for i in 1..18 {
        let _ = writeln!(body, "const a{i} = {{ x: a{}, y: a{} }};", i - 1, i - 1);
    }
    let source = program(&body);
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(found.len() > 2_000, "{}", found.len());
}

#[test]
fn a_use_that_reaches_no_alias_asks_nothing_of_its_parts() {
    // (Round 6's rust review.) Uses refused for a part of their own, beside
    // a large type, that reach no refused alias: whether one is reached is
    // found first, with no question, and nothing of the large type is
    // lowered for the walk.
    let mut fields = String::new();
    for i in 0..30_000 {
        let _ = write!(fields, " p{i}: number;");
    }
    let mut body = format!("type Big = {{{fields} }};\n");
    for i in 0..1_000 {
        let _ = writeln!(
            body,
            "function f{i}(x: [symbol, {{ c: Big; i{i}: number }}]): void {{}}"
        );
    }
    let source = program(&body);
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(found.len(), 1_000);
}

#[test]
fn a_conditional_of_an_inferred_result_refused_for_itself_is_refused_too() {
    // (Behavior's fix check of D-614.) `U` is bound in the conditional,
    // whose own type is `symbol`: refused beside the alias, as once it is
    // fixed.
    let body = "interface P {\n  k: symbol;\n}\nfunction f(x: [S, P extends { k: infer U } ? U : never]): void {}";
    let source = program(&format!("{SYMBOL}{body}"));
    let found = located(&source);
    assert!(
        found.first() == Some(&alias_refusal())
            && found
                .iter()
                .any(|(at, _)| at == "[S, P extends { k: infer U } ? U : never]"),
        "{source}\n{found:#?}"
    );
}

#[test]
fn the_walks_that_ask_nothing_keep_their_answers() {
    // (Round 6's fix check.) Uses of a large value that reach no alias are
    // walked once for the whole lowering: a later use the alias roots is
    // still its, past many such uses.
    let mut members = String::new();
    for i in 0..20_000 {
        let _ = write!(members, "q{i}: 1, ");
    }
    let mut body = format!(
        "const s = 1 as unknown as S;\nconst t = s;\nconst sy = 1 as unknown as symbol;\nconst big = {{ {members}}};\n"
    );
    for i in 0..200 {
        let _ = writeln!(body, "const v{i} = [sy, big];");
    }
    body.push_str("const o = [t];");
    let source = program(&format!("{SYMBOL}{body}"));
    let found = located(&source);
    assert!(
        found.iter().all(|(at, _)| at != "[t]"),
        "{:#?}",
        found.last()
    );
}

#[test]
fn the_questions_asked_while_types_are_declared_leave_no_trace() {
    // (Round 1's rust review.) A use of an alias whose failure is left to
    // an alias of the component not built yet stays that alias's: `B` is
    // rooted at `A` (fix `A` and `B` lowers), and the question asked of
    // `A`'s parts while `A` is built changes nothing of `B`'s build.
    for body in [
        "type A = { b: B | symbol; n: number };\ntype B = { a: A; c: number };\nfunction f(x: B): void {}",
        "type A = Array<B> | symbol;\ntype B = { a: A; c: number }[];\nfunction f(x: B): void {}",
        "type A = { x: B | undefined } | symbol;\ntype B = { y: A | undefined; z: B | undefined };\nfunction f(x: B): void {}",
    ] {
        let source = program(body);
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(found[0].1.contains("the type `A`"), "{source}\n{found:#?}");
    }
    // Beside a refused alias `S`, `A` is `S`'s where no part of its own is
    // a `symbol` (the base's rule while the types are declared, D-610,
    // D-626), and `B` is `A`'s: `A` refused for its `symbol`, as once `S`
    // is fixed; `B` rooted at `A`.
    let source = program(&format!(
        "{SYMBOL}type A = {{ b: B; s: S }} | symbol;\ntype B = {{ a: A; n: number }};\nfunction f(x: B): void {{}}"
    ));
    let found = located(&source);
    assert!(
        found.len() == 2 && found[0] == alias_refusal() && found[1].0 == "{ b: B; s: S } | symbol",
        "{source}\n{found:#?}"
    );
    let source = program(&format!(
        "{SYMBOL}type A = {{ b: B; s: S }} | string;\ntype B = {{ a: A; n: number }};\nfunction f(x: B): void {{}}"
    ));
    assert_eq!(located(&source), [alias_refusal()], "{source}");
    // While they are declared, the walk roots a use at the alias where
    // every part is the alias's, asking nothing of the lowering: `typeof
    // s` of a cast to `S`, and an interface's member of it; a part not the
    // alias's is the base's rule's (`[S, number]` writes `S`).
    for body in [
        "const s = 1 as unknown as S;\ntype Q = typeof s;",
        "const s = 1 as unknown as S;\ninterface I {\n  k: typeof s;\n}",
        "interface I {\n  k: [S, number];\n}",
    ] {
        let source = program(&format!("{SYMBOL}{body}"));
        assert_eq!(located(&source), [alias_refusal()], "{source}");
    }
    // A member of the alias beside one of its own, once the types are
    // declared (a function's parameter), is refused for that part.
    rooted_at_alias_and_use(
        "const s = 1 as unknown as S;\nfunction f(x: [typeof s, symbol]): void {}",
        "[typeof s, symbol]",
        "[symbol, symbol]",
    );
}

#[test]
fn the_rooting_does_not_depend_on_the_order_of_the_statements() {
    // (Round 2's rust review.) A value's answer as a use and as a part of
    // another's are kept apart: either order gives the same refusals.
    let x = "1 as unknown as { k: S }[\"k\"]";
    let orders = [
        format!("const a = {x};\nconst h = (y: typeof a): void => {{}};"),
        format!("const h = (y: typeof a): void => {{}};\nconst a = {x};"),
        format!("const a = {x};\nfunction h(y: typeof a): void {{}}"),
    ];
    let found: Vec<_> = orders
        .iter()
        .map(|body| located(&program(&format!("{SYMBOL}{body}"))))
        .collect();
    // (Since INT-106 the indexed access of a literal key is its member's
    // type, the alias's: `{ k: number }["k"]` lowers once it is fixed.)
    for (body, found) in orders.iter().zip(&found) {
        assert_eq!(found, &[alias_refusal()], "{body}");
    }
}

#[test]
fn the_walks_guards_by_their_programs() {
    // (Round 1's rust review.) A part naming a refused declaration of the
    // script is that declaration's: `S | I` is rooted at both.
    let source = program(&format!(
        "{SYMBOL}interface I {{\n  k: symbol;\n}}\nfunction f(x: S | I): void {{}}"
    ));
    let found = located(&source);
    assert_eq!(found.len(), 2, "{source}\n{found:#?}");
    assert_eq!(found[0], alias_refusal());
    assert!(
        found[1].0 == "symbol" && found[1].1.contains("`symbol`"),
        "{found:#?}"
    );
    // A literal of a hole: the syntax gate's error at the hole (row
    // `array-holes`, PRF-001), which drops the lowering's refusal of the
    // literal (D-859), beside the alias's. (`typeof` of a qualified name
    // and a variable of a pattern are followed since INT-106.)
    let source = program(&format!(
        "{SYMBOL}const s = 1 as unknown as S;\nconst o = [s, , s];"
    ));
    let found = located(&source);
    assert_eq!(
        found,
        [
            (
                ",".to_string(),
                "Array literal holes are excluded from this language profile.".to_string()
            ),
            alias_refusal()
        ],
        "{source}"
    );
}

#[test]
fn a_type_of_no_lowering_whatever_its_parts_are_is_refused_too() {
    // (Round 1's behavior review.) An object type of a construct signature
    // or of a call signature beside members, a function type of a `this`
    // parameter: refused for themselves, in a type node and through a
    // value, as once the alias is fixed.
    for (body, at, ty) in [
        (
            "function f(x: { new (): object; a: S }): void {}",
            "{ new (): object; a: S }",
            "{ new (): object; a: symbol; }",
        ),
        (
            "function f(x: { (): number; a: S }): void {}",
            "{ (): number; a: S }",
            "{ (): number; a: symbol; }",
        ),
        // (Round 2's behavior review.) An accessor's type and a predicate's
        // asserted type are parts; a generic member the runtime calls itself
        // (D-339) makes the object type one of no lowering.
        (
            "function f(x: { a: S; get b(): symbol }): void {}",
            "{ a: S; get b(): symbol }",
            "{ a: symbol; readonly b: symbol; }",
        ),
        (
            "function f(x: { a: S; set b(v: symbol) }): void {}",
            "{ a: S; set b(v: symbol) }",
            "{ a: symbol; b: symbol; }",
        ),
        (
            "function f(x: (a: S, y: unknown) => y is symbol): void {}",
            "(a: S, y: unknown) => y is symbol",
            "(a: symbol, y: unknown) => y is symbol",
        ),
        (
            "function f(x: { a: S; toString<T>(): string }): void {}",
            "{ a: S; toString<T>(): string }",
            "{ a: symbol; toString<T>(): string; }",
        ),
        (
            "function f(x: { a: S; valueOf: <T>() => number }): void {}",
            "{ a: S; valueOf: <T>() => number }",
            "{ a: symbol; valueOf: <T>() => number; }",
        ),
        // (Behavior's fix check of round 2.) By the lowering's own
        // criterion of the checker's type: a quoted name, an alias of a
        // generic function type, an optional one, an index signature's.
        (
            "function f(x: { a: S; \"toString\"<T>(): string }): void {}",
            "{ a: S; \"toString\"<T>(): string }",
            "{ a: symbol; toString<T>(): string; }",
        ),
        (
            "type G = <T>() => string;\nfunction f(x: { a: S; toString: G }): void {}",
            "{ a: S; toString: G }",
            "{ a: symbol; toString: G; }",
        ),
        (
            "function f(x: { a: S; [k: string]: S | (<T>() => string) }): void {}",
            "{ a: S; [k: string]: S | (<T>() => string) }",
            "{ [k: string]: symbol | (<T>() => string); a: symbol; }",
        ),
        (
            "const v = [1 as unknown as { new (): object; a: S }];",
            "[1 as unknown as { new (): object; a: S }]",
            "{ new (): object; a: symbol; }[]",
        ),
    ] {
        rooted_at_alias_and_use(body, at, ty);
    }
}

#[test]
fn a_type_an_alias_builds_of_the_alias_is_the_aliases_where_written() {
    // (Round 1's behavior review.) An application of a generic alias is a
    // type the alias builds of its arguments: the alias's alone where the
    // use writes it, though an argument holds a part of its own that the
    // instance drops.
    for body in [
        "function f(x: Parameters<(y: S) => symbol>): void {}",
        "function f(x: Pick<{ a: S; b: symbol }, \"a\">): void {}",
        "function f(x: Omit<{ a: S; b: symbol }, \"b\">): void {}",
        "type F2<A, B> = A;\nfunction f(x: F2<S, symbol>): void {}",
        "function f(x: ReturnType<(y: symbol) => S>): void {}",
        "function g(): void {\n  const v = new Map<string, Omit<{ a: S; b: symbol }, \"b\">>();\n}",
    ] {
        rooted_at_alias(body);
    }
    // Met through a value, refused for itself too, as the base refused the
    // value: what the alias makes of the part is not the walk's to tell
    // (`F<S>` is `symbol` whatever `S` is).
    let source = program(&format!(
        "{SYMBOL}type F<T> = T extends number ? symbol : T;\nconst v = [1 as unknown as F<S>];"
    ));
    let found = located(&source);
    assert!(
        found.iter().any(|(at, _)| at == "[1 as unknown as F<S>]"),
        "{source}\n{found:#?}"
    );
}

#[test]
fn more_values_written_through_the_alias_are_the_aliases() {
    // (Round 1's behavior review.) A call of a signature a function type
    // declares, an `&&`, a parameter's default, a closure of written
    // types.
    for body in [
        "const a = 1 as unknown as S;\nconst mk: () => S = () => a;\nconst v = [mk()];",
        "const a = 1 as unknown as S;\nconst v = [a && a];",
        // (Round 6's rust review.) The other logical operators, a method
        // and a call signature an interface declares, a `!`.
        "const a = 1 as unknown as S;\nconst v = [a || a];",
        "const a = 1 as unknown as S;\nconst v = [a ?? a];",
        "interface I {\n  m(): S;\n}\nfunction g(i: I): void {\n  const v = [i.m()];\n}",
        "interface I {\n  (): S;\n}\nfunction g(i: I): void {\n  const v = [i()];\n}",
        "const s = 1 as unknown as S;\nconst v = [s!];",
        // (Round 6's fix check.) A function expression's and a method's
        // declared return type, a tagged template's.
        "const mk = function (): S {\n  return 1 as unknown as S;\n};\nconst v = [mk()];",
        "class C {\n  m(): S {\n    return 1 as unknown as S;\n  }\n}\nfunction g(c: C): void {\n  const v = [c.m()];\n}",
        "function tag(s: readonly string[]): S {\n  return 1 as unknown as S;\n}\nconst v = [tag`a`];",
        "const a = 1 as unknown as S;\nconst f = (x = a) => x;",
        "const o = { f: (): S => 1 as unknown as S };",
    ] {
        let source = program(&format!("{SYMBOL}{body}"));
        assert_eq!(located(&source), [alias_refusal()], "{source}");
    }
}

// ---------------------------------------------------------------------
// I-483: STC0036's argument check under TS2722
// ---------------------------------------------------------------------

const POSSIBLY_UNDEFINED: &str = "Cannot invoke an object which is possibly 'undefined'.";

#[test]
fn an_argument_of_a_call_of_a_callee_that_may_be_undefined_is_of_its_fixs_callee() {
    // The pin's TS2722 alone: the fix (`!`) calls the callee present, of
    // no union, and the argument check reads that callee.
    for (body, at) in [
        (
            "type H<T> = { at?: (i: T) => T };\nfunction g<T>(x: { h: H<T> } | undefined, t: T): T {\n  return (x?.h.at)(t);\n}",
            "(x?.h.at)",
        ),
        (
            "type H<T> = { at?: (i: T) => T };\nfunction g<T>(x: { h: H<T> } | undefined, t: T): T {\n  return ((x?.h.at))(t);\n}",
            "((x?.h.at))",
        ),
        (
            "type H<T> = { at?: (i: T) => T };\nfunction g<T>(x: { h: H<T> } | undefined, t: T): T {\n  return (x?.h.at satisfies ((i: T) => T) | undefined)(t);\n}",
            "(x?.h.at satisfies ((i: T) => T) | undefined)",
        ),
        (
            "function g<T>(f: ((i: T) => T) | undefined, t: T): T {\n  return f(t);\n}",
            "f",
        ),
    ] {
        let source = program(body);
        assert_eq!(
            located(&source),
            pairs(&[(at, POSSIBLY_UNDEFINED)]),
            "{source}"
        );
    }
    // A directive does not hide TS2722 (row `suppression-directives`): its
    // error covers the call, with the directive's warning.
    let source = program(
        "function g<T>(f: ((i: T) => T) | undefined, t: T): T {\n  // @ts-ignore\n  return f(t);\n}",
    );
    assert_eq!(
        located(&source),
        pairs(&[("f", POSSIBLY_UNDEFINED), ("// @ts-ignore", WARNING)]),
        "{source}"
    );
    // The fixed forms check and lower.
    for body in [
        "type H<T> = { at?: (i: T) => T };\nfunction g<T>(x: { h: H<T> } | undefined, t: T): T {\n  return (x?.h.at!)(t);\n}",
        "function g<T>(f: ((i: T) => T) | undefined, t: T): T {\n  return f!(t);\n}",
    ] {
        let source = program(body);
        assert_eq!(located(&source), [], "{source}");
    }
}

#[test]
fn an_argument_of_a_call_of_a_union_present_is_refused_beside_ts2722() {
    // The callee present is a union of function types still: the argument
    // check's refusal stays once the error is fixed.
    let refusal = not_lowered(
        "a value of the type `T`, which may hold a generic function, passed to a member of a union",
    );
    for (body, at) in [
        (
            "type H<T> = { at?: ((i: T) => T) | ((i: T, j?: number) => T) };\nfunction g<T>(x: { h: H<T> } | undefined, t: T): T {\n  return (x?.h.at)(t);\n}",
            Some("(x?.h.at)"),
        ),
        (
            "type H<T> = { at?: ((i: T) => T) | ((i: T, j?: number) => T) };\nfunction g<T>(x: { h: H<T> } | undefined, t: T): T {\n  return (x?.h.at!)(t);\n}",
            None,
        ),
        (
            "function g<T>(f: ((i: T) => T) | ((i: T, j?: number) => T) | undefined, t: T): T {\n  return f(t);\n}",
            Some("f"),
        ),
    ] {
        let source = program(body);
        let mut expected = Vec::new();
        if let Some(at) = at {
            expected.push((at, POSSIBLY_UNDEFINED));
        }
        expected.push(("t", refusal.as_str()));
        assert_eq!(located(&source), pairs(&expected), "{source}");
    }
}

// ---------------------------------------------------------------------
// I-514: the rule's error at a wrapper of a generic value
// ---------------------------------------------------------------------

#[test]
fn the_rules_error_at_a_spreads_cast_covers_what_is_inside() {
    // STC0036 alone, at the cast or the `satisfies` (one root).
    for body in [
        "const id = <T>(x: T): T => x;\nconst u: ((x: number) => number)[] = [...([id] as const)];",
        "const id = <T>(x: T): T => x;\nconst u: ((x: number) => number)[] = [...([id] satisfies readonly [<T>(x: T) => T])];",
    ] {
        let source = program(body);
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].1.contains("it holds the generic function type"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_wrapped_value_an_error_is_in_but_not_at_its_wrapper_is_refused_as_once_fixed() {
    // The error is inside the wrapped value, not at its `satisfies`: the array
    // of what it spreads holds a part of its own, for which the fixed program
    // refuses it.
    let written =
        |element: &str| format!("[...([{element}, 1 as unknown as symbol] satisfies unknown[])]");
    let source = program(&format!("const v = {};", written("nope")));
    assert_eq!(
        located(&source),
        pairs(&[
            ("nope", "Cannot find name 'nope'."),
            (&written("nope"), &not_lowered("the type `any[]`")),
        ])
    );
    let fixed = program(&format!("const v = {};", written("1")));
    assert_eq!(
        located(&fixed),
        pairs(&[(
            &written("1"),
            &not_lowered("the type `(number | symbol)[]`")
        )])
    );
}

// ---------------------------------------------------------------------
// I-519: a generic call whose arguments the pin checks again
// ---------------------------------------------------------------------

const EXCESS_W: &str =
    "Object literal may only specify known properties, and 'w' does not exist in type";

#[test]
fn a_generic_call_of_an_excess_property_is_the_checkers_error_alone() {
    // The pin infers the call's type arguments again from arguments it
    // checks again for its candidate: a call that matched no signature,
    // its placeholder; no record of another check is read (no internal
    // failure).
    let header = "function f<T extends { w?: number }>(o: { a?: (x: T) => void }, t: T): number {\n  return 2;\n}\n";
    for call in [
        "f({ w: 1 }, {})",
        "f({ w: 1 }, { w: 2 })",
        "f({ w: 1, a: (x: { w?: number }): void => {} }, {})",
        "f({ w: 1, a: (x) => {} }, {})",
        "f({ w: 1, a: function (x: { w?: number }): void {} }, {})",
        "f({ w: 1, a(x: { w?: number }): void {} }, {})",
        "f({ a: (x: { w?: number }): void => {}, w: 1 }, { w: 2 })",
    ] {
        let source = program(&format!(
            "{header}function g(): number {{\n  let n = 0;\n  return {call};\n}}"
        ));
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(found[0].1.starts_with(EXCESS_W), "{source}\n{found:#?}");
    }
    // A call of no type parameters (as before: no argument checked again).
    let source = program(
        "function h(o: { a?: number }, t: {}): number {\n  return 1;\n}\nfunction g(): number {\n  return h({ w: 1 }, {});\n}",
    );
    let found = located(&source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert!(found[0].1.starts_with(EXCESS_W), "{source}\n{found:#?}");
    // The fixed form lowers. (`t` at the constraint's own type: an
    // inferred `{}` fails it strictly, O-33, and the fallback aliases the
    // first argument, PRF-020, D-933 (9).)
    let source = program(&format!(
        "{header}function g(): number {{\n  let n = 0;\n  const t: {{ w?: number }} = {{}};\n  return f({{ a: (x: {{ w?: number }}): void => {{ n = 7; }} }}, t);\n}}"
    ));
    assert_eq!(located(&source), []);
}

// ---------------------------------------------------------------------
// I-521: an instantiation the checker instantiated nothing of
// ---------------------------------------------------------------------

#[test]
fn an_instantiation_under_a_directive_is_the_pins_error() {
    // An instantiation the checker instantiates nothing of (no signature
    // takes the arguments' count, or a bound's error) is the pin's error,
    // which a suppression directive does not hide (row
    // `suppression-directives`): the error covers it, with the directive's
    // warning, and no refusal beside it.
    let header = "interface Gen {\n  <T>(x: T): T;\n}\ninterface Bounded {\n  <T extends string>(x: T): T;\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction idString<T extends string>(x: T): T {\n  return x;\n}\nconst plain = (x: number): number => x;\nfunction take(v: {}): number {\n  return 1;\n}\n";
    let count = |ty: &str| {
        format!("Type '{ty}' has no signatures for which the type argument list is applicable.")
    };
    let bound = "Type 'number' does not satisfy the constraint 'string'.".to_string();
    for (body, at, error) in [
        (
            "function f(h: Gen): number {\n  // @ts-ignore\n  const k = h<number, string>;\n  return 0;\n}",
            "number, string",
            count("Gen"),
        ),
        (
            "function f(h: Bounded): number {\n  // @ts-ignore\n  const k = h<number>;\n  return k(\"ab\").length;\n}",
            "number",
            bound.clone(),
        ),
        (
            "function f<O extends { g: <T>(x: T) => T }, K extends keyof O>(o: O, k: K): number {\n  // @ts-ignore\n  const q = o[k]<number, string>;\n  return 0;\n}",
            "number, string",
            count("O[K]"),
        ),
        (
            "function f(): number {\n  // @ts-ignore\n  const k = id<number, string>;\n  return typeof k === \"function\" ? 1 : 2;\n}",
            "number, string",
            count("<T>(x: T) => T"),
        ),
        (
            "function f(): number {\n  // @ts-ignore\n  const k = idString<number>;\n  return k(\"abc\").length;\n}",
            "number",
            bound,
        ),
        (
            "function f(): number {\n  // @ts-ignore\n  return take(id<number, string>);\n}",
            "number, string",
            count("<T>(x: T) => T"),
        ),
        (
            "function f(): number {\n  // @ts-ignore\n  const k = plain<number>;\n  return 1;\n}",
            "number",
            count("(x: number) => number"),
        ),
        // (Round 1's behavior review.) Of a union.
        (
            "function f(h: Gen | undefined): number {\n  // @ts-ignore\n  const k = h<number, string>;\n  return 0;\n}",
            "number, string",
            count("Gen | undefined"),
        ),
        (
            "function f(h: Gen | number): number {\n  // @ts-ignore\n  const k = h<number, string>;\n  return 0;\n}",
            "number, string",
            count("number | Gen"),
        ),
    ] {
        let source = program(&format!("{header}{body}"));
        assert_eq!(
            located(&source),
            pairs(&[(at, &error), ("// @ts-ignore", WARNING)]),
            "{source}"
        );
    }
}

#[test]
fn an_instantiation_of_a_large_union_is_decided_in_bounded_time() {
    // (Round 3's rust review.) The operand's members are looked up, not
    // searched: a union of 16,000 function types instantiated under a
    // directive at 200 places.
    let mut union = String::from("((a: 0) => void)");
    for i in 1..16_000 {
        let _ = write!(union, " | ((a: {i}) => void)");
    }
    let mut body = format!("type U = {union};\nconst f = 1 as unknown as U;\n");
    for i in 0..200 {
        let _ = writeln!(body, "// @ts-ignore\nconst g{i} = f<number>;");
    }
    let source = program(&body);
    let started = Instant::now();
    let _ = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_search_steps_a_chain_of_wrappers_once() {
    // (Round 3's rust review.) A call of an unresolved name over a deep
    // chain of `satisfies`: the search under its placeholder steps the
    // chain once, in bounded time, with the checker's error alone.
    let mut value = String::from("nope");
    for _ in 0..3_000 {
        value.push_str(" satisfies unknown");
    }
    let source = program(&format!(
        "function g(): void {{\n  undefinedFn({value});\n}}"
    ));
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("cannot lower")),
        "{found:#?}"
    );
}

#[test]
fn an_instantiation_the_checker_reports_or_instantiates_is_not_its_value() {
    // The error shown: the checker's alone (its placeholder).
    let source = program(
        "function id<T>(x: T): T {\n  return x;\n}\nfunction f(): number {\n  const k = id<number, string>;\n  return 0;\n}",
    );
    assert_eq!(
        located(&source),
        pairs(&[(
            "number, string",
            "Type '<T>(x: T) => T' has no signatures for which the type argument list is applicable."
        )])
    );
    // An instance of the members beside the signature none takes the
    // count of: the pin's error, which a suppression directive does not
    // hide (row `suppression-directives`) and which covers it, with the
    // directive's warning; beside O-46's error at the interface (PRF-013).
    let source = program(
        "interface Tagged {\n  <T>(x: T): T;\n  tag: number;\n}\nfunction f(h: Tagged): number {\n  // @ts-ignore\n  const k = h<number, string>;\n  return 0;\n}",
    );
    let mut found = typecheck_to_typed_ast(&source, FILE).1;
    let callable = found
        .iter()
        .position(|diagnostic| diagnostic.message == "Interfaces with a call signature and fields are excluded from this language profile.");
    found.remove(callable.expect("O-46's error"));
    assert_eq!(
        found
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        [
            "Type 'Tagged' has no signatures for which the type argument list is applicable.",
            WARNING
        ],
        "{source}\n{found:#?}"
    );
}
