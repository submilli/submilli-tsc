//! The loops (INT-022, D-359, D-360): `for`, `do`…`while`, `for…of` by its
//! `ForOfKind`, `for…in` as upstream's parser lowers it (row `for-in`) and
//! a `let` without an initializer, each as the contract's statement; what
//! of their heads stays refused, with its owner; the loops in programs
//! with errors; and their bounds. The parity crate runs them through
//! upstream's back end (`tests/lowering/504_*.ts` to `509_*.ts`, the
//! heights in `tests/limits.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{BindingKind, ExprId, FileId, ForOfKind, StmtId, TypedAst};

const FILE: FileId = FileId(4);

fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, each with the text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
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

/// The body of the function `name`, rendered.
fn body_of(typed_ast: &TypedAst, name: &str) -> String {
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .expect("the function");
    statement(typed_ast, function.body)
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    let child = |id: StmtId| statement(typed_ast, id);
    let value = |id: ExprId| expression(typed_ast, id);
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Block(statements) => format!(
            "{{ {} }}",
            statements
                .iter()
                .map(|id| child(*id))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        TypedStmtKind::Let {
            name, ty, value: v, ..
        } => format!("let {}: {ty} = {}", name.name, value(*v)),
        TypedStmtKind::Const {
            name, ty, value: v, ..
        } => format!("const {}: {ty} = {}", name.name, value(*v)),
        TypedStmtKind::Expr(v) => value(*v),
        TypedStmtKind::AssignLocal {
            ident, value: v, ..
        }
        | TypedStmtKind::AssignGlobal {
            ident, value: v, ..
        } => format!("{} = {}", ident.name, value(*v)),
        TypedStmtKind::Return(v) => match v {
            Some(v) => format!("return {}", value(*v)),
            None => "return".to_string(),
        },
        TypedStmtKind::Break => "break".to_string(),
        TypedStmtKind::Continue => "continue".to_string(),
        TypedStmtKind::If {
            condition,
            then_block,
            else_block,
        } => {
            let mut out = format!("if ({}) {}", value(*condition), child(*then_block));
            if let Some(otherwise) = else_block {
                let _ = write!(out, " else {}", child(*otherwise));
            }
            out
        }
        TypedStmtKind::While { condition, body } => {
            format!("while ({}) {}", value(*condition), child(*body))
        }
        TypedStmtKind::DoWhile { body, condition } => {
            format!("do {} while ({})", child(*body), value(*condition))
        }
        TypedStmtKind::For {
            init,
            condition,
            update,
            body,
        } => format!(
            "for ({}; {}; {}) {}",
            init.iter()
                .map(|id| child(*id))
                .collect::<Vec<_>>()
                .join(", "),
            condition.map(value).unwrap_or_default(),
            update.map(child).unwrap_or_default(),
            child(*body)
        ),
        TypedStmtKind::ForOf {
            binding_kind,
            name,
            element_ty,
            iter,
            body,
            kind,
        } => format!(
            "for ({} {}: {element_ty} of {}) [{kind:?}] {}",
            match binding_kind {
                BindingKind::Let => "let",
                BindingKind::Const => "const",
            },
            name.name,
            value(*iter),
            child(*body)
        ),
        TypedStmtKind::Throw { value: v } => format!("throw {}", value(*v)),
        other => format!("<{other:?}>"),
    }
}

