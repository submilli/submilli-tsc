//! The classes of the global scope the host makes the objects of
//! (INT-071, D-730 to D-733): `Map`, `Set`, `RegExp`, `TextEncoder`,
//! `TextDecoder` and the `Temporal` types, classes of the runtime since
//! the re-pin of INT-123 (SUB-489, SUB-2580 to SUB-2582).
//!
//! `x instanceof Map` is the contract's `InstanceOf` of the class (at
//! `unknown` for each of its type parameters); a class of the script
//! extends one (`class Counter extends Map<string, number>`), calls its
//! constructor and its methods through `super` and reads its accessors
//! through `super`; a class of the global scope read as a value is the
//! contract's `ClassValue`, an `unknown`; and `x instanceof Object` is the
//! value's `typeof` test. A subclass inherits the statics of a class the
//! global scope renders as an interface beside its constructor's value
//! (`Day.from` of a `Day extends Temporal.PlainDate`), and may declare a
//! field over an accessor of one (INT-132). The parity crate runs such
//! programs through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/883_*.ts` to `893`, and
//! `1211` to `1233`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    TypedClassDecl, TypedExpr, TypedExprKind, TypedStmtKind, TypedTypeDecl, TypeofTagKind,
};
use submilli_front_end::{ExprId, FileId, MangledName, StmtId, Type, TypedAst, mangle};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower with no diagnostic.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// The pin's TS2358 at `instanceof`'s left operand.
const INSTANCEOF_LEFT: &str = "The left-hand side of an 'instanceof' expression must be of type 'any', an object type or a type parameter.";

/// The pin's TS2359 at `instanceof`'s right operand.
const INSTANCEOF_RIGHT: &str = "The right-hand side of an 'instanceof' expression must be either of type 'any', a class, function, or other type assignable to the 'Function' interface type, or an object type with a 'Symbol.hasInstance' method.";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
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

fn stmts(typed_ast: &TypedAst) -> Vec<&TypedStmtKind> {
    (0..typed_ast.stmts_len())
        .map(|index| {
            &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
        })
        .collect()
}

fn class<'t>(typed_ast: &'t TypedAst, name: &str) -> &'t TypedClassDecl {
    typed_ast
        .types
        .iter()
        .find_map(|declaration| match declaration {
            TypedTypeDecl::Class(class) if class.name.name == name => Some(class),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no class {name}"))
}

/// The name and the type arguments of each class an `InstanceOf` of the
/// tree tests, in the tree's order.
fn tested_classes(typed_ast: &TypedAst) -> Vec<(String, Vec<Type>)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::InstanceOf { class, .. } => {
                assert_eq!(expr.ty, Type::Boolean);
                match class {
                    Type::ClassRef { name, args, .. } => Some((name.clone(), args.clone())),
                    other => panic!("an `InstanceOf` of {other:?}"),
                }
            }
            _ => None,
        })
        .collect()
}

/// The classes the tree reads as values, in the tree's order.
fn class_values(typed_ast: &TypedAst) -> Vec<MangledName> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::ClassValue { class } => {
                assert_eq!(expr.ty, Type::Unknown);
                Some(class.clone())
            }
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------
// `instanceof` of a class the host makes the objects of
// ---------------------------------------------------------------------

#[test]
fn instanceof_of_a_host_made_class_is_the_contract_s_instance_of_the_class() {
    // A class of type parameters is tested at `unknown` for each (they
    // name nothing outside the class's own declaration); a class the
    // global scope renders as an interface beside the value of its name
    // (`RegExp`, D-703) is tested as the class it is; in parentheses and
    // by a namespace's member too, named or by a literal key.
    for (right, name, args) in [
        ("Map", "Map", vec![Type::Unknown, Type::Unknown]),
        ("Set", "Set", vec![Type::Unknown]),
        ("(Set)", "Set", vec![Type::Unknown]),
        ("RegExp", "RegExp", Vec::new()),
        ("TextEncoder", "TextEncoder", Vec::new()),
        ("TextDecoder", "TextDecoder", Vec::new()),
        ("Temporal.PlainDate", "PlainDate", Vec::new()),
        ("(Temporal.Duration)", "Duration", Vec::new()),
        ("Temporal[\"PlainDate\"]", "PlainDate", Vec::new()),
        ("(Temporal[`PlainTime`])", "PlainTime", Vec::new()),
        ("((Temporal))[\"PlainDate\"]", "PlainDate", Vec::new()),
    ] {
        let source = format!(
            "function f(x: unknown): boolean {{\n  return x instanceof {right};\n}}\nfunction main(): number {{\n  return f(1) ? 1 : 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let tested = tested_classes(&typed_ast);
        assert_eq!(tested.len(), 1, "{source}");
        assert!(
            tested[0].0.ends_with(name) && tested[0].1 == args,
            "{source}\n{tested:#?}"
        );
    }
}

#[test]
fn instanceof_of_a_host_made_class_narrows_its_value() {
    // A union's arm is the class's instance at the union's own type
    // arguments, whose members are read; the negation leaves the other
    // arms.
    let source = "function f(x: Map<string, number> | Set<string> | number[]): number {\n  if (x instanceof Map) {\n    return x.size + (x.get(\"a\") ?? 0);\n  }\n  if (!(x instanceof Set)) {\n    return x.length;\n  }\n  return x.has(\"a\") ? 1 : 0;\n}\nfunction g(x: unknown): string {\n  if (x instanceof RegExp) {\n    return x.source;\n  }\n  if (x instanceof Temporal.PlainDate) {\n    return String(x.year);\n  }\n  return \"\";\n}\nfunction main(): number {\n  return f([1]) + g(1).length;\n}\n";
    let typed_ast = lowered(source);
    let names: Vec<String> = tested_classes(&typed_ast)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names.len(), 4, "{names:#?}");
    // A value of `unknown` narrowed to a class of type parameters is the
    // class at `any` for each (TypeScript's narrowing, I-035): row
    // `any-ban`'s error at the narrowed read (PRF-015), as a script's
    // generic class's is, which covers the lowering's refusal of its type.
    let source = "function f(x: unknown): number {\n  if (x instanceof Map) {\n    return x.size;\n  }\n  return 0;\n}\nfunction main(): number {\n  return f(1);\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let read = u32::try_from(source.find("x.size").unwrap()).unwrap();
    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| (
                diagnostic.span.start,
                diagnostic.span.end,
                diagnostic.message.as_str()
            ))
            .collect::<Vec<_>>(),
        [(
            read,
            read + 1,
            "TypeScript narrows 'x' here to 'Map<any, any>', whose 'any' is excluded from this language profile."
        )]
    );
}

#[test]
fn instanceof_of_a_host_made_class_keeps_the_refusals_of_its_operands() {
    // A value that holds the class's constructor is its type's refusal
    // (row `construct-signatures`); a global value that is no class is row
    // `class-forms`'.
    for (source, construct) in [
        (
            "function f(x: unknown): boolean {\n  const M = Map;\n  return x instanceof M;\n}\nfunction main(): number { return 0; }",
            "the type `typeof Map`",
        ),
        (
            "function f(x: unknown): boolean {\n  return x instanceof Number;\n}\nfunction main(): number { return 0; }",
            "`instanceof` of the value `Number` that is no class",
        ),
        // A key that is no literal names no class to the lowering (CD-027
        // (b)'s, a value held).
        (
            "function f(x: unknown): boolean {\n  const k: \"PlainDate\" = \"PlainDate\";\n  return x instanceof Temporal[k];\n}\nfunction main(): number { return 0; }",
            "`instanceof` of the value `Temporal[k]` that is no class",
        ),
        // (The key's receiver is a name, as a member's is: of any other
        // expression the value is its own.)
        (
            "function f(x: unknown): boolean {\n  return x instanceof Temporal![\"PlainDate\"];\n}\nfunction main(): number { return 0; }",
            "`instanceof` of the value `Temporal![\"PlainDate\"]` that is no class",
        ),
        (
            "function f(x: unknown): boolean {\n  return x instanceof (Temporal!)[\"PlainDate\"];\n}\nfunction main(): number { return 0; }",
            "`instanceof` of the value `(Temporal!)[\"PlainDate\"]` that is no class",
        ),
    ] {
        let found = messages(source);
        assert!(
            found
                .iter()
                .all(|message| *message == not_lowered(construct))
                && !found.is_empty(),
            "{source}\n{found:#?}"
        );
    }
    // A left operand of primitive values alone (TS2358), and a literal key
    // of a member that is no class or of an object's property (TS2359):
    // the pin's error, which a suppression directive does not hide (row
    // `suppression-directives`) and which covers the operand, with the
    // directive's warning.
    for (source, error) in [
        (
            "function f(x: string): boolean {\n  // @ts-ignore\n  return x instanceof Map;\n}\nfunction main(): number { return 0; }",
            INSTANCEOF_LEFT,
        ),
        (
            "function f(x: unknown): boolean {\n  // @ts-ignore\n  return x instanceof Temporal[\"Now\"];\n}\nfunction main(): number { return 0; }",
            INSTANCEOF_RIGHT,
        ),
        (
            "function f(x: unknown): boolean {\n  const o = { PlainDate: 2 };\n  // @ts-ignore\n  return x instanceof o[\"PlainDate\"];\n}\nfunction main(): number { return 0; }",
            INSTANCEOF_RIGHT,
        ),
    ] {
        assert_eq!(messages(source), [error, WARNING], "{source}");
    }
}

#[test]
fn instanceof_of_a_host_made_class_lowers_in_a_program_with_errors() {
    // INT-026: the checker's error alone.
    let source = "function f(x: unknown): boolean {\n  const s: string = 1;\n  return x instanceof Map || x instanceof RegExp;\n}\nfunction main(): number { return 0; }";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, ["Type 'number' is not assignable to type 'string'."]);
    assert_eq!(tested_classes(&typed_ast).len(), 2);
}

