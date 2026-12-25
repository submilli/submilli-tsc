//! Callables read as values, through the API (INT-052, D-353): a function
//! of the global scope and a method of an interface of static dispatch are
//! the `FunctionRef` of their declarations, an intrinsic the function of
//! the tree that calls it, a method of the script's interface the function
//! its object holds, and a method read off a value's prototype the
//! function that throws JavaScript's `TypeError` where the read is only
//! tested (refused elsewhere, for INT-054). The parity crate runs such
//! trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/486_*.ts` to `495_*.ts`);
//! these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    ClosureBody, Intrinsic, TypedExpr, TypedExprKind, TypedStmtKind,
};
use submilli_front_end::{Diagnostic, ExprId, FileId, StmtId, Type, TypeKind, TypedAst};

const FILE: FileId = FileId(4);

/// The note of a method read off a value whose value is kept.
fn method_note(text: &str) -> String {
    format!(
        "JavaScript reads `{text}` off its receiver unbound: a call of it runs the built-in on the receiver the call gives (with none, on `undefined`, where most built-ins throw `TypeError`), which the runtime's typed AST has no form for yet (the operator's decision on CD-020, owner EXT-001); call the method where it is read, or pass a function that calls it on its receiver"
    )
}

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// One diagnostic as a test reads it: the source text it is at, its
/// message, and the texts of its notes.
#[derive(Debug, PartialEq)]
struct Located {
    at: String,
    message: String,
    notes: Vec<String>,
}

fn located(source: &str) -> Vec<Located> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| at_text(source, diagnostic))
        .collect()
}

fn at_text(source: &str, diagnostic: &Diagnostic) -> Located {
    let text = |start: u32, end: u32| {
        source[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()].to_string()
    };
    Located {
        at: text(diagnostic.span.start, diagnostic.span.end),
        message: diagnostic.message.clone(),
        notes: diagnostic
            .notes
            .iter()
            .map(|(_, note)| note.clone())
            .collect(),
    }
}

/// The warning of STC0022 at a `// @ts-ignore`, which hides no error in
/// `submilli` mode (row `suppression-directives`, PRF-002).
const IGNORE_WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// The warning of STC0022 at the directive `// @ts-ignore`.
fn ignore_warning() -> Located {
    Located {
        at: "// @ts-ignore".to_string(),
        message: IGNORE_WARNING.to_string(),
        notes: Vec::new(),
    }
}

/// The refusal of the method `text` read as a value, at `text`.
fn method_value_at(text: &str) -> Located {
    Located {
        at: text.to_string(),
        message: not_lowered(&format!("the method `{text}` read as a value")),
        notes: vec![method_note(text)],
    }
}

/// The refusal of the member `text` read as a value off `receiver`, whose
/// values may be `primitive`s that have it as a built-in method and objects
/// that hold it in a field (I-349).
fn primitive_method_value_at(text: &str, receiver: &str, primitive: &str) -> Located {
    Located {
        at: text.to_string(),
        message: not_lowered(&format!("the method `{text}` read as a value")),
        notes: vec![format!(
            "TypeScript lets `{receiver}` hold {primitive}, whose member of this name is a built-in method, which JavaScript reads off the prototype unbound: a call of it runs the built-in on the receiver the call gives, which the runtime's typed AST has no form for yet (the operator's decision on CD-020, owner EXT-001); call the member where it is read, or give `{receiver}` a type no primitive is a value of"
        )],
    }
}

fn expressions(typed_ast: &TypedAst) -> Vec<(ExprId, &TypedExpr)> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .map(|id| (id, typed_ast.try_expr(id).unwrap()))
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The mangled names of the tree's `FunctionRef`s, in the order made.
fn function_refs(typed_ast: &TypedAst) -> Vec<String> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::FunctionRef { mangled, .. } => Some(mangled.as_str().to_string()),
            _ => None,
        })
        .collect()
}

/// The closures of the tree that throw `new TypeError(message)`: their
/// messages, in the order made.
fn unbound_methods(typed_ast: &TypedAst) -> Vec<String> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure {
                body: ClosureBody::Block(body),
                ..
            } => thrown_message(typed_ast, *body),
            _ => None,
        })
        .collect()
}

/// The message of the `throw new TypeError(…)` that the block `body` is.
fn thrown_message(typed_ast: &TypedAst, body: StmtId) -> Option<String> {
    let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(body).ok()?.kind else {
        return None;
    };
    let [statement] = statements.as_slice() else {
        return None;
    };
    let TypedStmtKind::Throw { value } = &typed_ast.try_stmt(*statement).ok()?.kind else {
        return None;
    };
    let thrown = expr(typed_ast, *value);
    let TypedExprKind::Call { mangled, args, .. } = &thrown.kind else {
        return None;
    };
    assert_eq!(mangled.as_str(), "submilli:prelude#TypeError#constructor");
    assert!(matches!(&thrown.ty, Type::ClassRef { name, .. } if name == "TypeError"));
    match &expr(typed_ast, *args.first()?).kind {
        TypedExprKind::String(message) => Some(message.clone()),
        _ => None,
    }
}

fn program(body: &str) -> String {
    format!("function main(): number {{\n{body}\n}}\n")
}

