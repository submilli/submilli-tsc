//! The syntax gate (PRF-001, `src/gate.rs`; D-856 to D-859): each row of
//! `docs/divergences.md` it owns, a program that hits it with its exact
//! error and one beside it with none; each Cargo feature, its gate with the
//! feature off and lifted with it on (the check otherwise unchanged, the
//! lowering's refusal of the construct, if any, noting that the runtime
//! does not run it yet); the recovery that makes a rejected construct one
//! error; and the product's front end, which gates by the crate's own
//! features.

mod common;

use std::fmt::Write as _;

use submilli_front_end::{
    Diagnostic, FileId, FrontEnd, ModulePath, PackageDeclaration, PackageModule, PackageRequest,
    PackageSurface, ScriptRequest, Sources,
};
use submilli_tsc::{Feature, FeaturedFrontEnd, Features, TscFrontEnd};

const FILE: FileId = FileId(0);

/// The end of each message of the gate.
const GATE: &str = " this language profile.";

/// The start of each message of a lowering refusal (STC0025).
const REFUSAL: &str = "this compiler cannot lower ";

/// Every diagnostic of `source` with the features `features` on.
fn diagnostics(features: Features, source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(features, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// The text of `source` a diagnostic spans.
fn spanned<'s>(source: &'s str, diagnostic: &Diagnostic) -> &'s str {
    let start = usize::try_from(diagnostic.span.start).unwrap();
    let end = usize::try_from(diagnostic.span.end).unwrap();
    &source[start..end]
}

/// The end of each message of row `any-ban`'s rule after the check
/// (STC0065, `tests/any_rules.rs`), which ends as the gate's do.
const ANY_BAN: &str = "'any' is excluded from this language profile.";

/// The gate's errors of `source`: each one's text and message.
fn gate(features: Features, source: &str) -> Vec<(String, String)> {
    diagnostics(features, source)
        .iter()
        .filter(|diagnostic| {
            diagnostic.message.ends_with(GATE) && !diagnostic.message.ends_with(ANY_BAN)
        })
        .map(|diagnostic| {
            (
                spanned(source, diagnostic).to_string(),
                diagnostic.message.clone(),
            )
        })
        .collect()
}

/// Asserts the gate's errors of `source` with `features` on: each
/// `(text, message)` of `expected`, in order.
#[track_caller]
fn assert_gate(features: Features, source: &str, expected: &[(&str, &str)]) {
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(text, message)| ((*text).to_string(), (*message).to_string()))
        .collect();
    assert_eq!(gate(features, source), expected, "{source}");
}

const NONE: Features = Features::NONE;

const DECORATORS: &str = "Decorators are excluded from this language profile.";
const VAR: &str = "'var' declarations are excluded from this language profile.";
const IMPORT_EQUALS: &str = "'import =' declarations are excluded from this language profile.";
const EXPORT_EQUALS: &str = "'export =' assignments are excluded from this language profile.";
const REQUIRE: &str = "CommonJS 'require' calls are excluded from this language profile.";
const MODULE_EXPORTS: &str =
    "CommonJS 'module.exports' and 'exports' are excluded from this language profile.";
const EVALUATION: &str = "Runtime source evaluation is excluded from this language profile.";
const DYNAMIC_IMPORT: &str = "Dynamic imports are excluded from this language profile.";
const HOLE: &str = "Array literal holes are excluded from this language profile.";
const INVALID_ESCAPE: &str =
    "Invalid escape sequences in tagged templates are excluded from this language profile.";
const RESERVED: &str =
    "'namespace' is reserved and cannot name a binding in this language profile.";
const ASYNC: &str = "Async functions and await are deferred in this language profile.";
const NAMESPACES: &str =
    "Namespaces and global augmentations are excluded from this language profile.";
const GENERATORS: &str = "Generators and yield are deferred in this language profile.";
const OVERLOADS: &str = "Overload signatures are deferred in this language profile.";
const SYMBOLS: &str = "Symbols and symbol index signatures are deferred in this language profile.";
const USING: &str = "Resource management declarations are deferred in this language profile.";
const TAGGED: &str = "Tagged templates are deferred in this language profile.";
const LABELS: &str = "Labeled statements are deferred in this language profile.";
const ACCESSORS: &str = "Accessors in object literals are deferred in this language profile.";
const GENERIC_CLOSURES: &str = "Generic function expressions, nested generic functions and generic call signatures are deferred in this language profile.";
const CONSTRUCT: &str =
    "Construct signatures and constructor types are deferred in this language profile.";
const TUPLE_REST: &str = "Rest elements in tuple types are deferred in this language profile.";
const NESTED_CLASSES: &str =
    "Class expressions and classes below the top level are deferred in this language profile.";
const REGEX: &str = "Regular-expression syntax the runtime's engine does not run is deferred in this language profile.";
const DELETE: &str = "'delete' is deferred in this language profile.";

// Rows of §2: never lifted.

#[test]
fn a_decorator_is_rejected_at_itself() {
    let source = "function dec(t: unknown, c: unknown): void {}\n@dec\nclass C {}\n";
    assert_gate(Features::ALL, source, &[("@dec", DECORATORS)]);
    // Its repair is the row's, and nothing of the lowering's is beside it.
    let all = diagnostics(Features::ALL, source);
    let error = all.iter().find(|d| d.message == DECORATORS).unwrap();
    assert_eq!(
        error.help,
        [
            "express it with ordinary functions",
            "the decorator: remove it"
        ]
    );
    assert!(
        all.iter().all(|d| !d.message.starts_with(REFUSAL)),
        "{all:?}"
    );
    assert_gate(
        Features::ALL,
        "function dec(t: unknown, c: unknown): void {}\nclass C {}\n",
        &[],
    );
}

#[test]
fn a_var_is_rejected_at_its_keyword() {
    let source = "var x = 1;\nfor (var i = 0; i < 1; i++) {}\nconsole.log(x);\n";
    assert_gate(Features::ALL, source, &[("var", VAR), ("var", VAR)]);
    let all = diagnostics(Features::ALL, source);
    // One error each: the lowering's refusals of the statements are gone.
    assert_eq!(all.len(), 2, "{all:?}");
    // The row's repair, and no rewrite to `let`, which would not compile
    // where the name is read after its block or declared twice.
    assert_eq!(
        all[0].help,
        [
            "use `let` or `const`",
            "declare it in its block, which holds every use: `let`"
        ]
    );
    for source in [
        "export function f(): number { for (var i = 0; i < 3; i++) {} return i; }\n",
        "var a = 1;\nvar a = 2;\nconsole.log(a);\n",
    ] {
        let rewritten = source.replace("var ", "let ");
        assert!(
            !diagnostics(Features::ALL, &rewritten).is_empty(),
            "{source}"
        );
    }
    assert_gate(Features::ALL, "let x = 1;\nconst y = x;\n", &[]);
}

#[test]
fn an_import_equals_and_an_export_equals_are_rejected_beside_the_pins_errors() {
    let source = "import x = require(\"y\");\n";
    let all = diagnostics(Features::ALL, source);
    let messages: Vec<&str> = all.iter().map(|d| d.message.as_str()).collect();
    assert!(
        messages[0].starts_with("Import assignment cannot be used"),
        "{messages:?}"
    );
    assert_gate(
        Features::ALL,
        source,
        &[("import x = require(\"y\");", IMPORT_EQUALS)],
    );
    // An alias of a namespace's member is one too.
    assert_gate(
        Features::ALL,
        "namespace N { export const y = 1; }\nimport x = N.y;\nconsole.log(x);\n",
        &[("import x = N.y;", IMPORT_EQUALS)],
    );
    let source = "const v = 1;\nexport = v;\n";
    assert_gate(Features::ALL, source, &[("export = v;", EXPORT_EQUALS)]);
    let all = diagnostics(Features::ALL, source);
    assert!(
        all[0]
            .message
            .starts_with("Export assignment cannot be used"),
        "{all:?}"
    );
    // `export default` is no `export =`.
    assert_gate(Features::ALL, "const v = 1;\nexport default v;\n", &[]);
}

#[test]
fn require_module_exports_and_exports_are_rejected_by_name() {
    assert_gate(
        Features::ALL,
        "const m = require(\"x\");\n",
        &[("require", REQUIRE)],
    );
    // By name, even shadowed, through parentheses and `.call`.
    assert_gate(
        Features::ALL,
        "function require(s: string): number { return s.length; }\nconst a = (require)(\"a\");\nconst b = require.call(undefined, \"b\");\n",
        &[("require", REQUIRE), ("require", REQUIRE)],
    );
    assert_gate(
        Features::ALL,
        "module.exports = 1;\nmodule[\"exports\"] = 2;\nexports.x = 3;\nconst o = { exports };\n",
        &[
            ("module.exports", MODULE_EXPORTS),
            ("module[\"exports\"]", MODULE_EXPORTS),
            ("exports", MODULE_EXPORTS),
            ("exports", MODULE_EXPORTS),
        ],
    );
    // A property or a declaration of the name is no reference.
    assert_gate(
        Features::ALL,
        "const o = { require: 1, exports: 2 };\nconsole.log(o.require, o.exports);\nconst module = { exports: 3 };\nconsole.log(module.exports);\n",
        &[("module.exports", MODULE_EXPORTS)],
    );
    assert_gate(
        Features::ALL,
        "const o = { require: 1, exports: 2 };\nconsole.log(o.require, o.exports);\n",
        &[],
    );
}

#[test]
fn eval_and_function_are_rejected_where_they_name_the_global() {
    assert_gate(
        Features::ALL,
        "const v = eval(\"1\");\n",
        &[("eval", EVALUATION)],
    );
    assert_gate(
        Features::ALL,
        "const f = new Function(\"return 1\");\n",
        &[("Function", EVALUATION)],
    );
    // A binding of the program's own of the name is no evaluation, nor is
    // the type `Function` (row `no-function-type`, PRF-017).
    assert_gate(
        Features::ALL,
        "function evaluate(s: string): number { return s.length; }\nconst eval2 = evaluate;\nclass Function {}\nconst f = new Function();\nlet g: object = f;\nconsole.log(eval2(\"a\"), g);\n",
        &[],
    );
}

