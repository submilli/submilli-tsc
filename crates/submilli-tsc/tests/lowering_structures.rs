//! Structural values through the API (INT-019, D-242): object, array and
//! tuple literals, and reads and writes of fields and elements. The parity
//! crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/200_*.ts` and on); these
//! tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    Intrinsic, TypedArrayElement, TypedExpr, TypedExprKind, TypedObjectFieldSource,
    TypedObjectMember, TypedStmtKind,
};
use submilli_front_end::{ExprId, FileId, Member, Type, TypedAst};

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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

/// The source text of the expression `id` of `source`.
fn text<'s>(source: &'s str, typed_ast: &TypedAst, id: ExprId) -> &'s str {
    let span = expr(typed_ast, id).span;
    &source[span.start as usize..span.end as usize]
}

/// The last object literal of the tree that is no one-field source of a
/// literal with a spread (that is, the outermost one written last).
fn last_object(typed_ast: &TypedAst) -> &TypedExpr {
    expressions(typed_ast)
        .into_iter()
        .rev()
        .find(|e| matches!(e.kind, TypedExprKind::ObjectLiteral { .. }))
        .expect("an object literal")
}

fn statements(typed_ast: &TypedAst) -> Vec<&TypedStmtKind> {
    (0..typed_ast.stmts_len())
        .map(|index| {
            &typed_ast
                .try_stmt(submilli_front_end::StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
        })
        .collect()
}

#[test]
fn an_object_literal_holds_its_values_in_source_order_and_its_fields_in_canonical_order() {
    let source = "function f(): number { return 1; }\n\
                  function main(): number { const o = { b: f(), a: 2 }; return o.a + o.b; }";
    let typed_ast = lowered(source);
    let literal = last_object(&typed_ast);
    let TypedExprKind::ObjectLiteral { members, fields } = &literal.kind else {
        unreachable!()
    };
    let values: Vec<&str> = members
        .iter()
        .map(|member| match member {
            TypedObjectMember::Value(id) => text(source, &typed_ast, *id),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(values, ["f()", "2"]);
    let names: Vec<&str> = fields
        .iter()
        .map(|field| field.name.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    for field in fields {
        let TypedObjectFieldSource::Literal(id) = field.source else {
            panic!("{field:?}");
        };
        assert!(members.contains(&TypedObjectMember::Value(id)));
        assert_eq!(field.ty, Type::Number);
        assert!(!field.optional);
    }
    assert!(matches!(&literal.ty, Type::Object { fields, .. } if fields.len() == 2));
}

#[test]
fn a_property_written_twice_runs_both_values_and_keeps_the_last() {
    // TS1117 is the pin's error at the second `a`; the tree comes back
    // with it, and holds what JavaScript runs.
    let source = "function main(): number { const o = { a: 1, a: 2 }; return o.a; }";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let TypedExprKind::ObjectLiteral { members, fields } = &last_object(&typed_ast).kind else {
        unreachable!()
    };
    assert_eq!(members.len(), 2);
    let TypedObjectFieldSource::Literal(last) = fields[0].source else {
        panic!("{fields:?}");
    };
    assert_eq!(text(source, &typed_ast, last), "2");
}

#[test]
fn a_literal_with_a_spread_makes_each_property_a_source_of_its_own() {
    let source = "type B = { a: number; b?: string };\n\
                  function main(): number { const base: B = { a: 1 }; \
                  const o = { z: 0, ...base, c: true }; return o.a; }";
    let typed_ast = lowered(source);
    let TypedExprKind::ObjectLiteral { members, fields } = &last_object(&typed_ast).kind else {
        unreachable!()
    };
    // Three sources: `{ z: 0 }`, `base`, `{ c: true }`.
    assert_eq!(members.len(), 3);
    for (member, written) in members.iter().zip(["0", "base", "true"]) {
        let TypedObjectMember::Spread {
            source: value,
            by_name,
        } = member
        else {
            panic!("{member:?}");
        };
        assert!(!by_name);
        assert_eq!(text(source, &typed_ast, *value), written);
    }
    let TypedObjectMember::Spread { source: first, .. } = members[0] else {
        unreachable!()
    };
    let TypedExprKind::ObjectLiteral {
        members: inner,
        fields: inner_fields,
    } = &expr(&typed_ast, first).kind
    else {
        panic!("a one-field source");
    };
    assert_eq!(inner.len(), 1);
    assert_eq!(inner_fields[0].name.name, "z");
    let names: Vec<&str> = fields
        .iter()
        .map(|field| field.name.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b", "c", "z"]);
    // `a` is the spread's (its source's field is required), `b` the
    // spread's with no earlier value, `c` the written value's.
    match &fields[0].source {
        TypedObjectFieldSource::Spread {
            source_index: 0,
            field_name,
            fallback: None,
            ..
        } if field_name == "a" => {}
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &fields[1].source,
        TypedObjectFieldSource::Spread {
            source_index: 0,
            fallback: None,
            ..
        }
    ));
    assert!(fields[1].optional);
    assert!(matches!(
        &fields[2].source,
        TypedObjectFieldSource::Literal(_)
    ));
    assert!(matches!(
        &fields[3].source,
        TypedObjectFieldSource::Literal(_)
    ));
}

#[test]
fn an_optional_field_of_a_spread_keeps_the_earlier_value_as_its_fallback() {
    let source = "type M = { a?: number };\n\
                  function main(): number { const m: M = {}; const n: M = {}; \
                  const o = { a: 7, ...m, ...n }; return o.a; }";
    let typed_ast = lowered(source);
    let TypedExprKind::ObjectLiteral { fields, .. } = &last_object(&typed_ast).kind else {
        unreachable!()
    };
    let TypedObjectFieldSource::Spread {
        source_index: 1,
        fallback: Some(fallback),
        ..
    } = &fields[0].source
    else {
        panic!("{fields:?}");
    };
    let TypedObjectFieldSource::Spread {
        source_index: 0,
        fallback: Some(first),
        ..
    } = fallback.as_ref()
    else {
        panic!("{fallback:?}");
    };
    let TypedObjectFieldSource::Literal(seven) = first.as_ref() else {
        panic!("{first:?}");
    };
    assert_eq!(text(source, &typed_ast, *seven), "7");
}

#[test]
fn a_spread_of_an_object_that_may_be_undefined_makes_its_fields_optional() {
    let source = "type O = { a: number };\n\
                  function f(o: O | undefined): number { const m = { a: 0, ...o }; return m.a; }\n\
                  function main(): number { return f(undefined); }";
    let typed_ast = lowered(source);
    let TypedExprKind::ObjectLiteral { fields, .. } = &last_object(&typed_ast).kind else {
        unreachable!()
    };
    let TypedObjectFieldSource::Spread {
        source_ty,
        fallback: Some(_),
        ..
    } = &fields[0].source
    else {
        panic!("{fields:?}");
    };
    assert!(matches!(source_ty, Type::Object { fields, .. } if fields["a"].optional));
}

#[test]
fn a_literal_with_a_computed_key_is_built_by_name() {
    let source = "function k(): string { return \"x\"; }\n\
                  function main(): number { const o = { a: 1, [k()]: 2, [1 + 1]: 3 }; \
                  return o[\"a\"]; }";
    let typed_ast = lowered(source);
    let TypedExprKind::ObjectLiteral { members, fields } = &last_object(&typed_ast).kind else {
        unreachable!()
    };
    assert!(fields.is_empty());
    let keys: Vec<&TypedExprKind> = members
        .iter()
        .map(|member| match member {
            TypedObjectMember::Computed { key, .. } => &expr(&typed_ast, *key).kind,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(matches!(keys[0], TypedExprKind::String(name) if name == "a"));
    assert!(matches!(keys[1], TypedExprKind::Call { .. }));
    // A number key is its property name, JavaScript's ToString of it.
    let TypedExprKind::IntrinsicCall {
        kind: Intrinsic::ToString,
        args,
    } = keys[2]
    else {
        panic!("{:?}", keys[2]);
    };
    assert_eq!(text(source, &typed_ast, args[0]), "1 + 1");
}

#[test]
fn array_and_tuple_literals_have_their_types_forms() {
    let source = "function main(): number {\n\
                  const xs = [1, 2];\n\
                  const ys = [0, ...xs];\n\
                  const t: [number, string] = [1, \"a\"];\n\
                  const u: [number, string, boolean] = [...t, true];\n\
                  return xs.length + ys.length + t.length + u.length; }";
    let typed_ast = lowered(source);
    let literals: Vec<&TypedExpr> = expressions(&typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(
                e.kind,
                TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. }
            )
        })
        .collect();
    assert_eq!(literals.len(), 4);
    assert!(matches!(
        &literals[0].kind,
        TypedExprKind::ArrayLiteral { elements, element_ty: Type::Number }
            if elements.iter().all(|e| matches!(e, TypedArrayElement::Value(_)))
    ));
    assert!(matches!(
        &literals[1].kind,
        TypedExprKind::ArrayLiteral { elements, .. }
            if matches!(elements[1], TypedArrayElement::Spread(_))
    ));
    assert!(matches!(
        &literals[2].kind,
        TypedExprKind::TupleLiteral { element_types, .. }
            if *element_types == [Type::Number, Type::String]
    ));
    assert!(matches!(
        (&literals[3].kind, &literals[3].ty),
        (
            TypedExprKind::ArrayLiteral {
                element_ty: Type::Unknown,
                ..
            },
            Type::Tuple(_)
        )
    ));
    // A spread of a tuple or an array is the value itself, collected by
    // nothing.
    for literal in [literals[1], literals[3]] {
        let TypedExprKind::ArrayLiteral { elements, .. } = &literal.kind else {
            unreachable!()
        };
        let spread = elements
            .iter()
            .find_map(|element| match element {
                TypedArrayElement::Spread(id) => Some(*id),
                TypedArrayElement::Value(_) => None,
            })
            .unwrap();
        assert!(matches!(
            expr(&typed_ast, spread).kind,
            TypedExprKind::LocalRef { .. }
        ));
    }
}

#[test]
fn a_spread_of_an_iterable_that_is_no_array_is_collected_by_array_from() {
    let source = "function main(): number { const cs = [...\"ab\"]; return cs.length; }";
    let typed_ast = lowered(source);
    let from = expressions(&typed_ast)
        .into_iter()
        .find_map(|e| match &e.kind {
            TypedExprKind::MethodCall {
                member,
                args,
                iface,
                ..
            } if member.as_named().is_some_and(|name| name.name == "from") => {
                Some((iface.clone(), args.clone(), e.ty.clone()))
            }
            _ => None,
        })
        .expect("a call of `Array.from`");
    assert_eq!(
        from.0,
        submilli_front_end::mangle::prelude("ArrayConstructor")
    );
    assert_eq!(text(source, &typed_ast, from.1[0]), "\"ab\"");
    assert!(matches!(
        expr(&typed_ast, from.1[1]).kind,
        TypedExprKind::Undefined
    ));
    assert_eq!(from.2, Type::Array(Box::new(Type::String)));
}

#[test]
fn fields_and_elements_are_read_and_written_by_their_receivers_kinds() {
    let source = "type P = { x: number };\n\
                  function main(): number {\n\
                  const p: P = { x: 1 };\n\
                  p.x = 2;\n\
                  p[\"x\"] = 3;\n\
                  const xs: number[] = [1];\n\
                  xs[0] = p.x;\n\
                  const r: Record<string, string> = {};\n\
                  r[1] = \"one\";\n\
                  r.k = \"k\";\n\
                  return xs[0] + p[\"x\"] + r[1].length + \"abc\"[1].length; }";
    let typed_ast = lowered(source);
    let writes: Vec<&TypedStmtKind> = statements(&typed_ast)
        .into_iter()
        .filter(|s| {
            matches!(
                s,
                TypedStmtKind::AssignField { .. } | TypedStmtKind::AssignIndex { .. }
            )
        })
        .collect();
    assert_eq!(writes.len(), 5, "{writes:#?}");
    assert!(matches!(writes[0], TypedStmtKind::AssignField { name, .. } if name.name == "x"));
    // A literal key that names a property writes the property.
    assert!(matches!(writes[1], TypedStmtKind::AssignField { name, .. } if name.name == "x"));
    assert!(matches!(
        writes[2],
        TypedStmtKind::AssignIndex {
            elem_ty: Type::Number,
            ..
        }
    ));
    // A number key of a record writes the property its ToString names.
    let TypedStmtKind::AssignIndex { index, elem_ty, .. } = writes[3] else {
        panic!("{:?}", writes[3]);
    };
    assert_eq!(*elem_ty, Type::String);
    assert!(matches!(
        expr(&typed_ast, *index).kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::ToString,
            ..
        }
    ));
    assert!(matches!(writes[4], TypedStmtKind::AssignField { name, .. } if name.name == "k"));
    let reads: Vec<&TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .map(|e| &e.kind)
        .filter(|kind| {
            matches!(
                kind,
                TypedExprKind::FieldAccess { .. } | TypedExprKind::IndexAccess { .. }
            )
        })
        .collect();
    let fields = reads
        .iter()
        .filter(|kind| matches!(kind, TypedExprKind::FieldAccess { .. }))
        .count();
    let elements = reads.len() - fields;
    // `p.x` twice (the write's value and `p["x"]`), and `xs[0]`, `r[1]`
    // and `"abc"[1]`.
    assert_eq!((fields, elements), (2, 3), "{reads:#?}");
}

#[test]
fn a_tuples_length_is_arrays() {
    let source = "function main(): number { const t: [number, number] = [1, 2]; return t.length; }";
    let typed_ast = lowered(source);
    let length = expressions(&typed_ast)
        .into_iter()
        .find(|e| matches!(e.kind, TypedExprKind::InterfacePropertyAccess { .. }))
        .expect("a property read");
    let TypedExprKind::InterfacePropertyAccess { iface, name, .. } = &length.kind else {
        unreachable!()
    };
    assert_eq!(*iface, submilli_front_end::mangle::prelude("Array"));
    assert_eq!(name.name, "length");
    // The checker's type of the read: the tuple's arity.
    assert!(matches!(&length.ty, Type::NumberLiteral(n) if n.0.to_bits() == 2.0_f64.to_bits()));
}

#[test]
fn a_coalescing_of_an_element_that_may_be_missing_keeps_its_right_operand() {
    // TypeScript types `xs[0]` as `number` (`noUncheckedIndexedAccess` is
    // off), so the pin types `xs[0] ?? 9` as `number` alone; the read may
    // find no element, and the `??` stays (row `missing-value`, D-228).
    let typed_ast =
        lowered("function main(): number { const xs: number[] = [1]; return xs[0] ?? 9; }");
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::NullishCoalesce { .. }))
    );
    // A tuple's element at a literal index is always there: the `??` is
    // its left operand, as for any value of a type that is never nullish.
    let typed_ast =
        lowered("function main(): number { const t: [number] = [1]; return t[0] ?? 9; }");
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::NullishCoalesce { .. }))
    );
}

