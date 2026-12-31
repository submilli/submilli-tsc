//! The rules after the check of the class forms TypeScript types otherwise
//! than JavaScript runs them (the operator's O-152 to O-158, D-430;
//! INT-068, `class_rules`), through the API: each form is rejected
//! (STC0037) in `submilli` mode with its repair, at the form, and the
//! lowering reports nothing of its own there (INT-026); each edge the rule
//! does not reject lowers, or keeps the refusal of its own owner. TypeScript
//! accepts each rejected program (`tsc --strict`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::TypedTypeDecl;
use submilli_front_end::{Diagnostic, FileId, TypedAst};

const FILE: FileId = FileId(4);

/// Each diagnostic of `source`: the text it is at, its message and its
/// help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    located(source, &diagnostics)
}

fn located(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String, Vec<String>)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// That `source` has exactly the diagnostics `expected` (at, message,
/// help).
fn rejected(source: &str, expected: &[(&str, &str, &str)]) {
    let expected: Vec<(String, String, Vec<String>)> = expected
        .iter()
        .map(|(at, message, help)| {
            (
                (*at).to_string(),
                (*message).to_string(),
                vec![(*help).to_string()],
            )
        })
        .collect();
    assert_eq!(found(source), expected, "{source}");
}

/// The typed AST of `source`, which must lower with no diagnostic.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of `source`'s diagnostics.
fn messages(source: &str) -> Vec<String> {
    found(source)
        .into_iter()
        .map(|(_, message, _)| message)
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

// O-152, row `super-call-value`.

const SUPER_VALUE: &str =
    "the value of `super(…)` is used: TypeScript types it `void`, but it is the instance";
const SUPER_VALUE_HELP: &str = "call `super(…);` as a statement, then use `this`";

/// A base `A` of one parameter, and a class `B` whose constructor's body
/// is `body`.
fn derived(body: &str) -> String {
    format!(
        "class A {{\n  constructor(public v: number) {{}}\n}}\nfunction show(s: unknown): string {{\n  return typeof s === \"string\" ? s : \"none\";\n}}\nclass B extends A {{\n  constructor() {{\n{body}\n  }}\n}}\nfunction main(): number {{ return new B().v; }}\n"
    )
}

#[test]
fn the_value_of_super_used_is_rejected() {
    for body in [
        "    const r = super(1);",
        "    show(super(1));",
        "    let r: unknown;\n    r = super(1);",
        "    const r = (show(\"x\"), super(1));",
        "    const r = (super(1), super(2));",
        "    const r = [super(1)];",
    ] {
        let source = derived(body);
        let found = found(&source);
        // `(super(1), super(2))`: the left one is discarded.
        let at = if body.contains("super(2)") {
            "super(2)"
        } else {
            "super(1)"
        };
        assert_eq!(
            found,
            [(
                at.to_string(),
                SUPER_VALUE.to_string(),
                vec![SUPER_VALUE_HELP.to_string()]
            )],
            "{source}"
        );
    }
}

#[test]
fn super_discarded_lowers() {
    for body in [
        "    super(1);",
        "    (super(1));",
        "    super(1), show(\"x\");",
        "    show(\"x\"), super(1);",
        "    void super(1);",
        "    for (super(1); show(\"x\") === \"y\"; ) {}",
        "    let i = 0;\n    for (; i < 0; super(1)) {\n      i++;\n    }\n    super(2);",
        "    super(1) as unknown;",
        "    (super(1) satisfies unknown);",
    ] {
        lowered(&derived(body));
    }
}

#[test]
fn super_where_the_pin_rejects_it_is_the_pin_s_error_alone() {
    // A nested arrow (TS2337), a method (TS2337), a class of no base
    // (TS17005), an object literal's method (TS2337): no rule's error.
    for source in [
        derived("    super(0);\n    const f = () => super(1);"),
        "class A {}\nclass B extends A {\n  m(): void {\n    const r = super();\n  }\n}\nfunction main(): number { return 0; }".to_string(),
        "class N {\n  constructor() {\n    const r = super();\n  }\n}\nfunction main(): number { return 0; }".to_string(),
        "const o = {\n  m(): void {\n    const r = super();\n  },\n};\nfunction main(): number { return 0; }".to_string(),
    ] {
        let found = messages(&source);
        assert!(!found.is_empty(), "{source}");
        assert!(
            found.iter().all(|message| message != SUPER_VALUE),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn super_as_an_operand_of_a_discarded_expression_is_a_use() {
    // The proposal's list of discarded positions, literally (D-431): a
    // conditional's branch, a logical operand and a `!` are uses (a cast
    // or a `satisfies` keeps the value as it is: `super_discarded_lowers`).
    for (body, at) in [
        ("    show(\"x\") ? super(1) : super(2);", "super(1)"),
        ("    show(\"x\") && super(1);", "super(1)"),
        // Submilli checks a `!` (O-42): it reads the value.
        ("    super(1)!;", "super(1)"),
    ] {
        let diagnostics = found(&derived(body));
        assert!(
            diagnostics
                .iter()
                .any(|(text, message, _)| text == at && message == SUPER_VALUE),
            "{body}\n{diagnostics:?}"
        );
    }
}

// O-153, row `new-target-function`.

const NEW_TARGET: &str =
    "`new.target` in a function is always `undefined`: a function is never constructed";
const NEW_TARGET_HELP: &str =
    "remove it, or declare a class and read `new.target` in its constructor";

#[test]
fn new_target_of_a_function_is_rejected() {
    for source in [
        "function f(): number {\n  return new.target === undefined ? 0 : 1;\n}\nfunction main(): number { return f(); }",
        "const g = function (): number {\n  return new.target.length;\n};\nfunction main(): number { return g(); }",
        "function f(): number {\n  const a = (): boolean => new.target === undefined;\n  return a() ? 0 : 1;\n}\nfunction main(): number { return f(); }",
    ] {
        rejected(source, &[("new.target", NEW_TARGET, NEW_TARGET_HELP)]);
    }
}

#[test]
fn new_target_elsewhere_is_no_rule_s() {
    // Of a constructor, the class `new` names: row `class-values`
    // (EXT-001), refused.
    let source = "class C {\n  x = 1;\n  constructor() {\n    console.log(new.target === C);\n  }\n}\nfunction main(): number { return new C().x; }";
    assert_eq!(messages(source), [not_lowered("`new.target`")]);
    // Of a method, the pin's TS17013 alone.
    let source = "class C {\n  m(): boolean {\n    return new.target === undefined;\n  }\n}\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(!found[0].contains("is always `undefined`"), "{found:?}");
}

// O-154, row `super-object-literal`.

const SUPER_LITERAL: &str = "`super` is only valid inside a class method or constructor body";
const SUPER_LITERAL_HELP: &str = "declare a class that extends the base, or call the function directly (`Object.prototype.toString` has no Submilli form: write the string you need)";

#[test]
fn super_in_an_object_literal_s_method_is_rejected() {
    for (source, at) in [
        (
            "const o = {\n  toString(): string {\n    return \"o\" + super.toString();\n  },\n};\nfunction main(): string { return o.toString(); }",
            "super.toString",
        ),
        (
            "function main(): number {\n  const o = {\n    k(): number {\n      const f = (): string => super.toString();\n      return f().length;\n    },\n  };\n  return o.k();\n}",
            "super.toString",
        ),
        (
            "function main(): number {\n  const o = {\n    k(): boolean {\n      return super[\"hasOwnProperty\"](\"k\");\n    },\n  };\n  return o.k() ? 1 : 0;\n}",
            "super[\"hasOwnProperty\"]",
        ),
        // In a class's method too.
        (
            "class A {\n  m(): string {\n    return \"a\";\n  }\n}\nclass B extends A {\n  m(): string {\n    const o = {\n      toString(): string {\n        return \"o\" + super.toString();\n      },\n    };\n    return o.toString();\n  }\n}\nfunction main(): number { return 0; }",
            "super.toString",
        ),
    ] {
        rejected(source, &[(at, SUPER_LITERAL, SUPER_LITERAL_HELP)]);
    }
    // In an object literal's getter, which the lowering refuses for its
    // syntax beside the error.
    let source = "function main(): number {\n  const o = {\n    get k(): boolean {\n      return super[\"hasOwnProperty\"](\"k\");\n    },\n  };\n  return o.k ? 1 : 0;\n}";
    let found = messages(source);
    assert_eq!(
        found,
        [SUPER_LITERAL.to_string(), not_lowered("a `GetAccessor`")],
        "{source}"
    );
}

#[test]
fn super_of_a_class_or_past_a_function_is_no_rule_s() {
    // A class's `super` lowers.
    lowered(
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  m(): number {\n    const f = (): number => super.m();\n    return f() + 1;\n  }\n}\nfunction main(): number { return new B().m(); }",
    );
    // A call `super(…)` in an object literal's method, the pin's error
    // alone.
    let source =
        "const o = {\n  k(): void {\n    super();\n  },\n};\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert!(
        !found.is_empty() && found.iter().all(|message| message != SUPER_LITERAL),
        "{found:?}"
    );
    // Past a function expression, the pin's TS2660 alone.
    let source = "const o = {\n  k(): string {\n    const f = function (): string {\n      return super.toString();\n    };\n    return f();\n  },\n};\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert!(
        found.iter().all(|message| message != SUPER_LITERAL),
        "{found:?}"
    );
}

// O-155, row `computed-name-key`.

#[test]
fn a_signed_computed_name_javascript_keys_otherwise_is_rejected() {
    for (member, name, js) in [
        ("[-0]: number = 1;", "-0", "0"),
        ("[+1]: number = 1;", "+1", "1"),
        ("[+0](): number {\n    return 1;\n  }", "+0", "0"),
        ("static [+2.5]: number = 1;", "+2.5", "2.5"),
        ("get [-0](): number {\n    return 1;\n  }", "-0", "0"),
    ] {
        let source = format!("class C {{\n  {member}\n}}\nfunction main(): number {{ return 0; }}");
        let message = format!(
            "the member name `[{name}]` is the key `\"{js}\"` in JavaScript, but TypeScript names it `\"{name}\"`"
        );
        let help = format!("write the key JavaScript gives: `[{js}]` or `{js}`");
        rejected(&source, &[(&format!("[{name}]"), &message, &help)]);
    }
}

#[test]
fn a_signed_computed_name_s_message_shows_it_as_written() {
    let source = "class C {\n  [+0x10]: number = 1;\n}\nfunction main(): number { return 0; }";
    rejected(
        source,
        &[(
            "[+0x10]",
            "the member name `[+0x10]` is the key `\"16\"` in JavaScript, but TypeScript names it `\"+16\"`",
            "write the key JavaScript gives: `[16]` or `16`",
        )],
    );
}

#[test]
fn a_computed_name_javascript_keys_as_typescript_names_it_lowers() {
    lowered(
        "class C {\n  [-1]: number = 1;\n  [2]: number = 2;\n  [\"z\"]: number = 3;\n}\nfunction main(): number {\n  const c = new C();\n  return c[-1] + c[2] + c.z;\n}",
    );
    // In parentheses the binder gives it no name (a name the checker does
    // not bind, the lowering's refusal, EXT-001), no rule's.
    assert_eq!(
        messages(
            "class C {\n  [(-0)](): number {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }"
        ),
        [not_lowered(
            "the computed name `[(-0)]` of a member of the class `C`"
        )]
    );
    // An object literal's `[-0]` is named `"0"`, as JavaScript keys it.
    lowered("function main(): number {\n  const o = { [-0]: 1 };\n  return o[0];\n}");
}

// O-156, row `accessor-half-redefinition`.

#[test]
fn a_setter_alone_over_a_base_s_getter_is_rejected() {
    let base_pair = "class A {\n  v = 1;\n  get g(): number {\n    return this.v;\n  }\n  set g(n: number) {\n    this.v = n;\n  }\n}\n";
    let message = "the setter `g` hides the getter `g` of `A`: a read of `g` gives `undefined`";
    let help = "declare the getter too: `override get g(): number { return super.g; }`";
    for source in [
        format!(
            "{base_pair}class S extends A {{\n  override set g(n: number) {{\n    this.v = n * 10;\n  }}\n}}\nfunction main(): number {{ return new S().v; }}"
        ),
        // Through a class between that declares none.
        format!(
            "{base_pair}class M extends A {{}}\nclass S extends M {{\n  set g(n: number) {{\n    this.v = n * 10;\n  }}\n}}\nfunction main(): number {{ return new S().v; }}"
        ),
    ] {
        rejected(&source, &[("g", message, help)]);
    }
    // A static one, over a base's static pair.
    let source = "class A {\n  static v = 1;\n  static get g(): number {\n    return A.v;\n  }\n  static set g(n: number) {\n    A.v = n;\n  }\n}\nclass S extends A {\n  static override set g(n: number) {\n    A.v = n * 10;\n  }\n}\nfunction main(): number { return A.v; }";
    rejected(
        source,
        &[(
            "g",
            message,
            "declare the getter too: `static override get g(): number { return super.g; }`",
        )],
    );
}

#[test]
fn a_setter_alone_over_a_getter_of_a_class_rendered_as_an_interface_is_rejected() {
    // I-634 (O-159; O-156 of a pair): `RegExp` and the `Temporal` types,
    // whose accessors the global scope writes as an interface's properties.
    // The rule's error alone: no TS2415 of the setter's type, none of the
    // lowering's.
    for (base, class, name, ty) in [
        ("RegExp", "RegExp", "source", "string"),
        ("Temporal.PlainDate", "PlainDate", "year", "number"),
        ("Temporal.Duration", "Duration", "days", "number"),
        ("Temporal.Instant", "Instant", "epochMilliseconds", "number"),
        ("Map<string, number>", "Map", "size", "number"),
    ] {
        for between in ["", "class M extends BASE {}\n"] {
            let extended = if between.is_empty() { base } else { "M" };
            let source = format!(
                "{}class R extends {extended} {{\n  set {name}(v: {ty}) {{}}\n}}\nfunction main(): number {{ return 0; }}",
                between.replace("BASE", base)
            );
            rejected(
                &source,
                &[(
                    name,
                    &format!(
                        "the setter `{name}` hides the getter `{name}` of `{class}`: a read of `{name}` gives `undefined`"
                    ),
                    &format!(
                        "declare the getter too: `override get {name}(): {ty} {{ return super.{name}; }}`"
                    ),
                )],
            );
        }
    }
    // With its getter it lowers; so does a getter alone, a setter of
    // another name and a static of the name.
    for member in [
        "override get source(): string { return super.source; }\n  override set source(v: string) {}",
        "override get source(): string { return \"s\"; }",
        "set other(v: string) {}",
        "static set source(v: string) {}",
    ] {
        lowered(&format!(
            "class R extends RegExp {{\n  {member}\n}}\nfunction main(): number {{ return 0; }}"
        ));
    }
    // `lastIndex` is an instance's own data property, which no accessor of
    // a class hides (I-629): the class holds it by a name no source has, and a
    // read of an instance's is the property's, no write-only one's.
    for (source, own, behind) in [
        (
            "class R extends RegExp {\n  set lastIndex(v: number) {}\n}\nfunction main(): number { return new R(\"a\").lastIndex; }",
            0,
            1,
        ),
        (
            "class R extends RegExp {\n  get lastIndex(): number { return 4; }\n  set lastIndex(v: number) {}\n}\nclass S extends R {\n  set lastIndex(v: number) {}\n}\nfunction main(): number { return new S(\"a\").lastIndex; }",
            0,
            3,
        ),
        // One above that is abstract defines nothing.
        (
            "abstract class A extends RegExp {\n  abstract set lastIndex(v: number);\n}\nclass R extends A {\n  set lastIndex(v: number) {}\n}\nfunction main(): number { return 0; }",
            0,
            2,
        ),
        // A class that extends no `RegExp` keeps its own.
        (
            "class R {\n  get lastIndex(): number { return 4; }\n  set lastIndex(v: number) {}\n}\nfunction main(): number { return new R().lastIndex; }",
            2,
            0,
        ),
    ] {
        let typed_ast = lowered(source);
        let names: Vec<&str> = typed_ast
            .types
            .iter()
            .filter_map(|declaration| match declaration {
                TypedTypeDecl::Class(class) => Some(&class.accessors),
                _ => None,
            })
            .flatten()
            .map(|accessor| accessor.name().name.as_str())
            .collect();
        let count = |of: &str| names.iter().filter(|name| **name == of).count();
        assert_eq!(count("lastIndex"), own, "{source}{names:?}");
        assert_eq!(
            count("lastIndex of the prototype"),
            behind,
            "{source}{names:?}"
        );
    }
    // A method's name is the pin's error, no accessor's.
    let found = messages(
        "class R extends RegExp {\n  set exec(v: string) {}\n}\nfunction main(): number { return 0; }",
    );
    assert!(
        !found.is_empty() && found.iter().all(|message| !message.contains("hides")),
        "{found:?}"
    );
}

#[test]
fn a_getter_an_interface_merged_with_the_class_declares_defines_nothing() {
    // I-345: the interface's getter is the merged symbol's, but JavaScript's
    // class defines the setter alone; the merge itself is O-73's rejection
    // (INT-025), reported beside the rule's error.
    let message = "the setter `x` hides the getter `x` of `B`: a read of `x` gives `undefined`";
    let source = "class B {\n  v = 1;\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n}\nclass D extends B {\n  override set x(n: number) {\n    this.v = n * 10;\n  }\n}\ninterface D {\n  get x(): number;\n}\nfunction main(): number {\n  const b: B = new D();\n  return b.x;\n}";
    let found = found(source);
    assert!(
        found
            .iter()
            .any(|(at, found, _)| at == "x" && found == message),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|(_, found, _)| found == &common::merged_with_class("D")),
        "{found:?}"
    );
    // A base whose getter only an interface merged with it declares has no
    // pair of the class's: no finding of the rule.
    let source = "class B {\n  v = 1;\n  set x(n: number) {\n    this.v = n;\n  }\n}\ninterface B {\n  get x(): number;\n}\nclass D extends B {\n  override set x(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number {\n  return new D().v;\n}";
    assert_eq!(messages(source), [common::merged_with_class("B")]);
}

