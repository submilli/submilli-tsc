//! Argument binding through the API (INT-037, D-305): the optional,
//! defaulted and rest parameters of the script's functions, closures and
//! nested functions, as upstream's front end writes them (each such
//! parameter's slot holds `undefined` too, a defaulted one is initialized
//! before the body, `parameter_default_prologues`, `parameter_inputs`,
//! `parameter_initializations`), and the calls that bind arguments to
//! them: of the script's functions, of function values, of a property that
//! holds a function, of a union's signature, of a package's function whose
//! default is an array, an object, an enum member or a constant. The parity
//! crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/375_*.ts` on); these tests
//! hold the tree's form, the refusals and programs with errors.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::{runtime, typecheck_to_typed_ast};
use submilli_front_end::typed_ast::{ClosureBody, TypedArrayElement, TypedExprKind, TypedStmtKind};
use submilli_front_end::{
    DefaultValue, Diagnostic, EnumVariantValue, ExprId, FileId, GenericParameters,
    PackageDeclaration, Param, Span, StmtId, Type, TypeKind, TypeSymbol, TypedAst, ValueKind,
    ValueSymbol,
};
use submilli_tsc::Features;
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_with_features;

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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The warning at a `// @ts-ignore`, which hides no error (row
/// `suppression-directives`, O-10, PRF-002), with the text it is at.
fn ignored() -> (String, String) {
    (
        "// @ts-ignore".to_string(),
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
            .to_string(),
    )
}

/// The source texts of `spans`.
fn spans_text(source: &str, spans: &[Span]) -> Vec<String> {
    spans
        .iter()
        .map(|span| {
            source[usize::try_from(span.start).unwrap()..usize::try_from(span.end).unwrap()]
                .to_string()
        })
        .collect()
}

/// The expression `id` as a text of its form.
fn render(t: &TypedAst, id: ExprId) -> String {
    let expression = t.try_expr(id).unwrap();
    let child = |id: ExprId| render(t, id);
    let list = |ids: &[ExprId]| {
        ids.iter()
            .map(|id| child(*id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match &expression.kind {
        TypedExprKind::Number(value) => value.to_string(),
        TypedExprKind::String(value) => format!("{value:?}"),
        TypedExprKind::Boolean(value) => value.to_string(),
        TypedExprKind::Undefined => "undefined".to_string(),
        TypedExprKind::Null => "null".to_string(),
        TypedExprKind::LocalRef { ident, .. } if t.parameter_inputs.contains(&id) => {
            format!("input({}: {})", ident.name, expression.ty)
        }
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } | TypedExprKind::FunctionRef { name, .. } => {
            name.name.clone()
        }
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Ternary { cond, then_, else_ } => format!(
            "({} ? {} : {}): {}",
            child(*cond),
            child(*then_),
            child(*else_),
            expression.ty
        ),
        TypedExprKind::Cast {
            value, target_ty, ..
        } => format!("({} as {target_ty})", child(*value)),
        TypedExprKind::Narrowed { source, .. } => {
            format!("narrowed({}: {})", child(*source), expression.ty)
        }
        TypedExprKind::Call { mangled, args, .. } => {
            format!("{}({})", mangled.as_str(), list(args))
        }
        TypedExprKind::GenericCall { mangled, args, .. } => format!(
            "{}<generic>({})",
            mangled.as_str(),
            args.iter()
                .map(|arg| format!(
                    "{}{}",
                    child(arg.expr),
                    if arg.is_generic { "*" } else { "" }
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::CallClosure { callee, args, .. } => {
            format!("call {}({})", child(*callee), list(args))
        }
        TypedExprKind::MethodCall {
            receiver,
            member,
            args,
            ..
        } => format!(
            "{}.{}({})",
            child(*receiver),
            member.key().describe(),
            list(args)
        ),
        TypedExprKind::FieldAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::ArrayLiteral {
            elements,
            element_ty,
        } => format!(
            "[{}]: {element_ty}[]",
            elements
                .iter()
                .map(|element| child(element.expr_id()))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::ObjectLiteral { members, .. } => {
            format!("{{{} members}}: {}", members.len(), expression.ty)
        }
        TypedExprKind::NumberEnumMember { variant, value, .. } => {
            format!("{}={value}", variant.name)
        }
        TypedExprKind::StringEnumMember { variant, value, .. } => {
            format!("{}={value:?}", variant.name)
        }
        TypedExprKind::Closure { .. } => "closure".to_string(),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '{', '(']).next().unwrap()
        ),
    }
}

/// The statement `id` as a text of its form.
fn render_stmt(t: &TypedAst, id: StmtId) -> String {
    let statement = t.try_stmt(id).unwrap();
    let marked = if t.parameter_initializations.contains(&id) {
        "init "
    } else {
        ""
    };
    let form = match &statement.kind {
        TypedStmtKind::Block(statements) => {
            let prologue = t
                .parameter_default_prologues
                .get(&id)
                .map(|count| format!("prologue {count} "))
                .unwrap_or_default();
            format!(
                "{prologue}{{ {} }}",
                statements
                    .iter()
                    .map(|statement| render_stmt(t, *statement))
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        }
        TypedStmtKind::AssignLocal {
            ident,
            target_ty,
            value,
            ..
        } => format!("{}: {target_ty} = {}", ident.name, render(t, *value)),
        TypedStmtKind::Return(Some(value)) => format!("return {}", render(t, *value)),
        TypedStmtKind::Return(None) => "return".to_string(),
        TypedStmtKind::Expr(value) => render(t, *value),
        TypedStmtKind::Let { name, value, .. } => {
            format!("let {} = {}", name.name, render(t, *value))
        }
        TypedStmtKind::Const { name, value, .. } => {
            format!("const {} = {}", name.name, render(t, *value))
        }
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '{', '(']).next().unwrap()
        ),
    };
    format!("{marked}{form}")
}

/// The function `name` of the tree.
fn function<'t>(t: &'t TypedAst, name: &str) -> &'t submilli_front_end::typed_ast::TypedFunction {
    t.functions
        .iter()
        .find(|function| function.name.name == name)
        .unwrap_or_else(|| panic!("no function `{name}`"))
}

/// The parameters of `params` as texts: name, flags and slot.
fn params_of(params: &[submilli_front_end::typed_ast::TypedParam]) -> Vec<String> {
    params
        .iter()
        .map(|param| {
            format!(
                "{}{}{}{}: {}",
                if param.rest { "..." } else { "" },
                param.name.name,
                if param.optional { "?" } else { "" },
                match &param.default {
                    Some(DefaultValue::Undefined) => " = undefined",
                    Some(_) => " = <other>",
                    None => "",
                },
                param.ty
            )
        })
        .collect()
}