#[test]
fn a_dynamic_import_is_rejected_at_its_call() {
    let source = "const m = import(\"x\");\n";
    assert_gate(Features::ALL, source, &[("import(\"x\")", DYNAMIC_IMPORT)]);
    let all = diagnostics(Features::ALL, source);
    assert!(
        all.iter().all(|d| !d.message.starts_with(REFUSAL)),
        "{all:?}"
    );
    // An import type is no call.
    assert_gate(NONE, "let t: typeof import(\"x\") | undefined;\n", &[]);
}

#[test]
fn a_hole_of_an_array_literal_is_rejected_at_the_comma_after_it() {
    let source = "const xs = [1, , 3];\nconst ys = [, ];\n";
    assert_gate(Features::ALL, source, &[(",", HOLE), (",", HOLE)]);
    let all = diagnostics(Features::ALL, source);
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all[0].span.start, 15);
    // A hole of a pattern, of an assignment pattern too, and a trailing
    // comma are none.
    assert_gate(
        Features::ALL,
        "const arr = [1, 2, 3];\nconst [, a] = arr;\nlet b = 0;\nlet c = 0;\n[, b] = arr;\n[[, c]] = [arr];\nfor ([, b] of [arr]) {}\nconst zs = [1, 2,];\nconsole.log(a, b, c, zs);\n",
        &[],
    );
}

#[test]
fn an_invalid_escape_of_a_tagged_template_is_rejected_with_its_feature_on() {
    let tag = "function tag(s: readonly string[]): number { return s.length; }\n";
    let source = format!("{tag}const a = tag`\\unicode`;\nconst b = tag`x${{1}}\\x4`;\n");
    let on = NONE.with(Feature::TaggedTemplates);
    assert_gate(
        on,
        &source,
        &[("`\\unicode`", INVALID_ESCAPE), ("}\\x4`", INVALID_ESCAPE)],
    );
    // A template's head and a middle part too.
    let tag_of_values =
        "function tag(s: readonly string[], ...v: unknown[]): number { return s.length; }\n";
    assert_gate(
        on,
        &format!(
            "{tag_of_values}const a = tag`\\unicode${{1}}ok`;\nconst b = tag`ok${{1}}\\xZ${{2}}ok`;\n"
        ),
        &[
            ("`\\unicode${", INVALID_ESCAPE),
            ("}\\xZ${", INVALID_ESCAPE),
        ],
    );
    // Off, the tagged template is the one error.
    assert_gate(NONE, &source, &[("tag", TAGGED), ("tag", TAGGED)]);
    assert_gate(
        on,
        &format!("{tag}const a = tag`\\\\unicode${{1}}x`;\n"),
        &[],
    );
}

#[test]
fn a_binding_named_namespace_is_rejected() {
    assert_gate(
        Features::ALL,
        "const namespace = 1;\nfunction f(namespace: number): number { return namespace; }\nconst { a: namespace2, ...namespace3 } = { a: 1 };\nconsole.log(namespace, f(1), namespace2, namespace3);\n",
        &[("namespace", RESERVED), ("namespace", RESERVED)],
    );
    assert_gate(
        Features::ALL,
        "const o = { namespace: 1 };\nconsole.log(o.namespace);\n",
        &[],
    );
}

// The features of §3: each rejected off, lifted on.

/// Each feature: a program of its construct, and its error with the
/// feature off.
const FEATURES: [(Feature, &str, &str, &str); 15] = [
    (
        Feature::Async,
        "export async function f(): Promise<number> { return 1; }\n",
        "async",
        ASYNC,
    ),
    (
        Feature::Namespaces,
        "namespace N { export const x = 1; }\nconsole.log(N.x);\n",
        "namespace N",
        NAMESPACES,
    ),
    (
        Feature::Generators,
        "function* g(): Generator<number> { yield 1; }\n",
        "*",
        GENERATORS,
    ),
    (
        Feature::Overloads,
        "function f(x: number): number;\nfunction f(x: string): number;\nfunction f(x: number | string): number { return 1; }\nconsole.log(f(1));\n",
        "function f(x: number): number;",
        OVERLOADS,
    ),
    (Feature::Symbols, "type S = symbol;\n", "symbol", SYMBOLS),
    (
        Feature::Using,
        "{ using x = { [Symbol.dispose](): void {} }; }\n",
        "using",
        USING,
    ),
    (
        Feature::TaggedTemplates,
        "function tag(s: readonly string[]): number { return s.length; }\nconsole.log(tag`a`);\n",
        "tag",
        TAGGED,
    ),
    (
        Feature::Labels,
        "outer: for (let i = 0; i < 2; i++) { break outer; }\n",
        "outer",
        LABELS,
    ),
    (
        Feature::ObjectAccessors,
        "const o = { get x(): number { return 1; } };\nconsole.log(o.x);\n",
        "get x",
        ACCESSORS,
    ),
    (
        Feature::GenericClosures,
        "const id = <T,>(x: T): T => x;\nconsole.log(id(1));\n",
        "T",
        GENERIC_CLOSURES,
    ),
    (
        Feature::ClassValues,
        "interface F { new (): object }\n",
        "new (): object",
        CONSTRUCT,
    ),
    (
        Feature::TupleRest,
        "type T = [number, ...string[]];\n",
        "[number, ...string[]]",
        TUPLE_REST,
    ),
    (
        Feature::NestedClasses,
        "function f(): number { class C { x = 1; } return new C().x; }\nconsole.log(f());\n",
        "class C",
        NESTED_CLASSES,
    ),
    (
        Feature::RegexFeatures,
        "console.log(/a(?=b)/.test(\"ab\"));\n",
        "(?=",
        REGEX,
    ),
    (
        Feature::Delete,
        "const o: { p?: number } = { p: 1 };\ndelete o.p;\n",
        "delete o.p",
        DELETE,
    ),
];

#[test]
fn each_feature_toggles_its_gate_and_lifted_leaves_the_check_as_it_was() {
    for (feature, source, text, message) in FEATURES {
        // Off (every other feature on): its one error, with the feature
        // named first.
        let off = diagnostics(Features::ALL.without(feature), source);
        let errors: Vec<&Diagnostic> = off
            .iter()
            .filter(|d| d.message.ends_with(GATE) && !d.message.ends_with(ANY_BAN))
            .collect();
        assert_eq!(errors.len(), 1, "{source}: {off:?}");
        assert_eq!(spanned(source, errors[0]), text, "{source}");
        assert_eq!(errors[0].message, message, "{source}");
        assert!(
            errors[0].help[0].starts_with(&format!(
                "this build of the compiler has the Cargo feature `{}` off",
                feature.name()
            )),
            "{source}: {:?}",
            errors[0].help
        );
        // No refusal of the lowering's holds the construct's error.
        assert!(
            off.iter().all(|d| !d.message.starts_with(REFUSAL)
                || d.span.start > errors[0].span.start
                || errors[0].span.end > d.span.end),
            "{source}: {off:?}"
        );
        // On: no error of the gate, and the check's diagnostics are those
        // off (the same pin, the same rules) but the gate's and the
        // refusals.
        let on = diagnostics(Features::ALL, source);
        assert!(
            on.iter()
                .all(|d| !d.message.ends_with(GATE) || d.message.ends_with(ANY_BAN)),
            "{source}: {on:?}"
        );
        let checked = |all: &[Diagnostic]| -> Vec<(u32, u32, String)> {
            all.iter()
                .filter(|d| !d.message.ends_with(GATE) && !d.message.starts_with(REFUSAL))
                .map(|d| (d.span.start, d.span.end, d.message.clone()))
                .collect()
        };
        assert_eq!(checked(&on), checked(&off), "{source}");
        // Each refusal holding the construct's token notes the runtime.
        for refusal in on.iter().filter(|d| {
            d.message.starts_with(REFUSAL)
                && d.span.start <= errors[0].span.start
                && errors[0].span.end <= d.span.end
        }) {
            assert!(
                refusal
                    .help
                    .iter()
                    .any(|help| *help == common::runtime_note(phrase(feature), feature.name())),
                "{source}: {refusal:?}"
            );
        }
    }
}

/// What a refusal's note names a feature's construct.
fn phrase(feature: Feature) -> &'static str {
    match feature {
        Feature::Async => "async functions and `await`",
        Feature::Namespaces => "namespaces",
        Feature::Generators => "generators",
        Feature::Overloads => "overload signatures",
        Feature::Symbols => "symbols",
        Feature::Using => "`using` declarations",
        Feature::TaggedTemplates => "tagged templates",
        Feature::Labels => "labeled statements",
        Feature::ObjectAccessors => "accessors of object literals",
        Feature::GenericClosures => "generic function expressions and call signatures",
        Feature::ClassValues => "construct signatures and classes read as values",
        Feature::TupleRest => "rest elements of tuple types",
        Feature::NestedClasses => "class expressions and nested classes",
        Feature::Intersections => "intersections of no object types",
        Feature::EnumForms => "enums of number and string members and reverse mappings",
        Feature::RecordKeys => "`Record` keys of a type parameter",
        Feature::IntrinsicValues => "compiler intrinsics read as values",
        Feature::RegexFeatures => "this regular-expression syntax",
        Feature::Delete => "`delete`",
    }
}

#[test]
fn a_lifted_construct_the_runtime_does_not_run_is_refused_with_a_note() {
    // `async` lifted: the function is refused, and its refusal says why.
    let source = "export async function f(): Promise<number> { return 1; }\n";
    let on = diagnostics(Features::ALL, source);
    let refusal = on.iter().find(|d| d.message.starts_with(REFUSAL)).unwrap();
    assert_eq!(
        refusal.help.last().unwrap(),
        "the runtime does not run async functions and `await` yet: the Cargo feature `async` lifts this compiler's rejection only (`docs/divergences.md` §3)"
    );
    // A refusal of another cause inside a lifted construct has no note.
    let source = "outer: for (const o of [{ get x(): number { return 1; } }]) { console.log(o.x); break outer; }\n";
    let on = diagnostics(Features::ALL, source);
    let refusal = on.iter().find(|d| d.message.starts_with(REFUSAL)).unwrap();
    assert!(
        refusal
            .help
            .iter()
            .all(|help| !help.contains("labeled statements")),
        "{refusal:?}"
    );
    assert!(
        refusal
            .help
            .iter()
            .any(|help| help.contains("accessors of object literals")),
        "{refusal:?}"
    );
}