#[test]
fn a_narrowed_field_or_element_waits_for_int_030() {
    let messages = messages(
        "type O = { v: number | null };\n\
         function f(o: O, xs: (number | string)[]): number {\n\
         if (o.v !== null && typeof xs[0] === \"number\") { const v = o.v; return xs[0]; }\n\
         return 0; }\n\
         function main(): number { return f({ v: 1 }, [1]); }",
    );
    assert_eq!(
        messages,
        [
            not_lowered("the narrowing of `o.v`"),
            not_lowered("the narrowing of `xs[0]`")
        ]
    );
}

#[test]
fn what_another_issue_lowers_is_refused() {
    let cases: [(&str, &str); 7] = [
        (
            "function main(): number { const o = { m() { return 1; } }; return 0; }",
            "a method of an object literal",
        ),
        (
            "function main(): number { const xs = [1, , 2]; return 0; }",
            "a hole in an array literal",
        ),
        (
            "type A = { a: number }; type B = { b: string };\n\
             function f(u: A | B): number { const o = { ...u }; return 0; }\n\
             function main(): number { return f({ a: 1 }); }",
            "an object literal of type `{ a: number; } | { b: string; }`",
        ),
        (
            "function main(): number { return \"abc\"[\"length\"]; }",
            "an `ElementAccessExpression`",
        ),
        (
            "function main(): number { const o = { a: 1 }; o.a += 1; return 0; }",
            "the operator `+=`",
        ),
        (
            "function main(): number { const o = { a: 1 }; return o?.a; }",
            "an optional chain",
        ),
        (
            "function main(): number { const xs = [1]; return xs?.[0] ?? 0; }",
            "an optional chain",
        ),
    ];
    for (source, construct) in cases {
        assert_eq!(messages(source), [not_lowered(construct)], "{source}");
    }
}

