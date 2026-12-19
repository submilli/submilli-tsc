//! Members and keys left of the full lowering (INT-096, D-587, D-588),
//! through the API: an element of a union of a class's instance and a
//! typed array or an array by a numeric name, read and in a pattern
//! (I-479); a constant of a name of the global scope by a key, in
//! parentheses and after commas (I-407); a member of a generic element
//! whose constraint is an object type literal or a tuple (I-405); a write
//! by a type parameter's key of one name, and that key's read under a const
//! assertion (I-470); and `Object`'s member of a union of objects whose
//! members differ from `Object`'s, or beside a built-in's value (I-470):
//! each new condition's positive and negative program, the forms in
//! programs with errors (INT-026) and a bound. The parity crate runs such
//! trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/798_*` to `800_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmt, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, StmtId, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935)
/// and must lower with no other diagnostic (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Each diagnostic's message of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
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

fn stmts(typed_ast: &TypedAst) -> Vec<&TypedStmt> {
    (0..typed_ast.stmts_len())
        .map(|index| {
            typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

/// The constant indexes `typed_ast` reads elements at.
fn constant_indexes(typed_ast: &TypedAst) -> Vec<f64> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::IndexAccess { index, .. } => {
                match &typed_ast.try_expr(*index).unwrap().kind {
                    TypedExprKind::Number(number) => Some(*number),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

/// The names `typed_ast` reads fields by.
fn field_names(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::FieldAccess { name, .. } => Some(name.name.clone()),
            _ => None,
        })
        .collect()
}

/// The interfaces' constants `typed_ast` reads, by name.
fn constants(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::InterfacePropertyAccess { iface, name, .. } => {
                Some(format!("{}.{}", iface.as_str(), name.name))
            }
            _ => None,
        })
        .collect()
}

/// Whether `typed_ast` calls `Object`'s method.
fn calls_object_method(typed_ast: &TypedAst) -> bool {
    exprs(typed_ast).into_iter().any(|expr| {
        matches!(
            &expr.kind,
            TypedExprKind::MethodCall { iface, .. } if iface.as_str() == "submilli:prelude#Object"
        )
    })
}

const CLASSES: &str =
    "class A {\n  0 = 1;\n  \"-1\" = 4;\n}\nclass B {\n  1.5 = 2;\n  4294967295 = 3;\n}\n";

#[test]
fn a_numeric_name_of_a_union_with_a_value_read_by_index_is_its_element() {
    // (I-479.) A typed array's element, and an array's at a number that is
    // no array index, by index as their plain reads (`dispatch`'
    // `Reading::Element`, `elements::numeric_name_value`).
    for (function, index) in [
        (
            "function f(u: A | Uint8Array): number {\n  return u[0];\n}\n",
            0.0,
        ),
        (
            "function f(u: B | number[]): number {\n  return u[1.5];\n}\n",
            1.5,
        ),
        (
            "function f(u: B | number[]): number {\n  return u[4294967295];\n}\n",
            4_294_967_295.0,
        ),
        (
            "function f(u: A | number[]): number {\n  return u[-1];\n}\n",
            -1.0,
        ),
        (
            "function f(u: A | Uint8Array | undefined): number | undefined {\n  return u?.[0];\n}\n",
            0.0,
        ),
    ] {
        let source = format!("{CLASSES}{function}");
        let typed_ast = lowered(&source);
        assert_eq!(constant_indexes(&typed_ast), [index], "{source}");
    }
    // A value read by name keeps its field (an object type's index
    // signature, a class's member).
    let source = format!(
        "{CLASSES}function f(u: A | {{ [n: number]: number }}): number {{\n  return u[0];\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert!(constant_indexes(&typed_ast).is_empty(), "{source}");
    assert!(
        field_names(&typed_ast).contains(&"0".to_string()),
        "{source}"
    );
}

#[test]
fn a_typed_arrays_element_is_no_group_with_an_arrays() {
    // (Round 1.) An array's and a typed array's elements beside a class's
    // instance: two readings (`Reading::Element`'s `bytes`), never one
    // group whose union view reads no element; read, written, through
    // `?.` and in patterns, as the base read them by name. (PRF-021,
    // D-935: each write through the union is row `union-member-write`'s
    // error, listed beside its function.)
    for (function, writes) in [
        (
            "function f(u: A | number[] | Uint8Array): number {\n  return u[0];\n}\n",
            &[][..],
        ),
        (
            "function f(u: A | number[] | Uint8Array): number {\n  u[0] = 4;\n  return 0;\n}\n",
            &["u[0]"][..],
        ),
        (
            "function f(u: A | number[] | Uint8Array): number {\n  u[0] += 4;\n  return 0;\n}\n",
            &["u[0]"][..],
        ),
        (
            "function f(u: A | number[] | Uint8Array | undefined): number | undefined {\n  return u?.[0];\n}\n",
            &[][..],
        ),
        (
            "function f(u: A | number[] | Uint8Array): number {\n  const { 0: z } = u;\n  return z;\n}\n",
            &[][..],
        ),
        (
            "function f(u: A | number[] | Uint8Array): number {\n  const { 0: z = 9 } = u;\n  return z;\n}\n",
            &[][..],
        ),
    ] {
        lowered_writing(&format!("{CLASSES}{function}"), writes);
    }
}

#[test]
fn a_defaulted_numeric_name_that_is_no_index_is_undefined_beside_a_class() {
    // (Round 1.) `element_at` gives `undefined` at a numeric name that is
    // no array index, of its own type, in a declaration's and an
    // assignment's pattern.
    for function in [
        "function f(u: B | number[]): number {\n  const { 1.5: q = 8 } = u;\n  return q;\n}\n",
        "function f(u: N | number[]): number {\n  const { NaN: q = 8 } = u;\n  return q;\n}\n",
        "function f(u: A | number[]): number {\n  const { \"-1\": q = 8 } = u;\n  return q;\n}\n",
        "function f(u: B | Uint8Array): number {\n  let q = 0;\n  ({ 1.5: q = 8 } = u);\n  return q;\n}\n",
    ] {
        let source = format!("{CLASSES}class N {{\n  NaN = 5;\n}}\n{function}");
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast)
                .into_iter()
                .any(|expr| matches!(&expr.kind, TypedExprKind::Undefined)),
            "{source}"
        );
    }
}

