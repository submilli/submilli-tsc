//! The derived `any`s, composite shapes and contextual parameters' links
//! left of INT-108 and INT-112 (INT-115, D-1461 to D-1463; I-548, I-551's
//! first form): what a program with an error, or with a refused alias,
//! refuses is what it refuses once fixed. Each case is a body held to its
//! stated places in both: beside `const f = (x) => x;` (TS7006) and its
//! fixed form (`(x: number) => x`), or `type S = symbol;` and its fixed
//! form (`type S = number;`). In a body, `$X` is the type the error or the
//! alias decides, `$V` a value of it, `$Y` a `symbol` cast, `$R` a use of
//! no lowering (a `symbol[]`'s length) whose place is `[$Y]`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);
const SYM: &str = "(1 as unknown as symbol)";
const ROW: &str = "[(1 as unknown as symbol)]";

/// What decides the types of a body.
#[derive(Clone, Copy, Debug)]
enum Beside {
    /// `const f = (x) => x;`, TypeScript's TS7006.
    Error,
    /// `type S = symbol;`, a refused alias.
    Alias,
}

impl Beside {
    /// The declaration, as it is and once fixed.
    fn declarations(self) -> [&'static str; 2] {
        match self {
            Beside::Error => ["const f = (x) => x;", "const f = (x: number) => x;"],
            Beside::Alias => ["type S = symbol;", "type S = number;"],
        }
    }

    fn write(self, body: &str) -> String {
        let (ty, value) = match self {
            Beside::Error => ("ReturnType<typeof f>", "f(1)"),
            Beside::Alias => ("S", "(1 as unknown as S)"),
        };
        body.replace("$X", ty)
            .replace("$V", value)
            .replace("$R", &format!("{ROW}.length"))
            .replace("$Y", SYM)
    }
}

/// The places (source texts) of the lowering's refusals of `source`,
/// sorted, but the refused alias's own; no diagnostic of it an internal
/// failure.
fn refused(source: &str) -> Vec<String> {
    let found = typecheck_to_typed_ast(source, FILE).1;
    let mut places = Vec::new();
    for diagnostic in &found {
        assert!(
            !diagnostic.message.contains("internal compiler failure"),
            "{source}\n{found:#?}"
        );
        if diagnostic.message.starts_with("this compiler cannot lower")
            || diagnostic.message.contains("cannot be checked at run time")
        {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            if !source[..start].ends_with("type S = ") {
                places.push(source[start..end].to_string());
            }
        }
    }
    places.sort();
    places
}

/// Asserts that `body` refuses the places `stated` beside `beside`, and
/// once that is fixed.
fn refuses_beside(beside: Beside, body: &str, stated: &[&str]) {
    let body = beside.write(body);
    let mut stated: Vec<String> = stated.iter().map(|place| beside.write(place)).collect();
    stated.sort();
    for declaration in beside.declarations() {
        let source = format!("{declaration}\n{body}\nfunction main(): void {{}}\n");
        assert_eq!(refused(&source), stated, "{source}");
    }
}

/// [`refuses_beside`] the error and the alias.
fn refuses(body: &str, stated: &[&str]) {
    for beside in [Beside::Error, Beside::Alias] {
        refuses_beside(beside, body, stated);
    }
}

fn lowers(body: &str) {
    refuses(body, &[]);
}

#[test]
fn a_covered_closure_that_makes_the_calls_type_refuses_the_call_no_more() {
    // (`map` of a derived `e` returns a `symbol`: the closure's own
    // refusal, not `symbol[]`'s at the call too.)
    for call in [
        "const r = a.map((e) => $Y);",
        "a.map((e) => $Y);",
        "const r = a.map((e) => $Y).length;",
    ] {
        refuses_beside(
            Beside::Error,
            &format!("const a = [$V];\n{call}"),
            &["(e) => $Y"],
        );
    }
    refuses_beside(
        Beside::Error,
        "const a = [$V];\nconst r = a.map((e) => { return $Y; });",
        &["(e) => { return $Y; }"],
    );
    let generic = "function k<T, U>(x: T, cb: (t: T) => U, n: number): U { return cb(x); }";
    // (The call stops there, as the fixed program's does: the argument
    // after it is not asked.)
    refuses_beside(
        Beside::Error,
        &format!("{generic}\nconst r = k($V, (e) => $Y, $R);"),
        &["(e) => $Y"],
    );
    // A closure of no refusal of its own hides nothing beside it.
    refuses(
        &format!("{generic}\nconst r = k($V, (e) => 1, $R);"),
        &["[$Y]"],
    );
}

#[test]
fn a_call_of_a_covered_function_hides_no_argument() {
    refuses(
        "function k(cb: (t: $X) => number, n: number): number { return 1; }\nk((t) => 1, $R);",
        &["[$Y]"],
    );
    refuses(
        "function k(cb: (y: number, z: $X) => number): number { return 1; }\n\
         k((y, z) => { const q = [$Y]; return 1; });",
        &["[$Y]"],
    );
    // An argument's own refusal, and one of a later statement's call.
    refuses(
        "function k(v: unknown, w: $X): number { return 1; }\nk($Y, $V);\nk($R, $V);",
        &["1 as unknown as symbol", "[$Y]"],
    );
    // An argument's own, given to a parameter that writes `any`, whose fix
    // refuses it as well (I-761).
    refuses(
        "function k(v: any, w: $X): number { return 1; }\nk($Y, $V);",
        &["1 as unknown as symbol"],
    );
    // A type parameter's bound or default that does is no argument's.
    refuses(
        "function k<T extends readonly any[]>(v: T, w: $X, n: number): number { return 1; }\n\
         k([1], $V, $R);",
        &["[$Y]"],
    );
}

