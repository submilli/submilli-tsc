//! The writes of properties and elements in an expression, through the API
//! (INT-034, D-277): a compound or logical assignment, a prefix or postfix
//! update and an assignment used as a value whose target is a property or
//! an element (a `Sequence` that holds the receiver and a key that is no
//! literal first, `#object_n` and `#property_n`, then reads and writes the
//! target by the routes a read and an `=` take), an update of a value that
//! may be a number or a bigint (I-189) and a write by a key whose values
//! may name a member (I-181). The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/
//! 323_*.ts` and on); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind, TypeofTagKind};
use submilli_front_end::{BinOp, ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn stmt(typed_ast: &TypedAst, id: StmtId) -> &TypedStmtKind {
    &typed_ast.try_stmt(id).unwrap().kind
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

fn statements(typed_ast: &TypedAst) -> Vec<&TypedStmtKind> {
    (0..typed_ast.stmts_len())
        .map(|index| stmt(typed_ast, StmtId(u32::try_from(index).unwrap())))
        .collect()
}

/// The name a `LocalRef` reads, or `None`.
fn local(typed_ast: &TypedAst, id: ExprId) -> Option<&str> {
    match &expr(typed_ast, id).kind {
        TypedExprKind::LocalRef { ident, .. } => Some(ident.name.as_str()),
        _ => None,
    }
}

/// Whether `name` is a temporary of the role `role` (`#<role>_<n>`).
fn is_role(name: &str, role: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|rest| rest.strip_prefix(role))
        .is_some_and(|rest| rest.starts_with('_'))
}

/// The roles of the temporaries the statements `stmts` declare, in order,
/// and their other statements' kinds by name.
fn shape(typed_ast: &TypedAst, stmts: &[StmtId]) -> Vec<String> {
    stmts
        .iter()
        .map(|id| match stmt(typed_ast, *id) {
            TypedStmtKind::Const { name, .. } => name
                .name
                .trim_start_matches('#')
                .rsplit_once('_')
                .map_or(name.name.clone(), |(role, _)| role.to_string()),
            TypedStmtKind::AssignField { .. } => "AssignField".to_string(),
            TypedStmtKind::AssignIndex { .. } => "AssignIndex".to_string(),
            TypedStmtKind::AssignLocal { .. } => "AssignLocal".to_string(),
            TypedStmtKind::If { .. } => "If".to_string(),
            other => format!("{other:?}"),
        })
        .collect()
}

/// The outermost sequences of the tree whose first statement holds a
/// write's receiver (`#object_n`), each its statements and its result.
fn member_writes(typed_ast: &TypedAst) -> Vec<(&Vec<StmtId>, ExprId, &Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Sequence { stmts, result } => {
                let first = stmts.first()?;
                match stmt(typed_ast, *first) {
                    TypedStmtKind::Const { name, .. } if is_role(&name.name, "object") => {
                        Some((stmts, *result, &e.ty))
                    }
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

/// The value the `Const` `id` declares.
fn declared_value(typed_ast: &TypedAst, id: StmtId) -> ExprId {
    match stmt(typed_ast, id) {
        TypedStmtKind::Const { value, .. } => *value,
        other => panic!("no declaration: {other:?}"),
    }
}

#[test]
fn a_compound_assignment_of_a_field_holds_its_receiver_then_reads_and_writes_it() {
    let typed_ast = lowered("type O = { p: number }; function f(o: O): void { o.p += 2; }");
    let [(stmts, result, ty)] = member_writes(&typed_ast)[..] else {
        panic!("one write");
    };
    assert_eq!(
        shape(&typed_ast, stmts),
        ["object", "assigned", "AssignField"]
    );
    assert_eq!(*ty, Type::Number);
    assert!(is_role(local(&typed_ast, result).unwrap(), "assigned"));
    // The receiver held is the parameter; the read and the write are of the
    // held receiver.
    assert_eq!(
        local(&typed_ast, declared_value(&typed_ast, stmts[0])),
        Some("o")
    );
    let TypedExprKind::Binary {
        op: BinOp::Add,
        lhs,
        ..
    } = &expr(&typed_ast, declared_value(&typed_ast, stmts[1])).kind
    else {
        panic!("the addition");
    };
    let TypedExprKind::FieldAccess { receiver, name, .. } = &expr(&typed_ast, *lhs).kind else {
        panic!("the field's read");
    };
    assert_eq!(name.name, "p");
    assert!(is_role(local(&typed_ast, *receiver).unwrap(), "object"));
    let TypedStmtKind::AssignField {
        receiver,
        name,
        value,
        ..
    } = stmt(&typed_ast, stmts[2])
    else {
        panic!("the field's write");
    };
    assert_eq!(name.name, "p");
    assert!(is_role(local(&typed_ast, *receiver).unwrap(), "object"));
    assert!(is_role(local(&typed_ast, *value).unwrap(), "assigned"));
    // As a statement, the sequence is the statement's expression.
    assert!(
        statements(&typed_ast)
            .iter()
            .any(|s| matches!(s, TypedStmtKind::Expr(value) if matches!(expr(&typed_ast, *value).kind, TypedExprKind::Sequence { .. })))
    );
}

#[test]
fn an_elements_write_holds_its_receiver_then_its_key_and_a_literal_key_is_not_held() {
    let typed_ast = lowered(
        "function f(xs: number[], i: number): number { xs[i] *= 2; xs[0] -= 1; return xs[i]; }",
    );
    let writes = member_writes(&typed_ast);
    assert_eq!(writes.len(), 2);
    assert_eq!(
        shape(&typed_ast, writes[0].0),
        ["object", "property", "assigned", "AssignIndex"]
    );
    assert_eq!(
        local(&typed_ast, declared_value(&typed_ast, writes[0].0[1])),
        Some("i")
    );
    let TypedStmtKind::AssignIndex { index, .. } = stmt(&typed_ast, writes[0].0[3]) else {
        panic!("the element's write");
    };
    assert!(is_role(local(&typed_ast, *index).unwrap(), "property"));
    // A literal key has no effect and is not held.
    assert_eq!(
        shape(&typed_ast, writes[1].0),
        ["object", "assigned", "AssignIndex"]
    );
}

#[test]
fn an_assignment_used_as_a_value_holds_the_target_then_the_value() {
    let typed_ast = lowered(
        "type O = { p: number }; function f(o: O, xs: number[], i: number): number { const v = (o.p = 5); return v + (xs[i] = 1); }",
    );
    let writes = member_writes(&typed_ast);
    assert_eq!(writes.len(), 2);
    assert_eq!(
        shape(&typed_ast, writes[0].0),
        ["object", "assigned", "AssignField"]
    );
    assert_eq!(
        shape(&typed_ast, writes[1].0),
        ["object", "property", "assigned", "AssignIndex"]
    );
    for (_, result, ty) in writes {
        assert!(is_role(local(&typed_ast, result).unwrap(), "assigned"));
        // TypeScript's type of `x = v` is `v`'s.
        assert!(matches!(ty, Type::NumberLiteral(_)), "{ty:?}");
    }
}

#[test]
fn a_postfix_update_is_the_held_read_and_a_prefix_one_the_new_value() {
    let typed_ast = lowered(
        "type O = { p: number }; function f(o: O): number { const a = o.p++; const b = --o.p; o.p++; return a + b; }",
    );
    let writes = member_writes(&typed_ast);
    assert_eq!(writes.len(), 3);
    assert_eq!(
        shape(&typed_ast, writes[0].0),
        ["object", "updated", "assigned", "AssignField"]
    );
    assert!(is_role(local(&typed_ast, writes[0].1).unwrap(), "updated"));
    let TypedExprKind::Binary { op, lhs, rhs } =
        &expr(&typed_ast, declared_value(&typed_ast, writes[0].0[2])).kind
    else {
        panic!("the step");
    };
    assert_eq!(*op, BinOp::Add);
    assert!(is_role(local(&typed_ast, *lhs).unwrap(), "updated"));
    assert_eq!(expr(&typed_ast, *rhs).kind, TypedExprKind::Number(1.0));
    assert_eq!(
        shape(&typed_ast, writes[1].0),
        ["object", "assigned", "AssignField"]
    );
    assert!(is_role(local(&typed_ast, writes[1].1).unwrap(), "assigned"));
    // No `PostfixUnary`: its targets are a binding's here.
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::PostfixUnary { .. }))
    );
}

#[test]
fn a_logical_assignment_writes_only_where_its_operator_takes_its_right_operand() {
    let typed_ast = lowered(
        "type O = { q?: number; f: boolean }; function f(o: O): number { o.q ??= 4; o.f ||= true; const v = (o.f &&= false); return v ? 1 : 0; }",
    );
    let writes = member_writes(&typed_ast);
    assert_eq!(writes.len(), 3);
    let operators: Vec<String> = writes
        .iter()
        .map(|(stmts, result, _)| {
            assert_eq!(shape(&typed_ast, stmts), ["object"]);
            let (operator, rhs) = match &expr(&typed_ast, *result).kind {
                TypedExprKind::NullishCoalesce { rhs, .. } => ("??".to_string(), *rhs),
                TypedExprKind::Binary { op, rhs, .. } => (format!("{op:?}"), *rhs),
                other => panic!("no operator: {other:?}"),
            };
            let TypedExprKind::Sequence { stmts, result } = &expr(&typed_ast, rhs).kind else {
                panic!("the conditional write");
            };
            assert_eq!(shape(&typed_ast, stmts), ["assigned", "AssignField"]);
            assert!(is_role(local(&typed_ast, *result).unwrap(), "assigned"));
            operator
        })
        .collect();
    assert_eq!(operators, ["??", "Or", "And"]);
}

#[test]
fn a_compound_targets_narrowed_read_is_narrowed_and_its_element_written_at_its_own_type() {
    // The record of a compound assignment's target keeps the type the walk
    // was asked with (D-277): the read is the `Narrowed` around the plain
    // read, and an element's write is of the element's type (the element's
    // read as narrowed is row `stable-predicate-reference`'s error,
    // PRF-028; lowered all the same).
    let typed_ast = common::lowered_reading_unnarrowed(
        "type O = { p?: number }; function f(o: O, xs: (number | string)[]): void { if (o.p !== undefined) { o.p += 1; } if (typeof xs[0] === \"number\") { xs[0] += 1; xs[0]++; } }",
        FILE,
        &["xs[0]", "xs[0]"],
    );
    let narrowed: Vec<(Type, Type)> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { source, .. } => {
                Some((expr(&typed_ast, *source).ty.clone(), e.ty.clone()))
            }
            _ => None,
        })
        .collect();
    let number_or_undefined = Type::union(vec![Type::Number, Type::Undefined]);
    let number_or_string = Type::union(vec![Type::Number, Type::String]);
    assert!(
        narrowed.contains(&(number_or_undefined, Type::Number)),
        "{narrowed:?}"
    );
    assert!(
        narrowed.contains(&(number_or_string.clone(), Type::Number)),
        "{narrowed:?}"
    );
    let element_types: Vec<&Type> = statements(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::AssignIndex { elem_ty, .. } => Some(elem_ty),
            _ => None,
        })
        .collect();
    assert_eq!(element_types, [&number_or_string, &number_or_string]);
}

