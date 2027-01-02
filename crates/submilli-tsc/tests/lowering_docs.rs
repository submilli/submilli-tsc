//! Documentation comments in scripts (INT-118, D-664): a script's
//! declaration or member with a documentation comment lowers with its
//! `doc`, the comment upstream's front end attaches to it (the last
//! `/** … */` before the token where the declaration begins, after
//! `export` the one before its next token first), parsed by the
//! contract's `parse_doc_comment`, on the tree's node of the declaration:
//! a function, a global, a local (the first name of a `let` or `const`
//! only), a class and its fields, methods, constructor and statics, an
//! interface and its members, an enum and its members, an alias. A node
//! that declares no name of the source has none; a nested function has
//! none, as upstream's front end writes it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::doc_comment::{DocComment, RawDoc, parse_doc_comment};
use submilli_front_end::typed_ast::{TypedInterfaceMember, TypedStmtKind, TypedTypeDecl};
use submilli_front_end::{Diagnostic, FileId, Severity, Span, TypedAst};

const FILE: FileId = FileId(3);

/// The typed AST of `source`, which must lower with no diagnostic.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes a method at each of `writes`
/// (row `method-slot-write`'s error, STC0078, O-192, PRF-024, D-949) and
/// must lower with no other diagnostic, as without it (D-235).
fn lowered_writing_methods(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_methods(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The doc upstream's parser gives the comment `comment`, the `nth`
/// (from 0) of its occurrences in `source`.
fn nth_doc(source: &str, comment: &str, nth: usize) -> DocComment {
    let (start, _) = source.match_indices(comment).nth(nth).expect("the comment");
    let start = u32::try_from(start).unwrap();
    let end = start + u32::try_from(comment.len()).unwrap();
    parse_doc_comment(&RawDoc {
        text: comment.to_string(),
        span: Span::new(FILE, start, end).unwrap(),
    })
    .unwrap()
}

/// [`nth_doc`] of the first occurrence.
fn doc(source: &str, comment: &str) -> DocComment {
    nth_doc(source, comment, 0)
}

fn function_doc(typed_ast: &TypedAst, name: &str) -> Option<DocComment> {
    typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .unwrap_or_else(|| panic!("no function `{name}`"))
        .doc
        .clone()
}

fn global_doc(typed_ast: &TypedAst, name: &str) -> Option<DocComment> {
    typed_ast
        .globals
        .iter()
        .find(|global| global.name.name == name)
        .unwrap_or_else(|| panic!("no global `{name}`"))
        .doc
        .clone()
}

/// The docs of the tree's locals (`Let` and `Const`), by name, in the
/// arena's order.
fn local_docs(typed_ast: &TypedAst) -> Vec<(String, Option<DocComment>)> {
    typed_ast
        .stmt_ids()
        .unwrap()
        .filter_map(|id| match &typed_ast.try_stmt(id).unwrap().kind {
            TypedStmtKind::Let { name, doc, .. } | TypedStmtKind::Const { name, doc, .. } => {
                Some((name.name.clone(), doc.clone()))
            }
            _ => None,
        })
        .collect()
}

/// The doc of the local `name`, which the tree declares once.
fn local_doc(typed_ast: &TypedAst, name: &str) -> Option<DocComment> {
    let docs: Vec<_> = local_docs(typed_ast)
        .into_iter()
        .filter(|(local, _)| local == name)
        .collect();
    assert_eq!(docs.len(), 1, "the locals `{name}`: {docs:#?}");
    docs[0].1.clone()
}

fn type_decl<'t>(typed_ast: &'t TypedAst, name: &str) -> &'t TypedTypeDecl {
    typed_ast
        .types
        .iter()
        .find(|declaration| {
            let declared = match declaration {
                TypedTypeDecl::Interface(it) => &it.name,
                TypedTypeDecl::Class(it) => &it.name,
                TypedTypeDecl::NumberEnum(it) => &it.name,
                TypedTypeDecl::StringEnum(it) => &it.name,
                TypedTypeDecl::Alias(it) => &it.name,
            };
            declared.name == name
        })
        .unwrap_or_else(|| panic!("no type `{name}`"))
}

