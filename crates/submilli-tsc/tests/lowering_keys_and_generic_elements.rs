//! Keys and generic elements left of the full lowering, through the API
//! (INT-080, D-470): an element by a key of a type parameter called, in
//! arithmetic and read through its base constraint (I-363, I-364, I-370,
//! D-471), a spread of a generic value bounded by a class (D-472), a member
//! named by a key of a literal type or of several names (I-270, D-473),
//! `delete` by such a key (I-365, D-474) and a computed generic member
//! (I-263, D-475). The parity crate runs such programs through upstream's
//! back end (`submilli-tsc-contract-parity/tests/lowering/688_*.ts` to
//! `701_*.ts`); these tests hold the tree's form, each guard and refusal,
//! the programs with errors and the bounds.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    Intrinsic, TypedExpr, TypedExprKind, TypedStmtKind, TypedTypeDecl,
};
use submilli_front_end::{Diagnostic, ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The message's end of row `generic-limits`' error at a tuple's key that
/// is no numeric literal (STC0077, PRF-021, D-935).
const TUPLE_KEY: &str = "this language profile reads a tuple's element only by a numeric literal.";

/// The typed AST of `source`, which indexes a tuple by a key that is no
/// numeric literal at each of `keys` (row `generic-limits`' error,
/// STC0077, PRF-021, D-935) and must lower with no other diagnostic
/// (D-235).
fn lowered_indexing_tuples(source: &str, keys: &[&str]) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let (tuple_keys, others): (Vec<_>, Vec<_>) = diagnostics
        .into_iter()
        .partition(|diagnostic| diagnostic.message.ends_with(TUPLE_KEY));
    let at: Vec<&str> = tuple_keys
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            &source[start..end]
        })
        .collect();
    assert_eq!(at, keys, "{source}");
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The diagnostics of `source`.
fn diagnostics(source: &str) -> Vec<Diagnostic> {
    typecheck_to_typed_ast(source, FILE).1
}

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    diagnostics(source)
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

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

/// The name a temporary's role gives it, without its number (`#member`).
fn role(name: &str) -> String {
    name.rsplit_once('_')
        .map_or_else(|| name.to_string(), |(role, _)| role.to_string())
}

