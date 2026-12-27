//! The call forms INT-086 left (INT-087, D-515), through the API: a script
//! interface's method beside an object type's property or another
//! interface's method, called plainly or through a cast (I-441); a union's
//! member of methods and properties through a cast by a spread, `?.`, `!`
//! or a property of a union of function types, and a dispatched call with
//! a tuple's spread (I-446, I-447); a call of a member ending a chain in
//! parentheses under `!` that the chain goes on after (I-438); and an
//! unproven cast of a method called (I-439): the tree's form, the
//! refusals with their notes, programs with errors and the bounds. A
//! package's class's method (I-437) is in `lowering_runtime_tests.rs`. The
//! parity crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/767_*` to `770_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, Severity, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, mut diagnostics) = typecheck_to_typed_ast(source, FILE);
    // (Row `to-string-shape`'s warnings, STC0117, stop nothing.)
    diagnostics.retain(|diagnostic| diagnostic.severity != Severity::Warning);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The warning of STC0022 at a `// @ts-ignore`, which hides no error in
/// `submilli` mode (row `suppression-directives`, PRF-002).
const IGNORE_WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Each diagnostic of `source`: its message and its first note.
fn diagnostics_of(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let note = diagnostic
                .notes
                .first()
                .map(|note| note.1.clone())
                .unwrap_or_default();
            (diagnostic.message, note)
        })
        .collect()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

/// The calls that pass a receiver to a function value (`CallClosure {
/// receiver: Some(_) }`): a property read by name and called with its
/// object.
fn receiver_calls(typed_ast: &TypedAst) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|expr| {
            matches!(
                expr.kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )
        })
        .count()
}

/// The names of the temporaries the tree declares.
fn temporaries(typed_ast: &TypedAst) -> Vec<String> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, .. } => Some(name.name.clone()),
                _ => None,
            }
        })
        .collect()
}

const INTERFACE: &str = "interface I {\n  m(x: number): number;\n}\ntype B = { m: (x: number) => number };\nclass C implements I {\n  v = 1;\n  m(x: number): number {\n    return x + this.v;\n  }\n}\n";

#[test]
fn an_interface_method_beside_a_property_is_read_by_name_and_called_with_its_object() {
    // (I-441.) `own_calls`' plain rule: the objects one group read by name
    // on the object view (`Reading::Own`), the call passing the receiver.
    for body in [
        "return u.m(1);",
        "return (u.m as (x: number, y: number) => number)(1, 2);",
        "return u[\"m\"](3);",
        "return u.m?.(4) ?? 0;",
    ] {
        let source = format!("{INTERFACE}function f(u: I | B): number {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        assert!(receiver_calls(&typed_ast) > 0, "{source}");
    }
    // Through `!`: the asserted member read as a value and called, as at
    // the base.
    lowered(&format!(
        "{INTERFACE}function f(u: I | B): number {{\n  return u.m!(5);\n}}\n"
    ));
    // Two script interfaces' methods (INT-030's refusal, D-248), and past
    // a `?.` of the receiver.
    let source = format!(
        "{INTERFACE}interface J {{\n  m(x: number): number;\n  j: number;\n}}\nfunction f(u: I | J, w: {{ u: I | B }} | undefined): number {{\n  return u.m(10) + (w?.u.m(1) ?? 0);\n}}\n"
    );
    lowered(&source);
    // A string and an array whose method an interface names: the string's
    // group by its tag, the objects read by name.
    let source = "interface L {\n  at(i: number): string | undefined;\n}\ntype A = { at: (i: number) => string | undefined };\nfunction f(u: L | A): string {\n  return u.at(1) ?? \"-\";\n}\nfunction main(): string {\n  return f(\"xyz\") + f([] as string[]);\n}\n";
    let typed_ast = lowered(source);
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|expr| matches!(expr.kind, TypedExprKind::TypeofTag { .. })),
        "{source}"
    );
}

