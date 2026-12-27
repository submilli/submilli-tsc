//! Structural values through the API (INT-019, D-242): object, array and
//! tuple literals, and reads and writes of fields and elements. The parity
//! crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/200_*.ts` and on); these
//! tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::narrowing::{KeyKind, PathElem};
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

/// Row `union-member-write`'s error (STC0075, PRF-021, D-935) at the write
/// `target` through a value of the union type `ty`.
fn union_write(target: &str, ty: &str) -> String {
    format!(
        "'{target}' writes a member of a value of the union type '{ty}'; {}",
        common::UNION_WRITE
    )
}

/// Row `method-slot-write`'s error (STC0078, O-192, PRF-024, D-949) at the
/// write `target` of the method `name`.
fn method_write(target: &str, name: &str) -> String {
    format!(
        "'{target}' writes the method '{name}'; {}",
        common::METHOD_WRITE
    )
}

/// The typed AST of `source`, which writes a method at each of `writes`
/// (row `method-slot-write`'s error, STC0078, O-192, PRF-024, D-949) and
/// must lower with no other diagnostic, as without it (D-235).
fn lowered_writing_methods(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_methods(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The message's end of row `generic-limits`' error at a tuple's key that
/// is no numeric literal (STC0077, PRF-021, D-935).
const TUPLE_KEY: &str = "this language profile reads a tuple's element only by a numeric literal.";

/// The typed AST of `source`, which indexes a tuple by a key that is no
/// numeric literal at each of `keys` (row `generic-limits`' error,
/// STC0077, PRF-021, D-935) and must lower with no other diagnostic
/// (D-235).
fn lowered_with_tuple_keys(source: &str, keys: &[&str]) -> TypedAst {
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
    // So does a tuple's element at a literal index, which is always there:
    // the value stored in it may be a read whose narrowing no longer held
    // (D-1021).
    let typed_ast =
        lowered("function main(): number { const t: [number] = [1]; return t[0] ?? 9; }");
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::NullishCoalesce { .. }))
    );
}