#[test]
fn an_abstract_setter_over_a_pair_hides_nothing() {
    let pair = "class A {\n  get g(): number {\n    return 1;\n  }\n  set g(v: number) {}\n}\nabstract class S extends A {\n  abstract override set g(v: number);\n}\n";
    // Lowers: JavaScript's `S.prototype` defines nothing for `g`.
    lowered(&format!(
        "{pair}class T extends S {{\n  override set g(v: number) {{}}\n  override get g(): number {{\n    return 2;\n  }}\n}}\nfunction main(): number {{\n  const a: A = new T();\n  return a.g;\n}}"
    ));
    // A setter alone below it hides `A`'s getter: rejected, past `S`.
    let source = format!(
        "{pair}class T extends S {{\n  override set g(v: number) {{}}\n}}\nfunction main(): number {{ return 0; }}"
    );
    let found = found(&source);
    assert!(
        found.iter().any(|(at, message, _)| at == "g"
            && message
                == "the setter `g` hides the getter `g` of `A`: a read of `g` gives `undefined`"),
        "{found:?}"
    );
}

#[test]
fn a_setter_over_a_class_expression_s_pair_names_its_type() {
    let source = "const Anon = class {\n  get g(): number {\n    return 1;\n  }\n  set g(v: number) {}\n};\nclass S extends Anon {\n  set g(n: number) {}\n}\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert!(
        found.iter().any(
            |message| message.starts_with("the setter `g` hides the getter `g` of `")
                && !message.contains('\u{FFFD}')
        ),
        "{found:?}"
    );
}

#[test]
fn an_accessor_of_both_halves_or_over_no_getter_lowers() {
    let base_pair = "class A {\n  v = 1;\n  get g(): number {\n    return this.v;\n  }\n  set g(n: number) {\n    this.v = n;\n  }\n}\n";
    // Both halves.
    lowered(&format!(
        "{base_pair}class S extends A {{\n  override get g(): number {{\n    return this.v + 1;\n  }}\n  override set g(n: number) {{\n    this.v = n * 10;\n  }}\n}}\nfunction main(): number {{\n  const s = new S();\n  s.g = 2;\n  return s.g;\n}}"
    ));
    // A getter alone over a pair: a readonly member at the base's
    // writable one, row `readonly-member-view` (O-22, PRF-020, D-933;
    // its write throws in JavaScript, D-428).
    let source = format!(
        "{base_pair}class S extends A {{\n  override get g(): number {{\n    return this.v + 1;\n  }}\n}}\nfunction main(): number {{ return new S().g; }}"
    );
    assert_eq!(
        found(&source),
        [(
            "S".to_string(),
            "Class 'S' incorrectly extends base class 'A'.".to_string(),
            vec![
                "Cannot assign to 'g' because it is a read-only property.".to_string(),
                "the member is only read here and may be written through the type this one extends or implements: make it writable here (a setter beside its getter, or no `readonly`), or make it `readonly` there".to_string(),
            ],
        )]
    );
    // A setter alone with no base, of an instance and of a static, and
    // over a base that declares no member of its name.
    lowered(
        "class A {\n  v = 1;\n  static w = 0;\n  set g(n: number) {\n    this.v = n;\n  }\n  static set h(n: number) {\n    A.w = n;\n  }\n}\nclass S extends A {\n  set k(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number {\n  const s = new S();\n  s.g = 2;\n  s.k = 3;\n  A.h = 4;\n  return s.v + A.w;\n}",
    );
    // A setter alone over a base's setter alone.
    lowered(
        "class A {\n  v = 1;\n  set g(n: number) {\n    this.v = n;\n  }\n}\nclass S extends A {\n  override set g(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number {\n  const s = new S();\n  s.g = 2;\n  return s.v;\n}",
    );
}

// O-157, row `static-method-value-this`.

const STATIC_THIS: &str = "class C {\n  static s = 2;\n  static m(): number {\n    return this.s;\n  }\n  static n(): number {\n    return 3;\n  }\n}\nclass D extends C {}\n";

fn static_this(access: &str) -> (String, String) {
    (
        format!(
            "the static method `{access}` reads `this`, which is `undefined` where it is called as a value"
        ),
        format!(
            "call it through its class, `() => {access}()`, or name the class instead of `this` in it"
        ),
    )
}

#[test]
fn a_static_method_that_reads_this_read_as_a_value_is_rejected() {
    for (main, at) in [
        ("  const f = C.m;\n  return f();", "C.m"),
        ("  return [1].map(C.m).length;", "C.m"),
        ("  const f = C[\"m\"];\n  return f();", "C[\"m\"]"),
        ("  const f = D.m;\n  return f();", "D.m"),
        ("  const g = 1 > 0 ? C.m : C.n;\n  return g();", "C.m"),
    ] {
        let source = format!("{STATIC_THIS}function main(): number {{\n{main}\n}}");
        let (message, help) = static_this(at);
        rejected(&source, &[(at, &message, &help)]);
    }
    // Through `super`, whose call passes `this`.
    let source = "class A {\n  static k(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  static k(): number {\n    return super.k() + 1;\n  }\n}\nfunction main(): number {\n  const f = B.k;\n  return f();\n}";
    rejected(
        source,
        &[(
            "B.k",
            "the static method `B.k` calls through `super`, which passes `this`, `undefined` where it is called as a value",
            "call it through its class, `() => B.k()`",
        )],
    );
}

#[test]
fn a_static_method_called_or_of_no_this_lowers() {
    lowered(&format!(
        "{STATIC_THIS}function main(): number {{\n  const f = C.n;\n  return C.m() + (C.m)() + D.m() + f() + [1].map(C.n).length;\n}}"
    ));
    // Through `!`, an optional chain and a key, each JavaScript's call of
    // the method on its class.
    lowered(&format!(
        "{STATIC_THIS}function main(): number {{\n  const r = C?.m();\n  return C.m!() + C[\"m\"]() + r;\n}}"
    ));
}

#[test]
fn a_static_method_that_reads_this_called_as_a_tag_lowers() {
    lowered(
        "class C {\n  static s = 1;\n  static m(strings: readonly string[]): number {\n    return this.s + strings.length;\n  }\n}\nfunction main(): number { return C.m`x`; }",
    );
}

#[test]
fn a_static_method_whose_super_reads_a_field_is_its_function_s_value() {
    // `super.s` of a field reads the base, not `this`: no rule's error.
    lowered(
        "class A {\n  static s = 1;\n}\nclass B extends A {\n  static m(): number {\n    return super.s;\n  }\n}\nfunction main(): number {\n  const f = B.m;\n  return f();\n}",
    );
    // Of an accessor, whose getter the read runs with `this`: rejected.
    let source = "class A {\n  static v = 1;\n  static get s(): number {\n    return this.v;\n  }\n}\nclass B extends A {\n  static m(): number {\n    return super.s;\n  }\n}\nfunction main(): number {\n  const f = B.m;\n  return f();\n}";
    let found = messages(source);
    assert!(
        found.contains(&"the static method `B.m` calls through `super`, which passes `this`, `undefined` where it is called as a value".to_string()),
        "{found:?}"
    );
}

#[test]
fn a_static_method_that_writes_through_super_read_as_a_value_is_rejected() {
    // I-344 (INT-069): a write through `super` writes its receiver's own
    // property, `this`'s, `undefined` where the method is called as a
    // value; a compound one and `++` too.
    for write in [
        "super.f = 2;",
        "super.f += 2;",
        "super.f++;",
        "(super.f) = 2;",
    ] {
        let source = format!(
            "class A {{\n  static f = 1;\n}}\nclass C extends A {{\n  static m(): number {{\n    {write}\n    return 0;\n  }}\n}}\nfunction main(): number {{\n  const g = C.m;\n  return g();\n}}"
        );
        let found = messages(&source);
        assert!(
            found.contains(&"the static method `C.m` calls through `super`, which passes `this`, `undefined` where it is called as a value".to_string()),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn a_static_method_reading_this_in_a_nested_computed_name_is_rejected() {
    // JavaScript evaluates a nested method's computed name, and a nested
    // class's, with the method's `this`.
    for inner in [
        "    return { [this.k](): number {\n        return 1;\n      } };",
        "    class L {\n      [this.k](): number {\n        return 1;\n      }\n    }\n    return new L();",
    ] {
        let source = format!(
            "class C {{\n  static k = \"a\";\n  static m(): object {{\n{inner}\n  }}\n}}\nfunction main(): number {{\n  const f = C.m;\n  f();\n  return 0;\n}}"
        );
        let diagnostics = found(&source);
        let (message, _) = static_this("C.m");
        assert!(
            diagnostics
                .iter()
                .any(|(at, m, _)| at == "C.m" && *m == message),
            "{source}\n{diagnostics:?}"
        );
    }
}

#[test]
fn a_static_method_s_message_names_its_access_as_written() {
    let source = "class E {\n  static s = 1;\n  static \"a b\"(): number {\n    return this.s;\n  }\n}\nfunction main(): number {\n  const f = E[\"a b\"];\n  return f();\n}";
    let (message, help) = static_this("E[\"a b\"]");
    rejected(source, &[("E[\"a b\"]", &message, &help)]);
}

#[test]
fn a_static_method_that_reads_this_read_by_a_pattern_is_rejected() {
    let source =
        format!("{STATIC_THIS}function main(): number {{\n  const {{ m }} = C;\n  return m();\n}}");
    let (message, _) = static_this("C.m");
    let first = found(&source);
    assert!(
        first.iter().any(|(at, m, _)| at == "m" && *m == message),
        "{first:?}"
    );
    let source = format!(
        "{STATIC_THIS}function main(): number {{\n  const {{ m: f }} = D;\n  return f();\n}}"
    );
    let second = found(&source);
    let (message, _) = static_this("D.m");
    assert!(
        second
            .iter()
            .any(|(at, m, _)| at == "m: f" && *m == message),
        "{second:?}"
    );
}

#[test]
fn a_static_method_that_reads_this_written_or_read_through_this_of_a_static() {
    // Written: no value read (INT-067 holds a written static method);
    // the write is row `method-slot-write`'s error (O-192, PRF-024), the
    // program lowered beside it.
    let source = format!(
        "{STATIC_THIS}function main(): number {{\n  C.m = (): number => 5;\n  return C.m();\n}}"
    );
    let (_, others) = common::typecheck_writing_methods(&source, FILE, &["C.m"]);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    // Read through `this` of a static method: the receiver as written.
    let source = "class C {\n  static s = 2;\n  static m(): number {\n    return this.s;\n  }\n  static k(): number {\n    const f = this.m;\n    return f();\n  }\n}\nfunction main(): number { return 0; }";
    let (message, help) = static_this("this.m");
    rejected(source, &[("this.m", &message, &help)]);
}

#[test]
fn a_static_method_that_reads_this_read_by_typeof_is_read_as_a_value() {
    let source = format!(
        "{STATIC_THIS}function main(): number {{\n  return typeof C.m === \"function\" ? 1 : 0;\n}}"
    );
    let (message, help) = static_this("C.m");
    rejected(&source, &[("C.m", &message, &help)]);
}

#[test]
fn a_static_method_that_reads_this_called_through_a_cast_keeps_its_receiver() {
    // JavaScript calls `C.m` on `C` (no rule's error). Through `satisfies`,
    // which names what its operand names, it is the call of `C.m` (I-309,
    // INT-054); so is it through a cast to a type identical to its own
    // (I-340, INT-069), and through a cast to a type its own is assignable
    // to, its result viewed as the cast's (I-340, INT-073).
    lowered(&format!(
        "{STATIC_THIS}function main(): number {{\n  return (C.m satisfies () => number)();\n}}"
    ));
    for cast in [
        "C.m as () => number",
        "<() => number>C.m",
        "(C.m) as () => number",
    ] {
        lowered(&format!(
            "{STATIC_THIS}function main(): number {{\n  return ({cast})();\n}}"
        ));
    }
    lowered(&format!(
        "{STATIC_THIS}function main(): number {{\n  return (C.m as () => unknown)() as number;\n}}"
    ));
}

// O-158, row `this-spread`.

const THIS_SPREAD: &str = "a spread of `this` copies its own fields only, not its class's methods";
const THIS_SPREAD_HELP: &str =
    "copy the fields by name, or spread a value typed by an interface of the fields";

#[test]
fn a_spread_of_this_is_rejected() {
    for (body, at) in [
        ("    return { ...this }.m();", "...this"),
        ("    return { x: 1, ...this }.m();", "...this"),
        (
            "    const self = this;\n    return { ...self }.m();",
            "...self",
        ),
    ] {
        let source = format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  c(): number {{\n{body}\n  }}\n}}\nfunction main(): number {{ return new P().c(); }}"
        );
        rejected(&source, &[(at, THIS_SPREAD, THIS_SPREAD_HELP)]);
    }
}

#[test]
fn a_spread_of_a_union_with_this_or_an_error_inside_is_rejected() {
    // A union TypeScript keeps `this` in.
    let source = "class P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  c(b: boolean, o: { w: string }): number {\n    const r = { ...(b ? this : o) };\n    return \"m\" in r ? r.m() : 0;\n  }\n}\nfunction main(): number { return 0; }";
    rejected(
        source,
        &[("...(b ? this : o)", THIS_SPREAD, THIS_SPREAD_HELP)],
    );
    // An intersection with `this` in a union. (The class declares the
    // refinement's optional member, which O-33 asks of `this` at it,
    // PRF-020, D-933.)
    let source = "class P {\n  v = 1;\n  extra?: number;\n  m(): number {\n    return 2;\n  }\n  c(b: boolean, o: { w: string }): number {\n    const u: (this & { extra?: number }) | { w: string } = b ? this : o;\n    const r = { ...u };\n    return Object.keys(r).length;\n  }\n}\nfunction main(): number { return 0; }";
    rejected(source, &[("...u", THIS_SPREAD, THIS_SPREAD_HELP)]);
    // An error inside the literal: the checker's and the rule's, and no
    // internal failure of the lowering (a view of the covered literal).
    let source = "class P {\n  m(): number {\n    return 2;\n  }\n  c(): number {\n    return { x: nope, ...this }.m();\n  }\n}\nfunction main(): number { return 0; }";
    assert_eq!(
        messages(source),
        ["Cannot find name 'nope'.", THIS_SPREAD],
        "{source}"
    );
}

