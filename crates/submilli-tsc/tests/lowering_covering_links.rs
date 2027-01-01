//! The covering walk's links and narrowings left of INT-105 (INT-109;
//! I-530, I-532, I-541): a binding element of the part of a literal at its
//! key, a `const` assertion's operand, a called closure's result, an
//! immediately invoked closure's parameters, a generic call's arguments, a
//! cast's written type are the parts the fixed program's types are made
//! of, and an error under a suppression directive (which hides nothing,
//! row `suppression-directives`) covers its line as in the fixed program; a read the checker narrowed by a
//! predicate is guarded by the calls its flow tests it by; a function's
//! body inside a refused construct is its own, the overloads of a class are
//! refused for their syntax, and a type query's member is read. Each case
//! is held to what the fixed program refuses: the error fixed (`f` of a
//! typed parameter), or the predicate's type (`keyof { a: 1 }` for `keyof
//! Nope`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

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
/// failure, and that no refusal of `source` is reported twice at one place.
fn sound(source: &str, found: &[(String, String)]) {
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
    let mut seen = Vec::new();
    for diagnostic in typecheck_to_typed_ast(source, FILE).1 {
        if !is_refusal(&diagnostic.message) {
            continue;
        }
        let key = (
            diagnostic.span.start,
            diagnostic.span.end,
            diagnostic.message,
        );
        assert!(!seen.contains(&key), "{source}: reported twice\n{found:#?}");
        seen.push(key);
    }
}

/// Asserts that every diagnostic of the fixed program's `fixed_found`
/// that is no refusal (an excess property of a destructured literal, a
/// directive's) is one of the error program's `found` too: the programs
/// differ by the error alone. (Row `stable-predicate-reference`'s is the
/// fixed program's own: the error's type narrows nothing.)
fn same_other_errors(fixed: &str, found: &[(String, String)], fixed_found: &[(String, String)]) {
    assert!(
        fixed_found
            .iter()
            .filter(|(_, message)| !is_refusal(message) && !message.contains(common::UNNARROWED))
            .all(|diagnostic| found.contains(diagnostic)),
        "{fixed}\n{fixed_found:#?}"
    );
}

/// The refusal places of `program` beside `const f = (x) => x;` and of its
/// fixed form (`(x: number) => x`), each checked [`sound`].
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
    sound(&source, &found);
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    same_other_errors(&fixed, &found, &fixed_found);
    (refused_at(&found), refused_at(&fixed_found))
}

/// Asserts that `program` beside the error refuses what its fixed form
/// refuses, something: a link that makes a part the fixed program refuses
/// for itself the construct's own.
fn covered_as_fixed(program: &str) {
    let (found, fixed) = beside_implicit_any(program);
    assert!(
        !fixed.is_empty(),
        "{program}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{program}");
}

/// Asserts that `program` beside the error refuses nothing the fixed
/// program does not: a link a guard keeps from a part the error's type
/// makes would refuse that part's `any`.
fn no_more_than_fixed(program: &str) {
    let (found, fixed) = beside_implicit_any(program);
    assert!(
        found.iter().all(|place| fixed.contains(place)),
        "{program}: {found:?} beside {fixed:?}"
    );
}

/// Asserts that `program` beside the error refuses exactly what its fixed
/// form refuses, which may be nothing.
fn as_fixed(program: &str) {
    let (found, fixed) = beside_implicit_any(program);
    assert_eq!(found, fixed, "{program}");
}

// ---------------------------------------------------------------------
// Pattern links (I-532)
// ---------------------------------------------------------------------

#[test]
fn a_binding_element_is_of_the_value_at_its_key() {
    // An object pattern's key, a property's renamed key, a nested pattern,
    // a `let`, a parameter's default, an element's default, a computed key
    // of a string, an array's index, a hole before it, a rest of the
    // properties or elements no other element names.
    for program in [
        format!("const {{ a }} = {{ a: {SYM}, b: f(1) }}; const o = {{ a }};"),
        format!("const {{ a, b }} = {{ a: {SYM}, b: f(1) }}; const o = {{ a, b }};"),
        format!("const {{ a: [x, y] }} = {{ a: [{SYM}, f(1)] }}; const o = {{ x }};"),
        format!("const {{ a: {{ c }} }} = {{ a: {{ c: {SYM}, d: f(1) }} }}; const o = {{ c }};"),
        format!("let {{ a }} = {{ a: {SYM}, b: f(1) }}; const o = {{ a }};"),
        format!(
            "function g({{ a, b }} = {{ a: {SYM}, b: f(1) }}) {{ const o = {{ a }}; return 1; }}"
        ),
        format!("const {{ a = 1 }} = {{ a: {SYM}, b: f(1) }}; const o = {{ a }};"),
        format!("const {{ a }} = {{ ['a']: {SYM}, b: f(1) }}; const o = {{ a }};"),
        format!("const {{ 0: a }} = {{ [0]: {SYM}, b: f(1) }}; const o = {{ a }};"),
        format!("const [a, b] = [{SYM}, f(1)]; const o = {{ a }};"),
        format!("const [a, , c] = [f(1), 2, {SYM}]; const o = {{ c }};"),
        format!("const {{ a, ...r }} = {{ a: f(1), b: {SYM} }}; const o = {{ r }};"),
        format!("const [a, ...r] = [f(1), {SYM}]; const o = {{ r }};"),
        format!("const {{ m }} = {{ m() {{ return {SYM}; }}, b: f(1) }}; const o = {{ m }};"),
        format!("const s = {SYM}; const {{ s: t }} = {{ s, b: f(1) }}; const o = {{ t }};"),
        format!("const [[x], y] = [[{SYM}], f(1)]; const o = {{ x }};"),
        format!("const {{ a }} = {{ 'a': {SYM}, b: f(1) }}; const o = {{ a }};"),
        format!("const {{ b }} = {{ get a() {{ return f(1); }}, b: {SYM} }}; const o = {{ b }};"),
    ] {
        covered_as_fixed(&program);
    }
}

#[test]
fn a_binding_element_is_of_its_value_through_parentheses_and_assertions() {
    for program in [
        format!("const {{ a }} = ({{ a: {SYM}, b: f(1) }}); const o = {{ a }};"),
        format!("const [a] = [{SYM}, f(1)] as const; const o = {{ a }};"),
        format!("const {{ a }} = {{ a: {SYM}, b: f(1) }} satisfies object; const o = {{ a }};"),
        format!("const {{ a }} = {{ ...{{ a: 1 }}, a: {SYM}, b: f(1) }}; const o = {{ a }};"),
    ] {
        covered_as_fixed(&program);
    }
}

#[test]
fn a_binding_element_the_error_types_stays_the_errors() {
    // The value at its key is the error's: nothing of its own refused.
    for program in [
        format!("const {{ a, b }} = {{ a: {SYM}, b: f(1) }}; const o = {{ b }};"),
        format!("const [a, b] = [{SYM}, f(1)]; const o = {{ b }};"),
        format!("const {{ a: [x, y] }} = {{ a: [{SYM}, f(1)] }}; const o = {{ y }};"),
        format!("const {{ a: {{ c }} }} = {{ a: {{ c: f(1) }}, d: {SYM} }}; const o = {{ c }};"),
        format!("const {{ a, ...r }} = {{ a: {SYM}, b: f(1), c: {SYM} }}; const o = {{ r }};"),
    ] {
        as_fixed(&program);
    }
}