/// The expression `id` as a text of its form, temporaries by their role.
fn render(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = expr(typed_ast, id);
    let child = |id: ExprId| render(typed_ast, id);
    let list = |ids: &[ExprId]| {
        ids.iter()
            .map(|id| child(*id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match &typed.kind {
        TypedExprKind::LocalRef { ident, .. } => role(&ident.name),
        TypedExprKind::This => "this".to_string(),
        TypedExprKind::Number(value) => value.to_string(),
        TypedExprKind::String(value) => format!("{value:?}"),
        TypedExprKind::Unary { operand, .. } => format!("-{}", child(*operand)),
        TypedExprKind::FieldAccess { receiver, name, .. }
        | TypedExprKind::InterfacePropertyAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::IndexAccess { receiver, index } => {
            format!("{}[{}]", child(*receiver), child(*index))
        }
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::ToString,
            args,
        } => format!("str({})", list(args)),
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Cast { value, .. } => format!("view {}", child(*value)),
        TypedExprKind::Ternary { cond, then_, else_ } => {
            format!("({} ? {} : {})", child(*cond), child(*then_), child(*else_))
        }
        TypedExprKind::Sequence { stmts, result } => {
            let stmts = stmts
                .iter()
                .map(|stmt| statement(typed_ast, *stmt))
                .collect::<Vec<_>>()
                .join("; ");
            format!("{{ {stmts}; {} }}", child(*result))
        }
        TypedExprKind::EffectThen { effect, result } => {
            format!("({}, {})", child(*effect), child(*result))
        }
        TypedExprKind::DeleteField { receiver, name } => {
            format!("delete {}.{}", child(*receiver), name.name)
        }
        TypedExprKind::FunctionRef { name, .. } => format!("fn {}", name.name),
        TypedExprKind::Call { mangled, args, .. } => format!(
            "{}({})",
            mangled.as_str().rsplit('#').next().unwrap_or_default(),
            list(args)
        ),
        TypedExprKind::CallClosure { callee, args, .. } => {
            format!("{}({})", child(*callee), list(args))
        }
        TypedExprKind::MethodCall {
            receiver,
            member,
            args,
            ..
        } => format!(
            "{}.{}({})",
            child(*receiver),
            match member {
                submilli_front_end::typed_ast::Member::Named(name) => name.name.clone(),
                other => format!("{other:?}"),
            },
            list(args)
        ),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Const { name, value, .. } => {
            format!("const {} = {}", role(&name.name), render(typed_ast, *value))
        }
        TypedStmtKind::Expr(value) => render(typed_ast, *value),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

/// The value the function or the class's method `name` returns, rendered.
fn returned(typed_ast: &TypedAst, name: &str) -> String {
    let body = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .map(|function| function.body)
        .or_else(|| {
            typed_ast
                .types
                .iter()
                .filter_map(|declaration| match declaration {
                    TypedTypeDecl::Class(class) => Some(class),
                    _ => None,
                })
                .flat_map(|class| class.methods.iter())
                .find(|method| method.name.name == name)
                .map(|method| method.body)
        })
        .expect("the function");
    let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(body).unwrap().kind else {
        panic!("a body");
    };
    statements
        .iter()
        .find_map(|id| match &typed_ast.try_stmt(*id).unwrap().kind {
            TypedStmtKind::Return(Some(value)) => Some(render(typed_ast, *value)),
            _ => None,
        })
        .expect("a return")
}

/// The elapsed time of `run`, which must stay within 20 seconds.
fn within_bound(run: impl FnOnce()) {
    let started = std::time::Instant::now();
    run();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

// ---------------------------------------------------------------------
// An element by a key of a type parameter, read through its constraint
// (I-363, I-364, I-370, D-471)
// ---------------------------------------------------------------------

#[test]
fn a_call_of_an_element_by_a_key_of_one_names_bound_is_viewed_through_the_bound() {
    // `c[k]()` of an `I[K]`, `K extends "m"`: the element read by the key's
    // name (upstream's form, which binds its receiver), viewed as the
    // constraint's function type, and called; under `!` and in
    // parentheses alike.
    let source = "interface I { x: number; m(): number; f(a: number): string }\nfunction call<K extends \"m\">(c: I, k: K): number {\n  return c[k]();\n}\nfunction paren<K extends \"m\">(c: I, k: K): number {\n  return (c[k])();\n}\nfunction args<K extends \"f\">(c: I, k: K): string {\n  return c[k](1);\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(returned(&typed_ast, "call"), "view c[str(k)]()");
    assert_eq!(returned(&typed_ast, "paren"), "view c[str(k)]()");
    assert_eq!(returned(&typed_ast, "args"), "view c[str(k)](1)");
    let view = exprs(&typed_ast)
        .into_iter()
        .find(|e| matches!(e.kind, TypedExprKind::Cast { .. }))
        .unwrap();
    let Type::Refined { original, ty } = &view.ty else {
        panic!("{:?}", view.ty);
    };
    assert!(matches!(**original, Type::IndexedAccess { .. }));
    assert!(matches!(**ty, Type::Function { .. }));
    // A class's instance's method, and under `!` (the generic
    // intersection's view, its constraint the method).
    let source = "class C {\n  y = 4;\n  m(): number {\n    return this.y;\n  }\n}\nfunction call<K extends \"m\">(c: C, k: K): number {\n  return c[k]();\n}\ninterface I { m(): number }\nfunction asserted<K extends \"m\">(c: I, k: K): number {\n  return c[k]!();\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(returned(&typed_ast, "call"), "view c[str(k)]()");
    assert!(
        returned(&typed_ast, "asserted").ends_with("()"),
        "{}",
        returned(&typed_ast, "asserted")
    );
}

#[test]
fn a_union_bound_the_checker_substituted_keeps_its_narrowed_read() {
    // `K extends "m" | "n"`: the checker reads `c[k]` at the union of the
    // constraint's members (`getNarrowableTypeForReference`), narrowed:
    // no view of its own.
    let source = "interface I { m(): number; n(): number }\nfunction call<K extends \"m\" | \"n\">(c: I, k: K): number {\n  return c[k]();\n}\n";
    let typed_ast = lowered(source);
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .all(|e| !matches!(e.kind, TypedExprKind::Cast { .. }))
    );
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::Narrowed { .. }))
    );
}

#[test]
fn an_operand_of_an_element_by_a_key_of_a_type_parameter_is_read_as_its_constraint() {
    // Arithmetic, a comparison, a negation and a compound assignment of a
    // `this[K]` and an `I[K]`: each operand viewed as the constraint.
    let source = "class S {\n  x = 1;\n  n = 2n;\n  add<K extends \"x\">(k: K): number {\n    return this[k] + 10;\n  }\n  big<K extends \"n\">(k: K): bigint {\n    return this[k] * 3n;\n  }\n  cmp<K extends \"x\">(k: K): boolean {\n    return this[k] < 100;\n  }\n  inc<K extends \"x\">(k: K): number {\n    this[k] += 5;\n    return this.x;\n  }\n  pre<K extends \"x\">(k: K): number {\n    return ++this[k];\n  }\n}\ninterface I { x: number }\nfunction f<K extends \"x\">(i: I, k: K): number {\n  return i[k] * 2;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(returned(&typed_ast, "add"), "(view this[str(k)] Add 10)");
    assert_eq!(
        returned(&typed_ast, "big"),
        "(view this[str(k)] Mul <BigInt>)"
    );
    assert_eq!(returned(&typed_ast, "cmp"), "(view this[str(k)] Lt 100)");
    assert_eq!(returned(&typed_ast, "f"), "(view i[str(k)] Mul 2)");
    let views: Vec<&TypedExpr> = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::Cast { .. }))
        .collect();
    // `add`, `big`, `cmp`, `inc`'s read, `pre`'s read, `f`.
    assert!(views.len() >= 6, "{}", views.len());
    for view in views {
        let Type::Refined { original, ty } = &view.ty else {
            panic!("{:?}", view.ty);
        };
        assert!(matches!(**original, Type::IndexedAccess { .. }));
        assert!(matches!(**ty, Type::Number | Type::BigInt), "{ty:?}");
    }
}

