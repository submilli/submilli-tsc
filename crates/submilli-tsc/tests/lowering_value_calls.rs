//! The calls a value's type decides, through the API (INT-042): a call of
//! a value of a union of function types (through TypeScript's union
//! signature), of a value of a type parameter whose bound is a function
//! type (through its bound), of a union with an interface's call signature
//! and a `new` of a union (through `Object`'s signatures on the value), a
//! field that holds a union of function types, a member called by an
//! element access with a literal key, a branded primitive's brand's method
//! (JavaScript's call of `undefined`), a method through a generic
//! intersection's constraint, and an arithmetic, bitwise or relational
//! operator on a type parameter's value (through its bound). The parity
//! crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/367_*.ts` to `374_*.ts`,
//! `tests/callers.rs`); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{Diagnostic, ExprId, FileId, Member, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    at_texts(source, &diagnostics)
}

fn at_texts(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String)> {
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

/// The warning of STC0022 at a `// @ts-ignore`, which hides no error in
/// `submilli` mode (row `suppression-directives`, PRF-002).
const IGNORE_WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// The warning of STC0022 at the directive, located.
fn ignore_warning() -> (String, String) {
    ("// @ts-ignore".to_string(), IGNORE_WARNING.to_string())
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &submilli_front_end::typed_ast::TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn ids(typed_ast: &TypedAst) -> Vec<ExprId> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .collect()
}

/// The text of `source` at the span of the expression `id`.
fn text_of<'s>(source: &'s str, typed_ast: &TypedAst, id: ExprId) -> &'s str {
    let span = expr(typed_ast, id).span;
    &source[usize::try_from(span.start).unwrap()..usize::try_from(span.end).unwrap()]
}

/// The expression `id` of `typed_ast` as a text of its form: each node's
/// kind with what tells it apart, its children inside, and, of a view or a
/// call, its type.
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
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        TypedExprKind::Number(value) => value.to_string(),
        TypedExprKind::BigInt(value) => format!("{value}n"),
        TypedExprKind::String(value) => format!("{value:?}"),
        TypedExprKind::Undefined => "undefined".to_string(),
        TypedExprKind::ArrayLiteral { elements, .. } => format!(
            "[{}]",
            elements
                .iter()
                .map(|element| child(element.expr_id()))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::Cast {
            value, target_ty, ..
        } => format!("({} as {target_ty})", child(*value)),
        TypedExprKind::NonNullAssert { value } => format!("{}!: {}", child(*value), typed.ty),
        TypedExprKind::FieldAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::CallClosure { callee, args, .. } => {
            format!("call {}({}): {}", child(*callee), list(args), typed.ty)
        }
        TypedExprKind::MethodCall {
            receiver,
            iface,
            member,
            args,
            ..
        } => {
            let member = match member {
                Member::Named(name) => name.name.clone(),
                Member::CallSignature(_) => "<call>".to_string(),
                Member::ConstructSignature(_) => "<new>".to_string(),
            };
            format!(
                "{}.{iface}#{member}({}): {}",
                child(*receiver),
                list(args),
                typed.ty
            )
        }
        TypedExprKind::GenericMethodCall {
            receiver,
            iface,
            member: Member::Named(name),
            args,
            ..
        } => {
            let args: Vec<ExprId> = args.iter().map(|arg| arg.expr).collect();
            format!(
                "{}.{iface}#{}({}) generic: {}",
                child(*receiver),
                name.name,
                list(&args),
                typed.ty
            )
        }
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("{} {op:?} {}: {}", child(*lhs), child(*rhs), typed.ty)
        }
        TypedExprKind::Sequence { stmts, result } => {
            let stmts = stmts
                .iter()
                .map(|stmt| statement(typed_ast, *stmt))
                .collect::<Vec<_>>()
                .join("; ");
            format!("{{ {stmts}; }} {}", child(*result))
        }
        TypedExprKind::Ternary { cond, then_, else_ } => {
            format!("{} ? {} : {}", child(*cond), child(*then_), child(*else_))
        }
        TypedExprKind::TypeofTag { value, tag } => format!("typeof {} == {tag:?}", child(*value)),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Const {
            name, ty, value, ..
        } => {
            format!("const {}: {ty} = {}", name.name, render(typed_ast, *value))
        }
        TypedStmtKind::Expr(value) => render(typed_ast, *value),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

/// The forms of the expressions of `source` (which must lower) whose text
/// is `at`, outermost first.
fn forms_at(source: &str, at: &str) -> Vec<String> {
    let typed_ast = lowered(source);
    let mut found: Vec<(u32, String)> = ids(&typed_ast)
        .into_iter()
        .filter(|id| text_of(source, &typed_ast, *id) == at)
        .map(|id| (id.0, render(&typed_ast, id)))
        .collect();
    // A parent comes after its children.
    found.sort_by_key(|(id, _)| std::cmp::Reverse(*id));
    found.into_iter().map(|(_, form)| form).collect()
}

/// The form of the outermost expression of `source` at `at`.
fn form_at(source: &str, at: &str) -> String {
    forms_at(source, at)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no expression at `{at}` in {source}"))
}

// ---------------------------------------------------------------------
// A value of a union of function types
// ---------------------------------------------------------------------

#[test]
fn a_union_of_function_types_is_called_through_its_union_signature() {
    // The checker's union signature: each parameter what every member's
    // takes, the union of the results; the callee cast to it with no
    // check, as upstream casts it (`cast_up_to_union_signature`).
    let source = "function g(f: ((x: number) => number) | ((x: number) => string)): string {\n  return String(f(3));\n}\n";
    assert_eq!(
        form_at(source, "f(3)"),
        "call (f as (arg0: number) => number | string)(3): number | string"
    );
    // A member whose parameters the other accepts is the signature
    // (TypeScript's `getUnionSignatures`): the call passes one argument.
    let source =
        "function g(f: ((x: number) => number) | (() => number)): number {\n  return f(5);\n}\n";
    assert_eq!(
        form_at(source, "f(5)"),
        "call (f as (arg0: number) => number)(5): number"
    );
    // The callee first, then the arguments; an element and a narrowed
    // read are called as any value of the union.
    let source = "function g(fs: (((x: number) => number) | ((x: number) => string))[], h: ((x: number) => number) | string): string {\n  if (typeof h === \"string\") {\n    return h;\n  }\n  return String(fs[0](1)) + String(h(2));\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<String> = ids(&typed_ast)
        .into_iter()
        .filter(|id| {
            matches!(
                expr(&typed_ast, *id).kind,
                TypedExprKind::CallClosure { .. }
            )
        })
        .map(|id| text_of(source, &typed_ast, id).to_string())
        .collect();
    assert_eq!(calls, ["fs[0](1)", "h(2)"]);
    assert!(form_at(source, "fs[0](1)").starts_with("call (<IndexAccess> as (arg0: number) =>"));
    // `h` narrowed to its function type is no union: called as it is read.
    assert!(form_at(source, "h(2)").starts_with("call <Narrowed>(2)"));
}

#[test]
fn a_union_the_contract_does_not_tell_apart_is_called_as_its_function() {
    // Two function types that differ by their parameters' names only are
    // one function type in the contract: its value is called as it is,
    // with no cast (and never through `Object`'s call signature).
    let source = "function h(fs: (((x: number) => number) | ((y: number) => number))[]): number {\n  return fs[0](1);\n}\n";
    assert_eq!(form_at(source, "fs[0](1)"), "call <IndexAccess>(1): number");
    // Type arguments to such a call are the pin's error (TS2558), which a
    // directive does not hide and which covers the call's refusal.
    let source = "function g(f: ((x: number) => number) | ((x: number) => string)): string {\n  // @ts-ignore\n  return String(f<number>(1));\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "number".to_string(),
                "Expected 0 type arguments, but got 1.".to_string()
            ),
            ignore_warning(),
        ]
    );
}