#[test]
fn an_update_of_a_number_or_a_bigint_adds_the_one_of_the_values_kind() {
    // I-189: `typeof #updated_n === "bigint"`, each branch's operand the
    // held read viewed as its kind's values.
    let typed_ast = lowered(
        "type O = { v: number | bigint }; function f(x: number | bigint, o: O): number | bigint { x++; const a = ++x; o.v--; return a; }",
    );
    let tests: Vec<&TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Ternary { cond, .. } => Some(&expr(&typed_ast, *cond).kind),
            _ => None,
        })
        .collect();
    assert_eq!(tests.len(), 3);
    for test in tests {
        let TypedExprKind::TypeofTag { value, tag } = test else {
            panic!("the test of the kind");
        };
        assert_eq!(*tag, TypeofTagKind::BigInt);
        assert!(is_role(local(&typed_ast, *value).unwrap(), "updated"));
    }
    let views: Vec<Type> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check: None,
            } if is_role(local(&typed_ast, *value).unwrap_or(""), "updated") => {
                Some(target_ty.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        views,
        [
            Type::BigInt,
            Type::Number,
            Type::BigInt,
            Type::Number,
            Type::BigInt,
            Type::Number
        ]
    );
    // The name's postfix update holds its read and writes the step.
    assert!(
        statements(&typed_ast)
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignLocal { .. }))
    );
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::PostfixUnary { .. }))
    );
}