#[test]
fn a_narrowed_generic_element_is_read_as_its_constraint() {
    // `v` of an `I[K]` narrowed past `undefined` is `I[K] & {}`: viewed
    // through its constraint, `number`, as an operand.
    let source = "interface I { x?: number }\nfunction f<K extends \"x\">(i: I, k: K): number {\n  const v = i[k];\n  if (v !== undefined) {\n    return v + 1;\n  }\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        exprs(&typed_ast).into_iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Binary { lhs, .. }
                if matches!(&expr(&typed_ast, *lhs).ty, Type::Refined { ty, .. } if **ty == Type::Number)
        )),
        "{source}"
    );
}

#[test]
fn an_operand_of_a_generic_element_of_a_union_constraint_is_the_checkers_error() {
    // `this[k] + 1` of a `K extends "x" | "s"` (a number or a string): the
    // pin's TS2365 alone, none of the lowering's.
    let source = "class S {\n  x = 1;\n  s = \"a\";\n  sum<K extends \"x\" | \"s\">(k: K): string | number {\n    return this[k] + 1;\n  }\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.starts_with("Operator '+' cannot be applied"),
        "{found:#?}"
    );
}

#[test]
fn a_member_of_an_element_by_a_key_of_a_type_parameter_is_read_through_its_constraint() {
    // `p[k].x` of a `P[K]`, `K extends "a" | "b"` (each a `Q`), a method
    // and a string's member: the receiver viewed as the constraint.
    let source = "class Q {\n  x = 1;\n  m(): number {\n    return this.x;\n  }\n}\nclass P {\n  a = new Q();\n  b = new Q();\n  s = \"str\";\n}\nfunction t<K extends \"a\" | \"b\">(p: P, k: K): number {\n  return p[k].x;\n}\nfunction u<K extends \"a\" | \"b\">(p: P, k: K): number {\n  return p[k].m();\n}\nfunction w<K extends \"s\">(p: P, k: K): number {\n  return p[k].length;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(returned(&typed_ast, "t"), "view p[str(k)].x");
    assert_eq!(returned(&typed_ast, "u"), "view p[str(k)].m()");
    assert_eq!(returned(&typed_ast, "w"), "view p[str(k)].length");
    // A copy of an element whose bound is an object type (`{ ...p[k] }`),
    // of the element's type, read through its constraint.
    let source = "interface J { a: { x: number }; b: { x: number } }\nfunction c<K extends \"a\" | \"b\">(p: J, k: K): number {\n  const o = { ...p[k] };\n  return o.x;\n}\n";
    let typed_ast = lowered(source);
    // (The checker reads `o` at the union bound's substitution, narrowed.)
    assert!(
        returned(&typed_ast, "c").ends_with("].x") || returned(&typed_ast, "c").ends_with(">.x"),
        "{}",
        returned(&typed_ast, "c")
    );
}