#[test]
fn a_spread_of_a_narrowed_this_is_rejected() {
    // `this` narrowed to a subclass, `this & B`.
    let source = "class A {\n  m(): number {\n    if (this instanceof B) {\n      return { ...this }.k();\n    }\n    return 0;\n  }\n}\nclass B extends A {\n  k(): number {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }";
    let found = found(source);
    assert!(
        found
            .iter()
            .any(|(at, message, _)| at == "...this" && message == THIS_SPREAD),
        "{found:?}"
    );
}

#[test]
fn a_spread_of_a_field_s_object_lowers() {
    lowered(
        "interface F {\n  v: number;\n}\nclass P {\n  f: F = { v: 1 };\n  c(): number {\n    return { ...this.f, w: 2 }.v;\n  }\n}\nfunction main(): number { return new P().c(); }",
    );
}

// Programs with errors (INT-026): the rule's error beside the checker's,
// and none of the lowering's.

#[test]
fn each_rule_runs_in_a_program_with_errors_too() {
    let bad = "const bad: number = \"x\";\n";
    for (source, message) in [
        (derived("    const r = super(1);"), SUPER_VALUE),
        (
            "function f(): number {\n  return new.target === undefined ? 0 : 1;\n}\nfunction main(): number { return f(); }".to_string(),
            NEW_TARGET,
        ),
        (
            "const o = {\n  toString(): string {\n    return \"o\" + super.toString();\n  },\n};\nfunction main(): string { return o.toString(); }".to_string(),
            SUPER_LITERAL,
        ),
        (
            "class C {\n  [-0]: number = 1;\n}\nfunction main(): number { return 0; }".to_string(),
            "the member name `[-0]` is the key `\"0\"` in JavaScript, but TypeScript names it `\"-0\"`",
        ),
        (
            "class A {\n  get g(): number {\n    return 1;\n  }\n  set g(n: number) {}\n}\nclass S extends A {\n  set g(n: number) {}\n}\nfunction main(): number { return 0; }".to_string(),
            "the setter `g` hides the getter `g` of `A`: a read of `g` gives `undefined`",
        ),
        (
            "class R extends RegExp {\n  set source(v: string) {}\n}\nfunction main(): number { return 0; }".to_string(),
            "the setter `source` hides the getter `source` of `RegExp`: a read of `source` gives `undefined`",
        ),
        (
            format!("{STATIC_THIS}function main(): number {{\n  const f = C.m;\n  return f();\n}}"),
            "the static method `C.m` reads `this`, which is `undefined` where it is called as a value",
        ),
        (
            "class P {\n  m(): number {\n    return 2;\n  }\n  c(): number {\n    return { ...this }.m();\n  }\n}\nfunction main(): number { return 0; }".to_string(),
            THIS_SPREAD,
        ),
    ] {
        let source = format!("{bad}{source}");
        let found = messages(&source);
        assert_eq!(found.len(), 2, "{source}\n{found:?}");
        assert!(found[0].contains("is not assignable to type"), "{found:?}");
        assert_eq!(found[1], message, "{source}");
    }
}

/// The programs of INT-067's refusals of these forms (the base's lists in
/// `lowering_classes`, `lowering_class_members` and `lowering_class_forms`,
/// with INT-068 as their owner): each is now its rule's error alone.
#[test]
fn the_forms_int_067_refused_are_each_their_rule_s_error() {
    for (source, at, message) in [
        (
            "class A {\n  constructor(public v: number) {}\n}\nclass B extends A {\n  constructor() {\n    const r = super(1);\n  }\n}\nfunction main(): number { return new B().v; }",
            "super(1)",
            SUPER_VALUE,
        ),
        (
            "class A {\n  m(): string {\n    return \"a\";\n  }\n}\nclass B extends A {\n  m(): string {\n    const o = {\n      toString(): string {\n        return \"o\" + super.toString();\n      },\n    };\n    return o.toString();\n  }\n}\nfunction main(): number { return 0; }",
            "super.toString",
            SUPER_LITERAL,
        ),
        (
            "function main(): number {\n  const o = {\n    k(): number {\n      return super.toString().length;\n    },\n  };\n  return o.k();\n}",
            "super.toString",
            SUPER_LITERAL,
        ),
        (
            "const o = {\n  toString(): string {\n    return \"o\" + super.toString();\n  },\n};\nfunction main(): string { return o.toString(); }",
            "super.toString",
            SUPER_LITERAL,
        ),
        (
            "class B {\n  v = 1;\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n}\nclass D extends B {\n  set x(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number { return new D().v; }",
            "x",
            "the setter `x` hides the getter `x` of `B`: a read of `x` gives `undefined`",
        ),
        (
            "class C {\n  [+4]: number = 1;\n}\nfunction main(): number { return 0; }",
            "[+4]",
            "the member name `[+4]` is the key `\"4\"` in JavaScript, but TypeScript names it `\"+4\"`",
        ),
        (
            "class C {\n  [-0]: number = 1;\n}\nfunction main(): number { return 0; }",
            "[-0]",
            "the member name `[-0]` is the key `\"0\"` in JavaScript, but TypeScript names it `\"-0\"`",
        ),
        (
            "class C {\n  static v: number = 1;\n  static m(): number {\n    return this.v;\n  }\n}\nfunction main(): number {\n  const f = C.m;\n  return f();\n}",
            "C.m",
            "the static method `C.m` reads `this`, which is `undefined` where it is called as a value",
        ),
        (
            "class C {\n  static v: number = 1;\n  static m(x: number = this.v): number {\n    return x;\n  }\n}\nfunction main(): number {\n  const f = C.m;\n  return f();\n}",
            "C.m",
            "the static method `C.m` reads `this`, which is `undefined` where it is called as a value",
        ),
        (
            "class P {\n  v: number = 1;\n  c(): number {\n    return { ...this }.v;\n  }\n}\nfunction main(): number { return new P().c(); }",
            "...this",
            THIS_SPREAD,
        ),
        (
            "class A {\n  static k(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  static k(): number {\n    return super.k() + 1;\n  }\n}\nfunction main(): number {\n  const f = B.k;\n  return f();\n}",
            "B.k",
            "the static method `B.k` calls through `super`, which passes `this`, `undefined` where it is called as a value",
        ),
    ] {
        let found: Vec<(String, String)> = found(source)
            .into_iter()
            .map(|(at, message, _)| (at, message))
            .collect();
        assert_eq!(found, [(at.to_string(), message.to_string())], "{source}");
    }
}

// Bounds.