#[test]
fn a_global_scope_interface_method_or_a_generic_one_beside_others_keeps_its_refusal() {
    // (The plain rule's other edges.) An array's `includes`, which no read
    // by name finds (INT-131's refusal: a run-time test of a value's
    // interface).
    let source = "function f(u: string[] | { includes: (k: string) => boolean }): boolean {\n  return u.includes(\"a\");\n}\n";
    assert_eq!(
        diagnostics_of(source)
            .into_iter()
            .map(|(message, _)| message)
            .collect::<Vec<_>>(),
        [not_lowered("the member `u.includes` of a union of types")],
        "{source}"
    );
    // `Map`'s `has` beside an object's function, which it was until the
    // re-pin of INT-123: `Map` is a class since SUB-489, its values told
    // apart by class (D-444), the object's read by name.
    let source = "function f(u: Map<string, number> | { has: (k: string) => boolean }): boolean {\n  return u.has(\"a\");\n}\n";
    lowered(source);
    // A method some interface declares generic, whose call passes its type
    // arguments, which a read by name cannot: a call of a union-typed value
    // with a generic member, refused naming row `generic-value-conversions`
    // (O-141) and its owner (I-453). (`Ok`'s result is a readonly array:
    // the union of the results holds `Err`'s `U[]` at it, a mutable
    // `unknown[]` being row `array-invariance`'s error, O-20, PRF-020.)
    let source = "interface Err<T> {\n  f<U>(a: (err: T) => U): U[];\n}\ninterface Ok<T> {\n  f(a: (err: T) => unknown): readonly unknown[];\n}\nfunction g(e: Err<0> | Err<1> | Ok<2>): number {\n  return e.f((x) => x).length;\n}\n";
    let found = diagnostics_of(source);
    assert_eq!(
        found
            .iter()
            .map(|(message, _)| message.clone())
            .collect::<Vec<_>>(),
        [not_lowered(
            "a call of `e.f`, a member some values of a union hold by name as a generic method"
        )],
        "{source}"
    );
    assert!(
        found[0].1.contains("`generic-value-conversions` (O-141)")
            && found[0].1.contains("owner INT-047, I-453")
            && found[0]
                .1
                .contains("tell the objects apart before the call"),
        "{found:#?}"
    );
}

#[test]
fn a_member_of_objects_that_hold_it_by_name_or_inherit_it_is_called_as_objects() {
    // (I-453.) `toString` of a `T | B` (an interface's method, an object
    // type's property): `Object`'s method on the objects' view, which the
    // back end dispatches to an own property or a class's method, else
    // `Object.prototype`'s; primitives by their tags first.
    for parameter in ["u: T | B", "u: T | B | string | number", "u: T | S"] {
        let source = format!(
            "interface T {{\n  toString(): string;\n}}\ninterface S {{\n  toString(): string;\n  k: number;\n}}\ntype B = {{ toString: () => string }};\nfunction f({parameter}): string {{\n  return u.toString();\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast).into_iter().any(|expr| matches!(
                &expr.kind,
                TypedExprKind::MethodCall { iface, .. } if iface.as_str() == "submilli:prelude#Object"
            )),
            "{source}"
        );
    }
    // (Round 2.) Only where each object's member is of `Object`'s type: a
    // `toString` of other parameters or result is the read by name of the
    // property JavaScript reads and its call, no `Object`'s method (I-470,
    // INT-096; an inherited one is SUB-2526's).
    for (members, call) in [
        ("toString(x?: string): string", "u.toString(\"q\")"),
        ("toString(radix: number): string", "u.toString(2)"),
        ("toString(): number", "String(u.toString())"),
    ] {
        let source = format!(
            "interface T {{\n  {members};\n}}\ninterface S {{\n  {members};\n  k: number;\n}}\nfunction f(u: T | S): string {{\n  return {call};\n}}\n"
        );
        let typed_ast = lowered(&source);
        let exprs = exprs(&typed_ast);
        assert!(
            !exprs.iter().any(|expr| matches!(
                &expr.kind,
                TypedExprKind::MethodCall { iface, .. } if iface.as_str() == "submilli:prelude#Object"
            )) && exprs.iter().any(|expr| matches!(
                &expr.kind,
                TypedExprKind::FieldAccess { name, .. } if name.name == "toString"
            )),
            "{source}"
        );
    }
    // A class's field of the name beside an interface's method: read by
    // name off the objects, an own property where the class's instance has
    // one (`Reading::Own`), as before.
    // (Round 6.) Beside an object that inherits it, which no read by name
    // finds: the route's refusal.
    let inherited = "interface I {\n  n: number;\n}\ninterface J {\n  toString(): string;\n  k: number;\n}\nclass B {\n  toString = (): string => \"f\";\n}\nfunction f(u: I | J | B): string {\n  return u.toString();\n}\n";
    assert_eq!(
        diagnostics_of(inherited)
            .into_iter()
            .map(|(message, _)| message)
            .collect::<Vec<_>>(),
        [not_lowered("the member `u.toString` of a union of types")],
        "{inherited}"
    );
    let source = "interface T {\n  toString(): string;\n}\nclass F {\n  toString = (): string => \"f\";\n}\nfunction f(u: T | F): string {\n  return u.toString();\n}\n";
    let typed_ast = lowered(source);
    assert!(
        !exprs(&typed_ast).into_iter().any(|expr| matches!(
            &expr.kind,
            TypedExprKind::MethodCall { iface, .. } if iface.as_str() == "submilli:prelude#Object"
        )),
        "{source}"
    );
}

