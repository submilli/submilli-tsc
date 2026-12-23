//! A script's module forms and merged declarations through the API
//! (INT-025, D-447): `export` on a declaration and its entries in the
//! tree's `exports`, `export { … }` of the script's own names, re-exports
//! and side-effect imports as dependency edges, `export default` as the
//! operator's rejection (O-74), the reads of an exported name (I-197);
//! repeated interfaces merged into one declaration (O-73) and a class
//! merged with an interface as the operator's rejection. The parity crate
//! runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{ExportKind, TypedInterfaceMember, TypedTypeDecl};
use submilli_front_end::{Diagnostic, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, which must not lower.
fn refused(source: &str) -> Vec<Diagnostic> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(!diagnostics.is_empty(), "{source}");
    diagnostics
}

/// The messages of `diagnostics`.
fn messages(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

/// The warning of STC0022 at a `// @ts-ignore`, which hides no error in
/// `submilli` mode (row `suppression-directives`, PRF-002).
const IGNORE_WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// The STC0025 message of `construct`.
fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The tree's export entries: public name, target and kind.
fn entries(typed_ast: &TypedAst) -> Vec<(String, String, ExportKind)> {
    typed_ast
        .exports
        .iter()
        .map(|entry| {
            (
                entry.public_name.as_str().to_string(),
                entry.target.as_str().to_string(),
                entry.kind,
            )
        })
        .collect()
}

/// An entry whose public name is its target.
fn own(name: &str, kind: ExportKind) -> (String, String, ExportKind) {
    let mangled = format!("main#{name}");
    (mangled.clone(), mangled, kind)
}

// ---------------------------------------------------------------------
// `export` on a declaration
// ---------------------------------------------------------------------

#[test]
fn each_exported_declaration_has_its_entry_at_its_export_keyword() {
    let source = "export function f(): number {\n  return 1;\n}\nexport const x = 2;\nexport let y = 3;\nexport const [a, , b] = [4, 5, 6];\nexport const { c, d: [e] } = { c: 7, d: [8] };\nexport interface I {\n  v: number;\n}\nexport type T = number;\nexport enum E {\n  A,\n}\nexport const enum K {\n  B = 1,\n}\nfunction main(): number {\n  return f() + x + y + a + b + c + e;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        entries(&typed_ast),
        [
            own("f", ExportKind::Function),
            own("x", ExportKind::Global),
            own("y", ExportKind::Global),
            own("a", ExportKind::Global),
            own("b", ExportKind::Global),
            own("c", ExportKind::Global),
            own("e", ExportKind::Global),
            own("I", ExportKind::Type),
            own("T", ExportKind::Type),
            own("E", ExportKind::Type),
            own("K", ExportKind::Type),
        ]
    );
    // Each entry is at its statement's `export` keyword.
    for entry in &typed_ast.exports {
        let text = source
            .get(entry.span.start as usize..entry.span.end as usize)
            .unwrap();
        assert_eq!(text, "export");
    }
    // An unexported declaration has none, and a script that exports
    // nothing has no entry.
    assert!(
        lowered("function main(): number {\n  return 1;\n}\n")
            .exports
            .is_empty()
    );
}

#[test]
fn an_exported_class_s_public_statics_have_entries_before_its_own() {
    let source = "export class C {\n  static s = 1;\n  private static p = 2;\n  static m(): number {\n    return C.s + C.p;\n  }\n  private static q(): number {\n    return 3;\n  }\n  static get g(): number {\n    return 4;\n  }\n  v = 5;\n}\nfunction main(): number {\n  return C.m() + C.g + new C().v;\n}\n";
    let typed_ast = lowered(source);
    let names: Vec<(String, ExportKind)> = entries(&typed_ast)
        .into_iter()
        .map(|(public, target, kind)| {
            assert_eq!(public, target);
            (public, kind)
        })
        .collect();
    assert_eq!(
        names.last(),
        Some(&("main#C".to_string(), ExportKind::Type))
    );
    // The public static method and field; not the private ones.
    assert!(names.contains(&("main#C#static#m".to_string(), ExportKind::Function)));
    assert!(names.contains(&("main#C#static#s".to_string(), ExportKind::Global)));
    assert!(
        !names
            .iter()
            .any(|(name, _)| name.ends_with("#p") || name.ends_with("#q"))
    );
    // Each function entry names a function of the tree.
    for (name, kind) in &names {
        if *kind == ExportKind::Function {
            assert!(
                typed_ast
                    .functions
                    .iter()
                    .any(|function| function.mangled_name.as_str() == name),
                "{name}"
            );
        }
    }
}