#[test]
fn a_key_another_property_may_write_links_nothing() {
    // A computed key of no literal (which may write it), a pattern's
    // computed key, a rest beside a spread, an array element past a spread,
    // a nested pattern of a default, an annotated declaration: the element
    // stays of the whole declaration's, so no refusal of the error's `any`
    // is taken for its own.
    for program in [
        format!(
            "const k = 'a' as string; const {{ a }} = {{ a: {SYM}, [k]: f(1) }}; const o = {{ a }};"
        ),
        format!(
            "const k = 'c'; const {{ [k]: a, b }} = {{ b: {SYM}, c: f(1) }}; const o = {{ b }};"
        ),
        format!("const {{ b, ...r }} = {{ ...{{ b: f(1) }}, c: {SYM} }}; const o = {{ r }};"),
        format!("const [a, b] = [{SYM}, ...[f(1)]]; const o = {{ b }};"),
        format!("const {{ a: [x, y] = [1, 2] }} = {{ a: [{SYM}, f(1)] }}; const o = {{ x }};"),
        format!("const {{ a }} = {{ a: {SYM}, ...{{ b: 1 }}, c: f(1) }}; const o = {{ a }};"),
        format!("const {{ a }} = {{ a: {SYM}, get b() {{ return f(1); }} }}; const o = {{ a }};"),
        format!("const [a, b, ...r] = [{SYM}, ...[f(1)], 1]; const o = {{ r }};"),
        format!("const {{ a }}: {{ a: any }} = {{ a: {SYM}, b: f(1) }}; const o = {{ a }};"),
    ] {
        no_more_than_fixed(&program);
    }
    // A rest but the last (TS2462), and many rests, each sharing the one
    // link of the rests.
    for program in [
        format!("const {{ ...r, b }} = {{ b: f(1), c: {SYM} }}; const o = {{ r }};"),
        format!("const [...r, b] = [{SYM}, f(1)]; const o = {{ r }};"),
        format!("const {{ ...r, b }} = {{ b: f(1), c: {SYM} }}; const o = [r];"),
        format!("const [...r, b] = [{SYM}, f(1)]; const o = [r];"),
        format!("const {{ ...r, ...q, b }} = {{ b: f(1), c: {SYM} }}; const o = {{ q }};"),
        format!("const [...r, ...q] = [{SYM}, f(1)]; const o = {{ r }};"),
    ] {
        covered_as_fixed(&program);
    }
    // Two elements of one key share its link.
    covered_as_fixed(&format!(
        "const {{ a: x, a: y, b }} = {{ a: {SYM}, b: f(1) }}; const o = {{ x, y }};"
    ));
    // An array element before a spread is still linked.
    covered_as_fixed(&format!(
        "const [a, b] = [{SYM}, ...[f(1)]]; const o = {{ a }};"
    ));
}

// ---------------------------------------------------------------------
// `const` assertions, called closures, IIFE parameters, generic calls
// ---------------------------------------------------------------------

#[test]
fn a_const_assertions_operand_is_made_of_its_parts() {
    for program in [
        format!("const v = [f(1), {SYM}] as const; const o = {{ v }};"),
        format!("const v = {{ a: f(1), b: {SYM} }} as const; const o = {{ v }};"),
        format!("const v = <const>[f(1), {SYM}]; const o = {{ v }};"),
    ] {
        covered_as_fixed(&program);
    }
    as_fixed("const v = [f(1)] as const; const o = { v };");
}

#[test]
fn a_called_closure_is_of_what_it_returns() {
    for program in [
        format!("const v = (() => [f(1), {SYM}])(); const o = {{ v }};"),
        format!("const v = (() => {{ return [f(1), {SYM}]; }})(); const o = {{ v }};"),
        format!("const v = (function () {{ return [f(1), {SYM}]; }})(); const o = {{ v }};"),
    ] {
        covered_as_fixed(&program);
    }
    as_fixed("const v = (() => f(1))(); const o = { v };");
}

#[test]
fn an_invoked_closures_parameter_is_its_arguments() {
    for program in [
        format!("const v = ((y) => [y, {SYM}])(f(1)); const o = {{ v }};"),
        format!("const v = ((y) => [y, f(1)])({SYM}); const o = {{ v }};"),
        format!("const v = ((...ys) => ys)({SYM}, f(1)); const o = {{ v }};"),
        format!("const v = ((y, z = {SYM}) => [y, z])(f(1)); const o = {{ v }};"),
        format!("const v = (function (y) {{ return [y, {SYM}]; }})(f(1)); const o = {{ v }};"),
        format!("const v = ((y: number) => [y, {SYM}])(f(1)); const o = {{ v }};"),
        format!("const v = ((y) => [y])({SYM}); const w = f(1); const o = {{ v }};"),
    ] {
        covered_as_fixed(&program);
    }
    for program in [
        "const v = ((y) => y)(f(1)); const o = { v };",
        "const v = ((y) => 1)(f(1)); const o = { v };",
    ] {
        as_fixed(program);
    }
    // From a spread argument on, the parameters are decided by every
    // argument from it.
    for program in [
        format!("const v = ((y) => [y, {SYM}])(...[f(1)]); const o = {{ v }};"),
        format!("const v = ((y, z) => [y, z])({SYM}, ...[f(1)]); const o = {{ v }};"),
        format!("const v = ((y, ...zs) => [zs, {SYM}])(1, ...[f(1)]); const o = {{ v }};"),
        format!("const v = ((y, z, w) => [y, w])(...[{SYM}], f(1), 1); const o = {{ v }};"),
        format!("const v = ((y) => [y, {SYM}])(f(1), 2); const o = {{ v }};"),
    ] {
        covered_as_fixed(&program);
    }
    // The parameter the error's argument decides is the error's (it was
    // refused for the error's `any` at the base); the call, an error in it,
    // is searched for every refusal under it, where the fixed program's
    // walk stops at the first (`search_under`): the others are its too.
    for program in [
        format!("const v = ((y, ...zs) => [y, zs])(...[f(1)], {SYM}); const o = {{ v }};"),
        format!("const v = ((y, ...zs) => [y, zs])(f(1), {SYM}); const o = {{ v }};"),
        format!("const v = ((y, z) => [y, z])(...[f(1)], {SYM}); const o = {{ v }};"),
        format!("const v = ((y, z) => [y, z])(...[f(1), {SYM}]); const o = {{ v }};"),
    ] {
        let (found, fixed) = beside_implicit_any(&program);
        assert!(!found.contains(&"y".to_string()), "{program}: {found:?}");
        assert!(
            fixed.iter().all(|place| found.contains(place)),
            "{program}: {found:?} beside {fixed:?}"
        );
    }
    // Past a spread of no literal, every argument from it decides every
    // parameter there: the error's `any` is the parameters' too.
    for program in [
        "const s: number[] = [1]; const v = ((y, z) => [y, z])(...s, f(1)); const o = { v };"
            .to_string(),
        format!(
            "const s: [symbol] = [{SYM}]; const v = ((y, z) => [y])(...s, f(1)); const o = {{ v }};"
        ),
        format!("const v = ((y, z) => [y, z])(...[...[f(1)]], {SYM}); const o = {{ v }};"),
    ] {
        no_more_than_fixed(&program);
    }
}