// ---------------------------------------------------------------------
// `x instanceof Object`
// ---------------------------------------------------------------------

#[test]
fn instanceof_object_is_the_values_typeof_test_and_its_error_the_checkers_alone() {
    // The prelude's `ObjectConstructor` has no construct signature: the
    // pin's TS2359 (I-593, SUB-2647). The program lowers with that error
    // alone (INT-026), the test the value's `typeof`: the value held once,
    // `typeof v === "object" ? v !== null : typeof v === "function"`.
    let source = "function f(x: unknown): boolean {\n  return x instanceof Object;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        found,
        [
            "The right-hand side of an 'instanceof' expression must be either of type 'any', a class, function, or other type assignable to the 'Function' interface type, or an object type with a 'Symbol.hasInstance' method."
        ]
    );
    form_of_the_object_test(&typed_ast);
    // In parentheses too, where a suppression directive does not hide the
    // error (row `suppression-directives`): the error and the directive's
    // warning.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function f(x: unknown): boolean {\n  // @ts-ignore\n  return x instanceof (Object);\n}\nfunction main(): number {\n  return 0;\n}\n",
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, [INSTANCEOF_RIGHT, WARNING]);
    form_of_the_object_test(&typed_ast);
}

/// Asserts the one `instanceof Object` of `typed_ast`: a `Sequence` of
/// the value's `const`, whose result is the `Ternary` of the two `typeof`
/// tests and the comparison with `null`, each reading the held value.
fn form_of_the_object_test(typed_ast: &TypedAst) {
    let all = exprs(typed_ast);
    assert!(tested_classes(typed_ast).is_empty());
    let sequences: Vec<_> = all
        .iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Sequence { stmts, result } => Some((stmts, *result, &expr.ty)),
            _ => None,
        })
        .collect();
    assert_eq!(sequences.len(), 1);
    let (held, result, ty) = &sequences[0];
    assert_eq!(**ty, Type::Boolean);
    assert_eq!(held.len(), 1);
    let TypedStmtKind::Const { name, ty, .. } = &typed_ast.try_stmt(held[0]).unwrap().kind else {
        panic!("the held value is no `const`");
    };
    assert_eq!(*ty, Type::Unknown);
    let TypedExprKind::Ternary { cond, then_, else_ } = &typed_ast.try_expr(*result).unwrap().kind
    else {
        panic!("the test is no `Ternary`");
    };
    let tag_of = |id: ExprId| -> TypeofTagKind {
        let expr = typed_ast.try_expr(id).unwrap();
        assert_eq!(expr.ty, Type::Boolean);
        match &expr.kind {
            TypedExprKind::TypeofTag { value, tag } => {
                assert!(
                    matches!(&typed_ast.try_expr(*value).unwrap().kind,
                        TypedExprKind::LocalRef { ident: read, .. } if read.name == name.name),
                    "the test reads the held value"
                );
                *tag
            }
            other => panic!("no `typeof` test: {other:?}"),
        }
    };
    assert_eq!(tag_of(*cond), TypeofTagKind::Object);
    assert_eq!(tag_of(*else_), TypeofTagKind::Function);
    let TypedExprKind::Binary { op, lhs, rhs } = &typed_ast.try_expr(*then_).unwrap().kind else {
        panic!("the object's test is no comparison");
    };
    assert_eq!(*op, submilli_front_end::BinOp::NotEq);
    assert!(matches!(
        &typed_ast.try_expr(*lhs).unwrap().kind,
        TypedExprKind::LocalRef { ident: read, .. } if read.name == name.name
    ));
    assert!(matches!(
        typed_ast.try_expr(*rhs).unwrap().kind,
        TypedExprKind::Null
    ));
    // The value is evaluated once: the three reads are of the temporary.
    let typeofs = all
        .iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::TypeofTag { .. }))
        .count();
    assert_eq!(typeofs, 2);
}

#[test]
fn instanceof_object_of_a_primitive_value_under_a_directive_is_the_pins_errors() {
    // The pin's TS2358, as of every class, and TS2359, which a suppression
    // directive does not hide (row `suppression-directives`): they cover
    // the test, with the directive's warning.
    let source = "function f(x: string): boolean {\n  // @ts-ignore\n  return x instanceof Object;\n}\nfunction main(): number { return 0; }";
    assert_eq!(
        messages(source),
        [INSTANCEOF_LEFT, INSTANCEOF_RIGHT, WARNING]
    );
}

// ---------------------------------------------------------------------
// A class of the script extending a class the host makes the objects of
// ---------------------------------------------------------------------

#[test]
fn a_class_extends_a_host_made_class_at_its_type_arguments() {
    let source = "class Counter extends Map<string, number> {\n  bumps = 0;\n}\nclass Bag<T> extends Set<T> {}\nclass Word extends RegExp {}\nclass Enc extends TextEncoder {}\nclass Day extends Temporal.PlainDate {}\nclass Deep extends Counter {}\nfunction main(): number {\n  return new Counter().size + new Bag<number>().size + new Deep([[\"a\", 1]]).size;\n}\n";
    let typed_ast = lowered(source);
    let base = |name: &str| -> (MangledName, Vec<Type>) {
        let extends = class(&typed_ast, name).extends.as_ref().unwrap();
        (extends.parent.clone(), extends.args.clone())
    };
    assert_eq!(
        base("Counter"),
        (mangle::prelude("Map"), vec![Type::String, Type::Number])
    );
    assert_eq!(
        base("Bag"),
        (mangle::prelude("Set"), vec![Type::TypeVar("T".to_string())])
    );
    assert_eq!(base("Word"), (mangle::prelude("RegExp"), Vec::new()));
    assert_eq!(base("Enc"), (mangle::prelude("TextEncoder"), Vec::new()));
    let (day, args) = base("Day");
    assert!(mangle::is_builtin(&day) && day.as_str().ends_with("PlainDate") && args.is_empty());
    assert!(!mangle::is_builtin(&base("Deep").0));
}

#[test]
fn a_subclass_of_a_host_made_class_calls_its_constructor_and_members_through_super() {
    // `super(…)` passes the base's constructor's arguments; `super.set(…)`
    // is the `SuperMethodCall` of the class that declares the method, the
    // prelude's; `super.size` the `SuperGet` of its accessor.
    let source = "class Counter extends Map<string, number> {\n  constructor(entries: [string, number][]) {\n    super(entries);\n  }\n  override set(k: string, v: number): Map<string, number> {\n    return super.set(k.toUpperCase(), v);\n  }\n  override get size(): number {\n    return super.size + 100;\n  }\n  override has(k: string): boolean {\n    return super[\"has\"](k);\n  }\n}\nclass Word extends RegExp {\n  constructor(w: string) {\n    super(w, \"g\");\n  }\n  override test(s: string): boolean {\n    return super.test(s);\n  }\n}\nfunction main(): number {\n  return new Counter([]).size + (new Word(\"a\").test(\"a\") ? 1 : 0);\n}\n";
    let typed_ast = lowered(source);
    let all = exprs(&typed_ast);
    let mut calls: Vec<(MangledName, String, usize)> = all
        .iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::SuperMethodCall {
                owner,
                name,
                args,
                type_args,
            } => {
                assert!(type_args.is_empty());
                Some((owner.clone(), name.name.clone(), args.len()))
            }
            _ => None,
        })
        .collect();
    calls.sort();
    assert_eq!(
        calls,
        [
            (mangle::prelude("Map"), "has".to_string(), 1),
            (mangle::prelude("Map"), "set".to_string(), 2),
            (mangle::prelude("RegExp"), "test".to_string(), 1),
        ]
    );
    let gets: Vec<(MangledName, String)> = all
        .iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::SuperGet { owner, name } => Some((owner.clone(), name.name.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(gets, [(mangle::prelude("Map"), "size".to_string())]);
    let constructors = all
        .iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::SuperCtorCall { .. }))
        .count();
    assert_eq!(constructors, 2);
}

#[test]
fn a_subclass_of_a_host_made_class_is_tested_and_used_as_its_base() {
    // `instanceof` of the subclass and of the base; the instance where
    // the base's type is expected; a field over the base's method is the
    // instance's own property (`over_prototype`).
    let source = "class Counter extends Map<string, number> {\n  has = (k: string): boolean => k === \"x\";\n}\nfunction size(m: Map<string, number>): number {\n  return m.size;\n}\nfunction f(x: unknown): number {\n  return x instanceof Counter ? 1 : x instanceof Map ? 2 : 3;\n}\nfunction main(): number {\n  const c = new Counter();\n  return size(c) + f(c);\n}\n";
    let typed_ast = lowered(source);
    let names: Vec<String> = tested_classes(&typed_ast)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names[0].ends_with("Counter") && names[1].ends_with("Map"));
    let has = class(&typed_ast, "Counter")
        .fields
        .iter()
        .find(|field| field.name.name == "has")
        .unwrap();
    assert!(has.over_prototype);
}

#[test]
fn what_a_subclass_of_a_host_made_class_leaves_is_refused_with_its_owner() {
    for (source, construct) in [
        // `toString` through `super`, which no class of the chain declares
        // (`Object.prototype.toString` of a `Map`, `RegExp`'s own): the
        // contract calls the prototype's `toString` of an `Error` alone
        // (CD-021 (c), EXT-001).
        (
            "class C extends Map<string, number> {\n  toString(): string {\n    return super.toString();\n  }\n}\nfunction main(): number { return 0; }",
            "the call of `super.toString`, a method no class of the chain declares",
        ),
        (
            "class R extends RegExp {\n  toString(): string {\n    return super.toString();\n  }\n}\nfunction main(): number { return 0; }",
            "the call of `super.toString`, a method no class of the chain declares",
        ),
        // A base the global scope declares as no class stays refused.
        (
            "class R extends Uint8Array {}\nfunction main(): number { return 0; }",
            "the base `Uint8Array` of the class `R`, which the global scope declares as no class",
        ),
    ] {
        assert_eq!(messages(source), [not_lowered(construct)], "{source}");
    }
}

