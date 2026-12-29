//! Row `any-ban` (the operator's O-04; PRF-015, `any_rules`): `submilli`
//! mode rejects `any` (STC0065), once where it comes into the program: at
//! each written `any`, and at the innermost expression the checker types
//! with an `any` that no written `any` and no error gave it (a read
//! TypeScript narrows to one, a call of a value of no call signature, a
//! declaration of another file). TypeScript's implicit `any` is its own
//! error; an `any` an error makes is the error's; the uses of a rejected
//! `any` are the error's too, with no refusal of the lowering's (I-287,
//! I-419, I-035, I-177).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const WRITTEN: &str = "The type 'any' is excluded from this language profile.";
const WRITTEN_REPAIR: &str = "write the type the value holds: a concrete type, an interface, or `unknown`, which is narrowed before it is used";
const NARROWED_REPAIR: &str = "the test narrows to the type it names, and an `instanceof` test of a generic class names its type arguments `any`: declare the value with a type that holds the instance's type arguments (`Map<string, number> | string`), which the test then narrows to, and write no `any` in a type predicate";
const UNTYPED_CALL_REPAIR: &str =
    "give the value a function type (`(x: number) => string`) before calling it";
const MADE_REPAIR: &str =
    "write the type the value holds: a concrete type, an interface, or `unknown`";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::ALL, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

type Found = (String, String, Vec<String>);

/// Each diagnostic of `source`: the text it spans, its message and help.
fn found(source: &str) -> Vec<Found> {
    diagnostics(source)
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

fn written() -> Found {
    (
        "any".to_string(),
        WRITTEN.to_string(),
        vec![WRITTEN_REPAIR.to_string()],
    )
}

fn narrowed(read: &str, ty: &str) -> Found {
    (
        read.to_string(),
        format!(
            "TypeScript narrows '{read}' here to '{ty}', whose 'any' is excluded from this language profile."
        ),
        vec![NARROWED_REPAIR.to_string()],
    )
}

fn untyped_call(call: &str, callee: &str) -> Found {
    (
        call.to_string(),
        format!(
            "TypeScript types this call 'any', as its callee's type '{callee}' has no call signature; 'any' is excluded from this language profile."
        ),
        vec![UNTYPED_CALL_REPAIR.to_string()],
    )
}

fn made(at: &str, ty: &str) -> Found {
    (
        at.to_string(),
        format!(
            "TypeScript types this expression '{ty}', whose 'any' is excluded from this language profile."
        ),
        vec![MADE_REPAIR.to_string()],
    )
}

/// The messages of `source`'s diagnostics that are not the rule's.
fn others(source: &str) -> Vec<(String, String)> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| !message.contains("'any' is excluded from this language profile"))
        .map(|(at, message, _)| (at, message))
        .collect()
}

#[test]
fn each_written_any_is_rejected_at_its_keyword() {
    for program in [
        "const a: any = 1;\nconsole.log(a);\n",
        "const a = 1 as any;\nconsole.log(a);\n",
        "const a = <any>1;\nconsole.log(a);\n",
        "function id<T>(x: T): T { return x; }\nconst a = id<any>(1);\nconsole.log(a);\n",
        "const a: any[] = [];\nconsole.log(a.length);\n",
        "function f(cb: (x: any) => number): number { return cb(1); }\nconsole.log(f((x) => 1));\n",
        "interface R { [k: string]: any }\nfunction f(r: R): number { return 1; }\nconsole.log(f({}));\n",
        "type A = any;\nconst a: A = 1;\nconsole.log(a);\n",
        "function f<T = any>(x: T): T { return x; }\nconsole.log(f(1));\n",
        "const a = new Map<string, any>();\nconsole.log(a.size);\n",
        "function f(): any { return 1; }\nconsole.log(f());\n",
        "const a = 1 satisfies any;\nconsole.log(a);\n",
        "try { console.log(1); } catch (e: any) { console.log(e.message); }\n",
    ] {
        assert_eq!(found(program), [written()], "{program}");
    }
}

#[test]
fn a_call_of_a_signature_declared_with_a_written_any_is_its_keywords() {
    // (Round 14's rust review.) A call, a `new` or a tag whose callee's
    // type does not hold the `any` (an interface's call or construct
    // signature): the signature's declaration is in the sources, so the
    // call is the keyword's error, no finding of its own.
    for program in [
        "interface F { (): any }\nconst f: F = () => 1;\nconst n: number = f();\nconsole.log(n);\n",
        "interface KC { new (): { v: any } }\nconst K: KC = class { v = 1; };\nconst n: number = new K().v;\nconsole.log(n);\n",
        "interface T { (s: readonly string[]): any }\nconst tag: T = (s) => s.length;\nconst n: number = tag`a`;\nconsole.log(n);\n",
    ] {
        assert_eq!(rule(program), [written()], "{program}");
    }
}