fn expression(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = typed_ast.try_expr(id).unwrap();
    let child = |id: ExprId| expression(typed_ast, id);
    match &typed.kind {
        TypedExprKind::Number(n) => n.to_string(),
        TypedExprKind::String(s) => format!("{s:?}"),
        TypedExprKind::Boolean(b) => b.to_string(),
        TypedExprKind::Undefined => "undefined".to_string(),
        TypedExprKind::Null => "null".to_string(),
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Narrowed { source, .. } => {
            format!("({} viewed {})", child(*source), typed.ty)
        }
        TypedExprKind::Cast {
            value, target_ty, ..
        } => format!("({} as {target_ty})", child(*value)),
        TypedExprKind::Unary { op, operand } => format!("{op:?} {}", child(*operand)),
        TypedExprKind::Call { args, .. } => format!(
            "call({})",
            args.iter()
                .map(|arg| child(*arg))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::Sequence { stmts, result } => format!(
            "seq({}; {})",
            stmts
                .iter()
                .map(|id| statement(typed_ast, *id))
                .collect::<Vec<_>>()
                .join("; "),
            child(*result)
        ),
        TypedExprKind::Closure { body, .. } => match body {
            submilli_front_end::typed_ast::ClosureBody::Block(block) => {
                format!("closure {}", statement(typed_ast, *block))
            }
            submilli_front_end::typed_ast::ClosureBody::Expr(value) => {
                format!("closure => {}", child(*value))
            }
        },
        TypedExprKind::CallClosure { callee, args, .. } => format!(
            "({})({})",
            child(*callee),
            args.iter()
                .map(|arg| child(*arg))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::Ternary { cond, then_, else_ } => {
            format!("({} ? {} : {})", child(*cond), child(*then_), child(*else_))
        }
        TypedExprKind::ArrayLiteral { elements, .. } => format!(
            "[{}]: {}",
            elements
                .iter()
                .map(|element| child(element.expr_id()))
                .collect::<Vec<_>>()
                .join(", "),
            typed.ty
        ),
        TypedExprKind::GenericMethodCall {
            receiver,
            iface,
            member,
            args,
            ..
        } => format!(
            "{}.{}#{}({}): {}",
            child(*receiver),
            iface.as_str(),
            match member {
                submilli_front_end::Member::Named(name) => name.name.clone(),
                other => format!("{other:?}"),
            },
            args.iter()
                .map(|arg| child(arg.expr))
                .collect::<Vec<_>>()
                .join(", "),
            typed.ty
        ),
        TypedExprKind::PostfixUnary { op, .. } => format!("postfix {op:?}"),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

#[test]
fn a_for_is_its_heads_statements_its_condition_its_update_and_its_body() {
    let typed_ast = lowered(
        "function main(): number {\n  let t = 0;\n  for (let i = 0, j = 2; i < j; i++) t += i;\n  let k = 0;\n  for (k = 1; k < 3; k = k + 1) {}\n  for (;;) {\n    break;\n  }\n  return t + k;\n}\n",
    );
    assert_eq!(
        body_of(&typed_ast, "main"),
        "{ let t: number = 0; \
         for (let i: number = 0, let j: number = 2; (i Lt j); postfix Inc) { t = (t Add i) }; \
         let k: number = 0; \
         for (k = 1; (k Lt 3); k = (k Add 1)) {  }; \
         for (; ; ) { break }; \
         return (t Add k) }"
    );
}

#[test]
fn a_do_while_is_its_body_then_its_condition() {
    let typed_ast = lowered(
        "function main(): number {\n  let n = 0;\n  do {\n    n = n + 1;\n    if (n === 2) continue;\n  } while (n < 3);\n  do n = n + 1; while (false);\n  return n;\n}\n",
    );
    assert_eq!(
        body_of(&typed_ast, "main"),
        "{ let n: number = 0; \
         do { n = (n Add 1); if ((n Eq 2)) { continue } } while ((n Lt 3)); \
         do { n = (n Add 1) } while (false); \
         return n }"
    );
}

#[test]
fn a_for_of_iterates_by_the_kind_its_values_type_decides() {
    // Each loop's kind and its loop variable's type, TypeScript's iterated
    // type: by index over an array, a tuple, a read-only array, a union of
    // arrays and a match array; by its iterator over the rest.
    let cases: [(&str, &str, &str, ForOfKind); 18] = [
        ("xs: number[]", "xs", "number", ForOfKind::Array),
        (
            "xs: [number, string]",
            "xs",
            "number | string",
            ForOfKind::Array,
        ),
        ("xs: readonly boolean[]", "xs", "boolean", ForOfKind::Array),
        (
            "xs: number[] | string[]",
            "xs",
            "number | string",
            ForOfKind::Array,
        ),
        // (A match's groups may be `undefined`: row `match-array-elements`,
        // O-122, PRF-007.)
        (
            "xs: RegExpMatchArray",
            "xs",
            "string | undefined",
            ForOfKind::Array,
        ),
        ("xs: string", "xs", "string", ForOfKind::Iterable),
        ("xs: \"ab\" | \"cd\"", "xs", "string", ForOfKind::Iterable),
        (
            "xs: string | number[]",
            "xs",
            "number | string",
            ForOfKind::Iterable,
        ),
        (
            "xs: Map<string, number>",
            "xs",
            "[string, number]",
            ForOfKind::Iterable,
        ),
        ("xs: Set<number>", "xs", "number", ForOfKind::Iterable),
        (
            "xs: Set<string> | Set<number>",
            "xs",
            "number | string",
            ForOfKind::Iterable,
        ),
        ("xs: Uint8Array", "xs", "number", ForOfKind::Iterable),
        // A union of an array and a set iterates through the prelude's
        // `Iterable`, which the back end dispatches since `465e9495`
        // (I-279, SUB-2456).
        (
            "xs: number[] | Set<number>",
            "xs",
            "number",
            ForOfKind::Iterable,
        ),
        // Row `named-iterator-protocol` (O-95, PRF-012): an `Iterator`
        // value by its own `next()`, a union of them too; an `Iterable`
        // and any value whose `iterator()` gives an `Iterator` by it.
        ("xs: Iterator<number>", "xs", "number", ForOfKind::Iterator),
        (
            "xs: Iterator<number> | Iterator<string>",
            "xs",
            "number | string",
            ForOfKind::Iterator,
        ),
        ("xs: Iterable<string>", "xs", "string", ForOfKind::Iterable),
        (
            "xs: { iterator(): Iterator<boolean> }",
            "xs",
            "boolean",
            ForOfKind::Iterable,
        ),
        (
            "m: Map<string, number>",
            "m.keys()",
            "string",
            ForOfKind::Iterator,
        ),
    ];
    for (parameter, iterated, element, kind) in cases {
        let source = format!(
            "function f({parameter}): number {{\n  let n = 0;\n  for (const x of {iterated}) n = n + 1;\n  return n;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let loops: Vec<(ForOfKind, String)> = (0..typed_ast.stmts_len())
            .filter_map(|index| {
                let id = StmtId(u32::try_from(index).unwrap());
                match &typed_ast.try_stmt(id).unwrap().kind {
                    TypedStmtKind::ForOf {
                        kind, element_ty, ..
                    } => Some((*kind, element_ty.to_string())),
                    _ => None,
                }
            })
            .collect();
        assert_eq!(loops, [(kind, element.to_string())], "{parameter}");
    }
}

#[test]
fn a_for_of_over_a_type_parameters_value_views_it_through_its_bound() {
    let typed_ast = lowered(
        "function sum<T extends number[]>(xs: T): number {\n  let s = 0;\n  for (const x of xs) s += x;\n  return s;\n}\n",
    );
    assert_eq!(
        body_of(&typed_ast, "sum"),
        "{ let s: number = 0; \
         for (const x: number of (xs as T & number[])) [Array] { s = (s Add x) }; \
         return s }"
    );
}

#[test]
fn a_head_outside_the_loop_is_written_from_a_fresh_const_each_pass() {
    // The `for…of` binds `#element_n`, which its body's first statement
    // writes to the variable (a local, a global), then the body.
    let typed_ast = lowered(
        "let g = \"\";\nfunction main(): number {\n  let x = 0;\n  for (x of [1, 2]) g = g + x;\n  for (g of [\"a\"]) {}\n  return x;\n}\n",
    );
    assert_eq!(
        body_of(&typed_ast, "main"),
        "{ let x: number = 0; \
         for (const #element_0: number of [1, 2]: number[]) [Array] { x = #element_0; { g = ((g as string) Add <IntrinsicCall>) } }; \
         for (const #element_1: string of [\"a\"]: string[]) [Array] { g = #element_1; {  } }; \
         return x }"
    );
}

#[test]
fn a_for_in_holds_its_object_and_iterates_its_keys() {
    let typed_ast = lowered(
        "function main(): number {\n  let n = 0;\n  for (const k in { a: 1 }) n = n + k.length;\n  let key = \"\";\n  for (key in { b: 2 }) {}\n  return n;\n}\n",
    );
    let keys = |held: &str| {
        format!(
            "((({held} Eq undefined) Or ({held} Eq null)) ? []: string[] : Object.submilli:prelude#ObjectConstructor#keys({held}): string[])"
        )
    };
    assert_eq!(
        body_of(&typed_ast, "main"),
        format!(
            "{{ let n: number = 0; \
             {{ let #for_in_0: {{ a: number }} = <ObjectLiteral>; \
             for (const k: string of {}) [Array] {{ n = (n Add <InterfacePropertyAccess>) }} }}; \
             let key: string = \"\"; \
             {{ let #for_in_1: {{ b: number }} = <ObjectLiteral>; \
             for (const #element_2: string of {}) [Array] {{ key = #element_2; {{  }} }} }}; \
             return n }}",
            keys("#for_in_0"),
            keys("#for_in_1")
        )
    );
}

#[test]
fn a_generic_objects_keys_are_strings_read_as_typescript_types_them() {
    // TypeScript types the key `Extract<keyof T, string>`: so is the
    // binding, of the strings viewed as an array of that type, and each read
    // is the binding's (I-611).
    let typed_ast = lowered(
        "function f<T extends object>(t: T): string {\n  let out = \"\";\n  for (const k in t) out = k;\n  return out;\n}\n",
    );
    let body = body_of(&typed_ast, "f");
    assert!(
        body.contains("for (const k: Extract<keyof T, string> of (")
            && body.contains(" as Extract<keyof T, string>[])) [Array] { out = k }"),
        "{body}"
    );
}

#[test]
fn a_let_without_an_initializer_is_undefined_in_a_slot_that_holds_it() {
    // Its slot is its type with `undefined`, each read viewed as its type;
    // a type that holds `undefined` is the slot, read as it is; `let x;`
    // is TypeScript's evolving variable, of a slot of any value, each read
    // of the flow walk's type there; a global likewise, which row
    // `required-initializer` (O-02) rejects in `submilli` mode (STC0062 at
    // its name, PRF-002): the program lowers beside the error.
    let source = "let g: number;\nfunction main(): number {\n  let a: number;\n  a = 1;\n  let b: string | undefined;\n  let c;\n  c = 2;\n  g = 3;\n  return a + c + g + (b === undefined ? 0 : 1);\n}\n";
    assert_eq!(
        located(source),
        [(
            "g".to_string(),
            "A module-level 'let' whose type excludes 'undefined' requires an initializer in this language profile.".to_string()
        )]
    );
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        body_of(&typed_ast, "main"),
        "{ let a: number | undefined = undefined; \
         a = 1; \
         let b: string | undefined = undefined; \
         let c: unknown = undefined; \
         c = 2; \
         g = 3; \
         return ((((a viewed number) Add (c viewed number)) Add (g viewed number)) Add ((b Eq undefined) ? 0 : 1)) }"
    );
    let globals: Vec<String> = typed_ast
        .globals
        .iter()
        .map(|global| format!("{}: {}", global.name.name, global.ty))
        .collect();
    assert_eq!(globals, ["g: number | undefined"]);
}

#[test]
fn a_closures_read_and_write_of_a_later_let_without_an_initializer_are_of_its_slot() {
    // A closure created before the declaration reads the local's slot of
    // `undefined` too, each read viewed as its type (round 2's major).
    let typed_ast = lowered(
        "function main(): number {\n  const g = (): number => x;\n  const set = (): void => {\n    x = 2;\n  };\n  let x: number;\n  x = 1;\n  set();\n  return g();\n}\n",
    );
    let body = body_of(&typed_ast, "main");
    assert!(
        body.contains("let x: number | undefined = undefined"),
        "{body}"
    );
    let closures: Vec<String> = (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let id = ExprId(u32::try_from(index).unwrap());
            match &typed_ast.try_expr(id).unwrap().kind {
                TypedExprKind::Narrowed { .. } => Some(expression(&typed_ast, id)),
                _ => None,
            }
        })
        .collect();
    assert_eq!(closures, ["(x viewed number)"]);
}

#[test]
fn a_for_over_a_union_with_a_generic_member_views_it_through_its_bound() {
    // TypeScript's base constraint of a union is its members' (round 3's
    // major): `T | string[]` iterates as `number[] | string[]`; a closure
    // of a `for`'s head reads a later declarator of it.
    for (parameters, iterated) in [
        ("<T extends number[]>(o: T | string[])", "o"),
        ("<T extends number[]>(o: T | string)", "o"),
        ("<T extends string>(o: T | \"x\")", "o"),
        ("<T extends number[], U extends string[]>(o: T | U)", "o"),
        ("<T extends number[]>(o: (T & { a?: 1 }) | string[])", "o"),
        ("<T extends number[]>(o: T | null)", "o ?? []"),
        ("<T extends Set<number>>(o: T | Set<number>)", "o"),
        // (Round 4: a bound that is or holds a generic mapped type, taken
        // as its apparent type, D-364.)
        ("<U extends number[], T extends Readonly<U>>(o: T)", "o"),
        ("<U extends number[], T extends Partial<U>>(o: T)", "o"),
        (
            "<U extends number[], T extends { [K in keyof U]: U[K] }>(o: T)",
            "o",
        ),
        ("<U extends number[]>(o: Readonly<U> | string[])", "o"),
        (
            "<U extends number[], T extends Readonly<U> | string[]>(o: T)",
            "o",
        ),
        (
            "<U extends number[], V extends Readonly<U>, T extends V>(o: T)",
            "o",
        ),
        (
            "<U extends number[], T extends Readonly<U>>(o: T | string[])",
            "o",
        ),
        // (Round 5: an intersection whose iterable part is generic but no
        // type parameter, D-365.)
        (
            "<O extends { a: number[] }, K extends \"a\">(o: O[K] & { t?: 1 })",
            "o",
        ),
        ("<O extends { a: number[] }>(o: O[\"a\"] & { t?: 1 })", "o"),
        ("<T extends number[][]>(o: T[number] & { t?: 1 })", "o"),
        ("<T>(o: Extract<T, number[]> & { t?: 1 })", "o"),
        ("<S extends string>(o: Uppercase<S> & { t?: 1 })", "o"),
        (
            "<O extends { a: number[] }, K extends \"a\">(o: (O[K] & { t?: 1 }) | string[])",
            "o",
        ),
        // (Round 6: `object` is an object part.)
        ("<T extends number[] | string>(o: T & object)", "o"),
    ] {
        let source = format!(
            "function f{parameters}: number {{\n  let n = 0;\n  for (const x of {iterated}) n = n + 1;\n  let y: unknown = 0;\n  for (y of {iterated}) n = n + 1;\n  return n;\n}}\n"
        );
        let views = loop_views(&lowered(&source));
        assert!(
            views.iter().all(|(_, views)| *views >= 1),
            "{parameters}: {views:?}"
        );
    }
    lowered(
        "function main(): number {\n  let s = 0;\n  for (let i = 0, f = (): number => j, j = 1; i < 2; i++) s += f();\n  return s;\n}\n",
    );
}

#[test]
fn a_definitely_assigned_let_is_read_as_typescript_types_it() {
    // `let x!: T` is read at `T` before any write, as TypeScript types the
    // read (row `definite-assignment-assertion`, O-03, which rejects it in
    // `submilli` mode, STC0063 at the `!`, PRF-002: JavaScript reads
    // `undefined` there, the back end's checked view traps); the program
    // lowers beside the error.
    let source = "function main(): number {\n  let late!: number;\n  return late === undefined ? 1 : 2;\n}\n";
    assert_eq!(
        located(source),
        [(
            "!".to_string(),
            "A definite assignment assertion on a variable is excluded from this language profile."
                .to_string()
        )]
    );
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert!(
        body_of(&typed_ast, "main").contains("(late viewed number)"),
        "{}",
        body_of(&typed_ast, "main")
    );
}

#[test]
fn a_loop_head_the_lowering_takes_by_no_syntax_of_its_own_is_refused_at_it() {
    // `var` (row `var`, PRF-001), an object literal's accessor as a pattern's computed key
    // (a pattern lowers since INT-057, row `nested-destructuring`, its
    // computed key since INT-060), and `for await` (row `async`, PRF-001); a read of a
    // name the head declares is that error's. (A property or an element
    // written each pass lowers since INT-059, `lowering_assignment_patterns`.)
    for (statement, at, construct) in [
        (
            "for (let { [({ get v() { return \"a\"; } }).v as \"a\"]: a } = { a: 1 }; a < 1; ) {}",
            "get v() { return \"a\"; }",
            "a `GetAccessor`",
        ),
        (
            "for (const { [({ get v() { return \"a\"; } }).v as \"a\"]: a, b } of [{ a: 1, b: 2 }]) { const c = a + b; }",
            "get v() { return \"a\"; }",
            "a `GetAccessor`",
        ),
    ] {
        let source = format!("function main(): number {{\n  {statement}\n  return 0;\n}}\n");
        assert_eq!(
            located(&source),
            [(at.to_string(), not_lowered(construct))],
            "{statement}"
        );
    }
}

#[test]
fn a_head_outside_the_loop_of_values_that_may_hold_a_generic_function_is_refused() {
    // Each value is written to the variable with no conversion: where the
    // variable is of another type than the values and they may hold a
    // generic function, refused (D-339, I-278, INT-047), with the repair.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  let f: (x: number) => number = (x) => x;\n  for (f of [id]) {}\n  return 0;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        not_lowered(
            "a value of the type `<T>(x: T) => T`, which may hold a generic function, flowing into a `ForOfStatement`"
        )
    );
    assert_eq!(
        diagnostics[0]
            .notes
            .iter()
            .map(|(_, note)| note.as_str())
            .collect::<Vec<_>>(),
        [
            "each value is written to `f` with no conversion of a generic function at its type; declare the loop variable in the head (`for (const v of …)`) and assign `f = v` in the body"
        ]
    );
    // The values of the variable's own type need none, and a declared
    // head is of the iterated type itself: written as they are.
    for body in [
        "let f = id;\n  for (f of [id]) {}",
        "let g: <T>(x: T) => T = id;\n  for (g of [id]) {}",
        "let u = new Uint8Array(0);\n  for (u of [new Uint8Array(2)]) {}",
        "let n = 0;\n  for (const g of [id]) n = n + g(1);",
    ] {
        lowered(&format!(
            "function id<T>(x: T): T {{\n  return x;\n}}\nfunction main(): number {{\n  {body}\n  return 0;\n}}\n"
        ));
    }
}

/// Each `for…of`'s kind and how many views (`Cast`s) its iterated value
/// is, in the order of the loops.
fn loop_views(typed_ast: &TypedAst) -> Vec<(ForOfKind, usize)> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            let id = StmtId(u32::try_from(index).unwrap());
            match &typed_ast.try_stmt(id).unwrap().kind {
                TypedStmtKind::ForOf { kind, iter, .. } => {
                    let mut views_found = 0;
                    let mut at = *iter;
                    while let TypedExprKind::Cast { value, .. } =
                        &typed_ast.try_expr(at).unwrap().kind
                    {
                        views_found += 1;
                        at = *value;
                    }
                    Some((*kind, views_found))
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn an_intersection_is_iterated_by_its_part_and_an_erased_value_through_its_bound() {
    // The kind each loop iterates by, and the views of its value (`Cast`s,
    // outermost first): an intersection as its one part that is no object
    // type, a value the contract keeps in the erased slot through its
    // bound, then as the bound's part where that is an intersection; a
    // branded string is its primitive.
    let cases: [(&str, &str, ForOfKind, usize); 18] = [
        // (Round 2: a type parameter's part, a branded type parameter, a
        // union of intersections, a narrowed `T`, an alias of an
        // intersection, a mapped type's apparent type, an interface brand.)
        (
            "<T extends number[]>(xs: T & { tag?: 1 })",
            "xs",
            ForOfKind::Array,
            2,
        ),
        (
            "<S extends string>(xs: S & { __b?: 1 })",
            "xs",
            ForOfKind::Iterable,
            1,
        ),
        (
            "(xs: (number[] | string[]) & { tag?: 1 })",
            "xs",
            ForOfKind::Array,
            1,
        ),
        (
            "(xs: (number[] & { a?: 1 }) | string[])",
            "xs",
            ForOfKind::Array,
            1,
        ),
        (
            "<T extends number[]>(xs: Readonly<T>)",
            "xs",
            ForOfKind::Array,
            1,
        ),
        (
            "<T extends number[]>(xs: Partial<T>)",
            "xs",
            ForOfKind::Array,
            1,
        ),
        ("(xs: number[] & Tagged)", "xs", ForOfKind::Array, 1),
        (
            "<T extends number[] & Tagged>(xs: T)",
            "xs",
            ForOfKind::Array,
            2,
        ),
        (
            "<T extends number[]>(xs: Tag<T>)",
            "xs",
            ForOfKind::Array,
            2,
        ),
        ("(xs: number[] & { tag?: 1 })", "xs", ForOfKind::Array, 1),
        (
            "(xs: ReadonlyArray<number> & { tag?: 1 })",
            "xs",
            ForOfKind::Array,
            1,
        ),
        // (The lowering writes this one as an object type of the
        // members of both, which the back end iterates through the
        // prelude's `Iterable`, dispatched since `465e9495`, I-279.)
        (
            "(xs: Set<number> & { tag?: 1 })",
            "xs",
            ForOfKind::Iterable,
            0,
        ),
        (
            "<T extends number[] & { tag?: 1 }>(xs: T)",
            "xs",
            ForOfKind::Array,
            2,
        ),
        (
            "<T extends { a: number[] }, K extends \"a\">(t: T, k: K)",
            "t[k]",
            ForOfKind::Array,
            1,
        ),
        (
            "<T>(xs: T extends 1 ? number[] : number[])",
            "xs",
            ForOfKind::Array,
            1,
        ),
        ("(xs: number[] | Set<number>)", "xs", ForOfKind::Iterable, 0),
        ("(s: string & { __b: 1 })", "s", ForOfKind::Iterable, 0),
        ("(xs: number[] & object)", "xs", ForOfKind::Array, 1),
    ];
    for (parameters, iterated, kind, views) in cases {
        let source = format!(
            "interface Tagged {{\n  tag?: 1;\n}}\ntype Tag<T> = T & {{ tag?: 1 }};\nfunction f{parameters}: number {{\n  let n = 0;\n  for (const x of {iterated}) n = n + 1;\n  let y: unknown = 0;\n  for (y of {iterated}) n = n + 1;\n  return n;\n}}\n"
        );
        let loops = loop_views(&lowered(&source));
        assert_eq!(loops, [(kind, views), (kind, views)], "{parameters}");
    }
}

#[test]
fn a_narrowed_generic_value_is_viewed_and_an_intersection_of_several_iterables_iterated() {
    // A value narrowed to a type parameter's (`T & {}`) is viewed through
    // its bound.
    let typed_ast = lowered(
        "function f<T extends number[] | undefined>(xs: T): number {\n  let n = 0;\n  if (xs !== undefined) for (const x of xs) n = n + x;\n  return n;\n}\n",
    );
    assert!(
        body_of(&typed_ast, "f").contains("[Array]"),
        "{}",
        body_of(&typed_ast, "f")
    );
    // An intersection of two parts that iterate is iterated as it is, by
    // its own iterator (INT-072, D-455), and so is a bound's, through its
    // view of the bound; and a generic value whose bound is erased too.
    let source = "function f(xs: number[] & string[]): number {\n  let n = 0;\n  for (const x of xs) n = n + 1;\n  return n;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("of xs) [Iterable]"), "{body}");
    let source = "function f<T extends number[] & string[]>(xs: T): number {\n  let n = 0;\n  for (const x of xs) n = n + 1;\n  return n;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("[Iterable]"), "{body}");
    assert!(body.contains(" as "), "{body}");
    let source = "function f<T extends Set<number>>(o: Readonly<T>): number {\n  let n = 0;\n  for (const x of o) n = n + x;\n  return n;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("of o) [Iterable]"), "{body}");
}

#[test]
fn loops_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026): in a head, a condition, an
    // iterated value TypeScript cannot iterate (its loop variable `any`,
    // the loop covered), a body.
    let source = "function main(): number {\n  let t = 0;\n  for (let i = 0; i < \"a\"; i++) { t += missing; }\n  for (const x of 5) { t += x; }\n  for (const k in 7) { t += k.length; }\n  do { t += nope; } while (t < bad);\n  for (const y of [1]) { const z: string = y; }\n  let u: number;\n  t += u;\n  for (w of [1]) {}\n  return t;\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    assert_eq!(found.len(), 9, "{found:#?}");
    // A loop covered whole is searched for what the walk refuses for its
    // syntax, and the names its body declares are no new errors (round 2).
    let source = "function main(xs: number[]): number {\n  let t = 0;\n  for (const z of 5) {\n    let j = 1;\n    t += j;\n    for (let i = 0; i < 1; i++) { t += i; }\n    for (const x of xs) t += x;\n    for (const k in { a: 1 }) t += k.length;\n    if (t > 0) { const c = 1; t += c; }\n  }\n  return t;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    // What the lowering refuses for its syntax is still reported beside
    // them, in a loop the error covers too.
    let source = "function main(): number {\n  for (const x of 5) { const o = { get v() { return x; } }; }\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[1],
        (
            "get v() { return x; }".to_string(),
            not_lowered("a `GetAccessor`")
        )
    );
}