#[test]
fn an_assignment_to_a_variable_of_a_covered_type_is_searched() {
    let declared = "let h: (t: $X, u: number) => unknown = () => 1;";
    refuses(&format!("{declared}\nh = (t, u) => $R;"), &["[$Y]"]);
    refuses("let h: $X = $V;\nh = $R;", &["[$Y]"]);
    // One refused for itself stops at its declaration.
    refuses(
        "let h: [$X, ...symbol[]] = null!;\nh = [$V, $Y];",
        &["[$X, ...symbol[]]"],
    );
}

#[test]
fn a_checked_cast_to_a_function_beside_a_covered_part_is_refused() {
    for target in [
        "((y: number) => void) & { p: $X }",
        "(<T>(x: T) => T) & { p: $X }",
        "((y: $X) => void) & { p: number }",
        "(y: number) => $X",
        "{ p: $X; m: (y: number) => void }",
        "((y: $X) => void)[]",
        "{ p: $X } | ((y: number) => void)",
        "[$X, (y: number) => void]",
        "{ q: { m: (y: number) => void; p: $X } }",
    ] {
        let cast = format!("1 as unknown as {target}");
        refuses(&format!("const v = {cast};"), &[&cast]);
        // As an argument it stops the call.
        refuses(
            &format!("function k(x: unknown, n: number): void {{}}\nk({cast}, $R);"),
            &[&cast],
        );
    }
    // A cast TypeScript proves is no checked one, nor is one of data.
    lowers("const g = (y: number): $X => $V;\nconst v = g as (y: number) => $X;");
    lowers("const v = 1 as unknown as { p: $X };");
    lowers("const v = 1 as unknown as $X[];");
    lowers("const v = 1 as unknown as Map<string, $X>;");
    // The type a `satisfies` writes is tested by nothing.
    lowers(
        "const v = { p: $V, m: (y: number) => {} } satisfies { p: $X; m: (y: number) => void };",
    );
}

#[test]
fn a_shape_of_no_lowering_under_a_built_type_stays_refused() {
    let boxed = "interface Box<T> { t: T }\n";
    for shape in [
        "Array<new () => $X>",
        "readonly [number, ...$X[]]",
        "Readonly<[number, ...$X[]]>",
        "readonly (new () => $X)[]",
        "Box<new () => $X>",
        "Box<Box<new () => $X>>",
        "Box<{ a: $X; s: symbol }>",
        "Parameters<(z: new () => $X) => number>",
    ] {
        let cast = format!("1 as unknown as {shape}");
        refuses(&format!("{boxed}const v = {cast};"), &[&cast]);
        refuses(
            &format!("{boxed}function g(v: {shape}): void {{}}"),
            &[shape],
        );
    }
    // What the type built keeps nothing of refuses nothing.
    for shape in [
        "ReturnType<(z: symbol) => $X>",
        "Pick<{ a: $X; s: symbol }, 'a'>",
        "Omit<{ a: $X; s: symbol }, 's'>",
        "{ a: $X; s: symbol }['a']",
        "Box<$X>",
        "Partial<{ a: $X }>",
        "Parameters<(z: { a: $X }) => symbol>",
    ] {
        lowers(&format!("{boxed}function g(v: {shape}): void {{}}"));
    }
    // A cast's written type, its parameters with it.
    for shape in [
        "Parameters<(z: $X) => number>",
        "Parameters<(z: [number, $X]) => number>",
        "Parameters<(z: $X[]) => number>",
    ] {
        lowers(&format!("const v = 1 as unknown as {shape};"));
    }
}

#[test]
fn a_scripts_conditional_alias_tells_no_part_kept() {
    // (Which branch the fixed program takes is not known beside the error:
    // `{ a: number; … }` is no `{ a: string }`.)
    refuses_beside(
        Beside::Error,
        "type M<T> = T extends { a: string } ? T : never;\n\
         const v = 1 as unknown as M<{ a: $X; s: symbol }>;",
        &[],
    );
}

#[test]
fn the_type_of_an_assignment_is_its_values() {
    for body in [
        "let c: { a: $X } = null!;\nlet a: $X = $V;\n({ a } = c);",
        "let c: { a: $X } = null!;\nlet o: { a: unknown } = c;\n(o = c);",
        "let c: { a: $X } = null!;\nlet o: { a: unknown } = c;\nconst p = (1, (o = c));",
        "function k(): { a: $X } { return null!; }\nlet a: $X = $V;\n({ a } = k());",
        "function k(c: { a: $X }) { let o: { a: unknown } = c; (o = c); }",
    ] {
        lowers(body);
    }
    // One of a part of its own is refused.
    refuses_beside(
        Beside::Error,
        "function k(): [$X, ...symbol[]] { return null!; }",
        &["[$X, ...symbol[]]"],
    );
}