#[test]
fn a_numeric_name_of_a_pattern_of_a_class_union_is_read_as_the_plain_read() {
    // (I-479.) Beside a class's instance, each group reads it as the plain
    // read does (`pattern_reads`' `holds_class_instance`).
    for (function, index) in [
        (
            "function f(u: A | number[]): number {\n  const { 0: z } = u;\n  return z;\n}\n",
            0.0,
        ),
        (
            "function f(u: A | Uint8Array): number {\n  const { 0: z } = u;\n  return z;\n}\n",
            0.0,
        ),
        (
            "function f(u: B | number[]): number {\n  const { 1.5: q } = u;\n  return q;\n}\n",
            1.5,
        ),
    ] {
        let source = format!("{CLASSES}{function}");
        let typed_ast = lowered(&source);
        assert!(constant_indexes(&typed_ast).contains(&index), "{source}");
    }
    // A defaulted one tests the element (`element_at`).
    let source = format!(
        "{CLASSES}function f(u: A | number[]): number {{\n  const {{ 0: z = 5 }} = u;\n  return z;\n}}\n"
    );
    lowered(&source);
    // With no class, the element route, as before.
    let source = "function f(u: number[] | [string]): number | string {\n  const { 0: z } = u;\n  return z;\n}\n";
    assert!(
        constant_indexes(&lowered(source)).contains(&0.0),
        "{source}"
    );
}

#[test]
fn a_constant_of_a_global_name_by_a_key_is_read_off_the_name() {
    // (I-407.) By a literal, a key of one literal type and a key of
    // several names, in parentheses, after commas, through `!` and
    // `satisfies`: the constant off the built-in's name (`members`'s
    // `named_constant_read`), after the operands' effects.
    for read in [
        "Number[\"EPSILON\"]",
        "(Number)[\"EPSILON\"]",
        "Number[c]",
        "(Number)[c]",
        "(g(), Number)[c]",
        "(g(), Number)[\"EPSILON\"]",
        "(g(), (g(), Number))[k]",
        "Number![c]",
        "(Number satisfies NumberConstructor)[c]",
    ] {
        let source = format!(
            "function g(): number {{\n  return 1;\n}}\nfunction f(k: \"EPSILON\" | \"MAX_SAFE_INTEGER\"): number {{\n  const c = \"EPSILON\";\n  return {read};\n}}\n"
        );
        let typed_ast = lowered(&source);
        let read = constants(&typed_ast);
        assert!(
            read.contains(&"submilli:prelude#NumberConstructor.EPSILON".to_string()),
            "{source}\n{read:?}"
        );
        // The commas' operands run once each.
        let calls = exprs(&typed_ast)
            .into_iter()
            .filter(|expr| matches!(&expr.kind, TypedExprKind::Call { .. }))
            .count();
        assert_eq!(
            calls,
            read.len().min(1) * source.matches("g(), ").count(),
            "{source}"
        );
    }
}