#[test]
fn labels_tagged_templates_and_generic_closures_lifted_are_lowered() {
    for source in [
        "outer: for (let i = 0; i < 2; i++) { break outer; }\n",
        "function tag(s: readonly string[]): number { return s.length; }\nconsole.log(tag`a`);\n",
        "const id = <T,>(x: T): T => x;\nconsole.log(id(1));\n",
    ] {
        assert!(diagnostics(Features::ALL, source).is_empty(), "{source}");
    }
}

#[test]
fn async_is_rejected_at_its_modifier_and_a_top_level_await() {
    assert_gate(
        NONE,
        "const f = async (): Promise<number> => 1;\nclass C { async m(): Promise<number> { return 1; } }\nconst o = { async m(): Promise<number> { return 1; } };\n",
        &[("async", ASYNC), ("async", ASYNC), ("async", ASYNC)],
    );
    // A top-level `await` and `for await`; in a function of no `async`
    // or a static block, the pin's error alone.
    assert_gate(
        NONE,
        "const v = await 1;\nfor await (const x of [1]) {}\nfunction f(): void { await 1; }\nclass C { static { await 1; } }\n",
        &[("await", ASYNC), ("await", ASYNC)],
    );
    let all = diagnostics(NONE, "function f(): void { await 1; }\n");
    assert!(
        all.iter()
            .any(|d| d.message.contains("only allowed within async functions")),
        "{all:?}"
    );
    // An async generator is both.
    assert_gate(
        NONE,
        "async function* g(): AsyncGenerator<number> { yield 1; }\n",
        &[("async", ASYNC), ("*", GENERATORS)],
    );
    assert_gate(NONE, "function f(): number { return 1; }\n", &[]);
}

#[test]
fn a_namespace_is_one_error_at_its_outermost_declaration() {
    assert_gate(
        NONE,
        "namespace A.B { export const x = 1; }\nmodule M { namespace Inner { export const y = 2; } }\n",
        &[("namespace A", NAMESPACES), ("module M", NAMESPACES)],
    );
    // A global augmentation and `export as namespace` too (in a package
    // module, where `declare` is no error of a script's).
    assert_gate(
        NONE,
        "export as namespace Lib;\n",
        &[("export as namespace Lib;", NAMESPACES)],
    );
    // A string-named ambient module is row `ambient-declarations`'.
    assert_gate(
        NONE,
        "declare module \"m\" { export const x: number; }\n",
        &[],
    );
}

#[test]
fn overloads_are_one_error_per_set_at_its_first_signature() {
    assert_gate(
        NONE,
        "interface I {\n  m(x: number): void;\n  m(x: string): void;\n  (x: number): void;\n  (x: string): void;\n}\nclass C {\n  constructor(x: number);\n  constructor(x: number | string) {}\n  n(): void;\n  n(x?: number): void {}\n}\ntype T = { new (x: number): object; new (x: string): object };\n",
        &[
            ("m(x: number): void;", OVERLOADS),
            ("(x: number): void;", OVERLOADS),
            ("constructor(x: number);", OVERLOADS),
            ("n(): void;", OVERLOADS),
            // (Two rules at one place: by the rule's order.)
            ("new (x: number): object;", OVERLOADS),
            ("new (x: number): object;", CONSTRUCT),
            ("new (x: string): object", CONSTRUCT),
        ],
    );
    // One declaration, or declarations of distinct names, are none.
    assert_gate(
        NONE,
        "interface I { m(x: number): void; n(x: string): void; }\nfunction f(x: number): number { return x; }\n",
        &[],
    );
}

#[test]
fn symbols_are_rejected_at_the_keyword_and_the_global() {
    let source = "type S = symbol;\nconst s = Symbol(\"a\");\n";
    assert_gate(NONE, source, &[("symbol", SYMBOLS), ("Symbol", SYMBOLS)]);
    // The gate's error replaces the STC0027 of the name.
    let off = diagnostics(NONE, source);
    assert!(
        off.iter()
            .all(|d| !d.message.contains("is not available in Submilli")),
        "{off:?}"
    );
    let on = diagnostics(NONE.with(Feature::Symbols), source);
    assert!(
        on.iter()
            .any(|d| d.message == "`Symbol` is not available in Submilli"),
        "{on:?}"
    );
    // A class of the program's own named `Symbol` is none.
    assert_gate(
        NONE,
        "class Symbol {}\nconst s = new Symbol();\nconsole.log(s);\n",
        &[],
    );
}

#[test]
fn using_is_rejected_at_its_keywords() {
    let source = "{ await using x = { [Symbol.asyncDispose](): void {} }; }\n";
    assert_gate(
        NONE.with(Feature::Symbols),
        source,
        &[("await using", USING)],
    );
    // With `using` on, a top-level `await using` needs `async` too.
    assert_gate(
        NONE.with(Feature::Symbols).with(Feature::Using),
        source,
        &[("await", ASYNC)],
    );
    assert_gate(
        NONE.with(Feature::Symbols)
            .with(Feature::Using)
            .with(Feature::Async),
        source,
        &[],
    );
    assert_gate(NONE, "{ const x = 1; let y = x; }\n", &[]);
}

#[test]
fn generic_closures_are_rejected_at_their_type_parameters() {
    assert_gate(
        NONE,
        "const a = function <T>(x: T): T { return x; };\nconst o = { m<U>(x: U): U { return x; } };\nfunction outer(): void { function inner<V, W>(x: V, y: W): V { return x; } }\ninterface I { <X>(x: X): X; }\ninterface J { f: <Y>(y: Y) => Y; }\n",
        &[
            ("T", GENERIC_CLOSURES),
            ("U", GENERIC_CLOSURES),
            ("V, W", GENERIC_CLOSURES),
            ("X", GENERIC_CLOSURES),
            ("Y", GENERIC_CLOSURES),
        ],
    );
    // A top-level generic function, a namespace's, a class's or an
    // interface's generic method are none.
    assert_gate(
        NONE.with(Feature::Namespaces),
        "function id<T>(x: T): T { return x; }\nnamespace N { export function g<U>(x: U): U { return x; } }\nclass C { m<V>(x: V): V { return x; } }\ninterface I { m<W>(x: W): W; }\n",
        &[],
    );
}

#[test]
fn construct_signatures_and_constructor_types_are_rejected() {
    assert_gate(
        NONE,
        "interface F { new (): object }\ntype C = new () => object;\ntype A = abstract new () => object;\n",
        &[
            ("new (): object", CONSTRUCT),
            ("new () => object", CONSTRUCT),
            ("abstract new () => object", CONSTRUCT),
        ],
    );
    assert_gate(
        NONE,
        "interface F { (): object }\ntype C = () => object;\n",
        &[],
    );
}

#[test]
fn a_written_tuple_of_a_rest_element_is_rejected() {
    assert_gate(
        NONE,
        "type A = [number, ...string[]];\ntype B = [...number[], string];\nfunction f(...args: [number, ...boolean[]]): number { return args[0]; }\n",
        &[
            ("[number, ...string[]]", TUPLE_REST),
            ("[...number[], string]", TUPLE_REST),
            ("[number, ...boolean[]]", TUPLE_REST),
        ],
    );
    // A variadic element of a type parameter, an array written as a rest
    // tuple, a fixed tuple and a spread of a union of fixed tuples are
    // none.
    assert_gate(
        NONE,
        "function f<T extends unknown[]>(x: [number, ...T]): number { return x[0]; }\ntype A = [...number[]];\ntype B = [number, string?];\ntype C = [...[number], string];\ntype U = [...([number] | [string])];\n",
        &[],
    );
}

#[test]
fn a_class_expression_and_a_nested_class_are_rejected_at_their_keyword() {
    assert_gate(
        NONE,
        "const A = class {};\nconst B = class Named {};\nfunction f(): void { class C {} }\nif (true) { abstract class D {} }\n",
        &[
            ("class", NESTED_CLASSES),
            ("class Named", NESTED_CLASSES),
            ("class C", NESTED_CLASSES),
            ("class D", NESTED_CLASSES),
        ],
    );
    assert_gate(
        NONE.with(Feature::Namespaces),
        "class A {}\nnamespace N { export class B {} }\nconsole.log(new A(), new N.B());\n",
        &[],
    );
}

/// The help of a `delete` with its feature off.
const DELETE_HELP: [&str; 2] = [
    "this build of the compiler has the Cargo feature `delete` off: a `delete` may take away a property that another type of the object requires (`docs/divergences.md` §3)",
    "to remove an entry by its key, keep the entries in a `Map` and call `map.delete(key)`; for an optional property, assign `undefined` where its type takes it (`p?: T | undefined`), or build a new object without the property (`const { p, ...rest } = object;`); for an element of an array, call `splice`",
];

#[test]
fn every_delete_is_rejected_once_with_what_to_write() {
    // An optional property's, a required one's, an index signature's key's,
    // an element's, by a key of several names, of a union's member and in an
    // optional chain, in parentheses or not; the lowering adds no refusal.
    for (source, text) in [
        ("const o: { p?: number } = {};\ndelete o.p;\n", "delete o.p"),
        (
            "const o: { p?: number } = {};\ndelete o[\"p\"];\n",
            "delete o[\"p\"]",
        ),
        (
            "const o: { p?: number } = {};\ndelete (o.p);\n",
            "delete (o.p)",
        ),
        (
            "const o: { p?: number } = {};\nconsole.log(delete ((o[\"p\"])));\n",
            "delete ((o[\"p\"]))",
        ),
        (
            "const o: { p: number | undefined } = { p: 1 };\ndelete o.p;\n",
            "delete o.p",
        ),
        (
            "const r: Record<string, number> = {};\nconst k: string = \"a\";\ndelete r[k];\n",
            "delete r[k]",
        ),
        (
            "const r: Record<string, number> = {};\ndelete r.a;\n",
            "delete r.a",
        ),
        ("const xs = [1];\ndelete xs[0];\n", "delete xs[0]"),
        (
            "const o: { a?: number; b: number } = { b: 1 };\nexport function f(k: \"a\" | \"b\"): void { delete o[k]; }\n",
            "delete o[k]",
        ),
        (
            "export function f(u: { p?: number } | { p?: string }): void { delete u.p; }\n",
            "delete u.p",
        ),
        (
            "export function f(o?: { p?: number }): void { delete o?.p; }\n",
            "delete o?.p",
        ),
    ] {
        let off = diagnostics(Features::ALL.without(Feature::Delete), source);
        assert_eq!(
            off.iter()
                .map(|one| (spanned(source, one), one.message.as_str()))
                .collect::<Vec<_>>(),
            [(text, DELETE)],
            "{source}"
        );
        assert_eq!(common::rule_help(&off[0])[..2], DELETE_HELP, "{source}");
    }
}