#[test]
fn a_read_of_an_exported_name_is_a_read_of_its_declaration() {
    // I-197: the read resolves to the local symbol of the export.
    for source in [
        "export const x = 1;\nfunction main(): number {\n  return x;\n}\n",
        "export let x = 1;\nfunction main(): number {\n  x = x + 1;\n  return x;\n}\n",
        "export function f(): number {\n  return 2;\n}\nfunction main(): number {\n  const g = f;\n  return f() + g();\n}\n",
        "export let x: number | string = 1;\nfunction main(): number {\n  x = 3;\n  return typeof x === \"number\" ? x : 0;\n}\n",
        "export const x = 1;\nfunction main(): number {\n  const h = (): number => x;\n  return h();\n}\n",
        "export enum E {\n  A = 3,\n}\nfunction main(): number {\n  return E.A;\n}\n",
        "export class C {\n  v = 4;\n}\nfunction main(): number {\n  return new C().v;\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn a_refused_exported_declaration_has_no_entry_and_no_second_error() {
    let source = "export const s = ({ get v() { return \"a\"; } }).v;\nfunction main(): string {\n  return s;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(messages(&diagnostics), [not_lowered("a `GetAccessor`")]);
    assert!(typed_ast.exports.is_empty());
}

// ---------------------------------------------------------------------
// `export { … }` of the script's own names
// ---------------------------------------------------------------------

#[test]
fn an_export_list_gives_a_value_its_public_name_and_a_type_its_own() {
    let source = "function g(): number {\n  return 1;\n}\nconst x = 2;\ninterface I {\n  v: number;\n}\nclass C {\n  static m(): number {\n    return 3;\n  }\n}\nexport { g, g as h, x as \"y z\", I as J, C };\nfunction main(): number {\n  return g() + x + C.m();\n}\n";
    assert_eq!(
        entries(&lowered(source)),
        [
            own("g", ExportKind::Function),
            (
                "main#h".to_string(),
                "main#g".to_string(),
                ExportKind::Function
            ),
            (
                "main#y z".to_string(),
                "main#x".to_string(),
                ExportKind::Global
            ),
            own("I", ExportKind::Type),
            own("C#static#m", ExportKind::Function),
            own("C", ExportKind::Type),
        ]
    );
}

#[test]
fn a_name_exported_twice_has_one_entry_a_name_and_namespace() {
    // A value and a type of one name are two entries.
    let source = "function f(): number {\n  return 1;\n}\ninterface f {\n  v: number;\n}\nexport { f };\nfunction main(): number {\n  return f();\n}\n";
    assert_eq!(
        entries(&lowered(source)),
        [own("f", ExportKind::Function), own("f", ExportKind::Type)]
    );
    // A name its declaration exports and a specifier exports again is one
    // entry of each namespace (the pin's TS2323 for the value, which a
    // suppression directive hides).
    let source = "export function f(): number {\n  return 1;\n}\n// @ts-ignore\nexport { f };\nfunction main(): number {\n  return f();\n}\n";
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(entries(&typed_ast), [own("f", ExportKind::Function)]);
    // `export type { … }` exports what the name names.
    let source = "interface I {\n  v: number;\n}\nexport type { I };\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(entries(&lowered(source)), [own("I", ExportKind::Type)]);
}

// ---------------------------------------------------------------------
// Re-exports and side-effect imports
// ---------------------------------------------------------------------

#[test]
fn a_re_export_or_a_side_effect_import_loads_the_package() {
    for statement in [
        "import \"submilli:url\";",
        "export * from \"submilli:url\";",
        "export * as u from \"submilli:url\";",
        "export { decodeQuery } from \"submilli:url\";",
        "export { decodeQuery as dq } from \"submilli:url\";",
    ] {
        let source = format!("{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(
            typed_ast.imported_packages.iter().collect::<Vec<_>>(),
            ["submilli:url"],
            "{statement}"
        );
        // A package's names are no entries of the script's.
        assert!(typed_ast.exports.is_empty(), "{statement}");
    }
}

#[test]
fn a_re_export_of_a_relative_module_is_the_pins_error_as_its_import_is() {
    // The pin reports the module it cannot find (TS2307, TS2882 for a
    // side-effect import), which a suppression directive does not hide; it
    // covers the refusal.
    for statement in [
        "export * from \"./other\";",
        "export { a } from \"./other\";",
        "import \"./other\";",
        "export type { a } from \"./other\";",
        "import type { a } from \"./other\";",
    ] {
        let source =
            format!("// @ts-ignore\n{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        let error = if statement.starts_with("import \"") {
            "Cannot find module or type declarations for side-effect import of './other'."
        } else {
            "Cannot find module './other' or its corresponding type declarations."
        };
        assert_eq!(
            messages(&refused(&source)),
            [error, IGNORE_WARNING],
            "{statement}"
        );
    }
}

// ---------------------------------------------------------------------
// `export default` (O-74)
// ---------------------------------------------------------------------

#[test]
fn a_default_export_is_the_operator_s_rejection() {
    for (source, at) in [
        (
            "export default function f(): number {\n  return 1;\n}\nfunction main(): number {\n  return f();\n}\n",
            "export default function f(): number {\n  return 1;\n}",
        ),
        (
            "export default class C {\n  v = 1;\n}\nfunction main(): number {\n  return new C().v;\n}\n",
            "export default class C {\n  v = 1;\n}",
        ),
        (
            "const x = 1;\nexport default x;\nfunction main(): number {\n  return x;\n}\n",
            "export default x;",
        ),
        (
            "export default function (): number {\n  return 1;\n}\nfunction main(): number {\n  return 1;\n}\n",
            "export default function (): number {\n  return 1;\n}",
        ),
        (
            "interface I {\n  v: number;\n}\nexport default I;\nfunction main(): number {\n  return 1;\n}\n",
            "export default I;",
        ),
    ] {
        let diagnostics = refused(source);
        // The one error: the uses of the declaration have it as their root.
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        let diagnostic = &diagnostics[0];
        assert_eq!(
            diagnostic.message,
            not_lowered("a default export (`export default`)"),
            "{source}"
        );
        let start = source.find(at).unwrap();
        assert_eq!(
            (diagnostic.span.start as usize, diagnostic.span.end as usize),
            (start, start + at.len()),
            "{source}"
        );
        assert!(diagnostic.help[0].contains("O-74"), "{source}");
        assert!(
            diagnostic.notes[0]
                .1
                .contains("export the declaration by its name")
        );
    }
}

// ---------------------------------------------------------------------
// Repeated interfaces (O-73)
// ---------------------------------------------------------------------

/// The interface declaration of `typed_ast` named `name`.
fn interface_decl<'t>(
    typed_ast: &'t TypedAst,
    name: &str,
) -> &'t submilli_front_end::typed_ast::TypedInterfaceDecl {
    let found: Vec<_> = typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Interface(declaration) if declaration.name.name == name => {
                Some(declaration)
            }
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{name}");
    found[0]
}