const MIXED: &str = "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\n";

#[test]
fn a_union_of_function_types_beside_a_method_is_called_through_the_calls_signature() {
    // (I-446.) Each member takes the call's signature (the checker's, or a
    // cast's), so the held function is viewed as its function type with no
    // test (`union_member_call_signature`).
    for body in [
        "return u.m(1);",
        "return (u.m as (x: 1, y: string) => number)(1, \"abc\");",
    ] {
        let source = format!(
            "{MIXED}class U {{\n  m: ((x: 1) => number) | ((x: 1, y?: string) => number) = (x: 1) => 1;\n}}\nfunction f(u: A | U): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast).into_iter().any(|expr| matches!(
                &expr.kind,
                TypedExprKind::Cast {
                    target_ty: Type::Function { .. },
                    check: None,
                    ..
                }
            )),
            "{source}"
        );
    }
    // A generic member: row `generic-conversions`' rule (STC0036), never a
    // view by a plain signature.
    let source = format!(
        "{MIXED}class G {{\n  m: (<T>(x: T) => T) | ((x: 1, y?: string) => number) = (x: 1) => 1;\n}}\nfunction f(u: A | G): number {{\n  return u.m(1);\n}}\n"
    );
    let messages: Vec<String> = diagnostics_of(&source)
        .into_iter()
        .map(|(message, _)| message)
        .collect();
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(
        messages[0].contains("which has the generic member"),
        "{messages:#?}"
    );
    // Too few arguments for the union's signature: TypeScript's error,
    // which a directive does not hide and which covers the call.
    let source = format!(
        "{MIXED}class N {{\n  m: ((x: 1) => number) | ((x: 1, y: string) => number) = (x: 1) => 1;\n}}\nfunction f(u: A | N): number {{\n  // @ts-ignore\n  return u.m(1);\n}}\n"
    );
    assert_eq!(
        diagnostics_of(&source)
            .into_iter()
            .map(|(message, _)| message)
            .collect::<Vec<_>>(),
        ["Expected 2 arguments, but got 1.", IGNORE_WARNING],
        "{source}"
    );
}