#[test]
fn a_constant_by_a_type_parameters_key_of_one_name_is_read_off_the_name() {
    // (Round 1.) `key_names`' one member of a type parameter's key.
    for read in ["Number[k]", "(Number)[k]", "(g(), Number)[k]"] {
        let source = format!(
            "function g(): number {{\n  return 1;\n}}\nfunction f<K extends \"EPSILON\">(k: K): number {{\n  return {read};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(
            constants(&typed_ast),
            ["submilli:prelude#NumberConstructor.EPSILON"],
            "{source}"
        );
        let exprs = exprs(&typed_ast);
        assert!(
            !exprs
                .iter()
                .any(|expr| matches!(&expr.kind, TypedExprKind::Ternary { .. })),
            "{source}"
        );
        // Of the constant's type, not TypeScript's `NumberConstructor[K]`.
        assert!(
            exprs
                .iter()
                .any(|expr| matches!(&expr.kind, TypedExprKind::Sequence { .. })
                    && expr.ty == submilli_front_end::Type::Number),
            "{source}"
        );
    }
}

#[test]
fn a_member_of_a_generic_element_is_read_through_its_base_constraint() {
    // (I-405.) A type variable's value holds its base constraint's members
    // (`dispatch`' `reading_of`), an object type literal's and a tuple's
    // `length`.
    let interface = "interface I {\n  o: { x: number; m(): number; f: () => number };\n  t: [number, string];\n}\n";
    for body in [
        "return i[k].m();",
        "return i[k].f();",
        "const v = i[k];\n  return v.m();",
    ] {
        let source = format!(
            "{interface}function g<K extends \"o\">(i: I, k: K): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            field_names(&typed_ast)
                .iter()
                .any(|name| name == "m" || name == "f"),
            "{source}"
        );
    }
    let source = format!(
        "{interface}function g<K extends \"t\">(i: I, k: K): number {{\n  return i[k].length;\n}}\n"
    );
    lowered(&source);
    // A pattern of one, the held value viewed through its bound
    // (`dispatch`' `hold_pattern_receiver`), and of a mapped type's
    // indexed access (the pin's `correlatedUnions.ts`).
    let source = format!(
        "{interface}function g<K extends \"o\">(i: I, k: K): number {{\n  const {{ x, m }} = i[k];\n  return x + m();\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|expr| matches!(&expr.kind, TypedExprKind::Cast { .. })),
        "{source}"
    );
    let source = "type M = { A: string; B: number };\ntype C<K extends keyof M> = { [P in K]: { v: Record<P, M[P]>; f: (x: Record<P, M[P]>) => void } }[K];\nfunction g<K extends keyof M>({ v, f }: C<K>): void {\n  f(v);\n}\n";
    lowered(source);
    // (A conditional type's value is no type variable's: its own route
    // reads it, as at the base.)
    let source = "function g<T>(x: T extends 1 ? { m(): number } : { m(): number }): number {\n  return x.m();\n}\n";
    lowered(source);
}