/// The names of the members of the interface declaration `name`.
fn member_names(typed_ast: &TypedAst, name: &str) -> Vec<String> {
    interface_decl(typed_ast, name)
        .members
        .iter()
        .map(|member| match member {
            TypedInterfaceMember::Property { name, .. }
            | TypedInterfaceMember::Method { name, .. } => name.name.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn repeated_interfaces_are_one_declaration_of_every_part_s_members() {
    let source = "interface P {\n  x: number;\n}\nfunction f(p: P): number {\n  return p.x + p.y + p.m();\n}\ninterface P {\n  y: number;\n  m(): number;\n}\nfunction main(): number {\n  return f({ x: 1, y: 2, m: () => 3 });\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(member_names(&typed_ast, "P"), ["x", "y", "m"]);
    // Named at the first declaration.
    let declaration = interface_decl(&typed_ast, "P");
    assert_eq!(
        declaration.name.span.start as usize,
        source.find("interface P").unwrap() + "interface ".len()
    );
    // A property a later part declares again at its type is one member.
    let source = "interface U {\n  a: number;\n}\ninterface U {\n  a: number;\n  b?: string;\n}\nfunction main(): number {\n  const u: U = { a: 1 };\n  return u.a;\n}\n";
    assert_eq!(member_names(&lowered(source), "U"), ["a", "b"]);
}

#[test]
fn repeated_interfaces_take_each_part_s_bases_and_type_parameters() {
    let source = "interface X {\n  x: number;\n}\ninterface Y {\n  y: number;\n}\ninterface P<T> extends X {\n  p: T;\n}\ninterface P<T> extends Y, X {\n  q(): T;\n}\nfunction main(): number {\n  const v: P<number> = { x: 1, y: 2, p: 3, q: () => 4 };\n  return v.x + v.y + v.p + v.q();\n}\n";
    let typed_ast = lowered(source);
    let declaration = interface_decl(&typed_ast, "P");
    assert_eq!(declaration.generics.names, ["T"]);
    // Each base once, in the order of the parts.
    let bases: Vec<String> = declaration.extends.iter().map(Type::to_string).collect();
    assert_eq!(bases, ["X", "Y"]);
    assert_eq!(member_names(&typed_ast, "P"), ["p", "q"]);
}

#[test]
fn repeated_interfaces_of_a_block_lift_the_function_s_type_parameters() {
    let source = "function make<T>(v: T): number {\n  interface Box {\n    a: T;\n  }\n  interface Box {\n    b: T[];\n    m<U>(u: U): T;\n  }\n  const box: Box = { a: v, b: [v, v], m: <U>(u: U): T => v };\n  return box.b.length;\n}\nfunction main(): number {\n  return make(3);\n}\n";
    lowered(source);
    // A later part's method whose type parameter shadows the lifted one.
    let source = "function make<T>(v: T): number {\n  interface Box {\n    a: T;\n  }\n  interface Box {\n    m<T>(u: T): T;\n  }\n  const box: Box = { a: v, m: <T,>(u: T): T => u };\n  return box.m(2);\n}\nfunction main(): number {\n  return make(3);\n}\n";
    lowered(source);
}

#[test]
fn what_repeated_interfaces_cannot_merge_into_is_refused() {
    // A method two parts declare is an overload set (row `overloads`).
    let source = "interface M {\n  m(): number;\n}\ninterface M {\n  m(x: number): number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        [not_lowered("the overloads of `m` of the interface `M`")]
    );
    // A call signature of each part, likewise.
    let source = "interface F {\n  (x: number): number;\n}\ninterface F {\n  (x: string): string;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        [not_lowered(
            "the overloads of the call signature of the interface `F`"
        )]
    );
    // A later part's member of no lowering, at that member.
    let source = "interface Q {\n  a: number;\n}\ninterface Q {\n  get b(): number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(messages(&refused(source)), [not_lowered("a `GetAccessor`")]);
    // A later part with a documentation comment lowers (INT-118): the
    // interface's doc is its first part's that has one (`lowering_docs`).
    let source = "interface Q {\n  a: number;\n}\n/** More. */\ninterface Q {\n  b: number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        interface_decl(&typed_ast, "Q")
            .doc
            .as_ref()
            .map(|doc| doc.summary.as_str()),
        Some("More.")
    );
    // A part may add type parameters, each of a default: the interface's
    // are its part's of the most.
    let source = "interface A<T = number> {\n  x: T;\n}\ninterface A<T, U = string> {\n  y: U;\n}\nfunction main(): number {\n  const a: A = { x: 1, y: \"s\" };\n  return a.x + a.y.length;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(interface_decl(&typed_ast, "A").generics.names, ["T", "U"]);
    let source = "interface A<T, U = string> {\n  y: U;\n}\ninterface A<T = number> {\n  x: T;\n}\nfunction main(): number {\n  const a: A<number> = { x: 1, y: \"s\" };\n  return a.x + a.y.length;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(interface_decl(&typed_ast, "A").generics.names, ["T", "U"]);
    // Parts of other type parameters: the pin's TS2428 at each, which
    // covers the refusal, and which no suppression directive hides.
    // (A part of none beside one whose parameter has no default is the
    // pin's error too.)
    let source = "interface A {\n  foo: string;\n}\ninterface A<T> {\n  bar: T;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        ["All declarations of 'A' must have identical type parameters."; 2]
    );
    for parts in [
        "interface A<T> {\n  x: T;\n}\ninterface A<U> {\n  y: U;\n}\n",
        "interface A<T> {\n  x: T;\n}\ninterface A<U, T = string> {\n  y: U;\n}\n",
    ] {
        let source = format!("{parts}function main(): number {{\n  return 1;\n}}\n");
        let found = messages(&refused(&source)).join("\n");
        assert_eq!(
            found,
            "All declarations of 'A' must have identical type parameters.\nAll declarations of 'A' must have identical type parameters.",
            "{source}"
        );
        let directed = parts.replace("interface A", "// @ts-ignore\ninterface A");
        let source = format!("{directed}function main(): number {{\n  return 1;\n}}\n");
        assert_eq!(
            messages(&refused(&source)),
            [
                "All declarations of 'A' must have identical type parameters.",
                "All declarations of 'A' must have identical type parameters.",
                IGNORE_WARNING,
                IGNORE_WARNING,
            ],
            "{source}"
        );
    }
    // An enum declared twice lowers as one (INT-072, D-454,
    // `tests/lowering_declarations.rs`).
    let source =
        "enum E {\n  A,\n}\nenum E {\n  B = 1,\n}\nfunction main(): number {\n  return E.A;\n}\n";
    lowered(source);
}