#[test]
fn many_loops_lower_in_linear_time() {
    use std::time::{Duration, Instant};
    let mut source = String::new();
    for i in 0..3_000 {
        let _ = writeln!(
            source,
            "function f{i}(xs: number[], o: {{ a: number }}): number {{ let t: number; t = 0; for (let i = 0; i < 2; i++) t += i; do t++; while (t < 3); for (const x of xs) t += x; for (const k in o) t += k.length; let y = 0; for (y of xs) t += y; return t; }}"
        );
    }
    let started = Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Blocks nested deep, each of many statements: each block's walk for
    // the `var`s a closure may read before (`closures`' `note_pending`)
    // descends into a block inside it once (I-202).
    let depth = 200;
    let statements = "0; ".repeat(300);
    let source = format!(
        "function main(): number {{\n  let t = 0;\n  {}{}\n  return t;\n}}\n",
        format!("if (t >= 0) {{ {statements}").repeat(depth),
        " }".repeat(depth)
    );
    let started = Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Loops nested as deep as a function's blocks may be.
    let depth = 150;
    let source = format!(
        "function main(): number {{\n  let t = 0;\n  {}t++;{}\n  return t;\n}}\n",
        "for (const x of [1]) { ".repeat(depth),
        " }".repeat(depth)
    );
    let started = Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_tables_are_the_same_in_any_order_of_loops() {
    // The runtime tests and shapes of the loops' types come from the set
    // of the script's types: the order of the functions decides none.
    let statements = [
        "function a(m: Map<string, number[]>): number {\n  let n = 0;\n  for (const e of m) n = n + e[1].length;\n  return n;\n}\n",
        "function b(o: { p: bigint } | null): number {\n  let n = 0;\n  for (const k in o) n = n + k.length;\n  return n;\n}\n",
        "function c(t: [string, boolean]): number {\n  let n = 0;\n  for (const x of t) n = n + 1;\n  return n;\n}\n",
        "function d(): number {\n  let v: { q: string[] };\n  v = { q: [] };\n  return v.q.length;\n}\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&body);
        (typed_ast.runtime_type_tests, typed_ast.shapes.len())
    };
    let first = tables(&[0, 1, 2, 3]);
    for order in [[3, 2, 1, 0], [1, 0, 3, 2], [2, 3, 0, 1]] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

#[test]
fn a_loop_head_the_pin_rejects_under_a_directive_is_the_pins_error() {
    // The pin's grammar errors of a head (TS1190, TS2483, TS1188) and a
    // value of no iterated type (TS2488) cover it; a suppression directive
    // hides none of them (row `suppression-directives`), and is warned.
    let warning = (
        "// @ts-ignore".to_string(),
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
            .to_string(),
    );
    for (statement, at, error) in [
        (
            "for (const x = 1 of [1]) {}",
            "x",
            "The variable declaration of a 'for...of' statement cannot have an initializer.",
        ),
        (
            "for (const x: number of [1]) {}",
            "x",
            "The left-hand side of a 'for...of' statement cannot use a type annotation.",
        ),
        (
            "for (const a, b of [1]) {}",
            "b",
            "Only a single variable declaration is allowed in a 'for...of' statement.",
        ),
    ] {
        let source = format!(
            "function main(): number {{\n  // @ts-ignore\n  {statement}\n  return 0;\n}}\n"
        );
        assert_eq!(
            located(&source),
            [(at.to_string(), error.to_string()), warning.clone()],
            "{statement}"
        );
    }
    // A value of no iterated type, of a head outside the loop, whose type
    // is the values'.
    let source = "function main(): number {\n  let x = 0;\n  // @ts-ignore\n  for (x of 5) {}\n  return x;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "5".to_string(),
                "Type '5' must have a '[Symbol.iterator]()' method that returns an iterator."
                    .to_string()
            ),
            warning.clone()
        ]
    );
    // A `for…in`'s pattern is the pin's error (TS2491), and no error of
    // the lowering's.
    let source = "function main(): number {\n  for (const [k] in { a: 1 }) {}\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
    // A `for await` is refused for its syntax, beside the pin's TS1103
    // there, as a construct refused for its syntax alone is (`covering`).
    let source = "function main(xs: number[]): number {\n  // @ts-ignore\n  for await (const x of xs) {}\n  return 0;\n}\n";
    let found = located(source);
    assert!(found.contains(&warning), "{found:#?}");
    assert_eq!(
        found.last(),
        Some(&("await".to_string(), not_lowered("an `AwaitKeyword`"))),
        "{found:#?}"
    );
}