#[test]
fn a_spread_of_a_generic_value_bounded_by_a_class_is_refused() {
    // The copy is a plain object, no instance of the class TypeScript types
    // it as (row `generic-instance-spread`, `Proposed`, D-472): refused at
    // the spread, with a note naming the row.
    for (parameters, spread, text) in [
        ("<T extends Q>(v: T)", "{ ...v }", "T"),
        ("<T extends Q>(v: T)", "{ z: 1, ...v }", "T"),
        (
            "<K extends \"a\" | \"b\">(p: P, k: K)",
            "{ ...p[k] }",
            "P[K]",
        ),
        ("<T extends Q | { y: number }>(v: T)", "{ ...v }", "T"),
        // Asserted or narrowed present (`T & {}`, review round 1).
        (
            "<T extends Q | undefined>(v: T)",
            "{ ...v! }",
            "NonNullable<T>",
        ),
        (
            "<K extends \"a\" | \"b\">(p: P, k: K)",
            "{ ...p[k]! }",
            "P[K]",
        ),
    ] {
        let source = format!(
            "class Q {{\n  x = 1;\n}}\nclass P {{\n  a = new Q();\n  b = new Q();\n}}\nfunction s{parameters}: unknown {{\n  const o = {spread};\n  return o;\n}}\n"
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(
            found[0].message,
            not_lowered(&format!("the spread of a value of type `{text}`")),
            "{source}"
        );
        assert!(
            found[0].notes[0]
                .1
                .contains("row `generic-instance-spread`, `Proposed`, owner PRF-009"),
            "{found:#?}"
        );
    }
    // Narrowed past `undefined` by a test.
    let source = "class Q {\n  x = 1;\n}\nfunction s<T extends Q | undefined>(v: T): number {\n  if (v) {\n    const o = { ...v };\n    return o.x;\n  }\n  return 0;\n}\n";
    let found = diagnostics(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].message,
        not_lowered("the spread of a value of type `NonNullable<T>`")
    );
    // A bound of an object type or an interface lowers.
    for bound in ["{ x: number }", "I"] {
        let source = format!(
            "interface I {{ x: number }}\nfunction s<T extends {bound}>(v: T): number {{\n  const o = {{ ...v }};\n  return o.x;\n}}\n"
        );
        lowered(&source);
    }
}

#[test]
fn a_spread_of_an_interfaces_value_copies_the_fields_its_type_names() {
    // Row `interface-instance-spread` (`Proposed`, I-399): TypeScript keeps
    // the interface's method in the spread's type, and the tree copies the
    // field it names (TypeScript's behavior, the base's), where JavaScript
    // copies an instance's own fields only.
    let source = "interface I {\n  x: number;\n  m(): number;\n}\nfunction s(v: I): number {\n  const o = { ...v };\n  return o.x;\n}\n";
    let typed_ast = lowered(source);
    let literal = exprs(&typed_ast)
        .into_iter()
        .find(|e| matches!(e.kind, TypedExprKind::ObjectLiteral { .. }))
        .unwrap();
    let TypedExprKind::ObjectLiteral { fields, .. } = &literal.kind else {
        panic!("a literal");
    };
    let names: Vec<&str> = fields
        .iter()
        .map(|field| field.name.name.as_str())
        .collect();
    assert_eq!(names, ["m", "x"], "{source}");
}

#[test]
fn a_classs_optional_method_by_a_generic_key_under_a_non_null_assertion_is_called() {
    // `p[k]!()`: the assertion keeps the call's receiver, so the method is
    // called, not read as a value (review round 2).
    let source = "class P {\n  v = 5;\n  m?(): number;\n}\nfunction b<K extends \"m\">(p: P, k: K): number {\n  return p[k]!();\n}\n";
    let typed_ast = lowered(source);
    assert!(
        returned(&typed_ast, "b").ends_with("()"),
        "{}",
        returned(&typed_ast, "b")
    );
}

// ---------------------------------------------------------------------
// `delete` by a key of a type parameter or of several names (I-365,
// D-474)
// ---------------------------------------------------------------------

#[test]
fn a_delete_by_a_key_of_one_names_bound_removes_that_field_after_the_key() {
    let source = "class P {\n  a?: number = 1;\n}\nfunction d<K extends \"a\">(p: P, k: K): boolean {\n  return delete p[k];\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        returned(&typed_ast, "d"),
        "delete { const #member = p; k; #member }.a"
    );
}

