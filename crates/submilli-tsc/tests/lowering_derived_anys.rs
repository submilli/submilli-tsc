//! The derived `any`s and error marks of the covering walk left of INT-094
//! (INT-099, D-601): in a program with errors, a construct refused for its
//! own reasons is reported beside the checker's errors, and one refused for
//! a type an error made is not. Each case is a program with an error and
//! its fixed form: the refusals of the first are those of the second (what
//! stays refused once the error is fixed), beside the error.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";
const ITERATOR: &str =
    "Type '5' must have a '[Symbol.iterator]()' method that returns an iterator.";
const NOT_FOUND: &str = "Cannot find name 'nope'.";
/// Row `any-ban`'s error (STC0065, PRF-015) at a written `any`.
const WRITTEN_ANY: &str = "The type 'any' is excluded from this language profile.";
/// Row `any-ban`'s error at an expression TypeScript types `any` of its own.
const MADE_ANY: &str =
    "TypeScript types this expression 'any', whose 'any' is excluded from this language profile.";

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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn is_refusal(message: &str) -> bool {
    message.starts_with("this compiler cannot lower")
        || message.ends_with("cannot be checked at run time")
}

/// The refusals of `found`.
fn refusals(found: &[(String, String)]) -> Vec<(String, String)> {
    found
        .iter()
        .filter(|(_, message)| is_refusal(message))
        .cloned()
        .collect()
}

/// Asserts that `source`, with an error, gives the error `error` (at
/// `at`), its other errors among `also`, and the refusals of `fixed` alone.
fn roots_as_fixed(source: &str, fixed: &str, (at, error): (&str, &str)) {
    let found = located(source);
    let errors: Vec<_> = found
        .iter()
        .filter(|(_, message)| !is_refusal(message))
        .collect();
    assert!(
        errors
            .iter()
            .any(|(text, message)| text == at && message == error),
        "{source}\n{found:#?}"
    );
    let fixed_found = located(fixed);
    assert!(
        fixed_found.iter().all(|(_, message)| is_refusal(message)),
        "{fixed}\n{fixed_found:#?}"
    );
    assert_eq!(refusals(&found), fixed_found, "{source}\n{fixed}");
}

/// [`roots_as_fixed`] of the forms `program` makes of an `f` of an
/// implicit `any` (`(x) => x`, TS7006) and of its fixed form.
fn through_implicit_any(program: &str) {
    let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
    let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
    roots_as_fixed(&source, &fixed, ("x", IMPLICIT_ANY));
}

// ---------------------------------------------------------------------
// I-481: the places a derived `any` reaches
// ---------------------------------------------------------------------

#[test]
fn an_evolving_arrays_operations_decide_its_reads() {
    // `push`, `unshift` and an element's assignment by a number decide the
    // evolving array (`isEvolvingArrayOperationTarget`): its read of
    // `any[]` is the error's. (`[]` itself is refused for its type, as in
    // the fixed program: row `no-evolving-any`, PRF-015.)
    for operation in [
        "a.push(f(1));",
        "a.unshift(f(1));",
        "a[0] = f(1);",
        "(a).push(1, f(1));",
    ] {
        through_implicit_any(&format!("const a = [];\n{operation}\nconst o = {{ a }};"));
    }
}

