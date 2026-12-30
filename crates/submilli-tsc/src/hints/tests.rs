//! Tests of the member and name hints on checked programs (DIA-002).

use submilli_front_end::{FileId, PackageDeclaration};

use super::CANDIDATES;
use crate::diagnostic::{Diagnostic, Help};

const FILE: FileId = FileId(0);

/// The diagnostics of the script `source`, structured.
pub(crate) fn structured(source: &str) -> Vec<Diagnostic> {
    structured_with(source, &[])
}

/// [`structured`] with the features on by default.
pub(super) fn structured_default(source: &str) -> Vec<Diagnostic> {
    structured_in(source, &[], &[], super::repairs::tests::DEFAULT)
}

/// [`structured`] with the caller's packages `extra` loaded too.
fn structured_with(source: &str, extra: &[PackageDeclaration]) -> Vec<Diagnostic> {
    structured_in(source, extra, &[], crate::features::Features::ALL)
}

/// [`structured_with`] with the packages `transitive` that only the
/// caller's packages depend on, and `features` on.
fn structured_in(
    source: &str,
    extra: &[PackageDeclaration],
    transitive: &[&PackageDeclaration],
    features: crate::features::Features,
) -> Vec<Diagnostic> {
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    packages.extend(extra);
    let (tree, _) = crate::SyntaxTree::parse(source, FILE).unwrap();
    crate::compile_thread::run("dia002-test", || {
        crate::typechecker::infer::infer_script_structured(
            None, source, "main", &tree, &packages, transitive, None, features,
        )
    })
    .unwrap()
    .unwrap()
    .1
}

/// Each diagnostic of `source` of the code `code` (`TS2339`), with its
/// helps as `[kind] text`.
fn hints(source: &str, code: &str) -> Vec<Vec<String>> {
    structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(|diagnostic| {
            diagnostic
                .help
                .iter()
                .map(|help| format!("[{}] {}", help.kind(), help.text()))
                .collect()
        })
        .collect()
}

/// The check alone of `source`, the program [`checked_hints`] checks
/// with nothing after the check (no hint, no rule): the number of the
/// pin's diagnostics. A timing control: a suppression directive hides no
/// error in `submilli` mode (O-10), so the control is the same program's
/// check, not one with its errors hidden.
pub(super) fn checked_alone(source: &str) -> usize {
    let source = source.to_string();
    crate::compile_thread::run("prf002-check-alone", move || {
        let fs = crate::memory_fs::MemoryFs::new([("/main.ts".to_string(), source)]);
        let options = crate::command_line::runtime_program_options(
            vec!["/main.ts".to_string()],
            "/",
            std::rc::Rc::new(fs),
            &submilli_tsc_core::hashing::KeyedState::for_tests(),
        )
        .unwrap();
        crate::boundary::check_program(options, |_, diagnostics| diagnostics.len()).unwrap()
    })
    .unwrap()
}

/// [`hints`] of the check alone (the command line's: no lowering, whose
/// own work a timing of the hints should not count).
pub(super) fn checked_hints(source: &str, code: &str) -> Vec<Vec<String>> {
    let source = source.to_string();
    let diagnostics = crate::compile_thread::run("dia002-check", move || {
        let fs = crate::memory_fs::MemoryFs::new([("/main.ts".to_string(), source)]);
        crate::command_line::check(
            vec!["/main.ts".to_string()],
            "/",
            std::rc::Rc::new(fs),
            &submilli_tsc_core::hashing::KeyedState::for_tests(),
            |_, _, checked| checked.diagnostics.clone(),
        )
    })
    .unwrap()
    .unwrap();
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(|diagnostic| {
            diagnostic
                .help
                .iter()
                .map(|help| format!("[{}] {}", help.kind(), help.text()))
                .collect()
        })
        .collect()
}

/// The helps of the one diagnostic of `code` in `source`.
fn one(source: &str, code: &str) -> Vec<String> {
    let mut all = hints(source, code);
    assert_eq!(all.len(), 1, "one {code} in {source}: {all:?}");
    all.pop().unwrap()
}

/// Whether one of `helps` starts with `[kind]` and holds `text`.
fn has(helps: &[String], kind: &str, text: &str) -> bool {
    let prefix = format!("[{kind}] ");
    helps
        .iter()
        .any(|help| help.starts_with(&prefix) && help.contains(text))
}

/// Whether `helps` is the general note of `code` alone (`advice`): no help
/// of the program's own.
pub(super) fn is_advice(helps: &[String], code: i32) -> bool {
    let note = super::advice::note(code, &[]).unwrap();
    let start = note.split('…').next().unwrap();
    matches!(helps, [only] if only.starts_with(&format!("[note] {start}")))
}

fn kinds(helps: &[String]) -> Vec<&str> {
    helps
        .iter()
        .map(|help| help.get(1..help.find(']').unwrap()).unwrap())
        .collect()
}

#[test]
fn a_member_access_lists_the_receivers_members_methods_first_and_its_declaration() {
    let helps = one(
        "interface Box { width: number; height: number; area(): number; scale(by: number): Box; }\n\
         declare const b: Box;\nb.wdth;\n",
        "TS2551",
    );
    assert_eq!(
        helps,
        [
            "[did_you_mean] did you mean `width`?",
            "[candidates] members: area(), scale(), width, height",
            "[declaration] interface Box {\n  width: number;\n  height: number;\n  area(): number;\n  scale(by: number): Box;\n}",
        ]
    );
}

#[test]
fn the_list_is_capped_with_the_total() {
    let fields: String = (0..30).map(|i| format!("f{i:02}: number; ")).collect();
    let helps = one(
        &format!("interface Many {{ {fields} }}\ndeclare const m: Many;\nm.zzzzzz;\n"),
        "TS2339",
    );
    let list = helps
        .iter()
        .find(|help| help.starts_with("[candidates]"))
        .unwrap();
    assert!(list.ends_with("(30)"), "{list}");
    assert_eq!(list.matches(", ").count(), CANDIDATES - 1, "{list}");
    // Fewer than the cap: no total.
    let helps = one("declare const o: { a: number };\no.zz;\n", "TS2339");
    assert!(has(&helps, "candidates", "members: a"));
    assert!(!helps.iter().any(|help| help.ends_with(')')), "{helps:?}");
}

#[test]
fn every_form_of_a_member_read_names_its_receiver() {
    let object = "interface User { name: string }\ndeclare const u: User;\n";
    // An element access by a literal key.
    assert!(has(
        &one(&format!("{object}u[\"nme\"];\n"), "TS2551"),
        "candidates",
        "name"
    ));
    // A qualified name in a type query.
    assert!(has(
        &one(&format!("{object}type T = typeof u.nme;\n"), "TS2551"),
        "candidates",
        "name"
    ));
    // An indexed access type.
    assert!(has(
        &one(&format!("{object}type T = User[\"nope\"];\n"), "TS2339"),
        "declaration",
        "interface User"
    ));
    // A binding element, by its name and by its property name.
    assert!(has(
        &one(&format!("{object}const {{ nme }} = u;\n"), "TS2339"),
        "candidates",
        "name"
    ));
    assert!(has(
        &one(&format!("{object}const {{ nme: n }} = u;\n"), "TS2339"),
        "candidates",
        "name"
    ));
    // A narrowed receiver: the members of the type the check read.
    let helps = one(
        "declare const v: { a: number } | string;\nif (typeof v !== \"string\") { v.zz; }\n",
        "TS2339",
    );
    assert!(has(&helps, "candidates", "members: a"), "{helps:?}");
}

#[test]
fn the_pins_suggestion_is_kept_and_an_equivalent_stands_in_for_none() {
    // The pin's TS2551 suggestion.
    assert!(has(
        &one("const s = \"x\";\ns.lenth;\n", "TS2551"),
        "did_you_mean",
        "`length`"
    ));
    // A name from another language: `add` of a `Map` is `set`, of an
    // array `push`; `contains` of a string `includes`.
    assert!(has(
        &one(
            "const m = new Map<string, number>();\nm.add(\"a\", 1);\n",
            "TS2339"
        ),
        "did_you_mean",
        "`set`"
    ));
    assert!(has(
        &one("const a: number[] = [];\na.add(1);\n", "TS2339"),
        "did_you_mean",
        "`push`"
    ));
    assert!(has(
        &one("const s = \"x\";\ns.contains(\"y\");\n", "TS2339"),
        "did_you_mean",
        "`includes`"
    ));
    // No equivalent and nothing near: no suggestion.
    let helps = one("declare const o: { a: number };\no.unrelated;\n", "TS2339");
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
}

#[test]
fn a_static_read_through_an_instance_is_rewritten_to_the_class() {
    let source =
        "class Box<T> { static kind = \"box\"; v!: T; }\nconst b = new Box<number>();\nb.kind;\n";
    let diagnostics = structured(source);
    let diagnostic = diagnostics
        .iter()
        .find(|d| d.code.to_string() == "TS2576")
        .unwrap();
    let [
        Help::Rewrite {
            span,
            replacement,
            label,
        },
    ] = diagnostic.help.as_slice()
    else {
        panic!("{:?}", diagnostic.help);
    };
    // The whole access, its receiver the class's bare name.
    assert_eq!(replacement, "Box.kind");
    assert_eq!(
        label,
        "`kind` is a static member of `Box`: read it through the class"
    );
    let start = source.rfind("b.kind").unwrap();
    assert_eq!((span.start as usize, span.end as usize), (start, start + 6));
    // An element access keeps its key.
    let source = "class Box { static kind = \"box\"; }\nconst b = new Box();\nb[\"kind\"];\n";
    let diagnostics = structured(source);
    let diagnostic = diagnostics
        .iter()
        .find(|d| d.code.to_string() == "TS2576")
        .unwrap();
    assert!(
        matches!(diagnostic.help.as_slice(), [Help::Rewrite { replacement, .. }] if replacement == "Box[\"kind\"]"),
        "{:?}",
        diagnostic.help
    );
    // An access over lines: the receiver alone.
    let source = "class Box { static kind = \"box\"; }\nconst b = new Box();\nb\n  .kind;\n";
    let diagnostics = structured(source);
    let diagnostic = diagnostics
        .iter()
        .find(|d| d.code.to_string() == "TS2576")
        .unwrap();
    assert!(
        matches!(diagnostic.help.as_slice(), [Help::Rewrite { replacement, .. }] if replacement == "Box"),
        "{:?}",
        diagnostic.help
    );
}

#[test]
fn a_construct_written_as_a_member_names_new() {
    assert!(has(
        &one("Uint8Array.new(3);\n", "TS2339"),
        "note",
        "construct with `new Uint8Array(…)`"
    ));
    // A receiver that constructs nothing: no such note.
    let helps = one("declare const o: { a: number };\no.new;\n", "TS2339");
    assert!(!has(&helps, "note", "construct"), "{helps:?}");
}

#[test]
fn an_instance_member_read_on_its_class_says_so() {
    let source = "class Counter { value = 0; static origin = 1; }\n";
    let helps = one(&format!("{source}Counter.value;\n"), "TS2339");
    assert!(has(
        &helps,
        "note",
        "`value` is an instance member of `Counter`, not a static"
    ));
    // The class's statics, with `static`, and not `prototype`.
    assert!(
        has(
            &helps,
            "declaration",
            "class Counter {\n  static origin: number;\n  value: number;\n}"
        ),
        "{helps:?}"
    );
    assert!(
        !helps.iter().any(|help| help.contains("prototype")),
        "{helps:?}"
    );
    // A member of neither: no note.
    let helps = one(&format!("{source}Counter.other;\n"), "TS2339");
    assert!(!has(&helps, "note", "instance member"), "{helps:?}");
}

#[test]
fn a_union_receiver_is_narrowed_first_to_a_member_that_has_it() {
    let source = "interface Circle { kind: \"c\"; radius: number }\ninterface Square { kind: \"s\"; side: number }\n\
                  declare const s: Circle | Square;\n";
    let helps = one(&format!("{source}s.radius;\n"), "TS2339");
    assert!(
        has(
            &helps,
            "note",
            "narrow `Circle | Square` to one member first"
        ),
        "{helps:?}"
    );
    assert!(has(&helps, "note", "`\"radius\" in value`"), "{helps:?}");
    // The first member that lacks it, lifted; the union itself is not.
    assert!(has(&helps, "declaration", "interface Square"), "{helps:?}");
    assert!(!has(&helps, "declaration", "interface Circle"), "{helps:?}");
    assert!(has(&helps, "candidates", "members: kind"), "{helps:?}");
    // No member has it: no narrowing, and no declaration of a union.
    let helps = one(&format!("{source}s.nothing;\n"), "TS2339");
    assert!(!has(&helps, "note", "narrow"), "{helps:?}");
    assert!(!has(&helps, "declaration", ""), "{helps:?}");
}

#[test]
fn members_a_program_cannot_name_are_left_out() {
    // A private member outside its class; inside it, it is listed.
    let class = "class Safe { private secret = 1; open = 2; #hidden = 3;\n  peek(other: Safe) { return other.secrt; }\n}\n";
    let source = format!("{class}new Safe().secrt;\n");
    let inside = one(&source, "TS2551");
    assert!(has(&inside, "candidates", "secret"), "{inside:?}");
    let outside = one(&source, "TS2339");
    assert!(!has(&outside, "candidates", "secret"), "{outside:?}");
    // The declaration shows it, marked: a program reads why it may not.
    assert!(
        has(&outside, "declaration", "  private secret: number;"),
        "{outside:?}"
    );
    for helps in [inside, outside] {
        assert!(
            !helps.iter().any(|help| help.contains("hidden")),
            "{helps:?}"
        );
    }
}

#[test]
fn a_receiver_only_the_checker_may_name_gets_no_hints() {
    // `Symbol` is STC0027's; its constructor's members are the checker's.
    let found = structured("const a = Symbol.nothing;\n");
    let missing = found
        .iter()
        .find(|d| d.code.to_string() == "TS2339")
        .unwrap();
    // (Its one help is I-038's note that it follows from the STC0027.)
    assert!(
        matches!(missing.help.as_slice(), [Help::Note { text }] if text.starts_with("this error follows from")),
        "{:?}",
        missing.help
    );
    // A receiver of the program's gets them.
    assert!(!one("const o = { a: 1 };\no.nothing;\n", "TS2339").is_empty());
}

#[test]
fn a_member_name_that_is_no_identifier_is_quoted() {
    let helps = one(
        "declare const o: { \"two words\": number; ok: number };\no.zz;\n",
        "TS2339",
    );
    assert!(has(&helps, "candidates", "\"two words\""), "{helps:?}");
    let helps = one(
        "interface Odd { \"two words\": number; ok: number }\ndeclare const o: Odd;\no.zz;\n",
        "TS2339",
    );
    assert!(
        has(&helps, "declaration", "  \"two words\": number;"),
        "{helps:?}"
    );
}