#[test]
fn two_written_anys_are_two_errors_in_their_order() {
    let source = "const a: any = 1 as any;\nconsole.log(a);\n";
    assert_eq!(found(source), [written(), written()]);
}

#[test]
fn the_uses_of_a_written_any_are_its_errors() {
    // I-287: the closure's result and the member read are the annotation's
    // error, no refusal of their own.
    for program in [
        "function main(): number { let x: any = \"ab\"; const g = () => x; const n: number = x.length; return n + (g() ? 0 : 1); }\nconsole.log(main());\n",
        "function main(): number { try { throw new Error(\"ab\"); } catch (e: any) { const g = () => e; const n: number = e.message.length; return n + (g() ? 0 : 1); } }\nconsole.log(main());\n",
        // I-419: a spread of `any` into a rest of a union.
        "function g<T>(...xs: [T, number] | [string, string]): number { return xs.length; }\nfunction main(v: number[]): number { return g(...v as any); }\nconsole.log(main([1]));\n",
        // A callback's parameter its context gives `any`.
        "function f(cb: (x: any) => number): number { return cb(1); }\nfunction main(): number { return f((x) => x.a); }\nconsole.log(main());\n",
        // An alias of `any`, written in a cast.
        "type A = any;\nfunction g(x: unknown): number { const y = x as A; return y; }\nconsole.log(g(1));\n",
    ] {
        assert_eq!(found(program), [written()], "{program}");
    }
    // An index signature's and a method's written `any`, read: the two
    // keywords alone.
    let source = "interface R { [k: string]: any; m(): any }\nfunction f(r: R): number { const v: number = r[\"a\"]; const w: number = r.m(); return v + w; }\nconsole.log(f({ m: () => 1 }));\n";
    assert_eq!(found(source), [written(), written()], "{source}");
}

#[test]
fn a_read_instanceof_narrows_to_erased_type_arguments_is_rejected() {
    // I-035: `instanceof Map` gives `Map<any, any>`, of each read it
    // narrows; its uses are the reads' errors.
    let source = "function f(v: unknown): number { if (v instanceof Map) { v.set(1, 2); return v.size; } return 0; }\nconsole.log(f(new Map<number, number>()));\n";
    assert_eq!(
        found(source),
        [
            narrowed("v", "Map<any, any>"),
            narrowed("v", "Map<any, any>")
        ]
    );
    // A script's generic class (INT-064's `Box<any>`).
    let source = "class Box<T> { constructor(public v: T) {} }\nfunction f(x: unknown): number { if (x instanceof Box) { return x.v; } return 0; }\nconsole.log(f(new Box(1)));\n";
    assert_eq!(found(source), [narrowed("x", "Box<any>")]);
    // A member narrowed so.
    let source = "class Box<T> { constructor(public v: T) {} }\nfunction f(o: { p: unknown }): number { if (o.p instanceof Box) { return o.p.v; } return 0; }\nconsole.log(f({ p: new Box(1) }));\n";
    assert_eq!(found(source), [narrowed("o.p", "Box<any>")]);
    // `this` narrowed to a generic subclass.
    let source = "class Box<T> { m(): number { if (this instanceof Sub) { return this.w; } return 0; } }\nclass Sub<U> extends Box<U> { w: number = 1; }\nconsole.log(new Sub<number>().m());\n";
    assert_eq!(found(source), [narrowed("this", "this & Sub<any>")]);
    // `this` of a static member (the class), of a `this` parameter and of
    // an object literal's method (the literal's type, its context's).
    let source = "class Box<T> { v?: T; }\nclass K { static m(): boolean { if (this instanceof Box) { return this.v === undefined; } return false; } }\nconsole.log(K.m());\n";
    // (Beside the lowering's own refusal of the class read as a value,
    // which the fixed program keeps.)
    let rule: Vec<Found> = found(source)
        .into_iter()
        .filter(|(_, message, _)| message.contains("'any'"))
        .collect();
    assert_eq!(rule, [narrowed("this", "typeof K & Box<any>")]);
    // (A `this` parameter beside, which the lowering refuses: O-60.)
    let source = "class Box<T> { v?: T; }\nfunction f(this: unknown): boolean { if (this instanceof Box) { return this.v === undefined; } return false; }\nconsole.log(f);\n";
    let rule: Vec<Found> = found(source)
        .into_iter()
        .filter(|(_, message, _)| message.contains("'any'"))
        .collect();
    assert_eq!(rule, [narrowed("this", "Box<any>")]);
    let source = "class Box<T> { v?: T; }\nconst o = { m(): boolean { if (this instanceof Box) { return this.v === undefined; } return false; } };\nconsole.log(o.m());\n";
    // (A `this` outside a class is O-60's error alone, at each.)
    let all: Vec<String> = found(source)
        .into_iter()
        .map(|(_, message, _)| message)
        .collect();
    assert_eq!(all, [common::THIS_OUTSIDE_CLASS; 2]);
    // A `this` its declared type gives no `any`, read: none.
    let source = "class Box<T> { v?: T; m(): boolean { return this.v === undefined; } }\nconsole.log(new Box<number>().m());\n";
    assert_eq!(found(source), []);
}