#[test]
fn an_invoked_closure_called_with_a_spread_literal_lowers() {
    // The checker counts the spread as one argument where it makes the
    // closure's signature (`z` optional) and types `z` by the tuple after:
    // the closure is of its parameters' own type, no internal failure.
    for program in [
        "const a = ((y, z) => z)(...[1, 2]);",
        "((y, z) => z)(...[1, 2]);",
        "const b = ((y, z, w) => y + w)(1, ...[2, 3]);",
        "const c = (function (y, z) { return y * 10 + z; })(...[4, 5]);",
    ] {
        let source = format!("{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        assert!(found.is_empty(), "{program}: {found:?}");
    }
    // A spread of a tuple of a rest element is refused at the spread's
    // operand, as before, not at the call; one of a fixed tuple lowers.
    let source = "declare const t1: [number, boolean];\nconst r = ((a, b) => b)(...t1);\ndeclare const t2: [number, boolean, ...string[]];\n(function (a, b, c) {})(...t2);\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    let places = refused_at(&found);
    assert!(places.contains(&"t2".to_string()), "{found:?}");
    assert!(
        places
            .iter()
            .all(|place| place != "t1" && !place.starts_with('(')),
        "{found:?}"
    );
}

#[test]
fn an_inferring_calls_argument_is_a_part_of_it() {
    let id = "function id<T>(x: T): T { return x; }";
    for program in [
        format!("{id} const v = id([f(1), {SYM}]); const o = {{ v }};"),
        format!(
            "function id<T>(x: T): T[] {{ return [x]; }} const v = id([f(1), {SYM}]); const o = {{ v }};"
        ),
        format!("{id} const v = id({{ a: {SYM}, b: f(1) }}); const o = {{ v }};"),
        format!(
            "function first<T>(x: T[]): T {{ return x[0]; }} const v = first([{SYM}, f(1)]); const o = {{ v }};"
        ),
        format!(
            "function wrap<T>(x: T): {{ w: T }} {{ return {{ w: x }}; }} const v = wrap([{SYM}, f(1)]); const o = {{ v }};"
        ),
        format!(
            "function id2<T>(x: T, y: number): T {{ return x; }} const v = id2([{SYM}], f(1)); const o = {{ v }};"
        ),
    ] {
        covered_as_fixed(&program);
    }
    as_fixed(&format!("{id} const v = id(f(1)); const o = {{ v }};"));
    // A type argument inferred `any`, the error's, swallows the other
    // candidates: their arguments make nothing of the call's type, which is
    // the error's (`{ v }` is not refused). (An argument of a parameter of
    // a type of its own makes nothing of it either; its composites are
    // I-543's.)
    for program in [
        format!(
            "function k<T>(x: T, y: T): T {{ return x; }} const v = k(f(1), {SYM}); const o = {{ v }};"
        ),
        format!("const v = Array.of(f(1), {SYM}); const o = {{ v }};"),
    ] {
        // (The fixed program reports the other candidate's argument.)
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        sound(&source, &found);
        let found = refused_at(&found);
        assert!(
            found
                .iter()
                .all(|place| place != "{ v }" && !place.starts_with("Array.of")),
            "{program}: {found:?}"
        );
    }
    // A declaration of no written return type makes every argument a part;
    // one of a written one only those of parameters that name its type
    // parameters; an argument past the parameters is none.
    for program in [
        format!(
            "function id<T>(x: T, y: number) {{ return x; }} const v = id([f(1), {SYM}], f(1)); const o = {{ v }};"
        ),
        format!(
            "function id<T>(x: T, y: number): T {{ return x; }} const v = id([{SYM}], f(1)); const o = {{ v }};"
        ),
        format!(
            "function id<T>(x: T): T {{ return x; }} const v = id([{SYM}], f(1)); const o = {{ v }};"
        ),
    ] {
        as_fixed(&program);
    }
    // (A return type naming none of the signature's own type parameters,
    // and a spread argument: no internal failure; their places are the
    // base's, I-543.)
    for program in [
        format!(
            "class B<T> {{ m<U>(x: U, y: T[]): T[] {{ return y; }} }} const v = new B<symbol>().m(f(1), [{SYM}]); const o = {{ v }};"
        ),
        format!(
            "function id<T>(...xs: T[]): T[] {{ return xs; }} const v = id(...[f(1), {SYM}]); const o = {{ v }};"
        ),
    ] {
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        sound(&source, &found);
    }
    // A call of no type variables in its type is no part: its argument's
    // parts are not the call's.
    no_more_than_fixed(&format!(
        "function k(o: any): number {{ return 1; }} const v = k([f(1), {SYM}]); const o = {{ v }};"
    ));
}

// ---------------------------------------------------------------------
// Casts and directive lines (I-532)
// ---------------------------------------------------------------------

#[test]
fn a_casts_written_type_is_its_own() {
    // (A written type of a part of its own, `symbol`; a written `any` is
    // row `any-ban`'s STC0065, which roots it in both programs, PRF-015.)
    for program in [
        "const v = f(1) as number | symbol; const o = { v };",
        "const v = <number | symbol>f(1); const o = { v };",
        "const v = f(1) as number | symbol as number; const o = { v };",
        "const v = f(1) as unknown as symbol;",
        "const v = (f(1)) as number | symbol;",
        "const v = [f(1)] as (number | symbol)[];",
        "function g(): number | symbol { return f(1) as number | symbol; }",
    ] {
        covered_as_fixed(program);
    }
    for program in [
        "const v = f(1) as unknown; const o = { v };",
        "const t = f(1); const v = 1 as typeof t;",
        "const v = f(1) satisfies any;",
        "const a: any = 1; const v = a as any; const w = f(1);",
    ] {
        as_fixed(program);
    }
}

#[test]
fn a_casts_written_type_past_the_type_limit_fails_the_program() {
    // Asked past a covered operand, the written type's lowering meets the
    // limit: the program fails, as the fixed program's cast does.
    let written = format!("number{}", "[]".repeat(1_100));
    for operand in ["f(1)", "1"] {
        let source = format!(
            "const f = (x) => x;\nconst v = {operand} as unknown as {written};\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert!(
            found
                .iter()
                .any(|(_, message)| message.contains("exceeds the compiler limit")),
            "{operand}: {:?}",
            found.iter().map(|(_, message)| message).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_cast_the_fixed_program_reports_is_refused_for_its_type() {
    // The fixed program's cast is an error of its own too (TS2352, `number`
    // to `symbol`): the refusals are the same.
    for program in [
        "const v = f(1) as symbol; const o = { v };",
        "const v = <symbol>f(1);",
    ] {
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        sound(&source, &found);
        let fixed = located(&source.replace("(x) =>", "(x: number) =>"));
        assert!(!refused_at(&fixed).is_empty(), "{fixed:#?}");
        assert_eq!(refused_at(&found), refused_at(&fixed), "{found:#?}");
    }
}

#[test]
fn a_casts_type_an_error_writes_is_the_errors() {
    // A written type of an unknown name is its error's, not refused; a cast
    // of an unknown name's operand to a type of a part of its own refuses
    // the type, as the fixed program (`1 as number | symbol`) does.
    let (found, _) = beside_implicit_any("const v = f(1) as Nope;");
    assert!(found.is_empty(), "{found:?}");
    let source = "const v = nope as number | symbol;\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    let fixed = located("const v = 1 as number | symbol;\nfunction main(): void {}\n");
    assert_eq!(refused_at(&found), ["nope as number | symbol".to_string()]);
    assert_eq!(refused_at(&fixed), ["1 as number | symbol".to_string()]);
}

#[test]
fn an_error_under_a_directive_is_lowered_as_without_the_other_error() {
    // `nope2` under `@ts-ignore` is an unknown name in both programs, the
    // pin's error, which no directive hides: it covers its read beside
    // the error's value as beside a typed one, and the programs refuse the
    // same (`k2`'s parameter of `any`).
    for program in [
        "const v = f(1);\n// @ts-ignore\nconst w = v + nope2;",
        "const v = f(1);\n// @ts-ignore\nconst w = nope2 + v;",
        "// @ts-ignore\nconst w = 1 + nope2;",
        "const v = f(1);\n// @ts-ignore\nconst w = k2(v, nope2);\nfunction k2(a: any, b: any): number { return 1; }",
    ] {
        as_fixed(program);
    }
}

#[test]
fn an_error_under_a_directive_covers_its_line_as_in_the_fixed_program() {
    // The pin's error under the directive (no member of the name, an
    // element of no index, a call of a member of none), which no
    // directive hides, covers its line as in the program of no other
    // error: the programs refuse the same (a cast to `any` of its own).
    // None is an internal failure.
    for line in [
        "const y = o.nope;",
        "const y = o['nope'];",
        "const y = o.nope.x;",
        "const y = o.nope();",
        "const y = o.nope + 1;",
        "const y = (o.nope as any) + 1;",
        "const y = nope.x;",
        "const y = nope[0];",
        "const y = !nope;",
        "const y = nope ? 1 : 2;",
        "const y = `${nope}`;",
        "const y = typeof nope;",
    ] {
        as_fixed(&format!("const o = {{ a: 1 }};\n// @ts-ignore\n{line}"));
    }
    // An element access's key of the error type, likewise.
    for line in ["const y = o[nope];", "const y = o[nope] + 1;"] {
        as_fixed(&format!("const o = {{ a: 1 }};\n// @ts-ignore\n{line}"));
    }
    // A receiver's element of the error type beside the key's error: the
    // key's error covers the access, as in the fixed program.
    let source = "const f = (x) => x;\nconst a: Nope[] = [];\n// @ts-ignore\nconst w = a[nope2];\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    let fixed = located(&source.replace("Nope[]", "number[]"));
    assert_eq!(refused_at(&found), refused_at(&fixed));
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    // A line under a directive that holds no error: a value of the error
    // type there is its error's elsewhere (a declaration's written type),
    // not refused (the fixed program, of a known type, refuses nothing).
    for (program, fixed) in [
        (
            "function g(): Nope { return 1; }\n// @ts-ignore\nconst w = g();\nconst o = { w };",
            "function g(): number { return 1; }\n// @ts-ignore\nconst w = g();\nconst o = { w };",
        ),
        (
            "const a: Nope[] = [];\n// @ts-ignore\nconst w = a[0];\nconst o = [w, 1];",
            "const a: number[] = [];\n// @ts-ignore\nconst w = a[0];\nconst o = [w, 1];",
        ),
        (
            "function g(): Nope { return 1; }\n// @ts-ignore\nconst w = [g(), 1];",
            "function g(): number { return 1; }\n// @ts-ignore\nconst w = [g(), 1];",
        ),
    ] {
        let source = format!("{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        sound(&source, &found);
        let fixed = format!("{fixed}\nfunction main(): void {{}}\n");
        let fixed_found = located(&fixed);
        assert_eq!(refused_at(&found), refused_at(&fixed_found), "{program}");
        assert!(refused_at(&found).is_empty(), "{program}");
    }
    // A composite of such an element, likewise.
    for line in ["const y = [o.nope, 1];", "const y = { k: o.nope };"] {
        as_fixed(&format!("const o = {{ a: 1 }};\n// @ts-ignore\n{line}"));
    }
}

// ---------------------------------------------------------------------
// Narrowing by the flow (I-530)
// ---------------------------------------------------------------------

const PREDICATES: &str = "function isK(u: unknown): u is keyof Nope { return true; }\nfunction assertK(u: unknown): asserts u is keyof Nope {}\nconst u: unknown = 1;\n";

/// The refusal places of `program` beside predicates of a type an error
/// makes (`keyof Nope`) and beside ones of a known type (`keyof { a: 1 }`).
fn beside_error_predicates(program: &str) -> (Vec<String>, Vec<String>) {
    let source = format!("{PREDICATES}{program}\nfunction main(): void {{}}\n");
    let fixed = source.replace("Nope", "{ a: 1 }");
    let found = located(&source);
    sound(&source, &found);
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    same_other_errors(&fixed, &found, &fixed_found);
    (refused_at(&found), refused_at(&fixed_found))
}

fn narrowed_as_fixed(program: &str) {
    let (found, fixed) = beside_error_predicates(program);
    assert_eq!(found, fixed, "{program}");
}

#[test]
fn a_read_a_predicate_of_an_errors_type_narrows_is_the_errors() {
    let _trusted = common::trusting_guards();
    // Every place the checker's flow narrows a reference by a call: `if`,
    // `?:`, `&&`, `||`, `!`, `else`, a loop's condition, an early return,
    // an assertion, a `switch (true)` clause, a `const` alias of the call, a
    // closure in the narrowed block, a member reference.
    for program in [
        "if (isK(u)) { const o = [u]; }",
        "const o = isK(u) ? [u] : [];",
        "const o = isK(u) && [u];",
        "const o = !isK(u) || [u];",
        "if (isK(u) && u) { const o = [u]; }",
        "if (isK(u) || isK(u)) { const o = [u]; }",
        "if (!(!isK(u))) { const o = [u]; }",
        "if (!isK(u)) {} else { const o = [u]; }",
        "while (isK(u)) { const o = [u]; break; }",
        "for (; isK(u);) { const o = [u]; break; }",
        "do { } while (!isK(u)); const o = [u];",
        "function g(w: unknown) { if (!isK(w)) return 1; const o = [w]; return 2; }",
        "function h(w: unknown) { while (!isK(w)) { w = 1; } const o = [w]; return 1; }",
        "assertK(u); const o = [u];",
        "switch (true) { case isK(u): { const o = [u]; } }",
        "const ok = isK(u); if (ok) { const o = [u]; }",
        "if (isK(u)) { const g = () => [u]; }",
        "const o2: { p: unknown } = { p: 1 }; if (isK(o2.p)) { const w = [o2.p]; }",
        "for (const e of [u]) { if (isK(e)) { const o = [e]; } }",
        "const x2: string | boolean = 'a' as string | boolean; if (isK(x2)) { const o = [x2]; }",
        "let z = 1; if (isK(u)) { z = 2; const o = [u]; }",
        "if (isK(u)) { const a: number[] = []; a.push(1); const o = [u]; }",
        "if (isK(u)) { try { z0(); } finally { z0(); } const o = [u]; }\nfunction z0(): void {}",
        "if ((isK(u))!) { const o = [u]; }",
        "if (isK(u) satisfies boolean) { const o = [u]; }",
        "if ((0, isK(u))) { const o = [u]; }",
        "switch (1 as number) { case 1: if (isK(u)) { const o = [u]; } }",
        "let ok = isK(u); if (ok) { const o = [u]; }",
        "if (isK(u) === true) { const o = [u]; }",
        "if (isK(u) !== false) { const o = [u]; }",
        "if (false === isK(u)) {} else { const o = [u]; }",
        "let b = true; if (b = isK(u)) { const o = [u]; }",
        "let b = true; if (b &&= isK(u)) { const o = [u]; }",
        "if (isK(u) === false) { if (typeof u === 'symbol') { const o = [u]; } }",
        "if (isK(u) != true) { if (typeof u === 'symbol') { const o = [u]; } }",
        "const ok: boolean = isK(u); if (ok) { const o = [u]; }",
        // (Each side of a comparison is read as the checker's
        // `getReferenceCandidate` reads it: through parentheses, to a
        // comma's right operand, to an assignment's target.)
        "if (isK(u) === (true)) { const o = [u]; }",
        "if (((isK(u))) !== (false)) { const o = [u]; }",
        "if ((0, isK(u)) === true) { const o = [u]; }",
        "if (true === (0, isK(u))) { const o = [u]; }",
        "let b = true; if ((b = isK(u)) === true) { if (typeof u === 'symbol') { const o = [u]; } }",
        "let b = true; if ((b &&= isK(u)) !== false) { if (typeof u === 'symbol') { const o = [u]; } }",
        "let b = true; if (true == (b ||= isK(u))) { if (typeof u === 'symbol') { const o = [u]; } }",
    ] {
        narrowed_as_fixed(program);
    }
}

#[test]
fn a_read_a_predicate_narrows_on_some_ways_only_is_its_declarations() {
    let _trusted = common::trusting_guards();
    // A predicate's call as a statement, an assertion in a condition, the
    // `else` of a test, a join with a way the test does not narrow (after
    // the `if`, a `break`, an `||` of another test), a closure whose
    // variable is assigned after it: the checker's walk joins the declared
    // type in, which holds the narrowing, and the read is refused where the
    // fixed program refuses it (I-530).
    for program in [
        "isK(u); if (typeof u === 'symbol') { const o = [u]; }",
        "if (assertK(u)) {} if (typeof u === 'symbol') { const o = [u]; }",
        "function g(w: unknown) { if (isK(w)) { return 1; } if (typeof w === 'symbol') { const o = [w]; } return 2; }",
        "if (isK(u)) {} else if (typeof u === 'symbol') { const o = [u]; }",
        "if (isK(u)) { const p = [u]; } if (typeof u === 'symbol') { const o = [u]; }",
        "if (isK(u) || typeof u === 'symbol') { const o = [u]; }",
        "while (1 as number) { if (isK(u)) { break; } } if (typeof u === 'symbol') { const o = [u]; }",
        "for (const e of [1]) { if (!isK(u)) { continue; } } if (typeof u === 'symbol') { const o = [u]; }",
        "let w: unknown = 1; if (isK(w)) { const g = () => { if (typeof w === 'symbol') { const o = [w]; } }; } w = 2;",
        "switch (true) { case isK(u): case typeof u === 'symbol': { const o = [u]; } }",
        "switch (true) { case isK(u): break; default: if (typeof u === 'symbol') { const o = [u]; } }",
        "if (!(isK(u) && typeof u === 'symbol')) { if (typeof u === 'symbol') { const o = [u]; } }",
        "let x3: unknown = 1; x3 = 2; const ok = isK(x3); if (ok && typeof x3 === 'symbol') { const o = [x3]; }",
        // (The member read of a call that is `false`.)
        "const q = 'b' as string; if ((isK(u) && q)?.toString()) { if (typeof u === 'symbol') { const o = [u]; } }",
    ] {
        let (found, fixed) = beside_error_predicates(program);
        assert!(!fixed.is_empty(), "{program}");
        assert_eq!(found, fixed, "{program}");
    }
    // (The read past a join inside a narrowed block; the call's argument,
    // of a callee of the error's type, is not refused, I-543.)
    let (found, fixed) =
        beside_error_predicates("if (typeof u === 'symbol') { if (isK(u)) {} const o = [u]; }");
    assert!(found.contains(&"[u]".to_string()) && fixed.contains(&"[u]".to_string()));
    // Both operands narrow by the one predicate: on every way.
    for program in [
        "if (!(!isK(u) || !isK(u))) { const o = [u]; }",
        "if (!(isK(u) && typeof u === 'symbol')) {} else { const o = [u]; }",
        "switch (true) { case isK(u): case isK(u): { const o = [u]; } }",
        "if (isK(u)) { while (1 as number) { const o = [u]; } }",
        "const g2 = (w: unknown) => { if (isK(w)) { const h2 = () => [w]; } };",
    ] {
        narrowed_as_fixed(program);
    }
}

#[test]
fn a_read_past_its_narrowing_is_its_declarations() {
    let _trusted = common::trusting_guards();
    // After an assignment of the reference (or of what it is a member of),
    // after the narrowed block, in the `else` of the test: the read is of
    // the declared type, refused (or not) for itself.
    for program in [
        "let w: unknown = 1; if (isK(w)) { w = 2; const o = [w]; }",
        "const r: { p: unknown } = { p: 1 }; if (isK(r.p)) { r.p = 1; const w = [r.p]; }",
        "const r: { p: unknown } = { p: 1 }; if (isK(r.p)) { r.p = 1; const w = [r]; }",
        "if (isK(u)) { } const o = [u];",
        "if (isK(u)) { } else { const o = [u]; }",
        "let w: unknown = 1 as unknown as symbol; if (isK(w)) { } const o = [w, 1 as unknown as symbol];",
    ] {
        narrowed_as_fixed(program);
    }
}

#[test]
fn a_member_read_in_a_closure_is_not_narrowed_by_the_outer_test() {
    let _trusted = common::trusting_guards();
    // The checker narrows no member reference past a function's start: the
    // read is of the declared type.
    narrowed_as_fixed(
        "const o2: { p: unknown } = { p: 1 }; if (isK(o2.p)) { const g = () => [o2.p]; }",
    );
}

#[test]
fn a_const_alias_is_read_only_so_deep() {
    let _trusted = common::trusting_guards();
    // Five levels, as the checker's `inlineLevel`.
    let mut program = String::from("const c0 = isK(u);");
    for level in 1..8 {
        let _ = write!(program, " const c{level} = c{};", level - 1);
    }
    for level in [3, 7] {
        let _ = write!(program, " if (c{level}) {{ const o{level} = [u]; }}");
    }
    narrowed_as_fixed(&program);
}

// ---------------------------------------------------------------------
// Bodies, overloads, type queries (I-541)
// ---------------------------------------------------------------------

#[test]
fn a_body_inside_a_refused_construct_is_its_own() {
    for program in [
        "const g = () => { const a = [1 as unknown as symbol]; return f(1); };",
        "const o = { m(y = f(1)) { const a = [1 as unknown as symbol]; return 1; } };",
        "const g = <T,>(y = f(1)) => { const a = [1 as unknown as symbol]; return 1; };",
        "function h() { const g = () => { const a = [1 as unknown as symbol]; return f(1); }; return 1; }",
        &format!(
            "function k(o: unknown): number {{ return 1; }} k({{ m() {{ return {SYM}; }}, b: f(1) }});"
        ),
        &format!(
            "function k(o: unknown): number {{ return 1; }} k({{ p: () => {{ return {SYM}; }}, b: f(1) }});"
        ),
        &format!("const v = [() => {{ const a = [{SYM}]; return f(1); }}];"),
        &format!("const g = () => {{ function h() {{ return [{SYM}]; }} return f(1); }};"),
        &format!("const o = {{ m() {{ return [{SYM}]; }}, b: f(1) }};"),
        &format!("const o = {{ m() {{ const a = [{SYM}]; return 1; }}, b: f(1) }};"),
        &format!("const g = () => () => {{ const a = [{SYM}]; return f(1); }};"),
        &format!("const o = {{ p: {{ m() {{ const a = [{SYM}]; return f(1); }} }} }};"),
        &format!("const g = (y = f(1)) => {{ return [{SYM}]; }};"),
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn a_body_whose_function_is_mixed_is_its_constructs() {
    // A literal's method of a symbol result beside the error's part: the
    // method is refused for itself (its own part), the literal mixed.
    as_fixed(&format!(
        "const o = {{ m(): symbol {{ return {SYM}; }}, b: f(1) }}; const p = [o];"
    ));
}

#[test]
fn overloads_are_refused_for_their_syntax() {
    for program in [
        "class C { m(y: typeof f): void; m(): number; m(y?: any): any { return 1; } }",
        "class C { m(y: typeof f): void; m(): number; m(y?: any): any { return 1; } n(): symbol { return 1 as unknown as symbol; } }",
        "class C { constructor(y: typeof f); constructor() {} }",
        "class C { m(y: typeof f): void; m(y?: any): void {} }",
        "abstract class A { abstract m(y: typeof f): void; abstract m(): number; }",
        "class C { static m(y: typeof f): void; static m(y?: any): void {} }",
        "class C { m(y: typeof f): void; m(y?: any): void {} m(z?: any): void {} }",
    ] {
        covered_as_fixed(program);
    }
    // Constructors of no body, or of two, are overloads too.
    for program in [
        "class C { constructor(y: typeof f); constructor(); }",
        "class C { constructor(y: typeof f) {} constructor() {} }",
        "class C { m(y: typeof f): void; m(): void; }",
    ] {
        covered_as_fixed(program);
    }
    // A lone method or constructor of a covered parameter is the error's.
    for program in [
        "class C { m(y: typeof f): void; }",
        "class C { constructor(y: typeof f) {} }",
        "class C { m(y: typeof f): void {} }",
    ] {
        as_fixed(program);
    }
}

#[test]
fn a_type_querys_member_is_read() {
    for program in [
        format!("const q = {{ a: {SYM}, b: f(1) }}; type Q = typeof q.a; const r: Q[] = [];"),
        "class E { b: typeof this.x; constructor(public x: symbol) {} }".to_string(),
    ] {
        covered_as_fixed(&program);
    }
    for program in [
        "const q = { a: f(1) }; type Q = typeof q.a; const r: Q[] = [];",
        "const q = { a: { b: f(1) } }; const r: (typeof q.a.b)[] = [];",
    ] {
        as_fixed(program);
    }
    // A parameter property an error types makes the query the error's
    // (the fixed program, `x: number`, refuses nothing).
    for source in [
        "class E { b: typeof this.x; constructor(public x) {} }\nfunction main(): void {}\n",
        "class E { b!: typeof this.x; constructor(public x) {} }\nfunction main(): void {}\n",
        "class E { b: typeof this.x = 1 as any; constructor(public x = 1) {} }\nfunction main(): void {}\n",
    ] {
        let found = located(source);
        sound(source, &found);
        let fixed = located(&source.replace("public x)", "public x: number)"));
        assert_eq!(refused_at(&found), refused_at(&fixed), "{source}");
    }
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

/// The diagnostics of `source`, given in under 20 seconds.
fn bounded(source: &str) -> Vec<(String, String)> {
    let started = Instant::now();
    let found = located(source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    sound(source, &found);
    found
}

#[test]
fn many_narrowed_reads_past_many_tests_are_bounded() {
    // Each read's walk ends at the first test of its predicate's class
    // (all its declaration's): linear, each read the error's as in the
    // fixed program.
    let mut program = String::from("function g(w: unknown) {\n");
    for _ in 0..3_000 {
        program.push_str("if (isK(w)) { const o = [w]; }\n");
    }
    program.push_str("return 1; }");
    let source = format!("{PREDICATES}{program}\nfunction main(): void {{}}\n");
    let found = bounded(&source);
    let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
    assert_eq!(refused_at(&found), refused_at(&fixed));
    // Reads narrowed by other tests walk back to the one predicate's test
    // at the top: the walks share one budget.
    let mut source = String::from(PREDICATES);
    source.push_str("function g(w: unknown) {\nif (isK(w)) {}\n");
    for _ in 0..3_000 {
        source.push_str("if (typeof w === 'string') { const o = [w]; }\n");
    }
    source.push_str("return 1; }\nfunction main(): void {}\n");
    bounded(&source);
    // One condition of many calls, and a long `const` alias chain.
    let mut source = String::from(PREDICATES);
    source.push_str("if (");
    for _ in 0..3_000 {
        source.push_str("isK(u) && ");
    }
    source.push_str("u) { const o = [u]; }\nconst c0 = isK(u);\n");
    for level in 1..3_000 {
        let _ = writeln!(source, "const c{level} = c{};", level - 1);
    }
    source.push_str("if (c2999) { const o = [u]; }\nfunction main(): void {}\n");
    bounded(&source);
    // Many reads in one narrowed block, after a long prefix of other flow,
    // and a `switch (true)` of many clauses: one graph of the reference,
    // each read the error's as in the fixed program.
    for (prefix, reads) in [(0, 3_000), (5_000, 300)] {
        let mut program = String::from("let z = 0;\n");
        for _ in 0..prefix {
            program.push_str("z = 1;\n");
        }
        program.push_str("if (isK(u)) {\n");
        for read in 0..reads {
            let _ = writeln!(program, "const o{read} = [u];");
        }
        program.push('}');
        let source = format!("{PREDICATES}{program}\nfunction main(): void {{}}\n");
        let found = bounded(&source);
        let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
        assert_eq!(refused_at(&found), refused_at(&fixed));
    }
    // Many declarations, each tested once in one function: each read is
    // decided at its own test, whatever flow comes before (lets and
    // parameters).
    for parameters in [false, true] {
        let names: Vec<String> = (0..1_500).map(|index| format!("w{index}")).collect();
        let mut program = if parameters {
            format!(
                "function g({}) {{\n",
                names
                    .iter()
                    .map(|name| format!("{name}: unknown"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            let mut program = String::from("declare function get(): unknown;\nfunction g() {\n");
            for name in &names {
                let _ = writeln!(program, "let {name}: unknown = get();");
            }
            program
        };
        for name in &names {
            let _ = writeln!(program, "if (isK({name})) {{ const o{name} = [{name}]; }}");
        }
        program.push_str("return 1; }");
        let source = format!("{PREDICATES}{program}\nfunction main(): void {{}}\n");
        let found = bounded(&source);
        let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
        assert_eq!(refused_at(&found), refused_at(&fixed));
    }
    let mut source = String::from(PREDICATES);
    source.push_str("switch (true) {\n");
    for _ in 0..3_000 {
        source.push_str("case isK(u):\n");
    }
    source.push_str("{ const o = [u]; } }\nfunction main(): void {}\n");
    let found = bounded(&source);
    let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
    assert_eq!(refused_at(&found), refused_at(&fixed));
}

#[test]
fn many_bodies_and_wide_patterns_are_bounded() {
    let mut source = String::from("const f = (x) => x;\nconst o = { b: f(1)");
    for index in 0..5_000 {
        let _ = write!(source, ", m{index}() {{ const a = [{SYM}]; return 1; }}");
    }
    source.push_str(" };\n");
    let depth = 300;
    source.push_str("const p = ");
    for _ in 0..depth {
        source.push_str("{ q: () => { const a = [1]; return f(1); }, p: ");
    }
    source.push('1');
    for _ in 0..depth {
        source.push_str(" }");
    }
    source.push_str(";\n");
    let mut names = String::new();
    let mut values = String::new();
    for index in 0..10_000 {
        let _ = write!(names, "a{index}, ");
        let _ = write!(values, "a{index}: {SYM}, ");
    }
    let _ = writeln!(source, "const {{ {names} }} = {{ {values} b: f(1) }};");
    let mut elements = String::new();
    for index in 0..10_000 {
        let _ = write!(elements, "x{index}, ");
    }
    let values = format!("{SYM}, ").repeat(10_000);
    let _ = writeln!(source, "const [{elements}] = [{values} f(1)];");
    source.push_str("function main(): void {}\n");
    bounded(&source);
}

#[test]
fn the_guard_analysis_past_its_budgets_guards_nothing() {
    // One reference's analysis past its share (a condition of many
    // predicates, each a class, read by many tests): its reads are guarded
    // by nothing, the base's refusals beside the error, and a later
    // declaration's analysis goes on, as in the fixed program.
    let mut source = String::new();
    let predicates = 1_000;
    for index in 0..predicates {
        let _ = writeln!(
            source,
            "function isP{index}(u: unknown): u is keyof Nope {{ return true; }}"
        );
    }
    source.push_str(
        "const u: unknown = 1;
const ok = ",
    );
    let calls: Vec<String> = (0..predicates)
        .map(|index| format!("isP{index}(u)"))
        .collect();
    source.push_str(&calls.join(" && "));
    source.push_str(
        ";
",
    );
    for index in 0..150 {
        let _ = writeln!(source, "if (ok) {{ const o{index} = [u]; }}");
    }
    source.push_str(
        "const v: unknown = 1;
if (isP0(v)) { const q = [v]; }
function main(): void {}
",
    );
    let found = bounded(&source);
    let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
    assert_eq!(refused_at(&fixed), Vec::<String>::new());
    // (And, past the share, the last call's argument in the condition itself.)
    let mut unguarded = vec!["[u]".to_string(); 150];
    unguarded.push("u".to_string());
    assert_eq!(refused_at(&found), unguarded);
    // Past the whole budget (many functions of many parameters, each tested
    // past the others' tests): the first function's reads are guarded, as in
    // the fixed program, the last one's are guarded by nothing.
    let functions: String = (0..20)
        .map(|index| tested_function(&format!("g{index}"), (400, 0), ""))
        .collect();
    let source = format!("{TWO_PREDICATES}{functions}function main(): void {{}}\n");
    let found = bounded(&source);
    let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
    assert_eq!(refused_at(&fixed), Vec::<String>::new());
    let refused = refused_at(&found);
    assert!(!refused.contains(&"[g0w399]".to_string()), "{refused:?}");
    assert!(refused.contains(&"[g19w399]".to_string()), "{refused:?}");
}

/// Two predicates of a type an error made.
const TWO_PREDICATES: &str = "function isK(u: unknown): u is keyof Nope { return true; }
function isJ(u: unknown): u is keyof Nope { return true; }
";

/// The function `name`: past a body of `statements` statements, its
/// `parameters` parameters (`<name>w0`, …), each tested by [`TWO_PREDICATES`]
/// after `stray` (of its `$`), and read under each test.
fn tested_function(name: &str, (parameters, statements): (usize, usize), stray: &str) -> String {
    let names: Vec<String> = (0..parameters)
        .map(|index| format!("{name}w{index}"))
        .collect();
    let written: Vec<String> = names.iter().map(|one| format!("{one}: unknown")).collect();
    let mut source = format!(
        "function {name}({}): number {{\nlet z = 0;\n{}",
        written.join(", "),
        "z = 1;\n".repeat(statements)
    );
    for one in &names {
        let _ = writeln!(
            source,
            "{}if (isK({one})) {{ const o = [{one}]; }} else if (isJ({one})) {{ const p = [{one}]; }}",
            stray.replace('$', one)
        );
    }
    source.push_str("return z; }\n");
    source
}

/// The reads that two predicates guard past a long body, and past each
/// other's tests, are guarded however many they are (I-544).
#[test]
fn guards_past_a_long_body_and_many_tests_are_read() {
    for (parameters, statements, stray) in [
        (900, 8_000, ""),
        (200, 40_000, ""),
        (300, 30_000, "isJ($);\n"),
    ] {
        let function = tested_function("g", (parameters, statements), stray);
        let source = format!("{TWO_PREDICATES}{function}function main(): void {{}}\n");
        let found = bounded(&source);
        assert_eq!(
            refused_at(&found),
            Vec::<String>::new(),
            "{parameters} {statements}"
        );
    }
}

/// A join after each of many tests makes no later test be walked once for each
/// of them: the reads past them all are decided.
#[test]
fn guards_past_the_joins_of_many_tests_are_read() {
    for other in ["", " else { }"] {
        let mut source = String::new();
        let mut body = String::new();
        for index in 0..310 {
            let _ = writeln!(
                source,
                "function isP{index}(u: unknown): u is keyof Nope {{ return true; }}"
            );
            let _ = writeln!(body, "if (isP{index}(u)) {{ }}{other}");
        }
        for index in 0..50 {
            let _ = writeln!(body, "if (isP0(u)) {{ const o{index} = [u]; }}");
        }
        let _ = writeln!(
            source,
            "function g(u: unknown): number {{\n{body}return 1; }}\nfunction main(): void {{}}"
        );
        assert_eq!(refused_at(&bounded(&source)), Vec::<String>::new());
    }
}

/// A write of the name that a reference begins with after a comma ends its guard.
#[test]
fn a_write_ends_the_guard_of_a_reference_after_a_comma() {
    for (write, refused) in [("o = p;", true), ("p = o;", false)] {
        let source = format!(
            "type O = {{ k: unknown }};
function isK(u: unknown): u is keyof Nope {{ return true; }}
function h(o: O, p: O): void {{
  if (isK((0, o).k)) {{
    {write}
    if (typeof (0, o).k === \"symbol\") {{ const x = [(0, o).k]; }}
  }}
}}
function main(): void {{}}\n"
        );
        let places = refused_at(&bounded(&source));
        assert_eq!(!places.is_empty(), refused, "{write} {places:?}");
    }
}

/// One condition of many predicates guards what is read under it (I-544).
#[test]
fn a_condition_of_many_predicates_guards() {
    let mut source = String::new();
    let calls: Vec<String> = (0..1_000)
        .map(|index| {
            let _ = writeln!(
                source,
                "function isP{index}(u: unknown): u is keyof Nope {{ return true; }}"
            );
            format!("isP{index}(u)")
        })
        .collect();
    let _ = writeln!(
        source,
        "const u: unknown = 1;\nconst ok = {};\nif (ok) {{ const o = [u]; }}\nfunction main(): void {{}}",
        calls.join(" && ")
    );
    assert_eq!(refused_at(&bounded(&source)), Vec::<String>::new());
}

/// What the analysis passes over of other declarations hides nothing of the
/// read's own: a read is guarded as in the program of its declaration alone.
#[test]
fn the_flow_of_other_declarations_changes_no_guard() {
    // (Each between a test of `u` and a read of it; whether the read is still
    // guarded.)
    for (between, guarded) in [
        ("z = 1; side();", true),
        ("if (isK(v)) { z = 1; } else { z = 2; }", true),
        ("if (isK(v)) { z = 1; } else if (isJ(v)) { v = 2; }", true),
        ("while (isK(v)) { z = z + 1; }", true),
        (
            "switch (true) { case isK(v): z = 1; break; default: z = 2; }",
            true,
        ),
        ("v = z;", true),
        ("assertK(v);", true),
        ("u = z;", false),
        ("if (isK(v)) { u = z; } else { z = 2; }", false),
        ("while (isK(v)) { u = z; }", false),
        (
            "switch (true) { case isK(v): u = z; break; default: z = 2; }",
            false,
        ),
        ("for (u of [z]) { z = 1; }", false),
        ("[u] = [z];", false),
    ] {
        let source = format!(
            "function isK(u: unknown): u is keyof Nope {{ return true; }}
function isJ(u: unknown): u is keyof Nope {{ return true; }}
function assertK(u: unknown): asserts u is keyof Nope {{}}
function side(): void {{}}
function g(u: unknown, v: unknown): void {{
let z = 0;
if (isK(u)) {{ {between} const o = [u]; }}
}}
function main(): void {{}}
"
        );
        let found = bounded(&source);
        assert_eq!(refused_at(&found), Vec::<String>::new(), "{between}");
        // (Of a real `symbol`, the read is refused where it is guarded alone.)
        let real = source.replace("keyof Nope", "symbol");
        let refused = refused_at(&bounded(&real));
        assert_eq!(
            refused.contains(&"[u]".to_string()),
            guarded,
            "{between}: {refused:?}"
        );
    }
}

/// A program of `heavy` members of a `T`, each tested once by `isK` on a
/// top-level `o0` and read under its test, and a `v` declared after them
/// the same, then each member read narrowed in `blocks` blocks of a `const
/// o: T` of its own (reads of one key but of as many references, compared
/// in turn; after the tests, so that no checker's walk of a test's read
/// crosses the blocks).
fn shadowed_members(heavy: usize, blocks: usize) -> String {
    let mut source =
        String::from("function isK(u: unknown): u is keyof Nope { return true; }\ntype T = { ");
    for member in 0..heavy {
        let _ = write!(source, "a{member}: unknown; ");
    }
    let value: Vec<String> = (0..heavy).map(|member| format!("a{member}: 1")).collect();
    let value = format!("{{ {} }}", value.join(", "));
    let _ = writeln!(source, "}};\nconst o0: T = {value};\nconst v: unknown = 1;");
    for member in 0..heavy {
        let _ = writeln!(
            source,
            "if (isK(o0.a{member})) {{ const x = [o0.a{member}]; }}"
        );
    }
    source.push_str("if (isK(v)) { const q = [v]; }\n");
    for member in 0..heavy {
        for _ in 0..blocks {
            let _ = writeln!(
                source,
                "{{ const o: T = {value}; if (typeof o.a{member} === 'string') {{ const s = [o.a{member}]; }} }}"
            );
        }
    }
    source.push_str("function main(): void {}\n");
    source
}

#[test]
fn the_guard_analysis_grouping_past_its_budgets_guards_nothing() {
    // Reads of one key but of many references, each compared with the
    // groups before it: below the share every read is guarded as in the
    // fixed program; past it the declaration's reads are guarded by
    // nothing (the base's refusal `[o0.a0]`) and a later declaration is
    // guarded still; past the whole budget, in the grouping of the eighth,
    // the later declaration too is guarded by nothing.
    let mut past: Vec<String> = (0..8).map(|member| format!("[o0.a{member}]")).collect();
    past.push("[v]".to_string());
    for (heavy, blocks, refused) in [
        (1, 300, Vec::new()),
        (1, 1_600, vec!["[o0.a0]".to_string()]),
        (8, 1_600, past),
    ] {
        let source = shadowed_members(heavy, blocks);
        let found = bounded(&source);
        let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
        assert_eq!(refused_at(&fixed), Vec::<String>::new());
        assert_eq!(refused_at(&found), refused, "{heavy} {blocks}");
    }
    // References of as many keys (`oI.a` of a `const oI` each) are compared
    // only within their key: every read guarded, as in the fixed program.
    let mut source = String::from(
        "function isK(u: unknown): u is keyof Nope { return true; }\ntype T = { a: unknown };\nconst o0: T = { a: 1 };\nif (isK(o0.a)) { const x = [o0.a]; }\n",
    );
    for index in 1..2_000 {
        let _ = writeln!(
            source,
            "const o{index}: T = {{ a: 1 }};\nif (typeof o{index}.a === 'string') {{ const s{index} = [o{index}.a]; }}"
        );
    }
    source.push_str("function main(): void {}\n");
    let found = bounded(&source);
    let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
    assert_eq!(refused_at(&fixed), Vec::<String>::new());
    assert_eq!(refused_at(&found), Vec::<String>::new());
}

#[test]
fn many_conditions_of_deep_aliases_are_bounded() {
    // Each alias is searched once at each depth it is read through: the
    // conditions' search is linear, each read guarded as in the fixed
    // program.
    let mut source = String::from("function isK(u: unknown): u is keyof Nope { return true; }\n");
    for reference in 0..30 {
        let _ = writeln!(
            source,
            "const u{reference}: unknown = 1;\nconst a{reference}_0 = isK(u{reference});"
        );
        for level in 1..5 {
            let copies = vec![format!("a{reference}_{}", level - 1); 20].join(" && ");
            let _ = writeln!(source, "const a{reference}_{level} = {copies};");
        }
        let _ = writeln!(
            source,
            "if (a{reference}_4) {{ const o{reference} = [u{reference}]; }}"
        );
    }
    source.push_str("function main(): void {}\n");
    let found = bounded(&source);
    let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
    assert_eq!(refused_at(&found), refused_at(&fixed));
}

#[test]
fn a_pattern_of_many_elements_of_one_key_is_bounded() {
    // The elements of one key share one link of its properties: linear,
    // each element the error's as in the fixed program.
    let elements: Vec<String> = (0..10_000).map(|index| format!("a: x{index}")).collect();
    let values = vec!["a: f(1)"; 10_000].join(", ");
    let source = format!(
        "const f = (x) => x;\nconst {{ {} }} = {{ {values} }};\nfunction main(): void {{}}\n",
        elements.join(", ")
    );
    let found = bounded(&source);
    let fixed = bounded(&source.replace("(x) =>", "(x: number) =>"));
    let (found, fixed) = (refused_at(&found), refused_at(&fixed));
    assert_eq!(
        (found.len(), fixed.len()),
        (0, 0),
        "{:?} {:?}",
        found.first(),
        fixed.first()
    );
}

#[test]
fn many_reads_at_one_flow_node_under_many_classes_are_bounded() {
    // The classes are kept per flow node, shared by the reads there.
    let classes = 200;
    let mut source = String::new();
    for index in 0..classes {
        let _ = writeln!(
            source,
            "function isP{index}(u: unknown): u is keyof Nope {{ return true; }}"
        );
    }
    source.push_str("const u: unknown = 1;\nif (");
    let calls: Vec<String> = (0..classes).map(|index| format!("isP{index}(u)")).collect();
    source.push_str(&calls.join(" && "));
    source.push_str(") { const o = [");
    source.push_str(&"u, ".repeat(50_000));
    source.push_str("]; }\nfunction main(): void {}\n");
    let found = bounded(&source);
    let fixed = bounded(&source.replace("Nope", "{ a: 1 }"));
    assert_eq!(refused_at(&found), refused_at(&fixed));
}

/// A program of an error, then a function of `parameters` type parameters
/// all named in its return type and a rest of a type of `keys` keys naming
/// none, called `calls` times with `arguments` arguments.
fn wide_generic_calls(parameters: usize, keys: usize, calls: usize, arguments: usize) -> String {
    let names: Vec<String> = (0..parameters).map(|index| format!("T{index}")).collect();
    let keys: Vec<String> = (0..keys).map(|index| format!("k{index}: number")).collect();
    let mut source = String::from("const zz: Nope = 1 as any;\n");
    let _ = writeln!(
        source,
        "function f<{}>(...xs: (number | {{ {} }})[]): [{}] {{ return null as any; }}",
        names.join(", "),
        keys.join("; "),
        names.join(", ")
    );
    let arguments = vec!["1"; arguments].join(", ");
    for _ in 0..calls {
        let _ = writeln!(source, "f({arguments});");
    }
    source.push_str("function main(): void {}\n");
    source
}

#[test]
fn many_calls_of_a_wide_inferring_signature_are_bounded() {
    // What a call's target signature names is read once per signature, not
    // at each call or argument.
    for (parameters, keys, calls, arguments) in [(1_000, 1, 4_000, 1), (1_000, 1_000, 1, 2_000)] {
        let source = wide_generic_calls(parameters, keys, calls, arguments);
        let found = bounded(&source);
        let fixed = bounded(&source.replace("Nope", "number"));
        assert_eq!(refused_at(&found), refused_at(&fixed));
    }
}