#[test]
fn a_class_merged_with_an_interface_is_the_operator_s_rejection() {
    // Whichever comes first, the interface's declaration is the one error:
    // the class and its uses have it as their root.
    for source in [
        "interface C {\n  y: number;\n}\nclass C {\n  x = 1;\n}\nfunction main(): number {\n  return new C().x;\n}\n",
        "class C {\n  x = 1;\n}\ninterface C {\n  y: number;\n}\nfunction main(): number {\n  return new C().x;\n}\n",
    ] {
        let diagnostics = refused(source);
        assert_eq!(
            messages(&diagnostics),
            [not_lowered("an interface merged with the class `C`")],
            "{source}"
        );
        let diagnostic = &diagnostics[0];
        let at = "interface C {\n  y: number;\n}";
        let start = source.find(at).unwrap();
        assert_eq!(
            (diagnostic.span.start as usize, diagnostic.span.end as usize),
            (start, start + at.len())
        );
        assert!(diagnostic.help[0].contains("O-73"));
        assert!(
            diagnostic.notes[0]
                .1
                .contains("declare the interface's members")
        );
    }
    // Two interfaces merged with one class: one interface of two parts,
    // the one error at its first.
    let source = "interface C {\n  y: number;\n}\nclass C {\n  x = 1;\n}\ninterface C {\n  z: number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let diagnostics = refused(source);
    assert_eq!(
        messages(&diagnostics),
        [not_lowered("an interface merged with the class `C`")]
    );
    assert_eq!(diagnostics[0].span.start, 0);
}

#[test]
fn a_function_or_a_variable_beside_an_interface_of_its_name_is_no_merge() {
    // A value and a type of one name: the interface is the script's.
    let source = "interface F {\n  y: number;\n}\nfunction F(): number {\n  return 3;\n}\nfunction main(): number {\n  const f: F = { y: 2 };\n  return F() + f.y;\n}\n";
    lowered(source);
    let source = "interface V {\n  y: number;\n}\nconst V = 3;\nfunction main(): number {\n  const v: V = { y: 2 };\n  return V + v.y;\n}\n";
    lowered(source);
}

// ---------------------------------------------------------------------
// Edges
// ---------------------------------------------------------------------

#[test]
fn what_an_export_list_names_that_the_script_does_not_declare_has_no_entry() {
    // A name of a package the script imports: the package's, no entry.
    let source = "import { decodeQuery } from \"submilli:url\";\nexport { decodeQuery };\nfunction main(): number {\n  return 1;\n}\n";
    assert!(lowered(source).exports.is_empty());
    // A name nothing declares: the pin's error alone.
    let source = "export { nope };\nfunction main(): number {\n  return 1;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(messages(&diagnostics), ["Cannot find name 'nope'."]);
    assert!(typed_ast.exports.is_empty());
    // A refused type: its declaration's error, and no entry.
    let source =
        "export interface I {\n  a: symbol;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(messages(&diagnostics), [not_lowered("the type `symbol`")]);
    assert!(typed_ast.exports.is_empty());
    // A rest of a pattern is a global of its own.
    let source = "export const [h, ...t] = [1, 2, 3];\nexport const { p, ...q } = { p: 1, r: 2 };\nfunction main(): number {\n  return h + t.length + p + q.r;\n}\n";
    assert_eq!(
        entries(&lowered(source)),
        [
            own("h", ExportKind::Global),
            own("t", ExportKind::Global),
            own("p", ExportKind::Global),
            own("q", ExportKind::Global),
        ]
    );
}