#[test]
fn a_write_by_a_key_that_may_name_a_member_chooses_the_write_by_the_keys_name() {
    // I-181: `x[k] = v`, `k: "length" | 0`: the member `length` by name, the
    // element at the number the key's name is.
    let typed_ast = lowered(
        "function w(x: number[], k: \"length\" | 0, v: number): number { x[k] = v; x[k] += 1; return x.length; }",
    );
    let writes = member_writes(&typed_ast);
    assert_eq!(writes.len(), 2);
    for (stmts, _, _) in &writes {
        let shape = shape(&typed_ast, stmts);
        assert_eq!(&shape[shape.len() - 2..], ["key", "If"]);
        let Some(TypedStmtKind::If {
            condition,
            then_block,
            else_block: Some(else_block),
        }) = stmts.last().map(|last| stmt(&typed_ast, *last))
        else {
            panic!("the test of the key's name");
        };
        let TypedExprKind::Binary {
            op: BinOp::Eq,
            lhs,
            rhs,
        } = &expr(&typed_ast, *condition).kind
        else {
            panic!("the key's test");
        };
        assert!(is_role(local(&typed_ast, *lhs).unwrap(), "key"));
        assert_eq!(
            expr(&typed_ast, *rhs).kind,
            TypedExprKind::String("length".to_string())
        );
        let one = |block: StmtId| match stmt(&typed_ast, block) {
            TypedStmtKind::Block(stmts) => stmt(&typed_ast, stmts[0]),
            other => panic!("no block: {other:?}"),
        };
        assert!(
            matches!(one(*then_block), TypedStmtKind::AssignField { name, .. } if name.name == "length")
        );
        assert!(matches!(
            one(*else_block),
            TypedStmtKind::AssignIndex {
                elem_ty: Type::Number,
                ..
            }
        ));
    }
}

