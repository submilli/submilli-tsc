//! The facade beside the engine where both decide the same thing: the
//! modules a parse reports for the caller to load (`ParsedScript::imports`),
//! and the check of a caller's declarations against the type limits.

mod common;

use std::collections::BTreeMap;

use common::on_big_stack;
use submilli_front_end::FrontEnd;
use submilli_tsc::{FeaturedFrontEnd, Features};
use submilli_tsc_contract_parity::{contract, up};

/// `TscFrontEnd` with every feature on: these tests read what the lowering
/// does with the forms the gate rejects while a feature is off (D-857).
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

#[test]
fn a_parse_reports_the_modules_the_engines_parse_reports() {
    // Each non-relative specifier of an import, once, in source order,
    // escaped as upstream's lexer escapes a literal (a lone surrogate,
    // halves that join, a genuine U+10FFFE, the port form's own marker);
    // which package each one is, is the engine's (`classify_imports`).
    let names = [
        "submilli:fs",
        "submilli:agents",
        "@tools",
        "@mcp/github",
        "@acme/geometry",
        "./local",
        "../up",
        "submilli:prelude",
        "submilli:number",
        "submilli:fs",
        "\\uD800x",
        "\\uD83D\\uDE00",
        "a\u{10FFFE}",
        "b\u{FDD0}",
    ];
    let source: String = names
        .iter()
        .enumerate()
        .map(|(index, name)| format!("import {{ a{index} }} from \"{name}\";\n"))
        .collect();
    let engine = on_big_stack(|| {
        up::EngineFrontEnd
            .parse_script(source.clone(), contract::FileId(0))
            .imports()
            .unwrap()
    });
    let ours = FRONT_END
        .parse_script(source.clone(), contract::FileId(0))
        .imports()
        .unwrap();
    assert_eq!(ours, engine);
    assert_eq!(ours.len(), 11, "{ours:?}");
}

#[test]
fn the_facade_checks_declarations_as_upstream() {
    let mut deep = up::PackageDeclaration::with_package("@acme/deep");
    let ty = (0..600).fold(up::Type::Number, |ty, _| up::Type::Array(Box::new(ty)));
    deep.runtime_globals.insert(up::mangle::prelude("x"), ty);
    let source = "export const a = 1;\n";
    let expected = on_big_stack(|| {
        up::compile::compile_package_checked(
            "@acme/app",
            up::ModulePath::from("lib"),
            &[up::compile::PackageSourceModule {
                path: up::ModulePath::from("lib"),
                source,
            }],
            &[&deep],
        )
        .unwrap_err()
    });
    let mut sources = contract::Sources::new();
    let file = sources.add("lib", source).unwrap();
    let (tree, _) = submilli_tsc::SyntaxTree::parse(source, file).unwrap();
    let external = BTreeMap::from([("@acme/deep".to_string(), deep)]);
    let ours = submilli_tsc::typechecker::infer::infer_package_checked(
        "@acme/app",
        contract::ModulePath::from("lib"),
        vec![(contract::ModulePath::from("lib"), file, &tree)],
        &sources,
        external,
        BTreeMap::new(),
    )
    .err()
    .unwrap();
    assert_eq!(ours, expected);
}
