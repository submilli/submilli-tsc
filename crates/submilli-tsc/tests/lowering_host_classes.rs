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
//! value's `typeof` test. The parity crate runs such programs through
//! upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/883_*.ts` to `893`).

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
        // A field or a parameter property over an accessor of a base the
        // global scope renders as an interface beside a value, which
        // TypeScript accepts (I-637; owner INT-132, form (d)).
        (
            "class R extends RegExp {\n  source = \"x\";\n}\nfunction main(): number { return 0; }",
            "the field `source` of the class `R` over the accessor `source` of `RegExp`",
        ),
        (
            "class D extends Temporal.PlainDate {\n  year = 5;\n}\nfunction main(): number { return 0; }",
            "the field `year` of the class `D` over the accessor `year` of `Temporal.PlainDate`",
        ),
        (
            "class G extends RegExp {\n  constructor(public global: boolean) {\n    super(\"a\");\n  }\n}\nfunction main(): number { return 0; }",
            "the field `global` of the class `G` over the accessor `global` of `RegExp`",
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
    // it is refused for the type; the receiver of a member's access for
    // what the access does, as a script's class's is; a class of the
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
        // The receiver of a member's access is refused for what the access
        // does (a script's class here: every `prototype` of a host class
        // is of a generic one's, `Map<any, any>`, row `any-ban`'s, below).
        (
            "class C {}\n",
            "const p: unknown = C.prototype;",
            "the class `C` read as a value",
        ),
        (
            "class C {}\n",
            "const p: unknown = (C)[\"prototype\"];",
            "the class `C` read as a value",
        ),
        (
            "class C {}\n",
            "const p: unknown = C!.prototype;",
            "the class `C` read as a value",
        ),
        (
            "class C {}\n",
            "const p: unknown = (C!)[\"prototype\"];",
            "the class `C` read as a value",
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
    // The `prototype` of a generic class is its instance at `any` for each
    // type parameter (`Map<any, any>`): row `any-ban`'s error at the
    // access (PRF-015), which covers the receiver's refusal.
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
            [(
                at,
                end,
                "TypeScript types this expression 'Map<any, any>', whose 'any' is excluded from this language profile."
            )],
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