#[test]
fn a_delete_by_a_key_of_several_names_tests_the_keys_name() {
    // Of a type parameter's bound, and of a union of names: the receiver
    // and the key held, each name's field removed in its branch.
    for (parameters, key) in [
        ("<K extends \"a\" | \"b\">(p: P, k: K)", "k"),
        ("(p: P, k: \"a\" | \"b\")", "k"),
    ] {
        let source = format!(
            "class P {{\n  a?: number = 1;\n  b?: string = \"s\";\n}}\nfunction d{parameters}: boolean {{\n  return delete p[{key}];\n}}\n"
        );
        let typed_ast = lowered(&source);
        let rendered = returned(&typed_ast, "d");
        assert!(
            rendered.starts_with("{ const #member = p; const #key = ")
                && rendered.ends_with("((#key Eq \"a\") ? delete #member.a : delete #member.b) }"),
            "{rendered}"
        );
    }
}

#[test]
fn a_delete_by_a_key_that_may_name_a_required_property_is_refused() {
    // O-77: a name of a required property among the bound's, or the
    // bound's one name a required property's: row `delete`'s error
    // (PRF-013), which covers the lowering's refusal.
    for (declarations, parameters) in [
        (
            "class P {\n  a?: number = 1;\n  c = 3;\n}\n",
            "<K extends \"a\" | \"c\">(p: P, k: K)",
        ),
        ("class P {\n  c = 3;\n}\n", "<K extends \"c\">(p: P, k: K)"),
    ] {
        let source = format!(
            "{declarations}function d{parameters}: boolean {{\n  return delete p[k];\n}}\n"
        );
        assert_eq!(
            located(&source),
            [(
                "delete p[k]".to_string(),
                "'delete' of anything but an optional property is excluded from this language profile.".to_string()
            )],
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// A member named by a key of a literal type or of several names (I-270,
// D-473)
// ---------------------------------------------------------------------

#[test]
fn a_member_named_by_a_key_of_one_literal_type_runs_the_key_after_the_receiver() {
    let source = "function h(): number {\n  const k = \"abs\";\n  return Math[k](-2);\n}\nfunction n(): boolean {\n  const k = \"isInteger\";\n  const f = Number[k];\n  return f(2);\n}\nfunction x(xs: number[], p: \"push\"): number {\n  return xs[p](4);\n}\nfunction u(s: string, k: \"toUpperCase\"): string {\n  return s[k]();\n}\n";
    let typed_ast = lowered(source);
    // A name's member: the key for its effect, then the member's call.
    assert_eq!(returned(&typed_ast, "h"), "(k, abs(-2))");
    // A value's method: the receiver held while the key runs.
    assert!(
        returned(&typed_ast, "x").starts_with("{ const #member = xs; p; #member }.push("),
        "{}",
        returned(&typed_ast, "x")
    );
    assert!(
        returned(&typed_ast, "u").contains("{ const #member = s; k; #member }"),
        "{}",
        returned(&typed_ast, "u")
    );
    // A static method read as a value: its function after the key.
    assert!(
        exprs(&typed_ast).into_iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::EffectThen { result, .. }
                if matches!(expr(&typed_ast, *result).kind, TypedExprKind::FunctionRef { .. })
        )),
        "{source}"
    );
}

#[test]
fn a_member_of_a_name_by_a_key_of_several_names_tests_the_keys_name() {
    // `Number[k]` of a `k: "isInteger" | "isFinite"`: the key held, each
    // branch the static method's function, the last untested; called as
    // the value it reads.
    let source = "function g(k: \"isInteger\" | \"isFinite\"): boolean {\n  return Number[k](2.5);\n}\nfunction h<K extends \"abs\" | \"max\">(k: K): unknown {\n  return Math[k];\n}\n";
    let typed_ast = lowered(source);
    let rendered = returned(&typed_ast, "g");
    assert!(
        rendered.starts_with("{ const #key = k; ((#key Eq \"")
            && rendered.ends_with("(2.5)")
            && rendered.contains("fn isInteger")
            && rendered.contains("fn isFinite"),
        "{rendered}"
    );
    // Each branch of its own type (`Math.abs`'s and `Math.max`'s differ).
    let functions: Vec<&TypedExpr> = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::FunctionRef { name, .. } if name.name == "abs" || name.name == "max"))
        .collect();
    assert_eq!(functions.len(), 2);
    assert_ne!(functions[0].ty, functions[1].ty);
}