#[test]
fn a_union_under_a_non_null_assertion_is_called_through_its_signature() {
    let source = "function g(f: ((x: number) => number) | ((x: number) => string) | undefined): string {\n  return String(f!(2));\n}\n";
    assert_eq!(
        form_at(source, "f!(2)"),
        "call (f!: ((arg0: number) => number) | ((arg0: number) => string) as (arg0: number) => number | string)(2): number | string"
    );
}

#[test]
fn a_union_with_an_interfaces_call_signature_is_called_through_objects() {
    // `StringConstructor` is no function: whatever object the value is,
    // its own call signature (upstream's `union_has_interface_member`).
    let source = "function f(g: StringConstructor | ((s: string) => string)): string {\n  return g(\"x\");\n}\n";
    assert_eq!(
        form_at(source, "g(\"x\")"),
        "g.submilli:prelude#Object#<call>(\"x\"): string"
    );
    let source = "function f(g: StringConstructor | NumberConstructor): string {\n  return String(g(\"1\"));\n}\n";
    assert_eq!(
        form_at(source, "g(\"1\")"),
        "g.submilli:prelude#Object#<call>(\"1\"): number | string"
    );
}

#[test]
fn a_new_of_a_union_constructs_through_objects() {
    // Whatever constructor the value holds constructs it in JavaScript:
    // `Object`'s construct signature on the value (CD-015), through the
    // checker's union construct signature (an omitted optional parameter
    // is `undefined`, INT-037), of the union of the instances; a type
    // parameter's value viewed through its bound; a value that is no
    // binding; a value asserted present.
    for (source, new, form) in [
        (
            "function make(c: typeof TextEncoder | typeof TextDecoder): number {\n  const v = new c();\n  return 1;\n}\n",
            "new c()",
            "c.submilli:prelude#Object#<new>(): TextDecoder | TextEncoder",
        ),
        (
            "function make(c: typeof RegExp | typeof TextEncoder): string {\n  return String(new c(\"x\"));\n}\n",
            "new c(\"x\")",
            "c.submilli:prelude#Object#<new>(\"x\", undefined): RegExp | TextEncoder",
        ),
        (
            "function make<C extends typeof TextEncoder | typeof TextDecoder>(c: C): number {\n  const v = new c();\n  return 1;\n}\n",
            "new c()",
            "<Narrowed>.submilli:prelude#Object#<new>(): TextDecoder | TextEncoder",
        ),
        (
            "function make(b: boolean): number {\n  const v = new (b ? TextEncoder : TextDecoder)();\n  return 1;\n}\n",
            "new (b ? TextEncoder : TextDecoder)()",
            "b ? TextEncoder : TextDecoder.submilli:prelude#Object#<new>(): TextDecoder | TextEncoder",
        ),
        (
            "function make(c: typeof RegExp | typeof TextEncoder): string {\n  return String(new c(\"x\", \"g\"));\n}\n",
            "new c(\"x\", \"g\")",
            "c.submilli:prelude#Object#<new>(\"x\", \"g\"): RegExp | TextEncoder",
        ),
        (
            "function make(c: (typeof TextEncoder | typeof TextDecoder) | undefined): number {\n  const v = new c!();\n  return 1;\n}\n",
            "new c!()",
            "c!: TextDecoderConstructor | TextEncoderConstructor.submilli:prelude#Object#<new>(): TextDecoder | TextEncoder",
        ),
    ] {
        assert_eq!(form_at(source, new), form, "{source}");
    }
}

#[test]
fn a_new_of_a_union_the_pin_rejects_is_the_pins_error() {
    // A member with no construct signature (TS2351), and a union of call
    // signatures returning `void`, which TypeScript constructs as `any`
    // (TS7009, and TS2345 at the argument no member takes), each under
    // `@ts-ignore`, which hides none (row `suppression-directives`): the
    // checker's errors cover the `new`, which has no signature to
    // construct through.
    for (source, errors) in [
        (
            "function make(c: typeof TextEncoder | (() => number)): number {\n  // @ts-ignore\n  const v = new c();\n  return 1;\n}\n",
            &[("c", "This expression is not constructable.")][..],
        ),
        (
            "function make(f: ((x: number) => void) | ((x: string) => void)): number {\n  // @ts-ignore\n  const v = new f(1);\n  return 1;\n}\n",
            &[
                (
                    "new f(1)",
                    "'new' expression, whose target lacks a construct signature, implicitly has an 'any' type.",
                ),
                (
                    "1",
                    "Argument of type '1' is not assignable to parameter of type 'never'.",
                ),
            ][..],
        ),
    ] {
        let mut expected: Vec<(String, String)> = errors
            .iter()
            .map(|(at, error)| (at.to_string(), error.to_string()))
            .collect();
        expected.push(ignore_warning());
        assert_eq!(located(source), expected, "{source}");
    }
}

#[test]
fn a_new_of_a_union_with_type_arguments_is_its_instantiated_signature() {
    // TypeScript's union signature takes a generic member's type arguments
    // (`Map`'s), which JavaScript does not see: the signature the checker
    // instantiated (INT-043's review, round 1). Type arguments the pin
    // rejects are its error (TS2558), which a directive does not hide.
    // (`Map` is a class since SUB-489, INT-123, with no constructor value
    // beside it: `typeof Map` is a class's constructor type, refused as
    // the script's `typeof C` is, row `construct-signatures`. No generic
    // constructor value of the global scope is left.)
    let source = "function make(c: typeof TextEncoder | typeof TextDecoder): number {\n  // @ts-ignore\n  const v = new c<number>();\n  return 1;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "number".to_string(),
                "Expected 0 type arguments, but got 1.".to_string()
            ),
            ignore_warning(),
        ],
        "{source}"
    );
    let (_, diagnostics) = common::typecheck_to_typed_ast(
        "function make(c: typeof Map | typeof TextEncoder): number {\n  const v = new c<string, number>();\n  return 1;\n}\n",
        FILE,
    );
    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        [
            "this compiler cannot lower the type `TextEncoderConstructor | typeof Map` to the runtime's typed AST yet"
        ]
    );
}

#[test]
fn a_field_of_a_union_of_function_types_is_called_through_its_signature() {
    // One group: the field's read, then the cast.
    let source = "interface H {\n  f: ((x: number) => number) | ((x: number) => string);\n}\nfunction k(h: H): string {\n  return String(h.f(5));\n}\n";
    assert_eq!(
        form_at(source, "h.f(5)"),
        "call (h.f as (arg0: number) => number | string)(5): number | string"
    );
    // A dispatch: the objects' held callee, asserted present, then cast to
    // the signature of their member.
    let source = "type O = { toUpperCase: (() => string) | (() => number) };\nfunction f(x: string | O): string | number {\n  return x.toUpperCase();\n}\n";
    let form = form_at(source, "x.toUpperCase()");
    assert!(
        form.contains(
            "call (#callee_1!: (() => number) | (() => string) as () => number | string)(): number | string"
        ),
        "{form}"
    );
}