#[test]
fn a_bound_that_writes_any_hides_no_refusal_of_a_use() {
    // (Row `any-ban`'s error is in the bound or the default, no part of
    // what the alias or the class declares.)
    for (declared, used) in [
        ("type G<A extends any[]> = { a: A };", "G<[1]>"),
        ("type G<A = any> = { a: number };", "G"),
        ("interface G<A extends any[]> { a: A }", "G<[1]>"),
        ("class G<A extends any[]> { a!: A; }", "G<[1]>"),
    ] {
        let conditional = format!("T extends 0 ? symbol : {used}");
        lowers_but(
            &format!("{declared}\ntype T1<T> = {conditional};"),
            &[&conditional],
        );
    }
}

/// Asserts that the program of `body` alone refuses the places `stated`.
fn lowers_but(body: &str, stated: &[&str]) {
    let source = format!("{body}\nfunction main(): void {{}}\n");
    assert_eq!(refused(&source), stated, "{source}");
}

#[test]
fn a_calls_written_type_arguments_are_refused_for_their_own_shapes() {
    let id = "function id<T>(x: unknown): T { return null!; }\n";
    for argument in [
        "new () => $X",
        "[number, ...$X[]]",
        "{ a: $X; s: symbol }",
        "Array<new () => $X>",
    ] {
        let call = format!("id<{argument}>(1)");
        refuses(&format!("{id}const v = {call};"), &[&call]);
    }
    lowers(&format!("{id}const v = id<{{ a: $X }}>(1);"));
    // Of a type of its own, the call is refused all the same, and what
    // holds it for nothing.
    let count = "function count<T>(x: unknown): number { return 1; }\n";
    refuses(
        &format!("{count}const o = {{ n: count<new () => $X>(1), a: $V }};"),
        &["count<new () => $X>(1)"],
    );
    // A `new`'s, in a literal.
    refuses(
        "class N<T> { n = 1; }\nconst o = { n: new N<new () => $X>().n, a: $V };",
        &["new N<new () => $X>()"],
    );
    // A literal that holds the call, whose member another holds.
    refuses(
        &format!("{id}const o = {{ n: [id<new () => $X>(1)].length, a: $V }};"),
        &["[id<new () => $X>(1)]"],
    );
}

#[test]
fn a_bound_and_a_heritage_of_no_lowering_stay_refused() {
    refuses(
        "function g<T extends [number, ...$X[]]>(v: T): void {}",
        &["[number, ...$X[]]"],
    );
    refuses(
        "interface Box<T> { t: T }\ninterface E extends Box<new () => $X> { e: number }",
        &["Box<new () => $X>"],
    );
    lowers("interface Box<T> { t: T }\ninterface E extends Box<$X> { e: number }");
    refuses(
        "class Box<T> { t!: T }\nclass E extends Box<new () => $X> { e = 1; }",
        &["Box<new () => $X>"],
    );
}

#[test]
fn a_literal_a_member_is_read_of_is_refused_for_itself() {
    refuses("const o = { n: [$V, $Y].length, a: $V };", &["[$V, $Y]"]);
    refuses(
        "const o = { n: { s: $Y, x: $V, l: 1 }.l, a: $V };",
        &["{ s: $Y, x: $V, l: 1 }"],
    );
    lowers("const o = { n: [$V, 1].length, a: $V };");
}

#[test]
fn a_mixed_value_read_for_a_clean_part_makes_no_use_mixed() {
    let constructor = "function g(v: new () => number): number { return 1; }\n";
    refuses_beside(
        Beside::Error,
        &format!("{constructor}function h(v: [ReturnType<typeof g>, $X]): void {{}}"),
        &["new () => number"],
    );
    // The part of its own of the same declaration still does.
    refuses_beside(
        Beside::Error,
        &format!("{constructor}function h(v: [Parameters<typeof g>[0], $X]): void {{}}"),
        &["new () => number", "[Parameters<typeof g>[0], $X]"],
    );
    refuses_beside(
        Beside::Error,
        "const c: [number, ...number[]] = [1];\nconst o = { n: c[0], a: $V };",
        &["[number, ...number[]]"],
    );
}

#[test]
fn a_closures_parameter_is_of_the_context_written_around_it() {
    let (ty, y) = (
        "(t: $X, u: number) => number",
        "{ const q = [$Y]; return 1; }",
    );
    let id = "function id<T>(x: T): T { return x; }\n";
    let contexts = [
        (format!("const h: {ty} = "), ";".to_string()),
        (format!("let h: {ty} = (t, u) => 1;\nh = "), ";".to_string()),
        (format!("function g(): {ty} {{ return "), "; }".to_string()),
        (format!("const g = (): {ty} => "), ";".to_string()),
        (
            format!("const h: {{ m: {ty} }} = {{ m: "),
            " };".to_string(),
        ),
        (format!("const h: ({ty})[] = ["), "];".to_string()),
        (
            format!("const h: {ty} = 1 > 0 ? "),
            " : (t, u) => 1;".to_string(),
        ),
        (
            format!("const g: ({ty}) | undefined = undefined;\nconst h: {ty} = g ?? "),
            ";".to_string(),
        ),
        (format!("class K {{ h: {ty} = "), "; }".to_string()),
        (format!("{id}const h: {ty} = id("), ");".to_string()),
        (format!("{id}const h: {ty} = id(id("), "));".to_string()),
        (
            format!("{id}const h: {{ m: {ty} }} = id({{ m: id("),
            ") });".to_string(),
        ),
        (
            format!("function k(h: {ty}): void {{}}\nk("),
            ");".to_string(),
        ),
        (
            "type G<T> = (t: T, u: number) => number;\nfunction k(h: G<$X>): void {}\nk("
                .to_string(),
            ");".to_string(),
        ),
        ("const h = (".to_string(), format!(") satisfies {ty};")),
        ("const h = (".to_string(), format!(") as {ty};")),
    ];
    for (before, after) in contexts {
        for closure in ["(t, u) =>", "(t) =>", "function (t)"] {
            refuses(&format!("{before}({closure} {y}){after}"), &["[$Y]"]);
            lowers(&format!(
                "{before}({closure} {{ const q = [t]; return 1; }}){after}"
            ));
            lowers(&format!("{before}({closure} {{ return 1; }}){after}"));
        }
    }
}