#[test]
fn a_member_of_the_script_interface_is_written_as_a_field() {
    let source = "interface Box { value: number }\n\
                  function main(): number { const b: Box = { value: 1 }; b.value = 2; \
                  b[\"value\"] = 3; return b.value; }";
    let typed_ast = lowered(source);
    let writes = statements(&typed_ast)
        .into_iter()
        .filter(|s| matches!(s, TypedStmtKind::AssignField { .. }))
        .count();
    assert_eq!(writes, 2);
    let _ = Member::Named;
}

/// The texts `text` gives `0..count`, one after another.
fn joined(count: usize, text: impl Fn(usize) -> String) -> String {
    let mut out = String::new();
    for i in 0..count {
        out.push_str(&text(i));
    }
    out
}

/// How long a compile of these large inputs may take here (each is linear
/// in its size; the slowest takes a fraction of this in a release build).
const SOON: std::time::Duration = std::time::Duration::from_secs(10);

/// The diagnostics of `source` and how long its compile took.
fn timed(source: &str) -> (Vec<String>, std::time::Duration) {
    let started = std::time::Instant::now();
    let found = messages(source);
    (found, started.elapsed())
}

#[test]
fn large_literals_and_many_reads_lower_in_linear_time() {
    // (A read's receiver has the literal's type, written out at each use:
    // the copies D-204 leaves to HRD-002, so the reads are fewer.)
    let properties: String = joined(20_000, |i| format!("p{i}: {i}, "));
    let reads: String = joined(100, |i| format!("  s = s + o.p{i};\n"));
    let source = format!(
        "function main(): number {{\n  const o = {{ {properties}}};\n  let s = 0;\n{reads}  return s;\n}}\n"
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
    let elements: String = joined(200_000, |i| format!("{i}, "));
    let source = format!(
        "function main(): number {{\n  const xs = [{elements}];\n  return xs[199999] + [...xs].length;\n}}\n"
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
    let keys: String = joined(20_000, |i| format!("[\"k{i}\"]: {i}, "));
    let source = format!(
        "function main(): number {{\n  const o: Record<string, number> = {{ {keys}}};\n  return o[\"k1\"];\n}}\n"
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
}

#[test]
fn a_spread_of_a_wide_object_and_many_spreads_stay_within_bounds() {
    // Each field of a spread names its source's layout (the contract's
    // `source_ty`), so a spread of `n` fields copies `n` layouts of `n`
    // fields: the contract's form, as upstream builds it (D-204 leaves
    // such copies to HRD-002).
    let fields: String = joined(1_000, |i| format!("f{i}: number; "));
    let values: String = joined(1_000, |i| format!("f{i}: {i}, "));
    let source = format!(
        "type W = {{ {fields}}};\nfunction main(): number {{\n  const w: W = {{ {values}}};\n  const c = {{ ...w, extra: 1 }};\n  return c.f999;\n}}\n"
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
    // One field over more optional spreads than the contract's chain of
    // fallbacks holds: the limit, at the spread past it.
    let spreads = "...m, ".repeat(513);
    let source = format!(
        "function f(m: {{ v?: number }}): number {{\n  const o = {{ v: 1, {spreads}}};\n  return o.v;\n}}\nfunction main(): number {{\n  return f({{}});\n}}\n"
    );
    let failure = common::typecheck_checked(&source, FILE).unwrap_err();
    let Some(submilli_front_end::compiler_error::CompilerFailure::Limit { message, .. }) =
        failure.fatal
    else {
        panic!("{failure:?}");
    };
    assert_eq!(
        message,
        "an object literal overrides one field with more than 512 optional spreads"
    );
}

#[test]
fn deeply_nested_literals_end_at_the_type_limits() {
    // The literal's type is past the contract's type depth before its
    // nodes are past the tree's height.
    for (open, close) in [("{ a: ", " }"), ("[", "]")] {
        let source = format!(
            "function main(): number {{\n  const v = {}1{};\n  return 0;\n}}\n",
            open.repeat(2_000),
            close.repeat(2_000)
        );
        let failure = common::typecheck_checked(&source, FILE).unwrap_err();
        assert!(
            matches!(
                &failure.fatal,
                Some(submilli_front_end::compiler_error::CompilerFailure::Limit { message, .. })
                    if message == "type nesting exceeds the compiler limit of 512 levels"
            ),
            "{failure:?}"
        );
    }
}

#[test]
fn a_spread_of_a_written_literal_is_a_spread_and_a_value_in_parentheses_a_propertys() {
    // The validator tells a property's own source by its span, its
    // value's; a written literal of one property spread is none (the
    // sweep of the pin's corpus found it, `objectSpreadNegative.ts`).
    let source = "function main(): number {\n  const x = 3;\n  const o = { ...{ a: 1 }, b: (x) };\n  return o.a + o.b;\n}\n";
    let typed_ast = lowered(source);
    let TypedExprKind::ObjectLiteral { fields, .. } = &last_object(&typed_ast).kind else {
        unreachable!()
    };
    assert!(matches!(
        &fields[0].source,
        TypedObjectFieldSource::Spread {
            source_index: 0,
            ..
        }
    ));
    let TypedObjectFieldSource::Literal(b) = fields[1].source else {
        panic!("{fields:?}");
    };
    assert_eq!(text(source, &typed_ast, b), "x");
}

#[test]
fn a_required_field_of_a_spread_keeps_no_fallback() {
    // `base.a` is always there, so what an earlier spread wrote is gone.
    let source = "type M = { a?: number };\ntype B = { a: number };\n\
                  function main(): number { const m: M = {}; const base: B = { a: 1 }; \
                  const o = { ...m, ...base }; return o.a; }";
    let typed_ast = lowered(source);
    let TypedExprKind::ObjectLiteral { fields, .. } = &last_object(&typed_ast).kind else {
        unreachable!()
    };
    assert!(
        matches!(
            &fields[0].source,
            TypedObjectFieldSource::Spread {
                source_index: 1,
                fallback: None,
                ..
            }
        ),
        "{fields:?}"
    );
}

#[test]
fn a_key_that_is_no_literal_is_evaluated_and_names_the_property() {
    let source = "type P = { x: number; y: number };\n\
                  function key(): \"y\" { return \"y\"; }\n\
                  function main(): number { const p: P = { x: 1, y: 2 }; p[key()] = 3; \
                  return p[key()]; }";
    let typed_ast = lowered(source);
    let read = expressions(&typed_ast)
        .into_iter()
        .find_map(|e| match &e.kind {
            TypedExprKind::IndexAccess { index, .. } => Some(*index),
            _ => None,
        })
        .expect("an element read");
    assert!(matches!(
        expr(&typed_ast, read).kind,
        TypedExprKind::Call { .. }
    ));
    assert!(statements(&typed_ast).iter().any(|s| matches!(
        s,
        TypedStmtKind::AssignIndex { index, .. }
            if matches!(expr(&typed_ast, *index).kind, TypedExprKind::Call { .. })
    )));
    // An enum's member named by such a key reads the enum as a value,
    // which the contract cannot (row `enum-forms`): the key is not
    // dropped.
    assert_eq!(
        messages(
            "enum E { A = 1 }\nfunction key(): \"A\" { return \"A\"; }\n\
             function main(): number { return E[key()]; }"
        ),
        [not_lowered("the enum `E` as a value")]
    );
}

#[test]
fn a_key_of_strings_and_numbers_is_its_property_name() {
    let source = "function f(r: Record<string, number>, k: string | number): number { return r[k]; }\n\
                  function main(): number { return f({ a: 1 }, \"a\"); }";
    let typed_ast = lowered(source);
    let index = expressions(&typed_ast)
        .into_iter()
        .find_map(|e| match &e.kind {
            TypedExprKind::IndexAccess { index, .. } => Some(*index),
            _ => None,
        })
        .unwrap();
    assert!(matches!(
        expr(&typed_ast, index).kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::ToString,
            ..
        }
    ));
}

#[test]
fn a_match_arrays_element_is_read_and_written() {
    let source = "function main(): number {\n  const m = \"ab\".match(\"(a)\");\n  if (m === null) {\n    return 0;\n  }\n  m[1] = \"x\";\n  return m[1].length;\n}\n";
    let typed_ast = lowered(source);
    // Read by its index, a number: an array's element.
    let index = expressions(&typed_ast)
        .into_iter()
        .find_map(|e| match &e.kind {
            TypedExprKind::IndexAccess { index, .. } => Some(*index),
            _ => None,
        })
        .unwrap();
    assert!(matches!(
        expr(&typed_ast, index).kind,
        TypedExprKind::Number(_)
    ));
    assert!(
        statements(&typed_ast)
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignIndex { .. }))
    );
}

#[test]
fn a_field_of_the_script_interface_written_by_a_literal_key_alone() {
    // Nothing else reads the field: the write names it for the validator.
    let typed_ast = lowered(
        "interface Box { value: number }\n\
         function main(): number { const b: Box = { value: 1 }; b[\"value\"] = 3; return 0; }",
    );
    assert!(
        statements(&typed_ast)
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignField { name, .. } if name.name == "value"))
    );
}