#[test]
fn a_rule_that_rejects_a_delete_leaves_it_to_the_gate() {
    // Each row that has an error at a `delete` has it with the feature on,
    // and none with it off: `delete`, `union-member-write`,
    // `branded-primitive-object-view` and `narrowed-this-member-write`.
    for (source, text, rule) in [
        (
            "const xs = [1];\ndelete xs[0];\n",
            "delete xs[0]",
            "'delete' of anything but an optional property",
        ),
        (
            "export function f(u: { p?: number } | { p?: string }): void { delete u.p; }\n",
            "delete u.p",
            "'u.p' ",
        ),
        (
            "export function f(u: string & { __b?: 1 }): void { delete u.__b; }\n",
            "delete u.__b",
            "'u.__b' ",
        ),
        (
            "class C { isB(): this is { z?: number } { return true; } clear(): void { if (this.isB()) { delete this.z; } } }\nclass B extends C { z: number = 1; }\nnew B().clear();\n",
            "delete this.z",
            "'delete this.z' removes a member of a narrowed 'this'",
        ),
    ] {
        let at_delete = |features: Features| -> Vec<String> {
            diagnostics(features, source)
                .iter()
                .filter(|one| text.contains(spanned(source, one)))
                .map(|one| one.message.clone())
                .collect()
        };
        let on = at_delete(Features::ALL);
        assert!(
            on.len() == 1 && on[0].starts_with(rule),
            "{source}: {on:#?}"
        );
        let off = at_delete(Features::ALL.without(Feature::Delete));
        assert_eq!(off, [DELETE], "{source}");
    }
}

#[test]
fn a_delete_in_another_is_an_error_of_its_own() {
    assert_gate(
        NONE,
        "const o: { p?: number } = {};\nconst r: Record<string, number> = {};\ndelete r[String(delete o.p)];\nconst d = new Map<string, number>();\nd.delete(\"a\");\n",
        &[
            ("delete r[String(delete o.p)]", DELETE),
            ("delete o.p", DELETE),
        ],
    );
}

#[test]
fn a_delete_the_pin_rejects_has_the_gates_error_beside() {
    // TypeScript's own error stays (the gate replaces none), and what it
    // says to do is no `delete`.
    for (source, message) in [
        (
            "const o: { p: number } = { p: 1 };\ndelete o.p;\n",
            "The operand of a 'delete' operator must be optional.",
        ),
        (
            "const o: { readonly p?: number } = { p: 1 };\ndelete o.p;\n",
            "The operand of a 'delete' operator cannot be a read-only property.",
        ),
        (
            "let x = 1;\nconsole.log(delete (x));\n",
            "The operand of a 'delete' operator must be a property reference.",
        ),
    ] {
        let off = diagnostics(Features::ALL.without(Feature::Delete), source);
        let messages: Vec<&str> = off.iter().map(|one| one.message.as_str()).collect();
        assert!(messages.contains(&message), "{source}: {off:#?}");
        assert_eq!(
            messages.iter().filter(|one| **one == DELETE).count(),
            1,
            "{source}: {off:#?}"
        );
        for one in off.iter().filter(|one| one.message == message) {
            assert!(
                one.help.iter().all(|help| !help.contains("to delete it")
                    && !help.contains("`delete object.field`")),
                "{source}: {one:#?}"
            );
        }
        // On, the pin's alone.
        let on = diagnostics(Features::ALL, source);
        assert!(on.iter().all(|one| one.message != DELETE), "{on:#?}");
    }
}

#[test]
fn a_write_beside_a_delete_keeps_its_own_rules_error() {
    // Only the `delete` is the gate's: the write through the same union is
    // row `union-member-write`'s still.
    let source = "export function f(u: { p?: number } | { p?: string }): void { delete u.p; u.p = undefined; }\n";
    let off = diagnostics(Features::ALL.without(Feature::Delete), source);
    assert_eq!(off.len(), 2, "{off:#?}");
    assert_eq!(off[0].message, DELETE);
    assert_eq!(spanned(source, &off[1]), "u.p");
}

#[test]
fn a_refusal_in_a_delete_and_a_casts_error_around_one_wait_for_it() {
    // D-859: the construct's error is the one reported; the other is there
    // once the `delete` is not rejected.
    for (source, other) in [
        (
            "enum E { A = 1 }\nconsole.log(delete (E as { A?: number }).A);\n",
            REFUSAL,
        ),
        (
            "const o: { p?: number } = {};\nconst raw: unknown = JSON.parse(\"{}\");\nfunction call<T>(f: () => T): T { return f(); }\nexport const a = call((): unknown => { delete o.p; return raw; }) as () => number;\n",
            "a cast to ",
        ),
    ] {
        let off = diagnostics(Features::ALL.without(Feature::Delete), source);
        assert!(off.iter().any(|one| one.message == DELETE), "{off:#?}");
        assert!(
            off.iter().all(|one| !one.message.starts_with(other)),
            "{off:#?}"
        );
        let on = diagnostics(Features::ALL, source);
        assert!(
            on.iter().any(|one| one.message.starts_with(other)),
            "{on:#?}"
        );
    }
}

#[test]
fn many_and_deep_deletes_are_rejected_within_a_time_bound() {
    let mut many = String::from("const o: { p?: number } = {};\nconst xs = [1];\n");
    for _ in 0..4_000 {
        many.push_str("delete o.p;\ndelete xs[0];\n");
    }
    let depth = 100;
    let deep = format!(
        "const r: Record<string, number> = {{}};\n{}\"a\"{};\n",
        "delete r[String(".repeat(depth),
        ")]".repeat(depth)
    );
    let started = std::time::Instant::now();
    assert_eq!(gate(NONE, &many).len(), 8_000);
    assert_eq!(gate(NONE, &deep).len(), depth);
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

#[test]
fn a_delete_in_a_package_is_rejected() {
    let source = "export function clear(o: { p?: number }): void { delete o.p; }\n";
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let mut sources = Sources::new();
    let path = ModulePath::from("lib");
    let file = sources.add("lib", source).unwrap();
    let modules = [PackageModule { path: &path, file }];
    let request = PackageRequest {
        name: "@acme/clear",
        root_module: &path,
        modules: &modules,
        sources: &sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    };
    let checked = |features: Features| match FeaturedFrontEnd(features).check_package(&request) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(file),
    };
    let off = checked(Features::ALL.without(Feature::Delete));
    assert_eq!(off.len(), 1, "{off:#?}");
    assert_eq!(off[0].message, DELETE);
    assert_eq!(spanned(source, &off[0]), "delete o.p");
    assert_eq!(checked(Features::ALL), []);
}

// Recovery (D-859).

#[test]
fn a_rejected_construct_is_its_one_error() {
    // The lowering refuses the namespace, the overloads and the nested
    // class; the gate's error is the one of each.
    for (feature, source, _, _) in FEATURES {
        let off = diagnostics(Features::ALL.without(feature), source);
        assert!(
            off.iter().all(|d| !d.message.starts_with(REFUSAL)),
            "{source}: {off:?}"
        );
    }
    // Two rejected constructs, a read of one inside the other: their two
    // errors, and no refusal of either.
    let source = "var x = 1;\nconst o = { get y(): number { return x; } };\nconsole.log(o.y);\n";
    let all = diagnostics(Features::ALL.without(Feature::ObjectAccessors), source);
    let messages: Vec<&str> = all.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages, [VAR, ACCESSORS], "{all:?}");
    // An error elsewhere, of another cause (row `any-ban`'s, which covers
    // the lowering's refusal of the type), stays beside the gate's error,
    // though it reads what the construct declares.
    let source = "var x = 1;\nlet q: any = x;\nconsole.log(q);\n";
    let all = diagnostics(Features::ALL, source);
    assert_eq!(all.len(), 2, "{all:#?}");
    assert_eq!(all[0].message, VAR);
    assert_eq!(
        all[1].message, "The type 'any' is excluded from this language profile.",
        "{all:#?}"
    );
    assert_eq!(spanned(source, &all[1]), "any", "{all:#?}");
}

#[test]
fn an_unlocated_global_type_error_points_at_the_construct() {
    // I-030: the pin's unlocated TS2318 of a type a rejected construct
    // needs stays (D-852), with a note and a related location at the
    // gate's error.
    for (source, ty, at, message, code) in [
        (
            "async function f() { return 1; }\n",
            "Promise",
            "async",
            ASYNC,
            "STC0015",
        ),
        (
            "function* g(): Iterable<number> { yield 1; }\n",
            "IterableIterator",
            "*",
            GENERATORS,
            "STC0016",
        ),
    ] {
        let all = diagnostics(NONE, source);
        let missing = format!("Cannot find global type '{ty}'.");
        let Some(error) = all.iter().find(|d| d.message == missing) else {
            panic!("{source}: {all:#?}");
        };
        assert_eq!(
            error.help,
            [format!(
                "this error follows from the construct the syntax gate rejects: {message} ({code}); the runtime's declarations have no `{ty}`, which the checker looks up for it"
            )],
            "{source}"
        );
        assert_eq!(error.notes.len(), 1, "{source}: {error:#?}");
        let (span, note) = &error.notes[0];
        assert_eq!(&source[span.start as usize..span.end as usize], at);
        assert_eq!(note, message);
    }
    // Lifted, the construct gets no gate error, and the TS2318 no note.
    let all = diagnostics(Features::ALL, "async function f() { return 1; }\n");
    let error = all
        .iter()
        .find(|d| d.message == "Cannot find global type 'Promise'.")
        .unwrap();
    assert!(
        error.help.is_empty() && error.notes.is_empty(),
        "{error:#?}"
    );
    // A TS2318 of a type no rejected construct needs gets nothing.
    let all = diagnostics(
        NONE,
        "async function f() { return 1; }\nconst v = [1, , 2];\n",
    );
    assert!(
        all.iter()
            .filter(|d| d.message.starts_with("Cannot find global type"))
            .all(|d| d.help.len() == 1 && d.help[0].contains(ASYNC)),
        "{all:#?}"
    );
}