/// The fewest blocks around the statement `statement` of a function of the
/// parameters `parameters` at which the lowering reports the tree's height
/// limit (the scan of `lowering_deletes.rs`).
fn height_threshold(parameters: &str, statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_024 {
        let source = format!(
            "function main{parameters}: number {{{}{statement}{} return 1; }}",
            "{".repeat(count),
            "}".repeat(count)
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        if messages.iter().any(|message| message.contains(height)) {
            first.get_or_insert(count);
        } else {
            assert!(messages.is_empty(), "{count}: {messages:?}");
            assert!(first.is_none(), "{count} lowers after {first:?} did not");
        }
    }
    first.expect("a count that meets the limit")
}

#[test]
fn each_loop_is_as_deep_as_its_tree() {
    // A `const`'s value is a level below its statement; a loop's body's
    // statement is two below the loop (its block), one whose head is a
    // variable outside the loop three (the block of its write and the
    // written body); a `for…in`'s keys are four levels below it at most,
    // and a type parameter's value iterated through its bound one below
    // its view.
    let plain = height_threshold("(xs: number[])", " const v = 1; ");
    assert_eq!(
        height_threshold("(xs: number[])", " for (;;) { const v = 1; break; } "),
        plain - 2
    );
    assert_eq!(
        height_threshold("(xs: number[])", " do { const v = 1; } while (false); "),
        plain - 2
    );
    assert_eq!(
        height_threshold("(xs: number[])", " for (const x of xs) { const v = 1; } "),
        plain - 2
    );
    assert_eq!(
        height_threshold(
            "(xs: number[])",
            " let y = 0; for (y of xs) { const v = 1; } "
        ),
        plain - 3
    );
    // (Its body's `const` is three levels below it, its keys four.)
    assert_eq!(
        height_threshold(
            "(o: { a: number })",
            " for (const k in o) { const v = 1; } "
        ),
        plain - 4
    );
    assert_eq!(
        height_threshold("(o: { a: number })", " for (const k in o) {} "),
        plain - 4
    );
    assert_eq!(
        height_threshold("(xs: number[])", " for (const x of xs) {} "),
        plain
    );
    assert_eq!(
        height_threshold("<T extends number[]>(xs: T)", " for (const x of xs) {} "),
        plain - 1
    );
    // A `let` without an initializer's `undefined` is a level below it, as
    // a value is.
    assert_eq!(
        height_threshold("(xs: number[])", " let v: number; v = 1; "),
        plain
    );
}

#[test]
fn a_for_in_over_a_typed_array_lowers() {
    // Its keys are the prelude's `Object.keys`', which the pinned back end
    // gives a `Uint8Array` none of (I-281, row `uint8array-own-keys`).
    let typed_ast = lowered(
        "function f(u: Uint8Array): string {\n  let out = \"\";\n  for (const k in u) out = out + k;\n  return out;\n}\n",
    );
    assert!(
        body_of(&typed_ast, "f").contains("for (const k: string of"),
        "{}",
        body_of(&typed_ast, "f")
    );
}

/// The test of the guarded name `name`'s flag `ready` (`guarded`).
fn guard(name: &str, ready: &str) -> String {
    format!(
        "if (Not {ready}) {{ throw call(\"Cannot access '{name}' before initialization\", undefined) }}"
    )
}

#[test]
fn a_closure_of_a_loops_head_that_names_its_variable_reads_a_guarded_slot() {
    // (INT-072, D-453, I-283.) The head's name a closure of the iterated
    // value or the object reads is a slot of its own name in a block
    // around the loop, whose flag nothing sets: its read throws
    // `ReferenceError`, as JavaScript's never-initialized binding does.
    let source = "function f(): number {\n  let s = 0;\n  for (const x of (() => { const g = (): number => x; return [1, 2]; })()) s += x;\n  return s;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("{ let #head_0: number | undefined = undefined; let #ready_1: boolean = false; for (const x: number of"),
        "{body}"
    );
    assert!(
        body.contains(&format!(
            "const g: () => number = closure => seq({}; (#head_0 viewed number))",
            guard("x", "#ready_1")
        )),
        "{body}"
    );
    assert!(!body.contains("#ready_1 = true"), "{body}");
    // A `for…in`'s object, a pattern's names (each its own slot), a write
    // of a `let` head, a label's loop.
    let source = "const o = { a: 1 };\nfunction f(): string {\n  let s = \"\";\n  for (const k in (() => { const g = (): string => k; return o; })()) s += k;\n  return s;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("{ let #head_0: string | undefined = undefined; let #ready_1: boolean = false; { let #for_in_2"), "{body}");
    let source = "function f(): number {\n  let s = 0;\n  for (const [a, b] of (() => { const g = (): number => a + b; return [[1, 2]]; })()) s += a + b;\n  return s;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("let #head_0: number | undefined = undefined; let #ready_1: boolean = false; let #head_2: number | undefined = undefined; let #ready_3: boolean = false;"), "{body}");
    assert!(body.contains("const a: number = "), "{body}");
    let source = "function f(): number {\n  let s = 0;\n  for (let x of (() => { const g = (): void => { x = 5; }; return [1]; })()) s += x;\n  return s;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains(&format!(
            "{{ const #assigned_2: number | undefined = 5; {}; #head_0 = #assigned_2 }}",
            guard("x", "#ready_1")
        )),
        "{body}"
    );
    let source = "function f(): number {\n  let s = 0;\n  outer: for (const x of (() => { const g = (): number => x; return [1, 2]; })()) { for (const y of [1]) { if (y > 0) continue outer; } s += x; }\n  return s;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("let #head_1: number | undefined = undefined"),
        "{body}"
    );
    // A loop whose head's names no closure of its value reads: no block.
    let source = "function f(): number {\n  let s = 0;\n  for (const x of (() => [1, 2])()) s += x;\n  return s;\n}\n";
    assert!(!body_of(&lowered(source), "f").contains("#head_"));
    // The loop's own reads of the name are its binding's, not viewed as
    // the slot's: the slot's widening is the guard's alone.
    let source = "function f(): number {\n  let s = 0;\n  for (const x of (() => { const g = (): number => x; return [1, 2]; })()) s += x;\n  return s;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("{ s = (s Add x) }"), "{body}");
}