#[test]
fn a_function_of_the_global_scope_is_its_function_ref() {
    let typed_ast = lowered(&program(
        "  const p = parseInt;\n  const n = isNaN;\n  const a = Math.abs;\n  return p(\"1\") + a(-1) + [1].map(Math.floor).length + (n(1) ? 1 : 0);",
    ));
    assert_eq!(
        function_refs(&typed_ast),
        [
            "submilli:number#parseInt",
            "submilli:prelude#isNaN",
            "submilli:prelude#Math#abs",
            "submilli:prelude#Math#floor"
        ]
    );
    // At the checker's type of the read: `parseInt`'s optional radix.
    let parse = expressions(&typed_ast)
        .into_iter()
        .find_map(|(_, e)| match &e.kind {
            TypedExprKind::FunctionRef { name, .. } if name.name == "parseInt" => Some(&e.ty),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(parse, Type::Function { params, optional: 1, has_rest: false, .. } if params.len() == 2),
        "{parse:?}"
    );
}

#[test]
fn a_static_method_is_the_function_ref_of_its_interfaces_member() {
    // `Number.isInteger`, by name and by a literal key, off the built-in
    // itself (a name of the global scope, which has no effect);
    // `Number.parseFloat` and `Number.parseInt` are the global functions
    // JavaScript's are. (`console.log` is the host object's field since
    // SUB-2582, D-705: a `FieldAccess` of `console`.)
    let typed_ast = lowered(
        "function main(): number {\n  const l = console.log;\n  const i = Number[\"isInteger\"];\n  const d = Temporal.PlainDate.compare;\n  const f = Number.parseFloat;\n  const p = Number.parseInt;\n  l(i(1));\n  return 0;\n}\n",
    );
    assert!(
        expressions(&typed_ast).into_iter().any(|(_, e)| matches!(
            &e.kind,
            TypedExprKind::FieldAccess { name, .. } if name.name == "log"
        )),
        "{typed_ast:#?}"
    );
    assert_eq!(
        function_refs(&typed_ast),
        [
            "submilli:prelude#NumberConstructor#isInteger",
            "submilli:prelude#Temporal#PlainDateConstructor#compare",
            "submilli:number#parseFloat",
            "submilli:number#parseInt"
        ]
    );
    assert!(
        expressions(&typed_ast)
            .into_iter()
            .all(|(_, e)| !matches!(e.kind, TypedExprKind::EffectThen { .. }))
    );
    // Off another value of `Console` (a vtable interface since SUB-2582,
    // whose objects hold `log`: D-705), the field of the value, after it.
    let typed_ast = lowered(
        "function c(): Console {\n  return console;\n}\nfunction main(): number {\n  const t = typeof c().log;\n  return 0;\n}\n",
    );
    assert!(function_refs(&typed_ast).is_empty());
    assert!(unbound_methods(&typed_ast).is_empty());
    assert!(expressions(&typed_ast).into_iter().any(|(_, e)| matches!(
        &e.kind,
        TypedExprKind::FieldAccess { receiver, name, .. }
            if name.name == "log"
                && matches!(expr(&typed_ast, *receiver).kind, TypedExprKind::Call { .. })
    )));
    // `Console` alone of the prelude's interfaces of the vtable is read by
    // name (D-705, `holds_methods_by_name`): `Iterator`'s and `Object`'s
    // methods are the built-ins' own, read unbound off the prototype, the
    // function that throws where only tested and refused where kept
    // (D-353).
    let source = "function f(it: Iterator<number>, o: Object): number {\n  const t = typeof it.next;\n  const u = typeof o.toString;\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(unbound_methods(&typed_ast).len(), 2, "{typed_ast:#?}");
    assert!(expressions(&typed_ast).into_iter().all(|(_, e)| !matches!(
        &e.kind,
        TypedExprKind::FieldAccess { name, .. } if name.name == "next" || name.name == "toString"
    )));
    for (statement, text) in [
        ("const n = it.next;", "it.next"),
        ("const n = o.toString;", "o.toString"),
    ] {
        let source = format!(
            "function f(it: Iterator<number>, o: Object): number {{\n  {statement}\n  return 0;\n}}\n"
        );
        assert_eq!(
            located(&source).first(),
            Some(&method_value_at(text)),
            "{source}"
        );
    }
    // Off another value of an interface of static dispatch, which may be
    // an object of its own (`n: NumberConstructor`), the read is decided
    // by a value the lowering cannot test: refused, bare, under a
    // suppression directive (which hides nothing, its warning beside) and
    // beside an unrelated error.
    let static_value_at = |text: &str| {
        Located {
        at: text.to_string(),
        message: not_lowered(&format!(
            "the method `{text}` of a value of the interface `NumberConstructor` read as a value"
        )),
        notes: vec!["a value of `NumberConstructor` may be the built-in or another object that has the method, which the runtime's typed AST cannot tell apart yet (INT-131); read the method off the built-in's own name, or call it where it is read".to_string()],
    }
    };
    for (prelude, at) in [
        ("", "n.isInteger"),
        ("  // @ts-ignore\n", "n.isInteger"),
        ("  const x: number = \"x\";\n", "n.isInteger"),
    ] {
        let source = format!(
            "function main(): number {{\n  const n: NumberConstructor = Number;\n{prelude}  const l = n.isInteger;\n  return 0;\n}}\n"
        );
        let found = located(&source);
        assert_eq!(found.last(), Some(&static_value_at(at)), "{source}");
        assert_eq!(
            found.len(),
            1 + usize::from(prelude.contains("number")) + usize::from(prelude.contains("@ts")),
            "{source}"
        );
    }
}

#[test]
fn big_int_from_string_is_the_function_of_the_tree_that_calls_its_intrinsic() {
    // `BigInt.fromString`, which the back end calls by its intrinsic: a
    // function of the tree, as `JSON.parse` is (parity
    // `1057_big_int_from_string_as_a_value.ts` runs it, I-268).
    let typed_ast = lowered(&program(
        "  const f = BigInt.fromString;\n  const g = BigInt.fromString;\n  return typeof f(\"1\") === \"bigint\" && f === g ? 1 : 0;",
    ));
    let refs = function_refs(&typed_ast);
    assert_eq!(refs.len(), 2);
    assert_eq!(refs[0], refs[1]);
    let adapter = typed_ast
        .functions
        .iter()
        .find(|function| function.mangled_name.as_str() == refs[0])
        .unwrap();
    assert_eq!(adapter.name.name, "#BigInt.fromString");
    assert!(expressions(&typed_ast).into_iter().any(|(_, e)| matches!(
        e.kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::BigIntFromString,
            ..
        }
    )));
}

#[test]
fn a_namespaces_member_named_by_a_literal_key_is_read_as_its_property_access() {
    let typed_ast = lowered(&program(
        "  const a = Math[\"abs\"];\n  const p = JSON[\"parse\"];\n  const pi = Math[\"PI\"];\n  return a(-1) + pi;",
    ));
    let refs = function_refs(&typed_ast);
    assert_eq!(refs[0], "submilli:prelude#Math#abs");
    assert!(refs[1].ends_with("#%23JSON.parse"), "{refs:?}");
    assert!(expressions(&typed_ast).into_iter().any(|(_, e)| matches!(
        &e.kind,
        TypedExprKind::GlobalRef { mangled, .. } if mangled.as_str() == "submilli:prelude#Math#PI"
    )));
}

#[test]
fn an_intrinsic_is_a_function_of_the_tree_that_calls_it() {
    // Two reads of `JSON.parse` name one function; each intrinsic has its
    // own, of its parameters, returning (or, `assert`'s, running) its call.
    let typed_ast = lowered(&program(
        "  const a = JSON.parse;\n  const b = JSON.parse;\n  const s = JSON.stringify;\n  const t = assert;\n  t(a === b);\n  return s(a(\"1\")).length;",
    ));
    let refs = function_refs(&typed_ast);
    assert_eq!(refs.len(), 4);
    assert_eq!(refs[0], refs[1]);
    let adapters: Vec<_> = typed_ast
        .functions
        .iter()
        .filter(|function| function.mangled_name.as_str().contains("#%23"))
        .collect();
    let names: Vec<&str> = adapters.iter().map(|f| f.name.name.as_str()).collect();
    assert_eq!(names, ["#JSON.parse", "#JSON.stringify", "#assert"]);
    let mangled: Vec<&str> = adapters.iter().map(|f| f.mangled_name.as_str()).collect();
    assert_eq!(refs[0], mangled[0]);
    assert_eq!(refs[2], mangled[1]);
    assert_eq!(refs[3], mangled[2]);
    let arities: Vec<(usize, usize)> = adapters
        .iter()
        .map(|f| {
            (
                f.params.len(),
                f.params.iter().filter(|param| param.optional).count(),
            )
        })
        .collect();
    assert_eq!(arities, [(1, 0), (3, 2), (2, 1)]);
    let calls: Vec<Intrinsic> = adapters
        .iter()
        .map(|f| {
            let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(f.body).unwrap().kind else {
                panic!()
            };
            let call = match &typed_ast.try_stmt(statements[0]).unwrap().kind {
                TypedStmtKind::Return(Some(call)) | TypedStmtKind::Expr(call) => *call,
                other => panic!("{other:?}"),
            };
            match &expr(&typed_ast, call).kind {
                TypedExprKind::IntrinsicCall { kind, args } => {
                    assert_eq!(args.len(), f.params.len());
                    *kind
                }
                other => panic!("{other:?}"),
            }
        })
        .collect();
    assert_eq!(
        calls,
        [
            Intrinsic::JsonParse,
            Intrinsic::JsonStringify,
            Intrinsic::Assert
        ]
    );
    // An intrinsic called is its call, with no function of the tree.
    let typed_ast = lowered(&program("  return JSON.parse(\"1\") === 1 ? 1 : 0;"));
    assert!(function_refs(&typed_ast).is_empty());
    assert_eq!(typed_ast.functions.len(), 1);
}

#[test]
fn a_method_read_off_a_value_is_the_function_that_throws_where_it_is_only_tested() {
    // Each place whose value is only tested: `typeof`, `!`, `void`, a
    // statement of its own, the conditions of `if`, `while`, `do`, `for`
    // and `?:`, the left of `&&` and of the comma, a comparison with
    // `undefined` or `null`, through parentheses and `!` (the assertion).
    let tested = [
        "typeof s.charAt",
        "!s.charAt",
        "void s.charAt",
        "s.charAt === undefined",
        "null !== s.charAt",
        "(s.charAt, 1)",
        "typeof ((s.charAt))",
        "typeof s.charAt!",
        "xs.map === undefined",
        "typeof m.get",
        "typeof (1.5).toFixed",
        "typeof Uint8Array.of",
        "typeof o.toString",
        "typeof s[\"slice\"]",
    ];
    for (index, test) in tested.iter().enumerate() {
        let source = format!(
            "function main(): number {{\n  const s = \"ab\";\n  const xs = [1];\n  const m = new Map<string, number>();\n  const o = {{ a: 1 }};\n  const v = {test};\n  return {index};\n}}\n"
        );
        let typed_ast = lowered(&source);
        let thrown = unbound_methods(&typed_ast);
        assert_eq!(thrown.len(), 1, "{source}");
        assert!(
            thrown[0].ends_with(" called on null or undefined"),
            "{source}: {thrown:?}"
        );
        // After the receiver, for its effect: before the function, or held
        // where a literal key reads it as its values do (`dispatch`).
        assert!(
            expressions(&typed_ast).into_iter().any(|(_, e)| matches!(
                e.kind,
                TypedExprKind::EffectThen { .. } | TypedExprKind::Sequence { .. }
            )),
            "{source}"
        );
    }
    let statements = [
        "s.charAt;",
        "if (!s.charAt) { return 1; }",
        "while (!s.charAt) { return 1; }",
        "const t = !s.charAt ? 1 : 2;",
        "const u = s.charAt !== undefined && s.length > 1;",
    ];
    for statement in statements {
        let source = format!(
            "function main(): number {{\n  const s = \"ab\";\n  {statement}\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(
            unbound_methods(&typed_ast),
            ["String.prototype.charAt called on null or undefined"],
            "{source}"
        );
    }
    // Its type is the read's: a generic method's of its type parameters, a
    // rest method's of its rest, in a generic function of its own.
    let typed_ast = lowered(
        "function f<U>(xs: U[]): string {\n  return typeof xs.map + typeof \"\".concat;\n}\nfunction main(): number {\n  return f([1]).length;\n}\n",
    );
    let closures: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure {
                generics,
                runtime_generics,
                ..
            } => {
                assert_eq!(runtime_generics, &["U".to_string()]);
                let _ = generics;
                Some(&e.ty)
            }
            _ => None,
        })
        .collect();
    assert!(
        matches!(closures.as_slice(), [Type::Function { generics: map, .. }, Type::Function { has_rest: true, .. }] if map.names.len() == 1),
        "{closures:?}"
    );
    // Its parameters are the read's: those a call may leave out are the
    // trailing fixed ones before the rest (`splice(start, deleteCount?,
    // ...items)`).
    let typed_ast = lowered(&program(
        "  const xs = [1];\n  return typeof xs.splice === \"function\" ? 0 : 1;",
    ));
    let params: Vec<(bool, bool)> = expressions(&typed_ast)
        .into_iter()
        .find_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure { params, .. } => {
                Some(params.iter().map(|p| (p.optional, p.rest)).collect())
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(params, [(false, false), (true, false), (false, true)]);
}