#[test]
fn a_class_extends_a_host_made_class_named_by_a_literal_key() {
    // `extends Temporal["PlainDate"]`, which TypeScript reads as
    // `Temporal.PlainDate`.
    let source = "class Day extends Temporal[\"PlainDate\"] {\n  twice(): number {\n    return this.year * 2;\n  }\n}\nfunction main(): number {\n  const d = new Day(2020, 1, 2);\n  return d.twice() + (d instanceof Temporal[\"PlainDate\"] ? 1 : 0);\n}\n";
    let typed_ast = lowered(source);
    let extends = class(&typed_ast, "Day").extends.as_ref().unwrap();
    assert!(
        extends.parent.as_str().ends_with("PlainDate"),
        "{extends:?}"
    );
    assert_eq!(tested_classes(&typed_ast).len(), 1);
    // The namespace in parentheses names it too.
    let typed_ast = lowered(
        "class Day extends (Temporal)[\"PlainDate\"] {}\nfunction main(): number {\n  return new Day(2020, 1, 2).year;\n}\n",
    );
    let extends = class(&typed_ast, "Day").extends.as_ref().unwrap();
    assert!(
        extends.parent.as_str().ends_with("PlainDate"),
        "{extends:?}"
    );
}

#[test]
fn a_subclass_of_map_with_no_type_arguments_is_a_map_of_unknown() {
    // The prelude's `Map` and `Set` give each type parameter the default
    // `unknown` (SUB-2653, I-632), where TypeScript's library gives the
    // base by the constructor's `new (): Map<any, any>`.
    let source = "class C extends Map {}\nclass D extends Set {}\nfunction main(): number {\n  const c = new C();\n  c.set(\"a\", 1);\n  const d = new D();\n  d.add(2);\n  return c.size + d.size;\n}\n";
    let typed_ast = lowered(source);
    for (name, base, arguments) in [
        ("C", "Map", vec![Type::Unknown, Type::Unknown]),
        ("D", "Set", vec![Type::Unknown]),
    ] {
        let extends = class(&typed_ast, name).extends.as_ref().unwrap();
        assert_eq!(extends.parent, mangle::prelude(base));
        assert_eq!(extends.args, arguments);
    }
}

#[test]
fn a_chained_call_on_a_subclass_of_map_is_the_checkers_error_alone() {
    // The prelude's `Map#set` and `Set#add` return the base class, where
    // TypeScript's library returns `this` (I-624, SUB-2648): the chained
    // call of the subclass's method is the checker's error, none of the
    // lowering's own.
    let source = "class Counter extends Map<string, number> {\n  bump(): number {\n    return 1;\n  }\n}\nclass Tags extends Set<string> {\n  count(): number {\n    return this.size;\n  }\n}\nfunction main(): number {\n  return new Counter().set(\"a\", 1).bump() + new Tags().add(\"x\").count();\n}\n";
    assert_eq!(
        messages(source),
        [
            "Property 'bump' does not exist on type 'Map<string, number>'.",
            "Property 'count' does not exist on type 'Set<string>'."
        ]
    );
}

#[test]
fn a_subclass_of_a_host_made_class_lowers_in_a_program_with_errors() {
    // INT-026: the checker's error alone.
    let source = "class Counter extends Map<string, number> {\n  override get size(): number {\n    const s: string = 1;\n    return super.size;\n  }\n}\nfunction main(): number { return new Counter().size; }";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, ["Type 'number' is not assignable to type 'string'."]);
    assert!(class(&typed_ast, "Counter").extends.is_some());
}

// ---------------------------------------------------------------------
// INT-132: a class the global scope renders as an interface beside a value
// ---------------------------------------------------------------------

/// The `Temporal` types, each with a constructor's arguments and an
/// accessor of a number.
const TEMPORAL: [(&str, &str, &str); 8] = [
    ("Duration", "0, 0, 0, 1", "days"),
    ("Instant", "1000000n", "epochMilliseconds"),
    ("PlainDate", "2020, 1, 2", "day"),
    ("PlainDateTime", "2020, 1, 2, 3", "hour"),
    ("PlainMonthDay", "1, 2", "day"),
    ("PlainTime", "3, 4", "minute"),
    ("PlainYearMonth", "2020, 1", "month"),
    ("ZonedDateTime", "1000000n, \"UTC\"", "epochMilliseconds"),
];

#[test]
fn a_subclass_of_a_temporal_type_is_a_value_of_its_base() {
    // I-633: the types' methods take and return each other, one cycle of
    // types that row `generic-value-conversions`' rule decides.
    for (name, arguments, read) in TEMPORAL {
        lowered(&format!(
            "class Sub extends Temporal.{name} {{}}\ninterface Like {{\n  readonly {read}: number;\n}}\ninterface Mine extends Temporal.{name} {{\n  readonly tag?: string;\n}}\nfunction f(v: Temporal.{name}): number {{\n  return v.{read};\n}}\nfunction g(v: Like): number {{\n  return v.{read};\n}}\nfunction h(v: Mine): number {{\n  return f(v);\n}}\nfunction made(): Temporal.{name} {{\n  return new Sub({arguments});\n}}\nfunction main(): number {{\n  const held: {{ v: Temporal.{name} }} = {{ v: new Sub({arguments}) }};\n  const list: Temporal.{name}[] = [new Sub({arguments})];\n  return f(new Sub({arguments})) + g(new Temporal.{name}({arguments})) + made().{read} + held.v.{read} + list.length;\n}}\n"
        ));
    }
}

#[test]
fn a_field_over_an_accessor_of_a_class_rendered_beside_a_value_is_the_instance_s_own() {
    // I-637: TypeScript sees a property of an interface, which a field
    // redeclares; JavaScript's instance has its own property over the
    // prototype's accessor.
    let over = |source: &str, class_name: &str, field: &str| {
        let typed_ast = lowered(source);
        let declared = class(&typed_ast, class_name)
            .fields
            .iter()
            .find(|declared| declared.name.name == field)
            .unwrap_or_else(|| panic!("no field {field}"))
            .over_prototype;
        assert!(declared, "{source}");
    };
    over(
        "class R extends RegExp {\n  source = \"x\";\n}\nfunction main(): string { return new R(\"a\").source; }",
        "R",
        "source",
    );
    over(
        "class G extends RegExp {\n  constructor(public global: boolean) {\n    super(\"a\");\n  }\n}\nfunction main(): boolean { return new G(true).global; }",
        "G",
        "global",
    );
    // Below a class between that declares none.
    over(
        "class M extends RegExp {}\nclass R extends M {\n  readonly flags: string = \"x\";\n}\nfunction main(): string { return new R(\"a\").flags; }",
        "R",
        "flags",
    );
    for (name, arguments, read) in TEMPORAL {
        over(
            &format!(
                "class D extends Temporal.{name} {{\n  {read} = 5;\n  above(): number {{\n    return super.{read} + this.{read};\n  }}\n}}\nfunction main(): number {{ return new D({arguments}).above(); }}"
            ),
            "D",
            read,
        );
    }
    // Over an accessor of a class between, the pin's TS2610 alone.
    assert_eq!(
        messages(
            "class M extends RegExp {\n  override get source(): string { return \"m\"; }\n}\nclass R extends M {\n  source = \"x\";\n}\nfunction main(): number { return 0; }"
        ),
        [
            "'source' is defined as an accessor in class 'M', but is overridden here in 'R' as an instance property."
        ]
    );
    // A program with errors (INT-026): the checker's alone.
    assert_eq!(
        messages(
            "const bad: number = \"x\";\nclass R extends RegExp {\n  source = \"x\";\n}\nfunction main(): number { return 0; }"
        ),
        ["Type 'string' is not assignable to type 'number'."]
    );
}

/// The static uses of a built-in's constructor in the tree of `source`: the
/// interface's method or the constructor each names, with the class
/// `inherited_static_receivers` lists for it.
fn host_static_uses(source: &str) -> Vec<(String, Option<String>)> {
    let typed_ast = lowered(source);
    let listed = &typed_ast.inherited_static_receivers;
    let mut uses = Vec::new();
    for index in 0..typed_ast.exprs_len() {
        let id = ExprId(u32::try_from(index).unwrap());
        let named = match &typed_ast.try_expr(id).unwrap().kind {
            TypedExprKind::FunctionRef { mangled, .. } => mangled.as_str().to_string(),
            TypedExprKind::MethodCall {
                receiver,
                iface,
                member: submilli_front_end::Member::Named(name),
                ..
            }
            | TypedExprKind::GenericMethodCall {
                receiver,
                iface,
                member: submilli_front_end::Member::Named(name),
                ..
            } => {
                assert!(
                    matches!(
                        typed_ast.try_expr(*receiver).unwrap().kind,
                        TypedExprKind::GlobalRef { .. }
                    ),
                    "{source}"
                );
                format!("{}#{}", iface.as_str(), name.name)
            }
            _ => continue,
        };
        let class = listed.get(&id).map(|class| class.as_str().to_string());
        uses.push((named, class));
    }
    uses
}