#[test]
fn a_generic_closure_is_of_its_contexts_type_parameters() {
    refuses(
        "const h: <T>(y: T, z: $X) => T = (y, z) => { const q = [$Y]; return y; };",
        &["[$Y]"],
    );
    lowers("const h: <T>(y: T, z: $X) => T = (y, z) => y;");
}

#[test]
fn a_contextual_parameter_of_a_shape_of_its_own_stays_refused() {
    // (`t` is of a constructor beside the error's part: the annotation's
    // refusal, which `t` holds too.)
    refuses(
        "const h: (t: { a: $X; c: new () => number }) => number = (t) => 1;",
        &["(t: { a: $X; c: new () => number }) => number"],
    );
}

#[test]
fn a_closure_after_a_spread_is_of_its_declared_parameter() {
    let k = "function k<T>(a: T, b: T, cb: (t: T) => void): void {}\nconst v = $V;\n";
    lowers(&format!(
        "{k}k(...([v, v] as const), (t) => {{ const z = [t]; }});"
    ));
    refuses(
        &format!("{k}k(...([v, v] as const), (t) => {{ const z = [$Y]; }});"),
        &["[$Y]"],
    );
    let written = "function k(a: number, b: number, cb: (t: $X) => void): void {}\n";
    refuses(
        &format!("{written}k(...([1, 2] as const), (t) => {{ const z = [$Y]; }});"),
        &["[$Y]"],
    );
}

#[test]
fn reads_of_a_covered_this_parameter_are_no_refusals_of_their_own() {
    // (The parameter alone, as once the error is fixed: `this` in the body
    // is no `this` outside a class.)
    for beside in [Beside::Error, Beside::Alias] {
        let body = beside.write(
            "function g(this: { a: $X }, y: number) { const q = [this.a, this]; return this; }",
        );
        for declaration in beside.declarations() {
            let source = format!("{declaration}\n{body}\nfunction main(): void {{}}\n");
            let found = typecheck_to_typed_ast(&source, FILE).1;
            let of_this: Vec<&str> = found
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .filter(|message| message.contains("`this`"))
                .collect();
            assert_eq!(of_this.len(), 1, "{source}\n{found:#?}");
            assert!(
                of_this[0].starts_with("a `this` parameter is not supported"),
                "{of_this:#?}"
            );
            assert_eq!(refused(&source), Vec::<String>::new(), "{source}");
        }
    }
}

#[test]
fn a_default_of_any_an_argument_infers_is_not_the_parameters() {
    let source = |f: &str, body: &str| {
        format!(
            "const f = {f};\nfunction k<T = any>(x: T, cb: (t: T) => void): void {{}}\n{body}\n\
             function main(): void {{}}\n"
        )
    };
    for f in ["(x) => x", "(x: number) => x"] {
        let inferred = source(f, "k(f(1), (t) => { const z = [t]; });");
        assert_eq!(refused(&inferred), Vec::<String>::new(), "{inferred}");
        let kept = source(
            f,
            &Beside::Error.write("k(f(1), (t) => { const z = [$Y]; });"),
        );
        assert_eq!(refused(&kept), [ROW], "{kept}");
    }
}

/// Asserts that `body` refuses `count` places beside the error and the
/// alias, each within a bound a walk that grows faster than the source
/// passes.
fn bounded(body: &str, count: usize) {
    for beside in [Beside::Error, Beside::Alias] {
        let source = format!(
            "{}\n{}\nfunction main(): void {{}}\n",
            beside.declarations()[0],
            beside.write(body)
        );
        let started = Instant::now();
        assert_eq!(refused(&source).len(), count, "{beside:?}");
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(20), "{beside:?}: {elapsed:?}");
    }
}