#[test]
fn a_loop_head_closure_in_a_program_with_errors_adds_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026): an error in the closure of the
    // head, and a direct read of the name in its own value (TS2448).
    let source = "function f(): number {\n  let s = 0;\n  for (const x of (() => { const g = (): number => x + missing; return [1]; })()) s += x;\n  for (const y of [y]) s += 1;\n  return s;\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    assert!(found.len() >= 2, "{found:#?}");
    // A head's name whose type has no lowering: no guard, the refusal of
    // the name (and of its value's closure) the root of the closure's
    // read.
    let source = "function f(): number {\n  let s = 0;\n  for (const x of (() => { const g = (): unknown => x; return [1 as unknown as symbol]; })()) s += 1;\n  return s;\n}\n";
    assert_eq!(
        located(source),
        [
            ("x".to_string(), not_lowered("the type `symbol`")),
            (
                "() => { const g = (): unknown => x; return [1 as unknown as symbol]; }"
                    .to_string(),
                not_lowered("the type `symbol[]`")
            ),
        ]
    );
    // One of a written `any`: row `any-ban`'s error at the keyword
    // (STC0065, PRF-015) roots its type, the loop's and the read's alike.
    let source = "function f(): number {\n  let s = 0;\n  for (const x of (() => { const g = (): number => x; return [1 as any]; })()) s += 1;\n  return s;\n}\n";
    assert_eq!(
        located(source),
        [(
            "any".to_string(),
            "The type 'any' is excluded from this language profile.".to_string()
        )]
    );
}