#[test]
fn a_write_by_a_type_parameters_key_of_one_name_is_its_members_write() {
    // (I-470.) The key's one member written untested (`keyed`'
    // `key_write_chain`): no test of the key, no element written.
    for body in [
        "xs[k] = 1;",
        "xs[k] -= 1;",
        "xs[k]--;",
        "--xs[k];",
        "xs[k] &&= 1;",
    ] {
        let source = format!(
            "function f<K extends \"length\">(xs: number[], k: K): number {{\n  {body}\n  return xs.length;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let stmts = stmts(&typed_ast);
        assert!(
            !stmts.iter().any(|stmt| matches!(
                &stmt.kind,
                TypedStmtKind::If { .. } | TypedStmtKind::AssignIndex { .. }
            )),
            "{source}"
        );
        assert!(
            stmts.iter().any(|stmt| matches!(
                &stmt.kind,
                TypedStmtKind::AssignField { name, .. } if name.name == "length"
            )),
            "{source}"
        );
    }
    // `??=` of a member every array declares, which is never nullish
    // (INT-140: the key names a declared member, no read that may miss):
    // the target's read alone, as TypeScript's facts say it writes nothing.
    let source = "function f<K extends \"length\">(xs: number[], k: K): number {\n  xs[k] ??= 1;\n  return xs.length;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        !stmts(&typed_ast).iter().any(|stmt| matches!(
            &stmt.kind,
            TypedStmtKind::If { .. }
                | TypedStmtKind::AssignIndex { .. }
                | TypedStmtKind::AssignField { .. }
        )),
        "{source}"
    );
    // (Round 2.) Only where it writes a member the store writes
    // (`keyed`' `writes_at_constraint`): a read-only one (a `Uint8Array`'s
    // `length`, a getter) keeps the store's route and its refusal.
    for body in ["xs[k] = 5;", "xs[k] += 1;"] {
        let source = format!(
            "function f<K extends \"length\">(xs: Uint8Array, k: K): number {{\n  {body}\n  return 0;\n}}\n"
        );
        let expected = not_lowered("an element index of type `K`");
        assert_eq!(messages(&source), [expected], "{source}");
    }
    // A built-in class's accessor (`Set#size`, a class since SUB-489,
    // INT-123): the element written by the key's name, as a script class's
    // is, which throws JavaScript's `TypeError` of a getter's property
    // (the parity crate runs it, `868_*.ts`).
    let source = "function f<K extends \"size\">(m: Set<number>, k: K): number {\n  m[k] = 5;\n  return 0;\n}\n";
    assert!(messages(source).is_empty(), "{source}");
    // So is `RegExp`'s `lastIndex`, a class rendered as an interface beside
    // its value (D-703, `is_class_value`'s `class_of_symbol`; refused at
    // the base, parity 880).
    let source = "function f<K extends \"lastIndex\">(r: RegExp, k: K): number {\n  r[k] = 3;\n  r[k] += 2;\n  return 0;\n}\n";
    assert!(messages(source).is_empty(), "{source}");
    // A key of a member's name and an element's tests the name and writes
    // either.
    let source = "function f(xs: number[], k: \"length\" | 0): number {\n  xs[k] = 1;\n  return xs.length;\n}\n";
    let typed_ast = lowered(source);
    let stmts = stmts(&typed_ast);
    assert!(
        stmts
            .iter()
            .any(|stmt| matches!(&stmt.kind, TypedStmtKind::If { .. })),
        "{source}"
    );
    assert!(
        stmts
            .iter()
            .any(|stmt| matches!(&stmt.kind, TypedStmtKind::AssignIndex { .. })),
        "{source}"
    );
}