#[test]
fn a_function_lowers_with_its_doc_and_tags() {
    let comment = "/**\n * Adds one.\n *\n * @param x The value.\n * @returns The value and one.\n * @throws Never.\n * @deprecated Use `+`.\n * @example inc(1)\n * @custom A tag.\n */";
    let source = format!(
        "{comment}\nfunction inc(x: number): number {{\n  return x + 1;\n}}\nfunction main(): number {{\n  return inc(1);\n}}\n"
    );
    let typed_ast = lowered(&source);
    let got = function_doc(&typed_ast, "inc").expect("a doc");
    assert_eq!(got, doc(&source, comment));
    // What upstream's parser reads of it.
    assert_eq!(got.summary, "Adds one.");
    assert_eq!(got.params.len(), 1);
    assert_eq!(got.params[0].name, "x");
    assert_eq!(
        got.returns.as_ref().map(|it| it.description.as_str()),
        Some("The value and one.")
    );
    assert_eq!(got.throws.len(), 1);
    assert!(got.deprecated.is_some());
    assert_eq!(got.examples.len(), 1);
    assert_eq!(got.unknown_tags.len(), 1);
    assert_eq!(
        got.span,
        Span::new(FILE, 0, u32::try_from(comment.len()).unwrap()).unwrap()
    );
    // `main` has none.
    assert_eq!(function_doc(&typed_ast, "main"), None);
}

#[test]
fn the_last_doc_before_the_declaration_is_its_doc() {
    for (source, comment) in [
        // The last of two.
        (
            "/** One. */\n/** Two. */\nfunction f(): void {}\n",
            Some("/** Two. */"),
        ),
        // Past a line comment and a block comment.
        (
            "/** One. */\n// a line\nfunction f(): void {}\n",
            Some("/** One. */"),
        ),
        (
            "/** One. */ /* a block */\nfunction f(): void {}\n",
            Some("/** One. */"),
        ),
        // `/***/` is one, of no text.
        ("/***/\nfunction f(): void {}\n", Some("/***/")),
        // `/**/` is none, nor a `/**` in another comment.
        ("/**/\nfunction f(): void {}\n", None),
        ("/* not /** a doc */\nfunction f(): void {}\n", None),
        ("// see /** here\nfunction f(): void {}\n", None),
        // A doc after the declaration's start is none of it.
        ("function /** In. */ f(): void {}\n", None),
        ("function f(/** A. */ a: number): void {}\n", None),
        // A doc before another statement is the next declaration's
        // only past no token.
        ("/** Of a statement. */\nf;\nfunction f(): void {}\n", None),
    ] {
        let source = format!("{source}function main(): void {{\n  f;\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(
            function_doc(&typed_ast, "f"),
            comment.map(|comment| doc(&source, comment)),
            "{source}"
        );
    }
}

#[test]
fn a_doc_after_a_mark_a_hashbang_or_a_line_break_is_a_doc() {
    // The pin's trivia holds a byte-order mark and a hashbang.
    for prefix in ["\u{FEFF}", "#!/usr/bin/env node\n", "#!/x\r\n"] {
        let source =
            format!("{prefix}/** The answer. */\nfunction main(): number {{\n  return 42;\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(
            function_doc(&typed_ast, "main"),
            Some(doc(&source, "/** The answer. */")),
            "{prefix:?}"
        );
    }
    for line_break in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
        let source =
            format!("// c{line_break}/** d */\nfunction main(): number {{\n  return 1;\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(
            function_doc(&typed_ast, "main"),
            Some(doc(&source, "/** d */")),
            "{line_break:?}"
        );
    }
    // A hashbang's text is no doc, nor a line comment.
    let typed_ast = lowered("#!/** x */\nfunction main(): number {\n  return 1;\n}\n");
    assert_eq!(function_doc(&typed_ast, "main"), None);
    let typed_ast = lowered("#!/usr/bin/env node\n// A line.\nconst x = 1;\n");
    assert_eq!(global_doc(&typed_ast, "x"), None);
    let source = "#!/usr/bin/env node\n/** The count. */\nconst x = 1;\n";
    let typed_ast = lowered(source);
    assert_eq!(
        global_doc(&typed_ast, "x"),
        Some(doc(source, "/** The count. */"))
    );
}