/// The paths and the source and own types of the `Narrowed` reads of
/// `typed_ast` whose path has a chain (INT-030).
fn narrowed_paths(typed_ast: &TypedAst) -> Vec<(String, Type, Type)> {
    expressions(typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { path, source, .. } if !path.chain.is_empty() => Some((
                path.render(),
                expr(typed_ast, *source).ty.clone(),
                e.ty.clone(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_narrowed_field_or_element_is_a_narrowed_read() {
    // The plain read at the type the check asked the flow walk with, cast
    // to the narrowed type, of the reference's path (INT-030; the
    // element's is row `stable-predicate-reference`'s error, PRF-028,
    // lowered all the same).
    let typed_ast = common::lowered_reading_unnarrowed(
        "type O = { v: number | null };\n\
         function f(o: O, xs: (number | string)[]): number {\n\
         if (o.v !== null && typeof xs[0] === \"number\") { const v = o.v; return xs[0]; }\n\
         return 0; }\n\
         function main(): number { return f({ v: 1 }, [1]); }",
        FILE,
        &["xs[0]"],
    );
    let paths = narrowed_paths(&typed_ast);
    assert!(
        paths.contains(&(
            "o.v".to_string(),
            Type::union(vec![Type::Number, Type::Null]),
            Type::Number
        )),
        "{paths:?}"
    );
    assert!(
        paths.contains(&(
            "xs[0]".to_string(),
            Type::union(vec![Type::Number, Type::String]),
            Type::Number
        )),
        "{paths:?}"
    );
}

#[test]
fn what_another_issue_lowers_is_refused() {
    // (A spread of a union lowers since INT-032; an object literal's
    // method since INT-039, `tests/lowering_methods.rs`.)
    // (A hole in an array literal is the syntax gate's error since
    // PRF-001, row `array-holes`.)
    // (A member's compound assignment lowers since INT-034.)
    // (A `delete` of an optional property lowers since INT-035; of an
    // index signature's key, row `delete`'s rule rejects it, PRF-013,
    // which covers the lowering's refusal.)
    let source = "function main(): number { const o: Record<string, number> = {}; delete o[\"a\"]; return 0; }";
    assert_eq!(
        messages(source),
        ["'delete' of anything but an optional property is excluded from this language profile."],
        "{source}"
    );
    // (An optional chain lowers since INT-062.)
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
fn an_and_of_an_element_that_is_never_truthy_keeps_its_right_operand() {
    // The type says the element is never truthy; the value may be a read
    // whose narrowing no longer held (D-1021).
    let typed_ast = lowered(
        "function main(): number { const xs: null[] = [null]; const v = xs[0] && 1; return 0; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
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
fn a_property_of_the_script_interface_named_by_a_key_that_is_no_literal_is_read_by_name() {
    // The element by name, the key evaluated, as of an object type
    // (INT-030).
    let typed_ast = lowered(
        "interface Box { value: number }\n\
         function main(): number { const b: Box = { value: 1 }; const k = \"value\"; return b[k]; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::IndexAccess { index, .. }
            if matches!(expr(&typed_ast, *index).kind, TypedExprKind::LocalRef { .. })
    )));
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
    // A tuple's `length` by its name is `Array`'s, as `t.length` (INT-030).
    assert_eq!(
        messages(
            "function main(): number { const t: [number, number] = [1, 2]; return t[\"length\"]; }"
        ),
        Vec::<String>::new()
    );
    // A method named by a literal key is read as its property access is
    // (INT-052): off the value's prototype (`Object#toString`), lowered
    // where the read is only tested, refused where its value is kept.
    for (source, construct) in [
        (
            "interface I { a: number }\nfunction main(): number { const i: I = { a: 1 }; const f = i[\"toString\"]; return 0; }",
            "the method `i[\"toString\"]` read as a value",
        ),
        (
            "function main(): number { const o = { a: 1 }; const f = o[\"toString\"]; return 0; }",
            "the method `o[\"toString\"]` read as a value",
        ),
    ] {
        assert_eq!(messages(source), [not_lowered(construct)], "{source}");
    }
    for source in [
        "interface I { a: number }\nfunction main(): string { const i: I = { a: 1 }; return typeof i[\"toString\"]; }",
        "function main(): string { const o = { a: 1 }; return typeof o[\"toString\"]; }",
    ] {
        assert_eq!(messages(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn an_element_whose_key_names_a_property_narrowed_is_a_narrowed_read() {
    // TypeScript narrows such a read inside the indexed access
    // (`getPropertyTypeForIndexType`); the record says so (D-243, review
    // round 1), and the plain read is of the property's own type (INT-030).
    // The tuple's element is row `stable-predicate-reference`'s error
    // (PRF-028), lowered all the same.
    for (source, path, reads) in [
        (
            "function h(t: [number | string]): number { if (typeof t[0] === \"number\") { return t[0] + 1; } return 0; }\nfunction main(): number { return h([1]); }",
            "t[0]",
            &["t[0]"][..],
        ),
        (
            "type O = { a: number | string };\nfunction h(o: O): number { if (typeof o[\"a\"] === \"number\") { return o[\"a\"]; } return 0; }\nfunction main(): number { return h({ a: 1 }); }",
            "o.a",
            &[][..],
        ),
    ] {
        let typed_ast = common::lowered_reading_unnarrowed(source, FILE, reads);
        assert_eq!(
            narrowed_paths(&typed_ast),
            [(
                path.to_string(),
                Type::union(vec![Type::Number, Type::String]),
                Type::Number
            )],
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
fn a_proto_property_is_rejected_and_a_spread_of_a_union_in_a_computed_literal_lowers() {
    // `__proto__: v` sets the prototype in JavaScript (I-149; row
    // `prototype-mutation`, PRF-009); a computed
    // `["__proto__"]` is an own property and lowers, and so does a spread
    // of a union beside a computed key (INT-032).
    assert_eq!(
        messages(
            "function main(): number { const p = { __proto__: { a: 1 }, b: 2 }; return p.b; }"
        ),
        [
            "`__proto__` sets the prototype of the object literal, and objects have no prototype to set"
        ]
    );
    assert_eq!(
        messages(
            "function main(): number { const p = { \"__proto__\": { a: 1 }, b: 2 }; return p.b; }"
        ),
        [
            "`__proto__` sets the prototype of the object literal, and objects have no prototype to set"
        ]
    );
    lowered("function main(): number { const p = { [\"__proto__\"]: 1, b: 2 }; return p.b; }");
    lowered(
        "function f(u: { a: number } | { b: string }, k: string): number { const o = { [k]: 1, ...u }; return 0; }\n\
         function main(): number { return f({ a: 1 }, \"x\"); }",
    );
}

#[test]
fn a_property_a_script_interface_inherits_from_the_global_scope_is_read_through_its_interface() {
    // `M`'s `size` is `Map`'s, a class's accessor since SUB-489 (INT-123):
    // read by an element access as by a property access, by name, as a
    // property of the script's interface (it was `Map`'s getter, INT-030);
    // `m.tag` is the script's own field. So is a script class's field or
    // accessor the interface inherits (`i["x"]`, `i["g"]`, refused before
    // INT-123; the parity crate runs it, `868_*.ts`).
    for (source, inherited) in [
        (
            "interface M extends Map<string, number> { tag: number }\n\
             function f(m: M): number { return m[\"size\"] + m.tag; }\n\
             function main(): number { return 0; }",
            &["size"][..],
        ),
        (
            "class C { x = 1; get g(): number { return 2; } }\n\
             interface I extends C { tag: number }\n\
             function f(i: I): number { return i[\"x\"] + i[\"g\"] + i.tag; }\n\
             function main(): number { return 0; }",
            &["x", "g"][..],
        ),
    ] {
        let typed_ast = lowered(source);
        for name in inherited.iter().chain(&["tag"]) {
            assert!(
                expressions(&typed_ast).iter().any(|e| matches!(
                    &e.kind,
                    TypedExprKind::FieldAccess { name: read, .. } if read.name == *name
                )),
                "{name}: {source}"
            );
        }
    }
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
    // A key of another string type is INT-031's (`lowering_keys`).
}

#[test]
fn a_write_of_a_member_every_value_has_is_the_objects_own_property() {
    // `o.toString = f` writes `o`'s own `toString`, as JavaScript does
    // (INT-030; review round 2 of INT-019 left it). (The write is row
    // `method-slot-write`'s error, O-192, PRF-024, beside which the program
    // lowers as without it.)
    let typed_ast = lowered_writing_methods(
        "function f(): string { return \"x\"; }\n\
         function main(): number { const o: { a: number } = { a: 1 }; o.toString = f; return o.a; }",
        &["o.toString"],
    );
    let written: Vec<&str> = statements(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::AssignField { name, .. } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(written, ["toString"]);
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

#[test]
fn members_and_paths_of_large_inputs_lower_in_bounded_time() {
    // Many narrowed reads of a field, each of its own path (INT-030).
    let reads = joined(5_000, |_| "  s = s + o.v;\n".to_string());
    let source = format!(
        "function f(o: {{ v: number | null }}): number {{\n  let s = 0;\n  if (o.v === null) {{\n    return 0;\n  }}\n{reads}  return s;\n}}\nfunction main(): number {{\n  return f({{ v: 1 }});\n}}\n"
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
    // A narrowed read at the end of a long path: the path is a loop down
    // its receivers. (Each receiver's type is written out at its read, the
    // copies D-204 leaves to HRD-002, so the reads are few: 200 of them
    // take 11 s with or without the narrowing.)
    let depth = 200;
    let ty = (0..depth).fold("number | null".to_string(), |inner, _| {
        format!("{{ a: {inner} }}")
    });
    let path = format!("o{}", ".a".repeat(depth));
    let reads = joined(20, |_| format!("  s = s + {path};\n"));
    let source = format!(
        "function f(o: {ty}): number {{\n  let s = 0;\n  if ({path} === null) {{\n    return 0;\n  }}\n{reads}  return s;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
    // A member of a union of many object types, read many times, and of a
    // union with a primitive, dispatched.
    let members = joined(1_000, |i| format!("{{ k: {i}; n: number }} | "));
    let reads = joined(200, |_| "  s = s + u.n;\n".to_string());
    let source = format!(
        "function f(u: {members}{{ k: -1; n: number }}): number {{\n  let s = 0;\n{reads}  return s;\n}}\nfunction g(x: {members}string): number {{\n  let s = 0;\n{}  return s;\n}}\nfunction main(): number {{\n  return 0;\n}}\n",
        joined(200, |_| "  s = s + x.length;\n".to_string())
            .replace("x.length", "(typeof x === \"string\" ? x.length : 0)")
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
    let source = format!(
        "function g(x: {}string): number {{\n  let s = 0;\n{}  return s;\n}}\nfunction main(): number {{\n  return 0;\n}}\n",
        joined(1_000, |i| format!("{{ k: {i}; length: number }} | ")),
        joined(200, |_| "  s = s + x.length;\n".to_string())
    );
    let (found, took) = timed(&source);
    assert_eq!(found, Vec::<String>::new());
    assert!(took < SOON, "{took:?}");
}

#[test]
fn a_path_narrowed_across_a_call_is_a_checked_read_of_the_path() {
    // Row `path-narrowing-across-calls` (O-136, D-1021): `clear(b)`, which
    // writes `b.v`, keeps its narrowing, so the read after it is a narrowed
    // read of the path, and the `??` on it is kept.
    let typed_ast = lowered(
        "type Box = { v: number | null };\n\
         function clear(b: Box): void { b.v = null; }\n\
         function f(b: Box): number { if (b.v !== null) { clear(b); return (b.v ?? 9) + 0; } return 0; }\n\
         function main(): number { return f({ v: 5 }); }",
    );
    assert_eq!(
        narrowed_paths(&typed_ast),
        [(
            "b.v".to_string(),
            Type::Union(vec![Type::Number, Type::Null]),
            Type::Number
        )]
    );
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::NullishCoalesce { .. }))
    );
}

#[test]
fn a_narrowing_the_contract_cannot_tell_is_the_plain_read_and_a_path_reads_through_non_null() {
    // `o.v` is declared `NoInfer<T>` and read as `T`: two types of the
    // checker that are one of the contract's, so no narrowing (INT-030).
    let typed_ast = lowered(
        "function f<T>(o: { v: NoInfer<T> }): T { return o.v; }\n\
         function main(): number { return f<number>({ v: 1 }); }",
    );
    assert_eq!(narrowed_paths(&typed_ast), []);
    // A path through `!` is the path without it, as TypeScript matches
    // references (`isMatchingReference`).
    let typed_ast = lowered(
        "type O = { v: number | null };\n\
         function f(o: O | null): number { if (o!.v !== null) { return o!.v; } return 0; }\n\
         function main(): number { return f({ v: 1 }); }",
    );
    assert_eq!(
        narrowed_paths(&typed_ast),
        [(
            "o.v".to_string(),
            Type::union(vec![Type::Number, Type::Null]),
            Type::Number
        )]
    );
}

#[test]
fn a_literal_key_that_names_a_number_is_its_index_in_a_path() {
    // `t["0"]` and `t[0]` are one reference to TypeScript, and the path's
    // step is the number (INT-030). The read is row
    // `stable-predicate-reference`'s error (PRF-028), lowered all the same.
    let typed_ast = common::lowered_reading_unnarrowed(
        "function f(t: [number | null]): number { if (t[\"0\"] !== null) { return t[\"0\"]; } return 0; }\n\
         function main(): number { return f([1]); }",
        FILE,
        &["t[\"0\"]"],
    );
    assert_eq!(
        narrowed_paths(&typed_ast),
        [(
            "t[0]".to_string(),
            Type::union(vec![Type::Number, Type::Null]),
            Type::Number
        )]
    );
}

#[test]
fn a_new_of_a_value_of_a_union_type_lowers() {
    // The value's own constructor constructs it, through `Object`'s
    // construct signature (CD-015, INT-043; `lowering_value_calls.rs`).
    let messages = messages(
        "function make(c: typeof TextEncoder | typeof TextDecoder): number { const v = new c(); return 0; }\n\
         function main(): number { return make(TextEncoder); }",
    );
    assert!(messages.is_empty(), "{messages:?}");
}

#[test]
fn a_binding_key_is_a_key_of_an_element_or_of_a_property_in_a_path() {
    // `xs[i]` with a key no literal names, a parameter never assigned:
    // TypeScript narrows the element (`isMatchingReference`); the path's
    // step is the key's binding, of an element where the key is a number,
    // of a property where it is a string (INT-030). (A constant of one
    // literal type names its property, `a_constant_key_of_one_literal_type_is_a_paths_property`.)
    // The element's read is row `stable-predicate-reference`'s error
    // (PRF-028), lowered all the same.
    let typed_ast = common::lowered_reading_unnarrowed(
        "function f(xs: (number | null)[], r: Record<string, number | null>, i: number, k: string): number {\n\
         let s = 0;\n\
         if (xs[i] !== null) { s = s + xs[i]; }\n\
         if (r[k] !== null) { s = s + r[k]; }\n\
         return s; }\n\
         function main(): number { return f([1], { a: 2 }, 0, \"a\"); }",
        FILE,
        &["xs[i]"],
    );
    let kinds: Vec<KeyKind> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { path, .. } => match path.chain.as_slice() {
                [PathElem::Key(_, kind)] => Some(*kind),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(kinds, [KeyKind::Element, KeyKind::Property]);
}

#[test]
fn a_type_parameters_value_is_held_as_it_is_and_its_objects_viewed_through_the_bound() {
    // A string may be a value of `T extends Pick<String, "toUpperCase">`
    // (D-234), which the bound's view does not hold: the dispatch holds
    // the value itself, of the type parameter, and views its objects
    // through the bound in their branch (INT-030).
    let typed_ast = lowered(
        "function up<T extends Pick<String, \"toUpperCase\">>(x: T): string { return x.toUpperCase(); }\n\
         function main(): number { return up(\"ab\").length; }",
    );
    let held: Vec<(&TypedExprKind, &Type)> = statements(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::Const {
                name, ty, value, ..
            } if name.name.starts_with("#member_") => Some((&expr(&typed_ast, *value).kind, ty)),
            _ => None,
        })
        .collect();
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(
        matches!(held[0], (TypedExprKind::LocalRef { .. }, Type::TypeVar(_))),
        "{held:?}"
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast {
            target_ty: Type::Refined { .. },
            ..
        }
    )));
}

#[test]
fn a_narrowed_read_decided_by_the_value_is_a_narrowed_read_of_its_dispatch() {
    // `x.length` of a `string | { length: 1 | 2 }` narrowed to `1`: the
    // `Narrowed` around the dispatch, whose held receiver is the path's
    // root (INT-030).
    let typed_ast = lowered(
        "function f(x: string | { length: 1 | 2 }): number { if (x.length === 1) { return x.length + 10; } return 0; }\n\
         function main(): number { return f(\"a\"); }",
    );
    let sources: Vec<&TypedExprKind> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { path, source, .. } if path.render() == "x.length" => {
                Some(&expr(&typed_ast, *source).kind)
            }
            _ => None,
        })
        .collect();
    assert_eq!(sources.len(), 1);
    assert!(matches!(sources[0], TypedExprKind::Sequence { .. }));
}

#[test]
fn a_dispatch_reads_the_scripts_interface_by_name_and_calls_its_function_property() {
    // A string is a value of `HasLength` (D-234; read-only, as `String`'s
    // `length` is, row `readonly-member-view`, O-22, PRF-020): its `length` is
    // `String`'s getter, an object's a field read by name (the script's
    // interface has no getter); a property of the script's interface that
    // holds a function is called as the field's value (INT-030); a method
    // that two built-in objects declare is refused, `typeof` tells no two
    // objects apart (INT-131's test of a value's interface, D-248, D-729).
    let typed_ast = lowered(
        "interface HasLength { readonly length: number }\n\
         interface Holder { f: (n: number) => number }\n\
         function twice(n: number): number { return n * 2; }\n\
         function b(o: HasLength): number { return o.length; }\n\
         function main(): number { const h: Holder = { f: twice }; return b(\"ab\") + h.f(1); }",
    );
    let reads: Vec<String> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InterfacePropertyAccess { iface, name, .. } => {
                Some(format!("{}#{}", iface.as_str(), name.name))
            }
            TypedExprKind::FieldAccess { name, .. } => Some(name.name.clone()),
            _ => None,
        })
        .collect();
    assert!(
        reads.contains(&"submilli:prelude#String#length".to_string()),
        "{reads:?}"
    );
    assert!(reads.contains(&"length".to_string()), "{reads:?}");
    assert!(reads.contains(&"f".to_string()), "{reads:?}");
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::CallClosure { .. }))
    );
    // A call of a member that the objects reach in two ways (two
    // interfaces of the global scope) waits for a run-time test of a
    // value's interface, which the contract lacks (INT-131, D-248, D-729).
    assert_eq!(
        messages(
            "function f(x: string[] | Uint8Array): number { return x.slice(0).length; }\n\
             function main(): number { return f([\"a\"]); }"
        ),
        [not_lowered("the member `x.slice` of a union of types")]
    );
}

#[test]
fn what_int_030_left_of_members_is_lowered_by_its_owner() {
    // A write of the script's interface's method, INT-030's refusal for
    // INT-039 (D-246), is written by name since (`tests/lowering_methods.rs`),
    // and is row `method-slot-write`'s error since PRF-024 (O-192). (A field's function of an optional or a rest parameter binds its
    // arguments since INT-037, `tests/lowering_parameters.rs`.)
    let source = "interface I { m(): number }\n\
             function one(): number { return 1; }\n\
             function main(): number { const i: I = { m: one }; i.m = one; return 0; }";
    assert_eq!(messages(source), [method_write("i.m", "m")], "{source}");
    // A property the checker resolved none of is the pin's TS2339, which
    // a suppression directive does not hide (row `suppression-directives`):
    // the error covers the write, and the directive gets its warning.
    let source = "interface I { m(): number }\n\
             function main(): number { const i: I = { m() { return 1; } };\n  // @ts-ignore\n  i.zz = 3; return 0; }";
    assert_eq!(
        messages(source),
        [
            "Property 'zz' does not exist on type 'I'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
        ],
        "{source}"
    );
}

#[test]
fn a_field_of_an_object_type_a_primitive_is_a_value_of_is_dispatched() {
    // `"abc"` is a value of `{ length: number }` (D-234): the read is a
    // dispatch by the value, the string's `length` through `String`
    // (INT-030).
    let typed_ast = lowered(
        "function a(o: { length: number }): number { return o.length; }\n\
         function main(): number { return a({ length: 1 }); }",
    );
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Sequence { .. }))
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::InterfacePropertyAccess { iface, .. } if iface.as_str().ends_with("#String")
    )));
}

#[test]
fn a_method_of_the_scripts_interface_a_primitive_is_a_value_of_is_dispatched() {
    // `"ab"` is a value of `HasUpper` (D-234): the call is a dispatch, the
    // string's method through `String`, an object's through the
    // interface's vtable (INT-030).
    let typed_ast = lowered(
        "interface HasUpper { toUpperCase(): string }\n\
         function up(o: HasUpper): string { return o.toUpperCase(); }\n\
         function main(): number { return up(\"ab\").length; }",
    );
    let called: Vec<String> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall { iface, .. } => Some(iface.as_str().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        called.iter().any(|iface| iface.ends_with("#String")),
        "{called:?}"
    );
    assert!(
        called.iter().any(|iface| iface.ends_with("#HasUpper")),
        "{called:?}"
    );
}

#[test]
fn a_dispatched_call_holds_its_receiver_then_its_callee_then_its_arguments() {
    // `x.at(i)` of a `string | { at: (i: number) => string }`: the object's
    // field function is held before the argument, as JavaScript reads a
    // callee before the arguments; a group whose method takes fewer
    // parameters than the union's signature is passed the ones it takes
    // (`toString(16)` of a `string | number`: the string's takes none).
    let typed_ast = lowered(
        "function f(x: string | { at: (i: number) => string }, i: number): string | undefined { return x.at(i); }\n\
         function hex(x: string | number): string { return x.toString(16); }\n\
         function main(): number { return 0; }",
    );
    let held: Vec<String> = statements(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::Const { name, .. } => Some(
                name.name
                    .trim_start_matches('#')
                    .split('_')
                    .next()
                    .unwrap_or_default()
                    .to_string(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(held, ["member", "callee", "argument", "member", "argument"]);
    let string_calls: Vec<usize> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall { iface, args, .. }
                if iface.as_str().ends_with("#String") =>
            {
                Some(args.len())
            }
            _ => None,
        })
        .collect();
    assert_eq!(string_calls, [0], "{string_calls:?}");
}

#[test]
fn an_enum_members_key_type_parameters_in_groups_and_extra_arguments_lower() {
    // `o[E.A]` narrowed: the step is the member's name (TypeScript's
    // accessed property name).
    let typed_ast = lowered(
        "enum E { A = \"a\" }\n\
         type O = { a?: number };\n\
         function f(o: O): number { if (o[E.A] !== undefined) { return o[E.A] + 1; } return -1; }\n\
         function main(): number { return f({ a: 1 }); }",
    );
    assert_eq!(
        narrowed_paths(&typed_ast),
        [(
            "o.a".to_string(),
            Type::union(vec![Type::Number, Type::Undefined]),
            Type::Number
        )]
    );
    // A type parameter in a union is viewed through its bound, as a member
    // is read through a bound.
    let typed_ast = lowered(
        "function joined<T extends string[]>(x: T | number): string { return x.toString(); }\n\
         function main(): number { return 0; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast { target_ty: Type::Refined { original, .. }, .. }
            if matches!(**original, Type::TypeVar(_))
    )));
    // A field's function taking fewer parameters than the union's
    // signature: the extra argument is held, not passed.
    let typed_ast = lowered(
        "function radix(x: number | { toString: () => string }): string { return x.toString(16); }\n\
         function main(): number { return 0; }",
    );
    let closure_args: Vec<usize> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::CallClosure { args, .. } => Some(args.len()),
            _ => None,
        })
        .collect();
    assert_eq!(closure_args, [0]);
}

