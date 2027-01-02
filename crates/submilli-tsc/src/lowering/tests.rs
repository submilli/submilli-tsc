//! The recording point in both modes (D-156) and every guard of the
//! validator.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use submilli_front_end::narrowing::{
    BindingId, CastInfo, CastKind, PathElem, ReferencePath, ScopeId, cast_info_for,
};
use submilli_front_end::typed_ast::{
    FieldNarrowingTest, GlobalKind, PostfixTarget, TypedArrayElement, TypedExpr, TypedExprKind,
    TypedFunction, TypedGlobal, TypedParam, TypedStmt, TypedStmtKind, TypeofTagKind,
};
use submilli_front_end::{
    BinOp, ExprId, FileId, ForOfKind, GenericParameters, Ident, MangledName, Member, Span, StmtId,
    Type, TypedAst, TypedCatchClause,
};
use submilli_tsc_core::options::Profile;

use super::validate::Externals;
use crate::ast::Ast;
use crate::boundary;
use crate::front_end::{Library, SourceModule, program_options_with, submilli_options};
use crate::prelude::{Checker, CompilerOptions, ExpressionFacts, Node, SyntaxKind};

/// The nodes of `kind` under `node` of the file `root` whose text in the
/// file's text `file_text` is `text`, in order.
fn find(
    ast: &Ast,
    root: Node,
    node: Node,
    (kind, text, file_text): (SyntaxKind, &str, &str),
    found: &mut Vec<Node>,
) {
    node.for_each_child(ast, |child| {
        let start = crate::scanner_util::get_token_pos_of_node(ast, child, root, false);
        let range = usize::try_from(start).unwrap()..usize::try_from(child.end(ast)).unwrap();
        if child.kind(ast) == kind && file_text.get(range) == Some(text) {
            found.push(child);
        }
        find(ast, root, child, (kind, text, file_text), found);
        false
    });
}

/// Checks `source` with `options` and gives the facts recorded for the
/// nodes of `kind` spelled `text`, and how many expressions it recorded.
fn facts(
    source: &str,
    options: CompilerOptions,
    kind: SyntaxKind,
    text: &str,
) -> (Vec<Option<ExpressionFacts>>, usize, Vec<String>) {
    recorded(source, options, kind, text, |_, facts| facts)
}

/// The types recorded for the nodes of `kind` spelled `text` of `source`,
/// as the checker prints them.
fn recorded_types(source: &str, kind: SyntaxKind, text: &str) -> Vec<Option<String>> {
    let (types, _, diagnostics) =
        recorded(source, submilli_options(), kind, text, |checker, facts| {
            checker.type_to_string(facts.ty)
        });
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    types
}

/// Checks `source` with `options` and gives what `read` makes of the
/// facts recorded for the nodes of `kind` spelled `text`, how many
/// expressions the check recorded, and its diagnostics.
fn recorded<R>(
    source: &str,
    options: CompilerOptions,
    kind: SyntaxKind,
    text: &str,
    read: impl Fn(&mut Checker<'_>, ExpressionFacts) -> R,
) -> (Vec<Option<R>>, usize, Vec<String>) {
    at_nodes(source, options, (kind, text), |checker, _, node| {
        let facts = checker.typed_facts().expression(node).copied();
        facts.map(|facts| read(checker, facts))
    })
}

/// Checks `source` with `options` and gives what `read` makes of each
/// node of `kind` spelled `text`, how many expressions the check recorded,
/// and its diagnostics.
fn at_nodes<R>(
    source: &str,
    options: CompilerOptions,
    (kind, text): (SyntaxKind, &str),
    read: impl Fn(&mut Checker<'_>, &Ast, Node) -> R,
) -> (Vec<R>, usize, Vec<String>) {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    // The product's global scope, as the API checks a script.
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        options,
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        let ast = program.ast();
        let messages = diagnostics
            .iter()
            .map(|diagnostic| format!("{diagnostic:?}"))
            .collect();
        let root = crate::sources::Files::of(
            program,
            &modules,
            submilli_front_end::compiler_error::CompilerStage::Infer,
        )
        .unwrap()
        .roots()
        .next()
        .unwrap();
        let file_text = crate::frontend::diagnosticwriter::FileLike::Source(root).text(ast);
        let mut nodes = Vec::new();
        find(ast, root, root, (kind, text, &file_text), &mut nodes);
        let checker = pool.checker();
        let recorded = nodes.iter().map(|node| read(checker, ast, *node)).collect();
        (recorded, checker.typed_facts().len(), messages)
    })
    .unwrap()
}

/// A refusal's message, related messages and notes name a lone surrogate
/// by its escape; other helps are the rules' own text, kept as written.
#[test]
fn a_refusal_names_a_lone_surrogate_readably_wherever_it_quotes_it() {
    use crate::diagnostic::{Diagnostic, Help, Stc};
    use submilli_front_end::{FileId, Span};
    let encoded = "`a\u{10FFFE}\u{100000}`";
    let refusal = Diagnostic::stc(Stc::NotLowered, Span::at(FileId::COMPILER), encoded)
        .with_related(Span::at(FileId::COMPILER), encoded)
        .with_note(encoded)
        .with_help(Help::DidYouMean {
            name: encoded.to_string(),
        });
    let readable = super::readable(refusal);
    let shown = "`a\\uD800`";
    assert_eq!(readable.message, shown);
    assert_eq!(
        readable.related.first().map(|r| r.message.as_str()),
        Some(shown)
    );
    assert_eq!(
        readable.help,
        [
            Help::Note {
                text: shown.to_string()
            },
            Help::DidYouMean {
                name: encoded.to_string()
            }
        ]
    );
}

/// D-827: in `submilli` mode a checker prints 1 MiB of types in full by
/// `noErrorTruncation`, then at the pin's default length; a print by the
/// `NO_TRUNCATION` flag is in full and spends none of it.
#[test]
fn types_printed_in_full_by_the_option_are_bounded_but_not_by_the_flag() {
    // A type of more than 1,000,000 characters (it doubles at each level).
    let mut source = String::from("const a0 = { p: 1, q: \"s\" };\n");
    for i in 1..=20 {
        source.push_str(&format!(
            "const a{i} = {{ x: a{}, y: a{} }};\n",
            i - 1,
            i - 1
        ));
    }
    source.push_str("const z = a20;\nfunction main(): number {\n  return 0;\n}\n");
    let (lengths, _, diagnostics) = recorded(
        &source,
        submilli_options(),
        SyntaxKind::Identifier,
        "a20",
        |checker, facts| {
            let flags = crate::flags::TypeFormatFlags::NO_TRUNCATION;
            let by_flag = checker.type_to_string_ex(facts.ty, Node::NIL, flags, None);
            let first = checker.type_to_string(facts.ty);
            let second = checker.type_to_string(facts.ty);
            (by_flag.len(), first.len(), second.len())
        },
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Some(Some((by_flag, first, second))) = lengths.into_iter().last() else {
        panic!("no record of `a20`");
    };
    // The flag prints in full and spends nothing; the option's first print
    // is in full too and spends the budget; the next is at the default
    // length.
    assert!(by_flag > 1 << 20, "{by_flag}");
    assert!(first > 1 << 20, "{first}");
    assert!(second < 2_000, "{second}");
}

/// How many type arguments the checker kept for the call spelled `text`
/// of `source` (`Checker::resolved_type_arguments`); `None` for a call
/// that instantiates no signature.
fn resolved_type_arguments(source: &str, text: &str) -> Option<usize> {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        submilli_options(),
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let ast = program.ast();
        let root = crate::sources::Files::of(
            program,
            &modules,
            submilli_front_end::compiler_error::CompilerStage::Infer,
        )
        .unwrap()
        .roots()
        .next()
        .unwrap();
        let file_text = crate::frontend::diagnosticwriter::FileLike::Source(root).text(ast);
        let mut nodes = Vec::new();
        find(
            ast,
            root,
            root,
            (SyntaxKind::CallExpression, text, &file_text),
            &mut nodes,
        );
        let checker = pool.checker();
        let signature = checker
            .typed_facts()
            .expression(nodes[0])
            .and_then(|facts| facts.signature)
            .expect("the call's signature");
        checker
            .resolved_type_arguments(signature)
            .map(|resolved| resolved.len())
    })
    .unwrap()
}

#[test]
fn a_calls_type_arguments_are_read_where_the_check_kept_them() {
    // One per type parameter of the generic signature the call's
    // signature instantiates; a call of a function of none instantiates
    // nothing.
    let source = "function plain(x: number): number {\n  return x;\n}\nfunction one<T>(x: T): T {\n  return x;\n}\nfunction two<T, U>(x: T, y: U): T {\n  return x;\n}\nconst a = plain(1);\nconst b = one(1);\nconst c = two(1, \"s\");\nconst d = two<number, string>(1, \"s\");\n";
    assert_eq!(resolved_type_arguments(source, "plain(1)"), None);
    assert_eq!(resolved_type_arguments(source, "one(1)"), Some(1));
    assert_eq!(resolved_type_arguments(source, "two(1, \"s\")"), Some(2));
    assert_eq!(
        resolved_type_arguments(source, "two<number, string>(1, \"s\")"),
        Some(2)
    );
}

const SOURCE: &str =
    "function f(a: number): number {\n  return a + 1;\n}\nconst x = f(2);\nlet y = x;\n";

fn pin_options() -> CompilerOptions {
    CompilerOptions {
        profile: Profile::Pin,
        ..submilli_options()
    }
}

#[test]
fn pin_mode_records_nothing() {
    let (recorded, count, _) = facts(SOURCE, pin_options(), SyntaxKind::Identifier, "a");
    assert_eq!(count, 0);
    assert!(recorded.iter().all(Option::is_none));
}

#[test]
fn a_reference_records_its_symbol_and_declared_type() {
    let (recorded, count, diagnostics) =
        facts(SOURCE, submilli_options(), SyntaxKind::Identifier, "a");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(count > 0);
    // The parameter's name is no expression; its read in `a + 1` is.
    let read = recorded
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<ExpressionFacts>>();
    assert_eq!(read.len(), 1, "{recorded:?}");
    let read = read[0];
    assert!(read.symbol.is_some());
    assert_eq!(read.declared, Some(read.ty));
    assert_eq!(read.signature, None);
}

#[test]
fn a_property_access_records_the_member_it_resolved_to() {
    // INT-014: the member of `a.b`, as the check left it in the links; a
    // read through an index signature has none, and `pin` mode records
    // nothing.
    let source = "const s = \"abc\";\nconst n = s.length;\nconst c = s[0];\nconst p = Math.PI;\ninterface Bag {\n  [key: string]: number;\n  kind: number;\n}\nfunction g(o: Bag): number {\n  return o.other + o.kind;\n}\n";
    let member = |options, text| {
        let (recorded, _, diagnostics) =
            facts(source, options, SyntaxKind::PropertyAccessExpression, text);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        recorded[0]
    };
    let length = member(submilli_options(), "s.length").expect("the read's facts");
    let pi = member(submilli_options(), "Math.PI").expect("the read's facts");
    assert!(length.symbol.is_some() && pi.symbol.is_some());
    assert_ne!(length.symbol, pi.symbol);
    // A member's declared type is the one the flow walk was asked with
    // (D-243): the member's own, as nothing narrows it; and it is no call.
    assert_eq!((length.declared, length.signature), (Some(length.ty), None));
    assert_eq!(member(pin_options(), "s.length"), None);
    let (indexed, _, _) = facts(
        source,
        submilli_options(),
        SyntaxKind::ElementAccessExpression,
        "s[0]",
    );
    assert_eq!(indexed[0].expect("the read's facts").symbol, None);
    // A property access the check read through an index signature.
    let other = member(submilli_options(), "o.other").expect("the read's facts");
    assert_eq!(other.symbol, None);
    let kind = member(submilli_options(), "o.kind").expect("the read's facts");
    assert!(kind.symbol.is_some());
    // An assignment's target records no declared type (D-244): what it is
    // assigned is no read.
    let source =
        "interface Box {\n  v: number | null;\n}\nfunction g(o: Box): void {\n  o.v = 1;\n}\n";
    let (targets, _, diagnostics) = facts(
        source,
        submilli_options(),
        SyntaxKind::PropertyAccessExpression,
        "o.v",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let target = targets[0].expect("the target's facts");
    assert!(target.symbol.is_some());
    assert_eq!(target.declared, None);
}

#[test]
fn a_call_records_its_signature_and_an_argument_its_contextual_type() {
    let (calls, _, _) = facts(
        SOURCE,
        submilli_options(),
        SyntaxKind::CallExpression,
        "f(2)",
    );
    let call = calls[0].expect("the call's facts");
    assert!(call.signature.is_some());
    assert_eq!(call.symbol, None);
    let (arguments, _, _) = facts(SOURCE, submilli_options(), SyntaxKind::NumericLiteral, "2");
    let argument = arguments[0].expect("the argument's facts");
    assert!(argument.contextual.is_some());
    // An operand inside an argument has none either: the argument's is not
    // its.
    let source = "function f(a: number): number {\n  return a;\n}\nconst x = f(7 + 2);\n";
    let (operands, _, _) = facts(source, submilli_options(), SyntaxKind::NumericLiteral, "7");
    assert_eq!(operands[0].expect("the operand's facts").contextual, None);
    // An initializer is checked against no pushed contextual type.
    let (initializers, _, _) = facts(SOURCE, submilli_options(), SyntaxKind::NumericLiteral, "1");
    assert_eq!(
        initializers[0].expect("the operand's facts").contextual,
        None
    );
}

#[test]
fn a_narrowed_read_records_a_type_other_than_its_declared_one() {
    let source = "function f(a: number | string): number {\n  if (typeof a === \"number\") {\n    return a;\n  }\n  return 0;\n}\n";
    let (recorded, _, diagnostics) = facts(source, submilli_options(), SyntaxKind::Identifier, "a");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let reads: Vec<ExpressionFacts> = recorded.iter().flatten().copied().collect();
    assert_eq!(reads.len(), 2, "{recorded:?}");
    // `typeof a` reads the declared union; `return a` the narrowed number.
    assert_eq!(reads[0].declared, Some(reads[0].ty));
    assert!(
        reads[1]
            .declared
            .is_some_and(|declared| declared != reads[1].ty)
    );
}

#[test]
fn a_read_of_a_parameter_declared_with_a_type_of_a_context_sensitive_closure_records_that_type() {
    // The checker's links keep no type of such a parameter (D-313): its
    // read records the type its check read, of a plain parameter and of
    // an element of a destructured one, which `checker` prints as the
    // declared type.
    let declared_with = |source: &str, text: &str, options, errors: usize| {
        let (recorded, _, diagnostics) = recorded(
            source,
            options,
            SyntaxKind::Identifier,
            text,
            |checker, facts| {
                (
                    facts
                        .declared
                        .map(|declared| checker.type_to_string(declared)),
                    checker.type_to_string(facts.ty),
                )
            },
        );
        assert_eq!(diagnostics.len(), errors, "{diagnostics:?}");
        recorded.into_iter().flatten().collect::<Vec<_>>()
    };
    let declared = |source: &str, text: &str, options| declared_with(source, text, options, 0);
    let plain = "const f: (x: number | string, i?: number) => number = (x: number | string, i = 1) => typeof x === \"string\" ? i : x;\n";
    let union = Some("string | number".to_string());
    assert_eq!(
        declared(plain, "x", submilli_options()),
        [
            (union.clone(), "string | number".to_string()),
            (union, "number".to_string())
        ]
    );
    let pattern = "const g: (o: { a: { v: number } }, i?: number) => number = ({ a: { v } }: { a: { v: number } }, i = 1) => v + i;\n";
    assert_eq!(
        declared(pattern, "v", submilli_options()),
        [(Some("number".to_string()), "number".to_string())]
    );
    assert_eq!(declared(plain, "x", pin_options()), []);
    // One declared with no type has its type in the links once its
    // contextual type is fixed; a read checked before that, by a failed
    // call's candidate (whose type is the candidate's `""`; the call's
    // error, TS2345, is reported), records none.
    let failed =
        "function g<T>(a: T, b: T, c: (t: T) => T): T {\n  return a;\n}\ng(\"\", 3, (y) => y);\n";
    assert_eq!(
        declared_with(failed, "y", submilli_options(), 1),
        [(None, "\"\"".to_string())]
    );
}

/// A function whose local `x` is narrowed in a loop that assigns it, so
/// that the pin's first read of `x!` in `branch` is of the unfinished
/// analysis and a later one is not (row `loop-incomplete-narrowing`,
/// whose `submilli` mode reads the finished analysis's type, O-130).
fn loop_frame(declared: &str, first: &str, branch: &str, later: &str) -> String {
    format!(
        "function f(c: boolean, r: {{ [key: string]: () => number }}, w: {{ [key: string]: () => string }}, g: () => boolean): number {{\n  let x: {declared} = {first};\n  let n = 0;\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof x === \"number\") {{\n      n = n + 1;\n    }}\n    {branch}\n    if (c) {{\n      x = {later};\n    }}\n  }}\n  return n;\n}}\n"
    )
}

#[test]
fn an_operand_has_the_record_of_its_parents_check() {
    // The always-truthy test of a condition looks the symbol of a tested
    // property access up, which checks its receiver again, by a cached
    // check: the receiver has the record that the check of the property
    // access made of it.
    let source = loop_frame(
        "{ [key: string]: () => number } | { [key: string]: () => string } | null",
        "r",
        "if (x === r) {\n      n = n + 1;\n    }\n    if (x!.k) {\n      n = n + 2;\n    }",
        "w",
    );
    // (The finished analysis's type, both values the loop assigns: the
    // pin's unfinished one was `{ [key: string]: () => number; }`, O-130.)
    assert_eq!(
        recorded_types(&source, SyntaxKind::NonNullExpression, "x!"),
        [Some(
            "{ [key: string]: () => number; } | { [key: string]: () => string; }".to_string()
        )]
    );
    // The same test walks a chain of `&&` and looks up a property access
    // whose receiver the pin reads as the unfinished `never` (the finished
    // analysis: the `string` a later turn assigns, O-130).
    let source = loop_frame(
        "string | number | null",
        "5",
        "if (typeof x === \"string\") {\n      if (g && x!.length === 1 && g()) {\n        n = n + 2;\n      }\n    }",
        "\"a\"",
    );
    assert_eq!(
        recorded_types(&source, SyntaxKind::NonNullExpression, "x!"),
        [Some("string".to_string())]
    );
    // An operand under a part of an expression's syntax that is no
    // expression (a property of an object literal, a spread in it, a
    // span of a template) is an operand of that
    // expression, and the operand of a spread is one of the literal the
    // spread is in, which the pin checks it from: the
    // contextual type the right operand of `||` reads from the left one
    // checks `x!` again, and `x!` keeps the record of the check of the
    // expression it is in (of the finished analysis, the `string` a later
    // turn assigns: the pin's first check read the unfinished `never`,
    // O-130).
    for left in [
        "({ a: x! }).a",
        "`${x!}`",
        "({ ...{ a: x! } }).a",
        "[...x!].length",
    ] {
        let source = loop_frame(
            "string | number | null",
            "5",
            &format!("if (typeof x === \"string\") {{\n      const v = {left} || pick(7);\n    }}"),
            "\"a\"",
        );
        let source = format!("function pick<T>(v: T): T {{\n  return v;\n}}\n{source}");
        assert_eq!(
            recorded_types(&source, SyntaxKind::NonNullExpression, "x!"),
            [Some("string".to_string())],
            "{left}"
        );
    }
    // The name of a shorthand property is an operand of the literal too:
    // the plain `x` is the first read of its flow key in the loop (the
    // tests read `x!`), the literal's check reads it (as the finished
    // analysis's `string`; the pin's, as the unfinished `never`, O-130),
    // and the later check for the contextual type of `pick(7)` replaces
    // no record of it.
    let source = "function pick<T>(v: T): T {\n  return v;\n}\nfunction f(c: boolean): number {\n  let x: string | number | null = 5;\n  let n = 0;\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x! === \"number\") {\n      n = n + 1;\n    }\n    if (typeof x! === \"string\") {\n      const v = ({ x }).x || pick(7);\n    }\n    if (c) {\n      x = \"a\";\n    }\n  }\n  return n;\n}\n";
    assert_eq!(
        recorded_types(source, SyntaxKind::ObjectLiteralExpression, "{ x }"),
        [Some("{ x: string; }".to_string())]
    );
    assert_eq!(
        recorded_types(source, SyntaxKind::ShorthandPropertyAssignment, "x"),
        [None]
    );
    let names = recorded_types(source, SyntaxKind::Identifier, "x");
    assert!(names.contains(&Some("string".to_string())), "{names:?}");
    assert!(!names.contains(&Some("never".to_string())), "{names:?}");
}

#[test]
fn the_audit_is_told_what_a_check_got_from_its_operands() {
    // Every test that lowers is held to the audit of the typed facts
    // (`lowering::lower`, D-230; the dev-dependencies turn the checker's
    // `test-support` on): the record of a node keeps the type its check
    // got from each operand, which is the type of that operand's record.
    let source = "function f(a: number | null, b: number): number {\n  return (a ?? b) + 1;\n}\n";
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        submilli_options(),
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let ast = program.ast();
        let root = crate::sources::Files::of(
            program,
            &modules,
            submilli_front_end::compiler_error::CompilerStage::Infer,
        )
        .unwrap()
        .roots()
        .next()
        .unwrap();
        let file_text = crate::frontend::diagnosticwriter::FileLike::Source(root).text(ast);
        let node = |kind, text| {
            let mut nodes = Vec::new();
            find(ast, root, root, (kind, text, &file_text), &mut nodes);
            *nodes.last().unwrap()
        };
        let coalesce = node(SyntaxKind::BinaryExpression, "a ?? b");
        let checker = pool.checker();
        let facts = checker.typed_facts();
        let mut operands = 0;
        for (parent, operand) in [
            (coalesce, node(SyntaxKind::Identifier, "a")),
            (coalesce, node(SyntaxKind::Identifier, "b")),
            (
                node(SyntaxKind::ParenthesizedExpression, "(a ?? b)"),
                coalesce,
            ),
            (
                node(SyntaxKind::BinaryExpression, "(a ?? b) + 1"),
                node(SyntaxKind::NumericLiteral, "1"),
            ),
        ] {
            let recorded = facts.expression(operand).map(|facts| facts.ty);
            assert!(recorded.is_some());
            assert_eq!(facts.seen_from(parent, operand), recorded);
            operands += 1;
        }
        assert_eq!(operands, 4);
        assert_eq!(facts.mixed_record(), None);
    })
    .unwrap();
}

#[test]
fn no_check_of_an_expression_is_left_in_progress() {
    // The checks of expressions nest and each ends: after the check of a
    // program none is in progress and no record waits (the lowering
    // refuses to start otherwise).
    let source = "function f(a: number | null, b: string): string {\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    acc = acc.concat(b, String(a ?? i), a === null ? \"n\" : String(a + i));\n  }\n  return acc || b;\n}\n";
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        submilli_options(),
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |_, pool, diagnostics| {
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let facts = pool.checker().typed_facts();
        assert!(facts.is_settled());
        assert!(!facts.is_empty());
    })
    .unwrap();
    // The table is as large as the program, whatever the pin checks
    // again: it checks each branch of a returned conditional a second
    // time, the branches of 500 nested ones 125,000 times in all, and the
    // table has one record a node.
    let nested = format!(
        "function f(): number {{\n  return {}1;\n}}\n",
        "true ? 1 : ".repeat(500)
    );
    let (_, count, diagnostics) =
        facts(&nested, submilli_options(), SyntaxKind::TrueKeyword, "true");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(count, 1501);
    // A call checks its argument once for each overload it tries, and
    // the flow walk checks the right side of an assignment in a loop
    // with no signature kept: nine nested calls are checked 3^9 times
    // over, and the table has a record for each of the program's 25
    // expressions (`a`; `0`, `c`, the assignment and its target, nine
    // calls with their callees, the argument, the returned `x`).
    let overloads = format!(
        "function o(a: string): string;\nfunction o(a: boolean): boolean;\nfunction o(a: number | string): number | string;\nfunction o(a: any): any {{\n  return a;\n}}\nfunction f(c: boolean): number | string {{\n  let x: number | string = 0;\n  while (c) {{\n    x = {}x{};\n  }}\n  return x;\n}}\n",
        "o(".repeat(9),
        ")".repeat(9)
    );
    let (_, count, diagnostics) =
        facts(&overloads, submilli_options(), SyntaxKind::Identifier, "x");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(count, 25);
}

/// What `source`'s lowering gives the validator: the tree and what it
/// names outside itself, with the work it did.
#[expect(clippy::type_complexity, reason = "a test helper's whole outcome")]
fn lowered_with_externals(
    source: &str,
    extra: &[submilli_front_end::PackageDeclaration],
) -> (
    Result<Result<(TypedAst, Externals), Vec<submilli_front_end::Diagnostic>>, String>,
    super::script::Work,
) {
    lowered_asking(source, extra, &Asking::default())
}

/// How a test's lowering reads the global scope.
#[derive(Default)]
pub(super) struct Asking<'p> {
    /// The prelude, in the place of the runtime's.
    pub(super) prelude: Option<&'p submilli_front_end::PackageDeclaration>,
    /// The errors reported before the lowering, in the place of none: a
    /// program without errors lowered as if they were reported.
    pub(super) reported: &'p [crate::diagnostic::Diagnostic],
    /// Whether the program has errors of its own check, lowered as the
    /// product lowers them, with what they cover (a suppression directive
    /// hides none, O-10).
    pub(super) errors: bool,
}

/// [`lowered_with_externals`], finding the maps as `asking` says.
#[expect(clippy::type_complexity, reason = "a test helper's whole outcome")]
pub(super) fn lowered_asking(
    source: &str,
    extra: &[submilli_front_end::PackageDeclaration],
    asking: &Asking<'_>,
) -> (
    Result<Result<(TypedAst, Externals), Vec<submilli_front_end::Diagnostic>>, String>,
    super::script::Work,
) {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    if let (Some(prelude), Some(first)) = (asking.prelude, packages.first_mut()) {
        *first = prelude;
    }
    packages.extend(extra);
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        submilli_options(),
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        assert_eq!(diagnostics.is_empty(), !asking.errors, "{diagnostics:?}");
        let files = crate::sources::Files::of(
            program,
            &modules,
            submilli_front_end::compiler_error::CompilerStage::Infer,
        )
        .unwrap();
        let own_errors = files.project_all(diagnostics).unwrap();
        let root = files.roots().next().unwrap();
        let ast = pool.program().ast();
        let library = super::declared::Library::new(pool.program(), &scope);
        // A program without errors: its refusals, or its tree; with the
        // errors `asking` says reported, its tree.
        // (The lowering finds what the errors cover, `add_recovered`.)
        let covering = super::covering::Covering::of(if asking.errors {
            &own_errors
        } else {
            asking.reported
        });
        let modules =
            super::module_set::ModuleSet::script("main", root, files.file_of(root).unwrap());
        match super::script::lower_script_counting(
            ast,
            pool.checker(),
            &files,
            library,
            &modules,
            covering,
            super::CheckAgain::Spent,
        ) {
            Ok((lowered, work))
                if lowered.refusals.is_empty() || !asking.reported.is_empty() || asking.errors =>
            {
                (Ok(Ok((lowered.typed_ast, lowered.externals))), work)
            }
            Ok((lowered, work)) => (
                Ok(Err(crate::diagnostic::project_all(&lowered.refusals))),
                work,
            ),
            Err(failure) => (
                Err(format!("{:?}", failure.failure)),
                super::script::Work::default(),
            ),
        }
    })
    .unwrap()
}

// ----------------------------------------------------------------------
// The validator
// ----------------------------------------------------------------------

fn span() -> Span {
    Span::new(FileId(0), 0, 1).unwrap()
}

fn ident(name: &str) -> Ident {
    Ident {
        name: name.to_string(),
        span: span(),
    }
}

fn name(text: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol("main", text)
}

/// An expression of `kind` and `ty`, with the runtime test and the shape
/// the lowering records for its type.
fn expr(typed_ast: &mut TypedAst, kind: TypedExprKind, ty: Type) -> ExprId {
    typed_ast
        .runtime_type_tests
        .entry(ty.peel().clone())
        .or_insert_with(|| FieldNarrowingTest::Shape(ty.peel().clone()));
    if let Some(shape) = submilli_front_end::Shape::from_type(&ty)
        && !typed_ast.shapes.contains(&shape)
    {
        typed_ast.shapes.push(shape);
    }
    bare_expr(typed_ast, kind, ty)
}

/// The runtime test and the shape the lowering records for `ty`.
fn record_type(typed_ast: &mut TypedAst, ty: &Type) {
    typed_ast
        .runtime_type_tests
        .entry(ty.peel().clone())
        .or_insert_with(|| FieldNarrowingTest::Shape(ty.peel().clone()));
    if let Some(shape) = submilli_front_end::Shape::from_type(ty)
        && !typed_ast.shapes.contains(&shape)
    {
        typed_ast.shapes.push(shape);
    }
}

/// An expression of `kind` and `ty`, and nothing recorded for its type.
fn bare_expr(typed_ast: &mut TypedAst, kind: TypedExprKind, ty: Type) -> ExprId {
    typed_ast
        .try_push_expr(TypedExpr {
            kind,
            span: span(),
            ty,
        })
        .unwrap()
}

fn stmt(typed_ast: &mut TypedAst, kind: TypedStmtKind) -> StmtId {
    typed_ast
        .try_push_stmt(TypedStmt { kind, span: span() })
        .unwrap()
}

fn number(typed_ast: &mut TypedAst) -> ExprId {
    expr(typed_ast, TypedExprKind::Number(1.0), Type::Number)
}

/// A function `name` of `params` number parameters whose body is `body`.
fn function(name_text: &str, params: &[&str], body: StmtId) -> TypedFunction {
    TypedFunction {
        name: ident(name_text),
        mangled_name: name(name_text),
        generics: GenericParameters::default(),
        params: params
            .iter()
            .map(|param| TypedParam {
                name: ident(param),
                optional: false,
                ty: Type::Number,
                boxed: false,
                rest: false,
                default: None,
            })
            .collect(),
        return_type: Type::Number,
        type_predicate: None,
        body,
        doc: None,
        span: span(),
    }
}

fn global(name_text: &str) -> TypedGlobal {
    TypedGlobal {
        name: ident(name_text),
        mangled_name: name(name_text),
        ty: Type::Number,
        kind: GlobalKind::Let,
        doc: None,
        span: span(),
    }
}

fn function_type(params: usize) -> Type {
    Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Number; params],
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    }
}

/// A tree whose one function `f(p)` has the body `statements(typed_ast)`.
fn tree(statements: impl FnOnce(&mut TypedAst) -> Vec<StmtId>) -> TypedAst {
    let mut typed_ast = TypedAst::with_package("main");
    let body = statements(&mut typed_ast);
    let body = stmt(&mut typed_ast, TypedStmtKind::Block(body));
    typed_ast.functions.push(function("f", &["p"], body));
    typed_ast.globals.push(global("g"));
    typed_ast
}

fn defect(typed_ast: &TypedAst) -> String {
    defect_with(typed_ast, &Externals::default())
}

/// The defect of `typed_ast`, which names `externals` of the global scope.
fn defect_with(typed_ast: &TypedAst, externals: &Externals) -> String {
    defect_in(typed_ast, externals, false)
}

/// The defect of `typed_ast`, which names `externals` of the global scope,
/// in a tree that comes with errors when `with_errors` is set.
fn defect_in(typed_ast: &TypedAst, externals: &Externals, with_errors: bool) -> String {
    let modules = super::module_set::ModuleSet::script(
        &typed_ast.package_name,
        crate::prelude::Node::NIL,
        FileId(0),
    );
    match super::validate::validate(
        typed_ast,
        externals,
        &modules,
        with_errors,
        &crate::ast::Ast::for_tests(),
    ) {
        Ok(()) => "valid".to_string(),
        Err(submilli_front_end::compiler_error::CompilerFailure::Internal { message, .. }) => {
            message
                .strip_prefix("lowering: the typed AST is invalid: ")
                .unwrap_or(&message)
                .to_string()
        }
        Err(submilli_front_end::compiler_error::CompilerFailure::Limit { .. }) => {
            "limit".to_string()
        }
        Err(submilli_front_end::compiler_error::CompilerFailure::Unavailable { message }) => {
            format!("unavailable: {message}")
        }
    }
}

#[test]
fn a_tree_of_every_produced_kind_is_valid() {
    let typed_ast = tree(|t| {
        let one = number(t);
        let local = stmt(
            t,
            TypedStmtKind::Let {
                name: ident("x"),
                ty: Type::Number,
                value: one,
                boxed: false,
                doc: None,
            },
        );
        let read = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("x"),
                boxed: false,
            },
            Type::Number,
        );
        let param = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            Type::Number,
        );
        let sum = expr(
            t,
            TypedExprKind::Binary {
                op: submilli_front_end::BinOp::Add,
                lhs: read,
                rhs: param,
            },
            Type::Number,
        );
        let call = expr(
            t,
            TypedExprKind::Call {
                mangled: name("f"),
                args: vec![sum],
                type_predicate: None,
            },
            Type::Number,
        );
        let callee = expr(
            t,
            TypedExprKind::FunctionRef {
                mangled: name("f"),
                name: ident("f"),
            },
            function_type(1),
        );
        let argument = number(t);
        let closure = expr(
            t,
            TypedExprKind::CallClosure {
                type_args: Vec::new(),
                callee,
                receiver: None,
                args: vec![argument],
            },
            Type::Number,
        );
        let global = expr(
            t,
            TypedExprKind::GlobalRef {
                mangled: name("g"),
                name: ident("g"),
            },
            Type::Number,
        );
        let negated = expr(
            t,
            TypedExprKind::Unary {
                op: submilli_front_end::UnOp::Neg,
                operand: global,
            },
            Type::Number,
        );
        let assign = stmt(
            t,
            TypedStmtKind::AssignGlobal {
                ident: ident("g"),
                mangled: name("g"),
                target_ty: Type::Number,
                value: negated,
            },
        );
        let flag = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
        let stop = stmt(t, TypedStmtKind::Break);
        let next = stmt(t, TypedStmtKind::Continue);
        let body = stmt(t, TypedStmtKind::Block(vec![stop, next]));
        let looping = stmt(
            t,
            TypedStmtKind::While {
                condition: flag,
                body,
            },
        );
        let effect = stmt(t, TypedStmtKind::Expr(call));
        let other = stmt(t, TypedStmtKind::Expr(closure));
        let returned = stmt(t, TypedStmtKind::Return(None));
        vec![local, assign, looping, effect, other, returned]
    });
    assert_eq!(defect(&typed_ast), "valid");
}

#[test]
fn each_defect_is_found() {
    let local_read = |t: &mut TypedAst, name_text: &str| {
        let read = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident(name_text),
                boxed: false,
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(read))]
    };
    assert_eq!(
        defect(&tree(|t| local_read(t, "q"))),
        "a local is used outside its scope"
    );
    assert_eq!(defect(&tree(|t| local_read(t, "p"))), "valid");
    // A local of an inner block is out of scope after it.
    let typed_ast = tree(|t| {
        let one = number(t);
        let inner = stmt(
            t,
            TypedStmtKind::Const {
                name: ident("x"),
                ty: Type::Number,
                value: one,
                doc: None,
            },
        );
        let block = stmt(t, TypedStmtKind::Block(vec![inner]));
        let mut after = local_read(t, "x");
        after.insert(0, block);
        after
    });
    assert_eq!(defect(&typed_ast), "a local is used outside its scope");
    assert_eq!(
        defect(&tree(|t| {
            let read = expr(
                t,
                TypedExprKind::GlobalRef {
                    mangled: name("h"),
                    name: ident("h"),
                },
                Type::Number,
            );
            vec![stmt(t, TypedStmtKind::Expr(read))]
        })),
        "a global reference names no global of the tree or of the global scope"
    );
    assert_eq!(
        defect(&tree(|t| {
            let value = number(t);
            vec![stmt(
                t,
                TypedStmtKind::AssignGlobal {
                    ident: ident("h"),
                    mangled: name("h"),
                    target_ty: Type::Number,
                    value,
                },
            )]
        })),
        "a global reference names no global of the tree or of the global scope"
    );
    assert_eq!(
        defect(&tree(|t| {
            let value = number(t);
            vec![stmt(
                t,
                TypedStmtKind::AssignLocal {
                    ident: ident("q"),
                    target_ty: Type::Number,
                    value,
                    boxed: false,
                    narrowed_shadow_ty: None,
                },
            )]
        })),
        "a local is used outside its scope"
    );
    assert_eq!(
        defect(&tree(|t| {
            let read = expr(
                t,
                TypedExprKind::FunctionRef {
                    mangled: name("h"),
                    name: ident("h"),
                },
                function_type(0),
            );
            vec![stmt(t, TypedStmtKind::Expr(read))]
        })),
        "a function reference names no function of the tree"
    );
    // A function of the global scope the lowering read as a value
    // (INT-052) is one it names outside itself.
    let read_outside = tree(|t| {
        let read = expr(
            t,
            TypedExprKind::FunctionRef {
                mangled: name("h"),
                name: ident("h"),
            },
            function_type(0),
        );
        vec![stmt(t, TypedStmtKind::Expr(read))]
    });
    let mut outside = Externals::default();
    outside.function_values.insert(name("h"));
    assert_eq!(defect_with(&read_outside, &outside), "valid");
    // Of its function type (a narrowed read is held and its held value
    // narrowed, I-269, INT-054).
    let read_otherwise = tree(|t| {
        let read = expr(
            t,
            TypedExprKind::FunctionRef {
                mangled: name("h"),
                name: ident("h"),
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(read))]
    });
    assert_eq!(
        defect_with(&read_otherwise, &outside),
        "a function reference of no function type"
    );
    for args in [0, 2] {
        assert_eq!(
            defect(&tree(|t| {
                let args = (0..args).map(|_| number(t)).collect();
                let call = expr(
                    t,
                    TypedExprKind::Call {
                        mangled: name("f"),
                        args,
                        type_predicate: None,
                    },
                    Type::Number,
                );
                vec![stmt(t, TypedStmtKind::Expr(call))]
            })),
            "a call's arguments do not match its parameters"
        );
    }
    for (callee_ty, expected) in [
        (Type::Number, "a closure call's callee is no function"),
        (
            function_type(2),
            "a call's arguments do not match its parameters",
        ),
    ] {
        assert_eq!(
            defect(&tree(|t| {
                let callee = expr(
                    t,
                    TypedExprKind::LocalRef {
                        ident: ident("p"),
                        boxed: false,
                    },
                    callee_ty,
                );
                let argument = number(t);
                let call = expr(
                    t,
                    TypedExprKind::CallClosure {
                        type_args: Vec::new(),
                        callee,
                        receiver: None,
                        args: vec![argument],
                    },
                    Type::Number,
                );
                vec![stmt(t, TypedStmtKind::Expr(call))]
            })),
            expected
        );
    }
    for (kind, expected) in [
        (TypedStmtKind::Break, "`break` outside a loop or a `switch`"),
        (TypedStmtKind::Continue, "`continue` outside a loop"),
    ] {
        assert_eq!(defect(&tree(|t| vec![stmt(t, kind)])), expected);
    }
    // A child that does not come before its parent, in either arena.
    let mut typed_ast = tree(|_| Vec::new());
    let late = StmtId(typed_ast.stmts_len().try_into().unwrap());
    let block = stmt(&mut typed_ast, TypedStmtKind::Block(vec![late]));
    typed_ast.functions[0].body = block;
    stmt(&mut typed_ast, TypedStmtKind::Break);
    assert_eq!(
        defect(&typed_ast),
        "a statement does not come before its parent"
    );
    let typed_ast = tree(|t| {
        let late = ExprId(t.exprs_len().try_into().unwrap());
        let unary = expr(
            t,
            TypedExprKind::Unary {
                op: submilli_front_end::UnOp::Neg,
                operand: late,
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(unary))]
    });
    assert_eq!(
        defect(&typed_ast),
        "an expression does not come before its parent"
    );
    // An id past its arena, as a root or a child.
    let mut typed_ast = tree(|_| Vec::new());
    typed_ast
        .top_level_statements
        .push(StmtId(typed_ast.stmts_len().try_into().unwrap()));
    assert!(
        defect(&typed_ast).contains("invalid node ID"),
        "{}",
        defect(&typed_ast)
    );
    let typed_ast = tree(|t| {
        let late = ExprId(t.exprs_len().try_into().unwrap());
        vec![stmt(t, TypedStmtKind::Expr(late))]
    });
    assert!(
        defect(&typed_ast).contains("invalid node ID"),
        "{}",
        defect(&typed_ast)
    );
    // A node of two parents.
    let typed_ast = tree(|t| {
        let one = number(t);
        let sum = expr(
            t,
            TypedExprKind::Binary {
                op: submilli_front_end::BinOp::Add,
                lhs: one,
                rhs: one,
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(sum))]
    });
    assert_eq!(defect(&typed_ast), "a node has two parents");
    // A kind the lowering does not produce (an optional chain, which is
    // held forms in our tree, D-403).
    assert_eq!(
        defect(&tree(|t| {
            let base = expr(t, TypedExprKind::Null, Type::Null);
            let chain = expr(
                t,
                TypedExprKind::OptionalChain {
                    base,
                    parts: Vec::new(),
                },
                Type::Undefined,
            );
            vec![stmt(t, TypedStmtKind::Expr(chain))]
        })),
        "an expression of a kind the lowering does not produce"
    );
    // `this` outside a class's member (which O-60 rejects, INT-039; a
    // class's is its instance, `classes`).
    assert_eq!(
        defect(&tree(|t| {
            let this = expr(t, TypedExprKind::This, Type::Number);
            vec![stmt(t, TypedStmtKind::Expr(this))]
        })),
        "a `this` outside a class's member or not of the class's type"
    );
    // (A `throw` is valid where its value is, and its value is checked,
    // INT-056.)
    assert_eq!(
        defect(&tree(|t| {
            let value = expr(
                t,
                TypedExprKind::FunctionRef {
                    mangled: name("h"),
                    name: ident("h"),
                },
                function_type(0),
            );
            vec![stmt(t, TypedStmtKind::Throw { value })]
        })),
        "a function reference names no function of the tree"
    );
    // A value of any type.
    assert_eq!(
        defect(&tree(|t| {
            let value = number(t);
            vec![stmt(t, TypedStmtKind::Throw { value })]
        })),
        "valid"
    );
}

/// A tree of one `try` in a function's body, of the parts `parts` builds
/// (its block, its catch clauses, its `finally`).
fn tree_of_try(
    parts: impl FnOnce(&mut TypedAst) -> (StmtId, Vec<TypedCatchClause>, Option<StmtId>),
) -> TypedAst {
    tree(|t| {
        let (body, catches, finally) = parts(t);
        vec![stmt(
            t,
            TypedStmtKind::Try {
                body,
                catches,
                finally,
            },
        )]
    })
}

/// A catch clause binding `binding` of `ty` over the block `body`.
fn catch_clause(binding: &str, ty: Type, body: StmtId) -> TypedCatchClause {
    TypedCatchClause {
        binding: ident(binding),
        ty,
        body,
        boxed: false,
        span: span(),
    }
}

#[test]
fn a_try_is_its_block_its_catch_clauses_and_its_finally() {
    let block = |t: &mut TypedAst| stmt(t, TypedStmtKind::Block(Vec::new()));
    // A read of the catch variable in its clause, whose block is a scope.
    let reading = |t: &mut TypedAst, binding: &str| {
        let read = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident(binding),
                boxed: false,
            },
            Type::Unknown,
        );
        let statement = stmt(t, TypedStmtKind::Expr(read));
        stmt(t, TypedStmtKind::Block(vec![statement]))
    };
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = block(t);
            let caught = reading(t, "e");
            let finally = block(t);
            (
                body,
                vec![catch_clause("e", Type::Unknown, caught)],
                Some(finally),
            )
        })),
        "valid"
    );
    // A `try` with neither is valid (the contract's back end runs its
    // block); the parser's TS1472 keeps the lowering from writing one.
    assert_eq!(
        defect(&tree_of_try(|t| (block(t), Vec::new(), None))),
        "valid"
    );
    // The catch variable is no name of the `try`'s block, nor of its
    // `finally`.
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = reading(t, "e");
            let caught = block(t);
            (body, vec![catch_clause("e", Type::Unknown, caught)], None)
        })),
        "a local is used outside its scope"
    );
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = block(t);
            let caught = block(t);
            let finally = reading(t, "e");
            (
                body,
                vec![catch_clause("e", Type::Unknown, caught)],
                Some(finally),
            )
        })),
        "a local is used outside its scope"
    );
    // Several clauses are `submilli` mode's (row `typed-multi-catch`,
    // O-96, PRF-012), each variable a name of its own clause alone.
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = block(t);
            let first = reading(t, "e");
            let second = reading(t, "f");
            (
                body,
                vec![
                    catch_clause("e", Type::Unknown, first),
                    catch_clause("f", Type::Unknown, second),
                ],
                None,
            )
        })),
        "valid"
    );
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = block(t);
            let first = block(t);
            let second = reading(t, "e");
            (
                body,
                vec![
                    catch_clause("e", Type::Unknown, first),
                    catch_clause("f", Type::Unknown, second),
                ],
                None,
            )
        })),
        "a local is used outside its scope"
    );
    // Each part is a block.
    let not_a_block = |t: &mut TypedAst| stmt(t, TypedStmtKind::Break);
    assert_eq!(
        defect(&tree_of_try(|t| (not_a_block(t), Vec::new(), None))),
        "a `try`'s block is no block"
    );
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = block(t);
            let caught = not_a_block(t);
            (body, vec![catch_clause("e", Type::Unknown, caught)], None)
        })),
        "a `try`'s block is no block"
    );
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = block(t);
            let finally = not_a_block(t);
            (body, Vec::new(), Some(finally))
        })),
        "a `try`'s block is no block"
    );
    // The catch variable's type has a shape (an object type's, which the
    // tree's shapes must hold: round 1) and names no type parameter out of
    // scope.
    let object = Type::Object {
        fields: std::collections::BTreeMap::from([(
            "q".to_string(),
            submilli_front_end::ObjectField::required(Type::Boolean),
        )]),
        index: None,
        more_indexes: Vec::new(),
    };
    let mut typed_ast = tree_of_try(|t| {
        let body = block(t);
        let caught = block(t);
        (body, vec![catch_clause("e", object.clone(), caught)], None)
    });
    assert_eq!(defect(&typed_ast), "a catch variable's type has no shape");
    let shape = submilli_front_end::Shape::from_type(&object).expect("an object's shape");
    typed_ast.shapes.push(shape);
    assert_eq!(defect(&typed_ast), "valid");
    assert_eq!(
        defect(&tree_of_try(|t| {
            let body = block(t);
            let caught = block(t);
            let ty = Type::TypeVar("T".to_string());
            (body, vec![catch_clause("e", ty, caught)], None)
        })),
        "a type names a type parameter outside its scope"
    );
}

#[test]
fn a_delete_is_a_boolean_of_a_field_its_object_type_declares_optional() {
    // `delete p.a` (INT-035) of `p` at `ty`, the node of the type `node_ty`.
    let deleting = |ty: Type, node_ty: Type| {
        tree(|t| {
            let receiver = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                ty,
            );
            let deleted = expr(
                t,
                TypedExprKind::DeleteField {
                    receiver,
                    name: ident("a"),
                },
                node_ty,
            );
            vec![stmt(t, TypedStmtKind::Expr(deleted))]
        })
    };
    let object = |optional: bool| Type::Object {
        fields: [(
            "a".to_string(),
            submilli_front_end::ObjectField {
                ty: Type::Number,
                optional,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    assert_eq!(defect(&deleting(object(true), Type::Boolean)), "valid");
    assert_eq!(
        defect(&deleting(object(true), Type::Number)),
        "a `delete` that is not of the type `boolean`"
    );
    assert_eq!(
        defect(&deleting(object(false), Type::Boolean)),
        "a `delete` of no optional field of its receiver's type"
    );
    // Of a value of no object type (an interface, a union, a type
    // parameter's), the checker's symbol was asked (a generic
    // intersection's, whose refinement names its object part alone, is
    // `lowering_deletes.rs`'
    // `a_generic_intersections_property_its_bound_declares_is_removed`).
    assert_eq!(defect(&deleting(Type::Unknown, Type::Boolean)), "valid");
}

/// The parts of a narrowed read of the parameter `p`, a number or
/// `null`, narrowed to a number: what [`narrowed_read`] builds, for a test
/// to change one of.
struct NarrowedParts {
    path: ReferencePath,
    source_kind: TypedExprKind,
    source_ty: Type,
    binding: Ident,
    cast_info: CastInfo,
    inner_binding: Ident,
    inner_path: ReferencePath,
    inner_ty: Type,
    ty: Type,
}

fn narrowed_parts() -> NarrowedParts {
    let declared = Type::union(vec![Type::Number, Type::Null]);
    let path = ReferencePath::root(BindingId::Local {
        name: "p".to_string(),
        decl_scope: ScopeId(1),
    });
    NarrowedParts {
        path: path.clone(),
        source_kind: TypedExprKind::LocalRef {
            ident: ident("p"),
            boxed: false,
        },
        source_ty: declared.clone(),
        binding: ident("#narrow_0"),
        cast_info: cast_info_for(declared, Type::Number),
        inner_binding: ident("#narrow_0"),
        inner_path: path,
        inner_ty: Type::Number,
        ty: Type::Number,
    }
}

/// The narrowed read of `parts`.
fn narrowed_read(t: &mut TypedAst, parts: NarrowedParts) -> ExprId {
    let source = expr(t, parts.source_kind, parts.source_ty);
    let inner = expr(
        t,
        TypedExprKind::LocalNarrowRef {
            binding: parts.inner_binding,
            path: parts.inner_path,
        },
        parts.inner_ty,
    );
    expr(
        t,
        TypedExprKind::Narrowed {
            path: parts.path,
            source,
            binding: parts.binding,
            cast_info: parts.cast_info,
            inner,
        },
        parts.ty,
    )
}

#[test]
fn a_call_with_its_error_at_the_callee_matched_no_signature() {
    // The pin reports the failure of a call's resolution at its callee, or
    // at a member callee's name (`getErrorNodeForCallNode`: TS2554 of a
    // call that leaves out an argument, TS2769): the call is a
    // placeholder, nothing under it lowered. A program without errors,
    // lowered as if one were reported there, so that no arity check of
    // the lowering's decides it (INT-026).
    // The error is at `len` bytes of `source` from `offset` into the first
    // `needle`.
    let error = |source: &str, needle: &str, offset: usize, len: usize| {
        let start = source.find(needle).unwrap() + offset;
        let start = u32::try_from(start).unwrap();
        let end = start + u32::try_from(len).unwrap();
        // (Of no checker code, as an error beside the checker's.)
        crate::diagnostic::Diagnostic::stc(
            crate::diagnostic::Stc::NotLowered,
            Span::new(FileId(0), start, end).unwrap(),
            "reported",
        )
    };
    for (source, at, call) in [
        (
            "function f(a: number): number {\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n",
            ("f(1)", 0, 1),
            "f(1)",
        ),
        (
            "function main(): string {\n  return \"abc\".charAt(1);\n}\n",
            ("charAt", 0, 6),
            "\"abc\".charAt(1)",
        ),
    ] {
        let reported = [error(source, at.0, at.1, at.2)];
        let asking = Asking {
            reported: &reported,
            ..Asking::default()
        };
        let (lowered, _) = lowered_asking(source, &[], &asking);
        let (typed_ast, _) = lowered.unwrap().unwrap();
        let start = u32::try_from(source.find(call).unwrap()).unwrap();
        let span = Span::new(FileId(0), start, start + u32::try_from(call.len()).unwrap()).unwrap();
        let at_call: Vec<&TypedExpr> = typed_ast
            .expr_ids()
            .unwrap()
            .map(|id| typed_ast.try_expr(id).unwrap())
            .filter(|expr| expr.span == span)
            .collect();
        assert_eq!(at_call.len(), 1, "{source}");
        assert_eq!(
            (&at_call[0].kind, &at_call[0].ty),
            (&TypedExprKind::Null, &Type::Error),
            "{source}"
        );
        // It is what `main` returns: nothing under it is in the tree.
        let main = typed_ast.functions.last().unwrap();
        let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(main.body).unwrap().kind else {
            panic!("a block");
        };
        let TypedStmtKind::Return(Some(value)) = typed_ast.try_stmt(statements[0]).unwrap().kind
        else {
            panic!("a return");
        };
        assert_eq!(typed_ast.try_expr(value).unwrap().span, span, "{source}");
    }
}

#[test]
fn a_placeholder_is_valid_in_a_tree_with_errors_only() {
    // `null` typed `Error` is the placeholder of what an error covers
    // (INT-026): a tree that comes with errors may hold one, a tree fit
    // to compile may not, and `undefined` is never one.
    let with = |kind: TypedExprKind, ty: Type| {
        tree(|t| {
            let value = expr(t, kind, ty);
            vec![stmt(t, TypedStmtKind::Expr(value))]
        })
    };
    let placeholder = with(TypedExprKind::Null, Type::Error);
    assert_eq!(
        defect_in(&placeholder, &Externals::default(), true),
        "valid"
    );
    assert_eq!(
        defect_in(&placeholder, &Externals::default(), false),
        "a placeholder is in a tree without errors"
    );
    assert_eq!(
        defect_in(
            &with(TypedExprKind::Undefined, Type::Error),
            &Externals::default(),
            true
        ),
        "`null` or `undefined` is not of its own type"
    );
    assert_eq!(
        defect_in(
            &with(TypedExprKind::Null, Type::Null),
            &Externals::default(),
            false
        ),
        "valid"
    );
}

/// The defect of a tree whose one statement evaluates `value`.
fn defect_of_value(value: impl FnOnce(&mut TypedAst) -> ExprId) -> String {
    defect(&tree(|t| {
        let value = value(t);
        vec![stmt(t, TypedStmtKind::Expr(value))]
    }))
}

#[test]
fn a_narrowed_read_of_a_held_value_is_valid_in_its_role() {
    // A read with no binding of the tree to narrow (a callable of the
    // global scope, I-269, INT-054): the value held in a `#narrowed_<n>`
    // temporary, whose read the `Narrowed` narrows. Another name is no
    // temporary of the lowering's.
    let held = |name: &'static str| {
        move |t: &mut TypedAst| {
            held_sequence(
                t,
                name,
                Type::union(vec![Type::Number, Type::Null]),
                |t, name| {
                    let path = ReferencePath::root(BindingId::Local {
                        name: name.to_string(),
                        decl_scope: ScopeId(1),
                    });
                    narrowed_read(
                        t,
                        NarrowedParts {
                            path: path.clone(),
                            source_kind: TypedExprKind::LocalRef {
                                ident: ident(name),
                                boxed: false,
                            },
                            inner_path: path,
                            ..narrowed_parts()
                        },
                    )
                },
            )
        }
    };
    assert_eq!(defect_of_value(held("#narrowed_0")), "valid");
    assert_eq!(
        defect_of_value(held("#narrowing_0")),
        "a sequence declares no temporary"
    );
}

#[test]
fn a_narrowed_read_of_a_held_property_names_the_property() {
    // A read the walk holds, of a property or an element (`this.#v`, `o[k]`
    // of a key of several names), narrowed as the place it reads, which the
    // back end checks at its use (PRF-034): the path is the reference's,
    // not the temporary's, of the held value itself alone.
    let held = |name: &'static str, chain: Vec<PathElem>, field: bool| {
        move |t: &mut TypedAst| {
            let declared = Type::union(vec![Type::Number, Type::Null]);
            let held_ty = if field {
                object_of_x(declared)
            } else {
                declared
            };
            held_sequence(t, name, held_ty.clone(), |t, name| {
                let local = TypedExprKind::LocalRef {
                    ident: ident(name),
                    boxed: false,
                };
                let source_kind = if field {
                    TypedExprKind::FieldAccess {
                        private_name: None,
                        receiver: expr(t, local, held_ty),
                        name: ident("x"),
                    }
                } else {
                    local
                };
                let path = ReferencePath {
                    root: BindingId::Local {
                        name: "p".to_string(),
                        decl_scope: ScopeId(1),
                    },
                    chain,
                };
                narrowed_read(
                    t,
                    NarrowedParts {
                        path: path.clone(),
                        source_kind,
                        inner_path: path,
                        ..narrowed_parts()
                    },
                )
            })
        }
    };
    let step = |name: &str| PathElem::Field(name.to_string());
    assert_eq!(
        defect_of_value(held("#narrowed_0", vec![step("#v")], false)),
        "valid"
    );
    let not_its_reference = "a narrowed read's path is not the reference its source reads";
    for (name, chain, field) in [
        // Of a binding, which its read names.
        ("#narrowed_0", Vec::new(), false),
        // Held in another role.
        ("#member_0", vec![step("v")], false),
        // A step further than the held value.
        ("#narrowed_0", vec![step("v"), step("x")], true),
    ] {
        assert_eq!(
            defect_of_value(held(name, chain.clone(), field)),
            not_its_reference,
            "{name} {chain:?}"
        );
    }
}

#[test]
fn a_tree_of_narrowed_reads_and_conditions_is_valid() {
    assert_eq!(
        defect_of_value(|t| narrowed_read(t, narrowed_parts())),
        "valid"
    );
    // A narrowed global, by its mangled name.
    assert_eq!(
        defect_of_value(|t| {
            let path = ReferencePath::root(BindingId::Global(name("g")));
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::GlobalRef {
                        mangled: name("g"),
                        name: ident("g"),
                    },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }),
        "valid"
    );
    // The nodes of a value's truth and kind.
    assert_eq!(
        defect_of_value(|t| {
            let cond = number(t);
            let then_ = number(t);
            let else_ = number(t);
            let ternary = expr(
                t,
                TypedExprKind::Ternary { cond, then_, else_ },
                Type::Number,
            );
            let rhs = number(t);
            let coalesce = expr(
                t,
                TypedExprKind::NullishCoalesce { lhs: ternary, rhs },
                Type::Number,
            );
            let asserted = expr(
                t,
                TypedExprKind::NonNullAssert { value: coalesce },
                Type::Number,
            );
            let test = expr(
                t,
                TypedExprKind::TypeofTag {
                    value: asserted,
                    tag: TypeofTagKind::Number,
                },
                Type::Boolean,
            );
            let result = expr(
                t,
                TypedExprKind::Boolean(false),
                Type::BooleanLiteral(false),
            );
            expr(
                t,
                TypedExprKind::EffectThen {
                    effect: test,
                    result,
                },
                Type::Boolean,
            )
        }),
        "valid"
    );
}

#[test]
fn each_defect_of_a_narrowed_read_or_a_condition_is_found() {
    let other_path = || {
        ReferencePath::root(BindingId::Local {
            name: "q".to_string(),
            decl_scope: ScopeId(1),
        })
    };
    let not_its_name = "a narrowed read's path is not the reference its source reads";
    // The path names another local, a global, or a part of the local.
    for path in [
        other_path(),
        ReferencePath::root(BindingId::Global(name("p"))),
        ReferencePath::root(BindingId::This),
        ReferencePath {
            chain: vec![PathElem::Field("x".to_string())],
            ..narrowed_parts().path
        },
    ] {
        assert_eq!(
            defect_of_value(|t| narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    inner_path: path.clone(),
                    ..narrowed_parts()
                }
            )),
            not_its_name,
            "{path:?}"
        );
    }
    // The source is a global of another name than the path's, or no read
    // of a name.
    for (source_kind, root) in [
        (
            TypedExprKind::GlobalRef {
                mangled: name("g"),
                name: ident("g"),
            },
            BindingId::Global(name("h")),
        ),
        (
            TypedExprKind::GlobalRef {
                mangled: name("g"),
                name: ident("g"),
            },
            BindingId::Local {
                name: "g".to_string(),
                decl_scope: ScopeId(1),
            },
        ),
        (
            TypedExprKind::Number(1.0),
            BindingId::Local {
                name: "p".to_string(),
                decl_scope: ScopeId(1),
            },
        ),
    ] {
        let path = ReferencePath::root(root);
        assert_eq!(
            defect_of_value(|t| narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: source_kind.clone(),
                    inner_path: path.clone(),
                    ..narrowed_parts()
                }
            )),
            not_its_name
        );
    }
    // The source is read in its scope, as any read.
    assert_eq!(
        defect_of_value(|t| {
            let path = other_path();
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::LocalRef {
                        ident: ident("q"),
                        boxed: false,
                    },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }),
        "a local is used outside its scope"
    );
    // The cast is the contract's from the source's type to the read's:
    // another kind, another source or target type, and a read of its
    // source's own type are none.
    let not_its_cast = "a narrowed read's cast is not from its source's type to its own";
    let declared = Type::union(vec![Type::Number, Type::Null]);
    for (cast_info, source_ty, ty) in [
        (
            CastInfo {
                cast_kind: CastKind::NonNull,
                ..narrowed_parts().cast_info
            },
            declared.clone(),
            Type::Number,
        ),
        (
            cast_info_for(Type::Unknown, Type::Number),
            declared.clone(),
            Type::Number,
        ),
        (
            cast_info_for(declared.clone(), Type::String),
            declared.clone(),
            Type::Number,
        ),
        (
            cast_info_for(Type::Number, Type::Number),
            Type::Number,
            Type::Number,
        ),
    ] {
        assert_eq!(
            defect_of_value(|t| narrowed_read(
                t,
                NarrowedParts {
                    cast_info: cast_info.clone(),
                    source_ty: source_ty.clone(),
                    ty: ty.clone(),
                    inner_ty: ty.clone(),
                    ..narrowed_parts()
                }
            )),
            not_its_cast,
            "{cast_info:?}"
        );
    }
    // The binding is a narrowing's, and of one read only.
    let not_its_own = "a narrowed read's binding is not its own";
    assert_eq!(
        defect_of_value(|t| narrowed_read(
            t,
            NarrowedParts {
                binding: ident("p"),
                inner_binding: ident("p"),
                ..narrowed_parts()
            }
        )),
        not_its_own
    );
    assert_eq!(
        defect_of_value(|t| {
            let lhs = narrowed_read(t, narrowed_parts());
            let rhs = narrowed_read(t, narrowed_parts());
            expr(
                t,
                TypedExprKind::Binary {
                    op: submilli_front_end::BinOp::Add,
                    lhs,
                    rhs,
                },
                Type::Number,
            )
        }),
        not_its_own
    );
    // The read back is of that binding, by that path, at the read's type.
    let not_read_back = "a narrowed read does not read its own binding at its own type";
    for parts in [
        NarrowedParts {
            inner_binding: ident("#narrow_1"),
            ..narrowed_parts()
        },
        NarrowedParts {
            inner_path: other_path(),
            ..narrowed_parts()
        },
        NarrowedParts {
            inner_ty: Type::NumberLiteral(submilli_front_end::types::LiteralF64(1.0)),
            ..narrowed_parts()
        },
    ] {
        assert_eq!(defect_of_value(|t| narrowed_read(t, parts)), not_read_back);
    }
    assert_eq!(
        defect_of_value(|t| {
            let source = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                declared.clone(),
            );
            let inner = number(t);
            expr(
                t,
                TypedExprKind::Narrowed {
                    path: narrowed_parts().path,
                    source,
                    binding: ident("#narrow_0"),
                    cast_info: narrowed_parts().cast_info,
                    inner,
                },
                Type::Number,
            )
        }),
        not_read_back
    );
    // The read back is a node of the narrowed read alone, walked as its
    // child: one that another node holds too has two parents.
    assert_eq!(
        defect_of_value(|t| {
            let parts = narrowed_parts();
            let source = expr(t, parts.source_kind, parts.source_ty);
            let inner = expr(
                t,
                TypedExprKind::LocalNarrowRef {
                    binding: parts.inner_binding,
                    path: parts.inner_path,
                },
                parts.inner_ty,
            );
            let narrowed = expr(
                t,
                TypedExprKind::Narrowed {
                    path: parts.path,
                    source,
                    binding: parts.binding,
                    cast_info: parts.cast_info,
                    inner,
                },
                parts.ty,
            );
            expr(
                t,
                TypedExprKind::Binary {
                    op: submilli_front_end::BinOp::Add,
                    lhs: narrowed,
                    rhs: inner,
                },
                Type::Number,
            )
        }),
        "a node has two parents"
    );
    // So is the `false` after an effect.
    assert_eq!(
        defect_of_value(|t| {
            let effect = number(t);
            let result = expr(
                t,
                TypedExprKind::Boolean(false),
                Type::BooleanLiteral(false),
            );
            let test = expr(
                t,
                TypedExprKind::EffectThen { effect, result },
                Type::Boolean,
            );
            expr(
                t,
                TypedExprKind::Binary {
                    op: submilli_front_end::BinOp::And,
                    lhs: test,
                    rhs: result,
                },
                Type::Boolean,
            )
        }),
        "a node has two parents"
    );
    // A binding is read inside its narrowing only.
    assert_eq!(
        defect_of_value(|t| expr(
            t,
            TypedExprKind::LocalNarrowRef {
                binding: ident("#narrow_0"),
                path: narrowed_parts().path,
            },
            Type::Number,
        )),
        "a narrowed binding's read outside its narrowing"
    );
    // A `typeof` test is a boolean, of no literal's type.
    for ty in [Type::Number, Type::BooleanLiteral(true)] {
        assert_eq!(
            defect_of_value(|t| {
                let value = number(t);
                expr(
                    t,
                    TypedExprKind::TypeofTag {
                        value,
                        tag: TypeofTagKind::Number,
                    },
                    ty.clone(),
                )
            }),
            "a `typeof` test is no boolean"
        );
    }
    // A value after an effect is of its type, or the `false` of a test no
    // value passes.
    let not_false = "a value after an effect is not of its type, and no `false` of a `typeof` test";
    for (result_kind, result_ty, ty) in [
        (
            TypedExprKind::Boolean(true),
            Type::BooleanLiteral(true),
            Type::Boolean,
        ),
        (TypedExprKind::Number(1.0), Type::Number, Type::Boolean),
        (
            TypedExprKind::Boolean(false),
            Type::BooleanLiteral(false),
            Type::Number,
        ),
        (
            TypedExprKind::Boolean(false),
            Type::BooleanLiteral(false),
            Type::BooleanLiteral(true),
        ),
    ] {
        assert_eq!(
            defect_of_value(|t| {
                let effect = number(t);
                let result = expr(t, result_kind.clone(), result_ty.clone());
                expr(t, TypedExprKind::EffectThen { effect, result }, ty.clone())
            }),
            not_false,
            "{result_kind:?} {ty:?}"
        );
    }
    // The children of each new node are walked: a local out of scope in
    // any of them is found.
    let stray = |t: &mut TypedAst| {
        expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("q"),
                boxed: false,
            },
            Type::Number,
        )
    };
    type Build = fn(&mut TypedAst, ExprId, ExprId) -> TypedExprKind;
    let builds: [Build; 9] = [
        |t, stray, other| {
            let third = number(t);
            TypedExprKind::Ternary {
                cond: stray,
                then_: other,
                else_: third,
            }
        },
        |t, stray, other| {
            let third = number(t);
            TypedExprKind::Ternary {
                cond: other,
                then_: stray,
                else_: third,
            }
        },
        |t, stray, other| {
            let third = number(t);
            TypedExprKind::Ternary {
                cond: other,
                then_: third,
                else_: stray,
            }
        },
        |_, stray, other| TypedExprKind::NullishCoalesce {
            lhs: stray,
            rhs: other,
        },
        |_, stray, other| TypedExprKind::NullishCoalesce {
            lhs: other,
            rhs: stray,
        },
        |_, stray, _| TypedExprKind::NonNullAssert { value: stray },
        |_, stray, _| TypedExprKind::TypeofTag {
            value: stray,
            tag: TypeofTagKind::Number,
        },
        |t, stray, _| {
            let result = expr(
                t,
                TypedExprKind::Boolean(false),
                Type::BooleanLiteral(false),
            );
            TypedExprKind::EffectThen {
                effect: stray,
                result,
            }
        },
        |_, stray, other| TypedExprKind::Binary {
            op: submilli_front_end::BinOp::And,
            lhs: other,
            rhs: stray,
        },
    ];
    for (index, build) in builds.iter().enumerate() {
        let found = defect_of_value(|t| {
            let other = number(t);
            let stray = stray(t);
            let kind = build(t, stray, other);
            let ty = match kind {
                TypedExprKind::TypeofTag { .. } | TypedExprKind::EffectThen { .. } => Type::Boolean,
                _ => Type::Number,
            };
            expr(t, kind, ty)
        });
        assert_eq!(found, "a local is used outside its scope", "{index}");
    }
}

#[test]
fn the_top_level_and_the_bodies_are_checked_too() {
    let top_level = |kind: fn(ExprId) -> TypedStmtKind| {
        let mut typed_ast = tree(|_| Vec::new());
        let value = number(&mut typed_ast);
        let statement = stmt(&mut typed_ast, kind(value));
        typed_ast.top_level_statements.push(statement);
        defect(&typed_ast)
    };
    assert_eq!(
        top_level(|value| TypedStmtKind::Return(Some(value))),
        "`return` outside a function"
    );
    assert_eq!(
        top_level(|value| TypedStmtKind::Let {
            name: ident("x"),
            ty: Type::Number,
            value,
            boxed: false,
            doc: None,
        }),
        "a local declaration outside a function"
    );
    // A `throw` of the top level (INT-056).
    assert_eq!(top_level(|value| TypedStmtKind::Throw { value }), "valid");
    assert_eq!(top_level(TypedStmtKind::Expr), "valid");
    // A function's body must be a block.
    let mut typed_ast = tree(|_| Vec::new());
    let body = stmt(&mut typed_ast, TypedStmtKind::Break);
    typed_ast.functions[0].body = body;
    assert_eq!(defect(&typed_ast), "a function's body is no block");
    // Two globals, or two functions, of one name.
    let mut typed_ast = tree(|_| Vec::new());
    typed_ast.globals.push(global("g"));
    assert_eq!(
        defect(&typed_ast),
        "two globals or two functions share a mangled name"
    );
    let mut typed_ast = tree(|_| Vec::new());
    let body = typed_ast.functions[0].body;
    typed_ast.functions.push(function("f", &[], body));
    assert_eq!(
        defect(&typed_ast),
        "two globals or two functions share a mangled name"
    );
}

#[test]
fn a_tree_taller_than_the_lowering_allows_is_a_defect() {
    let typed_ast = tree(|t| {
        let mut value = number(t);
        for _ in 0..2100 {
            value = expr(
                t,
                TypedExprKind::Unary {
                    op: submilli_front_end::UnOp::Neg,
                    operand: value,
                },
                Type::Number,
            );
        }
        vec![stmt(t, TypedStmtKind::Expr(value))]
    });
    let outcome = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || defect(&typed_ast))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(outcome, "the tree is taller than the lowering allows");
}

// ----------------------------------------------------------------------
// The nodes of the global scope (INT-014)
// ----------------------------------------------------------------------

fn prelude(text: &str) -> MangledName {
    submilli_front_end::mangle::prelude(text)
}

/// The values, functions and methods of the global scope the trees below
/// name: `console`, `parseInt(string, radix)`, `Console#log(...rest)`,
/// `Console#count(label)`.
fn externals() -> Externals {
    use super::validate::{Arity, MethodKey};
    let taking = |params, packs_rest| {
        [Arity {
            params,
            packs_rest,
            type_arguments: 0,
            predicate: false,
            defaults_to_array: false,
        }]
        .into()
    };
    let mut externals = Externals::default();
    externals.values.insert(prelude("console"));
    // A function whose parameter defaults to `[]` (INT-037).
    externals.functions.insert(
        prelude("listed"),
        [Arity {
            params: 1,
            packs_rest: false,
            type_arguments: 0,
            predicate: false,
            defaults_to_array: true,
        }]
        .into(),
    );
    externals
        .functions
        .insert(prelude("parseInt"), taking(2, false));
    // A function of no type parameter, one of one, a type guard and a
    // generic one.
    let passing = |type_arguments, predicate| -> std::collections::BTreeSet<Arity> {
        [Arity {
            params: 1,
            packs_rest: false,
            type_arguments,
            predicate,
            defaults_to_array: false,
        }]
        .into()
    };
    externals
        .functions
        .insert(prelude("parseFloat2"), passing(0, false));
    externals
        .functions
        .insert(prelude("identity"), passing(1, false));
    externals
        .functions
        .insert(prelude("isString"), passing(0, true));
    externals
        .functions
        .insert(prelude("isOne"), passing(1, true));
    // A method that takes its own type argument, and a type guard.
    externals.methods.insert(
        (prelude("Console"), MethodKey::Named("typed".to_string())),
        passing(1, false),
    );
    externals.methods.insert(
        (prelude("Console"), MethodKey::Named("is".to_string())),
        passing(0, true),
    );
    externals.methods.insert(
        (prelude("Console"), MethodKey::Named("log".to_string())),
        taking(1, true),
    );
    externals.methods.insert(
        (prelude("Console"), MethodKey::Named("count".to_string())),
        taking(1, false),
    );
    externals
        .properties
        .insert((prelude("String"), "length".to_string()));
    externals
        .constants
        .insert((prelude("NumberConstructor"), "EPSILON".to_string()));
    externals.fields.insert("size".to_string());
    externals
}

fn string(t: &mut TypedAst) -> ExprId {
    expr(t, TypedExprKind::String("s".to_string()), Type::String)
}

fn console(t: &mut TypedAst) -> ExprId {
    expr(
        t,
        TypedExprKind::GlobalRef {
            mangled: prelude("console"),
            name: ident("console"),
        },
        Type::Unknown,
    )
}

fn rest_array(t: &mut TypedAst, elements: Vec<ExprId>) -> ExprId {
    expr(
        t,
        TypedExprKind::ArrayLiteral {
            elements: elements
                .into_iter()
                .map(submilli_front_end::typed_ast::TypedArrayElement::Value)
                .collect(),
            element_ty: Type::Unknown,
        },
        Type::Array(Box::new(Type::Unknown)),
    )
}

/// `console.log(...)` of `args`; a last argument that is an array literal
/// is the packed rest arguments, whose elements the call's author wrote
/// (`authored_arguments`, by which the validator tells a packed array from
/// an array literal of the script's, INT-019).
fn log(t: &mut TypedAst, receiver: ExprId, args: Vec<ExprId>) -> ExprId {
    let authored = args
        .last()
        .and_then(|last| match &t.try_expr(*last).unwrap().kind {
            TypedExprKind::ArrayLiteral { elements, .. } => Some(elements.clone()),
            _ => None,
        });
    if let Some(authored) = authored {
        t.record_authored_arguments(span(), authored);
    }
    expr(
        t,
        TypedExprKind::MethodCall {
            private_name: None,
            receiver,
            iface: prelude("Console"),
            member: Member::Named(ident("log")),
            args,
            type_predicate: None,
        },
        Type::Void,
    )
}

/// `p`, the parameter of the tree's function, as a value of its type
/// parameter `T`.
fn generic_value(t: &mut TypedAst) -> ExprId {
    expr(
        t,
        TypedExprKind::LocalRef {
            ident: ident("p"),
            boxed: false,
        },
        Type::TypeVar("T".to_string()),
    )
}

fn refined() -> Type {
    Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(Type::String),
    }
}

/// A tree whose generic function `f<T>(p)` has the one statement the
/// expression `value(typed_ast)` makes.
fn generic_tree(value: impl FnOnce(&mut TypedAst) -> ExprId) -> TypedAst {
    let mut typed_ast = tree(|t| {
        let value = value(t);
        vec![stmt(t, TypedStmtKind::Expr(value))]
    });
    typed_ast.functions[0].generics.names.push("T".to_string());
    typed_ast
}

fn defect_of(value: impl FnOnce(&mut TypedAst) -> ExprId) -> String {
    defect_with(&generic_tree(value), &externals())
}

#[test]
fn a_tree_of_every_kind_of_the_global_scope_is_valid() {
    use submilli_front_end::typed_ast::{GenericArgument, Intrinsic};
    let typed_ast = tree(|t| {
        // `console.log("s", 1)`: the rest arguments packed.
        let receiver = console(t);
        let (text, one) = (string(t), number(t));
        let packed = rest_array(t, vec![text, one]);
        t.record_authored_arguments(
            span(),
            vec![
                submilli_front_end::typed_ast::TypedArrayElement::Value(text),
                submilli_front_end::typed_ast::TypedArrayElement::Value(one),
            ],
        );
        let logged = log(t, receiver, vec![packed]);
        // `parseInt("s")`: the radix spliced.
        let text = string(t);
        let radix = number(t);
        let parsed = expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args: vec![text, radix],
                type_predicate: None,
            },
            Type::Number,
        );
        // A method whose argument is boxed, with `undefined` and `null`.
        let receiver = console(t);
        let undefined = expr(t, TypedExprKind::Undefined, Type::Undefined);
        let boxed = expr(
            t,
            TypedExprKind::GenericMethodCall {
                private_name: None,
                receiver,
                iface: prelude("Console"),
                member: Member::Named(ident("count")),
                type_args: Vec::new(),
                args: vec![GenericArgument {
                    expr: undefined,
                    is_generic: true,
                }],
                return_cast: None,
                type_predicate: None,
            },
            Type::Void,
        );
        // A spliced `null`: an argument of a call into the global scope.
        let null = expr(t, TypedExprKind::Null, Type::Null);
        let text = string(t);
        let null = expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args: vec![text, null],
                type_predicate: None,
            },
            Type::Number,
        );
        // `assert(true, "s")`, `JSON.parse("s")`, `JSON.stringify(1)`.
        let (flag, message) = (
            expr(t, TypedExprKind::Boolean(true), Type::Boolean),
            string(t),
        );
        let asserted = expr(
            t,
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::Assert,
                args: vec![flag, message],
            },
            Type::Void,
        );
        let text = string(t);
        let parsed_json = expr(
            t,
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonParse,
                args: vec![text],
            },
            Type::Unknown,
        );
        let one = number(t);
        let stringified = expr(
            t,
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonStringify,
                args: vec![one],
            },
            Type::String,
        );
        // `"s".length`.
        let text = string(t);
        let length = expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver: text,
                iface: prelude("String"),
                name: ident("length"),
            },
            Type::Number,
        );
        // `f<number>(1)`, and `p` viewed through a bound, read with `?.`.
        let one = number(t);
        let generic = expr(
            t,
            TypedExprKind::GenericCall {
                mangled: name("f"),
                type_args: vec![Type::Number],
                args: vec![GenericArgument {
                    expr: one,
                    is_generic: true,
                }],
                return_cast: Some(Type::Number),
                type_predicate: None,
            },
            Type::Number,
        );
        let param = |t: &mut TypedAst| {
            expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                Type::TypeVar("T".to_string()),
            )
        };
        let value = param(t);
        let view = expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty: refined(),
                check: None,
            },
            refined(),
        );
        // The view is a member's receiver.
        let view = expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver: view,
                iface: prelude("String"),
                name: ident("length"),
            },
            Type::Number,
        );
        // A field of an object of a vtable interface's shape, read plainly
        // and through a bound.
        let object = console(t);
        let field = expr(
            t,
            TypedExprKind::FieldAccess {
                private_name: None,
                receiver: object,
                name: ident("size"),
            },
            Type::Number,
        );
        [
            logged,
            parsed,
            boxed,
            null,
            asserted,
            parsed_json,
            stringified,
            length,
            generic,
            view,
            field,
        ]
        .into_iter()
        .map(|value| stmt(t, TypedStmtKind::Expr(value)))
        .collect()
    });
    let mut typed_ast = typed_ast;
    typed_ast.functions[0].generics.names.push("T".to_string());
    assert_eq!(defect_with(&typed_ast, &externals()), "valid");
}

#[test]
fn each_defect_of_a_node_of_the_global_scope_is_found() {
    use submilli_front_end::typed_ast::{GenericArgument, Intrinsic, TypedArrayElement};
    let generic_cast = |t: &mut TypedAst,
                        mangled: MangledName,
                        type_args: Vec<Type>,
                        args: usize,
                        return_cast: Option<Type>| {
        let args = (0..args)
            .map(|_| GenericArgument {
                expr: number(t),
                is_generic: true,
            })
            .collect();
        expr(
            t,
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                type_predicate: None,
            },
            Type::Number,
        )
    };
    let generic = |t: &mut TypedAst, mangled: MangledName, type_args: Vec<Type>, args: usize| {
        generic_cast(t, mangled, type_args, args, None)
    };
    // A result that comes back in the erased slot is cast to the call's
    // type.
    assert_eq!(
        defect_of(|t| generic_cast(t, name("f"), vec![Type::Number], 1, Some(Type::Number))),
        "valid"
    );
    assert_eq!(
        defect_of(|t| generic_cast(t, name("f"), vec![Type::Number], 1, Some(Type::String))),
        "a result cast is not to the call's type"
    );
    // A name outside the tree and outside what the lowering read.
    assert_eq!(
        defect(&generic_tree(console)),
        "a global reference names no global of the tree or of the global scope"
    );
    let call = |t: &mut TypedAst, mangled: MangledName, args: usize| {
        let args = (0..args).map(|_| number(t)).collect();
        expr(
            t,
            TypedExprKind::Call {
                mangled,
                args,
                type_predicate: None,
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_of(|t| call(t, prelude("parseFloat"), 1)),
        "a call names no function of the tree or of the global scope"
    );
    assert_eq!(
        defect_of(|t| call(t, prelude("parseInt"), 1)),
        "a call's arguments do not match its parameters"
    );
    // A generic function is called with its type arguments.
    assert_eq!(
        defect_of(|t| call(t, name("f"), 1)),
        "a plain call of a generic function"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("f"), vec![Type::Number], 1)),
        "valid"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("f"), Vec::new(), 1)),
        "a generic call's type arguments do not match its type parameters"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("f"), vec![Type::Number], 2)),
        "a call's arguments do not match its parameters"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("h"), vec![Type::Number], 1)),
        "a call names no function of the tree or of the global scope"
    );
    // A generic function of the global scope takes one type argument per
    // type parameter, by a `GenericCall`; one of none takes none.
    assert_eq!(
        defect_of(|t| generic(t, prelude("identity"), vec![Type::Number], 1)),
        "valid"
    );
    for (mangled, type_args) in [
        (prelude("identity"), vec![Type::Number, Type::Number]),
        (prelude("parseFloat2"), vec![Type::Number]),
    ] {
        assert_eq!(
            defect_of(|t| generic(t, mangled, type_args, 1)),
            "a call's type arguments do not match its callee's type parameters"
        );
    }
    assert_eq!(
        defect_of(|t| call(t, prelude("identity"), 1)),
        "a call's type arguments do not match its callee's type parameters"
    );
    assert_eq!(
        defect_of(|t| generic(t, prelude("identity"), vec![Type::Number], 2)),
        "a call's arguments do not match its parameters"
    );
    // A function of no type parameter takes no type argument.
    assert_eq!(
        defect_with(
            &tree(|t| {
                let value = generic(t, name("f"), vec![Type::Number], 1);
                vec![stmt(t, TypedStmtKind::Expr(value))]
            }),
            &externals()
        ),
        "a generic call's type arguments do not match its type parameters"
    );
    assert_eq!(
        defect_with(
            &tree(|t| {
                let value = generic(t, name("f"), Vec::new(), 1);
                vec![stmt(t, TypedStmtKind::Expr(value))]
            }),
            &externals()
        ),
        "a generic call's type arguments do not match its type parameters"
    );
    // A property is one the lowering read: by its interface through a
    // getter, by its name as a field.
    let property = |t: &mut TypedAst, iface: &str, name_text: &str| {
        let receiver = string(t);
        expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface: prelude(iface),
                name: ident(name_text),
            },
            Type::Number,
        )
    };
    assert_eq!(defect_of(|t| property(t, "String", "length")), "valid");
    for (iface, name_text) in [("String", "size"), ("Number", "length")] {
        assert_eq!(
            defect_of(|t| property(t, iface, name_text)),
            "a property read names no property of the global scope"
        );
    }
    // A constant of an interface of static dispatch is read from any
    // receiver: a name, the view of one through a bound, or a computed
    // value; one the lowering did not read is no property.
    let constant = |t: &mut TypedAst, receiver: ExprId| {
        expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface: prelude("NumberConstructor"),
                name: ident("EPSILON"),
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            constant(t, receiver)
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: refined(),
                    check: None,
                },
                refined(),
            );
            constant(t, receiver)
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let receiver = string(t);
            constant(t, receiver)
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| property(t, "NumberConstructor", "MAX_VALUE")),
        "a property read names no property of the global scope"
    );
    let field = |t: &mut TypedAst, name_text: &str| {
        let receiver = string(t);
        expr(
            t,
            TypedExprKind::FieldAccess {
                private_name: None,
                receiver,
                name: ident(name_text),
            },
            Type::Number,
        )
    };
    assert_eq!(defect_of(|t| field(t, "size")), "valid");
    assert_eq!(
        defect_of(|t| field(t, "length")),
        "a field read names no property of the global scope"
    );
    // Methods.
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            expr(
                t,
                TypedExprKind::MethodCall {
                    private_name: None,
                    receiver,
                    iface: prelude("Console"),
                    member: Member::Named(ident("error")),
                    args: Vec::new(),
                    type_predicate: None,
                },
                Type::Void,
            )
        }),
        "a method call names no method of the global scope"
    );
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            log(t, receiver, Vec::new())
        }),
        "a call's arguments do not match its parameters"
    );
    let boxing = |t: &mut TypedAst,
                  type_args: Vec<Type>,
                  args: usize,
                  is_generic: bool,
                  return_cast: Option<Type>| {
        let receiver = console(t);
        let args = (0..args)
            .map(|_| GenericArgument {
                expr: number(t),
                is_generic,
            })
            .collect();
        expr(
            t,
            TypedExprKind::GenericMethodCall {
                private_name: None,
                receiver,
                iface: prelude("Console"),
                member: Member::Named(ident("count")),
                type_args,
                args,
                return_cast,
                type_predicate: None,
            },
            Type::Void,
        )
    };
    let boxed = |t: &mut TypedAst, type_args: Vec<Type>, args: usize| {
        boxing(t, type_args, args, true, None)
    };
    assert_eq!(defect_of(|t| boxed(t, Vec::new(), 1)), "valid");
    // A generic method call boxes an argument or its result, which it
    // casts to its own type.
    assert_eq!(
        defect_of(|t| boxing(t, Vec::new(), 1, false, Some(Type::Void))),
        "valid"
    );
    assert_eq!(
        defect_of(|t| boxing(t, Vec::new(), 1, false, None)),
        "a generic method call boxes nothing"
    );
    assert_eq!(
        defect_of(|t| boxing(t, Vec::new(), 1, true, Some(Type::Number))),
        "a result cast is not to the call's type"
    );
    // A method takes its own type arguments where the lowering read that
    // it does, and then needs to box nothing.
    assert_eq!(
        defect_of(|t| boxed(t, vec![Type::Number], 1)),
        "a call's type arguments do not match its callee's type parameters"
    );
    let typed = |t: &mut TypedAst, type_args: Vec<Type>, is_generic: bool| {
        let (receiver, one) = (console(t), number(t));
        expr(
            t,
            TypedExprKind::GenericMethodCall {
                private_name: None,
                receiver,
                iface: prelude("Console"),
                member: Member::Named(ident("typed")),
                type_args,
                args: vec![GenericArgument {
                    expr: one,
                    is_generic,
                }],
                return_cast: None,
                type_predicate: None,
            },
            Type::Void,
        )
    };
    assert_eq!(defect_of(|t| typed(t, vec![Type::Number], false)), "valid");
    assert_eq!(defect_of(|t| typed(t, vec![Type::Number], true)), "valid");
    assert_eq!(
        defect_of(|t| typed(t, Vec::new(), true)),
        "a call's type arguments do not match its callee's type parameters"
    );
    assert_eq!(
        defect_of(|t| typed(t, vec![Type::Number, Type::Number], true)),
        "a call's type arguments do not match its callee's type parameters"
    );
    assert_eq!(
        defect_of(|t| {
            let (receiver, one) = (console(t), number(t));
            expr(
                t,
                TypedExprKind::MethodCall {
                    private_name: None,
                    receiver,
                    iface: prelude("Console"),
                    member: Member::Named(ident("typed")),
                    args: vec![one],
                    type_predicate: None,
                },
                Type::Void,
            )
        }),
        "a call's type arguments do not match its callee's type parameters"
    );
    assert_eq!(
        defect_of(|t| boxed(t, Vec::new(), 2)),
        "a call's arguments do not match its parameters"
    );
    // A call has a type predicate exactly where its callee is a type
    // guard or an assertion: `plain` builds a call of a callee of none,
    // `guard` a call of one that has one.
    let predicate_of = |parameter_index: u32, asserted_type: Type| {
        Some(Box::new(submilli_front_end::TypePredicate {
            kind: submilli_front_end::PredicateKind::Guard,
            parameter_index,
            asserted_type,
            subject: submilli_front_end::PredicateSubject::Parameter,
        }))
    };
    let predicate = || predicate_of(0, Type::String);
    type Build = fn(&mut TypedAst, Option<Box<submilli_front_end::TypePredicate>>) -> ExprId;
    let plain: [Build; 4] = [
        |t, type_predicate| {
            let (text, radix) = (string(t), number(t));
            expr(
                t,
                TypedExprKind::Call {
                    mangled: prelude("parseInt"),
                    args: vec![text, radix],
                    type_predicate,
                },
                Type::Number,
            )
        },
        |t, type_predicate| {
            let one = number(t);
            expr(
                t,
                TypedExprKind::GenericCall {
                    mangled: name("f"),
                    type_args: vec![Type::Number],
                    args: vec![GenericArgument {
                        expr: one,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate,
                },
                Type::Number,
            )
        },
        |t, type_predicate| {
            let (receiver, one) = (console(t), number(t));
            expr(
                t,
                TypedExprKind::MethodCall {
                    private_name: None,
                    receiver,
                    iface: prelude("Console"),
                    member: Member::Named(ident("count")),
                    args: vec![one],
                    type_predicate,
                },
                Type::Void,
            )
        },
        |t, type_predicate| {
            let (receiver, one) = (console(t), number(t));
            expr(
                t,
                TypedExprKind::GenericMethodCall {
                    private_name: None,
                    receiver,
                    iface: prelude("Console"),
                    member: Member::Named(ident("count")),
                    type_args: Vec::new(),
                    args: vec![GenericArgument {
                        expr: one,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate,
                },
                Type::Void,
            )
        },
    ];
    for build in plain {
        assert_eq!(defect_of(|t| build(t, None)), "valid");
        assert_eq!(
            defect_of(|t| build(t, predicate())),
            "a call has a type predicate its callee has not"
        );
    }
    let guard: [Build; 4] = [
        |t, type_predicate| {
            let one = number(t);
            expr(
                t,
                TypedExprKind::Call {
                    mangled: prelude("isString"),
                    args: vec![one],
                    type_predicate,
                },
                Type::Boolean,
            )
        },
        |t, type_predicate| {
            let one = number(t);
            expr(
                t,
                TypedExprKind::GenericCall {
                    mangled: prelude("isOne"),
                    type_args: vec![Type::Number],
                    args: vec![GenericArgument {
                        expr: one,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate,
                },
                Type::Boolean,
            )
        },
        |t, type_predicate| {
            let (receiver, one) = (console(t), number(t));
            expr(
                t,
                TypedExprKind::MethodCall {
                    private_name: None,
                    receiver,
                    iface: prelude("Console"),
                    member: Member::Named(ident("is")),
                    args: vec![one],
                    type_predicate,
                },
                Type::Boolean,
            )
        },
        |t, type_predicate| {
            let (receiver, one) = (console(t), number(t));
            expr(
                t,
                TypedExprKind::GenericMethodCall {
                    private_name: None,
                    receiver,
                    iface: prelude("Console"),
                    member: Member::Named(ident("is")),
                    type_args: Vec::new(),
                    args: vec![GenericArgument {
                        expr: one,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate,
                },
                Type::Boolean,
            )
        },
    ];
    for build in guard {
        assert_eq!(defect_of(|t| build(t, predicate())), "valid");
        assert_eq!(
            defect_of(|t| build(t, None)),
            "a call of a type guard or an assertion has no type predicate"
        );
        // The predicate names one of the call's parameters, and asserts a
        // type whose type parameters are in scope.
        assert_eq!(
            defect_of(|t| build(t, predicate_of(1, Type::String))),
            "a call's type predicate names no parameter"
        );
        assert_eq!(
            defect_of(|t| build(t, predicate_of(0, Type::TypeVar("T".to_string())))),
            "valid"
        );
        assert_eq!(
            defect_of(|t| build(t, predicate_of(0, Type::TypeVar("U".to_string())))),
            "a type names a type parameter outside its scope"
        );
    }
    // A call of a function of the tree has the predicate the function
    // has: a guard returns a `boolean`, an assertion nothing, of one of
    // the function's parameters.
    let own = |function_predicate: Option<submilli_front_end::TypePredicate>,
               return_type: Type,
               call_predicate: Option<Box<submilli_front_end::TypePredicate>>| {
        let mut typed_ast = tree(|t| {
            let one = number(t);
            let value = expr(
                t,
                TypedExprKind::Call {
                    mangled: name("f"),
                    args: vec![one],
                    type_predicate: call_predicate,
                },
                return_type.clone(),
            );
            vec![stmt(t, TypedStmtKind::Expr(value))]
        });
        typed_ast.functions[0].type_predicate = function_predicate;
        typed_ast.functions[0].return_type = return_type;
        defect_with(&typed_ast, &externals())
    };
    let kind_of = |kind, parameter_index, asserted_type| submilli_front_end::TypePredicate {
        kind,
        parameter_index,
        asserted_type,
        subject: submilli_front_end::PredicateSubject::Parameter,
    };
    use submilli_front_end::PredicateKind::{Asserts, AssertsTruthy, Guard};
    assert_eq!(
        own(
            Some(kind_of(Guard, 0, Type::String)),
            Type::Boolean,
            predicate()
        ),
        "valid"
    );
    assert_eq!(
        own(Some(kind_of(Guard, 0, Type::String)), Type::Boolean, None),
        "a call of a type guard or an assertion has no type predicate"
    );
    assert_eq!(
        own(None, Type::Boolean, predicate()),
        "a call has a type predicate its callee has not"
    );
    for (kind, asserted, return_type, fits) in [
        (Guard, Type::String, Type::Void, false),
        (Guard, Type::String, Type::Number, false),
        (Asserts, Type::String, Type::Void, true),
        (Asserts, Type::String, Type::Boolean, false),
        (AssertsTruthy, Type::Unknown, Type::Void, true),
        (AssertsTruthy, Type::Unknown, Type::Boolean, false),
    ] {
        let function_predicate = kind_of(kind, 0, asserted.clone());
        let call_predicate = Some(Box::new(function_predicate.clone()));
        assert_eq!(
            own(
                Some(function_predicate),
                return_type.clone(),
                call_predicate
            ),
            if fits {
                "valid"
            } else {
                "a function's type predicate does not fit its signature"
            },
            "{kind:?} returning {return_type}"
        );
    }
    assert_eq!(
        own(
            Some(kind_of(Guard, 1, Type::String)),
            Type::Boolean,
            predicate_of(0, Type::String)
        ),
        "a function's type predicate does not fit its signature"
    );
    assert_eq!(
        own(
            Some(kind_of(Guard, 0, Type::TypeVar("U".to_string()))),
            Type::Boolean,
            predicate()
        ),
        "a type names a type parameter outside its scope"
    );
    // Intrinsics.
    let intrinsic = |t: &mut TypedAst, kind: Intrinsic, args: usize| {
        let args = (0..args).map(|_| number(t)).collect();
        expr(t, TypedExprKind::IntrinsicCall { kind, args }, Type::Void)
    };
    // `JSON.stringify` takes its value, and the replacer and the indent
    // a call writes.
    for (kind, fewest, most) in [
        (Intrinsic::Assert, 2, 2),
        (Intrinsic::JsonParse, 1, 1),
        (Intrinsic::JsonStringify, 1, 3),
    ] {
        for params in fewest..=most {
            assert_eq!(defect_of(|t| intrinsic(t, kind, params)), "valid");
        }
        for params in [fewest - 1, most + 1] {
            assert_eq!(
                defect_of(|t| intrinsic(t, kind, params)),
                "a call's arguments do not match its parameters"
            );
        }
    }
    // The structural values of INT-019, each rule of the validator's.
    let object = |fields: &[&str]| Type::Object {
        fields: fields
            .iter()
            .map(|name| {
                (
                    (*name).to_string(),
                    submilli_front_end::ObjectField::required(Type::Number),
                )
            })
            .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    let field_origin = |name: &str, source| submilli_front_end::typed_ast::TypedObjectFieldOrigin {
        name: ident(name),
        source,
        optional: false,
        ty: Type::Number,
    };
    let literal =
        |t: &mut TypedAst,
         members: Vec<submilli_front_end::typed_ast::TypedObjectMember>,
         fields: Vec<submilli_front_end::typed_ast::TypedObjectFieldOrigin>,
         ty: Type| { expr(t, TypedExprKind::ObjectLiteral { members, fields }, ty) };
    use submilli_front_end::typed_ast::{
        TypedObjectFieldSource as Source, TypedObjectMember as Of,
    };
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            literal(
                t,
                vec![Of::Value(one)],
                vec![field_origin("a", Source::Literal(one))],
                object(&["a"]),
            )
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            literal(
                t,
                vec![Of::Value(one)],
                vec![field_origin("b", Source::Literal(one))],
                object(&["a"]),
            )
        }),
        "an object literal's fields are not its type's fields"
    );
    assert_eq!(
        defect_of(|t| {
            let (one, two) = (number(t), number(t));
            literal(
                t,
                vec![Of::Value(one)],
                vec![field_origin("a", Source::Literal(two))],
                object(&["a"]),
            )
        }),
        "an object literal's field is of no value it holds"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let spread = Source::Spread {
                source_index: 0,
                field_name: "a".to_string(),
                source_ty: object(&["a"]),
                fallback: None,
            };
            literal(
                t,
                vec![Of::Value(one)],
                vec![field_origin("a", spread)],
                object(&["a"]),
            )
        }),
        "an object literal's field is of no spread it holds"
    );
    assert_eq!(
        defect_of(|t| {
            let (key, one) = (string(t), number(t));
            literal(
                t,
                vec![Of::Computed { key, value: one }],
                vec![field_origin("a", Source::Literal(one))],
                object(&["a"]),
            )
        }),
        "an object literal of a computed key has fields"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let receiver = literal(
                t,
                vec![Of::Value(one)],
                vec![field_origin("a", Source::Literal(one))],
                object(&["a"]),
            );
            expr(
                t,
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("b"),
                },
                Type::Number,
            )
        }),
        "a field read names no property of its receiver's type"
    );
    assert_eq!(
        defect_of(|t| {
            let (receiver, index) = (number(t), number(t));
            expr(
                t,
                TypedExprKind::IndexAccess { receiver, index },
                Type::Number,
            )
        }),
        "an element read of a value no element is read of"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            expr(
                t,
                TypedExprKind::TupleLiteral {
                    elements: vec![one],
                    element_types: vec![Type::String],
                },
                Type::Tuple(submilli_front_end::types::TupleType::from(vec![
                    Type::Number,
                ])),
            )
        }),
        "a tuple literal is no tuple of its elements' types"
    );
    // An element's index of the kind its receiver reads (review round 1).
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let receiver = expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: vec![TypedArrayElement::Value(one)],
                    element_ty: Type::Number,
                },
                Type::Array(Box::new(Type::Number)),
            );
            let index = string(t);
            expr(
                t,
                TypedExprKind::IndexAccess { receiver, index },
                Type::Number,
            )
        }),
        "an element's index is not of the kind its receiver reads"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let receiver = literal(
                t,
                vec![Of::Value(one)],
                vec![field_origin("a", Source::Literal(one))],
                object(&["a"]),
            );
            let index = number(t);
            expr(
                t,
                TypedExprKind::IndexAccess { receiver, index },
                Type::Number,
            )
        }),
        "an element's index is not of the kind its receiver reads"
    );
    // A value after an effect is of its type (INT-020).
    assert_eq!(
        defect_of(|t| {
            let effect = number(t);
            let ty = Type::NumberLiteral(submilli_front_end::types::LiteralF64(1.0));
            let result = expr(t, TypedExprKind::Number(1.0), Type::Number);
            expr(t, TypedExprKind::EffectThen { effect, result }, ty)
        }),
        "a value after an effect is not of its type, and no `false` of a `typeof` test"
    );
    // A field origin of the literal's field's type and optionality.
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let mut origin = field_origin("a", Source::Literal(one));
            origin.optional = true;
            literal(t, vec![Of::Value(one)], vec![origin], object(&["a"]))
        }),
        "an object literal's fields are not its type's fields"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let mut origin = field_origin("a", Source::Literal(one));
            origin.ty = Type::String;
            literal(t, vec![Of::Value(one)], vec![origin], object(&["a"]))
        }),
        "an object literal's fields are not its type's fields"
    );
    // A literal of a computed key is of an object type.
    assert_eq!(
        defect_of(|t| {
            let (key, one) = (string(t), number(t));
            literal(
                t,
                vec![Of::Computed { key, value: one }],
                Vec::new(),
                Type::Number,
            )
        }),
        "an object literal is of no object type"
    );
    // `ToString` of a key, its property name (INT-019).
    assert_eq!(defect_of(|t| intrinsic(t, Intrinsic::ToString, 1)), "valid");
    for params in [0, 2] {
        assert_eq!(
            defect_of(|t| intrinsic(t, Intrinsic::ToString, params)),
            "a call's arguments do not match its parameters"
        );
    }
    // An array is the packed rest arguments: the last argument of a call
    // into the global scope.
    let logged = |t: &mut TypedAst, array: ExprId| {
        let receiver = console(t);
        log(t, receiver, vec![array])
    };
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let array = expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: vec![TypedArrayElement::Value(one)],
                    element_ty: Type::Number,
                },
                Type::Array(Box::new(Type::Unknown)),
            );
            logged(t, array)
        }),
        "an array literal is no array of its elements' type"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let array = expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: vec![TypedArrayElement::Spread(one)],
                    element_ty: Type::Unknown,
                },
                Type::Array(Box::new(Type::Unknown)),
            );
            logged(t, array)
        }),
        "a packed rest argument holds a spread"
    );
    let parse_int = |t: &mut TypedAst, args: Vec<ExprId>| {
        expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args,
                type_predicate: None,
            },
            Type::Number,
        )
    };
    // Exactly where the callee packs them: an array is no argument of a
    // function that packs none, and a method that packs takes one.
    assert_eq!(
        defect_of(|t| {
            let text = string(t);
            let array = rest_array(t, Vec::new());
            t.record_authored_arguments(span(), vec![TypedArrayElement::Value(text)]);
            parse_int(t, vec![text, array])
        }),
        "an array literal is no packed rest argument of a call"
    );
    // A function whose last parameter defaults to `[]` takes the array a
    // call that leaves it out splices, and no other (INT-037).
    let listed = |t: &mut TypedAst, args: Vec<ExprId>| {
        expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("listed"),
                args,
                type_predicate: None,
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_of(|t| {
            let array = rest_array(t, Vec::new());
            t.record_authored_arguments(span(), Vec::new());
            listed(t, vec![array])
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let array = rest_array(t, Vec::new());
            let other = number(t);
            t.record_authored_arguments(span(), vec![TypedArrayElement::Value(other)]);
            listed(t, vec![array])
        }),
        "an array literal is no packed rest argument of a call"
    );
    assert_eq!(
        defect_of(|t| {
            let array = rest_array(t, Vec::new());
            listed(t, vec![array])
        }),
        "valid"
    );
    // An array literal the call's author wrote is an argument like any
    // (INT-019), one with a spread too: no packed rest argument.
    assert_eq!(
        defect_of(|t| {
            let text = string(t);
            let array = rest_array(t, Vec::new());
            parse_int(t, vec![text, array])
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let text = string(t);
            let one = number(t);
            let array = expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: vec![TypedArrayElement::Spread(one)],
                    element_ty: Type::Unknown,
                },
                Type::Array(Box::new(Type::Unknown)),
            );
            t.record_authored_arguments(
                span(),
                vec![
                    TypedArrayElement::Value(text),
                    TypedArrayElement::Value(array),
                ],
            );
            parse_int(t, vec![text, array])
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            let one = number(t);
            log(t, receiver, vec![one])
        }),
        "a call does not pack its rest arguments"
    );
    // The packed arguments are the last argument.
    let mut packing = externals();
    packing.functions.insert(
        prelude("pack"),
        [super::validate::Arity {
            params: 2,
            packs_rest: true,
            type_arguments: 0,
            predicate: false,
            defaults_to_array: false,
        }]
        .into(),
    );
    let pack = |t: &mut TypedAst, first_is_array: bool| {
        let first = if first_is_array {
            rest_array(t, Vec::new())
        } else {
            number(t)
        };
        let rest = rest_array(t, Vec::new());
        t.record_authored_arguments(span(), vec![TypedArrayElement::Value(first)]);
        expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("pack"),
                args: vec![first, rest],
                type_predicate: None,
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_with(&generic_tree(|t| pack(t, false)), &packing),
        "valid"
    );
    // A first argument that is an array literal of the script's.
    assert_eq!(
        defect_with(&generic_tree(|t| pack(t, true)), &packing),
        "valid"
    );
    // Two declarations of one name are told apart by what they take.
    let mut twins = externals();
    twins
        .functions
        .entry(prelude("parseInt"))
        .or_default()
        .insert(super::validate::Arity {
            params: 1,
            packs_rest: true,
            type_arguments: 0,
            predicate: false,
            defaults_to_array: false,
        });
    for (args, defect) in [
        (2, "valid"),
        (1, "a call does not pack its rest arguments"),
        (3, "a call's arguments do not match its parameters"),
    ] {
        let typed_ast = generic_tree(|t| {
            let args = (0..args).map(|_| number(t)).collect();
            parse_int(t, args)
        });
        assert_eq!(defect_with(&typed_ast, &twins), defect, "{args}");
    }
    let typed_ast = generic_tree(|t| {
        let array = rest_array(t, Vec::new());
        t.record_authored_arguments(span(), Vec::new());
        parse_int(t, vec![array])
    });
    assert_eq!(defect_with(&typed_ast, &twins), "valid");
    for build in [
        // A statement's expression.
        (|t: &mut TypedAst| rest_array(t, Vec::new())) as fn(&mut TypedAst) -> ExprId,
        // An argument before the last.
        |t| {
            let array = rest_array(t, Vec::new());
            let radix = number(t);
            expr(
                t,
                TypedExprKind::Call {
                    mangled: prelude("parseInt"),
                    args: vec![array, radix],
                    type_predicate: None,
                },
                Type::Number,
            )
        },
        // The last argument of a call of a function of the tree.
        |t| {
            let array = rest_array(t, Vec::new());
            expr(
                t,
                TypedExprKind::GenericCall {
                    mangled: name("f"),
                    type_args: vec![Type::Number],
                    args: vec![GenericArgument {
                        expr: array,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate: None,
                },
                Type::Number,
            )
        },
        // The last argument of an intrinsic.
        |t| {
            let array = rest_array(t, Vec::new());
            expr(
                t,
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::JsonParse,
                    args: vec![array],
                },
                Type::Unknown,
            )
        },
        // An operand.
        |t| {
            let array = rest_array(t, Vec::new());
            expr(
                t,
                TypedExprKind::Unary {
                    op: submilli_front_end::UnOp::Neg,
                    operand: array,
                },
                Type::Number,
            )
        },
    ] {
        // An array literal of the script's (INT-019): a value like any.
        assert_eq!(defect_of(build), "valid");
    }
    // The last argument of a plain call of a function of the tree: an
    // array literal of the script's (INT-019).
    assert_eq!(
        defect_with(
            &tree(|t| {
                let array = rest_array(t, Vec::new());
                let call = expr(
                    t,
                    TypedExprKind::Call {
                        mangled: name("f"),
                        args: vec![array],
                        type_predicate: None,
                    },
                    Type::Number,
                );
                vec![stmt(t, TypedStmtKind::Expr(call))]
            }),
            &externals()
        ),
        "valid"
    );
    // The nodes the lowering makes itself are in their places only: a
    // view is the receiver of a member, `null` and `undefined` a spliced
    // argument of a call into the global scope.
    let received = |t: &mut TypedAst, receiver: ExprId| {
        expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface: prelude("String"),
                name: ident("length"),
            },
            Type::Number,
        )
    };
    let passed = |t: &mut TypedAst, argument: ExprId| {
        let text = string(t);
        expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args: vec![text, argument],
                type_predicate: None,
            },
            Type::Number,
        )
    };
    let view = |t: &mut TypedAst| {
        let value = generic_value(t);
        expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty: refined(),
                check: None,
            },
            refined(),
        )
    };
    assert_eq!(defect_of(view), "a cast that is no receiver's view");
    assert_eq!(
        defect_of(|t| {
            let cast = view(t);
            passed(t, cast)
        }),
        "a cast that is no receiver's view"
    );
    for kind in [TypedExprKind::Null, TypedExprKind::Undefined] {
        let ty = match kind {
            TypedExprKind::Null => Type::Null,
            _ => Type::Undefined,
        };
        // `null` and `undefined` are values a script writes anywhere
        // (INT-005).
        assert_eq!(defect_of(|t| expr(t, kind.clone(), ty.clone())), "valid");
        assert_eq!(
            defect_of(|t| {
                let value = expr(t, kind.clone(), ty.clone());
                received(t, value)
            }),
            "valid"
        );
    }
    // A cast is a view through a bound: no check, a refinement, its type.
    let cast = |t: &mut TypedAst, target_ty: Type, check: Option<Box<Type>>, ty: Type| {
        let value = generic_value(t);
        let cast = expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            },
            ty,
        );
        received(t, cast)
    };
    assert_eq!(defect_of(|t| cast(t, refined(), None, refined())), "valid");
    for (target, check, ty) in [
        (refined(), Some(Box::new(Type::String)), refined()),
        (Type::String, None, Type::String),
        (refined(), None, Type::String),
    ] {
        assert_eq!(
            defect_of(|t| cast(t, target, check, ty)),
            "a cast that is no view through a bound"
        );
    }
    // `null` and `undefined` are of their own types.
    for (kind, ty, defect) in [
        (TypedExprKind::Null, Type::Null, "valid"),
        (TypedExprKind::Undefined, Type::Undefined, "valid"),
        (
            TypedExprKind::Null,
            Type::Number,
            "`null` or `undefined` is not of its own type",
        ),
        (
            TypedExprKind::Undefined,
            Type::Number,
            "`null` or `undefined` is not of its own type",
        ),
    ] {
        assert_eq!(
            defect_of(|t| {
                let value = expr(t, kind, ty);
                passed(t, value)
            }),
            defect
        );
    }
    // The view is of a value of a type parameter: no other type has a
    // bound to refine it by.
    let of_number = Type::Refined {
        original: Box::new(Type::Number),
        ty: Box::new(Type::String),
    };
    assert_eq!(
        defect_of(|t| {
            let value = number(t);
            let cast = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: of_number.clone(),
                    check: None,
                },
                of_number.clone(),
            );
            received(t, cast)
        }),
        "a cast that is no view through a bound"
    );
    // The view refines its value's own type.
    assert_eq!(
        defect_of(|t| {
            let value = number(t);
            let cast = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: refined(),
                    check: None,
                },
                refined(),
            );
            received(t, cast)
        }),
        "a cast that is no view through a bound"
    );
    // The contract's optional chain is no node the lowering produces: a
    // chain is its held values and tests (`chains`, INT-062).
    assert_eq!(
        defect_of(|t| {
            let base = generic_value(t);
            expr(
                t,
                TypedExprKind::OptionalChain {
                    base,
                    parts: vec![submilli_front_end::typed_ast::TypedChainPart::Constraint {
                        result_ty: refined(),
                        span: span(),
                    }],
                },
                refined(),
            )
        }),
        "an expression of a kind the lowering does not produce"
    );
    // Every expression's type has its runtime test and its shape.
    assert_eq!(
        defect_of(|t| bare_expr(t, TypedExprKind::Undefined, Type::Undefined)),
        "an expression's type has no runtime test"
    );
    assert_eq!(
        defect_of(|t| {
            t.runtime_type_tests.insert(
                Type::Array(Box::new(Type::Number)),
                FieldNarrowingTest::Representation,
            );
            bare_expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: Vec::new(),
                    element_ty: Type::Number,
                },
                Type::Array(Box::new(Type::Number)),
            )
        }),
        "an expression's type has no shape"
    );
    // So has the structural type of a global, of a parameter, of a
    // result and of a local declaration (INT-005).
    let numbers = || Type::Array(Box::new(Type::Number));
    let shaped = |change: fn(&mut TypedAst, Type)| {
        let no_shape = {
            let mut typed_ast = generic_tree(number);
            change(&mut typed_ast, numbers());
            defect_with(&typed_ast, &externals())
        };
        let with_shape = {
            let mut typed_ast = generic_tree(number);
            change(&mut typed_ast, numbers());
            typed_ast
                .shapes
                .extend(submilli_front_end::Shape::from_type(&numbers()));
            defect_with(&typed_ast, &externals())
        };
        (no_shape, with_shape)
    };
    let no_shape = "a declaration's type has no shape".to_string();
    for change in [
        (|t: &mut TypedAst, ty| t.globals[0].ty = ty) as fn(&mut TypedAst, Type),
        |t, ty| t.functions[0].params[0].ty = ty,
        |t, ty| t.functions[0].return_type = ty,
    ] {
        assert_eq!(shaped(change), (no_shape.clone(), "valid".to_string()));
    }
    let local = |with_shape: bool| {
        let mut typed_ast = tree(|t| {
            let value = bare_expr(t, TypedExprKind::Undefined, Type::Undefined);
            t.runtime_type_tests
                .insert(Type::Undefined, FieldNarrowingTest::Representation);
            vec![stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("xs"),
                    ty: Type::Union(vec![Type::Number, Type::Undefined]),
                    value,
                    doc: None,
                },
            )]
        });
        if with_shape {
            typed_ast
                .shapes
                .extend(submilli_front_end::Shape::from_type(&Type::Union(vec![
                    Type::Number,
                    Type::Undefined,
                ])));
        }
        defect_with(&typed_ast, &externals())
    };
    assert_eq!((local(false), local(true)), (no_shape, "valid".to_string()));
    // A call's authored arguments are expressions of the tree.
    let mut typed_ast = generic_tree(number);
    typed_ast.record_authored_arguments(span(), vec![TypedArrayElement::Value(ExprId(0))]);
    assert_eq!(defect_with(&typed_ast, &externals()), "valid");
    // They are kept under the span of an expression of the tree.
    let mut elsewhere = generic_tree(number);
    elsewhere.record_authored_arguments(
        Span::new(FileId(0), 5, 9).unwrap(),
        vec![TypedArrayElement::Value(ExprId(0))],
    );
    assert_eq!(
        defect_with(&elsewhere, &externals()),
        "authored arguments are kept under the span of no expression of the tree"
    );
    let unreached = ExprId(typed_ast.exprs_len().try_into().unwrap());
    typed_ast.record_authored_arguments(span(), vec![TypedArrayElement::Value(unreached)]);
    assert_eq!(
        defect_with(&typed_ast, &externals()),
        "an authored argument is no expression of the tree"
    );
    // The children of the new kinds are walked: a node of two parents.
    for build in [
        (|t: &mut TypedAst, one: ExprId| {
            let args = rest_array(t, vec![one]);
            log(t, one, vec![args])
        }) as fn(&mut TypedAst, ExprId) -> ExprId,
        |t, one| {
            let receiver = console(t);
            let args = rest_array(t, vec![one, one]);
            log(t, receiver, vec![args])
        },
        |t, one| {
            let access = expr(
                t,
                TypedExprKind::InterfacePropertyAccess {
                    receiver: one,
                    iface: prelude("String"),
                    name: ident("length"),
                },
                Type::Number,
            );
            expr(
                t,
                TypedExprKind::Binary {
                    op: submilli_front_end::BinOp::Add,
                    lhs: access,
                    rhs: one,
                },
                Type::Number,
            )
        },
    ] {
        assert_eq!(
            defect_of(|t| {
                let one = number(t);
                build(t, one)
            }),
            "a node has two parents"
        );
    }
}

#[test]
fn each_defect_of_a_literal_built_by_name_is_found() {
    // An object literal of no object type (INT-032): the literal built by
    // name, of the type `{}`, with a spread and no fields, viewed as its
    // own type by a cast with no check, wherever it is.
    use submilli_front_end::typed_ast::{
        TypedObjectFieldOrigin, TypedObjectFieldSource as Source, TypedObjectMember as Of,
    };
    let empty = Type::Object {
        fields: std::collections::BTreeMap::new(),
        index: None,
        more_indexes: Vec::new(),
    };
    let of_a = Type::Object {
        fields: std::collections::BTreeMap::from([(
            "a".to_string(),
            submilli_front_end::ObjectField::required(Type::Number),
        )]),
        index: None,
        more_indexes: Vec::new(),
    };
    let of_b = Type::Object {
        fields: std::collections::BTreeMap::from([(
            "b".to_string(),
            submilli_front_end::ObjectField::required(Type::Number),
        )]),
        index: None,
        more_indexes: Vec::new(),
    };
    let union = Type::union(vec![of_a.clone(), of_b]);
    let signature = |key: Type| submilli_front_end::IndexSignature {
        string_keyof_includes_number: false,
        key: Box::new(key),
        value: Box::new(Type::Number),
        readonly: false,
    };
    let indexed = Type::Object {
        fields: std::collections::BTreeMap::new(),
        index: Some(signature(Type::String)),
        more_indexes: Vec::new(),
    };
    let more_indexed = Type::Object {
        fields: std::collections::BTreeMap::new(),
        index: None,
        more_indexes: vec![signature(Type::Number)],
    };
    // The parts of a view: the literal's members, fields and type, and
    // the cast's target, check and type.
    struct View {
        spread: bool,
        field: bool,
        literal_ty: Type,
        target: Type,
        check: Option<Box<Type>>,
        ty: Type,
    }
    let view = |parts: View| {
        move |t: &mut TypedAst| {
            let key = expr(t, TypedExprKind::String("z".to_string()), Type::String);
            let one = number(t);
            let mut members = vec![Of::Computed { key, value: one }];
            if parts.spread {
                let source = expr(t, TypedExprKind::Undefined, Type::Undefined);
                members.push(Of::Spread {
                    source,
                    by_name: false,
                });
            }
            let fields = if parts.field {
                vec![TypedObjectFieldOrigin {
                    name: ident("z"),
                    source: Source::Literal(one),
                    optional: false,
                    ty: Type::Number,
                }]
            } else {
                Vec::new()
            };
            let value = expr(
                t,
                TypedExprKind::ObjectLiteral { members, fields },
                parts.literal_ty,
            );
            expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: parts.target,
                    check: parts.check,
                },
                parts.ty,
            )
        }
    };
    let valid = || View {
        spread: true,
        field: false,
        literal_ty: empty.clone(),
        target: union.clone(),
        check: None,
        ty: union.clone(),
    };
    assert_eq!(defect_of(view(valid())), "valid");
    // Of a type parameter, `{ ...t, z: 1 }`'s `T & { z: number }` or `T`.
    assert_eq!(
        defect_of(view(View {
            target: Type::TypeVar("T".to_string()),
            ty: Type::TypeVar("T".to_string()),
            ..valid()
        })),
        "valid"
    );
    const DEFECT: &str = "a cast that is no view of a literal built by name";
    for (defect, parts) in [
        (
            "with a check",
            View {
                check: Some(Box::new(union.clone())),
                ..valid()
            },
        ),
        (
            "to another type than its own",
            View {
                target: Type::TypeVar("T".to_string()),
                ..valid()
            },
        ),
        (
            "to an object type, which a literal is of itself",
            View {
                target: of_a.clone(),
                ty: of_a.clone(),
                ..valid()
            },
        ),
        (
            "of a literal of a type that names fields",
            View {
                literal_ty: of_a,
                ..valid()
            },
        ),
        (
            "of a literal of a type with an index signature",
            View {
                literal_ty: indexed,
                ..valid()
            },
        ),
        (
            "of a literal of a type with more index signatures",
            View {
                literal_ty: more_indexed,
                ..valid()
            },
        ),
        (
            "of a literal with fields",
            View {
                field: true,
                ..valid()
            },
        ),
        (
            "of a literal with no spread",
            View {
                spread: false,
                ..valid()
            },
        ),
    ] {
        assert_eq!(defect_of(view(parts)), DEFECT, "{defect}");
    }
}

#[test]
fn a_refusal_prints_a_type_once() {
    // A refusal names a type by the checker's text, which costs the
    // type's size to print though it is shortened (5.5 s for 20,000
    // refused reads of a declaration's union of 60,000 members): printed
    // once per type, not at each refused use.
    let source = format!(
        "function f(this: string): number {{\n  return 0;\n}}\n{}",
        "[f];\n".repeat(200)
    );
    let (lowered, work) = lowered_with_externals(&source, &[]);
    let refusals = lowered.unwrap().unwrap_err();
    // (The declaration's `this` parameter, which O-60 rejects, and each
    // read.)
    assert_eq!(refusals.len(), 201, "{refusals:#?}");
    assert_eq!(
        refusals
            .iter()
            .filter(|refusal| refusal
                .message
                .contains("the type `((this: string) => number)[]`"))
            .count(),
        200,
        "{refusals:#?}"
    );
    assert_eq!(work.printed_types, 1);
}

#[test]
fn a_members_owner_is_looked_up_once_per_declaration() {
    // A member is found through the interface that declares it, by the
    // interface's name, which is as long as its author made it: looked
    // up once per interface, however many of its members a script reads,
    // lowered or refused (a method read as a value). (Looked up for each
    // member, 200,000 members of an interface of a 2 MB name took 12.6 s
    // in the lowering, where they take 0.15 s.)
    let lookups = |source: &str| {
        let (_, work) = lowered_with_externals(source, &[kit()]);
        work.entry_lookups
    };
    let import = "import * as kit from \"@acme/kit\";\n";
    // The value `tool`, and the interface that declares `tag`.
    let one = lookups(&format!("{import}kit.tool.tag;\n"));
    assert_eq!(one, 2);
    assert_eq!(
        lookups(&format!(
            "{import}kit.tool.tag;\nkit.tool.run(1);\nkit.tool.run;\nkit.tool.tag;\n"
        )),
        one
    );
    // Another value of another interface is two more.
    assert_eq!(
        lookups(&format!("{import}kit.tool.tag;\nkit.host.tag;\n")),
        4
    );
}

/// `count` statements, the `i`th made by `statement`.
fn statements(count: usize, statement: impl Fn(usize) -> String) -> String {
    (0..count).map(statement).collect()
}

#[test]
fn a_symbols_declarations_are_walked_once_for_all_its_instantiations() {
    // The checker makes a symbol of its own for a member of each
    // instantiation of a generic type (`g<1>().a`, `g<2>().a`), each with
    // the declarations of the member it instantiates: one list, shared.
    // What the list stands for is kept by the list, so a name that many
    // declarations merge into costs them once, not once per
    // instantiation. (Kept by symbol, 150,000 reads of a member of
    // 20,000 declarations took 14.7 s in the lowering, where
    // they take 0.1 s.)
    let merged = "interface I<T> { a: T; m(): T; }\n".repeat(3);
    let header = format!("{merged}function g<T>(): I<T> {{ return g<T>(); }}\n");
    let walked = |uses: &str| {
        let (lowered, work) = lowered_with_externals(&format!("{header}{uses}"), &[]);
        let refusals = lowered.unwrap().err().map_or(0, |refusals| refusals.len());
        (work.listed_declarations, refusals)
    };
    // The interface's type is the script's own (`declarations`): no list
    // is walked for it. A read asks whether the member is a value of the
    // global scope and whether it is a member of one of its interfaces:
    // its three declarations, twice.
    let (none, declared) = walked("");
    assert_eq!(none, 0);
    let (one, _) = walked("g<0>().a;\n");
    assert_eq!(one, none + 6);
    // (A read of a member of the refused merged interface is no new
    // error: the receiver's type is the declaration's, whose error is the
    // root.)
    assert_eq!(
        walked(&statements(40, |i| format!("g<{i}>().a;\n"))),
        (one, declared)
    );
    // A call asks the same of the method, and is no new error either
    // (INT-030: a member no interface of the global scope declares is
    // called as the receiver's, whose type is the refused declaration's).
    assert_eq!(
        walked(&statements(40, |i| format!("g<{i}>().m();\n"))),
        (one, declared)
    );
    // A symbol of one declaration has no list to walk.
    let single = "interface J<T> { a: T; }\nfunction h<T>(): J<T> { return h<T>(); }\n";
    let (lowered, work) = lowered_with_externals(
        &format!("{single}{}", statements(40, |i| format!("h<{i}>().a;\n"))),
        &[],
    );
    // The interface is the script's own, and its member a field of the
    // value (INT-016).
    assert!(lowered.unwrap().is_ok());
    assert_eq!(work.listed_declarations, 0);
}

#[test]
fn a_declarations_entry_is_looked_up_once_for_all_the_symbols_made_of_it() {
    // A property of a mapped type is a symbol of its own for each
    // instantiation of the type (`R<typeof kit, 1>`, `R<typeof kit, 2>`),
    // with the declaration of the property it maps. That declaration's
    // entry is found by its path, the names of the namespaces around it,
    // each as long as its author made it: looked up once per
    // declaration, not once per symbol. (Looked up for each, 200,000
    // reads through a namespace of a 900,000-byte name took 5.6 s in the
    // lowering, where they take 0.09 s.)
    let header = "import * as kit from \"@acme/kit\";\ntype R<T, U> = { [K in keyof T]: [T[K], U] };\nfunction g<U>(): R<typeof kit, U> { return g<U>(); }\n";
    let lookups = |uses: &str| {
        let (lowered, work) = lowered_with_externals(&format!("{header}{uses}"), &[kit()]);
        let refusals = lowered.unwrap().err().map_or(0, |refusals| refusals.len());
        (work.entry_lookups, refusals)
    };
    // `g`'s own signature is the mapped type over `typeof kit` (CD-004):
    // lowering it looks up its two members' entries (`named`, `limit`)
    // once each. A read of a member looks its declaration up once more,
    // whatever the number of reads and instantiations.
    let (none, declared) = lookups("");
    assert_eq!(none, 2);
    let (one, _) = lookups("g<0>().named;\n");
    assert_eq!(one, none + 1);
    assert_eq!(
        lookups(&statements(40, |i| format!("g<{i}>().named;\n"))),
        (one, declared + 40)
    );
    // Another declaration is another lookup.
    assert_eq!(
        lookups(&statements(40, |i| format!(
            "g<{i}>().named;\ng<{i}>().limit;\n"
        ))),
        (one + 1, declared + 80)
    );
}

#[test]
fn an_interfaces_test_is_built_once_per_reference() {
    // An interface's runtime test is built for each reference the tree's
    // types hold: each instantiation of a generic interface (`Box<1>`,
    // `Box<2>`) is another reference, and the same one met again builds
    // nothing.
    let mut package = kit();
    let mut generic = package.types["Tool"].clone();
    generic.name = "Box".to_string();
    generic.mangled_name = kit_name("Box");
    if let submilli_front_end::TypeKind::Interface { generics, .. } = &mut generic.kind {
        *generics = GenericParameters::unconstrained(vec!["T".to_string()]);
    }
    package.types.insert("Box".to_string(), generic);
    let import = "import * as kit from \"@acme/kit\";\nfunction f<T>(): void {}\n";
    let work = |statements: &str| {
        let (lowered, work) =
            lowered_with_externals(&format!("{import}{statements}"), &[package.clone()]);
        let refusals = lowered.unwrap().err().map_or(0, |refusals| refusals.len());
        (work.interface_tests_built, refusals)
    };
    assert_eq!(
        work("f<kit.Box<1>>();\nf<kit.Box<1>>();\nf<kit.Box<2>>();\n"),
        (2, 0)
    );
    // The interface's own type is asked once, however often it is used.
    assert_eq!(
        work("kit.tool.tag;\nkit.tool.tag;\nkit.tool.run(1);\n"),
        (1, 0)
    );
}

#[test]
fn the_lowering_tells_the_validator_how_each_property_is_read() {
    // A getter, a constant and a field are three sets.
    let source = "import { stat } from \"submilli:fs\";\nconst n = \"a\".length;\nconst e = Number.EPSILON;\nconst s = stat(\"f\").size;\n";
    let (lowered, _) = lowered_with_externals(source, &[]);
    let (_, externals) = lowered.unwrap().unwrap();
    assert_eq!(
        externals.properties.iter().collect::<Vec<_>>(),
        [&(prelude("String"), "length".to_string())]
    );
    assert_eq!(
        externals.constants.iter().collect::<Vec<_>>(),
        [&(prelude("NumberConstructor"), "EPSILON".to_string())]
    );
    assert_eq!(externals.fields.iter().collect::<Vec<_>>(), ["size"]);
}

// ----------------------------------------------------------------------
// A caller's package (INT-014)
// ----------------------------------------------------------------------

const KIT: &str = "@acme/kit";

fn kit_name(text: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol(KIT, text)
}

fn kit_value(
    text: &str,
    mangled_name: MangledName,
    kind: submilli_front_end::ValueKind,
) -> (String, submilli_front_end::ValueSymbol) {
    (
        text.to_string(),
        submilli_front_end::ValueSymbol {
            name: text.to_string(),
            mangled_name,
            declaration_span: Span::at(FileId(0)),
            kind,
            type_only: false,
        },
    )
}

fn kit_function(
    params: Vec<submilli_front_end::Param>,
    ret: Type,
) -> submilli_front_end::ValueKind {
    submilli_front_end::ValueKind::Function {
        overloads: Vec::new(),
        generics: GenericParameters::default(),
        params,
        ret,
        type_predicate: None,
        doc: None,
    }
}

fn kit_const(ty: Type) -> submilli_front_end::ValueKind {
    submilli_front_end::ValueKind::Const { ty, doc: None }
}

/// A method of no parameter that returns `ret`.
fn returning(ret: Type) -> submilli_front_end::MethodSig {
    submilli_front_end::MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    }
}

/// An interface `text` of `@acme/kit` with a method `run(n: number):
/// number` and a property `tag` of type `tag`, dispatched as `dispatch`
/// says, and a reference to it.
fn kit_interface(
    text: &str,
    mangled_name: MangledName,
    tag: Type,
    dispatch: submilli_front_end::Dispatch,
) -> ((String, submilli_front_end::TypeSymbol), Type) {
    let run = submilli_front_end::MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: vec![submilli_front_end::Param::new("n", Type::Number)],
        ret: Type::Number,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let property = submilli_front_end::PropertySig {
        ty: tag,
        readonly: true,
        optional: false,
        intrinsic: false,
        doc: None,
    };
    let reference = Type::InterfaceRef {
        mangled: mangled_name.clone(),
        package: submilli_front_end::Package(KIT.to_string()),
        name: text.to_string(),
        args: Vec::new(),
    };
    let symbol = submilli_front_end::TypeSymbol {
        name: text.to_string(),
        mangled_name,
        declaration_span: Span::at(FileId(0)),
        kind: submilli_front_end::TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: [("run".to_string(), run)].into(),
            properties: [("tag".to_string(), property)].into(),
            index: None,
            dispatch,
            doc: None,
        },
        type_only: false,
    };
    ((text.to_string(), symbol), reference)
}

/// `@acme/kit`: two interfaces, `Tool` (dispatched through a vtable) and
/// `Host`, a constant of each (`tool`, `host`), a function `named` and a
/// constant `limit`.
fn kit() -> submilli_front_end::PackageDeclaration {
    use submilli_front_end::Dispatch;
    let mut declaration = submilli_front_end::PackageDeclaration::with_package(KIT);
    let (tool, tool_ref) = kit_interface("Tool", kit_name("Tool"), Type::Number, Dispatch::VTable);
    let (host, host_ref) = kit_interface("Host", kit_name("Host"), Type::Number, Dispatch::Direct);
    declaration.types.extend([tool, host]);
    declaration.values.extend([
        kit_value(
            "named",
            kit_name("named"),
            kit_function(Vec::new(), Type::Number),
        ),
        kit_value("limit", kit_name("limit"), kit_const(Type::Number)),
        kit_value("tool", kit_name("tool"), kit_const(tool_ref)),
        kit_value("host", kit_name("host"), kit_const(host_ref)),
    ]);
    declaration
}

#[test]
fn the_candidates_of_a_carrier_come_from_the_members_a_test_holds() {
    // A generic method is a member of an interface's runtime test, of its
    // generic function type (upstream's `method_value_type`, INT-049), and
    // the types its parameters hold are candidates, as upstream's
    // `runtime_carrier_candidates` collects them from every member.
    let asked = |fields: usize| {
        let mut package = kit();
        let mut seq = package.types["Tool"].clone();
        seq.name = "Seq".to_string();
        seq.mangled_name = kit_name("Seq");
        let mut at = returning(Type::Unknown);
        at.params = vec![submilli_front_end::Param::new("index", Type::Number)];
        let mut generic = returning(Type::Number);
        generic.optional = true;
        generic.generics = GenericParameters::unconstrained(vec!["U".to_string()]);
        generic.params = vec![submilli_front_end::Param::new(
            "x",
            Type::Object {
                more_indexes: Vec::new(),
                fields: (0..fields)
                    .map(|index| {
                        (
                            format!("f{index}"),
                            submilli_front_end::ObjectField {
                                ty: Type::NumberLiteral(submilli_front_end::types::LiteralF64(
                                    f64::from(u32::try_from(index).unwrap()),
                                )),
                                optional: false,
                                readonly: false,
                                method: false,
                            },
                        )
                    })
                    .collect(),
                index: None,
            },
        )];
        if let submilli_front_end::TypeKind::Interface {
            generics,
            methods,
            properties,
            ..
        } = &mut seq.kind
        {
            *generics = GenericParameters::unconstrained(vec!["T".to_string()]);
            *methods = [("at".to_string(), at), ("g".to_string(), generic)].into();
            properties.clear();
        }
        package.types.insert("Seq".to_string(), seq);
        let source =
            "import * as kit from \"@acme/kit\";\nfunction f(x: kit.Seq<0>): void {\n  x;\n}\n";
        let (lowered, work) = lowered_with_externals(source, &[package]);
        assert!(lowered.unwrap().is_ok());
        work.relations_asked
    };
    // Each literal type the parameter holds is one candidate more, tried
    // once: linear in what the members hold.
    let few = asked(1);
    assert!(few > 0);
    assert_eq!(asked(500) - few, 499);
    assert_eq!(asked(1000) - few, 999);
}

/// `@acme/chain`: `links` classes, each with a guarded field of the next
/// (one level of the runtime tests a class: the guard's target is
/// recorded at the class's level), the last one's of an interface of no
/// member at an object type of one field nested `deep` times; and a
/// constant `first` of the first class.
fn guarded_chain(links: usize, deep: usize) -> submilli_front_end::PackageDeclaration {
    use submilli_front_end::typed_ast::{FieldNarrowingCheck, FieldNarrowingTest};
    use submilli_front_end::{Dispatch, FieldSig, Package, TypeKind, TypeSymbol, Visibility};
    const CHAIN: &str = "@acme/chain";
    let name = |text: &str| submilli_front_end::mangle::package_symbol(CHAIN, text);
    let symbol = |text: &str, kind: TypeKind| {
        (
            text.to_string(),
            TypeSymbol {
                name: text.to_string(),
                mangled_name: name(text),
                declaration_span: Span::at(FileId(0)),
                kind,
                type_only: false,
            },
        )
    };
    let class_ref = |text: &str| Type::ClassRef {
        mangled: name(text),
        package: Package(CHAIN.to_string()),
        name: text.to_string(),
        args: Vec::new(),
    };
    let mut deepest = Type::Number;
    for _ in 0..deep {
        deepest = Type::Object {
            more_indexes: Vec::new(),
            fields: [(
                "a".to_string(),
                submilli_front_end::ObjectField {
                    ty: deepest,
                    optional: false,
                    readonly: false,
                    method: false,
                },
            )]
            .into(),
            index: None,
        };
    }
    let last = Type::InterfaceRef {
        mangled: name("Phantom"),
        package: Package(CHAIN.to_string()),
        name: "Phantom".to_string(),
        args: vec![deepest],
    };
    let mut declaration = submilli_front_end::PackageDeclaration::with_package(CHAIN);
    for index in 0..links {
        let next = if index.saturating_add(1) < links {
            class_ref(&format!("Link{}", index.saturating_add(1)))
        } else {
            last.clone()
        };
        declaration.types.extend([symbol(
            &format!("Link{index}"),
            TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::default(),
                fields: [(
                    "next".to_string(),
                    FieldSig {
                        private_name: false,
                        ty: next,
                        visibility: Visibility::Public,
                        readonly: false,
                        optional: false,
                        method: false,
                        over_prototype: false,
                        abstract_property: false,
                        inherited_from: None,
                        doc: None,
                    },
                )]
                .into(),
                narrowing_checks: [(
                    "next".to_string(),
                    FieldNarrowingCheck {
                        declaration: None,
                        test: FieldNarrowingTest::NonNull,
                        minimal_test_target: None,
                        message: "m".to_string(),
                    },
                )]
                .into(),
                methods: std::collections::BTreeMap::new(),
                method_visibility: std::collections::BTreeMap::new(),
                accessors: Vec::new(),
                constructor: Vec::new(),
                constructor_visibility: Visibility::Public,
                statics: std::collections::BTreeMap::new(),
                static_visibility: std::collections::BTreeMap::new(),
                static_fields: std::collections::BTreeMap::new(),
                extends: None,
                implements: Vec::new(),
                doc: None,
                static_accessors: Vec::new(),
            },
        )]);
    }
    declaration.types.extend([symbol(
        "Phantom",
        TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::unconstrained(vec!["T".to_string()]),
            methods: std::collections::BTreeMap::new(),
            properties: std::collections::BTreeMap::new(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        },
    )]);
    declaration.values.insert(
        "first".to_string(),
        submilli_front_end::ValueSymbol {
            name: "first".to_string(),
            mangled_name: name("first"),
            declaration_span: Span::at(FileId(0)),
            kind: kit_const(class_ref("Link0")),
            type_only: false,
        },
    );
    declaration
}

#[test]
fn the_recursions_at_their_bounds_fit_the_documented_stack() {
    // The API's documented stack is 16 MiB (the compile thread still has
    // more, D-043). The lowering's recursions at their bounds: an
    // expression as tall as the typed tree allows (1,020 nested calls),
    // and the runtime tests of its innermost value's type, which nest to
    // their bound through the heaviest level there is (1,020 classes,
    // each with a guarded field of the next), down to a type as deep as a
    // type may be (505 levels). The tests are built once the script is
    // lowered, not under the expression, so the two do not add up:
    // measured in a release build, this input needs between 7 and 8 MiB
    // (when the tests nested under the expression, at an earlier bound
    // of 2,048 levels, it needed 16.96 MiB).
    let script = |calls: usize| {
        let mut source = String::from("import * as chain from \"@acme/chain\";\nconst v = ");
        for _ in 0..calls {
            source.push_str("\"a\".replace(\"a\", ");
        }
        source.push_str("String(chain.first)");
        for _ in 0..calls {
            source.push(')');
        }
        source.push_str(";\n");
        source
    };
    let on_the_documented_stack = |source: String, links: usize| {
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || {
                let (lowered, _) = lowered_with_externals(&source, &[guarded_chain(links, 505)]);
                lowered
                    .map(|lowered| lowered.map(|(typed_ast, _)| typed_ast.runtime_type_tests.len()))
            })
            .unwrap()
            .join()
            .unwrap()
    };
    let tests = on_the_documented_stack(script(1_020), 1_020)
        .unwrap()
        .unwrap();
    assert!(tests > 1_020, "{tests}");
    // A chain past the bound is a limit, not a deeper recursion.
    let failure = on_the_documented_stack(script(1_020), 1_100).unwrap_err();
    assert!(
        failure.contains("runtime type tests nest deeper than the compiler limit of 1024 levels"),
        "{failure}"
    );
}

#[test]
fn an_enum_members_read_names_a_member_of_that_value_of_its_enum() {
    use submilli_front_end::Package;
    use submilli_front_end::typed_ast::{
        TypedNumberEnumDecl, TypedNumberEnumMember, TypedStringEnumDecl, TypedStringEnumMember,
        TypedTypeDecl,
    };
    use submilli_front_end::types::{EnumValue, LiteralF64};
    let color = Type::number_enum(Package::user(), "Color", name("Color"));
    let dir = Type::string_enum(Package::user(), "Dir", name("Dir"));
    let read = |enum_mangled: MangledName, variant: &str, value: f64, ty: Type| {
        let variant = ident(variant);
        move |t: &mut TypedAst| {
            t.types.push(TypedTypeDecl::NumberEnum(TypedNumberEnumDecl {
                name: ident("Color"),
                members: vec![TypedNumberEnumMember {
                    name: ident("Green"),
                    value: 5.0,
                    doc: None,
                }],
                doc: None,
            }));
            expr(
                t,
                TypedExprKind::NumberEnumMember {
                    enum_mangled,
                    variant,
                    value,
                },
                ty,
            )
        }
    };
    assert_eq!(
        defect_of(read(name("Color"), "Green", 5.0, color.clone())),
        "valid"
    );
    assert_eq!(
        defect_of(read(name("Color"), "Green", 6.0, color.clone())),
        "an enum member's read names no member of that value"
    );
    assert_eq!(
        defect_of(read(name("Color"), "Red", 5.0, color.clone())),
        "an enum member's read names no member of that value"
    );
    assert_eq!(
        defect_of(read(name("Other"), "Green", 5.0, color)),
        "an enum member's read is not of its enum's type"
    );
    assert_eq!(
        defect_of(read(name("Color"), "Green", 5.0, Type::Number)),
        "an enum member's read is not of an enum's type"
    );
    // A string enum's member.
    let string_read = |value: &str| {
        let value = value.to_string();
        let dir = dir.clone();
        move |t: &mut TypedAst| {
            t.types.push(TypedTypeDecl::StringEnum(TypedStringEnumDecl {
                name: ident("Dir"),
                members: vec![TypedStringEnumMember {
                    name: ident("Up"),
                    value: "U".to_string(),
                    doc: None,
                }],
                doc: None,
            }));
            expr(
                t,
                TypedExprKind::StringEnumMember {
                    enum_mangled: name("Dir"),
                    variant: ident("Up"),
                    value,
                },
                dir,
            )
        }
    };
    assert_eq!(defect_of(string_read("U")), "valid");
    assert_eq!(
        defect_of(string_read("D")),
        "an enum member's read names no member of that value"
    );
    // A member of the global scope's enum is one the lowering read.
    let kit = submilli_front_end::mangle::package_symbol("@acme/kit", "Level");
    let level = Type::number_enum(Package("@acme/kit".to_string()), "Level", kit.clone());
    let global_read = |t: &mut TypedAst| {
        expr(
            t,
            TypedExprKind::NumberEnumMember {
                enum_mangled: kit.clone(),
                variant: ident("High"),
                value: 5.0,
            },
            level.clone(),
        )
    };
    assert_eq!(
        defect_of(global_read),
        "an enum member's read names no member of that value"
    );
    let mut externals = externals();
    externals.enum_members.insert(
        (kit.clone(), "High".to_string()),
        EnumValue::Number(LiteralF64(5.0)),
    );
    assert_eq!(defect_with(&generic_tree(global_read), &externals), "valid");
}

#[test]
fn a_type_of_the_trees_package_that_the_tree_does_not_declare_is_found() {
    use submilli_front_end::Package;
    use submilli_front_end::typed_ast::{TypedTypeAliasDecl, TypedTypeDecl};
    let reference = Type::alias_ref(Package::user(), "Tree", name("Tree"), Vec::new());
    let undeclared = |t: &mut TypedAst| expr(t, TypedExprKind::Number(1.0), reference.clone());
    assert_eq!(
        defect_of(undeclared),
        "a type names a type of the tree's package it does not declare"
    );
    let declared = |t: &mut TypedAst| {
        t.types.push(TypedTypeDecl::Alias(TypedTypeAliasDecl {
            name: ident("Tree"),
            generics: GenericParameters::default(),
            ty: Type::Number,
            doc: None,
        }));
        expr(t, TypedExprKind::Number(1.0), reference.clone())
    };
    assert_eq!(defect_of(declared), "valid");
    // An interface's base too (CD-005).
    let base = |t: &mut TypedAst| {
        t.types.push(TypedTypeDecl::Interface(
            submilli_front_end::typed_ast::TypedInterfaceDecl {
                property_names: Default::default(),
                index: None,
                more_indexes: Vec::new(),
                name: ident("Leaf"),
                generics: GenericParameters::default(),
                extends: vec![reference.clone()],
                members: Vec::new(),
                doc: None,
            },
        ));
        expr(t, TypedExprKind::Number(1.0), Type::Number)
    };
    assert_eq!(
        defect_of(base),
        "a type names a type of the tree's package it does not declare"
    );
    // A type of another package is the global scope's.
    let kit = Type::alias_ref(
        Package("@acme/kit".to_string()),
        "Tree",
        submilli_front_end::mangle::package_symbol("@acme/kit", "Tree"),
        Vec::new(),
    );
    assert_eq!(
        defect_of(|t| expr(t, TypedExprKind::Number(1.0), kit.clone())),
        "valid"
    );
}

#[test]
fn a_type_parameter_outside_its_function_is_found() {
    let of_t = |t: &mut TypedAst| {
        let value = expr(
            t,
            TypedExprKind::Number(1.0),
            Type::TypeVar("T".to_string()),
        );
        vec![stmt(t, TypedStmtKind::Expr(value))]
    };
    // `f` has no type parameter.
    assert_eq!(
        defect(&tree(of_t)),
        "a type names a type parameter outside its scope"
    );
    // A generic `f<T>`.
    let mut generic = tree(of_t);
    generic.functions[0].generics.names.push("T".to_string());
    assert_eq!(defect(&generic), "valid");
    // Its local's type too.
    let local = |t: &mut TypedAst| {
        let one = number(t);
        t.shapes.push(
            submilli_front_end::Shape::from_type(&Type::Array(Box::new(Type::TypeVar(
                "U".to_string(),
            ))))
            .unwrap(),
        );
        vec![stmt(
            t,
            TypedStmtKind::Let {
                name: ident("x"),
                ty: Type::Array(Box::new(Type::TypeVar("U".to_string()))),
                value: one,
                boxed: false,
                doc: None,
            },
        )]
    };
    assert_eq!(
        defect(&tree(local)),
        "a type names a type parameter outside its scope"
    );
    // A parameter's, a return's and a global's type too (round 5).
    let foreign = Type::Array(Box::new(Type::TypeVar("U".to_string())));
    let with_shape = |place: fn(&mut TypedAst, Type)| {
        let mut typed_ast = tree(|_| Vec::new());
        typed_ast
            .shapes
            .push(submilli_front_end::Shape::from_type(&foreign).unwrap());
        place(&mut typed_ast, foreign.clone());
        typed_ast
    };
    let places: [fn(&mut TypedAst, Type); 3] = [
        |t, ty| t.functions[0].params[0].ty = ty,
        |t, ty| t.functions[0].return_type = ty,
        |t, ty| t.globals[0].ty = ty,
    ];
    for place in places {
        assert_eq!(
            defect(&with_shape(place)),
            "a type names a type parameter outside its scope"
        );
    }
    // A generic `f<U>`'s parameter names its own.
    let mut generic = with_shape(places[0]);
    generic.functions[0].generics.names.push("U".to_string());
    assert_eq!(defect(&generic), "valid");
}

#[test]
fn a_reference_of_another_arity_and_a_declarations_foreign_parameter_are_found() {
    use submilli_front_end::Package;
    use submilli_front_end::typed_ast::{TypedTypeAliasDecl, TypedTypeDecl};
    let declare = |t: &mut TypedAst, generics: Vec<&str>, ty: Type| {
        t.types.push(TypedTypeDecl::Alias(TypedTypeAliasDecl {
            name: ident("Box"),
            generics: GenericParameters::unconstrained(
                generics.into_iter().map(str::to_string).collect(),
            ),
            ty,
            doc: None,
        }));
    };
    let reference = |args: Vec<Type>| Type::alias_ref(Package::user(), "Box", name("Box"), args);
    // `Box<T>` named with no argument.
    let missing = |t: &mut TypedAst| {
        declare(t, vec!["T"], Type::TypeVar("T".to_string()));
        expr(t, TypedExprKind::Number(1.0), reference(Vec::new()))
    };
    assert_eq!(
        defect_of(missing),
        "a type names a declaration of the tree with another count of type arguments than its type parameters"
    );
    let right = |t: &mut TypedAst| {
        declare(t, vec!["T"], Type::TypeVar("T".to_string()));
        expr(t, TypedExprKind::Number(1.0), reference(vec![Type::Number]))
    };
    assert_eq!(defect_of(right), "valid");
    // A body that names a parameter not its own.
    let foreign = |t: &mut TypedAst| {
        declare(t, Vec::new(), Type::TypeVar("U".to_string()));
        expr(t, TypedExprKind::Number(1.0), reference(Vec::new()))
    };
    assert_eq!(
        defect_of(foreign),
        "a declaration names a type parameter that is not its own"
    );
}

#[test]
fn a_bound_type_variable_names_nothing_outside_its_type() {
    // A mapped type's key is bound in its bound, `as` clause and template, and a
    // conditional type's `infer` names in its `extends` type and true
    // branch (CD-004): there they name no type parameter; anywhere else
    // they are type parameters out of scope.
    let mapped = |template: Type| Type::Mapped {
        key: "K".to_string(),
        constraint: Box::new(Type::KeyOf(Box::new(Type::TypeVar("T".to_string())))),
        name: None,
        template: Box::new(template),
        optional: submilli_front_end::types::MappedModifier::Keep,
        readonly: submilli_front_end::types::MappedModifier::Keep,
    };
    let conditional = |check: Type, true_ty: Type, false_ty: Type| Type::Conditional {
        infer_constraints: Vec::new(),
        check: Box::new(check),
        extends: Box::new(Type::Array(Box::new(Type::TypeVar("U".to_string())))),
        infers: vec!["U".to_string()],
        true_ty: Box::new(true_ty),
        false_ty: Box::new(false_ty),
    };
    let var = |name: &str| Type::TypeVar(name.to_string());
    let of = |ty: Type| defect_of(move |t| expr(t, TypedExprKind::Number(1.0), ty));
    assert_eq!(
        of(mapped(Type::indexed_access(var("T"), var("K")))),
        "valid"
    );
    assert_eq!(of(conditional(var("T"), var("U"), Type::Never)), "valid");
    // The key's bound may name the key, which TypeScript accepts: `{ [K in
    // keyof K]: K }` (HRD-001).
    let bound_by_itself = Type::Mapped {
        key: "K".to_string(),
        constraint: Box::new(Type::KeyOf(Box::new(var("K")))),
        name: None,
        template: Box::new(var("K")),
        optional: submilli_front_end::types::MappedModifier::Keep,
        readonly: submilli_front_end::types::MappedModifier::Keep,
    };
    assert_eq!(of(bound_by_itself), "valid");
    // The key or the name outside the type that binds it, a conditional's
    // check or false branch.
    for outside in [
        Type::Union(vec![mapped(var("K")), var("K")]),
        conditional(var("U"), var("U"), Type::Never),
        conditional(var("T"), var("U"), var("U")),
        // A name no binder around it binds, inside a binder.
        mapped(var("Z")),
        conditional(var("T"), var("Z"), Type::Never),
    ] {
        assert_eq!(
            of(outside.clone()),
            "a type names a type parameter outside its scope",
            "{outside}"
        );
    }
    // A type seen inside a binder is no proof for a place outside one.
    assert_eq!(
        of(Type::Union(vec![
            mapped(Type::Array(Box::new(var("K")))),
            Type::Array(Box::new(var("K")))
        ])),
        "a type names a type parameter outside its scope"
    );
}

#[test]
fn an_inherited_methods_type_parameter_is_named_apart_from_the_interfaces() {
    // `B<U>` inherits `A`'s `m<U>`: in `B`'s entry the method's own `U` is
    // `U_1`, as the parameter of `B` keeps `U`; `A`'s own entry keeps `U`
    // whichever is built first (the renamed signature is lowered with
    // memos of its own).
    for source in [
        "interface A {\n  m<U>(x: U): U;\n}\ninterface B<U> extends A {\n  b: U;\n}\nfunction f(a: A, b: B<number>): void {}\n",
        "interface B<U> extends A {\n  b: U;\n}\ninterface A {\n  m<U>(x: U): U;\n}\nfunction f(b: B<number>, a: A): void {}\n",
    ] {
        let (lowered, work) = lowered_with_externals(source, &[]);
        assert!(lowered.unwrap().is_ok(), "{source}");
        let method = |name: &str| {
            let entry = work
                .entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("no entry {name}"));
            let submilli_front_end::TypeKind::Interface { methods, .. } = &entry.kind else {
                panic!("{entry:?}");
            };
            let m = &methods["m"];
            (
                m.generics.names.clone(),
                m.params[0].ty.clone(),
                m.ret.clone(),
            )
        };
        let u = |name: &str| Type::TypeVar(name.to_string());
        assert_eq!(
            method("A"),
            (vec!["U".to_string()], u("U"), u("U")),
            "{source}"
        );
        assert_eq!(
            method("B"),
            (vec!["U_1".to_string()], u("U_1"), u("U_1")),
            "{source}"
        );
    }
}

#[test]
fn an_inherited_methods_optional_and_rest_parameters_are_as_declared() {
    // An optional parameter is written without the `undefined` the
    // checker adds, and a rest parameter is the base's array.
    let source = "interface A {\n  m(x?: number, ...more: string[]): void;\n}\ninterface B extends A {}\nfunction f(b: B): void {}\n";
    let (lowered, work) = lowered_with_externals(source, &[]);
    assert!(lowered.unwrap().is_ok());
    let entry = work.entries.iter().find(|entry| entry.name == "B").unwrap();
    let submilli_front_end::TypeKind::Interface { methods, .. } = &entry.kind else {
        panic!("{entry:?}");
    };
    let params: Vec<(bool, bool, Type)> = methods["m"]
        .params
        .iter()
        .map(|param| (param.optional, param.rest, param.ty.clone()))
        .collect();
    assert_eq!(
        params,
        [
            (true, false, Type::Number),
            (false, true, Type::Array(Box::new(Type::String)))
        ]
    );
}

#[test]
fn an_inherited_methods_new_name_is_none_the_script_writes() {
    // `A<T>`'s `m<U>` binds `U_1` in a mapped type: `B<U>`'s rename of
    // the method's `U` is no `U_1`, which would be captured by the key.
    let source = "interface A<T> {\n  m<U>(x: { [U_1 in keyof T]: U }): U;\n}\ninterface B<U> extends A<U> {}\nfunction f(b: B<number>): void {}\n";
    let (lowered, work) = lowered_with_externals(source, &[]);
    assert!(lowered.unwrap().is_ok());
    let entry = work.entries.iter().find(|entry| entry.name == "B").unwrap();
    let submilli_front_end::TypeKind::Interface { methods, .. } = &entry.kind else {
        panic!("{entry:?}");
    };
    let m = &methods["m"];
    let [parameter] = m.generics.names.as_slice() else {
        panic!("{m:?}");
    };
    let Type::Mapped { key, template, .. } = &m.params[0].ty else {
        panic!("{m:?}");
    };
    assert_ne!(key, parameter);
    assert_eq!(**template, Type::TypeVar(parameter.clone()));
    assert_eq!(m.ret, Type::TypeVar(parameter.clone()));
}

#[test]
fn an_inherited_methods_conditional_names_its_renamed_parameter() {
    // `B<T>` inherits `m<T>(x: T): T extends string ? 1 : 2`: the check
    // type, which the checker reads as a distributed copy of the method's
    // `T`, is the renamed `T_1`, not `B`'s `T`.
    let source = "interface A {\n  m<T>(x: T): T extends string ? 1 : 2;\n}\ninterface B<T> extends A {\n  v: T;\n}\nfunction f(b: B<number>): void {}\n";
    let (lowered, work) = lowered_with_externals(source, &[]);
    assert!(lowered.unwrap().is_ok());
    let entry = work.entries.iter().find(|entry| entry.name == "B").unwrap();
    let submilli_front_end::TypeKind::Interface { methods, .. } = &entry.kind else {
        panic!("{entry:?}");
    };
    let m = &methods["m"];
    assert_eq!(m.generics.names, ["T_1"]);
    assert_eq!(m.params[0].ty, Type::TypeVar("T_1".to_string()));
    assert_eq!(m.ret.to_string(), "T_1 extends string ? 1 : 2");
}

#[test]
fn a_binder_inside_a_global_bases_method_avoids_its_type_parameters() {
    // The caller's `Base` declares `m<P>(x: Rec<keyof P, P>)`, whose alias
    // body `{ [P in K]: T }` binds `P` too: inherited by `X`, the mapped
    // key is written apart from the method's `P` (no script name holds
    // `P`, so only the inherited method's names tell it), and the
    // template's `P` stays the method's.
    use std::collections::BTreeMap;
    use submilli_front_end::types::MappedModifier;
    use submilli_front_end::{
        Dispatch, FileId, GenericParameters, MethodSig, Package, PackageDeclaration, Param, Span,
        TypeKind, TypeSymbol, mangle,
    };
    const KIT: &str = "@acme/kit";
    let variable = |name: &str| Type::TypeVar(name.to_string());
    let mut package = PackageDeclaration::with_package(KIT);
    let rec = TypeSymbol {
        name: "Rec".into(),
        mangled_name: mangle::package_symbol(KIT, "Rec"),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Alias {
            generics: GenericParameters::unconstrained(vec!["K".into(), "T".into()]),
            ty: Type::Mapped {
                key: "P".into(),
                constraint: Box::new(variable("K")),
                name: None,
                template: Box::new(variable("T")),
                optional: MappedModifier::Keep,
                readonly: MappedModifier::Keep,
            },
            doc: None,
        },
        type_only: false,
    };
    // `m<P, P_1>(x: Rec<keyof P, P_1>)`, whose key is written by neither
    // of its names (lowered first: no other binder holds `P_1` yet), and
    // `n<P>(x: Rec<keyof P, P>)`.
    let method = |generics: &[&str], value: &str| MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::unconstrained(
            generics.iter().map(|name| (*name).to_string()).collect(),
        ),
        params: vec![Param::new(
            "x",
            Type::alias_ref(
                Package(KIT.into()),
                "Rec",
                mangle::package_symbol(KIT, "Rec"),
                vec![Type::KeyOf(Box::new(variable("P"))), variable(value)],
            ),
        )],
        ret: Type::Void,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let base = TypeSymbol {
        name: "Base".into(),
        mangled_name: mangle::package_symbol(KIT, "Base"),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: BTreeMap::from([
                ("m".to_string(), method(&["P", "P_1"], "P_1")),
                ("n".to_string(), method(&["P"], "P")),
            ]),
            properties: BTreeMap::new(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    };
    package.types.insert("Rec".into(), rec);
    package.types.insert("Base".into(), base);
    let source = "import * as kit from \"@acme/kit\";\ninterface X extends kit.Base {}\nfunction f(x: X): X {\n  return x;\n}\n";
    let (lowered, work) = lowered_with_externals(source, &[package]);
    assert!(lowered.unwrap().is_ok());
    let entry = work.entries.iter().find(|entry| entry.name == "X").unwrap();
    let TypeKind::Interface { methods, .. } = &entry.kind else {
        panic!("{entry:?}");
    };
    for (name, value) in [("m", "P_1"), ("n", "P")] {
        let m = &methods[name];
        let Type::Alias { ty, .. } = &m.params[0].ty else {
            panic!("{m:?}");
        };
        let Type::Mapped { key, template, .. } = &**ty else {
            panic!("{m:?}");
        };
        assert!(!m.generics.names.contains(key), "{m:?}");
        assert_eq!(**template, Type::TypeVar(value.to_string()), "{m:?}");
    }
}

#[test]
fn an_infer_name_named_before_an_inherited_method_does_not_capture_its_parameter() {
    // The caller's `Pair<T, D> = T extends Array<infer U> ? [U, D] : D`
    // and `Base { n<U>(x: Pair<U, U>) }`: `W`, built before `X`, names the
    // `infer U` first (one type parameter for every instantiation), so
    // `X`'s inherited `n` writes its own `U` by another name, and the true
    // branch's second element stays the method's.
    use std::collections::BTreeMap;
    use submilli_front_end::types::TupleType;
    use submilli_front_end::{
        Dispatch, FileId, GenericParameters, MethodSig, Package, PackageDeclaration, Param, Span,
        TypeKind, TypeSymbol, mangle,
    };
    const KIT: &str = "@acme/kit";
    let variable = |name: &str| Type::TypeVar(name.to_string());
    let mut package = PackageDeclaration::with_package(KIT);
    let pair = TypeSymbol {
        name: "Pair".into(),
        mangled_name: mangle::package_symbol(KIT, "Pair"),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Alias {
            generics: GenericParameters::unconstrained(vec!["T".into(), "D".into()]),
            ty: Type::Conditional {
                infer_constraints: Vec::new(),
                check: Box::new(variable("T")),
                extends: Box::new(Type::Array(Box::new(variable("U")))),
                infers: vec!["U".into()],
                true_ty: Box::new(Type::Tuple(TupleType {
                    variadic: None,
                    elements: vec![variable("U"), variable("D")],
                    optional: 0,
                })),
                false_ty: Box::new(variable("D")),
            },
            doc: None,
        },
        type_only: false,
    };
    let n = MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::unconstrained(vec!["U".into()]),
        params: vec![Param::new(
            "x",
            Type::alias_ref(
                Package(KIT.into()),
                "Pair",
                mangle::package_symbol(KIT, "Pair"),
                vec![variable("U"), variable("U")],
            ),
        )],
        ret: Type::Void,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let base = TypeSymbol {
        name: "Base".into(),
        mangled_name: mangle::package_symbol(KIT, "Base"),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: BTreeMap::from([("n".to_string(), n)]),
            properties: BTreeMap::new(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    };
    package.types.insert("Pair".into(), pair);
    package.types.insert("Base".into(), base);
    for source in [
        "import * as kit from \"@acme/kit\";\ninterface W<Y> {\n  p: kit.Pair<Y, Y>;\n}\ninterface X extends kit.Base {}\nfunction f(x: X, w: W<number>): X {\n  return x;\n}\n",
        "import * as kit from \"@acme/kit\";\ninterface X extends kit.Base {}\ninterface W<Y> {\n  p: kit.Pair<Y, Y>;\n}\nfunction f(w: W<number>, x: X): X {\n  return x;\n}\n",
    ] {
        let (lowered, work) = lowered_with_externals(source, &[package.clone()]);
        assert!(lowered.unwrap().is_ok(), "{source}");
        let entry = work.entries.iter().find(|entry| entry.name == "X").unwrap();
        let TypeKind::Interface { methods, .. } = &entry.kind else {
            panic!("{entry:?}");
        };
        let n = &methods["n"];
        let [parameter] = n.generics.names.as_slice() else {
            panic!("{n:?}");
        };
        let Type::Alias { ty, .. } = &n.params[0].ty else {
            panic!("{n:?}");
        };
        let Type::Conditional {
            check,
            infers,
            true_ty,
            ..
        } = &**ty
        else {
            panic!("{n:?}");
        };
        assert!(!infers.contains(parameter), "{source}\n{n:?}");
        assert_eq!(**check, Type::TypeVar(parameter.clone()), "{source}");
        let Type::Tuple(tuple) = &**true_ty else {
            panic!("{n:?}");
        };
        assert_eq!(
            tuple.elements.get(1),
            Some(&Type::TypeVar(parameter.clone())),
            "{source}\n{n:?}"
        );
    }
}

#[test]
fn a_call_signature_and_a_method_of_its_name_are_two_members() {
    // SUB-1524: what a tree names outside itself keys an interface's call
    // signature apart from a method named `@call` (upstream's `MemberKey`).
    use super::validate::{Arity, MethodKey};
    let call = |member: Member| {
        move |t: &mut TypedAst| {
            let receiver = console(t);
            expr(
                t,
                TypedExprKind::MethodCall {
                    private_name: None,
                    receiver,
                    iface: prelude("Console"),
                    member,
                    args: Vec::new(),
                    type_predicate: None,
                },
                Type::Void,
            )
        }
    };
    let span = ident("console").span;
    let taking_none = || {
        [Arity {
            params: 0,
            packs_rest: false,
            type_arguments: 0,
            predicate: false,
            defaults_to_array: false,
        }]
        .into()
    };
    let mut through_signature = externals();
    through_signature
        .methods
        .insert((prelude("Console"), MethodKey::Call), taking_none());
    let mut through_method = externals();
    through_method.methods.insert(
        (prelude("Console"), MethodKey::Named("@call".to_string())),
        taking_none(),
    );
    let defect =
        |externals: &Externals, member: Member| defect_with(&generic_tree(call(member)), externals);
    assert_eq!(
        defect(&through_signature, Member::CallSignature(span)),
        "valid"
    );
    assert_eq!(
        defect(&through_method, Member::Named(ident("@call"))),
        "valid"
    );
    for (externals, member) in [
        (&through_signature, Member::Named(ident("@call"))),
        (&through_method, Member::CallSignature(span)),
        (&through_signature, Member::ConstructSignature(span)),
    ] {
        assert_eq!(
            defect(externals, member),
            "a method call names no method of the global scope"
        );
    }
}

/// `<U>(x: U) => U`, a generic function type of one type parameter named
/// `name`.
fn generic_identity(name: &str) -> Type {
    Type::Function {
        generics: GenericParameters::unconstrained(vec![name.to_string()]),
        params: vec![Type::TypeVar(name.to_string())],
        optional: 0,
        ret: Box::new(Type::TypeVar(name.to_string())),
        predicate: None,
        has_rest: false,
    }
}

#[test]
fn a_closure_calls_type_arguments_are_one_per_type_parameter_of_its_callee() {
    // A value of a plain function type is called with no type arguments,
    // one of a generic function type with one per type parameter, in
    // scope (INT-038).
    let call = |callee_ty: Type, type_args: Vec<Type>| {
        move |t: &mut TypedAst| {
            let callee = expr(
                t,
                TypedExprKind::FunctionRef {
                    mangled: name("f"),
                    name: ident("f"),
                },
                callee_ty,
            );
            let argument = number(t);
            expr(
                t,
                TypedExprKind::CallClosure {
                    callee,
                    receiver: None,
                    args: vec![argument],
                    type_args,
                },
                Type::Number,
            )
        }
    };
    let count =
        "a closure call has another count of type arguments than its callee's type parameters";
    assert_eq!(defect_of_value(call(function_type(1), Vec::new())), "valid");
    assert_eq!(
        defect_of_value(call(function_type(1), vec![Type::Number])),
        count
    );
    assert_eq!(
        defect_of_value(call(generic_identity("U"), vec![Type::Number])),
        "valid"
    );
    assert_eq!(
        defect_of_value(call(generic_identity("U"), Vec::new())),
        count
    );
    assert_eq!(
        defect_of_value(call(
            generic_identity("U"),
            vec![Type::Number, Type::String]
        )),
        count
    );
    assert_eq!(
        defect_of_value(call(
            generic_identity("U"),
            vec![Type::TypeVar("U".to_string())]
        )),
        "a type names a type parameter outside its scope"
    );
}

#[test]
fn an_instantiation_is_of_a_generic_function_to_a_plain_function_type() {
    // `InstantiateFunction` (INT-038): of a value of a generic function
    // type, at one type argument per type parameter, typed as a plain
    // function type.
    let instantiate = |value_ty: Type, type_args: Vec<Type>, ty: Type| {
        move |t: &mut TypedAst| {
            let value = expr(
                t,
                TypedExprKind::FunctionRef {
                    mangled: name("f"),
                    name: ident("f"),
                },
                value_ty,
            );
            expr(
                t,
                TypedExprKind::InstantiateFunction { value, type_args },
                ty,
            )
        }
    };
    let message = "an instantiation is not of a generic function to a plain function type";
    assert_eq!(
        defect_of_value(instantiate(
            generic_identity("U"),
            vec![Type::Number],
            function_type(1)
        )),
        "valid"
    );
    for (value_ty, type_args, ty) in [
        (function_type(1), Vec::new(), function_type(1)),
        (generic_identity("U"), Vec::new(), function_type(1)),
        (
            generic_identity("U"),
            vec![Type::Number, Type::Number],
            function_type(1),
        ),
        (
            generic_identity("U"),
            vec![Type::Number],
            generic_identity("V"),
        ),
        (generic_identity("U"), vec![Type::Number], Type::Number),
    ] {
        assert_eq!(
            defect_of_value(instantiate(value_ty, type_args, ty)),
            message
        );
    }
    assert_eq!(
        defect_of_value(|t| {
            let value = number(t);
            expr(
                t,
                TypedExprKind::InstantiateFunction {
                    value,
                    type_args: vec![Type::Number],
                },
                function_type(1),
            )
        }),
        "an instantiation's value is no function"
    );
}

#[test]
fn a_generic_function_type_is_valid_wherever_it_is_and_binds_its_own_names() {
    // The lowering writes a function type of its own type parameters
    // (SUB-2137) wherever it is (INT-038, INT-049): a global's, an
    // expression's, a runtime test's array element, a test's call
    // signature; one that names a type parameter outside it is a defect.
    let generic = generic_identity("U");
    let mut typed_ast = tree(|_| Vec::new());
    assert_eq!(defect(&typed_ast), "valid");
    let mut of_value = typed_ast.clone();
    of_value.globals[0].ty = generic.clone();
    of_value
        .runtime_type_tests
        .insert(generic.clone(), FieldNarrowingTest::Shape(generic.clone()));
    assert_eq!(defect(&of_value), "valid");
    let mut outside = typed_ast.clone();
    outside.globals[0].ty = Type::Function {
        generics: GenericParameters::unconstrained(vec!["U".to_string()]),
        params: vec![Type::TypeVar("U".to_string())],
        optional: 0,
        ret: Box::new(Type::TypeVar("V".to_string())),
        predicate: None,
        has_rest: false,
    };
    assert_eq!(
        defect(&outside),
        "a type names a type parameter outside its scope"
    );
    let mut nested_outside = typed_ast.clone();
    let array_outside = Type::Array(Box::new(outside.globals[0].ty.clone()));
    nested_outside
        .shapes
        .extend(submilli_front_end::Shape::from_type(&array_outside));
    nested_outside.globals[0].ty = array_outside;
    assert_eq!(
        defect(&nested_outside),
        "a type names a type parameter outside its scope"
    );
    typed_ast.runtime_type_tests.insert(
        Type::Array(Box::new(generic.clone())),
        FieldNarrowingTest::Shape(Type::Array(Box::new(generic.clone()))),
    );
    assert_eq!(defect(&typed_ast), "valid");
    let interface = Type::interface_ref(
        submilli_front_end::Package::prelude(),
        "Console",
        prelude("Console"),
        Vec::new(),
    );
    let test = |call: Option<Type>| {
        FieldNarrowingTest::Interface(submilli_front_end::InterfaceNarrowingTest {
            index: None,
            more_indexes: Vec::new(),
            members: std::collections::BTreeMap::new(),
            methods: std::collections::BTreeSet::new(),
            call,
            non_shape_carriers: std::collections::BTreeSet::new(),
            shape_allowed: true,
            nullable: false,
            undefined: false,
        })
    };
    typed_ast
        .runtime_type_tests
        .insert(interface.clone(), test(Some(function_type(1))));
    assert_eq!(defect(&typed_ast), "valid");
    typed_ast
        .runtime_type_tests
        .insert(interface, test(Some(generic)));
    assert_eq!(defect(&typed_ast), "valid");
}

#[test]
fn an_interfaces_signatures_name_only_declared_types_and_their_parameters() {
    // A call or construct signature of an interface of the tree (SUB-1524)
    // names a type of the tree's package that the tree declares, and no type
    // parameter but the interface's and its own.
    use submilli_front_end::Package;
    use submilli_front_end::typed_ast::{TypedInterfaceDecl, TypedInterfaceMember, TypedTypeDecl};
    let signature = |construct: bool, generics: &[&str], ret: Type| {
        let generics = GenericParameters::unconstrained(
            generics.iter().map(|name| (*name).to_string()).collect(),
        );
        let span = ident("I").span;
        if construct {
            TypedInterfaceMember::ConstructSignature {
                span,
                generics,
                params: Vec::new(),
                return_type: ret,
                doc: None,
            }
        } else {
            TypedInterfaceMember::CallSignature {
                span,
                generics,
                params: Vec::new(),
                return_type: ret,
                doc: None,
            }
        }
    };
    let with = |member: TypedInterfaceMember| {
        move |t: &mut TypedAst| {
            t.types.push(TypedTypeDecl::Interface(TypedInterfaceDecl {
                property_names: Default::default(),
                index: None,
                more_indexes: Vec::new(),
                name: ident("I"),
                generics: GenericParameters::unconstrained(vec!["A".to_string()]),
                extends: Vec::new(),
                members: vec![member],
                doc: None,
            }));
            expr(t, TypedExprKind::Number(1.0), Type::Number)
        }
    };
    let undeclared = Type::alias_ref(Package::user(), "Tree", name("Tree"), Vec::new());
    for construct in [false, true] {
        let var = |name: &str| Type::TypeVar(name.to_string());
        assert_eq!(
            defect_of_value(with(signature(construct, &["B"], var("A")))),
            "valid"
        );
        assert_eq!(
            defect_of_value(with(signature(construct, &["B"], var("B")))),
            "valid"
        );
        assert_eq!(
            defect_of_value(with(signature(construct, &[], undeclared.clone()))),
            "a type names a type of the tree's package it does not declare"
        );
        assert_eq!(
            defect_of_value(with(signature(construct, &[], var("C")))),
            "a declaration names a type parameter that is not its own"
        );
    }
}

/// An object type of one field `x` of `ty`.
fn object_of_x(ty: Type) -> Type {
    Type::Object {
        fields: [(
            "x".to_string(),
            submilli_front_end::ObjectField {
                ty,
                optional: false,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
        more_indexes: Vec::new(),
    }
}

#[test]
fn each_defect_of_a_narrowed_path_is_found() {
    // A narrowed read of a field (INT-030): its path is the reference its
    // source reads, step by step.
    let declared = Type::union(vec![Type::Number, Type::Null]);
    let narrowed_field = |t: &mut TypedAst, chain: Vec<PathElem>| {
        let receiver = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            object_of_x(declared.clone()),
        );
        let path = ReferencePath {
            root: BindingId::Local {
                name: "p".to_string(),
                decl_scope: ScopeId(1),
            },
            chain,
        };
        narrowed_read(
            t,
            NarrowedParts {
                path: path.clone(),
                source_kind: TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("x"),
                },
                inner_path: path,
                ..narrowed_parts()
            },
        )
    };
    assert_eq!(
        defect_of_value(|t| narrowed_field(t, vec![PathElem::Field("x".to_string())])),
        "valid"
    );
    let not_its_reference = "a narrowed read's path is not the reference its source reads";
    for chain in [
        vec![PathElem::Field("y".to_string())],
        vec![
            PathElem::Field("x".to_string()),
            PathElem::Field("x".to_string()),
        ],
        vec![PathElem::Key(
            BindingId::Local {
                name: "k".to_string(),
                decl_scope: ScopeId(1),
            },
            submilli_front_end::narrowing::KeyKind::Property,
        )],
        Vec::new(),
    ] {
        assert_eq!(
            defect_of_value(|t| narrowed_field(t, chain.clone())),
            not_its_reference,
            "{chain:?}"
        );
    }
}

#[test]
fn each_defect_of_a_narrowed_path_through_a_run_time_key_is_found() {
    // A narrowed element through the forms of INT-031: an index held by
    // its name (`#key_n`), and an element of a dispatch by its held key
    // (`#argument_n`); the path's step is the key's.
    let array = Type::Array(Box::new(Type::union(vec![Type::Number, Type::Null])));
    let p = BindingId::Local {
        name: "p".to_string(),
        decl_scope: ScopeId(1),
    };
    let local = |t: &mut TypedAst, name: &str, ty: Type| {
        expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident(name),
                boxed: false,
            },
            ty,
        )
    };
    let declare = |t: &mut TypedAst, name: &str, ty: Type, value: ExprId| {
        stmt(
            t,
            TypedStmtKind::Const {
                name: ident(name),
                ty,
                value,
                doc: None,
            },
        )
    };
    // `p[p]`'s index: `{ const #key_0 = p; ToString(+#key_0) === #key_0 ?
    // +#key_0 : NaN }`; or one whose result reads no held key.
    let by_name_of = |chain: Vec<PathElem>, held_number: bool| {
        let array = array.clone();
        let p = p.clone();
        move |t: &mut TypedAst| {
            let receiver = local(t, "p", array.clone());
            let key = local(t, "p", Type::String);
            let held = declare(t, "#key_0", Type::String, key);
            let result = if held_number {
                let cond = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
                let read = local(t, "#key_0", Type::String);
                let then_ = expr(
                    t,
                    TypedExprKind::Unary {
                        op: submilli_front_end::UnOp::Pos,
                        operand: read,
                    },
                    Type::Number,
                );
                let else_ = expr(t, TypedExprKind::Number(f64::NAN), Type::Number);
                expr(
                    t,
                    TypedExprKind::Ternary { cond, then_, else_ },
                    Type::Number,
                )
            } else {
                number(t)
            };
            let index = expr(
                t,
                TypedExprKind::Sequence {
                    stmts: vec![held],
                    result,
                },
                Type::Number,
            );
            let path = ReferencePath {
                root: p.clone(),
                chain: chain.clone(),
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::IndexAccess { receiver, index },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    let key_of = |binding: BindingId| {
        vec![PathElem::Key(
            binding,
            submilli_front_end::narrowing::KeyKind::Element,
        )]
    };
    let by_name = |chain: Vec<PathElem>| by_name_of(chain, true);
    assert_eq!(defect_of_value(by_name(key_of(p.clone()))), "valid");
    let not_its_reference = "a narrowed read's path is not the reference its source reads";
    assert_eq!(
        defect_of_value(by_name(key_of(BindingId::Global(name("g"))))),
        not_its_reference
    );
    // An index that reads no held key indexes by no key (review round 2).
    assert_eq!(
        defect_of_value(by_name_of(key_of(p.clone()), false)),
        not_its_reference
    );
    // A dispatch's element: `{ const #member_0 = p; const #argument_1 =
    // 0; } #member_0[#argument_1]`.
    let dispatched_of = |chain: Vec<PathElem>, by_held: bool| {
        let array = array.clone();
        let p = p.clone();
        move |t: &mut TypedAst| {
            let receiver = local(t, "p", array.clone());
            let held = declare(t, "#member_0", array.clone(), receiver);
            let key = number(t);
            let argument = declare(t, "#argument_1", Type::Number, key);
            let viewed = local(t, "#member_0", array.clone());
            let index = if by_held {
                local(t, "#argument_1", Type::Number)
            } else {
                number(t)
            };
            let element = expr(
                t,
                TypedExprKind::IndexAccess {
                    receiver: viewed,
                    index,
                },
                Type::union(vec![Type::Number, Type::Null]),
            );
            let path = ReferencePath {
                root: p.clone(),
                chain: chain.clone(),
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::Sequence {
                        stmts: vec![held, argument],
                        result: element,
                    },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    let index = |n: f64| {
        vec![PathElem::Index(
            submilli_front_end::narrowing::LiteralValue::Number(
                submilli_front_end::types::LiteralF64(n),
            ),
        )]
    };
    let dispatched = |chain: Vec<PathElem>| dispatched_of(chain, true);
    assert_eq!(defect_of_value(dispatched(index(1.0))), "valid");
    assert_eq!(defect_of_value(dispatched(index(2.0))), not_its_reference);
    // A branch that indexes by no held key (review round 2).
    assert_eq!(
        defect_of_value(dispatched_of(index(1.0), false)),
        not_its_reference
    );
}

#[test]
fn a_narrowed_path_over_a_narrowed_receiver_is_its_receivers_path_and_a_step() {
    // `p.x` read from a narrowed `p`: the receiver's path is the start of
    // the read's (INT-030).
    let declared = Type::union(vec![Type::Number, Type::Null]);
    let root = BindingId::Local {
        name: "p".to_string(),
        decl_scope: ScopeId(1),
    };
    let read = |receiver_root: BindingId| {
        let declared = declared.clone();
        let root = root.clone();
        move |t: &mut TypedAst| {
            let receiver = narrowed_read(
                t,
                NarrowedParts {
                    path: ReferencePath::root(receiver_root.clone()),
                    source_ty: Type::union(vec![object_of_x(declared.clone()), Type::Null]),
                    cast_info: cast_info_for(
                        Type::union(vec![object_of_x(declared.clone()), Type::Null]),
                        object_of_x(declared.clone()),
                    ),
                    inner_path: ReferencePath::root(receiver_root),
                    inner_ty: object_of_x(declared.clone()),
                    ty: object_of_x(declared.clone()),
                    source_kind: TypedExprKind::LocalRef {
                        ident: ident("p"),
                        boxed: false,
                    },
                    ..narrowed_parts()
                },
            );
            let path = ReferencePath {
                root,
                chain: vec![PathElem::Field("x".to_string())],
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::FieldAccess {
                        private_name: None,
                        receiver,
                        name: ident("x"),
                    },
                    source_ty: declared,
                    binding: ident("#narrow_1"),
                    inner_binding: ident("#narrow_1"),
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    assert_eq!(defect_of_value(read(root.clone())), "valid");
    assert_eq!(
        defect_of_value(read(BindingId::Local {
            name: "q".to_string(),
            decl_scope: ScopeId(1),
        })),
        "a narrowed read's path is not the reference its source reads"
    );
}

/// `Sequence { [const <name> = "a"], <result> }`, its result made by
/// `result` of the temporary's name.
fn held_sequence(
    t: &mut TypedAst,
    name_text: &str,
    held_ty: Type,
    result: impl FnOnce(&mut TypedAst, &str) -> ExprId,
) -> ExprId {
    let value = expr(t, TypedExprKind::String("a".to_string()), held_ty.clone());
    let held = stmt(
        t,
        TypedStmtKind::Const {
            name: ident(name_text),
            ty: held_ty,
            value,
            doc: None,
        },
    );
    let result = result(t, name_text);
    let ty = t.try_expr(result).unwrap().ty.clone();
    expr(
        t,
        TypedExprKind::Sequence {
            stmts: vec![held],
            result,
        },
        ty,
    )
}

#[test]
fn a_dispatched_element_at_a_constant_index_reads_the_path_its_step_names() {
    // An array's group of a dispatch by class reads its element at the
    // array index the path's step names (`dispatch`' `Reading::Element`,
    // I-467): `{ const #member_0 = p; [k;] } #member_0[0]`, the receiver
    // held alone or beside its key's effect, no key held to index by.
    let array = Type::Array(Box::new(Type::union(vec![Type::Number, Type::Null])));
    let p = BindingId::Local {
        name: "p".to_string(),
        decl_scope: ScopeId(1),
    };
    let local = |t: &mut TypedAst, name: &str, ty: Type| {
        expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident(name),
                boxed: false,
            },
            ty,
        )
    };
    // `effect`: none, the key's effect (`Expr`), or a key held
    // (`#argument_1`), which the element does not index by.
    let read = |at: f64, step: f64, effect: Option<bool>| {
        let array = array.clone();
        let p = p.clone();
        move |t: &mut TypedAst| {
            let receiver = local(t, "p", array.clone());
            let held = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#member_0"),
                    ty: array.clone(),
                    value: receiver,
                    doc: None,
                },
            );
            let mut stmts = vec![held];
            match effect {
                None => {}
                Some(false) => {
                    let key = number(t);
                    stmts.push(stmt(t, TypedStmtKind::Expr(key)));
                }
                Some(true) => {
                    let key = number(t);
                    stmts.push(stmt(
                        t,
                        TypedStmtKind::Const {
                            name: ident("#argument_1"),
                            ty: Type::Number,
                            value: key,
                            doc: None,
                        },
                    ));
                }
            }
            let viewed = local(t, "#member_0", array.clone());
            let index = expr(t, TypedExprKind::Number(at), Type::Number);
            let element = expr(
                t,
                TypedExprKind::IndexAccess {
                    receiver: viewed,
                    index,
                },
                Type::union(vec![Type::Number, Type::Null]),
            );
            let path = ReferencePath {
                root: p.clone(),
                chain: vec![PathElem::Index(
                    submilli_front_end::narrowing::LiteralValue::Number(
                        submilli_front_end::types::LiteralF64(step),
                    ),
                )],
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::Sequence {
                        stmts,
                        result: element,
                    },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    assert_eq!(defect_of_value(read(0.0, 0.0, None)), "valid");
    assert_eq!(defect_of_value(read(0.0, 0.0, Some(false))), "valid");
    let not_its_reference = "a narrowed read's path is not the reference its source reads";
    // Another index than the step's, or beside a held key.
    assert_eq!(defect_of_value(read(1.0, 0.0, None)), not_its_reference);
    assert_eq!(
        defect_of_value(read(0.0, 0.0, Some(true))),
        not_its_reference
    );
}

#[test]
fn a_refined_receiver_held_is_viewed_as_itself_by_its_one_group() {
    // A value of TypeScript's `this & Other` held by a pattern, which the
    // tree types as the class's instance refined by its part: the group of
    // every value views it as itself (I-476). As another refinement, no
    // view of the held receiver.
    let field = |name: &str| Type::Object {
        fields: std::collections::BTreeMap::from([(
            name.to_string(),
            submilli_front_end::ObjectField::required(Type::Number),
        )]),
        index: None,
        more_indexes: Vec::new(),
    };
    let refined = |name: &str| Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(field(name)),
    };
    let mut externals = externals();
    externals.fields.insert("t".to_string());
    let viewed = |target: Type| {
        let held_ty = refined("t");
        generic_tree(|t| {
            held_sequence(t, "#member_0", held_ty.clone(), |t, held| {
                let value = expr(
                    t,
                    TypedExprKind::LocalRef {
                        ident: ident(held),
                        boxed: false,
                    },
                    held_ty.clone(),
                );
                let receiver = expr(
                    t,
                    TypedExprKind::Cast {
                        value,
                        target_ty: target.clone(),
                        check: None,
                    },
                    target.clone(),
                );
                expr(
                    t,
                    TypedExprKind::FieldAccess {
                        private_name: None,
                        receiver,
                        name: ident("t"),
                    },
                    Type::Number,
                )
            })
        })
    };
    assert_eq!(defect_with(&viewed(refined("t")), &externals), "valid");
    assert_eq!(
        defect_with(
            &viewed(Type::Refined {
                original: Box::new(Type::TypeVar("T".to_string())),
                ty: Box::new(Type::Object {
                    fields: std::collections::BTreeMap::from([
                        (
                            "t".to_string(),
                            submilli_front_end::ObjectField::required(Type::Number),
                        ),
                        (
                            "u".to_string(),
                            submilli_front_end::ObjectField::required(Type::Number),
                        ),
                    ]),
                    index: None,
                    more_indexes: Vec::new(),
                }),
            }),
            &externals
        ),
        "a cast that is no view of a held receiver"
    );
}

#[test]
fn a_generic_rest_of_an_object_type_is_viewed_by_name_where_it_is_listed() {
    // The rest of a narrowed `this` the tree types as an object type: the
    // literal of `{}` built by name, viewed as that object type where the
    // lowering lists it (I-476); unlisted, the literal would be of its own
    // type.
    let of_t = Type::Object {
        fields: std::collections::BTreeMap::from([(
            "t".to_string(),
            submilli_front_end::ObjectField::required(Type::Number),
        )]),
        index: None,
        more_indexes: Vec::new(),
    };
    let literal = std::cell::Cell::new(None);
    let typed_ast = generic_tree(|t| {
        let source = expr(t, TypedExprKind::Undefined, Type::Undefined);
        let value = expr(
            t,
            TypedExprKind::ObjectLiteral {
                members: vec![submilli_front_end::typed_ast::TypedObjectMember::Spread {
                    source,
                    by_name: false,
                }],
                fields: Vec::new(),
            },
            Type::Object {
                fields: std::collections::BTreeMap::new(),
                index: None,
                more_indexes: Vec::new(),
            },
        );
        literal.set(Some(value));
        expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty: of_t.clone(),
                check: None,
            },
            of_t.clone(),
        )
    });
    let mut listed = externals();
    listed.generic_objects.insert(literal.get().unwrap());
    assert_eq!(defect_with(&typed_ast, &listed), "valid");
    assert_eq!(
        defect_with(&typed_ast, &externals()),
        "a cast that is no view of a literal built by name"
    );
}

#[test]
fn each_defect_of_a_dispatch_is_found() {
    // A dispatch's temporaries (INT-030): `Const`s of `#` names, read in
    // the sequence alone; a held receiver viewed with no check as a type
    // its union holds, or a primitive.
    let read = |t: &mut TypedAst, held: &str| {
        expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident(held),
                boxed: false,
            },
            Type::String,
        )
    };
    assert_eq!(
        defect_of_value(|t| held_sequence(t, "#member_0", Type::String, read)),
        "valid"
    );
    assert_eq!(
        defect_of_value(|t| held_sequence(t, "m", Type::String, read)),
        "a sequence declares no temporary"
    );
    // The temporary is out of scope after its sequence.
    assert_eq!(
        defect(&tree(|t| {
            let sequence = held_sequence(t, "#member_0", Type::String, read);
            let after = read(t, "#member_0");
            vec![
                stmt(t, TypedStmtKind::Expr(sequence)),
                stmt(t, TypedStmtKind::Expr(after)),
            ]
        })),
        "a local is used outside its scope"
    );
    // A sequence of a statement that is no declaration.
    assert_eq!(
        defect_of_value(|t| {
            let value = number(t);
            let effect = stmt(t, TypedStmtKind::Expr(value));
            let result = number(t);
            expr(
                t,
                TypedExprKind::Sequence {
                    stmts: vec![effect],
                    result,
                },
                Type::Number,
            )
        }),
        "a sequence declares no temporary"
    );
    // The view of a held receiver of `{ x: number } | boolean`.
    let object = object_of_x(Type::Number);
    let held_ty = Type::union(vec![object.clone(), Type::Boolean]);
    let viewed = |target: Type, check: Option<Box<Type>>| {
        let object = object.clone();
        move |t: &mut TypedAst, held: &str| {
            let value = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident(held),
                    boxed: false,
                },
                Type::union(vec![object, Type::Boolean]),
            );
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target.clone(),
                    check,
                },
                target,
            );
            expr(
                t,
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("x"),
                },
                Type::Number,
            )
        }
    };
    assert_eq!(
        defect_of_value(|t| held_sequence(
            t,
            "#member_0",
            held_ty.clone(),
            viewed(object.clone(), None)
        )),
        "valid"
    );
    for (target, check) in [
        (object.clone(), Some(Box::new(object.clone()))),
        (object_of_x(Type::String), None),
    ] {
        assert_eq!(
            defect_of_value(|t| held_sequence(
                t,
                "#member_0",
                held_ty.clone(),
                viewed(target.clone(), check.clone())
            )),
            "a cast that is no view of a held receiver",
            "{target:?}"
        );
    }
}

#[test]
fn each_defect_of_a_run_time_key_is_found() {
    // A key that is a name runs right after its held receiver, as a
    // statement of the hold (INT-031): after a held argument, or first,
    // it is no hold's.
    let held = |role: &'static str| {
        move |t: &mut TypedAst| {
            let value = expr(t, TypedExprKind::String("a".to_string()), Type::String);
            let declared = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident(role),
                    ty: Type::String,
                    value,
                    doc: None,
                },
            );
            let key = number(t);
            let run = stmt(t, TypedStmtKind::Expr(key));
            let result = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident(role),
                    boxed: false,
                },
                Type::String,
            );
            expr(
                t,
                TypedExprKind::Sequence {
                    stmts: vec![declared, run],
                    result,
                },
                Type::String,
            )
        }
    };
    assert_eq!(defect_of_value(held("#member_0")), "valid");
    // One key's statement only: a second is no hold's (review round 5).
    assert_eq!(
        defect_of_value(|t| {
            let value = expr(t, TypedExprKind::String("a".to_string()), Type::String);
            let declared = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#member_0"),
                    ty: Type::String,
                    value,
                    doc: None,
                },
            );
            let first = number(t);
            let first = stmt(t, TypedStmtKind::Expr(first));
            let second = number(t);
            let second = stmt(t, TypedStmtKind::Expr(second));
            let result = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#member_0"),
                    boxed: false,
                },
                Type::String,
            );
            expr(
                t,
                TypedExprKind::Sequence {
                    stmts: vec![declared, first, second],
                    result,
                },
                Type::String,
            )
        }),
        "a sequence declares no temporary"
    );
    assert_eq!(
        defect_of_value(held("#argument_0")),
        "a sequence declares no temporary"
    );
    // A key held by its name (`#key_n`) is a temporary of its sequence.
    assert_eq!(
        defect_of_value(held("#key_0")),
        "a sequence declares no temporary"
    );
    assert_eq!(
        defect_of_value(|t| held_sequence(t, "#key_0", Type::String, |t, name| {
            expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident(name),
                    boxed: false,
                },
                Type::String,
            )
        })),
        "valid"
    );
    // The view of an intersection's value as one of its parts (a `Cast`
    // with no check to the refinement of the intersection by the part),
    // and of no part.
    let array = Type::Array(Box::new(Type::Number));
    let extra = object_of_x(Type::Number);
    let both = Type::Intersection(vec![array.clone(), extra]);
    let view = |part: Type, check: Option<Box<Type>>| {
        let both = both.clone();
        move |t: &mut TypedAst| {
            let value = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                both.clone(),
            );
            let target = Type::Refined {
                original: Box::new(both.clone()),
                ty: Box::new(part.clone()),
            };
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target.clone(),
                    check: check.clone(),
                },
                target,
            );
            let index = number(t);
            expr(
                t,
                TypedExprKind::IndexAccess { receiver, index },
                Type::Number,
            )
        }
    };
    let with_intersection = |value: &dyn Fn(&mut TypedAst) -> ExprId| {
        let mut typed_ast = tree(|t| {
            let value = value(t);
            vec![stmt(t, TypedStmtKind::Expr(value))]
        });
        if let Some(function) = typed_ast.functions.first_mut() {
            if let Some(param) = function.params.first_mut() {
                param.ty = both.clone();
            }
        }
        defect(&typed_ast)
    };
    assert_eq!(with_intersection(&view(array.clone(), None)), "valid");
    for (part, check) in [
        (Type::Array(Box::new(Type::String)), None),
        (array.clone(), Some(Box::new(array))),
    ] {
        assert_eq!(
            with_intersection(&view(part.clone(), check.clone())),
            "a cast that is no view through a bound",
            "{part:?}"
        );
    }
}

#[test]
fn each_defect_of_an_in_is_found() {
    // `in` names a property by a string, and is a boolean (INT-030).
    let test = |key: TypedExprKind, key_ty: Type, ty: Type| {
        move |t: &mut TypedAst| {
            let lhs = expr(t, key, key_ty);
            let rhs = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                object_of_x(Type::Number),
            );
            expr(
                t,
                TypedExprKind::Binary {
                    op: submilli_front_end::BinOp::In,
                    lhs,
                    rhs,
                },
                ty,
            )
        }
    };
    assert_eq!(
        defect_of_value(test(
            TypedExprKind::String("x".to_string()),
            Type::String,
            Type::Boolean
        )),
        "valid"
    );
    for (key, key_ty, ty) in [
        (TypedExprKind::Number(1.0), Type::Number, Type::Boolean),
        (
            TypedExprKind::String("x".to_string()),
            Type::String,
            Type::Number,
        ),
    ] {
        assert_eq!(
            defect_of_value(test(key, key_ty, ty)),
            "an `in` names no property by a string"
        );
    }
}

#[test]
fn each_defect_of_a_dispatchs_views_paths_and_writes_is_found() {
    // A held receiver of `string | number` viewed as `boolean`: a
    // primitive the receiver does not hold, which holds no object a
    // primitive might be (INT-030).
    let primitives = Type::union(vec![Type::String, Type::Number]);
    let mut read_through = Externals::default();
    read_through.properties.insert((
        submilli_front_end::mangle::prelude("Boolean"),
        "x".to_string(),
    ));
    let viewed = tree(|t| {
        let value = held_sequence(t, "#member_0", primitives.clone(), |t, held| {
            let value = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident(held),
                    boxed: false,
                },
                Type::union(vec![Type::String, Type::Number]),
            );
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: Type::Boolean,
                    check: None,
                },
                Type::Boolean,
            );
            expr(
                t,
                TypedExprKind::InterfacePropertyAccess {
                    receiver,
                    iface: submilli_front_end::mangle::prelude("Boolean"),
                    name: ident("x"),
                },
                Type::Number,
            )
        });
        vec![stmt(t, TypedStmtKind::Expr(value))]
    });
    assert_eq!(
        defect_with(&viewed, &read_through),
        "a cast that is no view of a held receiver"
    );
    // A field read as a number's step of a path, of another name.
    let declared = Type::union(vec![Type::Number, Type::Null]);
    let wrong_index = |t: &mut TypedAst| {
        let receiver = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            object_of_x(declared.clone()),
        );
        let path = ReferencePath {
            root: BindingId::Local {
                name: "p".to_string(),
                decl_scope: ScopeId(1),
            },
            chain: vec![PathElem::Index(
                submilli_front_end::narrowing::LiteralValue::Number(
                    submilli_front_end::types::LiteralF64(1.0),
                ),
            )],
        };
        narrowed_read(
            t,
            NarrowedParts {
                path: path.clone(),
                source_kind: TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("x"),
                },
                inner_path: path,
                ..narrowed_parts()
            },
        )
    };
    assert_eq!(
        defect_of_value(wrong_index),
        "a narrowed read's path is not the reference its source reads"
    );
    // A write by name the lowering noted for another receiver's type: the
    // field must be the receiver's own.
    let mut externals = Externals::default();
    externals
        .written
        .insert((object_of_x(Type::Number), "toString".to_string()));
    let tree = tree(|t| {
        let receiver = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            object_of_x(Type::String),
        );
        let value = number(t);
        vec![stmt(
            t,
            TypedStmtKind::AssignField {
                private_name: None,
                receiver,
                name: ident("toString"),
                value,
            },
        )]
    });
    assert_eq!(
        defect_with(&tree, &externals),
        "a field read names no property of its receiver's type"
    );
}

#[test]
fn a_view_or_a_dispatched_path_the_receiver_does_not_hold_is_found() {
    // A held receiver of `{ x: number } | boolean` viewed as the
    // refinement of a type it does not hold (INT-030).
    let object = object_of_x(Type::Number);
    let held_ty = Type::union(vec![object.clone(), Type::Boolean]);
    let refined = Type::Refined {
        original: Box::new(object_of_x(Type::String)),
        ty: Box::new(object.clone()),
    };
    let viewed = |target: Type| {
        let held_ty = held_ty.clone();
        move |t: &mut TypedAst, held: &str| {
            let value = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident(held),
                    boxed: false,
                },
                held_ty,
            );
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target.clone(),
                    check: None,
                },
                target,
            );
            expr(
                t,
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("x"),
                },
                Type::Number,
            )
        }
    };
    assert_eq!(
        defect_of_value(|t| held_sequence(t, "#member_0", held_ty.clone(), viewed(refined))),
        "a cast that is no view of a held receiver"
    );
    // A narrowed path whose last step is not the member its dispatch reads.
    let path = |field: &str| ReferencePath {
        root: BindingId::Local {
            name: "p".to_string(),
            decl_scope: ScopeId(1),
        },
        chain: vec![PathElem::Field(field.to_string())],
    };
    let narrowed = |field: &'static str| {
        let held_ty = held_ty.clone();
        let object = object.clone();
        move |t: &mut TypedAst| {
            let declared = Type::union(vec![Type::Number, Type::Null]);
            let root = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                held_ty.clone(),
            );
            let held = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#member_0"),
                    ty: held_ty.clone(),
                    value: root,
                    doc: None,
                },
            );
            let value = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#member_0"),
                    boxed: false,
                },
                held_ty,
            );
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: object.clone(),
                    check: None,
                },
                object,
            );
            let read = expr(
                t,
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("x"),
                },
                declared,
            );
            let path = path(field);
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::Sequence {
                        stmts: vec![held],
                        result: read,
                    },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    assert_eq!(defect_of_value(narrowed("x")), "valid");
    assert_eq!(
        defect_of_value(narrowed("y")),
        "a narrowed read's path is not the reference its source reads"
    );
}

#[test]
fn a_held_calls_authored_arguments_are_all_reads_of_its_held_arguments() {
    // A dispatched call's groups share its span (INT-030): the authored
    // list holds reads of the held arguments alone, or none of them.
    let call = |t: &mut TypedAst, mixed: bool| {
        held_sequence(t, "#argument_0", Type::String, |t, held| {
            let text = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident(held),
                    boxed: false,
                },
                Type::String,
            );
            let radix = number(t);
            let authored = if mixed {
                vec![
                    TypedArrayElement::Value(text),
                    TypedArrayElement::Value(radix),
                ]
            } else {
                vec![TypedArrayElement::Value(text)]
            };
            t.record_authored_arguments(span(), authored);
            expr(
                t,
                TypedExprKind::Call {
                    mangled: prelude("parseInt"),
                    args: vec![text, radix],
                    type_predicate: None,
                },
                Type::Number,
            )
        })
    };
    assert_eq!(defect_of(|t| call(t, false)), "valid");
    assert_eq!(
        defect_of(|t| call(t, true)),
        "a held call's authored arguments are not all reads of its held arguments"
    );
}

#[test]
fn an_element_steps_key_is_the_key_its_index_reads() {
    // A narrowed element read (INT-030): a property's step is a string of
    // its name or a key of its literal type, a number's a number, a
    // binding's a read of the binding.
    let declared = Type::union(vec![Type::Number, Type::Null]);
    let read = |key: TypedExprKind, key_ty: Type, step: PathElem| {
        // An object's field by a string, an array's element by a number.
        let receiver_ty = if key_ty == Type::Number {
            Type::Array(Box::new(declared.clone()))
        } else {
            object_of_x(declared.clone())
        };
        move |t: &mut TypedAst| {
            let receiver = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                receiver_ty,
            );
            let index = expr(t, key, key_ty);
            let path = ReferencePath {
                root: BindingId::Local {
                    name: "p".to_string(),
                    decl_scope: ScopeId(1),
                },
                chain: vec![step],
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::IndexAccess { receiver, index },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    let field = |name: &str| PathElem::Field(name.to_string());
    let index = |value: f64| {
        PathElem::Index(submilli_front_end::narrowing::LiteralValue::Number(
            submilli_front_end::types::LiteralF64(value),
        ))
    };
    let not_its_reference = "a narrowed read's path is not the reference its source reads";
    let text = |value: &str| TypedExprKind::String(value.to_string());
    for (key, key_ty, step, expected) in [
        (text("x"), Type::String, field("x"), "valid"),
        (text("y"), Type::String, field("x"), not_its_reference),
        (
            TypedExprKind::Number(1.0),
            Type::Number,
            index(1.0),
            "valid",
        ),
        (
            TypedExprKind::Number(2.0),
            Type::Number,
            index(1.0),
            not_its_reference,
        ),
        (
            TypedExprKind::Number(1.0),
            Type::Number,
            field("1"),
            not_its_reference,
        ),
        // A string that is the number's name is the same key (`r["1"]` of
        // a value read by name; INT-030, review round 5).
        (text("1"), Type::String, index(1.0), "valid"),
        (text("NaN"), Type::String, index(f64::NAN), "valid"),
        (text("2"), Type::String, index(1.0), not_its_reference),
    ] {
        assert_eq!(
            defect_of_value(read(key.clone(), key_ty, step.clone())),
            expected,
            "{key:?} {step:?}"
        );
    }
    // A binding's step is a read of that binding, no other.
    let key_of = |name: &str| {
        PathElem::Key(
            BindingId::Local {
                name: name.to_string(),
                decl_scope: ScopeId(1),
            },
            submilli_front_end::narrowing::KeyKind::Property,
        )
    };
    let binding = || TypedExprKind::LocalRef {
        ident: ident("p"),
        boxed: false,
    };
    assert_eq!(
        defect_of_value(read(binding(), Type::String, key_of("p"))),
        "valid"
    );
    assert_eq!(
        defect_of_value(read(binding(), Type::String, key_of("q"))),
        not_its_reference
    );
    // A key of a literal type that is the number's name (a constant's read,
    // `r[K]` with `const K = "1"`) is the number's step; another's is not.
    // A binding of no literal type is a constant TypeScript names the
    // property by from its declaration (`const k: string = "a"`), which the
    // tree does not say (INT-030, review round 6).
    assert_eq!(
        defect_of_value(read(binding(), Type::String, field("x"))),
        "valid"
    );
    let literal = |text: &str| Type::StringLiteral(text.to_string());
    assert_eq!(
        defect_of_value(read(binding(), literal("1"), index(1.0))),
        "valid"
    );
    assert_eq!(
        defect_of_value(read(binding(), literal("2"), index(1.0))),
        not_its_reference
    );
    // A number key of an object, by its property name (`ToString`): the
    // number inside is the step's.
    let by_name = |value: f64| {
        let declared = declared.clone();
        let step = index(1.0);
        move |t: &mut TypedAst| {
            let receiver = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                object_of_x(declared),
            );
            let number = expr(t, TypedExprKind::Number(value), Type::Number);
            let index = expr(
                t,
                TypedExprKind::IntrinsicCall {
                    kind: submilli_front_end::typed_ast::Intrinsic::ToString,
                    args: vec![number],
                },
                Type::String,
            );
            let path = ReferencePath {
                root: BindingId::Local {
                    name: "p".to_string(),
                    decl_scope: ScopeId(1),
                },
                chain: vec![step],
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::IndexAccess { receiver, index },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    assert_eq!(defect_of_value(by_name(1.0)), "valid");
    assert_eq!(defect_of_value(by_name(2.0)), not_its_reference);
}

#[test]
fn an_element_steps_key_may_be_a_bindings_narrowed_read() {
    // A key that is a binding's narrowed read (`leaves[key]` under `key !==
    // null`, I-680) stands for the binding as its plain read does, so a
    // property step is its read; a narrowed read of a member of the
    // binding (a chain) is no binding's read and names no step.
    // (The step is checked before the key's own walk, so a key the walk
    // would reject meets the step's check first.)
    let declared = Type::union(vec![Type::Number, Type::Null]);
    // The key is the module-level binding `g` (I-680's `key`).
    let key_path = |chain: Vec<PathElem>| ReferencePath {
        root: BindingId::Global(name("g")),
        chain,
    };
    let key_binding = || TypedExprKind::GlobalRef {
        mangled: name("g"),
        name: ident("g"),
    };
    let read = |key: Box<dyn Fn(&mut TypedAst) -> ExprId>| {
        let declared = declared.clone();
        move |t: &mut TypedAst| {
            let receiver = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                object_of_x(declared),
            );
            let index = key(t);
            let path = ReferencePath {
                root: BindingId::Local {
                    name: "p".to_string(),
                    decl_scope: ScopeId(1),
                },
                chain: vec![PathElem::Field("x".to_string())],
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::IndexAccess { receiver, index },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    let local_narrow = |chain: Vec<PathElem>| {
        move |t: &mut TypedAst| {
            expr(
                t,
                TypedExprKind::LocalNarrowRef {
                    binding: ident("#narrow_1"),
                    path: key_path(chain.clone()),
                },
                Type::String,
            )
        }
    };
    let narrowed = |chain: Vec<PathElem>| {
        move |t: &mut TypedAst| {
            let key_declared = Type::union(vec![Type::String, Type::Null]);
            let source_kind = if chain.is_empty() {
                key_binding()
            } else {
                let receiver = expr(t, key_binding(), object_of_x(key_declared.clone()));
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("x"),
                }
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: key_path(chain.clone()),
                    source_kind,
                    source_ty: key_declared.clone(),
                    binding: ident("#narrow_1"),
                    cast_info: cast_info_for(key_declared, Type::String),
                    inner_binding: ident("#narrow_1"),
                    inner_path: key_path(chain.clone()),
                    inner_ty: Type::String,
                    ty: Type::String,
                },
            )
        }
    };
    let not_its_reference = "a narrowed read's path is not the reference its source reads";
    let member = || vec![PathElem::Field("x".to_string())];
    // A narrowed binding's own read is no key (only a `Narrowed`'s read).
    assert_eq!(
        defect_of_value(read(Box::new(local_narrow(Vec::new())))),
        not_its_reference
    );
    assert_eq!(
        defect_of_value(read(Box::new(narrowed(Vec::new())))),
        "valid"
    );
    assert_eq!(
        defect_of_value(read(Box::new(narrowed(member())))),
        not_its_reference
    );
    // A narrowed read of `this` is no binding's read (INT-142's rust
    // review, round 3): it names no step.
    let narrowed_this = |t: &mut TypedAst| {
        let this_declared = Type::union(vec![Type::String, Type::Null]);
        let this_path = ReferencePath {
            root: BindingId::This,
            chain: Vec::new(),
        };
        narrowed_read(
            t,
            NarrowedParts {
                path: this_path.clone(),
                source_kind: TypedExprKind::This,
                source_ty: this_declared.clone(),
                binding: ident("#narrow_1"),
                cast_info: cast_info_for(this_declared, Type::String),
                inner_binding: ident("#narrow_1"),
                inner_path: this_path,
                inner_ty: Type::String,
                ty: Type::String,
            },
        )
    };
    assert_eq!(
        defect_of_value(read(Box::new(narrowed_this))),
        not_its_reference
    );
}

#[test]
fn a_field_of_a_function_and_a_refinement_to_what_the_receiver_does_not_hold_are_found() {
    // A function holds no property by name (its `length` is `Function`'s
    // getter, INT-053), even
    // one some interface reads as a field (INT-030, review round 4).
    let field_of_function = |t: &mut TypedAst| {
        let receiver = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            function_type(0),
        );
        expr(
            t,
            TypedExprKind::FieldAccess {
                private_name: None,
                receiver,
                name: ident("size"),
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_of(field_of_function),
        "a field read names no property of its receiver's type"
    );
    // A held receiver of `{ x: number } | boolean` viewed as a refinement
    // of a type it holds to one it does not: a refinement of no type
    // parameter's values is to types the receiver holds.
    let object = object_of_x(Type::Number);
    let held_ty = Type::union(vec![object.clone(), Type::Boolean]);
    let refined_to = |ty: Type| Type::Refined {
        original: Box::new(object.clone()),
        ty: Box::new(ty),
    };
    let viewed = |target: Type| {
        let held_ty = held_ty.clone();
        move |t: &mut TypedAst, held: &str| {
            let value = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident(held),
                    boxed: false,
                },
                held_ty,
            );
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target.clone(),
                    check: None,
                },
                target,
            );
            expr(
                t,
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident("x"),
                },
                Type::Number,
            )
        }
    };
    assert_eq!(
        defect_of_value(|t| held_sequence(
            t,
            "#member_0",
            held_ty.clone(),
            viewed(refined_to(object.clone()))
        )),
        "valid"
    );
    assert_eq!(
        defect_of_value(|t| held_sequence(
            t,
            "#member_0",
            held_ty.clone(),
            viewed(refined_to(object_of_x(Type::String)))
        )),
        "a cast that is no view of a held receiver"
    );
}

#[test]
fn an_own_field_written_by_name_is_checked_as_a_field() {
    // A write by name of the receiver's own field is no `written` entry:
    // the validator checks it as a field (INT-030, review round 4).
    let tree = tree(|t| {
        let receiver = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            object_of_x(Type::Number),
        );
        let value = number(t);
        vec![stmt(
            t,
            TypedStmtKind::AssignField {
                private_name: None,
                receiver,
                name: ident("y"),
                value,
            },
        )]
    });
    assert_eq!(
        defect_with(&tree, &Externals::default()),
        "a field read names no property of its receiver's type"
    );
    // The lowering notes by name only what the receiver's type does not
    // hold: `xs.length` (`Array`'s setter) and `o.toString` (a member
    // every value has), not `o.x`, an own field.
    let source = "function f(xs: number[], o: { x: number; toString: () => string }): number {\n  xs.length = 0;\n  o.x = 1;\n  return 0;\n}\nfunction s(): string {\n  return \"a\";\n}\nfunction g(o: { x: number }): void {\n  o.toString = s;\n}\nfunction main(): number { return 0; }\n";
    let (lowered, _) = lowered_with_externals(source, &[]);
    let (_, externals) = lowered.unwrap().unwrap();
    let mut names: Vec<&str> = externals
        .written
        .iter()
        .map(|(_, name)| name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["length", "toString"]);
}

#[test]
fn a_field_read_as_a_numbers_step_is_the_field_of_its_name() {
    // `o["NaN"]` of `{ NaN: … }` is the field `NaN`, the step its number's
    // (`isNumericLiteralName`); a name compares as JavaScript writes the
    // number, so `NaN` is its own (INT-030, review round 5).
    let declared = Type::union(vec![Type::Number, Type::Null]);
    let object = Type::Object {
        fields: [(
            "NaN".to_string(),
            submilli_front_end::ObjectField {
                ty: declared,
                optional: false,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    let read = |value: f64| {
        let object = object.clone();
        move |t: &mut TypedAst| {
            let receiver = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                object,
            );
            let path = ReferencePath {
                root: BindingId::Local {
                    name: "p".to_string(),
                    decl_scope: ScopeId(1),
                },
                chain: vec![PathElem::Index(
                    submilli_front_end::narrowing::LiteralValue::Number(
                        submilli_front_end::types::LiteralF64(value),
                    ),
                )],
            };
            narrowed_read(
                t,
                NarrowedParts {
                    path: path.clone(),
                    source_kind: TypedExprKind::FieldAccess {
                        private_name: None,
                        receiver,
                        name: ident("NaN"),
                    },
                    inner_path: path,
                    ..narrowed_parts()
                },
            )
        }
    };
    assert_eq!(defect_of_value(read(f64::NAN)), "valid");
    assert_eq!(
        defect_of_value(read(1.0)),
        "a narrowed read's path is not the reference its source reads"
    );
}

#[test]
fn a_temporary_is_one_of_the_dispatchs_roles_read_at_its_own_type() {
    // A held receiver read at a wider type than it is declared at would
    // let a view pass that its declaration does not hold (INT-030, review
    // round 8); a `#` name of no dispatch's role is no temporary.
    let read_at = |ty: Type| {
        move |t: &mut TypedAst| {
            held_sequence(t, "#member_0", Type::String, |t, held| {
                expr(
                    t,
                    TypedExprKind::LocalRef {
                        ident: ident(held),
                        boxed: false,
                    },
                    ty,
                )
            })
        }
    };
    assert_eq!(defect_of_value(read_at(Type::String)), "valid");
    assert_eq!(
        defect_of_value(read_at(Type::union(vec![Type::String, Type::Number]))),
        "a temporary is read at another type than its own"
    );
    assert_eq!(
        defect_of_value(|t| held_sequence(t, "#narrow_0", Type::String, |t, _| number(t))),
        "a sequence declares no temporary"
    );
}

#[test]
fn an_array_index_is_the_canonical_name_of_an_integer_below_the_largest() {
    // As JavaScript reads an element by a property name (INT-030, review
    // round 8): `"01"`, `"+1"`, `"1.5"` and `2^32 - 1` name no element.
    use crate::element_keys::array_index;
    assert_eq!(array_index("0"), Some(0.0));
    assert_eq!(array_index("12"), Some(12.0));
    assert_eq!(array_index("4294967294"), Some(4_294_967_294.0));
    for name in ["01", "+1", "1.5", "-1", "NaN", "Infinity", "4294967295", ""] {
        assert_eq!(array_index(name), None, "{name}");
    }
}

#[test]
fn a_dispatchs_view_is_of_the_values_its_branchs_test_admits() {
    // `typeof #member_0 === "string" ? <view> : <view>` of a `string |
    // string[]`: the string's view under the string's test, the array's in
    // the last branch; swapped, each is an unchecked view of a value of
    // another run-time type (INT-030, review round 11).
    let held_ty = Type::union(vec![Type::String, Type::Array(Box::new(Type::String))]);
    let dispatch = |swapped: bool| {
        let held_ty = held_ty.clone();
        move |t: &mut TypedAst| {
            held_sequence(t, "#member_0", held_ty.clone(), |t, held| {
                let read = |t: &mut TypedAst| {
                    expr(
                        t,
                        TypedExprKind::LocalRef {
                            ident: ident(held),
                            boxed: false,
                        },
                        held_ty.clone(),
                    )
                };
                let view = |t: &mut TypedAst, target: Type| {
                    let value = read(t);
                    expr(
                        t,
                        TypedExprKind::Cast {
                            value,
                            target_ty: target.clone(),
                            check: None,
                        },
                        target,
                    )
                };
                let length = |t: &mut TypedAst, receiver: ExprId, iface: &str| {
                    expr(
                        t,
                        TypedExprKind::InterfacePropertyAccess {
                            receiver,
                            iface: prelude(iface),
                            name: ident("length"),
                        },
                        Type::Number,
                    )
                };
                let tested = read(t);
                let cond = expr(
                    t,
                    TypedExprKind::TypeofTag {
                        value: tested,
                        tag: submilli_front_end::typed_ast::TypeofTagKind::String,
                    },
                    Type::Boolean,
                );
                let (first, second) = if swapped {
                    (Type::Array(Box::new(Type::String)), Type::String)
                } else {
                    (Type::String, Type::Array(Box::new(Type::String)))
                };
                let first_view = view(t, first);
                let then_ = length(t, first_view, if swapped { "Array" } else { "String" });
                let second_view = view(t, second);
                let else_ = length(t, second_view, if swapped { "String" } else { "Array" });
                expr(
                    t,
                    TypedExprKind::Ternary { cond, then_, else_ },
                    Type::Number,
                )
            })
        }
    };
    let mut externals = Externals::default();
    externals
        .properties
        .insert((prelude("String"), "length".to_string()));
    externals
        .properties
        .insert((prelude("Array"), "length".to_string()));
    let check = |swapped: bool| {
        let tree = tree(|t| {
            let value = dispatch(swapped)(t);
            vec![stmt(t, TypedStmtKind::Expr(value))]
        });
        defect_with(&tree, &externals)
    };
    assert_eq!(check(false), "valid");
    assert_eq!(check(true), "a cast that is no view of a held receiver");
    // A view in the `else` of the tag its test excludes.
    let both_strings = {
        let held_ty = held_ty.clone();
        tree(|t| {
            let value = held_sequence(t, "#member_0", held_ty.clone(), |t, held| {
                let read = |t: &mut TypedAst| {
                    expr(
                        t,
                        TypedExprKind::LocalRef {
                            ident: ident(held),
                            boxed: false,
                        },
                        held_ty.clone(),
                    )
                };
                let string_length = |t: &mut TypedAst| {
                    let value = read(t);
                    let receiver = expr(
                        t,
                        TypedExprKind::Cast {
                            value,
                            target_ty: Type::String,
                            check: None,
                        },
                        Type::String,
                    );
                    expr(
                        t,
                        TypedExprKind::InterfacePropertyAccess {
                            receiver,
                            iface: prelude("String"),
                            name: ident("length"),
                        },
                        Type::Number,
                    )
                };
                let tested = read(t);
                let cond = expr(
                    t,
                    TypedExprKind::TypeofTag {
                        value: tested,
                        tag: submilli_front_end::typed_ast::TypeofTagKind::String,
                    },
                    Type::Boolean,
                );
                let then_ = string_length(t);
                let else_ = string_length(t);
                expr(
                    t,
                    TypedExprKind::Ternary { cond, then_, else_ },
                    Type::Number,
                )
            });
            vec![stmt(t, TypedStmtKind::Expr(value))]
        })
    };
    assert_eq!(
        defect_with(&both_strings, &externals),
        "a cast that is no view of a held receiver"
    );
}

#[test]
fn each_defect_of_a_view_of_parts_or_of_a_generic_value_is_found() {
    // INT-033 (D-270): a union with an intersection member viewed as the
    // union of its members with each intersection as one of its parts
    // (`views_parts`), and a generic value (a type parameter's refinement
    // by an object type, an intersection with a type parameter) viewed as
    // any type, as a type parameter's is.
    let array = Type::Array(Box::new(Type::Number));
    let strings = Type::Array(Box::new(Type::String));
    let extra = object_of_x(Type::Number);
    let both = Type::Intersection(vec![array.clone(), extra.clone()]);
    let union = Type::Union(vec![both.clone(), strings.clone()]);
    // `p` of `param_ty`, cast to `Refined { original, ty }` and read by an
    // element.
    let viewed = |param_ty: Type, original: Type, ty: Type, check: Option<Box<Type>>| {
        let mut typed_ast = generic_tree(|t| {
            let value = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                param_ty.clone(),
            );
            let target = Type::Refined {
                original: Box::new(original),
                ty: Box::new(ty),
            };
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target.clone(),
                    check,
                },
                target,
            );
            let index = number(t);
            expr(
                t,
                TypedExprKind::IndexAccess { receiver, index },
                Type::Number,
            )
        });
        if let Some(param) = typed_ast
            .functions
            .first_mut()
            .and_then(|function| function.params.first_mut())
        {
            param.ty = param_ty;
        }
        defect(&typed_ast)
    };
    const BOUND: &str = "a cast that is no view through a bound";
    // The union `(number[] & { x: number }) | string[]` as `number[] |
    // string[]`.
    let parts = Type::Union(vec![array.clone(), strings.clone()]);
    assert_eq!(
        viewed(union.clone(), union.clone(), parts.clone(), None),
        "valid"
    );
    // `(number[] & { x: number }) | number[]` as `number[]` alone.
    let with_array = Type::Union(vec![both.clone(), array.clone()]);
    assert_eq!(
        viewed(with_array.clone(), with_array, array.clone(), None),
        "valid"
    );
    for (defect, original, ty, check) in [
        // A member of the view no member of the whole is or holds.
        (
            "another part",
            union.clone(),
            Type::Union(vec![Type::Array(Box::new(Type::Boolean)), strings.clone()]),
            None,
        ),
        // A member of the view that is no member or part of the whole's,
        // beside every member of the whole.
        (
            "an extra member",
            union.clone(),
            Type::Union(vec![
                array.clone(),
                strings.clone(),
                Type::Array(Box::new(Type::Boolean)),
            ]),
            None,
        ),
        // A member of the whole the view leaves out.
        ("a member left out", union.clone(), array.clone(), None),
        // The refinement of another type than the value's.
        (
            "of another original",
            Type::Union(vec![both, Type::Number]),
            parts.clone(),
            None,
        ),
        (
            "with a check",
            union.clone(),
            parts.clone(),
            Some(Box::new(parts)),
        ),
    ] {
        assert_eq!(
            viewed(union.clone(), original, ty, check),
            BOUND,
            "{defect}"
        );
    }
    // A union of no intersection, viewed as itself (each member as
    // itself): no part's view.
    let arrays = Type::Union(vec![array.clone(), strings.clone()]);
    assert_eq!(viewed(arrays.clone(), arrays.clone(), arrays, None), BOUND);
    // A generic value: `T & { x: number }` as the tree holds it, and an
    // intersection with `T`, viewed as any type; an object type is none.
    let refinement = Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(extra.clone()),
    };
    let with_t = Type::Intersection(vec![Type::TypeVar("T".to_string()), strings]);
    for generic in [refinement, with_t] {
        assert_eq!(
            viewed(generic.clone(), generic.clone(), array.clone(), None),
            "valid",
            "{generic:?}"
        );
    }
    let not_generic = Type::Refined {
        original: Box::new(extra.clone()),
        ty: Box::new(extra.clone()),
    };
    assert_eq!(
        viewed(not_generic.clone(), not_generic, array.clone(), None),
        BOUND
    );
    assert_eq!(viewed(extra.clone(), extra, array, None), BOUND);
}

/// The prelude's `RegExp`, a class since SUB-2580.
fn regexp() -> Type {
    Type::ClassRef {
        mangled: prelude("RegExp"),
        package: submilli_front_end::Package(
            submilli_front_end::mangle::PRELUDE_PACKAGE.to_string(),
        ),
        name: "RegExp".to_string(),
        args: Vec::new(),
    }
}

/// A postfix update of the parameter `p` of type `ty`, its target `target`.
fn update(t: &mut TypedAst, target: PostfixTarget, ty: Type) -> ExprId {
    expr(
        t,
        TypedExprKind::PostfixUnary {
            op: submilli_front_end::PostfixOp::Inc,
            target,
        },
        ty,
    )
}

fn local_target() -> PostfixTarget {
    PostfixTarget::Local {
        ident: ident("p"),
        boxed: false,
        target_ty: Type::Number,
    }
}

/// `Sequence { const <name> = 1; <written>; } <name>`, whose write is of
/// `p` by the read `read` of the temporary `reads` (INT-020).
fn assigned_sequence(t: &mut TypedAst, name_text: &str, reads: &str, write: bool) -> ExprId {
    let one = number(t);
    let held = stmt(
        t,
        TypedStmtKind::Const {
            name: ident(name_text),
            ty: Type::Number,
            value: one,
            doc: None,
        },
    );
    let mut stmts = vec![held];
    if write {
        let read = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident(reads),
                boxed: false,
            },
            Type::Number,
        );
        stmts.push(stmt(
            t,
            TypedStmtKind::AssignLocal {
                ident: ident("p"),
                target_ty: Type::Number,
                value: read,
                boxed: false,
                narrowed_shadow_ty: None,
            },
        ));
    }
    let result = expr(
        t,
        TypedExprKind::LocalRef {
            ident: ident(name_text),
            boxed: false,
        },
        Type::Number,
    );
    expr(t, TypedExprKind::Sequence { stmts, result }, Type::Number)
}

#[test]
fn the_forms_of_operators_and_literals_are_valid_and_each_defect_found() {
    use submilli_front_end::typed_ast::Intrinsic;
    // Valid: an update of a local and of a global, its operand's type kept
    // by the name's span; a held assignment; a bigint; a regular
    // expression; `BigInt.fromString`; a value after an effect of its type.
    let valid = tree(|t| {
        let local = update(t, local_target(), Type::Number);
        let global = update(
            t,
            PostfixTarget::Global {
                name: ident("g"),
                mangled: name("g"),
                target_ty: Type::Number,
            },
            Type::Number,
        );
        let held = assigned_sequence(t, "#assigned_0", "#assigned_0", true);
        let big = expr(
            t,
            TypedExprKind::BigInt("12".to_string()),
            submilli_front_end::types::bigint_literal_type("12"),
        );
        let regex = expr(
            t,
            TypedExprKind::Regex {
                source: "a".to_string(),
                flags: "g".to_string(),
            },
            regexp(),
        );
        let text = string(t);
        let parsed = expr(
            t,
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::BigIntFromString,
                args: vec![text],
            },
            Type::BigInt,
        );
        let effect = number(t);
        let result = number(t);
        let after = expr(
            t,
            TypedExprKind::EffectThen { effect, result },
            Type::Number,
        );
        [local, global, held, big, regex, parsed, after]
            .into_iter()
            .map(|value| stmt(t, TypedStmtKind::Expr(value)))
            .collect()
    });
    let mut valid = valid;
    valid.postfix_operand_types.insert((0, 0, 1), Type::Number);
    assert_eq!(defect(&valid), "valid");
    // An update whose operand's type is not kept.
    let unkept = tree(|t| {
        let local = update(t, local_target(), Type::Number);
        vec![stmt(t, TypedStmtKind::Expr(local))]
    });
    assert_eq!(defect(&unkept), "a postfix update has no operand type");
    // An update of a local out of its scope.
    let mut outside = tree(|t| {
        let local = update(
            t,
            PostfixTarget::Local {
                ident: ident("q"),
                boxed: false,
                target_ty: Type::Number,
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(local))]
    });
    outside
        .postfix_operand_types
        .insert((0, 0, 1), Type::Number);
    assert_eq!(defect(&outside), "a local is used outside its scope");
    // A regular expression of another type than `RegExp`; a bigint of no
    // sign-free decimal digits.
    assert_eq!(
        defect_of_value(|t| expr(
            t,
            TypedExprKind::Regex {
                source: "a".to_string(),
                flags: String::new(),
            },
            Type::String,
        )),
        "a regular expression is not of the type `RegExp`"
    );
    for digits in ["", "-1", "0x1"] {
        assert_eq!(
            defect_of_value(|t| expr(t, TypedExprKind::BigInt(digits.to_string()), Type::BigInt)),
            "a bigint literal is no sign-free decimal digits",
            "{digits:?}"
        );
    }
    // A held assignment's write of a local out of its scope.
    assert_eq!(
        defect_of_value(|t| {
            let one = number(t);
            let held = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#assigned_0"),
                    ty: Type::Number,
                    value: one,
                    doc: None,
                },
            );
            let read = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#assigned_0"),
                    boxed: false,
                },
                Type::Number,
            );
            let write = stmt(
                t,
                TypedStmtKind::AssignLocal {
                    ident: ident("q"),
                    target_ty: Type::Number,
                    value: read,
                    boxed: false,
                    narrowed_shadow_ty: None,
                },
            );
            let result = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#assigned_0"),
                    boxed: false,
                },
                Type::Number,
            );
            expr(
                t,
                TypedExprKind::Sequence {
                    stmts: vec![held, write],
                    result,
                },
                Type::Number,
            )
        }),
        "a local is used outside its scope"
    );
    // A held assignment's temporary followed by another statement before
    // its write; a held write of a global the tree has not.
    assert_eq!(
        defect_of_value(|t| {
            let one = number(t);
            let held = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#assigned_0"),
                    ty: Type::Number,
                    value: one,
                    doc: None,
                },
            );
            // A second held value, whose write follows it: only the
            // first's is missing.
            let two = number(t);
            let other = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#assigned_1"),
                    ty: Type::Number,
                    value: two,
                    doc: None,
                },
            );
            let read = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#assigned_1"),
                    boxed: false,
                },
                Type::Number,
            );
            let write = stmt(
                t,
                TypedStmtKind::AssignLocal {
                    ident: ident("p"),
                    target_ty: Type::Number,
                    value: read,
                    boxed: false,
                    narrowed_shadow_ty: None,
                },
            );
            let result = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#assigned_1"),
                    boxed: false,
                },
                Type::Number,
            );
            expr(
                t,
                TypedExprKind::Sequence {
                    stmts: vec![held, other, write],
                    result,
                },
                Type::Number,
            )
        }),
        "an assignment used as a value writes nothing"
    );
    assert_eq!(
        defect_of_value(|t| {
            let one = number(t);
            let held = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#assigned_0"),
                    ty: Type::Number,
                    value: one,
                    doc: None,
                },
            );
            let read = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#assigned_0"),
                    boxed: false,
                },
                Type::Number,
            );
            let write = stmt(
                t,
                TypedStmtKind::AssignGlobal {
                    ident: ident("h"),
                    mangled: name("h"),
                    target_ty: Type::Number,
                    value: read,
                },
            );
            let result = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#assigned_0"),
                    boxed: false,
                },
                Type::Number,
            );
            expr(
                t,
                TypedExprKind::Sequence {
                    stmts: vec![held, write],
                    result,
                },
                Type::Number,
            )
        }),
        "a global reference names no global of the tree or of the global scope"
    );
    // An operand type kept under the span of no update.
    let mut kept = tree(|t| {
        let one = number(t);
        vec![stmt(t, TypedStmtKind::Expr(one))]
    });
    kept.postfix_operand_types.insert((0, 0, 1), Type::Number);
    assert_eq!(
        defect(&kept),
        "a postfix update's operand type is kept under the span of no update of the tree"
    );
    // An update of a field, of another type than a number's or a bigint's,
    // or a non-null assertion.
    let not_produced = "a postfix update the lowering does not produce";
    assert_eq!(
        defect_of_value(|t| {
            let receiver = number(t);
            update(
                t,
                PostfixTarget::Field {
                    private_name: None,
                    receiver,
                    name: ident("a"),
                    target_ty: Type::Number,
                },
                Type::Number,
            )
        }),
        not_produced
    );
    assert_eq!(
        defect_of_value(|t| update(t, local_target(), Type::String)),
        not_produced
    );
    assert_eq!(
        defect_of_value(|t| expr(
            t,
            TypedExprKind::PostfixUnary {
                op: submilli_front_end::PostfixOp::NonNullAssert,
                target: local_target(),
            },
            Type::Number,
        )),
        not_produced
    );
    // A held assignment that writes nothing, writes another value, or a
    // write in a sequence of no assignment's temporary.
    assert_eq!(
        defect_of_value(|t| assigned_sequence(t, "#assigned_0", "#assigned_0", false)),
        "an assignment used as a value writes nothing"
    );
    assert_eq!(
        defect_of_value(|t| {
            let held = assigned_sequence(t, "#assigned_1", "#assigned_1", false);
            let _ = held;
            assigned_sequence(t, "#assigned_0", "#assigned_1", true)
        }),
        "an assignment used as a value writes no read of its temporary"
    );
    assert_eq!(
        defect_of_value(|t| assigned_sequence(t, "#typeof_0", "#typeof_0", true)),
        "a sequence declares no temporary"
    );
    // A bigint of a number's type; `BigInt.fromString` of two arguments.
    assert_eq!(
        defect_of_value(|t| expr(t, TypedExprKind::BigInt("1".to_string()), Type::Number)),
        "a bigint literal is not of a bigint's type"
    );
    assert_eq!(
        defect_of_value(|t| {
            let (a, b) = (string(t), string(t));
            expr(
                t,
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::BigIntFromString,
                    args: vec![a, b],
                },
                Type::BigInt,
            )
        }),
        "a call's arguments do not match its parameters"
    );
}

// ----------------------------------------------------------------------
// The writes of members and elements (INT-034)
// ----------------------------------------------------------------------

/// The tree and the externals of `source`, which must lower.
fn lowered_tree(source: &str) -> (TypedAst, Externals) {
    match lowered_with_externals(source, &[]).0 {
        Ok(Ok(lowered)) => lowered,
        other => panic!("{source}: {other:?}"),
    }
}

/// The tree of `source`, a program with errors of its check, lowered with
/// what they cover.
fn lowered_tree_with_errors(source: &str) -> (TypedAst, Externals) {
    let asking = Asking {
        errors: true,
        ..Asking::default()
    };
    match lowered_asking(source, &[], &asking).0 {
        Ok(Ok(lowered)) => lowered,
        other => panic!("{source}: {other:?}"),
    }
}

/// The ids of the statements of `typed_ast` that `found` picks.
fn statement_ids(typed_ast: &TypedAst, found: impl Fn(&TypedStmtKind) -> bool) -> Vec<StmtId> {
    (0..typed_ast.stmts_len())
        .map(|index| StmtId(u32::try_from(index).unwrap()))
        .filter(|id| found(&typed_ast.try_stmt(*id).unwrap().kind))
        .collect()
}

/// The ids of the expressions of `typed_ast` that `found` picks.
fn expression_ids(typed_ast: &TypedAst, found: impl Fn(&TypedExpr) -> bool) -> Vec<ExprId> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .filter(|id| found(typed_ast.try_expr(*id).unwrap()))
        .collect()
}

/// Whether `name` is a temporary of the role `role`.
fn of_role(name: &str, role: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|rest| rest.strip_prefix(role))
        .is_some_and(|rest| rest.starts_with('_'))
}

/// The defect of `source`'s tree after `mutate`.
fn defect_after(source: &str, mutate: impl FnOnce(&mut TypedAst)) -> String {
    validated_then(lowered_tree(source), source, mutate)
}

/// [`defect_after`] of `source`, a program with errors of its check,
/// lowered with what they cover.
fn defect_after_errors(source: &str, mutate: impl FnOnce(&mut TypedAst)) -> String {
    validated_then(lowered_tree_with_errors(source), source, mutate)
}

/// The defect the validator finds in `lowered`, the valid tree of
/// `source`, after `mutate`.
fn validated_then(
    (mut typed_ast, externals): (TypedAst, Externals),
    source: &str,
    mutate: impl FnOnce(&mut TypedAst),
) -> String {
    assert_eq!(defect_with(&typed_ast, &externals), "valid", "{source}");
    mutate(&mut typed_ast);
    defect_with(&typed_ast, &externals)
}

/// The value the store `id` writes, made the number `1`.
fn store_a_number(typed_ast: &mut TypedAst, id: StmtId) {
    let one = expr(typed_ast, TypedExprKind::Number(1.0), Type::Number);
    match &mut typed_ast.try_stmt_mut(id).unwrap().kind {
        TypedStmtKind::AssignField { value, .. } | TypedStmtKind::AssignIndex { value, .. } => {
            *value = one;
        }
        other => panic!("no store: {other:?}"),
    }
}

#[test]
fn an_assignment_pattern_used_as_a_value_is_valid_and_each_defect_found() {
    // `Sequence { const #pattern_0 = xs; { a = #pattern_0[0] } } #pattern_0`
    // (INT-059): the held value, then the block of the pattern's
    // statements, walked as statements are.
    let source = "function f(xs: number[]): number { let a = 0; const n = ([a] = xs).length; return n + a; }";
    let sequence =
        |t: &TypedAst| expression_ids(t, |e| matches!(e.kind, TypedExprKind::Sequence { .. }))[0];
    let stmts_of = |t: &mut TypedAst, id: ExprId| -> Vec<StmtId> {
        match &t.try_expr(id).unwrap().kind {
            TypedExprKind::Sequence { stmts, .. } => stmts.clone(),
            other => panic!("no sequence: {other:?}"),
        }
    };
    let set_stmts = |t: &mut TypedAst, id: ExprId, new: Vec<StmtId>| {
        if let TypedExprKind::Sequence { stmts, .. } = &mut t.try_expr_mut(id).unwrap().kind {
            *stmts = new;
        }
    };
    // No block after the held value.
    assert_eq!(
        defect_after(source, |t| {
            let id = sequence(t);
            let mut stmts = stmts_of(t, id);
            stmts.pop();
            set_stmts(t, id, stmts);
        }),
        "an assignment pattern used as a value takes nothing apart"
    );
    // Another statement in its place.
    assert_eq!(
        defect_after(source, |t| {
            let id = sequence(t);
            let mut stmts = stmts_of(t, id);
            let value = number(t);
            let effect = stmt(t, TypedStmtKind::Expr(value));
            stmts[1] = effect;
            set_stmts(t, id, stmts);
        }),
        "an assignment pattern used as a value takes nothing apart"
    );
    // A held value of a name no temporary has.
    assert_eq!(
        defect_after(source, |t| {
            let id = sequence(t);
            let held = stmts_of(t, id)[0];
            if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(held).unwrap().kind {
                name.name = "x".to_string();
            }
        }),
        "a sequence declares no temporary"
    );
    // The block is walked as statements are: a write in it of a read of a
    // name no scope declares.
    assert_eq!(
        defect_after(source, |t| {
            let id = sequence(t);
            let block = stmts_of(t, id)[1];
            let TypedStmtKind::Block(writes) = &t.try_stmt(block).unwrap().kind else {
                panic!("no block");
            };
            let write = writes[0];
            let text = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("#pattern_9"),
                    boxed: false,
                },
                Type::Number,
            );
            if let TypedStmtKind::AssignLocal { value, .. } =
                &mut t.try_stmt_mut(write).unwrap().kind
            {
                *value = text;
            }
        }),
        "a local is used outside its scope"
    );
    // A statement of the block that writes nothing: a jump out of the
    // value (review round 2), its write made one in place.
    let looped = "function f(xs: number[]): number { for (const x of xs) { let a = 0; const n = ([a] = xs).length; } return 0; }";
    let first_write = |t: &mut TypedAst| -> StmtId {
        let id = sequence(t);
        let block = stmts_of(t, id)[1];
        match &t.try_stmt(block).unwrap().kind {
            TypedStmtKind::Block(writes) => writes[0],
            other => panic!("no block: {other:?}"),
        }
    };
    for jump in [TypedStmtKind::Return(None), TypedStmtKind::Break] {
        assert_eq!(
            defect_after(looped, |t| {
                let write = first_write(t);
                t.try_stmt_mut(write).unwrap().kind = jump;
            }),
            "an assignment pattern used as a value runs a statement that writes nothing"
        );
    }
    // A jump in a branch of a write by a key's name (`keyed`'s `If`): the
    // branches are checked too (round 2's fix check). The write becomes an
    // `If` whose branch is the loop's earlier `let`, made a `break`.
    let earlier = |t: &TypedAst| {
        statement_ids(
            t,
            |s| matches!(s, TypedStmtKind::Let { name, .. } if name.name == "a"),
        )[0]
    };
    assert_eq!(
        defect_after(looped, |t| {
            let write = first_write(t);
            let branch = earlier(t);
            t.try_stmt_mut(branch).unwrap().kind = TypedStmtKind::Break;
            let condition = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            t.try_stmt_mut(write).unwrap().kind = TypedStmtKind::If {
                condition,
                then_block: branch,
                else_block: None,
            };
        }),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
    // A branch that comes after its `If` (a cycle, the `If` itself): no
    // walk again.
    assert_eq!(
        defect_after(looped, |t| {
            let write = first_write(t);
            let condition = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            t.try_stmt_mut(write).unwrap().kind = TypedStmtKind::If {
                condition,
                then_block: write,
                else_block: None,
            };
        }),
        "a statement does not come before its parent"
    );
}

#[test]
fn the_writes_of_members_are_valid_and_each_defect_found() {
    let source = "type O = { p: number }; function f(o: O, xs: number[], i: number): number { o.p += 1; xs[i]++; const v = (xs[i] = 2); return v; }";
    // A held value's store that writes another value; that is no store.
    assert_eq!(
        defect_after(source, |t| {
            let field = statement_ids(t, |s| matches!(s, TypedStmtKind::AssignField { .. }));
            store_a_number(t, field[0]);
        }),
        "an assignment used as a value writes no read of its temporary"
    );
    assert_eq!(
        defect_after(source, |t| {
            let index = statement_ids(t, |s| matches!(s, TypedStmtKind::AssignIndex { .. }));
            let one = number(t);
            t.try_stmt_mut(index[0]).unwrap().kind = TypedStmtKind::Expr(one);
        }),
        "an assignment used as a value writes nothing"
    );
    // A held receiver of a role no write holds.
    assert_eq!(
        defect_after(source, |t| {
            let held = statement_ids(
                t,
                |s| matches!(s, TypedStmtKind::Const { name, .. } if of_role(&name.name, "object")),
            );
            if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(held[0]).unwrap().kind {
                name.name = name.name.replace("#object_", "#objects_");
            }
        }),
        "a sequence declares no temporary"
    );
    // A held update's read of a role no update holds.
    assert_eq!(
        defect_after(source, |t| {
            let held = statement_ids(
                t,
                |s| matches!(s, TypedStmtKind::Const { name, .. } if of_role(&name.name, "updated")),
            );
            if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(held[0]).unwrap().kind {
                name.name = name.name.replace("#updated_", "#updates_");
            }
        }),
        "a sequence declares no temporary"
    );
}

#[test]
fn a_write_by_a_keys_name_is_valid_and_each_defect_found() {
    let source = "function w(x: number[], k: \"length\" | 0): void { x[k] = 1; }";
    let chain = |t: &TypedAst| statement_ids(t, |s| matches!(s, TypedStmtKind::If { .. }))[0];
    let branches = |t: &TypedAst| match &t.try_stmt(chain(t)).unwrap().kind {
        TypedStmtKind::If {
            condition,
            then_block,
            else_block: Some(else_block),
        } => (*condition, *then_block, *else_block),
        other => panic!("no chain: {other:?}"),
    };
    // A branch's store of another value.
    assert_eq!(
        defect_after(source, |t| {
            let field = statement_ids(t, |s| matches!(s, TypedStmtKind::AssignField { .. }));
            store_a_number(t, field[0]);
        }),
        "an assignment used as a value writes no read of its temporary"
    );
    assert_eq!(
        defect_after(source, |t| {
            let index = statement_ids(t, |s| matches!(s, TypedStmtKind::AssignIndex { .. }));
            store_a_number(t, index[0]);
        }),
        "an assignment used as a value writes no read of its temporary"
    );
    // A test of no held key's name: of another value, or of no name.
    assert_eq!(
        defect_after(source, |t| {
            let (condition, ..) = branches(t);
            let other = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            if let TypedExprKind::Binary { lhs, .. } = &mut t.try_expr_mut(condition).unwrap().kind
            {
                *lhs = other;
            }
        }),
        "an assignment used as a value writes nothing"
    );
    assert_eq!(
        defect_after(source, |t| {
            let (condition, ..) = branches(t);
            let other = number(t);
            if let TypedExprKind::Binary { rhs, .. } = &mut t.try_expr_mut(condition).unwrap().kind
            {
                *rhs = other;
            }
        }),
        "an assignment used as a value writes nothing"
    );
    // A branch of two statements, or of no block.
    assert_eq!(
        defect_after(source, |t| {
            let (_, then_block, _) = branches(t);
            let one = number(t);
            let more = stmt(t, TypedStmtKind::Expr(one));
            if let TypedStmtKind::Block(stmts) = &mut t.try_stmt_mut(then_block).unwrap().kind {
                stmts.push(more);
            }
        }),
        "a keyed write's branch is no one store"
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, _, else_block) = branches(t);
            let store = match &t.try_stmt(else_block).unwrap().kind {
                TypedStmtKind::Block(stmts) => stmts[0],
                other => panic!("no block: {other:?}"),
            };
            if let TypedStmtKind::If { else_block, .. } =
                &mut t.try_stmt_mut(chain(t)).unwrap().kind
            {
                *else_block = Some(store);
            }
        }),
        "a keyed write's branch is no block"
    );
}

#[test]
fn an_updates_views_of_its_read_are_valid_and_each_defect_found() {
    let source = "function f(x: number | bigint): number | bigint { return x++; }";
    let views = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Cast { value, .. }
                if matches!(&t.try_expr(*value).unwrap().kind,
                    TypedExprKind::LocalRef { ident, .. } if of_role(&ident.name, "updated")))
        })
    };
    let not_a_view = "a cast that is no view of an update's read";
    // A view with a check; of the other kind than its branch's test
    // proves; at another type than its own.
    assert_eq!(
        defect_after(source, |t| {
            let first = views(t)[0];
            if let TypedExprKind::Cast {
                check, target_ty, ..
            } = &mut t.try_expr_mut(first).unwrap().kind
            {
                *check = Some(Box::new(target_ty.clone()));
            }
        }),
        not_a_view
    );
    assert_eq!(
        defect_after(source, |t| {
            let [first, second] = views(t)[..] else {
                panic!("two views");
            };
            let swapped = t.try_expr(second).unwrap().clone();
            let first = t.try_expr_mut(first).unwrap();
            first.ty = swapped.ty;
            first.kind = match (&first.kind, swapped.kind) {
                (
                    TypedExprKind::Cast { value, check, .. },
                    TypedExprKind::Cast { target_ty, .. },
                ) => TypedExprKind::Cast {
                    value: *value,
                    target_ty,
                    check: check.clone(),
                },
                _ => panic!("two casts"),
            };
        }),
        not_a_view
    );
    assert_eq!(
        defect_after(source, |t| {
            let first = views(t)[0];
            t.try_expr_mut(first).unwrap().ty = Type::union(vec![Type::Number, Type::BigInt]);
        }),
        not_a_view
    );
    // A view under no test of its read: the test made a constant.
    assert_eq!(
        defect_after(source, |t| {
            let tests = expression_ids(t, |e| matches!(e.kind, TypedExprKind::TypeofTag { .. }));
            let test = t.try_expr_mut(tests[0]).unwrap();
            test.kind = TypedExprKind::Boolean(true);
        }),
        not_a_view
    );
}

#[test]
fn a_narrowed_read_of_a_held_target_reads_its_path_through_the_held_receiver() {
    let source = "type O = { p?: number }; function f(o: O, q: O): void { if (o.p !== undefined) { o.p += 1; } }";
    // The held receiver made another value: the narrowed read's source no
    // longer reads `o.p`.
    assert_eq!(
        defect_after(source, |t| {
            let held = statement_ids(
                t,
                |s| matches!(s, TypedStmtKind::Const { name, .. } if of_role(&name.name, "object")),
            );
            let other = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "o"),
            );
            let other_ty = t.try_expr(other[0]).unwrap().ty.clone();
            let q = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("q"),
                    boxed: false,
                },
                other_ty,
            );
            if let TypedStmtKind::Const { value, .. } = &mut t.try_stmt_mut(held[0]).unwrap().kind {
                *value = q;
            }
        }),
        "a narrowed read's path is not the reference its source reads"
    );
}

#[test]
fn the_view_of_an_unbound_methods_closure_is_valid_and_each_defect_found() {
    // (INT-052) `typeof xs.push` of a `string[] | number[]`: the closure of
    // the first member's method type viewed as the union, with no check
    // and of its target's type.
    let source =
        "function f(xs: string[] | number[]): boolean { return typeof xs.push === \"function\"; }";
    let views = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Cast { value, .. }
                if matches!(t.try_expr(*value).map(|v| &v.kind), Ok(TypedExprKind::Closure { .. })))
        })
    };
    let (typed_ast, _) = lowered_tree(source);
    assert_eq!(views(&typed_ast).len(), 1);
    assert_eq!(
        defect_after(source, |t| {
            let view = views(t)[0];
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *check = Some(Box::new(Type::Number));
            }
        }),
        "a cast that is no view of an unbound method"
    );
    assert_eq!(
        defect_after(source, |t| {
            let view = views(t)[0];
            // A target that holds the closure's type, other than the
            // view's own type.
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind
                && let Type::Union(members) = target_ty.clone()
            {
                let mut wider = members;
                wider.push(Type::Number);
                *target_ty = Type::union(wider);
            }
        }),
        "a cast that is no view of an unbound method"
    );
    // A target that does not hold the closure's type is no such view.
    assert_ne!(
        defect_after(source, |t| {
            let view = views(t)[0];
            let e = t.try_expr_mut(view).unwrap();
            let TypedExprKind::Cast { target_ty, .. } = &mut e.kind else {
                return;
            };
            let Type::Union(members) = target_ty.clone() else {
                return;
            };
            let other = Type::union(members[1..].to_vec());
            *target_ty = other.clone();
            e.ty = other;
        }),
        "valid"
    );
}

/// The ids of the closures of `typed_ast` that `found` picks, given each
/// closure's id.
fn closure_ids(typed_ast: &TypedAst, found: impl Fn(&TypedAst, ExprId) -> bool) -> Vec<ExprId> {
    expression_ids(typed_ast, |e| {
        matches!(e.kind, TypedExprKind::Closure { .. })
    })
    .into_iter()
    .filter(|id| found(typed_ast, *id))
    .collect()
}

/// The first closure of `typed_ast`, changed by `change`.
fn change_closure(typed_ast: &mut TypedAst, id: ExprId, change: impl FnOnce(&mut TypedExpr)) {
    change(typed_ast.try_expr_mut(id).unwrap());
}

#[test]
fn a_closure_is_valid_and_each_defect_found() {
    use submilli_front_end::typed_ast::{CapturedVar, ClosureBody};
    let source = "function f<T>(v: T, xs: number[]): number { const g = (a: number[]): number => a.length + xs.length; return g(xs); }";
    let first = |t: &TypedAst| closure_ids(t, |_, _| true)[0];
    // A closure with type parameters its type has not (INT-038), or with
    // captures (the capture pass's).
    assert_eq!(
        defect_after(source, |t| {
            let id = first(t);
            change_closure(t, id, |e| {
                if let TypedExprKind::Closure { generics, .. } = &mut e.kind {
                    generics.names.push("U".to_string());
                }
            });
        }),
        "a closure is not of the type of its signature"
    );
    assert_eq!(
        defect_after(source, |t| {
            let id = first(t);
            change_closure(t, id, |e| {
                if let TypedExprKind::Closure { captured, .. } = &mut e.kind {
                    captured.push(CapturedVar {
                        name: ident("xs"),
                        ty: Type::Number,
                        boxed: false,
                    });
                }
            });
        }),
        "a closure the lowering does not produce"
    );
    // A parameter the lowering does not write (`parameters`, INT-037): an
    // optional one whose slot holds no `undefined`, a boxed one, a default
    // that is no `undefined`; a rest parameter the closure's type does not
    // have.
    for (change, defect) in [
        (0, "a parameter the lowering does not write"),
        (1, "a closure is not of the type of its signature"),
        (2, "a parameter the lowering does not write"),
        (3, "a parameter the lowering does not write"),
    ] {
        assert_eq!(
            defect_after(source, |t| {
                let id = first(t);
                change_closure(t, id, |e| {
                    if let TypedExprKind::Closure { params, .. } = &mut e.kind {
                        let param = &mut params[0];
                        match change {
                            0 => param.optional = true,
                            1 => param.rest = true,
                            2 => param.boxed = true,
                            _ => param.default = Some(submilli_front_end::DefaultValue::Null),
                        }
                    }
                });
            }),
            defect,
            "{change}"
        );
    }
    // A closure whose type is not its signature's: another result,
    // another parameter, an optional or a rest parameter, a predicate.
    let guard = || {
        Some(Box::new(submilli_front_end::types::TypePredicate {
            parameter_index: 0,
            asserted_type: Type::Number,
            kind: submilli_front_end::types::PredicateKind::Guard,
            subject: submilli_front_end::PredicateSubject::Parameter,
        }))
    };
    for change in [0, 1, 2, 3, 4, 5] {
        assert_eq!(
            defect_after(source, |t| {
                let id = first(t);
                // The changed type has the runtime test of the closure's.
                let mut after = t.try_expr(id).unwrap().ty.clone();
                let test = t.runtime_type_tests.get(&after).cloned();
                match (&mut after, change) {
                    (Type::Function { optional, .. }, 2) => *optional = 1,
                    (Type::Function { has_rest, .. }, 3) => *has_rest = true,
                    (Type::Function { predicate, .. }, 5) => *predicate = guard(),
                    _ => {}
                }
                t.runtime_type_tests.extend(test.map(|test| (after, test)));
                change_closure(t, id, |e| match change {
                    0 => {
                        if let TypedExprKind::Closure { return_type, .. } = &mut e.kind {
                            *return_type = Type::String;
                        }
                    }
                    1 => {
                        if let TypedExprKind::Closure { params, .. } = &mut e.kind {
                            params[0].ty = Type::Number;
                        }
                    }
                    2 => {
                        if let Type::Function { optional, .. } = &mut e.ty {
                            *optional = 1;
                        }
                    }
                    3 => {
                        if let Type::Function { has_rest, .. } = &mut e.ty {
                            *has_rest = true;
                        }
                    }
                    5 => {
                        if let Type::Function { predicate, .. } = &mut e.ty {
                            *predicate = guard();
                        }
                    }
                    _ => {
                        if let TypedExprKind::Closure { params, .. } = &mut e.kind {
                            params.pop();
                        }
                    }
                });
            }),
            "a closure is not of the type of its signature",
            "{change}"
        );
    }
    // A closure of a type guard or of an assertion (INT-036): its
    // predicate names one of its parameters, and it returns what its kind
    // does, a guard a `boolean`, an assertion nothing.
    let guards = "function main(): number { const is = (a: number, x: unknown): x is string => typeof x === \"string\"; const must = (x: unknown): asserts x => { assert(!!x, \"no\"); }; return 0; }";
    let with_predicate =
        |closure: usize, change: fn(&mut submilli_front_end::types::TypePredicate)| {
            defect_after(guards, |t| {
                let id = closure_ids(t, |_, _| true)[closure];
                // The changed type has the runtime test of the closure's.
                let before = t.try_expr(id).unwrap().ty.clone();
                let test = t.runtime_type_tests.get(&before).cloned();
                change_closure(t, id, |e| {
                    if let Type::Function {
                        predicate: Some(predicate),
                        ..
                    } = &mut e.ty
                    {
                        change(predicate);
                    }
                });
                let after = t.try_expr(id).unwrap().ty.clone();
                t.runtime_type_tests.extend(test.map(|test| (after, test)));
            })
        };
    use submilli_front_end::types::PredicateKind;
    assert_eq!(with_predicate(0, |_| {}), "valid");
    assert_eq!(with_predicate(0, |p| p.parameter_index = 0), "valid");
    type Change = fn(&mut submilli_front_end::types::TypePredicate);
    let changes: [(usize, Change); 5] = [
        // No parameter of the closure.
        (0, |p| p.parameter_index = 2),
        (1, |p| p.parameter_index = 1),
        // A guard returns a `boolean`, an assertion nothing.
        (0, |p| p.kind = PredicateKind::Asserts),
        (0, |p| p.kind = PredicateKind::AssertsTruthy),
        (1, |p| p.kind = PredicateKind::Guard),
    ];
    for (closure, change) in changes {
        assert_eq!(
            with_predicate(closure, change),
            "a closure is not of the type of its signature"
        );
    }
    // The type parameters in scope, each listed.
    assert_eq!(
        defect_after(source, |t| {
            let id = first(t);
            change_closure(t, id, |e| {
                if let TypedExprKind::Closure {
                    runtime_generics, ..
                } = &mut e.kind
                {
                    runtime_generics.clear();
                }
            });
        }),
        "a closure does not list the type parameters in scope"
    );
    assert_eq!(
        defect_after(
            "function f(): number { const g = (): number => 1; return g(); }",
            |t| {
                let id = first(t);
                change_closure(t, id, |e| {
                    if let TypedExprKind::Closure {
                        runtime_generics, ..
                    } = &mut e.kind
                    {
                        runtime_generics.push("T".to_string());
                    }
                });
            }
        ),
        "a closure does not list the type parameters in scope"
    );
    // A parameter's type with no shape.
    assert_eq!(
        defect_after(
            "function f(): number { const g = (a: [number, string]): number => 1; return 0; }",
            |t| {
                t.shapes
                    .retain(|shape| !matches!(shape, submilli_front_end::Shape::Tuple { .. }));
            }
        ),
        "a declaration's type has no shape"
    );
    // The result's type with no shape.
    assert_eq!(
        defect_after(
            "function f(): number { const g = (): [number, string] => { while (true) { } }; return 0; }",
            |t| {
                t.shapes
                    .retain(|shape| !matches!(shape, submilli_front_end::Shape::Tuple { .. }));
            }
        ),
        "a declaration's type has no shape"
    );
    // A body that is an expression made after the closure.
    assert_eq!(
        defect_after(
            "function f(): number { const g = (): number => 1; return g(); }",
            |t| {
                let id = closure_ids(t, |_, _| true)[0];
                let later = number(t);
                change_closure(t, id, |e| {
                    if let TypedExprKind::Closure { body, .. } = &mut e.kind {
                        *body = ClosureBody::Expr(later);
                    }
                });
            }
        ),
        "an expression does not come before its parent"
    );
    // A body that is no block.
    assert_eq!(
        defect_after(
            "function f(): number { const g = (): number => { return 1; }; return g(); }",
            |t| {
                let id = first(t);
                let returns = statement_ids(t, |s| matches!(s, TypedStmtKind::Return(_)));
                let one = number(t);
                let other = stmt(t, TypedStmtKind::Expr(one));
                let _ = returns;
                change_closure(t, id, |e| {
                    if let TypedExprKind::Closure { body, .. } = &mut e.kind {
                        *body = ClosureBody::Block(other);
                    }
                });
            }
        ),
        "a closure's body is no block"
    );
    // A closure has its own frame: no loop around it is one of its own.
    assert_eq!(
        defect_after(
            "function f(): number { let i = 0; while (i < 1) { const g = (): void => { i = i + 1; }; g(); } return i; }",
            |t| {
                let inner = statement_ids(t, |s| matches!(s, TypedStmtKind::AssignLocal { .. }));
                t.try_stmt_mut(inner[0]).unwrap().kind = TypedStmtKind::Break;
            }
        ),
        "`break` outside a loop or a `switch`"
    );
}

#[test]
fn a_closures_names_and_locals_are_in_scope_and_each_defect_found() {
    let out_of_scope = "a local is used outside its scope";
    // A function expression's own name is a local of its body.
    let named = "function f(): number { const g = function go(n: number): number { return n <= 0 ? 0 : go(n - 1); }; return g(1); }";
    assert_eq!(
        defect_after(named, |t| {
            t.closure_names.clear();
        }),
        out_of_scope
    );
    // A local is read after its declaration by a statement of its frame;
    // a closure may read it before (its scope is its whole block, CD-014,
    // INT-040), but not a local no block around it declares.
    let read_of = |t: &TypedAst, name: &str| {
        expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == name),
        )
    };
    let captured =
        "function f(): number { const x = 1; const g = (): number => x + 1; return g(); }";
    assert_eq!(
        defect_after(captured, |t| {
            let body = t.functions[0].body;
            if let TypedStmtKind::Block(statements) = &mut t.try_stmt_mut(body).unwrap().kind {
                statements.swap(0, 1);
            }
        }),
        "valid"
    );
    assert_eq!(
        defect_after(captured, |t| {
            let read = read_of(t, "x")[0];
            if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(read).unwrap().kind {
                ident.name = "y".to_string();
            }
        }),
        out_of_scope
    );
    assert_eq!(
        defect_after(
            "function f(): number { const a = 1; const b = a; return b; }",
            |t| {
                let body = t.functions[0].body;
                if let TypedStmtKind::Block(statements) = &mut t.try_stmt_mut(body).unwrap().kind {
                    statements.swap(0, 1);
                }
            }
        ),
        out_of_scope
    );
    // A closure's parameter is no local of the frame after the closure.
    assert_eq!(
        defect_after(
            "function f(): number { const g = (a: number): number => a; const b = 2; return b + g(1); }",
            |t| {
                let read = read_of(t, "b")[0];
                if let TypedExprKind::LocalRef { ident, .. } =
                    &mut t.try_expr_mut(read).unwrap().kind
                {
                    ident.name = "a".to_string();
                }
            }
        ),
        out_of_scope
    );
    // A local of a block at the top level is one; a `let` at the top
    // level itself is none.
    let (tree, externals) = lowered_tree("let r = 0;\n{\n  const y = 2;\n  r = y;\n}\n");
    assert_eq!(defect_with(&tree, &externals), "valid");
    assert_eq!(
        defect_after("let r = 0;\n{\n  const y = 2;\n  r = y;\n}\n", |t| {
            let declared = statement_ids(t, |s| matches!(s, TypedStmtKind::Const { .. }));
            t.top_level_statements.insert(0, declared[0]);
            let blocks = statement_ids(t, |s| matches!(s, TypedStmtKind::Block(_)));
            if let TypedStmtKind::Block(statements) = &mut t.try_stmt_mut(blocks[0]).unwrap().kind {
                statements.remove(0);
            }
        }),
        "a local declaration outside a function"
    );
}

#[test]
fn the_top_level_after_a_closure_is_no_function() {
    // A closure's frame ends with it: a `return` at the top level after
    // one is still outside a function.
    assert_eq!(
        defect_after("const f = (): number => 1;\n", |t| {
            let returned = stmt(t, TypedStmtKind::Return(None));
            t.top_level_statements.push(returned);
        }),
        "`return` outside a function"
    );
}

#[test]
fn a_nested_functions_binding_and_closure_are_valid_and_each_defect_found() {
    use submilli_front_end::typed_ast::ClosureBody;
    // `early` is created when the block starts; `late` waits for `base`.
    // Each one's binding first holds a placeholder that nothing calls.
    let source = "function f(): number { function late(): number { return base; } const base = 10; function early(): number { return 1; } return late() + early(); }";
    let placeholder = |t: &TypedAst| *t.placeholder_closures.iter().next().unwrap();
    let body_of = |t: &TypedAst, closure: ExprId| match &t.try_expr(closure).unwrap().kind {
        TypedExprKind::Closure {
            body: ClosureBody::Block(body),
            ..
        } => *body,
        other => panic!("{other:?}"),
    };
    let (tree, externals) = lowered_tree(source);
    assert_eq!(defect_with(&tree, &externals), "valid");
    assert_eq!(tree.placeholder_closures.len(), 2);
    // A placeholder with a body.
    assert_eq!(
        defect_after(source, |t| {
            let body = body_of(t, placeholder(t));
            let one = number(t);
            let more = stmt(t, TypedStmtKind::Expr(one));
            if let TypedStmtKind::Block(statements) = &mut t.try_stmt_mut(body).unwrap().kind {
                statements.push(more);
            }
        }),
        "a placeholder closure has a body"
    );
    // A placeholder that a `const` declares, and a closure listed as one
    // that no `let` declares.
    assert_eq!(
        defect_after(source, |t| {
            let held = placeholder(t);
            let declared = statement_ids(
                t,
                |s| matches!(s, TypedStmtKind::Let { value, .. } if *value == held),
            );
            let declaration = t.try_stmt_mut(declared[0]).unwrap();
            if let TypedStmtKind::Let {
                name, ty, value, ..
            } = declaration.kind.clone()
            {
                declaration.kind = TypedStmtKind::Const {
                    name,
                    ty,
                    value,
                    doc: None,
                };
            }
        }),
        "a placeholder closure is no `let`'s value"
    );
    assert_eq!(
        defect_after(source, |t| {
            let created = *t.nested_function_names.keys().next().unwrap();
            t.placeholder_closures.insert(created);
        }),
        "a placeholder closure is no `let`'s value"
    );
    // A nested function's closure assigned to another name, and a
    // closure named as a nested function that no assignment gives its
    // name.
    assert_eq!(
        defect_after(source, |t| {
            let assigned = statement_ids(
                t,
                |s| matches!(s, TypedStmtKind::AssignLocal { ident, .. } if ident.name == "early"),
            );
            if let TypedStmtKind::AssignLocal { ident, .. } =
                &mut t.try_stmt_mut(assigned[0]).unwrap().kind
            {
                ident.name = "late".to_string();
            }
        }),
        "a nested function's closure is assigned to another name"
    );
    assert_eq!(
        defect_after(source, |t| {
            let held = placeholder(t);
            t.nested_function_names.insert(held, ident("early"));
        }),
        "a nested function's closure is not assigned to its name"
    );
    // A side table that names no closure, and a receiver that is not
    // `unknown`.
    assert_eq!(
        defect_after(source, |t| {
            let one = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Number(_)))[0];
            t.closure_this.insert(one, Type::Unknown);
        }),
        "a closure's side table names no closure of the tree"
    );
    for table in [0, 1, 2] {
        assert_eq!(
            defect_after(source, |t| {
                let one = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Number(_)))[0];
                match table {
                    0 => {
                        t.closure_names.insert(one, ident("n"));
                    }
                    1 => {
                        t.nested_function_names.insert(one, ident("n"));
                    }
                    _ => {
                        t.placeholder_closures.insert(one);
                    }
                }
            }),
            "a closure's side table names no closure of the tree",
            "{table}"
        );
    }
    assert_eq!(
        defect_after(
            "function f(): number { const g = function (): number { return 1; }; return g(); }",
            |t| {
                let closure = *t.closure_this.keys().next().unwrap();
                t.closure_this.insert(closure, Type::Number);
            }
        ),
        "a closure's receiver is not `unknown`"
    );
    // An object literal's method has a receiver too (INT-039).
    assert_eq!(
        defect_after(
            "function f(): number { const o = { m(): number { return 1; } }; return o.m(); }",
            |t| {
                let closure = *t.closure_this.keys().next().unwrap();
                t.closure_this.insert(closure, Type::Number);
            }
        ),
        "a closure's receiver is not `unknown`"
    );
    // A literal of a method is built with its layout, whose field is no
    // method, which has its shape (INT-039).
    assert_eq!(
        defect_after(
            "function f(): number { const o = { m(): number { return 1; } }; return o.m(); }",
            |t| {
                let layout = Type::Object {
                    fields: [(
                        "m".to_string(),
                        submilli_front_end::ObjectField::required(Type::Function {
                            generics: GenericParameters::default(),
                            params: Vec::new(),
                            optional: 0,
                            ret: Box::new(Type::Number),
                            predicate: None,
                            has_rest: false,
                        }),
                    )]
                    .into_iter()
                    .collect(),
                    index: None,
                    more_indexes: Vec::new(),
                };
                let shape = submilli_front_end::Shape::from_type(&layout).unwrap();
                assert!(t.shapes.contains(&shape));
                t.shapes.retain(|kept| *kept != shape);
            }
        ),
        "an object literal's layout has no shape"
    );
}

/// A function type of one `number` parameter that returns `ret`.
fn unary_function(ret: Type) -> Type {
    Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Number],
        optional: 0,
        ret: Box::new(ret),
        predicate: None,
        has_rest: false,
    }
}

/// `p`, the parameter of the generic tree, read as a value of `ty`.
fn parameter_of(t: &mut TypedAst, ty: Type) -> ExprId {
    expr(
        t,
        TypedExprKind::LocalRef {
            ident: ident("p"),
            boxed: false,
        },
        ty,
    )
}

#[test]
fn a_callee_is_viewed_through_its_bound_or_as_its_unions_signature() {
    // (INT-042) The call of `cast(value)`, of one argument.
    let called = |t: &mut TypedAst, callee: ExprId| {
        let argument = number(t);
        expr(
            t,
            TypedExprKind::CallClosure {
                callee,
                receiver: None,
                args: vec![argument],
                type_args: Vec::new(),
            },
            Type::Number,
        )
    };
    let cast =
        |t: &mut TypedAst, value: ExprId, target_ty: Type, check: Option<Box<Type>>, ty: Type| {
            expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty,
                    check,
                },
                ty,
            )
        };
    let bound = || Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(unary_function(Type::Number)),
    };
    // A type parameter's value through its bound.
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let viewed = cast(t, value, bound(), None, bound());
            called(t, viewed)
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let viewed = cast(t, value, bound(), Some(Box::new(Type::Number)), bound());
            called(t, viewed)
        }),
        "a cast that is no callee's view"
    );
    // A union of function types as the function type of its signature:
    // no check, of its target's type, to a function type.
    let union = || {
        Type::union(vec![
            unary_function(Type::Number),
            unary_function(Type::String),
        ])
    };
    let signature = || unary_function(Type::union(vec![Type::Number, Type::String]));
    assert_eq!(
        defect_of(|t| {
            let value = parameter_of(t, union());
            let viewed = cast(t, value, signature(), None, signature());
            called(t, viewed)
        }),
        "valid"
    );
    for (target, check, ty) in [
        (signature(), Some(Box::new(Type::Number)), signature()),
        (signature(), None, unary_function(Type::Number)),
        (Type::Number, None, Type::Number),
    ] {
        assert_eq!(
            defect_of(|t| {
                let value = parameter_of(t, union());
                let viewed = cast(t, value, target, check, ty);
                called(t, viewed)
            }),
            "a cast that is no view of a union callee"
        );
    }
    // A union with a member that is no function type is no union callee.
    assert_eq!(
        defect_of(|t| {
            let value = parameter_of(
                t,
                Type::union(vec![unary_function(Type::Number), Type::Number]),
            );
            let viewed = cast(t, value, signature(), None, signature());
            called(t, viewed)
        }),
        "a cast that is no callee's view"
    );
    // A union cast's value may be the callee's view through its bound (a
    // callee that is no reference of a union-bounded type parameter).
    let bound_union = || Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(union()),
    };
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let viewed = cast(t, value, bound_union(), None, bound_union());
            let cast_again = cast(t, viewed, signature(), None, signature());
            called(t, cast_again)
        }),
        "valid"
    );
    // A callee's view refines the value's own type, and is of its target's
    // type.
    let other = || Type::Refined {
        original: Box::new(unary_function(Type::String)),
        ty: Box::new(unary_function(Type::Number)),
    };
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let viewed = cast(t, value, other(), None, other());
            called(t, viewed)
        }),
        "a cast that is no callee's view"
    );
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let viewed = cast(t, value, bound(), None, unary_function(Type::Number));
            called(t, viewed)
        }),
        "a cast that is no callee's view"
    );
    // A callee's view is its bound's or its union's only: a refinement of
    // no type parameter's value is none.
    let of_function = || Type::Refined {
        original: Box::new(unary_function(Type::Number)),
        ty: Box::new(unary_function(Type::Number)),
    };
    assert_eq!(
        defect_of(|t| {
            let value = parameter_of(t, unary_function(Type::Number));
            let viewed = cast(t, value, of_function(), None, of_function());
            called(t, viewed)
        }),
        "a cast that is no callee's view"
    );
    // Such a view is a callee's only: as an argument it is none.
    assert_eq!(
        defect_of(|t| {
            let value = parameter_of(t, union());
            cast(t, value, signature(), None, signature())
        }),
        "a cast that is no receiver's view"
    );
    // An intersection of a function type and an object type viewed as its
    // function part (I-249, INT-053), with no check, of its target's
    // type; not as a function type it does not hold, nor its object part.
    let tag = || Type::Object {
        fields: std::collections::BTreeMap::from([(
            "tag".to_string(),
            submilli_front_end::ObjectField {
                ty: Type::Number,
                optional: true,
                readonly: false,
                method: false,
            },
        )]),
        index: None,
        more_indexes: Vec::new(),
    };
    let tagged = || Type::Intersection(vec![unary_function(Type::Number), tag()]);
    let part = |ty: Type| Type::Refined {
        original: Box::new(tagged()),
        ty: Box::new(ty),
    };
    assert_eq!(
        defect_of(|t| {
            let value = parameter_of(t, tagged());
            let viewed = cast(
                t,
                value,
                part(unary_function(Type::Number)),
                None,
                part(unary_function(Type::Number)),
            );
            called(t, viewed)
        }),
        "valid"
    );
    // A type parameter's value viewed through its bound, an intersection
    // with a function part, then as that part (INT-053's review): the
    // inner view is a callee's view too, held to its rules.
    let bound_tagged = || Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(tagged()),
    };
    let of_bound = || Type::Refined {
        original: Box::new(bound_tagged()),
        ty: Box::new(unary_function(Type::Number)),
    };
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let bound = cast(t, value, bound_tagged(), None, bound_tagged());
            let viewed = cast(t, bound, of_bound(), None, of_bound());
            called(t, viewed)
        }),
        "valid"
    );
    for (inner_target, inner_check) in [
        (bound_tagged(), Some(Box::new(Type::Number))),
        (
            Type::Refined {
                original: Box::new(unary_function(Type::String)),
                ty: Box::new(tagged()),
            },
            None,
        ),
    ] {
        assert_eq!(
            defect_of(|t| {
                let value = generic_value(t);
                let bound = cast(t, value, inner_target.clone(), inner_check, bound_tagged());
                let viewed = cast(t, bound, of_bound(), None, of_bound());
                called(t, viewed)
            }),
            "a cast that is no callee's view"
        );
    }
    // A union with such a member is a union callee (INT-053's review).
    assert_eq!(
        defect_of(|t| {
            let value = parameter_of(t, Type::union(vec![tagged(), unary_function(Type::String)]));
            let viewed = cast(t, value, signature(), None, signature());
            called(t, viewed)
        }),
        "valid"
    );
    for (target, check, ty) in [
        (
            part(unary_function(Type::Number)),
            Some(Box::new(Type::Number)),
            part(unary_function(Type::Number)),
        ),
        (
            part(unary_function(Type::String)),
            None,
            part(unary_function(Type::String)),
        ),
        (part(tag()), None, part(tag())),
        (
            part(unary_function(Type::Number)),
            None,
            unary_function(Type::Number),
        ),
    ] {
        assert_eq!(
            defect_of(|t| {
                let value = parameter_of(t, tagged());
                let viewed = cast(t, value, target, check, ty);
                called(t, viewed)
            }),
            "a cast that is no callee's view"
        );
    }
}

#[test]
fn an_operand_is_viewed_through_its_bound_only() {
    use submilli_front_end::BinOp;
    // (INT-042, I-193) `p * 1` of a type parameter's value.
    let bound = || Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(Type::Number),
    };
    let operation =
        |t: &mut TypedAst, op: BinOp, target_ty: Type, check: Option<Box<Type>>, ty: Type| {
            let value = generic_value(t);
            let lhs = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty,
                    check,
                },
                ty,
            );
            let rhs = number(t);
            expr(t, TypedExprKind::Binary { op, lhs, rhs }, Type::Number)
        };
    for op in [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::Rem,
        BinOp::Pow,
        BinOp::BitAnd,
        BinOp::BitOr,
        BinOp::BitXor,
        BinOp::Shl,
        BinOp::Shr,
        BinOp::UnsignedShr,
        BinOp::Lt,
        BinOp::Gt,
        BinOp::Le,
        BinOp::Ge,
    ] {
        assert_eq!(
            defect_of(|t| operation(t, op, bound(), None, bound())),
            "valid"
        );
    }
    for (target, check, ty) in [
        (bound(), Some(Box::new(Type::Number)), bound()),
        (bound(), None, Type::Number),
        (Type::Number, None, Type::Number),
    ] {
        assert_eq!(
            defect_of(|t| operation(t, BinOp::Mul, target, check, ty)),
            "a cast that is no operand's view through a bound"
        );
    }
    // An equality or a logical operator takes its operands as they are.
    for op in [BinOp::Eq, BinOp::And] {
        assert_eq!(
            defect_of(|t| operation(t, op, bound(), None, bound())),
            "a cast that is no receiver's view"
        );
    }
    // The view is of a type parameter's value.
    assert_eq!(
        defect_of(|t| {
            let value = number(t);
            let of_number = Type::Refined {
                original: Box::new(Type::Number),
                ty: Box::new(Type::Number),
            };
            let lhs = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: of_number.clone(),
                    check: None,
                },
                of_number,
            );
            let rhs = number(t);
            expr(
                t,
                TypedExprKind::Binary {
                    op: BinOp::Add,
                    lhs,
                    rhs,
                },
                Type::Number,
            )
        }),
        "a cast that is no receiver's view"
    );
}

#[test]
fn an_operand_of_a_union_holding_a_type_parameters_value_is_viewed_through_a_refinement() {
    use submilli_front_end::BinOp;
    // (INT-088, I-216) `x * 2` of an `x: number | T`: the union refined by
    // its base constraint, with no check, of the cast's type.
    let union = |member: Type| Type::Union(vec![Type::Number, member]);
    let refined_union = |original: Type| Type::Refined {
        original: Box::new(original),
        ty: Box::new(Type::Number),
    };
    let operation =
        |t: &mut TypedAst, value_ty: Type, target_ty: Type, check: Option<Box<Type>>, ty: Type| {
            let value = parameter_of(t, value_ty);
            let lhs = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty,
                    check,
                },
                ty,
            );
            let rhs = number(t);
            expr(
                t,
                TypedExprKind::Binary {
                    op: BinOp::Mul,
                    lhs,
                    rhs,
                },
                Type::Number,
            )
        };
    let generic = || union(Type::TypeVar("T".to_string()));
    assert_eq!(
        defect_of(|t| operation(
            t,
            generic(),
            refined_union(generic()),
            None,
            refined_union(generic())
        )),
        "valid"
    );
    for (target, check, ty) in [
        // A check, a refinement of another union, another type.
        (
            refined_union(generic()),
            Some(Box::new(Type::Number)),
            refined_union(generic()),
        ),
        (
            refined_union(union(Type::String)),
            None,
            refined_union(union(Type::String)),
        ),
        (refined_union(generic()), None, Type::Number),
    ] {
        assert_eq!(
            defect_of(|t| operation(t, generic(), target, check, ty)),
            "a cast that is no operand's view through a bound"
        );
    }
    // A union of no generic member, or a view that is no refinement, is no
    // operand's view through a bound.
    assert_eq!(
        defect_of(|t| operation(
            t,
            union(Type::String),
            refined_union(union(Type::String)),
            None,
            refined_union(union(Type::String))
        )),
        "a cast that is no receiver's view"
    );
    assert_eq!(
        defect_of(|t| operation(t, generic(), Type::Number, None, Type::Number)),
        "a cast that is no receiver's view"
    );
}

#[test]
fn a_labelled_utility_over_a_type_parameter_is_a_generic_value() {
    // (INT-088, I-429, I-393) `o.w` of an `o: Partial<T>` (or of a
    // `Partial<U> & { t?: 1 }`) is read through a view of it, as a type
    // parameter's value through its bound.
    let utility = |name: &str, arg: Type| {
        Type::alias_ref(
            submilli_front_end::Package::prelude(),
            name,
            submilli_front_end::mangle::prelude(name),
            vec![arg],
        )
    };
    let object = || Type::Object {
        fields: std::collections::BTreeMap::new(),
        index: None,
        more_indexes: Vec::new(),
    };
    let viewed = |t: &mut TypedAst, value_ty: Type| {
        let value = parameter_of(t, value_ty.clone());
        let target = Type::Refined {
            original: Box::new(value_ty),
            ty: Box::new(Type::String),
        };
        let cast = expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty: target.clone(),
                check: None,
            },
            target,
        );
        expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver: cast,
                iface: prelude("String"),
                name: ident("length"),
            },
            Type::Number,
        )
    };
    let generic = || Type::TypeVar("T".to_string());
    for name in ["Partial", "Required", "Readonly", "Pick", "Omit"] {
        assert_eq!(defect_of(|t| viewed(t, utility(name, generic()))), "valid");
        assert_eq!(
            defect_of(|t| viewed(
                t,
                Type::Intersection(vec![utility(name, generic()), object()])
            )),
            "valid"
        );
    }
    // (INT-095, I-480) A labelled utility's reference is generic whatever
    // its arguments are lowered as (the object part of a generic
    // intersection, `Omit<Readonly<T> & { … }, "t">`); (I-462) a union that
    // holds one is viewed by its members' views.
    for value_ty in [
        utility("Omit", object()),
        Type::Intersection(vec![utility("Partial", object()), object()]),
        Type::Union(vec![utility("Partial", generic()), Type::Undefined]),
        Type::Union(vec![
            utility("Omit", object()),
            utility("Partial", generic()),
        ]),
    ] {
        assert_eq!(defect_of(|t| viewed(t, value_ty)), "valid");
    }
    // A utility not listed, or a union of no generic value, is none.
    for value_ty in [
        utility("Record", generic()),
        Type::Intersection(vec![utility("Record", generic()), object()]),
        Type::Union(vec![object(), Type::Undefined]),
        Type::Union(vec![utility("Record", generic()), Type::Undefined]),
    ] {
        assert_eq!(
            defect_of(|t| viewed(t, value_ty)),
            "a cast that is no view through a bound"
        );
    }
}

/// The parameter prologue of the function `f` of `t`: its body's id and
/// statements.
fn prologue_of(t: &TypedAst) -> (StmtId, Vec<StmtId>) {
    let body = t.functions[0].body;
    let TypedStmtKind::Block(statements) = &t.try_stmt(body).unwrap().kind else {
        panic!("a body is a block")
    };
    (body, statements.clone())
}

/// The value the initialization `statement` assigns.
fn initialized_value(t: &TypedAst, statement: StmtId) -> ExprId {
    match &t.try_stmt(statement).unwrap().kind {
        TypedStmtKind::AssignLocal { value, .. } => *value,
        other => panic!("no initialization: {other:?}"),
    }
}

#[test]
fn a_patterns_parameter_prologue_is_valid_and_each_defect_found() {
    // Each parameter's initialization, a pattern's followed by its
    // statements (INT-057): `a` and `b` of the two patterns.
    let source = "function f({ a }: { a: number }, [b]: number[]): number { return a + b; }";
    assert_eq!(defect_after(source, |_| {}), "valid");
    // A pattern's parameter's function with no prologue.
    assert_eq!(
        defect_after(source, |t| {
            t.parameter_default_prologues.clear();
            t.parameter_initializations.clear();
        }),
        "a defaulted or a pattern's parameter's function runs no prologue"
    );
    let closure = "function f(): number { const g = ({ a }: { a: number }): number => a; return g({ a: 1 }); }";
    assert_eq!(
        defect_after(closure, |t| {
            t.parameter_default_prologues.clear();
            t.parameter_initializations.clear();
        }),
        "a defaulted or a pattern's parameter's function runs no prologue"
    );
    // A pattern's statement that is no initialization.
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            t.parameter_initializations.remove(&statements[1]);
        }),
        "a parameter prologue's statement is no initialization"
    );
    // A statement past the last parameter's pattern: the body's block
    // counted in the prologue.
    assert_eq!(
        defect_after(source, |t| {
            let (body, statements) = prologue_of(t);
            t.parameter_default_prologues.insert(body, statements.len());
            t.parameter_initializations
                .insert(*statements.last().unwrap());
        }),
        "a parameter prologue does not initialize its function's parameters"
    );
    // Fewer statements than parameters.
    assert_eq!(
        defect_after(source, |t| {
            let (body, _) = prologue_of(t);
            t.parameter_default_prologues.insert(body, 2);
        }),
        "a parameter prologue does not initialize its function's parameters"
    );
    // A pattern's statement after a parameter of no pattern: no
    // initialization of the next parameter.
    let defaulted = "function f(a: number = 1, { b }: { b: number }): number { return a + b; }";
    assert_eq!(defect_after(defaulted, |_| {}), "valid");
    assert_eq!(
        defect_after(defaulted, |t| {
            let (body, _) = prologue_of(t);
            if let TypedStmtKind::Block(listed) = &mut t.try_stmt_mut(body).unwrap().kind {
                listed.swap(1, 2);
            }
        }),
        "a parameter's initialization is no assignment"
    );
}

#[test]
fn an_iterators_steps_are_valid_and_each_defect_found() {
    // INT-061 (D-387): a step, `{ const #r = #it.next(); if (#r.done) {}
    // else { #steps.push(…) } }`, and the rest's `while (true)`, in a
    // parameter's prologue (no initialization) and in an assignment
    // pattern used as a value.
    let param = "function f([a = 1, ...r]: Set<number>): number { return a + r.length; }";
    assert_eq!(defect_after(param, |_| {}), "valid");
    let steps = |t: &TypedAst| {
        statement_ids(t, |s| {
            matches!(s, TypedStmtKind::Block(inner) if inner.len() == 2)
                || matches!(s, TypedStmtKind::While { .. })
        })
    };
    // A step listed as an initialization.
    assert_eq!(
        defect_after(param, |t| {
            let step = steps(t)[0];
            t.parameter_initializations.insert(step);
        }),
        "a parameter prologue's step is an initialization"
    );
    // A step of another shape (its `then` not empty) is no step: the
    // prologue initializes no parameter past it.
    assert_eq!(
        defect_after(param, |t| {
            let step = steps(t)[0];
            let TypedStmtKind::Block(inner) = t.try_stmt(step).unwrap().kind.clone() else {
                panic!("a step");
            };
            let TypedStmtKind::If { else_block, .. } = t.try_stmt(inner[1]).unwrap().kind.clone()
            else {
                panic!("a test");
            };
            if let TypedStmtKind::If { then_block, .. } =
                &mut t.try_stmt_mut(inner[1]).unwrap().kind
            {
                *then_block = else_block.unwrap();
            }
        }),
        "a parameter prologue does not initialize its function's parameters"
    );
    // A dictionary rest's copy (`pattern_rests`, D-394), a loop of a
    // pattern's temporary, in a prologue and in a value.
    let copied =
        "function f(k: string, { [k]: v, ...r }: Record<string, number>): number { return v; }";
    assert_eq!(defect_after(copied, |_| {}), "valid");
    let in_value = "function f(o: Record<string, number>, k: string): number { let v = 0; let r: Record<string, number> = {}; const x = ({ [k]: v, ...r } = o); return v; }";
    assert_eq!(defect_after(in_value, |_| {}), "valid");
    let loops = |t: &TypedAst| statement_ids(t, |s| matches!(s, TypedStmtKind::ForOf { .. }));
    // A copy whose binding is no pattern's temporary, or whose store is a
    // jump, is no copy: in a prologue, no initialization; in a value, a
    // statement that writes nothing (round 2).
    let renamed = |t: &mut TypedAst| {
        let copy = loops(t)[0];
        if let TypedStmtKind::ForOf { name, .. } = &mut t.try_stmt_mut(copy).unwrap().kind {
            name.name = "x".to_string();
        }
    };
    let jumps = |t: &mut TypedAst| {
        let copy = loops(t)[0];
        let TypedStmtKind::ForOf { body, .. } = t.try_stmt(copy).unwrap().kind.clone() else {
            panic!("a copy");
        };
        let TypedStmtKind::Block(inner) = t.try_stmt(body).unwrap().kind.clone() else {
            panic!("a block");
        };
        let store = *inner.last().unwrap();
        t.try_stmt_mut(store).unwrap().kind = TypedStmtKind::Return(None);
    };
    assert_eq!(
        defect_after(copied, renamed),
        "a parameter prologue does not initialize its function's parameters"
    );
    assert_eq!(
        defect_after(copied, jumps),
        "a parameter prologue does not initialize its function's parameters"
    );
    assert_eq!(
        defect_after(in_value, renamed),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
    assert_eq!(
        defect_after(in_value, jumps),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
    // The rest's loop with no `break` at its end is no step.
    assert_eq!(
        defect_after(param, |t| {
            let rest = statement_ids(t, |s| matches!(s, TypedStmtKind::While { .. }))[0];
            let TypedStmtKind::While { body, .. } = t.try_stmt(rest).unwrap().kind.clone() else {
                panic!("a loop");
            };
            let TypedStmtKind::Block(inner) = t.try_stmt(body).unwrap().kind.clone() else {
                panic!("a block");
            };
            let TypedStmtKind::If { then_block, .. } = t.try_stmt(inner[1]).unwrap().kind.clone()
            else {
                panic!("a test");
            };
            let TypedStmtKind::Block(jump) = t.try_stmt(then_block).unwrap().kind.clone() else {
                panic!("a block");
            };
            t.try_stmt_mut(jump[0]).unwrap().kind = TypedStmtKind::Continue;
        }),
        "a parameter prologue does not initialize its function's parameters"
    );
    let value = "function f(s: Set<string>): number { let a = \"\"; let b = \"\"; const r = ([a, b = \"d\"] = s); return r.size; }";
    assert_eq!(defect_after(value, |_| {}), "valid");
    // A block of the value's that is no step (its `then` not empty) runs
    // the `push`, a statement that writes nothing.
    assert_eq!(
        defect_after(value, |t| {
            let step = steps(t)[0];
            let TypedStmtKind::Block(inner) = t.try_stmt(step).unwrap().kind.clone() else {
                panic!("a step");
            };
            let TypedStmtKind::If { else_block, .. } = t.try_stmt(inner[1]).unwrap().kind.clone()
            else {
                panic!("a test");
            };
            if let TypedStmtKind::If { then_block, .. } =
                &mut t.try_stmt_mut(inner[1]).unwrap().kind
            {
                *then_block = else_block.unwrap();
            }
        }),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
    // A step whose `push` is a jump, or whose first statement holds no
    // pattern's temporary, is no step (round 3).
    let step_test = |t: &TypedAst| {
        let step = steps(t)[0];
        let TypedStmtKind::Block(inner) = t.try_stmt(step).unwrap().kind.clone() else {
            panic!("a step");
        };
        inner
    };
    let push_jumps = |t: &mut TypedAst| {
        let inner = step_test(t);
        let TypedStmtKind::If { else_block, .. } = t.try_stmt(inner[1]).unwrap().kind.clone()
        else {
            panic!("a test");
        };
        let TypedStmtKind::Block(push) = t.try_stmt(else_block.unwrap()).unwrap().kind.clone()
        else {
            panic!("a block");
        };
        t.try_stmt_mut(push[0]).unwrap().kind = TypedStmtKind::Return(None);
    };
    let unheld = |t: &mut TypedAst| {
        let inner = step_test(t);
        if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(inner[0]).unwrap().kind {
            name.name = "x".to_string();
        }
    };
    assert_eq!(
        defect_after(param, push_jumps),
        "a parameter prologue does not initialize its function's parameters"
    );
    assert_eq!(
        defect_after(param, unheld),
        "a parameter prologue does not initialize its function's parameters"
    );
    assert_eq!(
        defect_after(value, push_jumps),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
    assert_eq!(
        defect_after(value, unheld),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
    // A copy whose skip is a jump of another kind, or whose block is
    // empty, is no copy (round 3).
    let skip_jumps = |t: &mut TypedAst| {
        let copy = loops(t)[0];
        let TypedStmtKind::ForOf { body, .. } = t.try_stmt(copy).unwrap().kind.clone() else {
            panic!("a copy");
        };
        let TypedStmtKind::Block(inner) = t.try_stmt(body).unwrap().kind.clone() else {
            panic!("a block");
        };
        let TypedStmtKind::If { then_block, .. } = t.try_stmt(inner[0]).unwrap().kind.clone()
        else {
            panic!("a skip");
        };
        let TypedStmtKind::Block(jump) = t.try_stmt(then_block).unwrap().kind.clone() else {
            panic!("a block");
        };
        t.try_stmt_mut(jump[0]).unwrap().kind = TypedStmtKind::Return(None);
    };
    let emptied = |t: &mut TypedAst| {
        let copy = loops(t)[0];
        let TypedStmtKind::ForOf { body, .. } = t.try_stmt(copy).unwrap().kind.clone() else {
            panic!("a copy");
        };
        t.try_stmt_mut(body).unwrap().kind = TypedStmtKind::Block(Vec::new());
    };
    assert_eq!(
        defect_after(copied, skip_jumps),
        "a parameter prologue does not initialize its function's parameters"
    );
    assert_eq!(
        defect_after(copied, emptied),
        "a parameter prologue does not initialize its function's parameters"
    );
    assert_eq!(
        defect_after(in_value, skip_jumps),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
    assert_eq!(
        defect_after(in_value, emptied),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
}

#[test]
fn a_parameter_prologue_is_valid_and_each_defect_found() {
    use submilli_front_end::DefaultValue;
    // `a` is initialized from its argument, `b` from its default.
    let source = "function f(a: number, b: number = a + 1): number { return b; }";
    assert_eq!(defect_after(source, |_| {}), "valid");
    // The count: past the parameters, past the block, and a prologue of a
    // function with no default.
    assert_eq!(
        defect_after(source, |t| {
            let (body, _) = prologue_of(t);
            t.parameter_default_prologues.insert(body, 1);
        }),
        "a parameter prologue does not initialize its function's parameters"
    );
    assert_eq!(
        defect_after(source, |t| {
            let (body, statements) = prologue_of(t);
            t.parameter_default_prologues
                .insert(body, statements.len() + 1);
            let first = t.functions[0].params[0].clone();
            t.functions[0].params.push(first.clone());
            t.functions[0].params.push(first);
        }),
        "a parameter prologue is longer than its block"
    );
    assert_eq!(
        defect_after(source, |t| {
            t.functions[0].params[1].default = None;
        }),
        "a parameter prologue does not initialize its function's parameters"
    );
    // A prologue key on a block that is no body.
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            let inner = *statements.last().unwrap();
            t.parameter_default_prologues.insert(inner, 0);
        }),
        "a parameter prologue opens no function's body"
    );
    // An initialization after its block.
    assert_eq!(
        defect_after(source, |t| {
            let (body, statements) = prologue_of(t);
            let kind = t.try_stmt(statements[0]).unwrap().kind.clone();
            let later = stmt(t, kind);
            t.parameter_initializations.insert(later);
            if let TypedStmtKind::Block(statements) = &mut t.try_stmt_mut(body).unwrap().kind {
                statements[0] = later;
            }
        }),
        "a statement does not come before its parent"
    );
    // An initialization reached twice: the body opens with it again.
    assert_eq!(
        defect_after(source, |t| {
            let (body, statements) = prologue_of(t);
            if let TypedStmtKind::Block(listed) = &mut t.try_stmt_mut(body).unwrap().kind {
                listed[1] = statements[0];
            }
        }),
        "a node has two parents"
    );
    // An assignment that boxes, or installs a narrowing.
    for change in [0, 1] {
        assert_eq!(
            defect_after(source, |t| {
                let (_, statements) = prologue_of(t);
                if let TypedStmtKind::AssignLocal {
                    boxed,
                    narrowed_shadow_ty,
                    ..
                } = &mut t.try_stmt_mut(statements[0]).unwrap().kind
                {
                    match change {
                        0 => *boxed = true,
                        _ => *narrowed_shadow_ty = Some(Type::Number),
                    }
                }
            }),
            "a parameter's initialization is no assignment",
            "{change}"
        );
    }
    // A defaulted parameter's function with no prologue, a closure's too.
    assert_eq!(
        defect_after(source, |t| {
            t.parameter_default_prologues.clear();
            t.parameter_initializations.clear();
            t.parameter_inputs.clear();
        }),
        "a defaulted or a pattern's parameter's function runs no prologue"
    );
    let closure = "function f(): number { const g = (a: number = 1): number => a; return g(); }";
    assert_eq!(
        defect_after(closure, |t| {
            t.parameter_default_prologues.clear();
            t.parameter_initializations.clear();
            t.parameter_inputs.clear();
        }),
        "a defaulted or a pattern's parameter's function runs no prologue"
    );
    let plain = "function f(): number { const g = (a: number = 1): number => a; return g(); }";
    assert_eq!(
        defect_after(plain, |t| {
            let closures = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Closure { .. }));
            let value = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Number(_)))[0];
            if let TypedExprKind::Closure { body, .. } =
                &mut t.try_expr_mut(closures[0]).unwrap().kind
            {
                *body = submilli_front_end::typed_ast::ClosureBody::Expr(value);
            }
        }),
        "a defaulted or a pattern's parameter's function runs no prologue"
    );
    // A statement no initialization, or none of an assignment.
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            t.parameter_initializations.remove(&statements[0]);
        }),
        "a parameter prologue's statement is no initialization"
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            let value = initialized_value(t, statements[0]);
            t.try_stmt_mut(statements[0]).unwrap().kind = TypedStmtKind::Expr(value);
        }),
        "a parameter's initialization is no assignment"
    );
    // Another local, another type.
    for change in [0, 1] {
        assert_eq!(
            defect_after(source, |t| {
                let (_, statements) = prologue_of(t);
                if let TypedStmtKind::AssignLocal {
                    ident, target_ty, ..
                } = &mut t.try_stmt_mut(statements[0]).unwrap().kind
                {
                    match change {
                        0 => ident.name = "b".to_string(),
                        _ => *target_ty = Type::String,
                    }
                }
            }),
            "a parameter's initialization assigns another local or type",
            "{change}"
        );
    }
    // A required parameter's value is no read of its argument: another
    // name, another type, no input.
    for change in [0, 1, 2] {
        assert_eq!(
            defect_after(source, |t| {
                let (_, statements) = prologue_of(t);
                let input = initialized_value(t, statements[0]);
                match change {
                    0 => {
                        if let TypedExprKind::LocalRef { ident, .. } =
                            &mut t.try_expr_mut(input).unwrap().kind
                        {
                            ident.name = "b".to_string();
                        }
                    }
                    1 => t.try_expr_mut(input).unwrap().ty = Type::Boolean,
                    _ => {
                        t.parameter_inputs.remove(&input);
                    }
                }
            }),
            "a parameter's initialization reads no argument of it",
            "{change}"
        );
    }
    // A defaulted parameter's value: no choice, of another type, a test
    // that is no `=== undefined`, an argument not viewed as the slot less
    // `undefined`.
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            let value = initialized_value(t, statements[1]);
            t.try_expr_mut(value).unwrap().kind = TypedExprKind::Number(1.0);
        }),
        "a defaulted parameter's initialization is no choice"
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            let value = initialized_value(t, statements[1]);
            t.try_expr_mut(value).unwrap().ty = Type::Boolean;
        }),
        "a defaulted parameter's initialization is not of its slot less `undefined` or its slot"
    );
    let ternary_parts = |t: &TypedAst, statements: &[StmtId]| {
        let value = initialized_value(t, statements[1]);
        match &t.try_expr(value).unwrap().kind {
            TypedExprKind::Ternary { cond, then_, else_ } => (*cond, *then_, *else_),
            other => panic!("{other:?}"),
        }
    };
    for change in [0, 1, 2, 3] {
        assert_eq!(
            defect_after(source, |t| {
                let (_, statements) = prologue_of(t);
                let (cond, _, _) = ternary_parts(t, &statements);
                let TypedExprKind::Binary { op, rhs, .. } = t.try_expr(cond).unwrap().kind.clone()
                else {
                    panic!()
                };
                match change {
                    0 => {
                        if let TypedExprKind::Binary { op, .. } =
                            &mut t.try_expr_mut(cond).unwrap().kind
                        {
                            *op = submilli_front_end::BinOp::NotEq;
                        }
                    }
                    1 => t.try_expr_mut(rhs).unwrap().kind = TypedExprKind::Null,
                    2 => t.try_expr_mut(rhs).unwrap().ty = Type::Boolean,
                    _ => {
                        let _ = op;
                        t.try_expr_mut(cond).unwrap().ty = Type::Number;
                    }
                }
            }),
            "a defaulted parameter's test is no `=== undefined`",
            "{change}"
        );
    }
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            let (cond, _, _) = ternary_parts(t, &statements);
            t.try_expr_mut(cond).unwrap().kind = TypedExprKind::Boolean(true);
        }),
        "a defaulted parameter's test is no `=== undefined`"
    );
    for change in [0, 1, 2, 3] {
        assert_eq!(
            defect_after(source, |t| {
                let (_, statements) = prologue_of(t);
                let (_, _, otherwise) = ternary_parts(t, &statements);
                match &mut t.try_expr_mut(otherwise).unwrap().kind {
                    TypedExprKind::Cast {
                        target_ty, check, ..
                    } => match change {
                        0 => *target_ty = Type::String,
                        1 => *check = Some(Box::new(Type::Number)),
                        2 => {}
                        _ => {}
                    },
                    other => panic!("{other:?}"),
                }
                match change {
                    2 => t.try_expr_mut(otherwise).unwrap().ty = Type::Boolean,
                    3 => t.try_expr_mut(otherwise).unwrap().kind = TypedExprKind::Undefined,
                    _ => {}
                }
            }),
            "a defaulted parameter's argument is not viewed as its slot less `undefined`",
            "{change}"
        );
    }
    // The cast's value is the argument's read.
    assert_eq!(
        defect_after(source, |t| {
            let (_, statements) = prologue_of(t);
            let (_, _, otherwise) = ternary_parts(t, &statements);
            let TypedExprKind::Cast { value, .. } = t.try_expr(otherwise).unwrap().kind.clone()
            else {
                panic!()
            };
            t.parameter_inputs.remove(&value);
        }),
        "a parameter's initialization reads no argument of it"
    );
    // An argument's read outside the prologue, and a side table that names
    // nothing of a prologue.
    let read = "function f(a: number, b: number = a + 1): number { return a; }";
    assert_eq!(
        defect_after(read, |t| {
            let reads = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "a"),
            );
            let last = *reads.last().unwrap();
            t.parameter_inputs.insert(last);
        }),
        "a read of a parameter's argument outside its initialization"
    );
    assert_eq!(
        defect_after(source, |t| {
            let orphan = expr(t, TypedExprKind::Number(1.0), Type::Number);
            t.parameter_inputs.insert(orphan);
        }),
        "a parameter prologue's side table names nothing of a prologue of the tree"
    );
    assert_eq!(
        defect_after(source, |t| {
            let orphan = stmt(t, TypedStmtKind::Block(Vec::new()));
            t.parameter_initializations.insert(orphan);
        }),
        "a parameter prologue's side table names nothing of a prologue of the tree"
    );
    assert_eq!(
        defect_after(source, |t| {
            let orphan = stmt(t, TypedStmtKind::Block(Vec::new()));
            t.parameter_default_prologues.insert(orphan, 0);
        }),
        "a parameter prologue's side table names nothing of a prologue of the tree"
    );
    // The prologue's nodes are checked as every node is: a read of an
    // argument whose type, the slot's, has no runtime test.
    let unread = "function f(b: string = \"x\"): number { return 1; }";
    assert_eq!(
        defect_after(unread, |t| {
            let slot = Type::union(vec![Type::String, Type::Undefined]);
            t.runtime_type_tests.remove(&slot);
        }),
        "an expression's type has no runtime test"
    );
    // A slot of `undefined` alone holds no other value: the argument's
    // side is `undefined`.
    let only = "function f(a: undefined = undefined): number { return 1; }";
    assert_eq!(defect_after(only, |_| {}), "valid");
    // A closure's body opens with the prologue too.
    let closure = "function f(): number { const g = (a: number = 1): number => a; return g(); }";
    assert_eq!(defect_after(closure, |_| {}), "valid");
    assert_eq!(
        defect_after(closure, |t| {
            for (_, count) in t.parameter_default_prologues.iter_mut() {
                *count = 2;
            }
        }),
        "a parameter prologue does not initialize its function's parameters"
    );
    let _ = DefaultValue::Undefined;
}

#[test]
fn a_parameters_form_is_valid_and_each_defect_found() {
    use submilli_front_end::DefaultValue;
    let source = "function f(a: number, b?: string, ...rest: number[]): number { return a; }";
    assert_eq!(defect_after(source, |_| {}), "valid");
    for (change, defect) in [
        // A rest parameter not last, optional, defaulted, of no array.
        (0, "a parameter the lowering does not write"),
        (1, "a parameter the lowering does not write"),
        (2, "a parameter the lowering does not write"),
        (3, "a parameter the lowering does not write"),
        // An optional slot of no `undefined`; a default of no `undefined`,
        // or of a parameter that is not optional; boxed.
        (4, "a parameter the lowering does not write"),
        (5, "a parameter the lowering does not write"),
        (6, "a parameter the lowering does not write"),
        (7, "a parameter the lowering does not write"),
    ] {
        assert_eq!(
            defect_after(source, |t| {
                let params = &mut t.functions[0].params;
                match change {
                    0 => params[0].rest = true,
                    1 => params[2].optional = true,
                    2 => params[2].default = Some(DefaultValue::Undefined),
                    3 => params[2].ty = Type::Number,
                    4 => params[1].ty = Type::String,
                    5 => params[1].default = Some(DefaultValue::Null),
                    6 => params[0].default = Some(DefaultValue::Undefined),
                    _ => params[0].boxed = true,
                }
            }),
            defect,
            "{change}"
        );
    }
    // A rest parameter of an array that is not last.
    let arrays = "function f(a: number[], ...rest: number[]): number { return 1; }";
    assert_eq!(
        defect_after(arrays, |t| t.functions[0].params[0].rest = true),
        "a parameter the lowering does not write"
    );
    // An optional slot of `unknown` holds `undefined`.
    let unknown = "function f(a?: unknown): number { return 1; }";
    assert_eq!(defect_after(unknown, |_| {}), "valid");
}

#[test]
fn a_rest_of_a_type_parameters_type_is_valid_and_each_defect_found() {
    // INT-050: a call packs the tuple of the call's instance; anything else
    // in its place is no packed array.
    let source = "function count<T extends unknown[]>(...items: T): number { return items.length; }\nfunction main(): number { return count(1, \"a\"); }";
    assert_eq!(defect_after(source, |_| {}), "valid");
    assert_eq!(
        defect_after(source, |t| {
            let tuple =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::TupleLiteral { .. }))[0];
            t.try_expr_mut(tuple).unwrap().kind = TypedExprKind::Undefined;
        }),
        "a generic call's rest argument is no packed array"
    );
    // A rest parameter of `T` that is not last.
    let two = "function two<T extends unknown[]>(a: T, ...rest: T): number { return 1; }";
    assert_eq!(
        defect_after(two, |t| t.functions[0].params[0].rest = true),
        "a parameter the lowering does not write"
    );
    // In `T`'s scope, the copy of a spread of a value of `T`: an array
    // literal of the spread, of `unknown` elements, of the type `T`.
    let scope = "function run<T extends number[]>(...xs: T): number { const f = (...ys: T): number => ys.length; return f(...xs); }";
    assert_eq!(defect_after(scope, |_| {}), "valid");
    let copy = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::ArrayLiteral { .. })
                && matches!(e.ty, Type::TypeVar(_))
        })[0]
    };
    assert_eq!(
        defect_after(scope, |t| {
            let array = copy(t);
            if let TypedExprKind::ArrayLiteral { element_ty, .. } =
                &mut t.try_expr_mut(array).unwrap().kind
            {
                *element_ty = Type::Number;
            }
        }),
        "an array literal is no array of its elements' type"
    );
    assert_eq!(
        defect_after(scope, |t| {
            let array = copy(t);
            if let TypedExprKind::ArrayLiteral { elements, .. } =
                &mut t.try_expr_mut(array).unwrap().kind
            {
                let first = elements[0].expr_id();
                elements[0] = TypedArrayElement::Value(first);
            }
        }),
        "an array literal is no array of its elements' type"
    );
}

#[test]
fn a_generic_packages_spliced_default_is_valid_and_each_defect_found() {
    // INT-050: `collect<T>(xs: T[] = [])` left out splices `[]` of the
    // callee's slot `T[]`; of another element type, it is not its slot's;
    // one of a type parameter in the caller's scope is checked as any
    // argument is.
    let mut package = kit();
    package.values.extend([kit_value(
        "collect",
        kit_name("collect"),
        submilli_front_end::ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::unconstrained(vec!["T".to_string()]),
            params: vec![submilli_front_end::Param::with_default(
                "xs",
                Type::Array(Box::new(Type::TypeVar("T".to_string()))),
                submilli_front_end::DefaultValue::EmptyArray,
            )],
            ret: Type::Number,
            type_predicate: None,
            doc: None,
        },
    )]);
    package.values.extend([kit_value(
        "pair",
        kit_name("pair"),
        submilli_front_end::ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::unconstrained(vec!["T".to_string(), "U".to_string()]),
            params: vec![
                submilli_front_end::Param::with_default(
                    "a",
                    Type::Array(Box::new(Type::TypeVar("T".to_string()))),
                    submilli_front_end::DefaultValue::EmptyArray,
                ),
                submilli_front_end::Param::with_default(
                    "b",
                    Type::Array(Box::new(Type::TypeVar("U".to_string()))),
                    submilli_front_end::DefaultValue::EmptyArray,
                ),
            ],
            ret: Type::Number,
            type_predicate: None,
            doc: None,
        },
    )]);
    let source = "import * as kit from \"@acme/kit\";\nfunction main(): number { return kit.collect() + kit.collect<string>() + kit.pair<number, string>(); }";
    let (mut typed_ast, externals) = match lowered_with_externals(source, &[package]).0 {
        Ok(Ok(lowered)) => lowered,
        other => panic!("{source}: {other:?}"),
    };
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let spliced = expression_ids(
        &typed_ast,
        |e| matches!(&e.kind, TypedExprKind::ArrayLiteral { elements, .. } if elements.is_empty()),
    )[0];
    let original = typed_ast.try_expr(spliced).unwrap().clone();
    if let TypedExprKind::ArrayLiteral { element_ty, .. } =
        &mut typed_ast.try_expr_mut(spliced).unwrap().kind
    {
        *element_ty = Type::Number;
    }
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a spliced default is not of its parameter's slot"
    );
    *typed_ast.try_expr_mut(spliced).unwrap() = original.clone();
    // Of a type no runtime test is recorded for.
    let mut untested = typed_ast.clone();
    untested.runtime_type_tests.remove(original.ty.peel());
    assert_eq!(
        defect_with(&untested, &externals),
        "an expression's type has no runtime test"
    );
    // Of the other parameter's slot (`pair`'s `U[]` at `a`).
    let pair: Vec<ExprId> = expression_ids(
        &typed_ast,
        |e| matches!(&e.kind, TypedExprKind::ArrayLiteral { elements, .. } if elements.is_empty()),
    )
    .into_iter()
    .skip(2)
    .collect();
    let (first, second) = (
        typed_ast.try_expr(pair[0]).unwrap().clone(),
        typed_ast.try_expr(pair[1]).unwrap().clone(),
    );
    let mut swapped = typed_ast.clone();
    *swapped.try_expr_mut(pair[0]).unwrap() = submilli_front_end::typed_ast::TypedExpr {
        span: first.span,
        ..second.clone()
    };
    *swapped.try_expr_mut(pair[1]).unwrap() = submilli_front_end::typed_ast::TypedExpr {
        span: second.span,
        ..first
    };
    assert_eq!(
        defect_with(&swapped, &externals),
        "a spliced default is not of its parameter's slot"
    );
    // Of a slot the callee does not declare (a foreign type parameter).
    let e = typed_ast.try_expr_mut(spliced).unwrap();
    e.kind = TypedExprKind::ArrayLiteral {
        elements: Vec::new(),
        element_ty: Type::TypeVar("Z".to_string()),
    };
    e.ty = Type::Array(Box::new(Type::TypeVar("Z".to_string())));
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a spliced default is not of its parameter's slot"
    );
    *typed_ast.try_expr_mut(spliced).unwrap() = original;
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn a_generic_calls_packed_rest_is_of_its_callees_declared_elements() {
    let source = "function count<T>(...items: T[]): number { return items.length; }\nfunction main(): number { return count(1, 2); }";
    assert_eq!(defect_after(source, |_| {}), "valid");
    // (The callee reads no `T[]`, so the array's type is its alone.)
    let unread = "function count<T>(...items: T[]): number { return 1; }\nfunction main(): number { return count(1, 2); }";
    let packed = |t: &TypedAst| {
        expression_ids(t, |e| matches!(e.kind, TypedExprKind::ArrayLiteral { .. }))[0]
    };
    // Of the caller's own elements, a type the callee does not declare.
    assert_eq!(
        defect_after(source, |t| {
            let array = packed(t);
            let e = t.try_expr_mut(array).unwrap();
            e.ty = Type::Array(Box::new(Type::Number));
            if let TypedExprKind::ArrayLiteral { element_ty, .. } = &mut e.kind {
                *element_ty = Type::Number;
            }
        }),
        "a generic call's rest argument is no array of its callee's declared elements"
    );
    assert_eq!(
        defect_after(source, |t| {
            let array = packed(t);
            if let TypedExprKind::ArrayLiteral { element_ty, .. } =
                &mut t.try_expr_mut(array).unwrap().kind
            {
                *element_ty = Type::Number;
            }
        }),
        "a generic call's rest argument is no array of its callee's declared elements"
    );
    // An array after its call.
    assert_eq!(
        defect_after(source, |t| {
            let array = packed(t);
            let copy = t.try_expr(array).unwrap().clone();
            let later = bare_expr(t, copy.kind, copy.ty);
            let calls = expression_ids(t, |e| matches!(e.kind, TypedExprKind::GenericCall { .. }));
            if let TypedExprKind::GenericCall { args, .. } =
                &mut t.try_expr_mut(calls[0]).unwrap().kind
            {
                args[0].expr = later;
            }
        }),
        "an expression does not come before its parent"
    );
    // With a spread, or no array at all.
    assert_eq!(
        defect_after(source, |t| {
            let array = packed(t);
            if let TypedExprKind::ArrayLiteral { elements, .. } =
                &mut t.try_expr_mut(array).unwrap().kind
            {
                let first = elements[0].expr_id();
                elements[0] = TypedArrayElement::Spread(first);
            }
        }),
        "a generic call's rest argument is no array of its callee's declared elements"
    );
    assert_eq!(
        defect_after(source, |t| {
            let array = packed(t);
            t.try_expr_mut(array).unwrap().kind = TypedExprKind::Undefined;
        }),
        "a generic call's rest argument is no packed array"
    );
    // One argument too many or too few.
    for change in [0, 1] {
        assert_eq!(
            defect_after(source, |t| {
                let calls =
                    expression_ids(t, |e| matches!(e.kind, TypedExprKind::GenericCall { .. }));
                let extra = expr(t, TypedExprKind::Number(3.0), Type::Number);
                if let TypedExprKind::GenericCall { args, .. } =
                    &mut t.try_expr_mut(calls[0]).unwrap().kind
                {
                    match change {
                        0 => args.insert(
                            0,
                            submilli_front_end::typed_ast::GenericArgument {
                                expr: extra,
                                is_generic: false,
                            },
                        ),
                        _ => args.clear(),
                    }
                }
            }),
            "a call's arguments do not match its parameters",
            "{change}"
        );
    }
    // The array's type is the callee's slot, its elements' too.
    assert_eq!(
        defect_after(source, |t| {
            let array = packed(t);
            t.try_expr_mut(array).unwrap().ty = Type::Array(Box::new(Type::Number));
        }),
        "a generic call's rest argument is no array of its callee's declared elements"
    );
    // The array's type has its runtime test.
    assert_eq!(
        defect_after(unread, |t| {
            let array = packed(t);
            let ty = t.try_expr(array).unwrap().ty.clone();
            t.runtime_type_tests.remove(&ty);
        }),
        "an expression's type has no runtime test"
    );
}

/// The defect of `source`'s tree after its one `1` is made a read of the
/// local `name`.
fn defect_reading_at_one(source: &str, name: &str) -> String {
    defect_after(source, |typed_ast| {
        let ones = expression_ids(
            typed_ast,
            |e| matches!(e.kind, TypedExprKind::Number(value) if value == 1.0),
        );
        assert_eq!(ones.len(), 1, "{source}");
        typed_ast.try_expr_mut(ones[0]).unwrap().kind = TypedExprKind::LocalRef {
            ident: ident(name),
            boxed: false,
        };
    })
}

#[test]
fn a_closure_may_use_a_local_of_a_block_around_it_declared_after_it() {
    // CD-014 (INT-040): a local's scope is its whole block for the
    // closures in it, the closure's own block or one around it, from a
    // nested function and from a closure in a closure.
    for source in [
        "function main(): number { const g = (): number => x; const x = 2; return g(); }",
        "function main(): number { function g(): number { return x; } let x = 2; x++; return g(); }",
        "function main(): number { const set = (v: number): void => { x = v; }; let x = 2; set(3); return x; }",
        "function main(): number { let r = (): number => 0; { r = (): number => x; } const x = 2; return r(); }",
        "function main(): number { const g = (): (() => number) => () => x; const x = 2; return g()(); }",
    ] {
        assert_eq!(defect_after(source, |_| {}), "valid", "{source}");
    }
    assert_eq!(
        defect_reading_at_one(
            "function main(): number { const g = (): number => 1; const y = 2; return g() + y; }",
            "y"
        ),
        "valid"
    );
    assert_eq!(
        defect_reading_at_one(
            "function main(): number { const g = (): number => { const h = (): number => 1; const w = 3; return h() + w; }; return g(); }",
            "w"
        ),
        "valid"
    );
    // Not a use in the frame before the declaration (the pin's TS2448), a
    // closure's use of a local of a block that is not around it, before
    // or after the closure, nor a parameter's default's use of a local of
    // its function's body.
    let out_of_scope = "a local is used outside its scope";
    for (source, name) in [
        (
            "function main(): number { const a = 1; const x = 2; return a + x; }",
            "x",
        ),
        (
            "function main(): number { const g = (): number => 1; { const y = 2; } return g(); }",
            "y",
        ),
        (
            "function main(): number { { const y = 2; } const g = (): number => 1; return g(); }",
            "y",
        ),
        (
            "function f(a: () => number = (): number => 1): number { const z = 2; return a() + z; }\nfunction main(): number { return f(); }",
            "z",
        ),
    ] {
        assert_eq!(
            defect_reading_at_one(source, name),
            out_of_scope,
            "{source}"
        );
    }
}

#[test]
fn the_forms_of_spread_arguments_are_valid_and_each_defect_found() {
    // INT-044: a spread into fixed parameters (the array of the call's
    // arguments, read by position), before a rest parameter (its tail),
    // into a rest parameter's array, and into no parameter.
    let fixed = "function two(a: number, b?: number): number { return a; }\nfunction main(t: [number, number]): number { return two(...t); }";
    let tail = "function tail(a: number, ...r: number[]): number { return a; }\nfunction main(t: [number, number]): number { return tail(...t, 3); }";
    let packed = "function main(xs: number[]): number { return Math.max(1, ...xs); }";
    let none = "function none(): number { return 1; }\nfunction main(e: []): number { return none(...e); }";
    for source in [fixed, tail, packed, none] {
        assert_eq!(defect_after(source, |_| {}), "valid", "{source}");
    }
    let reads =
        |t: &TypedAst| -> Vec<ExprId> { t.call_spread_index_reads.iter().copied().collect() };
    let source_of =
        |t: &TypedAst| -> ExprId { *t.tuple_call_spread_sources.iter().next().unwrap() };
    // A read of an array the tree does not list as a call's arguments.
    assert_eq!(
        defect_after(fixed, |t| {
            let source = source_of(t);
            t.tuple_call_spread_sources.remove(&source);
        }),
        "a read of a call's arguments reads no array of them"
    );
    // An array of a call's arguments that is no array of `unknown`
    // elements.
    assert_eq!(
        defect_after(fixed, |t| {
            let source = source_of(t);
            if let TypedExprKind::ArrayLiteral { element_ty, .. } =
                &mut t.try_expr_mut(source).unwrap().kind
            {
                *element_ty = Type::Number;
            }
        }),
        "a call's arguments are no array of `unknown` elements"
    );
    // A read at no whole position.
    assert_eq!(
        defect_after(fixed, |t| {
            let read = reads(t)[0];
            let index = match &t.try_expr(read).unwrap().kind {
                TypedExprKind::IndexAccess { index, .. } => *index,
                other => panic!("{other:?}"),
            };
            t.try_expr_mut(index).unwrap().kind = TypedExprKind::Number(0.5);
        }),
        "a read of a call's arguments is at no position"
    );
    // The array of one call's arguments read by another call: the second
    // call's reads made reads of the first's array.
    let two_calls = "function two(a: number, b?: number): number { return a; }\nfunction main(t: [number, number]): number { return two(...t) + two(...t); }";
    assert_eq!(
        defect_after(two_calls, |t| {
            let sources: Vec<ExprId> = t.tuple_call_spread_sources.iter().copied().collect();
            for read in reads(t) {
                if let TypedExprKind::IndexAccess { receiver, .. } =
                    &mut t.try_expr_mut(read).unwrap().kind
                    && *receiver == sources[1]
                {
                    *receiver = sources[0];
                }
            }
        }),
        "a call's arguments are read by another call"
    );
    // A tail that is no `slice` from a position to `Infinity`.
    let slice = |t: &TypedAst| -> ExprId {
        expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::MethodCall { receiver, .. } if t.tuple_call_spread_sources.contains(receiver)),
        )[0]
    };
    assert_eq!(
        defect_after(tail, |t| {
            let call = slice(t);
            if let TypedExprKind::MethodCall { member, .. } =
                &mut t.try_expr_mut(call).unwrap().kind
            {
                *member = Member::Named(ident("splice"));
            }
        }),
        "a call's rest arguments are no tail of its arguments"
    );
    // By a private name (CD-028, INT-130's), which the lowering does not
    // write.
    assert_eq!(
        defect_after(tail, |t| {
            let call = slice(t);
            if let TypedExprKind::MethodCall { private_name, .. } =
                &mut t.try_expr_mut(call).unwrap().kind
            {
                *private_name = Some(name("P"));
            }
        }),
        "a private name, which the lowering does not write"
    );
    assert_eq!(
        defect_after(tail, |t| {
            let call = slice(t);
            let end = match &t.try_expr(call).unwrap().kind {
                TypedExprKind::MethodCall { args, .. } => args[1],
                other => panic!("{other:?}"),
            };
            t.try_expr_mut(end).unwrap().kind = TypedExprKind::Number(9.0);
        }),
        "a call's rest arguments are no tail of its arguments"
    );
    assert_eq!(
        defect_after(tail, |t| {
            let call = slice(t);
            t.try_expr_mut(call).unwrap().ty = Type::Number;
        }),
        "a call's rest arguments are no tail of its arguments"
    );
    // A spread into a package's rest parameter whose source the tree does
    // not list, and a listed source that is no such spread.
    assert_eq!(
        defect_after(packed, |t| t.call_spread_values.clear()),
        "a packed rest argument holds a spread"
    );
    assert_eq!(
        defect_after(packed, |t| {
            let extra = bare_expr(t, TypedExprKind::Number(1.0), Type::Number);
            t.call_spread_values.insert(extra);
        }),
        "a spread table lists no source of a rest parameter's array"
    );
    // A table that lists no node of the tree.
    assert_eq!(
        defect_after(fixed, |t| {
            let extra = bare_expr(t, TypedExprKind::Number(1.0), Type::Number);
            t.call_spread_index_reads.insert(extra);
        }),
        "a spread table lists no expression of the tree"
    );
    // A table that lists a node of the tree in no role of its own: an
    // array literal no call reads its arguments from, and a read that is
    // no position's.
    let literal = "function two(a: number, b?: number): number { return a; }\nfunction main(t: [number, number]): number { const xs = [1, 2]; return two(...t) + xs.length; }";
    assert_eq!(
        defect_after(literal, |t| {
            let other = expression_ids(t, |e| matches!(e.kind, TypedExprKind::ArrayLiteral { .. }))
                .into_iter()
                .find(|id| !t.tuple_call_spread_sources.contains(id))
                .unwrap();
            t.tuple_call_spread_sources.insert(other);
        }),
        "a spread table lists an expression of the tree in no role of its own"
    );
    assert_eq!(
        defect_after(literal, |t| {
            let read = expression_ids(t, |e| {
                matches!(
                    e.kind,
                    TypedExprKind::FieldAccess { .. }
                        | TypedExprKind::InterfacePropertyAccess { .. }
                        | TypedExprKind::MethodCall { .. }
                        | TypedExprKind::GenericMethodCall { .. }
                )
            })
            .into_iter()
            .next()
            .unwrap();
            t.call_spread_index_reads.insert(read);
        }),
        "a spread table lists an expression of the tree in no role of its own"
    );
    // A read of a call's arguments that is no argument of a call, and a
    // tail that reads them first.
    let added = "function two(a: number, b?: number): number { return a; }\nfunction main(t: [number, number]): number { return two(...t) + 1; }";
    assert_eq!(
        defect_after(added, |t| {
            let read = reads(t)[0];
            let sum = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Binary { .. }))[0];
            if let TypedExprKind::Binary { lhs, .. } = &mut t.try_expr_mut(sum).unwrap().kind {
                *lhs = read;
            }
        }),
        "a read of a call's arguments is in no call"
    );
    assert_eq!(
        defect_after(tail, |t| {
            let call = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Call { .. }))
                .into_iter()
                .find(|id| matches!(&t.try_expr(*id).unwrap().kind, TypedExprKind::Call { args, .. } if args.len() == 2))
                .unwrap();
            if let TypedExprKind::Call { args, .. } = &mut t.try_expr_mut(call).unwrap().kind {
                args.swap(0, 1);
            }
        }),
        "a call's rest arguments are read before its fixed ones"
    );
    // The written arguments of a call that passes none are its children.
    assert_eq!(
        defect_after(none, |t| {
            let later = bare_expr(t, TypedExprKind::Number(1.0), Type::Number);
            for list in t.authored_arguments.values_mut() {
                list[0] = TypedArrayElement::Spread(later);
            }
        }),
        "an expression does not come before its parent"
    );
}

#[test]
fn the_choice_of_a_spread_argument_is_valid_and_each_defect_found() {
    // INT-155: the argument at a position, or the default of a built-in's
    // parameter where the arguments end before it.
    const DEFECT: &str = "a choice of a call's argument tests no length of its arguments";
    let source = "function main(xs: number[], t: [number, number?]): number { return xs.lastIndexOf(...t); }";
    let choice = |t: &TypedAst| -> (ExprId, ExprId, ExprId) {
        let id = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Ternary { .. }))[0];
        match &t.try_expr(id).unwrap().kind {
            TypedExprKind::Ternary { cond, then_, .. } => (id, *cond, *then_),
            other => panic!("{other:?}"),
        }
    };
    let operands = |t: &TypedAst| -> (ExprId, ExprId) {
        let (_, cond, _) = choice(t);
        match &t.try_expr(cond).unwrap().kind {
            TypedExprKind::Binary { lhs, rhs, .. } => (*lhs, *rhs),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(defect_after(source, |_| {}), "valid");
    // Another test, position, operand or member.
    assert_eq!(
        defect_after(source, |t| {
            let (_, cond, _) = choice(t);
            if let TypedExprKind::Binary { op, .. } = &mut t.try_expr_mut(cond).unwrap().kind {
                *op = submilli_front_end::BinOp::Le;
            }
        }),
        DEFECT
    );
    assert_eq!(
        defect_after(source, |t| {
            let (position, _) = operands(t);
            t.try_expr_mut(position).unwrap().kind = TypedExprKind::Number(0.0);
        }),
        DEFECT
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, length) = operands(t);
            t.try_expr_mut(length).unwrap().kind = TypedExprKind::Number(2.0);
        }),
        DEFECT
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, length) = operands(t);
            let other = bare_expr(t, TypedExprKind::Undefined, Type::Undefined);
            if let TypedExprKind::InterfacePropertyAccess { receiver, .. } =
                &mut t.try_expr_mut(length).unwrap().kind
            {
                *receiver = other;
            }
        }),
        DEFECT
    );
    // A choice that is no argument of the call.
    let added = "function main(xs: number[], t: [number, number?]): number { return xs.lastIndexOf(...t) + 1; }";
    assert_eq!(
        defect_after(added, |t| {
            let (id, _, _) = choice(t);
            let sum = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::Binary { op, .. } if *op == submilli_front_end::BinOp::Add),
            )[0];
            if let TypedExprKind::Binary { lhs, .. } = &mut t.try_expr_mut(sum).unwrap().kind {
                *lhs = id;
            }
        }),
        "a read of a call's arguments is in no call"
    );
}

#[test]
fn the_rest_parameters_of_tuples_and_aliases_are_valid_and_each_defect_found() {
    // INT-044: a rest parameter holds an array, an alias of one or a
    // tuple, and nothing else.
    let tuple = "function k(...args: [number, string?]): number { return 1; }\nfunction main(): number { return k(1); }";
    let alias = "type A = number[];\nfunction n(...xs: A): number { return 1; }\nfunction main(): number { return n(1, 2); }";
    for source in [tuple, alias] {
        assert_eq!(defect_after(source, |_| {}), "valid", "{source}");
        assert_eq!(
            defect_after(source, |t| {
                let function = t
                    .functions
                    .iter_mut()
                    .find(|function| function.params.first().is_some_and(|param| param.rest))
                    .unwrap();
                function.params[0].ty = Type::Number;
            }),
            "a parameter the lowering does not write",
            "{source}"
        );
    }
    // A generic call's tuple of the written arguments, of the rest slot's
    // positions' types.
    let generic = "function g<T>(...args: [T, number]): number { return 1; }\nfunction main(): number { return g(\"a\", 1); }";
    assert_eq!(defect_after(generic, |_| {}), "valid");
    assert_eq!(
        defect_after(generic, |t| {
            let tuple =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::TupleLiteral { .. }))[0];
            let e = t.try_expr_mut(tuple).unwrap();
            e.ty = Type::Tuple(submilli_front_end::types::TupleType {
                variadic: None,
                elements: vec![Type::String, Type::Number],
                optional: 0,
            });
            if let TypedExprKind::TupleLiteral { element_types, .. } = &mut e.kind {
                *element_types = vec![Type::String, Type::Number];
            }
        }),
        "a generic call's rest argument is no array of its callee's declared elements"
    );
}

#[test]
fn a_generic_closure_is_valid_and_each_defect_found() {
    // A generic closure (INT-038): its own type parameters are its type's
    // by position, named as none in scope is, in scope in its signature
    // and body and nowhere else; a closure inside it lists them.
    let source = "function f<T>(v: T): number { const g = <U>(u: U, t: T): number => { const inner = (w: U): U => w; const kept: U = inner(u); return kept === u ? 1 : 0; }; return g(1, v); }";
    let closures = |t: &TypedAst| closure_ids(t, |_, _| true);
    let generic = |t: &TypedAst| {
        closure_ids(
            t,
            |t, id| matches!(&t.try_expr(id).unwrap().kind, TypedExprKind::Closure { generics, .. } if !generics.is_empty()),
        )[0]
    };
    assert_eq!(defect_after(source, |_| {}), "valid");
    // Its own type parameter named as the function's, its type and
    // signature with it: a name in scope.
    assert_eq!(
        defect_after(source, |t| {
            let id = generic(t);
            change_closure(t, id, |e| {
                let TypedExprKind::Closure {
                    generics,
                    params,
                    return_type,
                    ..
                } = &mut e.kind
                else {
                    panic!("no closure");
                };
                let own = generics.names[0].clone();
                let rename = |ty: &Type| {
                    submilli_front_end::type_size::substitute_type_vars(ty, &|name| {
                        (name == own).then(|| Type::TypeVar("T".to_string()))
                    })
                };
                generics.names[0] = "T".to_string();
                for param in params.iter_mut() {
                    param.ty = rename(&param.ty);
                }
                *return_type = rename(return_type);
                if let Type::Function {
                    generics, params, ..
                } = &mut e.ty
                {
                    generics.names[0] = "T".to_string();
                    for param in params.iter_mut() {
                        *param = rename(param);
                    }
                }
            });
            // The renamed type has its runtime test.
            let ty = t.try_expr(id).unwrap().ty.clone();
            t.runtime_type_tests
                .insert(ty.clone(), FieldNarrowingTest::Shape(ty));
        }),
        "a closure's type parameter is named as one in scope"
    );
    // Its own type parameter renamed alone: no longer its type's.
    assert_eq!(
        defect_after(source, |t| {
            let id = generic(t);
            change_closure(t, id, |e| {
                if let TypedExprKind::Closure { generics, .. } = &mut e.kind {
                    generics.names[0] = "V".to_string();
                }
            });
        }),
        "a closure is not of the type of its signature"
    );
    // Two type parameters where its type has one.
    assert_eq!(
        defect_after(source, |t| {
            let id = generic(t);
            change_closure(t, id, |e| {
                if let TypedExprKind::Closure { generics, .. } = &mut e.kind {
                    generics.names.push("V".to_string());
                }
            });
        }),
        "a closure is not of the type of its signature"
    );
    // The closure inside it lists the type parameters in scope, its own
    // among them; one that leaves them out is a defect.
    assert_eq!(
        defect_after(source, |t| {
            let inner = closures(t)
                .into_iter()
                .find(|id| {
                    matches!(&t.try_expr(*id).unwrap().kind, TypedExprKind::Closure { runtime_generics, .. } if runtime_generics.len() == 2)
                })
                .unwrap();
            change_closure(t, inner, |e| {
                if let TypedExprKind::Closure {
                    runtime_generics, ..
                } = &mut e.kind
                {
                    runtime_generics.retain(|name| name == "T");
                }
            });
        }),
        "a closure does not list the type parameters in scope"
    );
    // A type that names its own type parameter outside it.
    assert_eq!(
        defect_after(source, |t| {
            let id = generic(t);
            let own = match &t.try_expr(id).unwrap().kind {
                TypedExprKind::Closure { generics, .. } => generics.names[0].clone(),
                other => panic!("no closure: {other:?}"),
            };
            let call = expression_ids(t, |e| {
                matches!(e.kind, TypedExprKind::CallClosure { .. }) && e.ty == Type::Number
            });
            let last = *call.last().unwrap();
            t.try_expr_mut(last).unwrap().ty = Type::TypeVar(own.clone());
            t.runtime_type_tests
                .insert(Type::TypeVar(own), FieldNarrowingTest::Representation);
        }),
        "a type names a type parameter outside its scope"
    );
}

#[test]
fn a_generic_value_held_at_a_plain_function_type_unconverted_is_a_defect() {
    // A value of a generic function type reaches a plain function type
    // only through `InstantiateFunction` (INT-038): a local's, a branch's,
    // an element's.
    let message = "a value of a generic function type is held at a plain function type";
    // Each `InstantiateFunction` of the tree replaced, where its parent
    // holds it, by the value it converts.
    let unconverted = |t: &mut TypedAst| {
        let pairs: Vec<(ExprId, ExprId)> = expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::InstantiateFunction { .. })
        })
        .into_iter()
        .filter_map(|id| match &t.try_expr(id).unwrap().kind {
            TypedExprKind::InstantiateFunction { value, .. } => Some((id, *value)),
            _ => None,
        })
        .collect();
        let swap = |id: &mut ExprId| {
            if let Some((_, value)) = pairs.iter().find(|(converted, _)| converted == id) {
                *id = *value;
            }
        };
        for index in 0..t.exprs_len() {
            let expr_id = ExprId(u32::try_from(index).unwrap());
            match &mut t.try_expr_mut(expr_id).unwrap().kind {
                TypedExprKind::Ternary { then_, else_, .. } => {
                    swap(then_);
                    swap(else_);
                }
                TypedExprKind::ArrayLiteral { elements, .. } => {
                    for element in elements.iter_mut() {
                        if let TypedArrayElement::Value(value) = element {
                            swap(value);
                        }
                    }
                }
                TypedExprKind::Call { args, .. } | TypedExprKind::CallClosure { args, .. } => {
                    for arg in args.iter_mut() {
                        swap(arg);
                    }
                }
                TypedExprKind::Closure {
                    body: submilli_front_end::typed_ast::ClosureBody::Expr(value),
                    ..
                } => swap(value),
                _ => {}
            }
        }
        for index in 0..t.stmts_len() {
            let stmt_id = StmtId(u32::try_from(index).unwrap());
            match &mut t.try_stmt_mut(stmt_id).unwrap().kind {
                TypedStmtKind::Const { value, .. }
                | TypedStmtKind::Let { value, .. }
                | TypedStmtKind::AssignLocal { value, .. }
                | TypedStmtKind::Return(Some(value)) => swap(value),
                _ => {}
            }
        }
    };
    let prelude = "function id<T>(x: T): T { return x; }\nfunction inc(x: number): number { return x + 1; }\nfunction apply(g: (x: number) => number): number { return g(1); }\nfunction give(): (x: number) => number { return id; }\n";
    for body in [
        "return apply(id);",
        "let later: (x: number) => number = inc; later = id; return later(1);",
        "return give()(1);",
        "const h = (f: (x: number) => number): number => f(1); return h(id);",
        "const mk = (): ((x: number) => number) => id; return mk()(1);",
        "const f: (x: number) => number = id; return f(1);",
        "const c = Math.random() < 2; const f = c ? id : inc; return f(1);",
        "const fs = [id, inc]; return fs[0](1);",
    ] {
        let source = format!("{prelude}function main(): number {{ {body} }}");
        assert_eq!(defect_after(&source, unconverted), message, "{body}");
    }
}

#[test]
fn a_generic_value_held_at_a_generic_type_of_other_type_parameters_is_a_defect() {
    // A branch of a generic function type at a ternary of another count or
    // other bounds of type parameters (INT-038); of the same by position,
    // under other names, valid.
    let pair = Type::Function {
        generics: GenericParameters::unconstrained(vec!["A".to_string(), "B".to_string()]),
        params: vec![Type::TypeVar("A".to_string())],
        optional: 0,
        ret: Box::new(Type::TypeVar("A".to_string())),
        predicate: None,
        has_rest: false,
    };
    let ternary = |branch: Type| {
        move |t: &mut TypedAst| {
            let cond = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            let reference = |t: &mut TypedAst, ty: Type| {
                expr(
                    t,
                    TypedExprKind::FunctionRef {
                        mangled: name("f"),
                        name: ident("f"),
                    },
                    ty,
                )
            };
            let then_ = reference(t, generic_identity("U"));
            let else_ = reference(t, branch);
            expr(
                t,
                TypedExprKind::Ternary { cond, then_, else_ },
                generic_identity("U"),
            )
        }
    };
    assert_eq!(defect_of_value(ternary(generic_identity("V"))), "valid");
    assert_eq!(
        defect_of_value(ternary(pair)),
        "a value of a generic function type is held at a generic function type of other type parameters"
    );
}

#[test]
fn a_held_instance_of_an_assignment_used_as_a_value_is_valid_and_each_defect_found() {
    // `const g = (a = id)` (INT-048): `#assigned_n` holds the generic value,
    // `#instance_m` its instance, which the write reads. An instance of
    // another value, or no instance at all of a generic value held at a
    // plain target, is a defect.
    let source = "function id<T>(x: T): T { return x; }\nfunction main(): number { let a: (x: number) => number = (x) => 0; const g = (a = id); return a(1) + g(2); }";
    let instance = |t: &TypedAst| {
        statement_ids(
            t,
            |s| matches!(s, TypedStmtKind::Const { name, .. } if name.name.starts_with("#instance_")),
        )[0]
    };
    // The instance of another value than the held one.
    assert_eq!(
        defect_after(source, |t| {
            let held = instance(t);
            let other = expr(
                t,
                TypedExprKind::FunctionRef {
                    mangled: name("id"),
                    name: ident("id"),
                },
                generic_identity("U"),
            );
            let TypedStmtKind::Const { value, .. } = &t.try_stmt(held).unwrap().kind else {
                panic!("no held instance");
            };
            let value = *value;
            if let TypedExprKind::InstantiateFunction { value: read, .. } =
                &mut t.try_expr_mut(value).unwrap().kind
            {
                *read = other;
            }
        }),
        "a held instance is not of the assignment's value"
    );
    // An instance that is no instantiation.
    assert_eq!(
        defect_after(source, |t| {
            let held = instance(t);
            let one = expr(t, TypedExprKind::Number(1.0), Type::Number);
            if let TypedStmtKind::Const { value, .. } = &mut t.try_stmt_mut(held).unwrap().kind {
                *value = one;
            }
        }),
        "a held instance is no instantiation"
    );
    // No instance: the held generic value written straight into the plain
    // local.
    assert_eq!(
        defect_after(source, |t| {
            let held = instance(t);
            let stmts: Vec<StmtId> = (0..t.exprs_len())
                .filter_map(|index| {
                    match &t
                        .try_expr(ExprId(u32::try_from(index).unwrap()))
                        .unwrap()
                        .kind
                    {
                        TypedExprKind::Sequence { stmts, .. } if stmts.contains(&held) => {
                            Some(stmts.clone())
                        }
                        _ => None,
                    }
                })
                .next()
                .unwrap();
            let assigned = stmts[0];
            let TypedStmtKind::Const {
                name: held_name, ..
            } = &t.try_stmt(assigned).unwrap().kind
            else {
                panic!("no held value");
            };
            let held_name = held_name.clone();
            let write = stmts[2];
            let read = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: held_name,
                    boxed: false,
                },
                generic_identity("U"),
            );
            if let TypedStmtKind::AssignLocal { value, .. } =
                &mut t.try_stmt_mut(write).unwrap().kind
            {
                *value = read;
            }
            for index in 0..t.exprs_len() {
                if let TypedExprKind::Sequence { stmts, .. } = &mut t
                    .try_expr_mut(ExprId(u32::try_from(index).unwrap()))
                    .unwrap()
                    .kind
                {
                    stmts.retain(|stmt| *stmt != held);
                }
            }
        }),
        "a value of a generic function type is held at a plain function type"
    );
}

#[test]
fn every_place_a_value_flows_is_one_the_lowering_recognizes_or_unrecognized() {
    // The fail-safe default (D-339): `generic_conversions::flow_place` of
    // each read of a value, named apart (`v0` to `v18`): a place where no
    // function it holds is called through another type, a composite of a
    // contextual type, a spread argument, a slot (a thrown value's is the
    // catch variable's type, `unknown` under `strict`, INT-056), or
    // unrecognized (where a value that may hold a generic function is
    // refused: an `export default`, which reaches no slot; the lowering
    // refuses the statement for its syntax today).
    use crate::generic_conversions::{FlowPlace, flow_place};
    let parameters: Vec<String> = (0..19).map(|index| format!("v{index}: A")).collect();
    let source = format!(
        "interface A {{\n  f: <T>(x: T) => T;\n}}\nfunction take(a: A): number {{\n  return 0;\n}}\nfunction rest(...as: A[]): number {{\n  return 0;\n}}\nfunction f({}, c: boolean): number {{\n  v0;\n  if (v1) {{\n  }}\n  const t = typeof v2;\n  const e = v3 === v3;\n  v4.f(1);\n  const s = `${{v5}}`;\n  take(v6);\n  const xs = [v7];\n  const ys: A[] = [v8];\n  const o = {{ v9 }};\n  rest(...[v10]);\n  rest(...ys, ...[v11]);\n  const w = c ? v12 : v12;\n  const z: A = (v13);\n  // @ts-ignore\n  take(v6, v14);\n  if (c) {{\n    throw v15;\n  }}\n  const u: A = v16 ?? v16;\n  const n = !v17;\n  return v18 === v18 ? 1 : 0;\n}}\nconst g: A = null!;\nexport default g;\n",
        parameters.join(", ")
    );
    let place = |text: &str| {
        let (places, _, _) = at_nodes(
            &source,
            submilli_options(),
            (SyntaxKind::Identifier, text),
            |checker, ast, node| {
                // (Reads only, not the parameters' names.)
                if node.parent(ast).kind(ast) == SyntaxKind::Parameter {
                    return None;
                }
                let place = flow_place(checker, ast, node);
                // (A slot by its text.)
                Some(match place {
                    FlowPlace::Slot(slot) => format!("slot {}", checker.type_to_string(slot)),
                    other => format!("{other:?}"),
                })
            },
        );
        places.into_iter().flatten().collect::<Vec<_>>()
    };
    let nowhere = "Nowhere".to_string();
    for text in ["v0", "v1", "v2", "v4", "v5", "v17"] {
        assert_eq!(place(text), [nowhere.clone()], "{text}");
    }
    assert_eq!(place("v3"), [nowhere.clone(), nowhere.clone()]);
    assert_eq!(place("v18"), [nowhere.clone(), nowhere]);
    for text in ["v7", "v8", "v9", "v10", "v11", "v13"] {
        assert_eq!(place(text), ["slot A".to_string()], "{text}");
    }
    assert_eq!(place("v6"), ["slot A".to_string(), "slot A".to_string()]);
    assert_eq!(place("v12"), ["slot A".to_string(), "slot A".to_string()]);
    assert_eq!(place("v16"), ["slot A".to_string(), "slot A".to_string()]);
    // (An excess argument is TypeScript's `any`, which no parameter of
    // the callee holds.)
    assert_eq!(place("v14"), ["slot any".to_string()]);
    assert_eq!(place("v15"), ["slot unknown".to_string()]);
    // The literals: of a contextual type (`ys`'s), its parts'; of none,
    // a slot or a spread argument; and `export default`'s value.
    let (literals, _, _) = at_nodes(
        &source,
        submilli_options(),
        (SyntaxKind::ArrayLiteralExpression, "[v8]"),
        |checker, ast, node| format!("{:?}", flow_place(checker, ast, node)),
    );
    assert_eq!(literals, ["Parts"]);
    let (literals, _, _) = at_nodes(
        &source,
        submilli_options(),
        (SyntaxKind::ArrayLiteralExpression, "[v10]"),
        |checker, ast, node| format!("{:?}", flow_place(checker, ast, node)),
    );
    assert_eq!(literals, ["SpreadArgument"]);
    let (exported, _, _) = at_nodes(
        &source,
        submilli_options(),
        (SyntaxKind::Identifier, "g"),
        |checker, ast, node| {
            (node.parent(ast).kind(ast) == SyntaxKind::ExportAssignment)
                .then(|| format!("{:?}", flow_place(checker, ast, node)))
        },
    );
    assert!(
        exported.contains(&Some("Unrecognized(ExportAssignment)".to_string())),
        "{exported:?}"
    );
}

#[test]
fn a_template_object_is_valid_and_each_defect_found() {
    // A tagged template's template object (CD-016, INT-045): as many
    // cooked strings as raw ones, one at least, `None` where an escape is
    // invalid, of the type `readonly string[]`.
    let object = |cooked: Vec<Option<&str>>, raw: Vec<&str>| TypedExprKind::TemplateObject {
        cooked: cooked
            .into_iter()
            .map(|text| text.map(str::to_owned))
            .collect(),
        raw: raw.into_iter().map(str::to_owned).collect(),
    };
    let strings = super::templates::template_object_type();
    assert_eq!(
        defect_of_value(|t| expr(
            t,
            object(vec![Some("a"), None], vec!["a", "\\u"]),
            strings.clone()
        )),
        "valid"
    );
    for (cooked, raw) in [
        (vec![Some("a")], vec!["a", "b"]),
        (vec![Some("a"), Some("b")], vec!["a"]),
        (vec![], vec![]),
    ] {
        assert_eq!(
            defect_of_value(|t| expr(t, object(cooked.clone(), raw.clone()), strings.clone())),
            "a template object's cooked and raw strings do not match",
            "{cooked:?} {raw:?}"
        );
    }
    for ty in [
        Type::Array(Box::new(Type::String)),
        Type::Readonly(Box::new(Type::Array(Box::new(Type::Unknown)))),
        Type::Unknown,
    ] {
        assert_eq!(
            defect_of_value(|t| expr(t, object(vec![Some("a")], vec!["a"]), ty.clone())),
            "a template object is not of the type `readonly string[]`",
            "{ty}"
        );
    }
    // Two nodes of one site (the back end makes one object a node).
    let twice = tree(|t| {
        (0..2)
            .map(|_| {
                let value = expr(t, object(vec![Some("a")], vec!["a"]), strings.clone());
                stmt(t, TypedStmtKind::Expr(value))
            })
            .collect()
    });
    assert_eq!(
        defect(&twice),
        "a tagged template's site has two template objects"
    );
}

#[test]
fn the_loops_are_valid_and_each_defect_found() {
    // A loop of each kind the lowering builds (INT-022) is valid, and a
    // `for…of` of a kind its value's type does not decide is not.
    let source = "function f(xs: number[], s: string, o: { a: number }): number { let t = 0; for (let i = 0; i < 2; i++) { if (i === 1) continue; t += i; } do { t++; } while (t < 3); for (const x of xs) t += x; for (const c of s) t += c.length; for (const k in o) t += k.length; let y = 0; for (y of xs) { break; } return t; }";
    assert_eq!(
        defect_after(source, |t| {
            let loops = statement_ids(t, |s| matches!(s, TypedStmtKind::ForOf { .. }));
            if let TypedStmtKind::ForOf { kind, .. } = &mut t.try_stmt_mut(loops[0]).unwrap().kind {
                *kind = ForOfKind::Iterable;
            }
        }),
        "a `for…of` iterates its value by another kind"
    );
    assert_eq!(
        defect_after(source, |t| {
            let loops = statement_ids(t, |s| matches!(s, TypedStmtKind::ForOf { .. }));
            if let TypedStmtKind::ForOf { kind, .. } = &mut t.try_stmt_mut(loops[1]).unwrap().kind {
                *kind = ForOfKind::Array;
            }
        }),
        "a `for…of` iterates its value by another kind"
    );
    // A local of a `for`'s head, and a `for…of`'s loop variable, are of the
    // loop's scope alone.
    let read_after = |make: &dyn Fn(&mut TypedAst, StmtId) -> StmtId| {
        defect(&tree(|t| {
            let body = stmt(t, TypedStmtKind::Block(Vec::new()));
            let lowered_loop = make(t, body);
            let read = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("i"),
                    boxed: false,
                },
                Type::Number,
            );
            vec![lowered_loop, stmt(t, TypedStmtKind::Expr(read))]
        }))
    };
    let for_loop = |t: &mut TypedAst, body: StmtId| {
        let zero = number(t);
        let init = stmt(
            t,
            TypedStmtKind::Let {
                name: ident("i"),
                ty: Type::Number,
                value: zero,
                boxed: false,
                doc: None,
            },
        );
        stmt(
            t,
            TypedStmtKind::For {
                init: vec![init],
                condition: None,
                update: None,
                body,
            },
        )
    };
    let for_of = |t: &mut TypedAst, body: StmtId| {
        let iter = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            Type::Array(Box::new(Type::Number)),
        );
        stmt(
            t,
            TypedStmtKind::ForOf {
                binding_kind: submilli_front_end::BindingKind::Const,
                name: ident("i"),
                element_ty: Type::Number,
                iter,
                body,
                kind: ForOfKind::Array,
            },
        )
    };
    assert_eq!(read_after(&for_loop), "a local is used outside its scope");
    assert_eq!(read_after(&for_of), "a local is used outside its scope");
    // `break` and `continue` are a loop body's, not a `for`'s head's.
    assert_eq!(
        defect(&tree(|t| {
            let jump = stmt(t, TypedStmtKind::Continue);
            let body = stmt(t, TypedStmtKind::Block(vec![jump]));
            let condition = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            vec![stmt(t, TypedStmtKind::DoWhile { body, condition })]
        })),
        "valid"
    );
    assert_eq!(
        defect(&tree(|t| {
            let jump = stmt(t, TypedStmtKind::Break);
            let body = stmt(t, TypedStmtKind::Block(Vec::new()));
            vec![stmt(
                t,
                TypedStmtKind::For {
                    init: Vec::new(),
                    condition: None,
                    update: Some(jump),
                    body,
                },
            )]
        })),
        "`break` outside a loop or a `switch`"
    );
}

#[test]
fn a_for_of_loop_variable_and_iterated_view_are_checked() {
    // A loop variable's type has a shape and names only type parameters in
    // scope.
    let loop_of = |element_ty: Type| {
        defect(&tree(|t| {
            let iter = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                Type::Array(Box::new(element_ty.clone())),
            );
            let body = stmt(t, TypedStmtKind::Block(Vec::new()));
            vec![stmt(
                t,
                TypedStmtKind::ForOf {
                    binding_kind: submilli_front_end::BindingKind::Const,
                    name: ident("x"),
                    element_ty,
                    iter,
                    body,
                    kind: ForOfKind::Array,
                },
            )]
        }))
    };
    let unshaped = Type::Object {
        fields: std::collections::BTreeMap::from([(
            "q".to_string(),
            submilli_front_end::ObjectField::required(Type::Boolean),
        )]),
        index: None,
        more_indexes: Vec::new(),
    };
    let mut typed_ast = tree(|t| {
        let iter = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            Type::Array(Box::new(Type::Number)),
        );
        let body = stmt(t, TypedStmtKind::Block(Vec::new()));
        vec![stmt(
            t,
            TypedStmtKind::ForOf {
                binding_kind: submilli_front_end::BindingKind::Const,
                name: ident("x"),
                element_ty: Type::Number,
                iter,
                body,
                kind: ForOfKind::Array,
            },
        )]
    });
    assert_eq!(defect(&typed_ast), "valid");
    let loops = statement_ids(&typed_ast, |s| matches!(s, TypedStmtKind::ForOf { .. }));
    if let TypedStmtKind::ForOf { element_ty, .. } =
        &mut typed_ast.try_stmt_mut(loops[0]).unwrap().kind
    {
        *element_ty = unshaped;
    }
    assert_eq!(defect(&typed_ast), "a loop variable's type has no shape");
    assert_eq!(
        loop_of(Type::TypeVar("T".to_string())),
        "a type names a type parameter outside its scope"
    );
    // The iterated value's view through its bound or as an intersection's
    // part is a `Cast` with no check, to the refinement of its own type, of
    // that type.
    let bounded = "function f<T extends number[]>(xs: T): number { let n = 0; for (const x of xs) n += x; return n; }";
    let view =
        |t: &TypedAst| expression_ids(t, |e| matches!(e.kind, TypedExprKind::Cast { .. }))[0];
    assert_eq!(
        defect_after(bounded, |t| {
            let id = view(t);
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *check = Some(Box::new(Type::Number));
            }
        }),
        "a cast that is no view of an iterated value"
    );
    assert_eq!(
        defect_after(bounded, |t| {
            // To the value's own type: no refinement of it.
            let id = view(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind else {
                panic!("a cast");
            };
            let own = t.try_expr(value).unwrap().ty.clone();
            let cast = t.try_expr_mut(id).unwrap();
            cast.ty = own.clone();
            if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                *target_ty = own;
            }
        }),
        "a cast that is no view of an iterated value"
    );
    assert_eq!(
        defect_after(bounded, |t| {
            // Of another type than its target.
            let id = view(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind else {
                panic!("a cast");
            };
            let own = t.try_expr(value).unwrap().ty.clone();
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *target_ty = Type::Refined {
                    original: Box::new(own),
                    ty: Box::new(Type::Array(Box::new(Type::String))),
                };
            }
        }),
        "a cast that is no view of an iterated value"
    );
    // A generic value iterated as it is, by its own iterator, as the
    // lowering iterates one whose bound is erased too (INT-072, D-455); by
    // another kind, the kind's defect.
    let iterated_as_it_is = |kind: ForOfKind| {
        defect_after(bounded, |t| {
            let id = view(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind else {
                panic!("a cast");
            };
            let loops = statement_ids(t, |s| matches!(s, TypedStmtKind::ForOf { .. }));
            if let TypedStmtKind::ForOf {
                iter,
                kind: written,
                ..
            } = &mut t.try_stmt_mut(loops[0]).unwrap().kind
            {
                *iter = value;
                *written = kind;
            }
        })
    };
    assert_eq!(iterated_as_it_is(ForOfKind::Iterable), "valid");
    assert_eq!(
        iterated_as_it_is(ForOfKind::Array),
        "a `for…of` iterates its value by another kind"
    );
    // An intersection's view as a part it does not have.
    let branded = "function f(xs: number[] & { tag?: 1 }): number { let n = 0; for (const x of xs) n += x; return n; }";
    assert_eq!(
        defect_after(branded, |t| {
            let id = view(t);
            let Type::Refined { original, .. } = t.try_expr(id).unwrap().ty.clone() else {
                panic!("a refinement");
            };
            let other = Type::Refined {
                original,
                ty: Box::new(Type::Array(Box::new(Type::String))),
            };
            t.runtime_type_tests
                .entry(other.peel().clone())
                .or_insert_with(|| FieldNarrowingTest::Shape(other.peel().clone()));
            if let Some(shape) = submilli_front_end::Shape::from_type(&other)
                && !t.shapes.contains(&shape)
            {
                t.shapes.push(shape);
            }
            let cast = t.try_expr_mut(id).unwrap();
            cast.ty = other.clone();
            if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                *target_ty = other;
            }
        }),
        "a cast that is no view of an iterated value"
    );
}

// ----------------------------------------------------------------------
// `switch` (INT-055)
// ----------------------------------------------------------------------

/// The ids of the `Switch`es of `typed_ast`, in the order they were built.
fn switch_ids(typed_ast: &TypedAst) -> Vec<StmtId> {
    statement_ids(typed_ast, |s| matches!(s, TypedStmtKind::Switch { .. }))
}

/// The `Switch` `id` of `typed_ast`, to change.
fn switch_parts(
    typed_ast: &mut TypedAst,
    id: StmtId,
) -> (
    &mut ExprId,
    &mut Type,
    &mut Vec<submilli_front_end::TypedSwitchCase>,
    &mut Option<StmtId>,
    &mut Option<submilli_front_end::UnmatchedCases>,
) {
    match &mut typed_ast.try_stmt_mut(id).unwrap().kind {
        TypedStmtKind::Switch {
            discriminant,
            discriminant_ty,
            cases,
            default,
            unmatched,
        } => (discriminant, discriminant_ty, cases, default, unmatched),
        other => panic!("no switch: {other:?}"),
    }
}

#[test]
fn the_switches_are_valid_and_each_defect_found() {
    use submilli_front_end::{EnumVariantPayload, TypedSwitchValue};
    // Each form the lowering builds (INT-055) is valid: literal labels, an
    // expression label of the held discriminant, an enum's member, a
    // `default`, the form that runs on (TypeScript's TS7029 in submilli
    // mode, INT-008, reported: a directive hides no error, O-10), `break`
    // and `continue` in a case.
    let source = "enum E { A, B }\nconst one = 1;\nfunction f(k: number, e: E, xs: number[]): number {\n  let t = 0;\n  switch (k) { case one: t = 1; break; case 2: t = 2; break; default: t = 3; }\n  switch (e) { case E.A: return 1; case E.B: return 2; }\n}\nfunction g(k: \"a\" | \"b\" | \"c\", xs: number[]): number {\n  let t = 0;\n  for (const x of xs) { switch (k) {\n    case \"a\": t++; case \"b\": continue; } t += x; }\n  return t;\n}\n";
    let switches = |t: &TypedAst| switch_ids(t);
    // The type a `switch` states is its discriminant's.
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[0];
            *switch_parts(t, id).1 = Type::String;
        }),
        "a `switch` states another type than its discriminant's"
    );
    // An expression label is the held discriminant `===` the label.
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[0];
            let comparison = match &switch_parts(t, id).2[0].values[0] {
                TypedSwitchValue::Expr { comparison, .. } => *comparison,
                other => panic!("{other:?}"),
            };
            if let TypedExprKind::Binary { op, .. } = &mut t.try_expr_mut(comparison).unwrap().kind
            {
                *op = submilli_front_end::BinOp::Lt;
            }
        }),
        "a `case` label's comparison is no `===`"
    );
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[0];
            let other = number(t);
            if let TypedSwitchValue::Expr { label, .. } = &mut switch_parts(t, id).2[0].values[0] {
                *label = other;
            }
        }),
        "a `case` label's comparison is not of the held discriminant with the label"
    );
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[0];
            let comparison = match &switch_parts(t, id).2[0].values[0] {
                TypedSwitchValue::Expr { comparison, .. } => *comparison,
                other => panic!("{other:?}"),
            };
            let other = number(t);
            if let TypedExprKind::Binary { lhs, .. } = &mut t.try_expr_mut(comparison).unwrap().kind
            {
                *lhs = other;
            }
        }),
        "a `case` label's comparison is not of the held discriminant with the label"
    );
    // An enum member's label is a member of its enum of that value.
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[1];
            if let TypedSwitchValue::Enum { value, .. } = &mut switch_parts(t, id).2[0].values[0] {
                *value = EnumVariantPayload::Number(7.0);
            }
        }),
        "a `case` label names no member of its enum of that value"
    );
    // A case's body is a block.
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[1];
            let body = switch_parts(t, id).2[0].body;
            let one = number(t);
            t.try_stmt_mut(body).unwrap().kind = TypedStmtKind::Expr(one);
        }),
        "a `switch`'s case body is no block"
    );
    // A `default` leaves nothing unmatched; with none, what is unmatched
    // is of the discriminant's type, and the exhaustive discriminants are
    // the `switch`es' that leave nothing.
    let unmatched = submilli_front_end::UnmatchedCases {
        values: Type::Number,
        discriminant_key: None,
        discriminant_ty: Type::Number,
        reads_typeof: false,
    };
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[0];
            *switch_parts(t, id).4 = Some(unmatched.clone());
        }),
        "a `switch` with a `default` leaves values unmatched"
    );
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[1];
            t.exhaustive_switches.clear();
            *switch_parts(t, id).4 = Some(submilli_front_end::UnmatchedCases {
                discriminant_ty: Type::String,
                ..unmatched.clone()
            });
        }),
        "a `switch`'s unmatched cases state another discriminant type"
    );
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[1];
            t.exhaustive_switches.clear();
            *switch_parts(t, id).4 = Some(submilli_front_end::UnmatchedCases {
                values: Type::TypeVar("T".to_string()),
                ..unmatched.clone()
            });
        }),
        "a type names a type parameter outside its scope"
    );
    assert_eq!(
        defect_after_errors(source, |t| t.exhaustive_switches.clear()),
        "the exhaustive switches are not those of no `default` that leave nothing unmatched"
    );
    assert_eq!(
        defect_after_errors(source, |t| {
            let id = switches(t)[0];
            let discriminant = *switch_parts(t, id).0;
            t.exhaustive_switches.insert(discriminant);
        }),
        "the exhaustive switches are not those of no `default` that leave nothing unmatched"
    );
    // `break` ends a `switch`; `continue` only a loop around it.
    assert_eq!(
        defect(&tree(|t| {
            let jump = stmt(t, TypedStmtKind::Continue);
            let body = stmt(t, TypedStmtKind::Block(vec![jump]));
            let discriminant = number(t);
            vec![stmt(
                t,
                TypedStmtKind::Switch {
                    discriminant,
                    discriminant_ty: Type::Number,
                    cases: Vec::new(),
                    default: Some(body),
                    unmatched: None,
                },
            )]
        })),
        "`continue` outside a loop"
    );
    // A closure in a case's body is a frame of its own: a `break` in it
    // ends no `switch` (round 2).
    assert_eq!(
        defect_after(
            "function f(k: number): number { switch (k) { case 1: { const g = (): void => { k = k + 1; }; g(); break; } } return k; }",
            |t| {
                let inner = statement_ids(t, |s| matches!(s, TypedStmtKind::AssignLocal { .. }));
                t.try_stmt_mut(inner[0]).unwrap().kind = TypedStmtKind::Break;
            }
        ),
        "`break` outside a loop or a `switch`"
    );
    // A case's body is a scope: its local is no other case's.
    assert_eq!(
        defect(&tree(|t| {
            let one = number(t);
            let local = stmt(
                t,
                TypedStmtKind::Let {
                    name: ident("x"),
                    ty: Type::Number,
                    value: one,
                    boxed: false,
                    doc: None,
                },
            );
            let first = stmt(t, TypedStmtKind::Block(vec![local]));
            let read = expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("x"),
                    boxed: false,
                },
                Type::Number,
            );
            let read = stmt(t, TypedStmtKind::Expr(read));
            let second = stmt(t, TypedStmtKind::Block(vec![read]));
            let discriminant = number(t);
            vec![stmt(
                t,
                TypedStmtKind::Switch {
                    discriminant,
                    discriminant_ty: Type::Number,
                    cases: vec![submilli_front_end::TypedSwitchCase {
                        values: vec![TypedSwitchValue::Number {
                            value: 1.0,
                            span: span(),
                        }],
                        body: first,
                        span: span(),
                    }],
                    default: Some(second),
                    unmatched: None,
                },
            )]
        })),
        "a local is used outside its scope"
    );
}

#[test]
fn a_written_casts_check_of_an_enum_is_its_name_over_its_values() {
    let source = "enum C { A = \"a\", B = \"b\" }\nfunction f(u: unknown): C[] { return u as C[]; }\nfunction main(): void {}";
    assert_eq!(defect_after(source, |_| {}), "valid");
    let cast = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::Cast { check: Some(_), .. })
        })[0]
    };
    let with_check = |change: &dyn Fn(&mut Type)| {
        defect_after(source, |t| {
            let id = cast(t);
            if let TypedExprKind::Cast {
                check: Some(check), ..
            } = &mut t.try_expr_mut(id).unwrap().kind
            {
                change(check);
            }
        })
    };
    // The enum itself is tested for the same values.
    assert_eq!(
        defect_after(source, |t| {
            let id = cast(t);
            if let TypedExprKind::Cast {
                check: Some(check),
                target_ty,
                ..
            } = &mut t.try_expr_mut(id).unwrap().kind
            {
                *check = Box::new(target_ty.clone());
            }
        }),
        "valid"
    );
    // Other values under its name, another name, or no name.
    let changed = "a written cast that is not of its type";
    let element = |check: &mut Type, change: &dyn Fn(&mut Type)| match check {
        Type::Array(element) => change(element),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        with_check(&|check| element(check, &|alias| match alias {
            Type::Alias { ty, .. } => **ty = Type::StringLiteral("a".to_string()),
            other => panic!("{other:?}"),
        })),
        changed
    );
    assert_eq!(
        with_check(&|check| element(check, &|alias| match alias {
            Type::Alias { name, .. } => *name = "D".to_string(),
            other => panic!("{other:?}"),
        })),
        changed
    );
    assert_eq!(
        with_check(&|check| element(check, &|alias| *alias = Type::String)),
        changed
    );
}

#[test]
fn a_cast_to_an_intersection_with_a_class_is_valid_and_each_defect_found() {
    // (I-332) `u as W`: the test is of the target's members, with the
    // object type of the class and its other members an intersection.
    let source = "class S { a = 1; }\ntype W = { x: S & { b: number }; y: number };\nfunction f(u: unknown): W { return u as W; }";
    let with_member = |change: &dyn Fn(&mut Type)| {
        defect_after(source, |t| {
            let id = expression_ids(t, |e| {
                matches!(e.kind, TypedExprKind::Cast { check: Some(_), .. })
            })[0];
            if let TypedExprKind::Cast {
                check: Some(check), ..
            } = &mut t.try_expr_mut(id).unwrap().kind
                && let Type::Alias { ty, .. } = check.as_mut()
                && let Type::Object { fields, .. } = ty.as_mut()
            {
                change(&mut fields.get_mut("x").unwrap().ty);
            } else {
                panic!("the cast tests the alias's object type");
            }
        })
    };
    assert_eq!(
        with_member(&|x| assert!(matches!(x, Type::Intersection(_)), "{x:?}")),
        "valid"
    );
    // An intersection of no class, and another type than the member's.
    let changed = "a written cast that is not of its type";
    assert_eq!(
        with_member(&|x| *x = Type::Intersection(vec![Type::Number, Type::NonPrimitive].into())),
        changed
    );
    assert_eq!(with_member(&|x| *x = Type::Number), changed);
    // The class's test alone, the object part alone, a primitive beside
    // them, and another object type than the member's.
    let parts = |x: &Type| match x {
        Type::Intersection(parts) => parts.to_vec(),
        other => panic!("no class test and object type: {other:?}"),
    };
    let is_class = |part: &Type| matches!(part, Type::ClassRef { .. });
    assert_eq!(
        with_member(&|x| *x = parts(x).into_iter().find(is_class).unwrap()),
        changed
    );
    assert_eq!(
        with_member(&|x| {
            *x = parts(x).into_iter().find(|part| !is_class(part)).unwrap();
        }),
        changed
    );
    assert_eq!(
        with_member(&|x| {
            let mut all = parts(x);
            all.push(Type::Number);
            *x = Type::Intersection(all.into());
        }),
        changed
    );
    // (A member the class declares may be left out, which the validator does
    // not look up: another type of a member that is there is found.)
    assert_eq!(
        with_member(&|x| {
            let all = parts(x).into_iter().map(|part| match part {
                Type::Object {
                    mut fields,
                    index,
                    more_indexes,
                } => {
                    fields.get_mut("b").unwrap().ty = Type::String;
                    Type::Object {
                        fields,
                        index,
                        more_indexes,
                    }
                }
                other => other,
            });
            *x = Type::Intersection(all.collect::<Vec<_>>().into());
        }),
        changed
    );
}

#[test]
fn a_written_cast_is_of_its_type_and_checks_nothing_or_its_type() {
    // A cast a script wrote (`casts`, INT-023; the lowering lists it in
    // `Externals::casts`): of the cast's type, its check none or that
    // type, and of another type than its value's (a cast to the value's
    // own type is the value). The same node unlisted is no form the
    // lowering makes there.
    let numbers = Type::union(vec![Type::Number, Type::String]);
    let cases = [
        (
            "a proven cast",
            Type::Number,
            numbers.clone(),
            None,
            numbers.clone(),
            "valid",
        ),
        (
            "a checked cast",
            Type::String,
            Type::Number,
            Some(Type::Number),
            Type::Number,
            "valid",
        ),
        (
            "of another type than its target",
            Type::Number,
            numbers,
            None,
            Type::Number,
            "a written cast that is not of its type",
        ),
        (
            "checking another type",
            Type::String,
            Type::Number,
            Some(Type::String),
            Type::Number,
            "a written cast that is not of its type",
        ),
        (
            "to its value's own type",
            Type::Number,
            Type::Number,
            None,
            Type::Number,
            "a written cast that is not of its type",
        ),
        (
            "a test of its value's own type",
            Type::Number,
            Type::Number,
            Some(Type::Number),
            Type::Number,
            "valid",
        ),
        (
            "a test of a value typed `never`",
            Type::Never,
            Type::Never,
            Some(Type::Never),
            Type::Never,
            "a written cast that is not of its type",
        ),
        (
            "no test of a value typed `never`",
            Type::Never,
            Type::Never,
            None,
            Type::Never,
            "a written cast that is not of its type",
        ),
    ];
    for (case, value_ty, target_ty, check, ty, expected) in cases {
        let mut cast = None;
        let typed_ast = tree(|t| {
            let value = match value_ty {
                Type::String => string(t),
                Type::Never => expr(t, TypedExprKind::Number(1.0), Type::Never),
                _ => number(t),
            };
            let id = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target_ty.clone(),
                    check: check.clone().map(Box::new),
                },
                ty.clone(),
            );
            cast = Some(id);
            vec![stmt(t, TypedStmtKind::Expr(id))]
        });
        let mut externals = Externals::default();
        externals.casts.extend(cast);
        assert_eq!(defect_with(&typed_ast, &externals), expected, "{case}");
        // Unlisted, the cast is no form the lowering makes in a statement.
        assert_eq!(
            defect(&typed_ast),
            "a cast that is no receiver's view",
            "{case}"
        );
    }
}

#[test]
fn an_operand_held_to_its_type_is_a_cast_to_the_operators_with_no_check() {
    // The cast of an operand held to its operator's type (`stale_reads`; the
    // lowering lists it in `Externals::held_types`): to the primitive its
    // operand is of, a literal's too, or, converted beside a string, to any
    // primitive, with no check.
    let not_had = "a value held to a type it does not have";
    let text = || Type::StringLiteral("a".to_string());
    let cases = [
        ("a string", Type::String, Type::String, None, "valid"),
        ("a string literal", text(), Type::String, None, "valid"),
        ("a bigint", Type::BigInt, Type::BigInt, None, "valid"),
        (
            "checked",
            Type::String,
            Type::String,
            Some(Type::String),
            not_had,
        ),
        ("to a literal", text(), text(), None, not_had),
        (
            "a number to a string",
            Type::Number,
            Type::String,
            None,
            not_had,
        ),
        (
            "a string to a bigint",
            Type::String,
            Type::BigInt,
            None,
            not_had,
        ),
        ("a number", Type::Number, Type::Number, None, "valid"),
        ("a `never`", Type::Never, Type::String, None, "valid"),
        (
            "a `never` as itself",
            Type::Never,
            Type::Never,
            None,
            not_had,
        ),
        (
            "any primitive",
            Type::Number,
            super::stale_reads::any_primitive(),
            None,
            "valid",
        ),
        (
            "an array to a primitive",
            Type::Array(Box::new(Type::Number)),
            super::stale_reads::any_primitive(),
            None,
            not_had,
        ),
    ];
    for (case, value_ty, target_ty, check, expected) in cases {
        let mut cast = None;
        let typed_ast = tree(|t| {
            let kind = match value_ty.widen_literal() {
                Type::String => TypedExprKind::String("a".to_string()),
                Type::BigInt => TypedExprKind::BigInt("1".to_string()),
                _ => TypedExprKind::Number(1.0),
            };
            let value = expr(t, kind, value_ty.clone());
            let id = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target_ty.clone(),
                    check: check.clone().map(Box::new),
                },
                target_ty.clone(),
            );
            cast = Some(id);
            vec![stmt(t, TypedStmtKind::Expr(id))]
        });
        let mut externals = Externals::default();
        externals.held_types.extend(cast);
        assert_eq!(defect_with(&typed_ast, &externals), expected, "{case}");
    }
}

#[test]
fn a_value_typescript_rules_out_is_cast_to_its_place_and_tested() {
    // The cast of a value that may be one TypeScript rules out
    // (`ruled_out`'s `lower_at_its_place`; the lowering lists the value in
    // `Externals::wider_values`): its type is another than the target, and
    // the test is of the target, a boolean for `true` or `false` alone, or
    // left out (a type the back end cannot test).
    let no_test = "a cast that is no test of a value TypeScript rules out";
    let either = |ty: Type| Type::union(vec![Type::Boolean, ty]);
    let yes = || Type::BooleanLiteral(true);
    let cases = [
        (
            "a union",
            either(Type::Number),
            Type::Number,
            Some(Type::Number),
            "valid",
        ),
        (
            "an unknown",
            Type::Unknown,
            Type::Number,
            Some(Type::Number),
            "valid",
        ),
        (
            "to `true`",
            either(Type::Number),
            yes(),
            Some(Type::Boolean),
            "valid",
        ),
        (
            "untested",
            either(Type::Number),
            Type::Number,
            None,
            "valid",
        ),
        (
            "tested as `true`",
            either(Type::Number),
            yes(),
            Some(yes()),
            no_test,
        ),
        (
            "to a union of `false`, tested as that",
            either(Type::Number),
            Type::union(vec![Type::BooleanLiteral(false), Type::Number]),
            Some(Type::union(vec![Type::BooleanLiteral(false), Type::Number])),
            "valid",
        ),
        (
            "tested as another type",
            either(Type::Number),
            Type::Number,
            Some(Type::String),
            no_test,
        ),
        (
            "with a string",
            Type::union(vec![Type::Number, Type::String]),
            Type::Number,
            Some(Type::Number),
            "valid",
        ),
        (
            "with no boolean and no string",
            Type::union(vec![Type::Number, Type::BigInt]),
            Type::Number,
            Some(Type::Number),
            "valid",
        ),
        (
            "to its own type",
            either(Type::Number),
            either(Type::Number),
            Some(either(Type::Number)),
            no_test,
        ),
    ];
    for (case, value_ty, target_ty, check, expected) in cases {
        let mut operator = None;
        let typed_ast = tree(|t| {
            let lhs = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            let rhs = expr(t, TypedExprKind::Number(1.0), Type::Number);
            let value = expr(
                t,
                TypedExprKind::Binary {
                    op: BinOp::And,
                    lhs,
                    rhs,
                },
                value_ty.clone(),
            );
            operator = Some(value);
            let id = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target_ty.clone(),
                    check: check.clone().map(Box::new),
                },
                target_ty.clone(),
            );
            vec![stmt(t, TypedStmtKind::Expr(id))]
        });
        let mut externals = Externals::default();
        externals.wider_values.extend(operator);
        assert_eq!(defect_with(&typed_ast, &externals), expected, "{case}");
    }
}

#[test]
fn locals_that_start_as_one_another_ask_once_each_what_they_hold() {
    // Whether `!found` of the last of a chain of locals may be stale goes
    // through every initializer: each answer is kept, so a use of each
    // local asks of its own alone.
    let steps = |count: usize| {
        let locals: String = (1..count)
            .map(|at| {
                let before = at - 1;
                format!("  const a{at} = a{before};\n  if (!a{at} && k) {{\n    return 1;\n  }}\n")
            })
            .collect();
        let source = format!(
            "function f(p: string[], k: number): number {{\n  const a0 = p;\n{locals}  return 0;\n}}\n"
        );
        let (lowered, work) = lowered_with_externals(&source, &[]);
        assert!(lowered.unwrap().is_ok());
        work.stale_steps
    };
    let (few, some, many) = (steps(50), steps(100), steps(200));
    assert!(few >= 50, "{few}");
    assert_eq!(many - some, 2 * (some - few), "{few} {some} {many}");
}

#[test]
fn a_part_of_two_questions_is_walked_once_where_one_of_it_is_stale() {
    // Each template asks of a stale read and of the last of a chain of
    // constants, which starts as the ones before it: what the walk rules out
    // is kept beside the read it finds.
    let steps = |count: usize| {
        let constants: String = (1..count)
            .map(|at| format!("const a{at} = c ? a{} : t;\n", at - 1))
            .collect();
        let functions: String = (0..count)
            .map(|at| {
                let last = count - 1;
                format!(
                    "function g{at}(o: O): string {{\n  if (o.v === null) {{\n    return \"\";\n  }}\n  touch(o);\n  return `${{c ? o.v : a{last}}}`;\n}}\n"
                )
            })
            .collect();
        let source = format!(
            "type O = {{ v: string | null }};\nfunction touch(o: O): void {{\n  o.v = null;\n}}\nconst t: string = \"t\";\nconst c: boolean = t.length > 1;\nconst a0 = t;\n{constants}{functions}"
        );
        let (lowered, work) = lowered_with_externals(&source, &[]);
        assert!(lowered.unwrap().is_ok());
        work.stale_steps
    };
    let (few, some, many) = (steps(50), steps(100), steps(200));
    assert!(few >= 100, "{few}");
    assert_eq!(many - some, 2 * (some - few), "{few} {some} {many}");
}

#[test]
fn the_casts_of_locals_a_function_reads_before_them_are_decided_once() {
    // The function is lowered before the locals it reads, so whether a cast
    // ends each one's value is decided from their initializers, one inside the
    // next, in one walk of them all (no call within a call).
    let steps = |count: usize| {
        let locals: String = (1..count)
            .map(|at| format!("  const a{at} = (a{} || !b) ?? xs[{at}];\n", at - 1))
            .collect();
        let uses: String = (0..count)
            .map(|at| format!("    use(a{at} || 5);\n"))
            .collect();
        let source = format!(
            "function use(x: unknown): void {{}}\nfunction f(k: \"k\", b: true, xs: string[]): void {{\n  function g(): void {{\n{uses}  }}\n  const a0 = k;\n{locals}  g();\n}}\n"
        );
        let (lowered, work) = lowered_with_externals(&source, &[]);
        assert!(lowered.unwrap().is_ok());
        work.stale_steps
    };
    let (few, some, many) = (steps(50), steps(100), steps(200));
    assert!(few >= 100, "{few}");
    assert_eq!(many - some, 2 * (some - few), "{few} {some} {many}");
    steps(3_000);
}

#[test]
fn operators_nested_on_their_left_ask_once_each_whether_they_are_stale() {
    // Each operator's right operand is left out, and asks of the whole of
    // its left one whether a read in it may be stale: each answer is kept,
    // so the questions go through each operand a bounded number of times.
    let steps = |count: usize| {
        let source = format!(
            "function f(s: string, k: number): string {{\n  return {}s{};\n}}\n",
            "(".repeat(count),
            " ?? k)".repeat(count)
        );
        let (lowered, work) = lowered_with_externals(&source, &[]);
        assert!(lowered.unwrap().is_ok());
        work.stale_steps
    };
    let (few, some, many) = (steps(50), steps(100), steps(200));
    assert!(few >= 50, "{few}");
    assert_eq!(many - some, 2 * (some - few), "{few} {some} {many}");
    assert!(many <= 4 * 200, "{many}");
}

#[test]
fn a_chain_of_identity_casts_and_satisfies_fits_the_documented_stack() {
    // A `satisfies` and a cast to its operand's own type are no node of the
    // tree, so the typed height does not bound a chain of them: the walk
    // steps through them in a loop (`lower_expression`, INT-023 round 2),
    // and a chain as long as the binder takes (4,000 of `as number`,
    // `<number>` and `satisfies number`) lowers on the documented 16 MiB
    // stack, which a recursion of a level each overflowed.
    for (step, wrapped) in [
        (" as number", false),
        (" satisfies number", false),
        ("<number>", true),
    ] {
        let mut value = "7".to_string();
        for _ in 0..4_000 {
            value = if wrapped {
                format!("{step}{value}")
            } else {
                format!("{value}{step}")
            };
        }
        let source = format!("function main(): number {{\n  return {value};\n}}\n");
        let outcome = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || {
                let (lowered, _) = lowered_with_externals(&source, &[]);
                lowered.map(|lowered| lowered.is_ok())
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(outcome, Ok(true), "{step}");
    }
}

// ----------------------------------------------------------------------
// The optional chains (INT-062)
// ----------------------------------------------------------------------

/// The held form of `o?.p` of an `o` of `source`: its `Sequence`, its
/// `Ternary` and the view of its held value. (The sources of these tests
/// assign the variable a `?.` tests, `o = o;`, so that a temporary holds it:
/// a constant reference is read again, with no held form, I-715.)
fn chain_parts(typed_ast: &TypedAst) -> (ExprId, ExprId, ExprId) {
    let sequence = expression_ids(typed_ast, |e| {
        matches!(e.kind, TypedExprKind::Sequence { .. })
    })[0];
    let ternary = expression_ids(typed_ast, |e| {
        matches!(e.kind, TypedExprKind::Ternary { .. })
    })[0];
    let view = chain_views(typed_ast)[0];
    (sequence, ternary, view)
}

/// The narrowed reads of the chains' held values in `typed_ast`.
fn chain_views(typed_ast: &TypedAst) -> Vec<ExprId> {
    expression_ids(typed_ast, |e| {
        matches!(&e.kind, TypedExprKind::Narrowed { source, .. }
            if matches!(&typed_ast.try_expr(*source).unwrap().kind,
                TypedExprKind::LocalRef { ident, .. } if of_role(&ident.name, "chain")))
    })
}

/// The narrowed read `view` made of the type `ty`, its binding's read and
/// its cast with it, and `ty` given its runtime test and shape.
fn retype_view(typed_ast: &mut TypedAst, view: ExprId, ty: Type) {
    let TypedExprKind::Narrowed { source, inner, .. } = typed_ast.try_expr(view).unwrap().kind
    else {
        panic!("a view")
    };
    let from = typed_ast.try_expr(source).unwrap().ty.clone();
    typed_ast.try_expr_mut(inner).unwrap().ty = ty.clone();
    let viewed = typed_ast.try_expr_mut(view).unwrap();
    viewed.ty = ty.clone();
    if let TypedExprKind::Narrowed { cast_info, .. } = &mut viewed.kind {
        *cast_info = cast_info_for(from, ty.clone());
    }
    let key = ty.peel().clone();
    typed_ast
        .runtime_type_tests
        .insert(key.clone(), FieldNarrowingTest::Shape(key));
    if let Some(shape) = submilli_front_end::Shape::from_type(&ty) {
        typed_ast.shapes.push(shape);
    }
}

/// `{ p: number; q: number }` of the view `view`'s `{ p: number }`: a
/// field more.
fn wider_view(typed_ast: &TypedAst, view: ExprId) -> Type {
    let mut wider = typed_ast.try_expr(view).unwrap().ty.clone();
    if let Type::Object { fields, .. } = &mut wider {
        let p = fields["p"].clone();
        fields.insert("q".to_string(), p);
    }
    wider
}

#[test]
fn an_optional_chains_held_form_is_valid_and_each_defect_found() {
    // `Sequence { const #chain_0 = o; #chain_0 === undefined ? undefined :
    // (#chain_0 as { p: number }).p }`.
    let source =
        "function f(o: { p: number } | undefined): number | undefined { o = o; return o?.p; }";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let not_tested = "an optional chain's held value is not tested";
    // The value where it is absent is `undefined`.
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let one = number(t);
            if let TypedExprKind::Ternary { then_, .. } = &mut t.try_expr_mut(ternary).unwrap().kind
            {
                *then_ = one;
            }
        }),
        not_tested
    );
    // One held value, no other statement.
    assert_eq!(
        defect_after(source, |t| {
            let (sequence, ..) = chain_parts(t);
            let one = number(t);
            let more = stmt(t, TypedStmtKind::Expr(one));
            if let TypedExprKind::Sequence { stmts, .. } =
                &mut t.try_expr_mut(sequence).unwrap().kind
            {
                stmts.push(more);
            }
        }),
        not_tested
    );
    // The sequence's value is its test.
    assert_eq!(
        defect_after(source, |t| {
            let (sequence, ..) = chain_parts(t);
            let one = number(t);
            if let TypedExprKind::Sequence { result, .. } =
                &mut t.try_expr_mut(sequence).unwrap().kind
            {
                *result = one;
            }
        }),
        not_tested
    );
    // The test compares the held value, with what its type holds.
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(ternary).unwrap().kind else {
                panic!("the held form")
            };
            let one = number(t);
            if let TypedExprKind::Binary { lhs, .. } = &mut t.try_expr_mut(cond).unwrap().kind {
                *lhs = one;
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(ternary).unwrap().kind else {
                panic!("the held form")
            };
            let null = expr(t, TypedExprKind::Null, Type::Null);
            if let TypedExprKind::Binary { rhs, .. } = &mut t.try_expr_mut(cond).unwrap().kind {
                *rhs = null;
            }
        }),
        "an optional chain's test is not of its held value"
    );
    // The view is the value without `undefined`.
    assert_eq!(
        defect_after(source, |t| {
            let (.., view) = chain_parts(t);
            let wider = wider_view(t, view);
            retype_view(t, view, wider);
        }),
        "a narrowed read that is no view of a chain's held value"
    );
    // The test is its held form's.
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let ret = statement_ids(t, |s| matches!(s, TypedStmtKind::Return(_)))[0];
            if let TypedStmtKind::Return(value) = &mut t.try_stmt_mut(ret).unwrap().kind {
                *value = Some(ternary);
            }
        }),
        "an optional chain's test outside its held form"
    );
    // A view outside the branch its own test proved.
    let source = "function g(x: number | undefined, y: number | undefined): number { return 0; }\nfunction f(a: { p: number } | undefined, b: { p: number } | undefined): number { a = a; b = b; return g(a?.p, b?.p); }";
    assert_eq!(
        defect_after(source, |t| {
            let views = chain_views(t);
            let TypedExprKind::Narrowed { source: first, .. } = t.try_expr(views[0]).unwrap().kind
            else {
                panic!("the held form")
            };
            let read = t.try_expr(first).unwrap().clone();
            let other = expr(t, read.kind, read.ty);
            if let TypedExprKind::Narrowed { source, .. } =
                &mut t.try_expr_mut(views[1]).unwrap().kind
            {
                *source = other;
            }
        }),
        "a narrowed read that is no view of a chain's held value"
    );
    // A value that may be `null` and `undefined` is tested for both, in
    // that order.
    let source = "function f(o: { p: number } | null | undefined): number | undefined { o = o; return o?.p; }";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(ternary).unwrap().kind else {
                panic!("the held form")
            };
            if let TypedExprKind::Binary { lhs, rhs, .. } = &mut t.try_expr_mut(cond).unwrap().kind
            {
                std::mem::swap(lhs, rhs);
            }
        }),
        "an optional chain's test is not of its held value"
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(ternary).unwrap().kind else {
                panic!("the held form")
            };
            let TypedExprKind::Binary { lhs, .. } = t.try_expr(cond).unwrap().kind else {
                panic!("the held form")
            };
            if let Some(test) = t.try_expr_mut(ternary).ok()
                && let TypedExprKind::Ternary { cond, .. } = &mut test.kind
            {
                *cond = lhs;
            }
        }),
        "an optional chain's test is not of its held value"
    );
}

/// The asserted chain's absent value of `typed_ast` (`chains`'
/// `asserted_absent`, I-396): the `!`, the sequence it asserts, the
/// sequence's declaration and its read.
fn asserted_absent_parts(typed_ast: &TypedAst) -> (ExprId, ExprId, StmtId, ExprId) {
    let asserted = expression_ids(typed_ast, |e| {
        matches!(&e.kind, TypedExprKind::NonNullAssert { value }
            if matches!(&typed_ast.try_expr(*value).unwrap().kind,
                TypedExprKind::Sequence { stmts, .. } if stmts.iter().any(|s|
                    matches!(&typed_ast.try_stmt(*s).unwrap().kind,
                        TypedStmtKind::Const { name, .. } if of_role(&name.name, "absent")))))
    })[0];
    let TypedExprKind::NonNullAssert { value } = typed_ast.try_expr(asserted).unwrap().kind else {
        panic!("the assertion")
    };
    let TypedExprKind::Sequence { ref stmts, result } = typed_ast.try_expr(value).unwrap().kind
    else {
        panic!("the held `undefined`")
    };
    (asserted, value, stmts[0], result)
}

#[test]
fn each_clause_of_an_asserted_chains_absent_value_is_held() {
    // `(x?.g!)(4)` (INT-084, I-396): where the `?.` finds no value, the `!`
    // of `undefined` held at the chain's type or `undefined`.
    let source = "function f(x: { g?: (i: number) => number } | undefined): number { x = x; return (x?.g!)(4); }";
    let not_tested = "an optional chain's held value is not tested";
    // Of the chain's type.
    assert_eq!(
        defect_after(source, |t| {
            let (asserted, ..) = asserted_absent_parts(t);
            t.try_expr_mut(asserted).unwrap().ty = Type::String;
        }),
        not_tested
    );
    // Of a held value, not any other expression.
    assert_eq!(
        defect_after(source, |t| {
            let (asserted, ..) = asserted_absent_parts(t);
            let undefined = expr(t, TypedExprKind::Undefined, Type::Undefined);
            if let TypedExprKind::NonNullAssert { value } =
                &mut t.try_expr_mut(asserted).unwrap().kind
            {
                *value = undefined;
            }
        }),
        not_tested
    );
    // One declaration, of the absent role, of the chain's type or
    // `undefined`, whose value is `undefined`.
    assert_eq!(
        defect_after(source, |t| {
            let (_, held, declared, _) = asserted_absent_parts(t);
            if let TypedExprKind::Sequence { stmts, .. } = &mut t.try_expr_mut(held).unwrap().kind {
                stmts.push(declared);
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, _, declared, read) = asserted_absent_parts(t);
            if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(declared).unwrap().kind {
                name.name = "#own_9".to_string();
            }
            if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(read).unwrap().kind {
                ident.name = "#own_9".to_string();
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, _, declared, _) = asserted_absent_parts(t);
            if let TypedStmtKind::Const { ty, .. } = &mut t.try_stmt_mut(declared).unwrap().kind {
                *ty = Type::union(vec![Type::String, Type::Undefined]);
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, held, ..) = asserted_absent_parts(t);
            t.try_expr_mut(held).unwrap().ty = Type::Number;
        }),
        not_tested
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, _, declared, _) = asserted_absent_parts(t);
            let one = expr(t, TypedExprKind::Number(1.0), Type::Number);
            if let TypedStmtKind::Const { value, .. } = &mut t.try_stmt_mut(declared).unwrap().kind
            {
                *value = one;
            }
        }),
        not_tested
    );
    // The sequence's value is the read of its declaration, by its name
    // (rust review, round 1).
    assert_eq!(
        defect_after(source, |t| {
            let (.., read) = asserted_absent_parts(t);
            if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(read).unwrap().kind {
                ident.name = "#chain_0".to_string();
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, held, ..) = asserted_absent_parts(t);
            let undefined = expr(t, TypedExprKind::Undefined, Type::Undefined);
            if let TypedExprKind::Sequence { result, .. } = &mut t.try_expr_mut(held).unwrap().kind
            {
                *result = undefined;
            }
        }),
        not_tested
    );
}

#[test]
fn each_clause_of_an_optional_chains_held_form_is_held() {
    let source =
        "function f(o: { p: number } | undefined): number | undefined { o = o; return o?.p; }";
    let not_tested = "an optional chain's held value is not tested";
    // The test's `Ternary` is of its sequence's type.
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            t.try_expr_mut(ternary).unwrap().ty = Type::union(vec![Type::String, Type::Undefined]);
        }),
        not_tested
    );
    // The absent value is `undefined` of its own type, in a form whose
    // type holds it.
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let TypedExprKind::Ternary { then_, .. } = t.try_expr(ternary).unwrap().kind else {
                panic!("the held form")
            };
            t.try_expr_mut(then_).unwrap().ty = Type::Number;
        }),
        not_tested
    );
    assert_eq!(
        defect_after(source, |t| {
            let (sequence, ternary, _) = chain_parts(t);
            t.try_expr_mut(sequence).unwrap().ty = Type::Number;
            t.try_expr_mut(ternary).unwrap().ty = Type::Number;
        }),
        not_tested
    );
    // `true` is a `delete`'s, of a boolean form.
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let yes = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            if let TypedExprKind::Ternary { then_, .. } = &mut t.try_expr_mut(ternary).unwrap().kind
            {
                *then_ = yes;
            }
        }),
        not_tested
    );
    // (The branch the test proves the value absent in is the absent value
    // alone, a literal: no view can be there, `chain_form`.)
    // An `||` tests one held value.
    let source = "function f(o: { p: number } | null | undefined): number | undefined { o = o; return o?.p; }";
    assert_eq!(
        defect_after(source, |t| {
            let (_, ternary, _) = chain_parts(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(ternary).unwrap().kind else {
                panic!("the held form")
            };
            let TypedExprKind::Binary { rhs, .. } = t.try_expr(cond).unwrap().kind else {
                panic!("the held form")
            };
            let TypedExprKind::Binary { lhs, .. } = t.try_expr(rhs).unwrap().kind else {
                panic!("the held form")
            };
            if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(lhs).unwrap().kind {
                ident.name = "#chain_9".to_string();
            }
        }),
        "an optional chain's test is not of its held value"
    );
    // A type parameter's value, which may be `undefined` or `null`, is
    // tested for both, and viewed as its non-nullable form (`T & {}`).
    for source in [
        "function f<T>(x: T): string | undefined { x = x; return x?.toString(); }",
        "function f<T>(x: T | undefined): string | undefined { x = x; return x?.toString(); }",
        "function f<T, K extends keyof T>(o: T, k: K): string | undefined { return o[k]?.toString(); }",
        // Conditional types and `NoInfer<T>` beside `undefined` or `null`:
        // viewed as `X & {}` (`getNonNullableType`), an intersection.
        "function f<T>(x: Exclude<T, null> | undefined): string | undefined { x = x; return x?.toString(); }",
        "function f<T>(x: Exclude<T, undefined> | null): string | undefined { x = x; return x?.toString(); }",
        "type D<T> = T extends null ? never : T;\nfunction f<T>(x: D<T> | undefined): string | undefined { x = x; return x?.toString(); }",
        "function f<T>(x: NoInfer<T> | undefined): string | undefined { x = x; return x?.toString(); }",
        "function f<F extends () => unknown>(x: ReturnType<F> | undefined): string | undefined { x = x; return x?.toString(); }",
        "function g<T>(x: Exclude<T, null>): string | undefined { x = x; return x?.toString(); }",
        // `unknown` (under a directive: the pin's TS18046), viewed as `{}`.
        "function f(x: unknown): string | undefined {\n  x = x;\n  // @ts-ignore\n  return x?.toString();\n}",
    ] {
        let (typed_ast, externals) = lowered_tree(source);
        assert_eq!(defect_with(&typed_ast, &externals), "valid", "{source}");
    }
    // `unknown`'s view is `{}`, no other object.
    assert_eq!(
        defect_after(
            "function f(x: unknown): string | undefined {\n  x = x;\n  // @ts-ignore\n  return x?.toString();\n}",
            |t| {
                let (.., view) = chain_parts(t);
                let mut other = t.try_expr(view).unwrap().ty.clone();
                if let Type::Object { fields, .. } = &mut other {
                    fields.insert(
                        "p".to_string(),
                        submilli_front_end::ObjectField {
                            ty: Type::Number,
                            optional: false,
                            readonly: false,
                            method: false,
                        },
                    );
                }
                retype_view(t, view, other);
            }
        ),
        "a narrowed read that is no view of a chain's held value"
    );
    // An intersection's view (`X & {}` of a conditional type) stands for a
    // member the value holds.
    assert_eq!(
        defect_after(
            "function f<T>(x: Exclude<T, null> | undefined): string | undefined { x = x; return x?.toString(); }",
            |t| {
                let (.., view) = chain_parts(t);
                let mut other = t.try_expr(view).unwrap().ty.clone();
                match &mut other {
                    Type::Intersection(parts) => parts[0] = Type::Number,
                    found => panic!("{found:?}"),
                }
                retype_view(t, view, other);
            }
        ),
        "a narrowed read that is no view of a chain's held value"
    );
    // A type parameter's view stands for a type parameter the value holds.
    assert_eq!(
        defect_after(
            "function f<T, U>(x: T | undefined, u: U): string | undefined { x = x; return x?.toString(); }",
            |t| {
                // The view's `NonNullable<T>` (or `T & {}`) made `U`'s.
                let (.., view) = chain_parts(t);
                let mut other = t.try_expr(view).unwrap().ty.clone();
                match &mut other {
                    Type::AliasRef { args, .. } => args[0] = Type::TypeVar("U".to_string()),
                    Type::Refined { original, .. } => {
                        **original = Type::TypeVar("U".to_string());
                    }
                    found => panic!("{found:?}"),
                }
                retype_view(t, view, other);
            }
        ),
        "a narrowed read that is no view of a chain's held value"
    );
}

#[test]
fn the_view_of_a_held_value_may_write_out_the_alias_the_value_names() {
    // `B & …`, which `A & …` holds, is named by its synthesized alias in the
    // held value's type and written out in the view's (D-1857).
    let source = "class A { v = 1; b(): (B & { r?: number }) | null { return null; } }\n\
        class B { v = 2; a(): (A & { q?: number }) | null { return null; } }\n\
        function f(x: A): number | undefined { return x.b()?.v; }";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let (.., view) = chain_parts(&typed_ast);
    assert!(matches!(
        typed_ast.try_expr(view).unwrap().ty.peel(),
        Type::Object { .. }
    ));
    // Another object type is no view of it.
    assert_eq!(
        defect_after(source, |t| {
            let (.., view) = chain_parts(t);
            let mut other = t.try_expr(view).unwrap().ty.clone();
            let Type::Object { fields, .. } = &mut other else {
                panic!("{other:?}");
            };
            fields.remove("r");
            retype_view(t, view, other);
        }),
        "a narrowed read that is no view of a chain's held value"
    );
}

#[test]
fn a_narrowed_path_through_an_optional_chains_held_values_reads_them() {
    // After `delete o?.inner?.s`, the read `o?.inner?.s` is narrowed (to
    // `undefined`): its `Narrowed` path `o.inner.s` reads through the
    // chain's held forms and their narrowed temporaries to `o`.
    let source = "interface I { s?: string }\ninterface O { inner?: I }\nfunction f(o: O | undefined): string | undefined {\n  o = o;\n  delete o?.inner?.s;\n  return o?.inner?.s;\n}";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let renamed = |t: &mut TypedAst, id: ExprId, rename: &dyn Fn(&mut ReferencePath)| {
        let TypedExprKind::Narrowed { inner, .. } = t.try_expr(id).unwrap().kind else {
            panic!("a narrowed read")
        };
        if let TypedExprKind::Narrowed { path, .. } = &mut t.try_expr_mut(id).unwrap().kind {
            rename(path);
        }
        if let TypedExprKind::LocalNarrowRef { path, .. } = &mut t.try_expr_mut(inner).unwrap().kind
        {
            rename(path);
        }
    };
    let not_its_path = "a narrowed read's path is not the reference its source reads";
    // The path names a member the chain's rest does not read.
    assert_eq!(
        defect_after(source, |t| {
            let outer = expression_ids(t, |e| {
                matches!(&e.kind, TypedExprKind::Narrowed { path, .. }
                    if matches!(&path.root, BindingId::Local { name, .. } if name == "o"))
            })[0];
            renamed(t, outer, &|path| {
                if let Some(last) = path.chain.last_mut() {
                    *last = PathElem::Field("q".to_string());
                }
            });
        }),
        not_its_path
    );
    // A held value's narrowed read names its own temporary.
    assert_eq!(
        defect_after(source, |t| {
            let view = chain_views(t)[0];
            renamed(t, view, &|path| {
                path.root = BindingId::Local {
                    name: "#chain_9".to_string(),
                    decl_scope: ScopeId(2),
                };
            });
        }),
        not_its_path
    );
}

#[test]
fn a_narrowed_path_through_a_question_dot_of_a_variable_read_again_reads_it() {
    // `o` is never assigned: the first `?.` reads it again (D-816), a
    // conditional the second `?.` holds; the narrowed read `o?.inner?.s`
    // after the `delete` reads through the conditional's rest to `o`.
    let source = "interface I { s?: string }\ninterface O { inner?: I }\nfunction f(o: O | undefined): string | undefined {\n  delete o?.inner?.s;\n  return o?.inner?.s;\n}";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // The conditionals of `o` (`o === undefined ? … : Narrowed(o).inner`).
    let of_o = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Ternary { cond, .. }
                if matches!(&t.try_expr(*cond).unwrap().kind,
                    TypedExprKind::Binary { lhs, .. }
                        if matches!(&t.try_expr(*lhs).unwrap().kind,
                            TypedExprKind::LocalRef { ident, .. } if ident.name == "o")))
        })
    };
    assert_eq!(of_o(&typed_ast).len(), 2, "{source}");
    let not_its_path = "a narrowed read's path is not the reference its source reads";
    // The path names a member the rest does not read.
    assert_eq!(
        defect_after(source, |t| {
            let outer = expression_ids(t, |e| {
                matches!(&e.kind, TypedExprKind::Narrowed { path, .. }
                    if matches!(&path.root, BindingId::Local { name, .. } if name == "o")
                        && path.chain.len() == 2)
            })[0];
            let TypedExprKind::Narrowed { inner, .. } = t.try_expr(outer).unwrap().kind else {
                panic!("a narrowed read")
            };
            for id in [outer, inner] {
                match &mut t.try_expr_mut(id).unwrap().kind {
                    TypedExprKind::Narrowed { path, .. }
                    | TypedExprKind::LocalNarrowRef { path, .. } => {
                        path.chain[0] = PathElem::Field("q".to_string());
                    }
                    _ => {}
                }
            }
        }),
        not_its_path
    );
    // A conditional whose `else` is not at its span is the source's: no
    // chain's rest to follow.
    assert_eq!(
        defect_after(source, |t| {
            for id in of_o(t) {
                let TypedExprKind::Ternary { else_, .. } = t.try_expr(id).unwrap().kind else {
                    continue;
                };
                t.try_expr_mut(else_).unwrap().span.start += 1;
            }
        }),
        not_its_path
    );
    // Nor one whose `then` is no chain's value where its `?.` finds none
    // (here a string, of a type the chain's own holds).
    assert_eq!(
        defect_after(source, |t| {
            for id in of_o(t) {
                let TypedExprKind::Ternary { then_, .. } = t.try_expr(id).unwrap().kind else {
                    continue;
                };
                let absent = t.try_expr_mut(then_).unwrap();
                absent.kind = TypedExprKind::String("none".to_string());
                absent.ty = Type::String;
            }
        }),
        not_its_path
    );
}

// ----------------------------------------------------------------------
// Classes (INT-024)
// ----------------------------------------------------------------------

/// A class of every member kind this part lowers, its `new`, its members
/// read, written and called, `this`, a static, and `instanceof`.
const A_CLASS: &str = "class P {\n  static n: number = 0;\n  x: number = 1;\n  constructor(public y: number = 2) {}\n  get g(): number { return this.x; }\n  set g(v: number) { this.x = v; }\n  m(k: number): number { return this.x + k; }\n  me(): P { return this; }\n  static make(): P { return new P(); }\n}\nfunction main(): number {\n  const p = P.make();\n  p.g = 3;\n  P.n = P.n + 1;\n  const e: unknown = p;\n  return p.m(p.y) + (e instanceof P ? 1 : 0);\n}\n";

/// A generic class (INT-064): its type parameter in its members and its
/// bodies, a generic method, a subclass of a generic base, `new` at an
/// instantiation and `instanceof`.
const A_GENERIC_CLASS: &str = "class B<T> {\n  v: T;\n  constructor(v: T) { this.v = v; }\n  get(): T { return this.v; }\n  get w(): T { return this.v; }\n  map<U>(f: (t: T) => U): U { return f(this.v); }\n}\nclass S extends B<string> {}\nfunction main(): number {\n  const b = new B(1);\n  const s = new S(\"a\");\n  const e: unknown = b;\n  return b.map((x) => x + 1) + s.get().length + b.w + (e instanceof B ? 1 : 0);\n}\n";

/// The class `B` of `typed_ast` (`A_GENERIC_CLASS`), for a mutation.
fn generic_class_of(
    typed_ast: &mut TypedAst,
) -> &mut submilli_front_end::typed_ast::TypedClassDecl {
    typed_ast
        .types
        .iter_mut()
        .find_map(|declaration| match declaration {
            submilli_front_end::typed_ast::TypedTypeDecl::Class(class)
                if class.name.name == "B" =>
            {
                Some(class)
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_generic_class_is_valid_and_each_defect_found() {
    let t_var = || Type::TypeVar("T".to_string());
    let u_var = || Type::TypeVar("U".to_string());
    // A field, a constructor's parameter, an accessor's result or a base's
    // type argument that names a type parameter not the class's.
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            generic_class_of(t).fields[0].ty = u_var();
        }),
        "a type names a type parameter outside its scope"
    );
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let class = generic_class_of(t);
            class.constructor.as_mut().unwrap().params[0].ty = u_var();
        }),
        "a type names a type parameter outside its scope"
    );
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let class = generic_class_of(t);
            if let submilli_front_end::typed_ast::TypedClassAccessor::Getter { ret_ty, .. } =
                &mut class.accessors[0]
            {
                *ret_ty = u_var();
            }
        }),
        "a type names a type parameter outside its scope"
    );
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            for declaration in &mut t.types {
                if let submilli_front_end::typed_ast::TypedTypeDecl::Class(class) = declaration
                    && let Some(extends) = &mut class.extends
                {
                    extends.args = vec![t_var()];
                }
            }
        }),
        "a declaration names a type parameter that is not its own"
    );
    // A base of another count of type arguments than its parameters.
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            for declaration in &mut t.types {
                if let submilli_front_end::typed_ast::TypedTypeDecl::Class(class) = declaration
                    && let Some(extends) = &mut class.extends
                {
                    extends.args.push(Type::Number);
                }
            }
        }),
        "a class's base is no class of the tree or read"
    );
    // A method's signature that names a type parameter neither the
    // class's nor its own, and a method's type parameter named as the
    // class's.
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let class = generic_class_of(t);
            let map = class
                .methods
                .iter_mut()
                .find(|m| m.name.name == "map")
                .unwrap();
            map.return_type = Type::TypeVar("V".to_string());
        }),
        "a type names a type parameter outside its scope"
    );
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let class = generic_class_of(t);
            let map = class
                .methods
                .iter_mut()
                .find(|m| m.name.name == "map")
                .unwrap();
            map.generics.names.push("T".to_string());
        }),
        "a method's type parameter is named as its class's"
    );
    // The method's own type parameter is in scope in its body, not in
    // another member's.
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let class = generic_class_of(t);
            let get = class
                .methods
                .iter_mut()
                .find(|m| m.name.name == "get")
                .unwrap();
            get.return_type = u_var();
        }),
        "a type names a type parameter outside its scope"
    );
    // The other declarations of the class: an inherited constructor's
    // parameter, a setter's, a bound of the class's and of a method's.
    let with_setter = "class B<T extends number> {\n  constructor(public v: T) {}\n  set w(x: T) {}\n  map<U extends T>(u: U): U { return u; }\n}\nclass S extends B<number> {}\nfunction main(): number {\n  const s = new S(1);\n  s.w = 2;\n  return s.map(3);\n}\n";
    assert_eq!(
        defect_after(with_setter, |t| {
            for declaration in &mut t.types {
                if let submilli_front_end::typed_ast::TypedTypeDecl::Class(class) = declaration
                    && class.name.name == "S"
                {
                    class.inherited_ctor_params[0].ty = u_var();
                }
            }
        }),
        "a declaration names a type parameter that is not its own"
    );
    assert_eq!(
        defect_after(with_setter, |t| {
            let class = generic_class_of(t);
            if let submilli_front_end::typed_ast::TypedClassAccessor::Setter { param, .. } =
                &mut class.accessors[0]
            {
                param.ty = u_var();
            }
        }),
        "a type names a type parameter outside its scope"
    );
    assert_eq!(
        defect_after(with_setter, |t| {
            let class = generic_class_of(t);
            class.generics.constraints.insert("T".to_string(), u_var());
        }),
        "a declaration names a type parameter that is not its own"
    );
    assert_eq!(
        defect_after(with_setter, |t| {
            let class = generic_class_of(t);
            let map = class
                .methods
                .iter_mut()
                .find(|m| m.name.name == "map")
                .unwrap();
            map.generics
                .constraints
                .insert("U".to_string(), Type::TypeVar("V".to_string()));
        }),
        "a declaration names a type parameter that is not its own"
    );
    // A base of the global scope of another count of type arguments than
    // the lowering read it with (`Error`, of none).
    let error_base = "class E extends Error {}\nfunction main(): number {\n  return new E(\"m\").message.length;\n}\n";
    assert_eq!(
        defect_after(error_base, |t| {
            for declaration in &mut t.types {
                if let submilli_front_end::typed_ast::TypedTypeDecl::Class(class) = declaration
                    && let Some(extends) = &mut class.extends
                {
                    extends.args.push(Type::Number);
                }
            }
        }),
        "a class's base is no class of the tree or read"
    );
    // An `instanceof` whose class passes another count of type arguments
    // than its type parameters.
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let id = expression_ids(t, |e| matches!(e.kind, TypedExprKind::InstanceOf { .. }))[0];
            if let TypedExprKind::InstanceOf { class, .. } = &mut t.try_expr_mut(id).unwrap().kind
                && let Type::ClassRef { args, .. } = class
            {
                args.push(Type::Unknown);
            }
        }),
        "a type names a declaration of the tree with another count of type arguments than its type parameters"
    );
    // An `instanceof` whose class names a type parameter.
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let id = expression_ids(t, |e| matches!(e.kind, TypedExprKind::InstanceOf { .. }))[0];
            if let TypedExprKind::InstanceOf { class, .. } = &mut t.try_expr_mut(id).unwrap().kind
                && let Type::ClassRef { args, .. } = class
            {
                args[0] = t_var();
            }
        }),
        "a type names a type parameter outside its scope"
    );
}

#[test]
fn a_class_s_element_by_a_generic_key_and_a_refined_this_are_valid_and_each_defect_found() {
    // An element of a class's instance by a key of a type parameter (row
    // `class-generic-key`): of the element's generic type alone.
    let source = "class P {\n  a: number = 1;\n}\nfunction get<K extends keyof P>(p: P, k: K): P[K] {\n  return p[k];\n}\nfunction main(): number {\n  return get(new P(), \"a\");\n}\n";
    assert_eq!(
        defect_after(source, |t| {
            let read =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::IndexAccess { .. }))[0];
            t.try_expr_mut(read).unwrap().ty = Type::Number;
        }),
        "an element read of a value no element is read of"
    );
    // Of a union of the generic type and another than `undefined`, or of
    // no generic part.
    assert_eq!(
        defect_after(source, |t| {
            let read =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::IndexAccess { .. }))[0];
            let generic = t.try_expr(read).unwrap().ty.clone();
            let ty = Type::Union(vec![generic, Type::Number]);
            t.runtime_type_tests
                .insert(ty.clone(), FieldNarrowingTest::Representation);
            if let Some(shape) = submilli_front_end::Shape::from_type(&ty)
                && !t.shapes.contains(&shape)
            {
                t.shapes.push(shape);
            }
            t.try_expr_mut(read).unwrap().ty = ty;
        }),
        "an element read of a value no element is read of"
    );
    assert_eq!(
        defect_after(source, |t| {
            let read =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::IndexAccess { .. }))[0];
            let ty = Type::Union(vec![Type::Number, Type::Undefined]);
            t.runtime_type_tests
                .insert(ty.clone(), FieldNarrowingTest::Representation);
            if let Some(shape) = submilli_front_end::Shape::from_type(&ty)
                && !t.shapes.contains(&shape)
            {
                t.shapes.push(shape);
            }
            t.try_expr_mut(read).unwrap().ty = ty;
        }),
        "an element read of a value no element is read of"
    );
    // A member of a value of `this & { … }` (I-341): the class's or the
    // refinement's, no other. (The class declares the refinement's
    // optional member, which O-33 asks of `this` at the refinement,
    // PRF-020, D-933.)
    let source = "class P {\n  v = 1;\n  extra?: number;\n  c(): number {\n    const u: this & { extra?: number } = this;\n    return u.v + (u.extra ?? 0);\n  }\n}\nfunction main(): number {\n  return new P().c();\n}\n";
    assert_eq!(
        defect_after(source, |t| {
            let read = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "v"),
            )[0];
            if let TypedExprKind::FieldAccess { name, .. } = &mut t.try_expr_mut(read).unwrap().kind
            {
                name.name = "z".to_string();
            }
        }),
        "a field read names no property of its receiver's type"
    );
}

/// The class declaration of `typed_ast`, for a mutation.
fn class_of(typed_ast: &mut TypedAst) -> &mut submilli_front_end::typed_ast::TypedClassDecl {
    typed_ast
        .types
        .iter_mut()
        .find_map(|declaration| match declaration {
            submilli_front_end::typed_ast::TypedTypeDecl::Class(class) => Some(class),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_class_is_valid_and_each_defect_found() {
    // A `this` not of the class's type, or outside a member.
    assert_eq!(
        defect_after(A_CLASS, |t| {
            // The `this` that `me` returns.
            let this = *expression_ids(t, |e| matches!(e.kind, TypedExprKind::This))
                .last()
                .unwrap();
            t.try_expr_mut(this).unwrap().ty = Type::Number;
        }),
        "a `this` outside a class's member or not of the class's type"
    );
    // An `instanceof` of another type, of no class, or of a class neither
    // of the tree nor read.
    let instance_of =
        |t: &TypedAst| expression_ids(t, |e| matches!(e.kind, TypedExprKind::InstanceOf { .. }))[0];
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let id = instance_of(t);
            t.try_expr_mut(id).unwrap().ty = Type::Number;
        }),
        "an `instanceof` that is not of the type `boolean`"
    );
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let id = instance_of(t);
            if let TypedExprKind::InstanceOf { class, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *class = Type::Number;
            }
        }),
        "an `instanceof` of no class"
    );
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let id = instance_of(t);
            if let TypedExprKind::InstanceOf { class, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *class = Type::class_ref(
                    submilli_front_end::Package("main".to_string()),
                    "Q".to_string(),
                    name("Q"),
                    Vec::new(),
                );
            }
        }),
        "an `instanceof` of a class neither of the tree nor read"
    );
    // A field read of no property of the class.
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let read = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "x"),
            )[0];
            if let TypedExprKind::FieldAccess { name, .. } = &mut t.try_expr_mut(read).unwrap().kind
            {
                name.name = "z".to_string();
            }
        }),
        "a field read names no property of its receiver's class"
    );
    // A class whose references do not pass its type parameters (the
    // first met: its `this`, whose type is no instance of them).
    assert_eq!(
        defect_after(A_CLASS, |t| {
            class_of(t).generics.names.push("T".to_string());
        }),
        "a `this` outside a class's member or not of the class's type"
    );
    // A base that is no class of the tree or read; one of type arguments;
    // parameters inherited by a class of a constructor of its own or of
    // no base (`inheritance`, INT-063).
    assert_eq!(
        defect_after(A_CLASS, |t| {
            class_of(t).extends = Some(submilli_front_end::ClassExtends::plain(name("Q")));
        }),
        "a class's base is no class of the tree or read"
    );
    assert_eq!(
        defect_after(A_CLASS, |t| {
            class_of(t).extends = Some(submilli_front_end::ClassExtends {
                parent: name("Q"),
                args: vec![Type::Number],
            });
        }),
        "a class's base is no class of the tree or read"
    );
    let inherited = |t: &mut TypedAst| {
        let span = class_of(t).name.span;
        submilli_front_end::typed_ast::TypedParam {
            name: submilli_front_end::Ident {
                name: "a".to_string(),
                span,
            },
            optional: false,
            ty: Type::Number,
            boxed: false,
            rest: false,
            default: None,
        }
    };
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let param = inherited(t);
            class_of(t).inherited_ctor_params.push(param);
        }),
        "a class with no base inherits parameters"
    );
    // A parameter property with an initializer.
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let one = number(t);
            let class = class_of(t);
            let property = class
                .fields
                .iter_mut()
                .find(|field| field.auto_assigned)
                .unwrap();
            property.initializer = Some(one);
        }),
        "a parameter property has an initializer"
    );
    // A member's body that is no block, and a defaulted parameter's member
    // with no prologue.
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let one = number(t);
            let body = stmt(t, TypedStmtKind::Expr(one));
            class_of(t).methods[0].body = body;
        }),
        "a class member's body is no block"
    );
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let body = class_of(t).constructor.as_ref().unwrap().body;
            t.parameter_default_prologues.remove(&body);
        }),
        "a defaulted or a pattern's parameter's member runs no prologue"
    );
}

#[test]
fn a_store_to_a_class_of_the_tree_is_of_a_property_it_declares() {
    // `p.g = 3` of `A_CLASS` writes the accessor's property; a store of
    // its method `m` is the instance's own property over the prototype's
    // method (CD-022 (2)); a store of a name the class declares nowhere
    // is a defect, even where the lowering admits the name by name, but
    // for a member of every object the lowering noted.
    let (mut typed_ast, mut externals) = lowered_tree(A_CLASS);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let store = statement_ids(
        &typed_ast,
        |kind| matches!(kind, TypedStmtKind::AssignField { name, .. } if name.name == "g"),
    )[0];
    let rename =
        |typed_ast: &mut TypedAst, to: &str| match &mut typed_ast.try_stmt_mut(store).unwrap().kind
        {
            TypedStmtKind::AssignField { name, receiver, .. } => {
                name.name = to.to_string();
                *receiver
            }
            other => panic!("no store: {other:?}"),
        };
    rename(&mut typed_ast, "m");
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let receiver = rename(&mut typed_ast, "zz");
    let receiver_ty = typed_ast.try_expr(receiver).unwrap().ty.clone();
    externals
        .written
        .insert((receiver_ty.clone(), "zz".to_string()));
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a field read names no property of its receiver's class"
    );
    let Type::ClassRef { mangled, .. } = receiver_ty else {
        panic!("no class: {receiver_ty:?}");
    };
    externals.own_properties.insert((mangled, "zz".to_string()));
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn a_field_read_of_a_global_classs_instance_is_one_the_lowering_read() {
    // `message` of an `Error`, read by a pattern (the dispatch's reading)
    // and by name: the validator holds each to the fields the lowering
    // read of the class.
    let source = "function main(): number {\n  const e = new Error(\"abc\");\n  const { message } = e;\n  return message.length + e.name.length;\n}\n";
    for read in ["message", "name"] {
        assert_eq!(
            defect_after(source, |t| {
                let id = expression_ids(
                    t,
                    |e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == read),
                )[0];
                if let TypedExprKind::FieldAccess { name, .. } =
                    &mut t.try_expr_mut(id).unwrap().kind
                {
                    name.name = "nope".to_string();
                }
            }),
            "a field read names no property of its receiver's class",
            "{read}"
        );
    }
}

// ----------------------------------------------------------------------
// Inheritance (INT-063)
// ----------------------------------------------------------------------

/// Classes that extend one another: `super(…)`, `super.m(…)`, an inherited
/// constructor, a static read and called through a subclass.
const SUBCLASSES: &str = "class P {\n  static n: number = 0;\n  x: number = 1;\n  constructor(public y: number = 2) {}\n  m(k: number): number { return this.x + k; }\n  static make(): number { return 1; }\n}\nclass D extends P {\n  z: number = 3;\n  constructor() { super(5); }\n  m(k: number): number { return super.m(k) + this.z; }\n}\nclass E extends D {}\nfunction main(): number {\n  return new D().m(1) + D.n + D.make() + new E().x;\n}\n";

/// The class declaration named `class` of `typed_ast`, for a mutation.
fn class_named<'t>(
    typed_ast: &'t mut TypedAst,
    class: &str,
) -> &'t mut submilli_front_end::typed_ast::TypedClassDecl {
    typed_ast
        .types
        .iter_mut()
        .find_map(|declaration| match declaration {
            submilli_front_end::typed_ast::TypedTypeDecl::Class(declaration)
                if declaration.name.name == class =>
            {
                Some(declaration)
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_subclass_is_valid_and_each_defect_found() {
    let super_call = |t: &TypedAst| {
        expression_ids(t, |e| matches!(e.kind, TypedExprKind::SuperCtorCall { .. }))[0]
    };
    let super_method = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::SuperMethodCall { .. })
        })[0]
    };
    // A `super(…)` of no base of its class, of another type, or outside a
    // constructor.
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let id = super_call(t);
            if let TypedExprKind::SuperCtorCall { parent, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                *parent = name("E");
            }
        }),
        "a `super(…)` outside a constructor or not of its class's base"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let id = super_call(t);
            t.try_expr_mut(id).unwrap().ty = Type::Number;
        }),
        "a `super(…)` that is not of the type `void`"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let id = super_method(t);
            t.try_expr_mut(id).unwrap().kind = TypedExprKind::SuperCtorCall {
                parent: name("P"),
                args: Vec::new(),
            };
        }),
        "a `super(…)` outside a constructor or not of its class's base"
    );
    // A `super.m(…)` of a class that is no base of its class.
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let id = super_method(t);
            if let TypedExprKind::SuperMethodCall { owner, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                *owner = name("D");
            }
        }),
        "a `super.m(…)` outside a class's member or of no base of its class"
    );
    // Parameters inherited by a class of a constructor of its own.
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let class = class_named(t, "D");
            let span = class.name.span;
            class
                .inherited_ctor_params
                .push(submilli_front_end::typed_ast::TypedParam {
                    name: submilli_front_end::Ident {
                        name: "a".to_string(),
                        span,
                    },
                    optional: false,
                    ty: Type::Number,
                    boxed: false,
                    rest: false,
                    default: None,
                });
        }),
        "a class with a constructor of its own inherits parameters"
    );
    // A chain of classes that does not end.
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            class_named(t, "P").extends = Some(submilli_front_end::ClassExtends::plain(name("E")));
        }),
        "a class extends itself"
    );
    // A field's run-time check (O-163) of another class, of a class that
    // extends none, of no message, or of a minimal target that is not
    // the field's type.
    let guard_of = |t: &mut TypedAst,
                    class: &str,
                    field: &str,
                    check: &dyn Fn(
        MangledName,
    ) -> submilli_front_end::typed_ast::FieldNarrowingCheck| {
        let class = class_named(t, class);
        let mangled = class.mangled_name.clone();
        let field = class
            .fields
            .iter_mut()
            .find(|candidate| candidate.name.name == field)
            .unwrap();
        field.narrowing_check = Some(Box::new(check(mangled)));
    };
    let check = |declaration: Option<MangledName>, message: &str, target: Option<Type>| {
        submilli_front_end::typed_ast::FieldNarrowingCheck {
            declaration,
            test: FieldNarrowingTest::NonNull,
            minimal_test_target: target,
            message: message.to_string(),
        }
    };
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|_| check(
            None, "m", None
        ))),
        "a field's guard of another class"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|_| check(
            Some(name("P")),
            "m",
            None
        ))),
        "a field's guard of another class"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "P", "x", &|own| check(
            Some(own),
            "m",
            None
        ))),
        "a guard of a field of a class that extends none"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| check(
            Some(own),
            "",
            None
        ))),
        "a field's guard of no message"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| check(
            Some(own),
            "m",
            Some(Type::String)
        ))),
        "a field's guard of another minimal target"
    );
    // A check whose test is a shape the tree has none of, or names a type
    // parameter outside its scope.
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| {
            submilli_front_end::typed_ast::FieldNarrowingCheck {
                test: FieldNarrowingTest::Shape(Type::Tuple(
                    submilli_front_end::types::TupleType::from(vec![Type::String, Type::Boolean]),
                )),
                ..check(Some(own), "m", None)
            }
        })),
        "a field's guard's test has no shape"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| {
            submilli_front_end::typed_ast::FieldNarrowingCheck {
                test: FieldNarrowingTest::Shape(Type::TypeVar("Q".to_string())),
                ..check(Some(own), "m", None)
            }
        })),
        "a type names a type parameter outside its scope"
    );
    // A test the lowering does not write: an interface's (its reference's
    // shape is tested, I-574), the representation's, or a substitution of a
    // type of no type parameter.
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| {
            submilli_front_end::typed_ast::FieldNarrowingCheck {
                test: FieldNarrowingTest::Interface(
                    submilli_front_end::typed_ast::InterfaceNarrowingTest {
                        index: None,
                        more_indexes: Vec::new(),
                        members: std::collections::BTreeMap::new(),
                        methods: std::collections::BTreeSet::new(),
                        call: None,
                        non_shape_carriers: std::collections::BTreeSet::new(),
                        shape_allowed: true,
                        nullable: false,
                        undefined: false,
                    },
                ),
                ..check(Some(own), "m", None)
            }
        })),
        "a field's guard by an interface's test, which the lowering does not write"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| {
            submilli_front_end::typed_ast::FieldNarrowingCheck {
                test: FieldNarrowingTest::Representation,
                ..check(Some(own), "m", None)
            }
        })),
        "a field's guard by its representation, which the lowering does not write"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| {
            submilli_front_end::typed_ast::FieldNarrowingCheck {
                test: FieldNarrowingTest::Substituted,
                ..check(Some(own), "m", None)
            }
        })),
        "a field's guard by substitution of a type that names no type parameter"
    );
    // The check the lowering writes is valid (its own minimal target).
    assert_eq!(
        defect_after(SUBCLASSES, |t| guard_of(t, "D", "z", &|own| check(
            Some(own),
            "m",
            Some(Type::Number)
        ))),
        "valid"
    );
    // A static's receiver of no static's read, of no class of the tree,
    // or of a class that does not inherit the static.
    let static_read = |t: &TypedAst| *t.inherited_static_receivers.keys().next().unwrap();
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let this = expression_ids(t, |e| matches!(e.kind, TypedExprKind::This))[0];
            t.inherited_static_receivers.insert(this, name("D"));
        }),
        "a static's receiver lists no static's read or call"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let read = static_read(t);
            t.inherited_static_receivers.insert(read, name("Q"));
        }),
        "a static's receiver lists no expression or no class of the tree"
    );
    // Of a read the walk does not reach (a copy of the listed one).
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let read = static_read(t);
            let listed = t.try_expr(read).unwrap();
            let (kind, ty) = (listed.kind.clone(), listed.ty.clone());
            let copy = expr(t, kind, ty);
            t.inherited_static_receivers.insert(copy, name("D"));
        }),
        "a static's receiver lists no expression or no class of the tree"
    );
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let read = static_read(t);
            t.inherited_static_receivers.insert(read, name("P"));
        }),
        "a static's receiver is no class that inherits the static"
    );
}

/// A subclass of a class of the global scope whose static is declared up
/// the global chain (`isError` is `Error`'s, `F` extends `TypeError`),
/// and a subclass of that one with a constructor in which a closure runs.
const GLOBAL_SUBCLASSES: &str = "class F extends TypeError {\n  m(): number {\n    return 1;\n  }\n}\nclass G extends F {\n  constructor() {\n    super(\"g\");\n    const f = (): void => {\n      console.log(1);\n    };\n    f();\n  }\n  m(): number {\n    return super.m();\n  }\n}\nfunction main(): number {\n  return (F.isError(1) ? 1 : 0) + new G().m();\n}\n";

#[test]
fn the_validators_guards_of_inheritance_hold_past_the_trees_classes_and_in_closures() {
    // Valid as lowered: `F.isError` is `Error`'s static through
    // `TypeError`, the global chain the lowering noted.
    let (typed_ast, mut externals) = lowered_tree(GLOBAL_SUBCLASSES);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // Without the global chain past `TypeError`, `isError` is no static
    // of a class `F` extends.
    externals.class_parents.remove(&prelude("TypeError"));
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a static's receiver is no class that inherits the static"
    );
    // A static of a built-in's constructor (`host_statics`): its call and
    // its read are listed with the class they are reached through, which
    // extends the built-in's class whose constructor's interface has it.
    let (typed_ast, mut externals) = lowered_tree(
        "class R extends RegExp {}\nfunction main(): string {\n  const f = R.escape;\n  return R.escape(\".\") + f(\".\");\n}\n",
    );
    assert_eq!(typed_ast.inherited_static_receivers.len(), 3);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    externals.constructor_interfaces.clear();
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a static's receiver is no class that inherits the static"
    );
    externals
        .constructor_interfaces
        .insert(prelude("RegExp"), prelude("MapConstructor"));
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a static's receiver is no class that inherits the static"
    );
    let super_method = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::SuperMethodCall { .. })
        })[0]
    };
    let owner_of = |owner: MangledName| {
        move |t: &mut TypedAst| {
            let id = super_method(t);
            if let TypedExprKind::SuperMethodCall { owner: at, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                *at = owner;
            }
        }
    };
    // A `super.m(…)` of a class of the global scope past the tree's: of
    // `Error`, on `G`'s chain, past the ancestor check (to the method's
    // lookup); of `RangeError`, off it, not.
    assert_ne!(
        defect_after(GLOBAL_SUBCLASSES, owner_of(prelude("Error"))),
        "a `super.m(…)` outside a class's member or of no base of its class"
    );
    assert_eq!(
        defect_after(GLOBAL_SUBCLASSES, owner_of(prelude("RangeError"))),
        "a `super.m(…)` outside a class's member or of no base of its class"
    );
    // A `super(…)` moved into a closure of the constructor: no
    // constructor's (JavaScript's arrow reads the constructor's `super`,
    // which no form of the contract writes).
    assert_eq!(
        defect_after(GLOBAL_SUBCLASSES, |t| {
            let super_call =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::SuperCtorCall { .. }))[0];
            let log = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::MethodCall { member: submilli_front_end::Member::Named(name), .. } if name.name == "log"),
            )[0];
            for id in statement_ids(t, |kind| matches!(kind, TypedStmtKind::Expr(_))) {
                if let TypedStmtKind::Expr(value) = &mut t.try_stmt_mut(id).unwrap().kind {
                    if *value == super_call {
                        *value = log;
                    } else if *value == log {
                        *value = super_call;
                    }
                }
            }
        }),
        "a `super(…)` outside a constructor or not of its class's base"
    );
    // A `super.m(…)` outside any class's member: moved into `main`.
    assert_eq!(
        defect_after(GLOBAL_SUBCLASSES, |t| {
            let call = super_method(t);
            let kind = t.try_expr(call).unwrap().kind.clone();
            // The `0` of `main`'s conditional, its only one.
            let target = expression_ids(
                t,
                |e| matches!(e.kind, TypedExprKind::Number(n) if n == 0.0),
            )[0];
            t.try_expr_mut(target).unwrap().kind = kind;
        }),
        "a `super.m(…)` outside a class's member or of no base of its class"
    );
}

#[test]
fn a_field_of_a_global_base_read_through_a_subclass_of_the_script_is_the_one_noted() {
    // `message` is `Error`'s, read through `E`'s instance: the lowering
    // notes it of `E` (`Externals::class_fields`); a read the lowering
    // did not note, past the tree's classes, is no property of `E`.
    let source = "class E extends Error {}\nfunction main(): number {\n  return new E(\"m\").message.length;\n}\n";
    assert_eq!(
        defect_after(source, |t| {
            let read = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "message"),
            )[0];
            if let TypedExprKind::FieldAccess { name, .. } = &mut t.try_expr_mut(read).unwrap().kind
            {
                name.name = "cause".to_string();
            }
        }),
        "a field read names no property of its receiver's class"
    );
}

#[test]
fn a_subclass_lowers_with_its_base_its_inherited_constructor_and_its_statics_receivers() {
    let (typed_ast, _) = lowered_tree(SUBCLASSES);
    let class = |name: &str| {
        typed_ast
            .types
            .iter()
            .find_map(|declaration| match declaration {
                submilli_front_end::typed_ast::TypedTypeDecl::Class(declaration)
                    if declaration.name.name == name =>
                {
                    Some(declaration)
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(class("D").parent(), Some(&name("P")));
    assert_eq!(class("E").parent(), Some(&name("D")));
    // `E` takes `D`'s constructor, which takes nothing.
    assert!(class("E").constructor.is_none());
    assert!(class("E").inherited_ctor_params.is_empty());
    // `D.n` and `D.make()` read and call `P`'s statics at `D`.
    let receivers: Vec<&MangledName> = typed_ast.inherited_static_receivers.values().collect();
    assert_eq!(receivers, vec![&name("D"), &name("D")]);
}

/// INT-066's forms the validator holds: a static accessor's setter
/// called as a held write's store, a union of subclasses' instances
/// viewed as their base's, and a static method read as a value through
/// a subclass.
const CLASS_MEMBERS: &str = "class A {\n  v: number = 1;\n  m(): number {\n    return this.v;\n  }\n  static s: number = 0;\n  static get x(): number {\n    return A.s;\n  }\n  static set x(n: number) {\n    A.s = n;\n  }\n  static sm(): number {\n    return 2;\n  }\n  static f(n: number): void {\n    A.s = n;\n  }\n}\nclass B extends A {\n  b: number = 2;\n}\nclass C extends A {\n  c: number = 3;\n}\nclass Z {\n  z: number = 0;\n}\nfunction main(): number {\n  const u: B | C = Math.random() < 2 ? new B() : new C();\n  const f = B.sm;\n  const w = (A.x = 5);\n  A.f(1);\n  return u.m() + f() + w + new Z().z;\n}\n";

#[test]
fn the_validators_guards_of_the_class_members_hold() {
    let (typed_ast, externals) = lowered_tree(CLASS_MEMBERS);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let a = name("A");
    let setter = super::static_names::marked(&a, "x", &["<set>"]);
    let getter = super::static_names::marked(&a, "x", &["<get>"]);
    let setter_call = |t: &TypedAst| {
        expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if *mangled == setter),
        )[0]
    };
    // The held write's store calls a function that is no setter: it
    // writes nothing.
    let to_getter = getter;
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let id = setter_call(t);
            if let TypedExprKind::Call { mangled, args, .. } = &mut t.try_expr_mut(id).unwrap().kind
            {
                *mangled = to_getter;
                args.clear();
            }
        }),
        "an assignment used as a value writes nothing"
    );
    // The store calls a function of one argument that is no setter (of
    // the tree, `A.f`), or no function of the tree: it writes nothing.
    let plain = submilli_front_end::mangle::static_member(&a, "f");
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let id = setter_call(t);
            if let TypedExprKind::Call { mangled, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *mangled = plain;
            }
        }),
        "an assignment used as a value writes nothing"
    );
    let outside = super::static_names::marked(&name("Elsewhere"), "x", &["<set>"]);
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let id = setter_call(t);
            if let TypedExprKind::Call { mangled, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *mangled = outside;
            }
        }),
        "an assignment used as a value writes nothing"
    );
    // The setter's argument is no read of the held value.
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let id = setter_call(t);
            let five = expression_ids(
                t,
                |e| matches!(e.kind, TypedExprKind::Number(n) if n == 5.0),
            )[0];
            if let TypedExprKind::Call { args, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                args[0] = five;
            }
        }),
        "an assignment used as a value writes no read of its temporary"
    );
    let upcast = |t: &TypedAst| {
        expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::Cast { target_ty: Type::ClassRef { name, .. }, .. } if name == "A"),
        )[0]
    };
    // The union's view with a check, and as a class its members do not
    // extend.
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let id = upcast(t);
            if let TypedExprKind::Cast {
                check, target_ty, ..
            } = &mut t.try_expr_mut(id).unwrap().kind
            {
                *check = Some(Box::new(target_ty.clone()));
            }
        }),
        "a cast that is no class's view of a union"
    );
    // The view's node of another type than its target's.
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let id = upcast(t);
            let cast = t.try_expr_mut(id).unwrap();
            cast.ty = Type::Number;
        }),
        "a cast that is no class's view of a union"
    );
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let z = expression_ids(
                t,
                |e| matches!(&e.ty, Type::ClassRef { name, .. } if name == "Z"),
            )[0];
            let z_ty = t.try_expr(z).unwrap().ty.clone();
            let id = upcast(t);
            let cast = t.try_expr_mut(id).unwrap();
            cast.ty = z_ty.clone();
            if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                *target_ty = z_ty;
            }
        }),
        "a cast that is no view through a bound"
    );
    // A static method read as a value through a subclass is listed at it;
    // listed at a class that does not inherit it, it is no receiver.
    let reference = expression_ids(
        &typed_ast,
        |e| matches!(&e.kind, TypedExprKind::FunctionRef { mangled, .. } if *mangled == submilli_front_end::mangle::static_member(&a, "sm")),
    )[0];
    assert_eq!(
        typed_ast.inherited_static_receivers.get(&reference),
        Some(&name("B"))
    );
    assert_eq!(
        defect_after(CLASS_MEMBERS, |t| {
            let receiver = t.inherited_static_receivers.values_mut().next().unwrap();
            *receiver = name("Z");
        }),
        "a static's receiver is no class that inherits the static"
    );
}

// ----------------------------------------------------------------------
// Receivers a call passes (INT-054, CD-020 (b))
// ----------------------------------------------------------------------

/// A call's `?.` of a member, which holds the member's receiver.
const RECEIVER_CHAIN: &str = "type H = { at?: (i: number) => number | undefined; push(x: number): number };\nfunction f(x: H): number | undefined { return x.at?.(1); }";

/// A dispatched call of a field held at an interface with a call signature.
const SIGNATURE_DISPATCH: &str = "interface NumFn { (x: number): string }\nfunction g(x: string | { charAt: NumFn }): string { return x.charAt(1); }";

/// The receiver `CallClosure`s of `typed_ast` pass: the call and its
/// receiver.
fn passed_receivers(typed_ast: &TypedAst) -> Vec<(ExprId, ExprId)> {
    expression_ids(typed_ast, |e| {
        matches!(
            &e.kind,
            TypedExprKind::CallClosure {
                receiver: Some(_),
                ..
            }
        )
    })
    .into_iter()
    .filter_map(|call| match typed_ast.try_expr(call).unwrap().kind {
        TypedExprKind::CallClosure {
            receiver: Some(receiver),
            ..
        } => Some((call, receiver)),
        _ => None,
    })
    .collect()
}

#[test]
fn a_chains_held_receiver_is_valid_before_its_held_value_alone() {
    // `Sequence { const #object_0 = x; const #chain_1 = #object_0.at;
    // #chain_1 === undefined ? undefined : #chain_1(1) with #object_0 }`.
    let (typed_ast, externals) = lowered_tree(RECEIVER_CHAIN);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(passed_receivers(&typed_ast).len(), 1);
    let sequence = || {
        move |t: &TypedAst| {
            expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::Sequence { stmts, .. } if stmts.len() == 2),
            )[0]
        }
    };
    // The receiver's declaration after the held value's: the form holds
    // one value and no other statement.
    assert_eq!(
        defect_after(RECEIVER_CHAIN, |t| {
            let form = sequence()(t);
            if let TypedExprKind::Sequence { stmts, .. } = &mut t.try_expr_mut(form).unwrap().kind {
                stmts.reverse();
            }
        }),
        "an optional chain's held value is not tested"
    );
    // A declaration of another role before the held value: no held form.
    assert_eq!(
        defect_after(RECEIVER_CHAIN, |t| {
            let held = statement_ids(
                t,
                |s| matches!(s, TypedStmtKind::Const { name, .. } if of_role(&name.name, "object")),
            )[0];
            if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(held).unwrap().kind {
                name.name = "#argument_9".to_string();
            }
            for read in expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if of_role(&ident.name, "object")),
            ) {
                if let TypedExprKind::LocalRef { ident, .. } =
                    &mut t.try_expr_mut(read).unwrap().kind
                {
                    ident.name = "#argument_9".to_string();
                }
            }
        }),
        "an optional chain's test outside its held form"
    );
}

#[test]
fn a_calls_receiver_is_walked_as_a_value() {
    // The receiver is a value the walk checks: one that reads a name no
    // scope declares is invalid.
    let valid = defect_after(RECEIVER_CHAIN, |_| {});
    assert_eq!(valid, "valid");
    let found = defect_after(RECEIVER_CHAIN, |t| {
        let (_, receiver) = passed_receivers(t)[0];
        if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(receiver).unwrap().kind {
            ident.name = "#object_77".to_string();
        }
    });
    assert_ne!(found, "valid");
    // A receiver beside a callee of no function type is the callee's
    // defect still.
    let found = defect_after(RECEIVER_CHAIN, |t| {
        let (call, _) = passed_receivers(t)[0];
        let TypedExprKind::CallClosure { callee, .. } = t.try_expr(call).unwrap().kind else {
            panic!("a call");
        };
        t.try_expr_mut(callee).unwrap().ty = Type::Number;
    });
    assert_ne!(found, "valid");
}

#[test]
fn an_interface_signatures_view_of_a_callee_is_held_to_its_form() {
    // `(#callee_n! as (x: number) => string)(…)` with the held receiver:
    // a function type, with no check, of the view's own type.
    let (typed_ast, externals) = lowered_tree(SIGNATURE_DISPATCH);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let view = |t: &TypedAst| {
        let (call, _) = passed_receivers(t)[0];
        let TypedExprKind::CallClosure { callee, .. } = t.try_expr(call).unwrap().kind else {
            panic!("a call");
        };
        callee
    };
    let message = "a cast that is no view of an interface's call signature";
    assert_eq!(
        defect_after(SIGNATURE_DISPATCH, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *check = Some(Box::new(Type::Number));
            }
        }),
        message
    );
    assert_eq!(
        defect_after(SIGNATURE_DISPATCH, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *target_ty = function_type(2);
            }
        }),
        message
    );
    assert_eq!(
        defect_after(SIGNATURE_DISPATCH, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *target_ty = Type::Number;
            }
            t.try_expr_mut(view).unwrap().ty = Type::Number;
        }),
        message
    );
}

#[test]
fn a_super_get_or_super_set_outside_a_class_s_member_is_a_defect() {
    // CD-021's `SuperGet` and `SuperSet` (INT-070) call a base's accessor
    // on the instance: outside a class's member there is none.
    assert_eq!(
        defect_of_value(|t| expr(
            t,
            TypedExprKind::SuperGet {
                owner: name("B"),
                name: ident("x"),
            },
            Type::Number,
        )),
        "a `super` accessor's call outside a class's member"
    );
    assert_eq!(
        defect(&tree(|t| {
            let value = number(t);
            vec![stmt(
                t,
                TypedStmtKind::SuperSet {
                    owner: name("B"),
                    name: ident("x"),
                    value,
                },
            )]
        })),
        "a `super` accessor's call outside a class's member"
    );
}

#[test]
fn a_patterns_setter_store_is_a_setters_call() {
    // A static setter's call as an assignment pattern's store, the pattern
    // used as a value (INT-074, D-494): taken; its call made a call of a
    // function of the tree that is no setter (the getter, of no argument
    // given one), no store.
    const SOURCE: &str = "class C {\n  static n: number = 0;\n  static get s(): number {\n    return C.n;\n  }\n  static set s(v: number) {\n    C.n = v;\n  }\n}\nfunction main(): number {\n  const r = ([C.s] = [5]);\n  return r.length + C.n;\n}\n";
    let setter = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Call { mangled, args, .. }
                if mangled.as_str().ends_with("#<set>") && args.len() == 1)
        })[0]
    };
    assert_eq!(
        defect_after(SOURCE, |t| {
            let id = setter(t);
            let getter = t
                .functions
                .iter()
                .find(|function| function.mangled_name.as_str().ends_with("#<get>"))
                .map(|function| function.mangled_name.clone())
                .unwrap();
            if let TypedExprKind::Call { mangled, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *mangled = getter;
            }
        }),
        "an assignment pattern used as a value runs a statement that writes nothing"
    );
}

#[test]
fn a_redeclared_statics_view_is_a_declaration_the_validator_takes() {
    // `Sequence { const #redeclared_n: T = <read> } #redeclared_n` (I-352):
    // a union's member, an object of more fields, an array, a function, a
    // literal's primitive, a subclass's instance, a method's result. (The
    // fields, their members and the arrays are `readonly`: a writable one
    // narrowed is invariant, O-20 and O-21, PRF-020, D-933.)
    for source in [
        "class U {\n  static readonly v: string | number = \"a\";\n  static t(): string {\n    return this.v.toString();\n  }\n}\nclass N extends U {\n  static readonly v: number = 2;\n}\nfunction main(): string { return N.t(); }\n",
        "class B {\n  static readonly o: { readonly a: number; readonly b?: string } = { a: 1 };\n  static m(): number {\n    return this.o.a;\n  }\n}\nclass D extends B {\n  static readonly o: { readonly a: number; readonly b: string } = { a: 2, b: \"x\" };\n}\nfunction main(): number { return D.m(); }\n",
        "class B {\n  static readonly xs: readonly (string | number)[] = [\"a\"];\n  static m(): number {\n    return this.xs.length;\n  }\n}\nclass D extends B {\n  static readonly xs: readonly number[] = [1];\n}\nfunction main(): number { return D.m(); }\n",
        "class B {\n  static readonly k: () => string | number = (): string | number => \"x\";\n  static m(): string | number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static readonly k = (): number => 2;\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n",
        "class A {\n  static readonly k: string = \"a\";\n  static t(): number {\n    return this.k.length;\n  }\n}\nclass B extends A {\n  static readonly k = \"bb\";\n}\nfunction main(): number { return B.t(); }\n",
        "class S {\n  static readonly one: S = new S();\n  static get(): S {\n    return this.one;\n  }\n}\nclass Q extends S {\n  static readonly one: Q = new Q();\n}\nfunction main(): number { return Q.get() instanceof Q ? 1 : 0; }\n",
        "class B {\n  static k(): string | number {\n    return \"x\";\n  }\n  static m(): string | number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n",
    ] {
        let (typed_ast, externals) = lowered_tree(source);
        assert_eq!(defect_with(&typed_ast, &externals), "valid", "{source}");
        let held = statement_ids(&typed_ast, |kind| {
            matches!(kind, TypedStmtKind::Const { name, .. }
                if of_role(&name.name, super::static_copies::REDECLARED_TEMPORARY))
        });
        assert!(!held.is_empty(), "{source}");
    }
    // Its declaration renamed to no temporary's role (its read too): no
    // temporary of a sequence.
    let source = "class U {\n  static readonly v: string | number = \"a\";\n  static t(): string {\n    return this.v.toString();\n  }\n}\nclass N extends U {\n  static readonly v: number = 2;\n}\nfunction main(): string { return N.t(); }\n";
    assert_eq!(
        defect_after(source, |t| {
            let held = statement_ids(t, |kind| {
                matches!(kind, TypedStmtKind::Const { name, .. }
                    if of_role(&name.name, super::static_copies::REDECLARED_TEMPORARY))
            });
            for id in held {
                if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(id).unwrap().kind {
                    name.name = "#nothing_0".to_string();
                }
            }
            let reads = expression_ids(t, |e| {
                matches!(&e.kind, TypedExprKind::LocalRef { ident, .. }
                    if of_role(&ident.name, super::static_copies::REDECLARED_TEMPORARY))
            });
            for id in reads {
                if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(id).unwrap().kind
                {
                    ident.name = "#nothing_0".to_string();
                }
            }
        }),
        "a sequence declares no temporary"
    );
}

#[test]
fn a_held_write_javascript_rejects_is_one_throw_in_the_writes_place() {
    // A base's field written through `super` on a class with its own
    // accessor of the name (I-352): the value held, then a block of one
    // `throw` where the write would be, as a statement and as a value.
    for write in ["super.s = 3;", "const r = (super.s = 3);"] {
        let source = format!(
            "class A {{\n  static s: number = 1;\n}}\nclass B extends A {{\n  static get s(): number {{\n    return 2;\n  }}\n  static set s(v: number) {{}}\n  static w(): void {{\n    {write}\n  }}\n}}\nfunction main(): number {{\n  B.w();\n  return 0;\n}}\n"
        );
        // Its `throw` made an expression's statement: no write.
        assert_eq!(
            defect_after(&source, |t| {
                let id = statement_ids(t, |kind| matches!(kind, TypedStmtKind::Throw { .. }))[0];
                let statement = t.try_stmt_mut(id).unwrap();
                if let TypedStmtKind::Throw { value } = statement.kind {
                    statement.kind = TypedStmtKind::Expr(value);
                }
            }),
            "an assignment used as a value writes nothing",
            "{write}"
        );
        // The block emptied, or the `throw` in the block's place: no block
        // of one `throw`.
        let blocks = |t: &TypedAst| {
            statement_ids(t, |kind| matches!(kind, TypedStmtKind::Block(stmts) if stmts.len() == 1))
                .into_iter()
                .find(|id| {
                    matches!(&t.try_stmt(*id).unwrap().kind, TypedStmtKind::Block(stmts)
                        if matches!(t.try_stmt(stmts[0]).unwrap().kind, TypedStmtKind::Throw { .. }))
                })
                .unwrap()
        };
        assert_eq!(
            defect_after(&source, |t| {
                let id = blocks(t);
                t.try_stmt_mut(id).unwrap().kind = TypedStmtKind::Block(Vec::new());
            }),
            "an assignment used as a value writes nothing",
            "{write}"
        );
        assert_eq!(
            defect_after(&source, |t| {
                let id = blocks(t);
                let thrown = match &t.try_stmt(id).unwrap().kind {
                    TypedStmtKind::Block(stmts) => t.try_stmt(stmts[0]).unwrap().kind.clone(),
                    other => panic!("{other:?}"),
                };
                t.try_stmt_mut(id).unwrap().kind = thrown;
            }),
            "an assignment used as a value writes nothing",
            "{write}"
        );
    }
}

/// A dispatch by class of a read (`f`), a write by class as a value
/// (`f`'s `u.x = 5`), an assignment pattern's target written by class (a
/// statement the pattern's walk reaches, `g`), and a write beside the
/// objects of no class (`h`) (INT-065).
const CLASS_DISPATCH: &str = "class A {\n  x: number = 1;\n  a = 0;\n}\nclass B {\n  x: number = 2;\n  b = 0;\n}\nclass P {\n  y: number = 1;\n  p = 0;\n}\nclass Q {\n  y: number = 2;\n  q = 0;\n}\nclass E {\n  k: string = \"e\";\n}\nfunction f(u: A | B): number {\n  const r = u.x;\n  return r + (u.x = 5);\n}\nfunction g(v: P | Q): void {\n  [v.y] = [3];\n  ({ y: v.y } = { y: 4 });\n}\nfunction h(r: E | { k: string }): void {\n  r.k = \"w\";\n}\nfunction main(): number {\n  return 0;\n}\n";

/// The `instanceof` test of the class `class` in `typed_ast`, the first.
fn class_test(typed_ast: &TypedAst, class: &str) -> ExprId {
    expression_ids(
        typed_ast,
        |e| matches!(&e.kind, TypedExprKind::InstanceOf { class: Type::ClassRef { name, .. }, .. } if name == class),
    )[0]
}

/// The views with no check of a held value as the class `class`.
fn class_casts(typed_ast: &TypedAst, class: &str) -> Vec<ExprId> {
    expression_ids(
        typed_ast,
        |e| matches!(&e.kind, TypedExprKind::Cast { target_ty: Type::ClassRef { name, .. }, check: None, .. } if name == class),
    )
}

/// The class instance type `ty`'s view, renamed to `to` (its mangled name
/// too), keeping the package.
fn renamed_class(ty: &Type, to: &str) -> Type {
    match ty {
        Type::ClassRef { package, args, .. } => Type::ClassRef {
            mangled: name(to),
            package: package.clone(),
            name: to.to_string(),
            args: args.clone(),
        },
        other => other.clone(),
    }
}

#[test]
fn a_view_through_a_bound_is_the_instance_the_class_test_proved() {
    // A receiver read through its bound beside the class's other instance:
    // the value refined to the class at both instances' type arguments.
    const SOURCE: &str = "class Box<V> { constructor(readonly v: V) {} }\nclass Other<V> { constructor(readonly v: V) {} }\nfunction f<T extends Box<number>>(m: Readonly<T> | Box<string>): string { return `${m.v}`; }\nfunction main(): string { return f<Box<number>>(new Box(1)) + new Other(1).v; }\n";
    const NO_VIEW: &str = "a cast that is no view of a held receiver";
    let views = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Cast { target_ty: Type::Refined { ty, .. }, .. }
                if matches!(&**ty, Type::ClassRef { name, .. } if name == "Box"))
        })
    };
    let (typed_ast, externals) = lowered_tree(SOURCE);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let [view] = views(&typed_ast)[..] else {
        panic!("one view of the class");
    };
    let TypedExprKind::Cast { target_ty, .. } = &typed_ast.try_expr(view).unwrap().kind else {
        panic!("a view");
    };
    let Type::Refined { original, ty } = target_ty.clone() else {
        panic!("a refinement");
    };
    let Type::ClassRef { args, .. } = &*ty else {
        panic!("a class's instance");
    };
    assert_eq!(
        args.as_slice(),
        [Type::Union(vec![Type::Number, Type::String])]
    );
    let viewed_as = |original: Type, ty: Type| {
        let target = Type::Refined {
            original: Box::new(original),
            ty: Box::new(ty),
        };
        defect_after(SOURCE, |t| {
            record_type(t, &target);
            let cast = t.try_expr_mut(view).unwrap();
            if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                *target_ty = target.clone();
            }
            cast.ty = target.clone();
        })
    };
    assert_eq!(viewed_as((*original).clone(), (*ty).clone()), "valid");
    // Of another type than the receiver's; of a class nothing proved.
    assert_eq!(viewed_as(Type::Number, (*ty).clone()), NO_VIEW);
    assert_eq!(
        viewed_as((*original).clone(), renamed_class(&ty, "Other")),
        NO_VIEW
    );
}

#[test]
fn a_generic_forms_bound_is_the_one_the_lowering_noted() {
    // A form that is no type parameter: the tree does not say the class's
    // instance that bounds it (`instance_bounds`).
    const SOURCE: &str = "class C { n = 1; get size(): number { return this.n; } }\nfunction f<O extends { s: C }>(m: O[\"s\"] | Set<string>): number { return m.size; }\nfunction main(): number { return f(new C()); }\n";
    let (typed_ast, mut externals) = lowered_tree(SOURCE);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert!(!externals.instance_bounds.is_empty());
    // Another class than the bound's, and no note.
    for bounds in externals.instance_bounds.values_mut() {
        for bound in bounds.values_mut() {
            *bound = renamed_class(bound, "Set");
        }
    }
    assert_ne!(defect_with(&typed_ast, &externals), "valid");
    externals.instance_bounds.clear();
    assert_ne!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn a_nested_patterns_view_is_of_a_kind_with_its_note_and_no_check() {
    const NO_VIEW: &str = "a cast that is no view of a pattern's value";
    const SOURCE: &str = "function f({ q: { length = 1 } } = { q: {} }): number { return length; }\nfunction main(): number { return f({ q: [1, 2] }); }\n";
    let (typed_ast, externals) = lowered_tree(SOURCE);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let noted: Vec<ExprId> = externals.kind_views.iter().copied().collect();
    assert!(!noted.is_empty());
    for view in noted {
        let changed = |change: &dyn Fn(&mut TypedExpr)| {
            defect_after(SOURCE, |t| change(t.try_expr_mut(view).unwrap()))
        };
        assert_eq!(
            changed(&|cast| {
                if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                    *target_ty = Type::Number;
                }
                cast.ty = Type::Number;
            }),
            NO_VIEW
        );
        assert_eq!(
            changed(&|cast| {
                if let TypedExprKind::Cast { check, .. } = &mut cast.kind {
                    *check = Some(Box::new(Type::String));
                }
            }),
            NO_VIEW
        );
    }
    let mut without = externals;
    without.kind_views.clear();
    assert_ne!(defect_with(&typed_ast, &without), "valid");
}

#[test]
fn the_validators_guards_of_the_dispatch_by_class_hold() {
    let (typed_ast, externals) = lowered_tree(CLASS_DISPATCH);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    const UNPROVEN: &str = "a cast that is no view of a class's instance its test proved";
    // Each test of `A` (the read's, the write's) names `B` instead: the
    // view of `A` its branch reads has no test that proves it.
    for index in 0..2 {
        assert_eq!(
            defect_after(CLASS_DISPATCH, |t| {
                let tests = expression_ids(
                    t,
                    |e| matches!(&e.kind, TypedExprKind::InstanceOf { class: Type::ClassRef { name, .. }, .. } if name == "A"),
                );
                let id = tests[index];
                if let TypedExprKind::InstanceOf { class, .. } =
                    &mut t.try_expr_mut(id).unwrap().kind
                {
                    *class = renamed_class(class, "B");
                }
            }),
            UNPROVEN,
            "test {index}"
        );
    }
    // A view of `A` with a check, or of another type than its target's.
    assert_eq!(
        defect_after(CLASS_DISPATCH, |t| {
            let id = class_casts(t, "A")[0];
            if let TypedExprKind::Cast {
                check, target_ty, ..
            } = &mut t.try_expr_mut(id).unwrap().kind
            {
                *check = Some(Box::new(target_ty.clone()));
            }
        }),
        UNPROVEN
    );
    assert_eq!(
        defect_after(CLASS_DISPATCH, |t| {
            let id = class_casts(t, "A")[0];
            let cast = t.try_expr_mut(id).unwrap();
            cast.ty = renamed_class(&cast.ty, "B");
        }),
        UNPROVEN
    );
    // The last group's view, which the tests before it prove by excluding
    // the rest, made a view of a class they excluded.
    assert_eq!(
        defect_after(CLASS_DISPATCH, |t| {
            let id = class_casts(t, "B")[0];
            let cast = t.try_expr_mut(id).unwrap();
            if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                *target_ty = renamed_class(target_ty, "A");
                cast.ty = target_ty.clone();
            }
        }),
        UNPROVEN
    );
    // The assignment pattern's write by class (a statement of its walk):
    // its test of `P` made a test of `Q`.
    assert_eq!(
        defect_after(CLASS_DISPATCH, |t| {
            let id = class_test(t, "P");
            if let TypedExprKind::InstanceOf { class, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *class = renamed_class(class, "Q");
            }
        }),
        UNPROVEN
    );
    // Under the test of `E`, its view made one of the objects of no class
    // (`h`'s): a test that proved a class's instance admits no such view.
    assert_eq!(
        defect_after(CLASS_DISPATCH, |t| {
            let id = class_casts(t, "E")[0];
            let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind else {
                panic!("a view");
            };
            let Type::Union(members) = t.try_expr(value).unwrap().ty.clone() else {
                panic!("a union");
            };
            let object = members
                .into_iter()
                .find(|member| matches!(member, Type::Object { .. }))
                .unwrap();
            let cast = t.try_expr_mut(id).unwrap();
            if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                *target_ty = object.clone();
            }
            cast.ty = object;
        }),
        "a cast that is no view of a held receiver"
    );
    // `f`'s read's held union made `(A & P) | B`, and the view under the
    // test of `A` made one of `A & P`: a view of several class parts is
    // proven part by part, and nothing proves the `P` (review round 4).
    // (The field read through it, by name, as an intersection's is.)
    let forged = |t: &mut TypedAst| {
        let view = class_casts(t, "A")[0];
        let TypedExprKind::Cast {
            value, target_ty, ..
        } = t.try_expr(view).unwrap().kind.clone()
        else {
            panic!("a view");
        };
        let TypedExprKind::LocalRef { ident, .. } = &t.try_expr(value).unwrap().kind else {
            panic!("a held receiver");
        };
        let held = ident.name.clone();
        let Type::Union(members) = t.try_expr(value).unwrap().ty.clone() else {
            panic!("a union");
        };
        let both = Type::Intersection(vec![target_ty.clone(), renamed_class(&target_ty, "P")]);
        let union = Type::Union(
            members
                .into_iter()
                .map(|member| {
                    if member == target_ty {
                        both.clone()
                    } else {
                        member
                    }
                })
                .collect(),
        );
        record_type(t, &both);
        record_type(t, &union);
        for id in expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == held),
        ) {
            t.try_expr_mut(id).unwrap().ty = union.clone();
        }
        for id in statement_ids(
            t,
            |s| matches!(s, TypedStmtKind::Const { name, .. } if name.name == held),
        ) {
            if let TypedStmtKind::Const { ty, .. } = &mut t.try_stmt_mut(id).unwrap().kind {
                *ty = union.clone();
            }
        }
        let cast = t.try_expr_mut(view).unwrap();
        if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
            *target_ty = both.clone();
        }
        cast.ty = both;
    };
    let (mut tree, mut externals) = lowered_tree(CLASS_DISPATCH);
    forged(&mut tree);
    externals.fields.insert("x".to_string());
    assert_eq!(
        defect_with(&tree, &externals),
        "a cast that is no view of a held receiver"
    );
    // A write's chain whose condition is no test of a class: it writes
    // nothing a held write knows (as a value, `f`'s; an assignment
    // pattern's, held), or its views of the held receiver are proven by
    // nothing (where the walk reaches it as a statement).
    let writes_of = |class: &str| {
        let (t, _) = lowered_tree(CLASS_DISPATCH);
        let tests = expression_ids(
            &t,
            |e| matches!(&e.kind, TypedExprKind::InstanceOf { class: Type::ClassRef { name, .. }, .. } if name == class),
        );
        statement_ids(
            &t,
            |s| matches!(s, TypedStmtKind::If { condition, .. } if tests.contains(condition)),
        )
    };
    for class in ["A", "P", "E"] {
        let ifs = writes_of(class);
        assert!(!ifs.is_empty(), "{class}");
        for at in ifs {
            let defect = defect_after(CLASS_DISPATCH, |t| {
                let truth = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
                if let TypedStmtKind::If { condition, .. } = &mut t.try_stmt_mut(at).unwrap().kind {
                    *condition = truth;
                }
            });
            assert!(
                [
                    "an assignment used as a value writes nothing",
                    "a cast that is no view through a bound",
                ]
                .contains(&defect.as_str()),
                "{class}: {defect}"
            );
        }
    }
}

/// A dispatch by class over a generic class's instance beside another
/// class's (`f`), and over a refined `this` beside an unrelated class (`P`'s
/// `c`, I-371) (INT-065, review round 1).
const CLASS_DISPATCH_VIEWS: &str = "class G<T> {\n  constructor(public v: T) {}\n}\nclass D {\n  v: number = 1;\n}\nfunction f(u: G<number> | D): number {\n  return u.v === 1 ? 1 : 0;\n}\nclass P {\n  v = 1;\n  c(o: (this & { extra?: number }) | Q): number {\n    return o.v;\n  }\n}\nclass Q {\n  v = 2;\n}\nfunction main(): number {\n  return 0;\n}\n";

#[test]
fn the_validators_class_views_read_type_arguments_and_refinements() {
    let (typed_ast, externals) = lowered_tree(CLASS_DISPATCH_VIEWS);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // The view of `G<number>` made one of `G<string>`: the held value's
    // instance holds no such argument.
    assert_eq!(
        defect_after(CLASS_DISPATCH_VIEWS, |t| {
            let id = class_casts(t, "G")[0];
            let cast = t.try_expr_mut(id).unwrap();
            if let TypedExprKind::Cast {
                target_ty: Type::ClassRef { args, .. },
                ..
            } = &mut cast.kind
            {
                args[0] = Type::String;
            }
            if let Type::ClassRef { args, .. } = &mut cast.ty {
                args[0] = Type::String;
            }
            let ty = cast.ty.clone();
            record_type(t, &ty);
        }),
        "a cast that is no view of a class's instance its test proved"
    );
    // The view under the test of `Q` made one of the held union's refined
    // `this`: a view of a class's refinement is held to the tests as a
    // class's view is (the test proves a `Q`, not a `P`).
    assert_eq!(
        defect_after(CLASS_DISPATCH_VIEWS, |t| {
            let id = class_casts(t, "Q")[0];
            let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind else {
                panic!("a view");
            };
            let Type::Union(members) = t.try_expr(value).unwrap().ty.clone() else {
                panic!("a union");
            };
            let refined = members
                .into_iter()
                .find(|member| matches!(member, Type::Refined { .. }))
                .unwrap();
            let cast = t.try_expr_mut(id).unwrap();
            if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
                *target_ty = refined.clone();
            }
            cast.ty = refined;
        }),
        "a cast that is no view of a held receiver"
    );
}

/// A dispatch by class whose held union holds an intersection of two
/// classes' instances (`f`), which the contract writes as an intersection
/// (INT-065, review round 2).
const CLASS_DISPATCH_PARTS: &str = "class A {\n  x = 1;\n}\nclass C {\n  c = 0;\n}\nclass B {\n  x = 2;\n}\nfunction f(u: (A & C) | B): number {\n  return u.x;\n}\nfunction main(): number {\n  return 0;\n}\n";

#[test]
fn the_validators_class_views_read_an_intersection_s_class_parts() {
    let (typed_ast, externals) = lowered_tree(CLASS_DISPATCH_PARTS);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // The tree is valid only as the intersection's class parts tell: its
    // member is an `A` (excluded by a failed test of `A`, or proven by
    // one). The test made one of another class: the view under it is
    // proven by nothing.
    let tested = expression_ids(&typed_ast, |e| {
        matches!(e.kind, TypedExprKind::InstanceOf { .. })
    });
    assert_eq!(tested.len(), 1);
    let defect = defect_after(CLASS_DISPATCH_PARTS, |t| {
        if let TypedExprKind::InstanceOf { class, .. } =
            &mut t.try_expr_mut(tested[0]).unwrap().kind
        {
            let to = if matches!(class, Type::ClassRef { name, .. } if name == "B") {
                "C"
            } else {
                "B"
            };
            *class = renamed_class(class, to);
        }
    });
    assert_eq!(
        defect,
        "a cast that is no view of a class's instance its test proved"
    );
}

/// A script that exports a function, a global, a class with a static
/// method and field, an interface, and a function under another name.
const EXPORTS: &str = "export function f(): number {\n  return 1;\n}\nexport const x = 2;\nexport class C {\n  static s = 3;\n  static m(): number {\n    return 4;\n  }\n}\nexport interface I {\n  a: number;\n}\nexport { f as g };\n";

#[test]
fn the_validators_guards_of_the_exports_hold() {
    use submilli_front_end::typed_ast::ExportKind;
    let (typed_ast, externals) = lowered_tree(EXPORTS);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let entries: Vec<(&str, &str, ExportKind)> = typed_ast
        .exports
        .iter()
        .map(|entry| {
            (
                entry.public_name.as_str(),
                entry.target.as_str(),
                entry.kind,
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            ("main#f", "main#f", ExportKind::Function),
            ("main#x", "main#x", ExportKind::Global),
            ("main#C#static#m", "main#C#static#m", ExportKind::Function),
            ("main#C#static#s", "main#C#static#s", ExportKind::Global),
            ("main#C", "main#C", ExportKind::Type),
            ("main#I", "main#I", ExportKind::Type),
            ("main#g", "main#f", ExportKind::Function),
        ]
    );
    const NOT_HELD: &str = "an export's target is no declaration of the tree of its kind, or its public name no name of the tree's package";
    let retarget = |index: usize, target: &'static str| {
        move |t: &mut TypedAst| {
            t.exports[index].target = submilli_front_end::mangle::package_symbol("main", target);
        }
    };
    // A function's, a global's and a type's entry of a target the tree
    // does not hold, or holds as another kind.
    assert_eq!(defect_after(EXPORTS, retarget(0, "h")), NOT_HELD);
    assert_eq!(defect_after(EXPORTS, retarget(0, "x")), NOT_HELD);
    assert_eq!(defect_after(EXPORTS, retarget(1, "y")), NOT_HELD);
    assert_eq!(defect_after(EXPORTS, retarget(1, "f")), NOT_HELD);
    assert_eq!(defect_after(EXPORTS, retarget(5, "J")), NOT_HELD);
    assert_eq!(defect_after(EXPORTS, retarget(5, "f")), NOT_HELD);
    // A type's entry under another public name than its own.
    assert_eq!(
        defect_after(EXPORTS, |t| {
            t.exports[5].public_name = name("J");
        }),
        NOT_HELD
    );
    // Two entries of one public name (a function's and a global's share
    // the module's export names).
    assert_eq!(
        defect_after(EXPORTS, |t| {
            t.exports[6].public_name = name("x");
        }),
        "two exports share a public name"
    );
    // A value's entry under a public name of another package.
    assert_eq!(
        defect_after(EXPORTS, |t| {
            t.exports[6].public_name = submilli_front_end::mangle::package_symbol("other", "g");
        }),
        NOT_HELD
    );
}

/// Classes of INT-070's forms: `super.x` of a base's accessor, read and
/// written, through a class between (`M`); a field over a base's method;
/// an abstract property; `super.toString()` through an `Error`.
const OVERRIDES: &str = "class A {\n  v = 1;\n  m(): number {\n    return 1;\n  }\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n}\nclass M extends A {\n  w = 0;\n}\nclass D extends M {\n  m = (): number => 2;\n  override get x(): number {\n    return super.x + 1;\n  }\n  override set x(n: number) {\n    super.x = n;\n  }\n}\nabstract class S {\n  abstract a: number;\n}\nclass T extends S {\n  a = 3;\n}\nclass E extends Error {\n  override toString(): string {\n    return super.toString();\n  }\n}\nfunction main(): number {\n  return new D().x + new T().a + String(new E(\"e\")).length;\n}\n";

/// The class `name` of `typed_ast`, for a mutation.
fn named_class<'t>(
    typed_ast: &'t mut TypedAst,
    name: &str,
) -> &'t mut submilli_front_end::typed_ast::TypedClassDecl {
    typed_ast
        .types
        .iter_mut()
        .find_map(|declaration| match declaration {
            submilli_front_end::typed_ast::TypedTypeDecl::Class(class)
                if class.name.name == name =>
            {
                Some(class)
            }
            _ => None,
        })
        .unwrap()
}

/// The id of the first `SuperGet` of `typed_ast`.
fn super_get_of(typed_ast: &TypedAst) -> ExprId {
    expression_ids(typed_ast, |e| {
        matches!(e.kind, TypedExprKind::SuperGet { .. })
    })[0]
}

/// The id of the first `SuperSet` of `typed_ast`.
fn super_set_of(typed_ast: &TypedAst) -> StmtId {
    statement_ids(typed_ast, |kind| {
        matches!(kind, TypedStmtKind::SuperSet { .. })
    })[0]
}

#[test]
fn a_super_accessor_s_call_is_of_the_nearest_base_that_declares_its_half() {
    // Valid as lowered (`D`'s `super.x` is `A`'s, past `M`); a defect:
    // of no base of the class, of a class not of the tree whose half the
    // lowering did not read, of a half its class does not declare, past a
    // nearer class that declares the name (on its prototype: a method or
    // an accessor).
    let set_owner = |t: &mut TypedAst, owner: &str| {
        let id = super_get_of(t);
        if let TypedExprKind::SuperGet { owner: at, .. } = &mut t.try_expr_mut(id).unwrap().kind {
            *at = name(owner);
        }
    };
    assert_eq!(
        defect_after(OVERRIDES, |t| set_owner(t, "main#T")),
        "a `super` accessor's call of no base of its class"
    );
    // `A`'s getter made abstract: a half that defines nothing a `super`
    // access calls (CD-030), as one the class does not declare.
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            for accessor in &mut named_class(t, "A").accessors {
                if let submilli_front_end::typed_ast::TypedClassAccessor::Getter {
                    abstract_member,
                    ..
                } = accessor
                {
                    *abstract_member = true;
                }
            }
        }),
        "a `super` accessor's call of a half its class does not declare"
    );
    // `E`'s `super.toString()` made a `SuperGet` of `Error`'s `message`,
    // a class of the global scope: a defect where the lowering read no
    // such half (`super_accessors`), valid where it did, the getter alone.
    let to_message = |t: &mut TypedAst| {
        let id = expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::SuperMethodCall { .. })
        })[0];
        let call = t.try_expr_mut(id).unwrap();
        call.kind = TypedExprKind::SuperGet {
            owner: submilli_front_end::mangle::prelude("Error"),
            name: ident("message"),
        };
    };
    assert_eq!(
        defect_after(OVERRIDES, to_message),
        "a `super` accessor's call of a half its class does not declare"
    );
    let (mut typed_ast, mut externals) = lowered_tree(OVERRIDES);
    to_message(&mut typed_ast);
    externals.super_accessors.insert((
        submilli_front_end::mangle::prelude("Error"),
        "message".to_string(),
        false,
    ));
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a `super` accessor's call of a half its class does not declare"
    );
    externals.super_accessors.insert((
        submilli_front_end::mangle::prelude("Error"),
        "message".to_string(),
        true,
    ));
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let id = super_get_of(t);
            if let TypedExprKind::SuperGet { name, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                name.name = "v".to_string();
            }
        }),
        "a `super` accessor's call of a half its class does not declare"
    );
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let id = super_set_of(t);
            if let TypedStmtKind::SuperSet { name, .. } = &mut t.try_stmt_mut(id).unwrap().kind {
                name.name = "m".to_string();
            }
        }),
        "a `super` accessor's call of a half its class does not declare"
    );
    // A getter alone where the call is a setter's.
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            named_class(t, "A").accessors.retain(|accessor| {
                matches!(
                    accessor,
                    submilli_front_end::typed_ast::TypedClassAccessor::Getter { .. }
                )
            });
        }),
        "a `super` accessor's call of a half its class does not declare"
    );
    // `M` declares the name on its prototype (a method of the name).
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            // (`A`'s method moved to `M` under the name, `D`'s field over
            // it unflagged.)
            let mut method = named_class(t, "A").methods.remove(0);
            method.name.name = "x".to_string();
            named_class(t, "M").methods.push(method);
            for field in &mut named_class(t, "D").fields {
                field.over_prototype = false;
            }
        }),
        "a `super` accessor's call past a nearer class that declares the name"
    );
    // `M` declares the name on its prototype (a setter of the name, of
    // an empty body).
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let mut param = named_class(t, "A")
                .accessors
                .iter()
                .find_map(|accessor| match accessor {
                    submilli_front_end::typed_ast::TypedClassAccessor::Setter { param, .. } => {
                        Some(param.clone())
                    }
                    submilli_front_end::typed_ast::TypedClassAccessor::Getter { .. } => None,
                })
                .unwrap();
            param.name = ident("n");
            let body = stmt(t, TypedStmtKind::Block(Vec::new()));
            named_class(t, "M").accessors.push(
                submilli_front_end::typed_ast::TypedClassAccessor::Setter {
                    abstract_member: false,
                    private_name: false,
                    name: ident("x"),
                    param,
                    visibility: submilli_front_end::Visibility::Public,
                    body,
                },
            );
        }),
        "a `super` accessor's call past a nearer class that declares the name"
    );
}

#[test]
fn a_super_method_call_of_a_global_base_is_its_to_string_alone() {
    // `super.toString()` of `Error`, whose prototype's `toString` no
    // class of the chain declares (`prototype_to_strings`): valid; another
    // name (a method the class does not declare), an argument or another
    // type is a defect.
    let call = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::SuperMethodCall { owner, .. }
                if *owner == submilli_front_end::mangle::prelude("Error"))
        })[0]
    };
    let defect = "a `super.toString(…)` of a base of the global scope that is no `toString()`";
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let id = call(t);
            if let TypedExprKind::SuperMethodCall { name, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                name.name = "valueOf".to_string();
            }
        }),
        "a method call names no method of the global scope"
    );
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let id = call(t);
            let one = expr(t, TypedExprKind::Number(1.0), Type::Number);
            if let TypedExprKind::SuperMethodCall { args, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                args.push(one);
            }
        }),
        defect
    );
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let id = call(t);
            t.try_expr_mut(id).unwrap().ty = Type::Number;
        }),
        defect
    );
    // `E`'s base made a package's class (read, as the lowering notes a
    // base), its call of that base: valid, a package's class runs any
    // method it declares (INT-007, D-723); one it does not declare is a
    // defect.
    let (mut typed_ast, mut externals) = lowered_tree(OVERRIDES);
    let other = submilli_front_end::mangle::package_symbol("@acme/x", "Base");
    externals.classes.insert(other.clone());
    externals.class_generics.insert(other.clone(), 0);
    let arities = externals
        .methods
        .get(&(
            submilli_front_end::mangle::prelude("Error"),
            super::validate::MethodKey::Named("toString".to_string()),
        ))
        .cloned()
        .unwrap();
    externals.methods.insert(
        (
            other.clone(),
            super::validate::MethodKey::Named("toString".to_string()),
        ),
        arities,
    );
    named_class(&mut typed_ast, "E").extends =
        Some(submilli_front_end::ClassExtends::plain(other.clone()));
    let id = call(&typed_ast);
    if let TypedExprKind::SuperMethodCall { owner, .. } =
        &mut typed_ast.try_expr_mut(id).unwrap().kind
    {
        *owner = other;
    }
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // (Of a class the lowering wrote no prototype's `toString` for, the
    // `toString()` clause does not hold: the call's result is the
    // method's own business, as any method's.)
    typed_ast.try_expr_mut(id).unwrap().ty = Type::Number;
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    typed_ast.try_expr_mut(id).unwrap().ty = Type::String;
    if let TypedExprKind::SuperMethodCall { name, .. } =
        &mut typed_ast.try_expr_mut(id).unwrap().kind
    {
        name.name = "valueOf".to_string();
    }
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "a method call names no method of the global scope"
    );
}

#[test]
fn an_abstract_property_defines_no_storage_and_over_prototype_is_its_chain_s() {
    // An abstract property of an initializer, a parameter's copy or a
    // bodyless optional method's: a defect. A field's `over_prototype`
    // that is not whether a base's prototype has the name: a defect.
    let defect = "an abstract property that defines its storage";
    let with = |mutate: fn(&mut submilli_front_end::typed_ast::TypedClassField)| {
        defect_after(OVERRIDES, |t| {
            let field = named_class(t, "S")
                .fields
                .iter_mut()
                .find(|field| field.name.name == "a")
                .unwrap();
            mutate(field);
        })
    };
    assert_eq!(with(|field| field.auto_assigned = true), defect);
    assert_eq!(with(|field| field.method_signature = true), defect);
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let one = expr(t, TypedExprKind::Number(1.0), Type::Number);
            let field = named_class(t, "S")
                .fields
                .iter_mut()
                .find(|field| field.name.name == "a")
                .unwrap();
            field.initializer = Some(one);
        }),
        defect
    );
    let flag = "a field's `over_prototype` that is not whether its chain's prototype has the name";
    let flip = |class: &'static str, field: &'static str| {
        defect_after(OVERRIDES, move |t| {
            let field = named_class(t, class)
                .fields
                .iter_mut()
                .find(|candidate| candidate.name.name == field)
                .unwrap();
            field.over_prototype = !field.over_prototype;
        })
    };
    // Over `A`'s method, unflagged; `M`'s `w` and `T`'s `a` flagged over
    // no prototype's member.
    assert_eq!(flip("D", "m"), flag);
    assert_eq!(flip("M", "w"), flag);
    assert_eq!(flip("T", "a"), flag);
    // Past the tree's classes (`E`'s base, `Error`), not read.
    assert_eq!(
        defect_after(OVERRIDES, |t| {
            let one = expr(t, TypedExprKind::Number(1.0), Type::Number);
            named_class(t, "E")
                .fields
                .push(submilli_front_end::typed_ast::TypedClassField {
                    private_name: false,
                    name: ident("extra"),
                    ty: Type::Number,
                    visibility: submilli_front_end::Visibility::Public,
                    readonly: false,
                    optional: false,
                    initializer: Some(one),
                    auto_assigned: false,
                    method_signature: false,
                    over_prototype: true,
                    abstract_property: false,
                    narrowing_check: None,
                    doc: None,
                });
        }),
        "valid"
    );
}

#[test]
fn a_guarded_locals_test_is_valid_and_each_defect_found() {
    // (INT-072, D-453.) `Sequence { if (!#ready_n) { throw … } } <read>`:
    // any other statement there is a sequence's of no temporary.
    let shared = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let y: number | undefined = 2;\n      return 1;\n    case 2:\n      return y ?? 0;\n  }\n  return 0;\n}\n";
    let test_of = |t: &TypedAst| {
        let sequences = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Sequence { .. }));
        let TypedExprKind::Sequence { stmts, .. } = &t.try_expr(sequences[0]).unwrap().kind else {
            panic!("a sequence");
        };
        stmts[0]
    };
    let defect = |mutate: &dyn Fn(&mut TypedAst, StmtId)| {
        defect_after(shared, |t| {
            let test = test_of(t);
            mutate(t, test);
        })
    };
    let no_temporary = "a sequence declares no temporary";
    // Its condition no negation, of no flag, of a local of no flag's name.
    assert_eq!(
        defect(&|t, test| {
            let TypedStmtKind::If { condition, .. } = t.try_stmt(test).unwrap().kind.clone() else {
                panic!("an if");
            };
            let TypedExprKind::Unary { operand, .. } = t.try_expr(condition).unwrap().kind.clone()
            else {
                panic!("a negation");
            };
            if let TypedStmtKind::If { condition, .. } = &mut t.try_stmt_mut(test).unwrap().kind {
                *condition = operand;
            }
        }),
        no_temporary
    );
    assert_eq!(
        defect(&|t, test| {
            let TypedStmtKind::If { condition, .. } = t.try_stmt(test).unwrap().kind.clone() else {
                panic!("an if");
            };
            let truth = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            if let TypedExprKind::Unary { operand, .. } =
                &mut t.try_expr_mut(condition).unwrap().kind
            {
                *operand = truth;
            }
        }),
        no_temporary
    );
    assert_eq!(
        defect(&|t, test| {
            let TypedStmtKind::If { condition, .. } = t.try_stmt(test).unwrap().kind.clone() else {
                panic!("an if");
            };
            let TypedExprKind::Unary { operand, .. } = t.try_expr(condition).unwrap().kind.clone()
            else {
                panic!("a negation");
            };
            if let TypedExprKind::LocalRef { ident, .. } =
                &mut t.try_expr_mut(operand).unwrap().kind
            {
                ident.name = "y".to_string();
            }
        }),
        no_temporary
    );
    // An `else`; a block of two statements; a statement that is no
    // `throw`.
    assert_eq!(
        defect(&|t, test| {
            let TypedStmtKind::If { then_block, .. } = t.try_stmt(test).unwrap().kind.clone()
            else {
                panic!("an if");
            };
            let copy = t.try_stmt(then_block).unwrap().clone();
            let other = t.try_push_stmt(copy).unwrap();
            if let TypedStmtKind::If { else_block, .. } = &mut t.try_stmt_mut(test).unwrap().kind {
                *else_block = Some(other);
            }
        }),
        no_temporary
    );
    assert_eq!(
        defect(&|t, test| {
            let TypedStmtKind::If { then_block, .. } = t.try_stmt(test).unwrap().kind.clone()
            else {
                panic!("an if");
            };
            if let TypedStmtKind::Block(statements) = &mut t.try_stmt_mut(then_block).unwrap().kind
            {
                let first = statements[0];
                statements.push(first);
            }
        }),
        no_temporary
    );
    assert_eq!(
        defect(&|t, test| {
            let TypedStmtKind::If { then_block, .. } = t.try_stmt(test).unwrap().kind.clone()
            else {
                panic!("an if");
            };
            let TypedStmtKind::Block(statements) = t.try_stmt(then_block).unwrap().kind.clone()
            else {
                panic!("a block");
            };
            let TypedStmtKind::Throw { value } = t.try_stmt(statements[0]).unwrap().kind.clone()
            else {
                panic!("a throw");
            };
            t.try_stmt_mut(statements[0]).unwrap().kind = TypedStmtKind::Expr(value);
        }),
        no_temporary
    );
}

#[test]
fn a_guard_tests_then_block_is_a_block_and_member_rests_are_checked() {
    // (INT-072, review round 1.) The test's `then` that is no block.
    let shared = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let y: number | undefined = 2;\n      return 1;\n    case 2:\n      return y ?? 0;\n  }\n  return 0;\n}\n";
    assert_eq!(
        defect_after(shared, |t| {
            let sequences = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Sequence { .. }));
            let TypedExprKind::Sequence { stmts, .. } =
                t.try_expr(sequences[0]).unwrap().kind.clone()
            else {
                panic!("a sequence");
            };
            let TypedStmtKind::If { then_block, .. } = t.try_stmt(stmts[0]).unwrap().kind.clone()
            else {
                panic!("an if");
            };
            let TypedStmtKind::Block(throws) = t.try_stmt(then_block).unwrap().kind.clone() else {
                panic!("a block");
            };
            if let TypedStmtKind::If { then_block, .. } =
                &mut t.try_stmt_mut(stmts[0]).unwrap().kind
            {
                *then_block = throws[0];
            }
        }),
        "a sequence declares no temporary"
    );
    // A rest parameter of a union with a member that is no array or tuple,
    // or of an intersection of two arrays, is none the lowering writes.
    let rest = "function u(...xs: [number] | [string, string]): number { return xs.length; }\n";
    for ty in [
        Type::union(vec![Type::Array(Box::new(Type::Number)), Type::String]),
        Type::Intersection(vec![
            Type::Array(Box::new(Type::Number)),
            Type::Array(Box::new(Type::String)),
        ]),
    ] {
        assert_eq!(
            defect_after(rest, |t| {
                // (Its shapes registered, as the lowering registers a
                // parameter's.)
                let mut types = vec![ty.clone()];
                if let Type::Union(parts) | Type::Intersection(parts) = &ty {
                    types.extend(parts.iter().cloned());
                }
                for part in &types {
                    if let Some(shape) = submilli_front_end::Shape::from_type(part)
                        && !t.shapes.contains(&shape)
                    {
                        t.shapes.push(shape);
                    }
                }
                if let Some(param) = t.functions[0].params.last_mut() {
                    param.ty = ty.clone();
                }
            }),
            "a parameter the lowering does not write"
        );
    }
    // An intersection of the erased slot is no generic rest unless a part
    // is a generic value (a generic intersection's own test).
    let branded = Type::Intersection(vec![Type::Array(Box::new(Type::Number)), Type::String]);
    assert!(!super::calls::is_generic_rest(&branded));
    assert!(super::calls::is_generic_rest(&Type::Intersection(vec![
        Type::TypeVar("T".to_string()),
        Type::Array(Box::new(Type::Number)),
    ])));
}

#[test]
fn a_guard_test_in_a_held_value_sequence_needs_a_held_value() {
    // (INT-072, review round 4.) The test stands between a held value and
    // its write (`held_values`): before the held value, it is a sequence's
    // statement of no temporary.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let y: number | undefined = 2;\n      return 1;\n    case 2:\n      const z = (y = 5);\n      return z;\n  }\n  return 0;\n}\n";
    assert_eq!(
        defect_after(source, |t| {
            let sequences = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::Sequence { stmts, .. } if stmts.len() == 3),
            );
            let id = sequences[0];
            if let TypedExprKind::Sequence { stmts, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                stmts.swap(0, 1);
            }
        }),
        "a sequence declares no temporary"
    );
}

/// A call's `?.` of a member of a union with an interface's call
/// signature, which passes its receiver (I-350, INT-073).
const UNION_SIGNATURE_CHAIN: &str = "interface AtFn { (i: number): number | undefined }\ntype H = { at?: AtFn | StringConstructor };\nfunction f(x: H): unknown { return x.at?.(1); }";

#[test]
fn a_union_with_an_interfaces_signature_viewed_as_a_callee_is_held_to_its_form() {
    // `(#chain_n as (i: number) => …)(…)` with the held receiver: the
    // union signature's function type, with no check, of the view's own
    // type; a value of a union of no interface is no such view.
    let (typed_ast, externals) = lowered_tree(UNION_SIGNATURE_CHAIN);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let view = |t: &TypedAst| {
        let (call, _) = passed_receivers(t)[0];
        let TypedExprKind::CallClosure { callee, .. } = t.try_expr(call).unwrap().kind else {
            panic!("a call");
        };
        callee
    };
    let message = "a cast that is no view of an interface's call signature";
    assert_eq!(
        defect_after(UNION_SIGNATURE_CHAIN, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *check = Some(Box::new(Type::Number));
            }
        }),
        message
    );
    assert_eq!(
        defect_after(UNION_SIGNATURE_CHAIN, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *target_ty = function_type(2);
            }
        }),
        message
    );
    assert_eq!(
        defect_after(UNION_SIGNATURE_CHAIN, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *target_ty = Type::Number;
            }
            t.try_expr_mut(view).unwrap().ty = Type::Number;
        }),
        message
    );
    // The viewed value of a union of function types alone (no interface)
    // is no such view.
    let found = defect_after(UNION_SIGNATURE_CHAIN, |t| {
        let view = view(t);
        let TypedExprKind::Cast { value, .. } = t.try_expr(view).unwrap().kind else {
            panic!("a view");
        };
        t.try_expr_mut(value).unwrap().ty = Type::union(vec![function_type(1), function_type(2)]);
    });
    assert_ne!(found, "valid");
}

/// A static method called through a cast to a type its own is assignable
/// to (I-340, INT-073).
const CAST_CALL: &str = "class C {\n  static s = 2;\n  static m(): number {\n    return this.s;\n  }\n}\nfunction f(): unknown {\n  return (C.m as () => unknown)();\n}";

#[test]
fn a_call_through_a_cast_viewed_as_its_result_is_held_to_its_form() {
    // The member's call, listed (`Externals::cast_calls`), viewed with no
    // check as the call's type, which is another than its own.
    let (typed_ast, externals) = lowered_tree(CAST_CALL);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let view = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(
                &e.kind,
                TypedExprKind::Cast {
                    target_ty: Type::Unknown,
                    ..
                }
            )
        })[0]
    };
    let message = "a cast that is no view of a call through a cast";
    assert_eq!(
        defect_after(CAST_CALL, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *check = Some(Box::new(Type::Unknown));
            }
        }),
        message
    );
    assert_eq!(
        defect_after(CAST_CALL, |t| {
            let view = view(t);
            t.try_expr_mut(view).unwrap().ty = Type::Number;
        }),
        message
    );
    assert_eq!(
        defect_after(CAST_CALL, |t| {
            let view = view(t);
            if let TypedExprKind::Cast { value, .. } = t.try_expr(view).unwrap().kind {
                t.try_expr_mut(value).unwrap().ty = Type::Unknown;
            }
        }),
        message
    );
    // Unlisted, the same view is no form the lowering makes.
    let (typed_ast, mut externals) = lowered_tree(CAST_CALL);
    externals.cast_calls.clear();
    assert_ne!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn a_union_viewed_through_its_signature_holds_an_interface_and_callables_only() {
    // (Review round 1.) The validator's callee view of a union called with
    // its receiver (I-350): an interface (the checker resolved its call
    // signature) among function types; no union of function types alone,
    // nor one with a value of no call.
    let interface = Type::InterfaceRef {
        mangled: prelude("RegExpMatchArray"),
        package: submilli_front_end::Package(
            submilli_front_end::mangle::PRELUDE_PACKAGE.to_string(),
        ),
        name: "RegExpMatchArray".to_string(),
        args: Vec::new(),
    };
    assert!(super::validate::is_union_with_interface_member(
        &Type::union(vec![interface.clone(), function_type(1),])
    ));
    assert!(!super::validate::is_union_with_interface_member(
        &Type::union(vec![function_type(1), function_type(2),])
    ));
    assert!(!super::validate::is_union_with_interface_member(
        &Type::union(vec![interface, Type::Number,])
    ));
}

/// A call into a rest parameter of a union whose arguments are of no one
/// member (I-250, INT-081, D-479), of a function and of a class's method.
const PACKED_VIEW: &str = "function f(...xs: [\"a\", number] | [\"b\", number]): string {\n  return xs[0];\n}\nclass A {\n  m(...xs: [\"a\", number] | [\"b\", number]): string {\n    return xs[0];\n  }\n}\nfunction main(k: \"a\" | \"b\"): string {\n  return f(k, 1) + new A().m(k, 2);\n}";

/// The views of the packed tuples of `t`, in order.
fn packed_views(t: &TypedAst) -> Vec<ExprId> {
    expression_ids(t, |e| {
        matches!(&e.kind, TypedExprKind::Cast { value, check: None, .. }
            if matches!(t.try_expr(*value).unwrap().kind, TypedExprKind::TupleLiteral { .. }))
    })
}

#[test]
fn a_packed_rest_tuple_viewed_as_its_union_is_held_to_its_form() {
    // The arguments' own tuple, listed (`Externals::packed_views`), viewed
    // with no check as the rest's union, of the view's type; a class's
    // method takes the view as its packed rest argument.
    let (typed_ast, externals) = lowered_tree(PACKED_VIEW);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(packed_views(&typed_ast).len(), 2);
    let message = "a cast that is no view of a packed rest tuple";
    for index in 0..2 {
        assert_eq!(
            defect_after(PACKED_VIEW, |t| {
                let view = packed_views(t)[index];
                if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                    *check = Some(Box::new(Type::Unknown));
                }
            }),
            message
        );
        assert_eq!(
            defect_after(PACKED_VIEW, |t| {
                let view = packed_views(t)[index];
                t.try_expr_mut(view).unwrap().ty = Type::Number;
            }),
            message
        );
        // A view to no union, of the view's own type.
        assert_eq!(
            defect_after(PACKED_VIEW, |t| {
                let view = packed_views(t)[index];
                let tuple = match &t.try_expr(view).unwrap().kind {
                    TypedExprKind::Cast { value, .. } => t.try_expr(*value).unwrap().ty.clone(),
                    _ => panic!("a view"),
                };
                t.try_expr_mut(view).unwrap().ty = tuple.clone();
                if let TypedExprKind::Cast { target_ty, .. } =
                    &mut t.try_expr_mut(view).unwrap().kind
                {
                    *target_ty = tuple;
                }
            }),
            message
        );
    }
    // A view of a value that is no packed literal (of the tuple's type),
    // and of a literal of no tuple's type.
    assert_eq!(
        defect_after(PACKED_VIEW, |t| {
            let view = packed_views(t)[0];
            if let TypedExprKind::Cast { value, .. } = t.try_expr(view).unwrap().kind {
                t.try_expr_mut(value).unwrap().kind = TypedExprKind::Undefined;
            }
        }),
        message
    );
    assert_eq!(
        defect_after(PACKED_VIEW, |t| {
            let view = packed_views(t)[0];
            if let TypedExprKind::Cast { value, .. } = t.try_expr(view).unwrap().kind {
                t.try_expr_mut(value).unwrap().ty = Type::Array(Box::new(Type::Unknown));
            }
        }),
        message
    );
    // Unlisted, the same view is no form the lowering makes.
    let (typed_ast, mut externals) = lowered_tree(PACKED_VIEW);
    externals.packed_views.clear();
    assert_ne!(defect_with(&typed_ast, &externals), "valid");
}

/// Calls whose arguments are of no one member of a rest parameter's union
/// (INT-083, I-408, I-409, D-485): a spread of a value of a union of
/// tuples (its array viewed), after a spread at a fixed position (the tail
/// viewed), a generic function's (its declared slots viewed; at a generic
/// call, the array and the tail too).
const COPY_VIEW: &str = "function u(...xs: [number] | [string, string]): number {\n  return xs.length;\n}\nfunction main(v: [number] | [string, string]): number {\n  return u(...v);\n}";
const TAIL_VIEW: &str = "function f(a: number, ...xs: [\"a\", number] | [\"b\", number]): string {\n  return xs[0];\n}\nfunction main(one: [number], k: \"a\" | \"b\"): string {\n  return f(...one, k, 2);\n}";
const GENERIC_VIEW: &str = "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string {\n  return xs[0];\n}\nfunction main(k: \"a\" | \"b\"): string {\n  return g(k, 1);\n}";
const GENERIC_COPY_VIEW: &str = "function g<T>(...xs: [T] | [string, string]): number {\n  return xs.length;\n}\nfunction main(v: [number] | [string, string]): number {\n  return g(...v);\n}";
const GENERIC_TAIL_VIEW: &str = "function h<T>(a: T, ...xs: [\"a\", T] | [\"b\", T]): string {\n  return xs[0];\n}\nfunction main(one: [number], k: \"a\" | \"b\"): string {\n  return h(...one, k, 2);\n}";
/// A union of tuples spread into the rest parameter of a type parameter's
/// type (INT-126, I-591).
const GENERIC_REST_VIEW: &str = "function g<A extends readonly unknown[]>(...xs: A): number {\n  return xs.length;\n}\nfunction main(v: [number] | [string, string]): number {\n  return g(...v);\n}";

#[test]
fn a_view_packed_for_a_type_parameters_rest_is_held_to_its_form() {
    let (typed_ast, externals) = lowered_tree(GENERIC_REST_VIEW);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let view = expression_ids(
        &typed_ast,
        |e| matches!(&e.kind, TypedExprKind::Cast { value, .. } if externals.packed_views.contains(value)),
    );
    assert_eq!(view.len(), 1);
    // A view with a check is none.
    let (mut checked, _) = lowered_tree(GENERIC_REST_VIEW);
    if let TypedExprKind::Cast { check, .. } = &mut checked.try_expr_mut(view[0]).unwrap().kind {
        *check = Some(Box::new(Type::Unknown));
    }
    assert_eq!(
        defect_with(&checked, &externals),
        "a cast that is no view of a packed rest tuple"
    );
    // Any other cast is no packed array.
    let mut unlisted = lowered_tree(GENERIC_REST_VIEW).1;
    unlisted.packed_views.clear();
    assert_eq!(
        defect_with(&typed_ast, &unlisted),
        "a generic call's rest argument is no packed array"
    );
}

/// The views with no check of `t`, in order.
fn rest_views(t: &TypedAst) -> Vec<ExprId> {
    expression_ids(t, |e| {
        matches!(&e.kind, TypedExprKind::Cast { check: None, target_ty, .. }
            if matches!(target_ty.peel(), Type::Union(_)))
    })
}

/// The value the view `view` of `t` views.
fn viewed_value(t: &TypedAst, view: ExprId) -> ExprId {
    match t.try_expr(view).unwrap().kind {
        TypedExprKind::Cast { value, .. } => value,
        _ => panic!("a view"),
    }
}

#[test]
fn a_viewed_copy_or_tail_of_a_calls_arguments_is_held_to_its_form() {
    let message = "a cast that is no view of a packed rest tuple";
    for source in [COPY_VIEW, TAIL_VIEW, GENERIC_COPY_VIEW, GENERIC_TAIL_VIEW] {
        let (typed_ast, externals) = lowered_tree(source);
        assert_eq!(defect_with(&typed_ast, &externals), "valid", "{source}");
        assert_eq!(rest_views(&typed_ast).len(), 1, "{source}");
        // Unlisted, the same view is no form the lowering makes.
        let (typed_ast, mut externals) = lowered_tree(source);
        externals.packed_views.clear();
        assert_ne!(defect_with(&typed_ast, &externals), "valid", "{source}");
        // A view with a check, or of another type than its target.
        assert_eq!(
            defect_after(source, |t| {
                let view = rest_views(t)[0];
                if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                    *check = Some(Box::new(Type::Unknown));
                }
            }),
            message,
            "{source}"
        );
    }
    // The array of a copy: of `unknown` elements, with a spread.
    for source in [COPY_VIEW, GENERIC_COPY_VIEW] {
        assert_eq!(
            defect_after(source, |t| {
                let value = viewed_value(t, rest_views(t)[0]);
                let expression = t.try_expr_mut(value).unwrap();
                expression.ty = Type::Array(Box::new(Type::Number));
                if let TypedExprKind::ArrayLiteral { element_ty, .. } = &mut expression.kind {
                    *element_ty = Type::Number;
                }
            }),
            message,
            "{source}"
        );
        assert_eq!(
            defect_after(source, |t| {
                let value = viewed_value(t, rest_views(t)[0]);
                if let TypedExprKind::ArrayLiteral { elements, .. } =
                    &mut t.try_expr_mut(value).unwrap().kind
                {
                    let only = elements[0].expr_id();
                    elements[0] = TypedArrayElement::Value(only);
                }
            }),
            message,
            "{source}"
        );
    }
    // A copy's array of other elements than `unknown` (its type kept).
    assert_eq!(
        defect_after(COPY_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            if let TypedExprKind::ArrayLiteral { element_ty, .. } =
                &mut t.try_expr_mut(value).unwrap().kind
            {
                *element_ty = Type::Number;
            }
        }),
        message
    );
    // The tail: of the arguments' tuple, or an array of `unknown`.
    for source in [TAIL_VIEW, GENERIC_TAIL_VIEW] {
        assert_eq!(
            defect_after(source, |t| {
                let value = viewed_value(t, rest_views(t)[0]);
                t.try_expr_mut(value).unwrap().ty = Type::Number;
            }),
            message,
            "{source}"
        );
    }
    // A copy's spread the tree does not list, at a generic call.
    assert_eq!(
        defect_after(GENERIC_COPY_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            if let TypedExprKind::ArrayLiteral { elements, .. } = &t.try_expr(value).unwrap().kind {
                let source = elements[0].expr_id();
                t.call_spread_values.remove(&source);
            }
        }),
        "a packed rest argument holds a spread"
    );
}

#[test]
fn a_generic_calls_viewed_tuple_of_its_declared_slots_is_held_to_its_form() {
    let message = "a cast that is no view of a packed rest tuple";
    let (typed_ast, externals) = lowered_tree(GENERIC_VIEW);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(rest_views(&typed_ast).len(), 1);
    // A view with a check, of another type than its target, or to another
    // type than the callee's rest's.
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let view = rest_views(t)[0];
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *check = Some(Box::new(Type::Unknown));
            }
        }),
        message
    );
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let view = rest_views(t)[0];
            t.try_expr_mut(view).unwrap().ty = Type::Number;
        }),
        message
    );
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let view = rest_views(t)[0];
            let other = Type::union(vec![Type::Number, Type::String]);
            t.try_expr_mut(view).unwrap().ty = other.clone();
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *target_ty = other;
            }
        }),
        message
    );
    // A packed tuple longer than any member, one of other element types
    // than its own type's, and a value that is no packed literal.
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            let expression = t.try_expr_mut(value).unwrap();
            if let Type::Tuple(tuple) = &mut expression.ty {
                tuple.elements.push(Type::Number);
            }
            if let TypedExprKind::TupleLiteral { element_types, .. } = &mut expression.kind {
                element_types.push(Type::Number);
            }
        }),
        message
    );
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            if let TypedExprKind::TupleLiteral { element_types, .. } =
                &mut t.try_expr_mut(value).unwrap().kind
            {
                element_types[1] = Type::Number;
            }
        }),
        message
    );
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            t.try_expr_mut(value).unwrap().kind = TypedExprKind::Undefined;
        }),
        message
    );
    // A packed tuple of other types than the declared slots (`"a" | "b"`,
    // `T`), with their runtime tests, of fewer element types than
    // elements, or of optional elements (review round 1).
    use submilli_front_end::types::TupleType;
    let tuple = |elements: Vec<Type>| {
        Type::Tuple(TupleType {
            variadic: None,
            elements,
            optional: 0,
        })
    };
    for (source, types, literal) in [
        (GENERIC_VIEW, vec![Type::Number, Type::Number], true),
        (GENERIC_VIEW, vec![Type::String, Type::Boolean], true),
        (GENERIC_VIEW, vec![Type::String], true),
        // (`[string]` is a slot of `[T] | [string, string]`; `[boolean]` none.)
        (GENERIC_COPY_VIEW, vec![Type::Boolean], false),
    ] {
        assert_eq!(
            defect_after(source, |t| {
                let value = viewed_value(t, rest_views(t)[0]);
                retype_with_test(
                    t,
                    value,
                    tuple(types.clone()),
                    literal.then(|| types.clone()),
                );
            }),
            message,
            "{types:?}"
        );
    }
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            if let Type::Tuple(tuple) = &mut t.try_expr_mut(value).unwrap().ty {
                tuple.optional = 1;
            }
        }),
        message
    );
    // A literal of fewer elements than its types, and a tuple shorter than
    // any member requires (review round 2).
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            if let TypedExprKind::TupleLiteral { elements, .. } =
                &mut t.try_expr_mut(value).unwrap().kind
            {
                elements.pop();
            }
        }),
        message
    );
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            let first = match &t.try_expr(value).unwrap().ty {
                Type::Tuple(tuple) => tuple.elements[0].clone(),
                other => panic!("a tuple: {other}"),
            };
            retype_with_test(t, value, tuple(vec![first.clone()]), Some(vec![first]));
            if let TypedExprKind::TupleLiteral { elements, .. } =
                &mut t.try_expr_mut(value).unwrap().kind
            {
                elements.pop();
            }
        }),
        message
    );
    // A packed tuple of a type with no runtime test.
    assert_eq!(
        defect_after(GENERIC_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            let ty = t.try_expr(value).unwrap().ty.peel().clone();
            t.runtime_type_tests.remove(&ty);
        }),
        "an expression's type has no runtime test"
    );
}

#[test]
fn a_generic_view_holds_a_slot_whose_union_folds() {
    // (INT-083's reviews, round 2.) `true | false` is `boolean` and an
    // enum's members the enum, as the contract's union folds them: the
    // declared slot `boolean` of `[true, T] | [false, T]`; `string` none.
    let source = "function g<T>(...xs: [true, T] | [false, T]): number {\n  return xs.length;\n}\nfunction main(b: boolean): number {\n  return g(b, 1);\n}";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let value = viewed_value(&typed_ast, rest_views(&typed_ast)[0]);
    assert!(
        matches!(&typed_ast.try_expr(value).unwrap().ty, Type::Tuple(tuple) if tuple.elements[0] == Type::Boolean),
        "{}",
        typed_ast.try_expr(value).unwrap().ty
    );
    assert!(super::validate::is_declared_slot(
        &Type::union(vec![
            Type::Tuple(submilli_front_end::types::TupleType {
                variadic: None,
                elements: vec![Type::BooleanLiteral(true)],
                optional: 0,
            }),
            Type::Tuple(submilli_front_end::types::TupleType {
                variadic: None,
                elements: vec![Type::BooleanLiteral(false)],
                optional: 0,
            }),
        ]),
        0,
        &Type::Boolean
    ));
    assert!(!super::validate::is_declared_slot(
        &Type::union(vec![Type::Tuple(submilli_front_end::types::TupleType {
            variadic: None,
            elements: vec![Type::BooleanLiteral(true)],
            optional: 0,
        })]),
        0,
        &Type::Boolean
    ));
    assert_eq!(
        defect_after(source, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            let types = match &t.try_expr(value).unwrap().ty {
                Type::Tuple(tuple) => vec![Type::String, tuple.elements[1].clone()],
                other => panic!("a tuple: {other}"),
            };
            retype_with_test(
                t,
                value,
                Type::Tuple(submilli_front_end::types::TupleType {
                    variadic: None,
                    elements: types.clone(),
                    optional: 0,
                }),
                Some(types),
            );
        }),
        "a cast that is no view of a packed rest tuple"
    );
}

/// The expression `value` of `t` given the type `ty` (and a tuple
/// literal's element types `element_types`), with its old type's runtime
/// test, so that check is not what finds it.
fn retype_with_test(t: &mut TypedAst, value: ExprId, ty: Type, element_types: Option<Vec<Type>>) {
    let old = t.try_expr(value).unwrap().ty.peel().clone();
    let test = t.runtime_type_tests.get(&old).cloned();
    let expression = t.try_expr_mut(value).unwrap();
    expression.ty = ty.clone();
    if let (Some(types), TypedExprKind::TupleLiteral { element_types, .. }) =
        (element_types, &mut expression.kind)
    {
        *element_types = types;
    }
    if let Some(test) = test {
        t.runtime_type_tests.insert(ty, test);
    }
}

/// A generic call's spread of a tuple into its rest union, viewed as its
/// declared slots: an array literal of `unknown` elements with a spread, of
/// the slots' tuple type.
const GENERIC_SPREAD_VIEW: &str = "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string {\n  return xs[0];\n}\nfunction main(pair: [\"a\" | \"b\", number]): string {\n  return g(...pair);\n}";

/// A generic call whose rest union has a shorter member: the declared slot
/// past it holds `undefined` (`getTypeAtPosition`).
const GENERIC_SHORT_MEMBER_VIEW: &str = "function g<T>(...xs: [\"a\", T] | [\"b\", T] | [\"c\"]): string {\n  return xs[0];\n}\nfunction main(k: \"a\" | \"b\"): string {\n  return g(k, 1);\n}";

#[test]
fn a_generic_views_other_guards_hold_on_their_own() {
    // (INT-083's rust review, round 4.) Each guard isolated.
    let message = "a cast that is no view of a packed rest tuple";
    // The view's value pushed after the view.
    let (mut typed_ast, mut externals) = lowered_tree(GENERIC_VIEW);
    let view = rest_views(&typed_ast)[0];
    let old = typed_ast
        .try_expr(viewed_value(&typed_ast, view))
        .unwrap()
        .clone();
    let late = expr(&mut typed_ast, old.kind.clone(), old.ty);
    if let TypedExprKind::Cast { value, .. } = &mut typed_ast.try_expr_mut(view).unwrap().kind {
        *value = late;
    }
    externals.packed_views.insert(late);
    assert_eq!(
        defect_with(&typed_ast, &externals),
        "an expression does not come before its parent"
    );
    // A spread's array of the slots' tuple type: of `unknown` elements and
    // with a spread.
    let (typed_ast, externals) = lowered_tree(GENERIC_SPREAD_VIEW);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(GENERIC_SPREAD_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            if let TypedExprKind::ArrayLiteral { elements, .. } =
                &mut t.try_expr_mut(value).unwrap().kind
            {
                for element in elements.iter_mut() {
                    *element = TypedArrayElement::Value(element.expr_id());
                }
            }
        }),
        message
    );
    assert_eq!(
        defect_after(GENERIC_SPREAD_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            if let TypedExprKind::ArrayLiteral { element_ty, .. } =
                &mut t.try_expr_mut(value).unwrap().kind
            {
                *element_ty = Type::Number;
            }
        }),
        message
    );
    // A copy's array of another type than `unknown[]` (its elements kept).
    assert_eq!(
        defect_after(COPY_VIEW, |t| {
            let value = viewed_value(t, rest_views(t)[0]);
            retype_with_test(t, value, Type::Array(Box::new(Type::Number)), None);
        }),
        message
    );
    // A slot past a shorter member holds `undefined`; elsewhere none.
    let (typed_ast, externals) = lowered_tree(GENERIC_SHORT_MEMBER_VIEW);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let tuple = |elements: Vec<Type>| {
        Type::Tuple(submilli_front_end::types::TupleType {
            variadic: None,
            elements,
            optional: 0,
        })
    };
    let rest = Type::union(vec![
        tuple(vec![
            Type::StringLiteral("a".into()),
            Type::TypeVar("T".into()),
        ]),
        tuple(vec![Type::StringLiteral("c".into())]),
    ]);
    let slot = Type::union(vec![Type::TypeVar("T".into()), Type::Undefined]);
    assert!(super::validate::is_declared_slot(&rest, 1, &slot));
    assert!(!super::validate::is_declared_slot(
        &Type::union(vec![tuple(vec![
            Type::StringLiteral("a".into()),
            Type::TypeVar("T".into())
        ])]),
        1,
        &slot
    ));
}

#[test]
fn a_views_receiver_rest_and_once_hold_on_their_own() {
    // (INT-083's rust review, round 5.) A viewed tail of another array
    // than the call's arguments'.
    let message = "a cast that is no view of a packed rest tuple";
    assert_eq!(
        defect_after(TAIL_VIEW, |t| {
            let tail = viewed_value(t, rest_views(t)[0]);
            let other = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "one"),
            )[0];
            if let TypedExprKind::MethodCall { receiver, .. } =
                &mut t.try_expr_mut(tail).unwrap().kind
            {
                *receiver = other;
            }
        }),
        message
    );
    // A generic call's view to a rest of no union (`T[]`), with its
    // callee's declaration.
    assert_eq!(
        defect_after(GENERIC_COPY_VIEW, |t| {
            let array = Type::Array(Box::new(Type::TypeVar("T".into())));
            record_type(t, &array);
            let view = rest_views(t)[0];
            t.try_expr_mut(view).unwrap().ty = array.clone();
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *target_ty = array.clone();
            }
            let callee = t
                .functions
                .iter_mut()
                .find(|function| function.name.name == "g")
                .unwrap();
            if let Some(last) = callee.params.last_mut() {
                last.ty = array;
            }
        }),
        message
    );
    // Two generic views of one packed tuple.
    let twice = "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string {\n  return xs[0];\n}\nfunction main(k: \"a\" | \"b\"): string {\n  return g(k, 1) + g(k, 2);\n}";
    let found = defect_after(twice, |t| {
        let views = rest_views(t);
        let first = viewed_value(t, views[0]);
        if let TypedExprKind::Cast { value, .. } = &mut t.try_expr_mut(views[1]).unwrap().kind {
            *value = first;
        }
    });
    // (The walk's own parent check finds it first: the arm's `once` is
    // the base arm's defence, as of its packed array.)
    assert_eq!(found, "a node has two parents");
}

#[test]
fn a_viewed_tail_is_read_after_its_calls_fixed_arguments() {
    // (INT-083's review, round 1.) The view of a tail is the call's
    // argument the array of its arguments is read through, after the fixed
    // parameters' reads.
    assert_eq!(
        defect_after(TAIL_VIEW, |t| {
            let view = rest_views(t)[0];
            let call = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::Call { args, .. } if args.contains(&view)),
            )[0];
            if let TypedExprKind::Call { args, .. } = &mut t.try_expr_mut(call).unwrap().kind {
                let last = args.len() - 1;
                args.swap(0, last);
            }
        }),
        "a call's rest arguments are read before its fixed ones"
    );
}

/// A generic function's call into a rest parameter of a union (I-250,
/// INT-081, D-479): its array is of the declared member `[T]`.
const GENERIC_UNION_REST: &str = "function g<T>(...xs: [T] | [T, T]): number {\n  return xs.length;\n}\nfunction main(): number {\n  return g(1);\n}";

#[test]
fn a_generic_calls_packed_array_is_of_a_member_of_its_declared_union() {
    let (typed_ast, externals) = lowered_tree(GENERIC_UNION_REST);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let packed = |t: &TypedAst| {
        expression_ids(t, |e| matches!(e.kind, TypedExprKind::TupleLiteral { .. }))[0]
    };
    // Of no member's type (`[number]`, the instance's): no declared array.
    assert_eq!(
        defect_after(GENERIC_UNION_REST, |t| {
            let packed = packed(t);
            let number = Type::Tuple(submilli_front_end::types::TupleType {
                variadic: None,
                elements: vec![Type::Number],
                optional: 0,
            });
            t.try_expr_mut(packed).unwrap().ty = number;
            if let TypedExprKind::TupleLiteral { element_types, .. } =
                &mut t.try_expr_mut(packed).unwrap().kind
            {
                *element_types = vec![Type::Number];
            }
        }),
        "a generic call's rest argument is no array of its callee's declared elements"
    );
    // The slots of a union's members and of their intersections' parts.
    let tuple = |n: usize| {
        Type::Tuple(submilli_front_end::types::TupleType {
            variadic: None,
            elements: vec![Type::TypeVar("T".into()); n],
            optional: 0,
        })
    };
    let array = Type::Array(Box::new(Type::TypeVar("T".into())));
    let tagged = Type::Intersection(vec![
        array.clone(),
        Type::Object {
            fields: std::collections::BTreeMap::new(),
            index: None,
            more_indexes: Vec::new(),
        },
    ]);
    let union = Type::union(vec![tuple(1), tagged.clone()]);
    let slots = super::validate::packing_slots(&union);
    assert!(
        slots.contains(&&tuple(1)) && slots.contains(&&array),
        "{slots:?}"
    );
    assert_eq!(super::validate::packing_slots(&tagged), [&array]);
    assert_eq!(super::validate::packing_slots(&tuple(2)), [&tuple(2)]);
}

/// In `T`'s scope, a tuple's spread that fills the fixed parameters, then
/// the spread of a value of `T` (I-250, INT-081, D-479): the arguments'
/// tail, of the type `T`.
const GENERIC_TAIL: &str = "function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {\n  const pair: [number, number] = [1, 2];\n  return f(...pair, ...xs);\n}";

#[test]
fn a_tail_of_a_calls_arguments_is_of_its_rest_parameters_type() {
    let (typed_ast, externals) = lowered_tree(GENERIC_TAIL);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let tail = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::MethodCall { receiver, .. }
                if t.tuple_call_spread_sources.contains(receiver))
        })[0]
    };
    assert_eq!(
        typed_ast.try_expr(tail(&typed_ast)).unwrap().ty,
        Type::TypeVar("T".into())
    );
    // Of a type that is no array, tuple or generic rest: no tail.
    assert_eq!(
        defect_after(GENERIC_TAIL, |t| {
            let tail = tail(t);
            t.try_expr_mut(tail).unwrap().ty = Type::Number;
        }),
        "a call's rest arguments are no tail of its arguments"
    );
}

#[test]
fn a_tail_of_a_callee_of_no_fixed_parameter_is_its_calls_only_argument() {
    // (INT-081, review round 1.) `f(...e, ...xs)` of an empty tuple before
    // the spread of a rest `T`'s value: the arguments' tail is the call's
    // only argument, with no read of a position before it.
    let source = "function h<T extends number[]>(f: (...ys: T) => number, xs: T): number {\n  const e: [] = [];\n  return f(...e, ...xs);\n}";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert!(
        expression_ids(&typed_ast, |e| {
            matches!(&e.kind, TypedExprKind::MethodCall { receiver, .. }
                if typed_ast.tuple_call_spread_sources.contains(receiver))
        })
        .len()
            == 1
    );
}

/// A union's member of a class's method and an object type's property,
/// called through a cast past the member's parameters (I-416, INT-085).
const CAST_FIELD_VIEW: &str = "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\ntype B = { m: (x: 1) => number };\nfunction f(u: A | B): number {\n  return (u.m as (x: 1, y: string) => number)(1, \"q\");\n}";

#[test]
fn a_fields_function_viewed_through_a_cast_is_held_to_its_form() {
    // The held field function, listed (`Externals::cast_field_views`),
    // viewed with no check as the cast's signature's function type, of
    // another function type.
    let (typed_ast, externals) = lowered_tree(CAST_FIELD_VIEW);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let view = |t: &TypedAst, externals: &Externals| {
        let views = expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::Cast { value, .. } if externals.cast_field_views.contains(value)),
        );
        assert_eq!(views.len(), 1, "one view");
        views[0]
    };
    let message = "a cast that is no view of a field's function through a cast";
    let tampered = |mutate: &dyn Fn(&mut TypedAst, ExprId)| {
        let (mut typed_ast, externals) = lowered_tree(CAST_FIELD_VIEW);
        let id = view(&typed_ast, &externals);
        mutate(&mut typed_ast, id);
        defect_with(&typed_ast, &externals)
    };
    // A check (a function type has no run-time test, which the walk asks
    // of every checked cast first).
    assert_ne!(
        tampered(&|t, id| {
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *check = Some(Box::new(Type::Unknown));
            }
        }),
        "valid"
    );
    // Of another type than its target.
    assert_eq!(
        tampered(&|t, id| t.try_expr_mut(id).unwrap().ty = Type::Number),
        message
    );
    // To its value's own type.
    assert_eq!(
        tampered(&|t, id| {
            let target = t.try_expr(id).unwrap().ty.clone();
            if let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind {
                t.try_expr_mut(value).unwrap().ty = target;
            }
        }),
        message
    );
    // To no function type.
    assert_eq!(
        tampered(&|t, id| {
            t.try_expr_mut(id).unwrap().ty = Type::String;
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *target_ty = Type::String;
            }
        }),
        message
    );
    // Of a value of no function type.
    assert_eq!(
        tampered(&|t, id| {
            if let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind {
                t.try_expr_mut(value).unwrap().ty = Type::String;
            }
        }),
        message
    );
    // Unlisted, the same view is no form the lowering makes.
    let (typed_ast, mut externals) = lowered_tree(CAST_FIELD_VIEW);
    externals.cast_field_views.clear();
    assert_ne!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn a_fields_function_viewed_through_its_bound_then_a_cast_is_accepted() {
    // (INT-085's rust review, round 2.) A property of a type parameter's
    // type is viewed through its bound first (`held_callee_through_bound`),
    // then as the cast's signature's function type: the listed view's value
    // a view itself, the callee's. (One held at an interface's call
    // signature is valid too.)
    let source = "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\nfunction f<F extends (x: 1) => number>(u: A | { m: F }): number {\n  return (u.m as (x: 1, y: string) => number)(1, \"q\");\n}";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let nested = expression_ids(&typed_ast, |e| {
        matches!(&e.kind, TypedExprKind::Cast { value, .. }
            if externals.cast_field_views.contains(value)
                && matches!(typed_ast.try_expr(*value).unwrap().kind, TypedExprKind::Cast { .. }))
    });
    let casts: Vec<String> =
        expression_ids(&typed_ast, |e| matches!(e.kind, TypedExprKind::Cast { .. }))
            .into_iter()
            .map(|id| {
                let e = typed_ast.try_expr(id).unwrap();
                let TypedExprKind::Cast { value, .. } = e.kind else {
                    return String::new();
                };
                format!(
                    "{:?} <- {:?} listed={}",
                    e.ty,
                    typed_ast.try_expr(value).unwrap().kind,
                    externals.cast_field_views.contains(&value)
                )
            })
            .collect();
    assert_eq!(nested.len(), 1, "a view of a view: {casts:#?}");
    let source = "interface F {\n  (x: 1, y?: string): number;\n}\nclass A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\nclass B {\n  m: F = (x: 1, y?: string): number => 100;\n}\nfunction f(u: A | B): number {\n  return (u.m as (x: 1, y: string) => number)(1, \"q\");\n}";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
}

/// A dispatched call with a spread in a static member a subclass runs its
/// own copy of (I-424, INT-085), and a call of a function of the global
/// scope in another function.
const COPIED_HELD_CALL: &str = "const pair: [string, number] = [\"b\", 0];\nclass P {\n  static tag: string = \"p\";\n  static m(x: string | string[]): number {\n    return this.tag.length + x.indexOf(...pair);\n  }\n}\nclass Q extends P {}\nfunction other(): number {\n  return Math.abs(-1);\n}";

#[test]
fn a_held_calls_authored_list_reads_temporaries_its_function_declares() {
    // Each copy declares the held arguments under its member's own names,
    // which the one list under the call's span reads.
    let (typed_ast, externals) = lowered_tree(COPIED_HELD_CALL);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let held = statement_ids(
        &typed_ast,
        |kind| matches!(kind, TypedStmtKind::Const { name, .. } if name.name.starts_with("#argument_")),
    );
    let names: Vec<String> = held
        .iter()
        .filter_map(|id| match &typed_ast.try_stmt(*id).unwrap().kind {
            TypedStmtKind::Const { name, .. } => Some(name.name.clone()),
            _ => None,
        })
        .collect();
    assert!(
        names.len() >= 2 && names.len().is_multiple_of(2),
        "{names:?}"
    );
    let (first, second) = names.split_at(names.len() / 2);
    assert_eq!(first, second, "{names:?}");
    // The held list kept under the span of a call of a function that
    // declares none of its temporaries: out of that function's scope.
    let message = "a held call's authored arguments read temporaries its function does not declare";
    assert_eq!(
        defect_after(COPIED_HELD_CALL, |t| {
            let abs = expression_ids(t, |e| {
                matches!(
                    &e.kind,
                    TypedExprKind::IntrinsicCall { .. } | TypedExprKind::Call { .. }
                ) && e.ty == Type::Number
            });
            let Some(abs) = abs.last().copied() else {
                panic!("no call of `Math.abs`");
            };
            let span = t.try_expr(abs).unwrap().span;
            let list = t
                .authored_arguments
                .values()
                .next()
                .cloned()
                .expect("a held list");
            t.authored_arguments.clear();
            t.authored_arguments
                .insert((span.file.0, span.start, span.end), list);
        }),
        message
    );
}

#[test]
fn a_held_calls_authored_list_reads_an_element_at_the_type_written_for_it() {
    // The held `lines[0]`, which may be missing, is stored with `undefined`;
    // the parameters and the list take it at `string`.
    const HELD: &str = "class A {\n  k = 1;\n  m(x: string): number {\n    return this.k + x.length;\n  }\n}\nclass B {\n  k = \"b\";\n  m(x: string, n?: number): number {\n    return this.k.length + x.length + (n ?? 0);\n  }\n}\nfunction f(u: A | B, lines: string[]): number {\n  return u.m(lines[0]);\n}";
    let listed = |t: &TypedAst| {
        let list = t.authored_arguments.values().next().unwrap();
        let read = list
            .iter()
            .map(submilli_front_end::typed_ast::TypedArrayElement::expr_id)
            .find(|id| {
                matches!(
                    t.try_expr(*id).unwrap().kind,
                    TypedExprKind::LocalRef { .. }
                )
            });
        t.try_expr(read.unwrap()).unwrap().clone()
    };
    let (typed_ast, externals) = lowered_tree(HELD);
    assert_eq!(listed(&typed_ast).ty, Type::String);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // A list of its own, at another type than the one written.
    assert_eq!(
        defect_after(HELD, |t| {
            let mut read = listed(t);
            read.ty = Type::Number;
            let read = t.try_push_expr(read).unwrap();
            let list = t.authored_arguments.values_mut().next().unwrap();
            *list = vec![submilli_front_end::typed_ast::TypedArrayElement::Value(
                read,
            )];
        }),
        "a held call's authored arguments read temporaries its function does not declare"
    );
}

/// A dispatched call holding its arguments whose value a string
/// concatenation converts (`ToString` at the call's own span), outside the
/// sequence that declares them (INT-085's rust review, round 1).
const HELD_CALL_CONVERTED: &str = "const pair: [string, number] = [\"b\", 0];\nfunction pick(n: number): string | string[] {\n  return n > 0 ? [\"a\", \"b\"] : \"abc\";\n}\nfunction f(): string {\n  return \"x\" + pick(1).indexOf(...pair) + `${pick(0).indexOf(...pair)}`;\n}";

#[test]
fn a_call_around_a_held_call_at_its_span_is_in_its_function() {
    let (typed_ast, externals) = lowered_tree(HELD_CALL_CONVERTED);
    assert!(!typed_ast.authored_arguments.is_empty());
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn an_interface_that_extends_itself_is_a_defect() {
    // I-382: the tree writes the bases the checker resolves, none that
    // reaches back; the validator rejects a chain of the tree's interfaces
    // that does not end, of one interface or through another.
    const BASES: &str = "interface A { a: number }\ninterface B extends A { b: number }\nfunction f(x: B): number { return x.a + x.b; }";
    let reference = |text: &str| Type::InterfaceRef {
        mangled: name(text),
        package: submilli_front_end::Package("main".to_string()),
        name: text.to_string(),
        args: Vec::new(),
    };
    fn interface_named<'t>(t: &'t mut TypedAst, text: &str) -> &'t mut Vec<Type> {
        t.types
            .iter_mut()
            .find_map(|declaration| match declaration {
                submilli_front_end::typed_ast::TypedTypeDecl::Interface(interface)
                    if interface.name.name == text =>
                {
                    Some(&mut interface.extends)
                }
                _ => None,
            })
            .unwrap()
    }
    assert_eq!(
        defect_after(BASES, |t| interface_named(t, "A").push(reference("A"))),
        "an interface extends itself"
    );
    assert_eq!(
        defect_after(BASES, |t| interface_named(t, "A").push(reference("B"))),
        "an interface extends itself"
    );
    // A base of the global scope, or one named twice, is no cycle.
    assert_eq!(
        defect_after(BASES, |t| interface_named(t, "B").push(reference("A"))),
        "valid"
    );
}

// ----------------------------------------------------------------------
// INT-089: kept absent values, instantiated bound views, bounds of classes
// ----------------------------------------------------------------------

const KEPT_BOTH: &str = "function id<T>(x: T): T {\n  return x;\n}\nfunction f(h: typeof id | null | undefined): unknown {\n  return h<number>;\n}\n";

/// The `Ternary`s of the held form that keeps `KEPT_BOTH`'s value where it
/// is absent: the outer one (`=== null`) and the inner one (`===
/// undefined`).
fn kept_ternaries(typed_ast: &TypedAst) -> (ExprId, ExprId) {
    let ternaries = expression_ids(typed_ast, |e| {
        matches!(e.kind, TypedExprKind::Ternary { .. })
    });
    let outer = ternaries
        .iter()
        .copied()
        .find(|id| {
            matches!(&typed_ast.try_expr(*id).unwrap().kind, TypedExprKind::Ternary { then_, .. }
                if matches!(typed_ast.try_expr(*then_).unwrap().kind, TypedExprKind::Null))
        })
        .unwrap();
    let TypedExprKind::Ternary { else_, .. } = typed_ast.try_expr(outer).unwrap().kind else {
        panic!("a ternary")
    };
    (outer, else_)
}

#[test]
fn a_held_value_kept_where_it_is_absent_is_valid_and_each_defect_found() {
    // (I-414) `Sequence { const #chain_0 = h; #chain_0 === null ? null :
    // #chain_0 === undefined ? undefined : <the instance> }`.
    let not_tested = "an optional chain's held value is not tested";
    // The outer `then` is the held value's `null`, else the form is no
    // kept form: a chain's, whose `then` is not its absent value.
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (outer, _) = kept_ternaries(t);
            let one = number(t);
            if let TypedExprKind::Ternary { then_, .. } = &mut t.try_expr_mut(outer).unwrap().kind {
                *then_ = one;
            }
        }),
        "an optional chain's test is not of its held value"
    );
    // The outer test is of `null`.
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (outer, inner) = kept_ternaries(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(inner).unwrap().kind else {
                panic!("a ternary")
            };
            if let TypedExprKind::Ternary {
                cond: outer_cond, ..
            } = &mut t.try_expr_mut(outer).unwrap().kind
            {
                *outer_cond = cond;
            }
        }),
        not_tested
    );
    // Where the value may be `undefined` too, the inner test is of
    // `undefined`, its `then` the `undefined`.
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (_, inner) = kept_ternaries(t);
            let null = expr(t, TypedExprKind::Null, Type::Null);
            if let TypedExprKind::Ternary { then_, .. } = &mut t.try_expr_mut(inner).unwrap().kind {
                *then_ = null;
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (_, inner) = kept_ternaries(t);
            let truth = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
            if let TypedExprKind::Ternary { cond, .. } = &mut t.try_expr_mut(inner).unwrap().kind {
                *cond = truth;
            }
        }),
        not_tested
    );
    // The inner test is of the same held value (round 1).
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (_, inner) = kept_ternaries(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(inner).unwrap().kind else {
                panic!("a ternary")
            };
            let TypedExprKind::Binary { lhs, .. } = t.try_expr(cond).unwrap().kind else {
                panic!("a test")
            };
            if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(lhs).unwrap().kind {
                ident.name = "#chain_9".to_string();
            }
        }),
        not_tested
    );
    // The outer `else` is the inner test, not the instance, where the value
    // may be `undefined` too.
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (outer, inner) = kept_ternaries(t);
            let TypedExprKind::Ternary { else_, .. } = t.try_expr(inner).unwrap().kind else {
                panic!("a ternary")
            };
            if let TypedExprKind::Ternary {
                else_: outer_else, ..
            } = &mut t.try_expr_mut(outer).unwrap().kind
            {
                *outer_else = else_;
            }
        }),
        not_tested
    );
    // (Round 2.) Each clause of the form: one held value, no other
    // statement; the outer test of the declared held value; the inner
    // `Ternary` of the form's type; the inner `undefined` of its type;
    // the `null` of its type.
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let sequence =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::Sequence { .. }))[0];
            let one = number(t);
            let more = stmt(t, TypedStmtKind::Expr(one));
            if let TypedExprKind::Sequence { stmts, .. } =
                &mut t.try_expr_mut(sequence).unwrap().kind
            {
                stmts.push(more);
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (outer, _) = kept_ternaries(t);
            let TypedExprKind::Ternary { cond, .. } = t.try_expr(outer).unwrap().kind else {
                panic!("a ternary")
            };
            let TypedExprKind::Binary { lhs, .. } = t.try_expr(cond).unwrap().kind else {
                panic!("a test")
            };
            if let TypedExprKind::LocalRef { ident, .. } = &mut t.try_expr_mut(lhs).unwrap().kind {
                ident.name = "#chain_9".to_string();
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (_, inner) = kept_ternaries(t);
            t.try_expr_mut(inner).unwrap().ty = Type::Unknown;
        }),
        not_tested
    );
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (_, inner) = kept_ternaries(t);
            let TypedExprKind::Ternary { then_, .. } = t.try_expr(inner).unwrap().kind else {
                panic!("a ternary")
            };
            t.try_expr_mut(then_).unwrap().ty = Type::Null;
        }),
        not_tested
    );
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (outer, _) = kept_ternaries(t);
            let TypedExprKind::Ternary { then_, .. } = t.try_expr(outer).unwrap().kind else {
                panic!("a ternary")
            };
            t.try_expr_mut(then_).unwrap().ty = Type::Undefined;
        }),
        not_tested
    );
    // (Round 3.) The outer `Ternary` of the form's type alone, and no held
    // receiver before the held value.
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (outer, _) = kept_ternaries(t);
            t.try_expr_mut(outer).unwrap().ty = Type::Unknown;
        }),
        not_tested
    );
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let sequence =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::Sequence { .. }))[0];
            let one = number(t);
            let receiver = stmt(
                t,
                TypedStmtKind::Const {
                    name: ident("#object_9"),
                    ty: Type::Number,
                    value: one,
                    doc: None,
                },
            );
            if let TypedExprKind::Sequence { stmts, .. } =
                &mut t.try_expr_mut(sequence).unwrap().kind
            {
                stmts.insert(0, receiver);
            }
        }),
        not_tested
    );
    // A type that holds neither `undefined` nor `void` where the inner test
    // gives `undefined`.
    assert_eq!(
        defect_after(KEPT_BOTH, |t| {
            let (outer, inner) = kept_ternaries(t);
            let sequence =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::Sequence { .. }))[0];
            let without = match t.try_expr(outer).unwrap().ty.clone() {
                Type::Union(members) => Type::union(
                    members
                        .into_iter()
                        .filter(|member| *member != Type::Undefined)
                        .collect(),
                ),
                other => other,
            };
            record_type(t, &without);
            for id in [outer, inner, sequence] {
                t.try_expr_mut(id).unwrap().ty = without.clone();
            }
        }),
        not_tested
    );
    // Of a type parameter's value whose bound may be `null` or `undefined`,
    // tested for both by the checker's facts while its tree type is the
    // type parameter: the inner clauses hold too.
    let facts = "function id<T>(x: T): T {\n  return x;\n}\nfunction i<F extends typeof id | null | undefined>(h: F): unknown {\n  return h<number>;\n}\n";
    let (typed_ast, externals) = lowered_tree(facts);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // (Round 4.) Its one test of `null` alone, with no inner test of
    // `undefined`, of a form whose type holds `undefined`.
    assert_eq!(
        defect_after(facts, |t| {
            let (outer, inner) = kept_ternaries(t);
            let TypedExprKind::Ternary { else_, .. } = t.try_expr(inner).unwrap().kind else {
                panic!("a ternary")
            };
            if let TypedExprKind::Ternary {
                else_: outer_else, ..
            } = &mut t.try_expr_mut(outer).unwrap().kind
            {
                *outer_else = else_;
            }
        }),
        not_tested
    );
    assert_eq!(
        defect_after(facts, |t| {
            let (_, inner) = kept_ternaries(t);
            t.try_expr_mut(inner).unwrap().ty = Type::Unknown;
        }),
        not_tested
    );
    // Of a value that may be `null` alone: one test, of a form whose type
    // holds the `null`.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f(h: typeof id | null): unknown {\n  return h<number>;\n}\n";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(source, |t| {
            let ternary = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Ternary { .. }))[0];
            let sequence =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::Sequence { .. }))[0];
            let TypedExprKind::Ternary { else_, .. } = t.try_expr(ternary).unwrap().kind else {
                panic!("a ternary")
            };
            let instance = t.try_expr(else_).unwrap().ty.clone();
            t.try_expr_mut(ternary).unwrap().ty = instance.clone();
            t.try_expr_mut(sequence).unwrap().ty = instance;
        }),
        not_tested
    );
    // Of `void`, its `undefined`.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f(h: typeof id | void): unknown {\n  return h<number>;\n}\n";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn an_instantiated_value_viewed_through_its_bound_is_valid_and_each_defect_found() {
    // (I-414) `InstantiateFunction { (h as F & <T>(x: T) => T), [number] }`
    // of an `h: F`, `F extends typeof id`.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f<F extends typeof id>(h: F): unknown {\n  return h<number>;\n}\n";
    let view = |t: &TypedAst| {
        let instance = expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::InstantiateFunction { .. })
        })[0];
        let TypedExprKind::InstantiateFunction { value, .. } = t.try_expr(instance).unwrap().kind
        else {
            panic!("an instantiation")
        };
        value
    };
    let not_viewed = "a cast that is no view of an instantiated value";
    let retarget = |t: &mut TypedAst, target: Type| {
        let cast = view(t);
        let viewed = t.try_expr_mut(cast).unwrap();
        viewed.ty = target.clone();
        if let TypedExprKind::Cast { target_ty, .. } = &mut viewed.kind {
            *target_ty = target;
        }
    };
    // With a check.
    assert_eq!(
        defect_after(source, |t| {
            let cast = view(t);
            if let TypedExprKind::Cast {
                check, target_ty, ..
            } = &mut t.try_expr_mut(cast).unwrap().kind
            {
                *check = Some(Box::new(target_ty.clone()));
            }
        }),
        not_viewed
    );
    // A refinement of another type than the value's.
    assert_eq!(
        defect_after(source, |t| {
            let cast = view(t);
            let Type::Refined { ty, .. } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            retarget(
                t,
                Type::Refined {
                    original: Box::new(Type::Number),
                    ty,
                },
            );
        }),
        not_viewed
    );
    // (Round 4.) A plain type parameter's value of a bound that may be
    // `null` is no view of the bound's function: only `NonNullable<F>`, in
    // the kept form, is.
    let nullable = "function id<T>(x: T): T {\n  return x;\n}\nfunction f<F extends typeof id | null>(h: F): unknown {\n  return h<number>;\n}\n";
    assert_eq!(
        defect_after(nullable, |t| {
            let cast = view(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast")
            };
            let Type::Refined { ty, .. } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            let parameter = Type::TypeVar("F".to_string());
            t.try_expr_mut(value).unwrap().ty = parameter.clone();
            let plain = Type::Refined {
                original: Box::new(parameter),
                ty,
            };
            record_type(t, &plain);
            retarget(t, plain);
        }),
        not_viewed
    );
    // (Round 3.) Through a bound that is a union holding a type parameter
    // (`F extends G | null`, `G extends typeof id`): valid; with `G` of no
    // bound, no view.
    let linked = "function id<T>(x: T): T {\n  return x;\n}\nfunction f<G extends typeof id, F extends G | null>(h: F): unknown {\n  return h<number>;\n}\n";
    let (typed_ast, externals) = lowered_tree(linked);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(linked, |t| {
            let function = t
                .functions
                .iter_mut()
                .find(|function| function.name.name == "f")
                .unwrap();
            function.generics.constraints.remove("G");
        }),
        not_viewed
    );
    // Of a value of no type parameter's type.
    assert_eq!(
        defect_after(source, |t| {
            let cast = view(t);
            let Type::Refined { ty, .. } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast")
            };
            t.try_expr_mut(value).unwrap().ty = Type::Number;
            retarget(
                t,
                Type::Refined {
                    original: Box::new(Type::Number),
                    ty,
                },
            );
        }),
        not_viewed
    );
    // (Round 2.) Through another generic function type than the bound's.
    assert_eq!(
        defect_after(source, |t| {
            let cast = view(t);
            let Type::Refined { original, ty } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            let Type::Function {
                generics,
                params,
                optional,
                predicate,
                has_rest,
                ..
            } = *ty
            else {
                panic!("a function type")
            };
            let other = Type::Refined {
                original,
                ty: Box::new(Type::Function {
                    generics,
                    params,
                    optional,
                    ret: Box::new(Type::String),
                    predicate,
                    has_rest,
                }),
            };
            record_type(t, &other);
            retarget(t, other);
        }),
        not_viewed
    );
    // To a type other than its own (the instantiation asks a generic
    // function type of the cast's own before).
    assert_eq!(
        defect_after(source, |t| {
            let cast = view(t);
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(cast).unwrap().kind {
                *target_ty = Type::Unknown;
            }
        }),
        not_viewed
    );
}

#[test]
fn a_held_receiver_of_a_type_parameters_value_is_an_instance_of_its_bounds_classes() {
    // (I-443) `c[k]()` of a `c: T`, `T extends A | B`, by a key of several
    // names: the dispatch views the held receiver as each class its bound
    // holds. A bound that holds no such class proves no view.
    let source = "class A {\n  m(): number {\n    return 1;\n  }\n  n(): number {\n    return 2;\n  }\n}\nclass B {\n  m(): number {\n    return 3;\n  }\n  n(): number {\n    return 4;\n  }\n}\nfunction h<T extends A | B, K extends \"m\" | \"n\">(c: T, k: K): number {\n  return c[k]();\n}\n";
    let rebound = |t: &mut TypedAst, bound: Option<Type>| {
        let function = t
            .functions
            .iter_mut()
            .find(|function| function.name.name == "h")
            .unwrap();
        match bound {
            Some(bound) => {
                function.generics.constraints.insert("T".to_string(), bound);
            }
            None => {
                function.generics.constraints.remove("T");
            }
        }
    };
    let class_a = |t: &TypedAst| {
        let Some(Type::Union(members)) = t
            .functions
            .iter()
            .find(|function| function.name.name == "h")
            .and_then(|function| function.generics.constraints.get("T"))
        else {
            panic!("a union bound")
        };
        members[0].clone()
    };
    let unproven = "a cast that is no view of a held receiver";
    assert_eq!(
        defect_after(source, |t| {
            let a = class_a(t);
            rebound(t, Some(a));
        }),
        unproven
    );
    assert_eq!(defect_after(source, |t| rebound(t, None)), unproven);
    // (Round 3.) A bound that is a union holding a type parameter, each
    // type parameter through its own bound (`T extends U | C`, `U extends A
    // | B`); with `T` bound by `U` alone, the last branch's view as `C`,
    // which no test proves, proves nothing.
    let nested = "class A {\n  m(): number {\n    return 1;\n  }\n  n(): number {\n    return 2;\n  }\n}\nclass B {\n  m(): number {\n    return 3;\n  }\n  n(): number {\n    return 4;\n  }\n}\nclass C {\n  m(): number {\n    return 5;\n  }\n  n(): number {\n    return 6;\n  }\n}\nfunction h<U extends A | B, T extends U | C, K extends \"m\" | \"n\">(c: T, k: K): number {\n  return c[k]();\n}\n";
    let (typed_ast, externals) = lowered_tree(nested);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(nested, |t| {
            let function = t
                .functions
                .iter_mut()
                .find(|function| function.name.name == "h")
                .unwrap();
            function
                .generics
                .constraints
                .insert("T".to_string(), Type::TypeVar("U".to_string()));
        }),
        unproven
    );
}

/// A value of a `this` in a branch no value reaches that only the
/// intersection's place takes (I-448, INT-090): `this` viewed as `Other`,
/// then checked as the place's object type.
const UNREACHED_CHECKED: &str = "class Other {\n  a = 1;\n}\nfunction both(o: { a: number; c: number }): number {\n  return o.a + o.c;\n}\nclass Base {\n  b = 1;\n}\nclass C extends Base {\n  c = 3;\n  m(): number {\n    if (this instanceof Other) {\n      return both(this);\n    }\n    return 0;\n  }\n}\nclass Sub extends C {\n  s = 1;\n}";

#[test]
fn a_checked_view_of_an_unreached_this_is_held_to_its_form() {
    // Listed (`Externals::unreached_casts`), of its check, at its type, of a
    // view of `this` as an instance of a class its class neither is nor
    // extends nor is extended by.
    let (typed_ast, externals) = lowered_tree(UNREACHED_CHECKED);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(externals.unreached_casts.len(), 1);
    let cast = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Cast { check: Some(_), .. })
        })[0]
    };
    let message = "a checked cast that is no view of `this` in a branch no value reaches";
    // (With no check, as the lowering writes of a place with a part the
    // back end does not test, valid too (INT-093): the validator is held
    // never stricter than the lowering, so it rejects an unchecked cast
    // only of a bare primitive, below; this object place the lowering
    // checks.)
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(cast).unwrap().kind {
                *check = None;
            }
        }),
        "valid"
    );
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(cast).unwrap().kind {
                *check = Some(Box::new(Type::Number));
            }
        }),
        message
    );
    // (Unchecked of a primitive's intersection with a class, a part no
    // cast's check tests: valid, round 3.)
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast");
            };
            let class = t.try_expr(value).unwrap().ty.clone();
            let target = Type::Intersection(vec![Type::Number, class]);
            let expression = t.try_expr_mut(cast).unwrap();
            expression.ty = target.clone();
            if let TypedExprKind::Cast {
                check, target_ty, ..
            } = &mut expression.kind
            {
                *check = None;
                *target_ty = target;
            }
        }),
        "valid"
    );
    // (Of a primitive, which every cast's check tests, never unchecked:
    // round 2.)
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            let expression = t.try_expr_mut(cast).unwrap();
            expression.ty = Type::Number;
            if let TypedExprKind::Cast {
                check, target_ty, ..
            } = &mut expression.kind
            {
                *check = None;
                *target_ty = Type::Number;
            }
        }),
        message
    );
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            t.try_expr_mut(cast).unwrap().ty = Type::Number;
        }),
        message
    );
    // A view of `this` as its own class (no branch no value reaches) is
    // none.
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast");
            };
            let TypedExprKind::Narrowed { source, .. } = t.try_expr(value).unwrap().kind else {
                panic!("a view");
            };
            let own = t.try_expr(source).unwrap().ty.clone();
            t.try_expr_mut(value).unwrap().ty = own;
        }),
        message
    );
    // Nor is a view as a class its class extends or one that extends it.
    for other in ["Base", "Sub"] {
        assert_eq!(
            defect_after(UNREACHED_CHECKED, |t| {
                let cast = cast(t);
                let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                    panic!("a cast");
                };
                let Type::ClassRef { package, args, .. } = t.try_expr(value).unwrap().ty.clone()
                else {
                    panic!("a class's view");
                };
                t.try_expr_mut(value).unwrap().ty = Type::ClassRef {
                    mangled: name(other),
                    package,
                    name: other.to_string(),
                    args,
                };
            }),
            message,
            "{other}"
        );
    }
    // Nor is `this` itself, unviewed.
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast");
            };
            let TypedExprKind::Narrowed { source, .. } = t.try_expr(value).unwrap().kind else {
                panic!("a view");
            };
            let own = t.try_expr(source).unwrap().clone();
            *t.try_expr_mut(value).unwrap() = own;
            t.try_expr_mut(value).unwrap().ty = Type::Object {
                fields: std::collections::BTreeMap::new(),
                index: None,
                more_indexes: Vec::new(),
            };
        }),
        message
    );
    // Nor is the read of a local.
    assert_eq!(
        defect_after(UNREACHED_CHECKED, |t| {
            let cast = cast(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast");
            };
            let TypedExprKind::Narrowed { source, .. } = t.try_expr(value).unwrap().kind else {
                panic!("a view");
            };
            t.try_expr_mut(source).unwrap().kind = TypedExprKind::LocalRef {
                ident: Ident {
                    name: "c".to_string(),
                    span: Span::at(FileId(0)),
                },
                boxed: false,
            };
        }),
        message
    );
    // Unlisted, the same cast is no form the lowering makes.
    let (typed_ast, mut externals) = lowered_tree(UNREACHED_CHECKED);
    externals.unreached_casts.clear();
    assert_ne!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn a_class_refined_by_parts_of_no_class_is_one_class_part() {
    // `refined_class` (I-450): a `Refined` class, or an intersection of one
    // class part beside parts of no class; no other type.
    let class = |text: &str| Type::ClassRef {
        mangled: name(text),
        package: submilli_front_end::Package("main".to_string()),
        name: text.to_string(),
        args: Vec::new(),
    };
    let object = |field: &str| Type::Object {
        fields: [(
            field.to_string(),
            submilli_front_end::ObjectField {
                ty: Type::Unknown,
                optional: false,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    let refined = |ty: &Type| super::generic_classes::refined_class(ty).cloned();
    assert_eq!(
        refined(&Type::Refined {
            original: Box::new(class("C")),
            ty: Box::new(object("y")),
        }),
        Some(name("C"))
    );
    assert_eq!(
        refined(&Type::Intersection(vec![
            class("C"),
            object("y"),
            object("q")
        ])),
        Some(name("C"))
    );
    assert_eq!(
        refined(&Type::Intersection(vec![
            class("C"),
            class("D"),
            object("q")
        ])),
        None
    );
    assert_eq!(
        refined(&Type::Intersection(vec![object("y"), object("q")])),
        None
    );
    assert_eq!(refined(&class("C")), None);
}

/// The value of the first `InstantiateFunction` of `typed_ast`.
fn instantiated_value(typed_ast: &TypedAst) -> ExprId {
    let instance = expression_ids(typed_ast, |e| {
        matches!(e.kind, TypedExprKind::InstantiateFunction { .. })
    })[0];
    let TypedExprKind::InstantiateFunction { value, .. } =
        typed_ast.try_expr(instance).unwrap().kind
    else {
        panic!("an instantiation")
    };
    value
}

/// The `Cast` `cast` of `typed_ast` given the target `target` (its type
/// too), or a check of its target where `check` says so.
fn recast(typed_ast: &mut TypedAst, cast: ExprId, target: Option<Type>, check: bool) {
    let viewed = typed_ast.try_expr_mut(cast).unwrap();
    if let Some(target) = &target {
        viewed.ty = target.clone();
    }
    if let TypedExprKind::Cast {
        target_ty,
        check: checked,
        ..
    } = &mut viewed.kind
    {
        if let Some(target) = target {
            *target_ty = target;
        }
        if check {
            *checked = Some(Box::new(target_ty.clone()));
        }
    }
}

#[test]
fn an_interfaces_generic_call_signature_viewed_for_an_instantiation_is_valid_and_each_defect_found()
{
    // (I-470, INT-100) `InstantiateFunction { (h as <T>(x: T) => T),
    // [string] }` of an `h: Gen`: with no check, of a generic function type.
    let source = "interface Gen {\n  <T>(x: T): T;\n}\nfunction f(h: Gen): unknown {\n  return h<string>;\n}\n";
    let message = "a cast that is no view of an interface's generic call signature";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    // With a check.
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            recast(t, cast, None, true);
        }),
        message
    );
    // Of another type than its own.
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(cast).unwrap().kind
            else {
                panic!("a cast")
            };
            *target_ty = Type::Number;
        }),
        message
    );
    // Of a plain function type (the instantiation's own defect is the
    // cast's first).
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            let Type::Function {
                params,
                optional,
                ret,
                predicate,
                has_rest,
                ..
            } = t.try_expr(cast).unwrap().ty.clone()
            else {
                panic!("a function type")
            };
            let plain = Type::Function {
                generics: GenericParameters::default(),
                params,
                optional,
                ret,
                predicate,
                has_rest,
            };
            recast(t, cast, Some(plain), false);
        }),
        "an instantiation is not of a generic function to a plain function type"
    );
    // Through a type parameter's bound (`F extends Gen`): valid, its inner
    // view an instantiated value's.
    let bounded = "interface Gen {\n  <T>(x: T): T;\n}\nfunction f<F extends Gen>(h: F): unknown {\n  return h<string>;\n}\n";
    let (typed_ast, externals) = lowered_tree(bounded);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(bounded, |t| {
            let cast = instantiated_value(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast")
            };
            recast(t, value, None, true);
        }),
        "a cast that is no view of an instantiated value"
    );
}

#[test]
fn an_indexed_access_viewed_for_an_instantiation_is_valid_and_each_defect_found() {
    // (I-470, INT-100) `o[k]<number>` of a generic key of one name: the
    // access viewed through its base constraint, a generic function type.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f<F extends typeof id, K extends \"a\">(o: { a: F }, k: K): unknown {\n  return o[k]<number>;\n}\n";
    let message = "a cast that is no view of an instantiated indexed access";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            recast(t, cast, None, true);
        }),
        message
    );
    // A refinement of another type than the value's.
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            let Type::Refined { ty, .. } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            recast(
                t,
                cast,
                Some(Type::Refined {
                    original: Box::new(Type::Number),
                    ty,
                }),
                false,
            );
        }),
        message
    );
    // Of another type than its own (its target alone changed).
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            let Type::Refined { original, .. } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(cast).unwrap().kind {
                *target_ty = Type::Refined {
                    original,
                    ty: Box::new(Type::Unknown),
                };
            }
        }),
        message
    );
    // A refinement by no generic function type: the instantiation's own
    // rule.
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            let Type::Refined { original, .. } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            recast(
                t,
                cast,
                Some(Type::Refined {
                    original,
                    ty: Box::new(Type::Number),
                }),
                false,
            );
        }),
        "an instantiation's value is no function"
    );
}

/// The held values of an instantiation expression that `typed_ast` tells
/// apart (`#generic_<n>`, INT-101): each view of one, a `Cast` of its read.
fn views_of_the_held_generic(typed_ast: &TypedAst) -> Vec<ExprId> {
    expression_ids(typed_ast, |e| {
        matches!(&e.kind, TypedExprKind::Cast { value, .. }
            if matches!(&typed_ast.try_expr(*value).unwrap().kind,
                TypedExprKind::LocalRef { ident, .. } if of_role(&ident.name, "generic")))
    })
}

/// The `Ternary` of `typed_ast`'s first test of a value's kind, its
/// branches exchanged where `exchange` says so and its test `true`
/// otherwise.
fn retest(typed_ast: &mut TypedAst, exchange: bool) {
    let ternary = expression_ids(typed_ast, |e| {
        matches!(&e.kind, TypedExprKind::Ternary { cond, .. }
            if matches!(typed_ast.try_expr(*cond).unwrap().kind, TypedExprKind::TypeofTag { .. }))
    })[0];
    let TypedExprKind::Ternary { cond, then_, else_ } =
        &mut typed_ast.try_expr_mut(ternary).unwrap().kind
    else {
        panic!("a choice")
    };
    if exchange {
        std::mem::swap(then_, else_);
        return;
    }
    let cond = *cond;
    typed_ast.try_expr_mut(cond).unwrap().kind = TypedExprKind::Boolean(true);
}

#[test]
fn a_held_value_told_apart_is_viewed_as_its_test_found_it_and_each_defect_found() {
    // (I-517, INT-101) `typeof #generic_0 === "function" ? InstantiateFunction
    // { (#generic_0 as <T>(x: T) => T), [number] } : (#generic_0 as number)`.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f(h: typeof id | number): unknown {\n  return h<number>;\n}\n";
    let message = "a cast that is no view of an instantiation's held value";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(views_of_the_held_generic(&typed_ast).len(), 2);
    // Each view with a check; as what the other branch holds; with no test
    // of the value; and of no refinement of its type.
    for view in [0, 1] {
        assert_eq!(
            defect_after(source, |t| {
                let cast = views_of_the_held_generic(t)[view];
                recast(t, cast, None, true);
            }),
            message
        );
        let mut instantiated = false;
        let defect = defect_after(source, |t| {
            let cast = views_of_the_held_generic(t)[view];
            instantiated = cast == instantiated_value(t);
            recast(t, cast, Some(Type::Number), false);
        });
        // (Of no function, the instantiation's own rule first.)
        let expected = if instantiated {
            "an instantiation's value is no function"
        } else {
            message
        };
        assert_eq!(defect, expected);
    }
    assert_eq!(defect_after(source, |t| retest(t, true)), message);
    assert_eq!(defect_after(source, |t| retest(t, false)), message);
}

#[test]
fn a_type_parameters_value_beside_others_is_no_function_with_no_test() {
    // (I-517, INT-101) An instantiation of an `h: F` viewed as the bound's
    // function is of a bound that is no more: `F extends typeof id |
    // number`, whose value may be a number, is told apart first.
    let source = |bound: &str| {
        format!(
            "function id<T>(x: T): T {{\n  return x;\n}}\ninterface Gen {{\n  <T>(x: T): T;\n}}\nfunction f<F extends {bound}>(h: F): unknown {{\n  return h<number>;\n}}\n"
        )
    };
    let widened = |bound: &str| {
        defect_after(&source(bound), |t| {
            let functions = &mut t.functions;
            let run = functions.last_mut().unwrap();
            let constraint = run.generics.constraints.get_mut("F").unwrap();
            let other = Type::union(vec![constraint.clone(), Type::Number]);
            *constraint = other;
        })
    };
    let message = "a cast that is no view of an instantiated value";
    assert_eq!(widened("typeof id"), message);
    assert_eq!(widened("typeof id & Gen"), message);
}

#[test]
fn a_held_value_that_may_be_any_is_held_as_unknown_and_each_defect_found() {
    // (I-520, INT-101) Beside a `void`, `const #generic_0: unknown`:
    // `InstantiateFunction { (#generic_0 as (<T>(x: T) => T) & any
    // function), [number] }` and `(#generic_0 as void)`.
    let source = "function id<T>(x: T): T {\n  return x;\n}\ntype Or<T> = typeof id | T;\nfunction f(h: Or<void>): unknown {\n  return h<number>;\n}\n";
    let message = "a cast that is no view of an instantiation's held value";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert_eq!(views_of_the_held_generic(&typed_ast).len(), 2);
    for view in [0, 1] {
        // With a check; as `unknown` still.
        assert_eq!(
            defect_after(source, |t| {
                let cast = views_of_the_held_generic(t)[view];
                recast(t, cast, None, true);
            }),
            message
        );
        let mut instantiated = false;
        let defect = defect_after(source, |t| {
            let cast = views_of_the_held_generic(t)[view];
            instantiated = cast == instantiated_value(t);
            recast(t, cast, Some(Type::Unknown), false);
        });
        // (Of no function, the instantiation's own rule first.)
        let expected = if instantiated {
            "an instantiation's value is no function"
        } else {
            message
        };
        assert_eq!(defect, expected);
    }
    // The function as one of the signature alone.
    assert_eq!(
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            let Type::Intersection(parts) = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("an intersection")
            };
            recast(t, cast, parts.first().cloned(), false);
        }),
        message
    );
    // In the other branch, or with no test.
    assert_eq!(defect_after(source, |t| retest(t, true)), message);
    assert_eq!(defect_after(source, |t| retest(t, false)), message);
}

#[test]
fn an_instance_viewed_with_the_other_parts_is_valid_and_each_defect_found() {
    // (I-517, INT-101) `(InstantiateFunction { (h as <T>(x: T) => T),
    // [number] } as ((x: number) => number) & { tag: number })`.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f(h: typeof id & { tag: number }): unknown {\n  return h<number>;\n}\n";
    let message = "a cast that is no view of a function's instance";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let view = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Cast { value, .. }
                if matches!(t.try_expr(*value).unwrap().kind,
                    TypedExprKind::InstantiateFunction { .. }))
        })[0]
    };
    assert_eq!(
        defect_after(source, |t| {
            let cast = view(t);
            recast(t, cast, None, true);
        }),
        message
    );
    // An intersection without the instance; a union with one that has it.
    for union in [false, true] {
        assert_eq!(
            defect_after(source, |t| {
                let cast = view(t);
                let whole = t.try_expr(cast).unwrap().ty.clone();
                let Type::Intersection(mut parts) = whole.clone() else {
                    panic!("an intersection")
                };
                let other = if union {
                    Type::union(vec![whole, Type::Number])
                } else {
                    parts.retain(|part| !matches!(part, Type::Function { .. }));
                    Type::Intersection(parts)
                };
                record_type(t, &other);
                recast(t, cast, Some(other), false);
            }),
            message
        );
    }
}

#[test]
fn a_generic_intersection_with_the_empty_object_is_an_instantiated_parameter() {
    // (I-470, INT-100) `h: F & {}`, which the tree writes as `F` refined
    // by `{}`: viewed through the bound's present part as `NonNullable<F>`
    // is; refined by another object type, a generic intersection viewed as
    // a part of its bound (`F & Gen`, INT-101); a value of no type
    // parameter and no intersection, no instantiated value.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f<F extends typeof id | null>(h: F & {}): unknown {\n  return h<number>;\n}\n";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let viewed_from = |of: Type| {
        defect_after(source, |t| {
            let cast = instantiated_value(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
                panic!("a cast")
            };
            let Type::Refined { ty, .. } = t.try_expr(cast).unwrap().ty.clone() else {
                panic!("a refinement")
            };
            t.try_expr_mut(value).unwrap().ty = of.clone();
            record_type(t, &of);
            recast(
                t,
                cast,
                Some(Type::Refined {
                    original: Box::new(of.clone()),
                    ty,
                }),
                false,
            );
        })
    };
    let tagged = Type::Refined {
        original: Box::new(Type::TypeVar("F".to_string())),
        ty: Box::new(Type::Object {
            fields: [(
                "tag".to_string(),
                submilli_front_end::ObjectField::required(Type::Number),
            )]
            .into(),
            index: None,
            more_indexes: Vec::new(),
        }),
    };
    assert_eq!(viewed_from(tagged), "valid");
    assert_eq!(
        viewed_from(Type::Unknown),
        "a cast that is no view of an instantiated value"
    );
    // (Of no type parameter's refinement by `{}`: none.)
    assert!(
        super::validate::instantiated_parameter(&Type::Refined {
            original: Box::new(Type::Number),
            ty: Box::new(Type::Object {
                fields: std::collections::BTreeMap::new(),
                index: None,
                more_indexes: Vec::new(),
            }),
        })
        .is_none()
    );
    assert!(
        super::validate::instantiated_parameter(&Type::Refined {
            original: Box::new(Type::TypeVar("F".to_string())),
            ty: Box::new(Type::Object {
                fields: std::collections::BTreeMap::new(),
                index: None,
                more_indexes: Vec::new(),
            }),
        })
        .is_some_and(|(name, non_nullable)| name == "F" && non_nullable)
    );
}

#[test]
fn a_getters_read_of_a_generic_type_is_of_its_declared_type_where_that_names_no_parameter() {
    // (I-500, I-503, INT-100) `declared_where_generic`: a generic read of a
    // property declared `number` is a `number`; of one declared of the
    // interface's type parameter, or of no generic type, as it is.
    use submilli_front_end::{Dispatch, PropertySig, TypeKind, TypeSymbol};
    let property = |ty: Type| PropertySig {
        ty,
        readonly: true,
        optional: false,
        intrinsic: false,
        doc: None,
    };
    let owner = TypeSymbol {
        name: "Box".to_string(),
        mangled_name: kit_name("Box"),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: std::collections::BTreeMap::new(),
            properties: [
                ("size".to_string(), property(Type::Number)),
                (
                    "value".to_string(),
                    property(Type::TypeVar("T".to_string())),
                ),
                (
                    "cause".to_string(),
                    PropertySig {
                        optional: true,
                        ..property(Type::String)
                    },
                ),
            ]
            .into(),
            index: None,
            dispatch: Dispatch::Direct,
            doc: None,
        },
        type_only: false,
    };
    let generic = Type::union(vec![
        Type::Undefined,
        Type::IndexedAccess {
            object: Box::new(Type::TypeVar("U".to_string())),
            index: Box::new(Type::StringLiteral("size".to_string())),
        },
    ]);
    let declared = super::members::declared_where_generic;
    assert_eq!(declared(&owner, "size", generic.clone()), Type::Number);
    assert_eq!(declared(&owner, "value", generic.clone()), generic);
    assert_eq!(declared(&owner, "missing", generic.clone()), generic);
    assert_eq!(declared(&owner, "size", Type::String), Type::String);
    // (An optional property's read holds `undefined`.)
    assert_eq!(
        declared(&owner, "cause", generic),
        Type::union(vec![Type::String, Type::Undefined])
    );
    assert_eq!(
        declared(&owner, "size", Type::TypeVar("U".to_string())),
        Type::Number
    );
}

#[test]
fn a_generic_mapped_types_view_is_valid_and_of_a_generic_value_only() {
    // (I-497, INT-100) `o.w` of an `o: M<T>`, `M` a mapped alias of the
    // script, which the tree writes as a `Mapped` type: its view through
    // its instance at the bound is a generic value's (`is_generic_value`);
    // of a value of an object type, no view.
    let source = "type M<T> = { [K in keyof T]: T[K] };\nfunction f<T extends { w: number }>(o: M<T>): number {\n  return o.w;\n}\n";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    assert!(super::validate::is_generic_value(&Type::Mapped {
        key: "K".to_string(),
        constraint: Box::new(Type::KeyOf(Box::new(Type::TypeVar("T".to_string())))),
        name: None,
        template: Box::new(Type::Number),
        optional: submilli_front_end::types::MappedModifier::Keep,
        readonly: submilli_front_end::types::MappedModifier::Keep,
    }));
    let found = defect_after(source, |t| {
        let cast = expression_ids(t, |e| matches!(e.kind, TypedExprKind::Cast { .. }))[0];
        let TypedExprKind::Cast { value, .. } = t.try_expr(cast).unwrap().kind else {
            panic!("a cast")
        };
        let object = Type::Object {
            fields: [(
                "w".to_string(),
                submilli_front_end::ObjectField::required(Type::Number),
            )]
            .into(),
            index: None,
            more_indexes: Vec::new(),
        };
        t.try_expr_mut(value).unwrap().ty = object.clone();
        let Type::Refined { ty, .. } = t.try_expr(cast).unwrap().ty.clone() else {
            panic!("a refinement")
        };
        recast(
            t,
            cast,
            Some(Type::Refined {
                original: Box::new(object),
                ty,
            }),
            false,
        );
    });
    assert_ne!(found, "valid");
}

/// Reads and writes of the elements of unions whose objects read elements
/// in two ways, told apart by `instanceof Uint8Array` and `Array.isArray`
/// (`keyed`, `dispatch`'s `Test`, INT-120), and the write of a string's
/// element beside them, which throws.
const KIND_DISPATCH: &str = "function r(x: number[] | Uint8Array, i: number): number {\n  return x[i];\n}\nfunction w(x: number[] | Uint8Array, i: number): void {\n  x[i] = 1;\n}\nfunction e(x: string[] | { [k: number]: string }, i: number): string {\n  return x[i];\n}\nfunction d(x: string[] | { [k: number]: string }, i: number): void {\n  x[i] = \"a\";\n}\nfunction v(x: number[] | Uint8Array, i: number): number {\n  return (x[i] = 4);\n}\nfunction main(): number {\n  return 0;\n}\n";

/// The views with no check of a held value as `ty` in `typed_ast`.
fn views_as(typed_ast: &TypedAst, ty: &Type) -> Vec<ExprId> {
    expression_ids(
        typed_ast,
        |e| matches!(&e.kind, TypedExprKind::Cast { target_ty, check: None, .. } if target_ty == ty),
    )
}

/// The view `id`, made a view as `ty`.
fn view_made(typed_ast: &mut TypedAst, id: ExprId, ty: Type) {
    let cast = typed_ast.try_expr_mut(id).unwrap();
    if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
        *target_ty = ty.clone();
    }
    cast.ty = ty;
}

#[test]
fn a_group_is_viewed_as_an_enum_only_where_the_receiver_holds_every_member() {
    // (`g` has the enum's test in the table.)
    let program = |held: &str| {
        format!(
            "enum E {{\n  A = \"a\",\n  B = \"b\",\n}}\nfunction f(x: {held} | number): unknown {{\n  return Array.isArray(x) ? x.length : 0;\n}}\nfunction g(y: unknown): unknown {{\n  return y as E;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        )
    };
    let views = |typed_ast: &TypedAst| {
        expression_ids(typed_ast, |e| {
            matches!(
                &e.kind,
                TypedExprKind::Cast {
                    target_ty: Type::StringEnum { .. },
                    check: None,
                    ..
                }
            )
        })
    };
    let whole = |ty: &Type| match ty {
        Type::StringEnum {
            mangled,
            package,
            name,
            ..
        } => Type::string_enum(package.clone(), name.clone(), mangled.clone()),
        other => other.clone(),
    };
    // Every member: the view is the enum's.
    let (typed_ast, _) = lowered_tree(&program("E"));
    let id = views(&typed_ast)[0];
    let ty = &typed_ast.try_expr(id).unwrap().ty;
    assert_eq!(*ty, whole(ty));
    // One: its own, and none of the enum.
    assert_eq!(
        defect_after(&program("E.A"), |t| {
            let id = views(t)[0];
            let ty = whole(&t.try_expr(id).unwrap().ty);
            view_made(t, id, ty);
        }),
        "a cast that is no view of a held receiver"
    );
}

#[test]
fn the_validators_guards_of_the_dispatch_by_kind_hold() {
    const UNPROVEN: &str = "a cast that is no view of a held receiver";
    let numbers = Type::Array(Box::new(Type::Number));
    let unknowns = Type::Array(Box::new(Type::Unknown));
    // The views of the read's and the write's byte arrays (proven by
    // `instanceof Uint8Array`) and of their arrays (by its exclusion),
    // each made the other's.
    for index in 0..2 {
        assert_eq!(
            defect_after(KIND_DISPATCH, |t| {
                let id = views_as(t, &Type::Uint8Array)[index];
                view_made(t, id, numbers.clone());
            }),
            UNPROVEN,
            "bytes {index}"
        );
        assert_eq!(
            defect_after(KIND_DISPATCH, |t| {
                let id = views_as(t, &numbers)[index];
                view_made(t, id, Type::Uint8Array);
            }),
            UNPROVEN,
            "arrays {index}"
        );
    }
    // The arrays' view `unknown[]` of the read `e` and the write `d`,
    // which their `Array.isArray` proves: of a test of the parameter, not
    // of the held receiver, no test of it (the read's view proven by
    // nothing, the write no write of a test the validator knows); and a
    // view of what the test excludes.
    for (index, found) in [
        (0, UNPROVEN),
        (1, "an assignment used as a value writes nothing"),
    ] {
        assert_eq!(
            defect_after(KIND_DISPATCH, |t| {
                let id = expression_ids(
                    t,
                    |e| matches!(&e.kind, TypedExprKind::GenericMethodCall { member: Member::Named(name), .. } if name.name == "isArray"),
                )[index];
                let TypedExprKind::GenericMethodCall { args, .. } = &t.try_expr(id).unwrap().kind
                else {
                    panic!("a call");
                };
                let argument = args[0].expr;
                if let TypedExprKind::LocalRef { ident, .. } =
                    &mut t.try_expr_mut(argument).unwrap().kind
                {
                    ident.name = "x".to_string();
                }
            }),
            found,
            "isArray {index}"
        );
        assert_eq!(
            defect_after(KIND_DISPATCH, |t| {
                let id = views_as(t, &unknowns)[index];
                view_made(t, id, Type::Uint8Array);
            }),
            UNPROVEN,
            "unknown[] {index}"
        );
    }
    // A read of the untested last group, the byte arrays beside a
    // string: its view made a view as a string, which only the string's
    // test, held by its `else`, excludes. (A write there is TypeScript's
    // TS2542, which a directive no longer hides, O-10: its place is the
    // error's placeholder.)
    const BESIDE_STRING: &str = "function b(x: string | Uint8Array, i: number): void {\n  const v = x[i];\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        defect_after(BESIDE_STRING, |t| {
            let id = views_as(t, &Type::Uint8Array)[0];
            view_made(t, id, Type::String);
        }),
        UNPROVEN
    );
    // The read's `Array.isArray` made a call of another interface, member,
    // type arguments, receiver or arguments: no test of a kind.
    let mut defects = Vec::new();
    for mutation in ["iface", "member", "type_args", "receiver", "args"] {
        let found = defect_after(KIND_DISPATCH, |t| {
            let id = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::GenericMethodCall { member: Member::Named(name), .. } if name.name == "isArray"),
            )[0];
            let TypedExprKind::GenericMethodCall { receiver, .. } = t.try_expr(id).unwrap().kind
            else {
                panic!("a call");
            };
            if mutation == "receiver" {
                if let TypedExprKind::GlobalRef { mangled, .. } =
                    &mut t.try_expr_mut(receiver).unwrap().kind
                {
                    *mangled = prelude("Object");
                }
                return;
            }
            if let TypedExprKind::GenericMethodCall {
                iface,
                member: Member::Named(name),
                type_args,
                args,
                ..
            } = &mut t.try_expr_mut(id).unwrap().kind
            {
                match mutation {
                    "iface" => *iface = prelude("ReadonlyArray"),
                    "member" => name.name = "of".to_string(),
                    "type_args" => type_args.push(Type::Number),
                    _ => {
                        let argument = args[0].clone();
                        args.push(argument);
                    }
                }
            }
        });
        defects.push(found);
    }
    assert_eq!(
        defects,
        [
            "a method call names no method of the global scope",
            "a method call names no method of the global scope",
            "a call's type arguments do not match its callee's type parameters",
            "a global reference names no global of the tree or of the global scope",
            "a call's arguments do not match its parameters",
        ]
    );
    // The `instanceof` of no class.
    assert_eq!(
        defect_after(KIND_DISPATCH, |t| {
            let id = expression_ids(t, |e| {
                matches!(
                    e.kind,
                    TypedExprKind::InstanceOf {
                        class: Type::Uint8Array,
                        ..
                    }
                )
            })[0];
            if let TypedExprKind::InstanceOf { class, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *class = Type::Number;
            }
        }),
        "an `instanceof` of no class"
    );
    // The string's branch of `d`, which throws: one that writes nothing.
    assert_eq!(
        defect_after(KIND_DISPATCH, |t| {
            let throw = statement_ids(t, |kind| matches!(kind, TypedStmtKind::Throw { .. }))[0];
            let block = statement_ids(
                t,
                |kind| matches!(kind, TypedStmtKind::Block(stmts) if stmts.as_slice() == [throw]),
            )[0];
            if let TypedStmtKind::Block(stmts) = &mut t.try_stmt_mut(block).unwrap().kind {
                stmts.clear();
            }
        }),
        "an assignment used as a value writes nothing"
    );
    // That branch's throw that is no block of its own.
    assert_eq!(
        defect_after(KIND_DISPATCH, |t| {
            let throw = statement_ids(t, |kind| matches!(kind, TypedStmtKind::Throw { .. }))[0];
            let block = statement_ids(
                t,
                |kind| matches!(kind, TypedStmtKind::Block(stmts) if stmts.as_slice() == [throw]),
            )[0];
            let thrown = t.try_stmt(throw).unwrap().kind.clone();
            t.try_stmt_mut(block).unwrap().kind = thrown;
        }),
        "a write of a tested tag that does not throw"
    );
    // That branch's test of a tag other than a string's, of whose values
    // no element write throws.
    assert_eq!(
        defect_after(KIND_DISPATCH, |t| {
            for id in expression_ids(t, |e| {
                matches!(
                    e.kind,
                    TypedExprKind::TypeofTag {
                        tag: TypeofTagKind::String,
                        ..
                    }
                )
            }) {
                if let TypedExprKind::TypeofTag { tag, .. } = &mut t.try_expr_mut(id).unwrap().kind
                {
                    *tag = TypeofTagKind::Number;
                }
            }
        }),
        "a cast that is no view of a held receiver"
    );
    // The view `unknown[]` that `Array.isArray` proves of `e`'s record,
    // made a view of no kind (`string`) and a view of the kind that is no
    // kind's view (`number[]`, which the receiver's union does not hold).
    for target in [Type::String, numbers] {
        assert_eq!(
            defect_after(KIND_DISPATCH, |t| {
                let id = views_as(t, &unknowns)[0];
                view_made(t, id, target.clone());
            }),
            UNPROVEN,
            "{target:?}"
        );
    }
    // A byte array's store of the number of a wider value: the
    // conversion admitted only as `+` of the read, into a store of
    // numbers.
    const CONVERTED: &str = "function b(x: Uint8Array | { [k: number]: string | number }, i: number): void {\n  x[i] = \"a\";\n}\nfunction main(): number {\n  return 0;\n}\n";
    for mutation in ["elem_ty", "op", "receiver"] {
        assert_eq!(
            defect_after(CONVERTED, |t| {
                let store = statement_ids(t, |kind| {
                    matches!(
                        kind,
                        TypedStmtKind::AssignIndex {
                            elem_ty: Type::Number,
                            ..
                        }
                    )
                })[0];
                if mutation == "elem_ty" {
                    if let TypedStmtKind::AssignIndex { elem_ty, .. } =
                        &mut t.try_stmt_mut(store).unwrap().kind
                    {
                        *elem_ty = Type::String;
                    }
                } else if mutation == "receiver" {
                    // The store's receiver no byte array: the `+` of
                    // the read is no conversion the validator admits.
                    let TypedStmtKind::AssignIndex { receiver, .. } =
                        t.try_stmt(store).unwrap().kind
                    else {
                        panic!("a store");
                    };
                    t.try_expr_mut(receiver).unwrap().ty = Type::Array(Box::new(Type::Number));
                } else {
                    let TypedStmtKind::AssignIndex { value, .. } = t.try_stmt(store).unwrap().kind
                    else {
                        panic!("a store");
                    };
                    if let TypedExprKind::Unary { op, .. } =
                        &mut t.try_expr_mut(value).unwrap().kind
                    {
                        *op = submilli_front_end::UnOp::Neg;
                    }
                }
            }),
            "an assignment used as a value writes no read of its temporary",
            "{mutation}"
        );
    }
    // The write as a value of `v`: a read after its write (no temporary
    // declared), and its write replaced by another held receiver (no
    // write).
    for replaced in [false, true] {
        let found = defect_after(KIND_DISPATCH, |t| {
            let sequence = expression_ids(t, |e| {
                matches!(&e.kind, TypedExprKind::Sequence { stmts, .. } if stmts.iter().any(|id| {
                    matches!(&t.try_stmt(*id).unwrap().kind, TypedStmtKind::Const { name, .. } if name.name.starts_with("#assigned"))
                }))
            });
            let sequence = *sequence.last().unwrap();
            let TypedExprKind::Sequence { stmts, .. } = t.try_expr(sequence).unwrap().kind.clone()
            else {
                panic!("a sequence");
            };
            let mut stmts = stmts;
            let receiver = number(t);
            let added = if replaced {
                stmt(
                    t,
                    TypedStmtKind::Const {
                        name: ident("#member_90"),
                        ty: Type::Number,
                        value: receiver,
                        doc: None,
                    },
                )
            } else {
                stmt(t, TypedStmtKind::Expr(receiver))
            };
            if replaced {
                *stmts.last_mut().unwrap() = added;
            } else {
                stmts.push(added);
            }
            if let TypedExprKind::Sequence { stmts: held, .. } =
                &mut t.try_expr_mut(sequence).unwrap().kind
            {
                *held = stmts;
            }
        });
        assert_eq!(
            found,
            if replaced {
                "an assignment used as a value writes nothing"
            } else {
                "a sequence declares no temporary"
            },
            "replaced {replaced}"
        );
    }
    // A held receiver declared after the value held is no key held by its
    // name: a test of it against a name does not open the chain of the
    // key's names (`keyed`'s `write_by_key_name`).
    let found = defect_after(KIND_DISPATCH, |t| {
        let sequence = expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Sequence { stmts, .. } if stmts.iter().any(|id| {
                matches!(&t.try_stmt(*id).unwrap().kind, TypedStmtKind::Const { name, .. } if name.name.starts_with("#assigned"))
            }))
        });
        let sequence = *sequence.last().unwrap();
        let TypedExprKind::Sequence { mut stmts, .. } = t.try_expr(sequence).unwrap().kind.clone()
        else {
            panic!("a sequence");
        };
        let write = stmts.pop().unwrap();
        let receiver = number(t);
        let held = stmt(
            t,
            TypedStmtKind::Const {
                name: ident("#member_91"),
                ty: Type::Number,
                value: receiver,
                doc: None,
            },
        );
        let read = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("#member_91"),
                boxed: false,
            },
            Type::Number,
        );
        let name = expr(t, TypedExprKind::String("a".to_string()), Type::String);
        let condition = expr(
            t,
            TypedExprKind::Binary {
                op: submilli_front_end::BinOp::Eq,
                lhs: read,
                rhs: name,
            },
            Type::Boolean,
        );
        let kind = t.try_stmt(write).unwrap().kind.clone();
        let other = stmt(t, kind);
        let then_block = stmt(t, TypedStmtKind::Block(vec![write]));
        let else_block = stmt(t, TypedStmtKind::Block(vec![other]));
        let chain = stmt(
            t,
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: Some(else_block),
            },
        );
        stmts.extend([held, chain]);
        if let TypedExprKind::Sequence { stmts: kept, .. } =
            &mut t.try_expr_mut(sequence).unwrap().kind
        {
            *kept = stmts;
        }
    });
    assert_eq!(found, "an assignment used as a value writes nothing");
}

/// A static field redeclared at a narrower type and read before its
/// initializer has run (I-422, INT-121): its own property's getter checks
/// the inherited value (`Cast` of the held `#narrowed_n`, at the field's
/// type, checked). (The field is `readonly`: a writable one narrowed is
/// invariant, O-21, PRF-020, D-933.)
const NARROWED_STATIC: &str = "class B {\n  static readonly s: number | string = \"b\";\n}\nclass D extends B {\n  static x: number = D.k();\n  static readonly s: number = 5;\n  static k(): number {\n    return D.s;\n  }\n}\nfunction main(): number {\n  return D.x;\n}\n";

#[test]
fn a_narrowed_statics_check_is_valid_and_each_defect_found() {
    let cast = |t: &TypedAst| {
        expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::Cast { check: Some(check), .. } if **check == Type::Number),
        )[0]
    };
    let defect = "a cast that is no check of an inherited static a field narrows";
    // Unchecked, or checked at another type.
    for check in [None, Some(Box::new(Type::String))] {
        assert_eq!(
            defect_after(NARROWED_STATIC, |t| {
                let id = cast(t);
                if let TypedExprKind::Cast { check: written, .. } =
                    &mut t.try_expr_mut(id).unwrap().kind
                {
                    *written = check.clone();
                }
            }),
            defect
        );
    }
    // Of a value that is no held inherited static.
    assert_eq!(
        defect_after(NARROWED_STATIC, |t| {
            let id = cast(t);
            let other = expr(
                t,
                TypedExprKind::String("b".to_string()),
                Type::union(vec![Type::Number, Type::String]),
            );
            if let TypedExprKind::Cast { value, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *value = other;
            }
        }),
        defect
    );
    // Of a value of the field's type already.
    assert_eq!(
        defect_after(NARROWED_STATIC, |t| {
            let id = cast(t);
            if let TypedExprKind::Cast { value, .. } = t.try_expr(id).unwrap().kind.clone() {
                t.try_expr_mut(value).unwrap().ty = Type::Number;
            }
        }),
        defect
    );
    // Typed as another type than its target.
    assert_eq!(
        defect_after(NARROWED_STATIC, |t| {
            let id = cast(t);
            t.try_expr_mut(id).unwrap().ty = Type::String;
        }),
        defect
    );
}

// ---------------------------------------------------------------------
// Variadic tuples (INT-091, CD-032)
// ---------------------------------------------------------------------

/// The tuple `[elements…]` with a variadic element of `U` at `at`.
fn variadic_tuple_type(elements: Vec<Type>, at: usize) -> submilli_front_end::types::TupleType {
    submilli_front_end::types::TupleType {
        variadic: Some(submilli_front_end::types::Variadic {
            at,
            ty: Box::new(Type::TypeVar("U".to_string())),
        }),
        elements,
        optional: 0,
    }
}

/// [`variadic_tuple_type`] as a type.
fn variadic_tuple(elements: Vec<Type>, at: usize) -> Type {
    Type::Tuple(variadic_tuple_type(elements, at))
}

#[test]
fn a_variadic_rest_tuple_is_filled_by_its_prefix_and_suffix() {
    use super::validate::fills_declared_tuple;
    let declared = variadic_tuple_type(vec![Type::String, Type::Boolean], 1);
    // Its prefix and suffix at their positions, any number between.
    for written in [
        vec![Type::String, Type::Boolean],
        vec![Type::String, Type::Number, Type::Boolean],
        vec![Type::String, Type::Number, Type::Null, Type::Boolean],
    ] {
        assert!(fills_declared_tuple(&declared, &written), "{written:?}");
    }
    // Fewer than its fixed elements, a wrong prefix, a wrong suffix.
    for written in [
        vec![Type::String],
        vec![Type::Number, Type::Boolean],
        vec![Type::String, Type::Boolean, Type::Number],
    ] {
        assert!(!fills_declared_tuple(&declared, &written), "{written:?}");
    }
    // Of no suffix, an optional prefix element may be left out.
    let mut optional =
        variadic_tuple_type(vec![Type::union(vec![Type::String, Type::Undefined])], 1);
    optional.optional = 1;
    assert!(fills_declared_tuple(&optional, &[]));
    assert!(fills_declared_tuple(
        &optional,
        &[
            Type::union(vec![Type::String, Type::Undefined]),
            Type::Number
        ]
    ));
    assert!(!fills_declared_tuple(&optional, &[Type::Number]));
    // A tuple of no variadic element: its first ones.
    let plain = submilli_front_end::types::TupleType {
        variadic: None,
        elements: vec![Type::String, Type::Number],
        optional: 1,
    };
    assert!(fills_declared_tuple(&plain, &[Type::String]));
    assert!(!fills_declared_tuple(&plain, &[]));
    assert!(!fills_declared_tuple(
        &plain,
        &[Type::String, Type::Number, Type::Number]
    ));
}

#[test]
fn a_variadic_members_slot_is_what_a_read_there_gives() {
    use super::validate::{declared_slot_parts, is_declared_slot};
    let member = variadic_tuple(vec![Type::StringLiteral("a".to_string()), Type::Boolean], 1);
    let other = Type::Tuple(submilli_front_end::types::TupleType {
        variadic: None,
        elements: vec![Type::StringLiteral("b".to_string()), Type::Number],
        optional: 0,
    });
    let rest = Type::union(vec![member.clone(), other]);
    // Its prefix's element at its position.
    let (parts, undefined) = declared_slot_parts(&rest, 0);
    assert!(parts.contains(&Type::StringLiteral("a".to_string())));
    assert!(parts.contains(&Type::StringLiteral("b".to_string())));
    assert!(!undefined);
    // Past its prefix, the variadic element's and the suffix's.
    let (parts, _) = declared_slot_parts(&member, 1);
    let element = Type::IndexedAccess {
        object: Box::new(Type::TypeVar("U".to_string())),
        index: Box::new(Type::Number),
    };
    assert!(parts.contains(&element), "{parts:?}");
    assert!(parts.contains(&Type::Boolean), "{parts:?}");
    assert!(is_declared_slot(&rest, 1, &Type::Number));
    assert!(is_declared_slot(&rest, 5, &element));
    assert!(!is_declared_slot(&rest, 0, &Type::Number));
    // An optional prefix element may be `undefined`.
    let mut optional =
        variadic_tuple_type(vec![Type::union(vec![Type::String, Type::Undefined])], 1);
    optional.optional = 1;
    assert!(declared_slot_parts(&Type::Tuple(optional), 0).1);
}

#[test]
fn a_generic_calls_packed_variadic_rest_is_of_its_declared_prefix_and_suffix() {
    let source = "function f<U extends unknown[]>(...args: [string, ...U, boolean]): number { return args.length; }\nfunction main(): number { return f(\"a\", 1, 2, true) + f(\"b\", false); }";
    let packed = |t: &TypedAst| {
        expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::TupleLiteral { elements, .. } if elements.len() == 4),
        )[0]
    };
    // (The variadic part of the arguments' own types, the literals.)
    let number_literal = |n: f64| Type::NumberLiteral(submilli_front_end::types::LiteralF64(n));
    let (typed_ast, _) = lowered_tree(source);
    let literal = typed_ast.try_expr(packed(&typed_ast)).unwrap();
    assert!(
        matches!(&literal.kind, TypedExprKind::TupleLiteral { element_types, .. }
            if element_types == &[Type::String, number_literal(1.0), number_literal(2.0), Type::Boolean]),
        "{:?}",
        literal.kind
    );
    let retype = |t: &mut TypedAst, at: usize, ty: Type| {
        let e = t.try_expr_mut(packed(t)).unwrap();
        if let (TypedExprKind::TupleLiteral { element_types, .. }, Type::Tuple(tuple)) =
            (&mut e.kind, &mut e.ty)
        {
            element_types[at] = ty.clone();
            tuple.elements[at] = ty;
        }
    };
    // A suffix or a prefix element of another type than its slot's.
    for (at, ty) in [(3, Type::Number), (0, Type::Number)] {
        assert_eq!(
            defect_after(source, |t| retype(t, at, ty)),
            "a generic call's rest argument is no array of its callee's declared elements"
        );
    }
    // A tuple literal of a variadic tuple's type.
    assert_eq!(
        defect_after(source, |t| {
            let e = t.try_expr_mut(packed(t)).unwrap();
            if let Type::Tuple(tuple) = &mut e.ty {
                tuple.variadic = Some(submilli_front_end::types::Variadic {
                    at: 1,
                    ty: Box::new(Type::Array(Box::new(Type::Number))),
                });
            }
        }),
        "a generic call's rest argument is no array of its callee's declared elements"
    );
}

#[test]
fn a_viewed_variadic_rest_fits_a_member_of_at_least_its_fixed_elements() {
    // `tagged(k, 1)` of a `k: "a" | "b"`: of no one member, viewed as the
    // union, each slot what the members read there.
    let source = "function tagged<U extends unknown[]>(...args: [\"a\", ...U] | [\"b\", number]): number { return args.length; }\nfunction pick(): \"a\" | \"b\" { return \"b\"; }\nfunction main(): number { const k = pick(); return tagged(k, 1); }";
    let (typed_ast, externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let views = rest_views(&typed_ast);
    assert_eq!(views.len(), 1);
    let value = viewed_value(&typed_ast, views[0]);
    // Fewer elements than every member requires.
    assert_eq!(
        defect_after(source, |t| {
            let e = t.try_expr_mut(value).unwrap();
            if let (
                TypedExprKind::TupleLiteral {
                    elements,
                    element_types,
                },
                Type::Tuple(tuple),
            ) = (&mut e.kind, &mut e.ty)
            {
                elements.truncate(0);
                element_types.truncate(0);
                tuple.elements.truncate(0);
            }
        }),
        "a cast that is no view of a packed rest tuple"
    );
}

#[test]
fn a_tuple_literal_of_a_variadic_tuples_type_is_rejected() {
    // A literal of no spread makes no variadic tuple (INT-091): the plain
    // `[1]` retyped as `[number, ...U]`, a type the tree tests and shapes.
    let source = "function f<U extends number[]>(u: U): number { const v: [number, ...U] = [1, ...u]; const w: [number] = [1]; return v.length + w[0]; }\nfunction main(): number { return f([]); }";
    assert_eq!(
        defect_after(source, |t| {
            let id = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::TupleLiteral { elements, .. } if elements.len() == 1),
            )[0];
            t.try_expr_mut(id).unwrap().ty = Type::Tuple(submilli_front_end::types::TupleType {
                elements: vec![Type::Number],
                optional: 0,
                variadic: Some(submilli_front_end::types::Variadic {
                    at: 1,
                    ty: Box::new(Type::TypeVar("U".to_string())),
                }),
            });
        }),
        "a tuple literal is no tuple of its elements' types"
    );
}

/// A `super.m<…>(…)` of a method with a type parameter of its own
/// (CD-026).
const SUPER_GENERIC: &str = "class A {\n  same<T>(x: T): T {\n    return x;\n  }\n}\nclass B extends A {\n  run(): number {\n    return super.same<number>(1);\n  }\n}\nfunction main(): number {\n  return new B().run();\n}\n";

#[test]
fn a_super_method_call_passes_its_method_s_type_arguments() {
    // `SuperMethodCall.type_args` (CD-026, SUB-2501): as many as the
    // method has type parameters of its own, each a type the tree
    // declares. Valid as lowered; a defect: an argument a method of no
    // type parameter is passed, none where the method has one, one that
    // names a type parameter no scope binds.
    let call = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::SuperMethodCall { .. })
        })[0]
    };
    assert_eq!(defect_after(SUPER_GENERIC, |_| {}), "valid");
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            let id = call(t);
            if let TypedExprKind::SuperMethodCall { type_args, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                type_args.push(Type::Number);
            }
        }),
        "a call's type arguments do not match its callee's type parameters"
    );
    assert_eq!(
        defect_after(SUPER_GENERIC, |t| {
            let id = call(t);
            if let TypedExprKind::SuperMethodCall { type_args, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                type_args.clear();
            }
        }),
        "a call's type arguments do not match its callee's type parameters"
    );
    assert_eq!(
        defect_after(SUPER_GENERIC, |t| {
            let id = call(t);
            if let TypedExprKind::SuperMethodCall { type_args, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                *type_args = vec![Type::TypeVar("Z".to_string())];
            }
        }),
        "a type names a type parameter outside its scope"
    );
    // (A type argument is a type of the tree as any other: a class the
    // tree does not declare is a defect.)
    assert_eq!(
        defect_after(SUPER_GENERIC, |t| {
            let id = call(t);
            if let TypedExprKind::SuperMethodCall { type_args, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                *type_args = vec![Type::class_ref(
                    submilli_front_end::Package::user(),
                    "Nope".to_string(),
                    name("main#Nope"),
                    Vec::new(),
                )];
            }
        }),
        "a type names a type of the tree's package it does not declare"
    );
}

#[test]
fn a_super_method_call_of_an_abstract_method_is_a_defect() {
    // An abstract method defines nothing a `super` call runs (CD-030; the
    // pin's TS2513, which the lowering refuses): `P`'s `m`, which `D`
    // calls through `super`, made abstract.
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            named_class(t, "P").methods[0].abstract_member = true;
        }),
        "a `super.m(…)` of an abstract method"
    );
    // Another method of the class made abstract is none of the call's.
    assert_eq!(
        defect_after(A_CLASS, |t| {
            class_of(t).methods[0].abstract_member = true;
        }),
        "valid"
    );
    // The caller's own method `m` of `D` made abstract: the call is of
    // `P`'s, which is not.
    assert_eq!(
        defect_after(SUBCLASSES, |t| {
            named_class(t, "D").methods[0].abstract_member = true;
        }),
        "valid"
    );
}

#[test]
fn a_test_of_a_private_static_names_one_the_tree_declares_and_is_a_boolean() {
    // `PrivateStaticDefined` (SUB-2659, D-1020), what a private static's
    // brand check asks.
    const SOURCE: &str = "class C {\n  static #s = 1;\n  static open = 2;\n  static has(): boolean {\n    return #s in this;\n  }\n}\nfunction main(): boolean {\n  return C.has() && C.open > 1;\n}\n";
    fn tested(typed_ast: &mut TypedAst) -> &mut TypedExpr {
        let id = expression_ids(typed_ast, |expr| {
            matches!(expr.kind, TypedExprKind::PrivateStaticDefined { .. })
        })[0];
        typed_ast.try_expr_mut(id).unwrap()
    }
    const UNDECLARED: &str = "a test of a private static that no class of the tree declares";
    assert_eq!(
        defect_after(SOURCE, |t| {
            tested(t).kind = TypedExprKind::PrivateStaticDefined {
                mangled: submilli_front_end::mangle::package_symbol("main", "nowhere"),
            };
        }),
        UNDECLARED
    );
    // A public static of the class is none.
    assert_eq!(
        defect_after(SOURCE, |t| {
            let open = submilli_front_end::mangle::static_member(&class_of(t).mangled_name, "open");
            tested(t).kind = TypedExprKind::PrivateStaticDefined { mangled: open };
        }),
        UNDECLARED
    );
    assert_eq!(
        defect_after(SOURCE, |t| tested(t).ty = Type::Number),
        "a test of a private static that is not of the type `boolean`"
    );
}

/// `Map` read as a value (the contract's `ClassValue`).
const CLASS_VALUE: &str = "class C {}\nfunction main(): number {\n  const m: unknown = Map;\n  const c: unknown = new C();\n  return m !== c ? 1 : 0;\n}\n";

#[test]
fn a_class_value_is_a_class_of_the_global_scope_the_lowering_read() {
    // `ClassValue` (SUB-2590, D-730): a class of the prelude, or of the
    // tree (D-746), the lowering read as a value (`class_values`), an
    // `unknown`. Valid as lowered; a defect: of a class of the tree or of
    // the prelude the lowering did not read so, of a caller's package, of
    // another type.
    const NOT_READ: &str = "a class read as a value that is no class of the global scope or of the tree the lowering read";
    let value =
        |t: &TypedAst| expression_ids(t, |e| matches!(e.kind, TypedExprKind::ClassValue { .. }))[0];
    let set_class = |t: &mut TypedAst, to: MangledName| {
        let id = value(t);
        if let TypedExprKind::ClassValue { class } = &mut t.try_expr_mut(id).unwrap().kind {
            *class = to;
        }
    };
    assert_eq!(defect_after(CLASS_VALUE, |_| {}), "valid");
    assert_eq!(
        defect_after(CLASS_VALUE, |t| set_class(t, name("main#C"))),
        NOT_READ
    );
    assert_eq!(
        defect_after(CLASS_VALUE, |t| set_class(
            t,
            submilli_front_end::mangle::prelude("Set")
        )),
        NOT_READ
    );
    // A class of the tree the lowering read so (the brand check of its
    // private static, `#s in o`, `private_names`) is valid; one it did not
    // read so is not; a package's class the externals list all the same is
    // neither the prelude's nor the tree's.
    let (mut typed_ast, mut externals) = lowered_tree(CLASS_VALUE);
    let own = name("C");
    set_class(&mut typed_ast, own.clone());
    assert_eq!(defect_with(&typed_ast, &externals), NOT_READ);
    externals.class_values.insert(own);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let other = submilli_front_end::mangle::package_symbol("@acme/x", "Base");
    externals.class_values.insert(other.clone());
    set_class(&mut typed_ast, other);
    assert_eq!(defect_with(&typed_ast, &externals), NOT_READ);
    assert_eq!(
        defect_after(CLASS_VALUE, |t| {
            // (A type the tree has a test of, `m !== c`'s.)
            let id = value(t);
            t.try_expr_mut(id).unwrap().ty = Type::Boolean;
        }),
        "a class read as a value that is not of the type `unknown`"
    );
}

#[test]
fn an_infer_constraint_may_name_its_clauses_infer_names() {
    // The pin's `infer N extends C` (CD-031): the walk binds the clause's
    // `infer` names in each constraint, and only them.
    use super::validate::Binders;
    let free = |ty: &Type| {
        let mut binders = Binders::default();
        let mut pending = vec![(ty, 0)];
        let mut names = Vec::new();
        while let Some((ty, scope)) = pending.pop() {
            if let Type::TypeVar(name) = ty
                && !binders.binds(scope, name)
            {
                names.push(name.clone());
            }
            binders.push_children(ty, scope, &mut pending);
        }
        names
    };
    let conditional = |constraint: &str| Type::Conditional {
        check: Box::new(Type::Unknown),
        extends: Box::new(Type::Array(Box::new(Type::TypeVar("N".to_string())))),
        infers: vec!["N".to_string()],
        infer_constraints: vec![Some(Type::Array(Box::new(Type::TypeVar(
            constraint.to_string(),
        ))))],
        true_ty: Box::new(Type::TypeVar("N".to_string())),
        false_ty: Box::new(Type::Never),
    };
    assert_eq!(free(&conditional("N")), Vec::<String>::new());
    assert_eq!(free(&conditional("Z")), vec!["Z".to_string()]);
}

#[test]
fn a_private_name_or_a_private_abstract_member_is_valid_only_as_the_contract_says() {
    // A private name (CD-028, INT-130) is named with its `#`, `Private`,
    // beside no member named by its string, and reached through its own
    // flag on an instance of its declaring class or of a subclass. An
    // abstract member (SUB-2507, CD-030) is valid, but a private one (the
    // pin's TS1243, which the lowering refuses).
    use submilli_front_end::typed_ast::TypedClassAccessor;
    const UNNAMED: &str = "a private name is not named with its `#`";
    const UNDECLARED: &str = "a private name its class does not declare";
    const ABSTRACT: &str = "an abstract method or accessor that is private";
    const VALID: &str = "valid";
    let accessor =
        |t: &mut TypedAst, private: bool, hidden: bool| match &mut class_of(t).accessors[0] {
            TypedClassAccessor::Getter {
                private_name,
                abstract_member,
                visibility,
                ..
            }
            | TypedClassAccessor::Setter {
                private_name,
                abstract_member,
                visibility,
                ..
            } => {
                if private {
                    *private_name = true;
                } else {
                    *abstract_member = true;
                }
                if hidden {
                    *visibility = submilli_front_end::Visibility::Private;
                }
            }
        };
    let hide_field = |t: &mut TypedAst| {
        let field = &mut class_of(t).fields[0];
        field.private_name = true;
        field.visibility = submilli_front_end::Visibility::Private;
    };
    let declared: Vec<(&str, Box<dyn Fn(&mut TypedAst)>)> = vec![
        // A member named by a string flagged private: no `#` (a static
        // field, read through its global), and no property a read by name
        // finds or method a call by name reaches.
        (
            "a field read names no property of its receiver's class",
            Box::new(hide_field),
        ),
        (
            UNNAMED,
            Box::new(|t| {
                if let Some(field) = class_of(t).static_fields.values_mut().next() {
                    field.private_name = true;
                    field.visibility = submilli_front_end::Visibility::Private;
                }
            }),
        ),
        (
            "a private method called with no class's flag",
            Box::new(|t| {
                let method = &mut class_of(t).methods[0];
                method.private_name = true;
                method.visibility = submilli_front_end::Visibility::Private;
            }),
        ),
        (UNNAMED, Box::new(|t| accessor(t, true, true))),
        (
            VALID,
            Box::new(|t| class_of(t).methods[0].abstract_member = true),
        ),
        (VALID, Box::new(|t| accessor(t, false, false))),
        // (A private member that is not abstract is valid.)
        (
            VALID,
            Box::new(|t| {
                class_of(t).methods[0].visibility = submilli_front_end::Visibility::Private;
            }),
        ),
        (
            VALID,
            Box::new(|t| {
                let method = &mut class_of(t).methods[0];
                method.abstract_member = true;
                method.visibility = submilli_front_end::Visibility::Protected;
            }),
        ),
        (
            ABSTRACT,
            Box::new(|t| {
                let method = &mut class_of(t).methods[0];
                method.abstract_member = true;
                method.visibility = submilli_front_end::Visibility::Private;
            }),
        ),
        (ABSTRACT, Box::new(|t| accessor(t, false, true))),
    ];
    let wrong: Vec<String> = declared
        .iter()
        .enumerate()
        .filter_map(|(index, (expected, mutate))| {
            let found = defect_after(A_CLASS, mutate);
            (found != *expected).then(|| format!("{index}: {found}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    // An access flagged with a class that declares no private name of it.
    let private = || Some(name("P"));
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let read =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::FieldAccess { .. }))[0];
            if let TypedExprKind::FieldAccess { private_name, .. } =
                &mut t.try_expr_mut(read).unwrap().kind
            {
                *private_name = private();
            }
        }),
        UNDECLARED
    );
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let call = expression_ids(t, |e| matches!(e.kind, TypedExprKind::MethodCall { .. }))[0];
            if let TypedExprKind::MethodCall { private_name, .. } =
                &mut t.try_expr_mut(call).unwrap().kind
            {
                *private_name = private();
            }
        }),
        UNDECLARED
    );
    assert_eq!(
        defect_after(A_CLASS, |t| {
            let write = statement_ids(t, |s| matches!(s, TypedStmtKind::AssignField { .. }))[0];
            if let TypedStmtKind::AssignField { private_name, .. } =
                &mut t.try_stmt_mut(write).unwrap().kind
            {
                *private_name = private();
            }
        }),
        UNDECLARED
    );
    // (`P` is no class of the generic tree.)
    assert_eq!(
        defect_after(A_GENERIC_CLASS, |t| {
            let call = expression_ids(t, |e| {
                matches!(e.kind, TypedExprKind::GenericMethodCall { .. })
            })[0];
            if let TypedExprKind::GenericMethodCall { private_name, .. } =
                &mut t.try_expr_mut(call).unwrap().kind
            {
                *private_name = private();
            }
        }),
        "a private name of no class of the tree"
    );
}

/// A class of private names (INT-130): a field, a method and an accessor
/// read, written and called on `this` and on another instance.
const A_PRIVATE_CLASS: &str = "class P {\n  #x: number = 1;\n  y = 2;\n  #m(k: number): number { return this.#x + k; }\n  get #g(): number { return this.#x; }\n  set #g(v: number) { this.#x = v; }\n  run(o: P): number { this.#g = 3; return this.#m(o.#x) + this.#g + this.y; }\n}\nclass Q { z = 1; }\nfunction main(): number {\n  const q = new Q();\n  return new P().run(new P()) + q.z;\n}\n";

const A_PRIVATE_GENERIC: &str = "class G {\n  #id<T>(t: T): T { return t; }\n  run(): number { return this.#id<number>(2); }\n}\nfunction main(): number {\n  return new G().run();\n}\n";

#[test]
fn a_private_method_call_is_valid_only_by_its_name_and_with_its_flag() {
    // A private method's flag on a call through a call or a construct
    // signature, of a plain call and of a generic one; and a generic
    // private method's call with no flag.
    let to_signature = |member: &mut Member, construct: bool| {
        *member = if construct {
            Member::ConstructSignature(span())
        } else {
            Member::CallSignature(span())
        };
    };
    for construct in [false, true] {
        assert_eq!(
            defect_after(A_PRIVATE_CLASS, |t| {
                let call = expression_ids(t, |e| {
                    matches!(
                        e.kind,
                        TypedExprKind::MethodCall {
                            private_name: Some(_),
                            ..
                        }
                    )
                })[0];
                if let TypedExprKind::MethodCall { member, .. } =
                    &mut t.try_expr_mut(call).unwrap().kind
                {
                    to_signature(member, construct);
                }
            }),
            "a call or construct signature is no private name"
        );
    }
    assert_eq!(defect_after(A_PRIVATE_GENERIC, |_| {}), "valid");
    let generic = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(
                e.kind,
                TypedExprKind::GenericMethodCall {
                    private_name: Some(_),
                    ..
                }
            )
        })[0]
    };
    for construct in [false, true] {
        assert_eq!(
            defect_after(A_PRIVATE_GENERIC, |t| {
                let call = generic(t);
                if let TypedExprKind::GenericMethodCall { member, .. } =
                    &mut t.try_expr_mut(call).unwrap().kind
                {
                    to_signature(member, construct);
                }
            }),
            "a call or construct signature is no private name"
        );
    }
    assert_eq!(
        defect_after(A_PRIVATE_GENERIC, |t| {
            let call = generic(t);
            if let TypedExprKind::GenericMethodCall { private_name, .. } =
                &mut t.try_expr_mut(call).unwrap().kind
            {
                *private_name = None;
            }
        }),
        "a private method called with no class's flag"
    );
}

#[test]
fn a_tree_of_private_names_is_valid_and_each_defect_found() {
    assert_eq!(defect_after(A_PRIVATE_CLASS, |_| {}), "valid");
    let private_field = |t: &mut TypedAst| {
        class_of(t)
            .fields
            .iter()
            .position(|field| field.private_name)
            .unwrap()
    };
    assert_eq!(
        defect_after(A_PRIVATE_CLASS, |t| {
            let index = private_field(t);
            class_of(t).fields[index].visibility = submilli_front_end::Visibility::Public;
        }),
        "a private name that is not `Private`"
    );
    // A member named by the private name's string beside it.
    assert_eq!(
        defect_after(A_PRIVATE_CLASS, |t| {
            let class = class_of(t);
            let y = class
                .fields
                .iter()
                .position(|field| field.name.name == "y")
                .unwrap();
            class.fields[y].name.name = "#x".to_string();
        }),
        "a class declares a private name and a member named by its string"
    );
    // A read of `#x` on a receiver that is no instance, or an instance of
    // a class that does not extend `P`.
    let retype = |t: &mut TypedAst, ty: Type| {
        let read = expression_ids(t, |e| {
            matches!(
                e.kind,
                TypedExprKind::FieldAccess {
                    private_name: Some(_),
                    ..
                }
            )
        })[0];
        if let TypedExprKind::FieldAccess { receiver, .. } = t.try_expr(read).unwrap().kind {
            t.try_expr_mut(receiver).unwrap().ty = ty;
        }
    };
    assert_eq!(
        defect_after(A_PRIVATE_CLASS, |t| retype(t, Type::Number)),
        "a private name read on a value that is no class's instance"
    );
    assert_eq!(
        defect_after(A_PRIVATE_CLASS, |t| {
            let q = expression_ids(
                t,
                |e| matches!(&e.ty, Type::ClassRef { name, .. } if name.ends_with('Q')),
            )[0];
            let ty = t.try_expr(q).unwrap().ty.clone();
            retype(t, ty);
        }),
        "a private name read on an instance of no class that declares it"
    );
    // A private method's call with no flag is no call of a method the
    // class declares by its name.
    assert_ne!(
        defect_after(A_PRIVATE_CLASS, |t| {
            let call = expression_ids(t, |e| {
                matches!(
                    e.kind,
                    TypedExprKind::MethodCall {
                        private_name: Some(_),
                        ..
                    }
                )
            })[0];
            if let TypedExprKind::MethodCall { private_name, .. } =
                &mut t.try_expr_mut(call).unwrap().kind
            {
                *private_name = None;
            }
        }),
        "valid"
    );
    // A private field's read or write with no flag is no access of a field
    // the class declares by its name.
    assert_ne!(
        defect_after(A_PRIVATE_CLASS, |t| {
            let read = expression_ids(t, |e| {
                matches!(
                    e.kind,
                    TypedExprKind::FieldAccess {
                        private_name: Some(_),
                        ..
                    }
                )
            })[0];
            if let TypedExprKind::FieldAccess { private_name, .. } =
                &mut t.try_expr_mut(read).unwrap().kind
            {
                *private_name = None;
            }
        }),
        "valid"
    );
    assert_ne!(
        defect_after(A_PRIVATE_CLASS, |t| {
            let write = statement_ids(t, |s| {
                matches!(
                    s,
                    TypedStmtKind::AssignField {
                        private_name: Some(_),
                        ..
                    }
                )
            })[0];
            if let TypedStmtKind::AssignField { private_name, .. } =
                &mut t.try_stmt_mut(write).unwrap().kind
            {
                *private_name = None;
            }
        }),
        "valid"
    );
}

#[test]
fn a_refinement_to_a_type_named_by_another_kind_is_refused_without_the_check() {
    // A defence: `global_scope::check_well_formed` rejects a caller's
    // declaration that names an alias as an interface before a scope is
    // built (INT-133, I-120); a scope built without it refuses the value
    // the refinement keeps, as a type no value has.
    use submilli_front_end::{
        FileId, GenericParameters, Package, PackageDeclaration, Span, Type, TypeKind, TypeSymbol,
        ValueKind, ValueSymbol, mangle,
    };
    let kit = "@acme/kit";
    let mut declaration = PackageDeclaration::with_package(kit);
    declaration.types.insert(
        "Id".to_string(),
        TypeSymbol {
            name: "Id".to_string(),
            mangled_name: mangle::package_symbol(kit, "Id"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::String,
                doc: None,
            },
            type_only: false,
        },
    );
    let kept = |reference: Type| ValueSymbol {
        name: "c".to_string(),
        mangled_name: mangle::package_symbol(kit, "c"),
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Const {
            ty: Type::Refined {
                original: Box::new(Type::Unknown),
                ty: Box::new(reference),
            },
            doc: None,
        },
        type_only: false,
    };
    let (mangled, package, name) = (
        mangle::package_symbol(kit, "Id"),
        Package(kit.to_string()),
        "Id".to_string(),
    );
    let source = "import * as kit from \"@acme/kit\";\nconst v = kit.c;\nconsole.log(v);\n";
    let mut wrong = declaration.clone();
    wrong.values.insert(
        "c".to_string(),
        kept(Type::InterfaceRef {
            mangled: mangled.clone(),
            package: package.clone(),
            name: name.clone(),
            args: Vec::new(),
        }),
    );
    let (lowered, _) = lowered_with_externals(source, &[wrong]);
    let refusals = lowered.unwrap().err().unwrap();
    let messages: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "this compiler cannot lower a value that its declaration keeps as a type no value has \
          to the runtime's typed AST yet"
        ]
    );
    // Named by its kind, the value is the alias's.
    declaration.values.insert(
        "c".to_string(),
        kept(Type::AliasRef {
            mangled,
            package,
            name,
            args: Vec::new(),
        }),
    );
    let (lowered, _) = lowered_with_externals(source, &[declaration]);
    assert!(matches!(lowered, Ok(Ok(_))), "{lowered:?}");
}

// ----------------------------------------------------------------------
// The calls of a virtual package's functions (INT-008, D-764)
// ----------------------------------------------------------------------

/// A tree of one statement `tools.t(…args)` of `ty`, the call in a cast
/// `wrap` builds where it is set.
fn virtual_call_tree(
    args: usize,
    ty: Type,
    wrap: Option<fn(&mut TypedAst, ExprId) -> ExprId>,
) -> TypedAst {
    tree(|t| {
        let args = (0..args)
            .map(|_| expr(t, TypedExprKind::String("a".to_string()), Type::String))
            .collect();
        let mut call = expr(
            t,
            TypedExprKind::VirtualCall {
                target: submilli_front_end::VirtualDispatch::Tools,
                tool: "t".to_string(),
                args,
            },
            ty,
        );
        if let Some(wrap) = wrap {
            call = wrap(t, call);
        }
        vec![stmt(t, TypedStmtKind::Expr(call))]
    })
}

/// The externals of [`virtual_call_tree`]: `@tools`' `t(title)`.
fn virtual_externals() -> Externals {
    let mut externals = Externals::default();
    externals.virtual_functions.insert(
        ("@tools".to_string(), "t".to_string()),
        [super::validate::Arity {
            params: 1,
            packs_rest: false,
            type_arguments: 0,
            predicate: false,
            defaults_to_array: false,
        }]
        .into(),
    );
    externals
}

#[test]
fn a_virtual_call_names_a_called_function_at_its_arity_and_is_checked_at_its_result() {
    let externals = virtual_externals();
    assert_eq!(
        defect_with(&virtual_call_tree(1, Type::Unknown, None), &externals),
        "valid"
    );
    assert_eq!(
        defect(&virtual_call_tree(1, Type::Unknown, None)),
        "a virtual call names no function of a virtual package"
    );
    assert_eq!(
        defect_with(&virtual_call_tree(1, Type::Number, None), &externals),
        "a virtual call not of `unknown`"
    );
    assert_eq!(
        defect_with(&virtual_call_tree(2, Type::Unknown, None), &externals),
        "a call's arguments do not match its parameters"
    );
    // A known result: a checked cast to the expression's type.
    let checked: fn(&mut TypedAst, ExprId) -> ExprId = |t, call| {
        expr(
            t,
            TypedExprKind::Cast {
                value: call,
                target_ty: Type::Number,
                check: Some(Box::new(Type::Number)),
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_with(
            &virtual_call_tree(1, Type::Unknown, Some(checked)),
            &externals
        ),
        "valid"
    );
    let unchecked: fn(&mut TypedAst, ExprId) -> ExprId = |t, call| {
        expr(
            t,
            TypedExprKind::Cast {
                value: call,
                target_ty: Type::Number,
                check: None,
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_with(
            &virtual_call_tree(1, Type::Unknown, Some(unchecked)),
            &externals
        ),
        "a virtual call's result not checked at its type"
    );
    // Checked at its target, which is not the cast's own type.
    let mistyped: fn(&mut TypedAst, ExprId) -> ExprId = |t, call| {
        expr(
            t,
            TypedExprKind::Cast {
                value: call,
                target_ty: Type::Number,
                check: Some(Box::new(Type::Number)),
            },
            Type::String,
        )
    };
    assert_eq!(
        defect_with(
            &virtual_call_tree(1, Type::Unknown, Some(mistyped)),
            &externals
        ),
        "a virtual call's result not checked at its type"
    );
}

/// A value TypeScript rules out is held at `unknown` and read at `never`, as a
/// value of any type (`ruled_out`, I-984): the validator takes neither at another
/// type.
#[test]
fn a_value_of_any_type_is_held_at_unknown_and_read_at_never() {
    let source = "type U = { id: string };\nfunction take(x: string): string { return x; }\nfunction f(us: Record<string, U>, p: U, s: string): string { return take((!us[\"z\"] && p) || s); }";
    let (typed_ast, _) = lowered_tree(source);
    let is_any = |ident: &Ident| ident.name.starts_with("#any_");
    let read = expression_ids(
        &typed_ast,
        |expr| matches!(&expr.kind, TypedExprKind::LocalRef { ident, .. } if is_any(ident)),
    )[0];
    let held = statement_ids(
        &typed_ast,
        |kind| matches!(kind, TypedStmtKind::Const { name, .. } if is_any(name)),
    )[0];
    assert_eq!(typed_ast.try_expr(read).unwrap().ty, Type::Never);
    assert_eq!(
        defect_after(source, |t| t.try_expr_mut(read).unwrap().ty = Type::String),
        "a temporary is read at another type than its own"
    );
    assert_eq!(
        defect_after(source, |t| {
            if let TypedStmtKind::Const { ty, .. } = &mut t.try_stmt_mut(held).unwrap().kind {
                *ty = Type::String;
            }
        }),
        "a temporary is read at another type than its own"
    );
}

#[test]
fn a_switch_on_a_read_that_may_miss_states_its_unmatched_cases_as_written() {
    // Row `missing-value` (INT-010): the `switch` states its discriminant
    // widened with `undefined`, its unmatched cases the type as written
    // (the read's entry in `widened_missing_reads`), as upstream's
    // `UnmatchedCases::discriminant_ty` says.
    let source =
        "function f(xs: string[]): number { switch (xs[1]) { case \"a\": return 1; } return 2; }";
    let (typed_ast, _) = lowered_tree(source);
    let id = switch_ids(&typed_ast)[0];
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Switch {
            discriminant_ty,
            unmatched: Some(unmatched),
            ..
        } => {
            assert_eq!(discriminant_ty.to_string(), "string | undefined");
            assert_eq!(unmatched.discriminant_ty, Type::String);
        }
        other => panic!("no switch with unmatched cases: {other:?}"),
    }
    // Neither type is another one's.
    assert_eq!(
        defect_after(source, |t| {
            let id = switch_ids(t)[0];
            if let Some(unmatched) = switch_parts(t, id).4 {
                unmatched.discriminant_ty = Type::Number;
            }
        }),
        "a `switch`'s unmatched cases state another discriminant type"
    );
    // Without the read's entry, the unmatched cases state the `switch`'s.
    assert_eq!(
        defect_after(source, |t| t.widened_missing_reads.clear()),
        "a `switch`'s unmatched cases state another discriminant type"
    );
    // The entry and the unmatched cases both of another type: the read is
    // not typed as its entry with `undefined`.
    assert_eq!(
        defect_after(source, |t| {
            let id = switch_ids(t)[0];
            if let Some(unmatched) = switch_parts(t, id).4 {
                unmatched.discriminant_ty = Type::Number;
            }
            for written in t.widened_missing_reads.values_mut() {
                *written = Type::Number;
            }
        }),
        "a widened read is not typed as its written type with `undefined`"
    );
}

#[test]
fn a_widened_read_is_typed_as_its_written_type_with_undefined() {
    // Row `missing-value` (INT-010): each `widened_missing_reads` entry's
    // node is typed as the entry with `undefined`.
    let source = "function f(xs: number[]): number { return xs[5] ?? 1; }";
    assert_eq!(defect_after(source, |_| {}), "valid");
    assert_eq!(
        defect_after(source, |t| {
            let ids: Vec<ExprId> = t.widened_missing_reads.keys().copied().collect();
            for id in ids {
                t.try_expr_mut(id).unwrap().ty = Type::Number;
            }
        }),
        "a widened read is not typed as its written type with `undefined`"
    );
    // An entry of no node of the tree.
    assert_eq!(
        defect_after(source, |t| {
            t.widened_missing_reads
                .insert(ExprId(u32::MAX), Type::Number);
        }),
        "a widened read is no node of the tree"
    );
}

#[test]
fn an_assignments_held_value_that_holds_a_read_is_read_at_its_written_type() {
    // Row `missing-value` (INT-010, D-767): `n = (o.a = xs[5])` holds the
    // assigned value in a temporary stored as `T | undefined`
    // (`widened_bindings`); its result is read at `T`, which the back end
    // tests, as a holding local's use. (A target whose type names
    // `undefined` takes it as `undefined`, row `missing-read-storage`.)
    let source = "function f(xs: number[]): number { const o: { a: number } = { a: 0 }; const n: number = (o.a = xs[5]); return n; }";
    let (typed_ast, _) = lowered_tree(source);
    let held: Vec<&String> = typed_ast
        .maybe_missing_locals
        .values()
        .map(|local| &local.message)
        .collect();
    assert_eq!(held, ["`xs[5]` on line 1 found no value"]);
    // Without its `widened_bindings` entry the temporary is read at
    // another type than its own.
    assert_eq!(
        defect_after(source, |t| t.widened_bindings.clear()),
        "a temporary is read at another type than its own"
    );
    // Nor without the message that names its read
    // (`maybe_missing_locals`): the back end tests a held value only by it.
    assert_eq!(
        defect_after(source, |t| t.maybe_missing_locals.clear()),
        "a temporary is read at another type than its own"
    );
    // With its entry, a read of it at a third type (`o`'s, which has its
    // runtime test) is neither.
    assert_eq!(
        defect_after(source, |t| {
            let mut third = None;
            for index in 0..t.exprs_len() {
                let id = ExprId(u32::try_from(index).unwrap());
                let expr = t.try_expr(id).unwrap();
                if matches!(&expr.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "o")
                {
                    third = Some(expr.ty.clone());
                }
            }
            let third = third.unwrap();
            for index in 0..t.exprs_len() {
                let id = ExprId(u32::try_from(index).unwrap());
                let expr = t.try_expr_mut(id).unwrap();
                if matches!(&expr.kind, TypedExprKind::LocalRef { ident, .. }
                    if ident.name.starts_with("#assigned_"))
                {
                    expr.ty = third.clone();
                }
            }
        }),
        "a temporary is read at another type than its own"
    );
}

#[test]
fn a_missing_value_held_as_a_never_is_read_at_never_alone() {
    // I-920 (D-1761): `v?.[0]` of a `v` that TypeScript types `never` holds the
    // missing value alone, as `undefined`, and is read at the chain's `never`.
    let source = "function f(xs: number[][]): number { const v = xs[5]; if (v === undefined) { return v?.[0]; } return 1; }";
    lowered_tree(source);
    let reads_missing = |t: &TypedAst, id: ExprId| {
        matches!(&t.try_expr(id).unwrap().kind, TypedExprKind::LocalRef { ident, .. }
            if ident.name.starts_with("#missing_"))
    };
    assert_eq!(
        defect_after(source, |t| {
            for index in 0..t.exprs_len() {
                let id = ExprId(u32::try_from(index).unwrap());
                if reads_missing(t, id) {
                    t.try_expr_mut(id).unwrap().ty = Type::Number;
                }
            }
        }),
        "a temporary is read at another type than its own"
    );
    // Nor at `never` without the message that names its read.
    assert_eq!(
        defect_after(source, |t| t.maybe_missing_locals.clear()),
        "a temporary is read at another type than its own"
    );
}

#[test]
fn a_chains_missing_value_is_valid_and_each_defect_found() {
    // INT-140 (D-775): `xs[i]?.x` of a `number` chain whose `?.` tests a
    // read that may find no value gives `Sequence { const #missing_n:
    // number | undefined = undefined } #missing_n` where it finds none, a
    // held local (`widened_bindings`, `maybe_missing_locals`) read at
    // `number`, its `undefined` listed as a read that found no value
    // (`widened_missing_reads`, CD-047, INT-143); at a check the pass widens
    // the read and the chain.
    let source =
        "interface P { x: number }\nfunction f(xs: P[], i: number): number { return xs[i]?.x; }";
    let checked = "interface P { x: number }\nfunction f(xs: P[], i: number): boolean { return xs[i]?.x === undefined; }";
    assert_eq!(defect_after(checked, |_| {}), "valid");
    let missing_const = |t: &TypedAst| {
        statement_ids(t, |kind| {
            matches!(kind, TypedStmtKind::Const { name, .. }
                if of_role(&name.name, super::chains::MISSING_TEMPORARY))
        })[0]
    };
    let missing_read = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::LocalRef { ident, .. }
                if of_role(&ident.name, super::chains::MISSING_TEMPORARY))
        })[0]
    };
    let absent = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(&e.kind, TypedExprKind::Sequence { stmts, .. }
                if stmts.len() == 1 && matches!(&t.try_stmt(stmts[0]).unwrap().kind,
                    TypedStmtKind::Const { name, .. }
                        if of_role(&name.name, super::chains::MISSING_TEMPORARY)))
        })[0]
    };
    let missing_value = move |t: &TypedAst| {
        match t.try_stmt(missing_const(t)).unwrap().kind {
            TypedStmtKind::Const { value, .. } => Some(value),
            _ => None,
        }
        .unwrap()
    };
    let not_tested = "an optional chain's held value is not tested";
    let cases: Vec<(&str, Box<dyn FnOnce(&mut TypedAst)>)> = vec![
        ("valid", Box::new(|_| {})),
        // A temporary of another role.
        (
            "role",
            Box::new(move |t| {
                let id = missing_const(t);
                let read = missing_read(t);
                if let TypedStmtKind::Const { name, .. } = &mut t.try_stmt_mut(id).unwrap().kind {
                    name.name = "#absent_99".to_string();
                }
                if let TypedExprKind::LocalRef { ident, .. } =
                    &mut t.try_expr_mut(read).unwrap().kind
                {
                    ident.name = "#absent_99".to_string();
                }
            }),
        ),
        (
            "not stored widened",
            Box::new(|t| t.widened_bindings.clear()),
        ),
        (
            "holding no read",
            Box::new(|t| t.maybe_missing_locals.clear()),
        ),
        // Its `undefined` not listed: a value that is there, to the back end.
        (
            "its undefined unlisted",
            Box::new(move |t| {
                let undefined = missing_value(t);
                t.widened_missing_reads.remove(&undefined).unwrap();
            }),
        ),
        // Declared without `undefined`.
        (
            "declared",
            Box::new(move |t| {
                let id = missing_const(t);
                if let TypedStmtKind::Const { ty, .. } = &mut t.try_stmt_mut(id).unwrap().kind {
                    *ty = Type::Number;
                }
            }),
        ),
        // The missing value of another type than the chain's.
        (
            "its type",
            Box::new(move |t| {
                let id = absent(t);
                t.try_expr_mut(id).unwrap().ty = Type::String;
            }),
        ),
        // Read at its storage while the chain is not widened.
        (
            "its read's type",
            Box::new(move |t| {
                let id = missing_read(t);
                t.try_expr_mut(id).unwrap().ty = Type::union(vec![Type::Number, Type::Undefined]);
            }),
        ),
        // Holding a value.
        (
            "its value",
            Box::new(move |t| {
                let id = missing_const(t);
                let one = expr(t, TypedExprKind::Number(1.0), Type::Number);
                if let TypedStmtKind::Const { value, .. } = &mut t.try_stmt_mut(id).unwrap().kind {
                    *value = one;
                }
            }),
        ),
        // Its result reads no temporary of its own.
        (
            "its result",
            Box::new(move |t| {
                let id = absent(t);
                let one = expr(t, TypedExprKind::Number(1.0), Type::Number);
                if let TypedExprKind::Sequence { result, .. } =
                    &mut t.try_expr_mut(id).unwrap().kind
                {
                    *result = one;
                }
            }),
        ),
        // No declaration.
        (
            "its declaration",
            Box::new(move |t| {
                let id = absent(t);
                if let TypedExprKind::Sequence { stmts, .. } = &mut t.try_expr_mut(id).unwrap().kind
                {
                    stmts.clear();
                }
            }),
        ),
        // A second statement beside its declaration.
        (
            "a second statement",
            Box::new(move |t| {
                let id = absent(t);
                let declaration = missing_const(t);
                let kind = t.try_stmt(declaration).unwrap().kind.clone();
                let extra = stmt(t, kind);
                if let TypedExprKind::Sequence { stmts, .. } = &mut t.try_expr_mut(id).unwrap().kind
                {
                    stmts.push(extra);
                }
            }),
        ),
        // Declared by a `let`.
        (
            "a let",
            Box::new(move |t| {
                let id = missing_const(t);
                let statement = t.try_stmt_mut(id).unwrap();
                if let TypedStmtKind::Const {
                    name,
                    ty,
                    value,
                    doc,
                } = statement.kind.clone()
                {
                    statement.kind = TypedStmtKind::Let {
                        name,
                        ty,
                        value,
                        boxed: false,
                        doc,
                    };
                }
            }),
        ),
        // Its result reads another local.
        (
            "another local",
            Box::new(move |t| {
                let read = missing_read(t);
                if let TypedExprKind::LocalRef { ident, .. } =
                    &mut t.try_expr_mut(read).unwrap().kind
                {
                    ident.name = "#chain_0".to_string();
                }
            }),
        ),
    ];
    // Each mutation breaks one condition of `is_missing_absent`.
    for (name, mutate) in cases {
        let expected = if name == "valid" { "valid" } else { not_tested };
        assert_eq!(defect_after(source, mutate), expected, "{name}");
    }
}

#[test]
fn an_undefined_is_listed_as_a_missing_read_only_as_a_chains_missing_value() {
    // CD-047 (INT-143): the table may list the `undefined` that initializes a
    // chain's `#missing_n`, of any chain's type, and no other `undefined`.
    for source in [
        "function f(xs: { x: number }[], i: number): number | undefined { return xs[i]?.x; }",
        "function f<T>(xs: { x: T }[], i: number): T | undefined { return xs[i]?.x; }",
        "function f<T extends number>(xs: T[][], i: number): T | undefined { return xs[i]?.[0]; }",
    ] {
        let (typed_ast, _) = lowered_tree(source);
        let listed = expression_ids(&typed_ast, |e| matches!(e.kind, TypedExprKind::Undefined))
            .into_iter()
            .filter(|id| typed_ast.widened_missing_reads.get(id) == Some(&Type::Undefined))
            .count();
        assert_eq!(listed, 1, "{source}");
        assert_eq!(defect_after(source, |_| {}), "valid", "{source}");
    }
    let elsewhere = "an `undefined` listed as a missing read is no chain's missing value";
    for source in [
        "function f(): number | undefined { const v: number | undefined = undefined; return v; }",
        "function f(): number | undefined { return undefined; }",
        // Beside a chain's own, the `undefined` a check compares with.
        "function f<T>(xs: { x: T }[], i: number): boolean { return xs[i]?.x === undefined; }",
    ] {
        let defect = defect_after(source, |t| {
            for id in expression_ids(t, |e| matches!(e.kind, TypedExprKind::Undefined)) {
                t.widened_missing_reads.insert(id, Type::Undefined);
            }
        });
        assert_eq!(defect, elsewhere, "{source}");
    }
}

#[test]
fn a_narrowed_reads_path_goes_through_the_chain_its_source_holds() {
    // `(xs[i]?.t).v`, narrowed (INT-143's review): the source holds the
    // chain's value, which the path's first steps are reads of.
    for source in [
        "interface P { v: number | null }\nfunction f<T extends P>(xs: { t: T }[], i: number): number { return (xs[i]?.t).v !== null ? (xs[i]?.t).v : 0; }",
        "interface P { v: number | null }\nfunction f(xs: { t: P }[], i: number): number { return (xs[i]?.t).v !== null ? (xs[i]?.t).v : 0; }",
    ] {
        // Each step of the path is the source's: `[i]`, `t` and `v`.
        let another = BindingId::Local {
            name: "j".to_string(),
            decl_scope: ScopeId(1),
        };
        for (step, other) in [
            PathElem::Key(another, submilli_front_end::narrowing::KeyKind::Element),
            PathElem::Field("other".to_string()),
            PathElem::Field("other".to_string()),
        ]
        .into_iter()
        .enumerate()
        {
            let defect = defect_after(source, |t| {
                let narrowed = expression_ids(
                    t,
                    |e| matches!(&e.kind, TypedExprKind::Narrowed { path, .. } if path.chain.len() == 3),
                );
                assert!(!narrowed.is_empty(), "{source}");
                for id in narrowed {
                    if let TypedExprKind::Narrowed { path, .. } =
                        &mut t.try_expr_mut(id).unwrap().kind
                    {
                        path.chain[step] = other.clone();
                    }
                }
            });
            assert_eq!(
                defect, "a narrowed read's path is not the reference its source reads",
                "{source}: {step}"
            );
        }
    }
}

#[test]
fn a_for_of_of_a_union_of_iterators_takes_their_next() {
    // `for_of_kind`: a union whose members are all the prelude's
    // `Iterator<T>` is iterated by `next()`; a mixed one by the iterator.
    let iterator = |element: Type| Type::InterfaceRef {
        name: "Iterator".to_string(),
        mangled: submilli_front_end::mangle::package_symbol("submilli:prelude", "Iterator"),
        package: submilli_front_end::Package("submilli:prelude".to_string()),
        args: vec![element],
    };
    assert_eq!(
        super::loops::for_of_kind(&Type::Union(vec![
            iterator(Type::Number),
            iterator(Type::String)
        ])),
        ForOfKind::Iterator
    );
    assert_eq!(
        super::loops::for_of_kind(&Type::Union(vec![iterator(Type::Number), Type::String])),
        ForOfKind::Iterable
    );
}

/// The casts of the lowering's own views of INT-127: an optional chain whose
/// `?.` finds a value, a `for…in`'s keys, and a union read by name.
const OPTIONAL_SUPER_CALL: &str = "class B {\n  m?(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  f() {\n    return super.m?.();\n  }\n}";
const GENERIC_KEYS: &str = "function f<T extends object>(o: T): void {\n  for (const k in o) {\n    const s: string = k;\n  }\n}";
const UNION_BY_NAME: &str = "function f<T extends object>(\n  r: (Partial<T> & { a: 1; n: 1 }) | { a: 2; n: 2 },\n  k: \"a\" | \"n\",\n): unknown {\n  return r[k];\n}";

/// The one cast of `t` whose target is `target`, as text.
fn cast_to(t: &TypedAst, target: &str) -> ExprId {
    let casts = expression_ids(
        t,
        |e| matches!(&e.kind, TypedExprKind::Cast { target_ty, .. } if target_ty.to_string() == target),
    );
    assert_eq!(casts.len(), 1, "{target}");
    casts[0]
}

/// The defects of `source` with its cast to `target` given a check, a type
/// of its own that is not its target, another target, and unlisted.
fn view_defects(
    source: &str,
    target: &str,
    other: &Type,
    unlist: impl Fn(&mut super::validate::Externals),
) -> [String; 4] {
    let checked = defect_after(source, |t| {
        let view = cast_to(t, target);
        if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
            *check = Some(Box::new(Type::Unknown));
        }
    });
    let typed = defect_after(source, |t| {
        let view = cast_to(t, target);
        t.try_expr_mut(view).unwrap().ty = other.clone();
    });
    let targeted = defect_after(source, |t| {
        let view = cast_to(t, target);
        if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
            *target_ty = other.clone();
        }
        t.try_expr_mut(view).unwrap().ty = other.clone();
    });
    let (typed_ast, mut externals) = lowered_tree(source);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    unlist(&mut externals);
    let unlisted = defect_with(&typed_ast, &externals);
    [checked, typed, targeted, unlisted]
}

#[test]
fn the_view_of_an_optional_chain_that_finds_its_value_adds_undefined_alone() {
    let [checked, typed, targeted, unlisted] = view_defects(
        OPTIONAL_SUPER_CALL,
        "number | undefined",
        &Type::Number,
        |externals| {
            externals.widened_chains.clear();
        },
    );
    let message = "a cast that is no view of an optional chain";
    assert_eq!([checked, typed, targeted], [message; 3]);
    assert_ne!(unlisted, "valid");
}

#[test]
fn the_view_of_a_loop_s_keys_is_an_array_of_the_key_s_type() {
    let [checked, typed, targeted, unlisted] = view_defects(
        GENERIC_KEYS,
        "Extract<keyof T, string>[]",
        &Type::Boolean,
        |externals| {
            externals.loop_keys.clear();
        },
    );
    let message = "a cast that is no view of a loop's keys";
    assert_eq!([checked, typed, targeted], [message; 3]);
    assert_ne!(unlisted, "valid");
    // To an array of no key's type.
    let to_strings = defect_after(GENERIC_KEYS, |t| {
        let view = cast_to(t, "Extract<keyof T, string>[]");
        let strings = Type::Array(Box::new(Type::String));
        if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
            *target_ty = strings.clone();
        }
        t.try_expr_mut(view).unwrap().ty = strings;
    });
    assert_eq!(to_strings, message);
    // Of keys that are strings alone.
    let of_others = defect_after(GENERIC_KEYS, |t| {
        let view = cast_to(t, "Extract<keyof T, string>[]");
        if let TypedExprKind::Cast { value, .. } = t.try_expr(view).unwrap().kind {
            t.try_expr_mut(value).unwrap().ty = Type::Array(Box::new(Type::Number));
        }
    });
    assert_ne!(of_others, "valid");
}

#[test]
fn a_cast_to_an_intersection_with_a_mapped_part_checks_its_known_members() {
    let source = "function f<T extends object>(u: unknown): number { return (u as Partial<T> & { x: number }).x; }\n";
    let target = "Partial<T> & { x: number }";
    let with_check = |ty: Type| {
        defect_after(source, |t| {
            let cast = expression_ids(
                t,
                |e| matches!(&e.kind, TypedExprKind::Cast { target_ty, check: Some(_), .. } if target_ty.to_string() == target),
            )[0];
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(cast).unwrap().kind {
                *check = Some(Box::new(ty));
            }
        })
    };
    assert_ne!(with_check(Type::any_object()), "valid");
    // Unlisted, it checks its target alone.
    let (typed_ast, mut externals) = lowered_tree(source);
    externals.checks_by_members.clear();
    assert_ne!(defect_with(&typed_ast, &externals), "valid");
}

#[test]
fn a_union_with_a_generic_mapped_part_is_viewed_as_any_object_alone() {
    let (typed_ast, externals) = lowered_tree(UNION_BY_NAME);
    assert_eq!(defect_with(&typed_ast, &externals), "valid");
    let view =
        |t: &TypedAst| expression_ids(t, |e| matches!(&e.kind, TypedExprKind::Cast { .. }))[0];
    let with = |refined: Type| {
        defect_after(UNION_BY_NAME, |t| {
            let view = view(t);
            let TypedExprKind::Cast { value, .. } = t.try_expr(view).unwrap().kind else {
                panic!("a view");
            };
            let viewed = Type::Refined {
                original: Box::new(t.try_expr(value).unwrap().ty.clone()),
                ty: Box::new(refined.clone()),
            };
            if let TypedExprKind::Cast { target_ty, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *target_ty = viewed.clone();
            }
            t.try_expr_mut(view).unwrap().ty = viewed;
        })
    };
    assert_eq!(with(Type::any_object()), "valid");
    assert_ne!(with(Type::Array(Box::new(Type::Unknown))), "valid");
}

// ----------------------------------------------------------------------
// The value of an overloaded package function (INT-125, CD-035)
// ----------------------------------------------------------------------

#[test]
fn an_overloaded_functions_value_is_valid_and_each_defect_found() {
    use submilli_front_end::{
        FileId, GenericParameters, MethodOverload, PackageDeclaration, Param, Span, ValueKind,
        ValueSymbol, mangle,
    };
    const KIT: &str = "@acme/kit";
    // `half(p: string, ...q: number[]): string; half<T>(p: T[]): T`.
    let element = || Type::TypeVar("T".to_string());
    let mut rest = Param::new("q", Type::Array(Box::new(Type::Number)));
    rest.rest = true;
    let mut package = PackageDeclaration::with_package(KIT);
    package.values.insert(
        "half".into(),
        ValueSymbol {
            name: "half".into(),
            mangled_name: mangle::package_symbol(KIT, "half"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                generics: GenericParameters::default(),
                params: vec![Param::new("p", Type::String), rest],
                ret: Type::String,
                type_predicate: None,
                overloads: vec![MethodOverload {
                    generics: GenericParameters::unconstrained(vec!["T".into()]),
                    params: vec![Param::new("p", Type::Array(Box::new(element())))],
                    ret: element(),
                    predicate: None,
                }],
                doc: None,
            },
            type_only: false,
        },
    );
    let defect_after = |body: &str, mutate: &dyn Fn(&mut TypedAst)| {
        let source = format!(
            "import {{ half }} from \"{KIT}\";\nfunction f(): unknown {{\n  {body}\n}}\nf();\n"
        );
        match lowered_with_externals(&source, std::slice::from_ref(&package)).0 {
            Ok(Ok(lowered)) => validated_then(lowered, &source, mutate),
            other => panic!("{source}: {other:?}"),
        }
    };
    let the_one = |t: &TypedAst, is: fn(&TypedExprKind) -> bool| {
        let found = expression_ids(t, |e| is(&e.kind));
        assert_eq!(found.len(), 1);
        found[0]
    };
    let is_cast = |kind: &TypedExprKind| matches!(kind, TypedExprKind::Cast { .. });
    let is_reference = |kind: &TypedExprKind| matches!(kind, TypedExprKind::FunctionRef { .. });
    let is_instance =
        |kind: &TypedExprKind| matches!(kind, TypedExprKind::InstantiateFunction { .. });
    // The view's function type, changed.
    let review = |t: &mut TypedAst, change: &dyn Fn(&mut Type)| {
        let cast = t.try_expr_mut(the_one(t, is_cast)).unwrap();
        let Type::Refined { ty, .. } = &mut cast.ty else {
            panic!("a refinement")
        };
        change(ty);
        let changed = cast.ty.clone();
        if let TypedExprKind::Cast { target_ty, .. } = &mut cast.kind {
            *target_ty = changed.clone();
        }
        record_type(t, &changed);
    };
    let checked = |t: &mut TypedAst| {
        let cast = t.try_expr_mut(the_one(t, is_cast)).unwrap();
        if let TypedExprKind::Cast {
            check, target_ty, ..
        } = &mut cast.kind
        {
            *check = Some(Box::new(target_ty.clone()));
        }
    };
    let with_result = |ty: &mut Type| {
        if let Type::Function { ret, .. } = ty {
            **ret = Type::Boolean;
        }
    };

    // Its type is no function's, and no set of functions.
    let read = "const h = half;\n  return h;";
    for wrong in [
        Type::Number,
        Type::Intersection(vec![
            Type::any_object(),
            Type::Function {
                generics: GenericParameters::default(),
                params: Vec::new(),
                optional: 0,
                ret: Box::new(Type::String),
                has_rest: false,
                predicate: None,
            },
        ]),
    ] {
        assert_eq!(
            defect_after(read, &|t| {
                let id = the_one(t, is_reference);
                t.try_expr_mut(id).unwrap().ty = wrong.clone();
                record_type(t, &wrong);
            }),
            "a function reference of no function type",
            "{wrong}"
        );
    }

    // A call's view: with a check; of another result; of a parameter that
    // is neither the overload's nor an element of its rest parameter; and
    // still of a rest parameter.
    let call = "const h = half;\n  return h(\"a\", 1, 2);";
    let no_view = "a cast that is no callee's view";
    assert_eq!(defect_after(call, &checked), no_view);
    assert_eq!(defect_after(call, &|t| review(t, &with_result)), no_view);
    for at in [0, 2] {
        assert_eq!(
            defect_after(call, &|t| review(t, &|ty| {
                if let Type::Function { params, .. } = ty {
                    params[at] = Type::Boolean;
                }
            })),
            no_view,
            "{at}"
        );
    }
    assert_eq!(
        defect_after(call, &|t| review(t, &|ty| {
            if let Type::Function { has_rest, .. } = ty {
                *has_rest = true;
            }
        })),
        no_view
    );

    // Of more optional parameters than the overload's.
    assert_eq!(
        defect_after(call, &|t| review(t, &|ty| {
            if let Type::Function { optional, .. } = ty {
                *optional = 1;
            }
        })),
        no_view
    );

    // A flow's view: with a check, or of no overload.
    let flow = "const h: (p: string) => string = half;\n  return h;";
    assert_eq!(
        defect_after(flow, &checked),
        "a cast that is no view of an overload"
    );
    assert_eq!(
        defect_after(flow, &|t| review(t, &with_result)),
        "a cast that is no receiver's view"
    );

    // An instantiation of no overload's number of type parameters; of a
    // value that is no function; to a generic function type.
    let instance = "const h: (p: number[]) => number = half;\n  return h;";
    let not_plain = "an instantiation is not of a generic function to a plain function type";
    assert_eq!(
        defect_after(instance, &|t| {
            let id = the_one(t, is_instance);
            if let TypedExprKind::InstantiateFunction { type_args, .. } =
                &mut t.try_expr_mut(id).unwrap().kind
            {
                type_args.push(Type::Number);
            }
        }),
        not_plain
    );
    assert_eq!(
        defect_after(instance, &|t| {
            let set = t.try_expr(the_one(t, is_reference)).unwrap().ty.clone();
            let id = the_one(t, is_instance);
            t.try_expr_mut(id).unwrap().ty = set;
        }),
        not_plain
    );
}

#[test]
fn the_view_of_a_property_a_parameters_default_lacks_is_valid_and_each_defect_found() {
    // (INT-098, I-2786) `{ u, t = 0 }` of a `{ u: number }`: the value
    // viewed with one optional field more, with no check.
    let source = "function g({ q: { u, t = 0 } } = { q: { u: 2 } }): number { return u + t; }\nconst n = g();";
    let no_view = "a cast that is no view of a pattern's value";
    let view = |t: &TypedAst| {
        expression_ids(
            t,
            |e| matches!(&e.kind, TypedExprKind::Cast { target_ty: Type::Object { fields, .. }, .. } if fields.contains_key("t")),
        )[0]
    };
    // The object's own fields and the one, optional and of a type that
    // holds `undefined`: another field of another type, or gone, two more,
    // or none, is no such view.
    let object = |fields: &[(&str, Type, bool)]| Type::Object {
        fields: fields
            .iter()
            .map(|(name, ty, optional)| {
                let field = submilli_front_end::ObjectField {
                    ty: ty.clone(),
                    optional: *optional,
                    readonly: false,
                    method: false,
                };
                ((*name).to_string(), field)
            })
            .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    let maybe = || Type::union(vec![Type::Number, Type::Undefined]);
    let held = object(&[("u", Type::Number, false)]);
    let adds = |target: &Type| super::validate::adds_one_optional_field(&held, target);
    let own = ("u", Type::Number, false);
    assert!(adds(&object(&[own.clone(), ("t", maybe(), true)])));
    assert!(!adds(&object(&[own.clone(), ("t", maybe(), false)])));
    assert!(!adds(&object(&[own.clone(), ("t", Type::Number, true)])));
    assert!(!adds(&object(&[
        ("u", Type::String, false),
        ("t", maybe(), true)
    ])));
    assert!(!adds(&object(&[
        ("t", maybe(), true),
        ("w", maybe(), true)
    ])));
    assert!(!adds(&object(&[
        own.clone(),
        ("t", maybe(), true),
        ("w", maybe(), true)
    ])));
    assert!(!adds(&object(&[own])));
    assert!(!adds(&Type::Number));
    assert_eq!(
        defect_after(source, |t| {
            let id = view(t);
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(id).unwrap().kind {
                *check = Some(Box::new(Type::Number));
            }
        }),
        no_view
    );
}

#[test]
fn the_view_of_an_intersection_with_an_interface_callee_is_its_function_type_alone() {
    // (INT-098, I-2042) A callee of an `S & ((a: number) => string)`,
    // called through the interface's signature.
    let intersection = || {
        Type::intersection(vec![
            Type::InterfaceRef {
                package: submilli_front_end::Package::prelude(),
                name: "Date".to_string(),
                mangled: submilli_front_end::mangle::prelude("Date"),
                args: Vec::new(),
            },
            unary_function(Type::Number),
        ])
    };
    let signature = || unary_function(Type::String);
    // The view of a value of `ty`, called.
    let viewed = |target: Type, check: Option<Box<Type>>| {
        defect_of(|t| {
            let value = parameter_of(t, intersection());
            let callee = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: target.clone(),
                    check,
                },
                target,
            );
            let argument = expr(t, TypedExprKind::Number(1.0), Type::Number);
            expr(
                t,
                TypedExprKind::CallClosure {
                    callee,
                    receiver: None,
                    args: vec![argument],
                    type_args: Vec::new(),
                },
                Type::Number,
            )
        })
    };
    assert_eq!(viewed(signature(), None), "valid");
    assert_ne!(viewed(signature(), Some(Box::new(Type::Number))), "valid");
    assert_ne!(viewed(Type::Number, None), "valid");
}

/// The parts of the tree of a cast by members (`member_casts`): its `If`'s test,
/// and the statements that test a value where it holds and where it does not.
fn cast_by_members(t: &TypedAst) -> (ExprId, [StmtId; 2]) {
    let steps = statement_ids(t, |s| {
        matches!(
            s,
            TypedStmtKind::If {
                else_block: Some(_),
                ..
            }
        )
    })[0];
    match &t.try_stmt(steps).unwrap().kind {
        TypedStmtKind::If {
            condition,
            then_block,
            else_block: Some(else_block),
        } => (*condition, [*then_block, *else_block]),
        other => panic!("{other:?}"),
    }
}

/// The statements of the block `block`.
fn block_mut(t: &mut TypedAst, block: StmtId) -> &mut Vec<StmtId> {
    match &mut t.try_stmt_mut(block).unwrap().kind {
        TypedStmtKind::Block(stmts) => stmts,
        other => panic!("{other:?}"),
    }
}

/// Makes the test of the statement `position` of the block `block` one at the
/// type that the statement `other` of the block `of` tests.
fn test_as(t: &mut TypedAst, (block, position): (StmtId, usize), (of, other): (StmtId, usize)) {
    let mut test_of = |block: StmtId, position: usize| {
        let stmt = block_mut(t, block)[position];
        match t.try_stmt(stmt).unwrap().kind {
            TypedStmtKind::Expr(test) => test,
            ref other => panic!("{other:?}"),
        }
    };
    let (test, other) = (test_of(block, position), test_of(of, other));
    let ty = t.try_expr(other).unwrap().ty.clone();
    let test = t.try_expr_mut(test).unwrap();
    test.ty = ty.clone();
    if let TypedExprKind::Cast {
        target_ty, check, ..
    } = &mut test.kind
    {
        *target_ty = ty.clone();
        *check = Some(Box::new(ty));
    }
}

#[test]
fn a_cast_by_members_tests_each_member_and_the_whole_type() {
    // (`member_casts`, I-711.) The view of the held value is right for what
    // its steps test alone.
    let source = "function f<T, U>(t: unknown): { length: T; byteLength: U } { return t as { length: T; byteLength: U }; }";
    let (tree, externals) = lowered_tree(source);
    // (The views the two members are read off, and the result's.)
    assert_eq!(externals.member_casts.len(), 3);
    let (_, [members, _]) = cast_by_members(&tree);
    assert!(
        matches!(&tree.try_stmt(members).unwrap().kind, TypedStmtKind::Block(tests) if tests.len() == 3)
    );
    let not_a_view = "a cast that is no view of a value tested by its members";
    // A member's test left out; a member's and the whole type's at another
    // type.
    assert_eq!(
        defect_after(source, |t| {
            let (_, [members, _]) = cast_by_members(t);
            block_mut(t, members).pop();
        }),
        not_a_view
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, [members, _]) = cast_by_members(t);
            test_as(t, (members, 1), (members, 2));
        }),
        not_a_view
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, [members, whole]) = cast_by_members(t);
            test_as(t, (whole, 0), (members, 0));
        }),
        not_a_view
    );
    // No test of the whole type; a statement that is no test, and a test with
    // no check.
    let no_test = "a cast by members runs a statement that tests none";
    assert_eq!(
        defect_after(source, |t| {
            let (_, [_, whole]) = cast_by_members(t);
            block_mut(t, whole).clear();
        }),
        no_test
    );
    assert_eq!(
        defect_after(source, |t| {
            let (_, [members, _]) = cast_by_members(t);
            let test = block_mut(t, members)[0];
            t.try_stmt_mut(test).unwrap().kind = TypedStmtKind::Block(Vec::new());
        }),
        no_test
    );
    assert_eq!(
        defect_after(source, |t| {
            let unchecked = expression_ids(t, |e| {
                matches!(&e.kind, TypedExprKind::Cast { value, check: Some(_), .. }
                    if matches!(t.try_expr(*value).unwrap().kind, TypedExprKind::FieldAccess { .. }))
            })[0];
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(unchecked).unwrap().kind
            {
                *check = None;
            }
        }),
        no_test
    );
    // A test of what is no member of the held value.
    assert_eq!(
        defect_after(source, |t| {
            let read =
                expression_ids(t, |e| matches!(e.kind, TypedExprKind::FieldAccess { .. }))[0];
            t.try_expr_mut(read).unwrap().kind = TypedExprKind::Undefined;
        }),
        "a cast by members tests no member of its value"
    );
}

#[test]
fn a_cast_by_members_reads_the_values_it_tests_the_kind_of() {
    // (`member_casts`, I-711.) The members are read where the held value is of
    // one of the kinds that its test tells.
    let source =
        "function f<T>(t: unknown): { length: T; a?: T } { return t as { length: T; a?: T }; }";
    let untested = "a cast by members is of values it does not test";
    assert_eq!(
        defect_after(source, |t| {
            let (condition, _) = cast_by_members(t);
            t.try_expr_mut(condition).unwrap().kind = TypedExprKind::Boolean(true);
        }),
        untested
    );
    // An object, whose getter a read of its member may run.
    let tests = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(
                e.kind,
                TypedExprKind::TypeofTag {
                    tag: TypeofTagKind::String,
                    ..
                }
            )
        })[0]
    };
    let with_tag = |of: TypeofTagKind| {
        defect_after(source, |t| {
            let test = tests(t);
            if let TypedExprKind::TypeofTag { tag, .. } = &mut t.try_expr_mut(test).unwrap().kind {
                *tag = of;
            }
        })
    };
    assert_eq!(with_tag(TypeofTagKind::Object), untested);
    // A function, which may have the member that the first test leaves out.
    assert_eq!(
        with_tag(TypeofTagKind::Function),
        "a cast that is no view of a value tested by its members"
    );
    // The kind of another value.
    assert_eq!(
        defect_after(source, |t| {
            let test = tests(t);
            let TypedExprKind::TypeofTag { value, .. } = t.try_expr(test).unwrap().kind else {
                panic!("a test");
            };
            t.try_expr_mut(value).unwrap().kind = TypedExprKind::Undefined;
        }),
        untested
    );
}

#[test]
fn a_callees_view_at_the_passed_arguments_is_the_functions_own() {
    // (`passed_arguments`, I-2037.)
    let source = "function h(k: (a: string) => string): string { return k(\"x\"); } function f(g: (a: string, b?: number) => number): number { return g(\"x\"); }";
    let view = |t: &TypedAst| {
        expression_ids(t, |e| {
            matches!(e.kind, TypedExprKind::Cast { check: None, .. })
        })[0]
    };
    // With a check; of another result.
    assert_eq!(
        defect_after(source, |t| {
            let view = view(t);
            let checked = t.try_expr(view).unwrap().ty.clone();
            if let TypedExprKind::Cast { check, .. } = &mut t.try_expr_mut(view).unwrap().kind {
                *check = Some(Box::new(checked));
            }
        }),
        "a cast that is no view at a call's arguments"
    );
    assert_eq!(
        defect_after(source, |t| {
            let view = view(t);
            let node = t.try_expr_mut(view).unwrap();
            let TypedExprKind::Cast { target_ty, .. } = &mut node.kind else {
                panic!("a cast");
            };
            let Type::Function { ret, .. } = target_ty else {
                panic!("a function type");
            };
            **ret = Type::String;
            node.ty = target_ty.clone();
        }),
        "a cast that is no callee's view"
    );
}