#[test]
fn a_doc_has_the_callers_offsets_and_text() {
    // U+FDD0, which the program's text writes twice, before and in the
    // doc: the span and the text are the caller's.
    let comment = "/** A \u{FDD0} b. */";
    let source = format!(
        "const s = \"\u{FDD0}\";\n{comment}\nfunction main(): string {{\n  return s;\n}}\n"
    );
    let typed_ast = lowered(&source);
    let got = function_doc(&typed_ast, "main");
    assert_eq!(got, Some(doc(&source, comment)));
    assert_eq!(got.unwrap().summary, "A \u{FDD0} b.");
}

#[test]
fn a_declaration_after_export_takes_its_keywords_doc_or_else_exports() {
    for (source, comment) in [
        (
            "/** Before. */\nexport function f(): void {}\n",
            Some("/** Before. */"),
        ),
        (
            "export /** After. */ function f(): void {}\n",
            Some("/** After. */"),
        ),
        (
            "/** Before. */\nexport /** After. */ function f(): void {}\n",
            Some("/** After. */"),
        ),
        ("export function f(): void {}\n", None),
    ] {
        let source = format!("{source}function main(): void {{\n  f();\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(
            function_doc(&typed_ast, "f"),
            comment.map(|comment| doc(&source, comment)),
            "{source}"
        );
    }
    let source = "/** Before. */\nexport const a = 1;\nexport /** After. */ const b = 2;\n/** I. */\nexport interface I {\n  x: number;\n}\nexport /** C. */ class C {}\nfunction main(): number {\n  return a + b;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        global_doc(&typed_ast, "a"),
        Some(doc(source, "/** Before. */"))
    );
    assert_eq!(
        global_doc(&typed_ast, "b"),
        Some(doc(source, "/** After. */"))
    );
    let TypedTypeDecl::Interface(interface) = type_decl(&typed_ast, "I") else {
        panic!("an interface");
    };
    assert_eq!(interface.doc, Some(doc(source, "/** I. */")));
    let TypedTypeDecl::Class(class) = type_decl(&typed_ast, "C") else {
        panic!("a class");
    };
    assert_eq!(class.doc, Some(doc(source, "/** C. */")));
}

#[test]
fn a_global_statement_gives_its_doc_to_its_first_name() {
    let source = "/** Two. */\nconst a = 1, b = 2;\n/** Let. */\nlet c = 3;\nlet d = 4;\nfunction main(): number {\n  return a + b + c + d;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        global_doc(&typed_ast, "a"),
        Some(doc(source, "/** Two. */"))
    );
    assert_eq!(global_doc(&typed_ast, "b"), None);
    assert_eq!(
        global_doc(&typed_ast, "c"),
        Some(doc(source, "/** Let. */"))
    );
    assert_eq!(global_doc(&typed_ast, "d"), None);
    // Of a pattern, its first name (not its temporary); a hole and an
    // empty pattern bind none.
    let source = "const o = { p: { q: 1 }, r: 2 };\nconst t: [number, number, number] = [1, 2, 3];\n/** O. */\nconst { p: { q }, r } = o;\n/** T. */\nconst [, u, w] = t;\n/** E. */\nconst [[], z] = [[], 5];\nfunction main(): number {\n  return q + r + u + w + z;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(global_doc(&typed_ast, "q"), Some(doc(source, "/** O. */")));
    assert_eq!(global_doc(&typed_ast, "r"), None);
    assert_eq!(global_doc(&typed_ast, "u"), Some(doc(source, "/** T. */")));
    assert_eq!(global_doc(&typed_ast, "w"), None);
    assert_eq!(global_doc(&typed_ast, "z"), Some(doc(source, "/** E. */")));
    // A temporary has none.
    assert!(
        typed_ast
            .globals
            .iter()
            .filter(|global| global.name.name.starts_with('#'))
            .all(|global| global.doc.is_none())
    );
    assert!(
        typed_ast
            .globals
            .iter()
            .any(|global| global.name.name.starts_with('#'))
    );
    // Of a later declarator's pattern, none.
    let source = "/** X. */\nconst x = 1, { y } = { y: 2 };\nfunction main(): number {\n  return x + y;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(global_doc(&typed_ast, "x"), Some(doc(source, "/** X. */")));
    assert_eq!(global_doc(&typed_ast, "y"), None);
}