#[test]
fn a_declaration_shows_doc_summaries_optional_readonly_and_overloads() {
    let source = "interface Api {\n  /** The id.\n   * More text. */\n  readonly id: number;\n  tag?: string;\n  get(key: string): number;\n  get(key: number): string;\n}\n\
                  declare const a: Api;\na.zz;\n";
    let helps = one(source, "TS2339");
    let declaration = helps
        .iter()
        .find(|help| help.starts_with("[declaration]"))
        .unwrap();
    assert_eq!(
        declaration,
        "[declaration] interface Api {\n  /** The id. More text. */\n  readonly id: number;\n  tag?: string;\n  get(key: string): number;\n  get(key: number): string;\n}"
    );
}

#[test]
fn a_type_aliass_declaration_names_the_alias() {
    let helps = one(
        "type Point = { x: number; y: number };\ndeclare const p: Point;\np.z;\n",
        "TS2339",
    );
    assert!(
        has(
            &helps,
            "declaration",
            "type Point = {\n  x: number;\n  y: number;\n}"
        ),
        "{helps:?}"
    );
    // An anonymous object type has no declaration.
    let helps = one("declare const p: { x: number };\np.z;\n", "TS2339");
    assert!(!has(&helps, "declaration", ""), "{helps:?}");
}

#[test]
fn a_tuple_has_no_declaration_to_lift() {
    // A tuple's reference is of no interface: its members, no header.
    let helps = one("const t: [number, string] = [1, \"a\"];\nt.zz;\n", "TS2339");
    assert!(has(&helps, "candidates", "length"), "{helps:?}");
    assert!(!has(&helps, "declaration", ""), "{helps:?}");
}

#[test]
fn a_large_declaration_is_cut() {
    let fields: String = (0..3000)
        .map(|i| format!("field_number_{i}: number; "))
        .collect();
    let helps = one(
        &format!("interface Big {{ {fields} }}\ndeclare const b: Big;\nb.zz;\n"),
        "TS2339",
    );
    let declaration = helps
        .iter()
        .find(|help| help.starts_with("[declaration]"))
        .unwrap();
    assert!(
        declaration.ends_with("  …\n}"),
        "{}",
        declaration.get(declaration.len() - 60..).unwrap()
    );
    assert!(declaration.len() < 70 * 1024, "{}", declaration.len());
}

#[test]
fn an_unknown_name_lists_the_names_in_scope_of_its_meaning() {
    let helps = one(
        "const total = 1;\ntype Totals = number;\nconsole.log(totl);\n",
        "TS2552",
    );
    assert_eq!(
        helps.first().unwrap(),
        "[did_you_mean] did you mean `total`?"
    );
    let list = helps
        .iter()
        .find(|help| help.starts_with("[candidates] names: total,"))
        .unwrap();
    // A value is read: no type of the program, no type keyword.
    assert!(
        !list.contains("Totals") && !list.contains("number"),
        "{list}"
    );
    // A type is read: the types and the type keywords, no value.
    let helps = one(
        "const total = 1;\ntype Totals = number;\nlet t: Totls;\n",
        "TS2552",
    );
    assert!(has(&helps, "did_you_mean", "`Totals`"), "{helps:?}");
    assert!(has(&helps, "candidates", " never,"), "{helps:?}");
    assert!(!has(&helps, "candidates", "total,"), "{helps:?}");
}

#[test]
fn a_name_is_read_as_a_type_in_an_implements_and_an_interfaces_heritage() {
    let types = "type Shape = { a: number };\nconst shapes = 1;\n";
    assert!(has(
        &one(
            &format!("{types}class C implements Shap {{ a = 1; }}\n"),
            "TS2552"
        ),
        "did_you_mean",
        "`Shape`"
    ));
    assert!(has(
        &one(&format!("{types}interface I extends Shap {{}}\n"), "TS2552"),
        "did_you_mean",
        "`Shape`"
    ));
    // A class's `extends` reads a value.
    let helps = one(
        "class Base {}\nconst Bases = 1;\nclass C extends Bas {}\n",
        "TS2552",
    );
    assert!(has(&helps, "did_you_mean", "`Base`"), "{helps:?}");
}

#[test]
fn the_checkers_own_names_are_neither_suggested_nor_listed() {
    // The pin suggests `Symbol`, which only the checker may name.
    let helps = one("Symbl;\n", "TS2552");
    assert!(
        has(&helps, "note", "`Symbol` is not available in Submilli"),
        "{helps:?}"
    );
    assert!(!has(&helps, "did_you_mean", "Symbol"), "{helps:?}");
    assert!(
        !helps
            .iter()
            .any(|help| help.contains("globalThis") || help.contains("__submilli_")),
        "{helps:?}"
    );
    // Nor an ambient module's quoted name (the runtime's packages are
    // declared as `declare module "submilli:uuid"`), even one a near
    // miss away (`"submilli:uuid"` is three edits from `submilliuuid`).
    assert!(!has(&helps, "candidates", "\""), "{helps:?}");
    let helps = one("submilliuuid;\n", "TS2304");
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
    assert!(!has(&helps, "candidates", "\""), "{helps:?}");
    // A name the pin suggests that a program may use is kept.
    assert!(has(
        &one("const value = 1;\nvalu;\n", "TS2552"),
        "did_you_mean",
        "`value`"
    ));
}

#[test]
fn a_global_the_runtime_lacks_names_its_replacement_and_answers_the_lib_advice() {
    let helps = one("const w = new WeakMap<object, number>();\n", "TS2583");
    assert!(
        has(&helps, "note", "Submilli has no `lib` option"),
        "{helps:?}"
    );
    assert!(has(&helps, "note", "use `Map<K, V>`"), "{helps:?}");
    // No near miss beside a replacement.
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
    // `Date` holds `Date.UTC` alone (INT-155, D-1108): any other use has the
    // replacement at the name, and the pin's error names that one.
    let helps = one("const d = new Date();\n", "STC0027");
    assert!(has(&helps, "note", "Temporal.Now.instant()"), "{helps:?}");
    assert!(
        has(
            &one("const d = new Date();\n", "TS2351"),
            "note",
            "this error follows from `Date` is not available in Submilli, except `Date.UTC`"
        ),
        "the pin's error"
    );
    assert!(
        has(
            &one("let d: Date;\n", "STC0027"),
            "note",
            "Temporal.ZonedDateTime"
        ),
        "as a type"
    );
    // The pin's suggestion of it is the replacement too, and no name near
    // the reference is; but at `.UTC`, which `Date` has.
    let helps = one("const n = date.now();\n", "TS2552");
    assert!(has(&helps, "note", "Temporal.Now.instant()"), "{helps:?}");
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
    assert!(!has(&helps, "candidates", "Date"), "{helps:?}");
    let helps = one("const n = date.UTC(2026);\n", "TS2552");
    assert!(has(&helps, "did_you_mean", "`Date`"), "{helps:?}");
    assert!(!has(&helps, "note", "Temporal"), "{helps:?}");
    // The type of its value is no candidate.
    let helps = one("let d: DateConstructr;\n", "TS2552");
    assert!(!has(&helps, "did_you_mean", "DateConstructor"), "{helps:?}");
    assert!(!has(&helps, "candidates", "DateConstructor"), "{helps:?}");
    // The caller's own are names as any other.
    for (source, code, name) in [
        (
            "class Date { y = 1; }\nconst d = new Dat();\n",
            "TS2552",
            "Date",
        ),
        ("class Date { y = 1; }\nlet d: Dat;\n", "TS2552", "Date"),
        // (One of the prelude's value too, a type of the caller's.)
        (
            "interface Date { y: number }\nlet d: Dat;\n",
            "TS2552",
            "Date",
        ),
        (
            "interface DateConstructor { y: number }\nlet d: DateConstructr;\n",
            "TS2552",
            "DateConstructor",
        ),
    ] {
        let helps = one(source, code);
        assert!(
            has(&helps, "did_you_mean", &format!("`{name}`")),
            "{source}{helps:?}"
        );
        assert!(has(&helps, "candidates", name), "{source}{helps:?}");
        assert!(!has(&helps, "note", "Temporal"), "{source}{helps:?}");
    }
    // TypeScript's advice to install `@types`.
    let helps = one("require(\"x\");\n", "TS2591");
    assert!(has(&helps, "note", "no `@types` packages"), "{helps:?}");
}

#[test]
fn a_name_a_package_exports_is_imported() {
    let helps = one("const id = v4();\n", "TS2304");
    assert!(
        has(
            &helps,
            "rewrite",
            "`v4` is exported by `submilli:uuid`: import it: `import { v4 } from \"submilli:uuid\";`"
        ),
        "{helps:?}"
    );
    // A module's name read as its namespace: one namespace import.
    let helps = one("const id = uuid.v4();\n", "TS2304");
    let imports: Vec<&String> = helps
        .iter()
        .filter(|help| help.starts_with("[rewrite]"))
        .collect();
    assert_eq!(
        imports,
        [
            "[rewrite] `uuid` is a module: import it first: `import * as uuid from \"submilli:uuid\";`"
        ]
    );
    // Read by an element access, the same; as its key, no namespace.
    let helps = one("const id = uuid[\"v4\"]();\n", "TS2304");
    assert!(
        has(
            &helps,
            "rewrite",
            "`uuid` is a module: import it first: `import * as uuid from \"submilli:uuid\";`"
        ),
        "{helps:?}"
    );
    let helps = one("const o = { a: 1 };\nconst k = o[uuid];\n", "TS2304");
    assert!(!has(&helps, "rewrite", "import * as uuid"), "{helps:?}");
    // The module's import is the repair: no near miss beside it (`uid`
    // is one edit away; the pin's TS2552 names it in its message).
    let helps = one("const uid = 1;\nconst id = uuid.v4();\n", "TS2552");
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
    assert!(has(&helps, "rewrite", "import * as uuid"), "{helps:?}");
    // Read as a value, not its namespace: the near miss.
    let helps = one("const uid = 1;\nconst id = uuid;\n", "TS2552");
    assert!(has(&helps, "did_you_mean", "`uid`"), "{helps:?}");
}

#[test]
fn an_import_is_of_the_meaning_the_name_is_read_in() {
    // `submilli:url` exports the type `Query`, no value of it.
    let helps = one("let q: Query;\n", "TS2304");
    assert!(
        has(
            &helps,
            "rewrite",
            "`import { Query } from \"submilli:url\";`"
        ),
        "{helps:?}"
    );
    let helps = one("const q = Query;\n", "TS2304");
    assert!(!has(&helps, "rewrite", ""), "{helps:?}");
    // A namespace is read: only namespaces are listed, and no import.
    let helps = one("let a: Foo.Bar;\n", "TS2503");
    assert_eq!(helps, ["[candidates] names: Math, Temporal"]);
}

#[test]
fn a_member_the_pin_sends_to_a_later_lib_answers_its_advice() {
    let helps = one("\"x\".bold();\n", "TS2550");
    assert!(
        has(
            &helps,
            "note",
            "Submilli has no `lib` option: no library adds `bold` to `\"x\"`, whose members are those its declarations give it"
        ),
        "{helps:?}"
    );
    // TS2339 has no such advice.
    let helps = one("\"x\".nothing();\n", "TS2339");
    assert!(!has(&helps, "note", "`lib`"), "{helps:?}");
}

#[test]
fn a_built_ins_declaration_carries_the_runtimes_doc_summaries() {
    let helps = one("[1].lenght;\n", "TS2551");
    assert!(
        has(
            &helps,
            "declaration",
            "  /** The number of elements in the array."
        ),
        "{helps:?}"
    );
}

/// The runtime's `submilli:uuid` declared again as the package `name`,
/// its `v4` named `four` instead.
fn uuid_as(name: &str, four: &str) -> PackageDeclaration {
    let json = include_str!("../../declarations/stdlib/14-submilli-uuid.json")
        .replace("submilli:uuid", name)
        .replace("v4", four);
    serde_json::from_str(&json).unwrap()
}

#[test]
fn an_import_is_suggested_from_the_packages_the_runtime_would() {
    let packages = [
        uuid_as("@acme/ids", "finalizer"),
        uuid_as("plain-ids", "w4"),
    ];
    let found = structured_with(
        "const a = v7();\nconst b = finalizer();\nconst c = w4();\n",
        &packages,
    );
    let imports = |name: &str| -> Vec<String> {
        found
            .iter()
            .find(|d| d.message == format!("Cannot find name '{name}'."))
            .unwrap()
            .help
            .iter()
            .filter_map(|help| match help {
                Help::Rewrite { replacement, .. } => Some(replacement.clone()),
                _ => None,
            })
            .collect()
    };
    // Each package that exports it, in package order.
    assert_eq!(
        imports("v7"),
        [
            "import { v7 } from \"@acme/ids\";\n",
            "import { v7 } from \"submilli:uuid\";\n"
        ]
    );
    // A package's `finalizer` is no import (upstream's `add_package`).
    assert_eq!(imports("finalizer"), Vec::<String>::new());
    // Nor a package of neither an `@` nor a `submilli:` name.
    assert_eq!(imports("w4"), Vec::<String>::new());
}

#[test]
fn an_import_goes_after_a_hashbang_line() {
    let source = "#!/usr/bin/env submilli\nconst id = v4();\n";
    let diagnostics = structured(source);
    let diagnostic = diagnostics
        .iter()
        .find(|d| d.code.to_string() == "TS2304")
        .unwrap();
    let span = diagnostic
        .help
        .iter()
        .find_map(|help| match help {
            Help::Rewrite { span, .. } => Some(*span),
            _ => None,
        })
        .unwrap();
    let line = source.find('\n').unwrap() + 1;
    assert_eq!((span.start as usize, span.end as usize), (line, line));
    let without = structured("const id = v4();\n");
    let span = without[0]
        .help
        .iter()
        .find_map(|help| match help {
            Help::Rewrite { span, .. } => Some(*span),
            _ => None,
        })
        .unwrap();
    assert_eq!((span.start, span.end), (0, 0));
}

#[test]
fn other_codes_get_no_member_hints() {
    let helps = one("const n: number = \"x\";\n", "TS2322");
    assert!(is_advice(&helps, 2322), "{helps:?}");
    assert_eq!(
        kinds(&one(
            "declare const o: { a: number };\no.bbbbbb;\n",
            "TS2339"
        )),
        ["candidates"]
    );
}

#[test]
fn the_hints_of_a_program_share_one_budget() {
    // 600 misses on a type of 4,000 members: each reads them, so the
    // budget runs out well before the last, which then has none; the
    // first has its hints. The whole stays well inside a second.
    let fields: String = (0..4000).map(|i| format!("member{i}: number; ")).collect();
    let reads: String = (0..600).map(|i| format!("w.missing{i};\n")).collect();
    let source = format!("interface Wide {{ {fields} }}\ndeclare const w: Wide;\n{reads}");
    let started = std::time::Instant::now();
    let all = hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 600);
    assert!(!all[0].is_empty());
    assert!(all[599].is_empty(), "{:?}", all[599]);
    // The one the budget ran out in gets none: each has all its hints
    // (the first's kinds) or none.
    let full = kinds(&all[0]);
    for helps in &all {
        assert!(helps.is_empty() || kinds(helps) == full, "{helps:?}");
    }
    // (Release: under a second.)
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn the_names_in_scope_are_charged_to_the_budget() {
    // 2,000 unknown names among 3,000 names in scope: each lists them,
    // so the last ones get no hints, and the whole is bounded.
    let locals: String = (0..3000)
        .map(|i| format!("const local{i} = {i};\n"))
        .collect();
    let reads: String = (0..2000).map(|i| format!("unknown{i};\n")).collect();
    let started = std::time::Instant::now();
    let all = hints(&format!("{locals}{reads}"), "TS2304");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 2000);
    assert!(!all[0].is_empty());
    assert!(all[1999].is_empty(), "{:?}", all[1999]);
    // (Release: under a second.)
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

