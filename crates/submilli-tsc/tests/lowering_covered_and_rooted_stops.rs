//! The covered and rooted stops left of INT-105 and INT-106 (INT-107,
//! D-629, D-630; I-529, I-531, I-532, I-534): a construct stopped by a
//! part an error covers, or by a use rooted at a refused alias, still
//! reports the refusals of its own the fixed program reports. A function's
//! or a closure's header is asked whole and its body walked past such a
//! part; a class's and an interface's build asks its other members; a
//! statement, an expression body, a default or a field's initializer
//! stopped at a rooted use is searched past it; a read of a declaration
//! refused for such a use alone is such a use too. Each case is held to
//! what the fixed program refuses: the error fixed (`f` of a typed
//! parameter), or the alias (`type S = number`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{FileId, Shape};

const FILE: FileId = FileId(4);

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn is_refusal(message: &str) -> bool {
    message.starts_with("this compiler cannot lower")
}

/// The places (source texts) of the refusals of `found`, sorted.
fn refused_at(found: &[(String, String)]) -> Vec<String> {
    let mut places: Vec<String> = found
        .iter()
        .filter(|(_, message)| is_refusal(message))
        .map(|(text, _)| text.clone())
        .collect();
    places.sort();
    places
}

/// Asserts that no diagnostic of `found` (of `source`) is an internal
/// failure, and that no refusal of `source` is reported twice at one place.
fn sound(source: &str, found: &[(String, String)]) {
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
    let mut seen = Vec::new();
    for diagnostic in typecheck_to_typed_ast(source, FILE).1 {
        if !is_refusal(&diagnostic.message) {
            continue;
        }
        let key = (
            diagnostic.span.start,
            diagnostic.span.end,
            diagnostic.message,
        );
        assert!(!seen.contains(&key), "{source}: reported twice\n{found:#?}");
        seen.push(key);
    }
}

// ---------------------------------------------------------------------
// Beside an error (`f` of an implicit `any`, TS7006)
// ---------------------------------------------------------------------

/// The refusal places of `program` beside `const f = (x) => x;` and of its
/// fixed form (`(x: number) => x`), each checked [`sound`].
fn beside_implicit_any(program: &str) -> (Vec<String>, Vec<String>) {
    let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
    let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
    let found = located(&source);
    assert!(
        found
            .iter()
            .any(|(text, message)| text == "x" && message == IMPLICIT_ANY),
        "{source}\n{found:#?}"
    );
    sound(&source, &found);
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    assert!(
        fixed_found.iter().all(|(_, message)| is_refusal(message)),
        "{fixed}\n{fixed_found:#?}"
    );
    (refused_at(&found), refused_at(&fixed_found))
}

/// Asserts that `program` beside the error refuses what its fixed form
/// refuses, something.
fn covered_as_fixed(program: &str) {
    let (found, fixed) = beside_implicit_any(program);
    assert!(
        !fixed.is_empty(),
        "{program}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{program}");
}

