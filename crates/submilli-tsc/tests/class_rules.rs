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
                diagnostic.help.clone(),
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
        "class A {{\n  constructor(public v: number) {{}}\n}}\nfunction show(s: string | void): string {{\n  return s === undefined ? \"none\" : s;\n}}\nclass B extends A {{\n  constructor() {{\n{body}\n  }}\n}}\nfunction main(): number {{ return new B().v; }}\n"
    )
}

#[test]
fn the_value_of_super_used_is_rejected() {
    for body in [
        "    const r = super(1);",
        "    show(super(1));",
        "    let r: void;\n    r = super(1);",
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
        "    (super(1) satisfies void);",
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
            .any(|(_, found, _)| found == &not_lowered("an interface merged with the class `D`")),
        "{found:?}"
    );
    // A base whose getter only an interface merged with it declares has no
    // pair of the class's: no finding of the rule.
    let source = "class B {\n  v = 1;\n  set x(n: number) {\n    this.v = n;\n  }\n}\ninterface B {\n  get x(): number;\n}\nclass D extends B {\n  override set x(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number {\n  return new D().v;\n}";
    assert_eq!(
        messages(source),
        [not_lowered("an interface merged with the class `B`")]
    );
}

#[test]
fn a_setter_alone_over_a_getter_alone_is_refused_for_its_row() {
    // Not the approved pair: row `setter-over-getter` (`Proposed`), the
    // lowering's refusal, owner PRF-008.
    let source = "class A {\n  v = 1;\n  get g(): number {\n    return this.v;\n  }\n}\nclass S extends A {\n  set g(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number { return new S().v; }";
    assert_eq!(
        messages(source),
        [not_lowered(
            "the accessor `g` of the class `S` with no getter, over `A`'s, which has one"
        )]
    );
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
    // A getter alone over a pair: its write throws, as JavaScript's (D-428).
    lowered(&format!(
        "{base_pair}class S extends A {{\n  override get g(): number {{\n    return this.v + 1;\n  }}\n}}\nfunction main(): number {{ return new S().g; }}"
    ));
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
    // Written: no value read (INT-067 holds a written static method).
    lowered(&format!(
        "{STATIC_THIS}function main(): number {{\n  C.m = (): number => 5;\n  return C.m();\n}}"
    ));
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
    // (I-340, INT-069). Through a cast to another type the lowering reads
    // the callee as a value, refused (I-340, INT-073).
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
    let source = format!(
        "{STATIC_THIS}function main(): number {{\n  return (C.m as () => unknown)() as number;\n}}"
    );
    assert_eq!(
        messages(&source),
        [not_lowered(
            "the static method `C.m`, which reads `this`, read as a value"
        )],
        "{source}"
    );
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
    // An intersection with `this` in a union.
    let source = "class P {\n  v = 1;\n  m(): number {\n    return 2;\n  }\n  c(b: boolean, o: { w: string }): number {\n    const u: (this & { extra?: number }) | { w: string } = b ? this : o;\n    const r = { ...u };\n    return Object.keys(r).length;\n  }\n}\nfunction main(): number { return 0; }";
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
fn a_spread_of_a_mapped_type_over_this_is_no_spread_of_this() {
    // Row `this-mapped-spread` (`Proposed`): no rule's error, sound
    // (`Partial<this>`, `Pick<this, "v">`) or not (`Pick<this, "m">`).
    for ty in [
        "Pick<this, \"m\">",
        "Readonly<this>",
        "Partial<this>",
        "Pick<this, \"v\">",
    ] {
        let source = format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 2;\n  }}\n  a(): number {{\n    const s: {ty} = this;\n    const r = {{ ...s }};\n    return Object.keys(r).length;\n  }}\n}}\nfunction main(): number {{ return new P().a(); }}"
        );
        assert!(
            !rule_messages(&source).contains(&THIS_SPREAD.to_string()),
            "{source}\n{:?}",
            messages(&source)
        );
    }
}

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