#[test]
fn a_type_parameters_value_read_through_no_bare_name_is_viewed_as_each_group() {
    // `(x).length` of `T extends string | string[]`: the checker keeps `T`
    // for the parenthesized read, whose values the dispatch views as
    // refinements of `T` to each group's types (INT-030).
    let typed_ast = lowered(
        "function a<T extends string | string[]>(x: T): number { return (x).length; }\n\
         function main(): number { return a(\"ab\"); }",
    );
    let refined: Vec<&Type> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { original, ty },
                ..
            } if matches!(**original, Type::TypeVar(_)) => Some(&**ty),
            _ => None,
        })
        .collect();
    assert!(refined.contains(&&Type::String), "{refined:?}");
    assert!(
        refined.contains(&&Type::Array(Box::new(Type::String))),
        "{refined:?}"
    );
}

#[test]
fn a_constant_key_of_one_literal_type_is_a_paths_property() {
    // `o[K]` with `const K = "a"`: the flow walk matches it to `o.a`, so
    // its path's step is the property, not a binding (INT-030).
    let typed_ast = lowered(
        "const K = \"a\";\n\
         function f(o: { a?: number }): number {\n\
         if (o[K] !== undefined) { return o[K] + 1; }\n\
         return -1; }\n\
         function main(): number { return f({ a: 1 }); }",
    );
    let paths = narrowed_paths(&typed_ast);
    assert!(
        paths
            .iter()
            .any(|(path, _, ty)| path == "o.a" && *ty == Type::Number),
        "{paths:?}"
    );
}