#[test]
fn an_and_of_an_element_that_is_never_truthy_is_its_left_operand() {
    // The kept `??` is the missing value's alone: an `&&` whose left
    // element is never truthy is its left operand, as any (D-228).
    let typed_ast = lowered(
        "function main(): number { const xs: null[] = [null]; const v = xs[0] && 1; return 0; }",
    );
    assert!(!expressions(&typed_ast).iter().any(|e| matches!(
        e.kind,
        TypedExprKind::Binary {
            op: submilli_front_end::BinOp::And,
            ..
        }
    )));
}

#[test]
fn a_key_an_index_signature_reads_by_name_is_a_field() {
    let source =
        "function main(): number { const r: Record<string, number> = { k: 1 }; return r.k; }";
    let typed_ast = lowered(source);
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::FieldAccess { name, .. } if name.name == "k"
    )));
}

#[test]
fn a_property_of_the_script_interface_named_by_a_key_that_is_no_literal_waits_for_int_030() {
    assert_eq!(
        messages(
            "interface Box { value: number }\n\
             function main(): number { const b: Box = { value: 1 }; const k = \"value\"; return b[k]; }"
        ),
        [not_lowered("an `ElementAccessExpression`")]
    );
}

#[test]
fn a_string_key_of_an_element_is_its_number_where_it_names_one() {
    // `xs["1"]` is the element `xs[1]`: a number's canonical name
    // (TypeScript's `isNumericLiteralName`), lowered as the number, which
    // is what an array, a tuple or a string is indexed by (review round 1).
    let source = "function main(): number {\n  const xs: number[] = [1, 2];\n  xs[\"0\"] = 5;\n  const t: [number, string] = [1, \"s\"];\n  return xs[\"1\"] + t[\"0\"] + \"xyz\"[\"2\"].length;\n}\n";
    let typed_ast = lowered(source);
    let indexes: Vec<&TypedExprKind> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::IndexAccess { index, .. } => Some(&expr(&typed_ast, *index).kind),
            _ => None,
        })
        .collect();
    assert_eq!(indexes.len(), 3);
    assert!(
        indexes
            .iter()
            .all(|kind| matches!(kind, TypedExprKind::Number(_)))
    );
    assert!(statements(&typed_ast).iter().any(|s| matches!(
        s,
        TypedStmtKind::AssignIndex { index, .. }
            if matches!(expr(&typed_ast, *index).kind, TypedExprKind::Number(n) if n == 0.0)
    )));
    // A member that is no element, and a key that names none, wait with
    // the members (INT-030).
    for (source, construct) in [
        (
            "function main(): number { const t: [number, number] = [1, 2]; return t[\"length\"]; }",
            "an `ElementAccessExpression`",
        ),
        (
            "interface I { a: number }\nfunction main(): number { const i: I = { a: 1 }; const f = i[\"toString\"]; return 0; }",
            "an `ElementAccessExpression`",
        ),
        (
            "function main(): number { const o = { a: 1 }; const f = o[\"toString\"]; return 0; }",
            "an `ElementAccessExpression`",
        ),
    ] {
        assert_eq!(messages(source), [not_lowered(construct)], "{source}");
    }
}