#[test]
fn a_member_of_a_builtins_value_by_a_key_of_several_names_is_tested_only() {
    // `typeof m[k]` of a `Map`'s `"get" | "has"` and a `Set`'s `"size" |
    // "has"`: the receiver and the key held, each name read as its
    // property access is (a method only tested).
    for (ty, names) in [
        ("Map<string, number>", "\"get\" | \"has\""),
        ("Set<number>", "\"size\" | \"has\""),
        ("RegExp", "\"test\" | \"source\""),
    ] {
        let source =
            format!("function t(m: {ty}, k: {names}): string {{\n  return typeof m[k];\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast)
                .into_iter()
                .any(|e| matches!(e.kind, TypedExprKind::Ternary { .. })),
            "{source}"
        );
    }
    // Kept, a method is read as a value (CD-020, owner EXT-001): a class's
    // since SUB-489 (INT-123).
    let source = "function v(m: Map<string, number>, k: \"get\" | \"has\"): unknown {\n  const x = m[k];\n  return x;\n}\n";
    let found = diagnostics(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].message,
        not_lowered("the method `get` of the class `Map` read as a value")
    );
    assert!(found[0].notes[0].1.contains("owner EXT-001"), "{found:#?}");
}

#[test]
fn the_other_members_by_a_key_of_a_literal_type_keep_their_routes() {
    // A static method that is a global function (`Number.parseFloat`) by a
    // key of several names: the global's function in its branch.
    let source =
        "function n(k: \"parseFloat\" | \"isNaN\"): unknown {\n  return Number[k](\"1.5\");\n}\n";
    let typed_ast = lowered(source);
    assert!(
        returned(&typed_ast, "n").contains("fn parseFloat"),
        "{}",
        returned(&typed_ast, "n")
    );
    // A method of a value only tested: the receiver and the key read for
    // their effects, then the function that throws if called.
    let source = "function t(xs: number[], p: \"push\"): string {\n  return typeof xs[p];\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<String> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::LocalRef { ident, .. } if !ident.name.starts_with('#') => {
                Some(ident.name.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(reads, ["xs", "p"], "{source}");
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::Closure { .. })),
        "{source}"
    );
    // Kept, refused (CD-020, EXT-001).
    let source =
        "function k(xs: number[], p: \"push\"): unknown {\n  const f = xs[p];\n  return f;\n}\n";
    let found = diagnostics(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].message,
        not_lowered("the method `xs[p]` read as a value")
    );
    // A tuple's element by a key of a literal type: an element, called as
    // its value is read; an object type's member by a union of names: by
    // its name. (PRF-021, D-935: the key `i` is no numeric literal, row
    // `generic-limits`' error; the tree is the same.)
    let source = "function c(fs: [() => number]): number {\n  const i = 0;\n  return fs[i]();\n}\nfunction o(r: { a: number; b: number }, k: \"a\" | \"b\"): number {\n  return r[k];\n}\n";
    let typed_ast = lowered_indexing_tuples(source, &["i"]);
    assert_eq!(returned(&typed_ast, "c"), "fs[i]()");
    assert_eq!(returned(&typed_ast, "o"), "r[k]");
}

#[test]
fn a_call_by_a_key_that_runs_an_effect_runs_it_once() {
    // An object type's method (written in a type literal, or held from an
    // object literal) by a key of one literal type is called as the value
    // its element read reads, which runs the key once (review round 2: the
    // held key ran a second time); an interface's is the member's call,
    // the key held.
    for parameter in [
        "o: { m(x: number): number }",
        "o: { m: (x: number) => number }",
        "o: { m(x: number): number } & { z?: 1 }",
        "o: I",
    ] {
        let source = format!(
            "interface I {{\n  m(x: number): number;\n}}\nfunction key(): \"m\" {{\n  return \"m\";\n}}\nfunction f({parameter}): number {{\n  return o[key()](1);\n}}\n"
        );
        let typed_ast = lowered(&source);
        let calls = exprs(&typed_ast)
            .into_iter()
            .filter(|e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if mangled.as_str().ends_with("#key")))
            .count();
        assert_eq!(calls, 1, "{source}");
    }
}