#[test]
fn an_imports_attributes_give_no_unlocated_error() {
    // I-063: the internal file declares `ImportAttributes`, which the
    // pin's `checkImportAttributes` looks up.
    let source =
        "import { get } from \"submilli:http\" with { type: \"json\" };\nconsole.log(get);\n";
    let all = diagnostics(Features::ALL, source);
    assert!(
        all.iter().all(|d| !d.message.contains("ImportAttributes")),
        "{all:#?}"
    );
    assert!(all.iter().all(|d| d.span.file == FILE), "{all:#?}");
}

#[test]
fn a_with_is_the_pins_error_and_a_closures_read_of_its_names_none() {
    // Row `with` is the pin's (TS1101 and TS2410 in every `submilli`
    // program); a closure's read of a name its body declares is covered
    // (I-202).
    let source = "function main(): number {\n  const g = (): number => z;\n  with ({ a: 1 }) { var z = 1; }\n  return g();\n}\n";
    let messages: Vec<String> = diagnostics(Features::ALL, source)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        messages,
        [
            "'with' statements are not allowed in strict mode.",
            "The 'with' statement is not supported. All symbols in a 'with' block will have type 'any'.",
            VAR,
        ],
        "{source}"
    );
    let source = "function main(): number {\n  const g = (): number => 1;\n  with ({ a: 1 }) { const z = 1; }\n  return g();\n}\n";
    let messages: Vec<String> = diagnostics(Features::ALL, source)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages.iter().all(|m| !m.starts_with(REFUSAL)),
        "{messages:?}"
    );
}

#[test]
fn the_gate_reads_only_the_callers_files() {
    // A package's own declarations are the runtime's: a `var` the
    // prelude declares is no error of the caller's.
    assert_gate(NONE, "console.log(Math.PI);\n", &[]);
}

#[test]
fn the_gate_walks_a_large_program_in_bounded_time() {
    // Deep nesting and many constructs: each node once, each overload set
    // once.
    // (Below the parser's nesting limit, a hole innermost: the walk runs
    // at that depth.)
    let depth = 1_500;
    let nested = format!(
        "const v = {}[1, , 2]{};\n",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    let mut many = String::new();
    for index in 0..4_000 {
        let _ = writeln!(many, "var v{index} = [{index}, , {index}];");
    }
    let started = std::time::Instant::now();
    let errors = gate(NONE, &many);
    assert_eq!(errors.len(), 8_000);
    assert_eq!(gate(NONE, &nested), [(",".to_string(), HOLE.to_string())]);
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

// The product.

#[test]
fn the_products_front_end_gates_by_the_crates_own_features() {
    // A label (its feature on by default, D-862), a namespace and a
    // `delete` (their features off by default): each gated exactly when the
    // build has its feature off.
    let source = "outer: for (let i = 0; i < 2; i++) { break outer; }\nnamespace N { export const x = 1; }\nconst o: { p?: number } = {};\ndelete o.p;\n";
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let checked = TscFrontEnd
        .parse_script(source.to_string(), FILE)
        .check(&request)
        .unwrap();
    let gated = |message: &str| checked.diagnostics.iter().any(|d| d.message == message);
    assert_eq!(gated(LABELS), !Features::BUILT.has(Feature::Labels));
    assert_eq!(gated(LABELS), !cfg!(feature = "labels"));
    assert_eq!(gated(NAMESPACES), !Features::BUILT.has(Feature::Namespaces));
    assert_eq!(gated(NAMESPACES), !cfg!(feature = "namespaces"));
    assert_eq!(gated(DELETE), !cfg!(feature = "delete"));
    assert_eq!(
        checked.diagnostics,
        diagnostics(Features::BUILT, source),
        "the built features are the product's"
    );
}

// The guards of each rule, both ways (the guard-to-test audit before
// review).

#[test]
fn references_are_read_through_every_form_that_names_them() {
    // A shorthand property and its initializer read the name; a global
    // `Symbol` in a shorthand is the global's; one of the caller's own is
    // none.
    assert_gate(
        Features::ALL.without(Feature::Symbols),
        "({ a = eval } = {} as { a?: unknown });\nconst o = { eval };\nconst p = { Symbol };\nclass Function {}\nconst q = { Function };\nconsole.log(o, p, q);\n",
        &[
            ("eval", EVALUATION),
            ("eval", EVALUATION),
            ("Symbol", SYMBOLS),
        ],
    );
    // A shorthand's initializer reads its global though the shorthand's
    // own name is the caller's.
    assert_gate(
        NONE,
        "let a: unknown = 0;\nlet b: unknown = 0;\n({ a = eval } = {} as { a?: unknown });\n({ b = Symbol } = {} as { b?: unknown });\nconsole.log(a, b);\n",
        &[("eval", EVALUATION), ("Symbol", SYMBOLS)],
    );
    // A qualified type name outside `typeof` reads no value: its leftmost
    // name is a namespace's.
    assert_gate(
        NONE,
        "let t: eval.T = 1;\nlet u: require.T = 1;\nconsole.log(t, u);\n",
        &[],
    );
    assert_gate(
        NONE.with(Feature::Namespaces),
        "namespace exports { export type T = number; }\nlet t: exports.T = 1;\nconsole.log(t);\n",
        &[],
    );
    // A type query's qualified name reads its leftmost name only.
    assert_gate(
        NONE,
        "type K = typeof Symbol.iterator;\nlet p: typeof Function.prototype;\n",
        &[("Symbol", SYMBOLS), ("Function", EVALUATION)],
    );
    assert_gate(
        NONE,
        "namespace N { export const Symbol = 1; }\ntype T = typeof N.Symbol;\n",
        &[("namespace N", NAMESPACES)],
    );
    // `module.exports` through parentheses, a `!`, the type assertions and
    // a template key; by name only.
    assert_gate(
        Features::ALL,
        "(module).exports = 1;\nmodule!.exports = 2;\nmodule[`exports`] = 3;\n",
        &[
            ("(module).exports", MODULE_EXPORTS),
            ("module!.exports", MODULE_EXPORTS),
            ("module[`exports`]", MODULE_EXPORTS),
        ],
    );
    assert_gate(
        Features::ALL,
        "(module as any).exports = 1;\n(<any>module).exports = 2;\n(module satisfies object as { exports: number }).exports = 3;\n",
        &[
            ("(module as any).exports", MODULE_EXPORTS),
            ("(<any>module).exports", MODULE_EXPORTS),
            (
                "(module satisfies object as { exports: number }).exports",
                MODULE_EXPORTS,
            ),
        ],
    );
    assert_gate(
        Features::ALL,
        "const module = { id: 1, exports: 2 };\nconst k = \"exports\";\nconsole.log(module.id, module[k]);\n",
        &[],
    );
    // A key that is a variable named `exports` reads that variable: its
    // own error, not `module.exports`.
    assert_gate(
        Features::ALL,
        "declare const module: { [k: string]: number };\ndeclare const exports: string;\nexport const v = module[exports];\n",
        &[("exports", MODULE_EXPORTS)],
    );
}

#[test]
fn a_require_call_is_its_construct() {
    // The call is the construct: nothing of the lowering's inside it, and
    // a bare reference is rejected at itself.
    let source =
        "const m = require(\"x\" as unknown as number);\nconst r = require;\nconsole.log(m, r);\n";
    assert_gate(
        Features::ALL,
        source,
        &[("require", REQUIRE), ("require", REQUIRE)],
    );
    let all = diagnostics(Features::ALL, source);
    assert!(
        all.iter().all(|d| !d.message.starts_with(REFUSAL)),
        "{all:#?}"
    );
}

#[test]
fn bindings_named_namespace_in_every_position() {
    assert_gate(
        Features::ALL,
        "const { namespace } = { namespace: 1 };\nconsole.log(namespace);\n",
        &[("namespace", RESERVED)],
    );
    assert_gate(
        Features::ALL,
        "function namespace(): void {}\nnamespace();\n",
        &[("namespace", RESERVED)],
    );
    assert_gate(
        Features::ALL,
        "const { namespace: n } = { namespace: 2 };\nconsole.log(n);\n",
        &[],
    );
    // Every other binding of a value: a function expression's, a class's,
    // an enum's, an import's names.
    for source in [
        "const f = function namespace(): number { return 1; };\nconsole.log(f());\n",
        "class namespace {}\nconsole.log(new namespace());\n",
        "const c = class namespace {};\nconsole.log(c);\n",
        "enum namespace { A }\nconsole.log(namespace.A);\n",
        "import namespace from \"m\";\nconsole.log(namespace);\n",
        "import * as namespace from \"m\";\nconsole.log(namespace);\n",
        "import { x as namespace } from \"m\";\nconsole.log(namespace);\n",
        "import namespace = require(\"m\");\nconsole.log(namespace);\n",
    ] {
        let found = gate(Features::ALL, source);
        assert!(
            found
                .iter()
                .any(|(text, message)| text == "namespace" && message == RESERVED),
            "{source}: {found:?}"
        );
    }
    // A property, a method or a type named `namespace` is no binding.
    assert_gate(
        Features::ALL,
        "interface I { namespace: number }\nclass K { namespace(): number { return 1; } }\nconst o = { namespace: 1 };\nconsole.log(o.namespace, new K().namespace());\n",
        &[],
    );
}

#[test]
fn await_is_the_pins_error_alone_where_the_pin_rejects_it() {
    // A class field's initializer, a namespace's body, an enum member's
    // initializer and an `async` function's `for await`: no top-level
    // `await`.
    for (source, features) in [
        ("class C { x = await 1; }\n", NONE),
        (
            "namespace N { export const v = await 1; }\nconsole.log(N.v);\nexport {};\n",
            NONE.with(Feature::Namespaces),
        ),
        (
            "enum E { A = await 1 }\nconsole.log(E.A);\nexport {};\n",
            NONE,
        ),
    ] {
        assert_gate(features, source, &[]);
        assert!(
            diagnostics(features, source).iter().any(|d| d
                .message
                .starts_with("'await' expressions are only allowed")),
            "{source}"
        );
    }
    // A parameter's initializer is in its function, though the
    // parameter's decorators are not.
    let source = "export function f(x: number = await 1): number { return x; }\nexport class K { m(y: number = await 2): number { return y; } }\n";
    assert_gate(NONE, source, &[]);
    assert!(
        diagnostics(NONE, source).iter().any(|d| d
            .message
            .starts_with("'await' expressions are only allowed")),
        "{source}"
    );
    // Beside them, at the top level, it is one.
    assert_gate(
        NONE.with(Feature::Namespaces),
        "namespace N { export const v = 1; }\nenum E { A = 1 }\nconst w = await N.v;\nconsole.log(w, E.A);\nexport {};\n",
        &[("await", ASYNC)],
    );
    assert_gate(
        NONE,
        "async function f(): Promise<undefined> { for await (const x of [1]) {} }\nfor (const y of [1]) { console.log(y); }\n",
        &[("async", ASYNC)],
    );
    // An `await using` in a function with `using` on: its own error, no
    // top-level `await`.
    assert_gate(
        NONE.with(Feature::Symbols).with(Feature::Using),
        "function f(): void { await using x = { [Symbol.asyncDispose](): void {} }; }\n",
        &[],
    );
    assert_gate(
        NONE.with(Feature::Symbols),
        "function f(): void { await using x = { [Symbol.asyncDispose](): void {} }; }\n",
        &[("await using", USING)],
    );
}

#[test]
fn accessors_of_classes_and_types_are_none_and_a_setter_is_one() {
    assert_gate(
        NONE,
        "class C { get x(): number { return 1; } set x(v: number) {} }\ntype T = { get y(): number };\nconsole.log(new C().x);\nconst o = { set z(v: number) {} };\n",
        &[("set z", ACCESSORS)],
    );
}

#[test]
fn every_generator_form_and_generic_signature_is_rejected() {
    assert_gate(
        NONE,
        "const g = function* (): Generator<number> { yield 1; };\nclass C { *m(): Generator<number> { yield 1; } }\nconst o = { *m(): Generator<number> { yield 1; } };\n",
        &[("*", GENERATORS), ("*", GENERATORS), ("*", GENERATORS)],
    );
    // Generic construct signatures and constructor types are generic
    // signatures too.
    assert_gate(
        NONE.with(Feature::ClassValues),
        "type K = new <T>(x: T) => object;\ninterface F { new <T>(x: T): object }\n",
        &[("T", GENERIC_CLOSURES), ("T", GENERIC_CLOSURES)],
    );
    // A nested overload set: its signature is the set's, the generic
    // implementation the closure's.
    assert_gate(
        NONE,
        "function outer(): void { function g<T>(x: T): T; function g<T>(x: T): T { return x; } }\n",
        &[
            ("function g<T>(x: T): T;", OVERLOADS),
            ("T", GENERIC_CLOSURES),
        ],
    );
    // Two implementations are the pin's TS2393 alone; a function merged
    // with a namespace is no overload set.
    assert_gate(
        NONE,
        "function f(): number { return 1; }\nfunction f(): number { return 2; }\n",
        &[],
    );
    assert_gate(
        NONE.with(Feature::Namespaces),
        "function f(x: number): number { return x; }\nnamespace f { export const k = 1; }\nconsole.log(f(f.k));\n",
        &[],
    );
}

#[test]
fn a_decorated_class_expression_is_rejected_at_its_keyword() {
    assert_gate(
        NONE,
        "function dec(c: unknown, x: unknown): void {}\nconst A = @dec class {};\n",
        &[("@dec", DECORATORS), ("class", NESTED_CLASSES)],
    );
}

#[test]
fn a_program_with_a_syntax_error_has_no_gate() {
    let all = diagnostics(Features::ALL, "var x = 1;\nconst y = 1 +;\n");
    let messages: Vec<&str> = all.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages, ["Expression expected."]);
}

#[test]
fn notes_of_lifted_features_are_once_and_only_for_what_the_runtime_lacks() {
    // Each declaration of an overload set gets the note.
    let source = "function f(x: number): number;\nfunction f(x: string): number;\nfunction f(x: number | string): number { return 1; }\nconsole.log(f(1));\n";
    let refusals: Vec<Diagnostic> = diagnostics(Features::ALL, source)
        .into_iter()
        .filter(|d| d.message.starts_with(REFUSAL))
        .collect();
    assert_eq!(refusals.len(), 2, "{refusals:#?}");
    for refusal in &refusals {
        assert_eq!(
            refusal.help.last().unwrap(),
            &common::runtime_note("overload signatures", "overloads")
        );
    }
    // A refusal holding two `async` tokens gets the note once.
    let all = diagnostics(
        Features::ALL,
        "export async function f(): Promise<number> { const g = async (): Promise<number> => 1; return 1; }\n",
    );
    let note = common::runtime_note("async functions and `await`", "async");
    for d in all.iter().filter(|d| d.message.starts_with(REFUSAL)) {
        assert_eq!(d.help.iter().filter(|h| **h == note).count(), 1, "{d:#?}");
    }
    // A label inside a refused accessor: labels lower, so no note of
    // them, the accessor's alone.
    let all = diagnostics(
        Features::ALL,
        "const o = { get x(): number { outer: for (;;) { break outer; } return 1; } };\nconsole.log(o.x);\n",
    );
    let refusal = all.iter().find(|d| d.message.starts_with(REFUSAL)).unwrap();
    assert_eq!(
        refusal.help[1..],
        [common::runtime_note(
            "accessors of object literals",
            "object-accessors"
        )]
    );
}

#[test]
fn a_diagnostic_of_another_rule_inside_a_rejected_construct_stays() {
    // An STC0041 inside a rejected label is no refusal: it stays.
    let all = diagnostics(
        Features::ALL.without(Feature::Labels),
        "function f(xs: number[], p: number | undefined): number { p = xs[5]; outer: { return p * 2; } }\n",
    );
    let messages: Vec<&str> = all.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages.contains(&LABELS), "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("expected `number`, got `number | undefined`")),
        "{messages:?}"
    );
}