#[test]
fn a_narrowing_to_a_type_the_value_holds_is_no_any() {
    // The declared type holds the instance's type arguments, or the class
    // has none: TypeScript narrows to it.
    for program in [
        "class Box<T> { constructor(public v: T) {} }\nfunction f(x: Box<number> | string): number { if (x instanceof Box) { return x.v; } return 0; }\nconsole.log(f(\"a\"));\n",
        "class C { v: number = 1; }\nfunction f(x: unknown): number { if (x instanceof C) { return x.v; } return 0; }\nconsole.log(f(new C()));\n",
        "function f(v: unknown): boolean { return v instanceof Map; }\nconsole.log(f(1));\n",
        // A generic class's value, whose `prototype` is no read.
        "function f(): Map<string, number> { return new Map<string, number>(); }\nconsole.log(f().size, typeof Map);\n",
    ] {
        assert_eq!(found(program), [], "{program}");
    }
}

#[test]
fn a_call_of_a_value_of_no_call_signature_is_rejected() {
    // A callee of the type `Function` (the name the checker's, STC0027,
    // row `absent-globals`).
    let source = "function f(v: Function): number { const r: number = v(); return r; }\nconsole.log(f(() => 1));\n";
    assert_eq!(rule(source), [untyped_call("v()", "Function")]);
    // A tagged template's callee is its tag.
    let source = "function f(v: Function): number { const r: number = v`a`; return r; }\nconsole.log(f(() => 1));\n";
    assert_eq!(rule(source), [untyped_call("v`a`", "Function")]);
    // A value narrowed to `Function` is row `no-function-type`'s error
    // (STC0072, PRF-017), within the call, so the call's `any` is its.
    let source = "function f(v: unknown): number { if (typeof v === \"function\") { const r: number = v(); return r; } return 0; }\nconsole.log(f(() => 1));\n";
    assert_eq!(rule(source), []);
    assert_eq!(found(source).len(), 1, "{:?}", found(source));
    assert_eq!(found(source)[0].0, "v");
}

#[test]
fn an_element_read_narrowed_by_its_key_is_rejected_where_it_is_narrowed() {
    // (The guard audit.) An element access whose key names a property is
    // narrowed inside the indexed access: its finding is the narrowed
    // read's, as of `o.p`, by a literal key and by a constant's.
    for (read, key) in [("o[\"p\"]", "\"p\""), ("o[k]", "k")] {
        let source = format!(
            "class Box<T> {{\n  v?: T;\n}}\nconst k = \"p\";\nfunction f(o: {{ p: unknown }}): boolean {{\n  if (o[{key}] instanceof Box) {{\n    const q = o[{key}];\n    return q === undefined;\n  }}\n  return false;\n}}\nconsole.log(f({{ p: 1 }}));\n"
        );
        assert_eq!(found(&source), [narrowed(read, "Box<any>")], "{read}");
    }
    // Not narrowed, the property's own `any` is the written one's.
    let source = "function f(o: { p: any }): number {\n  const q: number = o[\"p\"];\n  return q;\n}\nconsole.log(f({ p: 1 }));\n";
    assert_eq!(found(source), [written()]);
}

#[test]
fn an_implicit_any_is_typescripts_error_alone() {
    // TS7006 (`strict`), its uses no refusal.
    let source = "function f(x) { return x.a; }\nconsole.log(f(1));\n";
    assert_eq!(
        others(source),
        [(
            "x".to_string(),
            "Parameter 'x' implicitly has an 'any' type.".to_string()
        )]
    );
    assert_eq!(found(source).len(), 1);
}

#[test]
fn an_any_an_error_makes_is_the_errors() {
    // I-177: a spread of an unresolved name is TypeScript's `any`, and so
    // is the literal: the error's, and its reads no refusal.
    let source = "function main(): number { const o = { ...nope, a: 1 }; return o.a; }\nconsole.log(main());\n";
    let at: Vec<(String, String)> = found(source)
        .into_iter()
        .map(|(at, message, _)| (at, message))
        .collect();
    assert_eq!(
        at,
        [("nope".to_string(), "Cannot find name 'nope'.".to_string())]
    );
    // An error inside an expression of an `any`: none of the rule's.
    let source = "function f(v: unknown): number { if (v instanceof Map) { return v.get(nope); } return 0; }\nconsole.log(f(1));\n";
    let rule: Vec<Found> = found(source)
        .into_iter()
        .filter(|(_, message, _)| message.contains("'any'"))
        .collect();
    assert_eq!(rule, [narrowed("v", "Map<any, any>")]);
}