#[test]
fn a_key_of_several_names_of_a_name_reads_its_values_and_constants() {
    // A value of the global scope (`Math.PI`) is its global, a constant of
    // the built-in's interface (`Number.MAX_SAFE_INTEGER`) read by the
    // interface, each in its branch (review round 1).
    let source = "function h(k: \"PI\" | \"E\"): number {\n  return Math[k];\n}\nfunction c(k: \"MAX_SAFE_INTEGER\" | \"isInteger\"): string {\n  return typeof Number[k];\n}\n";
    let typed_ast = lowered(source);
    // (A name in parentheses too.)
    lowered(
        "function p(k: \"MAX_SAFE_INTEGER\" | \"EPSILON\"): number {\n  return (Number)[k];\n}\n",
    );
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .filter(|e| matches!(e.kind, TypedExprKind::GlobalRef { .. }))
            .count()
            >= 2,
        "{source}"
    );
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::InterfacePropertyAccess { .. })),
        "{source}"
    );
    // A name the key names that is no member of it is the pin's error
    // alone (TS2551), whether by a key of several names or a literal
    // (the placeholder's search names no namespace's object).
    for call in ["Math[k](-1)", "Math[\"abss\"](-1)"] {
        let source =
            format!("function g(k: \"abs\" | \"abss\"): number {{\n  return {call};\n}}\n");
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].message.starts_with("Property 'abss'"),
            "{found:#?}"
        );
    }
}

#[test]
fn a_method_by_a_key_of_a_literal_type_of_a_unions_values_is_decided_by_the_value() {
    // A union's property is the checker's synthetic one: `c[k]()` of an `A
    // | B` and `s[k](1)` of a `string | number[]` are the member's call,
    // decided by the value; a string held at an interface tests its value
    // (D-234) as `h.slice(1)` does (review round 1).
    let source = "class A {\n  v = 1;\n  m(): number {\n    return this.v;\n  }\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n}\nconst k = \"m\";\nfunction f(c: A | B): number {\n  return c[k]();\n}\nconst ks = \"slice\";\nfunction g(s: string | number[]): number {\n  return s[ks](1).length;\n}\ninterface H {\n  slice(a: number): { length: number };\n}\nfunction h(x: H): number {\n  return x[ks](1).length;\n}\n";
    let typed_ast = lowered(source);
    for name in ["f", "g", "h"] {
        let rendered = returned(&typed_ast, name);
        assert!(rendered.contains("const #member = "), "{name}: {rendered}");
    }
    assert!(
        returned(&typed_ast, "h").contains("<TypeofTag>"),
        "{}",
        returned(&typed_ast, "h")
    );
}

#[test]
fn a_narrowed_read_by_a_key_of_names_is_held_and_narrowed() {
    // `typeof xs[k]` after `xs[k] = 1` of a `k: "length" | 0`: the flow walk
    // narrowed the access, whose chain is held and narrowed (review round
    // 1: a `Narrowed` of the chain was an internal failure).
    let source = "function z(xs: (number | undefined)[], k: \"length\" | 0): string {\n  xs[k] = 1;\n  return typeof xs[k];\n}\n";
    lowered(source);
}

// ---------------------------------------------------------------------
// A computed generic member (I-263, D-475)
// ---------------------------------------------------------------------

#[test]
fn a_computed_generic_member_is_converted_at_the_member_its_key_names() {
    let source = "const k = \"z\";\nfunction main(): number {\n  const o: { z(x: number): number } = { [k]<T>(x: T): T {\n    return x;\n  } };\n  return o.z(3);\n}\n";
    let typed_ast = lowered(source);
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::InstantiateFunction { .. })),
        "{source}"
    );
    // The literal is of the converted member's type: no generic function
    // type in its field.
    let literal = exprs(&typed_ast)
        .into_iter()
        .find(|e| matches!(e.kind, TypedExprKind::ObjectLiteral { .. }))
        .unwrap();
    let Type::Object { fields, .. } = &literal.ty else {
        panic!("{:?}", literal.ty);
    };
    assert!(
        matches!(&fields["z"].ty, Type::Function { generics, .. } if generics.names.is_empty()),
        "{:?}",
        fields["z"].ty
    );
    // A computed key of no literal type (`string`) names no member: the
    // literal keeps its index signature's type and the value is converted
    // where the checker relates it, or refused by the rule.
    let source = "function f(s: string): unknown {\n  return { [s]: 1 };\n}\n";
    lowered(source);
}

// ---------------------------------------------------------------------
// Programs with errors (INT-026)
// ---------------------------------------------------------------------