#[test]
fn a_union_whose_signature_binds_arguments_binds_them_and_a_generic_one_is_refused() {
    // An optional parameter left out is no argument of a function's value
    // (INT-459), a rest parameter's arguments are packed (INT-037), through
    // the union's signature and through `Object`'s call signature (`String`'s optional value).
    for (source, call, form) in [
        (
            "function g(f: ((x?: number) => number) | ((x?: number) => string)): number | string {\n  return f();\n}\n",
            "f()",
            "call ((f as (arg0?: number) => number | string) as () => number | string)(): number | string",
        ),
        (
            "function g(f: StringConstructor | ((s?: string) => string)): string {\n  return f();\n}\n",
            "f()",
            "f.submilli:prelude#Object#<call>(undefined): string",
        ),
        (
            "function g(f: ((...xs: number[]) => number) | ((...xs: number[]) => string)): string {\n  return String(f(1));\n}\n",
            "f(1)",
            "call (f as (...arg0: number[]) => number | string)([1]): number | string",
        ),
    ] {
        assert_eq!(located(source), [], "{source}");
        assert_eq!(form_at(source, call), form, "{source}");
    }
    // A union of generic functions has a generic signature: its call is
    // rejected (STC0036, row `generic-value-conversions`, INT-048), and its
    // type lowers, as a generic function type inside another does
    // (INT-049); a package's value of one is rejected at its call
    // (`lowering_generic_calls.rs`).
    let source =
        "function g(f: (<T>(x: T) => T) | (<T>(x: T) => T)): number {\n  return f(1);\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "f(1)".to_string(),
                "a call of a value of the union type `(<T>(x: T) => T) | (<T>(x: T) => T)`, which has the generic member `<T>(x: T) => T`".to_string()
            ),
        ]
    );
}

// ---------------------------------------------------------------------
// A value of a type parameter whose bound is a function type
// ---------------------------------------------------------------------

#[test]
fn a_value_of_a_type_parameter_is_called_through_its_bound() {
    let source = "function apply<F extends (x: number) => number>(f: F, n: number): number {\n  return f(n);\n}\n";
    assert_eq!(
        form_at(source, "f(n)"),
        "call (f as F & (arg0: number) => number)(n): number"
    );
    // A bound that is a union: TypeScript reads the value as its bound
    // where it is called (`getNarrowableTypeForReference`), then the
    // union's signature.
    let source = "function either<F extends ((x: number) => number) | ((x: number) => string)>(f: F): string {\n  return String(f(4));\n}\n";
    assert_eq!(
        form_at(source, "f(4)"),
        "call (<Narrowed> as (arg0: number) => number | string)(4): number | string"
    );
}

// ---------------------------------------------------------------------
// A member called by an element access with a literal key
// ---------------------------------------------------------------------

#[test]
fn a_member_named_by_a_literal_key_is_called_as_its_property_access() {
    let source = "function up(s: string): string {\n  return s[\"toUpperCase\"]();\n}\n";
    let typed_ast = lowered(source);
    let call = ids(&typed_ast)
        .into_iter()
        .find(|id| matches!(expr(&typed_ast, *id).kind, TypedExprKind::MethodCall { .. }))
        .unwrap();
    assert_eq!(
        render(&typed_ast, call),
        "s.submilli:prelude#String#toUpperCase(): string"
    );
    // The member's name is the key's text, at the key.
    let TypedExprKind::MethodCall {
        member: Member::Named(name),
        ..
    } = &expr(&typed_ast, call).kind
    else {
        panic!("a method call");
    };
    let at =
        &source[usize::try_from(name.span.start).unwrap()..usize::try_from(name.span.end).unwrap()];
    assert_eq!(at, "\"toUpperCase\"");
    // A no-substitution template and a key in parentheses name it too; a
    // field's function is called as its read.
    assert_eq!(
        form_at(
            "function f(xs: number[]): number {\n  return xs[`indexOf`](3);\n}\n",
            "xs[`indexOf`](3)"
        ),
        "xs.submilli:prelude#Array#indexOf(3, 0) generic: number"
    );
    assert_eq!(
        form_at(
            "function f(s: string): string {\n  return s[(\"trim\")]();\n}\n",
            "s[(\"trim\")]()"
        ),
        "s.submilli:prelude#String#trim(): string"
    );
    assert_eq!(
        form_at(
            "type O = { g: (x: number) => number };\nfunction f(o: O): number {\n  return o[\"g\"](4);\n}\n",
            "o[\"g\"](4)"
        ),
        "call o.g(4): number"
    );
    // A union's values decide it, as the property access's.
    let form = form_at(
        "function f(v: string | number): string {\n  return v[\"toString\"]();\n}\n",
        "v[\"toString\"]()",
    );
    assert!(form.contains("typeof #member_0 == String"), "{form}");
    // A key that names no property: the pin's error, which a directive
    // does not hide, covers the read of its `any`.
    let source = "function f(o: { a: () => number }): number {\n  // @ts-ignore\n  return o[\"nope\"]();\n}\n";
    assert_eq!(
        located(source)
            .into_iter()
            .map(|(_, message)| message)
            .collect::<Vec<_>>(),
        [
            "Element implicitly has an 'any' type because expression of type '\"nope\"' can't be used to index type '{ a: () => number; }'.",
            IGNORE_WARNING,
        ]
    );
    // A key of a number names an element: called as its value is read.
    assert_eq!(
        form_at(
            "function f(t: [(x: number) => number]): number {\n  return t[0](2);\n}\n",
            "t[0](2)"
        ),
        "call <IndexAccess>(2): number"
    );
}

// ---------------------------------------------------------------------
// A branded primitive's brand's method
// ---------------------------------------------------------------------

#[test]
fn a_call_of_a_brands_method_is_a_call_of_undefined() {
    // The primitive has no such method: JavaScript reads `undefined` and
    // its call throws `TypeError`, after the receiver. (A required method
    // of a brand is of type `undefined`, whose call is an error: row
    // `brand-member`, O-135.)
    let source = "interface I {\n  m?(n: number): number;\n}\nfunction f(x: string & I, k: number): number {\n  return x.m!(k);\n}\n";
    assert_eq!(
        form_at(source, "x.m!(k)"),
        "call { const #member_0: string & I = x; } undefined!: (arg0: number) => number(k): number"
    );
    // Beside objects that have it: the string's `undefined`, the objects'
    // function, asserted present, then called.
    let source = "interface I {\n  m?(): number;\n}\nfunction f(x: (string & I) | I): number {\n  return x.m!();\n}\n";
    let form = form_at(source, "x.m!()");
    assert!(
        form.contains(
            "typeof #member_0 == String ? undefined : (#member_0 as I).m!: () => number(): number"
        ),
        "{form}"
    );
}

// ---------------------------------------------------------------------
// A method through a generic intersection's constraint
// ---------------------------------------------------------------------

#[test]
fn a_dispatch_calls_a_generic_intersections_field_through_its_constraint() {
    // Its objects' function held through their view as their constraint,
    // a number's method in its branch (I-186).
    let source = "function cf<T extends { toFixed(): string }>(x: (T & { e?: number }) | number): string {\n  return x.toFixed();\n}\n";
    let form = form_at(source, "x.toFixed()");
    assert!(
        form.contains("const #callee_1: (() => string) | undefined = typeof #member_0 == Number ? undefined : (#member_0 as T & { e?: number } & { e?: number; toFixed: () => string }).toFixed;"),
        "{form}"
    );
    assert!(
        form.contains("call #callee_1!: () => string(): string"),
        "{form}"
    );
}

#[test]
fn a_method_of_a_generic_intersections_constraint_is_its_fields_function() {
    let source = "interface M {\n  m(n: number): number;\n}\nfunction f<T extends M>(x: T & { e?: number }): number {\n  return x.m(4);\n}\n";
    assert_eq!(
        form_at(source, "x.m(4)"),
        "call (x as T & { e?: number } & { e?: number; m: (arg0: number) => number }).m(4): number"
    );
}

// ---------------------------------------------------------------------
// An operator on a type parameter's value
// ---------------------------------------------------------------------