#[test]
fn each_global_type_a_rejected_construct_needs_is_related() {
    for (source, ty, at, message, code, features) in [
        (
            "const m = import(\"x\");\n",
            "Promise",
            "import(\"x\")",
            DYNAMIC_IMPORT,
            "STC0014",
            NONE,
        ),
        (
            "{ using x = { [Symbol.dispose](): void {} }; }\n",
            "Disposable",
            "using",
            USING,
            "STC0017",
            NONE.with(Feature::Symbols),
        ),
        (
            "const m = import(\"x\", { with: { type: \"json\" } });\n",
            "ImportCallOptions",
            "import(\"x\", { with: { type: \"json\" } })",
            DYNAMIC_IMPORT,
            "STC0014",
            NONE,
        ),
        (
            "{ await using r = { [Symbol.asyncDispose](): void {} }; }\nexport {};\n",
            "AsyncDisposable",
            "await using",
            USING,
            "STC0017",
            NONE.with(Feature::Symbols),
        ),
        (
            "async function* g() { yield 1; }\nexport {};\n",
            "AsyncIterableIterator",
            "async",
            ASYNC,
            "STC0015",
            NONE,
        ),
        (
            "async function* g() { yield 1; }\nexport {};\n",
            "AsyncIterableIterator",
            "*",
            GENERATORS,
            "STC0016",
            NONE.with(Feature::Async),
        ),
        (
            "for await (const x of [1]) {}\nexport {};\n",
            "Awaited",
            "await",
            ASYNC,
            "STC0015",
            NONE,
        ),
    ] {
        let all = diagnostics(features, source);
        let missing = format!("Cannot find global type '{ty}'.");
        let Some(error) = all.iter().find(|d| d.message == missing) else {
            panic!("{source}: {all:#?}");
        };
        assert_eq!(
            error.help,
            [format!(
                "this error follows from the construct the syntax gate rejects: {message} ({code}); the runtime's declarations have no `{ty}`, which the checker looks up for it"
            )],
            "{source}"
        );
        let (span, _) = &error.notes[0];
        assert_eq!(&source[span.start as usize..span.end as usize], at);
    }
    // A TS2318 of a type no rejected construct needs (`async` lifted, a
    // `var` rejected) gets nothing.
    let all = diagnostics(
        NONE.with(Feature::Async),
        "var x = 1;\nasync function f() { return x; }\n",
    );
    let error = all
        .iter()
        .find(|d| d.message == "Cannot find global type 'Promise'.")
        .unwrap();
    assert!(
        error.help.is_empty() && error.notes.is_empty(),
        "{error:#?}"
    );
}

#[test]
fn a_global_type_a_refused_for_await_needs_is_related_to_the_pins_error() {
    // In a function of no `async` the loop is the pin's TS1103, which the
    // gate leaves alone, and the check looks its types up all the same.
    let source =
        "function f(): void { for await (const x of [1]) { console.log(x); } }\nexport {};\n";
    let all = diagnostics(NONE, source);
    let loops: Vec<_> = all
        .iter()
        .filter(|d| d.message.starts_with("'for await' loops are only allowed"))
        .collect();
    assert_eq!(loops.len(), 1, "{all:#?}");
    let missing: Vec<_> = all
        .iter()
        .filter(|d| d.message.starts_with("Cannot find global type"))
        .collect();
    assert!(!missing.is_empty(), "{all:#?}");
    for error in missing {
        assert_eq!(
            error.help,
            [
                "this error follows from the `for await` loop (TS1103): write `for (const item of items)`"
            ]
        );
        assert_eq!(
            error.notes,
            [(loops[0].span, "the `for await` loop is here".to_string())]
        );
    }
}

#[test]
fn a_lowering_that_fails_keeps_the_gates_errors_and_drops_its_refusals() {
    // The lowering stops at a limit after the `var` statement's refusal:
    // the prior diagnostics are the gate's error and the limit's, the
    // refusal of the statement dropped. (The literal's `length` is read:
    // held at a declared type, a type nested past 100 levels is the
    // checker's error, row `relation-depth`.)
    let depth = 1_000;
    let source = format!(
        "var x = 1;\nconst v = {}1{}.length;\n",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    let all = diagnostics(Features::ALL, &source);
    let messages: Vec<&str> = all.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [VAR, "type nesting exceeds the compiler limit of 512 levels"],
        "{all:#?}"
    );
}