#[test]
fn an_export_the_pin_rejects_is_its_error_alone() {
    for (source, expected) in [
        // `export =` in a module of ECMAScript's, and the syntax gate's
        // error of its row (`export-equals`, PRF-001).
        (
            "const x = 1;\nexport = x;\nfunction main(): number {\n  return x;\n}\n",
            &[
                "Export assignment cannot be used when targeting ECMAScript modules. Consider using 'export default' or another module format instead.",
                "'export =' assignments are excluded from this language profile.",
            ][..],
        ),
        // `export` in a block.
        (
            "function main(): number {\n  export const x = 1;\n  return x;\n}\n",
            &["Modifiers cannot appear here."][..],
        ),
        // A module no package of the compile is.
        (
            "export * from \"@t/nowhere\";\nfunction main(): number {\n  return 1;\n}\n",
            &["Cannot find module '@t/nowhere' or its corresponding type declarations."][..],
        ),
    ] {
        let diagnostics = refused(source);
        assert_eq!(messages(&diagnostics), expected, "{source}");
    }
    // An interface part exported where its first is not: the pin's
    // error at each.
    let source = "interface Q {\n  a: number;\n}\nexport interface Q {\n  b: number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let diagnostics = refused(source);
    assert!(
        messages(&diagnostics)
            .iter()
            .all(|message| message.starts_with("Individual declarations in merged declaration")),
        "{diagnostics:#?}"
    );
    // A default export of an interface: O-74's rejection.
    let source = "export default interface I {\n  a: number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        [not_lowered("a default export (`export default`)")]
    );
}

#[test]
fn many_exports_and_parts_of_an_interface_lower_in_bounded_time() {
    use std::fmt::Write as _;
    let count = 3000;
    let mut source = String::new();
    for index in 0..count {
        writeln!(source, "export const x{index} = {index};").unwrap();
        writeln!(source, "interface B{index} {{\n  b{index}: number;\n}}").unwrap();
        writeln!(
            source,
            "interface P extends B{index} {{\n  p{index}: number;\n}}"
        )
        .unwrap();
    }
    let names: Vec<String> = (0..count)
        .map(|index| format!("x{index} as y{index}"))
        .collect();
    writeln!(source, "export {{ {} }};", names.join(", ")).unwrap();
    source.push_str("function g(p: P): number {\n  return p.p0 + p.b0 + p.p2999;\n}\nfunction main(): number {\n  return x0;\n}\n");
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(typed_ast.exports.len(), 2 * count);
    let declaration = interface_decl(&typed_ast, "P");
    assert_eq!(
        (declaration.members.len(), declaration.extends.len()),
        (count, count)
    );
}

#[test]
fn the_module_forms_and_merged_interfaces_lower_in_programs_with_errors() {
    // INT-026: the checker's diagnostics unchanged, none of the lowering's
    // own beside them, and the whole tree.
    for (source, expected) in [
        (
            "export const x: number = \"s\";\nfunction main(): number {\n  return x;\n}\n",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "export function f(): number {\n  return nope;\n}\nfunction main(): number {\n  return f();\n}\n",
            "Cannot find name 'nope'.",
        ),
        (
            "function g(): number {\n  return 1;\n}\nexport { g as h };\nfunction main(): number {\n  return g(\"x\");\n}\n",
            "Expected 0 arguments, but got 1.",
        ),
        (
            "interface P {\n  x: number;\n}\ninterface P {\n  y: Nope;\n}\nfunction main(): number {\n  const p: P = { x: 1, y: 2 };\n  return p.x;\n}\n",
            "Cannot find name 'Nope'.",
        ),
        (
            "interface P {\n  x: number;\n}\ninterface P {\n  y: number;\n}\nfunction main(): number {\n  const p: P = { x: 1 };\n  return p.x;\n}\n",
            "Property 'y' is missing in type '{ x: number; }' but required in type 'P'.",
        ),
        (
            "export * from \"submilli:url\";\nfunction main(): number {\n  const s: string = 1;\n  return 0;\n}\n",
            "Type 'number' is not assignable to type 'string'.",
        ),
        (
            "export class C {\n  static s: number = \"a\";\n}\nfunction main(): number {\n  return C.s;\n}\n",
            "Type 'string' is not assignable to type 'number'.",
        ),
    ] {
        let checked = common::check_script(source, FILE).unwrap();
        assert_eq!(messages(&checked.diagnostics), [expected], "{source}");
    }
}

// ---------------------------------------------------------------------
// Review round 1
// ---------------------------------------------------------------------

#[test]
fn a_class_exported_under_several_names_has_each_entry_once() {
    let statics = [
        own("C#static#m", ExportKind::Function),
        own("C#static#f", ExportKind::Global),
        own("C", ExportKind::Type),
    ];
    for exports in [
        "export class C {\n  static m(): number {\n    return 2;\n  }\n  static f = 3;\n}\nexport { C as D };\n",
        "class C {\n  static m(): number {\n    return 2;\n  }\n  static f = 3;\n}\nexport { C, C as D };\n",
        "export class C {\n  static m(): number {\n    return 2;\n  }\n  static f = 3;\n}\nexport type { C as D };\n",
        "class C {\n  static m(): number {\n    return 2;\n  }\n  static f = 3;\n}\nexport { C as A, C as B };\n",
    ] {
        let source = format!("{exports}function main(): number {{\n  return C.m() + C.f;\n}}\n");
        assert_eq!(entries(&lowered(&source)), statics, "{source}");
    }
    // A function exported under a name that reads like a static's key has
    // an entry of its own: `mangle` escapes the name's `#`.
    let source = "export class C {\n  static m(): number {\n    return 2;\n  }\n}\nfunction f(): number {\n  return 1;\n}\nexport { f as \"C#static#m\" };\nfunction main(): number {\n  return C.m() + f();\n}\n";
    assert_eq!(
        entries(&lowered(source)),
        [
            own("C#static#m", ExportKind::Function),
            own("C", ExportKind::Type),
            (
                "main#C%23static%23m".to_string(),
                "main#f".to_string(),
                ExportKind::Function
            ),
        ]
    );
    // An interface exported by each of its parts: one entry.
    let source = "export interface Q {\n  a: number;\n}\nexport interface Q {\n  b: number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(entries(&lowered(source)), [own("Q", ExportKind::Type)]);
}