#[test]
fn an_operator_reads_a_type_parameters_value_through_its_bound() {
    let source = "function f<T extends number>(t: T): number {\n  return t * 2;\n}\n";
    assert_eq!(form_at(source, "t * 2"), "(t as T & number) Mul 2: number");
    let source = "function f<T extends bigint>(t: T): bigint {\n  return t - 1n;\n}\n";
    assert_eq!(
        form_at(source, "t - 1n"),
        "(t as T & bigint) Sub 1n: bigint"
    );
    // A relational comparison too; an equality takes its operands as they
    // are.
    let source = "function f<T extends number>(t: T): boolean {\n  return t < 2 && t === 1;\n}\n";
    assert_eq!(form_at(source, "t < 2"), "(t as T & number) Lt 2: boolean");
    // Each relation (review round 2).
    let relations =
        "function f<T extends number>(t: T): boolean {\n  return t > 2 || t <= 1 || t >= 5;\n}\n";
    assert_eq!(
        form_at(relations, "t > 2"),
        "(t as T & number) Gt 2: boolean"
    );
    assert_eq!(
        form_at(relations, "t <= 1"),
        "(t as T & number) Le 1: boolean"
    );
    assert_eq!(
        form_at(relations, "t >= 5"),
        "(t as T & number) Ge 5: boolean"
    );
    assert_eq!(form_at(source, "t === 1"), "t Eq 1: boolean");
    // A value narrowed to a primitive by `typeof` (a generic
    // intersection), through its constraint.
    let source = "function f<T>(t: T): number {\n  if (typeof t === \"number\") {\n    return t * 2;\n  }\n  return 0;\n}\n";
    assert!(form_at(source, "t * 2").starts_with("(<Narrowed> as T & number & number) Mul 2"));
}

#[test]
fn an_assignment_or_an_update_reads_a_type_parameters_value_through_its_bound() {
    let source =
        "function f<T extends number>(t: T): number {\n  let n = 1;\n  n += t;\n  return n;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        ids(&typed_ast)
            .into_iter()
            .any(|id| render(&typed_ast, id) == "n Add (t as T & number): number")
    );
    let source = "function f<T extends number>(x: T | number): number {\n  ++x;\n  return x;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        ids(&typed_ast)
            .into_iter()
            .any(|id| render(&typed_ast, id) == "<Unary> Add 1: number")
    );
    // (`+x`, `++`'s ToNumeric, takes the value as it is, PRF-034; `--x`,
    // whose operator converts, reads it through its bound.)
    let source = "function f<T extends number>(x: T | number): number {\n  --x;\n  return x;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        ids(&typed_ast)
            .into_iter()
            .any(|id| render(&typed_ast, id) == "(x as number | T & number) Sub 1: number")
    );
    // A property's postfix update holds that number too.
    let source =
        "function f<T extends number>(o: { n: T | number }): number {\n  return o.n++;\n}\n";
    let form = form_at(source, "o.n++");
    assert!(
        form.contains("const #updated_1: number = <Unary>;")
            && form.contains("#updated_1 Add 1: number"),
        "{form}"
    );
    // A bound of bigints: TypeScript types the update `number` (by the
    // type parameter, `getUnaryResultType`), where the run adds `1n`:
    // rejected by row `generic-update-kind`'s STC0070 (O-144, PRF-003),
    // which covers the lowering's refusal (review round 2); of a name, a
    // property and an element.
    for update in ["++x", "o.n++", "xs[0]--"] {
        let source = format!(
            "function f<T extends bigint>(x: T, o: {{ n: T }}, xs: T[]): void {{\n  {update};\n}}\n"
        );
        let operator = if update.contains("++") { "++" } else { "--" };
        assert_eq!(
            located(&source),
            [(
                update.to_string(),
                format!(
                    "TypeScript types '{operator}' of 'T' as 'number', though a value may be a bigint; this is excluded from this language profile."
                )
            )],
            "{update}"
        );
    }
    // A bound of numbers and bigints is no one kind: rejected so too.
    let source = "function f<T extends number | bigint>(x: T): void {\n  ++x;\n}\n";
    assert_eq!(
        located(source),
        [(
            "++x".to_string(),
            "TypeScript types '++' of 'T' as 'number', though a value may be a bigint; this is excluded from this language profile.".to_string()
        )]
    );
}

#[test]
fn an_operator_on_a_bound_it_does_not_take_is_the_pins_error() {
    // `T extends unknown` has no number to read: the pin rejects the
    // operator (TS2362), which a directive does not hide and which covers
    // the lowering's refusal.
    let source = "function f<T>(t: T): number {\n  // @ts-ignore\n  return t * 2;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "t".to_string(),
                "The left-hand side of an arithmetic operation must be of type 'any', 'number', 'bigint' or an enum type.".to_string()
            ),
            ignore_warning(),
        ]
    );
}

#[test]
fn a_call_by_type_keeps_a_types_limit_at_its_call() {
    // A union signature whose result is a type deeper than the contract's
    // limit fails at the call, as any type does.
    let mut nested = String::from("number");
    for _ in 0..600 {
        nested = format!("{{ a: {nested} }}");
    }
    let source = format!(
        "function g(f: ((x: number) => {nested}) | ((x: number) => string)): number {{\n  f(1);\n  return 0;\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("limit")),
        "{diagnostics:#?}"
    );
}

// ---------------------------------------------------------------------
// The tree's height
// ---------------------------------------------------------------------

/// The fewest blocks around the statement `statement` of a function of
/// the parameters `parameters` at which the lowering reports the tree's
/// height limit, scanning the counts near it: below it the script lowers,
/// and at no count is the tree invalid (the validator's internal failure
/// would say a view's level was not counted).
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
        assert!(
            messages.iter().all(|message| !message.contains("internal")),
            "{count}: {messages:?}"
        );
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
fn each_view_of_a_call_by_type_is_a_level_of_the_tree() {
    // A call of a plain function value; the cast of a union to its
    // signature is a level more, and so is a type parameter's view through
    // its bound.
    let plain = height_threshold("(p: (x: number) => number)", " const v = p(1); ");
    let union = height_threshold(
        "(p: ((x: number) => number) | ((x: number) => string))",
        " const v = p(1); ",
    );
    assert_eq!(union, plain - 1);
    let bound = height_threshold(
        "<F extends (x: number) => number>(p: F)",
        " const v = p(1); ",
    );
    assert_eq!(bound, plain - 1);
    // A field's union: its read, then the cast.
    let field = height_threshold("(h: { f: (x: number) => number })", " const v = h.f(1); ");
    let field_union = height_threshold(
        "(h: { f: ((x: number) => number) | ((x: number) => string) })",
        " const v = h.f(1); ",
    );
    assert_eq!(field_union, field - 1);
    // A dispatch's objects' field: the held callee asserted, then the
    // cast, in the branch, which is no deeper than the chain that holds
    // the callee: the same bound (upstream's back end takes it there,
    // `limits.rs`), and no level left uncounted.
    let dispatched = height_threshold(
        "(x: string | { toUpperCase: () => string })",
        " const v = x.toUpperCase(); ",
    );
    let dispatched_union = height_threshold(
        "(x: string | { toUpperCase: (() => string) | (() => number) })",
        " const v = x.toUpperCase(); ",
    );
    assert_eq!(dispatched_union, dispatched);
    // A brand's call of `undefined`, one group: the dispatch's chain a
    // level below it, the branch's held `undefined` and its call a level
    // below that, the assertion and the read below them: the read four
    // levels below the call, where a plain field's call has its receiver
    // two below (upstream's back end takes it at its bound,
    // `submilli-tsc-contract-parity/tests/limits.rs`).
    let field_call = height_threshold("(x: { m: () => number })", " const v = x.m(); ");
    let brand = height_threshold("(x: string & { m?(): number })", " const v = x.m!(); ");
    assert_eq!(brand, field_call - 2);
    // Beside objects that have it: no level of it is left uncounted.
    height_threshold(
        "(x: (string & { m?(): number }) | { m(): number })",
        " const v = x.m!(); ",
    );
    // An update holds its read converted, which no view is a level of.
    let postfix = height_threshold("(o: { n: number })", " const v = o.n++; ");
    let generic_postfix = height_threshold(
        "<T extends number>(o: { n: T | number })",
        " const v = o.n++; ",
    );
    assert_eq!(generic_postfix, postfix);
    // A `new` of a union's value is `Object`'s construct signature on the
    // value, as one constructor's is its own (INT-043); through a bound,
    // the receiver's view a level more.
    let one = height_threshold("(c: typeof RegExp)", " const v = new c(\"x\"); ");
    let union_new = height_threshold(
        "(c: typeof RegExp | typeof TextEncoder)",
        " const v = new c(\"x\"); ",
    );
    assert_eq!(union_new, one);
    let bounded_new = height_threshold(
        "<C extends typeof RegExp | typeof TextEncoder>(c: C)",
        " const v = new c(\"x\"); ",
    );
    assert_eq!(bounded_new, one - 1);
    // An operand's view through its bound.
    let number = height_threshold("(t: number)", " const v = t * 2; ");
    let generic = height_threshold("<T extends number>(t: T)", " const v = t * 2; ");
    assert_eq!(generic, number - 1);
}

