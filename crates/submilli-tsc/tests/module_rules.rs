//! Row `default-exports` (O-74, STC0115; PRF-008, `module_rules`), through
//! the API; and the module rows allowed beside it: `export-star` (O-75) and
//! `side-effect-imports` (O-91), whose runs the parity crate's `645_*.ts`
//! and packages state.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;
use submilli_tsc::Features;

const FILE: FileId = FileId(4);

const DEFAULT: &str = "`export default` is not supported";
const AS_DEFAULT: &str =
    "an export of the name `default` is a default export, which is not supported";

/// Each diagnostic of `source`: the text it is at, its message and help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

#[test]
fn a_default_export_of_each_form_is_rejected() {
    let value = "declare a `const` that holds the value and export it by its name: `export const <name> = …;`";
    let named = |keyword: &str, name: &str| {
        format!(
            "export the declaration by its name, `export {keyword} {name}`, and import it by that name"
        )
    };
    for (source, at, message, help) in [
        (
            "export default function f(): number { return 1; }\n",
            "export default",
            DEFAULT,
            named("function", "f"),
        ),
        (
            "export default function (): number { return 1; }\n",
            "export default",
            DEFAULT,
            named("function", "<name>"),
        ),
        (
            "export default class C { a = 1; }\n",
            "export default",
            DEFAULT,
            named("class", "C"),
        ),
        (
            "export default class { a = 1; }\n",
            "export default",
            DEFAULT,
            named("class", "<name>"),
        ),
        (
            "export default abstract class C { a = 1; }\n",
            "export default",
            DEFAULT,
            named("abstract class", "C"),
        ),
        (
            "export default interface I { a: number }\n",
            "export default",
            DEFAULT,
            named("interface", "I"),
        ),
        (
            "export /* c */ default 1 + 2;\n",
            "export /* c */ default",
            DEFAULT,
            value.to_string(),
        ),
        (
            "const a = 1;\nexport default (a);\n",
            "export default",
            DEFAULT,
            "export it by its name: `export { a };`".to_string(),
        ),
        (
            "const a = 1;\nconst b = 2;\nexport { b, a as default };\n",
            "a as default",
            AS_DEFAULT,
            "export it by its name: `export { a }`".to_string(),
        ),
        (
            "const a = 1;\nexport { a as \"default\" };\n",
            "a as \"default\"",
            AS_DEFAULT,
            "export it by its name: `export { a }`".to_string(),
        ),
        (
            "export { encodeQuery as default } from \"submilli:url\";\n",
            "encodeQuery as default",
            AS_DEFAULT,
            "export it by its name: `export { encodeQuery } from …`".to_string(),
        ),
        (
            "export * as default from \"submilli:url\";\n",
            "* as default",
            AS_DEFAULT,
            "export the namespace by a name of its own: `export * as <name> from …`".to_string(),
        ),
    ] {
        assert_eq!(
            found(source),
            [(at.to_string(), message.to_string(), vec![help])],
            "{source}"
        );
    }
}

#[test]
fn a_default_export_of_what_the_module_exports_by_name_is_removed() {
    let remove =
        "remove it, as the module exports `a` by its name, and import it by that name".to_string();
    for (source, at, message, help) in [
        (
            "export const a = 1;\nexport default a;\n",
            "export default",
            DEFAULT,
            remove.clone(),
        ),
        (
            "const a = 1;\nexport { a, a as default };\n",
            "a as default",
            AS_DEFAULT,
            remove,
        ),
        // (`a` is `b`'s name, not this value's.)
        (
            "const a = 1;\nconst b = 2;\nexport { b as a };\nexport default a;\n",
            "export default",
            DEFAULT,
            "the module exports another value as `a`: export this one by a name of its own, `export { a as <name> };`".to_string(),
        ),
        (
            "const a = 1;\nconst b = 2;\nexport { b as a };\nexport { a as default };\n",
            "a as default",
            AS_DEFAULT,
            "the module exports another value as `a`: export this one by a name of its own, `export { a as <name> };`".to_string(),
        ),
    ] {
        assert_eq!(
            found(source),
            [(at.to_string(), message.to_string(), vec![help])],
            "{source}"
        );
    }
}

#[test]
fn a_default_export_s_repair_keeps_the_declaration_s_form() {
    // (Each has other errors: of its feature.)
    for (source, form) in [
        (
            "export default async function f() { }\n",
            "`export async function f`",
        ),
        (
            "export default function* f() { yield 1; }\n",
            "`export function* f`",
        ),
    ] {
        let found = found(source);
        assert!(
            found
                .iter()
                .any(|(_, message, help)| message == DEFAULT && help[0].contains(form)),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn two_default_exports_are_the_pin_s_error_beside_the_row_s() {
    let found = found("export default 1;\nexport default 2;\n");
    let messages: Vec<&str> = found
        .iter()
        .map(|(_, message, _)| message.as_str())
        .collect();
    let of = |message: &str| messages.iter().filter(|found| **found == message).count();
    assert_eq!(messages.len(), 4, "{found:?}");
    assert_eq!(of(DEFAULT), 2, "{found:?}");
    assert_eq!(of("A module cannot have multiple default exports."), 2);
}

#[test]
fn the_module_forms_beside_a_default_export_are_accepted() {
    for source in [
        // `import x from "pkg"` is the package's namespace (O-74), alone or
        // beside named imports, as the runtime's modules have it (D-1068).
        "import url from \"submilli:url\";\nconsole.log(typeof url.decodeQuery);\n",
        "import url, { decodeQuery } from \"submilli:url\";\nconsole.log(typeof url.decodeQuery + typeof decodeQuery);\n",
        "import url, * as u from \"submilli:url\";\nconsole.log(typeof url.decodeQuery + typeof u.decodeQuery);\n",
        // `export *` (O-75) and a side-effect import (O-91).
        "export * from \"submilli:url\";\nexport * as u from \"submilli:url\";\n",
        "import \"submilli:url\";\n",
        // Named exports, a name that only starts so.
        "const defaults = 1;\nexport { defaults };\nexport const b = 2;\nexport function f(): number { return 1; }\nexport class C { a = 1; }\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn a_default_export_is_told_beside_a_gate_s_error_in_it() {
    // I-747: the export is an error of its own, which the `var` in it does
    // not hide.
    let source = "export default function () { var x = 1; return x; }\n";
    let diagnostics = match common::check_script_with(Features::NONE, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    };
    let messages: Vec<String> = diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages.iter().any(|message| message == DEFAULT),
        "{messages:?}"
    );
}