#[test]
fn a_type_parameters_value_in_an_update_is_still_viewed_through_its_bound() {
    // (`expressions`' `read_viewed_temporary`: only a held read the lowering
    // typed as a type parameter's value is viewed.)
    // (Round 1.) Its tree forms the validator counts as generic too:
    // `NonNullable<T>` and a refinement.
    for source in [
        "function f<T extends number>(o: { v: T }): number {\n  const r = o.v++;\n  return r;\n}\n",
        "function f<T extends number | undefined>(o: { v: T }): number {\n  const r = o.v!++;\n  return r;\n}\n",
        "function f<T extends number | undefined>(o: { v: T }): number {\n  const r = o.v!--;\n  return r;\n}\n",
        "function f<T extends number>(o: { v: T & { b?: 1 } }): number {\n  const r = o.v++;\n  return r;\n}\n",
        "function f<T extends number | undefined>(xs: T[]): number {\n  const r = xs[0]!++;\n  return r;\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert!(
            exprs(&typed_ast)
                .into_iter()
                .any(|expr| matches!(&expr.kind, TypedExprKind::Cast { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_value_flows_through_a_const_assertion_as_it_is() {
    // (I-470.) `as const` is a wrapper the flow walk goes through
    // (`generic_conversions::is_value_wrapper`), as `satisfies`.
    for body in [
        "const t = [xs[k]] as const;\n  return t[0];",
        "const t = <const>[xs[k], 1];\n  return t[0] + t[1];",
        "const t = ([xs[k]] as const) satisfies readonly unknown[];\n  return t[0];",
    ] {
        let source = format!(
            "function f<K extends \"length\">(xs: number[], k: K): number {{\n  {body}\n}}\n"
        );
        lowered(&source);
    }
    // A generic function through one at a plain function type: the rule's
    // form G1 (STC0036, row `generic-value-conversions`): the rule judges a
    // const assertion as one value of `readonly [<T>(x: T) => T]`, where it
    // splits the bare literal `[id]` into its parts, which lower (I-513).
    let source = "function id<T>(x: T): T {\n  return x;\n}\nconst t: readonly [(x: number) => number] = [id] as const;\n";
    let found = messages(source);
    assert!(
        found.len() == 1 && found[0].contains("which takes no type arguments"),
        "{source}\n{found:?}"
    );
    // Any other cast is the operand's flow to the cast's type, its
    // contextual type, as at the base.
    let source = "function f<K extends \"length\">(xs: number[], k: K): number {\n  const t = [xs[k]] as readonly [number[][K]];\n  return t[0];\n}\n";
    lowered(source);
}

const OBJECT_MEMBERS: &str = "interface T1 {\n  toString(x?: string): string;\n}\ninterface R1 {\n  toString(radix?: string): string;\n  r: 1;\n}\ninterface W {\n  toString(): string;\n  w: number;\n}\n";

#[test]
fn an_object_member_of_a_union_is_read_by_name_or_called_as_objects() {
    // (I-470.) Of other parameters than `Object`'s: the read by name and
    // its call.
    let source = format!(
        "{OBJECT_MEMBERS}function f(u: T1 | R1): string {{\n  return u.toString(\"q\");\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert!(!calls_object_method(&typed_ast), "{source}");
    assert!(
        field_names(&typed_ast).contains(&"toString".to_string()),
        "{source}"
    );
    // Beside a built-in's value, every member of `Object`'s type:
    // `Object`'s method.
    for parameter in [
        "u: W | number[]",
        "u: W | number[] | Error | Map<string, number>",
    ] {
        let source = format!(
            "{OBJECT_MEMBERS}function f({parameter}): string {{\n  return u.toString();\n}}\n"
        );
        assert!(calls_object_method(&lowered(&source)), "{source}");
    }
    // A built-in's value beside a member of other parameters: no read by
    // name finds the built-in's, the route's refusal (INT-131).
    let source = format!(
        "{OBJECT_MEMBERS}function f(u: T1 | number[]): string {{\n  return u.toString();\n}}\n"
    );
    assert_eq!(
        messages(&source),
        [not_lowered("the member `u.toString` of a union of types")],
        "{source}"
    );
}

#[test]
fn the_forms_lower_in_programs_with_errors() {
    // (INT-026.) The checker's diagnostic alone.
    let error = "const wrong: string = 1;\n";
    for body in [
        format!("{CLASSES}function f(u: A | Uint8Array): number {{\n  return u[0];\n}}\n"),
        "function f(): number {\n  const c = \"EPSILON\";\n  return (Number)[c];\n}\n".to_string(),
        "interface I {\n  o: { m(): number };\n}\nfunction g<K extends \"o\">(i: I, k: K): number {\n  return i[k].m();\n}\n".to_string(),
        "function f<K extends \"length\">(xs: number[], k: K): number {\n  xs[k] = 1;\n  const t = [xs[k]] as const;\n  return t[0];\n}\n".to_string(),
        format!("{OBJECT_MEMBERS}function f(u: T1 | R1): string {{\n  return u.toString(\"q\");\n}}\n"),
    ] {
        let source = format!("{error}{body}");
        assert_eq!(
            messages(&source),
            ["Type 'number' is not assignable to type 'string'."],
            "{source}"
        );
    }
}

#[test]
fn a_constant_after_many_commas_is_linear() {
    // The named receiver's walk is one step per comma (`function_values`'
    // `named_receiver`): 200 and 800 commas, each run once, lower, the
    // larger in under eight times the smaller's time (a quadratic walk
    // takes sixteen).
    let program = |count: usize| {
        let mut receiver = "Number".to_string();
        for _ in 0..count {
            receiver = format!("(g(), {receiver})");
        }
        format!(
            "function g(): number {{\n  return 1;\n}}\nfunction f(): number {{\n  const c = \"EPSILON\";\n  return {receiver}[c];\n}}\n"
        )
    };
    let time = |count: usize| {
        let source = program(count);
        let start = std::time::Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(diagnostics.is_empty(), "{count}: {diagnostics:#?}");
        start.elapsed()
    };
    // (Each measured after a warm-up, the smaller as the best of three.)
    time(200);
    let small = (0..3).map(|_| time(200)).min().unwrap();
    let large = time(800);
    assert!(
        large < small.saturating_mul(8) + std::time::Duration::from_millis(20),
        "{small:?} {large:?}"
    );
}