#[test]
fn an_export_of_a_name_default_is_the_operator_s_rejection() {
    for statement in [
        "export { a as default };",
        "export { a as \"default\" };",
        "export * as default from \"submilli:url\";",
        "export { decodeQuery as default } from \"submilli:url\";",
    ] {
        let source =
            format!("const a = 1;\n{statement}\nfunction main(): number {{\n  return a;\n}}\n");
        let diagnostics = refused(&source);
        assert_eq!(
            messages(&diagnostics),
            [not_lowered("a default export (`export default`)").as_str()],
            "{statement}"
        );
        let start = source.find(statement).unwrap();
        assert_eq!(
            (
                diagnostics[0].span.start as usize,
                diagnostics[0].span.end as usize
            ),
            (start, start + statement.len())
        );
        assert!(diagnostics[0].help[0].contains("O-74"));
    }
    // A class of no name.
    let source = "export default class {\n  v = 1;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let diagnostics = refused(source);
    assert_eq!(
        messages(&diagnostics),
        [not_lowered("a default export (`export default`)")]
    );
    assert!(diagnostics[0].help[0].contains("O-74"));
}

#[test]
fn an_exported_pattern_covered_by_an_error_is_the_error_alone() {
    for source in [
        "export const { a } = nope;\nfunction main(): number {\n  return 1;\n}\n",
        "export const [a] = nope;\nfunction main(): number {\n  return 1;\n}\n",
        "export let { b } = nope, c = 1;\nfunction main(): number {\n  return c;\n}\n",
    ] {
        assert_eq!(
            messages(&refused(source)),
            ["Cannot find name 'nope'."],
            "{source}"
        );
    }
    // A local `export`, the pin's TS1184, which a directive does not
    // hide: the error alone beside the directive's warning.
    let source =
        "function main(): number {\n  // @ts-ignore\n  export const x = 1;\n  return x;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        ["Modifiers cannot appear here.", IGNORE_WARNING]
    );
}