#[test]
fn a_static_inherited_from_a_built_in_s_constructor_is_the_constructor_s() {
    // I-628: by the class's name a use of the class (it may not be
    // initialized yet), through `this` and `super` of a static member not.
    let from = "submilli:prelude#Temporal#PlainDateConstructor#from".to_string();
    let named = Some("main#Day".to_string());
    for (body, class) in [
        ("Day.from(\"2020-01-02\").year", &named),
        ("(Day).from(\"2020-01-02\").year", &named),
        ("Day!.from(\"2020-01-02\").year", &named),
        ("Day[\"from\"](\"2020-01-02\").year", &named),
        ("Day.from.length", &named),
        ("Day[\"from\"].length", &named),
        ("Temporal.PlainDate.from(\"2020-01-02\").year", &None),
    ] {
        let source = format!(
            "class Day extends Temporal.PlainDate {{}}\nfunction main(): number {{ return {body}; }}"
        );
        assert_eq!(
            host_static_uses(&source),
            [(from.clone(), class.clone())],
            "{source}"
        );
    }
    for body in [
        "this.from(s).year",
        "super.from(s).year",
        "(this)[\"from\"](s).year",
        "super[\"from\"](s).year",
        "this.from.length",
        "super.from.length",
    ] {
        let source = format!(
            "class Day extends Temporal.PlainDate {{\n  static m(s: string): number {{\n    return {body};\n  }}\n}}\nfunction main(): number {{ return Day.m(\"2020-01-02\"); }}"
        );
        assert_eq!(
            host_static_uses(&source),
            [(from.clone(), None)],
            "{source}"
        );
    }
    // Of `RegExp`, past a class between.
    assert_eq!(
        host_static_uses(
            "class R extends RegExp {}\nclass S extends R {}\nfunction main(): string { return S.escape(\".\"); }"
        ),
        [(
            "submilli:prelude#RegExpConstructor#escape".to_string(),
            Some("main#S".to_string())
        )]
    );
}

#[test]
fn a_static_declared_below_is_the_one_a_copy_s_this_reaches() {
    let source = "class Day extends Temporal.PlainDate {\n  static m(s: string): number {\n    return this.from(s).year;\n  }\n}\ntype Item = Parameters<typeof Temporal.PlainDate.from>[0];\ntype Options = Parameters<typeof Temporal.PlainDate.from>[1];\nclass Own extends Day {\n  static override from(item: Item, options?: Options): Temporal.PlainDate {\n    return new Temporal.PlainDate(1999, 1, 1);\n  }\n}\nfunction main(): number { return Own.m(\"2020-01-02\") + Day.m(\"2020-01-02\"); }";
    let typed_ast = lowered(source);
    let called: Vec<&str> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Call { mangled, .. } if mangled.as_str().ends_with("#from") => {
                Some(mangled.as_str())
            }
            // (A `new` of the built-in is a call of its construct signature.)
            TypedExprKind::GenericMethodCall {
                iface,
                member: submilli_front_end::Member::Named(_),
                ..
            } if iface.as_str().ends_with("PlainDateConstructor") => Some(iface.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        called.len(),
        2,
        "one of `Own`'s and one of the built-in's: {called:?}"
    );
    assert!(called.iter().any(|name| name.contains("Own")), "{called:?}");
    // One that takes other parameters than the built-in's is the error of
    // its class.
    let found = messages(
        "class Day extends Temporal.PlainDate {\n  static m(s: string): number {\n    return this.from(s).year;\n  }\n}\nclass Own extends Day {\n  static from(item: number): Temporal.PlainDate {\n    return new Temporal.PlainDate(item, 1, 1);\n  }\n}\nfunction main(): number { return Own.m(\"2020-01-02\"); }",
    );
    assert!(
        found[0].contains("static side"),
        "the class's error: {found:?}"
    );
    assert!(
        found
            .iter()
            .all(|message| !message.contains("cannot lower")),
        "{found:?}"
    );
}

/// The names of the functions of the tree of `source` that end in `suffix`.
fn functions_named(typed_ast: &TypedAst, suffix: &str) -> usize {
    typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name.ends_with(suffix))
        .count()
}

#[test]
fn an_own_static_field_read_early_gives_the_built_in_s_static() {
    // Its getter returns the constructor's function until the field's
    // initializer has run (`static_shadows`).
    let of_escape = |field: &str| {
        lowered(&format!(
            "class A extends RegExp {{\n  static k(): string {{ return this.escape(\".\"); }}\n}}\nclass B extends A {{\n  {field}\n}}\nfunction main(): string {{ return B.k(); }}"
        ))
    };
    let field = "static override escape = (s: string): string => \"E\" + s;";
    let early = of_escape(&format!("static {{ this.k(); }}\n  {field}"));
    assert_eq!(functions_named(&early, ".get escape"), 1);
    let returned = early.functions.iter().any(|function| {
        function.name.name.ends_with(".get escape")
            && exprs(&early).iter().any(|expr| {
                expr.span == function.span
                    && matches!(&expr.kind, TypedExprKind::FunctionRef { mangled, .. }
                        if mangled.as_str() == "submilli:prelude#RegExpConstructor#escape")
            })
    });
    assert!(returned, "the getter reads the constructor's function");
    // No code before the field: its global alone.
    let late = of_escape(&format!("{field}\n  static {{ this.k(); }}"));
    assert_eq!(functions_named(&late, ".get escape"), 0);
    // (Of a generic static, whose value the getter would convert, I-426: the
    // field keeps its global, whose guard throws.)
    let generic = lowered(
        "class E extends Map<string, number> {\n  static q = (() => typeof E.groupBy)();\n  static override groupBy = Map.groupBy;\n}\nfunction main(): string { return E.q; }",
    );
    assert_eq!(functions_named(&generic, ".get groupBy"), 0);
}

#[test]
fn a_key_of_an_inherited_host_static_runs_after_its_class_is_used() {
    // `R[k()]`: a use of `R`, which may not be initialized yet, then the key.
    let source = |receiver: &str, key: &str| {
        format!(
            "function k(): \"escape\" {{ return \"escape\"; }}\nclass R extends RegExp {{\n  static m(): unknown {{ return {receiver}[{key}]; }}\n}}\nfunction main(): number {{ return R.m() === 1 ? 1 : 0; }}"
        )
    };
    let used_first = |source: &str| {
        let typed_ast = lowered(source);
        exprs(&typed_ast)
            .into_iter()
            .filter(|expr| {
                matches!(&expr.kind, TypedExprKind::EffectThen { effect, .. }
                    if typed_ast.inherited_static_receivers.contains_key(effect)
                        && matches!(&typed_ast.try_expr(*effect).unwrap().kind,
                            TypedExprKind::GlobalRef { mangled, .. } if mangled.as_str().ends_with("RegExp")))
            })
            .count()
    };
    assert_eq!(used_first(&source("R", "k()")), 1);
    assert_eq!(used_first(&source("(R)", "k()")), 1);
    // A literal key runs no code, and `this` is no name of the class.
    assert_eq!(used_first(&source("R", "\"escape\"")), 0);
    assert_eq!(used_first(&source("this", "k()")), 0);
}

/// The names of the closures the written arguments of the calls of
/// `typed_ast` call, one list for each call that keeps one: `None` for an
/// argument that is no such call.
fn closures_of_lists(typed_ast: &TypedAst) -> Vec<Vec<Option<String>>> {
    typed_ast
        .authored_arguments
        .values()
        .map(|list| {
            list.iter()
                .map(|element| {
                    let argument = &typed_ast.try_expr(element.expr_id()).unwrap().kind;
                    let TypedExprKind::CallClosure { callee, .. } = argument else {
                        return None;
                    };
                    match &typed_ast.try_expr(*callee).unwrap().kind {
                        TypedExprKind::LocalRef { ident, .. } => Some(ident.name.clone()),
                        _ => None,
                    }
                })
                .collect()
        })
        .collect()
}

/// How often `typed_ast` declares each closure an argument is bound to, by
/// its name.
fn argument_closures(typed_ast: &TypedAst) -> std::collections::BTreeMap<String, usize> {
    let mut found = std::collections::BTreeMap::new();
    for index in 0..typed_ast.stmts_len() {
        let id = StmtId(u32::try_from(index).unwrap());
        if let TypedStmtKind::Const { name, .. } = &typed_ast.try_stmt(id).unwrap().kind
            && name.name.starts_with("#argument_")
        {
            *found.entry(name.name.clone()).or_insert(0) += 1;
        }
    }
    found
}

/// A program of a static member `n` that reads `this`, of `body`, and its
/// copy in one subclass.
fn copied(extends: &str, body: &str) -> String {
    format!(
        "interface Join {{\n  join(a: string, b?: string, c?: string): string;\n}}\nconst o: Join = {{ join: (a: string, b?: string): string => a + String(b) }};\nfunction free(a: string, b?: string): string {{ return a + String(b); }}\nclass A{extends} {{\n  static k(s: string): string {{ return s; }}\n  static n(s: string): string {{\n    let count = 0;\n    {body}\n  }}\n}}\nclass B extends A {{\n  static override k(s: string): string {{ return s + s; }}\n}}\nfunction main(): string {{ return A.n(\"a\") + B.n(\"b\"); }}"
    )
}

#[test]
fn a_member_and_its_copies_bind_the_arguments_that_read_this() {
    // The list is one for the member's own body and its copies, by the
    // call's span: each body binds the argument to a closure of one name,
    // which the list calls (`shared_arguments`, D-1252).
    for (extends, body) in [
        ("", "return o.join(this.k(s), \"x\");"),
        ("", "return o.join(...[this.k(s)] as const, \"x\");"),
        // One that writes a local, and one beside a local that may hold a
        // missing value.
        ("", "return o.join((count++, this.k(s))) + String(count);"),
        (
            "",
            "const xs = [s];\n    const x = xs[1];\n    return o.join(this.k(s), x ?? \"x\");",
        ),
    ] {
        let typed_ast = lowered(&copied(extends, body));
        let closures = argument_closures(&typed_ast);
        let [(name, 2)] = closures
            .iter()
            .map(|(name, n)| (name, *n))
            .collect::<Vec<_>>()[..]
        else {
            panic!("{body}: {closures:?}");
        };
        let lists = closures_of_lists(&typed_ast);
        assert_eq!(lists.len(), 1, "{body}: {lists:?}");
        assert_eq!(lists[0][0].as_ref(), Some(name), "{body}: {lists:?}");
        assert!(
            lists[0].iter().skip(1).all(Option::is_none),
            "{body}: {lists:?}"
        );
    }
}

