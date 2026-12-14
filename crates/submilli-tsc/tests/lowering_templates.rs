//! Tagged templates through the API (INT-045, CD-016, D-341): `` tag`a${x}b` ``
//! is the call of its tag with the site's template object (the contract's
//! `TemplateObject`: the cooked and raw strings) as the first argument and
//! the substitutions after it, on every call path the lowering has. The
//! parity crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/453_*.ts` to `456_*.ts`);
//! these tests hold the tree's form, the strings and the refusals.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedArrayElement, TypedExprKind, TypedStmtKind};
use submilli_front_end::{Diagnostic, ExprId, FileId, Member, StmtId, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, each as (the text it is at, its message,
/// its notes).
fn located(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic: &Diagnostic| {
            (
                text_at(source, diagnostic.span.start, diagnostic.span.end).to_string(),
                diagnostic.message.clone(),
                diagnostic
                    .notes
                    .iter()
                    .map(|(_, note)| note.clone())
                    .collect(),
            )
        })
        .collect()
}

fn text_at(source: &str, start: u32, end: u32) -> &str {
    &source[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()]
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

/// The template objects of `typed_ast`, in the order of their nodes, each
/// as (its cooked strings, its raw strings).
fn template_objects(typed_ast: &TypedAst) -> Vec<(Vec<Option<String>>, Vec<String>)> {
    ids(typed_ast)
        .into_iter()
        .filter_map(|id| match &expr(typed_ast, id).kind {
            TypedExprKind::TemplateObject { cooked, raw } => Some((cooked.clone(), raw.clone())),
            _ => None,
        })
        .collect()
}

/// The expression `id` as a text of its form: each node's kind with what
/// tells it apart, its children inside, and, of a call, its type.
fn render(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = expr(typed_ast, id);
    let child = |id: ExprId| render(typed_ast, id);
    match &typed.kind {
        TypedExprKind::TemplateObject { cooked, raw } => {
            format!("<template {cooked:?} raw {raw:?}: {}>", typed.ty)
        }
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        TypedExprKind::Number(value) => value.to_string(),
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
        TypedExprKind::FieldAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::Call { .. }
        | TypedExprKind::GenericCall { .. }
        | TypedExprKind::IntrinsicCall { .. }
        | TypedExprKind::CallClosure { .. }
        | TypedExprKind::MethodCall { .. }
        | TypedExprKind::GenericMethodCall { .. } => render_call(typed_ast, id),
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

/// The call `id` as a text of its form ([`render`]).
fn render_call(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = expr(typed_ast, id);
    let child = |id: ExprId| render(typed_ast, id);
    let list = |ids: &[ExprId]| {
        ids.iter()
            .map(|id| child(*id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let member_text = |member: &Member| match member {
        Member::Named(name) => name.name.clone(),
        Member::CallSignature(_) => "<call>".to_string(),
        Member::ConstructSignature(_) => "<new>".to_string(),
    };
    match &typed.kind {
        TypedExprKind::Call { mangled, args, .. } => {
            format!("{}({}): {}", mangled.as_str(), list(args), typed.ty)
        }
        TypedExprKind::GenericCall {
            mangled,
            type_args,
            args,
            ..
        } => {
            let args: Vec<ExprId> = args.iter().map(|arg| arg.expr).collect();
            let type_args: Vec<String> = type_args.iter().map(ToString::to_string).collect();
            format!(
                "{}<{}>({}): {}",
                mangled.as_str(),
                type_args.join(", "),
                list(&args),
                typed.ty
            )
        }
        TypedExprKind::IntrinsicCall { kind, args } => {
            format!("{kind:?}({}): {}", list(args), typed.ty)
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
            let member = member_text(member);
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
            member,
            args,
            ..
        } => {
            let member = member_text(member);
            let args: Vec<ExprId> = args.iter().map(|arg| arg.expr).collect();
            format!(
                "{}.{iface}#{member}({}) generic: {}",
                child(*receiver),
                list(&args),
                typed.ty
            )
        }
        _ => String::new(),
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

/// The form of the outermost expression of `source` (which must lower)
/// whose text is `at`.
fn form_at(source: &str, at: &str) -> String {
    let typed_ast = lowered(source);
    ids(&typed_ast)
        .into_iter()
        .filter(|id| {
            let span = expr(&typed_ast, *id).span;
            text_at(source, span.start, span.end) == at
        })
        .max_by_key(|id| id.0)
        .map_or_else(
            || panic!("no expression at `{at}` in {source}"),
            |id| render(&typed_ast, id),
        )
}

const TEMPLATE: &str = "readonly string[]";

fn object(cooked: &[&str], raw: &[&str]) -> String {
    let cooked: Vec<Option<String>> = cooked
        .iter()
        .map(|text| Some((*text).to_string()))
        .collect();
    let raw: Vec<String> = raw.iter().map(|text| (*text).to_string()).collect();
    format!("<template {cooked:?} raw {raw:?}: {TEMPLATE}>")
}

// ---------------------------------------------------------------------
// The call paths
// ---------------------------------------------------------------------

#[test]
fn a_tagged_template_is_the_call_of_its_tag_with_its_template_object_first() {
    let abc = object(&["a", "b", "c"], &["a", "b", "c"]);
    // A function of the script.
    let source = "function tag(s: readonly string[], x: number, y: number): string {\n  return s[0];\n}\nfunction main(): string {\n  return tag`a${1}b${2}c`;\n}\n";
    assert_eq!(
        form_at(source, "tag`a${1}b${2}c`"),
        format!("main#tag({abc}, 1, 2): string")
    );
    // A generic function of the script, at the type argument it infers
    // (the literal's type) or the call writes.
    let source = "function g<T>(s: readonly string[], x: T): T {\n  return x;\n}\nfunction main(): string {\n  return String(g`a${3}b`) + g<string>`a${\"x\"}b`;\n}\n";
    let ab = object(&["a", "b"], &["a", "b"]);
    assert_eq!(
        form_at(source, "g`a${3}b`"),
        format!("main#g<3>({ab}, 3): 3")
    );
    assert_eq!(
        form_at(source, "g<string>`a${\"x\"}b`"),
        format!("main#g<string>({ab}, \"x\"): string")
    );
    // A closure the script holds, and a closure's value of no binding.
    let source = "const t = (s: readonly string[], n: number): number => s.length + n;\nfunction pick(): (s: readonly string[]) => number {\n  return (s: readonly string[]): number => s.length;\n}\nfunction main(): number {\n  return t`a${1}b` + pick()`z`;\n}\n";
    assert_eq!(
        form_at(source, "t`a${1}b`"),
        format!("call t({ab}, 1): number")
    );
    assert_eq!(
        form_at(source, "pick()`z`"),
        format!(
            "call main#pick(): (arg0: readonly string[]) => number({}): number",
            object(&["z"], &["z"])
        )
    );
    // A field's function, called through the object it is read from.
    let source = "const o = { m: (s: readonly string[], x: number): string => s[0] };\nfunction main(): string {\n  return o.m`a${1}b`;\n}\n";
    assert_eq!(
        form_at(source, "o.m`a${1}b`"),
        format!("call o.m({ab}, 1): string")
    );
}

#[test]
fn a_tag_of_the_global_scope_is_called_as_its_call_is() {
    // A value with a call signature (`String`), an intrinsic
    // (`JSON.stringify`) and a function of a namespace's interface
    // (`Object.keys`, `Array.from`).
    let source = "function main(): string {\n  return String`abc` + JSON.stringify`a${undefined}b` + Object.keys`ab`.join() + Array.from`c`.join();\n}\n";
    assert_eq!(
        form_at(source, "String`abc`"),
        format!(
            "String.submilli:prelude#StringConstructor#<call>({}) generic: string",
            object(&["abc"], &["abc"])
        )
    );
    assert_eq!(
        form_at(source, "JSON.stringify`a${undefined}b`"),
        format!(
            "JsonStringify({}, undefined): string",
            object(&["a", "b"], &["a", "b"])
        )
    );
    let keys = form_at(source, "Object.keys`ab`");
    assert!(
        keys.contains(&format!("#keys({})", object(&["ab"], &["ab"]))),
        "{keys}"
    );
    let from = form_at(source, "Array.from`c`");
    assert!(from.contains(&object(&["c"], &["c"])), "{from}");
}

#[test]
fn a_tags_parameters_bind_the_template_object_and_the_substitutions() {
    // A rest parameter packs the substitutions after the template object;
    // the call's authored arguments are the template object and each
    // substitution, as written.
    let source = "function w(s: readonly string[], ...v: number[]): number {\n  return v.length;\n}\nfunction main(): number {\n  return w`a${1}b${2}c${3}`;\n}\n";
    let typed_ast = lowered(source);
    let call = ids(&typed_ast)
        .into_iter()
        .find(|id| matches!(expr(&typed_ast, *id).kind, TypedExprKind::Call { .. }))
        .unwrap();
    assert_eq!(
        render(&typed_ast, call),
        format!(
            "main#w({}, [1, 2, 3]): number",
            object(&["a", "b", "c", ""], &["a", "b", "c", ""])
        )
    );
    let authored = typed_ast
        .authored_arguments
        .get(&{
            let span = expr(&typed_ast, call).span;
            (span.file.0, span.start, span.end)
        })
        .unwrap();
    let authored: Vec<String> = authored
        .iter()
        .map(|element| match element {
            TypedArrayElement::Value(id) => render(&typed_ast, *id),
            TypedArrayElement::Spread(id) => format!("...{}", render(&typed_ast, *id)),
        })
        .collect();
    assert_eq!(
        authored,
        vec![
            object(&["a", "b", "c", ""], &["a", "b", "c", ""]),
            "1".to_string(),
            "2".to_string(),
            "3".to_string()
        ]
    );
    // An omitted argument is its parameter's `undefined`, as a call's.
    let source = "function d(s: readonly string[], x?: number): number {\n  return s.length;\n}\nfunction main(): number {\n  return d`a`;\n}\n";
    assert_eq!(
        form_at(source, "d`a`"),
        format!("main#d({}, undefined): number", object(&["a"], &["a"]))
    );
}

#[test]
fn a_dispatched_tag_holds_its_template_object_as_an_argument() {
    // The field `f` of a union whose objects read it in two ways: the
    // dispatch holds the arguments, the template object among them, so
    // each group's call reads the one object of the site.
    let source = "interface A {\n  kind: \"a\";\n  f: (s: readonly string[]) => string;\n}\ninterface B {\n  kind: \"b\";\n  g: number;\n  f: (s: readonly string[], n?: number) => string;\n}\nfunction call(v: A | B): string {\n  return v.f`x`;\n}\n";
    let typed_ast = lowered(source);
    let objects = template_objects(&typed_ast);
    assert_eq!(
        objects,
        vec![(vec![Some("x".to_string())], vec!["x".to_string()])],
        "one node for the site"
    );
}

#[test]
fn the_tables_are_the_same_in_any_order_of_tagged_templates() {
    // Each tagged template's template object, substitutions and call have
    // their runtime tests and shapes, built from the set of the script's
    // types when it is lowered: the order of the sites decides no test.
    let statements = [
        "function a(s: readonly string[], x: bigint[]): number {\n  return s.length;\n}\nconst va = a`p${[1n]}q`;\n",
        "function b<T>(s: readonly string[], x: T): T {\n  return x;\n}\nconst vb = b`r${{ k: [true] }}s`;\n",
        "const c = (s: readonly string[], ...v: [number, string][]): number => v.length;\nconst vc = c`t${[1, \"u\"]}`;\n",
        "const vd = JSON.stringify`w${undefined}`;\n",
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

// ---------------------------------------------------------------------
// The strings
// ---------------------------------------------------------------------

#[test]
fn the_cooked_and_raw_strings_are_javascripts() {
    // Each as JavaScript gives `s` and `s.raw` (node 24): escapes cooked
    // and kept raw, a line terminator `\r\n` or `\r` a line feed in both,
    // a line continuation nothing cooked. An escape no string holds is the
    // syntax gate's error at its part since PRF-001 (row
    // `template-invalid-escape`, O-142, STC0045), so no cooked string the
    // lowering writes is missing.
    type Case<'c> = (&'c str, &'c [Option<&'c str>], &'c [&'c str]);
    let cases: &[Case<'_>] = &[
        ("``", &[Some("")], &[""]),
        ("`${1}`", &[Some(""), Some("")], &["", ""]),
        ("`a\\nb`", &[Some("a\nb")], &["a\\nb"]),
        ("`\\``", &[Some("`")], &["\\`"]),
        ("`\\${1}`", &[Some("${1}")], &["\\${1}"]),
        ("`a\\\nb`", &[Some("ab")], &["a\\\nb"]),
        ("`a\r\nb\rc`", &[Some("a\nb\nc")], &["a\nb\nc"]),
        ("`\\u0041${1}é`", &[Some("A"), Some("é")], &["\\u0041", "é"]),
    ];
    for (template, cooked, raw) in cases {
        let source = format!(
            "function tag(s: readonly string[], ...v: number[]): number {{\n  return s.length;\n}}\nfunction main(): number {{\n  return tag{template};\n}}\n"
        );
        let objects = template_objects(&lowered(&source));
        let expected = (
            cooked
                .iter()
                .map(|text| text.map(str::to_owned))
                .collect::<Vec<_>>(),
            raw.iter()
                .map(|text| (*text).to_owned())
                .collect::<Vec<_>>(),
        );
        assert_eq!(objects, vec![expected], "{template:?}");
    }
    // One error at each part that has such an escape.
    for (template, parts) in [
        ("`\\unicode`", &["`\\unicode`"][..]),
        ("`\\x4${1}\\u{110000}`", &["`\\x4${", "}\\u{110000}`"][..]),
        ("`\\01`", &["`\\01`"][..]),
    ] {
        let source = format!(
            "function tag(s: readonly string[], ...v: number[]): number {{\n  return s.length;\n}}\nfunction main(): number {{\n  return tag{template};\n}}\n"
        );
        let found = located(&source);
        assert_eq!(
            found
                .iter()
                .map(|(at, message, _)| (at.as_str(), message.as_str()))
                .collect::<Vec<_>>(),
            parts
                .iter()
                .map(|part| (
                    *part,
                    "Invalid escape sequences in tagged templates are excluded from this language profile."
                ))
                .collect::<Vec<_>>(),
            "{template:?}"
        );
    }
}

#[test]
fn a_lone_surrogate_and_the_marker_are_written_as_literal_text() {
    // The contract writes a lone surrogate with upstream's marker encoding
    // of literal text (`literal_units`), and the marker itself twice: as
    // a string literal's value.
    let source = "function tag(s: readonly string[]): number {\n  return s.length;\n}\nfunction main(): number {\n  return tag`\\uD800\u{10FFFE}`;\n}\n";
    let objects = template_objects(&lowered(source));
    assert_eq!(
        objects,
        vec![(
            vec![Some("\u{10FFFE}\u{100000}\u{10FFFE}\u{10FFFE}".to_string())],
            vec!["\\uD800\u{10FFFE}\u{10FFFE}".to_string()]
        )]
    );
}

#[test]
fn each_site_is_one_node() {
    // A site in a loop, in a closure made at each call and in a function
    // called twice: one node each, which the back end makes one object.
    let source = "function id(s: readonly string[]): readonly string[] {\n  return s;\n}\nconst mk = () => () => id`c`;\nfunction main(): number {\n  let i = 0;\n  while (i < 3) {\n    id`a`;\n    i++;\n  }\n  const f = (): readonly string[] => id`b`;\n  return f().length + f().length + mk()().length;\n}\n";
    let objects = template_objects(&lowered(source));
    let cooked: Vec<Option<String>> = objects.into_iter().flat_map(|(cooked, _)| cooked).collect();
    assert_eq!(
        cooked,
        vec![
            Some("c".to_string()),
            Some("a".to_string()),
            Some("b".to_string())
        ]
    );
}

// ---------------------------------------------------------------------
// Refusals and errors
// ---------------------------------------------------------------------

const STRINGS_NOTE: &str = "the runtime's typed AST has no type for a tagged template's strings, \
     whose `raw` it holds; write the tag's type argument (`` tag<readonly string[]>`a` ``), or \
     declare the tag's parameter `readonly string[]` instead of a type parameter that takes them";

#[test]
fn a_type_of_a_tagged_templates_strings_is_refused_with_the_repair() {
    // A generic tag infers its type argument `TemplateStringsArray`, which
    // the contract has no type for (CD-016): refused at the call, with the
    // repair; and the value of that type held by a local, at its read.
    let source = "function id<T>(s: T): T {\n  return s;\n}\nfunction main(): number {\n  return id`a`.length;\n}\n";
    assert_eq!(
        located(source),
        vec![(
            "id`a`".to_string(),
            not_lowered("the type of a tagged template's strings"),
            vec![STRINGS_NOTE.to_string()]
        )]
    );
    let source = "function first<T extends readonly string[]>(s: T, ...v: number[]): string {\n  return s[0];\n}\nfunction main(): string {\n  return first`a${1}`;\n}\n";
    assert_eq!(
        located(source),
        vec![(
            "first`a${1}`".to_string(),
            not_lowered("the type of a tagged template's strings"),
            vec![STRINGS_NOTE.to_string()]
        )]
    );
    // A generic tag of the global scope, whose declaration the script
    // cannot change: the repair is the type argument (review round 2).
    let source = "function main(): number {\n  return Array.of`z`.length;\n}\n";
    assert_eq!(
        located(source),
        vec![(
            "Array.of`z`".to_string(),
            not_lowered("the type of a tagged template's strings"),
            vec![STRINGS_NOTE.to_string()]
        )]
    );
    let source = "function main(): number {\n  return Array.of<readonly string[]>`z`.length;\n}\n";
    assert!(located(source).is_empty(), "{:#?}", located(source));
    // The same tag with its type argument written: lowered.
    let source = "function first<T extends readonly string[]>(s: T, ...v: number[]): string {\n  return s[0];\n}\nfunction main(): string {\n  return first<readonly string[]>`a${1}`;\n}\n";
    assert!(located(source).is_empty(), "{:#?}", located(source));
}

#[test]
fn the_name_of_the_strings_type_is_not_available() {
    // User code cannot name `TemplateStringsArray` (STC0027, D-105): the
    // checker's own, which the internal file declares.
    let source = "function tag(s: TemplateStringsArray): number {\n  return s.length;\n}\nfunction main(): number {\n  return tag`a`;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "TemplateStringsArray");
    assert_eq!(
        found[0].1,
        "`TemplateStringsArray` is not available in Submilli"
    );
}

#[test]
fn a_tagged_template_with_errors_keeps_the_checkers_diagnostics_only() {
    // An error at a substitution, at the template (the template object
    // the tag rejects, TS2345), at the tag (an unresolved name), at a
    // substitution too many (TS2554) and of a member the global scope lacks (`String.raw`):
    // the checker's alone (INT-026).
    for (source, at, message) in [
        (
            "function tag(s: readonly string[], v: number): string {\n  return s[0];\n}\nfunction main(): number {\n  return tag`a${\"x\"}`.length;\n}\n",
            "\"x\"",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        (
            "function tag(s: number): string {\n  return \"\";\n}\nfunction main(): number {\n  return tag`a`.length;\n}\n",
            "`a`",
            "Argument of type 'TemplateStringsArray' is not assignable to parameter of type 'number'.",
        ),
        (
            "function main(): number {\n  return nope`a${1}`.length;\n}\n",
            "nope",
            "Cannot find name 'nope'.",
        ),
        (
            "function tag(s: readonly string[]): string {\n  return s[0];\n}\nfunction main(): number {\n  return tag`a${1}`.length;\n}\n",
            "1",
            "Expected 1 arguments, but got 2.",
        ),
        (
            "function main(): number {\n  return String.raw`a`.length;\n}\n",
            "raw",
            "Property 'raw' does not exist on type 'StringConstructor'. Do you need to change your target library? Try changing the 'lib' compiler option to 'es2015' or later.",
        ),
    ] {
        assert_eq!(
            located(source),
            vec![(at.to_string(), message.to_string(), Vec::new())],
            "{source}"
        );
    }
}

#[test]
fn a_tagged_template_in_an_optional_chain_is_the_pins_grammar_error() {
    // JavaScript parses no tagged template in an optional chain: the pin's
    // TS1358 at the template covers it, after the call's own error.
    let not_permitted = "Tagged template expressions are not permitted in an optional chain.";
    for (source, first) in [
        (
            "const o: { m?: (s: readonly string[]) => number } = {};\nfunction main(): number {\n  return o.m?.`x` ?? 0;\n}\n",
            ("o.m", "This expression is not callable."),
        ),
        (
            "const o: { m: (s: readonly string[]) => number } | undefined = undefined;\nfunction main(): number {\n  return o?.m`x` ?? 0;\n}\n",
            ("o?.m", "This expression is not callable."),
        ),
    ] {
        let found = located(source);
        assert_eq!(
            found,
            vec![
                (first.0.to_string(), first.1.to_string(), Vec::new()),
                ("`x`".to_string(), not_permitted.to_string(), Vec::new()),
            ],
            "{source}"
        );
    }
}

#[test]
fn a_tagged_template_under_a_placeholder_is_searched_as_a_call() {
    // The call of an unresolved name is a placeholder; its argument, a
    // tagged template, is walked for its refusals, of which it has none,
    // and one in it is reported once.
    let source = "function tag(s: readonly string[], v: number): string {\n  return s[0];\n}\nfunction main(): number {\n  return nope(tag`a${1}`, tag`b${nope2}`);\n}\n";
    assert_eq!(
        located(source),
        vec![
            (
                "nope".to_string(),
                "Cannot find name 'nope'.".to_string(),
                Vec::new()
            ),
            (
                "nope2".to_string(),
                "Cannot find name 'nope2'.".to_string(),
                Vec::new()
            ),
        ]
    );
    let source = "function id<T>(s: T): T {\n  return s;\n}\nfunction main(): number {\n  return nope(id`a`);\n}\n";
    assert_eq!(
        located(source),
        vec![
            (
                "nope".to_string(),
                "Cannot find name 'nope'.".to_string(),
                Vec::new()
            ),
            (
                "id`a`".to_string(),
                not_lowered("the type of a tagged template's strings"),
                vec![STRINGS_NOTE.to_string()]
            ),
        ]
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn many_substitutions_and_sites_lower_in_linear_time() {
    // A template of 20,000 substitutions, and 4,000 sites: each part read
    // once, each site's span kept once by the validator.
    let substitutions = (0..20_000).fold(String::new(), |mut text, index| {
        let _ = write!(text, "a${{{index}}}");
        text
    });
    let wide = format!(
        "function w(s: readonly string[], ...v: number[]): number {{\n  return v.length;\n}}\nfunction main(): number {{\n  return w`{substitutions}`;\n}}\n"
    );
    let sites = (0..4_000).fold(String::new(), |mut text, index| {
        let _ = writeln!(text, "  w`s{index}${{{index}}}`;");
        text
    });
    let many = format!(
        "function w(s: readonly string[], ...v: number[]): number {{\n  return v.length;\n}}\nfunction main(): number {{\n{sites}  return 0;\n}}\n"
    );
    for source in [wide, many] {
        let started = Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = started.elapsed();
        assert!(!template_objects(&typed_ast).is_empty());
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    }
}

/// The fewest blocks around the statement `statement` of a function of
/// the parameters `parameters` at which the lowering reports the tree's
/// height limit, scanning the counts near it: below it the script lowers,
/// and at no count is the tree invalid (as `lowering_value_calls.rs`).
fn height_threshold(parameters: &str, statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_024 {
        let source = format!(
            "function t(s: readonly string[], ...v: number[]): number {{ return 1; }}\nfunction main{parameters}: number {{{}{statement}{} return 1; }}",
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
fn a_template_object_is_a_level_of_the_tree_as_an_argument_is() {
    // The template object sits where a written argument does, a level
    // below the call; a substitution a rest parameter packs a level below
    // its array, as a written one.
    let written = height_threshold("(s: readonly string[])", " const v = t(s); ");
    let tagged = height_threshold("()", " const v = t`a`; ");
    assert_eq!(tagged, written);
    let packed = height_threshold("(s: readonly string[])", " const v = t(s, 1); ");
    let substituted = height_threshold("()", " const v = t`a${1}`; ");
    assert_eq!(substituted, packed);
}

#[test]
fn deeply_nested_tagged_templates_stop_at_a_limit() {
    // `t`${t`${…}`}`` nested past the binder's bound on syntax: that
    // limit, as for calls nested so deep (no stack overflow).
    let depth = 3_000;
    let mut nested = "1".to_string();
    for _ in 0..depth {
        nested = format!("t`${{{nested}}}`");
    }
    let source = format!(
        "function t(s: readonly string[], v: unknown): number {{\n  return s.length;\n}}\nfunction main(): number {{\n  return {nested};\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        vec!["syntax nests deeper than the compiler's limit of 4096 levels for declaring names"]
    );
}