#[test]
fn a_long_static_method_read_as_a_value_many_times_is_walked_once() {
    let mut source = String::from("class C {\n  static m(): number {\n    let n = 0;\n");
    for index in 0..800 {
        writeln!(source, "    n += {index};").unwrap();
    }
    source.push_str("    return n + this.s;\n  }\n  static s = 1;\n}\nfunction main(): number {\n  let r = 0;\n");
    for _ in 0..800 {
        source.push_str("  r += [C.m].length;\n");
    }
    source.push_str("  return r;\n}\n");
    let started = std::time::Instant::now();
    let found = messages(&source);
    let elapsed = started.elapsed();
    assert_eq!(found.len(), 800);
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn a_long_chain_of_setters_over_a_base_s_getter_is_checked_in_bounded_time() {
    // 300 classes below a chain of 300, each declaring a setter alone
    // over the root's pair, which it inherits through the chain: each is
    // rejected.
    let mut source = String::from(
        "class K0 {\n  v = 1;\n  get g(): number {\n    return this.v;\n  }\n  set g(n: number) {\n    this.v = n;\n  }\n}\n",
    );
    for index in 1..=300 {
        writeln!(source, "class K{index} extends K{} {{}}", index - 1).unwrap();
    }
    for index in 0..300 {
        writeln!(
            source,
            "class S{index} extends K300 {{\n  set g(n: number) {{\n    this.v = n;\n  }}\n}}"
        )
        .unwrap();
    }
    source.push_str("function main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = messages(&source);
    let elapsed = started.elapsed();
    assert_eq!(found.len(), 300, "{:?}", found.first());
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn a_deep_nesting_of_super_calls_and_spreads_is_walked_without_overflow() {
    // `super(…)` the right operand of 500 nested commas, the walk up to
    // its statement; and a spread under 500 nested literals.
    let commas = format!(
        "    {}super(1){};",
        "(show(\"x\"), ".repeat(500),
        ")".repeat(500)
    );
    let source = derived(&commas);
    assert!(
        messages(&source)
            .iter()
            .all(|message| message != SUPER_VALUE)
    );
    let nested = format!(
        "    return {}{{ ...this }}{}.m === undefined ? 0 : 1;",
        "{ a: ".repeat(500),
        " }".repeat(500)
    );
    let source = format!(
        "class P {{\n  m(): number {{\n    return 2;\n  }}\n  c(): number {{\n{nested}\n  }}\n}}\nfunction main(): number {{ return 0; }}"
    );
    let found = messages(&source);
    assert!(
        found.iter().any(|message| message == THIS_SPREAD),
        "{found:?}"
    );
}

// Review round 2: the rules' remaining guards and edges.

/// The messages of `source` that are STC0037's (a rule's), by their
/// texts.
fn rule_messages(source: &str) -> Vec<String> {
    messages(source)
        .into_iter()
        .filter(|message| !message.starts_with("this compiler cannot lower"))
        .filter(|message| {
            message.contains("`super(…)` is used")
                || message.contains("is always `undefined`")
                || message.contains("only valid inside a class method")
                || message.contains("in JavaScript, but TypeScript names it")
                || message.contains("hides the getter")
                || message.contains("hides the field")
                || message.contains("`new this(…)` in the static member")
                || message.contains("which the write through `super` before it")
                || message.starts_with("the static method `")
                || message.contains("copies its own fields only")
        })
        .collect()
}

#[test]
fn an_object_literal_s_signed_method_names_are_no_class_s() {
    // Named `"1"` and `"0"` by the checker, as JavaScript keys them.
    lowered(
        "function main(): number {\n  const o = {\n    [+1](): number {\n      return 1;\n    },\n    [-0](): number {\n      return 2;\n    },\n  };\n  return o[1]() + o[0]();\n}",
    );
}

#[test]
fn import_meta_and_a_signed_name_of_no_literal_are_no_rule_s() {
    let source =
        "function f(): unknown {\n  return import.meta;\n}\nfunction main(): number { return 0; }";
    assert!(rule_messages(source).is_empty(), "{:?}", messages(source));
    assert!(!messages(source).is_empty());
    let source = "const k = 1;\nclass C {\n  [+k](): number {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }";
    assert_eq!(
        messages(source),
        [not_lowered(
            "the computed name `[+k]` of a member of the class `C`"
        )]
    );
}

#[test]
fn an_instance_method_that_reads_this_read_as_a_value_is_no_static_s() {
    // CD-020's refusal (INT-054), no rule's error.
    let source = "class C {\n  v = 1;\n  m(): number {\n    return this.v;\n  }\n}\nfunction main(): number {\n  const f = new C().m;\n  return f();\n}";
    assert_eq!(
        messages(source),
        [not_lowered(
            "the method `m` of the class `C` read as a value"
        )]
    );
}

#[test]
fn a_static_setter_over_a_type_parameter_s_base_is_no_rule_s() {
    let source = "class A {\n  static get h(): number {\n    return 1;\n  }\n  static set h(v: number) {}\n}\nfunction wrap<T extends typeof A>(b: T) {\n  return class extends b {\n    static set h(v: number) {}\n  };\n}\nfunction main(): number { return 0; }";
    assert!(rule_messages(source).is_empty(), "{:?}", messages(source));
}

#[test]
fn a_static_method_called_through_an_instantiation_keeps_its_receiver() {
    // `(C.m<number>)(1)` calls `m` on `C` (an instantiation expression
    // is the lowering's refusal, I-360); and through `super` in a static
    // method.
    let source = "class C {\n  static s = 1;\n  static m<T>(x: T): number {\n    return this.s;\n  }\n}\nfunction main(): number { return (C.m<number>)(1); }";
    assert!(rule_messages(source).is_empty(), "{:?}", messages(source));
    let source = "class A {\n  static k<T>(): number {\n    return 1;\n  }\n}\nclass C extends A {\n  static m(): number {\n    return (super.k<number>)();\n  }\n}\nfunction main(): number {\n  const f = C.m;\n  return f();\n}";
    assert!(
        rule_messages(source).contains(&"the static method `C.m` calls through `super`, which passes `this`, `undefined` where it is called as a value".to_string()),
        "{:?}",
        messages(source)
    );
}

#[test]
fn a_static_method_that_reads_this_read_by_a_logical_assignment_is_rejected() {
    for operator in ["??=", "||="] {
        let source = format!(
            "{STATIC_THIS}function other(): number {{\n  return 2;\n}}\nfunction main(): number {{\n  const h = (C.m {operator} other);\n  return h();\n}}"
        );
        let (message, _) = static_this("C.m");
        assert!(
            rule_messages(&source).contains(&message),
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn a_returned_super_call_is_the_pin_s_error_alone() {
    // The pin's TS2322 and TS2409 at the `return`, and nothing of the
    // rule's or the lowering's.
    let source = derived("    return super(1);");
    let found = messages(&source);
    assert!(!found.is_empty());
    assert!(
        found
            .iter()
            .all(|message| !message.starts_with("this compiler cannot lower")),
        "{found:?}"
    );
    assert!(rule_messages(&source).is_empty(), "{found:?}");
}

#[test]
fn a_pattern_s_computed_key_of_no_literal_names_no_method() {
    // `{ [k]: g }` reads the method `k` holds (`m`), not `k`: no rule's
    // error names `C.k` (the computed key is I-342's).
    let source = "const k = \"m\";\nclass C {\n  static k(): number {\n    return this.n();\n  }\n  static m(): number {\n    return 1;\n  }\n  static n(): number {\n    return 2;\n  }\n  static z(): number {\n    const { [k]: g } = this;\n    return g();\n  }\n}\nfunction main(): number { return C.z(); }";
    assert!(rule_messages(source).is_empty(), "{:?}", messages(source));
}

#[test]
fn a_pattern_reads_a_static_method_of_a_computed_name() {
    // The name pre-check takes a computed literal name, and any name
    // where a static method's is computed otherwise.
    for declared in ["static [\"m\"]()", "static [k]()"] {
        let source = format!(
            "const k = \"m\";\nclass C {{\n  static s = 1;\n  {declared}: number {{\n    return this.s;\n  }}\n}}\nfunction g({{ m }}: typeof C): number {{\n  return m();\n}}\nfunction main(): number {{ return 0; }}"
        );
        let (message, _) = static_this("m");
        assert!(
            rule_messages(&source).contains(&message),
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn a_pattern_s_computed_literal_key_reads_the_static_method() {
    let source = format!(
        "{STATIC_THIS}function main(): number {{\n  const {{ [\"m\"]: f }} = C;\n  return f();\n}}"
    );
    let (message, _) = static_this("C.m");
    assert!(
        rule_messages(&source).contains(&message),
        "{:?}",
        messages(&source)
    );
}

#[test]
fn a_nested_pattern_of_a_function_s_parameter_reads_the_static_method() {
    let source = format!(
        "{STATIC_THIS}function k({{ a: {{ m }} }}: {{ a: typeof C }}): number {{\n  return m();\n}}\nfunction main(): number {{ return 0; }}"
    );
    let (message, _) = static_this("m");
    assert!(
        rule_messages(&source).contains(&message),
        "{:?}",
        messages(&source)
    );
}

#[test]
fn a_type_only_pattern_or_a_rest_reads_no_static_method() {
    // A function type's parameter, an interface's method's, and a rest
    // (which copies no method).
    for source in [
        format!(
            "{STATIC_THIS}type F = ({{ m }}: typeof C) => number;\nfunction main(): number {{ return C.m(); }}"
        ),
        format!(
            "{STATIC_THIS}interface I {{\n  f({{ m }}: typeof C): number;\n}}\nfunction main(): number {{ return C.m(); }}"
        ),
        // Nested patterns of signatures' parameters.
        format!(
            "{STATIC_THIS}type F = ({{ a: {{ m }} }}: {{ a: typeof C }}) => number;\nfunction main(): number {{ return C.m(); }}"
        ),
        format!(
            "{STATIC_THIS}interface I {{\n  f({{ a: {{ b: {{ m }} }} }}: {{ a: {{ b: typeof C }} }}): number;\n}}\nfunction main(): number {{ return C.m(); }}"
        ),
        format!(
            "{STATIC_THIS}function f(c: typeof C): number {{\n  const {{ ...m }} = c;\n  return C.m();\n}}\nfunction main(): number {{ return 0; }}"
        ),
    ] {
        assert!(
            rule_messages(&source).is_empty(),
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

// Review round 4: bounded messages, names, a cycle of bases.

#[test]
fn nested_value_reads_of_a_static_method_give_messages_of_a_bounded_size() {
    // `(…((xs, C).m, C).m …)`: each read is rejected, and each message
    // names it by bounded parts, never the nested receiver's text.
    let mut source = String::from(
        "class C {\n  static m(): number {\n    return this.n();\n  }\n  static n(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const v = ",
    );
    let elements = vec!["1"; 5_000].join(", ");
    for _ in 0..300 {
        source.push('(');
    }
    write!(source, "[{elements}]").unwrap();
    for _ in 0..300 {
        source.push_str(", C).m");
    }
    source.push_str(";\n  return typeof v === \"function\" ? 1 : 0;\n}\n");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let rule: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message.starts_with("the static method `"))
        .collect();
    assert_eq!(rule.len(), 300, "{:?}", diagnostics.first());
    for diagnostic in rule {
        let size =
            diagnostic.message.len() + diagnostic.help.iter().map(String::len).sum::<usize>();
        assert!(size < 400, "{size}: {}", diagnostic.message);
    }
}

#[test]
fn a_pattern_of_a_class_expression_s_static_method_names_its_source() {
    let source = "const K = class {\n  static s = 1;\n  static m(): number {\n    return this.s;\n  }\n};\nfunction main(): number {\n  const { m } = K;\n  return m();\n}";
    let found = messages(source);
    assert!(
        found
            .iter()
            .any(|message| message.starts_with("the static method `K.m` reads `this`")),
        "{found:?}"
    );
    assert!(
        found.iter().all(|message| !message.contains('\u{FFFD}')),
        "{found:?}"
    );
}

#[test]
fn a_setter_in_a_cycle_of_bases_ends_with_no_rule_s_error() {
    for source in [
        "// @ts-ignore\nabstract class A extends B {\n  abstract set x(v: number);\n  abstract get x(): number;\n}\n// @ts-ignore\nclass B extends A {\n  set x(v: number) {}\n}\nfunction main(): number { return 0; }",
        "// @ts-ignore\nclass A extends A {\n  set x(v: number) {}\n}\nfunction main(): number { return 0; }",
    ] {
        assert!(
            rule_messages(source).is_empty(),
            "{source}\n{:?}",
            messages(source)
        );
    }
}

// Review round 5: the walk's scopes, `extends null`, a symbol's name.

#[test]
fn a_static_method_reading_this_in_a_nested_class_s_extends_is_rejected() {
    // JavaScript evaluates a nested class's `extends` with the method's
    // `this`, a declaration's or an expression's.
    for inner in [
        "    class L extends this.B {}\n    return new L().v;",
        "    const L = class extends this.B {};\n    return new L().v;",
    ] {
        let source = format!(
            "class Base {{\n  v = 1;\n}}\nclass C {{\n  static B = Base;\n  static m(): number {{\n{inner}\n  }}\n}}\nfunction main(): number {{\n  const f = C.m;\n  return f();\n}}"
        );
        let (message, _) = static_this("C.m");
        assert!(
            rule_messages(&source).contains(&message),
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn a_static_method_s_this_in_a_scope_of_its_own_is_not_its_own() {
    // `this` only in a nested function, a nested object literal's method
    // or a nested class's method: no rule's error; in an arrow: rejected.
    let (message, _) = static_this("C.m");
    for (inner, rejected) in [
        (
            "    const g = function (this: { v: number }): number {\n      return this.v;\n    };\n    function h(this: { v: number }): number {\n      return this.v;\n    }\n    return g.call({ v: 1 }) + h.call({ v: 2 });",
            false,
        ),
        (
            "    const o = {\n      v: 3,\n      k(): number {\n        return this.v;\n      },\n      get q(): number {\n        return this.v;\n      },\n      set q(x: number) {\n        this.v = x;\n      },\n    };\n    return o.k();",
            false,
        ),
        (
            "    class L {\n      v = 4;\n      k(): number {\n        return this.v;\n      }\n    }\n    return new L().k();",
            false,
        ),
        ("    const a = (): number => this.s;\n    return a();", true),
    ] {
        let source = format!(
            "class C {{\n  static s = 1;\n  static m(): number {{\n{inner}\n  }}\n}}\nfunction main(): number {{\n  const f = C.m;\n  return f();\n}}"
        );
        assert_eq!(
            rule_messages(&source).contains(&message),
            rejected,
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn super_in_a_class_extending_null_is_the_pin_s_error_alone() {
    let source = "class N extends null {\n  constructor() {\n    const x = super();\n  }\n}\nfunction main(): number { return 0; }";
    assert!(rule_messages(source).is_empty(), "{:?}", messages(source));
    assert!(!messages(source).is_empty());
}

#[test]
fn a_setter_named_by_a_symbol_is_named_as_written() {
    let source = "class A {\n  get [Symbol.iterator](): number {\n    return 1;\n  }\n  set [Symbol.iterator](n: number) {}\n}\nclass B extends A {\n  set [Symbol.iterator](n: number) {}\n}\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert!(
        found.iter().all(|message| !message.contains('\u{FFFD}')),
        "{found:?}"
    );
}

// The guards' audit after review round 6.

#[test]
fn a_string_named_setter_s_repair_reads_it_by_key() {
    let source = "class A {\n  get \"g\"(): number {\n    return 1;\n  }\n  set \"g\"(n: number) {}\n}\nclass S extends A {\n  set \"g\"(n: number) {}\n}\nfunction main(): number { return 0; }";
    rejected(
        source,
        &[(
            "\"g\"",
            "the setter `\"g\"` hides the getter `\"g\"` of `A`: a read of `\"g\"` gives `undefined`",
            "declare the getter too: `override get \"g\"(): number { return super[\"g\"]; }`",
        )],
    );
}

#[test]
fn a_static_method_s_reads_are_named_by_their_receivers() {
    // `const { m } = this` of a static method, `super.k` read as a
    // value, and a key of no literal typed by one (`C[k()]`).
    let source = "class C {\n  static s = 1;\n  static m(): number {\n    return this.s;\n  }\n  static z(): number {\n    const { m } = this;\n    return m();\n  }\n}\nfunction main(): number { return 0; }";
    let (message, _) = static_this("this.m");
    assert!(
        rule_messages(source).contains(&message),
        "{:?}",
        messages(source)
    );
    let source = "class A {\n  static s = 1;\n  static k(): number {\n    return this.s;\n  }\n}\nclass C extends A {\n  static z(): number {\n    const g = super.k;\n    return g();\n  }\n}\nfunction main(): number { return 0; }";
    let (message, _) = static_this("super.k");
    assert!(
        rule_messages(source).contains(&message),
        "{:?}",
        messages(source)
    );
    let source = format!(
        "{STATIC_THIS}function k(): \"m\" {{\n  return \"m\";\n}}\nfunction main(): number {{\n  const f = C[k()];\n  return f();\n}}"
    );
    let (message, _) = static_this("C.m");
    assert!(
        rule_messages(&source).contains(&message),
        "{:?}",
        messages(&source)
    );
}

#[test]
fn a_static_method_whose_super_reads_a_method_as_a_value_is_no_call() {
    // `super.k` read (not called) passes no `this`: `C.z` read as a value
    // is no rule's error for it (the read of `super.k` is its own).
    let source = "class A {\n  static k(): number {\n    return 1;\n  }\n}\nclass C extends A {\n  static z(): number {\n    const g = super.k;\n    return g();\n  }\n}\nfunction main(): number {\n  const f = C.z;\n  return f();\n}";
    let found = rule_messages(source);
    assert!(
        found
            .iter()
            .all(|message| !message.starts_with("the static method `C.z`")),
        "{found:?}"
    );
}

#[test]
fn super_in_an_object_literal_s_setter_is_rejected_and_a_parenthesized_write_is_no_read() {
    let source = "function main(): number {\n  const o = {\n    v: 0,\n    set k(x: number) {\n      this.v = super.hasOwnProperty(\"v\") ? x : 0;\n    },\n  };\n  o.k = 1;\n  return o.v;\n}";
    assert!(
        rule_messages(source).contains(&SUPER_LITERAL.to_string()),
        "{:?}",
        messages(source)
    );
    let source = format!(
        "{STATIC_THIS}function main(): number {{\n  (C.m) = (): number => 5;\n  return C.m();\n}}"
    );
    assert!(rule_messages(&source).is_empty(), "{:?}", messages(&source));
}

#[test]
fn a_static_method_read_by_a_symbol_key_of_no_name_is_named_by_an_ellipsis() {
    // A key of no literal and no entity name (`(s)`), whose method has no
    // name of its own: `C[…]`, never the internal name.
    let source = "const s: unique symbol = Symbol(\"s\");\nclass C {\n  static v = 1;\n  static [s](): number {\n    return this.v;\n  }\n}\nfunction main(): number {\n  const f = C[(s)];\n  return f();\n}";
    let found = messages(source);
    assert!(
        found.iter().any(|message| message
            == "the static method `C[…]` reads `this`, which is `undefined` where it is called as a value"),
        "{found:?}"
    );
    assert!(
        found.iter().all(|message| !message.contains('\u{FFFD}')),
        "{found:?}"
    );
}

// Review round 7.

#[test]
fn a_static_method_read_through_a_receiver_of_no_name_is_named_alone() {
    // `(k ? C : D).m` may read either class's: the message names the
    // member alone and its repair no class.
    let source = "class C {\n  static s = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends C {\n  static s = 2;\n}\nfunction main(): number {\n  const k = Math.random() > 0.5;\n  const f = (k ? C : D).m;\n  return f();\n}";
    // (Beside the lowering's refusals of the classes read as values.)
    let expected = (
        "(k ? C : D).m".to_string(),
        "the static method `m` reads `this`, which is `undefined` where it is called as a value"
            .to_string(),
        vec!["call it through its class, or name the class instead of `this` in it".to_string()],
    );
    let diagnostics = found(source);
    assert!(diagnostics.contains(&expected), "{diagnostics:?}");
}

#[test]
fn a_private_static_method_leaves_the_pattern_reading_as_it_is() {
    let source = format!(
        "class K {{\n  static #p(): number {{\n    return 1;\n  }}\n}}\n{STATIC_THIS}function main(): number {{\n  const {{ m }} = C;\n  return m();\n}}"
    );
    let (message, _) = static_this("C.m");
    assert!(
        rule_messages(&source).contains(&message),
        "{:?}",
        messages(&source)
    );
}

// INT-078: O-159 (row `setter-over-getter`) and O-166 (row
// `super-write-below-setter`), extending O-156's rule.

/// The message of a setter alone over the member `name` of `base`, a
/// `kind` (`getter`, `field`).
fn hides(name: &str, kind: &str, base: &str) -> String {
    format!(
        "the setter `{name}` hides the {kind} `{name}` of `{base}`: a read of `{name}` gives `undefined`"
    )
}

#[test]
fn a_setter_alone_over_a_getter_alone_is_rejected() {
    // An instance's and a static's, the lowering's refusal of the
    // instance form covered (INT-026).
    rejected(
        "class A {\n  v = 1;\n  get g(): number {\n    return this.v;\n  }\n}\nclass S extends A {\n  set g(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number { return new S().v; }",
        &[(
            "g",
            &hides("g", "getter", "A"),
            "declare the getter too: `override get g(): number { return super.g; }`",
        )],
    );
    rejected(
        "class A {\n  static get g(): number {\n    return 1;\n  }\n}\nclass S extends A {\n  static set g(v: number) {}\n}\nfunction main(): number { return 0; }",
        &[(
            "g",
            &hides("g", "getter", "A"),
            "declare the getter too: `static override get g(): number { return super.g; }`",
        )],
    );
    // Through a class between of no member of the name, and past an
    // abstract setter alone, which declares no getter.
    rejected(
        "class A {\n  get g(): number {\n    return 1;\n  }\n}\nclass M extends A {}\nabstract class X extends M {\n  abstract set g(v: number);\n}\nclass Y extends X {\n  set g(v: number) {}\n}\nfunction main(): number { return 0; }",
        &[(
            "g",
            &hides("g", "getter", "A"),
            "declare the getter too: `override get g(): number { return super.g; }`",
        )],
    );
}

#[test]
fn a_setter_alone_over_an_abstract_getter_is_rejected_with_no_super_read() {
    // An abstract pair and an abstract getter alone define no getter: the
    // repair's body is the author's (`super.g` of an abstract member is
    // the pin's TS2513).
    for base in [
        "abstract class X {\n  abstract get g(): number;\n  abstract set g(n: number);\n}\n",
        "abstract class X {\n  abstract get g(): number;\n}\n",
    ] {
        rejected(
            &format!(
                "{base}class Y extends X {{\n  set g(n: number) {{}}\n}}\nfunction main(): number {{ return 0; }}"
            ),
            &[(
                "g",
                &hides("g", "getter", "X"),
                "declare the getter too: `override get g(): number { … }`",
            )],
        );
    }
}

#[test]
fn a_static_setter_alone_over_a_static_field_is_rejected() {
    // O-166: below it, a base's `super.s` write run on a class of no own
    // `s` and a copy's `this.s` read report nothing of their own (the
    // rule's error is their root).
    let source = "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static put(): void {\n    super.s = 2;\n  }\n  static get(): number {\n    return this.s;\n  }\n}\nclass C extends B {\n  static set s(v: number) {}\n}\nclass E extends C {}\nfunction main(): number {\n  E.put();\n  return E.get();\n}";
    rejected(
        source,
        &[(
            "s",
            &hides("s", "field", "A"),
            "declare the getter too: `static override get s(): number { return super.s; }`, or rename the setter or the field",
        )],
    );
    // A static setter alone over a field through classes between.
    rejected(
        "class A {\n  static s = \"a\";\n}\nclass M extends A {}\nclass C extends M {\n  static set s(v: string) {}\n}\nfunction main(): number { return 0; }",
        &[(
            "s",
            &hides("s", "field", "A"),
            "declare the getter too: `static override get s(): string { return super.s; }`, or rename the setter or the field",
        )],
    );
}

#[test]
fn reads_of_a_rejected_static_setter_are_the_rule_s_error_alone() {
    // A read through `super` and one through the class: the lowering's
    // refusals of each (row `setter-only-read`) are covered by the rule's
    // error at the setter; of a setter alone that hides nothing, they
    // stay (PRF-008).
    let reads = "class E extends C {\n  static r(): number {\n    return super.s;\n  }\n}\nfunction main(): number {\n  return C.s + E.r();\n}";
    rejected(
        &format!(
            "class A {{\n  static s: number = 1;\n}}\nclass C extends A {{\n  static set s(v: number) {{}}\n}}\n{reads}"
        ),
        &[(
            "s",
            &hides("s", "field", "A"),
            "declare the getter too: `static override get s(): number { return super.s; }`, or rename the setter or the field",
        )],
    );
    assert_eq!(
        messages(&format!(
            "class C {{\n  static set s(v: number) {{}}\n}}\n{reads}"
        )),
        [common::write_only("s"), common::write_only("s"),]
    );
}

#[test]
fn a_setter_that_hides_nothing_readable_lowers() {
    for source in [
        // With its getter, over a field (a static's) or a getter alone.
        "class A {\n  static s: number = 1;\n}\nclass C extends A {\n  static set s(v: number) {}\n  static get s(): number {\n    return 2;\n  }\n}\nfunction main(): number { return C.s; }",
        "class A {\n  get g(): number {\n    return 1;\n  }\n}\nclass S extends A {\n  override get g(): number {\n    return 2;\n  }\n  set g(v: number) {}\n}\nfunction main(): number { return new S().g; }",
        // An abstract setter alone over a getter alone.
        "class A {\n  get g(): number {\n    return 1;\n  }\n}\nabstract class X extends A {\n  abstract set g(v: number);\n}\nclass Y extends X {\n  override get g(): number {\n    return 3;\n  }\n  override set g(v: number) {}\n}\nfunction main(): number { return new Y().g; }",
        // A setter alone of a name no base declares.
        "class A {}\nclass S extends A {\n  v = 0;\n  set g(n: number) {\n    this.v = n;\n  }\n}\nfunction main(): number {\n  const s = new S();\n  s.g = 2;\n  return s.v;\n}",
    ] {
        lowered(source);
    }
    // Over a setter alone, which TypeScript reads as `undefined` too (no
    // finding of the rule; the read is row `setter-only-read`'s).
    let source = "class A {\n  static set s(v: number) {}\n}\nclass C extends A {\n  static set s(v: number) {}\n}\nfunction main(): number { return 0; }";
    assert!(
        messages(source)
            .iter()
            .all(|message| !message.contains("hides the")),
        "{:?}",
        messages(source)
    );
    // An instance's setter over a field is the pin's TS2610 alone.
    let source = "class A {\n  g = 1;\n}\nclass S extends A {\n  set g(n: number) {}\n}\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert!(
        found.iter().all(|message| !message.contains("hides the")),
        "{found:?}"
    );
}

// INT-078: O-160, row `static-this-construct`.

/// The text each diagnostic of `source` is at.
fn found_at(source: &str) -> Vec<String> {
    found(source).into_iter().map(|(at, _, _)| at).collect()
}

/// A base `B` whose static `make` constructs `this` with `1`, and the
/// classes `rest`.
fn constructs(rest: &str) -> String {
    format!(
        "class B {{\n  t = 0;\n  static make(): B {{\n    return new this(1);\n  }}\n  constructor(n: number) {{}}\n}}\n{rest}function main(): number {{ return 0; }}"
    )
}

#[test]
fn a_parameter_past_the_call_s_arguments_is_compared_with_the_base_s_parameter() {
    // O-160's wording: the subclass constructor's parameters against the
    // base's (each `new this(…)` of the base may pass `m`), the message
    // naming the base's parameter, never an argument the call passes.
    let source = "class B {\n  static make(): B {\n    return new this(2);\n  }\n  constructor(n: number, m?: number) {}\n}\nclass D extends B {\n  constructor(n: number, s?: string) {\n    super(n);\n  }\n}\nfunction main(): number { return 0; }";
    rejected(
        source,
        &[(
            "s?: string",
            "`new this(…)` in the static member `B.make` constructs `D` where it runs on it, and the parameter `s` of `D`'s constructor does not take the type of `B`'s parameter at its position, which TypeScript checks the arguments against",
            "give `D`'s constructor the parameters of `B`'s, or construct the class by name in `B.make`",
        )],
    );
}

#[test]
fn a_constructor_s_this_parameter_the_pin_rejects_is_no_parameter_of_the_comparison() {
    // TS2681, which `// @ts-ignore` does not hide (row
    // `suppression-directives`): the parameter not taken is `s`, the
    // second written; TypeScript's error is the `this` parameter's (O-60).
    let source = constructs(
        "class D extends B {\n  // @ts-ignore\n  constructor(this: D, s: string) {\n    super(1);\n  }\n}\n",
    );
    let found: Vec<(String, String)> = found(&source)
        .into_iter()
        .map(|(at, message, _)| (at, message))
        .collect();
    assert_eq!(
        found,
        [
            (
                "this: D".to_string(),
                "A constructor cannot have a 'this' parameter.".to_string(),
            ),
            (
                "s: string".to_string(),
                "`new this(…)` in the static member `B.make` constructs `D` where it runs on it, and the parameter `s` of `D`'s constructor does not take the type of `B`'s parameter at its position, which TypeScript checks the arguments against".to_string(),
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors".to_string(),
            ),
        ],
        "{source}"
    );
}

#[test]
fn overloads_of_a_constructor_of_no_implementation_are_the_lowering_s_refusal_alone() {
    // (TS2390 silenced.) No signature JavaScript runs to compare: no
    // rule's error, the lowering's refusal of the overloads.
    let source = "class B {\n  constructor(a: number) {}\n  static make(): B {\n    return new this(1);\n  }\n}\nclass D extends B {\n  // @ts-ignore\n  constructor(a: string);\n  // @ts-ignore\n  constructor(a: boolean);\n}\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert!(rule_messages(source).is_empty(), "{found:?}");
    assert!(
        found.contains(&not_lowered(
            "the overloads of the constructor of the class `D`"
        )),
        "{found:?}"
    );
}

#[test]
fn a_subclass_constructor_that_does_not_take_the_base_s_arguments_is_rejected() {
    // Narrower, and more required: at the parameter; the lowering's
    // refusal of each copy's `new` reports nothing of its own.
    rejected(
        &constructs(
            "class D extends B {\n  constructor(s: string) {\n    super(1);\n    this.t = s.length;\n  }\n}\n",
        ),
        &[(
            "s: string",
            "`new this(…)` in the static member `B.make` constructs `D` where it runs on it, and the parameter `s` of `D`'s constructor does not take the type of `B`'s parameter at its position, which TypeScript checks the arguments against",
            "give `D`'s constructor the parameters of `B`'s, or construct the class by name in `B.make`",
        )],
    );
    rejected(
        &constructs(
            "class D extends B {\n  constructor(n: number, m: number) {\n    super(n + m);\n  }\n}\n",
        ),
        &[(
            "m: number",
            "`new this(…)` in the static member `B.make` constructs `D` where it runs on it, and `D`'s constructor requires the parameter `m`, which a call TypeScript checks against `B`'s constructor may leave out",
            "give `D`'s constructor the parameters of `B`'s, or construct the class by name in `B.make`",
        )],
    );
    // A pattern's parameter is named by its position.
    rejected(
        &constructs(
            "class D extends B {\n  constructor({ length }: string) {\n    super(length);\n  }\n}\n",
        ),
        &[(
            "{ length }: string",
            "`new this(…)` in the static member `B.make` constructs `D` where it runs on it, and the parameter at position 1 of `D`'s constructor does not take the type of `B`'s parameter at its position, which TypeScript checks the arguments against",
            "give `D`'s constructor the parameters of `B`'s, or construct the class by name in `B.make`",
        )],
    );
}

#[test]
fn a_constructor_inherited_below_is_rejected_once_at_its_declaration() {
    // `E` inherits `D`'s constructor; a second `new this(…)` (in an
    // accessor, in an arrow function, `this` in parentheses) reaches the
    // same parameter: one error.
    let source = "class B {\n  t = 0;\n  static make(): B {\n    return new this(1);\n  }\n  static get made(): B {\n    const f = () => new (this)(2);\n    return f();\n  }\n  constructor(n: number) {}\n}\nclass D extends B {\n  constructor(s: string) {\n    super(1);\n  }\n}\nclass E extends D {}\nfunction main(): number { return 0; }";
    let found = found(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "s: string");
    // The classes run on below a class between that declares the static
    // member themselves: the member's own.
    let source = "class A {\n  constructor(n: number) {}\n}\nclass B extends A {\n  static make(): A {\n    return new this(1);\n  }\n}\nclass D extends B {\n  constructor(s: string) {\n    super(1);\n  }\n}\nfunction main(): number { return 0; }";
    assert_eq!(found_at(source), ["s: string"], "{:?}", messages(source));
}

#[test]
fn a_class_of_no_name_of_its_own_is_named_as_the_checker_writes_it() {
    // A class expression held by a variable, by the variable; one held by
    // none, `(Anonymous class)`; never the internal name; through each
    // rule's message.
    let source = "const Pair = class<A, B> {\n  constructor(public a: A, public b: B) {}\n  static make(): unknown {\n    return new this(1, \"x\");\n  }\n};\nclass Twin<U> extends Pair<U, U> {}\nclass P {\n  static make(): unknown {\n    return new this(1);\n  }\n  constructor(n: number) {}\n}\nconst Q = class extends P {};\nabstract class R extends Q {\n  abstract m(): number;\n}\nconst X = [\n  class extends P {\n    constructor(s: string) {\n      super(1);\n    }\n  },\n];\nclass S {\n  static s: number | string = \"a\";\n}\nconst T = class extends S {\n  static f(): number {\n    super.s = 5;\n    const v = super.s;\n    return typeof v === \"number\" ? v : 0;\n  }\n};\nfunction main(): number { return 0; }";
    let found = rule_messages(source);
    for expected in [
        "`new this(…)` in the static member `Pair.make` constructs `Twin` where it runs on it, and no instance of `Twin` is of the type TypeScript gives the `new`, `Pair<number, string>`",
        "the abstract class `R` declares the abstract member `m`, but `new this(…)` in the static member `P.make` constructs a `R` without it where it runs on `R`",
        "`new this(…)` in the static member `P.make` constructs `(Anonymous class)` where it runs on it, and the parameter `s` of `(Anonymous class)`'s constructor does not take the type of `P`'s parameter at its position, which TypeScript checks the arguments against",
        "`super.s` reads the static field `s` of `S`, which the write through `super` before it does not change (the write gives the class `this` is an own property `s`): TypeScript's narrowing of the read to the written value is wrong",
    ] {
        assert!(found.contains(&expected.to_string()), "{found:#?}");
    }
    assert!(
        found.iter().all(|message| !message.contains('\u{FFFD}')),
        "{found:#?}"
    );
}

#[test]
fn a_subclass_that_overrides_the_member_is_rejected_too() {
    // Its override may run the base's on it through `super` (D-670):
    // `super.make()` in `D.make` constructs a `D` with `1`.
    for body in ["return super.make();", "return new B(2);"] {
        let source = format!(
            "class B {{\n  t = 0;\n  static make(): B {{\n    return new this(1);\n  }}\n  constructor(n: number) {{}}\n}}\nclass D extends B {{\n  static make(): B {{\n    {body}\n  }}\n  constructor(s: string) {{\n    super(1);\n    this.t = s.length;\n  }}\n}}\nfunction main(): number {{ return D.make().t; }}"
        );
        assert_eq!(found_at(&source), ["s: string"], "{:?}", messages(&source));
    }
}

#[test]
fn a_constructor_of_overloads_is_compared_by_its_implementation() {
    // JavaScript runs the implementation: rejected at its parameter where
    // it does not take the base's argument (the lowering refuses the
    // overloads beside it), no rule's error where it does.
    let source = constructs(
        "class D extends B {\n  constructor(s: string);\n  constructor(s: string, k: number);\n  constructor(s: string, k?: number) {\n    super(k ?? 0);\n  }\n}\n",
    );
    let found = found(&source);
    assert!(
        found.iter().any(|(at, message, _)| at == "s: string"
            && message.starts_with("`new this(…)` in the static member `B.make` constructs `D`")
            && message.contains("the parameter `s`")),
        "{found:#?}"
    );
    let source = constructs(
        "class D extends B {\n  constructor(s: string);\n  constructor(s: number);\n  constructor(s: string | number) {\n    super(1);\n  }\n}\n",
    );
    assert!(rule_messages(&source).is_empty(), "{:?}", messages(&source));
    // One overload: its implementation too, which takes `1`; and one whose
    // implementation does not.
    let source = constructs(
        "class D extends B {\n  constructor(s: string);\n  constructor(s: string | number) {\n    super(1);\n  }\n}\n",
    );
    assert!(rule_messages(&source).is_empty(), "{:?}", messages(&source));
    let source = constructs(
        "class D extends B {\n  constructor(s: string);\n  constructor(s: string) {\n    super(1);\n  }\n}\n",
    );
    assert!(
        found_at(&source).contains(&"s: string".to_string()),
        "{:?}",
        messages(&source)
    );
}

#[test]
fn an_inherited_constructor_of_overloads_of_a_generic_class_is_compared_at_its_instance() {
    // `L` inherits `M`'s overloads at `M<number, …>`: the implementation is
    // compared at that instance (and at `L`'s own decided arguments), so
    // `y: V` at `string` takes `"a"` and at `number` does not.
    let classes = |extends: &str| {
        format!(
            "class P<T> {{\n  static make(): P<number> {{\n    return new this(1, \"a\");\n  }}\n  constructor(x: T, y: string) {{}}\n}}\nclass M<U, V> extends P<U> {{\n  constructor(x: U, y: V);\n  constructor(x: U, y: V) {{\n    super(x, \"b\");\n  }}\n}}\n{extends}\nfunction main(): number {{ return 0; }}"
        )
    };
    let sound = classes("class L extends M<number, string> {}");
    assert!(rule_messages(&sound).is_empty(), "{:?}", messages(&sound));
    for extends in [
        "class L extends M<number, number> {}",
        "class L<W> extends M<W, number> {}",
    ] {
        let source = classes(extends);
        let found = found(&source);
        assert!(
            found.iter().any(|(at, message, _)| at == "y: V"
                && message.starts_with("`new this(…)` in the static member `P.make` constructs `L` where it runs on it, and the parameter `y` of `M`'s constructor, which `L` inherits,")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_inherited_constructor_is_named_by_the_class_that_declares_it_where_it_fails_too() {
    // `E` inherits `D`'s constructor, which fails for `D` itself: one
    // error, naming `D` as constructed (the walk meets `E` first).
    let source = constructs(
        "class D extends B {\n  constructor(s: string) {\n    super(1);\n  }\n}\nclass E extends D {}\n",
    );
    rejected(
        &source,
        &[(
            "s: string",
            "`new this(…)` in the static member `B.make` constructs `D` where it runs on it, and the parameter `s` of `D`'s constructor does not take the type of `B`'s parameter at its position, which TypeScript checks the arguments against",
            "give `D`'s constructor the parameters of `B`'s, or construct the class by name in `B.make`",
        )],
    );
}

#[test]
fn an_inherited_constructor_that_takes_the_arguments_for_its_own_class_is_repaired_below() {
    // `M`'s constructor takes `B.make`'s argument at `M<number>`, not at
    // `D`'s `M<string>`: the help says to declare `D`'s own constructor.
    let source = "class B<T> {\n  constructor(v: T) {}\n  static make(): B<number> {\n    return new this(1);\n  }\n}\nclass M<U> extends B<U> {\n  constructor(v: U) {\n    super(v);\n  }\n}\nclass D extends M<string> {}\nfunction main(): number { return 0; }";
    rejected(
        source,
        &[(
            "v: U",
            "`new this(…)` in the static member `B.make` constructs `D` where it runs on it, and the parameter `v` of `M`'s constructor, which `D` inherits, does not take the type of `B`'s parameter at its position, which TypeScript checks the arguments against",
            "declare a constructor in `D` that takes the parameters of `B`'s, or construct the class by name in `B.make`",
        )],
    );
}

#[test]
fn a_constructor_of_the_global_scope_is_reported_at_the_class_s_extends_by_position() {
    // `B` inherits the prelude's `Map` constructor at `[string, string]`
    // entries, which `A.make`'s `[["a", 1]]` is not: at `B`'s `extends`,
    // naming the parameter by its position and the constructor's owner
    // (the class `Map` since SUB-489, whose subclass lowers since INT-071).
    let source = "class A<T> extends Map<string, T> {\n  static make(): A<number> {\n    return new this([[\"a\", 1]]);\n  }\n}\nclass B extends A<string> {}\nfunction main(): number { return 0; }";
    let found = found(source);
    assert!(
        found.iter().any(|(at, message, help)| at == "A<string>"
            && message == "`new this(…)` in the static member `A.make` constructs `B` where it runs on it, and the parameter at position 1 of `Map`'s constructor, which `B` inherits, does not take the type of `A`'s parameter at its position, which TypeScript checks the arguments against"
            // The repair is in `B`: a declaration file's constructor is
            // not the author's to edit.
            && help == &["declare a constructor in `B` that takes the parameters of `A`'s, or construct the class by name in `A.make`".to_string()]),
        "{found:#?}"
    );
}

#[test]
fn a_new_of_a_this_of_its_own_within_the_member_is_no_rule_s() {
    // A nested class's static member constructs that class; an object
    // literal's method has the `this` its parameter declares (which row
    // `this-outside-class` rejects).
    let source = "class B {\n  t = 0;\n  static make(): number {\n    class X {\n      constructor(s: string) {}\n      static k(): X {\n        return new this(\"x\");\n      }\n    }\n    const o = {\n      m(this: new (n: string) => { t: number }): number {\n        return new this(\"a\").t;\n      },\n    };\n    return X.k() ? 1 : 0;\n  }\n  constructor(n: number) {}\n}\nclass D extends B {\n  constructor(s: string) {\n    super(1);\n  }\n}\nfunction main(): number { return 0; }";
    assert!(rule_messages(source).is_empty(), "{:?}", messages(source));
    assert!(
        messages(source).contains(&common::THIS_PARAMETER.to_string()),
        "{:?}",
        messages(source)
    );
}

#[test]
fn a_generic_subclass_of_no_instance_of_the_new_s_type_is_rejected_at_its_extends() {
    rejected(
        "class Pair<A, B> {\n  constructor(public a: A, public b: B) {}\n  static make(): Pair<number, string> {\n    return new this(1, \"x\");\n  }\n}\nclass Twin<U> extends Pair<U, U> {}\nfunction main(): number { return 0; }",
        &[(
            "Pair<U, U>",
            "`new this(…)` in the static member `Pair.make` constructs `Twin` where it runs on it, and no instance of `Twin` is of the type TypeScript gives the `new`, `Pair<number, string>`",
            "construct the class by name in `Pair.make`, or extend `Pair` with type arguments that give its instances that type",
        )],
    );
    // An argument outside its parameter's constraint.
    let source = "class Box<T> {\n  constructor(public v: T) {}\n  static make(): Box<number> {\n    return new this(1);\n  }\n}\nclass G<U extends string> extends Box<U> {}\nfunction main(): number { return 0; }";
    assert_eq!(found_at(source), ["Box<U>"], "{:?}", messages(source));
    // Constraints that refer to each other decide no argument (I-428):
    // the lowering's refusal alone, owner EXT-001, no rule's error (a
    // `G<number>` is of the type).
    let source = "class Box<T> {\n  constructor(public v?: T) {}\n  static make(): Box<number> {\n    return new this(1);\n  }\n}\nclass G<U, W extends { v: V } = never, V extends { w: W } = never> extends Box<U> {}\nfunction main(): number {\n  G.make();\n  return 0;\n}";
    assert_eq!(
        messages(source),
        [not_lowered(
            "a `new` of `this` in a static member run on the generic class `G`, whose type arguments its base's do not decide"
        )]
    );
}

#[test]
fn a_subclass_constructor_that_takes_the_base_s_arguments_lowers() {
    for rest in [
        // Wider, fewer, none, a rest; the base's inherited.
        "class D extends B {\n  constructor(n: number | string) {\n    super(1);\n  }\n}\n",
        "class D extends B {\n  constructor() {\n    super(1);\n  }\n}\n",
        "class D extends B {\n  constructor(...ns: number[]) {\n    super(ns.length);\n  }\n}\n",
        "class D extends B {\n  constructor(n: number, m?: number) {\n    super(n + (m ?? 0));\n  }\n}\n",
        "class D extends B {}\nclass E extends D {}\n",
        // A generic subclass its base's arguments decide.
        "class D<X> extends B {\n  constructor(n: number) {\n    super(n);\n  }\n}\n",
    ] {
        lowered(&constructs(rest));
    }
    // A static field's initializer and a static block construct their
    // own class alone.
    lowered(
        "class B {\n  static made: B = new this(1);\n  constructor(n: number) {}\n}\nclass D extends B {\n  constructor(s: string) {\n    super(1);\n  }\n}\nfunction main(): number { return 0; }",
    );
    // A function inside the member has a `this` of its own (the pin's
    // TS2683 of an implicit `any` this): no finding of the rule.
    let source = "class B {\n  static make(): unknown {\n    return function (this: { new (n: number): unknown }) {\n      return new this(1);\n    };\n  }\n  constructor(n: number) {}\n}\nclass D extends B {\n  constructor(s: string) {\n    super(1);\n  }\n}\nfunction main(): number { return 0; }";
    assert!(
        messages(source)
            .iter()
            .all(|message| !message.contains("new this(…)")),
        "{:?}",
        messages(source)
    );
}

#[test]
fn a_static_member_of_a_this_parameter_is_no_rule_s() {
    // TypeScript types `this` by the parameter and checks each call's
    // receiver against it (TS2684): no finding of O-160 (the parameter is
    // O-60's refusal).
    let source = "class B {\n  t = 0;\n  static make<T>(this: new (n: number) => T): T {\n    return new this(1);\n  }\n  constructor(n: number) {}\n}\nclass D extends B {\n  constructor(s: string) {\n    super(1);\n  }\n}\nfunction main(): number { return 0; }";
    assert!(rule_messages(source).is_empty(), "{:?}", messages(source));
}

#[test]
fn an_abstract_base_s_own_new_of_this_is_the_pin_s_error_alone() {
    // TS2511: no finding of the rules at the subclass.
    let source = "abstract class P {\n  static make(): P {\n    return new this();\n  }\n}\nclass D extends P {\n  constructor(s: string) {\n    super();\n  }\n}\nabstract class Q extends P {\n  abstract m(): number;\n}\nfunction main(): number { return 0; }";
    let found = messages(source);
    assert!(
        found.iter().all(|message| !message.contains("new this(…)")),
        "{found:?}"
    );
}

// INT-078: O-161, row `super-write-narrowing`.

fn super_narrowed(access: &str, base: &str) -> (String, String) {
    (
        format!(
            "`{access}` reads the static field `s` of `{base}`, which the write through `super` before it does not change (the write gives the class `this` is an own property `s`): TypeScript's narrowing of the read to the written value is wrong"
        ),
        format!(
            "read the written value through `{}`, or keep it in a local",
            access.replacen("super", "this", 1)
        ),
    )
}

/// A base `B` of `static s: number | string`, and a class `C` whose static
/// `f` has the body `body`.
fn super_body(body: &str) -> String {
    format!(
        "enum E {{\n  A = \"s\",\n}}\nclass B {{\n  static s: number | string = \"a\";\n}}\nclass C extends B {{\n  static f(c: boolean): number {{\n{body}\n  }}\n}}\nfunction main(): number {{ return C.f(true); }}"
    )
}

#[test]
fn a_read_through_super_narrowed_by_a_write_through_it_is_rejected() {
    for (body, at) in [
        (
            "    super.s = 5;\n    const v = super.s;\n    return v;",
            "super.s",
        ),
        (
            "    super[\"s\"] = 5;\n    return super[\"s\"];",
            "super[\"s\"]",
        ),
        // Across a branch that both paths write; into a block.
        (
            "    if (c) {\n      super.s = 1;\n    } else {\n      super.s = 2;\n    }\n    return super.s;",
            "super.s",
        ),
        (
            "    super.s = 5;\n    if (c) {\n      const v = super.s;\n      return v;\n    }\n    return 0;",
            "super.s",
        ),
        // A compound assignment's read (JavaScript reads the base's `"a"`).
        (
            "    super.s = 5;\n    super.s += 1;\n    return 0;",
            "super.s",
        ),
        // Through a `finally`, walked as the checker walks its reduce
        // label (the exits of the `try` and `catch` alone): empty or not,
        // a `catch` that writes too, a `return` in the `try`, nested.
        (
            "    try {\n      super.s = 5;\n    } finally {\n    }\n    const v: number = super.s;\n    return v;",
            "super.s",
        ),
        (
            "    try {\n      super.s = 5;\n    } finally {\n      c = !c;\n    }\n    const v: number = super.s;\n    return v;",
            "super.s",
        ),
        (
            "    try {\n      super.s = 5;\n    } catch {\n      super.s = 6;\n    } finally {\n    }\n    const v: number = super.s;\n    return v;",
            "super.s",
        ),
        (
            "    try {\n      super.s = 5;\n      if (c) {\n        return 0;\n      }\n    } finally {\n    }\n    const v: number = super.s;\n    return v;",
            "super.s",
        ),
        (
            "    try {\n      try {\n        super.s = 5;\n      } finally {\n      }\n    } finally {\n    }\n    const v: number = super.s;\n    return v;",
            "super.s",
        ),
        // A loop's back edge; a key the checker matches by its value (an
        // enum member, a form the walks' memo does not share).
        (
            "    do {\n      super.s = 5;\n    } while (c);\n    const v: number = super.s;\n    return v;",
            "super.s",
        ),
        (
            "    super.s = 5;\n    const v: number = super[E.A];\n    return v;",
            "super[E.A]",
        ),
    ] {
        let source = super_body(body);
        let (message, help) = super_narrowed(at, "B");
        let found = found(&source);
        assert_eq!(found, [(at.to_string(), message, vec![help])], "{source}");
    }
}

#[test]
fn a_read_through_super_past_a_call_is_narrowed_and_rejected() {
    // A call between the write and the read keeps the narrowing of
    // `super.s` (row `path-narrowing-across-calls`, D-1021), and the rule
    // rejects the read as it does with no call between.
    for body in [
        "    if (c) {\n      super.s = 1;\n    } else {\n      super.s = 2;\n    }\n    Math.random();\n    return super.s;",
        "    try {\n      super.s = 5;\n    } finally {\n      Math.random();\n    }\n    const v: number = super.s;\n    return v;",
    ] {
        let source = super_body(body);
        let (message, help) = super_narrowed("super.s", "B");
        let found = found(&source);
        assert_eq!(
            found,
            [("super.s".to_string(), message, vec![help])],
            "{source}"
        );
    }
}

#[test]
fn reads_through_super_by_a_name_of_any_form_share_the_walk_s_answers() {
    // `super.s`, `super[E.A]` and `super[k]` of a `const k = "s"` name the
    // same property (the checker's accessed name): each read after the
    // write is rejected, whichever form the walk meets first.
    for (body, ats) in [
        (
            "    super.s = 5;\n    const a: number = super[E.A];\n    const b: number = super.s;\n    return a + b;",
            ["super[E.A]", "super.s"],
        ),
        (
            "    super.s = 5;\n    const a: number = super.s;\n    const b: number = super[E.A];\n    return a + b;",
            ["super.s", "super[E.A]"],
        ),
        (
            "    const k = \"s\";\n    super[k] = 5;\n    const a: number = super[k];\n    const b: number = super.s;\n    return a + b;",
            ["super[k]", "super.s"],
        ),
    ] {
        let source = super_body(body);
        let expected: Vec<(String, String, Vec<String>)> = ats
            .iter()
            .map(|at| {
                let (message, help) = super_narrowed(at, "B");
                ((*at).to_string(), message, vec![help])
            })
            .collect();
        assert_eq!(found(&source), expected, "{source}");
    }
}

#[test]
fn a_read_through_super_of_no_write_s_narrowing_lowers() {
    for body in [
        // A test's narrowing alone, which reads the base both times.
        "    if (typeof super.s === \"number\") {\n      return super.s;\n    }\n    return 0;",
        // The write after the read; in one branch only (the union is the
        // declared type); through `this` (another reference).
        "    const v = super.s;\n    super.s = 5;\n    return typeof v === \"number\" ? v : 0;",
        "    if (c) {\n      super.s = 5;\n    }\n    const v = super.s;\n    return typeof v === \"number\" ? v : 0;",
        "    this.s = 5;\n    const v = super.s;\n    return typeof v === \"number\" ? v : 0;",
        // A write in a closure, which narrows nothing outside it; a read
        // in a closure, whose flow starts at the closure.
        "    const w = () => {\n      super.s = 5;\n    };\n    w();\n    const v = super.s;\n    return typeof v === \"number\" ? v : 0;",
        "    super.s = 5;\n    const r = () => super.s;\n    const v = r();\n    return typeof v === \"number\" ? v : 0;",
        // A test after the written type is gone (a join with a branch that
        // writes nothing; a write of the declared type): the read's type is
        // the test's of the base's value.
        "    if (c) {\n      super.s = 5;\n    }\n    if (typeof super.s === \"number\") {\n      return super.s;\n    }\n    return 0;",
        "    super.s = 5;\n    super.s = Math.random() > 2 ? 1 : \"b\";\n    if (typeof super.s === \"number\") {\n      return super.s;\n    }\n    return 0;",
        // A `finally` whose `catch` path reaches the read from before the
        // write (the declared type), or whose `try` writes the declared
        // type after the narrowing write: the test's narrowing alone.
        "    try {\n      super.s = 5;\n    } catch {\n    } finally {\n    }\n    if (typeof super.s === \"number\") {\n      return super.s;\n    }\n    return 0;",
        "    super.s = 5;\n    try {\n      super.s = Math.random() > 2 ? 1 : \"b\";\n    } finally {\n    }\n    if (typeof super.s === \"number\") {\n      return super.s;\n    }\n    return 0;",
        // Inside the `try`, a join with a branch that writes nothing, or a
        // write of the declared type, then a test: past the `finally`'s
        // target the stop is the checker's again (the read is the test's).
        "    try {\n      if (c) {\n        super.s = 5;\n      }\n      if (typeof super.s !== \"number\") {\n        return 0;\n      }\n    } finally {\n    }\n    const v: number = super.s;\n    return v;",
        "    try {\n      super.s = 5;\n      super.s = Math.random() > 2 ? 1 : \"b\";\n      if (typeof super.s !== \"number\") {\n        return 0;\n      }\n    } finally {\n    }\n    const v: number = super.s;\n    return v;",
        // The same in a `try` inside a `finally`'s `try` (nested reduce
        // labels), and a write of the declared type in the `finally`.
        "    try {\n      try {\n        if (c) {\n          super.s = 5;\n        }\n        if (typeof super.s !== \"number\") {\n          return 0;\n        }\n      } finally {\n      }\n    } finally {\n    }\n    const v: number = super.s;\n    return v;",
        "    try {\n      super.s = 5;\n    } finally {\n      super.s = Math.random() > 2 ? 1 : \"b\";\n    }\n    if (typeof super.s === \"number\") {\n      return super.s;\n    }\n    return 0;",
        // A loop that writes on its first pass only (the back edge brings
        // the declared type), and a key of an enum member after a write of
        // the declared type.
        "    let k = true;\n    while (c) {\n      if (k) {\n        super.s = 5;\n      } else {\n        super.s = \"b\";\n      }\n      k = false;\n      if (typeof super.s === \"number\") {\n        return super.s;\n      }\n    }\n    return 0;",
        "    super.s = 5;\n    super.s = Math.random() > 2 ? 1 : \"b\";\n    if (typeof super[E.A] === \"number\") {\n      return super[E.A];\n    }\n    return 0;",
    ] {
        let source = super_body(body);
        assert!(
            rule_messages(&source).is_empty(),
            "{source}\n{:?}",
            messages(&source)
        );
    }
    // An accessor's write and read both run its halves: no field's hole.
    let source = "class B {\n  static v: number | string = \"a\";\n  static get s(): number | string {\n    return this.v;\n  }\n  static set s(x: number | string) {\n    this.v = x;\n  }\n}\nclass C extends B {\n  static f(): number {\n    super.s = 5;\n    const v = super.s;\n    return typeof v === \"number\" ? v : 0;\n  }\n}\nfunction main(): number { return C.f(); }";
    assert!(
        messages(source)
            .iter()
            .all(|message| !message.contains("reads the static field")),
        "{:?}",
        messages(source)
    );
}

#[test]
fn a_test_of_the_written_value_s_type_is_narrowed_by_the_write() {
    // `5`'s `number` narrowed again by `!== 3`: the test's read is the
    // write's (JavaScript reads the base's `"a"`), the one error of the
    // root: the read in its branch is of what the test narrowed (I-567).
    let source = super_body(
        "    super.s = 5;\n    if (super.s !== 3) {\n      return super.s;\n    }\n    return 0;",
    );
    let (message, help) = super_narrowed("super.s", "B");
    let expected = ("super.s".to_string(), message, vec![help]);
    assert_eq!(found(&source), std::slice::from_ref(&expected), "{source}");
    // A read the test's own condition does not come after is the write's.
    let source = super_body(
        "    super.s = 5;\n    const v: number = super.s;\n    if (super.s !== 3) {\n      return super.s;\n    }\n    return v;",
    );
    assert_eq!(
        found(&source),
        [expected.clone(), expected.clone()],
        "{source}"
    );
    // I-567's program: the write's narrowing met again by a sound test.
    let source = super_body(
        "    super.s = 5;\n    if (typeof super.s === \"number\") {\n      const v: number = super.s;\n      return v;\n    }\n    return 0;",
    );
    assert_eq!(found(&source), std::slice::from_ref(&expected), "{source}");
    // A test of another reference does not end the walk.
    let source = super_body(
        "    super.s = 5;\n    if (c) {\n      const v: number = super.s;\n      return v;\n    }\n    return 0;",
    );
    assert_eq!(found(&source), std::slice::from_ref(&expected), "{source}");
    // A condition that holds the write itself, or a read before it, tests
    // no read of the written value.
    for body in [
        "    if ((super.s = 5) === 5) {\n      return super.s;\n    }\n    return 0;",
        "    if (super.s = 5) {\n      return super.s;\n    }\n    return 0;",
        "    while (super.s = 5) {\n      return super.s;\n    }\n    return 0;",
        "    if (super.s !== (super.s = 5)) {\n      return super.s;\n    }\n    return 0;",
        "    if (!(super.s = 5)) {\n      return 0;\n    }\n    return super.s;",
        "    return (super.s = 5) ? super.s : 0;",
        "    return (super.s = 5) && super.s;",
    ] {
        let source = super_body(body);
        assert_eq!(found(&source), std::slice::from_ref(&expected), "{source}");
    }
}

#[test]
fn reads_of_two_forms_through_super_are_walked_each_by_its_own_writes() {
    // `super[k]` of a parameter `k: "s"` matches no `super.s` write (it has
    // no name the checker reads), and `super.s` no `super[k]` write: one
    // form's answers are not the other's, in either order.
    let head = "class A {\n  static s: number | string = \"a\";\n}\nclass B extends A {\n  static m(k: \"s\"): number {\n";
    let tail = "    return 0;\n  }\n}\nfunction main(): number { return B.m(\"s\"); }";
    let narrowed = "    super.s = 5;\n    const v = super.s;\n";
    let tested =
        "    if (typeof super[k] === \"number\") {\n      const w: number = super[k];\n    }\n";
    let (message, help) = super_narrowed("super.s", "A");
    let expected = [("super.s".to_string(), message, vec![help])];
    for body in [format!("{narrowed}{tested}"), format!("{tested}{narrowed}")] {
        let source = format!("{head}{body}{tail}");
        assert_eq!(found(&source), expected, "{source}");
    }
}

#[test]
fn a_read_through_super_narrowed_in_a_static_block_is_rejected() {
    let source = "class B {\n  static s: number | string = \"a\";\n}\nclass C extends B {\n  static t = 0;\n  static {\n    super.s = 5;\n    const v = super.s;\n    C.t = typeof v === \"number\" ? v : 0;\n  }\n}\nfunction main(): number { return C.t; }";
    let (message, help) = super_narrowed("super.s", "B");
    assert_eq!(
        found(source),
        [("super.s".to_string(), message, vec![help])]
    );
}

#[test]
fn reads_through_super_in_many_branches_are_walked_in_bounded_time() {
    // After one write, 4,000 reads each in a branch of its own; and 4,000
    // reads narrowed by tests alone, which reach no write: each walk ends
    // where an earlier one's answer is recorded.
    for (head, read) in [
        ("    super.s = 1;\n", "      n += super.s;\n"),
        (
            "",
            "      n += typeof super.s === \"number\" ? super.s : 0;\n",
        ),
    ] {
        let mut source = format!(
            "class B {{\n  static s: number | string = \"a\";\n}}\nclass C extends B {{\n  static f(c: number): number {{\n    let n = 0;\n{head}"
        );
        for index in 0..4000 {
            write!(source, "    if (c > {index}) {{\n{read}    }}\n").unwrap();
        }
        source.push_str("    return n;\n  }\n}\nfunction main(): number { return C.f(3); }\n");
        let started = std::time::Instant::now();
        let found = rule_messages(&source);
        let elapsed = started.elapsed();
        // Past the pin's flow limit (its TS2563, after about 1,000
        // branches here) the reads are of the error type: no rule's.
        assert_eq!(found.len(), if head.is_empty() { 0 } else { 1000 });
        assert!(elapsed.as_secs() < 20, "{elapsed:?}");
        if !head.is_empty() {
            assert!(
                messages(&source).iter().any(|message| message
                    == "The containing function or module body is too large for control flow analysis."),
                "{source}"
            );
        }
    }
}

// INT-078: O-162, row `this-mapped-spread`.

#[test]
fn a_spread_of_a_mapped_type_over_this_that_keeps_a_method_is_rejected() {
    for ty in [
        "Pick<this, \"m\">",
        "Readonly<this>",
        "Omit<this, \"v\">",
        "Pick<this, \"m\" | \"v\">",
        "Pick<this, \"m\"> & { w: number }",
        // Over an intersection or a union that holds `this`.
        "Pick<this & { w: number }, \"m\">",
        "Pick<this | { m(): number }, \"m\">",
        // `Pick`'s own form, of literal keys (no modifiers type): its
        // template reads `this`.
        "{ [K in \"m\"]: this[K] }",
        "{ [K in \"m\" | \"v\"]: this[K] }",
        // A template that leads to another mapped type over `this`.
        "{ [K in \"m\"]: { [J in \"m\"]: this[J] }[K] }",
        "{ [K in \"m\"]: Readonly<this>[K] }",
        // A property the member is assignable to (`readonly`: a writable
        // one is invariant, O-21, PRF-020, D-933).
        "{ readonly [K in \"m\"]: this[K] | null }",
    ] {
        let source = format!(
            "class P {{\n  v = 1;\n  w = 2;\n  m(): number {{\n    return 2;\n  }}\n  get g(): number {{\n    return 3;\n  }}\n  a(): number {{\n    const s: {ty} = this;\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().a(); }}"
        );
        let found = found(&source);
        assert_eq!(
            found,
            [(
                "...s".to_string(),
                THIS_SPREAD.to_string(),
                vec![THIS_SPREAD_HELP.to_string()]
            )],
            "{source}"
        );
    }
    // A template that leads to a mapped type of `this`'s member, of
    // literal keys (no modifiers type).
    let source = "type W<T> = { [K in \"m\"]: T };\nclass P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  c(): number {\n    const s: { [K in \"m\"]: W<this[\"m\"]>[K] } = this;\n    const r = { ...s };\n    return r.m();\n  }\n}\nfunction main(): number { return new P().c(); }";
    assert!(
        rule_messages(source).contains(&THIS_SPREAD.to_string()),
        "{:?}",
        messages(source)
    );
    // A generic property, `(this & T)["m"]` at the instance, compared by
    // its base constraint.
    let source = "class P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  c<T extends { w: number }>(t: T): number {\n    const s: Pick<this & T, \"m\"> = this as this & T;\n    const r = { ...s };\n    return r.m();\n  }\n}\nfunction main(): number { return new P().c({ w: 1 }); }";
    assert_eq!(
        rule_messages(source),
        [THIS_SPREAD],
        "{:?}",
        messages(source)
    );
    // An accessor kept, a method inherited.
    for (class, ty) in [
        (
            "class P {\n  v = 1;\n  get g(): number {\n    return 3;\n  }\n",
            "Pick<this, \"g\">",
        ),
        (
            "class Q {\n  m(): number {\n    return 2;\n  }\n}\nclass P extends Q {\n  v = 1;\n",
            "Pick<this, \"m\">",
        ),
    ] {
        let source = format!(
            "{class}  a(): number {{\n    const s: {ty} = this;\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().a(); }}"
        );
        assert!(
            rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn a_property_holding_the_member_s_type_as_a_type_argument_is_judged_by_assignability() {
    // `Box<this[K]>` (an empty interface) the instance may be the value
    // of: rejected; `Promise<this[K]>` it cannot: no rule's.
    for (ty, rejected) in [("Box<this[K]>", true), ("Promise<this[K]>", false)] {
        let source = format!(
            "interface Box<T> {{}}\nclass P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  c(s: {{ [K in \"m\"]: {ty} }}): number {{\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return 0; }}"
        );
        assert_eq!(
            rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            rejected,
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn a_property_holding_the_member_s_type_as_an_alias_s_argument_is_rejected() {
    // `L<this[K]>` holds the method's type as the alias's argument, and
    // the method is assignable to it: rejected. `L<this>` holds the
    // instance, not the member's type: no rule's (TypeScript's behavior,
    // row `object-instance-spread`, `Proposed`).
    for (ty, rejected) in [("L<this[K]>", true), ("L<this>", false)] {
        let source = format!(
            "type L<T> = {{ toString(): string; t?: T }};\nclass P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  c(): number {{\n    const s: {{ [K in \"m\"]: {ty} }} = this;\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().c(); }}"
        );
        assert_eq!(
            rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            rejected,
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn a_generic_property_holds_the_member_s_type_by_its_base_constraint() {
    // `this[J]` of a `J extends "m"` holds the method's type in its base
    // constraint: rejected; of a `J extends "v"`, the field's: no rule's.
    for (key, value, rejected) in [("\"m\"", "this.m", true), ("\"v\"", "this.v", false)] {
        let source = format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  c<J extends {key}>(): number {{\n    const s: {{ [K in \"m\"]: this[J] }} = {{ m: {value} as this[J] }};\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().c(); }}"
        );
        assert_eq!(
            rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            rejected,
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

#[test]
fn many_spreads_of_small_mapped_types_beside_many_members_are_judged_in_bounded_time() {
    // 4,000 methods each spreading a `Readonly<Opts>` of two fields, and
    // 400 spreads of a union of 200 mapped types in a class of them: each
    // type judged once per class, by its own properties.
    let mut source = String::from("interface Opts {\n  a: number;\n  b: string;\n}\n");
    for index in 0..200 {
        writeln!(source, "interface O{index} {{\n  a{index}: number;\n}}").unwrap();
    }
    let union = (0..200)
        .map(|index| format!("Readonly<O{index}>"))
        .collect::<Vec<_>>()
        .join(" | ");
    writeln!(source, "type U = {union};\nclass C {{").unwrap();
    for index in 0..4000 {
        writeln!(
            source,
            "  m{index}(o: Readonly<Opts>): number {{\n    return {{ ...o }}.a;\n  }}"
        )
        .unwrap();
    }
    source.push_str("  u(v: U): number {\n    let n = 0;\n");
    for _ in 0..400 {
        source.push_str("    n += Object.keys({ ...v }).length;\n");
    }
    source.push_str("    return n;\n  }\n}\nfunction main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn a_chain_below_overloads_of_a_class_of_many_members_is_compared_in_bounded_time() {
    // 300 classes below a constructor of overloads in a class of 50,000
    // members: the implementation is searched for once, not at each
    // comparison.
    let mut source = format!(
        "class C0 {{\n{}\n  constructor(n: number);\n  constructor(n: number | string) {{}}\n  static make0(): C0 {{\n    return new this(1);\n  }}\n}}\n",
        ";".repeat(50_000)
    );
    for index in 1..300 {
        let below = index - 1;
        writeln!(
            source,
            "class C{index} extends C{below} {{\n  static make{index}(): C{index} {{\n    return new this(1);\n  }}\n}}"
        )
        .unwrap();
    }
    source.push_str("function main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn many_reads_of_a_static_setter_alone_in_a_class_of_many_members_take_bounded_time() {
    // A class of 20,000 static fields and a static setter alone, read by
    // 20,000 functions, in a program with an error: the setter's
    // declaration searched once per class and name, not at each read.
    let mut source = String::from("const bad: number = \"x\";\nclass C {\n");
    for index in 0..20_000 {
        writeln!(source, "  static f{index} = {index};").unwrap();
    }
    source.push_str("  static set p(v: number) {}\n}\n");
    for index in 0..20_000 {
        writeln!(source, "function g{index}(): number {{\n  return C.p;\n}}").unwrap();
    }
    source.push_str("function main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = messages(&source);
    let elapsed = started.elapsed();
    assert!(!found.is_empty());
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn a_subclass_of_many_chained_type_parameters_is_decided_in_bounded_time() {
    // 800 type parameters each constrained by the next: the passes build
    // a mapper of the arguments only after one changes (about one a
    // pass), not one per parameter per pass (the cube of them in memory).
    let parameters = (0..800)
        .map(|index| {
            if index == 799 {
                format!("T{index} extends string")
            } else {
                format!("T{index} extends T{}", index + 1)
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "class B<X> {{\n  constructor(x: X) {{}}\n  static make(): B<string> {{\n    return new this(\"a\");\n  }}\n}}\nclass G<X extends string, {parameters}> extends B<X> {{}}\nfunction main(): number {{ return 0; }}\n"
    );
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn many_sites_of_a_new_of_this_share_a_generic_subclass_s_type_arguments() {
    // A base of 100 static members constructing `this`, below it a class
    // of 60 type parameters each constrained by the next: its type
    // arguments decided once per `new`'s type, not once per site.
    let mut source = String::from("class B {\n");
    for index in 0..100 {
        writeln!(
            source,
            "  static make{index}(): B {{\n    return new this();\n  }}"
        )
        .unwrap();
    }
    source.push_str("}\nclass G<");
    let parameters = (0..60)
        .map(|index| {
            if index == 59 {
                format!("T{index} extends string")
            } else {
                format!("T{index} extends T{}", index + 1)
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    source.push_str(&parameters);
    source.push_str("> extends B {}\nfunction main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn past_its_bound_the_search_of_a_property_s_type_holds_the_member() {
    // A property of a union of literals and a function type written in
    // the method's body (which the checker copies at the class's `this`):
    // of 100 literals it holds no member's type, no rule's; past the
    // search's bound of types (300) it is held, the fail-safe, and the
    // member's type is assignable to it.
    for (count, rejected) in [(100, false), (300, true)] {
        let literals = (0..count)
            .map(|index| format!("\"a{index}\""))
            .collect::<Vec<_>>()
            .join(" | ");
        let source = format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  c(): number {{\n    const s: {{ [K in \"m\"]: {literals} | (() => number) }} = {{ m: () => 1 }};\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().c(); }}"
        );
        assert_eq!(
            rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            rejected,
            "{count}: {:?}",
            messages(&source)
        );
    }
}

#[test]
fn a_spread_of_a_mapped_type_over_this_of_fields_or_optional_members_is_no_rule_s() {
    // `Partial<this>` makes the method optional, `Pick<this, "v">` keeps a
    // field alone: no rule's error.
    for ty in ["Partial<this>", "Pick<this, \"v\">"] {
        let source = format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  a(): number {{\n    const s: {ty} = this;\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().a(); }}"
        );
        assert!(
            !rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            "{source}\n{:?}",
            messages(&source)
        );
    }
    // A property that admits `undefined`, which JavaScript's absent
    // member is.
    let source = "class P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  a(): number {\n    const s: { [K in keyof this]: this[K] | undefined } = this;\n    const r = { ...s };\n    return Object.keys(r).length;\n  }\n}\nfunction main(): number { return new P().a(); }";
    assert!(
        !rule_messages(source).contains(&THIS_SPREAD.to_string()),
        "{:?}",
        messages(source)
    );
    // `this` (or a type of it) as a property's type: the instance's
    // method is not assignable to it, so the value is not the instance and
    // holds the property as its own (`{ m: this }`; JavaScript gives 1).
    for (ty, value) in [
        ("Record<\"m\", this>", "{ m: this }"),
        ("{ [K in \"m\"]: this }", "{ m: this }"),
        ("{ [K in \"m\"]: () => this }", "{ m: () => this }"),
    ] {
        let source = format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  c(): number {{\n    const s: {ty} = {value};\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().c(); }}"
        );
        assert!(
            !rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            "{source}\n{:?}",
            messages(&source)
        );
    }
    // A generic property of a type that holds no member of the instance
    // (`T` of `{ w: number }`, which a method is not assignable to).
    let source = "class P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  c<T extends { w: number }>(t: T): number {\n    const s: { [K in \"m\"]: T } = { m: t };\n    const r = { ...s };\n    return r.m.w;\n  }\n}\nfunction main(): number { return new P().c({ w: 1 }); }";
    assert!(
        !rule_messages(source).contains(&THIS_SPREAD.to_string()),
        "{:?}",
        messages(source)
    );
    // A mapped type of another type written in a method's body (the
    // checker instantiates such a type at the class's `this` though it
    // names none): its properties take the other type's members.
    for (declarations, ty, value) in [
        (
            "interface Opts {\n  m(): number;\n  v: number;\n}\n",
            "{ [K in keyof Opts]: Opts[K] }",
            "{ m: () => 7, v: 1 }",
        ),
        (
            "class Foo {\n  x = 1;\n  m(): number {\n    return 1;\n  }\n}\n",
            "{ [K in \"m\"]: Foo[K] }",
            "new Foo()",
        ),
    ] {
        let source = format!(
            "{declarations}class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  c(): number {{\n    const s: {ty} = {value};\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().c(); }}"
        );
        assert!(
            !rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            "{source}\n{:?}",
            messages(&source)
        );
    }
    // A mapped type over another type parameter.
    let source = "class P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n}\nfunction f<T extends P>(t: Readonly<T>): number {\n  const r = { ...t };\n  return Object.keys(r).length;\n}\nfunction main(): number { return f(new P()); }";
    assert!(
        !rule_messages(source).contains(&THIS_SPREAD.to_string()),
        "{:?}",
        messages(source)
    );
}

// INT-078: O-167, row `abstract-this-construct`.

#[test]
fn an_abstract_subclass_of_abstract_members_below_a_new_of_this_is_rejected() {
    for (member, at) in [
        ("  abstract m(): number;\n", "m"),
        ("  abstract readonly k: string;\n", "k"),
        ("  abstract get g(): number;\n", "g"),
    ] {
        let source = format!(
            "class P {{\n  static make(): P {{\n    return new this();\n  }}\n}}\nabstract class Q extends P {{\n{member}  n(): number {{\n    return 1;\n  }}\n}}\nclass R extends Q {{\n  m(): number {{\n    return 2;\n  }}\n  k = \"k\";\n  get g(): number {{\n    return 3;\n  }}\n}}\nfunction main(): number {{ return 0; }}"
        );
        rejected(
            &source,
            &[(
                at,
                &format!(
                    "the abstract class `Q` declares the abstract member `{at}`, but `new this(…)` in the static member `P.make` constructs a `Q` without it where it runs on `Q`"
                ),
                "construct the class by name in `P.make` (a parameter of the class to construct waits for classes as values, row `construct-signatures`)",
            )],
        );
    }
}

#[test]
fn an_abstract_member_of_no_name_of_its_own_is_named_by_an_ellipsis_or_skipped() {
    // A computed name of no literal is `[…]`, never its text; an abstract
    // index signature or constructor (the pin's errors) is no member an
    // instance lacks, and no internal failure.
    let source = "class P {\n  static make(): P {\n    return new this();\n  }\n}\nabstract class Q extends P {\n  abstract [\"a long computed name\" + \"x\"](): number;\n}\nfunction main(): number { return 0; }";
    assert!(
        rule_messages(source).contains(&"the abstract class `Q` declares the abstract member `[…]`, but `new this(…)` in the static member `P.make` constructs a `Q` without it where it runs on `Q`".to_string()),
        "{:?}",
        messages(source)
    );
    for member in ["abstract [k: string]: number;", "abstract constructor();"] {
        let source = format!(
            "class P {{\n  static make(): P {{\n    return new this();\n  }}\n}}\nabstract class Q extends P {{\n  {member}\n}}\nfunction main(): number {{ return 0; }}"
        );
        let found = messages(&source);
        assert!(!found.is_empty(), "{source}");
        assert!(
            found
                .iter()
                .all(|message| !message.contains("abstract class `Q`")
                    && !message.contains("internal")),
            "{found:?}"
        );
    }
}

#[test]
fn an_abstract_member_over_an_inherited_concrete_one_is_no_member_the_instance_lacks() {
    // `abstract override m()` over `P`'s `m`: the instance inherits it.
    let base = "abstract class A {\n  abstract m(): number;\n}\nclass P extends A {\n  m(): number {\n    return 1;\n  }\n  static make(): P {\n    return new this();\n  }\n}\n";
    lowered(&format!(
        "{base}abstract class Q extends P {{\n  abstract override m(): number;\n}}\nfunction main(): number {{ return 0; }}"
    ));
    // The next abstract member, which no class above defines, is the one
    // reported.
    rejected(
        &format!(
            "{base}abstract class Q extends P {{\n  abstract override m(): number;\n  abstract n(): number;\n}}\nfunction main(): number {{ return 0; }}"
        ),
        &[(
            "n",
            "the abstract class `Q` declares the abstract member `n`, but `new this(…)` in the static member `P.make` constructs a `Q` without it where it runs on `Q`",
            "construct the class by name in `P.make` (a parameter of the class to construct waits for classes as values, row `construct-signatures`)",
        )],
    );
}

#[test]
fn an_abstract_subclass_of_no_abstract_member_or_no_new_of_this_lowers() {
    for source in [
        "class P {\n  static make(): P {\n    return new this();\n  }\n}\nabstract class Q extends P {\n  n(): number {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }",
        "class P {\n  static make(): P {\n    return new P();\n  }\n}\nabstract class Q extends P {\n  abstract m(): number;\n}\nclass R extends Q {\n  m(): number {\n    return 2;\n  }\n}\nfunction main(): number { return new R().m(); }",
    ] {
        lowered(source);
    }
}

// INT-078: bounds.

#[test]
fn a_long_chain_of_generic_classes_is_compared_in_bounded_time() {
    // 300 generic classes, each inheriting its base's constructor and
    // constructing `this`: each class's chain of bases is walked once,
    // not once per `new` above it (the lowering's copies, I-569, cost the
    // most of the time).
    let mut source = String::from(
        "class C0<T> {\n  constructor(x: T, y: string) {}\n  static m0(): C0<number> {\n    return new this(1, \"a\");\n  }\n}\n",
    );
    for index in 1..300 {
        let below = index - 1;
        writeln!(
            source,
            "class C{index}<T> extends C{below}<T> {{\n  static m{index}(): C{index}<number> {{\n    return new this(1, \"a\");\n  }}\n}}"
        )
        .unwrap();
    }
    source.push_str("function main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn a_long_chain_of_static_constructions_of_this_is_checked_in_bounded_time() {
    // 300 classes in a chain, each with a static member that constructs
    // `this` and a constructor of its own: each pair of a class and a
    // `new` above it is compared once; the last class's constructor does
    // not take the arguments.
    let mut source = String::from(
        "class K0 {\n  static make0(): K0 {\n    return new this(0);\n  }\n  constructor(n: number) {}\n}\n",
    );
    for index in 1..300 {
        writeln!(
            source,
            "class K{index} extends K{} {{\n  static make{index}(): K{index} {{\n    return new this({index});\n  }}\n  constructor(n: number) {{\n    super(n);\n  }}\n}}",
            index - 1
        )
        .unwrap();
    }
    source.push_str("class Last extends K299 {\n  constructor(s: string) {\n    super(1);\n  }\n}\nfunction main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = found(&source);
    let elapsed = started.elapsed();
    assert_eq!(found.len(), 1, "{:?}", found.first());
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn a_read_through_super_after_a_long_run_of_statements_is_walked_in_linear_time() {
    // 30,000 statements between the write and the read, none a join: the
    // walk asks the checker's type at the write alone (each query walks
    // back in its turn, so one per statement would be quadratic).
    let mut source = String::from(
        "class B {\n  static s: number | string = \"a\";\n}\nclass C extends B {\n  static f(): number {\n    super.s = 5;\n    let x = 0;\n",
    );
    for index in 0..30_000 {
        writeln!(source, "    x = {index};").unwrap();
    }
    source.push_str("    const v: number = super.s;\n    return v + x;\n  }\n}\nfunction main(): number { return C.f(); }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(elapsed.as_secs() < 5, "{elapsed:?}");
}

/// A method of `fields` static fields written through `super`, then
/// `joins` branches, then `reads` (its body's last statements).
fn fields_after_joins(fields: usize, joins: usize, reads: &str) -> String {
    let mut source = String::from("class B {\n");
    for field in 0..fields {
        writeln!(source, "  static s{field}: number | string = \"a\";").unwrap();
    }
    source.push_str("}\nclass C extends B {\n  static f(c: number): number {\n    let x = 0;\n");
    for field in 0..fields {
        writeln!(source, "    super.s{field} = {field};").unwrap();
    }
    for index in 0..joins {
        writeln!(
            source,
            "    if (c > {index}) {{\n      x = {index};\n    }}"
        )
        .unwrap();
    }
    source.push_str(reads);
    source.push_str("    return x;\n  }\n}\nfunction main(): number { return C.f(3); }\n");
    source
}

#[test]
fn reads_of_many_fields_after_many_joins_are_walked_in_bounded_time() {
    // 300 fields read after 1,500 joins: each field's walk asks the
    // checker at each join, a walk of its own; past the budget of flow
    // queries the walks take no stop. Every read is narrowed by its write.
    let mut reads = String::new();
    for field in 0..300 {
        writeln!(
            reads,
            "    const v{field}: number = super.s{field};\n    x += v{field};"
        )
        .unwrap();
    }
    let source = fields_after_joins(300, 1500, &reads);
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert_eq!(found.len(), 300);
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn past_the_budget_of_flow_queries_a_read_narrowed_by_a_test_alone_is_rejected() {
    // A write whose narrowing a join undid (`if (c) super.t = 5;`), then
    // 1,500 joins and a read narrowed by a test alone: within the budget
    // the walk stops at that join (no finding); after three fields' walks
    // through the joins spent it (4,096 queries), the fail-safe rejects.
    // (The lowering's refusal of `x += super.t` is no rule's. The test is a
    // `switch`'s: a condition's ends the walk itself, I-567.)
    let tested =
        "    switch (typeof super.t) {\n      case \"number\":\n        x += super.t;\n    }\n";
    let head = |fields: usize, joins: usize, reads: &str| {
        fields_after_joins(fields, joins, reads).replacen(
            "  static f(c: number): number {\n    let x = 0;\n",
            "  static f(c: number): number {\n    let x = 0;\n    if (c > 9) {\n      super.t = 5;\n    }\n",
            1,
        )
        .replacen("class B {\n", "class B {\n  static t: number | string = \"a\";\n", 1)
    };
    let within = head(0, 1500, tested);
    assert!(rule_messages(&within).is_empty(), "{:?}", messages(&within));
    // (The rules walk a body's statements last first: the fields' reads,
    // after the test, spend the budget before its walk.)
    let mut spent = tested.to_string();
    for field in 0..3 {
        writeln!(
            spent,
            "    const v{field}: number = super.s{field};\n    x += v{field};"
        )
        .unwrap();
    }
    let past = head(3, 1500, &spent);
    let found = found_at(&past);
    assert_eq!(
        found.iter().filter(|at| *at == "super.t").count(),
        1,
        "{found:?}"
    );
}

#[test]
fn spreads_of_a_recursive_mapped_type_are_searched_in_bounded_time() {
    // `DeepReadonly`'s template is a new instantiation at each step: 300
    // spreads of one (no `this`), each answered by one instantiation of
    // its type with `this` replaced (the same type: not over `this`); and
    // one over `this`, which keeps `m`.
    let mut source = String::from(
        "type DeepReadonly<T> = { readonly [K in keyof T]: DeepReadonly<T[K]> };\ninterface Foo {\n  a: number;\n  b: { c: string; d: { e: number } };\n}\nfunction main(): number {\n  let n = 0;\n  const f: DeepReadonly<Foo> = { a: 1, b: { c: \"x\", d: { e: 2 } } };\n",
    );
    for index in 0..300 {
        writeln!(source, "  const o{index} = {{ ...f }};\n  n += o{index}.a;").unwrap();
    }
    source.push_str("  return n;\n}\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 5, "{elapsed:?}");
    let source = "type DeepReadonly<T> = { readonly [K in keyof T]: DeepReadonly<T[K]> };\nclass P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  a(): number {\n    const s: DeepReadonly<this> = this;\n    const r = { ...s };\n    return Object.keys(r).length;\n  }\n}\nfunction main(): number { return new P().a(); }";
    assert!(
        rule_messages(source).contains(&THIS_SPREAD.to_string()),
        "{:?}",
        messages(source)
    );
}

#[test]
fn spreads_of_mapped_types_of_branching_templates_are_searched_in_bounded_time_in_any_order() {
    // Six mapped types whose templates each lead to all six: 300 spreads
    // of one (no `this`), and a `Pick<this, "m">` spread before or after
    // them, rejected in either order.
    let mut types = String::new();
    let union = (0..6)
        .map(|index| format!("M{index}<T[K]>"))
        .collect::<Vec<_>>()
        .join(" | ");
    for index in 0..6 {
        writeln!(types, "type M{index}<T> = {{ [K in keyof T]: {union} }};").unwrap();
    }
    let mut spreads = String::new();
    for index in 0..300 {
        writeln!(spreads, "    const o{index} = {{ ...v }};").unwrap();
    }
    let this_spread = "  a(): number {\n    const s: Pick<this, \"m\"> = this;\n    const r = { ...s };\n    return Object.keys(r).length;\n  }\n";
    for this_first in [true, false] {
        let (before, after) = if this_first {
            (this_spread, "")
        } else {
            ("", this_spread)
        };
        let source = format!(
            "{types}interface Foo {{\n  a: {{ b: number }};\n}}\nclass P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n{before}  b(v: M0<Foo>): number {{\n{spreads}    return 0;\n  }}\n{after}}}\nfunction main(): number {{ return new P().a(); }}\n"
        );
        let started = std::time::Instant::now();
        let found = rule_messages(&source);
        let elapsed = started.elapsed();
        assert_eq!(found, [THIS_SPREAD], "this first: {this_first}");
        assert!(elapsed.as_secs() < 10, "{elapsed:?}");
    }
}

#[test]
fn a_spread_of_an_outer_class_s_this_inside_an_inner_class_is_rejected() {
    // The inner class's members see the outer method's `this` type too.
    let source = "class O {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  a(): number {\n    const s: Pick<this, \"m\"> = this;\n    class I {\n      w = 1;\n      b(): number {\n        const r = { ...s };\n        return Object.keys(r).length;\n      }\n    }\n    return new I().b();\n  }\n}\nfunction main(): number { return new O().a(); }";
    assert!(
        rule_messages(source).contains(&THIS_SPREAD.to_string()),
        "{:?}",
        messages(source)
    );
}

#[test]
fn spreads_of_mapped_types_nested_in_many_classes_are_searched_in_bounded_time() {
    // 300 spreads of a mapped type of 100 fields inside 300 nested
    // classes: each class's members looked up among the type's properties
    // by name, no instantiation of the type per class.
    let mut source = String::from("class Foo {\n");
    for index in 0..100 {
        writeln!(source, "  f{index} = {index};").unwrap();
    }
    source.push_str("}\nclass C0 {\n  x0 = 1;\n  a(): number {\n");
    for index in 1..300 {
        writeln!(
            source,
            "const q{index} = class C{index} {{\n  x{index} = 1;\n  a(): number {{"
        )
        .unwrap();
    }
    for index in 0..300 {
        writeln!(
            source,
            "const s{index}: {{ [K in keyof Foo]: Foo[K] }} = new Foo();\nconst r{index} = {{ ...s{index} }};"
        )
        .unwrap();
    }
    for _ in 1..300 {
        source.push_str("return 0;\n}\n};\n");
    }
    source.push_str("return 0;\n}\n}\nfunction main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn a_long_chain_of_generic_classes_below_overloads_is_compared_in_bounded_time() {
    // 600 generic classes below a constructor of overloads, each
    // constructing `this`: each class's instantiation of the
    // implementation built from its base's, not walked to the root at each
    // comparison.
    let mut source = String::from(
        "class G0<T> {\n  constructor(a: T);\n  constructor(a: T, b?: number) {}\n  static m0(): G0<number> {\n    return new this(1);\n  }\n}\n",
    );
    for index in 1..600 {
        let below = index - 1;
        writeln!(
            source,
            "class G{index}<T> extends G{below}<T> {{\n  static m{index}(): G{index}<number> {{\n    return new this(1);\n  }}\n}}"
        )
        .unwrap();
    }
    source.push_str("function main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert!(found.is_empty(), "{found:?}");
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn many_reads_through_super_after_many_writes_are_walked_in_bounded_time() {
    // 1,000 writes and reads of 4 fields in branches of one method: each
    // read's walk meets the earlier walks' answers.
    let mut source = String::from(
        "class B {\n  static s0: number | string = \"a\";\n  static s1: number | string = \"a\";\n  static s2: number | string = \"a\";\n  static s3: number | string = \"a\";\n}\nclass C extends B {\n  static f(c: number): number {\n    let n = 0;\n",
    );
    for index in 0..1000 {
        let field = index % 4;
        writeln!(
            source,
            "    if (c > {index}) {{\n      super.s{field} = {index};\n    }}\n    n += typeof super.s{field} === \"number\" ? 1 : 0;"
        )
        .unwrap();
    }
    source.push_str("    super.s0 = 1;\n    const last = super.s0;\n    return n + last;\n  }\n}\nfunction main(): number { return C.f(3); }\n");
    let started = std::time::Instant::now();
    let found = rule_messages(&source);
    let elapsed = started.elapsed();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}