#[test]
fn an_argument_is_bound_only_where_the_list_is_evaluated_for_several_bodies() {
    for body in [
        // No parameter is left out: no list.
        "return o.join(this.k(s), \"x\", \"y\");",
        // The back end passes a function called by its name the arguments.
        "return free(this.k(s));",
        "return this.k(free(this.k(s)));",
        "return this.from(this.k(s)).toString();",
        "return Temporal.PlainDate.from(this.k(s)).toString();",
        "const [x = \"d\"] = [s];\n    return this.from(this.k(x)).toString();",
        // No argument reads `this`.
        "return this.k(o.join(s));",
    ] {
        let typed_ast = lowered(&copied(" extends Temporal.PlainDate", body));
        let closures = argument_closures(&typed_ast);
        assert!(closures.is_empty(), "{body}: {closures:?}");
    }
    // Nor in a member of no copy.
    let source = copied("", "return o.join(this.k(s));").replace("class B extends A", "class B");
    let source = source.replace(
        "static override k(s: string): string { return s + s; }",
        "static n(s: string): string { return s; }",
    );
    let typed_ast = lowered(&source);
    assert!(argument_closures(&typed_ast).is_empty());
}

#[test]
fn a_program_of_a_call_no_closure_holds_shares_no_arguments() {
    // A local that may hold a missing value holds none where a closure reads
    // it. One call of such arguments leaves every other as before: a list of
    // the last body's beside one that all share would mean that body's `this`
    // where another runs (D-1253, I-1585).
    let held = "o.join(this.k(s))";
    assert_eq!(
        argument_closures(&lowered(&copied("", &format!("return {held};")))).len(),
        1
    );
    for unheld in [
        "const xs = [s];\n    const x = xs[1];\n    return x === undefined ? s : o.join(x + this.k(s))",
        "const [x = \"d\"] = [s];\n    return o.join(this.k(x))",
    ] {
        for body in [
            format!("{unheld};"),
            format!("{unheld} + {held};"),
            format!("const first = {held};\n    {unheld} + first;"),
        ] {
            let typed_ast = lowered(&copied("", &body));
            let closures = argument_closures(&typed_ast);
            assert!(closures.is_empty(), "{body}: {closures:?}");
            assert!(!typed_ast.authored_arguments.is_empty(), "{body}");
        }
    }
}

#[test]
fn a_stored_read_among_the_arguments_of_a_copied_static_is_held_by_no_closure() {
    // Row `missing-read-storage` decides `this.F` by the parameter it goes to,
    // which a closure's result is not (D-1253).
    let source = |extends: &str, call: &str| {
        format!(
            "const xs: number[] = [10, 20];\nconst f: (a: number | undefined, b?: number) => string = (a, b) => \"\" + a + b;\nclass A{extends} {{\n  static k(): string {{ return \"a\"; }}\n  static F: number | undefined = 1;\n  static L: (number | undefined)[] = [1];\n  static m(i: number): string {{\n    this.F = xs[i];\n    this.L[0] = xs[i];\n    return {call};\n  }}\n}}\nclass B extends A {{\n  static override k(): string {{ return \"b\"; }}\n}}\nfunction main(): string {{ return A.m(0) + B.m(5); }}"
        )
    };
    for call in [
        "f(this.F) + this.k()",
        "f((this.F))",
        "f(this.F satisfies number | undefined)",
        "f(this.L[0])",
        "this.F === undefined ? \"g\" + f(this.F) : f(this.F)",
        "(() => f(this.F))()",
    ] {
        let typed_ast = lowered(&source("", call));
        assert!(argument_closures(&typed_ast).is_empty(), "{call}");
        assert!(!typed_ast.authored_arguments.is_empty(), "{call}");
    }
    // Nor beside a static of a built-in's constructor.
    let host = source(" extends RegExp", "f(this.F) + this.escape(\".\")");
    assert_eq!(
        messages(&host),
        [not_lowered(
            "a call, in a static method that subclasses inherit, whose arguments read `this` and a value that may be missing (bind the part that reads `this` to a `const` before it),",
        )]
    );
    lowered(&host.replace("return f(this.F)", "const v = this.F;\n    return f(v)"));
}

#[test]
fn a_host_static_beside_arguments_no_closure_holds_is_refused() {
    // The back end would evaluate the last body's arguments in each, in a
    // program that did not lower before (D-1253; I-1585, owner INT-250).
    let body = |statements: &str, argument: &str| {
        copied(
            " extends Temporal.PlainDate",
            &format!("const [x = \"d\"] = [s];\n    {statements}return o.join({argument});"),
        )
    };
    let refusal = not_lowered(
        "a call, in a static method that subclasses inherit, whose arguments read `this` and a value that may be missing (bind the part that reads `this` to a `const` before it),",
    );
    for (statements, argument) in [
        ("", "String(this.from(x))"),
        ("", "String(A.from(s)), this.k(x)"),
        ("const day = super.from(s);\n    ", "this.k(x), String(day)"),
    ] {
        assert_eq!(
            messages(&body(statements, argument)),
            std::slice::from_ref(&refusal),
            "{statements}{argument}"
        );
    }
    // Used anywhere in the program.
    let elsewhere = body("", "this.k(x)");
    lowered(&elsewhere);
    let elsewhere = elsewhere.replace(
        "return A.n(\"a\")",
        "return String(B.from(\"d\")) + A.n(\"a\")",
    );
    assert_eq!(messages(&elsewhere), std::slice::from_ref(&refusal));
    // Beside an error, it is refused too, and lowers where nothing is refused.
    let wrong = |source: String| source.replace("let count = 0;", "let count: string = 0;");
    let error = "Type 'number' is not assignable to type 'string'.".to_string();
    assert_eq!(
        messages(&wrong(elsewhere)),
        [error.clone(), refusal.clone()]
    );
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        &wrong(copied(
            "",
            "const [x = \"d\"] = [s];\n    return o.join(this.k(x));",
        )),
        FILE,
    );
    let found: Vec<_> = diagnostics.into_iter().map(|d| d.message).collect();
    assert_eq!(found, [error]);
    assert!(!typed_ast.authored_arguments.is_empty());
    // One a class below redeclares, in the copy that runs on it.
    let redeclared = body("", "String(this.from(x))").replace(
        "static override k",
        "static override from(s: unknown, o?: unknown): Temporal.PlainDate { return new Temporal.PlainDate(2020, 1, 1); }\n  static override k",
    );
    assert_eq!(messages(&redeclared), [refusal]);
    // Bound to a `const` before the call, they lower, and the others share.
    let before = body(
        "const day = this.from(x);\n    const key = this.k(x);\n    ",
        "String(day), key, this.k(s)",
    );
    assert!(argument_closures(&lowered(&before)).is_empty());
    let before = body(
        "const day = this.from(x);\n    const key = this.k(x);\n    ",
        "String(day) + key, this.k(s)",
    );
    assert_eq!(argument_closures(&lowered(&before)).len(), 1);
}

#[test]
fn deeply_nested_calls_of_a_copied_static_bind_no_argument() {
    // Each call's closures take levels of the tree's few: past the bound the
    // calls bind none, as before them (D-1252).
    let nested = |calls: usize| {
        let mut call = "this.k(s)".to_string();
        for _ in 0..calls {
            call = format!("o.join({call})");
        }
        argument_closures(&lowered(&copied("", &format!("return {call};")))).len()
    };
    assert_eq!(nested(1), 1);
    assert_eq!(nested(31), 31);
    assert_eq!(nested(40), 0);
    assert_eq!(nested(250), 0);
    // Nor of a call that nests near the tree's height, nor of a member of
    // more calls than a function should have closures.
    let deep = |levels: usize| {
        let argument = format!("{}s{}", "(s + ".repeat(levels), ")".repeat(levels));
        let body = format!("return o.join(this.k(s) + {argument});");
        argument_closures(&lowered(&copied("", &body))).len()
    };
    assert_eq!(deep(50), 1);
    assert_eq!(deep(400), 0);
    let many = |calls: usize| {
        let body = "o.join(this.k(s));\n    ".repeat(calls) + "return s;";
        argument_closures(&lowered(&copied("", &body))).len()
    };
    assert_eq!(many(1000), 1000);
    assert_eq!(many(1100), 0);
}

#[test]
fn a_new_of_a_refused_subclass_of_a_host_class_is_its_class_s_error() {
    // The class inherits the interface's construct signature, which the
    // `new` resolves to: the class's own errors stand alone.
    let found = messages(
        "class R extends RegExp {\n  other = this.other + \"!\";\n}\nfunction main(): string { return new R(\"a\").other; }",
    );
    assert!(!found.is_empty());
    assert!(
        found
            .iter()
            .all(|message| !message.contains("cannot lower")),
        "{found:?}"
    );
}