/// The ids of the expressions of `t` that `found` picks, in order.
fn ids(t: &TypedAst, found: impl Fn(&TypedExprKind) -> bool) -> Vec<ExprId> {
    (0..t.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .filter(|id| found(&t.try_expr(*id).unwrap().kind))
        .collect()
}

/// The forms of the calls of `t` whose rendering starts with `prefix`.
fn calls(t: &TypedAst, prefix: &str) -> Vec<String> {
    ids(t, |kind| {
        matches!(
            kind,
            TypedExprKind::Call { .. }
                | TypedExprKind::CallClosure { .. }
                | TypedExprKind::GenericCall { .. }
                | TypedExprKind::MethodCall { .. }
        )
    })
    .into_iter()
    .map(|id| render(t, id))
    .filter(|form| form.starts_with(prefix))
    .collect()
}

// ---------------------------------------------------------------------
// The callee: parameters and their initialization
// ---------------------------------------------------------------------

#[test]
fn a_functions_parameters_are_its_slots_and_a_default_runs_before_its_body() {
    let source = "function f(a: number, b?: string, c: number = a + 1, ...rest: boolean[]): number {\n  return c;\n}\n";
    let t = lowered(source);
    let f = function(&t, "f");
    assert_eq!(
        params_of(&f.params),
        [
            "a: number",
            "b?: string | undefined",
            "c? = undefined: number | undefined",
            "...rest: boolean[]",
        ]
    );
    // Each parameter initialized in order, the defaulted one from its
    // default where its argument is `undefined`; the body after, its read
    // of `c` viewed as the checker's type.
    assert_eq!(
        render_stmt(&t, f.body),
        "prologue 4 { init a: number = input(a: number); \
         init b: string | undefined = input(b: string | undefined); \
         init c: number | undefined = ((input(c: number | undefined) Eq undefined) ? (a Add 1) : (input(c: number | undefined) as number)): number; \
         init rest: boolean[] = input(rest: boolean[]); \
         { return narrowed(c: number) } }"
    );
    assert_eq!(t.parameter_initializations.len(), 4);
    assert_eq!(t.parameter_inputs.len(), 5);
    // As written, before the slot's `undefined`.
    let authored: Vec<String> = t
        .authored_parameter_types
        .values()
        .map(Type::to_string)
        .collect();
    assert_eq!(
        authored,
        ["number", "string | undefined", "number", "boolean[]"]
    );
}

#[test]
fn a_function_without_a_default_runs_no_initialization() {
    let source =
        "function f(a: number, b?: string, ...rest: boolean[]): number {\n  return a;\n}\n";
    let t = lowered(source);
    let f = function(&t, "f");
    assert_eq!(render_stmt(&t, f.body), "{ return a }");
    assert!(t.parameter_default_prologues.is_empty());
    assert!(t.parameter_initializations.is_empty());
    assert!(t.parameter_inputs.is_empty());
    // An optional parameter's read is of its slot, which the checker reads
    // it as.
    let source = "function f(b?: string): string | undefined {\n  return b;\n}\n";
    let t = lowered(source);
    assert_eq!(render_stmt(&t, function(&t, "f").body), "{ return b }");
}

#[test]
fn a_defaulted_parameters_reads_are_the_checkers_type() {
    // At the type the default leaves (`number`), at the checker's narrowing
    // after an assignment, and of a parameter whose written type holds
    // `undefined`, which the default's run narrows.
    let source = "function f(x: number | undefined = 1): string {\n  const first = x;\n  x = undefined;\n  return String(first) + String(x);\n}\n";
    let t = lowered(source);
    let body = render_stmt(&t, function(&t, "f").body);
    assert!(
        body.contains("{ const first = narrowed(x: number); x: number | undefined = undefined;"),
        "{body}"
    );
    // A read a closure makes, and one in a later default.
    let source = "function f(x = 3, g = () => x * 2): number {\n  return g();\n}\n";
    let t = lowered(source);
    assert!(
        ids(&t, |kind| matches!(kind, TypedExprKind::Narrowed { .. }))
            .into_iter()
            .any(|id| render(&t, id) == "narrowed(x: number)")
    );
    // A default that is not trailing makes its parameter `optional` in its
    // slot, which a call fills with `undefined` (TypeScript types the
    // parameter `number | undefined`).
    let source = "function f(a = 1, b: number): number {\n  return a + b;\n}\nfunction main(): number {\n  return f(undefined, 2);\n}\n";
    let t = lowered(source);
    assert_eq!(
        params_of(&function(&t, "f").params),
        ["a? = undefined: number | undefined", "b: number"]
    );
    assert_eq!(calls(&t, "main#f"), ["main#f(undefined, 2)"]);
}

#[test]
fn a_closures_defaults_run_before_its_body_and_an_expression_body_is_returned() {
    let source = "function main(): number {\n  const add = (a: number, b: number = 10): number => a + b;\n  return add(1);\n}\n";
    let t = lowered(source);
    let closure = ids(&t, |kind| matches!(kind, TypedExprKind::Closure { .. }))[0];
    let TypedExprKind::Closure { params, body, .. } = &t.try_expr(closure).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(
        params_of(params),
        ["a: number", "b? = undefined: number | undefined"]
    );
    let ClosureBody::Block(body) = body else {
        panic!("an expression body with a default is a block")
    };
    assert_eq!(
        render_stmt(&t, *body),
        "prologue 2 { init a: number = input(a: number); \
         init b: number | undefined = ((input(b: number | undefined) Eq undefined) ? 10 : (input(b: number | undefined) as number)): number; \
         return (a Add narrowed(b: number)) }"
    );
    // Its type has the optional parameter.
    assert_eq!(
        t.try_expr(closure).unwrap().ty.to_string(),
        "(arg0: number, arg1?: number) => number"
    );
    assert_eq!(calls(&t, "call"), ["call add(1, undefined)"]);
    // Without a default, the expression body stays one.
    let source = "function main(): number {\n  const f = (a?: number, ...xs: number[]): number => xs.length;\n  return f();\n}\n";
    let t = lowered(source);
    let closure = ids(&t, |kind| matches!(kind, TypedExprKind::Closure { .. }))[0];
    assert!(matches!(
        &t.try_expr(closure).unwrap().kind,
        TypedExprKind::Closure {
            body: ClosureBody::Expr(_),
            ..
        }
    ));
    // (A function of a rest parameter counts its arguments: the call passes
    // the written ones alone, INT-459.)
    assert_eq!(calls(&t, "call"), ["call (f as () => number)()"]);
}

#[test]
fn a_nested_functions_placeholder_has_its_parameters() {
    let source = "function main(): number {\n  function f(x: number, y = x * 2, ...zs: number[]): number { return x + y + zs.length; }\n  return f(2);\n}\n";
    let t = lowered(source);
    let closures = ids(&t, |kind| matches!(kind, TypedExprKind::Closure { .. }));
    let forms: Vec<Vec<String>> = closures
        .iter()
        .map(|id| match &t.try_expr(*id).unwrap().kind {
            TypedExprKind::Closure { params, .. } => params_of(params),
            _ => unreachable!(),
        })
        .collect();
    let expected = [
        "x: number",
        "y? = undefined: number | undefined",
        "...zs: number[]",
    ];
    assert_eq!(forms, [expected, expected]);
    // The placeholder runs nothing; the closure initializes its
    // parameters.
    assert_eq!(t.parameter_default_prologues.len(), 1);
    assert_eq!(
        calls(&t, "call"),
        ["call (f as (arg0: number) => number)(2)"]
    );
}

#[test]
fn a_void_parameter_may_be_left_out() {
    // TypeScript lets a call leave out a parameter whose type accepts
    // `void`: the call passes `undefined` (upstream's
    // `synthesize_default_arg`), and the function is a function of the
    // tree. A parameter of `void` is TypeScript's (D-920: no union).
    let source = "function k(x: void): number {\n  return 1;\n}\nfunction main(): number {\n  const f = (y: number, z: void): number => y;\n  return k() + f(1);\n}\n";
    let (t, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(at_texts(source, &diagnostics), []);
    assert_eq!(params_of(&function(&t, "k").params), ["x: void"]);
    assert_eq!(calls(&t, "main#k"), ["main#k(undefined)"]);
    assert_eq!(calls(&t, "call"), ["call f(1, undefined)"]);
}

// ---------------------------------------------------------------------
// The call: arguments bound to the parameters
// ---------------------------------------------------------------------

#[test]
fn a_call_passes_undefined_for_an_omitted_argument_and_packs_the_rest() {
    let source = "function f(a: number, b?: string, ...rest: number[]): number {\n  return a;\n}\nfunction main(): number {\n  return f(1) + f(1, \"b\") + f(1, undefined, 2, 3);\n}\n";
    let t = lowered(source);
    assert_eq!(
        calls(&t, "main#f"),
        [
            "main#f(1, undefined, []: number[])",
            "main#f(1, \"b\", []: number[])",
            "main#f(1, undefined, [2, 3]: number[])",
        ]
    );
    // The written arguments, kept by each call's span.
    let authored: Vec<usize> = t.authored_arguments.values().map(Vec::len).collect();
    assert_eq!(authored, [1, 2, 4]);
    assert!(
        t.authored_arguments
            .values()
            .flatten()
            .all(|argument| matches!(argument, TypedArrayElement::Value(_)))
    );
}

#[test]
fn a_function_value_and_a_propertys_function_bind_their_arguments() {
    // A value whose function the call does not name may count its arguments,
    // so it is called at the written ones (INT-459).
    let source = "type F = (a: number, b?: number) => number;\ninterface Box { f: (a: number, ...more: number[]) => number; }\nfunction main(): number {\n  const g: F = (a, b) => b === undefined ? a : a * b;\n  const box: Box = { f: (a, ...more) => a + more.length };\n  return g(3) + box.f(1, 7, 8);\n}\n";
    let t = lowered(source);
    assert_eq!(
        calls(&t, "call"),
        ["call g(3, undefined)", "call box.f(1, [7, 8]: number[])"]
    );
    // An immediately called function and an element's.
    let source = "function main(fs: ((a?: number) => number)[]): number {\n  return fs[0]() + ((x = 2): number => x)();\n}\n";
    let t = lowered(source);
    assert_eq!(
        calls(&t, "call"),
        [
            "call (<IndexAccess> as () => number)()",
            "call closure(undefined)"
        ]
    );
}

#[test]
fn a_generic_functions_call_binds_its_arguments_and_packs_its_declared_elements() {
    // A rest parameter's array is of the declared elements, `T[]`, in the
    // callee's slot (upstream's `pack_rest_tail` of a generic call).
    let source = "function first<T>(xs: T[], fallback?: T): T | undefined {\n  return xs.length > 0 ? xs[0] : fallback;\n}\nfunction count<T>(...items: T[]): number {\n  return items.length;\n}\nfunction main(): number {\n  const a = first([1, 2]);\n  return count(1, 2) + count<string>();\n}\n";
    let t = lowered(source);
    assert_eq!(
        calls(&t, "main#first"),
        ["main#first<generic>([1, 2]: number[], undefined)"]
    );
    assert_eq!(
        calls(&t, "main#count"),
        [
            "main#count<generic>([1, 2]: T[])",
            "main#count<generic>([]: T[])",
        ]
    );
}

#[test]
fn a_unions_and_a_bounds_signature_bind_arguments() {
    let source = "type A = (x: number, y?: number) => number;\nfunction call(f: A | ((x: number, y?: number) => string)): number | string {\n  return f(1);\n}\nfunction bound<F extends A>(f: F): number {\n  return f(2);\n}\n";
    let t = lowered(source);
    assert_eq!(
        calls(&t, "call"),
        [
            "call ((f as (arg0: number, arg1?: number) => number | string) as (arg0: number) => number | string)(1)",
            "call ((f as F & A) as (arg0: number) => number)(2)",
        ]
    );
}

// ---------------------------------------------------------------------
// A package's defaults
// ---------------------------------------------------------------------

const DEFAULTS: &str = "@acme/defaults";

fn mangled(name: &str) -> submilli_front_end::MangledName {
    submilli_front_end::mangle::package_symbol(DEFAULTS, name)
}

fn level_ref() -> Type {
    Type::NumberEnum {
        mangled: mangled("Level"),
        package: submilli_front_end::Package(DEFAULTS.to_string()),
        name: "Level".to_string(),
        member: None,
    }
}

fn function_value(name: &str, params: Vec<Param>) -> (String, ValueSymbol) {
    (
        name.to_string(),
        ValueSymbol {
            name: name.to_string(),
            mangled_name: mangled(name),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::default(),
                params,
                ret: Type::Number,
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        },
    )
}

/// `@acme/defaults`: functions whose defaults are an empty array, an empty
/// object, an enum member and a constant, and ones whose default does not
/// fit its parameter or names a type parameter.
/// Functions of a rest parameter of a tuple's type, and of an array's
/// after a fixed one (INT-044).
fn rest_functions() -> [(String, ValueSymbol); 2] {
    let mut tupled = Param::new(
        "args",
        Type::Tuple(submilli_front_end::types::TupleType {
            variadic: None,
            elements: vec![
                Type::Number,
                Type::union(vec![Type::String, Type::Undefined]),
            ],
            optional: 1,
        }),
    );
    tupled.rest = true;
    let mut spread = Param::new("xs", Type::Array(Box::new(Type::Number)));
    spread.rest = true;
    [
        function_value("tupled", vec![tupled]),
        function_value("spread", vec![Param::new("a", Type::Number), spread]),
    ]
}

fn defaults() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(DEFAULTS);
    let options = Type::Object {
        fields: [(
            "verbose".to_string(),
            submilli_front_end::ObjectField {
                ty: Type::Boolean,
                optional: true,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    declaration.values.extend([
        function_value(
            "list",
            vec![Param::with_default(
                "xs",
                Type::Array(Box::new(Type::Number)),
                DefaultValue::EmptyArray,
            )],
        ),
        function_value(
            "configure",
            vec![Param::with_default("o", options, DefaultValue::EmptyObject)],
        ),
        function_value(
            "level",
            vec![Param::with_default(
                "l",
                level_ref(),
                DefaultValue::EnumVariant {
                    enum_mangled: mangled("Level"),
                    variant: "High".to_string(),
                    value: EnumVariantValue::Number(5.0),
                },
            )],
        ),
        function_value(
            "limit",
            vec![Param::with_default(
                "n",
                Type::Number,
                DefaultValue::GlobalConst(mangled("LIMIT")),
            )],
        ),
        (
            "LIMIT".to_string(),
            ValueSymbol {
                name: "LIMIT".to_string(),
                mangled_name: mangled("LIMIT"),
                declaration_span: Span::at(FileId(0)),
                kind: ValueKind::Const {
                    ty: Type::Number,
                    doc: None,
                },
                type_only: false,
            },
        ),
    ]);
    declaration.values.extend(unfit_defaults());
    declaration.values.extend(rest_functions());
    declaration.values.extend([(
        "generic".to_string(),
        ValueSymbol {
            name: "generic".to_string(),
            mangled_name: mangled("generic"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::unconstrained(vec!["T".to_string()]),
                params: vec![Param::with_default(
                    "xs",
                    Type::Array(Box::new(Type::TypeVar("T".to_string()))),
                    DefaultValue::EmptyArray,
                )],
                ret: Type::Number,
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        },
    )]);
    declaration.types.extend([(
        "Level".to_string(),
        TypeSymbol {
            name: "Level".to_string(),
            mangled_name: mangled("Level"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::NumberEnum {
                variants: vec![("Low".to_string(), 0.0), ("High".to_string(), 5.0)],
                doc: None,
            },
            type_only: false,
        },
    )]);
    declaration
}

/// The functions of `@acme/defaults` whose default does not fit its
/// parameter: `[]` of a number, an enum member the enum has not of that
/// value, one of a number's parameter, a constant no package declares.
fn unfit_defaults() -> Vec<(String, ValueSymbol)> {
    vec![
        function_value(
            "unfit",
            vec![Param::with_default(
                "n",
                Type::Number,
                DefaultValue::EmptyArray,
            )],
        ),
        function_value(
            "stray",
            vec![Param::with_default(
                "l",
                level_ref(),
                DefaultValue::EnumVariant {
                    enum_mangled: mangled("Level"),
                    variant: "High".to_string(),
                    value: EnumVariantValue::Number(9.0),
                },
            )],
        ),
        function_value(
            "notObject",
            vec![Param::with_default(
                "n",
                Type::Number,
                DefaultValue::EmptyObject,
            )],
        ),
        function_value(
            "otherConstant",
            vec![Param::with_default(
                "s",
                Type::String,
                DefaultValue::GlobalConst(mangled("LIMIT")),
            )],
        ),
        function_value(
            "mistyped",
            vec![Param::with_default(
                "n",
                Type::Number,
                DefaultValue::EnumVariant {
                    enum_mangled: mangled("Level"),
                    variant: "High".to_string(),
                    value: EnumVariantValue::Number(5.0),
                },
            )],
        ),
        function_value(
            "unknown",
            vec![Param::with_default(
                "n",
                Type::Number,
                DefaultValue::GlobalConst(mangled("MISSING")),
            )],
        ),
    ]
}

/// The typed AST and the diagnostics of `source` with the runtime's
/// declarations and `@acme/defaults`.
fn with_defaults(source: &str) -> (TypedAst, Vec<Diagnostic>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([defaults()]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap()
}

const IMPORT: &str = "import * as d from \"@acme/defaults\";\n";

#[test]
fn a_packages_default_is_spliced_at_each_call() {
    let source = format!(
        "{IMPORT}function main(): number {{\n  return d.list() + d.configure() + d.level() + d.limit() + d.list([1]);\n}}\n"
    );
    let (t, diagnostics) = with_defaults(&source);
    assert_eq!(diagnostics, []);
    assert_eq!(
        calls(&t, "@acme"),
        [
            "@acme/defaults#list([]: number[])",
            "@acme/defaults#configure({0 members}: {})",
            "@acme/defaults#level(High=5)",
            "@acme/defaults#limit(LIMIT)",
            "@acme/defaults#list([1]: number[])",
        ]
    );
}

#[test]
fn a_packages_rest_parameters_take_the_written_and_the_spread_arguments() {
    // INT-044: a package's rest parameter of a tuple's type takes the
    // tuple of the written arguments, or an array of `unknown` elements of
    // its type with a spread; one of an array's, the spread's source among
    // its elements; a spread at a fixed parameter reads its position.
    let source = format!(
        "{IMPORT}function main(t: [number, string?], xs: number[]): number {{\n  return d.tupled(1) + d.tupled(1, \"a\") + d.tupled(...t) + d.spread(1, ...xs) + d.spread(...[1, 2]);\n}}\n"
    );
    let (t, diagnostics) = with_defaults(&source);
    assert_eq!(diagnostics, []);
    assert_eq!(
        calls(&t, "@acme"),
        [
            "@acme/defaults#tupled(<TupleLiteral>)",
            "@acme/defaults#tupled(<TupleLiteral>)",
            "@acme/defaults#tupled([t]: unknown[])",
            "@acme/defaults#spread(1, [xs]: number[])",
            "@acme/defaults#spread(<IndexAccess>, [<TupleLiteral>]: unknown[].method `slice`(1, inf))",
        ]
    );
    let tuples: Vec<Type> = ids(&t, |kind| {
        matches!(kind, TypedExprKind::TupleLiteral { .. })
    })
    .into_iter()
    .map(|id| t.try_expr(id).unwrap().ty.clone())
    .collect();
    assert!(
        matches!(&tuples[..2], [Type::Tuple(one), Type::Tuple(two)] if one.elements.len() == 1 && two.elements.len() == 2),
        "{tuples:?}"
    );
    assert_eq!(t.call_spread_values.len(), 2);
    assert_eq!(t.tuple_call_spread_sources.len(), 1);
    assert_eq!(t.call_spread_index_reads.len(), 1);
}

#[test]
fn a_generic_packages_default_is_of_its_declared_slot() {
    // `generic<T>(xs: T[] = [])`: the spliced `[]` is of the callee's slot,
    // `T[]`, as upstream's `fill_omitted_defaults` writes it and as a
    // generic call packs its rest arguments (INT-050), at the type
    // argument inferred or written.
    let source = format!(
        "{IMPORT}function main(): number {{\n  return d.generic() + d.generic<string>();\n}}\n"
    );
    let (t, diagnostics) = with_defaults(&source);
    assert_eq!(diagnostics, []);
    assert_eq!(
        calls(&t, "@acme/defaults#generic"),
        [
            "@acme/defaults#generic<generic>([]: T[])",
            "@acme/defaults#generic<generic>([]: T[])",
        ]
    );
}

#[test]
fn a_packages_default_that_does_not_fit_is_refused_at_the_call() {
    for (call, name) in [
        ("d.unfit()", "n"),
        ("d.stray()", "l"),
        ("d.mistyped()", "n"),
        ("d.notObject()", "n"),
        ("d.otherConstant()", "s"),
        ("d.unknown()", "n"),
    ] {
        let source = format!("{IMPORT}function main(): number {{\n  return {call};\n}}\n");
        let (_, diagnostics) = with_defaults(&source);
        assert_eq!(
            at_texts(&source, &diagnostics),
            [(
                call.to_string(),
                not_lowered(&format!("a call that leaves out the argument `{name}`"))
            )],
            "{call}"
        );
    }
}

// ---------------------------------------------------------------------
// Refusals and programs with errors
// ---------------------------------------------------------------------

#[test]
fn a_parameter_the_lowering_does_not_take_is_refused_where_it_is() {
    // A rest parameter of a type that is no array, tuple, generic value,
    // nor a union or an intersection of them (a union with a string; a
    // type parameter that is no array, of a function and of a closure) is
    // the pin's TS2370, which a suppression directive does not hide, and
    // which covers the parameter's refusal. (One of a tuple's type lowers
    // since INT-044, of a type parameter's since INT-050, of
    // `Readonly<T>`, a union of tuples or an intersection with an array
    // since INT-072, D-456, `tests/lowering_spread_arguments.rs`.)
    for (source, at) in [
        (
            "// @ts-ignore\nfunction f(...xs: number[] | string): number {\n  return 1;\n}\n",
            "...xs: number[] | string",
        ),
        (
            "// @ts-ignore\nfunction f<T extends string>(...xs: T): number {\n  return 1;\n}\n",
            "...xs: T",
        ),
        (
            "function f<T extends string>(): number {\n  // @ts-ignore\n  const g = (...a: T): number => 1;\n  return 1;\n}\n",
            "...a: T",
        ),
    ] {
        assert_eq!(
            located(source),
            [
                (
                    at.to_string(),
                    "A rest parameter must be of an array type.".to_string()
                ),
                ignored(),
            ],
            "{source}"
        );
    }
    // An object literal's accessor as a computed key in a pattern (a pattern lowers
    // since INT-057, with a default too, its computed key since INT-060).
    let source = "function f({ [({ get v() { return \"a\"; } }).v as \"a\"]: a }: { a: number } = { a: 1 }): number {\n  return a;\n}\n";
    assert_eq!(
        located(source),
        [(
            "get v() { return \"a\"; }".to_string(),
            not_lowered("a `GetAccessor`")
        )],
        "{source}"
    );
    // A parameter property outside a constructor is the pin's error
    // (TS2369), which covers the parameter's refusal.
    let source = "function f(public x: number = 1): number {\n  return x;\n}\n";
    assert_eq!(
        located(source),
        [(
            "public x: number = 1".to_string(),
            "A parameter property is only allowed in a constructor implementation.".to_string()
        )]
    );
    // A call of a function whose pattern's parameter is refused (an
    // assertion as its computed key) is no second error, nor a read of its names:
    // the function stays, its pattern's names refused with it.
    let source = "function f({ [({ get v() { return \"a\"; } }).v as \"a\"]: a }: { a: number }): number {\n  return a;\n}\nfunction main(): number {\n  return f({ a: 1 });\n}\n";
    assert_eq!(
        located(source),
        [(
            "get v() { return \"a\"; }".to_string(),
            not_lowered("a `GetAccessor`")
        )]
    );
    // A construct the lowering does not take in a default is refused
    // there.
    let source =
        "function f(x: number = (({ get v() { return 1; } }).v)): number {\n  return x;\n}\n";
    assert_eq!(
        located(source),
        [(
            "get v() { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )]
    );
}

#[test]
fn an_argument_too_many_or_too_few_is_the_pins_error_alone() {
    // I-160: the pin's arity error covers the call, also where an
    // argument is erroneous itself.
    for (source, expected) in [
        (
            "function g(): number { return 1; }\nfunction f(): number { return g(nope); }\n",
            vec![
                "Cannot find name 'nope'.",
                "Expected 0 arguments, but got 1.",
            ],
        ),
        (
            "function g(x?: number): number { return 1; }\nfunction f(): number { return g(1, nope); }\n",
            vec![
                "Cannot find name 'nope'.",
                "Expected 0-1 arguments, but got 2.",
            ],
        ),
        (
            "function f(c: (x: number) => number): number { return c(1, nope); }\n",
            vec![
                "Cannot find name 'nope'.",
                "Expected 1 arguments, but got 2.",
            ],
        ),
        (
            "function f(): number { return Math.abs(1, nope); }\n",
            vec![
                "Cannot find name 'nope'.",
                "Expected 1 arguments, but got 2.",
            ],
        ),
        (
            "function g(x: number): number { return 1; }\nfunction f(): number { return g(); }\n",
            vec!["Expected 1 arguments, but got 0."],
        ),
        (
            "function f(): string { return JSON.stringify(1, null, 2, nope); }\n",
            vec![
                "Cannot find name 'nope'.",
                "Expected 1-3 arguments, but got 4.",
            ],
        ),
    ] {
        let found: Vec<String> = located(source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert_eq!(found, expected, "{source}");
    }
    // Under a suppression directive, which hides nothing (row
    // `suppression-directives`), it is the pin's error and the directive's
    // warning: the error covers the call's refusal.
    for (source, at, message) in [
        (
            "function g(): number { return 1; }\nfunction f(): number {\n  // @ts-ignore\n  return g(2);\n}\n",
            "2",
            "Expected 0 arguments, but got 1.",
        ),
        (
            "function f(): string {\n  // @ts-ignore\n  return JSON.stringify(1, null, 2, 3);\n}\n",
            "3",
            "Expected 1-3 arguments, but got 4.",
        ),
    ] {
        assert_eq!(
            located(source),
            [(at.to_string(), message.to_string()), ignored()],
            "{source}"
        );
    }
}

#[test]
fn a_default_with_an_error_is_its_placeholder() {
    // A default the checker rejects for the parameter's type, and one with
    // an error inside: the checker's errors alone, and a whole tree.
    for (source, expected) in [
        (
            "function f(a: number = \"s\"): number {\n  return a;\n}\n",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "function h(x: number = nope): number {\n  return x;\n}\n",
            "Cannot find name 'nope'.",
        ),
    ] {
        let (t, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(found, [expected], "{source}");
        assert_eq!(t.functions.len(), 1, "{source}");
        assert!(
            render_stmt(&t, t.functions[0].body).contains("? null :"),
            "{source}"
        );
    }
}

#[test]
fn a_defaults_call_of_a_function_that_reads_an_enum_early_is_refused() {
    // I-127: a function's defaults run where it is called, so a function
    // a default calls before an enum is declared reads the enum early.
    let source = "function g(): number { return E.A; }\nfunction h(x: number = g()): number { return x; }\nconst v = h();\nenum E { A = 1 }\nfunction main(): number { return v; }\n";
    assert_eq!(
        located(source),
        [(
            "E.A".to_string(),
            not_lowered("the enum member `E.A` read in `g` before the enum is declared")
        )]
    );
    // After the enum, it reads its member.
    let source = "function g(): number { return E.A; }\nfunction h(x: number = g()): number { return x; }\nenum E { A = 1 }\nconst v = h();\nfunction main(): number { return v; }\n";
    lowered(source);
}

#[test]
fn many_defaulted_parameters_and_many_arguments_lower_in_linear_work() {
    // Each parameter is initialized once and each argument bound once: a
    // function of many defaulted parameters, each reading the one before,
    // called with none, and a call of many arguments to a rest parameter.
    let time = |count: usize| {
        let params: Vec<String> = (0..count)
            .map(|index| match index {
                0 => "p0: number = 1".to_string(),
                _ => format!("p{index}: number = p{} + 1", index - 1),
            })
            .collect();
        let arguments = vec!["1"; count].join(", ");
        let source = format!(
            "function f({}): number {{\n  return p0;\n}}\nfunction g(...xs: number[]): number {{\n  return xs.length;\n}}\nfunction main(): number {{\n  return f() + g({arguments});\n}}\n",
            params.join(", ")
        );
        let started = std::time::Instant::now();
        let t = lowered(&source);
        let elapsed = started.elapsed();
        assert_eq!(t.parameter_initializations.len(), count);
        elapsed
    };
    let small = time(500);
    let large = time(2_000);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(200),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn a_default_that_may_be_undefined_keeps_undefined_in_its_parameters_type() {
    // TypeScript's initial type of a defaulted parameter is its declared
    // type less `undefined`, unless the default may be `undefined` itself
    // (`removeOptionalityFromDeclaredType`): the choice is of the slot
    // then, and the reads are of it.
    let source = "function f(b: string | undefined = undefined, c: string | undefined = \"c\"): number {\n  const x = b;\n  const y = c;\n  return 1;\n}\n";
    let t = lowered(source);
    let body = render_stmt(&t, function(&t, "f").body);
    assert!(
        body.contains(
            "? undefined : (input(b: string | undefined) as string)): string | undefined;"
        ),
        "{body}"
    );
    assert!(
        body.contains("? \"c\" : (input(c: string | undefined) as string)): string;"),
        "{body}"
    );
    // A read of `b` is plain (the slot's type), one of `c` viewed.
    assert!(body.contains("const x = b;"), "{body}");
    assert!(body.contains("const y = narrowed(c: string);"), "{body}");
}

#[test]
fn a_default_that_may_be_undefined_keeps_undefined_through_an_alias() {
    // The declared type named by an alias holds `undefined` as its union
    // does: the choice is of the slot, as without the alias.
    let source = "type MaybeS = string | undefined;\ntype U = undefined;\nfunction f(b: MaybeS = undefined, c: string | U = undefined): number {\n  const x = b;\n  const y = c;\n  return 1;\n}\n";
    let t = lowered(source);
    let body = render_stmt(&t, function(&t, "f").body);
    for name in ["b", "c"] {
        let choice = format!(
            "init {name}: string | undefined = ((input({name}: string | undefined) Eq undefined) ? undefined : (input({name}: string | undefined) as string)): string | undefined;"
        );
        assert!(body.contains(&choice), "{body}");
    }
}

#[test]
fn a_construct_in_a_default_is_reported_beside_the_programs_errors() {
    // What the lowering does not take by its syntax stays unlowerable once
    // the errors are fixed, so it is reported beside them (INT-026): in a
    // default of a closure the walk does not reach (an argument of a call
    // that matched no signature), and of a closure whose body holds an
    // error.
    for (source, error_at, error) in [
        (
            "function g<T>(a: T, b: T, c: (t: T) => T): T {\n  return a;\n}\nfunction main(): number {\n  g(\"\", 3, (x, y: number = (({ get v() { return 1; } }).v)) => x);\n  return 0;\n}\n",
            "3",
            "Argument of type '3' is not assignable to parameter of type '\"\"'.",
        ),
        (
            "function main(): number {\n  const k = (x: number = (({ get v() { return 1; } }).v)): number => nope;\n  return 0;\n}\n",
            "nope",
            "Cannot find name 'nope'.",
        ),
        // A function left out as covered (a second implementation of a
        // name, TS2393): its defaults are searched.
        (
            "function f(): number {\n  return 1;\n}\nfunction f(x: number = (({ get v() { return 1; } }).v)): number {\n  return x;\n}\nfunction main(): number {\n  return 0;\n}\n",
            "f",
            "Duplicate function implementation.",
        ),
    ] {
        let found = located(source);
        assert_eq!(
            found.last(),
            Some(&(
                "get v() { return 1; }".to_string(),
                not_lowered("a `GetAccessor`")
            )),
            "{source}"
        );
        assert!(
            found[..found.len() - 1]
                .iter()
                .all(|(at, message)| at == error_at && message == error),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_patterns_parameter_is_searched_beside_errors() {
    // A pattern's parameter (INT-057) is searched as the walk lowers it:
    // its default, then its pattern's keys and defaults, each refusal for
    // its syntax reported beside the error.
    let source = "function g<T>(a: T, b: T, c: (t: T) => T): T {\n  return a;\n}\nfunction main(): number {\n  g(\"\", 3, (x, { [({ get v() { return \"y\"; } }).v as \"y\"]: y, z = (({ get v() { return 2; } }).v) } = { y: (({ get v() { return 1; } }).v) }) => x);\n  return 0;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "3".to_string(),
                "Argument of type '3' is not assignable to parameter of type '\"\"'.".to_string()
            ),
            (
                "get v() { return \"y\"; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return 2; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return 1; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
}

#[test]
fn a_statement_left_out_takes_back_its_closures_parameter_tables() {
    // The closure of a default is lowered before the statement's refusal:
    // its initializations, its arguments' reads and its prologue are taken
    // back with the statement's walk, and the tree stays valid.
    for source in [
        "function main(): number {\n  const v = [(a: number = 1): number => a, (({ get v() { return 1; } }).v)];\n  return 0;\n}\n",
        "const v = [(a: number = 1): number => a, (({ get v() { return 1; } }).v)];\nfunction main(): number {\n  return 0;\n}\n",
    ] {
        assert_eq!(
            located(source),
            [(
                "get v() { return 1; }".to_string(),
                not_lowered("a `GetAccessor`")
            )],
            "{source}"
        );
    }
}

#[test]
fn a_call_of_a_value_with_too_few_arguments_under_a_directive_is_the_pins_error() {
    // The pin's TS2554, which `// @ts-ignore` does not hide (row
    // `suppression-directives`): the call is its placeholder, so no
    // `undefined` is passed for a required parameter.
    for (source, callee) in [
        (
            "function main(f: (a: number, b?: number) => number): number {\n  // @ts-ignore\n  return f();\n}\n",
            "f",
        ),
        (
            "function g(a: number, b?: number): number {\n  return a;\n}\nfunction main(): number {\n  // @ts-ignore\n  return g();\n}\n",
            "g",
        ),
    ] {
        let (t, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(
            at_texts(source, &diagnostics),
            [
                (
                    callee.to_string(),
                    "Expected 1-2 arguments, but got 0.".to_string()
                ),
                ignored(),
            ],
            "{source}"
        );
        assert_eq!(
            spans_text(source, &common::placeholders(&t)),
            [format!("{callee}()")],
            "{source}"
        );
    }
}

#[test]
fn a_slot_of_undefined_alone_is_undefined_where_the_argument_is_present() {
    // Upstream's form for a target of `never`: the choice's other side is
    // `undefined`, no cast of the argument.
    let source = "function f(x: undefined = undefined): number {\n  return 1;\n}\n";
    let t = lowered(source);
    let body = render_stmt(&t, function(&t, "f").body);
    assert!(
        body.contains("init x: undefined = ((input(x: undefined) Eq undefined) ? undefined : undefined): undefined"),
        "{body}"
    );
}

#[test]
fn a_union_with_a_call_signature_of_a_rest_parameter_packs_its_arguments() {
    // Through `Object`'s call signature on the value (INT-042): the
    // signature's rest parameter packs, and the validator reads the call as
    // one that does.
    let source = "interface C {\n  (...xs: number[]): number;\n}\nfunction g(f: C | ((...xs: number[]) => number)): number {\n  return f(1, 2);\n}\n";
    let t = lowered(source);
    assert_eq!(calls(&t, "f."), ["f.call signature([1, 2]: number[])"]);
}

#[test]
fn a_rest_parameter_before_another_is_the_pins_error_alone() {
    // TS1014 at the parameter covers its refusal, in each form of function,
    // and in a function of two rest parameters.
    for source in [
        "function f(...xs: number[], y: number): number {\n  return y;\n}\nfunction main(): number {\n  return 0;\n}\n",
        // Its calls are no new error: the function is no function of the
        // tree.
        "function f(...xs: number[], y: number): number {\n  return y;\n}\nfunction main(): number {\n  return f([1], 2);\n}\n",
        "function f(...xs: number[], ...ys: number[]): number {\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "function f<T>(...xs: T[], y: T): T {\n  return y;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "function main(): number {\n  const g = (...xs: number[], y: number): number => y;\n  return 0;\n}\n",
        "function main(): number {\n  const g = function (...xs: number[], y: number): number {\n    return y;\n  };\n  return 0;\n}\n",
        "function main(): number {\n  function g(...xs: number[], y: number): number {\n    return y;\n  }\n  return 0;\n}\n",
    ] {
        let found: Vec<String> = located(source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert!(
            found.contains(&"A rest parameter must be last in a parameter list.".to_string())
                && !found.iter().any(|message| message.contains("compiler")),
            "{source}\n{found:#?}"
        );
    }
    // Under a suppression directive, which hides nothing (row
    // `suppression-directives`), it is the pin's error and the directive's
    // warning, the error covering the refusal: in a closure, a function
    // expression, a nested function and a top-level function called.
    for source in [
        "function main(): number {\n  // @ts-ignore\n  const g = (...xs: number[], y: number): number => y;\n  return 0;\n}\n",
        "function main(): number {\n  // @ts-ignore\n  const g = function (...xs: number[], y: number): number {\n    return y;\n  };\n  return 0;\n}\n",
        "function main(): number {\n  // @ts-ignore\n  function g(...xs: number[], y: number): number {\n    return y;\n  }\n  return 0;\n}\n",
        "// @ts-ignore\nfunction f(...xs: number[], y: number): number {\n  return y;\n}\nfunction main(): number {\n  return f([1], 2);\n}\n",
    ] {
        assert_eq!(
            located(source),
            [
                (
                    "...".to_string(),
                    "A rest parameter must be last in a parameter list.".to_string()
                ),
                ignored(),
            ],
            "{source}"
        );
    }
}

#[test]
fn a_default_before_a_required_parameter_is_optional_in_the_functions_type() {
    // TypeScript's type of the parameter at its position holds `undefined`
    // (`getTypeOfParameter`), which a call passes to run the default: of a
    // closure, a nested function and a top-level function's value.
    for source in [
        "function main(): number {\n  const g = (a: number = 1, b: number): number => a + b;\n  return g(undefined, 2);\n}\n",
        "function main(): number {\n  function g(a: number = 1, b: number): number {\n    return a + b;\n  }\n  return g(undefined, 2);\n}\n",
        "function g(a: number = 1, b: number): number {\n  return a + b;\n}\nfunction main(): number {\n  const h = g;\n  return h(undefined, 2);\n}\n",
    ] {
        let t = lowered(source);
        let types: Vec<String> = ids(&t, |kind| {
            matches!(
                kind,
                TypedExprKind::Closure { .. }
                    | TypedExprKind::FunctionRef { .. }
                    | TypedExprKind::LocalRef { .. }
            )
        })
        .into_iter()
        .map(|id| t.try_expr(id).unwrap().ty.to_string())
        .filter(|ty| ty.contains("=>"))
        .collect();
        assert!(!types.is_empty(), "{source}");
        assert!(
            types
                .iter()
                .all(|ty| ty == "(arg0: number | undefined, arg1: number) => number"),
            "{source}\n{types:#?}"
        );
    }
}

#[test]
fn a_generic_functions_optional_parameter_before_its_rest_and_its_defaulted_slot() {
    // The optional parameter before the rest one may be left out; a
    // defaulted parameter of a type parameter's type is a slot of `T |
    // undefined`, no erased slot of its own (upstream's
    // `lowers_to_erased_slot`), which a call passes unboxed.
    let source = "function g<T>(x: T, y?: T, ...r: T[]): number {\n  return r.length;\n}\nfunction pick<T>(a: T, b: T = a): T {\n  return b;\n}\nfunction main(): number {\n  return g(1) + pick(1, 2);\n}\n";
    let t = lowered(source);
    assert_eq!(
        calls(&t, "main#g"),
        ["main#g<generic>(1*, undefined, []: T[])"]
    );
    assert_eq!(calls(&t, "main#pick"), ["main#pick<generic>(1*, 2)"]);
}

#[test]
fn a_parameter_past_an_immediate_calls_arguments_is_optional() {
    // TypeScript reads an unannotated parameter of a function called where
    // it is written, past the call's arguments, as optional
    // (`isOptionalParameter`): its slot holds `undefined`, which the call
    // passes. An arrow function, a function expression, two parameters, a
    // body that returns nothing.
    for (source, args) in [
        (
            "function main(): number {\n  return ((a: number, b) => a + (b === undefined ? 1 : 2))(1);\n}\n",
            "1, undefined",
        ),
        (
            "function main(): number {\n  return (function (a: number, b): number {\n    return b === undefined ? a : 0;\n  })(1);\n}\n",
            "1, undefined",
        ),
        (
            "function main(): string {\n  return ((a, b) => typeof a + typeof b)();\n}\n",
            "undefined, undefined",
        ),
        (
            "let seen = \"\";\nfunction main(): string {\n  ((a: number, b) => {\n    seen = String(b);\n  })(1);\n  return seen;\n}\n",
            "1, undefined",
        ),
    ] {
        let t = lowered(source);
        let closure = ids(&t, |kind| matches!(kind, TypedExprKind::Closure { .. }))[0];
        let TypedExprKind::Closure { params, .. } = &t.try_expr(closure).unwrap().kind else {
            unreachable!()
        };
        assert!(params.last().unwrap().optional, "{source}");
        assert_eq!(
            calls(&t, "call"),
            [format!("call closure({args})")],
            "{source}"
        );
    }
}

#[test]
fn a_refused_construct_in_a_default_leaves_its_function_in_the_tree() {
    // The default is a placeholder, as a refused statement is: the function
    // stays one of the tree, and a call or a read of it is no second
    // error; of a plain and of a generic function.
    for source in [
        "function g(): number {\n  return 2;\n}\nfunction f(a: number = ({ get v() { return g(); } }).v): number {\n  return a;\n}\nfunction main(): number {\n  return f();\n}\n",
        "function g(): number {\n  return 2;\n}\nfunction f(a: number = ({ get v() { return g(); } }).v): number {\n  return a;\n}\nfunction main(): number {\n  const h = f;\n  return h();\n}\n",
        "function g(): number {\n  return 2;\n}\nfunction f<T>(t: T, a: number = ({ get v() { return g(); } }).v): number {\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        // What the default's walk kept before the refusal (a closure's own
        // parameters' tables) is taken back.
        "function g(): number {\n  return 2;\n}\nfunction f(a: number = ((x: number = 1): number => x)(({ get v() { return g(); } }).v)): number {\n  return a;\n}\nfunction main(): number {\n  return f();\n}\n",
    ] {
        let (t, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found = at_texts(source, &diagnostics);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, "get v() { return g(); }", "{source}");
        assert!(
            t.functions.iter().any(|function| function.name.name == "f"),
            "{source}"
        );
        assert!(
            render_stmt(&t, function(&t, "f").body).contains("? null :"),
            "{source}"
        );
    }
}

#[test]
fn a_rest_parameter_with_an_initializer_is_the_pins_error_alone() {
    // TS1186 (JavaScript rejects it too) covers the refusal, a call of the
    // function no second error; a directive hides nothing (row
    // `suppression-directives`): the error and the directive's warning.
    let source = "function f(...xs: number[] = []): number {\n  return xs.length;\n}\nfunction main(): number {\n  return f();\n}\n";
    let found: Vec<String> = located(source)
        .into_iter()
        .map(|(_, message)| message)
        .collect();
    assert!(
        !found.is_empty() && !found.iter().any(|message| message.contains("compiler")),
        "{found:#?}"
    );
    let source = "// @ts-ignore\nfunction f(...xs: number[] = []): number {\n  return xs.length;\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "xs".to_string(),
                "A rest parameter cannot have an initializer.".to_string()
            ),
            ignored(),
        ]
    );
}

#[test]
fn a_parameter_of_a_question_mark_and_a_default_is_defaulted() {
    // `x?: number = 3` is the pin's TS1015, which a directive does not
    // hide (row `suppression-directives`); JavaScript runs the default
    // (the `?` is TypeScript's): the parameter keeps its initialization
    // from its default, of a function and of a closure, the default the
    // error's placeholder (INT-026).
    for source in [
        "// @ts-ignore\nfunction f(x?: number = 3): number {\n  return x;\n}\n",
        "function main(): number {\n  // @ts-ignore\n  const g = (x?: number = 3): number => x;\n  return g();\n}\n",
    ] {
        let (t, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(
            at_texts(source, &diagnostics),
            [
                (
                    "x".to_string(),
                    "Parameter cannot have question mark and initializer.".to_string()
                ),
                ignored(),
            ],
            "{source}"
        );
        assert_eq!(t.parameter_default_prologues.len(), 1, "{source}");
        assert_eq!(t.parameter_initializations.len(), 1, "{source}");
        assert_eq!(spans_text(source, &common::placeholders(&t)), ["3"]);
    }
}

#[test]
fn a_call_of_a_rest_parameter_typed_through_an_alias_packs_its_array() {
    // A function type whose rest parameter is an alias of an array, which
    // upstream's `rest_element` does not peel: the alias names the array
    // a call packs (INT-044).
    let source =
        "type A = number[];\nfunction main(h: (...xs: A) => number): number {\n  return h(1);\n}\n";
    assert_eq!(located(source), Vec::<(String, String)>::new());
    let t = lowered(source);
    let packed = ids(&t, |kind| {
        matches!(kind, TypedExprKind::ArrayLiteral { element_ty, .. } if *element_ty == Type::Number)
    })
    .into_iter()
    .any(|id| t.try_expr(id).unwrap().ty == Type::Array(Box::new(Type::Number)));
    assert!(packed, "{source}");
}

#[test]
fn an_optional_parameter_of_an_unresolved_type_is_the_pins_error_alone() {
    // The slot of a parameter a call may leave out, of a type the checker
    // could not resolve, is the error type, which holds `undefined` too:
    // the program with errors has the checker's diagnostic alone (INT-026;
    // found by INT-044's review, an internal failure at the base).
    for source in [
        "function f(m: number, d?: Nope): number {\n  return m;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        "function f(m: number, d: Nope = 1): number {\n  return m;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        "function main(): number {\n  const g = (m: number, d?: Nope): number => m;\n  return g(1);\n}\n",
    ] {
        assert_eq!(
            located(source),
            [("Nope".to_string(), "Cannot find name 'Nope'.".to_string())],
            "{source}"
        );
    }
}