#[test]
fn a_local_statement_gives_its_doc_to_its_first_name() {
    let source = "function main(): number {\n  /** Two. */\n  const a = 1, b = 2;\n  /** Let. */\n  let c = 3;\n  /** P. */\n  const { d, e } = { d: 4, e: 5 };\n  /** Q. */\n  let [, f] = [6, 7];\n  const g = (): number => 8;\n  for (/** H. */ let h = 0; h < 1; h++) {}\n  return a + b + c + d + e + f + g();\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(local_doc(&typed_ast, "a"), Some(doc(source, "/** Two. */")));
    assert_eq!(local_doc(&typed_ast, "b"), None);
    assert_eq!(local_doc(&typed_ast, "c"), Some(doc(source, "/** Let. */")));
    assert_eq!(local_doc(&typed_ast, "d"), Some(doc(source, "/** P. */")));
    assert_eq!(local_doc(&typed_ast, "e"), None);
    assert_eq!(local_doc(&typed_ast, "f"), Some(doc(source, "/** Q. */")));
    assert_eq!(local_doc(&typed_ast, "g"), None);
    // A `for` head's first name, the doc before its `let` (upstream's
    // `parse_for`).
    assert_eq!(local_doc(&typed_ast, "h"), Some(doc(source, "/** H. */")));
    // A temporary has none.
    assert!(
        local_docs(&typed_ast)
            .iter()
            .filter(|(name, _)| name.starts_with('#'))
            .all(|(_, doc)| doc.is_none())
    );
}

#[test]
fn a_binding_of_no_statement_has_no_doc() {
    // A later declarator of a `for` head, a `for…of` and a `for…in`
    // head (upstream's parser takes no doc there), a destructured
    // parameter's names and a `catch` clause's: none; the function's and
    // the arrow's global keep theirs.
    let source = "/** F. */\nfunction f({ a }: { a: number }, [b]: number[]): number {\n  return a + b;\n}\n/** G. */\nconst g = ({ c }: { c: number }): number => c;\nfunction main(): number {\n  let n = 0;\n  for (/** I. */ let i = 0, j = 1; i < j; i++) {\n    n += i;\n  }\n  for (/** K. */ const k of [1]) {\n    n += k;\n  }\n  for (/** L. */ const l in { x: 1 }) {\n    n += l.length;\n  }\n  try {\n    n += 1;\n  } catch (/** M. */ e) {\n    n += 1;\n  }\n  return n + f({ a: 1 }, [2]) + g({ c: 3 });\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        function_doc(&typed_ast, "f"),
        Some(doc(source, "/** F. */"))
    );
    assert_eq!(global_doc(&typed_ast, "g"), Some(doc(source, "/** G. */")));
    assert_eq!(local_doc(&typed_ast, "i"), Some(doc(source, "/** I. */")));
    for name in ["a", "b", "c", "j"] {
        assert_eq!(local_doc(&typed_ast, name), None, "{name}");
    }
    // (A `for…of`'s, a `for…in`'s and a `catch` clause's binding is a
    // field of its statement, of no `doc` in the contract.)
}

