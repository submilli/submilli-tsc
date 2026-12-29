//! The model on checked programs (DIA-001): the code and the rule of each
//! diagnostic as the front end reports it, before the projection, the
//! order and notes of an STC0027 and the pin's errors that follow from it
//! (I-038), types printed in full, and the renderers on a real program.

use submilli_front_end::{FileId, Span};

use super::{Code, Diagnostic, Help, SourceTable, Stc};

const FILE: FileId = FileId(0);

/// The diagnostics of the script `source`, structured, as `TscFrontEnd`
/// reports them before it projects them.
fn structured(source: &str) -> Vec<Diagnostic> {
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let (tree, _) = crate::SyntaxTree::parse(source, FILE).unwrap();
    crate::compile_thread::run("dia001-test", || {
        crate::typechecker::infer::infer_script_structured(
            None,
            source,
            "main",
            &tree,
            &packages,
            &[],
            None,
            crate::features::Features::ALL,
        )
    })
    .unwrap()
    .unwrap()
    .1
}

/// The text of `source` at `span`.
fn at(source: &str, span: Span) -> &str {
    let start = usize::try_from(span.start).unwrap();
    let end = usize::try_from(span.end).unwrap();
    &source[start..end]
}

#[test]
fn each_rules_diagnostic_carries_its_code_and_row() {
    // STC0037 (two of its rows), STC0025 and the pin's TS2322.
    let source = "class A {\n  constructor(public v: number) {}\n}\nclass B extends A {\n  constructor() {\n    const r = super(1);\n  }\n  m(): number {\n    return { ...this }.m();\n  }\n}\nconst s: string = 1;\nfunction main(): number {\n  const K = B;\n  return 0;\n}\n";
    let found: Vec<(Code, &str, Option<&str>)> = structured(source)
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code,
                at(source, diagnostic.span),
                diagnostic.rule,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (Code::Ts(2322), "s", None),
            (
                Code::Stc(Stc::ClassForm),
                "super(1)",
                Some("super-call-value")
            ),
            (Code::Stc(Stc::ClassForm), "...this", Some("this-spread")),
            (Code::Stc(Stc::NotLowered), "B", Some("not-lowered")),
        ],
        "{source}"
    );
    // Each STC row is one of its code's.
    for diagnostic in structured(source) {
        if let (Code::Stc(code), Some(row)) = (diagnostic.code, diagnostic.rule) {
            assert!(code.rows().contains(&row), "{code}: {row}");
        }
    }
}

#[test]
fn each_class_form_names_its_row() {
    // STC0037 reports thirteen rows of `docs/divergences.md`: each finding
    // names its own (`class_rules::Finding::row`), on both sides of each
    // distinction the rule draws between two rows.
    let pair = "class A {\n  v = 1;\n  get g(): number {\n    return this.v;\n  }\n  set g(n: number) {\n    this.v = n;\n  }\n}\n";
    let getter = "class A {\n  v = 1;\n  get g(): number {\n    return this.v;\n  }\n}\n";
    let setter = "class S extends A {\n  override set g(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number { return new S().v; }\n";
    let mapped = |ty: &str| {
        format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  a(): number {{\n    const s: {ty} = this;\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().a(); }}\n"
        )
    };
    let cases: Vec<(String, &str, &str)> = vec![
        (
            "function f(): number {\n  return new.target === undefined ? 0 : 1;\n}\nfunction main(): number { return f(); }\n".to_string(),
            "new.target",
            "new-target-function",
        ),
        (
            "const o = {\n  toString(): string {\n    return \"o\" + super.toString();\n  },\n};\nfunction main(): string { return o.toString(); }\n".to_string(),
            "super.toString",
            "super-object-literal",
        ),
        (
            "class C {\n  [+0x10]: number = 1;\n}\nfunction main(): number { return 0; }\n".to_string(),
            "[+0x10]",
            "computed-name-key",
        ),
        // A setter alone over a getter and its setter, over a getter alone,
        // over an abstract getter, over an auto-accessor (a getter and a
        // setter), and over a static field.
        (format!("{pair}{setter}"), "g", "accessor-half-redefinition"),
        (
            format!("{getter}{}", setter.replace("override ", "")),
            "g",
            "setter-over-getter",
        ),
        (
            "abstract class X {\n  abstract get g(): number;\n}\nclass Y extends X {\n  set g(n: number) {}\n}\nfunction main(): number { return 0; }\n".to_string(),
            "g",
            "setter-over-getter",
        ),
        (
            "class A {\n  accessor g = 1;\n}\nclass S extends A {\n  override set g(n: number) {}\n}\nfunction main(): number { return 0; }\n".to_string(),
            "g",
            "accessor-half-redefinition",
        ),
        (
            "class A {\n  static s = \"a\";\n}\nclass C extends A {\n  static set s(v: string) {}\n}\nfunction main(): number { return 0; }\n".to_string(),
            "s",
            "super-write-below-setter",
        ),
        (
            "class C {\n  static s = 2;\n  static m(): number {\n    return this.s;\n  }\n}\nfunction main(): number {\n  const f = C.m;\n  return f();\n}\n".to_string(),
            "C.m",
            "static-method-value-this",
        ),
        // A spread of `this`, and of a mapped type over it.
        (
            "class P {\n  m(): number {\n    return 2;\n  }\n  c(): number {\n    return { ...this }.m === undefined ? 0 : 1;\n  }\n}\nfunction main(): number { return 0; }\n".to_string(),
            "...this",
            "this-spread",
        ),
        (mapped("Pick<this, \"m\">"), "...s", "this-mapped-spread"),
        (
            "class B {\n  static make(): B {\n    return new this(2);\n  }\n  constructor(n: number, m?: number) {}\n}\nclass D extends B {\n  constructor(n: number, s?: string) {\n    super(n);\n  }\n}\nfunction main(): number { return 0; }\n".to_string(),
            "s?: string",
            "static-this-construct",
        ),
        (
            "class B {\n  static s: number | string = \"a\";\n}\nclass C extends B {\n  static f(): number {\n    super.s = 5;\n    const v = super.s;\n    return v;\n  }\n}\nfunction main(): number { return C.f(); }\n".to_string(),
            "super.s",
            "super-write-narrowing",
        ),
        (
            "class P {\n  static make(): P {\n    return new this();\n  }\n}\nabstract class Q extends P {\n  abstract m(): number;\n}\nclass R extends Q {\n  m(): number {\n    return 2;\n  }\n}\nfunction main(): number { return 0; }\n".to_string(),
            "m",
            "abstract-this-construct",
        ),
    ];
    for (source, place, row) in &cases {
        let found: Vec<(&str, Option<&str>)> = structured(source)
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::Stc(Stc::ClassForm))
            .map(|diagnostic| (at(source, diagnostic.span), diagnostic.rule))
            .collect();
        assert!(
            found.contains(&(*place, Some(*row))),
            "{row}: {found:?}\n{source}"
        );
        assert!(Stc::ClassForm.rows().contains(row), "{row}");
    }
}