#[test]
fn a_class_s_value_beside_an_inherited_static_stays_refused_or_the_checker_s() {
    let day = "class Day extends Temporal.PlainDate {}\n";
    // Row `class-values` (EXT-001): the class as a value.
    for body in [
        "const { from } = Day;\n  return from(\"2020-01-02\").year;",
        "return \"from\" in Day ? 1 : 0;",
        "return (Day as typeof Day).from(\"2020-01-02\").year;",
    ] {
        let source = format!("{day}function main(): number {{\n  {body}\n}}");
        let found = messages(&source);
        assert_eq!(
            found,
            [not_lowered("the class `Day` read as a value")],
            "{source}"
        );
    }
    // A static of no such name is the checker's error alone; so is an
    // error in the arguments (INT-026).
    assert_eq!(
        messages(&format!(
            "{day}function main(): number {{ return Day.parse(\"2020-01-02\"); }}"
        )),
        ["Property 'parse' does not exist on type 'typeof Day'."]
    );
    assert_eq!(
        messages(&format!(
            "{day}const bad: number = \"x\";\nfunction main(): number {{ return Day.from(\"2020-01-02\").year; }}"
        )),
        ["Type 'string' is not assignable to type 'number'."]
    );
    // The names a key of several names may read, one of them redeclared by a
    // class the static runs on (I-1584).
    assert_eq!(
        messages(
            "class Day extends Temporal.PlainDate {\n  static f(k: \"from\" | \"fromJson\"): number {\n    return this[k](\"2020-01-02\").year;\n  }\n}\nclass Sub extends Day {\n  static override fromJson(v: unknown): Temporal.PlainDate {\n    return new Temporal.PlainDate(1999, 1, 1);\n  }\n}\nfunction main(): number { return Sub.f(\"from\"); }"
        ),
        [not_lowered("the element `this[k]` of a class")]
    );
}

// ---------------------------------------------------------------------
// A class of the global scope read as a value
// ---------------------------------------------------------------------

#[test]
fn a_class_of_the_global_scope_read_as_a_value_is_its_class_value() {
    // Where the place takes an `unknown` (or an `object`): an
    // initializer, an argument, a result, a default, a field's
    // initializer, an operand of `===`, of `typeof` and of a template, in
    // parentheses and as a statement.
    let source = "function id(x: unknown): unknown {\n  return x;\n}\nfunction take(c: unknown = Map): unknown {\n  return c;\n}\nfunction made(): unknown {\n  return Set;\n}\nfunction isFunction(c: object): boolean {\n  return typeof c === \"function\";\n}\nclass K {\n  static v: unknown = Set;\n  f: unknown = Error;\n}\nfunction main(): number {\n  const m: unknown = Map;\n  let u: unknown = 1;\n  u = Error;\n  Map;\n  const same = (Map) === m && id(Set) !== m && typeof Map === \"function\";\n  const text = `${Set}`;\n  return same && isFunction(TypeError) && text.length > 0 && u !== take() ? 1 : 0;\n}\n";
    let typed_ast = lowered(source);
    let mut read = class_values(&typed_ast);
    read.sort();
    read.dedup();
    assert_eq!(
        read,
        [
            mangle::prelude("Error"),
            mangle::prelude("Map"),
            mangle::prelude("Set"),
            mangle::prelude("TypeError"),
        ]
    );
    assert_eq!(class_values(&typed_ast).len(), 12);
    // A class the global scope declares with a value beside it is that
    // value's read, as before, no `ClassValue`.
    let typed_ast = lowered(
        "function main(): number {\n  const r: unknown = RegExp;\n  const e: unknown = TextEncoder;\n  return r === e ? 1 : 0;\n}\n",
    );
    assert!(class_values(&typed_ast).is_empty());
}

#[test]
fn a_class_value_is_read_where_its_place_holds_any_object() {
    // A place of a type that names no member holds the value as an
    // `unknown` does (the contract's `ClassValue` is typed `unknown`):
    // `object`, `{}`, an interface of no member, an intersection of such,
    // each beside primitive types too, and a type argument given as
    // `unknown`.
    let source = "interface Empty {}\ninterface Other {}\nfunction a(o: object): string {\n  return typeof o;\n}\nfunction b(o: {}): string {\n  return typeof o;\n}\nfunction c(o: Empty | null): string {\n  return typeof o;\n}\nfunction d(o: Empty & Other): string {\n  return typeof o;\n}\nfunction e(o: object | string | number | boolean | bigint | undefined): string {\n  return typeof o;\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  const u: unknown = id<unknown>(Set);\n  return (a(Map) + b(Set) + c(Map) + d(Set) + e(Map) + typeof u).length;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        class_values(&typed_ast),
        [
            mangle::prelude("Set"),
            mangle::prelude("Map"),
            mangle::prelude("Set"),
            mangle::prelude("Map"),
            mangle::prelude("Set"),
            mangle::prelude("Map"),
        ]
    );
}

#[test]
fn a_class_value_is_read_at_an_empty_type_through_its_bases_and_beside_void() {
    // The empty object type is read through an interface's bases and a
    // generic interface's instance, and the place may hold `undefined`
    // and `void` beside it (an optional parameter's too; `void` as a type
    // argument, TypeScript's, as a union written with it is STC0064's,
    // PRF-022). The non-primitive type in an intersection with one, too.
    let source = "interface E {}\ninterface F extends E {}\ninterface H<T> extends F {}\ntype Or<T> = object | undefined | T;\nfunction a(k: H<string> | number): string {\n  return typeof k;\n}\nfunction b(k: Or<void>): string {\n  return typeof k;\n}\nfunction c(k?: {}): string {\n  return typeof k;\n}\nfunction d(k: object & E): string {\n  return typeof k;\n}\nfunction main(): number {\n  return (a(Set) + b(Map) + c(Set) + c() + d(Map)).length;\n}\n";
    assert_eq!(
        class_values(&lowered(source)),
        [
            mangle::prelude("Set"),
            mangle::prelude("Map"),
            mangle::prelude("Set"),
            mangle::prelude("Map"),
        ]
    );
}

/// Asserts that the program of the declarations `declared` and a `main`
/// of the statement `body` is refused for `construct` alone.
fn assert_refused_in_main(declared: &str, body: &str, construct: &str) {
    let source = format!("{declared}function main(): number {{\n  {body}\n  return 0;\n}}\n");
    assert_eq!(messages(&source), [not_lowered(construct)], "{source}");
}

#[test]
fn a_class_value_is_refused_where_its_place_names_a_member() {
    // D-737: the contract's `ClassValue` is typed `unknown`, which has no
    // member a place's type names.
    for (declared, body, construct) in [
        // A place whose type names a member is one the value is read at
        // through the constructor's type (`o.prototype`), which the
        // contract has none of: an argument, an initializer, a union's
        // member, a parameter property, an optional member, a result, an
        // intersection, and `Object`, whose members every object has.
        // (`prototype` is read-only, as the constructor's is: a writable
        // one is row `readonly-member-view`'s error, O-22, PRF-020.)
        (
            "function f(o: { readonly prototype: unknown }): boolean {\n  return o.prototype !== undefined;\n}\n",
            "f(Map);",
            "the class `Map` read as a value at the type `{ readonly prototype: unknown; }`",
        ),
        (
            "interface HasProto {\n  readonly prototype: unknown;\n}\n",
            "const h: HasProto = Map;",
            "the class `Map` read as a value at the type `HasProto`",
        ),
        (
            "function f(o: string | { readonly prototype: unknown }): boolean {\n  return typeof o !== \"string\";\n}\n",
            "f(Map);",
            "the class `Map` read as a value at the type `string | { readonly prototype: unknown; }`",
        ),
        (
            "class K {\n  constructor(public v: { readonly prototype: unknown }) {}\n}\n",
            "new K(Map);",
            "the class `Map` read as a value at the type `{ readonly prototype: unknown; }`",
        ),
        (
            "function f(o: { readonly prototype?: unknown }): boolean {\n  return o.prototype !== undefined;\n}\n",
            "f(Set);",
            "the class `Set` read as a value at the type `{ readonly prototype?: unknown; }`",
        ),
        (
            "function r(): { readonly prototype: unknown } {\n  return Map;\n}\n",
            "r();",
            "the class `Map` read as a value at the type `{ readonly prototype: unknown; }`",
        ),
        (
            "interface Empty {}\nfunction f(o: Empty & { readonly prototype: unknown }): boolean {\n  return o.prototype !== undefined;\n}\n",
            "f(Map);",
            "the class `Map` read as a value at the type `Empty & { readonly prototype: unknown; }`",
        ),
        (
            "function f(o: Object): string {\n  return typeof o;\n}\n",
            "f(Map);",
            "the class `Map` read as a value at the type `Object`",
        ),
        // A place written at the constructor's type is refused for that
        // type, which the lowering does not write.
        ("", "const m: typeof Map = Map;", "the type `typeof Map`"),
        // (A `symbol` beside an empty type holds any object too, and is a
        // type the lowering does not write.)
        (
            "interface E {}\nfunction f(o: E | symbol): string {\n  return typeof o;\n}\n",
            "f(Map);",
            "the type `symbol | E`",
        ),
        (
            "function f(o: typeof Map): number {\n  return 1;\n}\n",
            "f(Map);",
            "the type `typeof Map`",
        ),
        (
            "function f<T extends object>(x: T): string {\n  return typeof x;\n}\n",
            "f(Map);",
            "the type `typeof Map`",
        ),
    ] {
        assert_refused_in_main(declared, body, construct);
    }
    // A place of a type parameter's own type is the pin's TS2322, which a
    // suppression directive does not hide (row `suppression-directives`):
    // it covers the value, with the directive's warning.
    let source = "function f<T>(d: T): number {\n  // @ts-ignore\n  const x: T = Map;\n  return x === d ? 1 : 0;\n}\nfunction main(): number {\n  f(1);\n  return 0;\n}\n";
    assert_eq!(
        messages(source),
        ["Type 'typeof Map' is not assignable to type 'T'.", WARNING]
    );
}