#[test]
fn a_name_a_closure_reads_ahead_or_a_case_block_declares_has_its_doc() {
    // A refused statement whose name a closure read before it: the name
    // is declared all the same, holding a placeholder (`closures`), a
    // global or a local.
    let source = "const g = (): number => e;\n/** Two. */\nconst e = ({ get v(): number { return 1; } }).v;\nfunction main(): number {\n  const h = (): number => d;\n  /** One. */\n  const d = ({ get v(): number { return 1; } }).v;\n  return h() + g();\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|it| it.message.as_str()).collect();
    assert_eq!(
        messages,
        ["this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet"; 2]
    );
    assert_eq!(
        global_doc(&typed_ast, "e"),
        Some(doc(source, "/** Two. */"))
    );
    assert_eq!(local_doc(&typed_ast, "d"), Some(doc(source, "/** One. */")));
    // Declared around its `switch`, then written (`guarded`).
    let source = "function f(n: number): number {\n  switch (n) {\n    case 1:\n      /** K. */\n      let k = 2;\n      return k;\n    case 2:\n      k = 3;\n      return 0;\n  }\n  return 1;\n}\nfunction main(): number {\n  return f(1);\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(local_doc(&typed_ast, "k"), Some(doc(source, "/** K. */")));
    let writes = typed_ast
        .stmt_ids()
        .unwrap()
        .filter(|id| {
            matches!(&typed_ast.try_stmt(*id).unwrap().kind,
                TypedStmtKind::AssignLocal { ident, .. } if ident.name == "k")
        })
        .count();
    assert_eq!(writes, 2);
}

#[test]
fn a_nested_function_lowers_with_no_doc_as_upstream_writes_it() {
    let source = "function main(): number {\n  /** Adds one. */\n  function inc(x: number): number {\n    return x + 1;\n  }\n  const h = /** d */ (): number => 1;\n  return inc(1) + h();\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(local_doc(&typed_ast, "inc"), None);
    assert_eq!(local_doc(&typed_ast, "h"), None);
    // Of a closure's body too.
    lowered(
        "function main(): number {\n  const k = (x: number): number => {\n    /** Doc. */\n    function d(): number {\n      return 1;\n    }\n    return x + d();\n  };\n  return k(1);\n}\n",
    );
}

#[test]
fn a_class_and_its_members_lower_with_their_docs() {
    let source = "/** The class. */\nclass C {\n  /** The x. */\n  x = 1;\n  /** The y. */\n  y?: number;\n  /** The m. */\n  m?(): number;\n  /** The constructor. */\n  constructor(/** P. */ public p: number) {}\n  /** The method. */\n  get2(): number {\n    return 2;\n  }\n  static /** Not this. */ n(): number {\n    return 3;\n  }\n  /** The getter. */\n  get g(): number {\n    return 4;\n  }\n  /** The static. */\n  static s = 5;\n  /** The static method. */\n  static t(): number {\n    return 6;\n  }\n  /** The static signature. */\n  static u?(): number;\n}\nfunction main(): number {\n  const c = new C(1);\n  return c.x + c.get2() + C.n() + c.g + C.s + C.t();\n}\n";
    let typed_ast = lowered(source);
    let TypedTypeDecl::Class(class) = type_decl(&typed_ast, "C") else {
        panic!("a class");
    };
    assert_eq!(class.doc, Some(doc(source, "/** The class. */")));
    let field = |name: &str| {
        class
            .fields
            .iter()
            .find(|field| field.name.name == name)
            .unwrap_or_else(|| panic!("no field `{name}`"))
            .doc
            .clone()
    };
    assert_eq!(field("x"), Some(doc(source, "/** The x. */")));
    assert_eq!(field("y"), Some(doc(source, "/** The y. */")));
    assert_eq!(field("m"), Some(doc(source, "/** The m. */")));
    // A parameter property has none.
    assert_eq!(field("p"), None);
    assert_eq!(
        class.constructor.as_ref().unwrap().doc.as_deref().cloned(),
        Some(doc(source, "/** The constructor. */"))
    );
    assert_eq!(class.methods.len(), 1);
    assert_eq!(
        class.methods[0].doc,
        Some(doc(source, "/** The method. */"))
    );
    // A static method's function, and a static field's global; a doc
    // past a modifier is none.
    assert_eq!(function_doc(&typed_ast, "C.n"), None);
    assert_eq!(
        function_doc(&typed_ast, "C.t"),
        Some(doc(source, "/** The static method. */"))
    );
    assert_eq!(
        global_doc(&typed_ast, "C.s"),
        Some(doc(source, "/** The static. */"))
    );
    assert_eq!(
        global_doc(&typed_ast, "C.u"),
        Some(doc(source, "/** The static signature. */"))
    );
    // An accessor's half has no `doc` in the contract.
    assert_eq!(class.accessors.len(), 1);
}