#[test]
fn an_any_another_rule_rejects_is_that_rules() {
    // I-343: an object literal's method of no return annotation, whose
    // result `super`'s read types `any` (O-154, STC0037): that error
    // alone, and the method's calls no refusal.
    let source = "const o = { k() { return super.toString(); } };\nconsole.log(o.k());\nconsole.log(o.k().length);\n";
    let all = found(source);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].0, "super.toString", "{all:?}");
}

#[test]
fn a_yields_value_is_no_finding() {
    // A generator of no return type: TypeScript's implicit `any` of the
    // value it is resumed with, its error TS7057 where the value is used,
    // and none where it is not; none of the rule's.
    let source =
        "function* g() { const x = yield 1; console.log(x); yield 2; }\nconsole.log(g());\n";
    let rule: Vec<Found> = found(source)
        .into_iter()
        .filter(|(_, message, _)| message.contains("'any' is excluded"))
        .collect();
    assert_eq!(rule, []);
}

#[test]
fn an_evolving_marker_is_no_any() {
    // `let x;` and `[]`'s declared types are TypeScript's evolving markers,
    // which the flow walk types (row `no-evolving-any`).
    for program in [
        "function main(): number { const xs = []; xs.push(1); return xs.length + xs[0]; }\nconsole.log(main());\n",
        "function main(): number { let x; x = 1; return x; }\nconsole.log(main());\n",
    ] {
        assert_eq!(found(program), [], "{program}");
    }
}

#[test]
fn an_unreachable_read_of_an_evolving_variable_is_rejected() {
    // (Round 1's rust review.) Where the read is unreachable, the flow walk
    // gives back the declared marker, which TypeScript reads as `any`
    // with no error (the pin reports nothing): the read is the finding.
    // (After every write, so row `no-evolving-any` holds nothing, D-884.)
    let program = "function main(): number { const xs = []; xs.push(1); xs.push(2); do { break; } while (xs); const n: number = xs[0]; return n; }\nconsole.log(main());\n";
    let all: Vec<(String, String)> = diagnostics(program)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (program[start..end].to_string(), diagnostic.message.clone())
        })
        .collect();
    assert_eq!(
        all,
        [(
            "xs".to_string(),
            "TypeScript types this expression 'any[]', whose 'any' is excluded from this language profile.".to_string()
        )]
    );
    // Reachable, the same condition reads the array the walk types.
    let program = "function main(): number { const xs = []; xs.push(1); do { console.log(1); } while (xs.length === 0); xs.push(2); const n: number = xs[0]; return n; }\nconsole.log(main());\n";
    assert_eq!(found(program), []);
}

#[test]
fn many_anys_and_deep_expressions_are_walked_in_linear_time() {
    // The walk visits each node once (an explicit stack), each recorded
    // type is asked once whether it holds `any`, and each symbol once
    // whether the caller declares it.
    let timed = |count: usize| {
        let mut source = String::new();
        for index in 0..count {
            writeln!(
                source,
                "function f{index}(v: unknown): number {{ const a: any = {index}; if (v instanceof Map) {{ return v.size + a; }} return 0; }}"
            )
            .unwrap();
        }
        source.push_str("console.log(f0(1));\n");
        let start = Instant::now();
        let found = diagnostics(&source);
        (start.elapsed(), found.len())
    };
    let (small, small_found) = timed(250);
    let (large, large_found) = timed(2_000);
    assert_eq!(small_found, 500);
    assert_eq!(large_found, 4_000);
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} for 250, {large:?} for 2,000"
    );
    // A deep expression whose innermost leaf holds `any`: one finding.
    let deep = |depth: usize| {
        let mut source =
            String::from("function main(v: unknown): number { if (v instanceof Map) { return ");
        for _ in 0..depth {
            source.push_str("(1 + ");
        }
        source.push_str("v.size");
        for _ in 0..depth {
            source.push(')');
        }
        source.push_str("; } return 0; }\nconsole.log(main(1));\n");
        let start = Instant::now();
        let found = diagnostics(&source);
        (start.elapsed(), found.len())
    };
    let (small, small_found) = deep(100);
    let (large, large_found) = deep(800);
    assert_eq!(small_found, 1);
    assert_eq!(large_found, 1);
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} at depth 100, {large:?} at depth 800"
    );
}

// ---------------------------------------------------------------------
// Each guard's two sides (PRF-015's guard audit)
// ---------------------------------------------------------------------

const CIRCULAR_REPAIR: &str =
    "read the name after its declaration, or annotate the pattern with its type";

fn circular(read: &str) -> Found {
    (
        read.to_string(),
        format!(
            "TypeScript reads '{read}' here as 'any', its type waiting for the pattern's initializer where this default is checked, and types the expression its value reaches 'any' from it; 'any' is excluded from this language profile."
        ),
        vec![CIRCULAR_REPAIR.to_string()],
    )
}