#[test]
fn a_spread_through_a_cast_of_a_mixed_member_is_bound_by_the_casts_signature() {
    // (I-446.) The spread's arguments at the cast's parameters' types; a
    // dispatched call with a tuple's spread (I-447) at the function's own
    // past the union's signature.
    for (property, body) in [
        (
            "m = (x: 1, y?: string): number => 100;",
            "const xs: [string] = [\"abc\"];\n  return (u.m as (x: 1, y: string) => number)(1, ...xs);",
        ),
        (
            "m = (x: 1, y?: string): number => 100;",
            "return u.m(...([1] as [1]));",
        ),
        (
            "m?: (x: 1, y?: string) => number;",
            "const xs: [string] = [\"abc\"];\n  return (u.m as ((x: 1, y: string) => number) | undefined)?.(1, ...xs) ?? 0;",
        ),
    ] {
        let source = format!(
            "{MIXED}class B {{\n  {property}\n}}\nfunction f(u: A | B): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(receiver_calls(&typed_ast) > 0, "{source}");
    }
    // More arguments than the cast takes: TypeScript's error, which a
    // directive does not hide and which covers the call.
    let source = format!(
        "{MIXED}class B {{\n  m = (x: 1, y?: string): number => 100;\n}}\nfunction f(u: A | B): number {{\n  // @ts-ignore\n  return (u.m as (x: 1, y: string) => number)(1, ...[1, 2]);\n}}\n"
    );
    assert_eq!(
        diagnostics_of(&source)
            .into_iter()
            .map(|(message, _)| message)
            .collect::<Vec<_>>(),
        ["Expected 2 arguments, but got 3.", IGNORE_WARNING],
        "{source}"
    );
}

#[test]
fn an_asserted_link_a_chain_goes_on_after_throws_in_its_inner_chain_alone() {
    // (I-438.) Where `x` is `undefined`, the `!` of the inner chain's
    // `undefined` throws (`#absent_n`, asserted); where the call's value
    // is, the later `?.` gives `undefined`.
    let source = "function f(x: { h: string } | undefined): unknown {\n  return (x?.h.at!)?.(0)?.length;\n}\n";
    let typed_ast = lowered(source);
    let absent = temporaries(&typed_ast)
        .into_iter()
        .filter(|name| name.starts_with("#absent"))
        .count();
    assert_eq!(absent, 1, "{source}");
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|expr| matches!(expr.kind, TypedExprKind::Undefined)),
        "{source}"
    );
    // Deeper, with a `delete` at the end and a class's method.
    for body in [
        "return (o?.g?.f!)?.(2)?.k?.v;",
        "return delete (o?.g?.f!)?.(2)?.k;",
        "return (o?.a?.m!)?.()?.length;",
    ] {
        let source = format!(
            "class M {{\n  m(): string {{\n    return \"mm\";\n  }}\n}}\ntype O = {{ a?: M; g?: {{ f?: (n: number) => {{ k?: {{ v: number }} }} }} }};\nfunction f(o: O | undefined): unknown {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            temporaries(&typed_ast)
                .iter()
                .any(|name| name.starts_with("#absent")),
            "{source}"
        );
    }
    // No `!` (the guard's other edge): the inner chain's `undefined` flows
    // on, nothing asserted.
    let source = "function f(x: { h: string } | undefined): unknown {\n  return (x?.h.at)?.(0)?.length;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        !temporaries(&typed_ast)
            .iter()
            .any(|name| name.starts_with("#absent")),
        "{source}"
    );
}

#[test]
fn an_unproven_cast_of_a_method_called_is_the_casts_refusal() {
    // (I-439.) Under `!`, of a class's optional method and of a union's,
    // and through `?.` of a cast its types do not prove: the cast's
    // refusal with row `cast-targets`' help, never the method read as a
    // value.
    for (declarations, body, target) in [
        (
            "class C {\n  v = 1;\n  m?(): number {\n    return this.v;\n  }\n}\n",
            "const c = new C();\n  return (c.m as (() => number))!();",
            "() => number",
        ),
        (
            "class C {\n  v = 1;\n  m?(): number {\n    return this.v;\n  }\n}\n",
            "const c = new C();\n  return ((c.m as (() => number)))!!();",
            "() => number",
        ),
        (
            "class A {\n  v = 1;\n  m?(): number {\n    return this.v;\n  }\n}\nclass B {\n  w = 2;\n  m?(): number {\n    return this.w;\n  }\n}\nconst u: A | B = new A();\n",
            "return (u.m as (() => number))!();",
            "() => number",
        ),
        (
            "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\nclass B {\n  m?: (x: 1, y?: number) => number;\n}\nconst u: A | B = new A();\n",
            "return (u.m as ((x: number, y: number) => number) | undefined)?.(1, 2) ?? 0;",
            "((x: number, y: number) => number) | undefined",
        ),
    ] {
        let source = format!("{declarations}function main(): number {{\n  {body}\n}}\n");
        let found = diagnostics_of(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, common::untested_cast(target), "{source}");
    }
    // A cast assignable only by a method's parameters compared both ways,
    // of a union's member of methods and properties: no proof in
    // `submilli` mode (row `method-parameter-variance`, O-23, D-919), so
    // the cast's refusal (row `cast-targets`), not the method read as a
    // value.
    let source = "interface I {\n  f(x: 1): number;\n}\ninterface J {\n  g(x: 1 | 2, y: string): number;\n}\nclass A {\n  k = 1;\n  m(x: 1 | 2): number {\n    return this.k + x;\n  }\n}\nclass B {\n  m: I[\"f\"] | ((x: 1 | 2, y?: string) => number) = (x: 1 | 2, y?: string): number => 100 + x;\n}\nfunction f(u: A | B): number {\n  return (u.m as J[\"g\"])(2, \"s\");\n}\n";
    let found = diagnostics_of(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].0,
        common::untested_cast("(x: 1 | 2, y: string) => number")
    );
    // A proven cast under `!` lowers (the guard's other edge).
    let source = "class C {\n  v = 1;\n  m?(): number {\n    return this.v;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  return (c.m as (() => number) | undefined)!();\n}\n";
    lowered(source);
}