#[test]
fn an_await_in_a_members_computed_name_is_top_level() {
    // A member's computed name runs where the member is declared, not in
    // its body.
    assert_gate(
        NONE,
        "function key(): string { return \"a\"; }\nclass K { [await key()](): number { return 1; } }\nconst o = { [await key()](): number { return 2; } };\nclass F { [await key()] = 1; }\nclass G { get [await key()](): number { return 3; } }\nexport const n = [new K(), o, new F(), new G()];\n",
        &[
            ("await", ASYNC),
            ("await", ASYNC),
            ("await", ASYNC),
            ("await", ASYNC),
        ],
    );
    // A method's decorator and its parameters' too (beside their own
    // errors); one of a parameter of a function inside a method is no top
    // level.
    assert_gate(
        NONE,
        "function dec(a: unknown, b: unknown, c: unknown): void {}\nclass A { constructor(@dec(await 1) x: number) {} m(@dec(await 2) y: number): void {} }\nexport const a = new A(1);\n",
        &[
            ("@dec(await 1)", DECORATORS),
            ("await", ASYNC),
            ("@dec(await 2)", DECORATORS),
            ("await", ASYNC),
        ],
    );
    assert_gate(
        NONE,
        "function dec(a: unknown, b: unknown, c: unknown): void {}\nclass A { m(): void { class B { n(@dec(await 1) y: number): void {} } } }\nexport const a = new A();\n",
        &[("class B", NESTED_CLASSES), ("@dec(await 1)", DECORATORS)],
    );
    // A decorated class directly in a namespace's body or a field's
    // initializer is no parameter of the opener: its decorator is inside.
    assert_gate(
        NONE.with(Feature::Namespaces),
        "function dec(a: unknown, b?: unknown): any { return 1; }\nnamespace N { @dec(await 1) class C {} }\nexport {};\n",
        &[("@dec(await 1)", DECORATORS)],
    );
    assert_gate(
        NONE,
        "function dec(a: unknown, b?: unknown): any { return 1; }\nclass F { x = @dec(await 1) class {}; }\nexport const f = new F();\n",
        &[("@dec(await 1)", DECORATORS), ("class", NESTED_CLASSES)],
    );
    // A method's decorator too (beside its own error).
    assert_gate(
        NONE,
        "function dec(t: unknown, c: unknown): void {}\nclass K { @dec(await 1) m(): void {} }\nexport const k = new K();\n",
        &[("@dec(await 1)", DECORATORS), ("await", ASYNC)],
    );
    // In the member's body or a field's initializer, the pin's error
    // alone.
    assert_gate(
        NONE,
        "class K { m(): void { await 1; } }\nclass F { f = await 1; }\nexport const n = [new K(), new F()];\n",
        &[],
    );
}

#[test]
fn a_refusal_of_a_yield_or_an_await_alone_notes_its_feature() {
    // A function passed as an argument: the lowering refuses its asterisk
    // or `async`, and its `yield` or `await` apart, each with the note.
    let call = |function: &str| {
        format!(
            "function foo(x: unknown): number {{ return 1; }}\nconst v = foo({function});\nconsole.log(v);\n"
        )
    };
    for (function, alone, construct, feature) in [
        (
            "function* (): Iterator<number> { yield 1; }",
            "yield 1",
            "generators",
            "generators",
        ),
        (
            "async (): Promise<number> => { await 1; return 1; }",
            "await 1",
            "async functions and `await`",
            "async",
        ),
        (
            "async function (): Promise<number> { for await (const x of [1]) { console.log(x); } return 1; }",
            "await",
            "async functions and `await`",
            "async",
        ),
    ] {
        let source = call(function);
        let all = diagnostics(Features::ALL, &source);
        let note = common::runtime_note(construct, feature);
        let refusals: Vec<&Diagnostic> = all
            .iter()
            .filter(|d| d.message.starts_with(REFUSAL))
            .collect();
        assert!(
            refusals
                .iter()
                .any(|d| spanned(&source, d).starts_with(alone)),
            "{source}: {all:#?}"
        );
        for refusal in refusals {
            assert_eq!(
                refusal.help.iter().filter(|h| **h == note).count(),
                1,
                "{source}: {refusal:#?}"
            );
        }
    }
    // A plain `for … of` in a function, `async` on, is no token of it.
    let source = "export function f(xs: number[]): number { for (const x of xs) { const o = { get y(): number { return x; } }; console.log(o.y); } return 1; }\n";
    let all = diagnostics(Features::ALL, source);
    let note = common::runtime_note("async functions and `await`", "async");
    assert!(
        all.iter().any(|d| d.message.starts_with(REFUSAL)),
        "{all:#?}"
    );
    assert!(all.iter().all(|d| !d.help.contains(&note)), "{all:#?}");
    // A `yield` or an `await` with its feature off is no error of its own:
    // the function's asterisk or `async` holds it.
    assert_gate(
        NONE,
        "function* g(): Iterator<number> { yield 1; }\nexport async function f(): Promise<number> { return await 1; }\nconsole.log(g);\n",
        &[("*", GENERATORS), ("async", ASYNC)],
    );
}

#[test]
fn a_require_call_is_its_construct_through_every_callee_form() {
    // The argument is a generator, which the lowering refuses (lifted):
    // inside a call of `require`, the call is the construct and the
    // refusals are dropped; inside one of another name, they stay.
    let argument = "function* (): Iterator<number> { yield 1; }";
    for form in [
        "new (C as any)(G)",
        "(0, C)(G)",
        "C!(G)",
        "(C as (x: unknown) => number)(G)",
        "(<(x: unknown) => number>C)(G)",
        "(C satisfies (x: unknown) => number)(G)",
        "(C<number>)(G)",
        "(C)(G)",
        "C.call(undefined, G)",
        "C.apply(undefined, [G])",
        "C.bind(undefined, G)",
    ] {
        let program = |callee: &str| {
            format!(
                "function {callee}<T>(x: unknown): number {{ return 1; }}\nconst v = {};\nconsole.log(v);\n",
                form.replace('C', callee).replace('G', argument)
            )
        };
        let source = program("require");
        let all = diagnostics(Features::ALL, &source);
        assert!(
            all.iter().any(|d| d.message == REQUIRE),
            "{source}: {all:#?}"
        );
        assert!(
            all.iter().all(|d| !d.message.starts_with(REFUSAL)),
            "{source}: {all:#?}"
        );
        let source = program("foo");
        let all = diagnostics(Features::ALL, &source);
        assert!(
            all.iter().any(|d| d.message.starts_with(REFUSAL)),
            "{source}: {all:#?}"
        );
    }
}

/// Every diagnostic of a package of `modules` (each its path and source,
/// the first the root) with `features` on, with the modules' files.
fn package_diagnostics<S: AsRef<str>>(
    features: Features,
    modules: &[(S, S)],
) -> (Vec<Diagnostic>, Vec<FileId>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let mut sources = Sources::new();
    let paths: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(path.as_ref()))
        .collect();
    let files: Vec<FileId> = modules
        .iter()
        .map(|(path, text)| sources.add(path.as_ref(), text.as_ref()).unwrap())
        .collect();
    let package_modules: Vec<PackageModule<'_>> = paths
        .iter()
        .zip(&files)
        .map(|(path, file)| PackageModule { path, file: *file })
        .collect();
    let root = ModulePath::from(modules[0].0.as_ref());
    let checked = FeaturedFrontEnd(features)
        .check_package(&PackageRequest {
            name: "@acme/p",
            root_module: &root,
            modules: &package_modules,
            sources: &sources,
            prelude: &prelude,
            host: &host,
            stdlib: &stdlib,
            dependencies: &[],
            transitive: &[],
            config: None,
            surface: PackageSurface::Public,
        })
        .unwrap();
    (checked.diagnostics, files)
}