#[test]
fn a_body_after_a_covered_parameter_is_walked() {
    // A top-level function, a closure, a function expression, an object
    // literal's method, a nested function and a generic closure, each of a
    // parameter whose default the error types: the body's refusal of its
    // own (the `symbol[]` the fixed program refuses) is reported; so is
    // one of a pattern parameter beside the covered one, bound.
    for program in [
        "function g(y = f(1)) { const a = [1 as unknown as symbol]; return 1; }",
        "const g = (y = f(1)) => { const a = [1 as unknown as symbol]; return 1; };",
        "const g = function (y = f(1)) { const a = [1 as unknown as symbol]; return 1; };",
        "const o = { m(y = f(1)) { const a = [1 as unknown as symbol]; return 1; } };",
        "function h() { function g(y = f(1)) { const a = [1 as unknown as symbol]; return 1; } return 1; }",
        "const g = <T>(y = f(1)) => { const a = [1 as unknown as symbol]; return 1; };",
        "const g = (y = f(1), { a }: { a: number }) => { const b = [a, 1 as unknown as symbol]; return 1; };",
        "const g = (y = f(1)) => { for (let i = 0; i < 1; i++) { const a = [i, 1 as unknown as symbol]; } return 1; };",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn a_covered_parameters_reads_and_default_are_its_stop() {
    // A read of the covered parameter is its error's (the array of a part
    // of its own beside it is refused for that part, as in the fixed
    // program); another parameter's default is lowered in the prologue,
    // and the covered one's searched.
    for program in [
        "function g(y = f(1)) { const a = [y, 1 as unknown as symbol]; return 1; }",
        "function g(y = f(1), z = [1 as unknown as symbol]) { return 1; }",
        "function g(y = f(1), z = 1) { const a = [z, 1 as unknown as symbol]; return 1; }",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn a_header_after_a_covered_parameter_is_asked() {
    // The parameters after it and the result, of a function, a closure and
    // a class's method (I-529).
    for program in [
        "function g(a: number, y = f(1), z: symbol) { return 1; }",
        "function g(y = f(1)): symbol { return 1 as unknown as symbol; }",
        "class C { m(y = f(1)): symbol { return 1 as unknown as symbol; } }",
        "class C { m(y = f(1), z: symbol): number { return 1; } }",
        "const g = (y = f(1)): symbol => 1 as unknown as symbol;",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn a_body_after_a_covered_result_is_walked_outside_the_top_level() {
    // A closure's, a nested function's and an object literal's method's
    // (I-532, D-619).
    for program in [
        "const g = () => { const a = [1 as unknown as symbol]; return f(1); };",
        "function h() { function g() { const a = [1 as unknown as symbol]; return f(1); } return 1; }",
        "const o = { m() { const a = [1 as unknown as symbol]; return f(1); } };",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn a_covered_this_parameter_stops_its_header_at_once() {
    // Its reads may make the result, which the covering walk does not link
    // to it: the body is not walked (the fixed program's error is the `this`
    // parameter's, O-60, and no body is walked either).
    let source = "function g(this: Nope, y: number) { const a = [1 as unknown as symbol]; return 1; }\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    let fixed = "function g(this: { a: 1 }, y: number) { const a = [1 as unknown as symbol]; return 1; }\nfunction main(): void {}\n";
    let fixed_found = located(fixed);
    assert_eq!(
        fixed_found,
        [(
            "this: { a: 1 }".to_string(),
            common::THIS_PARAMETER.to_string()
        )]
    );
}

#[test]
fn a_covered_function_is_searched_for_its_syntax_beside_its_walk() {
    // The walk stops at a statement's first refusal (an operand's
    // accessor); the search of the covered function reports every
    // construct it refuses for its syntax (the other operand's), as at the
    // base: each once. So for a later parameter refused for its own (a rest
    // of no array), the function is still the error's.
    let body =
        "{ const s = ({ get a() { return 1; } }).a + ({ get b() { return 2; } }).b; return s; }";
    for program in [
        format!("function g(y = f(1)) {body}"),
        format!("const g = function (y = f(1)) {body};"),
        format!("function g(y = f(1), ...r: Readonly<number[]>) {body}"),
    ] {
        let (found, _) = beside_implicit_any(&program);
        assert!(
            found.contains(&"get a() { return 1; }".to_string())
                && found.contains(&"get b() { return 2; }".to_string()),
            "{program}: {found:?}"
        );
    }
    // A function of no covered part is walked alone: the second operand,
    // after the first's refusal, is not reported.
    let (_, fixed) = beside_implicit_any(&format!("function g(y = f(1)) {body}"));
    assert_eq!(fixed, ["get a() { return 1; }".to_string()]);
}

#[test]
fn a_class_and_an_interface_ask_their_members_past_a_covered_one() {
    // A method's header, a field's type, an interface's later member
    // (I-529).
    for program in [
        "class C { a = f(1); m(): symbol { return 1 as unknown as symbol; } }",
        "class C { a = f(1); s = 1 as unknown as symbol; }\nconst c = new C();\nconst r = [c];",
        "interface I { k: typeof f; j: symbol }",
        "interface I { k: typeof f; m(): symbol }",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn a_later_declaration_of_a_covered_member_is_its_symbols() {
    // The members of one name are one property of the merged symbol, whose
    // type is the first's, the error's: the second is no refusal of its
    // own; one of another name is asked.
    let source = "interface I {\n  1;\n  1.0;\n}\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    let source = "interface I {\n  1;\n  2: symbol;\n}\nfunction main(): void {}\n";
    assert_eq!(refused_at(&located(source)), ["symbol".to_string()]);
    // A method of the name of a covered one is its overload, as the fixed
    // program refuses it.
    let (found, fixed) = beside_implicit_any("interface I { m(y: typeof f): void; m(): number }");
    assert_eq!(found, fixed);
    assert_eq!(found, ["m(): number".to_string()]);
}

#[test]
fn an_own_refusal_after_a_covered_member_keeps_the_declaration_the_errors() {
    // The build, asked past the covered call signature (its parameters'
    // implicit `any`s), stops at the first construct signature's refusal,
    // its own: the covered declaration is not searched again (INT-112,
    // I-546), as a build of no cover stops there too.
    let source = "interface I {\n  (): string;\n  (a, b): number;\n  new (): string;\n  new (s: string);\n}\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    assert_eq!(
        refused_at(&found),
        ["new (): string;".to_string()],
        "{found:#?}"
    );
    // Where the build reports none of its own, the search reports what of
    // the covered declaration it refuses for its syntax.
    let source = "interface I {\n  (a): number;\n  new (): string;\n}\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    assert_eq!(
        refused_at(&found),
        ["new (): string;".to_string()],
        "{found:#?}"
    );
}

#[test]
fn a_left_out_functions_shapes_are_taken_back() {
    // The function is left out (its result is the error's): the shape its
    // body met is no shape of the tree (I-531); the fixed program's function
    // keeps it.
    let has_shape = |source: &str| {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| !diagnostic.message.contains("internal")),
            "{diagnostics:#?}"
        );
        typed_ast.shapes.iter().any(|shape| {
            matches!(shape, Shape::Object { fields, .. }
                if fields.contains_key("q") && fields.contains_key("r"))
        })
    };
    let program =
        "function g() { const o = { q: 1, r: \"a\" }; return f(1); }\nfunction main(): void {}\n";
    assert!(!has_shape(&format!("const f = (x) => x;\n{program}")));
    assert!(has_shape(&format!(
        "const f = (x: number) => x;\n{program}"
    )));
    // A placeholder's walk too: a covered closure argument's.
    let program = "const v = [{ q: 1, r: \"a\" }].map((o) => f(o));\nfunction main(): void {}\n";
    assert!(!has_shape(&format!("const f = (x) => x;\n{program}")));
}

// ---------------------------------------------------------------------
// Beside a refused alias (`type S = symbol`)
// ---------------------------------------------------------------------

fn program(body: &str) -> String {
    format!("{body}\nfunction main(): void {{}}\n")
}

/// The refusal places of `body` beside a refused `type S = symbol` (its
/// own refusal taken out) and once it is fixed (`type S = number`), each
/// checked [`sound`].
fn places(body: &str) -> (Vec<String>, Vec<String>) {
    let source = program(&format!("type S = symbol;\n{body}"));
    let mut found = located(&source);
    sound(&source, &found);
    let alias = ("symbol".to_string(), not_lowered("the type `symbol`"));
    let Some(position) = found.iter().position(|diagnostic| *diagnostic == alias) else {
        panic!("{source}\n{found:#?}");
    };
    found.remove(position);
    let fixed = program(&format!("type S = number;\n{body}"));
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    (refused_at(&found), refused_at(&fixed_found))
}

/// Asserts that `body` beside the refused alias refuses what the fixed
/// program refuses, something.
fn rooted_as_fixed(body: &str) {
    let (found, fixed) = places(body);
    assert!(
        !fixed.is_empty(),
        "{body}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{body}");
}

const SYM: &str = "(1 as unknown as symbol)";
const CAST: &str = "(1 as unknown as S)";

/// A closure of a refusal of its own in its body.
fn closure() -> String {
    format!("() => {{ const z = [{SYM}]; return 1; }}")
}

#[test]
fn a_statement_stopped_at_a_rooted_use_is_searched_past_it() {
    // Its later siblings: another argument, an element, an operand, a
    // template's span, a later statement of the block (I-534).
    let k = "function k(a: S, g: () => number): number { return 1; }\n";
    for body in [
        format!(
            "function f(a: S, g: () => void): void {{}}\nf({CAST}, () => {{ const z = [{SYM}]; }});"
        ),
        format!("{k}const r = k({CAST}, [{SYM}].length);"),
        format!(
            "{k}const v = [k({CAST}, () => 1), k({CAST}, {})];",
            closure()
        ),
        format!("{k}const v = k({CAST}, () => 1) + [{SYM}].length;"),
        format!("const k = {CAST};\nconst w = `${{k}}${{[{SYM}].length}}`;"),
        format!("let v: S = {CAST};\nv = {CAST};\nconst z = [{SYM}];"),
        format!(
            "function g(): number {{ if ({CAST}) {{ return 1; }} const z = [{SYM}]; return 0; }}"
        ),
        format!("const t = {CAST};\nswitch (t) {{ case {CAST}: {{ const z = [{SYM}]; }} }}"),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_rooted_callee_or_receiver_hides_no_argument() {
    // A function refused for a part rooted at the alias alone is read as
    // such a use (asked once of its signature, as its calls may come
    // first); so is a variable refused so (I-534).
    for body in [
        format!(
            "function k(f: () => number, s?: S): number {{ return 1; }}\nk({});",
            closure()
        ),
        format!(
            "function k<T>(a: T, s: S, g: () => number): number {{ return 1; }}\nk(1, {CAST}, {});",
            closure()
        ),
        format!(
            "function k<T extends S>(a: T, g: () => number): number {{ return 1; }}\nk({CAST}, {});",
            closure()
        ),
        format!(
            "type CB = (x: S) => void;\nfunction k(cb: CB, g: () => number): void {{}}\nk((x) => {{}}, {});",
            closure()
        ),
        format!("const arr: S[] = [];\narr.map((x) => [x, {SYM}]);"),
        format!("const a: S[] = [];\na.forEach((x) => {{ const z = [{SYM}]; }});"),
        format!("const a: S[] = [];\nfor (const x of a) {{ const z = [{SYM}]; }}"),
        format!(
            "function k(a: S): number {{ return 1; }}\nfunction m(): number {{ return k({CAST}) + [{SYM}].length; }}"
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_function_refused_for_a_part_of_its_own_hides_its_calls_arguments() {
    // Its refusal stays once the alias is fixed (a parameter of
    // `symbol`): its calls are its error's, as in the fixed
    // program, which walks none of their arguments either. (A
    // documentation comment lowers since INT-118: its entry left the
    // table.)
    rooted_as_fixed(&format!(
        "function k(a: S, b: symbol, g: () => number): number {{ return 1; }}\nk({CAST}, {SYM}, {});",
        closure()
    ));
    // A function with properties (O-84): its calls are its refusal's, so
    // its call's closure is not walked, as in the fixed program, whose
    // refusal at `k` is covered by O-84's rule at `k.x` (PRF-013).
    let (found, fixed) = places(&format!(
        "function k(a: S, g: () => number): number {{ return 1; }}\nk.x = 1;\nk({CAST}, {});",
        closure()
    ));
    assert_eq!(found, fixed);
    assert!(fixed.is_empty(), "{fixed:#?}");
}

#[test]
fn a_body_after_a_rooted_header_part_is_walked() {
    // After a rooted parameter (its result and other defaults asked too),
    // after a rooted result (a closure's, a nested function's, an
    // immediately invoked closure's), a closure typed by a refused alias's
    // own type, and a parameter's default under a rooted annotation
    // (I-534).
    for body in [
        format!("function f(x: S): S {{ const z = [{SYM}]; return x; }}"),
        format!("function f(x: S): [S, symbol] {{ return [x, {SYM}]; }}"),
        format!("function g(x: S, y = [{SYM}]): number {{ return 1; }}"),
        format!("function f(x: S[] = [{CAST}, [{SYM}].length as unknown as S]): void {{}}"),
        format!("const g = () => {{ const z = [{SYM}]; return {CAST}; }};"),
        format!(
            "function h() {{ function g(): S {{ const z = [{SYM}]; return {CAST}; }} return 1; }}"
        ),
        format!("const v: S = (() => {{ const z = [{SYM}]; return {CAST}; }})();"),
        format!("type F = (x: S) => S;\nconst f: F = (x) => {{ const z = [{SYM}]; return x; }};"),
        format!(
            "const k: {{ a?: S }} = {{}};\nconst {{ a = (() => {{ const z = [{SYM}]; return {CAST}; }})() }} = k;"
        ),
        format!(
            "const q = [{CAST}, (() => {{ const z: number = \"a\"; const w = [{SYM}]; return 1; }})()];"
        ),
        format!("const g = () => [{CAST}, (() => {{ const z = [{SYM}]; return 1; }})()];"),
    ] {
        let (found, fixed) = places(&body);
        assert!(!fixed.is_empty(), "{body}");
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn an_expression_body_a_default_and_a_field_are_searched_past_a_rooted_use() {
    let k = "function k(a: S, g: () => number): number { return 1; }\n";
    for body in [
        format!("{k}const h = (): number => k({CAST}, {});", closure()),
        format!(
            "{k}const h = (y: number = k({CAST}, {})): number => y;",
            closure()
        ),
        format!(
            "{k}function g(y: number = k({CAST}, {})): number {{ return y; }}",
            closure()
        ),
        format!("{k}class C {{ a: number = k({CAST}, {}); }}", closure()),
        format!(
            "{k}function g(): number {{ return k({CAST}, {}); }}",
            closure()
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_declarations_build_asks_its_members_past_a_rooted_one() {
    // An interface's later members (I-534).
    for body in [
        "interface P { k: S; j: symbol }",
        "interface I { k: S; f: new () => void }",
        "interface P { a: S; b: () => symbol; c: S }",
    ] {
        rooted_as_fixed(body);
    }
}

#[test]
fn a_closures_parameter_is_of_the_type_its_context_writes() {
    // An argument's parameter of no written type is of the type the
    // resolved signature writes for it (its function type's parameter, an
    // alias, the callee of an instance), an initializer's of the
    // declaration's annotation, through an object literal's property too.
    for body in [
        format!("function g(cb: (x: S) => void): void {{}}\ng((x) => {{ const z = [{SYM}]; }});"),
        format!(
            "type CB = (x: S) => void;\nfunction k(cb: CB): void {{}}\nk((x) => {{ const z = [{SYM}]; }});"
        ),
        format!(
            "function k(cb: (x: S) => void, ...rest: number[]): void {{}}\nk((x) => {{ const z = [{SYM}]; }});"
        ),
        format!("const o: {{ m: (x: S) => void }} = {{ m: (x) => {{ const z = [{SYM}]; }} }};"),
        format!(
            "function g(o: {{ m: (x: S) => void }}): void {{}}\ng({{ m: (x) => {{ const z = [{SYM}]; }} }});"
        ),
    ] {
        rooted_as_fixed(&body);
    }
    // A parameter of no context is its own type's (refused for `symbol`
    // wherever it is): the fixed program refuses the same.
    rooted_as_fixed(&format!(
        "const o = {{ m: (x = {SYM}) => {{ const z = [{SYM}]; }} }};"
    ));
}

#[test]
fn a_use_rooted_at_a_refused_alias_alone_is_still_the_aliases() {
    // Where the fixed program refuses nothing, the alias's refusal alone.
    for body in [
        format!("function k(a: S): S {{ return a; }}\nconst v = k(k({CAST}));"),
        format!("const g = (x: S): S => x;\ng({CAST});"),
        "function f(x: S): S { return x; }".to_string(),
    ] {
        let (found, fixed) = places(&body);
        assert!(fixed.is_empty(), "{body}: {fixed:?}");
        assert!(found.is_empty(), "{body}: {found:?}");
    }
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

/// Asserts that `source` gives its diagnostics in under 20 seconds.
fn bounded(source: &str) -> Vec<(String, String)> {
    let started = Instant::now();
    let found = located(source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    found
}

#[test]
fn nested_covered_closures_are_walked_and_searched_in_bounded_time() {
    // Each walked once, each searched once (`searched_functions`), not
    // again at each level around it.
    let depth = 200;
    let mut source = String::from("const f = (x) => x;\nconst g = ");
    for _ in 0..depth {
        source.push_str("(y = f(1)) => { const o = { get v(): number { return 1; } }; return ");
    }
    source.push('1');
    for _ in 0..depth {
        source.push_str("; }");
    }
    source.push_str(";\nfunction main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(
        found
            .iter()
            .filter(|(_, message)| *message == not_lowered("a `GetAccessor`"))
            .count(),
        depth
    );
}

#[test]
fn a_search_past_many_rooted_uses_is_bounded() {
    // Wide: one statement of many rooted arguments and a closure; deep: a
    // chain of calls around a rooted use, each walked once.
    let mut source = String::from(
        "type S = symbol;\nfunction k(...a: unknown[]): number { return 1; }\nconst r = k(",
    );
    for _ in 0..20_000 {
        let _ = write!(source, "{CAST}, ");
    }
    let _ = write!(source, "{});\nfunction main(): void {{}}\n", closure());
    let found = bounded(&source);
    assert!(
        found.iter().any(|(at, _)| at == &format!("[{SYM}]")),
        "{:?}",
        found.last()
    );
    // (Of the calls, the fixed program lowers each callee's first argument
    // and stops there: one array is refused, the innermost call's.)
    let depth = 300;
    let mut source = String::from(
        "type S = symbol;\nfunction g(a: unknown, b: unknown): number { return 1; }\nconst r = ",
    );
    for _ in 0..depth {
        source.push_str("g(");
    }
    source.push_str(CAST);
    for _ in 0..depth {
        let _ = write!(source, ", [{SYM}].length)");
    }
    source.push_str(";\nfunction main(): void {}\n");
    let arrays = |source: &str| {
        let found = bounded(source);
        let at = format!("[{SYM}]");
        found.iter().filter(|(place, _)| *place == at).count()
    };
    assert_eq!(arrays(&source), 1);
    assert_eq!(arrays(&source.replacen("symbol", "number", 1)), 1);
}

#[test]
fn many_members_past_stopped_ones_and_nested_contexts_are_bounded() {
    // An interface of many rooted members, each asked once; closures in
    // nested object literals, each parameter's context found once up the
    // literals.
    let mut source = String::from("type S = symbol;\ninterface P {\n");
    for index in 0..5_000 {
        let _ = writeln!(source, "  k{index}: S;");
    }
    source.push_str("  j: symbol;\n}\nfunction main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(refused_at(&found).len(), 2, "{:?}", found.last());
    let depth = 300;
    let mut source = String::from("type S = symbol;\nconst o: any = ");
    for _ in 0..depth {
        source.push_str("{ m: (x) => 1, n: ");
    }
    source.push('1');
    for _ in 0..depth {
        source.push_str(" }");
    }
    source.push_str(";\nfunction main(): void {}\n");
    let _ = bounded(&source);
}

// ---------------------------------------------------------------------
// Review round 1 (D-631)
// ---------------------------------------------------------------------

/// Asserts that `source` fails at the type limit, no placeholder taking
/// the limit's place.
fn fails_at_the_type_limit(source: &str) {
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|(_, message)| message.contains("exceeds the compiler limit")),
        "{:?}",
        found.iter().map(|(_, message)| message).collect::<Vec<_>>()
    );
}

#[test]
fn a_limit_in_a_body_walked_past_its_header_fails_the_program() {
    // The walk of a body past a covered or rooted header part passes an
    // internal failure or a limit on: a closure's, a top-level function's,
    // an object literal's method's. (The literal's `length` is read: held
    // at a declared type, a type nested past 100 levels is the checker's
    // error, row `relation-depth`, whose cover the walk does not enter.)
    let nested = format!("{}1{}.length", "[".repeat(1_100), "]".repeat(1_100));
    for header in [
        "const g = (y = f(1)) => {BODY};",
        "const g = (y: S) => {BODY};",
        "function g(y = f(1)) {BODY}",
        "function g(y: S) {BODY}",
        "const o = { m(y = f(1)) {BODY} };",
    ] {
        let program = header.replace("BODY", &format!(" const a = {nested}; return 1; "));
        fails_at_the_type_limit(&format!(
            "type S = symbol;\nconst f = (x) => x;\n{program}\nfunction main(): void {{}}\n"
        ));
    }
}

#[test]
fn nested_closures_before_a_rooted_use_are_walked_once() {
    // Each closure, walked whole before the rooted argument its call stops
    // at, is not walked again by the search past that argument, at each
    // level (`walked_bodies`).
    let depth = 200;
    let mut source = String::from(
        "type S = symbol;\nfunction k(...a: unknown[]): number { return 1; }\nconst r = ",
    );
    for _ in 0..depth {
        source.push_str("k(() => { ");
        for index in 0..40 {
            let _ = write!(source, "const z{index} = [0, 0, 0].map((q) => q + 1); ");
        }
        source.push_str("return ");
    }
    source.push('1');
    for _ in 0..depth {
        let _ = write!(source, "; }}, {CAST})");
    }
    source.push_str(";\nfunction main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(
        refused_at(&found),
        ["symbol".to_string()],
        "{:?}",
        found.last()
    );
}

#[test]
fn a_later_member_of_a_stopped_ones_name_or_type_is_its() {
    // An accessor's other half, a member typed by an indexed access of a
    // covered one: no refusal of their own; a member of its own after them
    // is still asked, as in the fixed program.
    for program in [
        "class C { get a() { return f(1); } set a(v) {} }",
        "class C { a = f(1); b: C[\"a\"] = 1; }",
        "class C { a = f(1); b: this[\"a\"] = 1; }",
    ] {
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        sound(&source, &found);
        assert!(refused_at(&found).is_empty(), "{program}: {found:#?}");
    }
    // Overloads an error types are refused for their syntax, at the first,
    // as the fixed program (each annotated) refuses them (I-541).
    for (program, fixed) in [
        (
            "class C { private foo(x: number); private foo(x: string); private foo(x: any) { } }",
            "class C { private foo(x: number): void; private foo(x: string): void; private foo(x: any): void { } }",
        ),
        (
            "class C { m(a): void; m(): void; m(a?: unknown): void {} }",
            "class C { m(a: number): void; m(): void; m(a?: unknown): void {} }",
        ),
    ] {
        let source = format!("{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        sound(&source, &found);
        let fixed = located(&format!("{fixed}\nfunction main(): void {{}}\n"));
        // (Beside the refusals, the implementation's written `any` is row
        // `any-ban`'s STC0065 in both programs, PRF-015: no part of what is
        // asked here.)
        assert!(
            fixed.iter().all(|(text, message)| is_refusal(message)
                || (text == "any"
                    && message == "The type 'any' is excluded from this language profile.")),
            "{fixed:#?}"
        );
        let first = |found: &[(String, String)]| {
            refused_at(found)
                .iter()
                .map(|place| {
                    place
                        .split(';')
                        .next()
                        .unwrap_or_default()
                        .split('(')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(first(&found), first(&fixed), "{program}: {found:#?}");
        assert_eq!(refused_at(&found).len(), 1, "{program}: {found:#?}");
    }
    for program in [
        "class C { get a() { return f(1); } set a(v) {} b: symbol = 1 as unknown as symbol; }",
        "interface I { k: typeof f; k2: I[\"k\"]; j: symbol }",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn an_interface_asks_its_call_and_index_signatures_past_a_stopped_member() {
    for program in [
        "interface I { (a: typeof f): string; (): number; }",
        "interface I { k: typeof f; [n: number]: symbol }",
    ] {
        covered_as_fixed(program);
    }
    for body in [
        "interface I { (a: S): string; (): number; }",
        "interface I { k: S; readonly [n: number]: symbol }",
    ] {
        rooted_as_fixed(body);
    }
}

#[test]
fn a_read_of_a_set_aside_parameter_or_a_stopped_function_is_searched_past() {
    // Its statement is searched past the read, as the fixed program walks
    // what is beside it.
    for program in [
        format!("function g(y = f(1)) {{ return y + [{SYM}].length; }}"),
        format!(
            "function h(): number {{ function g(y = f(1)): number {{ return 1; }} const n = g() + [{SYM}].length; return n; }}"
        ),
    ] {
        covered_as_fixed(&program);
    }
    for body in [
        format!("function g(x: S[]) {{ const n = x.length + [{SYM}].length; return n; }}"),
        format!("const g = (x: S[]) => {{ const n = x.length + [{SYM}].length; return n; }};"),
        format!(
            "function h(): number {{ function g(): S {{ return {CAST}; }} const n = String(g()).length + [{SYM}].length; return n; }}"
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_declarator_beside_the_rooted_one_keeps_its_own_refusal() {
    // A declarator refused for its own (or never walked) is no rooted
    // declaration: a read of it stops its statement, as in the fixed
    // program.
    rooted_as_fixed(&format!(
        "const v = {CAST}, w = [{SYM}];\nconst u = w.length + [2 as unknown as symbol].length;"
    ));
    // The rooted one's read is searched past.
    rooted_as_fixed(&format!(
        "const v = {CAST}, w = 1;\nconst u = [v, 2 as unknown as symbol];"
    ));
}

#[test]
fn a_closures_parameter_is_of_its_contexts_type_through_more_contexts() {
    // A generic call's other arguments (by name, of a bound, a parameter
    // after the closure), an assignment's target, a returned value, an
    // array literal's element, a conditional's branch, a closure's
    // expression body.
    for body in [
        format!(
            "function k<T>(a: T, cb: (x: T) => void): void {{}}\nk({CAST}, (x) => {{ const z = [{SYM}]; }});"
        ),
        format!(
            "function k<T>(cb: (x: T) => void, t: T): void {{}}\nk((x) => {{ const z = [{SYM}]; }}, {CAST});"
        ),
        format!(
            "function g<T extends S>(a: T, cb: (t: T) => void): void {{}}\ng({CAST}, (t) => {{ const z = [t, {SYM}]; }});"
        ),
        format!("let h: (x: S) => void;\nh = (x) => {{ const z = [{SYM}]; }};"),
        format!(
            "type CB = (x: S) => void;\nlet h: CB = () => {{}};\nh = (x) => {{ const z = [{SYM}]; }};"
        ),
        format!("function g(): (x: S) => void {{ return (x) => {{ const z = [{SYM}]; }}; }}"),
        format!("const a: ((x: S) => void)[] = [(x) => {{ const z = [{SYM}]; }}];"),
        format!(
            "const c = true;\nconst h: (x: S) => void = c ? (x) => {{ const z = [{SYM}]; }} : (x) => {{}};"
        ),
    ] {
        rooted_as_fixed(&body);
    }
    let (found, fixed) = places("type F = (x: S) => F;\nconst g: F = (x) => (y) => (z) => g;");
    assert!(fixed.is_empty(), "{fixed:?}");
    assert!(found.is_empty(), "{found:?}");
}

// ---------------------------------------------------------------------
// Review round 2 (D-632)
// ---------------------------------------------------------------------

#[test]
fn a_member_holding_a_stopped_ones_type_beside_its_own_is_asked() {
    // Only a member whose whole type is a stopped one's is that one's; the
    // static and the instance side are apart; an indexed access of another
    // declaration is no stopped member's.
    for program in [
        "class C { a = f(1); b: C[\"a\"] | symbol = 1 as unknown as symbol; }",
        "interface I { k: typeof f; j: I[\"k\"] | symbol }",
        "class C { static a = f(1); a: symbol = 1 as unknown as symbol; }",
        "class C { a = f(1); static a: symbol = 1 as unknown as symbol; }",
        "class D { a: symbol = 1 as unknown as symbol; }\nclass C { a = f(1); b: D[\"a\"] = 1 as unknown as symbol; }",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn a_methods_covered_this_parameter_stops_its_header_at_once() {
    // As a function's: the result is not asked (the fixed program refuses
    // the `this` parameter, O-60, before it).
    let source = "class C { m(this: Nope, y: number): symbol { return 1 as unknown as symbol; } }\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    assert!(refused_at(&found).is_empty(), "{found:#?}");
}

#[test]
fn rooted_closures_and_declarators_with_refusals_of_their_own() {
    // A closure a rooted part stopped, whose body reports a refusal of its
    // own, is a rooted use still (its call's other arguments, its reads, are
    // searched past); a declarator the search past its rooted use reports a
    // refusal of its own in is no rooted declaration (its read stops its
    // statement, as in the fixed program).
    let m = "function m(a: number, b: number): number { return 1; }\n";
    for body in [
        format!(
            "function k(a: unknown, b: unknown): number {{ return 1; }}\nconst r = k((x: S) => {{ const z = [{SYM}]; return 1; }}, () => {{ const w = [2 as unknown as symbol]; return 2; }});"
        ),
        format!(
            "{m}const g = (p: S) => {{ const z = [{SYM}]; return 1; }};\nconst w = m(g({CAST}), [2 as unknown as symbol].length);"
        ),
        format!(
            "{m}const q = [{CAST}].length + [{SYM}].length;\nconst w = m(q, [2 as unknown as symbol].length);"
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_rest_parameters_and_a_literal_methods_contexts() {
    // A rest parameter's written array's element; an object literal's
    // method's parameter, of the literal's context.
    for body in [
        "function take(...cbs: ((s: S) => void)[]): void {}\ntake((s) => {});",
        "function k(...a: ((x: S) => void)[]): number { return 1; }\nconst r = k((x) => { x; });",
    ] {
        let (found, fixed) = places(body);
        assert!(fixed.is_empty(), "{body}: {fixed:?}");
        assert!(found.is_empty(), "{body}: {found:?}");
    }
    rooted_as_fixed(&format!(
        "const o: {{ m(s: S): number }} = {{ m(s) {{ const a = [{SYM}]; return 1; }} }};"
    ));
}

#[test]
fn many_callbacks_and_stopped_members_are_bounded() {
    // Callbacks of a rest parameter, of a generic one (each closure's
    // sources charged to the walks' budget); an interface of many stopped
    // members and many after them.
    for head in [
        "function k(...a: ((x: S) => void)[]): number { return 1; }\nconst r = k(",
        "function k<T>(...a: ((x: T) => T)[]): number { return 1; }\nconst r = k<S>(",
    ] {
        let mut source = format!("type S = symbol;\n{head}");
        for _ in 0..3_000 {
            source.push_str("(x) => x, ");
        }
        source.push_str(");\nfunction main(): void {}\n");
        let _ = bounded(&source);
    }
    let mut source = String::from("type S = symbol;\ninterface P {\n");
    for index in 0..10_000 {
        let _ = writeln!(source, "  k{index}: S;");
    }
    for index in 0..10_000 {
        let _ = writeln!(source, "  n{index}: number;");
    }
    source.push_str("}\nfunction main(): void {}\n");
    let _ = bounded(&source);
}

// ---------------------------------------------------------------------
// Review round 3 (D-633)
// ---------------------------------------------------------------------

#[test]
fn a_methods_covered_this_parameter_asks_no_later_parameter() {
    // The parameters after it are not asked (`class_parameters`): the
    // fixed program's error is the `this` parameter's alone (O-60).
    let source =
        "class C { m(this: Nope, y: symbol): number { return 1; } }\nfunction main(): void {}\n";
    let found = located(source);
    sound(source, &found);
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    let fixed = "class C { m(this: { a: 1 }, y: symbol): number { return 1; } }\nfunction main(): void {}\n";
    assert_eq!(
        located(fixed),
        [(
            "this: { a: 1 }".to_string(),
            common::THIS_PARAMETER.to_string()
        )]
    );
}

#[test]
fn a_method_or_signature_of_a_stopped_members_result_is_asked() {
    // Its parameters are its own: only a property or a getter whose whole
    // type is the stopped member's is that member's.
    for program in [
        "interface I { k: typeof f; m(z: symbol): I[\"k\"]; }",
        "class C { a = f(1); m(z: symbol): C[\"a\"] { return f(1); } }",
        // A type literal (an interface of a call signature and a field is
        // O-46's error, PRF-013; a type literal's is I-753).
        "type I = { k: typeof f; (z: symbol): I[\"k\"]; };",
    ] {
        covered_as_fixed(program);
    }
}

#[test]
fn units_searched_past_a_rooted_use_pass_it_on() {
    // An expression body of a prologue (a default, a pattern) is searched
    // past; an expression body searched past is a rooted use for the
    // statement around it, which is searched past it too.
    let k2 = "function k2(a: S, g: () => number): number { return 1; }\n";
    let k = "function k(a: unknown, b?: unknown): number { return 1; }\n";
    for body in [
        format!(
            "{k2}const h = (y = 1): number => k2({CAST}, {});",
            closure()
        ),
        format!(
            "{k2}const h = ({{ y }}: {{ y: number }}): number => k2({CAST}, {});",
            closure()
        ),
        format!("{k}const r = k(() => k({CAST}), [{SYM}]);"),
        format!("{k}function g(): number {{ return k(() => k({CAST}), [{SYM}]); }}"),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_plain_stop_after_a_rooted_use_is_the_statements() {
    // A read of a declaration refused for its own refusal elsewhere, after
    // a rooted use a branch's walk met: the statement stops there, as in
    // the fixed program, and its declarations are no rooted ones.
    let k = "function k(a: unknown, b?: unknown): number { return 1; }\n";
    for body in [
        format!(
            "{k}const bad = [{SYM}];\nconst r = true ? k({CAST}) : bad.length;\nconst t = k(r, [2 as unknown as symbol]);"
        ),
        format!(
            "{k}function g(): number {{ const bad = [{SYM}]; const r = true ? k({CAST}) : bad.length; return k(r, [2 as unknown as symbol]); }}"
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_closures_parameter_of_a_default_a_literal_method_or_a_returned_closure() {
    // A parameter's default (of the parameter's annotation), a returned
    // closure of an object literal's method or of a closure (of its written
    // result, or its own context), a rest of `Array<…>`, a conditional's
    // either branch, an object literal's property beside a rooted use.
    for body in [
        format!("function g(cb: (x: S) => void = (x) => {{ const z = [{SYM}]; }}): void {{}}"),
        format!(
            "const o: {{ m(): (x: S) => void }} = {{ m() {{ return (x) => {{ const z = [{SYM}]; }}; }} }};"
        ),
        format!("const g = (): ((x: S) => void) => (x) => {{ const z = [{SYM}]; }};"),
        format!(
            "const h: () => (x: S) => void = () => {{ return (x) => {{ const z = [{SYM}]; }}; }};"
        ),
        format!(
            "function take(...cbs: Array<(s: S) => void>): void {{}}\ntake((s) => {{ const z = [{SYM}]; }});"
        ),
        format!(
            "const c = true;\nconst h: (x: S) => void = c ? (x) => {{}} : (x) => {{ const z = [{SYM}]; }};"
        ),
        format!(
            "const o: {{ m: (x: S) => void }} = {{ m: (x) => {{ const z = [{SYM}]; }} }};\nconst q = [o, {CAST}];"
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_stopped_function_expressions_own_name_is_read_past() {
    // Its name, refused with its stop, is read in its body as a use the
    // fixed program lowers: the statement is searched past it.
    for program in [
        format!("const g = function h(y = f(1)) {{ const a = [h, {SYM}]; return 1; }};"),
        format!(
            "const g = function h(y = f(1)) {{ const n = h.length + [{SYM}].length; return n; }};"
        ),
    ] {
        covered_as_fixed(&program);
    }
}

#[test]
fn a_generic_closure_of_contextual_type_parameters_stops_as_at_the_base() {
    // Its own type parameters are its context's, of no names it declares:
    // named by the context's names, its body is walked past its stopped
    // own type (I-540, INT-112), as the fixed program refuses the body's
    // refusal.
    let (found, fixed) = places(&format!(
        "const g: <T>(y: T, s: S) => T = (y, s) => {{ const z = [{SYM}]; return y; }};"
    ));
    assert_eq!(found, fixed);
    assert_eq!(fixed, [format!("[{SYM}]")]);
}

// ---------------------------------------------------------------------
// Review round 4 (D-634)
// ---------------------------------------------------------------------

#[test]
fn nested_closures_under_a_rooted_declarations_value_are_walked_once() {
    // Expression-bodied closures and an immediately invoked chain stopped
    // at a rooted use, under a declaration refused at its annotation: a
    // closure whose walk stopped on the way is searched for its syntax,
    // not walked again at each level.
    for (open, close) in [("k(() => ", ")"), ("(() => ", ")()")] {
        let mut source =
            String::from("type S = symbol;\nfunction k(...a: unknown[]): number { return 1; }\n");
        for statement in 0..40 {
            let _ = write!(source, "const v{statement}: S = ");
            for _ in 0..300 {
                source.push_str(open);
            }
            let _ = write!(source, "k({CAST}, [{SYM}])");
            for _ in 0..300 {
                source.push_str(close);
            }
            source.push_str(" as unknown as S;\n");
        }
        source.push_str("function main(): void {}\n");
        let started = Instant::now();
        let _ = located(&source);
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }
}