#[test]
fn a_built_in_classs_method_only_tested_is_the_function_that_throws() {
    // A built-in class's method so read is the same function (D-706,
    // `is_tested_builtin_method`); kept, it is refused, and a script
    // class's method is refused tested too (its prototype's function, the
    // class's own, has no form: D-433, owner EXT-001).
    let source = "function main(): number {\n  const m = new Map<string, number>();\n  const t = typeof m.has;\n  return 0;\n}\n";
    assert_eq!(
        unbound_methods(&lowered(source)),
        ["Map.prototype.has called on null or undefined"]
    );
    for (source, at, class, method) in [
        (
            "function main(): number {\n  const m = new Map<string, number>();\n  const g = m.get;\n  return 0;\n}\n",
            "m.get",
            "Map",
            "get",
        ),
        (
            "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const t = typeof new C().m;\n  return 0;\n}\n",
            "new C().m",
            "C",
            "m",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].at, at);
        assert_eq!(
            found[0].message,
            not_lowered(&format!(
                "the method `{method}` of the class `{class}` read as a value"
            ))
        );
    }
}

#[test]
fn a_method_read_off_a_value_is_refused_where_its_value_is_kept() {
    // Kept, passed, returned, stored, compared with a function, the value
    // of `||`, `??`, the right of `&&` or of the comma, and the body of an
    // arrow function: JavaScript's unbound method has no form (INT-054).
    for (statement, text) in [
        ("const m = s.charAt;", "s.charAt"),
        ("const m = [s.charAt];", "s.charAt"),
        ("const m = { f: s.charAt };", "s.charAt"),
        ("const m = s.charAt === s.charAt;", "s.charAt"),
        ("const m = s.charAt || 1;", "s.charAt"),
        ("const m = true && s.charAt;", "s.charAt"),
        ("const m = (xs.pop(), s.charAt);", "s.charAt"),
        ("const m = () => s.charAt;", "s.charAt"),
        ("const m = xs.push;", "xs.push"),
        ("const m = s[\"charAt\"];", "s[\"charAt\"]"),
        ("const m = Uint8Array.of;", "Uint8Array.of"),
        ("const m = o.toString;", "o.toString"),
    ] {
        let source = format!(
            "function main(): number {{\n  const s = \"ab\";\n  const xs = [1];\n  const o = {{ a: 1 }};\n  {statement}\n  return 0;\n}}\n"
        );
        let found = located(&source);
        assert_eq!(found.first(), Some(&method_value_at(text)), "{source}");
    }
    // Under a suppression directive, which hides no error (its warning
    // beside), and beside an unrelated error, it is refused too; an error
    // at the value covers it.
    let source = "function main(): number {\n  const s = \"ab\";\n  // @ts-ignore\n  const m = s.charAt;\n  return 0;\n}\n";
    assert_eq!(
        located(source),
        [ignore_warning(), method_value_at("s.charAt")]
    );
    let source = "function main(): number {\n  const s = \"ab\";\n  const n: number = \"x\";\n  const m = s.charAt;\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[1], method_value_at("s.charAt"));
    let source = "function takes(n: number): number {\n  return n;\n}\nfunction main(): number {\n  const s = \"ab\";\n  return takes(s.charAt);\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].message.starts_with("Argument of type"),
        "{found:#?}"
    );
}