#[test]
fn many_contexts_and_written_types_are_linked_in_bounded_time() {
    let (mut types, mut values, mut casts, mut calls) =
        (String::new(), String::new(), String::new(), String::new());
    for index in 0..4_000 {
        write!(types, "m{index}: (t: $X) => number; ").unwrap();
        write!(values, "m{index}: (t) => 1, ").unwrap();
    }
    bounded(&format!("const o: {{ {types}}} = {{ {values}}};"), 0);
    for index in 0..1_000 {
        writeln!(
            casts,
            "const v{index} = 1 as unknown as (() => void) & {{ p{index}: $X }};"
        )
        .unwrap();
        writeln!(
            calls,
            "const v{index} = id<{{ a{index}: $X; s: symbol }}>(1);"
        )
        .unwrap();
    }
    bounded(&casts, 1_000);
    bounded(
        &format!("function id<T>(x: unknown): T {{ return null!; }}\n{calls}"),
        1_000,
    );
    let nested = |open: &str, inner: &str, close: &str| {
        format!("{}{inner}{}", open.repeat(200), close.repeat(200))
    };
    bounded(
        &format!(
            "function id<T>(x: T): T {{ return x; }}\nconst h: (t: $X) => number = {};",
            nested("id(", "(t) => 1", ")")
        ),
        0,
    );
    bounded(
        &format!(
            "interface Box<T> {{ t: T }}\nconst v = 1 as unknown as {};",
            nested("Box<", "new () => $X", ">")
        ),
        1,
    );
    bounded(
        &format!("const o = {};", nested("[", "$Y, $V", "].length")),
        1,
    );
}

const HELPERS: &str = "function n(x: unknown): number { return 1; }\n\
    function mk<T>(x: unknown): T { return null!; }\n\
    class N<T> { t!: T; }\n";

#[test]
fn a_statement_refused_for_a_declarator_declares_no_name() {
    for body in [
        "let a: $X = $V, b = $R;\na = $R;",
        "function m() { let a: $X = $V, b = $R; a = $R; return a; }",
        "const a: (n: number) => $X = (n) => $V, b = $R;\na($R);",
        "let b = 1, a: $X = $V, c = $R;\na = $R;",
    ] {
        refuses(body, &["[$Y]"]);
    }
    // One of no refusal declares each.
    refuses("let a: $X = $V, b = 1;\na = $R;", &["[$Y]"]);
}

#[test]
fn a_literal_a_method_is_called_on_is_a_part_by_the_calls_type() {
    // (Beside a refused alias the literal is refused whole still, I-2217.)
    for call in ["map((x) => 1)", "indexOf(null!)", "map((x) => 1).length"] {
        refuses_beside(
            Beside::Error,
            &format!("const p = {{ n: [$Y].{call}, v: $V }};"),
            &["[$Y]"],
        );
    }
    refuses_beside(
        Beside::Error,
        "const p = { n: [$Y].map((x) => ({ a: $V })), v: 1 };",
        &["[$Y]"],
    );
    // What the call keeps of it is a part.
    let kept = "{ n: [{ a: $Y }].map((x) => x), v: $V }";
    refuses(&format!("const p = {kept};"), &[kept]);
}

#[test]
fn a_part_of_an_argument_makes_nothing_around_the_call_mixed() {
    for (body, stated) in [
        (
            "const w = [n(1 as unknown as new () => number), $V];",
            "1 as unknown as new () => number",
        ),
        (
            "const w = [n(1 as unknown as [number, ...number[]]), $V];",
            "1 as unknown as [number, ...number[]]",
        ),
        (
            "const w = { a: n(1 as unknown as { a: symbol }), b: $V };",
            "1 as unknown as { a: symbol }",
        ),
    ] {
        refuses(&format!("{HELPERS}{body}"), &[stated]);
    }
    // The argument itself is refused where it is a literal.
    let literal = "[mk<{ a: $X; s: symbol }>(1)]";
    refuses(
        &format!("{HELPERS}let x: unknown;\nx = {literal};"),
        &[literal],
    );
    refuses(&format!("{HELPERS}n({literal});"), &[literal]);
}

#[test]
fn an_error_that_decides_no_built_type_covers_none() {
    let built = "ReturnType<(z: $X) => symbol>";
    refuses(&format!("let v: {built};"), &[built]);
    refuses(
        &format!("{HELPERS}const v = mk<{built}>(1);"),
        &["mk<ReturnType<(z: $X) => symbol>>(1)"],
    );
    refuses(
        &format!("{HELPERS}const v = new N<{built}>();"),
        &["new N<ReturnType<(z: $X) => symbol>>()"],
    );
    // Under an operator, or a name of one, the error may have made it.
    for decided in [
        "let v: Array<keyof $X>;",
        "type K<T> = keyof T;\nlet v: Array<K<$X>>;",
        "function g(z: $X): keyof $X { return null!; }\nlet v: ReturnType<typeof g>;",
        "interface I { k: keyof $X }\nlet v: Array<I>;",
    ] {
        refuses_beside(Beside::Error, decided, &[]);
    }
}

#[test]
fn a_call_whose_callback_returns_a_part_of_an_argument_is_of_it() {
    let tk = "function tk<T, U>(x: T, cb: (t: T) => U): U { return cb(x); }\n";
    let call = "tk({ a: $V, b: $Y }, (p) => p)";
    refuses(&format!("{tk}const w = [{call}];"), &[&format!("[{call}]")]);
    let around = format!("{{ ...{{ a: {call} }}, b: 1 }}");
    refuses(&format!("{tk}const w = {around};"), &[&around]);
    // Of one that returns none of it, the argument's alone (beside a
    // refused alias the literal around it still, I-2217).
    refuses_beside(
        Beside::Error,
        &format!("{tk}const w = [tk({{ a: $V, b: $Y }}, (p) => p.a)];"),
        &["{ a: $V, b: $Y }"],
    );
    // A `keyof` of the error's `any` is of a `symbol` the error made.
    let keyed = "function k<T, U>(x: T, cb: (t: T) => U): U { return cb(x); }\n";
    lowers(&format!(
        "{keyed}const w = [k($V, (p) => null! as keyof $X)];"
    ));
}