#[test]
fn many_guarded_heads_lower_in_linear_time() {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};
    let mut source = String::new();
    for i in 0..3_000 {
        let _ = writeln!(
            source,
            "function f{i}(): number {{ let s = 0; for (const x of (() => {{ const g = (): number => x; return [{i}]; }})()) s += x; return s; }}"
        );
    }
    let started = Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_loop_inside_a_guarded_heads_value_ends_its_own_guards_alone() {
    // (INT-072, review round 1.) An inner loop, guarded or not, in the
    // outer head's iterated value: the outer name read after it is still
    // the outer slot's, tested.
    for source in [
        "function f(): number {\n  let n = 0;\n  let h: () => number = () => 0;\n  for (const x of (() => { for (const q of [1, 2]) n += q; h = (): number => x; return [2]; })()) {}\n  return n;\n}\n",
        "function f(): number {\n  let n = 0;\n  let h: () => number = () => 0;\n  for (const x of (() => { for (const k in { a: 1 }) n += k.length; h = (): number => x; return [2]; })()) {}\n  return n;\n}\n",
        "function f(): number {\n  let n = 0;\n  let h: () => number = () => 0;\n  for (const x of (() => { for (const y of (() => { const g = (): number => y; return [1]; })()) n += y; h = (): number => x; return [2]; })()) {}\n  return n;\n}\n",
    ] {
        let body = body_of(&lowered(source), "f");
        assert!(body.contains("h = closure => seq("), "{source}\n{body}");
        assert!(body.contains("#head_0 viewed number"), "{source}\n{body}");
    }
}