#[test]
fn a_member_a_primitive_value_has_as_a_method_read_as_a_value_names_the_primitive() {
    // Of an object type a string or a number is a value of (`{ at: F }`,
    // D-234): where the value is the primitive, JavaScript reads its
    // method unbound (CD-020 (a), EXT-001; I-349).
    for ty in [
        "{ at: (i: number) => unknown }",
        "{ at?: (i: number) => unknown }",
    ] {
        let source = format!(
            "function f(h: {ty}): unknown {{\n  const g = h.at;\n  return g;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        assert_eq!(
            located(&source),
            [primitive_method_value_at("h.at", "h", "a string")],
            "{source}"
        );
    }
    let source = "function f(h: { toFixed: (d: number) => string }): unknown {\n  return h.toFixed;\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        located(source),
        [primitive_method_value_at("h.toFixed", "h", "a number")]
    );
    // A boolean's (`valueOf(): boolean`) and a bigint's.
    for (ty, primitive) in [("boolean", "a boolean"), ("bigint", "a bigint")] {
        let source = format!(
            "function f(h: {{ valueOf: () => {ty} }}): unknown {{\n  return h.valueOf;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        assert_eq!(
            located(&source),
            [primitive_method_value_at("h.valueOf", "h", primitive)],
            "{source}"
        );
    }
}

#[test]
fn a_method_decided_by_the_value_reads_each_values_own() {
    // `if (x.at)` of a `string | { at?: … }`: the string's built-in (only
    // tested) and the object's field, by the value's tag; the narrowed
    // call calls what each holds.
    let typed_ast = lowered(
        "function f(x: string | { at?: (i: number) => string | undefined }): string {\n  if (x.at) {\n    return x.at(0) ?? \"u\";\n  }\n  return \"no\";\n}\nfunction main(): number {\n  return f(\"ab\").length;\n}\n",
    );
    assert_eq!(
        unbound_methods(&typed_ast),
        ["String.prototype.at called on null or undefined"]
    );
    let tags: Vec<_> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::TypeofTag { tag, .. } => Some(*tag),
            _ => None,
        })
        .collect();
    assert!(!tags.is_empty());
    assert!(expressions(&typed_ast).into_iter().any(|(_, e)| matches!(
        &e.kind,
        TypedExprKind::FieldAccess { name, .. } if name.name == "at"
    )));
    // A primitive value of the script's interface reads its method off its
    // prototype, an object its field.
    let typed_ast = lowered(
        "interface HasFixed {\n  toFixed(d: number): string;\n}\nfunction f(h: HasFixed): string {\n  return typeof h.toFixed;\n}\nfunction main(): number {\n  return f(1.5).length;\n}\n",
    );
    assert_eq!(
        unbound_methods(&typed_ast),
        ["Number.prototype.toFixed called on null or undefined"]
    );
    // Kept, it is refused as any method read off a value, its note naming
    // the primitive the receiver may hold (I-349): bare, under a
    // suppression directive, and beside an unrelated error.
    for prelude in ["", "  // @ts-ignore\n", "  const n: number = \"x\";\n"] {
        let source = format!(
            "function f(x: string | {{ at?: (i: number) => string }}): unknown {{\n{prelude}  return x.at;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let found = located(&source);
        assert_eq!(
            found.last(),
            Some(&primitive_method_value_at("x.at", "x", "a string")),
            "{source}"
        );
    }
    // Called where its values call it in no one way (a group of no such
    // member): the pin's error, which a suppression directive does not
    // hide, covers the callee's refusal.
    let source = "function f(x: number | { toFixed?: (n: number) => string } | string): string {\n  // @ts-ignore\n  return x.toFixed!(1);\n}\nfunction main(): number {\n  return 0;\n}\n";
    let found: Vec<String> = located(source).into_iter().map(|l| l.message).collect();
    assert_eq!(
        found,
        [
            "Property 'toFixed' does not exist on type 'string | number | { toFixed?: ((n: number) => string) | undefined; }'.",
            IGNORE_WARNING,
        ]
    );
    // Off a union's values of one interface, the closure of the first
    // member's method type, viewed as the union.
    let typed_ast = lowered(
        "function f(xs: string[] | number[]): boolean {\n  return typeof xs.push === \"function\" && !xs.indexOf;\n}\nfunction main(): number {\n  return f([1]) ? 1 : 0;\n}\n",
    );
    assert_eq!(unbound_methods(&typed_ast).len(), 2);
    let views = expressions(&typed_ast)
        .into_iter()
        .filter(|(_, e)| {
            matches!(&e.kind, TypedExprKind::Cast { value, check: None, target_ty }
                if matches!(expr(&typed_ast, *value).kind, TypedExprKind::Closure { .. })
                    && matches!(target_ty, Type::Union(_)))
        })
        .count();
    assert_eq!(views, 2);
    // Off two built-in classes (`has` of a `Map<…> | Set<…>`, classes
    // since SUB-489, INT-123), only tested: dispatched by class (D-444),
    // each class's closure of its member's type, two at each read.
    let typed_ast = lowered(
        "function f(u: Map<string, number> | Set<string>): number {\n  if (!u.has) {\n    return 1;\n  }\n  return typeof u.has === \"function\" ? 0 : 2;\n}\nfunction main(): number {\n  return f(new Set<string>());\n}\n",
    );
    assert_eq!(unbound_methods(&typed_ast).len(), 4);
    // Objects of a method read off the prototype and of a field, which
    // `typeof` does not tell apart (an array's `push`, an object's), are
    // refused as the union's member.
    let source = "function f(x: number[] | { push?: (n: number) => number }): string {\n  return typeof x.push;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].message,
        not_lowered("the member `x.push` of a union of types")
    );
    // A key that names a method: only tested, the method's branch; kept,
    // refused.
    let typed_ast = lowered(
        "function f(xs: number[], k: \"length\" | \"push\"): string {\n  return typeof xs[k];\n}\nfunction main(): number {\n  return f([1], \"push\").length;\n}\n",
    );
    assert_eq!(
        unbound_methods(&typed_ast),
        ["Array.prototype.push called on null or undefined"]
    );
    for prelude in ["", "  // @ts-ignore\n", "  const n: number = \"x\";\n"] {
        let source = format!(
            "function f(xs: number[], k: \"length\" | \"push\"): unknown {{\n{prelude}  return xs[k];\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let found = located(&source);
        assert_eq!(found.last(), Some(&method_value_at("xs[k]")), "{source}");
    }
    // An optional method of the script's interface held by a primitive
    // (D-234), called under `!` or narrowed: the number's `toFixed`, the
    // object's method (I-211's case through the interface).
    for call in [
        "return h.toFixed!(1);",
        "if (h.toFixed) {\n    return h.toFixed(2);\n  }\n  return \"none\";",
    ] {
        let source = format!(
            "interface I {{\n  toFixed?(n: number): string;\n}}\nfunction f(h: I): string {{\n  {call}\n}}\nfunction main(): number {{\n  return f(1.25).length;\n}}\n"
        );
        let calls = common::described_calls(&lowered(&source));
        assert!(
            calls.iter().any(|call| call.contains("Number.toFixed"))
                && calls.iter().any(|call| call.contains("#I.toFixed")),
            "{source}: {calls:?}"
        );
    }
}