#[test]
fn a_static_method_a_write_names_keeps_its_doc_on_its_function() {
    let source = "class C {\n  /** The method. */\n  static m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  C.m = (): number => 2;\n  return C.m();\n}\n";
    let typed_ast = lowered_writing_methods(source, &["C.m"]);
    assert_eq!(
        function_doc(&typed_ast, "C.m"),
        Some(doc(source, "/** The method. */"))
    );
    // Its field, holding the function, has none.
    assert_eq!(global_doc(&typed_ast, "C.m"), None);
}

#[test]
fn a_static_copy_has_no_doc() {
    // A static that reads `this`, copied to the subclass (`static_copies`).
    let source = "class A {\n  static k = 1;\n  /** Reads this. */\n  static m(): number {\n    return this.k;\n  }\n}\nclass B extends A {\n  static k = 2;\n}\nfunction main(): number {\n  return A.m() + B.m();\n}\n";
    let typed_ast = lowered(source);
    let documented: Vec<_> = typed_ast
        .functions
        .iter()
        .filter(|function| function.doc.is_some())
        .map(|function| function.mangled_name.to_string())
        .collect();
    assert_eq!(documented, ["main#A#static#m"]);
    assert!(
        typed_ast
            .functions
            .iter()
            .any(|function| function.mangled_name.to_string() == "main#B#static#m#<copy>")
    );
}

#[test]
fn an_interface_and_its_members_lower_with_their_docs() {
    let source = "/** The interface. */\ninterface I {\n  /** The x. */\n  x: number;\n  y: number;\n  /** The method. */\n  m(a: number): number;\n  /** The call. */\n  (a: number): number;\n}\n/** Not this one. */\ninterface J {\n  z: number;\n}\nfunction f(i: I, j: J): number {\n  return i.x + i.y + i.m(1) + i(2) + j.z;\n}\nfunction main(): number {\n  return 0;\n}\n";
    // Beside O-46's error at `I`, an interface of a call signature and
    // fields (PRF-013): the profile's rules only add diagnostics.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        ["Interfaces with a call signature and fields are excluded from this language profile."],
        "{diagnostics:#?}"
    );
    let TypedTypeDecl::Interface(interface) = type_decl(&typed_ast, "I") else {
        panic!("an interface");
    };
    assert_eq!(interface.doc, Some(doc(source, "/** The interface. */")));
    let docs: Vec<_> = interface
        .members
        .iter()
        .map(|member| match member {
            TypedInterfaceMember::Method { doc, .. }
            | TypedInterfaceMember::CallSignature { doc, .. }
            | TypedInterfaceMember::ConstructSignature { doc, .. }
            | TypedInterfaceMember::Property { doc, .. } => doc.clone(),
        })
        .collect();
    assert_eq!(
        docs,
        [
            Some(doc(source, "/** The x. */")),
            None,
            Some(doc(source, "/** The method. */")),
            Some(doc(source, "/** The call. */")),
        ]
    );
}