/// The gate's errors of a package of `modules` (each its path and source,
/// the first the root) with `features` on: each one's module, text and
/// message, by module and position.
fn package_gate(features: Features, modules: &[(&str, &str)]) -> Vec<(String, String, String)> {
    let (diagnostics, files) = package_diagnostics(features, modules);
    let mut found: Vec<(usize, u32, String, String)> = diagnostics
        .iter()
        .filter(|d| d.message.ends_with(GATE))
        .map(|d| {
            let module = files.iter().position(|file| *file == d.span.file).unwrap();
            (
                module,
                d.span.start,
                spanned(modules[module].1, d).to_string(),
                d.message.clone(),
            )
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .map(|(module, _, text, message)| (modules[module].0.to_string(), text, message))
        .collect()
}

#[test]
fn an_overload_set_across_modules_is_one_error_in_each_module_that_declares_it() {
    let namespaces = NONE.with(Feature::Namespaces);
    // Its signatures in two modules: one error in each, at that module's
    // own signature (the second module's, past the first's end, is no
    // range of the first's).
    let padding = "// padding\n".repeat(20);
    let second = format!(
        "{padding}declare global {{ function gf(x: string): void; }}\nexport const b = 1;\n"
    );
    assert_eq!(
        package_gate(
            namespaces,
            &[
                (
                    "lib",
                    "import \"./b\";\ndeclare global { function gf(x: number): void; }\nexport function lib(): void { gf(1); }\n",
                ),
                ("b", &second),
            ],
        ),
        [
            (
                "lib".to_string(),
                "function gf(x: number): void;".to_string(),
                OVERLOADS.to_string()
            ),
            (
                "b".to_string(),
                "function gf(x: string): void;".to_string(),
                OVERLOADS.to_string()
            ),
        ]
    );
    // Its signatures in one module: a module that only calls it has none.
    assert_eq!(
        package_gate(
            namespaces,
            &[
                (
                    "lib",
                    "import { b } from \"./b\";\ndeclare global { function gf(x: number): void; function gf(x: string): void; }\nexport const a = b;\n",
                ),
                ("b", "gf(1);\nexport const b = 1;\n"),
            ],
        ),
        [(
            "lib".to_string(),
            "function gf(x: number): void;".to_string(),
            OVERLOADS.to_string()
        )]
    );
    // A namespace inside a string-named ambient module is one: the module
    // is no namespace of its own (row `ambient-declarations`').
    assert_eq!(
        package_gate(
            NONE,
            &[(
                "lib",
                "declare module \"m\" { namespace N { export const x: number; } }\nexport const a = 1;\n"
            )]
        ),
        [(
            "lib".to_string(),
            "namespace N".to_string(),
            NAMESPACES.to_string()
        )]
    );
    // A global augmentation is a namespace.
    assert_eq!(
        package_gate(
            NONE,
            &[(
                "lib",
                "declare global { function gg(): void; }\nexport const a = 1;\n"
            )]
        ),
        [(
            "lib".to_string(),
            "declare global".to_string(),
            NAMESPACES.to_string()
        )]
    );
}

#[test]
fn a_features_error_says_why_only_where_the_runtime_lacks_the_construct() {
    let note = |feature: Feature, source: &str| -> String {
        let off = diagnostics(Features::ALL.without(feature), source);
        let error = off.iter().find(|d| d.message.ends_with(GATE)).unwrap();
        error.help[0].clone()
    };
    assert_eq!(
        note(
            Feature::Labels,
            "outer: for (let i = 0; i < 2; i++) { break outer; }\n"
        ),
        "this build of the compiler has the Cargo feature `labels` off (`docs/divergences.md` §3)"
    );
    assert_eq!(
        note(Feature::ClassValues, "type T = new () => object;\n"),
        "this build of the compiler has the Cargo feature `class-values` off (`docs/divergences.md` §3)"
    );
    assert_eq!(
        note(
            Feature::Async,
            "export async function f(): Promise<number> { return 1; }\n"
        ),
        "this build of the compiler has the Cargo feature `async` off: the runtime does not run async functions and `await` yet (`docs/divergences.md` §3)"
    );
}

#[test]
fn a_chain_of_tagged_templates_behind_long_trivia_is_walked_in_linear_time() {
    // Each tagged template of the chain starts where the one it is the tag
    // of starts, behind the same comment: its trivia is skipped once.
    let program = |trivia: usize, chain: usize| {
        format!(
            "function t(s: TemplateStringsArray): any {{ return t; }}\nconst v = /*{}*/ t{};\nconsole.log(v);\n",
            " ".repeat(trivia),
            "``".repeat(chain)
        )
    };
    let time = |source: &str| {
        let started = std::time::Instant::now();
        let _ = diagnostics(NONE, source);
        started.elapsed()
    };
    let (trivia, chain) = (2_000_000, 4_000);
    let parts = time(&program(trivia, 0)) + time(&program(0, chain));
    let whole = time(&program(trivia, chain));
    assert!(
        whole < parts * 10 + std::time::Duration::from_secs(1),
        "{whole:?} against {parts:?}"
    );
}

#[test]
fn a_require_not_called_leaves_the_call_around_it_to_the_lowering() {
    // `require` as an argument, the left of a comma, or the receiver of a
    // member other than `call`, `apply` and `bind`: rejected at itself, and
    // the generator beside it is refused as it is without it.
    let generator = "function* (): Iterator<number> { yield 1; }";
    let declarations = "function foo(a: unknown, b: unknown): number { return 1; }\nfunction require(x: unknown): number { return 1; }\n";
    for call in [
        format!("foo(require, {generator})"),
        format!("(require, foo)({generator}, 1)"),
        format!("(require as any).foo({generator})"),
    ] {
        let source = format!("{declarations}const v = {call};\nconsole.log(v);\n");
        let all = diagnostics(Features::ALL, &source);
        assert!(
            all.iter().any(|d| d.message == REQUIRE),
            "{source}: {all:#?}"
        );
        let note = common::runtime_note("generators", "generators");
        for refused in ["*", "yield 1"] {
            assert!(
                all.iter().any(|d| d.message.starts_with(REFUSAL)
                    && spanned(&source, d) == refused
                    && d.help.contains(&note)),
                "{source}: {refused}: {all:#?}"
            );
        }
    }
}

#[test]
fn an_overload_set_over_many_modules_is_decided_once() {
    // One set whose signatures are one in each of many modules, against
    // the same set in one module beside as many modules: the set is decided
    // once for the program, not once in each module that holds part of it.
    let modules = 16_000;
    let package = |spread: bool| {
        let mut root = String::new();
        for i in 0..modules {
            let _ = writeln!(root, "import \"./m{i}\";");
        }
        if !spread {
            root.push_str("declare global {\n");
            for i in 0..modules {
                let _ = writeln!(root, "  function gf(x: \"k{i}\"): void;");
            }
            root.push_str("}\n");
        }
        root.push_str("export const a = 1;\n");
        let mut all = vec![("lib".to_string(), root)];
        for i in 0..modules {
            let text = if spread {
                format!(
                    "declare global {{ function gf(x: \"k{i}\"): void; }}\nexport const b{i} = 1;\n"
                )
            } else {
                format!("export const b{i} = 1;\n")
            };
            all.push((format!("m{i}"), text));
        }
        all
    };
    let time = |spread: bool| {
        let modules = package(spread);
        let started = std::time::Instant::now();
        let (diagnostics, _) = package_diagnostics(NONE.with(Feature::Namespaces), &modules);
        let elapsed = started.elapsed();
        let overloads = diagnostics
            .iter()
            .filter(|d| d.message == OVERLOADS)
            .count();
        (elapsed, overloads)
    };
    let (together, one) = time(false);
    let (spread, each) = time(true);
    assert_eq!((one, each), (1, modules));
    assert!(
        spread < together * 9 / 5 + std::time::Duration::from_millis(300),
        "{spread:?} against {together:?}"
    );
}

#[test]
fn references_over_many_modules_are_decided_in_linear_time() {
    // References to `Function` in each of many modules, the global
    // declared in the last: whether it is the caller's is decided once per
    // symbol, not by a search of the files at each reference; against the
    // same references to a name the gate does not read.
    let modules = 16_000;
    let package = |name: &str| {
        let mut root = String::new();
        for i in 0..modules {
            let _ = writeln!(root, "import \"./m{i}\";");
        }
        root.push_str("export const a = 1;\n");
        let mut all = vec![("lib".to_string(), root)];
        let references = [name; 12].join(", ");
        for i in 0..modules {
            let mut text = format!("export const b{i} = [{references}];\n");
            if i + 1 == modules {
                let _ = writeln!(text, "declare global {{ const {name}: number; }}");
            }
            all.push((format!("m{i}"), text));
        }
        all
    };
    let time = |name: &str| {
        let modules = package(name);
        let started = std::time::Instant::now();
        let (diagnostics, _) = package_diagnostics(Features::ALL, &modules);
        let elapsed = started.elapsed();
        let rejected = diagnostics
            .iter()
            .filter(|d| d.message == EVALUATION)
            .count();
        (elapsed, rejected)
    };
    let (other, none) = time("Fxnction");
    let (function, own) = time("Function");
    // (The caller's own `Function` is no runtime evaluation.)
    assert_eq!((none, own), (0, 0));
    assert!(
        function < other * 9 / 5 + std::time::Duration::from_millis(300),
        "{function:?} against {other:?}"
    );
}

#[test]
fn an_omitted_argument_is_the_pins_error_alone() {
    // The parser's hole of an argument list is no array literal's.
    let source = "function f(...a: number[]): number { return 1; }\nconst v = f(1, , 2);\nconst w = new Array<number>(1, , 2);\nconsole.log(v, w);\n";
    assert_gate(Features::ALL, source, &[]);
    let all = diagnostics(Features::ALL, source);
    assert_eq!(
        all.iter()
            .filter(|d| d.message == "Argument expression expected.")
            .count(),
        2,
        "{all:#?}"
    );
}

#[test]
fn the_holes_of_one_chain_of_nested_literals_are_decided_alike() {
    // A pattern's literals nested through a spread, a parenthesis and
    // another literal, several holes each: none is an error.
    assert_gate(
        Features::ALL,
        "let a = 0;\nlet b = 0;\n[[, a], , [, , b]] = [[1, 2], 3, [4, 5, 6]];\n[...[, a]] = [1, 2];\nconsole.log(a, b);\n",
        &[],
    );
    // The same shapes as values: each hole is one, at every level.
    assert_gate(
        Features::ALL,
        "const v = [[, 1], , [([, , 2])]];\nconsole.log(...[, 3]);\nconsole.log(v);\n",
        &[
            (",", HOLE),
            (",", HOLE),
            (",", HOLE),
            (",", HOLE),
            (",", HOLE),
        ],
    );
}

#[test]
fn a_regular_expressions_constructs_are_rejected_at_their_text() {
    // (Each construct's own table is `gate::regex_syntax`'s unit test; the
    // parity crate holds it to the engine.)
    let source = "const é = \"é\";\nconst a = /(é)(?=b)\\1(?!c)[a[]/dg;\nconst b = \"x\".replace(/\\y/, é);\nconsole.log(a, b);\n";
    assert_gate(
        NONE,
        source,
        &[
            ("(?=", REGEX),
            ("\\1", REGEX),
            ("[", REGEX),
            ("d", REGEX),
            ("\\y", REGEX),
        ],
    );
    let all = diagnostics(NONE, source);
    assert_eq!(
        all[0].help,
        [
            "this build of the compiler has the Cargo feature `regex-features` off: the runtime does not run this regular-expression syntax yet (`docs/divergences.md` §3)",
            "`(?=` is a lookahead assertion",
            "match the text after it too and read the part before it from a capture group, or test a second expression in code",
        ]
    );
    assert_eq!(all[3].help[1], "`d` is the flag of match indices");
    // On, the pattern is TypeScript's.
    assert!(diagnostics(Features::ALL, source).is_empty());
}

#[test]
fn a_regular_expression_the_engine_runs_or_the_pin_rejects_is_none_of_the_gates() {
    for source in [
        "console.log(/^(?:[a-z\\d_-]+\\.)*(?<n>\\w{2,})\\/[^\\]]+$/giu.test(\"a\"));\n",
        // A pattern in a string is the runtime's `SyntaxError`.
        "console.log(new RegExp(\"(?=a)\"));\n",
        "console.log(\"/(?=a)/\", `/(?=a)/`);\n",
    ] {
        assert!(diagnostics(NONE, source).is_empty(), "{source}");
    }
    // The pin's error within the literal is its only one; beside it, the
    // gate's.
    let source = "console.log(/(?=a)(?<b>x)\\k<c>/u, /(?=a)/);\n";
    let all = diagnostics(NONE, source);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(!all[0].message.ends_with(GATE), "{all:?}");
    assert_eq!(all[1].message, REGEX);
}

#[test]
fn a_long_regular_expression_is_walked_in_linear_time() {
    let mut source = String::from("console.log(/");
    for index in 0..60_000 {
        write!(source, "(?<n{index}>[a-z]\\u0041{{2}})").unwrap();
    }
    source.push_str("(?=x)/);\n");
    let started = std::time::Instant::now();
    assert_gate(NONE, &source, &[("(?=", REGEX)]);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}