#[test]
fn a_banned_function_type_covers_what_is_built_of_it() {
    // (Its ban, one more error, leaves the type `Function`, no `any`.)
    for body in [
        "function g(c: Function, d: typeof c): void {}",
        "function g(c: Function, d: () => object, e: typeof c | typeof d): void {}",
        "function g(c: Function): Function { return c; }\nlet v: Array<ReturnType<typeof g>>;",
        "function g(z: $X, c: Function): Function { return c; }\nlet v: ReturnType<typeof g>[];",
    ] {
        lowers(body);
    }
}

#[test]
fn a_literal_read_in_a_condition_is_covered_by_its_own_errors() {
    for body in [
        "const v = [[1].map((n) => $V)].length > 0 ? 'a' : 'b';",
        "function id<T>(x: T): T { return x; }\nconst v = [id($V)].length ? 1 : 2;",
        "function u<T>(x: () => T): T { return x(); }\nconst v = [u(() => $V)][0] ? 1 : 2;",
    ] {
        lowers(body);
    }
    refuses("const v = [$V, $Y].length > 0 ? 'a' : 'b';", &["[$V, $Y]"]);
}

#[test]
fn a_spread_literals_elements_are_the_literals() {
    for literal in [
        "[...[1 as unknown as [$X, symbol]], 1]",
        "[...[1 as unknown as { b: symbol }], $V]",
        "[...[$Y], $V]",
    ] {
        refuses(&format!("const v = {literal};"), &[literal]);
    }
}

#[test]
fn a_parameter_beside_a_covered_one_is_the_alias_s() {
    let covered = "const b = (x) => x;\n";
    let body = "{ const q = [$Y]; }";
    for source in [
        format!("{covered}const h: (t: ReturnType<typeof b>, r: S) => void = (t, r) => {body};"),
        format!("{covered}const h: (r: S, t: ReturnType<typeof b>) => void = (r, t) => {body};"),
        format!("const h: (a: number) => (t: S) => void = (a) => (t) => {body};"),
        format!("let h: ((t: S) => void) | undefined;\nh ??= (t) => {body};"),
        format!("let h: ((t: S) => void) | undefined;\nh ||= (t) => {body};"),
    ] {
        refuses_beside(Beside::Alias, &source, &["[$Y]"]);
    }
    lowers_beside_alias("const h: (n: number, t: S) => void = (...a) => { const z = [a]; };");
}

fn lowers_beside_alias(body: &str) {
    refuses_beside(Beside::Alias, body, &[]);
}

#[test]
fn a_cast_whose_operand_holds_an_error_is_that_operands() {
    // (The error stays once the other is fixed: so does the silence.)
    let q = "function q(n: number): unknown { return n; }\n";
    for body in [
        "const v = nope as unknown as { m: (y: number) => void; p: $X };",
        "const v = nope as unknown as ((y: number) => void) & { p: $X };",
        &format!("{q}const v = q('s') as {{ m: (y: number) => void; p: $X }};"),
    ] {
        lowers(body);
    }
    // One elsewhere is not the operand's.
    let cast = "1 as unknown as { m: (y: number) => void; p: $X }";
    refuses(&format!("const v = {cast};\nnope;"), &[cast]);
}

#[test]
fn a_function_type_query_under_return_type_is_of_the_result_alone() {
    let g = "function g(v: symbol[]): $X { return null!; }\n";
    for body in [
        "interface Box<T> { t: T }\ninterface I extends Box<ReturnType<typeof g>> { e: number }",
        "interface Box<T> { t: T }\nlet w: Box<ReturnType<typeof g>>;",
        "let w: ReturnType<(typeof g)>[];",
        "const w = 1 as unknown as { a: ReturnType<typeof g> };",
    ] {
        refuses(&format!("{g}{body}"), &["symbol[]"]);
    }
    // Its result's own shape is what the query is of, and its parameters'
    // is what `Parameters` is.
    refuses(
        "function g(v: number): { a: $X; s: symbol } { return null!; }\nlet w: ReturnType<typeof g>[];",
        &["{ a: $X; s: symbol }", "ReturnType<typeof g>[]"],
    );
    refuses(
        &format!("{g}let w: Parameters<typeof g>[];"),
        &["symbol[]", "Parameters<typeof g>[]"],
    );
}

#[test]
fn a_part_an_operator_takes_no_part_of_refuses_nothing() {
    for lowered in [
        "Parameters<(p: { a: $X }[], q: symbol | $X) => void>[0]",
        "{ a: symbol | $X; b: $X }['b']",
        "[symbol | $X, $X][1]",
        "ReturnType<(z: symbol | $X) => $X>",
        "ReturnType<(z: symbol | $X) => { a: $X }>",
    ] {
        lowers(&format!("const w = 1 as unknown as {lowered};"));
    }
    for refused in [
        "Parameters<(p: { a: $X }[], q: symbol | $X) => void>[1]",
        "{ a: symbol | $X; b: $X }['a']",
        "Array<symbol | $X>",
        "Parameters<(p: number, q: symbol | $X) => void>",
    ] {
        let cast = format!("1 as unknown as {refused}");
        refuses(&format!("const w = {cast};"), &[&cast]);
    }
}