#[test]
fn a_merged_declaration_takes_the_first_doc_of_its_parts() {
    let source = "interface Q {\n  /** A. */\n  a: number;\n}\n/** More. */\ninterface Q {\n  b: number;\n}\n/** Last. */\ninterface Q {\n  c: number;\n}\nenum E {\n  A = 1,\n}\n/** The rest. */\nenum E {\n  /** B. */\n  B = 2,\n}\nfunction f(q: Q): number {\n  return q.a + q.b + q.c + E.A + E.B;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let TypedTypeDecl::Interface(interface) = type_decl(&typed_ast, "Q") else {
        panic!("an interface");
    };
    assert_eq!(interface.doc, Some(doc(source, "/** More. */")));
    let TypedTypeDecl::NumberEnum(enumeration) = type_decl(&typed_ast, "E") else {
        panic!("a number enum");
    };
    assert_eq!(enumeration.doc, Some(doc(source, "/** The rest. */")));
    let members: Vec<_> = enumeration
        .members
        .iter()
        .map(|member| member.doc.clone())
        .collect();
    assert_eq!(members, [None, Some(doc(source, "/** B. */"))]);
}

#[test]
fn an_enum_and_an_alias_lower_with_their_docs() {
    let source = "/** Colors. */\nenum Color {\n  /** Red. */\n  Red = \"red\",\n  Blue = \"blue\",\n}\n/** Sizes. */\nconst enum Size {\n  Small,\n  /** Large. */\n  Large,\n}\n/** An id. */\ntype Id = number;\nfunction main(): number {\n  const id: Id = Size.Large;\n  return Color.Red === \"red\" ? id : 0;\n}\n";
    let typed_ast = lowered(source);
    let TypedTypeDecl::StringEnum(color) = type_decl(&typed_ast, "Color") else {
        panic!("a string enum");
    };
    assert_eq!(color.doc, Some(doc(source, "/** Colors. */")));
    let members: Vec<_> = color
        .members
        .iter()
        .map(|member| member.doc.clone())
        .collect();
    assert_eq!(members, [Some(doc(source, "/** Red. */")), None]);
    let TypedTypeDecl::NumberEnum(size) = type_decl(&typed_ast, "Size") else {
        panic!("a number enum");
    };
    assert_eq!(size.doc, Some(doc(source, "/** Sizes. */")));
    let members: Vec<_> = size
        .members
        .iter()
        .map(|member| member.doc.clone())
        .collect();
    assert_eq!(members, [None, Some(doc(source, "/** Large. */"))]);
    let TypedTypeDecl::Alias(alias) = type_decl(&typed_ast, "Id") else {
        panic!("an alias");
    };
    assert_eq!(alias.doc, Some(doc(source, "/** An id. */")));
}

#[test]
fn a_doc_before_no_declaration_lowers_with_none() {
    let source = "/** Of an `if`. */\nif (Math.random() > 2) {\n}\nfunction main(): number {\n  /** Of a return. */\n  return [/** e */ 1].length + { /** k */ k: 1 }.k;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(function_doc(&typed_ast, "main"), None);
}

#[test]
fn a_documented_declaration_of_a_program_with_errors_lowers_with_the_checkers_errors() {
    // INT-026: the tree with the checker's error, and none of the
    // lowering's own.
    let source = "/** The count. */\nconst x: number = \"no\";\n/** The answer. */\nfunction main(): number {\n  return x;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let errors: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{diagnostics:#?}");
    assert!(
        errors[0].message.contains("not assignable"),
        "{diagnostics:#?}"
    );
    assert_eq!(
        function_doc(&typed_ast, "main"),
        Some(doc(source, "/** The answer. */"))
    );
}