/// One program per code, and the golden of its diagnostics' structured
/// help (`hints.txt`): the code, the message, then each help's kind and
/// text.
const GOLDEN_PROGRAMS: [(&str, &str); 17] = [
    (
        "TS2339",
        "const m = new Map<string, number>();\nm.add(\"a\", 1);\n",
    ),
    (
        "TS2551",
        "interface Point { x: number; y: number; norm(): number }\ndeclare const p: Point;\np.nrm();\n",
    ),
    ("TS2550", "\"text\".bold();\n"),
    (
        "TS2576",
        "class Box { static kind = \"box\"; }\nconst b = new Box();\nb.kind;\n",
    ),
    ("TS2304", "const id = v4();\n"),
    ("TS2552", "const count = 1;\nconsole.log(cout);\n"),
    ("TS2503", "let a: Nowhere.Instant;\n"),
    ("TS2833", "let a: Tempral.Instant;\n"),
    ("TS2583", "const w = new WeakSet<object>();\n"),
    ("TS2591", "const env = process.env;\n"),
    ("TS2552", "const s = Symbl;\n"),
    (
        "TS2812",
        "interface HTMLElement {}\ndeclare const e: HTMLElement;\ne.innerHTML;\n",
    ),
    ("TS2584", "document.title;\n"),
    ("TS2592", "const q = $;\n"),
    ("TS2593", "describe(\"suite\", () => {});\n"),
    ("TS2868", "const b = Bun;\n"),
    ("TS7053", "const o = { alpha: 1, beta: 2 };\no[\"zz\"];\n"),
];

fn golden_text() -> String {
    let mut text = String::new();
    for (code, source) in GOLDEN_PROGRAMS {
        text.push_str(&format!("=== {code}\n{source}"));
        for diagnostic in structured(source) {
            if diagnostic.code.to_string() != code {
                continue;
            }
            text.push_str(&format!("--- {} {}\n", diagnostic.code, diagnostic.message));
            for help in &diagnostic.help {
                text.push_str(&format!("[{}] {}\n", help.kind(), help.text()));
            }
        }
    }
    text
}

#[test]
fn each_code_has_its_golden() {
    let golden = include_str!("../../tests/goldens/hints.txt");
    let text = golden_text();
    if std::env::var_os("HINTS_GOLDEN_WRITE").is_some() {
        std::fs::write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/goldens/hints.txt"),
            &text,
        )
        .unwrap();
        return;
    }
    assert_eq!(text, golden);
}

/// The parity table, `docs/diagnostics-parity.tsv`.
const PARITY: &str = include_str!("../../../../docs/diagnostics-parity.tsv");

/// The programs of the rows that no fixture of the runtime's is of
/// (`evaluation`).
const ROWS: &str = include_str!("../../tests/parity/fixtures/own/rows.txt");

/// The runtime's fixtures the table's checks name.
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parity/fixtures");

/// Whether one of `diagnostics` of `code` carries each of `needles`: a
/// `message:` text in its message, a `name:` its near miss exactly, a
/// `candidate:` one item of its list exactly, a `header:` its lifted
/// declaration's first line exactly, or a `kind:` text in a help of that
/// kind.
fn carries(diagnostics: &[Diagnostic], code: &str, needles: &[&str]) -> bool {
    diagnostics.iter().any(|diagnostic| {
        diagnostic.code.to_string() == code
            && needles.iter().all(|needle| {
                let (kind, text) = needle.split_once(':').unwrap();
                if kind == "message" {
                    return diagnostic.message.contains(text);
                }
                if kind == "related" {
                    return diagnostic
                        .related
                        .iter()
                        .any(|related| related.message.contains(text));
                }
                if kind == "chain" {
                    return diagnostic
                        .chain
                        .iter()
                        .any(|chained| chained.message.contains(text));
                }
                diagnostic.help.iter().any(|help| match (kind, help) {
                    ("name", Help::DidYouMean { name }) => name == text,
                    ("candidate", Help::Candidates { items, .. }) => {
                        items.iter().any(|item| item == text)
                    }
                    ("header", Help::Declaration { text: lifted, .. }) => {
                        lifted.lines().next() == Some(text)
                    }
                    ("name" | "candidate" | "header", _) => false,
                    _ => help.kind() == kind && help.text().contains(text),
                })
            })
    })
}