#[test]
fn a_generic_and_a_plain_function_reduced_away_where_a_reference_narrows_is_refused() {
    // I-247's kind (INT-050's review, round 4): TypeScript types `c ?
    // load : plain` (and `m ?? plain`, `m ??= load`) as the plain function
    // type it reduces the generic one into; a variable, a property or a
    // `??=` target the value is assigned to reads as that type, so a
    // generic function would run there with no type arguments: refused
    // (D-339's fail-safe, owner INT-047). Where nothing narrows (an
    // argument, a returned value, a literal's part) it lowers
    // (`tests/lowering/466_*`).
    let header = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction plain(key: string): number | undefined {\n  return -1;\n}\ntype LP = typeof load | typeof plain;\n";
    let reduced = "(arg0: string) => number | undefined";
    for (body, at, what) in [
        (
            "const r: LP = c ? load : plain;\n  return 0;",
            "c ? load : plain",
            "a conditional",
        ),
        (
            "let r: LP = plain;\n  r = c ? load : plain;\n  return 0;",
            "c ? load : plain",
            "a conditional",
        ),
        (
            "const o: { f: LP } = { f: plain };\n  o.f = c ? load : plain;\n  return 0;",
            "c ? load : plain",
            "a conditional",
        ),
        (
            "const m: typeof load | undefined = c ? load : undefined;\n  const r: LP = m ?? plain;\n  return 0;",
            "m ?? plain",
            "the operator `??`",
        ),
        (
            "let l: typeof load | typeof plain | undefined = undefined;\n  const r: LP = (l ??= load);\n  return 0;",
            "l ??= load",
            "the operator `??=`",
        ),
        // `||` (review round 8).
        (
            "const m: typeof load | undefined = c ? load : undefined;\n  const r: LP = m || plain;\n  return 0;",
            "m || plain",
            "the operator `||`",
        ),
        // An object literal's property, which keeps the checker's field
        // type, and a closure's return of an inferred return type (review
        // round 5).
        (
            "const o: { f: typeof load } | { f: typeof plain } = { f: c ? load : plain };\n  return 0;",
            "c ? load : plain",
            "a conditional",
        ),
        (
            "const p: (c: boolean) => LP = (c) => {\n    return c ? load : plain;\n  };\n  return 0;",
            "c ? load : plain",
            "a conditional",
        ),
    ] {
        let source = format!("{header}function main(c: boolean): number {{\n  {body}\n}}\n");
        assert_eq!(
            located(&source),
            [(
                at.to_string(),
                not_lowered(&format!("{what} of the type `{reduced}`"))
            )],
            "{source}"
        );
    }
    // (Array literals: `an_array_literal_of_a_generic_and_a_plain_function_where_a_reference_narrows_is_refused`.)
}

#[test]
fn a_union_with_a_member_bounded_by_a_generic_function_is_refused() {
    // A member of a type parameter's type whose bound is a generic
    // function type would be called with no type arguments through the
    // union's plain signature (INT-050's review, round 9; the base ran the
    // direct form so): a dispatch group's field, two type parameters, a
    // direct parameter.
    let header = "type L = <T>(key: string) => T | undefined;\ntype P = (key: string) => number | undefined;\n";
    for (source, at, union) in [
        (
            "function go<F extends L>(v: { k: \"a\"; f: F } | { k: \"b\"; f: P }): number {\n  return v.f(\"n\") ?? -1;\n}\n",
            "v.f(\"n\")",
            "F | P",
        ),
        (
            "function go<F extends L, Q extends P>(f: F | Q): number {\n  return f(\"n\") ?? -1;\n}\n",
            "f(\"n\")",
            "F | Q",
        ),
        (
            "function go<F extends L>(f: F | P): number {\n  return f(\"n\") ?? -1;\n}\n",
            "f(\"n\")",
            "F | P",
        ),
    ] {
        let source = format!("{header}{source}");
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at, "{source}");
        assert!(
            found[0]
                .1
                .starts_with("this compiler cannot lower a call of a value of the union type `")
                && found[0].1.contains(union.split(" | ").next().unwrap()),
            "{source}\n{found:#?}"
        );
    }
    // An indexed access's member of such a bound (review round 10).
    let source = format!(
        "{header}function go<O extends {{ f: L }}>(o: O, g: O[\"f\"] | P): number {{\n  return g(\"n\") ?? -1;\n}}\n"
    );
    let found = located(&source);
    assert!(
        matches!(found.as_slice(), [(at, message)] if at == "g(\"n\")" && message.starts_with("this compiler cannot lower a call of a value of the union type `")),
        "{source}\n{found:#?}"
    );
    // A type parameter's value alone is called through its generic bound
    // (INT-049).
    lowered(&format!(
        "{header}function go<F extends L>(f: F): number {{\n  return f<number>(\"n\") ?? -1;\n}}\n"
    ));
}

