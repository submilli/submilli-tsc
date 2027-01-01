//! The covering forms left of INT-109 (INT-113; I-543, I-550): an error
//! under a suppression directive, which hides none (PRF-002), covering
//! its composite, a spread element of what it spreads, a member of a cast read of the type
//! the cast writes, a declared call's arguments and a cast's operand no
//! part of what holds them, a binding element's default a part of its
//! type, array spreads and later keys taken as the pattern and the literal
//! take them, a generic call's arguments and callee parts of its type only
//! through what it returns, a type query of a member's type alone, a
//! predicate's argument through `!`; and a class left out of the tree, whose
//! records the lowering does not read. Each case is held to what the fixed
//! program refuses: the error fixed (`f` of a typed parameter), the
//! erroneous name's type known, or the predicate's type (`keyof { a: 1 }` for `keyof
//! Nope`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::time_limits::time_limit;
use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";

const SYM: &str = "(1 as unknown as symbol)";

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

fn is_refusal(message: &str) -> bool {
    message.starts_with("this compiler cannot lower")
}

/// The places (source texts) of the refusals of `found`, sorted.
fn refused_at(found: &[(String, String)]) -> Vec<String> {
    let mut places: Vec<String> = found
        .iter()
        .filter(|(_, message)| is_refusal(message))
        .map(|(text, _)| text.clone())
        .collect();
    places.sort();
    places
}

/// Asserts that no diagnostic of `found` (of `source`) is an internal
/// failure.
fn sound(source: &str, found: &[(String, String)]) {
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
}

/// The refusal places of `source` and of `fixed`, each checked
/// [`sound`], where every diagnostic of `fixed` that is no refusal is one
/// of `source`'s too: the programs differ by the error alone.
fn beside(source: &str, fixed: &str) -> (Vec<String>, Vec<String>) {
    let found = located(source);
    sound(source, &found);
    let fixed_found = located(fixed);
    sound(fixed, &fixed_found);
    assert!(
        fixed_found
            .iter()
            .filter(|(_, message)| !is_refusal(message))
            .all(|diagnostic| found.contains(diagnostic)),
        "{fixed}\n{fixed_found:#?}"
    );
    (refused_at(&found), refused_at(&fixed_found))
}

/// The refusal places of `program` beside `const f = (x) => x;` and of its
/// fixed form (`(x: number) => x`).
fn beside_implicit_any(program: &str) -> (Vec<String>, Vec<String>) {
    let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
    let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
    let found = located(&source);
    assert!(
        found
            .iter()
            .any(|(text, message)| text == "x" && message == IMPLICIT_ANY),
        "{source}\n{found:#?}"
    );
    beside(&source, &fixed)
}

/// Asserts that `program` beside the error refuses what its fixed form
/// refuses, something.
fn covered_as_fixed(program: &str) {
    let (found, fixed) = beside_implicit_any(program);
    assert!(
        !fixed.is_empty(),
        "{program}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{program}");
}

/// Asserts that `program` beside the error refuses exactly what its fixed
/// form refuses, which may be nothing.
fn as_fixed(program: &str) {
    let (found, fixed) = beside_implicit_any(program);
    assert_eq!(found, fixed, "{program}");
}

/// Asserts that `program` refuses exactly what it refuses with `Nope`
/// written `fixed_type` (the name its error is at known), something where
/// `refuses` says.
fn as_known(program: &str, fixed_type: &str, refuses: bool) {
    let source = format!("{program}\nfunction main(): void {{}}\n");
    let fixed = source.replace("Nope", fixed_type);
    let (found, fixed_found) = beside(&source, &fixed);
    assert_eq!(found, fixed_found, "{program}");
    assert_eq!(!found.is_empty(), refuses, "{program}: {found:?}");
}

/// The refusal places of `program` beside `predicates` (each a predicate
/// of `keyof Nope`, or of no error) and beside them of a known type
/// (`keyof { a: 1 }`).
fn narrowed_as_fixed(program: &str) {
    let predicates =
        "function isK(u: unknown): u is keyof Nope { return true; }\nconst u: unknown = 1;\n";
    let source = format!("{predicates}{program}\nfunction main(): void {{}}\n");
    let fixed = source.replace("Nope", "{ a: 1 }");
    let (found, fixed_found) = beside(&source, &fixed);
    assert_eq!(found, fixed_found, "{program}");
}

/// Asserts that lowering `source` takes less than `limit`, with no internal
/// failure.
fn bounded(source: &str, limit: Duration) {
    let started = Instant::now();
    let found = located(source);
    let elapsed = started.elapsed();
    sound(source, &found);
    assert!(elapsed < time_limit(limit), "{elapsed:?}");
}

// ---------------------------------------------------------------------
// An error under a suppression directive (I-543, PRF-002)
// ---------------------------------------------------------------------

#[test]
fn an_error_under_a_directive_covers_its_composite() {
    // An element, a property, a spread, a closure's result, an iterated
    // value and a key of an error under `// @ts-ignore`: the directive
    // hides nothing (row `suppression-directives`), so the pin's error is
    // reported beside the directive's warning, and it covers the composite
    // that holds it, refused for no `any`.
    let name = |name: &str| (name.to_string(), format!("Cannot find name '{name}'."));
    let property = || {
        (
            "nope".to_string(),
            "Property 'nope' does not exist on type '{ a: number; }'.".to_string(),
        )
    };
    for (program, errors) in [
        (
            "const v = 1;\n// @ts-ignore\nconst w = [v, nope2];",
            vec![name("nope2")],
        ),
        (
            "const o = { a: 1 };\n// @ts-ignore\nconst y = [o.nope, 1];",
            vec![property()],
        ),
        (
            "const o = { a: 1 };\n// @ts-ignore\nconst y = { k: o.nope };",
            vec![property()],
        ),
        ("// @ts-ignore\nconst w = [...nope2];", vec![name("nope2")]),
        ("// @ts-ignore\nconst w = [nope2];", vec![name("nope2")]),
        ("// @ts-ignore\nconst w = { k: nope2 };", vec![name("nope2")]),
        ("// @ts-ignore\nconst w = () => nope2;", vec![name("nope2")]),
        (
            "const o = { a: 1 };\n// @ts-ignore\nconst w = [o.nope];",
            vec![property()],
        ),
        ("// @ts-ignore\nfor (const z of nope2) {}", vec![name("nope2")]),
        (
            "const o: { k: number } = { k: 1 };\n// @ts-ignore\nconst w = [o[nope2]];",
            vec![
                (
                    "o[nope2]".to_string(),
                    "Element implicitly has an 'any' type because expression of type 'any' can't be used to index type '{ k: number; }'.".to_string(),
                ),
                name("nope2"),
            ],
        ),
        (
            "const m: Map<string, number> = new Map();\n// @ts-ignore\nconst w = [m[nope2]];",
            vec![
                (
                    "m[nope2]".to_string(),
                    "Element implicitly has an 'any' type because type 'Map<string, number>' has no index signature. Did you mean to call 'm.get'?".to_string(),
                ),
                name("nope2"),
            ],
        ),
        (
            "const a: { x: number }[] = [];\n// @ts-ignore\nconst w = [a[nope2].x];",
            vec![name("nope2")],
        ),
        // An index signature beside a key of the error.
        (
            "const o: { [k: string]: number; k: number } = { k: 1 };\n// @ts-ignore\nconst w = [o[nope2]];",
            vec![name("nope2")],
        ),
    ] {
        let source = format!("{program}\nfunction main(): void {{}}\n");
        let mut expected = errors;
        expected.push((
            "// @ts-ignore".to_string(),
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                .to_string(),
        ));
        assert_eq!(located(&source), expected, "{program}");
    }
}