#[test]
fn an_element_whose_key_names_a_property_narrowed_waits_for_int_030() {
    // TypeScript narrows such a read inside the indexed access
    // (`getPropertyTypeForIndexType`); the record says so (D-243, review
    // round 1).
    for (source, read) in [
        (
            "function h(t: [number | string]): number { if (typeof t[0] === \"number\") { return t[0] + 1; } return 0; }\nfunction main(): number { return h([1]); }",
            "t[0]",
        ),
        (
            "type O = { a: number | string };\nfunction h(o: O): number { if (typeof o[\"a\"] === \"number\") { return o[\"a\"]; } return 0; }\nfunction main(): number { return h({ a: 1 }); }",
            "o[\"a\"]",
        ),
    ] {
        assert_eq!(
            messages(source),
            [not_lowered(&format!("the narrowing of `{read}`"))],
            "{source}"
        );
    }
}

#[test]
fn an_or_of_an_element_that_may_be_missing_keeps_its_right_operand() {
    // A missing value is falsy: `objs[5] || d` takes `d` then (row
    // `missing-value`, review round 1), though TypeScript types the left
    // operand as never falsy.
    let typed_ast = lowered(
        "type O = { a: number };\nfunction main(): number { const objs: O[] = [{ a: 1 }]; const z = objs[0] || { a: 2 }; return z.a; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        e.kind,
        TypedExprKind::Binary {
            op: submilli_front_end::BinOp::Or,
            ..
        }
    )));
}