#[test]
fn the_call_forms_lower_beside_an_error_with_the_checkers_diagnostic_alone() {
    // (INT-026.) Each form in a program with an error elsewhere: the
    // checker's diagnostic, none of the lowering's.
    let source = format!(
        "{INTERFACE}class U {{\n  m: ((x: 1) => number) | ((x: 1, y?: string) => number) = (x: 1) => 1;\n}}\n{MIXED}class P {{\n  m?: (x: 1, y?: number) => number;\n}}\nconst xs: [string] = [\"a\"];\nfunction f(u: I | B, v: A | U, p: A | P, w: {{ h: string }} | undefined): unknown {{\n  const z: number = \"x\";\n  return [u.m(1), (u.m as (x: number, y: number) => number)(1, 2), v.m(1), (v.m as (x: 1, y: string) => number)(1, ...xs), (p.m! as (x: 1, y: number) => number)(1, 2), (w?.h.at!)?.(0)?.length];\n}}\n"
    );
    assert_eq!(
        diagnostics_of(&source)
            .into_iter()
            .map(|(message, _)| message)
            .collect::<Vec<_>>(),
        ["Type 'string' is not assignable to type 'number'."],
        "{source}"
    );
}

#[test]
fn the_call_forms_lower_in_bounded_time() {
    // A union of 1,000 interfaces' methods beside a property (the plain
    // rule reads each value once), a union of 1,000 function types beside a
    // method (one relation per member), and a chain of 1,000 asserted links
    // (the walk marks each step once): within the tree's height or its
    // limit, never an internal failure.
    let mut source = String::new();
    let mut union = Vec::new();
    for index in 0..1000 {
        writeln!(
            source,
            "interface I{index} {{\n  m(x: number): number;\n  i{index}: number;\n}}"
        )
        .unwrap();
        union.push(format!("I{index}"));
    }
    let mut functions = Vec::new();
    for index in 0..1000 {
        functions.push(format!("((x: 1, y?: {index}) => number)"));
    }
    writeln!(
        source,
        "type B = {{ m: (x: number) => number }};\nfunction f(u: {} | B): number {{\n  return u.m(1);\n}}\n{MIXED}class U {{\n  m: {} = (x: 1) => 1;\n}}\nfunction g(v: A | U): number {{\n  return v.m(1);\n}}",
        union.join(" | "),
        functions.join(" | ")
    )
    .unwrap();
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    let mut chain = String::from("x");
    for _ in 0..1000 {
        chain = format!("({chain}?.f!)?.()");
    }
    let source = format!(
        "type X = {{ f?: () => X | undefined }};\nfunction h(x: X | undefined): unknown {{\n  return {chain};\n}}\n"
    );
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    // Within the tree's height or its limit: never an internal failure.
    assert!(
        diagnostics.iter().all(|diagnostic| diagnostic
            .message
            .starts_with("lowered expression nesting exceeds")),
        "{diagnostics:#?}"
    );
}