#[test]
fn an_interface_of_a_generic_call_signature_beside_a_property_is_refused_where_called_plainly() {
    // INT-050's review, round 12: such an interface's value is no generic
    // function type, but called at a type of plain call signatures it runs
    // with no type arguments: at a view of a generic intersection, through
    // a plain bound, at a plain slot, at a rest of `T`, as a union callee's
    // member. Each is an error (STC0025 or the rule's STC0036), beside
    // O-46's at the interface (PRF-013). (The value is a parameter's, and
    // the intersection's optional member one `Tagged` declares: a function
    // value at `Tagged`, or a `Tagged` at `{ tag?: 1 }`, lacks an optional
    // member, row `optional-member-width`'s error, O-33, PRF-020, D-933.)
    let header = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\ninterface Tagged {\n  <T>(key: string): T | undefined;\n  t?: 1;\n}\ntype P = (k: string) => number | undefined;\n";
    for body in [
        "function tagged<F extends P>(g: F & { t?: 1 }): number {\n  return g(\"s\") ?? -1;\n}\nfunction main(t: Tagged): number {\n  return tagged(t);\n}\n",
        "function call<F extends P>(g: F): number {\n  return g(\"s\") ?? -1;\n}\nfunction main(t: Tagged): number {\n  return call(t);\n}\n",
        "function main(t: Tagged): number {\n  const f: P = t;\n  return f(\"s\") ?? -1;\n}\n",
        "function first<T extends [P]>(...a: T): number {\n  return a[0](\"s\") ?? -1;\n}\nfunction main(t: Tagged): number {\n  return first(t);\n}\n",
        "function use(f: Tagged | P): number {\n  return f(\"s\") ?? -1;\n}\n",
    ] {
        let source = format!("{header}{body}");
        let found: Vec<_> = located(&source)
            .into_iter()
            .filter(|(_, message)| message != "Interfaces with a call signature and fields are excluded from this language profile.")
            .collect();
        assert!(
            found.len() == 1 && found[0].1.contains("Tagged"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_generic_value_passed_to_a_member_of_a_union_is_refused() {
    // A union callee's argument and a write through a union receiver
    // reach the member's own slot, which may be a plain function type
    // (INT-050's review, round 8; the base ran such a value with no type
    // arguments): refused (D-339's fail-safe, INT-047), the value as it is
    // and a conditional retyped at the union signature's parameter alike.
    let header = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction plain(key: string): number | undefined {\n  return -1;\n}\ntype LP = typeof load | typeof plain;\nfunction a(f: LP): number {\n  return 0;\n}\nfunction b(f: typeof plain): number {\n  return 1;\n}\n";
    let passed = |text: &str| {
        not_lowered(&format!(
            "a value of the type `{text}`, which may hold a generic function, passed to a member of a union"
        ))
    };
    // (PRF-021, D-935: the write `o.f` through the union is row
    // `union-member-write`'s STC0075 too.)
    let union_write = (
        "o.f".to_string(),
        "'o.f' writes a member of a value of the union type '{ f: LP; } | { f: (key: string) => number | undefined; }'; a write through a union is excluded from this language profile.".to_string(),
    );
    for (body, at, expected, before) in [
        (
            "const k: typeof a | typeof b = b;\n  return k(load);",
            "load",
            passed("<T>(key: string) => T | undefined"),
            None,
        ),
        (
            "const d: { f: typeof plain } = { f: plain };\n  const o: { f: LP } | { f: typeof plain } = d;\n  o.f = load;\n  return 0;",
            "load",
            passed("<T>(key: string) => T | undefined"),
            Some(union_write),
        ),
        (
            "const k: typeof a | typeof b = b;\n  return k(c ? load : plain);",
            "c ? load : plain",
            not_lowered("a conditional of the type `(arg0: string) => number | undefined`"),
            None,
        ),
    ] {
        let source = format!("{header}function main(c: boolean): number {{\n  {body}\n}}\n");
        let mut found: Vec<(String, String)> = before.into_iter().collect();
        found.push((at.to_string(), expected));
        assert_eq!(located(&source), found, "{source}");
    }
    // To a callee of one signature it lowers.
    lowered(&format!(
        "{header}function main(c: boolean): number {{\n  return a(load) + a(c ? load : plain);\n}}\n"
    ));
}

#[test]
fn an_array_literal_of_a_generic_and_a_plain_function_where_a_reference_narrows_is_refused() {
    // The same for an array literal (INT-050's review, rounds 5 to 7).
    let header = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction plain(key: string): number | undefined {\n  return -1;\n}\ntype LP = typeof load | typeof plain;\n";
    let reduced = "(arg0: string) => number | undefined";
    // An array literal a closure of an inferred return type returns, whose
    // result is the checker's reduced type (review round 6); one of a
    // written return type lowers.
    for body in [
        "const p: () => LP[] = () => [load, plain];",
        "const p: () => LP[] = function () {\n    return [load, plain];\n  };",
        "const n = ((make: () => LP[]): number => make().length)(() => [load, plain]);",
    ] {
        let source = format!("{header}function main(): number {{\n  {body}\n  return 0;\n}}\n");
        assert_eq!(
            located(&source),
            [(
                "[load, plain]".to_string(),
                not_lowered(&format!("an array literal of type `({reduced})[]`"))
            )],
            "{source}"
        );
    }
    lowered(&format!(
        "{header}function main(): number {{\n  const p = (): LP[] => [load, plain];\n  return p().length;\n}}\n"
    ));
    // An array literal as the value of an `=` that is read, of its right
    // operand's checker type (review round 7); as a statement it lowers.
    for (body, at) in [
        (
            "let d: LP[] = [];\n  const n = (d = [load, plain]).length;",
            "[load, plain]",
        ),
        (
            "const o: { xs: LP[] } = { xs: [] };\n  const n = (o.xs = [load, plain]).length;",
            "[load, plain]",
        ),
    ] {
        let source = format!("{header}function main(): number {{\n  {body}\n  return n;\n}}\n");
        assert_eq!(
            located(&source),
            [(
                at.to_string(),
                not_lowered(&format!("an array literal of type `({reduced})[]`"))
            )],
            "{source}"
        );
    }
    lowered(&format!(
        "{header}function main(): number {{\n  let d: LP[] = [];\n  d = [load, plain];\n  return d.length;\n}}\n"
    ));
    // An array literal at an object literal's property, which keeps the
    // checker's field type (review round 5).
    let source = format!(
        "{header}function main(): number {{\n  const o: {{ a: LP[] }} | {{ a: (typeof plain)[] }} = {{ a: [load, plain] }};\n  return 0;\n}}\n"
    );
    assert_eq!(
        located(&source),
        [(
            "[load, plain]".to_string(),
            not_lowered(&format!("an array literal of type `({reduced})[]`"))
        )],
        "{source}"
    );
    // An array literal no member of whose contextual type holds its
    // elements: the pin's TS2322 at the name, which a directive no longer
    // hides, alone: the literal lowers once its variable's type is one it
    // is of (I-758).
    let source = "function g<T>(x: T): T {\n  return x;\n}\nfunction h(x: number): number {\n  return x + 1;\n}\nfunction main(): string {\n  // @ts-ignore\n  const f: typeof g | string = [g, h];\n  return \"x\";\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "f".to_string(),
                "Type '((x: number) => number)[]' is not assignable to type 'string | (<T>(x: T) => T)'."
                    .to_string()
            ),
            ignore_warning(),
        ]
    );
}

#[test]
fn many_rest_parameters_of_t_and_generic_intersections_are_linear() {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};
    // INT-050: 2,000 functions, each with a rest parameter of `T`, a
    // closure of one called with a spread in `T`'s scope, a call of a
    // `NonNullable<F>` and of a dispatched field of a type parameter's
    // type, a conditional and an array literal of a generic and a plain
    // function at a union of their types; a call of 2,000 arguments into
    // a rest parameter of `T`, an array literal of 3,000 such functions
    // and a chain of 300 such conditionals.
    let mut source = String::from(
        "function g<T>(s: readonly string[], x: T): T { return x; }\nfunction h(s: readonly string[], x: number): number { return x; }\nfunction count<T extends unknown[]>(...a: T): number { return a.length; }\nfunction isG(f: typeof g | typeof h): number { return f === g ? 1 : 0; }\n",
    );
    for i in 0..2_000 {
        let _ = writeln!(
            source,
            "function f{i}<T extends number[], F extends ((x: number) => number) | undefined, G extends () => string>(c: boolean, k: F, x: string | {{ trim: G }}, ...xs: T): number {{ const r = (...ys: T): number => ys.length; const a: (typeof g | typeof h)[] = [g, h]; return r(...xs) + k!(1) + x.trim().length + count(1, \"a\", a) + isG(c ? g : h); }}"
        );
    }
    let arguments: Vec<String> = (0..2_000).map(|i| i.to_string()).collect();
    let elements: Vec<&str> = (0..3_000)
        .map(|i| if i % 2 == 0 { "g" } else { "h" })
        .collect();
    let mut chain = String::from("h");
    for i in 0..300 {
        chain = format!(
            "(c{} ? {} : {chain})",
            i % 2,
            if i % 2 == 0 { "g" } else { "h" }
        );
    }
    let _ = writeln!(
        source,
        "function wide(c0: boolean, c1: boolean): number {{ const n = count({}); const a: (typeof g | typeof h)[] = [{}]; return n + a.length + isG({chain}); }}",
        arguments.join(", "),
        elements.join(", "),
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
fn many_calls_by_type_and_a_wide_union_are_linear() {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};
    // 4,000 functions, each with a union callee, a bounded callee, a
    // literal key's call, a method under `!` of a union, arithmetic on
    // a type parameter's value and a `new` of a union's value (INT-043);
    // and a call of a union of 300 function types.
    let mut source = String::new();
    for i in 0..4_000 {
        let _ = writeln!(
            source,
            "function f{i}<T extends number, F extends (x: number) => number>(u: ((x: number) => number) | ((x: number) => string), b: F, v: string | number, t: T, w: typeof RegExp | typeof TextEncoder): string {{ return String(u(1)) + b(2) + v[\"toString\"]() + v.toString!() + (t * 2) + String(new w(\"x\")); }}"
        );
    }
    let members: Vec<String> = (0..300).map(|i| format!("((x: number) => {i})")).collect();
    let _ = writeln!(
        source,
        "function wide(u: {}): number {{ return u(1); }}",
        members.join(" | ")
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
fn the_tables_are_the_same_in_any_order_of_calls_by_type() {
    // A union's signature, a bound's view, a brand's held `undefined`, an
    // operand's view and a `new` of a union's value (INT-043) each have
    // their runtime tests and shapes, built from the set of the script's
    // types when it is lowered: the order of the calls decides no test.
    let statements = [
        "function u(f: ((x: number[]) => bigint) | ((x: number[]) => string)): string {\n  return String(f([1]));\n}\n",
        "function b<F extends (x: { k: bigint[] }) => number>(f: F): number {\n  return f({ k: [1n] });\n}\n",
        "interface I {\n  m?(n: number[]): bigint;\n}\nfunction r(x: string & I): bigint {\n  return x.m!([2]);\n}\n",
        "function o<T extends bigint>(t: T): bigint {\n  return t * 2n;\n}\n",
        "function n(c: StringConstructor | ((s: string) => string)): string {\n  return c(\"x\");\n}\n",
        "function w<C extends typeof RegExp | typeof TextEncoder>(c: C, d: typeof RegExp | typeof TextEncoder): string {\n  return String(new c(\"x\")) + String(new d(\"y\"));\n}\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&body);
        (typed_ast.runtime_type_tests, typed_ast.shapes.len())
    };
    let first = tables(&[0, 1, 2, 3, 4, 5]);
    for order in [[5, 4, 3, 2, 1, 0], [1, 0, 5, 3, 2, 4], [2, 4, 0, 5, 1, 3]] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

#[test]
fn a_callee_that_is_no_reference_is_read_as_its_type_parameter() {
    // `g()` of a `() => F` is recorded as `F`, not narrowed to its bound
    // (TypeScript narrows a reference only): its view through its bound,
    // then the cast to the union's signature (review round 1).
    let source = "function h<F extends ((s: string) => number) | ((s: string) => string)>(g: () => F): string {\n  return String(g()(\"x\"));\n}\n";
    let form = form_at(source, "g()(\"x\")");
    assert!(
        form.starts_with("call ((call g(): F as F & (((arg0: string) => number) | ((arg0: string) => string))) as (arg0: string) => number | string)(\"x\")"),
        "{form}"
    );
    // A bound with an interface's call signature: `Object`'s, on the view.
    let source = "function m<F extends StringConstructor | ((s: string) => string)>(g: () => F): string {\n  return g()(\"y\");\n}\n";
    let form = form_at(source, "g()(\"y\")");
    assert!(
        form.contains("submilli:prelude#Object#<call>(\"y\")"),
        "{form}"
    );
    // A `new` of one: `Object`'s construct signature on the view (CD-015).
    let source = "function n<C extends typeof TextEncoder | typeof TextDecoder>(g: () => C): number {\n  const v = new (g())();\n  return 0;\n}\n";
    assert_eq!(
        form_at(source, "new (g())()"),
        "(call g(): C as C & (TextDecoderConstructor | TextEncoderConstructor)).submilli:prelude#Object#<new>(): TextDecoder | TextEncoder"
    );
}

#[test]
fn a_field_of_a_type_parameters_type_is_called_through_its_bound() {
    // (Review round 2.)
    let source =
        "function f<F extends (x: number) => number>(o: { g: F }): number {\n  return o.g(3);\n}\n";
    assert_eq!(
        form_at(source, "o.g(3)"),
        "call (o.g as F & (arg0: number) => number)(3): number"
    );
}

#[test]
fn a_string_key_that_is_an_array_index_names_an_element() {
    // A tuple's `"0"`, which the checker resolves to a property, is its
    // element, called as its value is read (review round 1).
    assert_eq!(
        form_at(
            "function f(t: [() => number]): number {\n  return t[\"0\"]();\n}\n",
            "t[\"0\"]()"
        ),
        "call <IndexAccess>(): number"
    );
    assert_eq!(
        form_at(
            "function f(t: [number, () => number]): number {\n  return t[`1`]();\n}\n",
            "t[`1`]()"
        ),
        "call <IndexAccess>(): number"
    );
}

#[test]
fn a_concatenation_reads_a_type_parameters_value_through_its_bound() {
    let source = "function f<T extends string>(t: T, u: T): string {\n  return t + u;\n}\n";
    assert_eq!(
        form_at(source, "t + u"),
        "(t as T & string) Add (u as T & string): string"
    );
}

#[test]
fn a_parts_method_and_a_fields_union_are_dispatched_by_their_groups() {
    // A part's method under `!` is the dispatch (`groups_call_methods`'
    // parts), and the objects' union of function types is called through
    // the one signature of their member (review round 1).
    let source = "function p(x: (string[] & { tag?: 1 }) | string): number {\n  return x.indexOf!(\"a\");\n}\n";
    let form = form_at(source, "x.indexOf!(\"a\")");
    assert!(form.contains("submilli:prelude#Array#indexOf"), "{form}");
    assert!(form.contains("submilli:prelude#String#indexOf"), "{form}");
    let source = "function q(x: string | { indexOf: ((s: string) => number) | ((s: string) => boolean) }): string {\n  return String(x.indexOf(\"a\"));\n}\n";
    let form = form_at(source, "x.indexOf(\"a\")");
    assert!(
        form.contains("as (arg0: string) => number | boolean)(#argument_2): number | boolean"),
        "{form}"
    );
}

#[test]
fn a_value_of_non_nullable_t_is_viewed_through_its_bound() {
    // `NonNullable<T>` (`T & {}`, the prelude's alias of a type parameter)
    // is a generic value, viewed through its base constraint as a type
    // parameter's value is (I-213, INT-050): an operand, a receiver and a
    // callee.
    for source in [
        "function f<T extends number | undefined>(t: T): number {\n  return t! + 1;\n}\n",
        "function f<T extends number | undefined>(t: T): boolean {\n  return t! < 3;\n}\n",
        "function g<T extends number | undefined>(t: T): string {\n  return t!.toFixed();\n}\n",
        "function h<F extends ((x: number) => number) | undefined>(g: F): number {\n  return g!(3);\n}\n",
    ] {
        let t = lowered(source);
        let views = (0..t.exprs_len())
            .map(|index| t.try_expr(ExprId(u32::try_from(index).unwrap())).unwrap())
            .filter(|expression| matches!(&expression.kind, TypedExprKind::Cast { check: None, target_ty: Type::Refined { original, .. }, .. } if matches!(original.as_ref(), Type::AliasRef { name, .. } if name == "NonNullable")))
            .count();
        assert_eq!(views, 1, "{source}");
    }
}

#[test]
fn a_dispatch_calls_a_script_interfaces_field_through_a_constraint() {
    // A field of the constraint's interface (`toFixed: () => string`) beside
    // a number: the objects' function held through their constraint's view
    // (review round 3); beside an object that holds it by name, the objects
    // read it by name (two readings of a field's function), and so the
    // method beside it (I-187's call form).
    let source = "interface M {\n  toFixed: () => string;\n}\nfunction f<T extends M>(x: (T & { e?: number }) | number): string {\n  return x.toFixed();\n}\n";
    let form = form_at(source, "x.toFixed()");
    assert!(
        form.contains(
            "(#member_0 as T & { e?: number } & { e?: number; toFixed: () => string }).toFixed"
        ),
        "{form}"
    );
    let source = "interface M {\n  toFixed: () => string;\n}\nfunction h<T extends M>(x: (T & { e?: number }) | { toFixed: () => string } | number): string {\n  return x.toFixed();\n}\n";
    lowered(source);
    let source = "interface M {\n  m(): number;\n}\nfunction f<T extends M>(x: (T & { e?: number }) | { m: () => number }): number {\n  return x.m();\n}\n";
    lowered(source);
    // A field's function beside an interface's method, in either order of
    // the union's members (TypeScript's, by the types' creation), is no one
    // reading of the objects: read by name off whatever object the value
    // is (I-441, INT-087, `own_calls`' plain rule).
    for declarations in [
        "type O = { m: () => number };\ninterface I {\n  m(): number;\n}\nconst o: O = { m: () => 1 };\n",
        "interface I {\n  m(): number;\n}\nconst i: I = { m: () => 1 };\ntype O = { m: () => number };\n",
    ] {
        let source =
            format!("{declarations}function f(x: O | I): number {{\n  return x.m();\n}}\n");
        assert_eq!(located(&source), [], "{source}");
    }
}

#[test]
fn a_value_of_a_type_parameter_bounded_by_an_intersection_of_function_types_is_called_by_its_overload()
 {
    // (INT-082, I-395.) Viewed through its bound, as the part whose
    // signature the call resolved to (`resolved_function_part`): directly,
    // through `?.`, and as a property.
    let source = "type Both = ((x: number) => number) & ((x: string) => number);\nfunction call<F extends Both>(f: F): number {\n  return f(1) + f(\"ab\");\n}\nfunction opt<F extends Both>(f: F | undefined): number {\n  return (f?.(1) ?? 100) + (f?.(\"ab\") ?? 100);\n}\nfunction prop<F extends Both>(o: { f: F }): number {\n  return o.f(1) + o.f(\"ab\");\n}\n";
    let typed_ast = lowered(source);
    let parts: Vec<String> = ids(&typed_ast)
        .into_iter()
        .filter_map(|id| match &expr(&typed_ast, id).kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { ty, .. },
                check: None,
                ..
            } if matches!(**ty, Type::Function { .. }) => Some(ty.to_string()),
            _ => None,
        })
        .collect();
    for part in ["(arg0: number) => number", "(arg0: string) => number"] {
        assert_eq!(
            parts.iter().filter(|found| found.as_str() == part).count(),
            3,
            "{part}: {parts:#?}"
        );
    }
}

#[test]
fn a_call_that_leaves_arguments_out_views_a_value_whose_function_may_count_them() {
    // (INT-459, I-2037.) A function that the program writes with no rest
    // parameter reads one left out as `undefined`, and is called at its own
    // parameters by the name of its `const`.
    let head = "type F = (a: string, b?: number) => number;\n";
    for (body, call, form) in [
        (
            "function g(f: F): number {\n  return f(\"x\");\n}\n",
            "f(\"x\")",
            "call (f as (arg0: string) => number)(\"x\"): number",
        ),
        // Every argument is passed: no view.
        (
            "function g(f: F): number {\n  return f(\"x\", 1);\n}\n",
            "f(\"x\", 1)",
            "call f(\"x\", 1): number",
        ),
        (
            "function g(): number {\n  const f = (a: string, b?: number): number => 1;\n  return f(\"x\");\n}\n",
            "f(\"x\")",
            "call f(\"x\", undefined): number",
        ),
        // A `let`, whose value another assignment may give, and a `const` of
        // another value's.
        (
            "function g(): number {\n  let f = (a: string, b?: number): number => 1;\n  return f(\"x\");\n}\n",
            "f(\"x\")",
            "call (f as (arg0: string) => number)(\"x\"): number",
        ),
        (
            "function g(h: F): number {\n  const f = h;\n  return f(\"x\");\n}\n",
            "f(\"x\")",
            "call (f as (arg0: string) => number)(\"x\"): number",
        ),
        // A spread whose length a run alone tells; one that fills the
        // parameters, whose call is bound to them.
        (
            "function g(f: F, t: [string, number?]): number {\n  return f(...t);\n}\n",
            "f(...t)",
            "f.submilli:prelude#Object#<call>(",
        ),
        (
            "function g(f: F, t: [string, number]): number {\n  return f(...t);\n}\n",
            "f(...t)",
            "call f(",
        ),
    ] {
        let source = format!("{head}{body}");
        assert_eq!(located(&source), [], "{source}");
        let found = form_at(&source, call);
        assert!(found.starts_with(form), "{source}: {found}");
    }
}

/// `count` optional members of a type parameter `T`, of no library type's names.
fn optional_members(count: usize) -> String {
    use std::fmt::Write as _;
    let mut members = String::new();
    for index in 0..count {
        write!(members, " m{index}?: T;").unwrap();
    }
    members
}

#[test]
fn many_calls_and_casts_by_the_forms_of_a_value_are_lowered_in_bounded_time() {
    // (INT-459.) Each call reads its own signature and arguments, and each
    // cast its own type: 4,000 of each take about two seconds.
    use std::fmt::Write as _;
    let mut source = String::new();
    for index in 0..4_000 {
        writeln!(
            source,
            "function c{index}(g: (a?: number, b?: number) => number, t: [number?]): number {{ return g(1) + g(...t); }}\nfunction m{index}<T>(u: unknown): T {{ return (u as {{ length: T; a{index}?: T }}).length; }}"
        )
        .unwrap();
    }
    // Many casts to one type of many members, which test those alone that a
    // string, an array or a function may have.
    let members = optional_members(1_000);
    writeln!(source, "type Many<T> = {{ length: T;{members} }};").unwrap();
    for index in 0..1_000 {
        writeln!(
            source,
            "function n{index}<T>(u: unknown): T {{ return (u as Many<T>).length; }}"
        )
        .unwrap();
    }
    let started = std::time::Instant::now();
    assert_eq!(located(&source), []);
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(30), "{elapsed:?}");
}

#[test]
fn a_cast_tests_by_member_what_a_value_of_no_object_may_have() {
    // (I-711, INT-459.) A string, an array or a function has none of the
    // members `m0` to `m99`: each is tested once, in the cast's whole type.
    let of = |count: usize| {
        let members = optional_members(count);
        let source = format!(
            "function f<T>(u: unknown): {{ length: T;{members} }} {{ return u as {{ length: T;{members} }}; }}"
        );
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        typed_ast.expr_ids().unwrap().count()
    };
    assert_eq!(of(100), of(1));
    // One that they may have is read and tested.
    let source =
        "function f<T>(u: unknown): { length: T; at?: T } { return u as { length: T; at?: T }; }";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(typed_ast.expr_ids().unwrap().count() > of(1));
}
