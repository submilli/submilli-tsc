//! Rows `required-initializer` (the operator's O-02 as D-083 revised it),
//! `definite-assignment-assertion` (O-03, D-872) and `void-position`
//! (O-07; PRF-002, `declaration_rules`): a module-level `let` of a type
//! that excludes `undefined` and no initializer is rejected (STC0062) at
//! its name; a variable's `!` (STC0063) at the `!`; a written `void` that
//! is not a return type (STC0064) at the `void`. Each has the row's
//! repair; none where the pin reports an error within the declaration.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId, Severity};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const INITIALIZER: &str = "A module-level 'let' whose type excludes 'undefined' requires an initializer in this language profile.";
const ASSERTION: &str =
    "A definite assignment assertion on a variable is excluded from this language profile.";
const ASSERTION_REPAIR: &str = "remove the `!` and assign the variable before it is read: TypeScript then checks every read of a function's `let`, and a module-level `let` needs an initializer or a type that holds `undefined`";
const VOID: &str = "'void' outside a return type is excluded from this language profile.";
const VOID_REPAIR: &str = "write `undefined` where the value is absent, or `unknown` where it holds what a `void` function returns (a `void` function may return any value)";
const VOID_THIS_REPAIR: &str =
    "remove the `this` parameter, or write `this: unknown` if the function reads no `this`";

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
                diagnostic.help.clone(),
            )
        })
        .collect()
}

/// The diagnostics of `source` that are the rules'.
fn rules(source: &str) -> Vec<Found> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| [INITIALIZER, ASSERTION, VOID].contains(&message.as_str()))
        .collect()
}

fn initializer(name: &str, ty: &str) -> Found {
    initializer_or(name, ty, &format!("{ty} | undefined"))
}

/// The finding at `name` of the written type `ty`, whose repair declares
/// `or_undefined`.
fn initializer_or(name: &str, ty: &str, or_undefined: &str) -> Found {
    (
        name.to_string(),
        INITIALIZER.to_string(),
        vec![format!(
            "initialize it, `let {name}: {ty} = <value>;`, or declare a type that holds `undefined`, `let {name}: {or_undefined};`"
        )],
    )
}

fn assertion() -> Found {
    (
        "!".to_string(),
        ASSERTION.to_string(),
        vec![ASSERTION_REPAIR.to_string()],
    )
}

fn void() -> Found {
    (
        "void".to_string(),
        VOID.to_string(),
        vec![VOID_REPAIR.to_string()],
    )
}

fn void_this() -> Found {
    (
        "void".to_string(),
        VOID.to_string(),
        vec![VOID_THIS_REPAIR.to_string()],
    )
}

#[test]
fn a_module_level_let_of_a_type_without_undefined_needs_an_initializer() {
    let source = "let n: number;\nexport let s: string;\nlet p: number, q: number | undefined, r: { a: number };\nn = 1;\ns = \"\";\np = 2;\nr = { a: 1 };\nconsole.log(n, s, p, q, r);\n";
    assert_eq!(
        found(source),
        [
            initializer("n", "number"),
            initializer("s", "string"),
            initializer("p", "number"),
            initializer("r", "{ a: number }"),
        ]
    );
}

#[test]
fn the_repairs_union_with_undefined_is_the_whole_written_type() {
    // `| undefined` after a function, a constructor or a conditional type
    // would join its return or its false branch: the repair puts the type
    // in parentheses, and the repaired declaration is accepted.
    let source = "let f: () => number;\nlet g: new () => object;\nlet h: number extends 1 ? string : boolean;\nlet k: (() => number);\nf = () => 1;\ng = Object;\nh = true;\nk = () => 2;\nconsole.log(f, g, h, k);\n";
    assert_eq!(
        rules(source),
        [
            initializer_or("f", "() => number", "(() => number) | undefined"),
            initializer_or("g", "new () => object", "(new () => object) | undefined"),
            initializer_or(
                "h",
                "number extends 1 ? string : boolean",
                "(number extends 1 ? string : boolean) | undefined"
            ),
            initializer("k", "(() => number)"),
        ]
    );
    let repaired = "let f: (() => number) | undefined;\nlet g: (new () => object) | undefined;\nlet h: (number extends 1 ? string : boolean) | undefined;\nlet k: (() => number) | undefined;\nf = () => 1;\ng = Object;\nh = true;\nk = () => 2;\nconsole.log(f, g, h, k);\n";
    assert_eq!(rules(repaired), []);
}