#[test]
fn a_write_by_a_key_that_names_a_method_is_written_by_its_name() {
    // A method of the script's interface is written by name since INT-039
    // (D-246 refused it until then), as `=` of it is; one of the global
    // scope's too, as `=` writes it. (Row `method-slot-write`'s error since
    // PRF-024, O-192: the key's `"m"` names the method, its `0` the
    // array's index signature; beside it the program lowers as without it.)
    assert_eq!(
        messages(
            "interface I { m(): unknown }\nfunction w(x: unknown[] & I, k: \"m\" | 0, f: () => unknown): void { x[k] = f; }"
        ),
        [format!(
            "'x[k]' writes the method 'm'; {}",
            common::METHOD_WRITE
        )]
    );
    // A key's name the receiver has no property of: the checker's error
    // (TS7015), which a suppression directive does not hide (row
    // `suppression-directives`) and which covers the write's refusal.
    assert_eq!(
        messages(
            "function main(): number {\n  const xs = [1, 2];\n  const k: \"length\" | \"foo\" = Math.random() > 2 ? \"foo\" : \"length\";\n  // @ts-ignore\n  xs[k] = 1;\n  return 0;\n}\n"
        ),
        [
            "Element implicitly has an 'any' type because index expression is not of type 'number'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ]
    );
}

#[test]
fn a_write_whose_value_reads_its_own_target_holds_each_receiver_once() {
    // `o.p += (o.p = 3)`: the outer read before the inner write, as
    // JavaScript evaluates them; each write holds its own receiver.
    let typed_ast =
        lowered("type O = { p: number }; function f(o: O): number { return o.p += (o.p = 3); }");
    let writes = member_writes(&typed_ast);
    assert_eq!(writes.len(), 2);
    let held: Vec<&str> = statements(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::Const { name, .. } if is_role(&name.name, "object") => {
                Some(name.name.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(held.len(), 2);
    assert_ne!(held[0], held[1]);
}

#[test]
fn an_update_of_a_type_parameters_value_reads_it_through_its_bound() {
    // Arithmetic on a type parameter's value reads it through its bound
    // (INT-042, I-193), as `+=` of one does: the prefix `--` of a member and
    // of a name (a name's postfix update is the contract's `PostfixUnary`,
    // INT-020). (`++x` adds to `+x`, which takes the value as it is, and a
    // member's postfix update holds that number, PRF-034.)
    for update in ["--o.n", "--x"] {
        let typed_ast = lowered(&format!(
            "function f<T extends number>(o: {{ n: T | number }}, x: T | number): void {{ {update}; }}"
        ));
        assert!(
            expressions(&typed_ast).iter().any(|e| matches!(
                &e.kind,
                TypedExprKind::Cast {
                    target_ty: Type::Refined { .. },
                    check: None,
                    ..
                }
            )),
            "{update}"
        );
    }
    lowered("function f<T extends number>(x: T | number): number { x++; return x; }");
    lowered("function f<T extends number>(x: T | number): number { ++x; return x; }");
    // A string beside a converted operand, held to its type over the view.
    lowered("function f<T extends string>(x: T, n: number): string { return x + n; }");
    lowered(
        "function f<T extends string>(x: T & { readonly b: 1 }, n: number): string { return n + x; }",
    );
    // A value of a `bigint`, a `number` and a type parameter: its numbers'
    // view reads the type parameter's value through its bound, `number`
    // (I-193).
    let typed_ast = lowered("function f<T extends number>(x: bigint | number | T): void { x++; }");
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast {
            target_ty: Type::Number,
            check: None,
            ..
        }
    )));
    // A type parameter's value whose bound may be a number or a bigint
    // (TypeScript types the update `number`, `getUnaryResultType`, though
    // the value may be a bigint): row `generic-update-kind`'s STC0070
    // (O-144, PRF-003), which covers the lowering's refusal.
    let kind = "TypeScript types '++' of 'T' as 'number', though a value may be a bigint; this is excluded from this language profile.";
    assert_eq!(
        messages("function f<T extends number | bigint>(x: T, o: { v: T }): void { ++x; o.v++; }"),
        [kind, kind]
    );
}

#[test]
fn many_writes_of_members_are_linear() {
    let mut source = String::from("type O = { p: number; q?: number };\n");
    for index in 0..2_000 {
        writeln!(
            source,
            "function f{index}(o: O, xs: number[], i: number): number {{ o.p += 1; xs[i]++; o.q ??= 2; const v = (xs[i] = o.p++); return v; }}"
        )
        .unwrap();
    }
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(member_writes(&typed_ast).len(), 2_000 * 5);
}

#[test]
fn a_narrowed_element_by_a_held_key_reads_its_path_through_the_key() {
    // `xs[i] += 1` of a `const i` the flow walk narrowed `xs[i]` by: the
    // narrowed read's index is the held key (the read is row
    // `stable-predicate-reference`'s error, PRF-028; lowered all the same).
    let typed_ast = common::lowered_reading_unnarrowed(
        "function g(): number { return 0; }\nfunction f(xs: (number | string)[]): void { const i = 0; if (typeof xs[i] === \"number\") { xs[i] += 1; } const k = g(); if (typeof xs[k] === \"number\") { xs[k] -= 1; } }",
        FILE,
        &["xs[i]", "xs[k]"],
    );
    let narrowed_indexes: Vec<&str> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { source, .. } => match &expr(&typed_ast, *source).kind {
                TypedExprKind::IndexAccess { index, .. } => local(&typed_ast, *index),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        narrowed_indexes
            .iter()
            .filter(|name| is_role(name, "property"))
            .count(),
        2,
        "{narrowed_indexes:?}"
    );
}

#[test]
fn a_host_setters_value_from_an_element_read_lowers() {
    // I-194 (row `host-setter-element-value`): the back end at the pin does
    // not load a write of an array's `length` whose value an element read
    // gave; the tree is the write by name of the value, which the
    // validator accepts. Its parity script waits for the upstream issue's
    // id (D-219).
    let typed_ast = lowered(
        "function main(): number { const zs = [4, 2]; const ys = [4, 5]; const t = zs[1]; ys.length = t; ys.length -= zs[0]; return ys.length; }",
    );
    let lengths = statements(&typed_ast)
        .into_iter()
        .filter(|s| matches!(s, TypedStmtKind::AssignField { name, .. } if name.name == "length"))
        .count();
    assert_eq!(lengths, 2);
}

#[test]
fn an_update_of_a_branded_bigint_or_number_adds_the_one_of_its_kind() {
    // `maybeTypeOfKind` reads a branded bigint as a bigint (review round 1):
    // TypeScript types the update `number | bigint`.
    let typed_ast = lowered(
        "type B = bigint & { __b?: 1 };\ntype N = number & { __n?: 1 };\ntype O = { p: B | number };\nfunction f(x: B | number, y: N | bigint, o: O): void { x++; --y; o.p++; }",
    );
    let tests = expressions(&typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(
                e.kind,
                TypedExprKind::TypeofTag {
                    tag: TypeofTagKind::BigInt,
                    ..
                }
            )
        })
        .count();
    assert_eq!(tests, 3);
}