#[test]
fn the_rows_constructs_in_programs_with_errors_have_the_checkers_diagnostics_alone() {
    // Each construct beside an error the checker reports elsewhere in it:
    // the checker's error alone.
    for construct in [
        "interface I { m(a: number): number }\nfunction f<K extends \"m\">(c: I, k: K): number {\n  return c[k](missing);\n}\n",
        "class S {\n  x = 1;\n  f<K extends \"x\">(k: K): number {\n    return this[k] + missing;\n  }\n}\n",
        "class P {\n  a?: number = 1;\n  b?: number = 2;\n}\nfunction f<K extends \"a\" | \"b\">(p: P, k: K): boolean {\n  return delete p[k] && missing;\n}\n",
        "function f(k: \"isInteger\" | \"isFinite\"): boolean {\n  return Number[k](missing);\n}\n",
        "function f(): number {\n  const k = \"abs\";\n  return Math[k](missing);\n}\n",
        "const k = \"z\";\nconst o: { z(x: number): number } = { [k]<T>(x: T): T {\n  return missing;\n} };\n",
    ] {
        let found = located(construct);
        assert_eq!(found.len(), 1, "{construct}\n{found:#?}");
        assert_eq!(
            found[0],
            (
                "missing".to_string(),
                "Cannot find name 'missing'.".to_string()
            ),
            "{construct}"
        );
    }
}

#[test]
fn a_refused_spread_beside_an_error_elsewhere_is_reported_beside_it() {
    // The spread of a generic value bounded by a class is refused whatever
    // else the program has (row `generic-instance-spread`): beside an error
    // the checker reports in another member, the refusal stays, as it would
    // once that error is fixed (INT-026).
    let source = "class Q {\n  x = 1;\n}\nfunction f<T extends Q>(v: T): unknown {\n  return { ...v, y: missing };\n}\n";
    let found = located(source);
    assert_eq!(
        found,
        [
            (
                "missing".to_string(),
                "Cannot find name 'missing'.".to_string()
            ),
            (
                "v".to_string(),
                not_lowered("the spread of a value of type `T`")
            ),
        ],
        "{found:#?}"
    );
    // An error inside the spread covers it: the checker's errors alone.
    let source = "class Q {\n  x = 1;\n}\nfunction f<T extends Q>(v: T): unknown {\n  return { ...(missing, v) };\n}\n";
    let found = located(source);
    assert!(
        !found.is_empty()
            && found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn keys_of_many_names_lower_in_linear_time() {
    // A `delete` and a static read by a key of many names: each name looked
    // up once, one test a name.
    let names: Vec<String> = (0..300).map(|index| format!("p{index}")).collect();
    let mut source = String::from("interface O {\n");
    for name in &names {
        let _ = writeln!(source, "  {name}?: number;");
    }
    source.push_str("}\n");
    let key = names
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    let _ = writeln!(
        source,
        "function d<K extends {key}>(o: O, k: K): boolean {{\n  return delete o[k];\n}}"
    );
    within_bound(|| {
        lowered(&source);
    });
    // A key of every function of `Math`: each name looked up once.
    let functions = [
        "abs", "acos", "asin", "atan", "atan2", "ceil", "cos", "exp", "floor", "log", "max", "min",
        "pow", "random", "round", "sin", "sqrt", "tan", "sign", "trunc",
    ];
    let key = functions
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    let mut source = String::new();
    for index in 0..500 {
        let _ = writeln!(
            source,
            "function f{index}(k: {key}): unknown {{\n  return typeof Math[k];\n}}"
        );
    }
    within_bound(|| {
        let found = diagnostics(&source);
        assert!(
            found
                .iter()
                .all(|d| !d.message.contains("internal compiler failure")),
            "{found:#?}"
        );
    });
    // A literal of many computed generic members: each field's type taken
    // once.
    let mut source = String::from("function id<T>(x: T): T {\n  return x;\n}\n");
    let mut members = Vec::new();
    let mut fields = Vec::new();
    for index in 0..1_000 {
        let _ = writeln!(source, "const k{index} = \"z{index}\";");
        members.push(format!("[k{index}]: id"));
        fields.push(format!("z{index}: (x: number) => number"));
    }
    let _ = writeln!(
        source,
        "const o: {{ {} }} = {{ {} }};",
        fields.join("; "),
        members.join(", ")
    );
    within_bound(|| {
        lowered(&source);
    });
    // Many reads of generic elements, each one view.
    let mut source = String::from("class S {\n  x = 1;\n");
    for index in 0..2_000 {
        let _ = writeln!(
            source,
            "  f{index}<K extends \"x\">(k: K): number {{\n    return this[k] + {index};\n  }}"
        );
    }
    source.push_str("}\n");
    within_bound(|| {
        lowered(&source);
    });
}