#[test]
fn docs_of_many_declarations_lower_in_linear_time() {
    // Each declaration's trivia is read once (4,000 docs, one of 200 KB),
    // and a documented pattern of more than a thousand names lowers. (The search
    // of a pattern's first name, once per declarator, costs what the
    // pattern's own check and lowering cost, which grow with the square
    // of its width at the base, I-555: no bound here tells it apart.)
    const PATTERN: usize = 1_500;
    let mut source = String::new();
    for index in 0..4_000 {
        write!(source, "/** The {index}. */\nconst c{index} = {index};\n").unwrap();
    }
    source.push_str("/** Many. */\nconst [");
    for _ in 0..PATTERN {
        source.push_str("[], ");
    }
    for index in 0..PATTERN {
        write!(source, "p{index}, ").unwrap();
    }
    source.push_str("] = [");
    for _ in 0..PATTERN {
        source.push_str("[], ");
    }
    for index in 0..PATTERN {
        write!(source, "{index}, ").unwrap();
    }
    source.push_str("];\n");
    let long = "x".repeat(200_000);
    write!(
        source,
        "/** {long} */\nfunction main(): number {{\n  return c1 + p1;\n}}\n"
    )
    .unwrap();
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert_eq!(
        global_doc(&typed_ast, "c3999").unwrap().summary,
        "The 3999."
    );
    assert_eq!(global_doc(&typed_ast, "p0").unwrap().summary, "Many.");
    assert_eq!(global_doc(&typed_ast, "p1"), None);
    assert_eq!(
        function_doc(&typed_ast, "main").unwrap().summary.len(),
        200_000
    );
    assert!(elapsed.as_secs() < 30, "{elapsed:?}");
}

#[test]
fn the_docs_are_the_same_in_any_order_of_the_declarations() {
    // The doc is read off each declaration's own trivia: declaring the
    // function, the class, the interface, the global and the enum in any
    // order (each used before or after its declaration) gives each the
    // same doc.
    let parts = [
        "/** The function. */\nfunction f(): number {\n  return new C().x + g + E.A;\n}\n",
        "/** The class. */\nclass C {\n  /** The x. */\n  x = 1;\n}\n",
        "/** The interface. */\ninterface I {\n  /** The a. */\n  a: number;\n}\n",
        "/** The global. */\nconst g = 2;\n",
        "/** The enum. */\nenum E {\n  /** The A. */\n  A,\n}\n",
    ];
    let main = "function main(): number {\n  const i: I = { a: 1 };\n  return f() + i.a;\n}\n";
    // Every rotation of the parts, and each reversed.
    for rotation in 0..parts.len() {
        for reversed in [false, true] {
            let mut order: Vec<&str> = parts.to_vec();
            order.rotate_left(rotation);
            if reversed {
                order.reverse();
            }
            let source = format!("{}{main}", order.concat());
            let typed_ast = lowered(&source);
            assert_eq!(
                function_doc(&typed_ast, "f"),
                Some(doc(&source, "/** The function. */"))
            );
            assert_eq!(
                global_doc(&typed_ast, "g"),
                Some(doc(&source, "/** The global. */"))
            );
            let TypedTypeDecl::Class(class) = type_decl(&typed_ast, "C") else {
                panic!("a class");
            };
            assert_eq!(class.doc, Some(doc(&source, "/** The class. */")));
            assert_eq!(class.fields[0].doc, Some(doc(&source, "/** The x. */")));
            let TypedTypeDecl::Interface(interface) = type_decl(&typed_ast, "I") else {
                panic!("an interface");
            };
            assert_eq!(interface.doc, Some(doc(&source, "/** The interface. */")));
            let TypedInterfaceMember::Property { doc: member, .. } = &interface.members[0] else {
                panic!("a property");
            };
            assert_eq!(*member, Some(doc(&source, "/** The a. */")));
            let TypedTypeDecl::NumberEnum(declaration) = type_decl(&typed_ast, "E") else {
                panic!("an enum");
            };
            assert_eq!(declaration.doc, Some(doc(&source, "/** The enum. */")));
            assert_eq!(
                declaration.members[0].doc,
                Some(doc(&source, "/** The A. */"))
            );
        }
    }
}