#[test]
fn a_closure_refused_past_a_covered_part_is_searched_no_further() {
    refuses_beside(
        Beside::Error,
        "const a = [$V];\na.map((e): symbol => { const c = class {}; return $Y; });",
        &["symbol"],
    );
    refuses_beside(
        Beside::Error,
        "const a = [$V];\nconst h = a.map((e) => [$Y, class {}]);",
        &["(e) => [$Y, class {}]"],
    );
}

#[test]
fn a_closure_called_where_it_is_written_is_of_its_arguments() {
    refuses("((a, b) => { const w = [$Y]; })(1, $V);", &["[$Y]"]);
    refuses(
        "((a, b) => { const w = [a]; const u = [$Y]; })(1, $V);",
        &["[$Y]"],
    );
    refuses(
        "((...b) => { const w = [b]; const u = [$Y]; })(1, $V);",
        &["[$Y]"],
    );
}

#[test]
fn a_chain_past_the_call_is_of_the_calls_type() {
    for body in [
        "const v = { r: [$Y].map((b) => $V)[0], v: 1 };",
        "const v = [[$Y].map((b) => ({ a: $V }))[0].a];",
        "const v = [([$Y].map((b) => $V))];",
        "const v = [[$Y].map((b) => $V)!];",
        "const v = () => [[$Y].map((b) => $V)[0]];",
    ] {
        refuses_beside(Beside::Error, body, &["[$Y]"]);
    }
}

#[test]
fn a_refusal_in_a_block_refuses_no_declarator_around_it() {
    let alias = |body: &str, stated: &[&str]| refuses_beside(Beside::Alias, body, stated);
    for b in [
        "() => { const q = [$Y]; }",
        "(n: number): number => { const q = [$Y]; return 1; }",
        "[1].map((n) => { const q = [$Y]; return n; })",
        "(n: number = $R) => { return 1; }",
        "({ n = $R }: { n?: number }) => { return 1; }",
    ] {
        let declared = format!("let a: $X = $V, b = {b};\na = $R;");
        alias(&declared, &["[$Y]", "[$Y]"]);
        alias(
            &format!("function z(): void {{ {declared} }}"),
            &["[$Y]", "[$Y]"],
        );
    }
    // One of the closure's own refuses the declarator, so the statement.
    alias(
        "let a: $X = $V, b = (): symbol => { return $Y; };\na = $R;",
        &["symbol"],
    );
}

#[test]
fn a_contextual_parameter_of_a_shape_carries_it_where_it_is_returned() {
    for value in [
        "[{ a: 1, b: $Y }].map((p) => [p, $V])",
        "[{ a: 1, b: $Y }].map((p) => { return [p, $V]; })",
    ] {
        let held = format!("[{value}]");
        refuses(&format!("const v = {held};"), &[&held]);
    }
    // One read in the body alone, or for a member of another type, does not.
    for value in [
        "[{ a: 1, b: $Y }].map((p) => { const w = [p]; return $V; })",
        "[{ a: 1, b: $Y }].map((p) => [p.a, $V])",
    ] {
        refuses_beside(
            Beside::Error,
            &format!("const v = [{value}];"),
            &["[{ a: 1, b: $Y }]"],
        );
    }
}

#[test]
fn an_argument_in_a_literal_of_no_part_is_refused_for_itself() {
    let k = "function k(v: unknown): number { return 1; }\n";
    let argument = "{ a: $V, b: [$Y] }";
    for around in [
        "k([k(@)]);",
        "console.log([JSON.stringify(@)]);",
        "const z: number[] = [k(@)];",
        "const z = [k(@)];",
        "if ([k(@)].length > 0) {}",
        "k((k(@) as number));",
        "k([k(@) + 1]);",
        "k({ q: k(@) });",
        "const s = new Set([k(@)]);",
    ] {
        refuses(
            &format!("{k}{}", around.replace('@', argument)),
            &[argument],
        );
    }
}

#[test]
fn a_part_a_prelude_alias_leaves_out_refuses_nothing() {
    for ty in [
        "Parameters<(p: $X[]) => { a: symbol | $X }>",
        "Array<ReturnType<(z: symbol | $X) => $X>>",
        "Array<Parameters<(z: $X) => symbol | $X>>",
    ] {
        lowers(&format!("let w: {ty};"));
        lowers(&format!("function g(v: {ty}): void {{}}"));
    }
    let kept = "Array<ReturnType<(z: $X) => { a: symbol | $X }>>";
    refuses(&format!("let w: {kept};"), &[kept]);
}

#[test]
fn a_contextual_parameter_of_the_aliass_type_is_no_part_of_its_own() {
    // (`t + 1` of a `symbol` is an error, whose literal it decides.)
    for body in [
        "const h: (t: $X) => unknown = (t) => [t, t + 1];",
        "const h: (t: $X) => void = (t) => { const y = { t, u: t + 1 }; };",
        "const h: (t: { a: $X }) => void = (t) => { const z = [t, t.a + 1]; };",
        "const h: (t?: $X) => void = (t = 1) => { const z = [t]; };",
        "const h: (t: number, u: $X) => void = (t, u = 1) => { const z = [t, u]; };",
        "function tk<T, U>(x: T, cb: (t: T) => U): U { return cb(x); }\nconst w = [tk($V, (p) => p), $V + 1];",
    ] {
        lowers(body);
    }
}