#[test]
fn a_type_parameters_value_and_a_tuples_length_in_a_union_read_through_their_primitive_and_array() {
    // `x.indexOf` of `T extends string | string[]` read by the bound's tag
    // through `String`'s, and a tuple's `length` in a union through
    // `Array`'s getter (INT-030).
    let typed_ast = lowered(
        "function find<T extends string>(x: T | string[]): number { return x.indexOf(\"a\"); }\n\
         function wide(t: [number, number] | string[]): number { return t.length; }\n\
         function main(): number { return find(\"ba\") + wide([1, 2]); }",
    );
    let mut members: Vec<String> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InterfacePropertyAccess { iface, name, .. } => {
                Some(format!("{}#{}", iface.as_str(), name.name))
            }
            TypedExprKind::MethodCall { iface, member, .. } => {
                Some(format!("{}#{member:?}", iface.as_str()))
            }
            _ => None,
        })
        .collect();
    members.sort();
    assert!(
        members
            .iter()
            .any(|m| m.contains("String") && m.contains("indexOf")),
        "{members:?}"
    );
    // `find` dispatches on the tag (a string or an object); `wide`'s
    // values are all objects of one reading, `Array`'s `length`.
    let tests = expressions(&typed_ast)
        .iter()
        .filter(|e| matches!(e.kind, TypedExprKind::Ternary { .. }))
        .count();
    assert_eq!(tests, 1, "{members:?}");
    assert!(
        members
            .iter()
            .all(|m| !m.contains("length") || m == "submilli:prelude#Array#length"),
        "{members:?}"
    );
    assert!(
        members.iter().any(|m| m == "submilli:prelude#Array#length"),
        "{members:?}"
    );
}