/// The modules of the fixture directory `dir` (each `.ts` or `.subm` file
/// below it, by its path without the extension), in path order.
fn fixture_modules(dir: &std::path::Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).unwrap_or_else(|_| panic!("{}", at.display())) {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(dir)
                .unwrap()
                .to_str()
                .unwrap()
                .to_string();
            if let Some(module) = relative
                .strip_suffix(".ts")
                .or_else(|| relative.strip_suffix(".subm"))
            {
                found.push((module.to_string(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

/// The diagnostics of the parity check's `fixture`: a script (a file), a
/// package `@acme/p` of a directory's modules (`package:<dir>`, its root
/// `lib`), or a package test (`test:<dir>`: the owner's modules below
/// `src/`, the one test file below `tests/`).
fn fixture_diagnostics(fixture: &str, is_built: bool) -> Vec<Diagnostic> {
    if let Some(dir) = fixture.strip_prefix("package:") {
        let modules = fixture_modules(&std::path::Path::new(FIXTURES).join(dir));
        let modules: Vec<(&str, &str)> = modules
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        return super::tests_modules::package_with(&modules, &[]);
    }
    if let Some(dir) = fixture.strip_prefix("test:") {
        let all = fixture_modules(&std::path::Path::new(FIXTURES).join(dir));
        let owner: Vec<(&str, &str)> = all
            .iter()
            .filter_map(|(path, text)| Some((path.strip_prefix("src/")?, text.as_str())))
            .collect();
        let (importer, source) = all
            .iter()
            .find(|(path, _)| path.starts_with("tests/"))
            .unwrap_or_else(|| panic!("{fixture}: no test"));
        return super::tests_modules::package_test(&owner, importer, source);
    }
    let path = format!("{FIXTURES}/{fixture}");
    let source = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path}"));
    if is_built {
        return built(&source);
    }
    structured(&source)
}

/// The diagnostics of the script `source` with the built features, beside
/// a virtual package `@mcp/acme`, whose tool `make` gives a function, and
/// a dependency of a dependency, `@acme/inner`.
fn built(source: &str) -> Vec<Diagnostic> {
    use submilli_front_end::{
        GenericParameters, Param, Type, ValueKind, ValueSymbol, VirtualDispatch, mangle,
    };
    let package = "@mcp/acme";
    let mut tools = PackageDeclaration::with_package(package);
    tools.virtual_dispatch = Some(VirtualDispatch::Mcp {
        server: "acme".to_string(),
    });
    let result = Type::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    };
    let make = ValueSymbol {
        name: "make".to_string(),
        mangled_name: mangle::package_symbol(package, "make"),
        declaration_span: submilli_front_end::Span::at(submilli_front_end::FileId::MCP),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params: vec![Param::new("title", Type::String)],
            ret: result,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    };
    tools.values.insert(make.name.clone(), make);
    let inner = PackageDeclaration::with_package("@acme/inner");
    structured_in(source, &[tools], &[&inner], super::repairs::tests::DEFAULT)
}

/// Whether the check `one` of a parity row holds of `diagnostics`.
fn holds(one: &str, diagnostics: &[Diagnostic]) -> bool {
    let mut parts = one.split("@@").skip(1);
    let code = parts.next().unwrap();
    let needles: Vec<&str> = parts.collect();
    match code {
        // No TypeScript diagnostic.
        "-" => !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string().starts_with("TS")),
        "none" => diagnostics.is_empty(),
        _ => carries(diagnostics, code, &needles),
    }
}

/// Principle 8 (D-089): each row of the table, a diagnostic of the
/// runtime's, names a check, and the program it names compiles here to a
/// diagnostic of the row's code that carries the facts and repairs, on the
/// structured help. A check is
/// `fixture@@code@@kind:text…` (`message:` and `chain:` the pin's
/// message and chain, `related:` a note of the lowering), several joined by
/// ` ;; `; one of the code `-` holds where the program has no TypeScript
/// diagnostic, one of the code `none` where it has none at all (a program
/// TypeScript accepts, and one that a rule of the engine's rejects after
/// this compiler). The two other checks, `engine` and `helper`, are of a row
/// no program of a front end gives: its `carried` says why.
#[test]
fn every_parity_row_is_carried() {
    let mut lines = PARITY.lines();
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let column = |name: &str| header.iter().position(|column| *column == name).unwrap();
    let (id, owner, check, carried) = (
        column("id"),
        column("owner"),
        column("check"),
        column("carried"),
    );
    let collected: std::collections::BTreeMap<&str, &str> =
        super::evaluation::programs(ROWS).into_iter().collect();
    let mut failures = Vec::new();
    // The checks by the program they are of, which is compiled once.
    let mut by_program: std::collections::BTreeMap<(&str, bool), Vec<(&str, &str)>> =
        Default::default();
    let mut apart = 0;
    for line in lines.filter(|line| !line.is_empty()) {
        let row: Vec<&str> = line.split('\t').collect();
        if matches!(row[check], "engine" | "helper") {
            apart += 1;
            if row[carried].len() < 20 {
                failures.push(format!("{}: no reason", row[id]));
            }
            continue;
        }
        if row[check] == "-" {
            failures.push(format!("{}: no check", row[id]));
            continue;
        }
        for one in row[check].split(" ;; ") {
            let fixture = one.split("@@").next().unwrap();
            by_program
                .entry((fixture, row[owner] == "DIA-004"))
                .or_default()
                .push((row[id], one));
        }
    }
    let by_program: Vec<_> = by_program.into_iter().collect();
    let checked: usize = by_program.iter().map(|(_, checks)| checks.len()).sum();
    let failed = super::evaluation::each(&by_program, |((fixture, is_built), checks)| {
        let diagnostics = match fixture.strip_prefix("own/rows.txt#") {
            Some(row) => super::evaluation::diagnostics(
                collected
                    .get(row)
                    .unwrap_or_else(|| panic!("no program {row}")),
            ),
            None => fixture_diagnostics(fixture, *is_built),
        };
        checks
            .iter()
            .filter(|(_, one)| !holds(one, &diagnostics))
            .map(|(id, one)| {
                let shown: Vec<String> = diagnostics
                    .iter()
                    .map(|diagnostic| {
                        let helps: Vec<String> = diagnostic
                            .help
                            .iter()
                            .map(|help| format!("[{}] {}", help.kind(), help.text()))
                            .collect();
                        format!(
                            "{} {}\n    {}\n    {:?}",
                            diagnostic.code,
                            diagnostic.message,
                            helps.join("\n    "),
                            diagnostic.related
                        )
                    })
                    .collect();
                format!("{id}: {one}\n  {}", shown.join("\n  "))
            })
            .collect::<Vec<String>>()
    });
    failures.extend(failed.into_iter().flatten());
    assert!(checked >= 750, "{checked} checks");
    assert!(apart <= 45, "{apart} rows of no program");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The helps of the one diagnostic of `code` in `source`, as they are.
fn one_help(source: &str, code: &str) -> Vec<Help> {
    let mut found: Vec<Diagnostic> = structured(source)
        .into_iter()
        .filter(|d| d.code.to_string() == code)
        .collect();
    assert_eq!(found.len(), 1, "one {code} in {source}: {found:?}");
    found.pop().unwrap().help
}

#[test]
fn a_static_is_rewritten_only_by_a_name_of_its_class_and_a_receiver_that_runs_nothing() {
    let class = "class Box { static kind = 1; value = 2 }\n";
    // A parameter shadows the class's name: a note, no rewrite.
    let helps = one(
        &format!("{class}function f(Box: number, b: Box): number {{ return b.kind + Box; }}\n"),
        "TS2576",
    );
    assert_eq!(
        helps,
        [
            "[note] `kind` is a static member of `Box`: read it through the class, by a name of it in scope here"
        ]
    );
    // A class expression's own name is not in scope outside it.
    let helps = one(
        "const C = class Named { static s = 1 };\nnew C().s;\n",
        "TS2576",
    );
    assert!(
        has(&helps, "note", "by a name of it in scope here"),
        "{helps:?}"
    );
    // A receiver that runs a call: rewritten, it would not run; a note
    // names the read.
    let helps = one(
        &format!("{class}function next(): Box {{ return new Box(); }}\nnext().kind;\n"),
        "TS2576",
    );
    assert_eq!(
        helps,
        ["[note] `kind` is a static member of `Box`: read it through the class: `Box.kind`"]
    );
    // A property access of names runs nothing: rewritten.
    let helps = one_help(
        &format!("{class}const o = {{ b: new Box() }};\no.b.kind;\n"),
        "TS2576",
    );
    assert!(
        matches!(helps.as_slice(), [Help::Rewrite { replacement, .. }] if replacement == "Box.kind"),
        "{helps:?}"
    );
}

#[test]
fn a_static_read_of_no_rewrite_has_a_note() {
    // Through `super`, a class of no name, and in a type: no rewrite.
    for source in [
        "class A { static k = 1 }\nclass C extends A { m() { return super.k; } }\n",
        "const B = class { static k = 1; };\nnew B().k;\n",
        "class Box { static kind = 1 }\nconst b = new Box();\ntype T = typeof b.kind;\n",
    ] {
        let helps = one(source, "TS2576");
        assert!(is_advice(&helps, 2576), "{source}: {helps:?}");
    }
}

#[test]
fn the_construct_notes_need_a_named_constructor_of_no_abstract_class() {
    // An abstract class: `new` would not compile.
    let source = "abstract class Shape { area = 1 }\n";
    for read in ["Shape.area;\n", "Shape.new;\n"] {
        let helps = one(&format!("{source}{read}"), "TS2339");
        assert!(!has(&helps, "note", "new Shape"), "{read}: {helps:?}");
    }
    // A call receiver: `new getCls()(…)` is no repair.
    let helps = one(
        "class Box { value = 1 }\nfunction getCls() { return Box; }\ngetCls().value;\n",
        "TS2339",
    );
    assert!(!has(&helps, "note", "instance member"), "{helps:?}");
    // A receiver of more than 60 bytes: no note names it.
    let long = "a".repeat(70);
    let helps = one(
        &format!("declare const {long}: typeof Uint8Array;\n{long}.new(3);\n"),
        "TS2339",
    );
    assert!(!has(&helps, "note", ".new"), "{helps:?}");
    // A built-in class, and a constructor of no class: no `static` to
    // declare.
    let helps = one("Map.get;\n", "TS2339");
    assert!(
        has(
            &helps,
            "note",
            "read it through an instance (`new Map(…).get`)"
        ),
        "{helps:?}"
    );
    assert!(!has(&helps, "note", "declare it `static`"), "{helps:?}");
    let helps = one(
        "interface Inst { v: number }\ninterface Ctor { new (): Inst }\ndeclare const K: Ctor;\nK.v;\n",
        "TS2339",
    );
    assert!(has(&helps, "note", "(`new K(…).v`)"), "{helps:?}");
    assert!(!has(&helps, "note", "declare it `static`"), "{helps:?}");
    // The caller's class: it may.
    let helps = one("class Box { value = 1 }\nBox.value;\n", "TS2339");
    assert!(has(&helps, "note", "or declare it `static`"), "{helps:?}");
}

#[test]
fn a_union_of_a_primitive_is_narrowed_by_typeof_and_lists_its_methods_called() {
    let helps = one(
        "function f(v: string | { a: number; m(): void }) { return v.a; }\n",
        "TS2339",
    );
    assert!(
        has(
            &helps,
            "note",
            "to one member first: `typeof`, `instanceof` or a discriminant field"
        ),
        "{helps:?}"
    );
    assert!(!has(&helps, "note", " in value"), "{helps:?}");
    // Every member's method is a method of the union: called.
    let helps = one(
        "interface A { kind: \"a\"; run(): void }\ninterface B { kind: \"b\"; run(): void; b: number }\n\
         function f(v: A | B) { return v.b; }\n",
        "TS2339",
    );
    assert!(
        has(&helps, "candidates", "members: run(), kind"),
        "{helps:?}"
    );
}

#[test]
fn an_element_access_by_a_literal_key_has_the_member_hints() {
    // TS7053 under `noImplicitAny`, where the pin has no suggestion.
    let helps = one("const o = { alpha: 1, beta: 2 };\no[\"zz\"];\n", "TS7053");
    assert_eq!(helps, ["[candidates] members: beta, alpha"]);
    // By a variable key: no member is named (no near miss); its keys
    // and the runtime's record-read repairs are DIA-007's
    // (`tests_checks`).
    let helps = one(
        "const o = { alpha: 1, beta: 2 };\ndeclare const k: string;\no[k];\n",
        "TS7053",
    );
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
    assert_eq!(helps[0], "[candidates] members: alpha, beta");
}

#[test]
fn a_numeric_or_template_literal_key_names_a_member() {
    // An element access's key of each literal kind.
    for key in ["5", "`zz`"] {
        let source = format!("const o = {{ alpha: 1, beta: 2 }};\no[{key}];\n");
        assert_eq!(
            one(&source, "TS7053"),
            ["[candidates] members: beta, alpha"],
            "{source}"
        );
    }
    // A destructuring's key: a numeric one, and a computed literal of
    // each kind.
    for key in ["12", "[\"m11\"]", "[`m12`]", "[7]"] {
        let source = format!("let {{ {key}: x }} = {{ alpha: 1 }};\n");
        assert_eq!(
            one(&source, "TS2339"),
            ["[candidates] members: alpha"],
            "{source}"
        );
    }
    // A computed key that is no literal names no member by its text:
    // no hints (the pin's message names `alphx`, the key `k`).
    let source = "const o = { alpha: 1, kk: 2 };\nconst k = \"alphx\";\nconst { [k]: x } = o;\n";
    assert!(is_advice(&one(source, "TS2339"), 2339), "{source}");
    // A destructuring assignment's key, plain or a computed literal, names
    // a member of the assigned value (I-739).
    for key in ["zz", "[\"zz\"]"] {
        let source = format!("let y = 0;\n({{ {key}: y }} = {{ alpha: 1 }});\n");
        assert_eq!(
            one(&source, "TS2339"),
            ["[candidates] members: alpha"],
            "{source}"
        );
    }
}

#[test]
fn a_typeof_querys_members_are_those_its_place_may_reach() {
    // The check asks a `typeof` query's member accessibility at its name
    // (TS2341 for `typeof C.secret` outside `C`): the list is the
    // members it may read there.
    let class = "class C {\n  private static secret = 1;\n  static open = 2;\n";
    let helps = one(&format!("{class}}}\ntype U = typeof C.zz;\n"), "TS2339");
    assert!(has(&helps, "candidates", "members: open"), "{helps:?}");
    assert!(!has(&helps, "candidates", "secret"), "{helps:?}");
    let helps = one(
        &format!("{class}  m() {{ type V = typeof C.zz; }}\n}}\n"),
        "TS2339",
    );
    assert!(
        has(&helps, "candidates", "members: open, secret"),
        "{helps:?}"
    );
}

#[test]
fn reserved_names_are_no_members() {
    let helps = one(
        "declare const o: { __submilli_x: number; abc: number };\no.zz;\n",
        "TS2339",
    );
    assert!(has(&helps, "candidates", "members: abc"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.contains("__submilli")),
        "{helps:?}"
    );
}

#[test]
fn a_declaration_is_lifted_as_declared_with_every_kind_of_member() {
    let helps = one(
        "interface I { m?(): void; readonly r: number; o?: string; get onlyGet(): number; set both(v: number); get both(): number }\n\
         declare const i: I;\ni.zz;\n",
        "TS2339",
    );
    assert!(
        has(
            &helps,
            "declaration",
            "interface I {\n  readonly r: number;\n  o?: string;\n  readonly onlyGet: number;\n  both: number;\n  m?(): void;\n}"
        ),
        "{helps:?}"
    );
    // Index, call and construct signatures.
    let helps = one(
        "interface F { (x: number): string; new (): { v: number }; readonly [key: number]: boolean; size: number }\n\
         declare const f: F;\nf.zz;\n",
        "TS2339",
    );
    assert!(
        has(
            &helps,
            "declaration",
            "interface F {\n  readonly [key: number]: boolean;\n  size: number;\n  (x: number): string;\n  new (): { v: number; };\n}"
        ),
        "{helps:?}"
    );
    // A protected member says so.
    let helps = one(
        "class A { protected p = 1 }\ndeclare const a: A;\na.zz;\n",
        "TS2339",
    );
    assert!(
        has(&helps, "declaration", "  protected p: number;"),
        "{helps:?}"
    );
    // A generic class as declared, its base by its parameters; two
    // instances share it.
    let source = "class Base<U> { u!: U }\nclass Sub<U> extends Base<U> { x!: U }\n";
    let first = one(&format!("{source}new Sub<number>().zzzz;\n"), "TS2339");
    let second = one(&format!("{source}new Sub<string>().zzzz;\n"), "TS2339");
    let lifted = "class Sub<U> extends Base<U> {\n  x: U;\n  u: U;  // from Base\n}";
    assert!(has(&first, "declaration", lifted), "{first:?}");
    assert_eq!(first.last(), second.last());
    // A class's static side by its parameters, with its constructors
    // that take some.
    let helps = one("Map.zz;\n", "TS2339");
    assert!(
        has(&helps, "declaration", "class Map<K, V> {\n"),
        "{helps:?}"
    );
    assert!(
        has(&helps, "declaration", "  constructor(entries?:"),
        "{helps:?}"
    );
    let helps = one("class Box { static k = 1 }\nBox.zz;\n", "TS2339");
    assert!(
        has(&helps, "declaration", "class Box {\n  static k: number;\n}"),
        "{helps:?}"
    );
}

#[test]
fn a_namespaces_type_is_lifted_by_its_qualified_name() {
    let helps = one(
        "const z = Temporal.Now.zonedDateTimeISO(\"UTC\");\nz.withTimeZon(\"UTC\");\n",
        "TS2551",
    );
    assert!(
        has(&helps, "declaration", "interface Temporal.ZonedDateTime {"),
        "{helps:?}"
    );
    // An alias of a mapped type declares no members: not lifted.
    let helps = one(
        "interface P { a: number }\ndeclare const p: Partial<P>;\np.zz;\n",
        "TS2339",
    );
    assert!(!has(&helps, "declaration", ""), "{helps:?}");
}

#[test]
fn a_lifted_header_is_cut() {
    // 3,000 bases: the `extends` list stops at its limit.
    let bases: String = (0..3000)
        .map(|i| format!("interface BaseNumberWithAQuiteLongName{i} {{}}\n"))
        .collect();
    let list: Vec<String> = (0..3000)
        .map(|i| format!("BaseNumberWithAQuiteLongName{i}"))
        .collect();
    let source = format!(
        "{bases}interface I<T> extends {} {{ own: T }}\ndeclare const x: I<number>;\nx.zz;\n",
        list.join(", ")
    );
    let helps = one(&source, "TS2339");
    let lifted = helps
        .iter()
        .find(|help| help.starts_with("[declaration]"))
        .unwrap();
    let header = lifted.lines().next().unwrap();
    assert!(header.ends_with(", … {"), "{}", header.len());
    assert!(header.len() < super::lift::HEADER_BYTES + 100);
    assert!(lifted.contains("  own: T;"), "{lifted}");
}

#[test]
fn a_lift_that_instantiates_is_charged() {
    // Each receiver a distinct instance of a type whose member's type
    // explodes when instantiated: the lift writes the declared type, so
    // the instances share one lift and none instantiates it.
    let unions: Vec<String> = (0..20)
        .map(|j| {
            (0..9)
                .map(|k| format!("\"u{j}_{k}\""))
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .collect();
    let receivers: String = unions
        .iter()
        .enumerate()
        .map(|(j, union)| format!("declare const b{j}: Big<{union}>;\nb{j}.zz;\n"))
        .collect();
    let source = format!(
        "type Perm<U, K = U> = [U] extends [never] ? [] : K extends K ? [K, ...Perm<Exclude<U, K>>] : never;\n\
         interface Big<T> {{ p: Perm<T>; q: number }}\n{receivers}"
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 20);
    assert!(
        has(
            &all[19],
            "declaration",
            "interface Big<T> {\n  p: Perm<T, T>;"
        ),
        "{:?}",
        all[19]
    );
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn each_construct_signature_is_charged() {
    // A constructor of 1,000 signatures read 1,000 times: each read is
    // charged 64,000 units, so the budget runs out by the 625th, and the
    // last reads get none (else a million reads of an instance's member,
    // quadratic in the source). The pin's own check of these reads is
    // most of the time.
    // (A type literal: no declaration of it is lifted, whose bytes would
    // spend the budget first.)
    let signatures: String = (0..1000).map(|i| format!("new (a: {i}): Inst; ")).collect();
    // Each read an instance's member, whose note looks through them.
    let reads = "C.a;\n".repeat(1000);
    let source =
        format!("interface Inst {{ a: number }}\ndeclare const C: {{ {signatures} }};\n{reads}");
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 1000);
    assert!(!all[0].is_empty());
    assert!(all[999].is_empty(), "{:?}", all[999]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn the_depth_of_a_non_public_members_access_is_charged() {
    // 100 protected members read 600 times 1,000 blocks deep: each read
    // walks the blocks per member, so the budget runs out.
    let members: String = (0..100)
        .map(|i| format!("protected p{i} = {i}; "))
        .collect();
    let reads: String = (0..600).map(|i| format!("x.zz{i};\n")).collect();
    let open = "{\n".repeat(1000);
    let close = "}\n".repeat(1000);
    let source = format!("class P {{ {members} }}\ndeclare const x: P;\n{open}{reads}{close}");
    let all = checked_hints(&source, "TS2339");
    assert_eq!(all.len(), 600);
    assert!(!all[0].is_empty());
    assert!(all[599].is_empty(), "{:?}", all[599]);
    // Public members are not charged it: every read keeps its hints.
    let members: String = (0..100).map(|i| format!("p{i} = {i}; ")).collect();
    let source = format!("class P {{ {members} }}\ndeclare const x: P;\n{open}{reads}{close}");
    let all = checked_hints(&source, "TS2339");
    assert!(!all[599].is_empty());
}

#[test]
fn imports_are_names_in_scope_and_a_declaration_is_not_its_own_initializer() {
    let source = "import { v4, validate } from \"submilli:uuid\";\nimport type { Query } from \"submilli:url\";\n\
                  const ok = validate(v4());\nconst x = v9();\nlet q: Qery | undefined;\nexport {};\n";
    let found = structured(source);
    let helps = |name: &str| -> Vec<String> {
        found
            .iter()
            .find(|d| d.message.contains(&format!("'{name}'")))
            .unwrap()
            .help
            .iter()
            .map(|help| format!("[{}] {}", help.kind(), help.text()))
            .collect()
    };
    let v9 = helps("v9");
    assert!(has(&v9, "did_you_mean", "`v4`"), "{v9:?}");
    assert!(has(&v9, "candidates", "names: v4, "), "{v9:?}");
    assert!(has(&v9, "candidates", "validate"), "{v9:?}");
    // A type import is a type's name.
    let qery = helps("Qery");
    assert!(has(&qery, "candidates", "names: Query, "), "{qery:?}");
    // `id` is being initialized where `v4x` is read: not a name to use.
    let helps = one("const id = v4x();\n", "TS2304");
    assert!(!has(&helps, "did_you_mean", "`id`"), "{helps:?}");
    assert!(!has(&helps, "candidates", " id,"), "{helps:?}");
    // In a function it runs later: it is.
    let helps = one("const idx = () => idy;\n", "TS2304");
    assert!(has(&helps, "did_you_mean", "`idx`"), "{helps:?}");
}

#[test]
fn arguments_is_never_suggested() {
    let helps = one(
        "function f(argz: number) { return argumnts.length + argz; }\n",
        "TS2304",
    );
    assert!(
        !helps.iter().any(|help| help.contains("arguments")),
        "{helps:?}"
    );
    assert!(has(&helps, "candidates", "argz"), "{helps:?}");
}

#[test]
fn a_modules_name_read_as_a_namespace_in_a_type_is_imported() {
    let helps = one("let a: uuid.Uuid;\nexport {};\n", "TS2503");
    assert!(
        has(
            &helps,
            "rewrite",
            "`import * as uuid from \"submilli:uuid\";`"
        ),
        "{helps:?}"
    );
    // A value's name read as a namespace: no import of it fits.
    let helps = one("let b: v4.X;\nexport {};\n", "TS2503");
    assert!(!has(&helps, "rewrite", ""), "{helps:?}");
}

#[test]
fn an_imports_rewrite_ends_its_line() {
    let helps = one_help("const id = v4();\n", "TS2304");
    let rewrite = helps
        .iter()
        .find(|help| matches!(help, Help::Rewrite { .. }))
        .unwrap();
    let Help::Rewrite { replacement, .. } = rewrite else {
        panic!("{rewrite:?}");
    };
    assert_eq!(replacement, "import { v4 } from \"submilli:uuid\";\n");
    // Shown without it.
    assert!(
        rewrite.text().ends_with("\"submilli:uuid\";`"),
        "{}",
        rewrite.text()
    );
}

#[test]
fn a_static_is_rewritten_only_where_it_is_accessible_and_no_getter_would_be_skipped() {
    let class = "class A { private static s = 1; protected static t = 2; static u = 3; }\nconst a = new A();\n";
    for read in ["a.s;\n", "a.t;\n"] {
        let helps = one(&format!("{class}{read}"), "TS2576");
        assert!(
            matches!(helps.as_slice(), [note] if note.starts_with("[note] ") && note.ends_with(", where it is accessible")),
            "{read}: {helps:?}"
        );
    }
    let helps = one(&format!("{class}a.u;\n"), "TS2576");
    assert_eq!(
        helps,
        ["[rewrite] `u` is a static member of `A`: read it through the class: `A.u`"]
    );
    // A getter in the receiver runs when read: a note; a field does not.
    let holder = "class Box { static kind = 1 }\nclass Holder { get inner(): Box { return new Box(); } field = new Box(); }\nconst h = new Holder();\n";
    let helps = one(&format!("{holder}h.inner.kind;\n"), "TS2576");
    assert!(has(&helps, "note", "`Box.kind`"), "{helps:?}");
    let helps = one(&format!("{holder}h.field.kind;\n"), "TS2576");
    assert!(has(&helps, "rewrite", "`Box.kind`"), "{helps:?}");
}

#[test]
fn a_class_whose_constructor_is_not_public_gets_no_new_advice_and_is_lifted_with_it() {
    let class = "class Pv { private constructor(x: number) {} static make(): Pv { return new Pv(1); } value = 1; }\n";
    for read in ["Pv.new;\n", "Pv.value;\n"] {
        let helps = one(&format!("{class}{read}"), "TS2339");
        assert!(!has(&helps, "note", "new Pv"), "{read}: {helps:?}");
        assert!(
            has(&helps, "declaration", "  private constructor(x: number);\n"),
            "{helps:?}"
        );
    }
    // A protected constructor of no parameter is shown; a public one not.
    let helps = one("class Q { protected constructor() {} }\nQ.zz;\n", "TS2339");
    assert!(
        has(
            &helps,
            "declaration",
            "class Q {\n  protected constructor();\n}"
        ),
        "{helps:?}"
    );
    // A constructor as a class writes it: optional and rest parameters.
    let helps = one(
        "class Gen<T> { constructor(public value: T, opt?: string, ...rest: number[]) {} }\nGen.vlue;\n",
        "TS2339",
    );
    assert!(
        has(
            &helps,
            "declaration",
            "  constructor(value: T, opt?: string, ...rest: number[]);\n"
        ),
        "{helps:?}"
    );
    // An inherited parameter property names its class.
    let helps = one(
        "class Base<T> { constructor(public x: T) {} }\nclass Sub extends Base<number> { extra = 1; }\nnew Sub(1).y;\n",
        "TS2339",
    );
    assert!(
        has(&helps, "declaration", "  x: number;  // from Base\n"),
        "{helps:?}"
    );
}

#[test]
fn a_typeof_querys_name_is_read_as_a_value() {
    let helps = one(
        "const config = { port: 1 };\ntype P = typeof confg.port;\n",
        "TS2552",
    );
    assert!(has(&helps, "candidates", "names: config, "), "{helps:?}");
    // Any other qualified name's left is a namespace.
    let helps = one(
        "const config = { port: 1 };\nlet q: confg.Port;\n",
        "TS2503",
    );
    assert!(!has(&helps, "candidates", "config"), "{helps:?}");
}

#[test]
fn a_class_is_a_name_in_its_own_initializers_but_not_its_heritage() {
    let helps = one(
        "class Counter { static start = 1; static next = Countr.start + 1; }\n",
        "TS2552",
    );
    assert!(has(&helps, "candidates", "names: Counter"), "{helps:?}");
    // (Whatever the pin's code, TS2304 or TS2552.)
    let source = "class Widget extends Wdget {}\n";
    let helps: Vec<String> = ["TS2304", "TS2552"]
        .iter()
        .flat_map(|code| hints(source, code))
        .flatten()
        .collect();
    assert!(has(&helps, "candidates", "names: "), "{helps:?}");
    assert!(!has(&helps, "candidates", "Widget"), "{helps:?}");
}

#[test]
fn first_and_last_have_no_equivalent() {
    let helps = one("const xs = [1, 2];\nxs.first;\n", "TS2339");
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
}

#[test]
fn a_name_past_the_compared_length_is_no_candidate() {
    // 20 keys of 1,000 bytes and one short: only the short one is listed,
    // so 2,000 reads do not write 20 KB each; reading them is charged.
    let keys: Vec<String> = (0..20)
        .map(|i| format!("\"{}{i}\"", "k".repeat(1000)))
        .collect();
    let source = format!(
        "type X = Record<{} | \"ab\", number>;\ndeclare const x: X;\n{}",
        keys.join(" | "),
        "x.zz;\n".repeat(2000)
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 2000);
    assert_eq!(
        all[0],
        [
            "[did_you_mean] did you mean `ab`?",
            "[candidates] members: ab"
        ]
    );
    // The long names' bytes are read for each, and spend the budget.
    for helps in &all {
        assert!(helps.is_empty() || helps == &all[0], "{helps:?}");
    }
    assert!(all[1999].is_empty());
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    // A name in scope: the same.
    let long = format!("namespace {}{{ export type T = 1; }}\n", "n".repeat(300));
    let helps = one(&format!("{long}let v: Nowhere.T;\n"), "TS2503");
    assert!(!helps.iter().any(|help| help.contains("nnnn")), "{helps:?}");
}

#[test]
fn a_pattern_of_many_missing_members_reads_its_receiver_once_each_in_bounded_work() {
    // 20,000 names a pattern binds from an object that has none: the
    // receiver, the whole pattern, is not quoted per name.
    let names: Vec<String> = (0..20_000).map(|i| format!("z{i}")).collect();
    let source = format!(
        "declare const o: {{ a: number }};\nconst {{ {} }} = o;\n",
        names.join(", ")
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 20_000);
    assert!(has(&all[0], "candidates", "members: a"), "{:?}", all[0]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn a_near_miss_that_is_no_identifier_is_quoted() {
    let helps = one(
        "declare const o: { \"a b\": number; other: number };\no.ab;\n",
        "TS2339",
    );
    assert!(has(&helps, "did_you_mean", "`\"a b\"`"), "{helps:?}");
}

#[test]
fn a_for_of_binding_is_not_a_name_in_its_iterable() {
    let helps = one("for (const nope13x of nope13) {}\n", "TS2552");
    assert!(!has(&helps, "candidates", "nope13x"), "{helps:?}");
    // In the body, it is.
    let helps = one("for (const item of [1]) { itm; }\n", "TS2552");
    assert!(has(&helps, "candidates", "names: item"), "{helps:?}");
    // A `for…in` binding the same.
    let helps = one("for (const nope14x in nope14) {}\n", "TS2552");
    assert!(!has(&helps, "candidates", "nope14x"), "{helps:?}");
    let helps = one(
        "const keyz = { a: 1 };\nfor (const key in keyz) { kye; }\n",
        "TS2304",
    );
    assert!(has(&helps, "candidates", "names: key,"), "{helps:?}");
}

#[test]
fn a_this_receiver_runs_nothing() {
    let class = "class Box { static kind = 1; value = 2; m() { return this.kind; } static o() { return this.value; } }\n";
    let helps = one(class, "TS2576");
    assert_eq!(
        helps,
        ["[rewrite] `kind` is a static member of `Box`: read it through the class: `Box.kind`"]
    );
    let helps = one(class, "TS2339");
    assert!(
        has(&helps, "note", "`value` is an instance member of `this`"),
        "{helps:?}"
    );
}

#[test]
fn a_class_is_read_too_early_in_its_computed_names_exported_or_not() {
    let helps = one(
        "class Kls { static readonly key = \"a\"; [Klz.key] = 1; }\nexport {};\n",
        "TS2304",
    );
    assert!(!has(&helps, "candidates", "Kls"), "{helps:?}");
    assert!(!has(&helps, "did_you_mean", "Kls"), "{helps:?}");
    // Exported, its local is its export's: the same.
    let helps = one(
        "export class Kls { static readonly key = \"a\"; [Klz.key] = 1; }\n",
        "TS2304",
    );
    assert!(!has(&helps, "candidates", "Kls"), "{helps:?}");
    let helps = one("export const identifier = identifer + 1;\n", "TS2552");
    assert!(!has(&helps, "candidates", "identifier"), "{helps:?}");
    // In an initializer, it is not.
    let helps = one(
        "class Kls { static readonly key = \"a\"; f = Klz.key; }\nexport {};\n",
        "TS2304",
    );
    assert!(has(&helps, "did_you_mean", "`Kls`"), "{helps:?}");
    assert!(has(&helps, "candidates", "names: Kls,"), "{helps:?}");
}

#[test]
fn a_typeof_querys_name_of_any_depth_is_read_as_a_value() {
    let source = "const config = { a: { b: 1 } };\ntype P = typeof confg.a.b;\n";
    let helps = one(source, "TS2552");
    assert!(has(&helps, "candidates", "names: config,"), "{helps:?}");
    // Out of a `typeof`, the name is a namespace's.
    let helps = one(
        "const config = { a: { b: 1 } };\ntype Q = confg.a.b;\n",
        "TS2503",
    );
    assert!(!has(&helps, "candidates", "config"), "{helps:?}");
}

#[test]
fn a_lift_the_budget_cannot_hold_is_not_shown() {
    // 400 reads of a declaration of 300 documented members (its lift cut
    // at 64 KiB): each use of the lift costs far more than the rest of
    // its diagnostic, so the budget runs out at a use of it, and that
    // diagnostic gets nothing; each has all its hints or none.
    let members: String = (0..300)
        .map(|i| {
            format!(
                "  /** {} {i}. */\n  member{i}: number;\n",
                "A member whose documentation is long enough to fill the line".repeat(2)
            )
        })
        .collect();
    let source = format!(
        "interface Doc {{\n{members}}}\ndeclare const d: Doc;\n{}",
        "d.zz;\n".repeat(400)
    );
    let all = checked_hints(&source, "TS2339");
    assert_eq!(all.len(), 400);
    assert!(
        has(&all[0], "declaration", "interface Doc {"),
        "{:?}",
        all[0]
    );
    assert!(all[399].is_empty());
    let full = kinds(&all[0]);
    for helps in &all {
        assert!(helps.is_empty() || kinds(helps) == full, "{helps:?}");
    }
}

#[test]
fn an_instance_member_is_looked_up_on_each_instances_declaration() {
    // 2,000 generic construct signatures, each of a distinct instance of
    // a type of 2,000 members: the declaration's members are resolved
    // once, not each instance's.
    let n = 2000;
    let members: String = (0..n).map(|i| format!("m{i}: T; ")).collect();
    let signatures: String = (0..n)
        .map(|i| format!("new <U{i}>(): Big<U{i}>; "))
        .collect();
    let source = format!(
        "interface Big<T> {{ {members}}}\ninterface Ctor {{ {signatures}}}\ndeclare const X: Ctor;\nX.m1;\nX.zz;\n"
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 2);
    assert!(
        has(&all[0], "note", "`m1` is an instance member of `X`"),
        "{:?}",
        all[0]
    );
    assert!(!has(&all[1], "note", "instance member"), "{:?}", all[1]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn a_members_merged_declarations_are_spent_per_read() {
    // 20,000 declarations of one member, read 20,000 times: the budget
    // runs out, so the work stays linear.
    let declarations = "interface I { p: () => void }\n".repeat(20_000);
    let reads: String = (0..20_000).map(|i| format!("x.zz{i};\n")).collect();
    let source = format!("{declarations}declare const x: I;\n{reads}");
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 20_000);
    assert!(has(&all[0], "candidates", "members: p()"), "{:?}", all[0]);
    assert!(all[19_999].is_empty());
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn a_unions_parts_are_spent_per_read() {
    // A union of 1,000 parts read 3,000 times: the budget runs out.
    let parts: Vec<String> = (0..1000).map(|i| format!("T{i}")).collect();
    let declarations: String = (0..1000)
        .map(|i| format!("interface T{i} {{ k: number; o{i}: number }}\n"))
        .collect();
    let reads: String = (0..3000).map(|i| format!("u.zz{i};\n")).collect();
    let source = format!(
        "{declarations}declare const u: {};\n{reads}",
        parts.join(" | ")
    );
    let all = checked_hints(&source, "TS2339");
    assert_eq!(all.len(), 3000);
    assert!(!all[0].is_empty());
    assert!(all[2999].is_empty());
}

#[test]
fn an_import_goes_after_a_hashbang_line_of_any_line_end() {
    for (source, line) in [
        (
            "#!/usr/bin/env submilli\rconst id = v4();\n",
            "#!/usr/bin/env submilli\r".len(),
        ),
        ("#!x\r\nconst id = v4();\n", "#!x\r\n".len()),
        ("#!x\u{2028}const id = v4();\n", "#!x\u{2028}".len()),
    ] {
        let spans: Vec<(u32, u32)> = structured(source)
            .iter()
            .flat_map(|d| d.help.iter())
            .filter_map(|help| match help {
                Help::Rewrite { span, .. } => Some((span.start, span.end)),
                _ => None,
            })
            .collect();
        let at = u32::try_from(line).unwrap();
        assert_eq!(spans, [(at, at)], "{source:?}");
    }
}

#[test]
fn a_hashbang_line_is_read_once_per_file() {
    // A `#!` line of 4 MB and 3,000 names a package exports: the line's
    // end is found once, and every read keeps its import.
    let line = format!("#!{}\n", "a".repeat(4 << 20));
    let reads = "v4;\n".repeat(3000);
    let started = std::time::Instant::now();
    let all = checked_hints(&format!("{line}{reads}"), "TS2304");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 3000);
    for helps in [&all[0], &all[2999]] {
        assert!(
            has(helps, "rewrite", "import { v4 } from \"submilli:uuid\";"),
            "{helps:?}"
        );
    }
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn the_declarations_of_a_modules_exports_are_charged_to_the_names_in_scope() {
    // 20 exported functions of 2,000 overloads each, and 3,000 reads of
    // a near miss: the names-in-scope query reads each export's
    // declarations, charged; the budget runs out before the last read.
    // Of one declaration each: every read gets its hints.
    let program = |overloads: usize| {
        let mut source = String::new();
        for j in 0..20 {
            for _ in 0..overloads {
                source.push_str(&format!("export declare function Name{j}(): void;\n"));
            }
        }
        for _ in 0..3_000 {
            source.push_str("Name0x;\n");
        }
        source
    };
    let all = checked_hints(&program(2_000), "TS2552");
    assert_eq!(all.len(), 3_000);
    assert!(!all[0].is_empty());
    assert!(all[2_999].is_empty(), "{:?}", all[2_999]);
    let all = checked_hints(&program(1), "TS2552");
    assert!(!all[2_999].is_empty());
}

#[test]
fn the_tables_the_names_in_scope_walk_are_charged() {
    // 3,000 unknown names in a method of a class of 100,000 fields: the
    // query walks the class's members for each, so the budget runs out
    // and the last get none. Timed against the check alone (the same
    // program, no hint) in the same run, so that the machine's load
    // scales both.
    let fields: String = (0..100_000).map(|i| format!("f{i} = 0;\n")).collect();
    let reads: String = (0..3000).map(|i| format!("zz{i};\n")).collect();
    let program = format!("class Wide {{\n{fields}m() {{\n{reads}}}\n}}\n");
    let started = std::time::Instant::now();
    assert_eq!(checked_alone(&program), 3000);
    let control = started.elapsed();
    let started = std::time::Instant::now();
    let all = checked_hints(&program, "TS2304");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 3000);
    assert!(!all[0].is_empty());
    assert!(all[2999].is_empty(), "{:?}", all[2999]);
    let bound = control
        .saturating_mul(3)
        .saturating_add(std::time::Duration::from_millis(300));
    assert!(
        elapsed < bound,
        "{elapsed:?} against the check's {control:?}"
    );
    // A small class's reads all keep theirs.
    let reads: String = (0..300).map(|i| format!("zz{i};\n")).collect();
    let all = checked_hints(
        &format!("class Narrow {{\nf = 0;\nm() {{\n{reads}}}\n}}\n"),
        "TS2304",
    );
    assert!(all.iter().all(|helps| !helps.is_empty()), "{all:?}");
}

#[test]
fn a_receiver_of_an_optional_chain_runs_something() {
    // `m?.Box` may not read `Box`: no `new` advice through it.
    let class = "class Box { value = 1 }\n";
    let helps = one(
        &format!("{class}declare const m: {{ Box: typeof Box }} | undefined;\nm?.Box.new;\n"),
        "TS2339",
    );
    assert!(!has(&helps, "note", "construct with `new"), "{helps:?}");
    let helps = one(
        &format!("{class}declare const m: {{ Box: typeof Box }};\nm.Box.new;\n"),
        "TS2339",
    );
    assert!(
        has(
            &helps,
            "note",
            "`m.Box.new` is not a member; construct with `new m.Box(…)`"
        ),
        "{helps:?}"
    );
    let helps = one(
        &format!("{class}declare const m: {{ Box: typeof Box }} | undefined;\nm?.Box.value;\n"),
        "TS2339",
    );
    assert!(!has(&helps, "note", "instance member"), "{helps:?}");
    // A static through `?.`: a note, no rewrite.
    let class = "class S { static s = 1 }\n";
    let helps = one(
        &format!("{class}declare const x: {{ inner: S }} | undefined;\nx?.inner.s;\n"),
        "TS2576",
    );
    assert_eq!(
        helps,
        ["[note] `s` is a static member of `S`: read it through the class: `S.s`"]
    );
    // Through a field, or an index signature's read (no getter): a
    // rewrite.
    for read in [
        "declare const x: { inner: S };\nx.inner.s;\n",
        "declare const o: { [k: string]: S };\no.inner.s;\n",
    ] {
        let helps = one(&format!("{class}{read}"), "TS2576");
        assert!(has(&helps, "rewrite", "`S.s`"), "{read}: {helps:?}");
    }
}

#[test]
fn a_destructured_constructor_parameter_is_lifted_by_its_place() {
    let helps = one(
        "class D { constructor({ a, b }: { a: number; b: string }, [c]: number[], d: boolean) {} }\nD.zz;\n",
        "TS2339",
    );
    assert!(
        has(
            &helps,
            "declaration",
            "  constructor(arg0: { a: number; b: string; }, arg1: number[], d: boolean);\n"
        ),
        "{helps:?}"
    );
    assert!(!helps.iter().any(|help| help.contains("__")), "{helps:?}");
}

#[test]
fn a_union_of_classes_lists_no_prototype() {
    let helps = one(
        "class A { static a = 1 }\nclass B { static a = 2 }\ndeclare const k: typeof A | typeof B;\nk.zz;\n",
        "TS2339",
    );
    assert!(has(&helps, "candidates", "a"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.contains("prototype")),
        "{helps:?}"
    );
}

#[test]
fn an_instance_member_is_looked_up_in_the_first_twenty_instances() {
    // Twenty-one construct signatures of distinct instances: a member of
    // the twentieth's is named, of the twenty-first's not.
    let ctor = |n: usize, at: usize| {
        let instances: String = (0..n)
            .map(|i| {
                let member = if i == at { "hit: number; " } else { "" };
                format!("interface I{i} {{ {member}own{i}: number }}\n")
            })
            .collect();
        let signatures: String = (0..n).map(|i| format!("new (a: {i}): I{i}; ")).collect();
        format!("{instances}interface Ctor {{ {signatures}}}\ndeclare const X: Ctor;\nX.hit;\n")
    };
    let helps = one(&ctor(21, 19), "TS2339");
    assert!(
        has(&helps, "note", "`hit` is an instance member of `X`"),
        "{helps:?}"
    );
    let helps = one(&ctor(21, 20), "TS2339");
    assert!(!has(&helps, "note", "instance member"), "{helps:?}");
}

#[test]
fn a_lift_stops_once_what_the_checker_makes_for_it_spends_the_budget() {
    // 3,000 members, each a mapped type over 60,000 keys that the check
    // never resolves and the lift's writing would, key by key: the lift
    // stops when the budget is spent, and there is no declaration.
    let program = |keys: usize, members: usize| {
        let keys: Vec<String> = (0..keys).map(|i| format!("\"k{i}\"")).collect();
        let members: String = (0..members)
            .map(|i| format!("  p{i}!: {{ [P in Keys as never]: P }};\n"))
            .collect();
        format!(
            "type Keys = {};\nclass Big {{\n{members}}}\ndeclare const b: Big;\nb.nope;\n",
            keys.join(" | ")
        )
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program(60_000, 3000), "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 1);
    assert!(!has(&all[0], "declaration", "class Big"), "{:?}", all[0]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    // A few keys and members: lifted.
    let all = checked_hints(&program(10, 3), "TS2339");
    assert!(has(&all[0], "declaration", "  p2: {};\n"), "{:?}", all[0]);
}

#[test]
fn a_destructurings_members_are_those_its_place_may_reach() {
    let class =
        "class B { private q = 2; protected r = 3; p = 1; m() {} }\nclass C extends B { f() {} ";
    let helps = one(
        &format!("{class}h() {{ const {{ nope3 }} = this; }} }}\n"),
        "TS2339",
    );
    assert!(
        helps
            .iter()
            .any(|help| help == "[candidates] members: f(), h(), m(), p, r"),
        "{helps:?}"
    );
    let helps = one(
        &format!("{class}h() {{}} }}\nconst {{ nope4 }} = new C();\n"),
        "TS2339",
    );
    assert!(
        helps
            .iter()
            .any(|help| help == "[candidates] members: f(), h(), m(), p"),
        "{helps:?}"
    );
}

#[test]
fn an_unresolved_union_or_intersections_members_are_charged() {
    // The members of an intersection, or of a union of parts with index
    // signatures, of 10,000 parts that the check never resolved (it
    // looked up one name): each name combined across every part, which
    // the budget cannot hold, so there is no list; of 3 parts, there is.
    let intersection = |n: usize| {
        (0..n)
            .map(|i| format!("{{ a{i}: number }}"))
            .collect::<Vec<_>>()
            .join(" & ")
    };
    let union = |n: usize| {
        (0..n)
            .map(|i| format!("{{ [k: number]: 0; a: number; b{i}: number }}"))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    for (ty, listed) in [(intersection as fn(usize) -> String, "a0"), (union, "a")] {
        for read in ["const { zzz } = u;\n", "type Z = U[\"zzz\"];\n"] {
            let program = |n: usize| format!("type U = {};\ndeclare const u: U;\n{read}", ty(n));
            let started = std::time::Instant::now();
            let all = checked_hints(&program(10_000), "TS2339");
            let elapsed = started.elapsed();
            assert_eq!(all.len(), 1, "{read}");
            assert!(!has(&all[0], "candidates", listed), "{read}: {:?}", all[0]);
            let bound = if cfg!(debug_assertions) { 120 } else { 10 };
            assert!(elapsed.as_secs() < bound, "{read}: {elapsed:?}");
            let all = checked_hints(&program(3), "TS2339");
            assert!(
                has(&all[0], "candidates", &format!("members: {listed}")),
                "{read}: {:?}",
                all[0]
            );
        }
    }
    // A union's intersection is combined, and charged, first: of 10,000
    // parts, no list (the union's own combination is small); of 3, its
    // common member.
    let program = |n: usize| {
        format!(
            "type V = ({}) | {{ a0: number }};\ndeclare const v: V;\nconst {{ zzz }} = v;\n",
            intersection(n)
        )
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program(10_000), "TS2339");
    let elapsed = started.elapsed();
    assert!(!has(&all[0], "candidates", "a0"), "{:?}", all[0]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    let all = checked_hints(&program(3), "TS2339");
    assert!(has(&all[0], "candidates", "members: a0"), "{:?}", all[0]);
}

#[test]
fn a_lifts_bases_are_spent_as_its_lines_are() {
    // 400 bases, each of a mapped type over 60,000 keys as its argument,
    // which the header's writing resolves key by key: the lift stops
    // within its header when the budget is spent, and is none.
    let program = |keys: usize, bases: usize| {
        let keys: Vec<String> = (0..keys).map(|i| format!("\"k{i}\"")).collect();
        let declared: String = (0..bases)
            .map(|i| format!("interface B{i}<T> {{ x{i}: T }}\n"))
            .collect();
        let extends: Vec<String> = (0..bases)
            .map(|i| format!("B{i}<{{ [P in Keys as never]: P }}>"))
            .collect();
        format!(
            "type Keys = {};\n{declared}interface I extends {} {{}}\ndeclare const i: I;\ni.nope;\n",
            keys.join(" | "),
            extends.join(", ")
        )
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program(60_000, 400), "TS2339");
    let elapsed = started.elapsed();
    assert!(!has(&all[0], "declaration", "interface I"), "{:?}", all[0]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    let all = checked_hints(&program(10, 2), "TS2339");
    assert!(
        has(
            &all[0],
            "declaration",
            "interface I extends B0<{}>, B1<{}> {\n"
        ),
        "{:?}",
        all[0]
    );
}

#[test]
fn a_private_name_has_no_public_near_miss() {
    let helps = one(
        "class C { #p = 1; m() {} n(o: C) { return o.#r; } }\n",
        "TS2339",
    );
    assert!(!has(&helps, "did_you_mean", "`m`"), "{helps:?}");
    // A public name's is the member's.
    let helps = one("class C { m() {} n(o: C) { return o.r; } }\n", "TS2339");
    assert!(has(&helps, "did_you_mean", "`m`"), "{helps:?}");
    // The pin's private near miss is shown as written, unquoted.
    let helps = one("class K { #own = 1; m() { return this.#ow; } }\n", "TS2551");
    assert!(
        helps
            .iter()
            .any(|help| help == "[did_you_mean] did you mean `#own`?"),
        "{helps:?}"
    );
}

#[test]
fn a_quoted_member_of_a_hash_is_a_member() {
    // `"#tag"` is no private name: it is listed and is a near miss.
    let source = "interface T { \"#tag\": number; name: string }\nlet t: T = { \"#tag\": 1, name: \"\" };\nt[\"#tah\"];\n";
    let helps = one(source, "TS7053");
    assert!(
        helps
            .iter()
            .any(|help| help == "[did_you_mean] did you mean `\"#tag\"`?"),
        "{helps:?}"
    );
    assert!(
        has(&helps, "candidates", "members: \"#tag\", name"),
        "{helps:?}"
    );
}

#[test]
fn a_named_declarations_reserved_members_are_not_lifted() {
    let helps = one(
        "interface I { __submilli_x: number; abc: number }\nlet i: I = { __submilli_x: 1, abc: 2 };\ni.zz;\n",
        "TS2339",
    );
    assert!(
        has(&helps, "declaration", "interface I {\n  abc: number;\n}"),
        "{helps:?}"
    );
    assert!(!has(&helps, "declaration", "__submilli_x"), "{helps:?}");
}

#[test]
fn a_union_or_intersection_of_constructors_gets_no_construct_notes() {
    // Unions of 1,001 classes: their combined construct signature's
    // instance (each class's, reduced by subtype) and its parameters
    // (intersected), which the check never asks for, are not asked.
    let unions =
        |classes: usize, unions: usize, class: &dyn Fn(usize, usize) -> String, read: &str| {
            let mut source = String::new();
            for j in 0..unions {
                for i in 0..=classes {
                    source.push_str(&class(j, i));
                }
                let parts: Vec<String> =
                    (0..=classes).map(|i| format!("typeof C{j}_{i}")).collect();
                source.push_str(&format!("declare const u{j}: {};\n", parts.join(" | ")));
            }
            source.push_str("class K { #own = 1; m() {\n");
            for j in 0..unions {
                source.push_str(&read.replace("{j}", &j.to_string()));
            }
            source.push_str("} }\n");
            source
        };
    let fields = |j: usize, i: usize| format!("class C{j}_{i} {{ f{i} = 1; }}\n");
    let parameters = |j: usize, i: usize| {
        format!("class C{j}_{i} {{ constructor(a: {{ k{i}: number }}) {{}} }}\n")
    };
    for (source, code) in [
        (unions(1000, 20, &fields, "u{j}.missing;\n"), "TS2339"),
        (unions(4000, 4, &parameters, "u{j}.#nope;\n"), "TS2339"),
    ] {
        let started = std::time::Instant::now();
        let all = checked_hints(&source, code);
        let elapsed = started.elapsed();
        assert!(!all.is_empty());
        let bound = if cfg!(debug_assertions) { 120 } else { 10 };
        assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    }
    // Of two classes, the same: no note; of one, the note.
    let classes = "class A { value = 1 }\nclass B { value = 2 }\n";
    let helps = one(
        &format!("{classes}declare const u: typeof A | typeof B;\nu.value;\n"),
        "TS2339",
    );
    assert!(!has(&helps, "note", "instance member"), "{helps:?}");
    let helps = one(&format!("{classes}A.value;\n"), "TS2339");
    assert!(has(&helps, "note", "instance member"), "{helps:?}");
}

#[test]
fn the_base_walks_of_an_accessibility_question_are_charged() {
    // A class of 10,000 bases deep reads a member of a class with a
    // `protected` one 20,000 times where the pin asks no accessibility
    // (a destructuring's names, a static read through an instance):
    // each question walks the bases, so the budget runs out and the last
    // get none; a `public` member asks nothing, and all keep theirs.
    let program = |modifier: &str, member: &str, reads: &str| {
        let mut source =
            format!("class P {{ {modifier} {member} = 1; }}\ninterface J0 {{ a0: number }}\n");
        for k in 1..=10_000 {
            source.push_str(&format!("interface J{k} extends J{} {{}}\n", k - 1));
        }
        source.push_str(&format!(
            "declare const K: new () => J10000;\nclass Last extends K {{\n  m(x: P) {{\n{reads}  }}\n}}\n"
        ));
        source
    };
    let names: Vec<String> = (0..20_000).map(|j| format!("zz{j}")).collect();
    let pattern = format!("    const {{ {} }} = x;\n", names.join(", "));
    let statics = "    x.k;\n".repeat(20_000);
    for (modifier, member, reads, code) in [
        ("protected", "p", pattern.as_str(), "TS2339"),
        ("protected static", "k", statics.as_str(), "TS2576"),
    ] {
        let started = std::time::Instant::now();
        let all = checked_hints(&program(modifier, member, reads), code);
        let elapsed = started.elapsed();
        assert_eq!(all.len(), 20_000, "{modifier}");
        assert!(!all[0].is_empty(), "{modifier}");
        assert!(all[19_999].is_empty(), "{modifier}: {:?}", all[19_999]);
        let bound = if cfg!(debug_assertions) { 120 } else { 10 };
        assert!(elapsed.as_secs() < bound, "{modifier}: {elapsed:?}");
    }
    let all = checked_hints(&program("public", "p", &pattern), "TS2339");
    assert!(!all[19_999].is_empty());
}

#[test]
fn a_base_walk_counts_each_path_of_its_bases() {
    // Interfaces each extending the two before, 36 deep: the checker's
    // walk takes every path (some 48 million, exponential in the depth;
    // the pin's own check walks them too, in under a second), more than
    // the budget holds, so the question is not asked and the
    // destructuring gets no list; of one base each, it does.
    let program = |two: bool| {
        let mut source = String::from(
            "class P { protected p = 1; q = 2; }\ninterface J0 { a0: number }\ninterface J1 extends J0 {}\n",
        );
        for k in 2..=36 {
            let bases = if two {
                format!("J{}, J{}", k - 1, k - 2)
            } else {
                format!("J{}", k - 1)
            };
            source.push_str(&format!("interface J{k} extends {bases} {{}}\n"));
        }
        source.push_str("declare const K: new () => J36;\nclass Last extends K { m(x: P) { const { zz } = x; } }\n");
        source
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program(true), "TS2339");
    let elapsed = started.elapsed();
    assert!(!has(&all[0], "candidates", "q"), "{:?}", all[0]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    let all = checked_hints(&program(false), "TS2339");
    assert!(has(&all[0], "candidates", "members: q"), "{:?}", all[0]);
}

#[test]
fn each_route_of_an_accessibility_questions_walk_is_charged() {
    // Interfaces each extending the two before, 36 deep (the checker's
    // walk takes every path, some 48 million), reached by each route the
    // question walks: a type parameter's base constraint, an
    // intersection's part, the class of a `this` parameter, and a
    // receiver read in a class derived from the member's. Charged, the
    // question is not asked and the destructuring gets no list; of one
    // base each, it does.
    let diamond = |two: bool, root: &str| {
        let mut source = format!(
            "class P {{ protected p = 1; q = 2; }}\ninterface J0 {root}{{ a0: number }}\ninterface J1 extends J0 {{}}\n"
        );
        for k in 2..=36 {
            let bases = if two {
                format!("J{}, J{}", k - 1, k - 2)
            } else {
                format!("J{}", k - 1)
            };
            source.push_str(&format!("interface J{k} extends {bases} {{}}\n"));
        }
        source
    };
    let routes = [
        (
            "a type parameter",
            "extends P ",
            "class E extends P { m<T extends J36>(t: T) { const { zz } = t; } }\n",
        ),
        (
            "an intersection",
            "extends P ",
            "class E extends P { m(t: J36 & { r: number }) { const { zz } = t; } }\n",
        ),
        (
            "a `this` parameter",
            "",
            "export function f(this: J36, x: P) { const { zz } = x; }\n",
        ),
        (
            "a receiver in a derived class",
            "extends P ",
            "class E extends P { m(t: J36) { const { zz } = t; } }\n",
        ),
    ];
    let mut failures = Vec::new();
    for (route, root, read) in routes {
        let started = std::time::Instant::now();
        let all = checked_hints(&format!("{}{read}", diamond(true, root)), "TS2339");
        let elapsed = started.elapsed();
        let bound = if cfg!(debug_assertions) { 120 } else { 10 };
        if all.len() != 1 || has(&all[0], "candidates", "q") {
            failures.push(format!("{route}: listed {all:?}"));
        } else if elapsed.as_secs() >= bound {
            failures.push(format!("{route}: {elapsed:?}"));
        }
        let all = checked_hints(&format!("{}{read}", diamond(false, root)), "TS2339");
        if all.len() != 1 || !has(&all[0], "candidates", "q") {
            failures.push(format!("{route}: one base, not listed {all:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_combined_members_question_is_charged_per_constituent() {
    // A union of 40 classes derived from `P` read in a class whose bases
    // are a diamond 32 deep (some 7 million paths, within the budget once)
    // and not `P`: the question walks the class's bases once per
    // constituent of the member; charged, no list. A union of two:
    // listed.
    let program = |parts: usize| {
        let mut source = String::from(
            "class P { protected p = 1; q = 2; }\ninterface J0 { a0: number }\ninterface J1 extends J0 {}\n",
        );
        for k in 2..=32 {
            source.push_str(&format!(
                "interface J{k} extends J{}, J{} {{}}\n",
                k - 1,
                k - 2
            ));
        }
        let union: Vec<String> = (0..parts).map(|i| format!("C{i}")).collect();
        for i in 0..parts {
            source.push_str(&format!("class C{i} extends P {{ c{i} = 1; }}\n"));
        }
        source.push_str(&format!(
            "declare const K: new () => J32;\nclass E extends K {{ m(x: {}) {{ const {{ zz }} = x; }} }}\n",
            union.join(" | ")
        ));
        source
    };
    let all = checked_hints(&program(40), "TS2339");
    assert!(!has(&all[0], "candidates", "q"), "{:?}", all[0]);
    let all = checked_hints(&program(2), "TS2339");
    assert!(has(&all[0], "candidates", "q"), "{:?}", all[0]);
}

#[test]
fn a_class_of_no_name_is_neither_lifted_nor_named() {
    // `export default class {}` is `default` to the pin, which no program
    // can write: no declaration, no rewrite to it.
    let source = "export default class { static k = 1; v = 1; m() { return this.k + this.zz; } }\n";
    let helps = one(source, "TS2339");
    assert!(!has(&helps, "declaration", "default"), "{helps:?}");
    assert!(has(&helps, "candidates", "members: m(), v"), "{helps:?}");
    assert!(is_advice(&one(source, "TS2576"), 2576));
    // A named class: lifted.
    let helps = one(
        "export default class Named { v = 1; m() { return this.zz; } }\n",
        "TS2339",
    );
    assert!(has(&helps, "declaration", "class Named {"), "{helps:?}");
}

#[test]
fn a_long_missing_names_ranking_is_charged() {
    // 6,000 keys of 300 bytes missing from a type of 40,000 members
    // (cached, as a type's are): no distance is compared past 256 bytes,
    // but each member is still ranked, so the budget runs out.
    let keys: Vec<String> = (0..40_000).map(|i| format!("\"m{i}\"")).collect();
    let long = "q".repeat(300);
    let reads: String = (0..6000)
        .map(|j| format!("export type T{j} = R[\"{long}{j}\"];\n"))
        .collect();
    let source = format!(
        "type K = {};\nexport type R = Record<K, number>;\n{reads}",
        keys.join(" | ")
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 6000);
    assert!(!all[0].is_empty());
    assert!(all[5999].is_empty(), "{:?}", all[5999]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn a_union_instances_lookup_is_charged() {
    // A constructor of an instance that is a union of 20,000 parts, read
    // 20,000 times by names no part has: each lookup reads every part,
    // so the budget runs out and the last get none.
    let parts: Vec<String> = (0..20_000).map(|i| format!("{{ p{i}: 1 }}")).collect();
    let names: Vec<String> = (0..20_000).map(|j| format!("k{j}: 1")).collect();
    let reads: String = (0..20_000).map(|j| format!("c.k{j};\n")).collect();
    let source = format!(
        "export type U = {};\nexport interface C {{ new(): U }}\nexport const names = {{ {} }};\ndeclare const c: C;\n{reads}",
        parts.join(" | "),
        names.join(", ")
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 20_000);
    assert!(!all[0].is_empty());
    assert!(all[19_999].is_empty(), "{:?}", all[19_999]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn a_receiver_chains_links_are_read_from_the_check() {
    // 25 reads of a static through 2,000 links of index signatures:
    // each link's member is the check's record, not asked again (which
    // would check the chain again at each link); an index signature's
    // read has no getter, so the read is rewritten.
    let link = ".a".repeat(2000);
    let reads = format!("  r{link}.b.s;\n").repeat(25);
    let source = format!(
        "class C {{ static s = 1; }}\ninterface R {{ [k: `a${{string}}`]: R; [k: `b${{string}}`]: C; }}\nfunction f(r: R) {{\n{reads}}}\n"
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2576");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 25);
    assert!(has(&all[24], "rewrite", "`C.s`"), "{:?}", all[24]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn what_an_instances_lookup_makes_is_spent() {
    // 4,000 constructors, each of a distinct instance of a mapped type of
    // 5,000 members, read by a name: each lookup resolves its instance's
    // members, which the checker makes; spent, the budget runs out.
    let members: String = (0..5000).map(|j| format!("  k{j}: 1;\n")).collect();
    let reads: String = (0..4000)
        .map(|i| format!("function f{i}(c: Ctor<{i}>) {{\n  c.zz;\n}}\n"))
        .collect();
    let source = format!(
        "interface Big {{\n{members}}}\ninterface Ctor<T> {{ new (): {{ [K in keyof Big]: T }}; }}\n{reads}"
    );
    let started = std::time::Instant::now();
    let all = checked_hints(&source, "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 4000);
    assert!(!all[0].is_empty());
    assert!(all[3999].is_empty(), "{:?}", all[3999]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
}

#[test]
fn what_resolving_an_instance_makes_is_spent() {
    // 100 constructors, each returning a conditional type over a distinct
    // mapped type of 90,000 keys, read by a missing name: resolving each
    // instance evaluates its conditional (which the check of the read
    // never asks), relating a mapped type of 90,000 members; spent, the
    // budget runs out. A small instance that has the name gets its note.
    let program = |instance: &str, count: usize| {
        let mut source = String::from(
            "type D = \"0\"|\"1\"|\"2\"|\"3\"|\"4\"|\"5\"|\"6\"|\"7\"|\"8\"|\"9\";\n\
             type E = \"1\"|\"2\"|\"3\"|\"4\"|\"5\"|\"6\"|\"7\"|\"8\"|\"9\";\n\
             type K = `${E}${D}${D}${D}${D}`;\n\
             type Target = { [P in K]: number };\n",
        );
        source.push_str(&format!(
            "interface Ctor<T> {{ new(): T extends Target ? {instance} : 2 }}\n"
        ));
        for i in 0..count {
            source.push_str(&format!(
                "type M{i} = {{ [P in K]: {i} }};\ndeclare const c{i}: Ctor<M{i}>;\nc{i}.missing;\n"
            ));
        }
        source
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program("1", 100), "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 100);
    assert!(!all[0].is_empty());
    assert!(all[99].is_empty(), "{:?}", all[99]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    let all = checked_hints(&program("{ missing: 1 }", 1), "TS2339");
    assert!(
        has(&all[0], "note", "`missing` is an instance member"),
        "{:?}",
        all[0]
    );
}

#[test]
fn a_lifted_lines_printing_is_priced_before_it_runs() {
    // 300 declarations of 200 members, each typed by a union of 100,000
    // literals with no alias: the printer orders the whole union for
    // each line before it cuts the text; priced first, the lifts stop
    // when the budget is spent. A small union is lifted.
    let program = |literals: usize, declarations: usize| {
        let union: Vec<String> = (0..literals).map(|j| j.to_string()).collect();
        let mut source = format!("interface H {{ u: {} }}\n", union.join(" | "));
        for j in 0..declarations {
            let members: String = (0..200).map(|i| format!("  p{i}: H[\"u\"];\n")).collect();
            source.push_str(&format!(
                "interface D{j} {{\n{members}}}\nfunction f{j}(d: D{j}) {{\n  d.zz;\n}}\n"
            ));
        }
        source
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program(100_000, 300), "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 300);
    assert!(
        !has(&all[299], "declaration", "interface D299"),
        "{:?}",
        all[299]
    );
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    let all = checked_hints(&program(3, 1), "TS2339");
    assert!(
        has(&all[0], "declaration", "  p0: 0 | 1 | 2;\n"),
        "{:?}",
        all[0]
    );
}

/// One form of a lifted line whose printing reaches a union (`$U`) by
/// one arm of the walk that prices it (`print_cost`).
struct Priced {
    name: &'static str,
    /// Declarations before the lifted ones (`$U` replaced).
    prelude: &'static str,
    /// `interface` or `class`.
    kind: &'static str,
    /// The lifted declarations' type parameters, and the receiver's
    /// type arguments.
    parameters: &'static str,
    arguments: &'static str,
    /// One member (`$i` its index, `$U` the union), and how many.
    member: &'static str,
    members: usize,
    /// Whether the read is of the class (its statics).
    statics: bool,
    /// The literals of the union and the declarations, when priced.
    literals: usize,
    declarations: usize,
}

const GENERIC: &str = "<T extends Record<string, string>>";
const GENERIC_ARGUMENTS: &str = "<Record<string, string>>";

const PRICED: &[Priced] = &[
    Priced {
        name: "an alias's type arguments",
        prelude: "type W<X> = { w: X } | null;\n",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: W<$U>;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a reference's type arguments",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: Array<$U>;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a type literal's property",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: { q: $U };",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a type literal's index signature",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: { [k: string]: $U };",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a function type's return type",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: () => $U;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a function type's parameter",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: (a: $U) => void;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a function type's `this`",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: (this: $U) => void;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a function type's predicate",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: (a: unknown) => a is $U;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a type parameter's constraint",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: <V extends $U>() => void;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a type parameter's default",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: new <V = $U>() => V;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a constructor type's return type",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: new () => { q: $U };",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a conditional type's check and extends types",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: T extends $U ? 1 : 2;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a conditional type's branches",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: T extends string ? $U : 1;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "an `infer` type parameter's constraint",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: T extends [infer V extends $U] ? V : 2;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a mapped type's template",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: { [K in keyof T]: $U };",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "an indexed access's index",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: T[$U];",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "`keyof`'s type",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: keyof T[$U];",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a string mapping's type",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: Uppercase<T[$U]>;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a template literal's types",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: `a${T[$U]}`;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a substitution's base",
        prelude: "",
        kind: "interface",
        parameters: GENERIC,
        arguments: GENERIC_ARGUMENTS,
        member: "p$i: NoInfer<T[$U]>;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a union's origin",
        prelude: "type A = \"x\" | \"y\";\n",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: A | $U;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a reverse mapped type's property",
        prelude: "declare function unbox<R>(x: { [K in keyof R]: { v: R[K] } }): R;\ndeclare const k: $U;\nconst r = unbox({ a: { v: k } });\n",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "p$i: typeof r;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a method's inferred return type",
        prelude: "declare const k: $U;\n",
        kind: "class",
        parameters: "",
        arguments: "",
        member: "m$i() { return k; }",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a call signature",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "(a$i: 1): $U;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a construct signature",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "new (a$i: 1): $U;",
        members: 200,
        statics: false,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "a constructor",
        prelude: "",
        kind: "class",
        parameters: "",
        arguments: "",
        member: "constructor(a: 1, b$i: $U);",
        members: 200,
        statics: true,
        literals: 20_000,
        declarations: 20,
    },
    Priced {
        name: "an index signature",
        prelude: "",
        kind: "interface",
        parameters: "",
        arguments: "",
        member: "[k: number]: $U;",
        members: 1,
        statics: false,
        literals: 100_000,
        declarations: 600,
    },
];

/// The program of `form`: a union of `literals` literals with no alias,
/// and `declarations` lifted declarations, each read by a missing name.
fn priced_program(form: &Priced, literals: usize, declarations: usize) -> String {
    let union: Vec<String> = (0..literals).map(|j| j.to_string()).collect();
    let mut source = format!("interface H {{ u: {} }}\n", union.join(" | "));
    source.push_str(&form.prelude.replace("$U", "H[\"u\"]"));
    for j in 0..declarations {
        let members: String = (0..form.members)
            .map(|i| {
                let member = form.member.replace("$i", &i.to_string());
                format!("  {}\n", member.replace("$U", "H[\"u\"]"))
            })
            .collect();
        let (kind, parameters, arguments) = (form.kind, form.parameters, form.arguments);
        let implementation = if form.statics {
            "  constructor(...a: any[]) {}\n"
        } else {
            ""
        };
        let read = if form.statics {
            format!("D{j}.zz;")
        } else {
            format!("function f{j}(d: D{j}{arguments}) {{\n  d.zz;\n}}")
        };
        source.push_str(&format!(
            "{kind} D{j}{parameters} {{\n{members}{implementation}}}\n{read}\n"
        ));
    }
    source
}

#[test]
fn each_arm_of_a_lifted_lines_price_is_charged() {
    // Each form reaches a union of many literals with no alias, which the
    // printer lists in full before it cuts the line, through one arm of
    // the walk that prices the line: priced, the lifts stop when the
    // budget is spent (and in time), past the first; unpriced, each lift
    // costs its bytes and the last declaration is lifted. With a small
    // union, each form is lifted.
    let mut failures = Vec::new();
    for form in PRICED {
        let last = form.declarations - 1;
        let header = format!("{} D{last}", form.kind);
        let started = std::time::Instant::now();
        let all = checked_hints(
            &priced_program(form, form.literals, form.declarations),
            "TS2339",
        );
        let elapsed = started.elapsed();
        let bound = if cfg!(debug_assertions) { 120 } else { 10 };
        if all.len() != form.declarations {
            failures.push(format!("{}: {} diagnostics", form.name, all.len()));
        } else if !has(&all[0], "declaration", &format!("{} D0", form.kind)) {
            failures.push(format!("{}: D0 not lifted", form.name));
        } else if has(&all[last], "declaration", &header) {
            failures.push(format!("{}: D{last} lifted", form.name));
        } else if elapsed.as_secs() >= bound {
            failures.push(format!("{}: {elapsed:?}", form.name));
        }
        let all = checked_hints(&priced_program(form, 3, 1), "TS2339");
        let header = format!("{} D0", form.kind);
        if all.len() != 1 || !has(&all[0], "declaration", &header) {
            failures.push(format!("{}: small form not lifted: {all:?}", form.name));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_walk_that_prices_a_line_stops_once_the_budget_is_spent() {
    // A member typed by a chain of instantiations, each a type literal of
    // 300,000 members and an index signature to the next: each step of
    // the walk that prices the line resolves a new instantiation's
    // members (which the check never does). Spent step by step, the walk
    // stops once the budget is (unspent, it went 128 levels: 1.6 s and
    // 4.6 GB against the check's 0.27 s), and the lift is none. Timed
    // against the check alone (the same program, no hint) in the same
    // run, so that the machine's load scales both. A short
    // chain is lifted.
    let program = |members: usize| {
        let members: String = (0..members).map(|i| format!("a{i}: T; ")).collect();
        format!(
            "interface Chain<T> {{ v: {{ {members}[k: number]: Chain<[T]>[\"v\"] }} }}\n\
             interface I {{ p: Chain<1>[\"v\"] }}\ndeclare const i: I;\ni.missing;\n"
        )
    };
    let started = std::time::Instant::now();
    assert_eq!(checked_alone(&program(300_000)), 1);
    let control = started.elapsed();
    let started = std::time::Instant::now();
    let all = checked_hints(&program(300_000), "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 1);
    assert!(all[0].is_empty(), "{:?}", all[0]);
    let bound = control
        .saturating_mul(3)
        .saturating_add(std::time::Duration::from_millis(300));
    assert!(
        elapsed < bound,
        "{elapsed:?} against the check's {control:?}"
    );
    let all = checked_hints(&program(3), "TS2339");
    assert!(has(&all[0], "declaration", "interface I {"), "{:?}", all[0]);
}

/// The program of a list a lifted line prints in full: a union of
/// `literals` literals (`H["u"]`), the declaration `base` (`$U` the
/// union), and 30 declarations derived from it, each read by a missing
/// name (`$j` its index).
fn listed_program(literals: usize, base: &str, derived: &str) -> String {
    let union: Vec<String> = (0..literals).map(|j| j.to_string()).collect();
    let mut source = format!("interface H {{ u: {} }}\n", union.join(" | "));
    source.push_str(&base.replace("$U", "H[\"u\"]"));
    for j in 0..30 {
        source.push_str(&derived.replace("$j", &j.to_string()));
    }
    source
}

#[test]
fn each_list_a_lifted_line_prints_in_full_is_priced() {
    // A constructor's or a method's 500 parameters, or a method's 500
    // overloads, each typed by a union of 10,000 literals: the line writes
    // each in full (the printer orders each union), past the walk's 256
    // steps; priced one by one, the first lift is made and the budget
    // runs out before the last. Two of each, of three literals: every
    // lift is made.
    let list = |count: usize, item: &dyn Fn(usize) -> String| {
        (0..count).map(item).collect::<Vec<String>>().join(", ")
    };
    let forms: [(&str, Box<dyn Fn(usize) -> String>, &str, &str); 3] = [
        (
            "a constructor's parameters",
            Box::new(move |count| {
                format!(
                    "class C {{ constructor({}) {{}} }}\n",
                    list(count, &|i| format!("a{i}: $U"))
                )
            }),
            "class D$j extends C {}\nD$j.zz;\n",
            "class D",
        ),
        (
            "a method's parameters",
            Box::new(move |count| {
                format!(
                    "class C {{ m({}) {{}} }}\n",
                    list(count, &|i| format!("a{i}: $U"))
                )
            }),
            "class D$j extends C {}\nfunction f$j(d: D$j) { d.zz; }\n",
            "class D",
        ),
        (
            "a method's overloads",
            Box::new(|count| {
                let overloads: String = (0..count)
                    .map(|i| format!("  m(a: $U, b{i}: 0): void;\n"))
                    .collect();
                format!("interface I {{\n{overloads}}}\n")
            }),
            "interface D$j extends I {}\nfunction f$j(d: D$j) { d.zz; }\n",
            "interface D",
        ),
    ];
    let mut failures = Vec::new();
    for (name, base, derived, header) in &forms {
        let started = std::time::Instant::now();
        let all = checked_hints(&listed_program(10_000, &base(500), derived), "TS2339");
        let elapsed = started.elapsed();
        let bound = if cfg!(debug_assertions) { 120 } else { 10 };
        if all.len() != 30 {
            failures.push(format!("{name}: {} diagnostics", all.len()));
        } else if !has(&all[0], "declaration", &format!("{header}0")) {
            failures.push(format!("{name}: D0 not lifted {:?}", all[0]));
        } else if has(&all[29], "declaration", &format!("{header}29")) {
            failures.push(format!("{name}: D29 lifted"));
        } else if elapsed.as_secs() >= bound {
            failures.push(format!("{name}: {elapsed:?}"));
        }
        let all = checked_hints(&listed_program(3, &base(2), derived), "TS2339");
        if all.len() != 30 || !has(&all[29], "declaration", &format!("{header}29")) {
            failures.push(format!("{name}: small, D29 not lifted {all:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_signatures_optional_parameters_are_priced_by_their_count_squared() {
    // A method of 20,000 parameters with initializers: printing it asks
    // each whether it is optional, which finds its index among them
    // (20,000 squared); priced, no lift is made (unpriced: 30 lifts, 24
    // s). Three: each is lifted.
    let program = |count: usize| {
        let parameters: Vec<String> = (0..count).map(|i| format!("a{i} = 0")).collect();
        listed_program(
            3,
            &format!("class C {{ m({}) {{}} }}\n", parameters.join(", ")),
            "class D$j extends C {}\nfunction f$j(d: D$j) { d.zz; }\n",
        )
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program(20_000), "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 30);
    assert!(!has(&all[0], "declaration", "class D0"), "{:?}", all[0]);
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    let all = checked_hints(&program(3), "TS2339");
    assert!(
        has(&all[29], "declaration", "m(a0?: number"),
        "{:?}",
        all[29]
    );
}

#[test]
fn an_optional_members_union_is_charged_its_parts() {
    // 2,000 optional members typed by an alias of 20,000 literals: the
    // line filters `undefined` from each member's union part by part,
    // which the walk (by the union's origin, `K | undefined`) does not
    // see; charged its parts, no lift is made (unpriced: most are).
    // Three of three: lifted.
    let program = |literals: usize, members: usize| {
        let union: Vec<String> = (0..literals).map(|j| j.to_string()).collect();
        let fields: String = (0..members).map(|i| format!("  a{i}?: K;\n")).collect();
        let mut source = format!(
            "type K = {};\ninterface I {{\n{fields}}}\n",
            union.join(" | ")
        );
        for j in 0..20 {
            source.push_str(&format!(
                "interface D{j} extends I {{}}\nfunction f{j}(d: D{j}) {{ d.zz; }}\n"
            ));
        }
        source
    };
    let all = checked_hints(&program(20_000, 2_000), "TS2339");
    assert_eq!(all.len(), 20);
    assert!(!has(&all[1], "declaration", "interface D1"), "{:?}", all[1]);
    let all = checked_hints(&program(3, 3), "TS2339");
    assert!(has(&all[19], "declaration", "a0?: K;"), "{:?}", all[19]);
}

#[test]
fn each_level_of_a_printed_nesting_is_priced_at_its_cost() {
    // 60 interfaces of 400 members, each typed by a tuple nested 200
    // deep (once, through a base's type argument): the printer writes
    // each level of each line, some 50 to 600 ns a level; priced so, the
    // first lift is made and the budget runs out long before the last
    // (priced a unit a level, 2 s: 93 of 150 lifted). One deep: each is
    // lifted.
    let program = |depth: usize| {
        let deep = format!("{}number{}", "[".repeat(depth), "]".repeat(depth));
        let members: String = (0..400).map(|i| format!("x{i}: T; ")).collect();
        let mut source = format!(
            "export {{}};\ninterface Base<T> {{ {members}}}\ninterface I0 extends Base<{deep}> {{}}\n"
        );
        for k in 1..60 {
            source.push_str(&format!("interface I{k} extends I0 {{}}\n"));
        }
        for k in 0..60 {
            source.push_str(&format!(
                "const i{k} = null as unknown as I{k};\ni{k}.nope;\n"
            ));
        }
        source
    };
    let started = std::time::Instant::now();
    let all = checked_hints(&program(200), "TS2339");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 60);
    assert!(has(&all[0], "declaration", "interface I0"), "{:?}", all[0]);
    assert!(
        !has(&all[59], "declaration", "interface I59"),
        "{:?}",
        all[59]
    );
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(elapsed.as_secs() < bound, "{elapsed:?}");
    let all = checked_hints(&program(1), "TS2339");
    assert!(
        has(&all[59], "declaration", "interface I59"),
        "{:?}",
        all[59]
    );
}

#[test]
fn a_union_written_by_its_origin_is_priced_by_it() {
    // `A | null`, with `A` an alias of a union of 20,000 literals: the
    // printer writes the origin (`A | null`), not the parts; priced by
    // the origin, every declaration is lifted.
    let union: Vec<String> = (0..20_000).map(|j| j.to_string()).collect();
    let mut source = format!("type A = {};\n", union.join(" | "));
    for j in 0..20 {
        let members: String = (0..200).map(|i| format!("  p{i}: A | null;\n")).collect();
        source.push_str(&format!(
            "interface D{j} {{\n{members}}}\nfunction f{j}(d: D{j}) {{\n  d.zz;\n}}\n"
        ));
    }
    let all = checked_hints(&source, "TS2339");
    assert_eq!(all.len(), 20);
    assert!(
        has(&all[19], "declaration", "  p0: A | null;\n"),
        "{:?}",
        all[19]
    );
}

#[test]
fn a_regex_match_at_an_array_of_strings_says_how_to_make_one() {
    // Row `match-array-elements` (O-122, PRF-007).
    let note = "[note] an element of a regex match is `string | undefined`, as a group that took no part in the match is `undefined`: `[...match].filter((part) => part !== undefined)` gives a `string[]`, `Array.from(match, (part) => part ?? \"\")` one with a value for each group";
    for source in [
        "const words: string[] = \"a b\".match(/\\w+/g) ?? [];\n",
        "function f(m: RegExpMatchArray): readonly string[] { return m; }\n",
        "const words: string[] | null = \"a b\".match(/\\w+/g);\n",
        "function f(s: string): string[] | null { return s.match(/\\w+/g); }\n",
    ] {
        assert_eq!(one(source, "TS2322"), [note], "{source}");
    }
    assert_eq!(
        one(
            "function f(xs: string[]): void {}\nfunction g(m: RegExpExecArray): void { f(m); }\n",
            "TS2345"
        )
        .iter()
        .filter(|help| *help == note)
        .count(),
        1
    );
    assert!(
        one(
            "function f(xs?: string[]): void {}\nfunction g(m: RegExpExecArray): void { f(m); }\n",
            "TS2345"
        )
        .contains(&note.to_string())
    );
    // The note's repairs, and a target the note does not serve.
    assert_eq!(
        hints(
            "function f(match: RegExpMatchArray): string[] {\n  const parts: string[] = [...match].filter((part) => part !== undefined);\n  return parts.length > 0 ? parts : Array.from(match, (part) => part ?? \"\");\n}\n",
            "TS2322"
        ),
        Vec::<Vec<String>>::new()
    );
    let other = one(
        "function f(m: RegExpMatchArray): number[] { return m; }\n",
        "TS2322",
    );
    assert!(!other.iter().any(|help| help == note), "{other:?}");
}

/// A probe for a session: the hints of the program in `HINT_PROBE`,
/// printed (`cargo test -p submilli-tsc --lib hints::tests::zz_probe --
/// --nocapture`); nothing without it.
#[test]
fn zz_probe() {
    let source = std::env::var("HINT_PROBE").unwrap_or_default();
    if source.is_empty() {
        return;
    }
    for diagnostic in structured(&source) {
        println!(
            "{} {} {:?}",
            diagnostic.code,
            diagnostic.message,
            (diagnostic.span.start, diagnostic.span.end)
        );
        for help in &diagnostic.help {
            println!(
                "  [{}] {}",
                help.kind(),
                help.text().replace('\n', "\n      ")
            );
        }
    }
}