#[test]
fn an_import_or_a_re_export_with_attributes_is_refused() {
    // The pin reports the attributes' missing global type; the lowering's
    // refusal is beside it.
    for (statement, kind) in [
        (
            "export * from \"submilli:url\" with { type: \"json\" };",
            "an `ExportDeclaration`",
        ),
        (
            "import \"submilli:url\" with { type: \"json\" };",
            "an `ImportDeclaration`",
        ),
    ] {
        let source =
            format!("// @ts-ignore\n{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        let found = messages(&refused(&source))
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
        assert!(found.contains(&not_lowered(kind)), "{statement}\n{found:?}");
    }
}

#[test]
fn a_merged_interface_s_parameter_takes_the_first_constraint_any_part_writes() {
    let source = "interface A<T> {\n  get(): T;\n}\ninterface A<T extends { n: number }> {\n  inc(t: T): number;\n}\nfunction main(): number {\n  const a: A<{ n: number }> = { get: () => ({ n: 1 }), inc: (t) => t.n + 1 };\n  return a.inc(a.get());\n}\n";
    let typed_ast = lowered(source);
    let declaration = interface_decl(&typed_ast, "A");
    assert_eq!(
        declaration
            .generics
            .constraints
            .get("T")
            .map(ToString::to_string),
        Some("{ n: number }".to_string())
    );
}

// ---------------------------------------------------------------------
// Review round 2
// ---------------------------------------------------------------------

#[test]
fn a_modifier_but_export_alone_at_the_top_level_is_refused() {
    for (source, expected) in [
        // A top-level function: `async` (the pin's error a global one, of
        // the missing `Promise`, which covers nothing).
        (
            "// @ts-ignore\nexport async function f() {\n  return 1;\n}\nfunction main(): number {\n  return 1;\n}\n",
            not_lowered("a `FunctionDeclaration`"),
        ),
        // A top-level variable: `declare` beside `export`, STC0032 at the
        // modifier the statement is refused for, its root (I-383).
        (
            "export declare const dx: number;\nfunction main(): number {\n  return 1;\n}\n",
            "`declare` is not allowed in a script".to_string(),
        ),
        // `export` on a type declared in a block: the pin's TS1184, which
        // the directive does not hide and which covers the refusal.
        (
            "function main(): number {\n  // @ts-ignore\n  export interface J {\n    a: number;\n  }\n  return 1;\n}\n",
            "Modifiers cannot appear here.".to_string(),
        ),
    ] {
        let found: Vec<String> = messages(&refused(source))
            .into_iter()
            .map(String::from)
            .collect();
        assert!(found.contains(&expected), "{source}\n{found:?}");
    }
}

#[test]
fn a_type_only_import_or_re_export_loads_no_package() {
    for statement in [
        "export type { } from \"submilli:url\";",
        "export type * from \"submilli:url\";",
        "export { type decodeQuery } from \"submilli:url\";",
        "import type { } from \"submilli:url\";",
        "import type * as u from \"submilli:url\";",
    ] {
        let source = format!("{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        let typed_ast = lowered(&source);
        assert!(typed_ast.imported_packages.is_empty(), "{statement}");
    }
    // A list of a `type` specifier beside a value's loads it.
    let source = "export { type decodeQuery, decodeQuery as dq } from \"submilli:url\";\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(lowered(source).imported_packages.len(), 1);
    // A function exported as a type has no function's entry.
    let source = "function f(): number {\n  return 1;\n}\ninterface I {\n  a: number;\n}\nexport { type f, type I };\nfunction main(): number {\n  return f();\n}\n";
    assert_eq!(entries(&lowered(source)), [own("I", ExportKind::Type)]);
}

#[test]
fn the_operator_s_rejections_are_reported_beside_the_program_s_errors() {
    // Rejections of the syntax alone: an error inside covers neither.
    for (source, rejection) in [
        (
            "export default class C {\n  x: number = \"s\";\n}\nfunction main(): number {\n  return 1;\n}\n",
            "a default export (`export default`)",
        ),
        (
            "export default function f(): number {\n  const s: string = 1;\n  return 1;\n}\nfunction main(): number {\n  return 1;\n}\n",
            "a default export (`export default`)",
        ),
        (
            "export default nope;\nfunction main(): number {\n  return 1;\n}\n",
            "a default export (`export default`)",
        ),
        (
            "export { nope as default };\nfunction main(): number {\n  return 1;\n}\n",
            "a default export (`export default`)",
        ),
        (
            "interface I {\n  a: number;\n  a: string;\n}\nclass I {}\nfunction main(): number {\n  return 1;\n}\n",
            "an interface merged with the class `I`",
        ),
    ] {
        let diagnostics = refused(source);
        let rejected: Vec<&Diagnostic> = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.contains("cannot lower"))
            .collect();
        assert_eq!(rejected.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(rejected[0].message, not_lowered(rejection), "{source}");
        assert!(
            rejected[0].help[0].contains("the operator's O-7"),
            "{source}"
        );
        assert!(diagnostics.len() > 1, "{source}");
    }
}

// ---------------------------------------------------------------------
// Review round 3
// ---------------------------------------------------------------------

#[test]
fn an_entry_of_a_declaration_the_lowering_left_out_is_left_out() {
    // The function's binding is made before it is lowered, and kept when
    // it is refused: its entry names no function of the tree, so it is
    // left out (`Held`), and the tree stays valid (no internal failure).
    for (source, expected) in [
        (
            "// @ts-ignore\nexport async function f() {\n  return 1;\n}\nexport function g(): number {\n  return 2;\n}\nfunction main(): number {\n  return g();\n}\n",
            vec![
                "Cannot find global type 'Promise'.".to_string(),
                IGNORE_WARNING.to_string(),
                not_lowered("a `FunctionDeclaration`"),
            ],
        ),
        (
            "export function f(): number {\n  return 1;\n}\nf.p = 1;\nexport function g(): number {\n  return 2;\n}\nfunction main(): number {\n  return g();\n}\n",
            // (O-84's rule at the write, PRF-013, covers the refusal.)
            vec!["Properties on functions are excluded from this language profile.".to_string()],
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(messages(&diagnostics), expected, "{source}");
        assert_eq!(
            entries(&typed_ast),
            [own("g", ExportKind::Function)],
            "{source}"
        );
    }
}

#[test]
fn a_part_of_a_modifier_the_interface_cannot_take_is_the_pins_error() {
    // The pin's error at the modifier, which the directive does not hide,
    // covers the part's refusal.
    for (source, error) in [
        (
            "interface I {\n  a: number;\n}\n// @ts-ignore\nabstract interface I {\n  b: number;\n}\nfunction main(): number {\n  const i: I = { a: 1, b: 2 };\n  return i.a + i.b;\n}\n",
            "'abstract' modifier can only appear on a class, method, or property declaration.",
        ),
        (
            "function main(): number {\n  interface I {\n    a: number;\n  }\n  // @ts-ignore\n  export interface I {\n    b: number;\n  }\n  const i: I = { a: 1, b: 2 };\n  return i.a + i.b;\n}\n",
            "Modifiers cannot appear here.",
        ),
    ] {
        assert_eq!(
            messages(&refused(source)),
            [error, IGNORE_WARNING],
            "{source}"
        );
    }
}

#[test]
fn a_covered_merged_interface_reports_what_each_part_refuses_for_its_syntax() {
    let source = "interface I<T> {\n  a: T;\n}\ninterface I<U> {\n  get g(): number;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        [
            "All declarations of 'I' must have identical type parameters.",
            "All declarations of 'I' must have identical type parameters.",
            &not_lowered("a `GetAccessor`"),
        ]
    );
}

#[test]
fn an_import_of_type_specifiers_alone_loads_no_package() {
    let source = "import { type decodeQuery } from \"submilli:url\";\nfunction main(): number {\n  return 1;\n}\n";
    assert!(lowered(source).imported_packages.is_empty());
    let source = "import { type decodeQuery, decodeQuery as dq } from \"submilli:url\";\nfunction main(): number {\n  return dq(\"a=1\").size;\n}\n";
    assert_eq!(lowered(source).imported_packages.len(), 1);
}

#[test]
fn a_merged_interface_is_built_after_the_types_each_part_names() {
    // A later part names a type declared after the interface.
    let source = "interface P {\n  x: number;\n}\ninterface P {\n  q: Q;\n}\ninterface Q {\n  v: number;\n}\nfunction main(): number {\n  const p: P = { x: 1, q: { v: 2 } };\n  return p.x + p.q.v;\n}\n";
    lowered(source);
    // A later part that names a refused type: its error alone.
    let source = "interface P {\n  x: number;\n}\ninterface P {\n  q: Q;\n}\ninterface Q {\n  v: symbol;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        [not_lowered("the type `symbol`")]
    );
}