#[test]
fn a_dispatch_views_only_the_values_each_branch_reads() {
    // `x.at(i)` of a `string | { at: (i: number) => string }`: the held
    // callee reads the object's field alone (the string's branch gives
    // `undefined`, and views nothing), the call views the string for its
    // method alone (the object's branch calls the held function); no view
    // is left out of the tree (INT-030).
    let casts = |source: &str| -> Vec<Type> {
        let typed_ast = lowered(source);
        expressions(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::Cast { target_ty, .. } => Some(target_ty.clone()),
                _ => None,
            })
            .collect()
    };
    let field_call = casts(
        "function f(x: string | { at: (i: number) => string }, i: number): string | undefined { return x.at(i); }\n\
         function main(): number { return 0; }",
    );
    assert_eq!(field_call.len(), 2, "{field_call:?}");
    assert!(
        matches!(field_call[0], Type::Object { .. }),
        "{field_call:?}"
    );
    assert_eq!(field_call[1], Type::String);
    // A type parameter's value of a primitive's tag is viewed as itself,
    // refined to the primitive: it stays the parameter's (INT-030).
    let parameter = casts(
        "function find<T extends string>(x: T | string[]): number { return x.indexOf(\"a\"); }\n\
         function main(): number { return 0; }",
    );
    assert_eq!(
        parameter,
        [
            Type::Refined {
                original: Box::new(Type::TypeVar("T".to_string())),
                ty: Box::new(Type::String),
            },
            Type::Array(Box::new(Type::String)),
        ]
    );
}

#[test]
fn a_dispatch_views_a_recursive_aliass_value_as_the_aliass_body_writes_it() {
    // `t.length` of `type T = string | T[]`: the array's group is `T[]` as
    // `T`'s body writes it, with the reference to `T` at its back-edge, a
    // type the held receiver holds (INT-030, review round 3).
    let typed_ast = lowered(
        "type T = string | T[];\n\
         function f(t: T): number { return t.length; }\n\
         function main(): number { return f(\"ab\"); }",
    );
    let views: Vec<Type> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast { target_ty, .. } => Some(target_ty.clone()),
            _ => None,
        })
        .collect();
    assert!(
        views.iter().any(|view| matches!(
            view,
            Type::Array(element) if matches!(&**element, Type::AliasRef { name, .. } if name == "T")
        )),
        "{views:?}"
    );
}

#[test]
fn a_member_is_read_by_name_only_of_a_value_that_holds_it_by_name() {
    // The plain read and a dispatch's group ask one question
    // (`reads_by_name`, INT-030, review round 4): an object type's, the
    // script's interface's, an intersection's object part's property is
    // read by name; a function's is the prelude's `Function`'s (INT-053),
    // read by its getter; a class instance's is read by name (INT-024);
    // a brand's required member is `undefined` (row `brand-member`,
    // O-135), a type error where its stated type is needed.
    let typed_ast = lowered(
        "function f(x: string[] & { extra: number }): number { return x.extra; }\n\
         function main(): number { return 0; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::FieldAccess { name, .. } if name.name == "extra"
    )));
    for source in [
        "function f(x: () => number): number { return x.length; }\nfunction main(): number { return 0; }",
        // A union that holds a function: each group reads its own.
        "function f(x: string | (() => number)): number { return x.length; }\nfunction main(): number { return f(\"abc\"); }",
    ] {
        let typed_ast = lowered(source);
        assert!(
            expressions(&typed_ast).iter().any(|e| matches!(
                &e.kind,
                TypedExprKind::InterfacePropertyAccess { iface, name, .. }
                    if *iface == submilli_front_end::mangle::prelude("Function") && name.name == "length"
            )),
            "{source}"
        );
    }
    let source = "type Brand = string & { __brand: \"id\" };\nfunction f(b: Brand): string { return b.__brand; }\nfunction main(): number { return 0; }";
    assert_eq!(
        messages(source),
        ["Type 'undefined' is not assignable to type 'string'."],
        "{source}"
    );
    // A union that holds a class's instance beside other values: the
    // class's by `instanceof`, the objects' by name (INT-065).
    let typed_ast = lowered(
        "function r(o: Error | { message: string }): string { return o.message; }\n\
         function main(): number { return 0; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::InstanceOf { class: Type::ClassRef { name, .. }, .. } if name == "Error"
    )));
}

#[test]
fn a_narrowed_path_whose_root_was_refused_reports_the_roots_error_alone() {
    // The root's declaration's error is the one: the narrowing of `o.v`,
    // which has no path where `o` has no binding, adds none (INT-030,
    // review round 4). (An element's is row `stable-predicate-reference`'s
    // error beside it, PRF-028.)
    for (source, reads) in [
        (
            "type O = { v: number | null };\nfunction main(): number {\n  const o: O = { v: (({ get v() { return \"b\"; } }).v) === \"b\" ? 1 : null };\n  if (o.v !== null) { return o.v; }\n  return 9;\n}\n",
            &[][..],
        ),
        (
            "function main(): number {\n  const t: [number | null] = [(({ get v() { return \"a\"; } }).v) === \"a\" ? 1 : null];\n  if (t[0] !== null) { return t[0]; }\n  return 9;\n}\n",
            &["t[0]"][..],
        ),
    ] {
        let (_, others) = common::typecheck_reading_unnarrowed(source, FILE, reads);
        let others: Vec<String> = others.into_iter().map(|d| d.message).collect();
        assert_eq!(others, [not_lowered("a `GetAccessor`")], "{source}");
    }
}