#[test]
fn an_error_type_an_error_makes_stays_the_errors() {
    // Of an error reported (not hidden), or of a read of a declaration of
    // the error type (whose error is reported at its annotation), or of
    // a receiver whose element the key reads holds the error: the error
    // covers the composite, which the fixed program lowers.
    for (program, fixed_type) in [
        ("const w = [nope2, Nope];", "1"),
        ("const a: Nope[] = [];\nconst w = [a[0], 1];", "number"),
        (
            "const a: Nope[] = [];\n// @ts-ignore\nconst w = a[0];\nconst o = [w, 1];",
            "number",
        ),
        (
            "function g(): Nope { return 1; }\n// @ts-ignore\nconst w = [g(), 1];",
            "number",
        ),
    ] {
        as_known(program, fixed_type, false);
    }
    // A receiver whose index signature holds the error, read with a key
    // of an error a directive does not hide (row `suppression-directives`):
    // the key's error covers the access, as in the fixed program.
    let program = "const o: { [k: string]: Nope } = {};\n// @ts-ignore\nconst w = [o[nope2], 1];";
    as_known(program, "number", false);
}

// ---------------------------------------------------------------------
// Parts of a value (I-543)
// ---------------------------------------------------------------------

#[test]
fn a_part_of_a_value_is_what_decides_its_type() {
    for program in [
        // A declared call's argument is no part of the call's type.
        &format!(
            "function k3(x: any): symbol {{ return {SYM}; }}\nconst v = k3(f(1));\nconst o = {{ v }};"
        ),
        // A member of a cast is read of the type the cast writes (a
        // written `any` is row `any-ban`'s STC0065, which roots it,
        // PRF-015: a type of a part of its own here).
        "const v = (f(1) as unknown as { x: symbol }).x;",
        // An array spread of a literal, read by a pattern at its indexes.
        &format!("const [a, b] = [...[{SYM}], f(1)];\nconst o = {{ a }};"),
        // A `for…of` pattern over several tuple rows, or object rows, each
        // of which links the binding: of every row's part.
        &format!(
            "for (const [a, b] of [[f(1), 1] as const, [{SYM}, 1] as const]) {{ const o = {{ a }}; }}"
        ),
        &format!(
            "for (const {{ a, b }} of [{{ a: f(1), b: 1 }}, {{ a: {SYM}, b: 1 }}]) {{ const o = {{ a }}; }}"
        ),
        // A rest after an array spread (at it, past it): of the elements
        // from the spread on.
        "const xs: symbol[] = [];\nconst [a, ...r] = [...xs, f(1)];\nconst o = { r };",
        "const xs: symbol[] = [];\nconst [a, b, ...r] = [1, ...xs, f(1)];\nconst o = { r };",
        &format!(
            "const xs: number[] = [];\nconst [a, ...r] = [...xs, {SYM}, f(1)];\nconst o = {{ r }};"
        ),
        // An empty spread, a spread of an `undefined` element (a hole is
        // the syntax gate's error, row `array-holes`), a spread of a
        // spread, a pattern longer than its value.
        &format!("const [a, b] = [...[], {SYM}, f(1)];\nconst o = {{ b }};"),
        &format!("const [a, b] = [...[{SYM}, undefined, 1], f(1)];\nconst o = {{ a }};"),
        &format!("const [a, b] = [...[...[{SYM}]], f(1)];\nconst o = {{ b }};"),
        &format!("const [a, b, c = {SYM}] = [1, f(1)];\nconst o = {{ c }};"),
        // A key a later spread writes again is no part of the literal.
        &format!("const w = {{ a: {SYM}, ...{{ a: f(1) }} }};"),
        // A binding element's default is a part of its type.
        &format!("const [a = {SYM}] = [f(1)];\nconst o = {{ a }};"),
        // A default that reads a member: of the member's type, a part like
        // any other.
        &format!("const p = {{ s: {SYM} }};\nconst [a = p.s] = [f(1)];\nconst o = {{ a }};"),
        &format!("const p = [{SYM}];\nconst [a = p[0]] = [f(1)];\nconst o = {{ a }};"),
        &format!("const o2 = [{SYM}];\nconst [a = o2[0]] = [f(1)];"),
        // A `new` of one construct signature: its argument decides
        // nothing of the type.
        "const K = class { constructor(x: unknown) {} } as unknown as new (x: unknown) => symbol[];\nconst v = new K(f(1));\nconst o = { v };",
        // A pattern's sole rest of a part of its own.
        &format!("const [b, ...r] = [f(1), {SYM}];"),
        // A key a later property or method of the key writes again (the
        // duplicate keys an error of both programs, TS1117: `beside`
        // holds the fixed program's diagnostics to the errored one's).
        &format!("const w = {{ a: {SYM}, a: f(1) }};"),
        &format!("const w = {{ a: {SYM}, a() {{ return f(1); }} }};"),
        // A later shorthand property and a later literal computed key.
        &format!("const a = f(1);\nconst w = {{ a: {SYM}, a }};"),
        &format!("const w = {{ a: {SYM}, ['a']: f(1) }};"),
        // A key no later member writes stays a part.
        &format!("const w = {{ a: {SYM}, ...{{ b: f(1) }} }};\nconst o = {{ w }};"),
        // A `for…of` pattern over an array literal, a pattern over an
        // object literal, a destructuring assignment, a `const` tuple.
        &format!("for (const [a, b] of [[{SYM}, f(1)]]) {{ const o = {{ a }}; }}"),
        &format!("const {{ a, b }} = {{ a: [{SYM}][0], b: f(1) }};\nconst o = {{ a }};"),
        &format!("let a; let b;\n[a, b] = [{SYM}, f(1)];\nconst o = {{ a }};"),
        &format!("const t = [{SYM}, f(1)] as const;\nconst o = {{ a: t[0] }};"),
        // A closure called two deep is of what it returns.
        &format!("const v = (() => () => [f(1), {SYM}])()();\nconst o = {{ v }};"),
        // A cast's operand literal, and a spread of a cast to a type of a
        // part of its own (`symbol[]`; a cast to `any` is row `any-ban`'s
        // STC0065, which roots it, PRF-015).
        &format!("const v = [f(1), {SYM}] as unknown[];"),
        "const v = [...(f(1) as unknown as symbol[])];",
    ] {
        covered_as_fixed(program);
    }
}