#[test]
fn an_unavailable_name_comes_before_the_errors_that_follow_from_it() {
    // I-038 (D-821): `globalThis.nope` is the pin's TS7017 in the use of
    // `globalThis`; the STC0027 comes first, and the TS7017 says it
    // follows.
    // The TS2322 after it, of no such use, has its own alone.
    let source = "const f = globalThis.nope;\nconst n: number = \"x\";\n";
    let found = structured(source);
    let codes: Vec<(Code, &str)> = found
        .iter()
        .map(|diagnostic| (diagnostic.code, at(source, diagnostic.span)))
        .collect();
    assert_eq!(
        codes,
        [
            (Code::Stc(Stc::CheckerOnlyName), "globalThis"),
            (Code::Ts(7017), "nope"),
            (Code::Ts(2322), "n"),
        ]
    );
    let follows = Help::Note {
        text: "this error follows from `globalThis` is not available in Submilli, reported before it (STC0027)".to_string(),
    };
    assert_eq!(found.get(1).map(|d| d.help.clone()), Some(vec![follows]));
    let own = Help::Note {
        text: "give a value of the type `number`, or declare the place to take `string` too"
            .to_string(),
    };
    assert_eq!(found.get(2).map(|d| d.help.clone()), Some(vec![own]));
    // Without an error in its use, the STC0027 comes after the pin's.
    let source = "const n: number = \"x\";\nconst f = globalThis;\n";
    let codes: Vec<Code> = structured(source).iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::Ts(2322), Code::Stc(Stc::CheckerOnlyName)]);
    // A call's use is its callee: the pin's TS2349 at `globalThis` follows
    // from it, the TS2304 of an argument does not.
    // (Of the pin's, the count of notes that say so: the TS2304 has its
    // own hints, DIA-002.)
    let source = "globalThis(nope);\n";
    let found = structured(source);
    let follows_notes = |d: &Diagnostic| {
        d.help
            .iter()
            .filter(|help| matches!(help, Help::Note { text } if text.starts_with("this error follows from")))
            .count()
    };
    let shown: Vec<(Code, &str, usize)> = found
        .iter()
        .map(|d| match d.code {
            Code::Ts(_) => (d.code, at(source, d.span), follows_notes(d)),
            Code::Stc(_) => (d.code, at(source, d.span), d.help.len()),
        })
        .collect();
    assert_eq!(
        shown,
        [
            (Code::Stc(Stc::CheckerOnlyName), "globalThis", 1),
            (Code::Ts(2349), "globalThis", 1),
            (Code::Ts(2304), "nope", 0),
        ]
    );
    // A name reached as a member (`globalThis.Symbol`): its use is the
    // access its access is the object of, so the TS2339 at `for` follows
    // from `Symbol`, the innermost.
    let source = "const a = globalThis.Symbol.for(\"x\");\n";
    let shown: Vec<(Code, &str, Vec<String>)> = structured(source)
        .iter()
        .map(|d| {
            (
                d.code,
                at(source, d.span),
                d.help.iter().map(Help::text).collect(),
            )
        })
        .collect();
    let symbol = "this error follows from `Symbol` is not available in Submilli, reported before it (STC0027)";
    assert!(
        shown
            .iter()
            .any(|(code, place, help)| *code == Code::Ts(2339)
                && *place == "for"
                && help == &[symbol.to_string()]),
        "{shown:?}"
    );
    // An element access of the name: its TS7053 spans the access and
    // follows from the name; an error of its argument's own does not.
    let source = "const a = globalThis[\"nope\"];\nconst k: string = \"x\";\nconst b = globalThis[k];\nconst c = globalThis[nope];\n";
    let shown: Vec<(Code, &str, usize)> = structured(source)
        .iter()
        .map(|d| (d.code, at(source, d.span), follows_notes(d)))
        .collect();
    for access in ["globalThis[\"nope\"]", "globalThis[k]"] {
        assert!(
            shown.contains(&(Code::Ts(7053), access, 1)),
            "{access}: {shown:?}"
        );
    }
    assert!(shown.contains(&(Code::Ts(2304), "nope", 0)), "{shown:?}");
    // A name that is an element access's argument is a use of its own
    // inside the hole: the TS2538 at `Symbol` follows from `Symbol`. And
    // a string key's use is its access from its object's start, which
    // holds the object's own use: `for`'s TS2339 follows from `Symbol`.
    let source = "const e = globalThis[Symbol];\nconst g = globalThis[\"globalThis\"][\"Symbol\"].for(\"x\");\n";
    let found = structured(source);
    let noted = |code: i32, place: &str, name: &str| {
        found.iter().any(|d| {
            d.code == Code::Ts(code)
                && at(source, d.span) == place
                && d.help.iter().map(Help::text).collect::<Vec<_>>()
                    == [format!(
                        "this error follows from `{name}` is not available in Submilli, reported before it (STC0027)"
                    )]
        })
    };
    assert!(noted(2538, "Symbol", "Symbol"), "{found:?}");
    assert!(noted(2339, "for", "Symbol"), "{found:?}");
    // A string key that names the member (D-108): its use is the access
    // and the access after it, so `for`'s TS2339 follows from `Symbol`;
    // a key that names no checker-only member relates nothing.
    let source = "const a = globalThis[\"Symbol\"].for(\"x\");\nconst o = { p: 1 };\nconst b = o[\"p\"].nope;\n";
    let found = structured(source);
    let symbol = "this error follows from `Symbol` is not available in Submilli, reported before it (STC0027)";
    let at_for = found.iter().find(|d| at(source, d.span) == "for");
    assert_eq!(
        at_for.map(|d| (d.code, d.help.iter().map(Help::text).collect::<Vec<_>>())),
        Some((Code::Ts(2339), vec![symbol.to_string()])),
        "{found:?}"
    );
    let nope = found.iter().find(|d| at(source, d.span) == "nope");
    assert_eq!(
        nope.map(|d| (d.code, follows_notes(d))),
        Some((Code::Ts(2339), 0)),
        "{found:?}"
    );
    // The object of a member name's access is a hole in its use: the pin's
    // own errors there (`nope`, the comma, the arithmetic) take no note,
    // while `for`'s TS2339 still follows from `Symbol`.
    let source = "const z = (nope ? globalThis : globalThis).Symbol.for(\"x\");\nconst y = (nope2, globalThis)[\"Symbol\"].for(\"x\");\nconst w = (1 + \"a\" * 2, globalThis).Symbol;\n";
    let found = structured(source);
    let fors = found
        .iter()
        .filter(|d| d.code == Code::Ts(2339) && at(source, d.span) == "for")
        .map(|d| d.help.iter().map(Help::text).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(
        fors,
        [vec![symbol.to_string()], vec![symbol.to_string()]],
        "{found:?}"
    );
    let in_objects: Vec<(Code, usize)> = found
        .iter()
        .filter(|d| matches!(d.code, Code::Ts(2304 | 2695 | 2362)))
        .map(|d| (d.code, follows_notes(d)))
        .collect();
    assert!(in_objects.len() >= 4, "{found:?}");
    assert!(in_objects.iter().all(|(_, notes)| *notes == 0), "{found:?}");
    // Three levels of members: the uses nest (each starts at its access's
    // object), so `nope`'s TS7017 follows from the innermost, the third
    // `globalThis`, listed right before it.
    let source = "const n = globalThis.globalThis.globalThis.nope;\n";
    let found = structured(source);
    let error = found.iter().position(|d| d.code == Code::Ts(7017));
    assert_eq!(
        error.and_then(|i| found.get(i)).map(|d| d.help.len()),
        Some(1),
        "{found:?}"
    );
    let cause = error
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| found.get(i));
    assert_eq!(
        cause.map(|d| (d.code, d.span.start)),
        Some((Code::Stc(Stc::CheckerOnlyName), 32)),
        "{found:?}"
    );
    // An error of an enclosing expression that starts at the name is not
    // of its use: the TS2365 of `Symbol.iterator + 1` takes no note.
    let source = "const a = Symbol.iterator + 1;\n";
    let found = structured(source);
    let sum = found.iter().find(|d| d.code == Code::Ts(2365));
    assert!(
        sum.is_some_and(|d| d.help.iter().all(|help| !matches!(help, Help::Note { text } if text.starts_with("this error follows from")))),
        "{found:?}"
    );
}