/// The rule's diagnostics of `source` alone.
fn rule(source: &str) -> Vec<Found> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| message.contains("'any' is excluded from this language profile"))
        .collect()
}

#[test]
fn a_warning_within_an_expression_does_not_hide_its_finding() {
    // Only an error within an expression makes its `any` the error's: the
    // warning of an inert suppression directive does not.
    let source = "function f(v: Function): number {\n  const r: number = v\n    // @ts-ignore\n    ().length;\n  return r;\n}\nconsole.log(f(() => \"a\"));\n";
    assert_eq!(
        rule(source),
        [untyped_call("v\n    // @ts-ignore\n    ()", "Function")]
    );
    assert_eq!(
        others(source),
        [
            (
                "Function".to_string(),
                "`Function` is not available in Submilli".to_string()
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                    .to_string()
            )
        ]
    );
}

#[test]
fn an_any_the_context_holds_is_the_contexts() {
    // A narrowed read passed where a written `any` is expected: the
    // keyword alone; where `unknown` is expected, the read.
    let program = |param: &str| {
        format!(
            "class Box<T> {{ constructor(public v: T) {{}} }}\nfunction take(x: {param}): number {{ return 1; }}\nfunction f(x: unknown): number {{ if (x instanceof Box) {{ return take(x); }} return 0; }}\nconsole.log(f(new Box(1)));\n"
        )
    };
    assert_eq!(found(&program("any")), [written()]);
    assert_eq!(found(&program("unknown")), [narrowed("x", "Box<any>")]);
}

#[test]
fn a_read_of_a_variable_typed_by_its_assignments_is_the_assigned_values() {
    // `let y;` and `const xs = []` hold the narrowed `v` they are given:
    // the finding is `v`'s, not their reads'.
    for source in [
        "function f(v: unknown): number { let y; if (v instanceof Map) { y = v; return y.size; } return 0; }\nconsole.log(f(1));\n",
        "function f(v: unknown): number { const xs = []; if (v instanceof Map) { xs.push(v); } return xs.length; }\nconsole.log(f(1));\n",
    ] {
        assert_eq!(found(source), [narrowed("v", "Map<any, any>")], "{source}");
    }
}

#[test]
fn a_narrowing_of_a_declared_type_that_holds_any_is_the_written_anys() {
    // The declared type holds the `any` the narrowing gives: no narrowing
    // makes it, of a name or of `this` (the lowering's refusal of `this`
    // outside a class beside, O-60).
    let source = "class Box<T> { constructor(public v: T) {} }\nfunction f(x: Box<any> | string): number { if (x instanceof Box) { return x.v; } return 0; }\nconsole.log(f(\"a\"));\n";
    assert_eq!(found(source), [written()]);
    let source = "class Box<T> { v?: T; }\nfunction f(this: Box<any> | string): boolean { if (this instanceof Box) { return this.v === undefined; } return false; }\nconsole.log(f);\n";
    assert_eq!(rule(source), [written()]);
}

#[test]
fn this_narrowed_in_an_arrow_or_a_parameters_default_is_the_classs() {
    // `this` of an arrow is its enclosing method's, and of a parameter's
    // default the class instance: narrowed there.
    for source in [
        "class Box<T> { v?: T; }\nclass K { m(): boolean { const g = () => { if (this instanceof Box) { return this.v === undefined; } return false; }; return g(); } }\nconsole.log(new K().m());\n",
        "class Box<T> { v?: T; }\nclass K { m(b: boolean = this instanceof Box ? this.v === undefined : false): boolean { return b; } }\nconsole.log(new K().m());\n",
    ] {
        assert_eq!(
            found(source),
            [narrowed("this", "this & Box<any>")],
            "{source}"
        );
    }
}

#[test]
fn a_private_names_brand_check_is_no_finding() {
    // `#x in o`: TypeScript types the private name `any`, no value.
    let source = "class C { #x = 1; static has(o: object): boolean { return #x in o; } }\nconsole.log(C.has(new C()));\n";
    assert_eq!(found(source), []);
}

#[test]
fn a_read_through_a_constraint_of_the_callers_is_the_written_anys() {
    // Through a type parameter whose constraint has the index signature:
    // the receiver holds no `any`, the read the written one's.
    let source = "interface R { [k: string]: any }\nfunction f<T extends R>(r: T): number { const v: number = r[\"a\"]; return v; }\nconsole.log(f({}));\n";
    assert_eq!(rule(source), [written()]);
    // A member of the caller's so: the written `any` alone.
    let source = "interface R { p: any }\nfunction f<T extends R>(r: T): number { const v: number = r.p; return v; }\nconsole.log(f({ p: 1 }));\n";
    assert_eq!(found(source), [written()]);
}