#[test]
fn a_method_under_a_non_null_assertion_decided_by_the_value_asserts_the_field_where_it_is_held() {
    // `x.toFixed!(n)` of a `number | { toFixed?: … }` (I-211): the
    // receiver, then the callee held, the objects' field asserted present
    // there, then the arguments, then the dispatch.
    let typed_ast = lowered(
        "function f(x: number | { toFixed?: (n: number) => string }, n: number): string {\n  return x.toFixed!(n);\n}\nfunction main(): number {\n  return f(1, 2).length;\n}\n",
    );
    let held: Vec<(String, ExprId)> = (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, value, .. } => Some((name.name.clone(), *value)),
                _ => None,
            }
        })
        .collect();
    let names: Vec<&str> = held.iter().map(|(name, _)| name.as_str()).collect();
    let callee = names
        .iter()
        .position(|name| name.starts_with("#callee"))
        .unwrap_or_else(|| panic!("{names:?}"));
    let argument = names
        .iter()
        .position(|name| name.starts_with("#argument"))
        .unwrap_or_else(|| panic!("{names:?}"));
    assert!(callee < argument, "{names:?}");
    let asserted = expressions(&typed_ast).into_iter().any(|(_, e)| {
        matches!(&e.kind, TypedExprKind::NonNullAssert { value }
            if matches!(&expr(&typed_ast, *value).kind, TypedExprKind::FieldAccess { name, .. } if name.name == "toFixed"))
    });
    assert!(asserted);
    // The number's group calls `Number#toFixed`.
    assert!(
        common::described_calls(&typed_ast)
            .iter()
            .any(|call| call.contains("Number.toFixed")),
        "{:?}",
        common::described_calls(&typed_ast)
    );
}

#[test]
fn a_method_of_the_script_interface_is_the_function_its_object_holds() {
    let typed_ast = lowered(
        "interface I {\n  m(): number;\n  r?(): void;\n}\nfunction main(): number {\n  const o: I = { m: () => 3 };\n  const g = o.m;\n  const h = o[\"m\"];\n  if (o.r) {\n    o.r();\n  }\n  return g() + h();\n}\n",
    );
    let fields: Vec<&str> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::FieldAccess { name, .. } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(fields.iter().filter(|name| **name == "m").count(), 2);
    assert!(fields.contains(&"r"));
    assert!(unbound_methods(&typed_ast).is_empty());
}

#[test]
fn a_member_of_a_value_typed_by_the_global_scope_is_the_values_own_field() {
    // A value of the script whose type takes the declarations of a
    // namespace's function or of an intrinsic (`Pick<typeof Math, "abs">`,
    // `typeof JSON`) holds its own functions: called, read and named by a
    // literal key, each is the value's field, never the global's.
    let typed_ast = lowered(
        "function main(): number {\n  const m: Pick<typeof Math, \"abs\"> = { abs: (x: number) => x * 2 };\n  const f = m.abs;\n  const t = typeof m.abs;\n  const j: typeof JSON = {\n    parse: (text: string): unknown => 7,\n    stringify: (value: unknown): string => \"s\",\n  };\n  const p = j.parse;\n  return m.abs(3) + f(4) + m[\"abs\"](5) + j.stringify(1).length + (j.parse(\"2\") === 7 ? 1 : 0);\n}\n",
    );
    assert!(
        function_refs(&typed_ast).is_empty(),
        "{:?}",
        function_refs(&typed_ast)
    );
    assert!(unbound_methods(&typed_ast).is_empty());
    assert!(!expressions(&typed_ast).into_iter().any(|(_, e)| matches!(
        &e.kind,
        TypedExprKind::IntrinsicCall { .. } | TypedExprKind::Call { .. }
    )));
    // The intrinsics' functions of the tree are none: `main` alone.
    assert_eq!(typed_ast.functions.len(), 1);
    let fields: Vec<&str> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::FieldAccess { name, .. } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fields.iter().filter(|name| **name == "abs").count(),
        4,
        "{fields:?}"
    );
    assert_eq!(
        fields.iter().filter(|name| **name == "parse").count(),
        2,
        "{fields:?}"
    );
    assert_eq!(
        fields.iter().filter(|name| **name == "stringify").count(),
        1,
        "{fields:?}"
    );
    // The namespace and the intrinsics' object by name are still the
    // global's.
    let typed_ast = lowered(&program(
        "  const f = Math.abs;\n  const p = JSON.parse;\n  return f(-1) + (p(\"1\") === 1 ? 1 : 0);",
    ));
    assert_eq!(function_refs(&typed_ast).len(), 2);
}

/// The narrowed reads of `typed_ast` whose reference no binding of the
/// tree roots (I-269, INT-054): each the type its held value is
/// declared at, the held value's kind, and the narrowed type.
fn held_narrowings(typed_ast: &TypedAst) -> Vec<(Type, String, Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| {
            let TypedExprKind::Sequence { stmts, result } = &e.kind else {
                return None;
            };
            let [stmt] = stmts.as_slice() else {
                return None;
            };
            let TypedStmtKind::Const { name, ty, value, .. } = &typed_ast.try_stmt(*stmt).ok()?.kind
            else {
                return None;
            };
            if !name.name.starts_with("#narrowed_") {
                return None;
            }
            let narrowed = expr(typed_ast, *result);
            let TypedExprKind::Narrowed { source, .. } = &narrowed.kind else {
                panic!("{narrowed:#?}");
            };
            assert!(
                matches!(&expr(typed_ast, *source).kind, TypedExprKind::LocalRef { ident, .. } if ident.name == name.name)
            );
            assert_eq!(&e.ty, &narrowed.ty);
            let held = match &expr(typed_ast, *value).kind {
                TypedExprKind::FunctionRef { mangled, .. } => mangled.as_str().to_string(),
                other => format!("{other:?}"),
            };
            Some((ty.clone(), held, narrowed.ty.clone()))
        })
        .collect()
}