#[test]
fn a_class_value_is_refused_where_its_place_holds_the_constructor_s_type() {
    // The contract has no type of a class's constructor (`typeof Map`,
    // row `construct-signatures`, O-64): a place that holds the value at
    // it is refused for the type; a class of the
    // script read as a value is row `class-values`' alone.
    for (declared, body, construct) in [
        ("", "const m = Map;", "the type `typeof Map`"),
        ("", "const m = [Map];", "the type `(typeof Map)[]`"),
        ("", "const m = { Map };", "the type `{ Map: typeof Map; }`"),
        (
            "",
            "const m: unknown = 1 > 0 ? Map : Set;",
            "the type `typeof Map | typeof Set`",
        ),
        ("", "const m = Map!;", "the type `typeof Map`"),
        (
            "",
            "const m = Map satisfies unknown;",
            "the type `typeof Map`",
        ),
        (
            "class C {}\n",
            "const c: unknown = C;",
            "the class `C` read as a value",
        ),
        (
            "class E extends Error {}\n",
            "const c: unknown = E;",
            "the class `E` read as a value",
        ),
    ] {
        assert_refused_in_main(declared, body, construct);
    }
    // Its `prototype` is row `prototype-mutation`'s error (PRF-009), and the
    // class has no refusal beside it.
    for read in [
        "C.prototype",
        "(C)[\"prototype\"]",
        "C!.prototype",
        "(C!)[\"prototype\"]",
    ] {
        assert_eq!(
            messages(&format!(
                "class C {{}}\nfunction main(): number {{\n  const p: unknown = {read};\n  return 0;\n}}\n"
            )),
            ["the class `C` has no prototype object to read"],
            "{read}"
        );
    }
    // The `prototype` of a generic class is its instance at `any` for each
    // type parameter (`Map<any, any>`): the same one error at the access.
    for access in [
        "Map.prototype",
        "(Map)[\"prototype\"]",
        "Map!.prototype",
        "(Map!)[\"prototype\"]",
    ] {
        let source = format!(
            "function main(): number {{\n  const p: unknown = {access};\n  return 0;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let at = u32::try_from(source.find(access).unwrap()).unwrap();
        let end = at + u32::try_from(access.len()).unwrap();
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| (
                    diagnostic.span.start,
                    diagnostic.span.end,
                    diagnostic.message.as_str()
                ))
                .collect::<Vec<_>>(),
            [(at, end, "the class `Map` has no prototype object to read")],
            "{source}"
        );
    }
    // The class value as the key of an element's access (TS2538), and
    // `new` through the value of an `unknown` (TS18046): the pin's error,
    // which a suppression directive does not hide (row
    // `suppression-directives`) and which covers the access, with the
    // directive's warning.
    let source = "function main(): number {\n  const o: Record<string, number> = {};\n  // @ts-ignore\n  const v: unknown = o[Map];\n  return 0;\n}\n";
    assert_eq!(
        messages(source),
        [
            "Type 'typeof Map' cannot be used as an index type.",
            WARNING
        ]
    );
    let source = "function main(): number {\n  const M: unknown = Map;\n  // @ts-ignore\n  const m = new M();\n  return 0;\n}\n";
    assert_eq!(messages(source), ["'M' is of type 'unknown'.", WARNING]);
}

#[test]
fn a_class_value_is_rejected_where_its_place_names_a_class() {
    // A class's instance type holds its instances alone (row
    // `nominal-classes`, O-30), though it has no member: since PRF-019 the
    // pin's error naming the row (D-924), which D-737 refused until then:
    // the class's own type, a class of statics alone, an abstract class, an
    // instance of a generic class, an interface that extends a class and
    // adds nothing (the pin relates it as the class, `getNormalizedType`),
    // directly and through another, an intersection with one, an element
    // of an array of one and a field of one.
    for (declared, body, error) in [
        (
            "class K {}\nfunction f(k: K): boolean {\n  return k instanceof K;\n}\n",
            "f(Map);",
            "Argument of type 'typeof Map' is not assignable to parameter of type 'K'.",
        ),
        (
            "class K {\n  static s: number = 1;\n}\n",
            "const k: K = Map;",
            "Type 'typeof Map' is not assignable to type 'K'.",
        ),
        (
            "abstract class K {}\nfunction g(k: K): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "Argument of type 'typeof Set' is not assignable to parameter of type 'K'.",
        ),
        (
            "class G<T> {}\nfunction g(k: G<string>): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "Argument of type 'typeof Set' is not assignable to parameter of type 'G<string>'.",
        ),
        (
            "class K {}\ninterface I extends K {}\nfunction g(k: I): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "Argument of type 'typeof Set' is not assignable to parameter of type 'I'.",
        ),
        (
            "class K {}\ninterface I extends K {}\ninterface J extends I {}\nfunction g(k: J | null): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "Argument of type 'typeof Set' is not assignable to parameter of type 'K'.",
        ),
        (
            "class K {}\ninterface E {}\nfunction g(k: E & K): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "Argument of type 'typeof Set' is not assignable to parameter of type 'E & K'.",
        ),
        (
            "class K {}\n",
            "const ks: K[] = [];\n  ks.push(Map);",
            "Argument of type 'typeof Map' is not assignable to parameter of type 'K'.",
        ),
        (
            "class K {}\nclass H {\n  k: K = new K();\n}\n",
            "new H().k = Set;",
            "Type 'typeof Set' is not assignable to type 'K'.",
        ),
        (
            // (The subclass that adds no member is kept at a nullable
            // place too, D-924: the message names it.)
            "class K {}\nclass L extends K {}\nfunction g(k: L | undefined): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "Argument of type 'typeof Set' is not assignable to parameter of type 'L'.",
        ),
    ] {
        let source = format!("{declared}function main(): number {{\n  {body}\n  return 0;\n}}\n");
        assert_eq!(messages(&source), [error], "{source}");
    }
    // An interface that extends a class and is no class to the pin (a
    // generic one, one of two bases) holds what its members take; the class
    // read as a value at it stays refused (D-737), as its place's type
    // names a class.
    for (declared, body, construct) in [
        (
            "class K {}\ninterface I<T> extends K {}\nfunction g(k: I<string>): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "the class `Set` read as a value at the type `I<string>`",
        ),
        (
            "class K {}\ninterface E {}\ninterface I extends E, K {}\nfunction g(k: object & I): string {\n  return typeof k;\n}\n",
            "g(Set);",
            "the class `Set` read as a value at the type `object & I`",
        ),
    ] {
        assert_refused_in_main(declared, body, construct);
    }
}

#[test]
fn a_class_value_where_its_place_holds_primitives_alone_is_the_pins_error() {
    // A place of primitive types alone holds no object: the pin's TS2322,
    // which a suppression directive does not hide (row
    // `suppression-directives`) and which covers the value, with the
    // directive's warning.
    for (declared, body, error) in [
        (
            "",
            "// @ts-ignore\n  const n: number = Map;",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "",
            "// @ts-ignore\n  const n: string | undefined = Map;",
            "Type 'typeof Map' is not assignable to type 'string'.",
        ),
        (
            "enum E {\n  A,\n  B,\n}\n",
            "// @ts-ignore\n  const e: E = Map;",
            "Type 'typeof Map' is not assignable to type 'E'.",
        ),
        (
            "",
            "// @ts-ignore\n  const e: undefined = Set;",
            "Type 'typeof Set' is not assignable to type 'undefined'.",
        ),
    ] {
        let source = format!("{declared}function main(): number {{\n  {body}\n  return 0;\n}}\n");
        assert_eq!(messages(&source), [error, WARNING], "{source}");
    }
}

#[test]
fn a_field_named_size_in_a_subclass_of_map_is_the_checkers_error_alone() {
    // The prelude declares `size` as an accessor of a class, where
    // TypeScript's library declares a property of an interface (I-638,
    // SUB-2658): the field is the checker's TS2610, none of the
    // lowering's own.
    let source = "class M extends Map<string, number> {\n  size = 5;\n}\nclass S extends Set<string> {\n  size = 5;\n}\nclass P extends Map<string, number> {\n  constructor(public size: number) {\n    super();\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        messages(source),
        [
            "'size' is defined as an accessor in class 'Map<string, number>', but is overridden here in 'M' as an instance property.",
            "'size' is defined as an accessor in class 'Set<string>', but is overridden here in 'S' as an instance property.",
            "'size' is defined as an accessor in class 'Map<string, number>', but is overridden here in 'P' as an instance property.",
        ]
    );
}