#[test]
fn uses_of_a_long_chain_behind_long_trivia_are_found_in_linear_time() {
    // 4,000 names in one chain, whose nodes share their trivia: skipped
    // once per name, 1 MiB of it is 4 * 10^9 steps.
    let timed = |trivia: usize| {
        let source = format!(
            "const z =\n/*{}*/ {}nope;\n",
            " ".repeat(trivia),
            "globalThis.".repeat(4_000)
        );
        let started = std::time::Instant::now();
        let found = structured(&source);
        let elapsed = started.elapsed();
        let names = found
            .iter()
            .filter(|d| d.code == Code::Stc(Stc::CheckerOnlyName))
            .count();
        assert_eq!(names, 4_000);
        elapsed
    };
    let small = timed(1 << 16);
    let large = timed(1 << 20);
    assert!(
        large < small * 4 + std::time::Duration::from_secs(1),
        "{small:?} for 64 KiB, {large:?} for 1 MiB"
    );
}

#[test]
fn submilli_mode_prints_a_type_in_full() {
    // The pin's default cuts a type of more than 160 characters with
    // `...` (`noErrorTruncation` unset); `submilli` mode does not.
    // (An object type: a union of literals is named by its base type
    // where its target is a primitive.)
    let members: Vec<String> = (0..40).map(|i| format!("m{i}: number")).collect();
    let source = format!(
        "function f(l: {{ {} }}): void {{\n  const n: number = l;\n}}\nfunction main(): number {{\n  return 0;\n}}\n",
        members.join("; ")
    );
    let found = structured(&source);
    let full = found
        .iter()
        .find(|diagnostic| diagnostic.code == Code::Ts(2322))
        .map(|diagnostic| diagnostic.message.clone())
        .unwrap_or_default();
    assert!(full.contains("m0: number; m1: number;"), "{full}");
    assert!(full.contains("m20: number;"), "{full}");
    assert!(full.contains("m39: number; }"), "{full}");
    assert!(!full.contains("..."), "{full}");
}