#[test]
fn an_element_narrowed_inside_its_indexed_access_is_written_at_its_own_type() {
    // A tuple's element by a literal key, which the walk narrowed inside the
    // indexed access (review round 1): the store is of the element's write
    // type, as `=`'s is, not the narrowed one (the narrowed reads are row
    // `stable-predicate-reference`'s errors, PRF-028; lowered all the same).
    let typed_ast = common::lowered_reading_unnarrowed(
        "function f(t: [number | undefined, string]): number { if (t[0] !== undefined) { t[0] += 1; t[0]++; } t[0] = undefined; return t[0] ?? -1; }",
        FILE,
        &["t[0]", "t[0]"],
    );
    let element_types: Vec<&Type> = statements(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::AssignIndex { elem_ty, .. } => Some(elem_ty),
            _ => None,
        })
        .collect();
    let written = Type::union(vec![Type::Number, Type::Undefined]);
    assert_eq!(
        element_types,
        [&written, &written, &written],
        "{element_types:?}"
    );
}

#[test]
fn an_element_by_a_key_of_literals_narrowed_inside_is_written_at_its_own_type() {
    // `o[k]` of a `k: "a" | "b"` the walk narrowed property by property: the
    // store is of the receiver's element for writing by the key.
    let typed_ast = lowered(
        "type O = { a?: number; b?: number };\nfunction f(o: O, k: \"a\" | \"b\"): void { if (o[k] !== undefined) { o[k] += 1; } }",
    );
    let element_types: Vec<&Type> = statements(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::AssignIndex { elem_ty, .. } => Some(elem_ty),
            _ => None,
        })
        .collect();
    assert_eq!(
        element_types,
        [&Type::union(vec![Type::Number, Type::Undefined])],
        "{element_types:?}"
    );
}