#[test]
fn an_intrinsic_read_the_checker_narrowed_is_its_held_function_narrowed() {
    let _trusted = common::trusting_guards();
    // A type guard narrows the read `JSON.parse`, a property of the
    // intrinsics' object, which no binding of the tree roots (I-269): the
    // read is the tree's function of the intrinsic's type, held, and the
    // held value narrowed (INT-054), bare, beside an error under a
    // suppression directive (which does not hide it, its warning beside)
    // and beside an unrelated error, and the first read lowered, when
    // narrowed, gives the tree's function no other type than the
    // intrinsic's. Each narrowed read is row `stable-predicate-reference`'s
    // error (PRF-028), lowered all the same.
    let guard = "function isP(x: unknown): x is (text: string, extra?: number) => string {\n  return typeof x === \"function\";\n}\n";
    for (prelude, errors) in [
        ("", 0),
        ("    // @ts-ignore\n    const m: number = \"x\";\n", 2),
        ("    const n: number = \"x\";\n", 1),
    ] {
        let source = format!(
            "{guard}function main(): number {{\n  if (isP(JSON.parse)) {{\n{prelude}    const p = JSON.parse;\n    return p(\"1\", 2).length;\n  }}\n  return 0;\n}}\n"
        );
        let (typed_ast, diagnostics) =
            common::typecheck_reading_unnarrowed(&source, FILE, &["JSON.parse"]);
        assert_eq!(diagnostics.len(), errors, "{source}\n{diagnostics:#?}");
        let held = held_narrowings(&typed_ast);
        assert_eq!(held.len(), 1, "{held:#?}");
        let (declared, function, narrowed) = &held[0];
        assert_eq!(function, "main#<intrinsic>#%23JSON.parse");
        assert_ne!(declared, narrowed);
        assert!(matches!(narrowed, Type::Function { .. }), "{narrowed:?}");
        // The tree's function is of the intrinsic's declared type.
        let function = typed_ast
            .functions
            .iter()
            .find(|f| f.name.name == "#JSON.parse")
            .unwrap();
        assert!(
            matches!(declared, Type::Function { ret, .. } if **ret == function.return_type),
            "{declared:?} {function:#?}"
        );
    }
    // By a literal key, which the element route narrows, once (an
    // intrinsic, and a namespace's function narrowed to an intersection).
    let typed_ast = common::lowered_reading_unnarrowed(
        &format!(
            "{guard}function isT(x: unknown): x is {{ tag: string }} {{\n  return typeof x === \"function\";\n}}\nfunction main(): number {{\n  if (isP(JSON[\"parse\"])) {{\n    const p = JSON[\"parse\"];\n    if (isT(Math[\"abs\"])) {{\n      const a = Math[\"abs\"];\n      return String(p(\"1\", 2)).length + a(-1);\n    }}\n  }}\n  return 0;\n}}\n"
        ),
        FILE,
        &["JSON[\"parse\"]", "Math[\"abs\"]"],
    );
    let held: Vec<String> = held_narrowings(&typed_ast)
        .into_iter()
        .map(|(_, function, narrowed)| {
            format!("{function}: {}", matches!(narrowed, Type::Intersection(_)))
        })
        .collect();
    assert_eq!(
        held,
        [
            "main#<intrinsic>#%23JSON.parse: false",
            "submilli:prelude#Math#abs: true"
        ]
    );
    // The guard's condition refused (an accessor beside it), the narrowed
    // read is the first lowered: no internal failure, the refusal alone.
    let source = format!(
        "{guard}function main(): number {{\n  if (isP(JSON.parse) && ({{ get v(): boolean {{ return true; }} }}).v) {{\n    const p = JSON.parse;\n    return p(\"1\", 2).length;\n  }}\n  return 0;\n}}\n"
    );
    let (_, found) = common::typecheck_reading_unnarrowed(&source, FILE, &["JSON.parse"]);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].message, not_lowered("a `GetAccessor`"));
    // Of `== true`, which narrows and lowers as `=== true` (row
    // `loose-eq-as-strict`, PRF-003), the read is narrowed and lowered.
    common::lowered_reading_unnarrowed(
        &format!(
            "{guard}function main(): number {{\n  if (isP(JSON.parse) == true) {{\n    const p = JSON.parse;\n    return p(\"1\", 2).length;\n  }}\n  return 0;\n}}\n"
        ),
        FILE,
        &["JSON.parse"],
    );
    // Outside the guard's branch, the read is the function at its type.
    let typed_ast = lowered(&format!(
        "{guard}function main(): number {{\n  const p = JSON.parse;\n  return isP(p) ? 1 : 0;\n}}\n"
    ));
    assert_eq!(function_refs(&typed_ast).len(), 1);
    assert!(held_narrowings(&typed_ast).is_empty());
}

#[test]
fn a_function_read_the_checker_narrowed_is_its_held_reference_narrowed() {
    let _trusted = common::trusting_guards();
    // A named import of a package's function narrowed by a type guard
    // (`isS(v4)`): the `FunctionRef` names a `() => string`, held, and the
    // held value is narrowed to the guard's type (I-269, INT-054), bare,
    // beside an error under a suppression directive (which does not hide
    // it, its warning beside), beside an unrelated error and as the first
    // read.
    let guard = "import { v4 } from \"submilli:uuid\";\nfunction isS(x: unknown): x is { tag: string } {\n  return false;\n}\n";
    for (prelude, errors) in [
        ("", 0),
        ("    // @ts-ignore\n    const m: number = \"x\";\n", 2),
        ("    const n: number = \"x\";\n", 1),
    ] {
        let source = format!(
            "{guard}function main(): number {{\n  if (isS(v4)) {{\n{prelude}    const t = typeof v4;\n    return 4;\n  }}\n  return 0;\n}}\n"
        );
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), errors, "{source}\n{diagnostics:#?}");
        let held = held_narrowings(&typed_ast);
        assert_eq!(held.len(), 1, "{held:#?}");
        let (declared, function, narrowed) = &held[0];
        assert_eq!(function, "submilli:uuid#v4");
        assert!(matches!(declared, Type::Function { .. }), "{declared:?}");
        assert!(!matches!(narrowed, Type::Function { .. }), "{narrowed:?}");
    }
    // Outside the branch, and in it under a guard of its own type, the
    // read is the function.
    let typed_ast = lowered(&format!(
        "{guard}function isF(x: unknown): x is () => string {{\n  return true;\n}}\nfunction main(): number {{\n  const f = v4;\n  if (isF(v4)) {{\n    const g = v4;\n    return g().length;\n  }}\n  return f().length;\n}}\n"
    ));
    assert_eq!(function_refs(&typed_ast).len(), 3);
    assert!(held_narrowings(&typed_ast).is_empty());
}

#[test]
fn a_placeholder_takes_back_the_function_of_an_intrinsic_it_reads() {
    // A value replaced by a placeholder (an error at it, a refusal beside
    // it) reads no intrinsic's function: the tree declares none.
    for statement in [
        "  const f: number = JSON.parse;",
        "  const s = \"a\";\n  const f = [JSON.stringify, s.charAt];",
    ] {
        let source = program(&format!("{statement}\n  return 0;"));
        let (typed_ast, diagnostics) = common::typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        let names: Vec<&str> = typed_ast
            .functions
            .iter()
            .map(|f| f.name.name.as_str())
            .collect();
        assert_eq!(names, ["main"], "{source}");
    }
    // Read again after the placeholder, it is declared once.
    let source = program(
        "  const f: number = JSON.parse;\n  const g = JSON.parse;\n  return g(\"1\") === 1 ? 0 : 1;",
    );
    let (typed_ast, _) = common::typecheck_to_typed_ast(&source, FILE);
    assert_eq!(typed_ast.functions.len(), 2, "{source}");
}

#[test]
fn in_a_program_with_errors_the_values_lower_beside_the_errors() {
    // The checker's errors alone: each value lowers, and a method read off
    // a value whose read an error covers adds none.
    let source = "function main(): number {\n  const p = parseInt;\n  const l = console.log;\n  const j = JSON.parse;\n  const t = typeof \"a\".charAt;\n  const n: number = missing;\n  return p(\"1\");\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].message, "Cannot find name 'missing'.");
    // A member named after commas (INT-054), an operand of which has the
    // error, and beside one.
    let source = "function main(): number {\n  const a = (missing(), Math).floor(1.5);\n  const b = (main(), Math).PI;\n  const n: number = other;\n  return a + b;\n}\n";
    let found: Vec<String> = located(source).into_iter().map(|l| l.message).collect();
    assert_eq!(
        found,
        ["Cannot find name 'missing'.", "Cannot find name 'other'."],
        "{source}"
    );
    // A suppression directive hides neither: each value's error, and the
    // directive's warning.
    let source = "function main(): number {\n  // @ts-ignore\n  const a: string = parseInt;\n  const b: string = JSON.parse;\n  return 0;\n}\n";
    let found: Vec<String> = located(source).into_iter().map(|l| l.message).collect();
    assert_eq!(
        found,
        [
            "Type '(string: string, radix?: number | undefined) => number' is not assignable to type 'string'.",
            "Type '(text: string) => unknown' is not assignable to type 'string'.",
            IGNORE_WARNING,
        ]
    );
}