#[test]
fn the_text_renderer_shows_a_checked_programs_diagnostics() {
    let source = "let a: { x: { y: number } } = { x: { y: 1 } };\nlet b: { x: { y: string } } = a;\nconst k = globalThis;\n";
    let found = structured(source);
    let mut sources = SourceTable::new();
    sources.add(FILE, "c.ts", source);
    assert_eq!(
        super::text::render(&found, &sources),
        "error[TS2322]: Type '{ x: { y: number; }; }' is not assignable to type '{ x: { y: string; }; }'.\n\
         \x20 The types of 'x.y' are incompatible between these types.\n\
         \x20   Type 'number' is not assignable to type 'string'.\n\
         \x20--> c.ts:2:5\n\
         \x20 |\n\
         1 | let a: { x: { y: number } } = { x: { y: 1 } };\n\
         2 | let b: { x: { y: string } } = a;\n\
         \x20 |     ^\n\
         3 | const k = globalThis;\n\
         \x20 |\n\
         help: `x`: expected `{ y: string; }`, got `{ y: number; }`\n\
         \n\
         error[STC0027]: `globalThis` is not available in Submilli\n\
         \x20--> c.ts:3:11\n\
         \x20 |\n\
         2 | let b: { x: { y: string } } = a;\n\
         3 | const k = globalThis;\n\
         \x20 |           ^^^^^^^^^^\n\
         4 | \n\
         \x20 |\n\
         help: the runtime has no such global; the type checker declares it for its own use only\n\
         \x20 |\n\
         rule: `absent-globals` (docs/divergences.md)\n"
    );
}