#[test]
fn what_is_no_evolving_arrays_operation_decides_nothing() {
    // A variable of a written type is no evolving array: its use's refusal
    // (of the `symbol` its type holds) stays beside the error.
    through_implicit_any(
        "function t() {\n  const a: (number | symbol)[] = [];\n  a.push(f(1));\n  return { a };\n}",
    );
    // An element's assignment by a key of no number is no operation of it
    // (TypeScript's TS7053-like implicit `any` of the element), nor is a
    // `concat`: the array evolves by the `push` alone, to `symbol[]`, and
    // the refusal of that `symbol` (at `t`, whose result holds it) is its
    // own, which stays once the errors are fixed (I-524). (The `concat`
    // after the write: before it, row `no-evolving-any` holds the array,
    // D-884.)
    for operations in [
        "a[\"k\"] = f(1);\n  a.push(1 as unknown as symbol);",
        "a.push(1 as unknown as symbol);\n  a.concat(f(1));",
    ] {
        let source = format!(
            "const f = (x) => x;\nfunction t() {{\n  const a = [];\n  {operations}\n  return {{ a }};\n}}\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(
            refusals(&found),
            [("t".to_string(), not_lowered("the type `{ a: symbol[]; }`"))],
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_evolving_variables_assignments_decide_its_reads() {
    // A destructuring assignment (array, object, shorthand, rest, a
    // property's value) and a `for…of` head of declared names (a name, a
    // pattern).
    for body in [
        "let v;\n[v] = [f(1)];\nconst o = { v };",
        "let v;\n({ v } = { v: f(1) });\nconst o = { v };",
        "let v;\n({ a: v } = { a: f(1) });\nconst o = { v };",
        "let v;\n[...v] = [f(1)];\nconst o = { v };",
        "let v;\n[v = f(1)] = [];\nconst o = { v };",
        "let e;\nfor (e of [f(1)]) {}\nconst o = { e };",
        "let e;\nfor ([e] of [[f(1)]]) {}\nconst o = { e };",
    ] {
        through_implicit_any(body);
    }
    // A logical assignment (`??=`, `||=`): the read of `v` after it is the
    // error's, no refusal in either program. The assignment's own value is
    // TypeScript's `any` (the auto type's), dropped as a statement: the
    // fixed program has no error (row `any-ban` takes no dropped value,
    // PRF-015).
    for assignment in ["v ??= f(1)", "v ||= f(1)"] {
        let program = format!("let v;\n{assignment};\nconst o = {{ v }};");
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        assert!(
            found.contains(&("x".to_string(), IMPLICIT_ANY.to_string())),
            "{source}\n{found:#?}"
        );
        assert_eq!(refusals(&found), [], "{source}\n{found:#?}");
        assert_eq!(located(&fixed), [], "{fixed}");
    }
}

#[test]
fn a_variable_of_a_type_of_its_own_is_not_decided_by_its_assignments() {
    // A loop over a variable of an initializer: its type is its
    // initializer's, and its use's refusal stays.
    through_implicit_any(
        "function t() {\n  let e = 1;\n  for (e of [f(1)]) {}\n  return { e, z: 1 as unknown as symbol };\n}",
    );
    // A member's logical assignment decides no variable.
    through_implicit_any(
        "function t() {\n  const o: { v?: number } = {};\n  o.v ??= f(1);\n  return { o };\n}",
    );
}

#[test]
fn a_type_written_through_typeof_of_a_value_is_the_values() {
    // A type query of a value of a type the error made, through an alias,
    // in an annotation and an interface's member.
    through_implicit_any(
        "const v = f(1);\ntype T = typeof v;\nconst w: T[] = [];\nconst o = { w };",
    );
    through_implicit_any(
        "const v = f(1);\ntype T = typeof v;\ninterface I { w: T }\nconst i: I = { w: 1 };\nconst o = { i };",
    );
}

#[test]
fn an_evolving_variables_read_of_a_type_holding_the_errors_any_is_its() {
    // I-494 (and I-481's object): the read's type holds the `any` deeper,
    // a member, a function's return, an array's element.
    through_implicit_any("let v;\nv = { a: f(1) };\nconst o = { v };");
    through_implicit_any("let v;\nv = () => f(1);\nconst o = { v };");
    roots_as_fixed(
        "function main(): void {\n  let v;\n  v = () => [...5];\n  const o = { r: v() };\n}\n",
        "function main(): void {\n  let v;\n  v = () => [...[5]];\n  const o = { r: v() };\n}\n",
        ("5", ITERATOR),
    );
    // Its own implicit `any` (TS7034, TS7005): the errors alone.
    let source = "function main(): void {\n  let k;\n  k = () => k;\n  const kk = { k };\n}\n";
    assert!(
        refusals(&located(source)).is_empty(),
        "{:#?}",
        located(source)
    );
}

#[test]
fn an_evolving_variables_read_of_a_type_of_no_any_is_not_the_errors() {
    // The read typed by flow at a type no error made keeps its refusal.
    through_implicit_any("let v;\nv = f(1);\nv = 1 as unknown as symbol;\nconst o = [v];");
}

// ---------------------------------------------------------------------
// I-484: a body's reads decide its function where it returns them
// ---------------------------------------------------------------------

#[test]
fn a_bodys_reads_decide_its_function_only_in_what_it_returns() {
    through_implicit_any(
        "function g() {\n  f(1);\n  return 1 as unknown as symbol;\n}\nconst o = { g };",
    );
    // A closure's read inside a body, returned by the closure alone.
    through_implicit_any(
        "function g() {\n  [1].forEach(() => {\n    return f(1);\n  });\n  return 1 as unknown as symbol;\n}\nconst o = { g };",
    );
    // What it returns: a read, a declaration's read, a closure.
    for body in [
        "return f(1);",
        "const y = f(1);\n  return y;",
        "const c = () => f(1);\n  return c;",
    ] {
        through_implicit_any(&format!(
            "function g() {{\n  {body}\n}}\nconst o = {{ g }};"
        ));
    }
}

// ---------------------------------------------------------------------
// I-486, I-490: a refusal covered only by an error that decides its type
// ---------------------------------------------------------------------

#[test]
fn a_signatures_refusal_is_covered_by_the_error_that_decides_its_type() {
    // I-486: a method signature of no written return type is of its
    // implicit `any`, the pin's TS7010 at the signature, which no
    // suppression directive hides (row `suppression-directives`): that
    // error covers the refusal, in the program with the error of the type
    // parameter's constraint (which decides nothing of it) as in the fixed
    // one.
    let signature = "interface I {\n  m<T extends\n    Nope>();\n}\nconst i: I = { m() { return 1; } };\nfunction main(): void {\n  const r = i.m();\n  const o = [r];\n}\n";
    let implicit = (
        "m<T extends\n    Nope>();".to_string(),
        "'m', which lacks return-type annotation, implicitly has an 'any' return type.".to_string(),
    );
    assert_eq!(
        located(signature),
        [
            implicit.clone(),
            ("Nope".to_string(), "Cannot find name 'Nope'.".to_string()),
        ]
    );
    assert_eq!(
        located(&format!("type Nope = number;\n{signature}")),
        [implicit]
    );
    // A signature whose written return type holds the error is its.
    let source = "interface I {\n  m(): Nope;\n}\nconst i: I = { m() { return 1; } };\nfunction main(): void {\n  const r = i.m();\n  const o = [r];\n}\n";
    assert!(
        refusals(&located(source)).is_empty(),
        "{:#?}",
        located(source)
    );
}

#[test]
fn a_refusal_of_a_type_of_no_any_is_not_covered_by_an_error_inside() {
    // I-490: a called closure's parameter default decides nothing of the
    // call, and the closure's `symbol` is no type the error made.
    roots_as_fixed(
        "const r = ((x = nope) => 1 as unknown as symbol)();\nconst o = [r];\nfunction main(): void {}\n",
        "const nope = 1;\nconst r = ((x = nope) => 1 as unknown as symbol)();\nconst o = [r];\nfunction main(): void {}\n",
        ("nope", NOT_FOUND),
    );
    // A closure that is a value too decides its variable by its
    // parameters: the error's.
    roots_as_fixed(
        "let v;\nconst r = (v = (x = nope) => 1)();\nconst o = { v };\nfunction main(): void {}\n",
        "const nope = 1;\nlet v;\nconst r = (v = (x = nope) => 1)();\nconst o = { v };\nfunction main(): void {}\n",
        ("nope", NOT_FOUND),
    );
}

#[test]
fn a_refusal_of_a_type_the_error_made_is_covered() {
    // A type of the error's `any` (a read of a closure of no written
    // return type, an argument of an inferring call) is covered.
    for source in [
        "const g = () => nope;\nconst o = { g };\nfunction main(): void {}\n",
        "const o = [[...5]];\nfunction main(): void {}\n",
    ] {
        let found = located(source);
        assert!(refusals(&found).is_empty(), "{source}\n{found:#?}");
    }
}

// ---------------------------------------------------------------------
// I-487, I-488, I-489: marks at a declaration
// ---------------------------------------------------------------------

#[test]
fn an_error_at_an_annotated_declarations_initializer_is_no_part_of_its_type() {
    // I-487: TS2322 at the whole parameter, of its default's check.
    roots_as_fixed(
        "let v;\nfunction q(p: number = v = \"a\"): void {}\nconst o = [q, 1 as unknown as symbol];\nfunction main(): void {}\n",
        "let v;\nfunction q(p: number = v = 1): void {}\nconst o = [q, 1 as unknown as symbol];\nfunction main(): void {}\n",
        (
            "p: number = v = \"a\"",
            "Type 'string' is not assignable to type 'number'.",
        ),
    );
}

#[test]
fn a_computed_names_error_covers_its_member() {
    // I-488: an interface's member of a computed name of an unresolved
    // name, a property and a method.
    for member in ["[nope]: number;", "[nope](): number;"] {
        roots_as_fixed(
            &format!("interface I {{ {member} }}\nfunction main(): void {{}}\n"),
            &format!(
                "const nope = \"k\";\ninterface I {{ {member} }}\nfunction main(): void {{}}\n"
            ),
            ("nope", NOT_FOUND),
        );
    }
}

#[test]
fn a_read_of_an_exports_local_is_a_read_of_its_declaration() {
    // I-489: `export let v` reads through the export's local.
    let source = "export let v;\nconst o = { v };\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(
        found,
        vec![(
            "v".to_string(),
            "Variable 'v' implicitly has an 'any' type.".to_string()
        )],
        "{found:#?}"
    );
    through_implicit_any("export const v = f(1);\nconst o = { v };");
}

// ---------------------------------------------------------------------
// I-491, I-492: a callee of a closure the error made
// ---------------------------------------------------------------------

#[test]
fn a_callee_of_a_type_the_errors_closure_made_is_covered() {
    for (callee, fixed) in [
        ("(() => number[]) | undefined", "(f ?? (() => [...[5]]))()"),
        ("(() => number) | undefined", "(f ?? (() => [...[5]]))()"),
    ] {
        let source = format!(
            "let f = undefined as {callee};\nconst x = (f ?? (() => [...5]))();\nconst o = {{ x }};\nfunction main(): void {{}}\n"
        );
        let fixed = format!(
            "let f = undefined as {callee};\nconst x = {fixed};\nconst o = {{ x }};\nfunction main(): void {{}}\n"
        );
        roots_as_fixed(&source, &fixed, ("5", ITERATOR));
    }
}

#[test]
fn an_operand_of_a_type_of_any_with_no_error_inside_keeps_its_refusal() {
    // An operand whose type holds a written `any`, the implicit `any`'s
    // error elsewhere: the written `any` is row `any-ban`'s error (PRF-015),
    // which roots the annotated variable's type and so the operand's. Of a
    // variable typed by a cast's written type, the operator's refusal stays
    // beside the ban's error (I-761, a cascade in a program with an error).
    for (declaration, residue) in [
        ("let h: (() => any) | undefined = undefined;", false),
        ("let h = undefined as (() => any) | undefined;", true),
    ] {
        let program =
            format!("f(1);\n{declaration}\nconst x = h ?? (() => 1);\nconst o = {{ x }};");
        let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
        let mut expected = vec![("any".to_string(), WRITTEN_ANY.to_string())];
        if residue {
            expected.push((
                "h ?? (() => 1)".to_string(),
                not_lowered("the type `() => any`"),
            ));
        }
        assert_eq!(located(&fixed), expected, "{fixed}");
    }
}

// ---------------------------------------------------------------------
// I-485: an auto-typed variable's initializer
// ---------------------------------------------------------------------

#[test]
fn an_auto_typed_variables_initializer_is_of_its_own_type() {
    for source in [
        "function main(): number {\n  let v = null;\n  v = 1;\n  const o = { v };\n  return o.v;\n}\n",
        "function main(): number {\n  let v = undefined;\n  v = 2;\n  return v;\n}\n",
        "let v = null;\nv = 3;\nconst o = { v };\nfunction main(): void {}\n",
    ] {
        assert_eq!(located(source), Vec::new(), "{source}");
    }
    // A logical assignment's value is TypeScript's `any` (the auto type's):
    // as a statement, its value dropped, the slot's (no error, no refusal);
    // used, row `any-ban`'s error (PRF-015), and no refusal. The reads after
    // them are of the type the flow gives.
    let source =
        "function main(): number {\n  let v;\n  v ??= 1;\n  v ||= 2;\n  v &&= 3;\n  return v;\n}\n";
    assert_eq!(located(source), Vec::new(), "{source}");
    let source = "function main(): void {\n  let v;\n  const r = (v ??= 1);\n}\n";
    assert_eq!(
        located(source),
        [("v ??= 1".to_string(), MADE_ANY.to_string())],
        "{source}"
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn the_walks_new_questions_are_bounded() {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};
    // An evolving variable's read of an object of 3,000 members, none of
    // `any`: `holds_any` stops undecided past its bound, which leaves the
    // read no error's (its refusal beside the error, as fixed). And a
    // destructuring assignment of 3,000 evolving names, 3,000 pushes, and
    // 3,000 refusals of a type of no `any` beside 3,000 errors.
    let mut members = String::new();
    for i in 0..3_000 {
        let _ = write!(members, "m{i}: 1, ");
    }
    let source = format!(
        "const f = (x) => x;\nlet v;\nv = {{ {members}z: f(1), w: 1 as unknown as symbol }};\nconst o = {{ v }};\nfunction main(): void {{}}\n"
    );
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    // (Past the bound the read is no error's: `{ v }` is refused, beside the
    // `symbol` cast's own refusal in the value.)
    assert!(
        refusals(&found).iter().any(|(at, _)| at == "{ v }"),
        "{found:#?}"
    );
    let names: Vec<String> = (0..3_000).map(|i| format!("v{i}")).collect();
    let mut source = String::from("const f = (x) => x;\n");
    for name in &names {
        let _ = writeln!(source, "let {name};");
    }
    let _ = writeln!(source, "[{}] = [f(1)];", names.join(", "));
    source.push_str("const a = [];\n");
    for _ in 0..3_000 {
        source.push_str("a.push(f(1));\n");
    }
    for i in 0..3_000 {
        let _ = writeln!(source, "const s{i} = [nope{i}, 1 as unknown as symbol];");
    }
    let _ = writeln!(source, "const o = {{ v0, a }};\nfunction main(): void {{}}");
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    // The errors, and each array's `symbol` (the `[]`, whose pushes are
    // the errors', lowers since INT-119).
    assert_eq!(refusals(&found).len(), 3_000, "{:#?}", &found[..10]);
}

// ---------------------------------------------------------------------
// The guard audit's programs (D-602)
// ---------------------------------------------------------------------

#[test]
fn an_evolving_read_holds_the_errors_any_in_any_part_of_its_type() {
    // A union's member, an intersection's part, a function's parameter, an
    // index signature's value, a tuple's element, a resolved mapped type's
    // member (`Partial`, `Record`).
    for program in [
        "function t(c: boolean) {\n  let v;\n  v = c ? { a: f(1) } : 1;\n  const o = { v };\n  return 0;\n}",
        "function g<T>(t: T): T & { b: number } {\n  return t as T & { b: number };\n}\nlet v;\nv = g({ a: f(1) });\nconst o = { v };",
        "let v;\nv = (y = f(1)) => 1;\nconst o = { v };",
        "const k: string = \"a\";\nlet v;\nv = { [k]: f(1) };\nconst o = { v };",
        "let v;\nv = [f(1), \"s\"] as [ReturnType<typeof f>, string];\nconst o = { v };",
        "function p<T>(t: T): Partial<T> {\n  return t;\n}\nconst v = p({ a: f(1) });\nconst o = { v };",
        "function p<T>(t: T): Record<\"k\", T> {\n  return { k: t };\n}\nlet v;\nv = p(f(1));\nconst o = { v };",
    ] {
        through_implicit_any(program);
    }
}

#[test]
fn the_audits_assignment_forms_decide_as_the_binder_assigns() {
    // A default's target decided by the outer value; a logical assignment
    // of a pattern (the pin's TS2364, the names assigned all the same); a
    // `for…of` over a declared name of a value that cannot be iterated.
    through_implicit_any("let v;\n[v = 1] = [f(1)];\nconst o = { v };");
    let source = "const f = (x) => x;\nlet v;\n[v] ||= [f(1)];\nconst o = { v };\nfunction main(): void {}\n";
    assert!(
        refusals(&located(source)).is_empty(),
        "{:#?}",
        located(source)
    );
    roots_as_fixed(
        "let g;\nfor (g of 5) {}\nconst o = { g };\nfunction main(): void {}\n",
        "let g;\nfor (g of [5]) {}\nconst o = { g };\nfunction main(): void {}\n",
        ("5", ITERATOR),
    );
}

#[test]
fn an_array_operation_is_the_calls_own_callee_and_the_assignments_own_target() {
    // In parentheses, `(a.push)(v)` and `(a[0]) = v` are no operation of
    // the evolving array (`isEvolvingArrayOperationTarget`), nor is an
    // element's assignment by a key of no number or a `concat`: where the
    // pin has its implicit `any[]` errors at `a` (TS7034, TS7005), row
    // `no-evolving-any` (PRF-015, D-881) reads `a` as `unknown[]`, which
    // lowers, in the program with the error as in the fixed one; `(a).push`
    // is one: its fixed program lowers. The element's assignment by a key
    // of no number keeps the pin's errors at the read it writes through
    // (a write the walk does not take, D-881 (4)), beside the key's own
    // implicit `any` (TS7053-like).
    let around = |operation: &str| {
        format!("function t() {{\n  const a = [];\n  {operation}\n  return {{ a }};\n}}")
    };
    let by_key = vec![
        (
            "a".to_string(),
            "Variable 'a' implicitly has type 'any[]' in some locations where its type cannot be determined."
                .to_string(),
        ),
        (
            "a".to_string(),
            "Variable 'a' implicitly has an 'any[]' type.".to_string(),
        ),
        (
            "\"k\"".to_string(),
            "Element implicitly has an 'any' type because index expression is not of type 'number'."
                .to_string(),
        ),
    ];
    for (operation, fixed_found) in [
        ("(a.push)(f(1));", vec![]),
        ("(a[0]) = f(1);", vec![]),
        ("a[\"k\"] = f(1);", by_key),
        ("a.concat(f(1));", vec![]),
        ("(a).push(f(1));", vec![]),
    ] {
        let program = around(operation);
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
        let mut found = vec![("x".to_string(), IMPLICIT_ANY.to_string())];
        found.extend(fixed_found.iter().cloned());
        assert_eq!(located(&source), found, "{source}");
        assert_eq!(located(&fixed), fixed_found, "{fixed}");
    }
}

#[test]
fn an_operand_holding_a_read_of_a_type_the_error_made_covers_its_operator() {
    through_implicit_any(
        "let h = undefined as (() => number[]) | undefined;\nconst x = (h ?? (() => [f(1)]))();\nconst o = { x };",
    );
}

#[test]
fn a_computed_names_member_is_not_covered_by_an_error_outside_its_name() {
    // `k` is a `unique symbol` (refused for its type, and the prelude has
    // no `Symbol`): the member of its name stays refused once `Nope` is
    // fixed, beside the error in its type.
    for (member, kind) in [
        ("[k]: Nope;", "PropertySignature"),
        ("[k](): Nope;", "MethodSignature"),
    ] {
        let source = format!(
            "const k: unique symbol = Symbol();\ninterface I {{ {member} }}\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert!(
            found.contains(&("Nope".to_string(), NOT_FOUND.replace("nope", "Nope"))),
            "{found:#?}"
        );
        assert!(
            found.contains(&(member.to_string(), not_lowered(&format!("a `{kind}`")))),
            "{found:#?}"
        );
    }
}

#[test]
fn an_error_inside_a_nested_type_node_is_in_its_outermost() {
    // `keyof Nope` in a parameter's function type: the parameter's refusal
    // of `string | number | symbol` is the error's.
    roots_as_fixed(
        "function t(g: (x: number) => keyof Nope): number {\n  return 0;\n}\nfunction main(): void {}\n",
        "type Nope = { a: 1 };\nfunction t(g: (x: number) => keyof Nope): number {\n  return 0;\n}\nfunction main(): void {}\n",
        ("Nope", "Cannot find name 'Nope'."),
    );
}

#[test]
fn a_closure_ahead_of_an_auto_typed_variable_binds_its_unknown_slot() {
    for source in [
        "function t(): number {\n  const g = () => {\n    v = 2;\n  };\n  let v = null;\n  g();\n  return 0;\n}\nfunction main(): void {}\n",
        "function t(): number {\n  let v = undefined;\n  const g = () => {\n    v = 3;\n  };\n  g();\n  return 1;\n}\nfunction main(): void {}\n",
    ] {
        assert_eq!(located(source), Vec::new(), "{source}");
    }
}

// ---------------------------------------------------------------------
// Review round 1 (D-603)
// ---------------------------------------------------------------------

#[test]
fn a_used_value_of_an_evolving_logical_assignment_is_refused_as_any() {
    // TypeScript types it `any` (the auto type's): row `any-ban`'s error
    // (STC0065, PRF-015) at the assignment, wherever it goes, and no
    // refusal of its use.
    for (body, at) in [
        ("  let v;\n  return take(v ??= 1);", "v ??= 1"),
        (
            "  let v;\n  v = \"s\";\n  const n: number = (v ??= 4);\n  return n;",
            "v ??= 4",
        ),
        ("  let v;\n  return v ??= 5;", "v ??= 5"),
        (
            "  let v;\n  const s: string = (v ||= \"a\") + \"b\";\n  return s.length;",
            "v ||= \"a\"",
        ),
        (
            "  let v;\n  if (v &&= 1) {\n    return 1;\n  }\n  return 0;",
            "v &&= 1",
        ),
    ] {
        let source = format!(
            "function take(n: number): number {{\n  return n;\n}}\nfunction main(): number {{\n{body}\n}}\n"
        );
        assert_eq!(
            located(&source),
            [(at.to_string(), MADE_ANY.to_string())],
            "{source}"
        );
    }
}

#[test]
fn a_type_of_no_any_an_error_in_a_type_node_made_is_its_through_a_read() {
    let _trusted = common::trusting_guards();
    // TS1225 in `k`'s predicate makes `k`'s type, of no `any`: its reads'
    // refusals are the error's.
    for use_ in ["const a = [k];", "const o = { k };"] {
        let source = format!(
            "function k(x: unknown): y is string {{\n  return true;\n}}\n{use_}\nfunction main(): void {{}}\n"
        );
        let fixed = source.replace("y is string", "x is string");
        roots_as_fixed(&source, &fixed, ("y", "Cannot find parameter 'y'."));
    }
}

#[test]
fn an_operand_closure_is_the_errors_only_where_the_error_decides_its_type() {
    // An error in the body that is no part of what it returns leaves the
    // refusal of the `symbol` it returns reported: at the closure, whose
    // result it is a part of its own of, as in the fixed program (I-524).
    // A written `any` there is row `any-ban`'s error (PRF-015), which roots
    // its type: no refusal.
    for body in ["nope;", "const z: Nope = 1;"] {
        let source = format!(
            "let h = undefined as (() => number) | undefined;\nconst x = h ?? (() => {{\n  {body}\n  return 1 as unknown as symbol;\n}});\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(
            refusals(&found),
            [(
                format!("() => {{\n  {body}\n  return 1 as unknown as symbol;\n}}"),
                not_lowered("the type `symbol`")
            )],
            "{source}\n{found:#?}"
        );
        let source = source.replace("1 as unknown as symbol", "1 as any");
        let found = located(&source);
        assert!(
            found.contains(&("any".to_string(), WRITTEN_ANY.to_string())),
            "{source}\n{found:#?}"
        );
        assert_eq!(refusals(&found), [], "{source}\n{found:#?}");
    }
}

#[test]
fn a_shorthands_default_decides_its_evolving_name() {
    through_implicit_any(
        "const src: { v?: number } = {};\nlet v;\n({ v = f(1) } = src);\nconst o = { v };",
    );
}

// ---------------------------------------------------------------------
// Review round 2 (D-604)
// ---------------------------------------------------------------------

#[test]
fn a_type_of_no_any_an_instantiation_made_of_the_errors_any_is_its() {
    // `g(f(1))` infers `T` at the error's `any`: `(keyof any)[]` holds no
    // `any`, but the read of `r` is of a type the error made.
    for program in [
        "function g<T>(x: T): (keyof T)[] {\n  return [];\n}\nconst r = g(f(1));\nconst o = { r };",
        "function g<T>(x: T): (keyof T)[] {\n  return [];\n}\nconst o = { r: g(f(1)) };",
    ] {
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        assert_eq!(
            found,
            vec![("x".to_string(), IMPLICIT_ANY.to_string())],
            "{found:#?}"
        );
    }
}

#[test]
fn an_error_in_an_inferring_calls_argument_makes_its_type_of_no_any() {
    // The fix check of round 2: `g(nope)` infers `T` at the error's `any`.
    for program in [
        "function g<T>(x: T): (keyof T)[] {\n  return [];\n}\nconst o = { r: g(nope) };",
        "function g<T>(x: T): keyof T {\n  return \"a\" as keyof T;\n}\nfunction main(): void {\n  const o = [g(nope)];\n}",
    ] {
        let main = if program.contains("function main") {
            ""
        } else {
            "\nfunction main(): void {}"
        };
        let source = format!("{program}{main}\n");
        let fixed = format!("const nope = {{ a: 1 }};\n{source}");
        roots_as_fixed(&source, &fixed, ("nope", NOT_FOUND));
    }
}

#[test]
fn errors_in_nested_inferring_calls_are_found_in_bounded_time() {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};
    // 2,000 refusals of a type of no `any`, each over 30 nested inferring
    // calls of no error, beside 2,000 errors of their own.
    let mut source = String::from("function id<T>(x: T): T {\n  return x;\n}\n");
    let nested = format!("{}1{}", "id(".repeat(30), ")".repeat(30));
    for i in 0..2_000 {
        let _ = writeln!(
            source,
            "const e{i} = nope{i};\nconst s{i} = [{nested}, 1 as unknown as symbol];"
        );
    }
    source.push_str("function main(): void {}\n");
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(refusals(&found).len(), 2_000, "{:#?}", &found[..6]);
}