#[test]
fn a_namespace_bodys_let_is_a_module_level_let() {
    // A namespace's body runs once where the module is loaded, and a
    // function reads its `let` with no definite assignment check, as a
    // module's (D-876); a nested namespace's too. An ambient namespace's
    // `let` declares a value, no slot to fill.
    let source = "namespace N {\n  export let x: number;\n  export function get(): number { return x; }\n  namespace M {\n    let y: string;\n    console.log(y);\n  }\n}\ndeclare namespace D {\n  let z: number;\n}\nN.x = 1;\nconsole.log(N.get());\n";
    assert_eq!(
        rules(source),
        [initializer("x", "number"), initializer("y", "string")]
    );
    // A dotted namespace's body runs at load too.
    let source = "namespace A.B {\n  export let d: number;\n}\nA.B.d = 1;\nconsole.log(A.B.d);\n";
    assert_eq!(rules(source), [initializer("d", "number")]);
    // A namespace in a function (the pin's TS1235), a module of a quoted
    // name and the global scope's augmentation are the pin's errors, and
    // their `let`s run at no module's load: none of the rule's.
    for source in [
        "function g(): void {\n  namespace N {\n    let h: number;\n  }\n}\ng();\n",
        "module \"m2\" {\n  let b: number;\n}\n",
        "global {\n  let r: number;\n}\n",
    ] {
        let seen = found(source);
        assert!(
            seen.iter().all(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
        assert!(
            seen.iter().any(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
    }
}

#[test]
fn a_let_with_an_initializer_a_type_of_undefined_or_below_the_top_level_is_typescripts() {
    // An initializer, a type `undefined` is assignable to (a union with it,
    // `unknown`, `any`, an optional of a pattern's), no type (an evolving
    // `let`), a `const`, a function's and a block's `let` (TypeScript's
    // definite assignment checks their reads), and a `let` of a loop head.
    // (A module-level `var` of no initializer is the syntax gate's error
    // alone, row `var`, below.)
    let source = "let a: number = 1;\nlet b: number | undefined;\nlet c: unknown;\nlet d;\nd = 1;\nconst e: number = 2;\nfunction f(): number {\n  let x: number;\n  x = 1;\n  return x;\n}\n{\n  let y: number;\n  y = 2;\n  console.log(y);\n}\nfor (let i: number = 0; i < 1; i++) {}\nlet [g]: number[] = [1];\nconsole.log(a, b, c, d, e, f(), g);\n";
    assert_eq!(found(source), []);
    let var = "'var' declarations are excluded from this language profile.";
    for source in [
        "var x: number;\nx = 1;\nconsole.log(x);\n",
        "namespace N {\n  export var y: number;\n}\nN.y = 1;\nconsole.log(N.y);\n",
    ] {
        let seen = found(source);
        assert!(
            seen.iter().all(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
        assert!(
            seen.iter().any(|(_, message, _)| message == var),
            "{seen:#?}"
        );
    }
}

#[test]
fn a_declared_let_and_one_of_an_error_within_are_left() {
    // `declare` in a script is row `ambient-declarations`' (STC0032); a
    // type the pin reports an error within is the pin's error alone.
    let source = "declare let z: number;\nlet q: Nope;\nconsole.log(z, q);\n";
    let declared = found(source);
    assert!(
        declared
            .iter()
            .all(|(_, message, _)| message != INITIALIZER),
        "{declared:#?}"
    );
    assert!(
        declared.iter().any(|(at, _, _)| at == "Nope"),
        "{declared:#?}"
    );
    // A pattern of no initializer is the pin's TS1182 alone.
    for source in [
        "let { a }: { a: number };\nconsole.log(a);\n",
        "let [b]: number[];\nconsole.log(b);\n",
    ] {
        let seen = found(source);
        assert!(
            seen.iter().all(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
        assert!(
            seen.iter().any(|(_, message, _)| message
                == "A destructuring declaration must have an initializer."),
            "{seen:#?}"
        );
    }
}

#[test]
fn a_variables_definite_assignment_assertion_is_rejected_at_the_bang() {
    // At the top level (its error alone, not the initializer's too) and in
    // a function.
    let source = "let late!: number;\nfunction f(): number {\n  let x!: number;\n  x = 1;\n  return x;\n}\nlate = 2;\nconsole.log(late, f());\n";
    assert_eq!(found(source), [assertion(), assertion()]);
}

#[test]
fn a_definite_assignment_assertion_the_pin_rejects_and_a_fields_are_left() {
    // With an initializer (TS1263) or of a `const` (TS1255), the pin's
    // error alone; a class field's `!` is row `definite-assignment-field`'s
    // (`Proposed`, D-872): TypeScript's.
    let source = "let a!: number = 1;\nconst b!: number = 2;\nclass C {\n  x!: number;\n}\nconsole.log(a, b, new C());\n";
    let found = found(source);
    assert!(
        found.iter().all(|(_, message, _)| message != ASSERTION),
        "{found:#?}"
    );
    assert_eq!(found.len(), 2, "{found:#?}");
}

#[test]
fn void_outside_a_return_type_is_rejected() {
    for (source, count) in [
        ("let v: void;\n", 1),
        (
            "function f(x: void): number { return 0; }\nf(undefined);\n",
            1,
        ),
        ("type A = void;\nlet a: A = undefined;\n", 1),
        ("let u: number | void = 1;\n", 1),
        ("let w: (void) = undefined;\n", 1),
        ("let xs: void[] = [];\nlet t: [void] = [undefined];\n", 2),
        ("const m = new Map<string, void>();\n", 1),
        ("interface I {\n  p: void;\n}\n", 1),
        ("class C {\n  p: void = undefined;\n}\n", 1),
        ("function h<T = void>(): number { return 0; }\nh();\n", 1),
        ("let o: { [k: string]: void } = {};\n", 1),
        // Within a return type, a member, a parameter or a mapped type's
        // member type is a field's or a parameter's (D-876).
        (
            "function q(): { a: void } { return { a: undefined }; }\nq();\n",
            1,
        ),
        (
            "function p(): (x: void) => number { return () => 0; }\np();\n",
            1,
        ),
        (
            "function m(): { [K in \"a\"]: void } { return { a: undefined }; }\nm();\n",
            1,
        ),
        ("function t<T = void>(): Array<T> { return []; }\nt();\n", 1),
        ("class D extends Array<void> {}\n", 1),
    ] {
        assert_eq!(rules(source), vec![void(); count], "{source}");
    }
    // A `this: void` parameter, whose repair is the parameter's.
    for source in [
        "function g(this: void): number { return 0; }\ng();\n",
        "function g(this: (void)): number { return 0; }\ng();\n",
    ] {
        assert_eq!(rules(source), [void_this()], "{source}");
    }
}

#[test]
fn void_as_a_return_type_and_the_void_operator_are_accepted() {
    let source = "function f(): void {}\nconst a = (): void => {};\nconst b = function (): (void) {};\ntype F = () => void;\nlet cb: (x: number) => void = () => {};\ninterface I {\n  m(): void;\n  (x: number): void;\n}\nclass C {\n  m(): void {}\n}\nconst u = void 0;\nconsole.log(f(), a(), b(), cb(1), new C().m(), u);\n";
    assert_eq!(found(source), []);
    // Within a written return type (D-876): a union's member, a type
    // argument (as an `async` function's `Promise<void>`, TypeScript's only
    // annotation of one that returns nothing), an array's element, a
    // conditional type's branch, a function type's return within it.
    let source = "function r(): void | number { return 1; }\nfunction s(): Array<void> { return []; }\nfunction k(): (() => void)[] { return []; }\nlet z: () => void[] = () => [];\nfunction c<T>(): T extends string ? void : (void) { throw new Error(\"c\"); }\nconsole.log(r(), s(), k(), z(), c());\n";
    assert_eq!(found(source), []);
}

#[test]
fn the_rules_errors_are_errors_and_name_no_lowering_refusal() {
    // Each rule's finding is an error, and the program lowers beside it
    // with no refusal of the lowering's own.
    let source = "let n: number;\nlet late!: number;\nlet v: number | void = 1;\nfunction main(): number { n = 1; late = 2; return n + late; }\n";
    let diagnostics = diagnostics(source);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .all(|d| d.severity == Severity::Error && !d.message.contains("cannot lower")),
        "{diagnostics:#?}"
    );
}

#[test]
fn many_module_level_lets_are_checked_in_linear_time() {
    let program = |n: usize| {
        let mut source = String::new();
        for i in 0..n {
            write!(source, "let a{i}: number;\nlet b{i}: void[] = [];\n").unwrap();
        }
        source
    };
    let time = |n: usize| {
        let source = program(n);
        let start = Instant::now();
        let found = diagnostics(&source);
        assert_eq!(found.len(), 2 * n);
        start.elapsed()
    };
    let small = time(2_500);
    let large = time(20_000);
    // 8x the program: a quadratic walk would take 64x, and at these sizes
    // its pairs (400 million) outweigh the linear work.
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn voids_deep_within_a_return_type_are_decided_in_linear_time() {
    // Many `void`s in one union, inside `depth` parentheses of a function
    // type's return: each node is decided once from its parent's, so the
    // depth adds its parentheses alone, not a climb per `void`.
    let program = |depth: usize| {
        let union = vec!["void"; 40_000].join(" | ");
        format!(
            "type T = () => {}{union}{};\n",
            "(".repeat(depth),
            ")".repeat(depth)
        )
    };
    let time = |depth: usize| {
        let source = program(depth);
        let start = Instant::now();
        assert_eq!(rules(&source), []);
        start.elapsed()
    };
    let flat = time(0);
    let deep = time(1_500);
    // A climb per `void` would be 40,000 × 1,500 steps.
    assert!(
        deep < flat * 4 + Duration::from_millis(50),
        "{flat:?} -> {deep:?}"
    );
}