/// Overloads of a `string` argument of a type of no lowering and a
/// `number` one of a type that lowers.
const OVERLOADS: &str = "function k(x: string): symbol;\nfunction k(x: number): number;\nfunction k(x: any): any { return x; }\n";

#[test]
fn what_decides_no_part_of_a_value_stays_out_of_it() {
    for program in [
        // A declared call of a type that lowers, its argument the error's.
        "function k3(x: any): number { return 1; }\nconst v = k3(f(1));\nconst o = { v };",
        // A member of a `const` assertion is of its operand.
        "const v = ([f(1)] as const)[0];\nconst o = { v };",
        // A default of no part of its own, a value the error makes.
        "const [a = 1] = [f(1)];\nconst o = { a };",
        // A spread the checker reads as an array (not a tuple) is not
        // taken apart: the elements after it are of it.
        &format!("const [a, b] = [...[f(1)], {SYM}];\nconst o = {{ b }};"),
        "const xs: symbol[] = [];\nconst [a, b] = [...xs, f(1)];\nconst o = { a };",
        // A spread of an optional key writes it on no path but its own.
        &format!("const w = {{ a: {SYM}, ...({{}} as {{ a?: number }}), ...{{ b: f(1) }} }};"),
        // A later key of the error's part over one of its own.
        &format!("const w = {{ a: f(1), ...{{ a: {SYM} }} }};"),
        // A `for…of` pattern whose key rows link to the error's part and to
        // one of its own.
        &format!("for (const [a, b] of [[{SYM}, f(1)], [f(1), {SYM}]]) {{ const o = {{ a }}; }}"),
        &format!("for (const [a, b] of [[f(1), 1], [f(1), {SYM}]]) {{ const o = {{ a }}; }}"),
        // Rows of tuples (`as const`) are read at their indexes, a row of
        // a spread whole; a mix of tuples and arrays and an object
        // pattern over arrays are linked to nothing.
        &format!("for (const [a, b] of [[{SYM}, f(1)] as const]) {{ const o = {{ b }}; }}"),
        &format!("for (const [a, b] of [[f(1), {SYM}] as const]) {{ const o = {{ a }}; }}"),
        &format!(
            "for (const [a, b] of [[f(1), {SYM}] as const, [f(1), 1]]) {{ const o = {{ a }}; }}"
        ),
        &format!(
            "const xs = [{SYM}];\nfor (const [a, b] of [[...xs, f(1)]]) {{ const o = {{ a }}; }}"
        ),
        &format!("for (const {{ length }} of [[{SYM}, f(1)]]) {{ const o = {{ length }}; }}"),
        // A later key of no literal writes no key (one that is not `a`: row
        // `computed-key-over-member`, O-993, rejects the other).
        &format!("const k = 'b' + 'c';\nconst w = {{ a: {SYM}, [k]: f(1) }};"),
        // An element access of a cast reads its written type too.
        "const v = (f(1) as any)[0];",
        "const v = (f(1) as unknown as symbol[])[0];\nconst o = { v };",
        // A closure called two deep of a written result.
        &format!(
            "const v = ((): (() => unknown[]) => () => [f(1), {SYM}])()();\nconst o = {{ v }};"
        ),
        // A closure called two deep returning the error's value.
        "const v = (() => () => f(1))()();\nconst o = { v };",
        // A cast's operand of no part of its own.
        "const v = [f(1), 1] as unknown[];",
        // A later setter, and a later property over an earlier spread of
        // the error's key: the literal's own refusals, as fixed.
        &format!("const w = {{ a: {SYM}, set a(v: number) {{}} }};"),
        &format!("const w = {{ ...{{ a: f(1) }}, a: {SYM} }};"),
        // A key a later spread does not replace in TypeScript's type of
        // the literal (`getSpreadType`): a class's method or accessor
        // (`isSpreadableProperty`), a generic spread (an intersection).
        &format!(
            "class C {{ a() {{ return 1; }} }}\nconst w = {{ a: {SYM}, ...new C(), b: f(1) }};"
        ),
        &format!(
            "class C {{ get a() {{ return 1; }} }}\nconst w = {{ a: {SYM}, ...new C(), b: f(1) }};"
        ),
        &format!(
            "function g<T extends {{ a: number }}>(t: T) {{ const w = {{ a: {SYM}, ...t, b: f(1) }}; return 1; }}"
        ),
        // A spread of a tuple is positional (`checkArrayLiteral`): past it
        // an index names nothing the walk counts, a rest either.
        &format!("const t: [symbol] = [{SYM}];\nconst [a, b] = [...t, f(1)];\nconst o = {{ b }};"),
        &format!(
            "const t: [symbol, number] = [{SYM}, 1];\nconst [a, b, c] = [...t, f(1)];\nconst o = {{ c }};"
        ),
        &format!("const t = [{SYM}] as const;\nconst [a, b] = [...t, f(1)];\nconst o = {{ b }};"),
        &format!(
            "const t: [symbol] = [{SYM}];\nconst [a, ...r] = [...t, f(1)];\nconst o = {{ r }};"
        ),
        // A spread of a union of which a member is a tuple is positional
        // per member (`createNormalizedTupleType`); one of arrays alone is
        // variadic.
        &format!(
            "const t = [{SYM}] as [symbol] | [number, string];\nconst [a, b] = [...t, f(1)];\nconst o = {{ b }};"
        ),
        &format!(
            "const t = [{SYM}] as [symbol] | [number, string];\nconst [a, ...r] = [...t, f(1)];\nconst o = {{ r }};"
        ),
        &format!(
            "const t = [{SYM}] as [symbol] | number[];\nconst [a, b] = [...t, f(1)];\nconst o = {{ b }};"
        ),
        // A call of overloads, whose arguments pick the signature
        // (`chooseOverload`): the error's argument decides its type.
        &format!("{OVERLOADS}const v = k(f(1));\nconst o = {{ v }};"),
        &format!(
            "{OVERLOADS}const q = {{ a: 1, b: k(f(1)) }};\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        &format!("{OVERLOADS}const w = [k(f(1))];"),
        "function k<T>(x: T & string): symbol;\nfunction k<T>(x: T): number;\nfunction k(x: any): any { return x; }\nconst v = k(f(1));\nconst o = { v };",
        // A `new` of overloaded construct signatures: the arguments pick.
        "const K = class { constructor(x: unknown) {} } as unknown as { new (x: string): symbol[]; new (x: number): number[] };\nconst v = new K(f(1));\nconst o = { v };",
        // A default of a type of its own that lowers: what is inside it
        // decides nothing of the element's type.
        &format!("const {{ a = {SYM} as unknown as number }} = {{ a: f(1) }};\nconst o = {{ a }};"),
        &format!("const [a = <number><unknown>{SYM}] = [f(1)];\nconst o = {{ a }};"),
        &format!("const [a = ({SYM} as unknown as number) + 1] = [f(1)];\nconst o = {{ a }};"),
        // A spread of `any`: the literal is `any`, of no property that
        // replaces the key.
        &format!("const w = {{ a: {SYM}, ...(f(1) as any) }};"),
        &format!("const w = {{ a: {SYM}, ...(1 as any) }};\nconst e = f(1);"),
        // A function of a written return type read as a value, not
        // called: its read stays whole.
        "function k3<T>(x: T, y: symbol[]): T { return x; }\nconst h = { k3, a: f(1) };",
        // A default that is itself a pattern (not a name's element).
        &format!(
            "const [[a, b] = [{SYM}, 1]] = [[f(1), 1] as [number, number]];\nconst o = {{ a }};"
        ),
        &format!(
            "const [[a, b] = [{SYM}, 1]] = [] as [[number, number]?];\nconst o = {{ a, b: f(1) }};"
        ),
    ] {
        as_fixed(program);
    }
}

#[test]
fn a_hole_of_an_iterated_pattern_binds_nothing() {
    // Holes (nameless binding elements) of a `for…of` pattern over rows:
    // no internal failure, each as the fixed program.
    let rows = format!("const s = {SYM};\nconst e = f(1);\n");
    for program in [
        "for (const [a,,] of [[s],[s]]) { const o = { a }; }",
        "for (const [,a] of [[s, 1]]) { const o = { a }; }",
        "for (const [a,,b] of [[s, 1, 2]]) { const o = { a }; }",
        "for (const [, ...r] of [[s, f(1)]]) { const o = { r }; }",
        "for (const [,] of [[s, f(1)]]) {}",
        "async function g() { for await (const [,a] of [[s, f(1)]]) { const o = { a }; } }",
        "for (const [a,,] of [[s, f(1), 1] as const]) { const o = { a }; }",
    ] {
        as_fixed(&format!("{rows}{program}"));
    }
    // A default beside a hole over an array row: no internal failure
    // (its refusals I-553's).
    let source = format!(
        "const f = (x) => x;\n{rows}for (const [a = s,, b] of [[f(1), 1, 2]]) {{ const o = {{ a }}; }}\nfunction main(): void {{}}\n"
    );
    sound(&source, &located(&source));
    // Sources a parse error leaves without a part the new walks read.
    for program in [
        "for (const [a, b] of ) { const o = { a }; }",
        "for (of [[s, f(1)]]) {}",
        "declare const n: Nope;\n// @ts-ignore\nconst w = [n[]];",
        "const [a, b] = [..., f(1)];\nconst o = { b };",
        "const w = { a: s, ... };",
    ] {
        let source = format!("const f = (x) => x;\n{rows}{program}\nfunction main(): void {{}}\n");
        sound(&source, &located(&source));
    }
}

#[test]
fn a_method_or_getter_written_again_keeps_what_it_refuses() {
    // A getter writing a key again: the literal stops at it, as the fixed
    // program's does, and the overwritten property's own refusal is not
    // reported (I-553 (1)). An earlier method or getter written again is no
    // part of the literal, which stops at its own refusal, as the fixed
    // program's does (I-553 (8)(b)).
    // (And a nested pattern over array rows, whose name is linked to each
    // row's element, I-553 (9)(d).)
    for (program, refused) in [
        (
            format!(
                "for (const [[a], b] of [[[{SYM}], [f(1)]], [[{SYM}], [1], [2]]]) {{ const o = {{ a }}; }}"
            ),
            vec![
                "[[[(1 as unknown as symbol)], [f(1)]], [[(1 as unknown as symbol)], [1], [2]]]",
                "[[a], b]",
                "{ a }",
            ],
        ),
        (
            format!("const w = {{ a: {SYM}, get a() {{ return f(1); }} }};"),
            vec!["get a() { return f(1); }"],
        ),
        (
            format!("const w = {{ a() {{ return {SYM}; }}, a: f(1) }};"),
            vec!["a() { return (1 as unknown as symbol); }"],
        ),
        (
            format!("const w = {{ get a() {{ return {SYM}; }}, a: f(1) }};"),
            vec!["get a() { return (1 as unknown as symbol); }"],
        ),
    ] {
        let (found, fixed) = beside_implicit_any(&program);
        assert_eq!(found, fixed, "{program}");
        assert_eq!(found, refused, "{program}");
    }
}

#[test]
fn the_forms_int113_left_are_refused_as_once_fixed() {
    // A row of a reference beside a literal row, a closure called through a
    // name, an element at a tuple spread's index, a method or getter a later
    // spread replaces, a rest that is not the sole one, an assignment head and
    // an alias callee (I-553 (2), (6), (7)(a), (8)(b), (10)).
    let k3 = "function k3<T>(x: T, y: symbol[]): T { return x; }\n";
    for (program, refused) in [
        (
            format!(
                "const t = [{SYM}, 1] as const;\nfor (const [a, b] of [[f(1), 1] as const, t]) {{ const o = {{ a }}; }}"
            ),
            vec![
                "[(1 as unknown as symbol), 1]",
                "[[f(1), 1] as const, t]",
                "[a, b]",
                "{ a }",
            ],
        ),
        (
            format!(
                "const t = {{ a: {SYM}, b: 1 }};\nfor (const {{ a, b }} of [{{ a: f(1), b: 1 }}, t]) {{ const o = {{ a }}; }}"
            ),
            vec![
                "[{ a: f(1), b: 1 }, t]",
                "{ a }",
                "{ a, b }",
                "{ a: (1 as unknown as symbol), b: 1 }",
            ],
        ),
        (
            format!("const h = () => () => [f(1), {SYM}];\nconst v = h()();\nconst o = {{ v }};"),
            vec!["() => () => [f(1), (1 as unknown as symbol)]", "{ v }"],
        ),
        (
            format!(
                "const t: [symbol] = [{SYM}];\nconst [a, b] = [...t, f(1)];\nconst o = {{ a }};"
            ),
            vec!["[...t, f(1)]", "[symbol]", "{ a }"],
        ),
        (
            format!("const w = {{ a() {{ return {SYM}; }}, ...{{ a: f(1) }} }};"),
            vec!["a() { return (1 as unknown as symbol); }"],
        ),
        (
            format!("const w = {{ get a() {{ return {SYM}; }}, ...{{ a: f(1) }} }};"),
            vec!["get a() { return (1 as unknown as symbol); }"],
        ),
        (
            format!("const [...a, ...b] = [{SYM}, f(1)];\nconst o = {{ b }};"),
            vec!["[(1 as unknown as symbol), f(1)]"],
        ),
        (
            format!("let a;\nlet b;\nfor ([a, b] of [[{SYM}, f(1)]]) {{ const o = {{ a }}; }}"),
            vec!["[[(1 as unknown as symbol), f(1)]]", "[a, b]", "{ a }"],
        ),
        (
            format!("{k3}const k = k3;\nconst v = k(f(1), [{SYM}]);\nconst o = {{ v }};"),
            vec!["symbol[]"],
        ),
    ] {
        let (found, fixed) = beside_implicit_any(&program);
        assert_eq!(found, fixed, "{program}");
        assert_eq!(found, refused, "{program}");
    }
    // A key of a declaration of the error type under a directive, which
    // hides nothing (row `suppression-directives`): the access's error,
    // the pin's, covers it (I-553 (9)(e)).
    for (program, access, message) in [
        (
            "const key = null! as Nope;\nconst o: { [x: string]: number } = {};\n// @ts-ignore\nconst w = [o[key][nope2]];",
            "o[key][nope2]",
            "Element implicitly has an 'any' type because expression of type 'any' can't be used to index type 'Number'.",
        ),
        (
            "const n = null! as Nope;\nconst o: { k: number } = { k: 1 };\n// @ts-ignore\nconst w = [o[n]];",
            "o[n]",
            "Element implicitly has an 'any' type because expression of type 'Nope' can't be used to index type '{ k: number; }'.",
        ),
    ] {
        let source = format!("{program}\nfunction main(): void {{}}\n");
        let mut expected = vec![
            ("Nope".to_string(), "Cannot find name 'Nope'.".to_string()),
            (access.to_string(), message.to_string()),
        ];
        if program.contains("nope2") {
            expected.push(("nope2".to_string(), "Cannot find name 'nope2'.".to_string()));
        }
        expected.push((
            "// @ts-ignore".to_string(),
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                .to_string(),
        ));
        assert_eq!(located(&source), expected, "{program}");
    }
}

#[test]
fn an_error_values_pattern_is_refused_for_its_defaults() {
    // A value the pin rejects at the pattern (TS2488), which the fixed `f`
    // leaves so: the pattern's refusals, its default's own.
    let program = format!("const [a = {SYM}] = {{ k: 1 }};\nconst o = {{ a }};");
    let (found, fixed) = beside_implicit_any(&program);
    assert_eq!(found, fixed, "{program}");
    assert_eq!(found, vec!["1 as unknown as symbol", "{ a }"], "{program}");
    // A value of an unknown name, taken apart once the name is known: an
    // element of a default of a part of its own is refused, and what holds it.
    for (program, value, refused) in [
        (
            format!("const {{ a = {SYM} }} = nope3;\nconst o = {{ a }};"),
            "{ a: 1 }",
            vec!["a = (1 as unknown as symbol)", "{ a }"],
        ),
        (
            format!("const {{ a = {SYM}, b }} = nope3;\nconst o = {{ b }};"),
            "({ b: 1 } as { a?: number; b: number })",
            vec!["a = (1 as unknown as symbol)"],
        ),
    ] {
        let source = format!("{program}\nfunction main(): void {{}}\n");
        let (found, fixed) = beside(&source, &source.replace("nope3", value));
        assert_eq!(found, fixed, "{program}");
        assert_eq!(found, refused, "{program}");
    }
}

#[test]
fn a_default_reads_a_name_of_its_pattern_left_out_with_no_error_of_its_own() {
    // `intraBindingPatternReferences.ts`: `fn1` in `fn2`'s default, of a
    // pattern left out for the error in its value (TS7006 at the value's
    // `x`): the fixed program lowers the read (D-1056), so the error stands
    // alone, whatever holds the read.
    for (default, value) in [
        ("fn1", "x => x + 2"),
        ("(fn1)", "x => x + 2"),
        ("id(fn1)", "x => x + 2"),
        ("[fn1]", "x => [x]"),
        ("() => fn1", "x => x"),
    ] {
        let source = format!(
            "function id<T>(x: T): T {{ return x; }}\nconst {{ fn1 = (x: number) => 0, fn2 = {default} }} = {{ fn1: x => x + 1, fn2: {value} }};\nfunction main(): void {{}}\n"
        );
        let fixed = source.replace("fn2: x =>", "fn2: (x: number) =>");
        let (found, fixed_found) = beside(&source, &fixed);
        assert_eq!(found, fixed_found, "{source}");
        assert!(found.is_empty(), "{source}\n{found:?}");
    }
}

// ---------------------------------------------------------------------
// Generic calls and type queries (I-543)
// ---------------------------------------------------------------------

#[test]
fn a_generic_calls_type_is_of_what_it_returns() {
    for program in [
        // An argument of a parameter of a type of its own, beside the
        // error's argument.
        &format!(
            "function k3<T>(x: T, y: symbol[]): T {{ return x; }}\nconst v = k3(f(1), [{SYM}]);\nconst o = {{ v }};"
        ),
        &format!(
            "function k3<T>(y: symbol, x: T): T {{ return x; }}\nconst w = [k3({SYM}, f(1))];"
        ),
        // A generic method of the class's type parameter in its return
        // type: of the class's type argument, whatever its arguments are.
        &format!(
            "class B<T> {{ m<U>(x: U, y: T[]): T[] {{ return y; }} }}\nconst v = new B<symbol>().m(f(1), [{SYM}]);\nconst o = {{ v }};"
        ),
        // The return type's part of its own is the call's.
        &format!(
            "function k5<T>(x: T): [T, symbol] {{ return [x, {SYM}]; }}\nconst v = k5(f(1));\nconst o = {{ v }};"
        ),
        "function k4(x: number): symbol[] { return []; }\nconst v = k4(f(1));\nconst o = { v };",
        // A parenthesized callee.
        &format!(
            "function k3<T>(x: T, y: symbol[]): T {{ return x; }}\nconst v = (k3)(f(1), [{SYM}]);\nconst o = {{ v }};"
        ),
    ] {
        covered_as_fixed(program);
    }
    for program in [
        // An argument of no part of the call's type, a written `any`.
        "function k3<T>(x: T, y: any[]): T { return x; }\nconst v = k3(f(1), [1 as any]);\nconst o = { v };",
        // A generic method of its own type parameter in its return type.
        &format!(
            "class B<T> {{ m<U>(x: U, y: T[]): U {{ return x; }} }}\nconst v = new B<symbol>().m(f(1), [{SYM}]);\nconst o = {{ v }};"
        ),
        // The error's argument of the parameter the call returns.
        &format!(
            "function k3<T>(x: T, y: any[]): T {{ return x; }}\nconst v = k3({SYM}, [f(1)]);\nconst o = {{ v }};"
        ),
        "function k4<T, U>(x: T, y: U[]): T { return x; }\nconst v = k4(1, [f(1)]);\nconst o = { v };",
    ] {
        as_fixed(program);
    }
}

/// Two interfaces of a member `b`, of a type of no lowering and of one.
const AB: &str = "interface A { b: symbol }\ninterface B { b: number }\n";

#[test]
fn a_type_query_of_a_member_is_of_its_type() {
    covered_as_fixed(&format!(
        "const q = {{ a: f(1), b: {SYM} }};\nlet w: typeof q.b;\nconst o = [w!];"
    ));
    covered_as_fixed(&format!(
        "const q = {{ a: f(1), r: {{ b: {SYM} }} }};\nlet w: typeof q.r.b;\nconst o = [w!];"
    ));
    // Through an alias of the value that declares the member (no call
    // picks its type): the member's read stays.
    covered_as_fixed(&format!(
        "const p = {{ a: f(1), b: {SYM} }};\nconst q = p;\nlet w: typeof q.b;\nconst o = [w!];"
    ));
    covered_as_fixed(&format!(
        "const q = {{ a: f(1), r: {{ b: {SYM} }} }};\nconst q2 = q.r;\nlet w: typeof q2.b;\nconst o = [w!];"
    ));
    // Through a call of a function whose body declares the member: of
    // the body's type, the member's read stays.
    covered_as_fixed(&format!(
        "function g() {{ return {{ a: f(1), b: {SYM} }}; }}\nconst q = g();\nlet w: typeof q.b;\nconst o = [w!];"
    ));
    // Overloads of written return types the error picks between: the
    // picked one's member is no part of its own.
    as_fixed(
        "function k2(x: string): { b: symbol };\nfunction k2(x: number): { b: number };\nfunction k2(x: any): any { return x; }\nconst q = k2(f(1));\nlet w: typeof q.b;\nconst o = [w!];",
    );
    // Through a `new` of one construct signature, of a class whose body
    // declares the member, and of a tagged template (whose member read
    // stays): as the fixed program; through a `new` of overloads the
    // error picks between, the member's read no part of its own.
    for program in [
        format!(
            "{AB}const K = class {{}} as unknown as {{ new (x: unknown): A }};\nconst q = new K(f(1));\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        format!(
            "class G {{ a = f(1); b = {SYM}; constructor(x: unknown) {{}} }}\nconst q = new G(f(1));\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        format!(
            "{AB}function tag(s: readonly string[], x: unknown): A {{ return null!; }}\nconst q = tag`${{f(1)}}`;\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        format!(
            "function tag(s: readonly string[], x: unknown) {{ return {{ a: f(1), b: {SYM} }}; }}\nconst q = tag`${{1}}`;\nlet w: typeof q.b;\nconst o = [w!];"
        ),
    ] {
        covered_as_fixed(&program);
    }
    covered_as_fixed(&format!(
        "{AB}const K = class {{}} as unknown as {{ new (x: string): A; new (x: number): B }};\nconst q = new K(f(1));\nlet w: typeof q.b;\nconst o = [w!];"
    ));
    // Through a receiver whose type a call the error picks gives by
    // another way (a `for…of` variable, an element read, a binding, an
    // alias, a callback's parameter): the member's read is no part of its
    // own either.
    let k2 = "function k2(x: string): { b: symbol };\nfunction k2(x: number): { b: number };\nfunction k2(x: any): any { return x; }\n";
    for program in [
        format!("{k2}for (const q of [k2(f(1))]) {{ let w: typeof q.b; const o = [w!]; }}"),
        format!(
            "{k2}const xs = [k2(f(1))];\nfor (const q of xs) {{ let w: typeof q.b; const o = [w!]; }}"
        ),
        format!("{k2}const q = [k2(f(1))][0];\nlet w: typeof q.b;\nconst o = [w!];"),
        format!("{k2}const [q] = [k2(f(1))];\nlet w: typeof q.b;\nconst o = [w!];"),
        format!("{k2}const p = k2(f(1));\nconst q = p;\nlet w: typeof q.b;\nconst o = [w!];"),
        format!(
            "{k2}const p = {{ r: k2(f(1)) }};\nconst q = p.r;\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        format!(
            "{k2}function h(cb: (q: {{ b: symbol }}) => void): void {{}}\nh((q) => {{ let w: typeof q.b; const o = [w!, f(1)]; }});"
        ),
    ] {
        covered_as_fixed(&program);
    }
    // Through a binding, aliases or a parameter's default of a value that
    // declares the member: the member's read stays.
    for program in [
        format!("const [q] = [{{ a: f(1), b: {SYM} }}];\nlet w: typeof q.b;\nconst o = [w!];"),
        format!(
            "const p = {{ a: f(1), b: {SYM} }};\nconst q = p;\nconst q2 = q;\nlet w: typeof q2.b;\nconst o = [w!];"
        ),
        format!("function h(q = {{ a: f(1), b: {SYM} }}) {{ let w: typeof q.b; const o = [w!]; }}"),
    ] {
        covered_as_fixed(&program);
    }
    // Through a receiver of no inferred type (declared, annotated, a
    // cast's, a parameter) the member read stays, as at the base.
    for program in [
        format!("{AB}declare const q: A;\nconst e = f(1);\nlet w: typeof q.b;\nconst o = [w!, e];"),
        format!("{AB}const q: A = null!;\nconst e = f(1);\nlet w: typeof q.b;\nconst o = [w!];"),
        format!("{AB}const q = null! as A;\nconst e = f(1);\nlet w: typeof q.b;\nconst o = [w!];"),
        format!("{AB}function h(q: A) {{ let w: typeof q.b; const o = [w!, f(1)]; }}"),
    ] {
        as_fixed(&program);
    }
    // Of an array spread of a union of arrays: each element from it on.
    covered_as_fixed(&format!(
        "const xs = [{SYM}] as symbol[] | number[];\nconst [a, b] = [...xs, f(1)];\nconst o = {{ b }};"
    ));
    // Of the whole receiver, a part of its own beside the error's: as the
    // fixed program, through `!` and `satisfies`.
    for program in [
        &format!("const q = {{ a: f(1), b: {SYM} }};\nlet w: typeof q;\nconst o = [w!];"),
        &format!("const q = {{ a: f(1), b: {SYM} }};\nconst o = [q satisfies object];"),
        &format!("const q = {{ a: f(1), b: {SYM} }};\nconst o = [q!];"),
    ] {
        covered_as_fixed(program);
    }
    // Of a member the error makes: the error's; of a member of a type the
    // error picks (a conditional return type, an overload), the
    // receiver's, the member's declaration not the receiver's own.
    for program in [
        &format!(
            "{AB}function k3<T>(x: T): T extends number ? B : A {{ return null!; }}\nconst q = k3(f(1));\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        &format!(
            "{AB}function k2(x: string): A;\nfunction k2(x: number): B;\nfunction k2(x: any): any {{ return x; }}\nconst q = k2(f(1));\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        // (A query of a member of the error's `any` in a function: a
        // module-level `let` of no initializer whose type excludes
        // `undefined` is the profile's STC0062, which the error's `any`
        // does not have.)
        &format!(
            "const q = {{ a: f(1), b: {SYM} }};\nfunction h() {{ let w: typeof q.a; const o = [w!]; }}"
        ),
        "const q = { a: f(1), b: 1 };\nconst o = [q!];",
        &format!(
            "const q = {{ a: f(1), r: {{ b: f(1) }} }};\nfunction h() {{ let w: typeof q.r.b; const o = [w!, {SYM}]; }}"
        ),
    ] {
        as_fixed(program);
    }
}

#[test]
fn the_forms_are_the_same_in_any_order_of_the_declarations() {
    // A callee declared after its call, a class after its use, a `const`
    // of the error's part after the declaration that reads it (in a
    // function run later): as the fixed program, in either order.
    for program in [
        &format!(
            "const v = k3(f(1), [{SYM}]);\nconst o = {{ v }};\nfunction k3<T>(x: T, y: symbol[]): T {{ return x; }}"
        ),
        &format!(
            "const v = k5(f(1));\nconst o = {{ v }};\nfunction k5<T>(x: T): [T, symbol] {{ return [x, {SYM}]; }}"
        ),
        &format!(
            "function g() {{ const [a, b] = [...[{SYM}], v];\nconst o = {{ a }}; }}\nconst v = f(1);"
        ),
        &format!(
            "function g() {{ let w: typeof q.b;\nconst o = [w!]; }}\nconst q = {{ a: f(1), b: {SYM} }};"
        ),
    ] {
        covered_as_fixed(program);
    }
    as_fixed(&format!(
        "const v = new B<symbol>().m(f(1), [{SYM}]);\nconst o = {{ v }};\nclass B<T> {{ m<U>(x: U, y: T[]): U {{ return x; }} }}"
    ));
}

// ---------------------------------------------------------------------
// Predicates (I-543)
// ---------------------------------------------------------------------

#[test]
fn a_predicates_argument_is_its_reference_through_assertions() {
    let _trusted = common::trusting_guards();
    for program in [
        "const g = () => { if (isK(u!)) { const w = [(u)]; } };",
        "if (isK(u!)) { const w = [u]; }",
        "if (isK((u)!)) { const w = [u!]; }",
        "if (isK(u!!)) { const w = [u]; }",
        // A predicate of another reference narrows none of `u`.
        "const v: unknown = 1;\nif (isK(v!)) { const w = [u]; }",
    ] {
        narrowed_as_fixed(program);
    }
}

// ---------------------------------------------------------------------
// A class left out (I-550)
// ---------------------------------------------------------------------

#[test]
fn a_class_left_out_reads_no_record() {
    // `underscoreMapFirst.ts` of a `symbol` index signature: a call
    // whose argument the error is at, in a method of a class left out
    // (refused for a member's type), and in a function.
    let declarations = "declare namespace _ {\n    interface Collection<T> { }\n    interface List<T> extends Collection<T> {\n        [index: symbol]: T;\n        length: number;\n    }\n    interface ListIterator<T, TResult> {\n        (value: T, index: number, list: T[]): TResult;\n    }\n    export function map<T, TResult>(\n        list: List<T>,\n        iterator: ListIterator<T, TResult>,\n        context?: any): TResult[];\n    export function first<T>(array: List<T>): T;\n}\ninterface ISeries { items: any[]; key: string; }\n";
    for program in [
        "class MyView {\n    public getDataSeries(allSeries: ISeries[][]): ISeries[] {\n        return _.map(allSeries, _.first);\n    }\n}",
        "class MyView {\n    public static getDataSeries(allSeries: ISeries[][]): ISeries[] {\n        return _.map(allSeries, _.first);\n    }\n}",
        "function getDataSeries(allSeries: ISeries[][]): ISeries[] {\n    return _.map(allSeries, _.first);\n}",
    ] {
        let source = format!("{declarations}{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        sound(&source, &found);
        assert!(
            found.iter().any(|(text, message)| text == "allSeries"
                && message.contains("is not assignable to parameter of type 'List<unknown>'")),
            "{source}\n{found:#?}"
        );
    }
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn the_other_side_of_each_guard_refuses_as_fixed() {
    let k3 = "function k3<T>(x: T, y: symbol[]): T { return x; }\n";
    for program in [
        // A callee read of no part (a statement's call).
        format!("{k3}k3(f(1), [{SYM}]);"),
        // A generic function read as an argument, not called.
        format!("{k3}const id = <T,>(x: T) => x;\nconst v = [id(k3), f(1)];"),
        // A qualified name in a type reference, not a type query.
        "namespace N { export type T = symbol; export const a = f(1); }\nlet w: N.T;\nconst o = [w!];"
            .to_string(),
        // A queried member declared inside the receiver's call.
        format!(
            "function id<T>(x: T): T {{ return x; }}\nconst q = id({{ a: f(1), b: {SYM} }});\nlet w: typeof q.b;\nconst o = [w!];"
        ),
        // A generic call under a cast.
        format!("{k3}const v = (k3(f(1), [{SYM}]) as any);\nconst o = {{ v }};"),
        // An element whose own type lowers, of a default that does not.
        format!("const [a = {SYM}]: [unknown?] = [f(1)];\nconst o = {{ a }};"),
        // A rest that is not the last (TS1014 in both).
        format!("const [...a, ...r] = [f(1), {SYM}];\nconst o = {{ r }};"),
    ] {
        covered_as_fixed(&program);
    }
    // A queried member the receiver lacks: TS2339 in both, its message
    // naming the receiver's type, which the error makes `a: any`.
    let program =
        format!("const q = {{ a: f(1), b: {SYM} }};\nlet w: typeof q.c;\nconst o = [w!, {SYM}];");
    let source = format!("const f = (x) => x;\n{program}\n");
    let fixed = format!("const f = (x: number) => x;\n{program}\n");
    let (found, fixed_found) = (located(&source), located(&fixed));
    sound(&source, &found);
    assert!(
        found
            .iter()
            .any(|(text, message)| text == "c" && message.starts_with("Property 'c'")),
        "{found:#?}"
    );
    assert_eq!(refused_at(&found), refused_at(&fixed_found), "{program}");
}

#[test]
fn a_type_querys_receiver_is_followed_in_bounded_steps() {
    // A chain of 64 aliases is followed to its value; past it the member
    // read stays, as at the base: as the fixed program of a value that
    // declares the member; of a call the error picks, the member's type
    // decides `[w!]` and the query, both refused (D-657 (12), I-553 (10)).
    // (The implementation's written `any`s are row `any-ban`'s STC0065,
    // which roots them: no refusal of theirs, PRF-015.)
    let chain = |value: &str, aliases: usize| {
        let mut program = format!("const p0 = {value};\n");
        for index in 1..=aliases {
            writeln!(program, "const p{index} = p{};", index - 1).unwrap();
        }
        write!(program, "let w: typeof p{aliases}.b;\nconst o = [w!];").unwrap();
        program
    };
    let literal = format!("{{ a: f(1), b: {SYM} }}");
    covered_as_fixed(&chain(&literal, 64));
    covered_as_fixed(&chain(&literal, 65));
    let k2 = "function k2(x: string): { b: symbol };\nfunction k2(x: number): { b: number };\nfunction k2(x: any): any { return x; }\n";
    covered_as_fixed(&format!("{k2}{}", chain("k2(f(1))", 64)));
    let (found, fixed) = beside_implicit_any(&format!("{k2}{}", chain("k2(f(1))", 65)));
    assert_eq!(
        found,
        [
            "[w!]",
            "function k2(x: number): { b: number };",
            "function k2(x: string): { b: symbol };",
            "typeof p65.b",
        ]
    );
    assert!(!fixed.contains(&"[w!]".to_string()), "{fixed:?}");
    // Many type queries of a receiver deep in a binding, and of the end of
    // a long chain of aliases: each query follows at most 64 aliases.
    let depth = 400;
    let mut queries = format!(
        "const {}q{} = {}{{ a: f(1), b: {SYM} }}{};\nconst p0 = q;\n",
        "[".repeat(depth),
        "]".repeat(depth),
        "[".repeat(depth),
        "]".repeat(depth)
    );
    for index in 1..200 {
        writeln!(queries, "const p{index} = p{};", index - 1).unwrap();
    }
    for index in 0..2_000 {
        writeln!(
            queries,
            "let w{index}: typeof q.b;\nlet x{index}: typeof p199.b;\nconst o{index} = [w{index}!, x{index}!];"
        )
        .unwrap();
    }
    as_cheap_as_fixed(&queries);
}

#[test]
fn the_new_walks_are_linear_in_the_source() {
    // Many arguments of a declared call beside the error's.
    let mut arguments = String::from(
        "const f = (x) => x;\nfunction k(...x: any[]): symbol { return (1 as unknown as symbol); }\nconst v = k(",
    );
    for _ in 0..128_000 {
        arguments.push_str("1, ");
    }
    arguments.push_str("f(1));\nconst o = { v };\nfunction main(): void {}\n");
    bounded(&arguments, Duration::from_secs(3));
    // Many rests of an error value.
    let mut rests = String::from("const f = (x) => x;\nconst [");
    for index in 0..64_000 {
        write!(rests, "...r{index}, ").unwrap();
    }
    rests.push_str("] = nope3;\nfunction main(): void {}\n");
    bounded(&rests, Duration::from_secs(3));
    // Later keys over many spreads of a literal, each key written again.
    let mut keys = String::new();
    for index in 0..4_000 {
        write!(keys, " a{index}: {SYM}, ...{{ a{index}: f(1) }},").unwrap();
    }
    as_cheap_as_fixed(&format!("const w = {{{keys} }};"));
    // Spreads of one shared type, each a distinct literal.
    let mut spreads = String::new();
    for index in 0..2_000 {
        write!(spreads, " a: f({index}), ...s,").unwrap();
    }
    as_cheap_as_fixed(&format!(
        "const s = {{ a: 1, b: 2 }};\nconst w = {{{spreads} }};"
    ));
    // A `for…of` pattern over a literal of many rows.
    let mut rows = String::new();
    for _ in 0..64_000 {
        write!(rows, "[{SYM}, f(1)],").unwrap();
    }
    as_cheap_as_fixed(&format!(
        "for (const [a, b] of [{rows}]) {{ const o = {{ a }}; }}"
    ));
    // A long pattern of holes over many tuple rows of one element.
    let mut holes = String::from("a");
    let mut tuples = String::new();
    for _ in 0..40_000 {
        holes.push(',');
        write!(tuples, "[{SYM}] as const, ").unwrap();
    }
    as_cheap_as_fixed(&format!(
        "for (const [{holes}] of [{tuples}]) {{ const o = {{ a }}; }}"
    ));
    // A pattern of many elements after a spread of a tuple literal.
    let mut names = String::new();
    let mut values = String::new();
    for index in 0..16_000 {
        write!(names, "e{index}, ").unwrap();
        values.push_str("f(1), ");
    }
    as_cheap_as_fixed(&format!("const [{names}] = [...[{SYM}, f(1)], {values}];"));
    // Many calls of a function of a written return type, and many type
    // queries of members.
    let mut calls = format!(
        "function k3<T>(x: T, y: symbol[]): T {{ return x; }}\nconst q = {{ a: f(1), b: {SYM} }};\n"
    );
    for index in 0..4_000 {
        writeln!(
            calls,
            "const v{index} = k3(f(1), [{SYM}]);\nlet w{index}: typeof q.b;\nconst o{index} = {{ v{index}, w: [w{index}!] }};"
        )
        .unwrap();
    }
    as_cheap_as_fixed(&calls);
    // Many reads of a declaration of the error type, and many hidden
    // element accesses, each asked whether it holds the error type, of
    // receivers of many index signatures of a large value type.
    let mut members = String::new();
    for index in 0..480 {
        write!(members, " m{index}: {index};").unwrap();
    }
    let mut signatures = String::new();
    let mut reads = String::new();
    for index in 0..1_000 {
        write!(signatures, " [k: `p{index}_${{string}}`]: Big;").unwrap();
    }
    for index in 0..1_000 {
        writeln!(
            reads,
            "const w{index} = [a[{index}], 1];\n// @ts-ignore\nconst y{index} = [o[nope{index}]];"
        )
        .unwrap();
    }
    let reads = format!(
        "type Big = {{{members} }};\nconst a: Nope[] = [];\nconst o: {{{signatures} k: Nope }} = {{ k: 1 }} as any;\n{reads}function main(): void {{}}\n"
    );
    let started = Instant::now();
    let found = located(&reads);
    let elapsed = started.elapsed();
    sound(&reads, &found);
    let fixed = reads.replace("Nope", "number");
    let started = Instant::now();
    located(&fixed);
    let fixed_elapsed = started.elapsed();
    assert!(
        elapsed < fixed_elapsed * 3 + Duration::from_secs(2),
        "{elapsed:?} against {fixed_elapsed:?}"
    );
}

/// Asserts that `program` beside `const f = (x) => x;` lowers with no
/// internal failure in little more time than its fixed form, whose check
/// is the same but whose lowering walks no error. (Each case is as large
/// as its fixed form's check allows, about a second: where the checker's
/// own work grows faster than the source, it is the bound.)
fn as_cheap_as_fixed(program: &str) {
    let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
    let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
    let started = Instant::now();
    let found = located(&source);
    let elapsed = started.elapsed();
    sound(&source, &found);
    let started = Instant::now();
    located(&fixed);
    let fixed_elapsed = started.elapsed();
    assert!(
        elapsed < fixed_elapsed * 3 + Duration::from_secs(2),
        "{elapsed:?} against {fixed_elapsed:?}"
    );
}

#[test]
fn a_narrowed_read_by_a_key_of_an_error_is_no_internal_failure() {
    // A key that the checker rejects is a placeholder in the tree, so the
    // read it narrows has no path: the program's own errors are the only
    // ones reported (I-4018).
    let object = "const s: Record<string, number | string> = {};";
    let keys = ["const k = nope;", "const k = nope.a ?? \"\";"];
    for key in keys {
        for read in [
            "if (typeof s[k] === \"number\") s[k];",
            "if (typeof s[(k)] === \"number\") s[(k)];",
            "if (typeof s?.[k] === \"number\") s[k];",
            "class C { m(): void { if (typeof s[k] === \"number\") s[k]; } }",
        ] {
            let source = format!("{key} {object} {read} function main(): void {{}}\n");
            let found = located(&source);
            assert_eq!(
                found,
                [("nope".into(), "Cannot find name 'nope'.".into())],
                "{source}"
            );
        }
    }
    // A key of `unknown` is an error at each read (TS2538).
    let source = format!(
        "const k: unknown = 1; {object} if (typeof s[k] === \"number\") s[k]; function main(): void {{}}\n"
    );
    let found = located(&source);
    let message = "Type 'unknown' cannot be used as an index type.";
    assert_eq!(found, [(); 2].map(|()| ("k".into(), message.into())));
}