#[test]
fn a_pattern_an_assignment_writes_is_no_value() {
    for body in [
        "let a;\nfor ([a] of [[$V]]) {}\na = $Y;",
        "let a;\n[a] = [$V];\na = $Y;",
        "let a;\n({ a } = { a: $V });\na = $Y;",
    ] {
        refuses_beside(Beside::Error, body, &["1 as unknown as symbol"]);
    }
}

#[test]
fn a_part_of_the_errors_type_is_the_built_types_where_it_is_taken_alone() {
    // What is left out may be of the same `any` as what is taken.
    for ty in [
        "ReturnType<(p: (symbol | $X)[]) => $X[]>",
        "ReturnType<(p: { a: symbol | $X }) => { a: $X }>",
        "Parameters<(p: $X[], q: (symbol | $X)[]) => void>[0]",
        "Parameters<(p: readonly $X[]) => readonly (symbol | $X)[]>",
        "Parameters<(p: { a: $X[] }) => (symbol | $X)[]>",
    ] {
        lowers(&format!("function g(v: {ty}): void {{}}"));
        lowers(&format!("const w = 1 as unknown as {ty};"));
    }
    // One taken of a type written elsewhere.
    let o = "const o = { a: 1 as unknown as { q: $X } };";
    lowers(&format!(
        "{o}\nconst w = 1 as unknown as {{ a: typeof o['a']; b: symbol | $X }}['a'];"
    ));
}

#[test]
fn a_member_read_of_a_types_name_is_of_the_members_declaration() {
    let i = "interface I { a: $X; n: { b: $X; c: number }; 0: $X }\nclass C { a!: $X; }\n";
    for body in [
        "const w: I['a'] = 1;",
        "const w: I['a'][] = [];",
        "function g(p: I['a']) {}",
        "const w: [I[0], C['a'], I['n']['b']] = null!;",
        "const w = 1 as unknown as { a: I['a'][]; b: symbol | $X }['a'];",
        "const w = 1 as unknown as { a: I['a']; b: symbol }['a'];",
        "interface J { b: I['a'] }\nconst w: Array<J['b']> = [];",
        "function g(x: number): I['a'] { return null!; }\nconst w = { p: g(1) };",
    ] {
        lowers(&format!("{i}{body}"));
    }
    // A member of a type of its own stays refused, beside one of the error's.
    let own = "{ c: symbol; b: $X }";
    refuses(
        &format!("interface I {{ a: {own} }}\nconst w: I['a']['c'][] = [];"),
        &[own, "I['a']['c'][]"],
    );
    refuses(
        "interface I<T> { a: T; b: $X }\nconst w: I<symbol>['a'][] = [];",
        &["I<symbol>['a'][]"],
    );
}

#[test]
fn a_call_refused_for_its_result_refuses_the_literal_it_is_in() {
    let g = "function g(v: number): { s: symbol } { return null!; }\n";
    refuses(
        &format!("{g}const w = [g(1), $V];"),
        &["[g(1), $V]", "{ s: symbol }"],
    );
    let c = "const c = (v: number) => ({ a: $Y });\n";
    refuses(
        &format!("{c}const w = [c(1), $V];"),
        &["(v: number) => ({ a: $Y })", "[c(1), $V]"],
    );
    let h = "function h(v: number): (p: symbol) => $X { return null!; }\n";
    refuses(
        &format!("{h}const w = {{ a: h(1), b: 1 as unknown as {{ a: $X }} }};"),
        &[
            "(p: symbol) => $X",
            "{ a: h(1), b: 1 as unknown as { a: $X } }",
        ],
    );
}

#[test]
fn a_callback_of_a_call_of_a_declared_type_refuses_nothing_around_it() {
    let k = "function k(cb: (p: { b: symbol }) => unknown): number { return 1; }\n";
    for callback in [
        "(p) => p",
        "(p) => [p, 1]",
        "(p) => { const q = p; return q; }",
    ] {
        refuses(
            &format!("{k}const w = [k({callback}), $V];"),
            &["(p: { b: symbol }) => unknown"],
        );
    }
}

#[test]
fn an_expression_stops_at_its_first_refused_operand() {
    let k = "function k(a: unknown, b: unknown): number { return 1; }\n";
    let cast = "1 as unknown as [symbol, $X]";
    for body in [
        format!("k([$R, $V], {cast});"),
        "k([$V, $R], $R);".to_string(),
        format!("k([[$R, $V]], {cast});"),
        "k({ a: $R, b: $V }, [$R]);".to_string(),
        format!("k(1 > 0 ? [$R, $V] : 1, {cast});"),
        format!("[$R, $V].concat({cast});"),
        format!("const w = `${{String([$R, $V])}}${{String({cast})}}`;"),
    ] {
        refuses(&format!("{k}{body}"), &[ROW]);
    }
    // A literal lowers each of its own, and a closure's block stops no call.
    refuses(&format!("{k}const w = [k([$R, $V], 1), $R];"), &[ROW, ROW]);
    refuses(
        &format!("{k}k((x: number) => {{ const w = [$Y, $V]; }}, $R);"),
        &[ROW, "[$Y, $V]"],
    );
}