#[test]
fn a_function_or_a_cast_of_a_written_alias_of_any_is_the_aliass() {
    // The alias's keyword alone: a function's type is its parameters' and
    // a cast's its written type's, no `any` of their own.
    for source in [
        "type A = any;\nconst g = (x: A): number => 1;\nconsole.log(g(1));\n",
        "type A = any;\nconst g = function (x: A): number { return 1; };\nconsole.log(g(1));\n",
        "type A = any;\nfunction g(x: unknown): number { const y = <A>x; return y; }\nconsole.log(g(1));\n",
    ] {
        assert_eq!(found(source), [written()], "{source}");
    }
}

#[test]
fn a_circular_reads_place_with_an_error_is_the_errors() {
    // TS7053 at the place the read's `any` reaches: that error alone; a
    // place of no error, the read's finding.
    let id = "function id<T>(x: T): T {\n  return x;\n}\n";
    let source = format!(
        "{id}const o: {{ a: number }} = {{ a: 1 }};\nconst [s, t = id(o[s])] = id([\"a\"]);\nfunction main(): void {{}}\n"
    );
    assert_eq!(rule(&source), []);
    assert_eq!(
        others(&source),
        [(
            "o[s]".to_string(),
            "Element implicitly has an 'any' type because expression of type 'any' can't be used to index type '{ a: number; }'.".to_string()
        )]
    );
    let source = format!(
        "{id}const [s, t = id((s || \"d\") as string)] = id([\"x\"]);\nfunction main(): void {{}}\n"
    );
    assert_eq!(found(&source), [circular("s")]);
}

#[test]
fn a_dropped_value_of_no_logical_assignment_is_rejected() {
    // A call of a value of no call signature as a statement: its value is
    // dropped, but it is no logical assignment of an evolving variable.
    let source = "function f(v: Function): void { v(); }\nf(() => 1);\n";
    assert_eq!(rule(source), [untyped_call("v()", "Function")]);
}

#[test]
fn a_written_any_inside_a_construct_the_gate_rejects_is_the_gates() {
    // A `var`'s written `any`: the gate's error alone; a `let`'s, the
    // rule's.
    let source = "var x: any = 1;\nconsole.log(x);\n";
    assert_eq!(
        others(source),
        [(
            "var".to_string(),
            "'var' declarations are excluded from this language profile.".to_string()
        )]
    );
    assert_eq!(rule(source), []);
    assert_eq!(found("let x: any = 1;\nconsole.log(x);\n"), [written()]);
}

#[test]
fn a_non_null_read_of_a_variable_typed_by_its_assignments_is_rejected() {
    // (Round 2's behavior review.) Under `!` TypeScript reads such a
    // variable with `undefined` as its initial type and, where the flow
    // walk does not type it (a closure assigns it), as `any` with no error
    // (`isAutomaticTypeInNonNull`, the pin's `callbackAssignedNonNull`):
    // the rule's error, at the read.
    let source = "function initialize(cb: (s: string) => void): void { cb(\"s\"); }\nfunction main(): number { let got; initialize(v => { got = v; }); const n: number = got!; return n; }\nconsole.log(main());\n";
    assert_eq!(others(source), []);
    assert_eq!(rule(source).len(), 1, "{:?}", found(source));
    // Where the walk types it, the read is of its type.
    let source = "function main(): number { let got; got = 1; const n: number = got!; return n; }\nconsole.log(main());\n";
    assert_eq!(found(source), []);
}

fn pattern(at: &str, ty: &str) -> Found {
    (
        at.to_string(),
        format!(
            "TypeScript types this parameter's pattern '{ty}', whose 'any' is excluded from this language profile."
        ),
        vec!["annotate the parameter with the type it holds (`([]: number[]) => …`)".to_string()],
    )
}