#[test]
fn a_member_named_as_an_internal_slot_of_its_host_made_base_is_the_subclass_s_own() {
    // The contract's entry of `Map` holds its internal slot as a field
    // (`[[MapData]]`), which is no member of the class (TypeScript sees
    // none): a subclass's member of the name redeclares nothing, whatever
    // its kind (the back end's rejection of the field and the method is
    // I-636, SUB-2657).
    let source = "class F extends Map<string, number> {\n  \"[[MapData]]\" = 5;\n}\nclass M extends Map<string, number> {\n  \"[[MapData]]\"(): number {\n    return 3;\n  }\n}\nclass G extends Set<string> {\n  get \"[[SetData]]\"(): number {\n    return 3;\n  }\n  set \"[[SetData]]\"(v: number) {}\n}\nclass R extends RegExp {\n  private \"[[RegExpMatcher]]\" = 5;\n  n(): number {\n    return this[\"[[RegExpMatcher]]\"];\n  }\n}\nfunction main(): number {\n  const f = new F();\n  const g = new G();\n  g[\"[[SetData]]\"] = 1;\n  return f[\"[[MapData]]\"] + new M()[\"[[MapData]]\"]() + g[\"[[SetData]]\"] + new R(\"a\").n();\n}\n";
    let typed_ast = lowered(source);
    let field = |name: &str, field: &str| {
        class(&typed_ast, name)
            .fields
            .iter()
            .find(|candidate| candidate.name.name == field)
            .map(|field| field.over_prototype)
    };
    // No member of the base's prototype is under the field.
    assert_eq!(field("F", "[[MapData]]"), Some(false));
    assert_eq!(field("R", "[[RegExpMatcher]]"), Some(false));
    assert!(
        class(&typed_ast, "M")
            .methods
            .iter()
            .any(|method| method.name.name == "[[MapData]]")
    );
    assert_eq!(class(&typed_ast, "G").accessors.len(), 2);
    // A member over a field the base does declare is still a
    // redeclaration of another kind: the pin's TS2416 and TS2424, which a
    // suppression directive does not hide (row `suppression-directives`)
    // and which cover the method, with the directive's warning.
    let source = "class E extends Error {\n  // @ts-ignore\n  message(): string {\n    return \"m\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        messages(source),
        [
            "Property 'message' in type 'E' is not assignable to the same property in base type 'Error'.",
            "Class 'Error' defines instance member property 'message', but extended class 'E' defines it as instance member function.",
            WARNING,
        ]
    );
    // The name alone makes no slot: a script's class's private field of
    // the form is a field TypeScript sees (the pin's TS2416, with each
    // directive's warning).
    let source = "class A {\n  private \"[[x]]\" = 1;\n}\n// @ts-ignore\nclass B extends A {\n  // @ts-ignore\n  \"[[x]]\"(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        messages(source),
        [
            "Property '\"[[x]]\"' in type 'B' is not assignable to the same property in base type 'A'.",
            WARNING,
            WARNING,
        ]
    );
}

#[test]
fn a_class_value_s_place_the_checker_rejects_is_its_error_alone() {
    // INT-026: where the checker rejected the value at its place (the
    // pin's TS2322 at the declaration's name, the property's, the
    // parameter, the `return` or the assignment's target), the place's
    // refusal is no error of its own: an initializer, in parentheses, an
    // operand of `||` and `??`, an assignment and the logical ones, a
    // property of a literal, a field's initializer, a parameter's and a
    // parameter property's default, and a place that names a member.
    for (source, error) in [
        (
            "function main(): number {\n  const n: number = Map;\n  return n;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const n: number = (Map);\n  return n;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const n: number = Map || 1;\n  return n;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const n: number = Set ?? 1;\n  return n;\n}\n",
            "Type 'typeof Set' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  let n: number = 1;\n  n = Map;\n  return n;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  let n: number = 1;\n  n ||= Map;\n  return n;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  let n: number = 1;\n  n &&= Set;\n  return n;\n}\n",
            "Type 'typeof Set' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  let n: number | undefined;\n  n ??= Map;\n  return n ?? 0;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const o: { a: number } = { a: 1 };\n  o.a = Map;\n  return o.a;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const o: { a: number } = { a: Map };\n  return o.a;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "class K {\n  f: number = Map;\n}\nfunction main(): number {\n  return new K().f;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function f(n: number = Map): number {\n  return n;\n}\nfunction main(): number {\n  return f();\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "class K {\n  constructor(public n: number = Map) {}\n}\nfunction main(): number {\n  return new K().n;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "interface I {\n  name: string;\n}\nfunction main(): string {\n  const x: I = Map;\n  return x.name;\n}\n",
            "Property 'name' is missing in type 'typeof Map' but required in type 'I'.",
        ),
        (
            "function f(x: string): string {\n  return x;\n}\nfunction main(): string {\n  return f(Map);\n}\n",
            "Argument of type 'typeof Map' is not assignable to parameter of type 'string'.",
        ),
    ] {
        assert_eq!(messages(source), [error], "{source}");
    }
    // An error elsewhere is no error of the place, and an error at another
    // declaration's name covers nothing: under a suppression directive,
    // which hides nothing (row `suppression-directives`), the place's own
    // error stands beside it, with the directive's warning.
    let source = "function main(): number {\n  const s: string = 1;\n  // @ts-ignore\n  const n: number = Map;\n  return n;\n}\n";
    assert_eq!(
        messages(source),
        [
            "Type 'number' is not assignable to type 'string'.",
            "Type 'typeof Map' is not assignable to type 'number'.",
            WARNING,
        ]
    );
    let source = "function main(): number {\n  let n: number = 1;\n  // @ts-ignore\n  n ||= Map;\n  const o: { a: number } = { a: \"s\" };\n  return n + o.a;\n}\n";
    assert_eq!(
        messages(source),
        [
            "Type 'typeof Map' is not assignable to type 'number'.",
            "Type 'string' is not assignable to type 'number'.",
            WARNING,
        ]
    );
}

#[test]
fn a_class_value_s_result_or_default_the_checker_rejects_is_its_error_alone() {
    // As `a_class_value_s_place_the_checker_rejects_is_its_error_alone`,
    // where the error is at a `return` statement or a pattern's element.
    for (source, error) in [
        // A `return`'s value (the error at the statement's first token),
        // whole, in parentheses, an operand of `||`, and in an arrow's
        // block.
        (
            "function main(): number {\n  return Map;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  return (Map);\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  return Map || 1;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const f = (): number => {\n    return Set;\n  };\n  return f();\n}\n",
            "Type 'typeof Set' is not assignable to type 'number'.",
        ),
        (
            "interface I {\n  name: string;\n}\nfunction g(): I {\n  return Map;\n}\nfunction main(): string {\n  return g().name;\n}\n",
            "Property 'name' is missing in type 'typeof Map' but required in type 'I'.",
        ),
        // The default of a pattern's element: a declaration's, an
        // array's, a nested one's and a parameter's.
        (
            "function main(): number {\n  const { a = Map }: { a?: number } = {};\n  return a;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const [a = Map]: [number?] = [];\n  return a;\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
        (
            "function main(): number {\n  const { b: { a = Set } = {} }: { b?: { a?: number } } = {};\n  return a;\n}\n",
            "Type 'typeof Set' is not assignable to type 'number'.",
        ),
        (
            "function g({ a = Map }: { a?: number }): number {\n  return a;\n}\nfunction main(): number {\n  return g({});\n}\n",
            "Type 'typeof Map' is not assignable to type 'number'.",
        ),
    ] {
        assert_eq!(messages(source), [error], "{source}");
    }
    // Under a suppression directive, which hides nothing (row
    // `suppression-directives`), the error of a result and of a pattern's
    // default stands, alone and beside an error elsewhere, with the
    // directive's warning.
    let error = "Type 'typeof Map' is not assignable to type 'number'.";
    let elsewhere = "Type 'number' is not assignable to type 'string'.";
    for (source, expected) in [
        (
            "function main(): number {\n  // @ts-ignore\n  return Map;\n}\n",
            vec![error, WARNING],
        ),
        (
            "function main(): number {\n  const s: string = 1;\n  // @ts-ignore\n  return Map;\n}\n",
            vec![elsewhere, error, WARNING],
        ),
        (
            "function main(): number {\n  const s: string = 1;\n  // @ts-ignore\n  const { a = Map }: { a?: number } = {};\n  return a;\n}\n",
            vec![elsewhere, error, WARNING],
        ),
    ] {
        assert_eq!(messages(source), expected, "{source}");
    }
}

#[test]
fn a_class_value_left_of_and_flows_nowhere() {
    // A class is truthy: the left operand of `&&` is tested and never
    // the whole's value, whatever the place the whole flows to; the
    // right operand, and an operand of `||`, flow there.
    let source = "function main(): string {\n  const x: unknown = Map && 1;\n  const y: number = (Set) && 2;\n  if (Map && x === 1) {\n    return typeof x + typeof y;\n  }\n  return \"n\";\n}\n";
    assert_eq!(
        class_values(&lowered(source)),
        [
            mangle::prelude("Map"),
            mangle::prelude("Set"),
            mangle::prelude("Map"),
        ]
    );
    for (declared, body, construct) in [
        (
            "interface HasProto {\n  readonly prototype: unknown;\n}\n",
            "const x: HasProto | number = 1 && Map;",
            "the class `Map` read as a value at the type `number | HasProto`",
        ),
        (
            "interface HasProto {\n  readonly prototype: unknown;\n}\n",
            "const x: HasProto | number = Map || 1;",
            "the class `Map` read as a value at the type `number | HasProto`",
        ),
    ] {
        assert_refused_in_main(declared, body, construct);
    }
}

#[test]
fn a_class_value_lowers_in_a_program_with_errors() {
    // INT-026: the checker's error alone.
    let source = "function main(): number {\n  const s: string = 1;\n  const m: unknown = Map;\n  return m === Set ? 1 : 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, ["Type 'number' is not assignable to type 'string'."]);
    assert_eq!(class_values(&typed_ast).len(), 2);
}

#[test]
fn many_tests_and_class_values_lower_in_time_linear_in_their_count() {
    // Each `instanceof` and each class value is one node and one note of
    // the externals: 4,000 of each lower well inside the bound a
    // quadratic walk would pass.
    // (A function each: one body of them all passes TypeScript's own
    // limit of a control flow graph, TS2563.)
    let mut source = String::new();
    for index in 0..4000 {
        writeln!(
            source,
            "function f{index}(x: unknown): boolean {{\n  return x instanceof Map || x instanceof RegExp || x === Set;\n}}"
        )
        .unwrap();
    }
    source.push_str("function main(): number {\n  return f0(1) ? 1 : 0;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(tested_classes(&typed_ast).len(), 8000);
    assert_eq!(class_values(&typed_ast).len(), 4000);
    assert!(!stmts(&typed_ast).is_empty());
}