#[test]
fn many_reads_are_linear() {
    use std::time::{Duration, Instant};
    let mut body = String::new();
    for i in 0..3_000 {
        let _ = writeln!(
            body,
            "  const a{i} = parseInt;\n  const b{i} = console.log;\n  const c{i} = JSON.parse;\n  const d{i} = typeof s.charAt;"
        );
    }
    let mut nested = String::from("s.charAt");
    for _ in 0..200 {
        nested = format!("({nested})");
    }
    // A name of the global scope after many commas, and a long chain of
    // members named through parentheses (INT-054).
    let mut commas = String::from("Math");
    for _ in 0..400 {
        commas = format!("(k(), {commas})");
    }
    for i in 0..3_000 {
        let _ = writeln!(body, "  const e{i} = (Temporal).Now.instant;");
    }
    let source = format!(
        "function k(): number {{\n  return 1;\n}}\n{}",
        program(&format!(
            "  const s = \"ab\";\n{body}  const deep = typeof {nested};\n  const pi = {commas}.PI;\n  return 0;"
        ))
    );
    let started = Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // One function of the tree for every read of `JSON.parse` (beside `k`
    // and `main`).
    assert_eq!(typed_ast.functions.len(), 3);
}

#[test]
fn the_tables_are_the_same_in_any_order_of_reads() {
    let reads = [
        "const a = parseInt;",
        "const b = console.log;",
        "const c = JSON.stringify;",
        "const d = typeof [1].map;",
        "const e = typeof new Map<string, boolean>().get;",
    ];
    let tables = |order: &[usize]| {
        let body: Vec<&str> = order.iter().map(|index| reads[*index]).collect();
        let typed_ast = lowered(&program(&format!("  {}\n  return 0;", body.join("\n  "))));
        let mut shapes = typed_ast.shapes.clone();
        shapes.sort_by_key(|shape| format!("{shape:?}"));
        (typed_ast.runtime_type_tests, shapes)
    };
    let first = tables(&[0, 1, 2, 3, 4]);
    for order in [
        [4, 3, 2, 1, 0],
        [1, 0, 3, 2, 4],
        [2, 4, 0, 1, 3],
        [3, 1, 4, 0, 2],
    ] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

#[test]
fn the_tables_are_the_same_in_any_order_of_int_054s_reads() {
    let _trusted = common::trusting_guards();
    // INT-054's forms (D-357): a member named after a comma's operand, a
    // narrowed read held, a method whose predicate is of `this`, through a
    // receiver of its interface and of the one that inherits it.
    let prelude = "interface Tree {\n  size: number;\n  isLeaf(): this is Leaf;\n}\ninterface Leaf extends Tree {\n  value: number;\n}\nfunction k(): number {\n  return 1;\n}\nfunction isP(x: unknown): x is (text: string, extra?: number) => string {\n  return typeof x === \"function\";\n}\n";
    let reads = [
        "const a = (k(), Math).floor(1.5);",
        "const b = isP(JSON.parse) ? JSON.parse : undefined;",
        "const c = t.isLeaf() ? t.value : t.size;",
        "const d = l.isLeaf() ? l.value : 0;",
        "const e = (k(), JSON).stringify([t.size]);",
    ];
    // (`JSON.parse` narrowed is row `stable-predicate-reference`'s error,
    // PRF-028, lowered all the same.)
    let tables = |order: &[usize]| {
        let body: Vec<&str> = order.iter().map(|index| reads[*index]).collect();
        let typed_ast = common::lowered_reading_unnarrowed(
            &format!(
                "{prelude}function main(t: Tree, l: Leaf): number {{\n  {}\n  return 0;\n}}\n",
                body.join("\n  ")
            ),
            FILE,
            &["JSON.parse"],
        );
        let mut shapes = typed_ast.shapes.clone();
        shapes.sort_by_key(|shape| format!("{shape:?}"));
        (typed_ast.runtime_type_tests, shapes)
    };
    let first = tables(&[0, 1, 2, 3, 4]);
    for order in [
        [4, 3, 2, 1, 0],
        [1, 0, 3, 2, 4],
        [2, 4, 0, 1, 3],
        [3, 1, 4, 0, 2],
    ] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

#[test]
fn no_interface_of_the_runtime_read_off_a_value_has_an_optional_method_or_a_lone_guard() {
    // What the closure of a method read off a value rests on: the method
    // is there on every value of its interface (none is optional), and its
    // type is a plain function's: no type guard but `Array.isArray`, a
    // static method, which is its `FunctionRef`, and the signature of
    // `every` that a type guard's callback chooses (`this is S[]`), whose
    // method has another and so is not lowered as a value (CD-035).
    for package in common::runtime() {
        for (name, symbol) in &package.types {
            let TypeKind::Interface {
                methods, dispatch, ..
            } = &symbol.kind
            else {
                continue;
            };
            for (method, sig) in methods {
                assert!(!sig.optional, "{name}#{method}");
                if *dispatch != submilli_front_end::Dispatch::Static {
                    let is_every = method == "every" && !sig.overloads.is_empty();
                    assert!(is_every || sig.predicate.is_none(), "{name}#{method}");
                }
            }
        }
    }
}

// ---------------------------------------------------------------------
// Members named through parentheses and commas (INT-054, I-041)
// ---------------------------------------------------------------------

/// The `EffectThen`s of the tree that are no operand of another, each as
/// the chain of its effects' callees (`g`, `h`) and what it ends in.
fn effect_chains(typed_ast: &TypedAst) -> Vec<String> {
    let inner: Vec<ExprId> = expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::EffectThen { result, .. } => Some(*result),
            _ => None,
        })
        .collect();
    expressions(typed_ast)
        .into_iter()
        .filter(|(id, e)| matches!(e.kind, TypedExprKind::EffectThen { .. }) && !inner.contains(id))
        .map(|(id, _)| {
            let mut parts = Vec::new();
            let mut at = id;
            while let TypedExprKind::EffectThen { effect, result } = &expr(typed_ast, at).kind {
                parts.push(match &expr(typed_ast, *effect).kind {
                    TypedExprKind::Call { mangled, .. } => mangled.as_str().to_string(),
                    other => format!("{other:?}"),
                });
                at = *result;
            }
            parts.push(match &expr(typed_ast, at).kind {
                TypedExprKind::Call { mangled, .. } => format!("call {}", mangled.as_str()),
                TypedExprKind::FunctionRef { mangled, .. } => format!("ref {}", mangled.as_str()),
                TypedExprKind::IntrinsicCall { kind, .. } => format!("intrinsic {kind:?}"),
                TypedExprKind::GlobalRef { mangled, .. } => format!("global {}", mangled.as_str()),
                other => format!("{other:?}"),
            });
            parts.join(" ; ")
        })
        .collect()
}