#[test]
fn a_parameters_array_pattern_typescript_types_with_any_is_rejected() {
    // (Round 2's behavior review.) An empty pattern's `Iterable<any>` and an
    // omitted element's `any`, which TypeScript reports no error of.
    let source = "function f([]): number { return 1; }\nconsole.log(1);\n";
    assert_eq!(
        found(source),
        [pattern("[]", "Iterable<any, void, undefined>")]
    );
    let source = "const g = ([,]): number => 1;\nconsole.log(g([1]));\n";
    assert_eq!(found(source), [pattern("[,]", "[any?]")]);
    // The context's type, an annotation, an initializer: no `any` made.
    for source in [
        "const g: (a: number[]) => number = ([]) => 1;\nconsole.log(g([1]));\n",
        "const g = ([]: number[]): number => 1;\nconsole.log(g([1]));\n",
        "const g = ([a] = [1]): number => a;\nconsole.log(g());\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
    // An element of an implicit `any` is TypeScript's error alone.
    let source = "const g = ([a]): number => 1;\nconsole.log(g([1]));\n";
    assert_eq!(rule(source), []);
}

#[test]
fn each_guard_of_the_innermost_expression_holds_its_side() {
    // (Round 14's guard audit.) A written `any` below a parameter's
    // pattern, an unrecorded node (a type argument's `any[]`), and a
    // non-`any` recorded operand each pass the mark up: the keyword's or
    // the narrowed read's alone, no finding at the pattern, the
    // construction or the call above.
    for (source, expected) in [
        (
            "const g = ([a = <any>1]): number => 1;\nconsole.log(g([1]));\n",
            vec![written()],
        ),
        (
            "const m = new Map<string, any[]>();\nconsole.log(m.size);\n",
            vec![written()],
        ),
        (
            "function f(fn: unknown, v: unknown): number { if (typeof fn === \"function\" && v instanceof Map) { const r: number = fn(v.size); return r; } return 0; }\nconsole.log(f(1, 2));\n",
            vec![narrowed("v", "Map<any, any>")],
        ),
        // A parameter's pattern and a narrowed read in a class expression's
        // static method: the pattern's or the read's, not the class's
        // (beside the lowering's refusal of a class expression).
        (
            "const C = class { static m([]): number { return 1; } };\nconsole.log(C.m([]));\n",
            vec![pattern("[]", "Iterable<any, void, undefined>")],
        ),
        (
            "const C = class { static m(v: unknown) { if (v instanceof Map) { return v; } return 0; } };\nconsole.log(C.m(1));\n",
            vec![narrowed("v", "Map<any, any>")],
        ),
        // A circular read's chain passes a written `any` up (a `satisfies`
        // in its place's default): the keyword's, not the call's.
        (
            "function id<T>(x: T): T {\n  return x;\n}\nconst [s, t = Array.of(s satisfies any)] = id([\"x\"]);\nconsole.log(s, t);\n",
            vec![written()],
        ),
        // A receiver of no symbol is no namespace: the call's finding.
        (
            "function f(v: Function): number { const r: number = v().length; return r; }\nconsole.log(f(() => \"a\"));\n",
            vec![untyped_call("v()", "Function")],
        ),
        // A `this` parameter's default narrows the parameter's `this`
        // (beside the lowering's refusal of a `this` parameter).
        (
            "class Box<T> { v?: T; }\nfunction f(this: unknown, b: boolean = this instanceof Box ? this.v === undefined : false): boolean { return b; }\nconsole.log(f);\n",
            vec![narrowed("this", "Box<any>")],
        ),
    ] {
        assert_eq!(rule(source), expected, "{source}");
    }
}

#[test]
fn a_parameters_pattern_of_a_written_type_or_context_is_the_written_anys() {
    // (Round 14's guard audit.) A pattern whose annotation or context holds
    // a written `any` (through an alias too): the keyword's, and no refusal
    // of the lowering's beside it (I-768).
    for source in [
        "type A = any;\nconst g = ([]: A[]): number => 1;\nconsole.log(g([]));\n",
        "const g: (a: any[]) => number = ([]) => 1;\nconsole.log(g([]));\n",
    ] {
        assert_eq!(found(source), [written()], "{source}");
    }
}

#[test]
fn a_read_through_an_index_signature_narrowed_is_rejected_where_it_is_narrowed() {
    // (Round 14's guard audit.) A member or an element of no symbol, read
    // through an index signature of `unknown` and narrowed by `instanceof`:
    // the narrowed read, and no refusal of the lowering's beside it.
    for (source, read) in [
        (
            "class Box<T> { v?: T; }\nfunction f(o: { [k: string]: unknown }): boolean { if (o[\"a\"] instanceof Box) { const q = o[\"a\"]; return q.v === undefined; } return false; }\nconsole.log(f({}));\n",
            "o[\"a\"]",
        ),
        (
            "class Box<T> { v?: T; }\nfunction f(o: { [k: string]: unknown }): boolean { if (o.a instanceof Box) { const q = o.a; return q.v === undefined; } return false; }\nconsole.log(f({}));\n",
            "o.a",
        ),
        (
            "class Box<T> { v?: T; }\nfunction f(o: Record<string, unknown>): boolean { if (o[\"a\"] instanceof Box) { const q = o[\"a\"]; return q.v === undefined; } return false; }\nconsole.log(f({}));\n",
            "o[\"a\"]",
        ),
    ] {
        assert_eq!(found(source), [narrowed(read, "Box<any>")], "{source}");
    }
    // The other side: an element of no symbol whose index signature no
    // declaration of the caller's writes (a mapped type's), not narrowed:
    // the keyword's alone (I-768).
    let source = "function f<T extends Record<string, any>>(r: T): number { const v: number = r[\"a\"]; return v; }\nconsole.log(f({ a: 1 }));\n";
    assert_eq!(found(source), [written()]);
}

#[test]
fn a_written_any_is_reported_where_it_is_written_alone() {
    // (I-768: each reported the expression the `any` flows to as well, or a
    // refusal of the lowering's beside it.)
    for source in [
        // An index signature of a mapped type, by a type parameter's bound.
        "type A = any;\nfunction f<T extends Record<string, A>>(r: T): number { const v: number = r[\"a\"]; return v; }\nconsole.log(f({ a: 1 }));\n",
        "function f<T extends Record<string, any>, U extends T>(r: U): number { const v: number = r[\"a\"]; return v; }\nconsole.log(f({ a: 1 }));\n",
        // A written type argument that is an alias of `any`.
        "type A = any;\nconst m = new Map<A, number>();\nconsole.log(m.size);\n",
        "type A = any;\nconst m = new Map<string, A[]>();\nconsole.log(m.size);\n",
        // A read in a constraint position.
        "function f<K extends string, T extends Record<K, any[] | string>>(o: T, k: K): number { return o[k].length; }\nconsole.log(f({ a: \"x\" }, \"a\"));\n",
        "function f<T extends any[] | string>(o: T): number { return o.length; }\nconsole.log(f(\"x\"));\n",
        // A class's default constructor, of its parameter's default.
        "class Box<T = any> { v: T[] = []; }\nconst b = new Box();\nconsole.log(b.v.length);\n",
        // A closure's parameter, of a declared context.
        "const g: (a: any[]) => number = (a) => a.length;\nconsole.log(g([]));\n",
        "const g: (a: any[]) => number = ([x]) => 1;\nconsole.log(g([]));\n",
    ] {
        assert_eq!(found(source), [written()], "{source}");
    }
    // An untyped call of a narrowed operand: the operand's, and its
    // callee's `Function`.
    let source = "function t(fn: unknown, v: unknown): void { if (typeof fn === \"function\" && v instanceof Map) { fn(v.size); } }\nconsole.log(t);\n";
    assert_eq!(rule(source), [narrowed("v", "Map<any, any>")]);
    assert_eq!(
        found(source)
            .iter()
            .map(|(at, ..)| at.as_str())
            .collect::<Vec<_>>(),
        ["fn", "v"]
    );
}

#[test]
fn a_narrowing_past_a_bound_of_a_written_any_is_reported_too() {
    // The `any` a test adds is none its bound writes: both are found at once.
    for bound in ["any[]", "{ x: any }"] {
        let source = format!(
            "function f<T extends {bound}>(t: T): number {{ if (t instanceof Map) {{ return t.size; }} return 1; }}\nconsole.log(f);\n"
        );
        assert_eq!(
            found(&source),
            [written(), narrowed("t", "T & Map<any, any>")],
            "{source}"
        );
    }
}

#[test]
fn a_parameters_object_pattern_of_a_rest_alone_holds_an_any() {
    // `{ [x: string]: any }`, which TypeScript reports no error of.
    let source = "function f({ ...w }): number { return 1; }\nconsole.log(f);\n";
    let found = rule(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found.first().unwrap().0, "{ ...w }");
}

#[test]
fn an_any_no_bound_or_argument_writes_is_made_where_it_is() {
    // The other sides: an object rest's target, typed by nothing written; a
    // narrowing of a type parameter's value whose bound
    // writes no `any`, and a construction whose written arguments write
    // none.
    let source = "class Box<T> { v?: T; w = 1; }\nfunction f<T extends object>(o: T): boolean { if (o instanceof Box) { return o.v === undefined; } return false; }\nconsole.log(f({}));\n";
    assert_eq!(rule(source), [narrowed("o", "T & Box<any>")]);
    let source = "let v;\n({ ...v } = { a: 1 });\nconsole.log(v);\n";
    assert_eq!(rule(source), [made("{ ...v }", "any")]);
    let source = "const m = new Map<string, number>();\nconsole.log(m.size);\n";
    assert_eq!(found(source), []);
    // A parameter's object pattern that nests an empty array pattern, or
    // one of an omitted element, of no type: the pattern's; of a written
    // type, nothing.
    for (written_pattern, ty) in [("{ a: [] }", "[]"), ("{ a: [, ] }", "[, ]")] {
        let source =
            format!("function f({written_pattern}): number {{ return 1; }}\nconsole.log(f);\n");
        let found = rule(&source);
        assert_eq!(found.len(), 1, "{ty}: {found:?}");
        assert_eq!(found.first().unwrap().0, written_pattern, "{source}");
        let source = format!(
            "function f({written_pattern}: {{ a: number[] }}): number {{ return 1; }}\nconsole.log(f);\n"
        );
        assert_eq!(rule(&source), [], "{source}");
    }
    // An element of a name is TypeScript's TS7031 alone.
    let source = "function f({ a }): number { return 1; }\nconsole.log(f);\n";
    assert_eq!(rule(source), []);
}