#[test]
fn the_remaining_edges_of_the_module_forms_and_merges() {
    // `export {} from` and `import {} from` load nothing: TypeScript's
    // import elision drops a list left empty.
    for statement in [
        "export {} from \"submilli:url\";",
        "import {} from \"submilli:url\";",
    ] {
        let source = format!("{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        assert!(lowered(&source).imported_packages.is_empty(), "{statement}");
    }
    // An exported namespace: its own refusal, no entry.
    let source = "export namespace N {\n  export const a = 1;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        messages(&diagnostics),
        [not_lowered("a `ModuleDeclaration`")]
    );
    assert!(typed_ast.exports.is_empty());
    // A class merged with an interface and an alias of the name (the
    // pin's TS2300): the rejection stays the interface's, beside.
    let source = "interface C {\n  y: number;\n}\nclass C {\n  x = 1;\n}\ntype C = number;\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        [
            "Duplicate identifier 'C'.",
            "Duplicate identifier 'C'.",
            "Duplicate identifier 'C'.",
            &not_lowered("an interface merged with the class `C`"),
        ]
    );
    // A parameter two later parts constrain alike: the first's.
    let source = "interface A<T> {\n  get(): T;\n}\ninterface A<T extends { n: number }> {\n  inc(t: T): number;\n}\ninterface A<T extends { n: number }> {\n  dec(t: T): number;\n}\nfunction main(): number {\n  const a: A<{ n: number }> = { get: () => ({ n: 1 }), inc: (t) => t.n + 1, dec: (t) => t.n - 1 };\n  return a.inc(a.get()) + a.dec(a.get());\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        interface_decl(&typed_ast, "A")
            .generics
            .constraints
            .get("T")
            .map(ToString::to_string),
        Some("{ n: number }".to_string())
    );
}

// ---------------------------------------------------------------------
// Review round 4
// ---------------------------------------------------------------------

#[test]
fn the_covered_search_refuses_a_modifier_but_export_alone_at_the_top_level() {
    // A local `export` in a function an error covers: the pin's TS1184,
    // which the directive does not hide, covers the statement's refusal.
    let source = "function main(): number {\n  const s: string = 1;\n  // @ts-ignore\n  export const x = 1;\n  return x;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        [
            "Type 'number' is not assignable to type 'string'.",
            "Modifiers cannot appear here.",
            IGNORE_WARNING,
        ]
    );
    // A top-level statement an error covers, of `declare` beside `export`:
    // STC0032 at the modifier is the statement's root (I-383).
    let source = "// @ts-ignore\nexport declare let { a } =\n  nope;\nfunction main(): number {\n  return 1;\n}\n";
    let diagnostics = refused(source);
    let found = messages(&diagnostics);
    assert!(found.contains(&"Cannot find name 'nope'."), "{found:?}");
    assert!(
        found.contains(&"`declare` is not allowed in a script")
            && !found.contains(&not_lowered("a `VariableStatement`").as_str()),
        "{found:?}"
    );
    // `export` alone there: the error alone (`an_exported_pattern_covered_by_an_error_is_the_error_alone`).
}

#[test]
fn export_equals_under_a_directive_is_the_pins_error_and_its_rows() {
    let source =
        "const x = 1;\n// @ts-ignore\nexport = x;\nfunction main(): number {\n  return x;\n}\n";
    // The pin's TS1203 and the syntax gate's error of the row
    // `export-equals` (PRF-001), neither of which a directive hides; the
    // lowering's refusal of it dropped (D-859).
    let diagnostics = refused(source);
    assert_eq!(
        messages(&diagnostics),
        [
            "Export assignment cannot be used when targeting ECMAScript modules. Consider using 'export default' or another module format instead.",
            "'export =' assignments are excluded from this language profile.",
            IGNORE_WARNING,
        ]
    );
    assert!(!diagnostics[1].help.iter().any(|help| help.contains("O-74")));
}

#[test]
fn a_rejection_the_pin_reports_at_the_construct_is_its_error_alone() {
    let source =
        "export default 1;\nexport default 2;\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        ["A module cannot have multiple default exports."; 2]
    );
}

#[test]
fn a_re_export_of_no_string_is_the_parsers_error() {
    // The parser's error, which the directive does not hide, covers the
    // statement's refusal.
    let source = "// @ts-ignore\nexport * from foo;\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        messages(&refused(source)),
        ["String literal expected.", IGNORE_WARNING]
    );
}

#[test]
fn a_class_exported_as_a_type_alone_has_no_static_entries() {
    let source = "class C {\n  static s = 1;\n}\nexport { type C };\nfunction main(): number {\n  return C.s;\n}\n";
    assert_eq!(entries(&lowered(source)), [own("C", ExportKind::Type)]);
    // Beside an export of its value: each entry once.
    let source = "class C {\n  static s = 1;\n}\nexport { type C };\nexport { C as D };\nfunction main(): number {\n  return C.s;\n}\n";
    assert_eq!(
        entries(&lowered(source)),
        [
            own("C", ExportKind::Type),
            own("C#static#s", ExportKind::Global)
        ]
    );
}

#[test]
fn a_class_exported_under_many_names_gives_its_entries_once() {
    // Each type's entries are built once (`ExportedTypes`), not once a
    // name: 1,500 statics and 1,500 names.
    use std::fmt::Write as _;
    let mut source = String::from("class C {\n");
    for index in 0..1500 {
        writeln!(source, "  static s{index} = {index};").unwrap();
    }
    source.push_str("}\n");
    let names: Vec<String> = (0..1500).map(|index| format!("C as A{index}")).collect();
    writeln!(source, "export {{ {} }};", names.join(", ")).unwrap();
    source.push_str("function main(): number {\n  return C.s0;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(typed_ast.exports.len(), 1501);
}