#[test]
fn a_proto_property_and_a_spread_of_a_union_in_a_computed_literal_are_refused() {
    // `__proto__: v` sets the prototype in JavaScript (I-149); a computed
    // `["__proto__"]` is an own property and lowers.
    assert_eq!(
        messages(
            "function main(): number { const p = { __proto__: { a: 1 }, b: 2 }; return p.b; }"
        ),
        [not_lowered("a `__proto__` property")]
    );
    assert_eq!(
        messages(
            "function main(): number { const p = { \"__proto__\": { a: 1 }, b: 2 }; return p.b; }"
        ),
        [not_lowered("a `__proto__` property")]
    );
    lowered("function main(): number { const p = { [\"__proto__\"]: 1, b: 2 }; return p.b; }");
    assert_eq!(
        messages(
            "function f(u: { a: number } | { b: string }, k: string): number { const o = { [k]: 1, ...u }; return 0; }\n\
             function main(): number { return f({ a: 1 }, \"x\"); }"
        ),
        [not_lowered(
            "an object literal of type `{ a: number; } | { b: string; }`"
        )]
    );
}

#[test]
fn a_property_a_script_interface_inherits_from_the_global_scope_is_no_field() {
    // `M`'s `size` is `Map`'s, whose values may be the host's: read by an
    // element access it waits with the members (INT-030); `m.tag` is the
    // script's own field.
    assert_eq!(
        messages(
            "interface M extends Map<string, number> { tag: number }\n\
             function f(m: M): number { return m[\"size\"] + m.tag; }\n\
             function main(): number { return 0; }"
        ),
        [not_lowered("an `ElementAccessExpression`")]
    );
}