#[test]
fn a_literal_key_reads_a_member_as_its_property_access_does() {
    // `x["v"]` of a union and `x["extra"]` of an intersection are read
    // as `x.v` and `x.extra` are (INT-030, review round 5); an element by
    // a key that is no literal of a union or an intersection is INT-031's
    // (`lowering_keys`).
    for source in [
        "type X = { v: number; k: \"a\" } | { v: string; k: \"b\" };\nfunction f(x: X): number { const v = x[\"v\"]; return typeof v === \"number\" ? v : v.length; }\nfunction main(): number { return f({ v: 4, k: \"a\" }); }",
        "interface I { v: number; i: number }\ninterface J { v: number; j: string }\nfunction f(x: I | J): number { return x[\"v\"] + x.v; }\nfunction main(): number { return f({ v: 4, i: 1 }); }",
        "function f(x: string[] & { extra: number }): number { x.extra = 2; return x[\"extra\"] + x.extra; }\nfunction main(): number { return 0; }",
        // A `Record`'s member by its index signature beside an object
        // type's field: both objects read it by name on the union (round 8).
        "function r(x: Record<string, number> | { v: number }): number { return x[\"v\"] + x.v; }\nfunction main(): number { return 0; }",
    ] {
        assert_eq!(messages(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn an_element_narrowed_by_a_key_of_a_union_of_literals_is_a_narrowed_read() {
    // `o[k]` with `k: "a" | "b"`: the walk narrows each property the key
    // names inside the indexed access; the plain read is the receiver
    // indexed by the key, unnarrowed (`getIndexedAccessType`), and the
    // path's step is the key's binding, of an element where the key is a
    // union of numbers (INT-030, review round 5). (`t`'s two keys are row
    // `generic-limits`' error, PRF-021, D-935.)
    let typed_ast = lowered_with_tuple_keys(
        "type O = { a: number | null; b: number | null };\n\
         function f(o: O, k: \"a\" | \"b\"): number { if (o[k] !== null) return o[k] + 1; return 0; }\n\
         function t(x: [number | null, number | null], i: 0 | 1): number { if (x[i] !== null) return x[i] + 1; return 0; }\n\
         function main(): number { return f({ a: null, b: 4 }, \"b\") + t([null, 4], 1); }",
        &["i", "i"],
    );
    let paths: Vec<(KeyKind, Type, Type)> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { path, source, .. } => match path.chain.as_slice() {
                [PathElem::Key(_, kind)] => {
                    Some((*kind, expr(&typed_ast, *source).ty.clone(), e.ty.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    let declared = Type::union(vec![Type::Number, Type::Null]);
    assert_eq!(
        paths,
        [
            (KeyKind::Property, declared.clone(), Type::Number),
            (KeyKind::Element, declared, Type::Number),
        ]
    );
}

#[test]
fn a_field_a_primitive_value_reads_as_a_method_is_lowered_where_it_is_tested() {
    // A number is a value of `HasFixed` (D-234), whose `toFixed` it reads
    // off its prototype, as a method: read as a value, only tested, it is
    // the function that throws if called (INT-052), and the objects' field
    // is read by name; where its value is kept, the read is refused as a
    // method read as a value, not read as the objects' field (INT-030,
    // review round 6). (The fields are read-only: a writable one relates
    // invariantly to the prototype's method, row
    // `writable-member-invariance`, O-21, PRF-020.)
    for (source, construct) in [
        (
            "interface HasFixed { readonly toFixed: (d: number) => string }\nfunction f(h: HasFixed): number { return typeof h.toFixed === \"function\" ? 1 : 0; }\nfunction main(): number { return f(1.5); }",
            "the method `h.toFixed` read as a value",
        ),
        (
            "function f(h: { readonly toFixed: (d: number) => string }): number { return typeof h.toFixed === \"function\" ? 1 : 0; }\nfunction main(): number { return f(1.5); }",
            "the method `h.toFixed` read as a value",
        ),
        (
            "interface HasAt { readonly at: (i: number) => string | undefined }\nfunction f(h: HasAt): number { return typeof h[\"at\"] === \"function\" ? 1 : 0; }\nfunction main(): number { return f(\"abc\"); }",
            "the method `h[\"at\"]` read as a value",
        ),
        (
            "function f(h: { readonly toFixed: (d: number) => string } & { k?: number }): number { return typeof h.toFixed === \"function\" ? 1 : 0; }\nfunction main(): number { return f(1.5); }",
            "the method `h.toFixed` read as a value",
        ),
    ] {
        assert_eq!(messages(source), Vec::<String>::new(), "{source}");
        // Kept: `const g = h.toFixed`.
        let kept = source.replacen("return typeof ", "const g = ", 1).replacen(
            " === \"function\" ? 1 : 0;",
            "; return 0;",
            1,
        );
        assert_eq!(messages(&kept), [not_lowered(construct)], "{kept}");
    }
}

#[test]
fn a_constant_keys_step_is_the_name_typescript_gives_it() {
    // `tryGetNameFromEntityNameExpression`: a constant's literal from its
    // annotation, or from its initializer where it is declared before the
    // key (`const k: string = "a"` names `a`; a use in a function is after
    // the top level's declarations, `isBlockScopedNameDeclaredBeforeUse`)
    // (INT-030, review round 6).
    let typed_ast = lowered(
        "function main(): number {\n\
         const k: string = \"a\";\n\
         const o: Record<string, number | undefined> = { a: 1 };\n\
         if (o.a !== undefined) { return o[k]! + 1; }\n\
         return 2; }",
    );
    let paths = narrowed_paths(&typed_ast);
    assert!(paths.iter().any(|(path, _, _)| path == "o.a"), "{paths:?}");
    assert!(
        !paths.iter().any(|(path, _, _)| path.contains("[k]")),
        "{paths:?}"
    );
    let typed_ast = lowered(
        "function f(o: { a: number | undefined }): number {\n\
         if (o[K] !== undefined) { return o[K] + 1; }\n\
         return 0; }\n\
         const K = \"a\";\n\
         function main(): number { return f({ a: 1 }); }",
    );
    let paths = narrowed_paths(&typed_ast);
    assert!(paths.iter().any(|(path, _, _)| path == "o.a"), "{paths:?}");
}

#[test]
fn a_primitive_that_has_no_such_property_reads_undefined() {
    // A string is a value of `{ foo?: number; length: number }` (D-234),
    // and has no `foo`: its group gives `undefined`, viewing nothing; the
    // objects' read the field by name (INT-030, review round 7). A union of
    // function types in a field is called as INT-042 calls it.
    let typed_ast = lowered(
        "type W = { foo?: number; length: number };\n\
         function f(w: W): number { const v = w.foo; return v === undefined ? w.length : v; }\n\
         function main(): number { return f({ length: 2 }); }",
    );
    let kinds: Vec<&TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .map(|e| &e.kind)
        .collect();
    assert!(
        kinds
            .iter()
            .any(|k| matches!(k, TypedExprKind::Ternary { .. }))
    );
    assert!(kinds.iter().any(|k| matches!(k, TypedExprKind::Undefined)));
    assert!(
        kinds
            .iter()
            .any(|k| matches!(k, TypedExprKind::FieldAccess { name, .. } if name.name == "foo"))
    );
    // `w.foo` views the objects only; `w.length`, which the string has,
    // views both groups.
    let views = kinds
        .iter()
        .filter(|k| matches!(k, TypedExprKind::Cast { check: None, .. }))
        .count();
    assert_eq!(views, 3);
    // The objects' union of function types is called through its union
    // signature (INT-042, `lowering_value_calls.rs`).
    lowered(
        "type O = { toUpperCase: (() => string) | (() => number) };\nfunction f(x: string | O): string | number { return x.toUpperCase(); }\nfunction main(): number { return 0; }",
    );
}

#[test]
fn a_member_no_property_declares_is_read_through_the_values_index_signature() {
    // As the checker reads it (`getApplicableIndexInfoForName`, INT-030,
    // review round 8): a `Record`'s by name, a string's at an array index
    // as its element, and a primitive with neither reads `undefined`.
    let typed_ast = lowered(
        "function f(x: string | { 0?: string; length: number }): string | undefined { return x[0]; }\n\
         function main(): number { return 0; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::IndexAccess { index, .. }
            if matches!(expr(&typed_ast, *index).kind, TypedExprKind::Number(n) if n == 0.0)
    )));
    let typed_ast = lowered(
        "type W = { Infinity?: number; length: number };\n\
         function f(w: W): number { return w.Infinity ?? w.length; }\n\
         function main(): number { return 0; }",
    );
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Undefined))
    );
    for source in [
        "function f(x: Record<string, number> | Record<string, string>): number | string { return x.v; }\nfunction main(): number { return 0; }",
        "type S = { [k: string]: number };\nfunction f(x: S | { [k: string]: string }): number | string { return x[\"v\"]; }\nfunction main(): number { return 0; }",
        "interface I { [k: string]: number }\nfunction f(x: I | { v: number }): number { return x.v; }\nfunction main(): number { return 0; }",
    ] {
        assert_eq!(messages(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_member_read_or_called_through_an_index_signature_has_the_index_signatures_type() {
    // A group that reads the member through its values' index signature
    // has the signature's type (`member_type_of`), beside a string's own;
    // a call of a `Record`'s member is the field's function's; a
    // tuple-bound type parameter's `length` is `Array`'s; a literal key an
    // index signature reads is written by name (INT-030, review round 9).
    // (The union's write is row `union-member-write`'s error, PRF-021,
    // D-935.)
    for (source, expected) in [
        (
            "function f(x: Record<string, number> | string): number { return x.length + x[\"length\"]; }\nfunction main(): number { return 0; }",
            vec![],
        ),
        (
            "function f(x: Record<string, () => string> | string): string { return x.toUpperCase(); }\nfunction main(): number { return 0; }",
            vec![],
        ),
        (
            "function f(r: Record<string, () => number>): number { return r.k(); }\nfunction main(): number { return 0; }",
            vec![],
        ),
        (
            "interface I { [k: string]: () => number }\nfunction f(r: I): number { return r.k(); }\nfunction main(): number { return 0; }",
            vec![],
        ),
        (
            "function f<T extends [number, number]>(x: T): number { return x.length; }\nfunction g<T extends [number, number]>(x: T | string): number { return x.length; }\nfunction main(): number { return 0; }",
            vec![],
        ),
        (
            "type S = { [k: string]: number };\nfunction f(x: Record<string, number> | S): number { x[\"v\"] = 1; return x[\"v\"]; }\nfunction main(): number { return 0; }",
            vec![union_write("x[\"v\"]", "Record<string, number> | S")],
        ),
    ] {
        assert_eq!(messages(source), expected, "{source}");
    }
    // A `new` of a class whose declaration is refused is that error's.
    assert_eq!(
        messages(
            "class C extends Error { [k: string]: unknown; }\nfunction f(): number { const c = new C(); return 0; }\nfunction main(): number { return 0; }"
        ),
        [not_lowered("an index signature of the class `C`")]
    );
}

#[test]
fn an_erroneous_receiver_of_a_dispatch_or_key_of_an_in_is_its_errors_alone() {
    // A call that matched no signature is a placeholder (INT-026): a
    // dispatch on it, and an `in` by it, are covered by its error, with no
    // error of the lowering's own (INT-030, review round 10).
    for source in [
        "function pick(n: number): string | string[] { return \"a\"; }\nfunction f(): number { return pick(\"x\").length; }\nfunction main(): number { return 0; }",
        "function pick(n: number): string | string[] { return \"a\"; }\nfunction f(): number { return pick(\"x\").indexOf(\"a\"); }\nfunction main(): number { return 0; }",
        "function pick(n: number): string { return \"a\"; }\nfunction f(): boolean { return pick(\"x\") in { a: 1 }; }\nfunction main(): number { return 0; }",
    ] {
        let found = messages(source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(
            found[0].starts_with("Argument of type"),
            "{source}: {found:?}"
        );
    }
}

#[test]
fn a_narrowed_element_decided_by_the_value_is_its_numbers_field() {
    // `x[0]` of `string | { 0: string | null }`, narrowed: the dispatch's
    // objects read the field `0`, the step a number's (INT-030, review
    // round 10).
    for source in [
        "function f(x: string | { 0: string | null }): number { if (x[0] !== null) return x[0].length; return -1; }\nfunction main(): number { return 0; }",
        "function g(x: string | { \"1\": string | null }): number { if (x[\"1\"] !== null) return x[\"1\"].length; return -1; }\nfunction main(): number { return 0; }",
        "type W = { 0?: string; length: number };\nfunction h(x: W): number { if (x[0] !== undefined) { return x[0].length; } return -1; }\nfunction main(): number { return 0; }",
    ] {
        assert_eq!(messages(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_member_every_value_has_is_written_by_name_on_a_union_that_holds_a_primitive() {
    // As on a value of `{}` (INT-030, review round 11): `toString` is
    // `Object`'s, which every value has; a primitive's write throws in
    // strict mode, as JavaScript's does. (Each write is row
    // `union-member-write`'s error, PRF-021, D-935, and row
    // `method-slot-write`'s, O-192, PRF-024.)
    for (source, target) in [
        (
            "function custom(): string { return \"c\"; }\nfunction w(x: string | { a: number }): number { x.toString = custom; return 0; }\nfunction main(): number { return 0; }",
            "x.toString",
        ),
        (
            "function custom(): string { return \"c\"; }\nfunction k(x: string | { a: number }): number { x[\"toString\"] = custom; return 0; }\nfunction main(): number { return 0; }",
            "x[\"toString\"]",
        ),
    ] {
        assert_eq!(
            messages(source),
            [
                union_write(target, "string | { a: number; }"),
                method_write(target, "toString")
            ],
            "{source}"
        );
    }
}

#[test]
fn an_enums_group_is_viewed_as_its_primitives_tag() {
    // A number enum's values are numbers to `typeof`: their group's view
    // is under the number's test (INT-030, review round 11).
    for source in [
        "enum E { A, B }\nfunction f(x: E | string[]): string { return x.toString(); }\nfunction main(): number { return 0; }",
        "enum S { A = \"a\" }\nfunction g(x: S | number[]): number { return x.length; }\nfunction main(): number { return 0; }",
    ] {
        assert_eq!(messages(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_resolved_member_is_written_by_name_on_any_receiver() {
    // As JavaScript writes any value's property (INT-030, review round
    // 12): on a primitive, a branded primitive and a type parameter's
    // value too (a primitive's write throws in strict mode), and on a
    // union that holds one; a method of an interface the script declares
    // too, in either order of a union (INT-039; D-246 refused it until
    // then). (The brand's write is row `branded-primitive-object-view`'s
    // error, STC0076, and each union's row `union-member-write`'s, STC0075;
    // PRF-021, D-935; each write of a method, every one here, row
    // `method-slot-write`'s, STC0078, after them; O-192, PRF-024.)
    let brand_write = "'s.toString' writes a member of a value of the branded type 'string & { __brand: \"id\"; }', whose values are primitives with no such member; a write through a brand is excluded from this language profile.";
    for (source, expected) in [
        (
            "function c(): string { return \"c\"; }\nfunction w(s: string): number { s.toString = c; return 0; }\nfunction main(): number { return 0; }",
            vec![method_write("s.toString", "toString")],
        ),
        (
            "function c(): string { return \"c\"; }\nfunction w(s: string & { __brand: \"id\" }): number { s.toString = c; return 0; }\nfunction main(): number { return 0; }",
            vec![
                brand_write.to_string(),
                method_write("s.toString", "toString"),
            ],
        ),
        (
            "function c(): string { return \"c\"; }\nfunction w<T extends string>(s: T): number { s.toString = c; return 0; }\nfunction main(): number { return 0; }",
            vec![method_write("s.toString", "toString")],
        ),
        (
            "function c(): string { return \"c\"; }\nfunction w(x: number | { toFixed(): string }): number { x.toFixed = c; x[\"toFixed\"] = c; return 0; }\nfunction main(): number { return 0; }",
            vec![
                union_write("x.toFixed", "number | { toFixed(): string; }"),
                method_write("x.toFixed", "toFixed"),
                union_write("x[\"toFixed\"]", "number | { toFixed(): string; }"),
                method_write("x[\"toFixed\"]", "toFixed"),
            ],
        ),
        (
            "interface I { toString(): string; v: number }\nfunction c(): string { return \"c\"; }\nfunction w(x: I | string): number { x.toString = c; return 0; }\nfunction main(): number { return 0; }",
            vec![
                union_write("x.toString", "string | I"),
                method_write("x.toString", "toString"),
            ],
        ),
        (
            "interface I { toString(): string; v: number }\nfunction c(): string { return \"c\"; }\nfunction w(x: string | I): number { x.toString = c; return 0; }\nfunction main(): number { return 0; }",
            vec![
                union_write("x.toString", "string | I"),
                method_write("x.toString", "toString"),
            ],
        ),
    ] {
        assert_eq!(messages(source), expected, "{source}");
    }
}

#[test]
fn an_enum_members_key_is_the_element_it_reads() {
    // `t[Ix.Zero]` of an enum with no initializer: TypeScript matches the
    // reference by the member's name, and the read is of the element `0`,
    // the path's step (INT-030, review round 12). (Each key is row
    // `generic-limits`' error, PRF-021, D-935.)
    let typed_ast = lowered_with_tuple_keys(
        "enum Ix { Zero, One }\n\
         function f(t: [number | null, string]): number { if (t[Ix.Zero] !== null) return t[Ix.Zero] + 1; return -1; }\n\
         function main(): number { return 0; }",
        &["Ix.Zero", "Ix.Zero"],
    );
    let steps: Vec<PathElem> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { path, .. } => path.chain.first().cloned(),
            _ => None,
        })
        .collect();
    assert!(
        steps.iter().all(|step| matches!(
            step,
            PathElem::Index(submilli_front_end::narrowing::LiteralValue::Number(n)) if n.0 == 0.0
        )) && !steps.is_empty(),
        "{steps:?}"
    );
}

#[test]
fn a_parenthesized_literal_key_names_its_member_as_a_literal_does() {
    // A parenthesized literal names the member `m["size"]` names, read or
    // written; the script interface's field in an intersection with a
    // built-in part is read by name (INT-030, review round 13).
    for source in [
        "function f(m: Map<string, number>, s: Set<string>): number { return m[(\"size\")] + s[(\"size\")]; }\nfunction main(): number { return 0; }",
        "function f(u: Uint8Array, s: string, xs: number[]): number { return u[(\"length\")] + s[(\"length\")] + xs[(0)]; }\nfunction main(): number { return 0; }",
        "function w(xs: number[]): number { xs[(\"length\")] = 1; return xs.length; }\nfunction main(): number { return 0; }",
        "interface I { a: number }\nfunction f(x: string[] & I): number { return x.a + x[\"a\"]; }\nfunction main(): number { return 0; }",
    ] {
        assert_eq!(messages(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_key_that_is_a_name_is_evaluated_after_its_receiver() {
    // A key that is an entity name of one literal type (`o[K]`) is a read,
    // which throws `ReferenceError` before the constant's initialization:
    // where the member is an element by name (an object type's, the
    // script interface's) the key is evaluated after the receiver, the
    // element read by it (fix check of round 13).
    let typed_ast = lowered(
        "interface I { a: number }\n\
         function g(o: { a: number }, i: I): number { o[K] = 2; return o[K] + i[K]; }\n\
         const K = \"a\";\n\
         function main(): number { return 0; }",
    );
    let kinds: Vec<&TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .map(|e| &e.kind)
        .collect();
    assert_eq!(
        kinds
            .iter()
            .filter(|k| matches!(k, TypedExprKind::IndexAccess { .. }))
            .count(),
        2
    );
    assert!(!kinds.iter().any(|k| matches!(
        k,
        TypedExprKind::FieldAccess { name, .. } if name.name == "a"
    )));
    // Where the member is read or written by name, the receiver is held
    // while the key runs (INT-031, `lowering_keys`).
}

#[test]
fn a_match_arrays_element_at_an_index_is_its_element() {
    // `m[0]` of a `RegExpMatchArray`, which declares a property `0`, is
    // the element (`IndexAccess`), as the plain element read reads it, by a
    // literal, a parenthesized literal and a constant (INT-030, review
    // round 13).
    let typed_ast = lowered(
        "const N0 = 0;\n\
         function f(m: RegExpMatchArray): boolean { return m[0] === m[(0)] && m[N0] === \"a\"; }\n\
         function main(): number { return 0; }",
    );
    let kinds: Vec<&TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .map(|e| &e.kind)
        .collect();
    assert_eq!(
        kinds
            .iter()
            .filter(|k| matches!(k, TypedExprKind::IndexAccess { .. }))
            .count(),
        3
    );
    assert!(!kinds.iter().any(|k| matches!(
        k,
        TypedExprKind::InterfacePropertyAccess { name, .. } if name.name == "0"
    )));
}

#[test]
fn a_method_a_script_interface_inherits_from_a_class_read_by_key_is_the_interfaces_member() {
    // Only a field or an accessor the interface inherits from a class is
    // the object's own field by key (INT-123): a method it inherits is the
    // interface's member, `i["m"]()` the call `i.m()` is, and `typeof
    // i["m"]` the function its object holds, by name (D-515).
    let class =
        "class C { m(): number { return 1; } x = 1; }\ninterface I extends C { tag: number }\n";
    let call = |t: &TypedAst| {
        expressions(t)
            .iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::MethodCall {
                    iface,
                    member: Member::Named(name),
                    ..
                } => Some((iface.as_str().to_string(), name.name.clone())),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let by_key = lowered(&format!(
        "{class}function f(i: I): number {{ return i[\"m\"](); }}\nfunction main(): number {{ return 0; }}"
    ));
    let by_name = lowered(&format!(
        "{class}function f(i: I): number {{ return i.m(); }}\nfunction main(): number {{ return 0; }}"
    ));
    assert_eq!(call(&by_key), call(&by_name));
    assert_eq!(call(&by_key), [("main#I".to_string(), "m".to_string())]);
    let tested = lowered(&format!(
        "{class}function f(i: I): string {{ return typeof i[\"m\"]; }}\nfunction main(): number {{ return 0; }}"
    ));
    assert!(expressions(&tested).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::FieldAccess { name, .. } if name.name == "m"
    )));
}