#[test]
fn a_guarded_heads_write_used_as_a_value_tests_before_its_store() {
    // (INT-072, review round 1.) `(a = 3)` in a closure of the head's value.
    let source = "function f(): number {\n  let s = 0;\n  for (let a of (() => { const g = (): number => (a = 3); return [1]; })()) s += a;\n  return s;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains(&format!("{}; #head_0 = #assigned_", guard("a", "#ready_1"))),
        "{body}"
    );
}

#[test]
fn a_guarded_head_is_as_deep_as_its_tree() {
    // (INT-072, review round 2.) The loop of a guarded head is a level
    // below the block of the head's slots: its body's statements a level
    // deeper than a plain loop's.
    let threshold = |head: &str| {
        let height = "lowered expression nesting exceeds the compiler limit";
        let mut first = None;
        for count in 1_000..1_024 {
            let source = format!(
                "function main(): number {{ for (const x of {head}) {{{}const v = 1;{}}} return 1; }}",
                "{".repeat(count),
                "}".repeat(count)
            );
            let (_, diagnostics) = common::typecheck_to_typed_ast(&source, FILE);
            let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
            if messages.iter().any(|message| message.contains(height)) {
                first.get_or_insert(count);
            } else {
                assert!(messages.is_empty(), "{count}: {messages:?}");
            }
        }
        first.expect("a count that meets the limit")
    };
    let plain = threshold("(() => { const g = (): number => 0; return [1]; })()");
    assert_eq!(
        threshold("(() => { const g = (): number => x; return [1]; })()"),
        plain - 1
    );
}