#[test]
fn a_key_of_a_string_literal_type_that_names_a_number_reads_that_element() {
    // `const k = "1"; xs[k]` reads `xs[1]` (review round 2): the key, then
    // the number.
    let source = "function main(): number {\n  const xs: number[] = [1, 2];\n  const k = \"1\";\n  xs[k] = 5;\n  const t: [number, string] = [1, \"a\"];\n  const z = \"0\";\n  return xs[k] + t[z] + \"abc\"[k].length;\n}\n";
    let typed_ast = lowered(source);
    let indexes: Vec<ExprId> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::IndexAccess { index, .. } => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(indexes.len(), 3);
    for index in indexes {
        let TypedExprKind::EffectThen { effect, result } = &expr(&typed_ast, index).kind else {
            panic!("{:?}", expr(&typed_ast, index));
        };
        assert!(matches!(
            expr(&typed_ast, *effect).kind,
            TypedExprKind::LocalRef { .. }
        ));
        assert!(matches!(
            expr(&typed_ast, *result).kind,
            TypedExprKind::Number(_)
        ));
    }
    // A key of another string type is read by name in JavaScript, which
    // an array's element is not (INT-030).
    assert_eq!(
        messages(
            "function g(xs: number[], k: `${number}`): number { return xs[k]; }\nfunction main(): number { return g([1], \"0\"); }"
        ),
        // (The checker writes the template type in backquotes.)
        [not_lowered("an element index of type ``${number}``")]
    );
    assert_eq!(
        messages(
            "function g(xs: number[], k: \"0\" | \"1\"): number { return xs[k]; }\nfunction main(): number { return g([1, 2], \"1\"); }"
        ),
        [not_lowered("an element index of type `\"0\" | \"1\"`")]
    );
}

#[test]
fn a_write_of_a_member_every_value_has_waits_for_int_030() {
    // `o.toString = f` writes no field of `o`'s type (review round 2).
    assert_eq!(
        messages(
            "function f(): string { return \"x\"; }\n\
             function main(): number { const o: { a: number } = { a: 1 }; o.toString = f; return o.a; }"
        ),
        [not_lowered("the write of `o.toString`")]
    );
}

#[test]
fn a_write_target_in_parentheses_is_the_target() {
    // Review round 3: `(o.a) = 2` writes `o.a`, as `(x) = 3` writes `x`.
    let typed_ast = lowered(
        "function main(): number {\n  let x = 1;\n  const xs = [1];\n  const o = { a: 1 };\n  (o.a) = 2;\n  (xs[0]) = 4;\n  (x) = 3;\n  (x) %= 2;\n  return o.a + xs[0] + x;\n}\n",
    );
    let writes = statements(&typed_ast);
    assert!(
        writes
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignField { .. }))
    );
    assert!(
        writes
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignIndex { .. }))
    );
    assert!(
        writes
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignLocal { .. }))
    );
}