#[test]
fn a_member_of_the_global_scope_named_after_commas_is_read_after_their_operands() {
    // JavaScript evaluates the operands of the commas before the name,
    // drops their values and reads the name's member: the member's own
    // form, below an `EffectThen` per operand, in order; in parentheses
    // alone, the member's form itself.
    let typed_ast = lowered(&program(
        "  const a = (g(), Math).floor(2.5);\n  const b = (g(), (h(), Math))[\"abs\"](-3);\n  const c = (g(), JSON).stringify([1]);\n  const d = (g(), Number).isInteger;\n  const e = (g(), Temporal).Now.instant();\n  const f = (Math).floor(1.5) + (Math)[\"PI\"];\n  return a + b + c.length + f;",
    )
    .replace("function main", "function g(): number {\n  return 1;\n}\nfunction h(): number {\n  return 2;\n}\nfunction main"));
    assert_eq!(
        effect_chains(&typed_ast),
        [
            "main#g ; call submilli:prelude#Math#floor",
            "main#g ; main#h ; call submilli:prelude#Math#abs",
            "main#g ; intrinsic JsonStringify",
            "main#g ; ref submilli:prelude#NumberConstructor#isInteger",
            "main#g ; call submilli:prelude#Temporal#Now#instant",
        ]
    );
}

#[test]
fn a_receiver_that_is_no_name_of_the_global_scope_is_not_named() {
    // A conditional or a comma whose value is a namespace is the
    // namespace's object, a value the contract has no form of (CD-018):
    // its member, called or read, is refused as before.
    let source = format!(
        "function g(): number {{\n  return 1;\n}}\n{}",
        program(
            "  const n = 1;\n  const a = (n > 0 ? Math : Math).floor(1.5);\n  const m = (g(), Math);\n  return a;"
        )
    );
    assert_eq!(
        located(&source),
        [
            Located {
                at: "(n > 0 ? Math : Math).floor(1.5)".to_string(),
                message: not_lowered("a call of a callee that is not a name"),
                notes: vec![
                    "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name the member through `Math` where it is called".to_string(),
                ],
            },
            Located {
                at: "Math".to_string(),
                message: not_lowered("the namespace `Math` read as a value"),
                notes: vec![
                    "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name its members where they are used (`Math.<member>`), or pass a function or an object of the program's own".to_string(),
                ],
            },
        ]
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

/// The fewest blocks around the statement `statement` of `main` (after
/// `prelude`) at which the lowering reports the tree's height limit.
fn height_threshold(prelude: &str, statement: &str) -> usize {
    height_threshold_reading(prelude, statement, &[])
}

/// [`height_threshold`] of a statement that reads each of `reads` as a
/// predicate's call narrowed it (rejected, and lowered all the same).
fn height_threshold_reading(prelude: &str, statement: &str, reads: &[&str]) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 990..1_024 {
        let source = format!(
            "{prelude}\nfunction main(): number {{{}{statement}{} return 1; }}",
            "{".repeat(count),
            "}".repeat(count)
        );
        let (_, diagnostics) = common::typecheck_reading_unnarrowed(&source, FILE, reads);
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
fn each_node_the_lowering_makes_counts_to_the_trees_height() {
    const S: &str = "const s = \"ab\";";
    const PICK: &str = "function pick(b: boolean): number | { toFixed?: (n: number) => string } { return b ? 1 : {}; }\nfunction must(b: boolean): number | { toFixed: (n: number) => string } { return b ? 1 : { toFixed: (n: number) => \"o\" }; }";
    let _trusted = common::trusting_guards();
    // A method read off a value: the receiver's effect and the closure
    // under `EffectThen`, the closure's block, its `throw`, the
    // constructor's call and its message, four levels below a getter's
    // read of the value.
    let getter = height_threshold(S, " const v = !s.length; ");
    let unbound = height_threshold(S, " const v = !s.charAt; ");
    assert_eq!(unbound, getter - 4);
    // Off a union's values of one interface, its view as the union a level
    // above the closure.
    let union = height_threshold(
        "const xs: string[] | number[] = [1];",
        " const v = !xs.push; ",
    );
    assert_eq!(union, unbound - 1);
    // A function, a static method and an intrinsic of the global scope
    // are a leaf, as a value of it is.
    let leaf = height_threshold("", " const v = console; ");
    for read in ["parseInt", "JSON.parse", "Math[\"abs\"]"] {
        assert_eq!(
            height_threshold("", &format!(" const v = {read}; ")),
            leaf,
            "{read}"
        );
    }
    // `console.log` is the host object's field since SUB-2582 (D-705), a
    // level above the object.
    assert_eq!(height_threshold("", " const v = console.log; "), leaf - 1);
    // A member of the global scope named after commas: an `EffectThen` a
    // level for each operand, in parentheses alone none (INT-054).
    let g = "function g(): number { return 1; }";
    let plain = height_threshold(g, " const v = Math.PI; ");
    assert_eq!(height_threshold(g, " const v = (Math).PI; "), plain);
    assert_eq!(
        height_threshold(g, " const v = (g(), Math).PI; "),
        plain - 1
    );
    assert_eq!(
        height_threshold(g, " const v = (g(), (g(), Math)).floor(1); "),
        height_threshold(g, " const v = Math.floor(1); ") - 2
    );
    // A narrowed read with no binding to narrow (I-269): the held value a
    // level below the narrowing of a local's read (INT-054).
    let guard = "function isP(x: unknown): x is (text: string, extra?: number) => string { return typeof x === \"function\"; }\nconst j = JSON.parse;";
    let local = height_threshold(guard, " if (isP(j)) { const v = j; } ");
    let held = height_threshold_reading(
        guard,
        " if (isP(JSON.parse)) { const v = JSON.parse; } ",
        &["JSON.parse"],
    );
    assert_eq!(held, local - 1);
    // I-211: the objects' field asserted where the callee is held is a
    // level above the field's read, which holds the group's view.
    let required = height_threshold(PICK, " const v = must(true).toFixed(1); ");
    let asserted = height_threshold(PICK, " const v = pick(true).toFixed!(1); ");
    assert_eq!(asserted, required - 1);
}

#[test]
fn a_built_in_method_tested_off_a_union_is_the_function_that_throws() {
    // By a key of several names off a union of a class of the global
    // scope and an object type (`keyed`, D-706): `Map`'s `has` is the
    // function that throws, the object's `has` its own field. Off a union
    // of the script's interfaces, `toString` is `Object`'s, a built-in
    // interface of the vtable that is no `Console`: the function that
    // throws, no field read by name (D-705).
    let typed_ast = lowered(
        "function t(u: Map<string, number> | { has: number; size: number }, k: \"has\" | \"size\"): string {\n  return typeof u[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(
        unbound_methods(&typed_ast),
        ["Map.prototype.has called on null or undefined"]
    );
    let typed_ast = lowered(
        "interface P {\n  a: number;\n}\ninterface Q {\n  b: string;\n}\nfunction f(u: P | Q): string {\n  return typeof u.toString;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(
        unbound_methods(&typed_ast),
        ["Object.prototype.toString called on null or undefined"]
    );
    assert!(expressions(&typed_ast).into_iter().all(|(_, e)| !matches!(
        &e.kind,
        TypedExprKind::FieldAccess { name, .. } if name.name == "toString"
    )));
}
