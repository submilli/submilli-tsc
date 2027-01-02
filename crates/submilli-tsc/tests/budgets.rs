//! What ends a program that would take the compiler too far (HRD-002).

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::runtime_groups;
use submilli_front_end::compiler_error::{CompileError, CompilerFailure};
use submilli_front_end::{ModulePath, PackageDeclaration, ScriptRequest, Sources};
use submilli_tsc::budget::limits::MAX_CHECK_DEPTH;
use submilli_tsc::budget::{Bound, Counter, Limits};
use submilli_tsc::diagnostic::Diagnostic;
use submilli_tsc::oracle::check_submilli_within;
use submilli_tsc::typechecker::infer::infer_package_checked;
use submilli_tsc::{Feature, Features, SyntaxTree};

/// Each a line `//// <codes>: <what failed in the compiler>` and its program,
/// as those of `fuzzed_programs.rs`.
const ONCE_INTERNAL_FAILURES: &str = r#"
//// STC0065 STC0025: an alias that applies itself to a doubled tuple (I-2607)
type B<T extends any[]> = { a: B<[...T, ...T]> };
//// STC0065 STC0025: an alias of a member or null that applies itself to a doubled tuple (I-2607)
type B<T extends any[]> = { a: B<[...T, ...T]> | null }; function f(b: B<[1]>): void { b.a; }
//// STC0082 STC0025: a guard of a library class's constructor type (I-2608)
function isB(b: unknown): b is typeof Map { return true; }
//// STC0082 STC0025: a guard of a script class's constructor type (I-2608)
class A { x = 1; } function isB(b: unknown): b is typeof A { return true; }
//// ok: a method that returns a member of an enum of its body (I-2609)
const o = { m(n: unknown) { enum E { X } return E.X; } };
//// ok: a method that returns an array of an enum of its body (I-2609)
const o = { m(n: unknown) { enum E { X } return [E.X]; } };
//// STC0025: a method that returns an interface of its body (I-2609)
const o = { m(n: unknown) { interface I { a: symbol } return null as unknown as I; } };
//// STC0065 STC0025: a method that returns an alias of its body beside an error of its header (I-2609)
const o = { m(n: any) { type I = { a: symbol }; return null! as I; } };
//// ok: an override with no stated result beside a pattern with a hole and a default (I-985)
class D { q() { return 1; } }
class B2 extends D { override q() { return super.q(); } }
function f(o: number[]): string { const [, v = 3] = o; return v ? "t" : "f"; }
function main(): string { return f([1]); }
//// ok: a nested pattern with a hole and a default (I-985)
function f(b: number): string { try { const [{ p: z0 }, [w0, , v0 = "v"]] = [{ p: String(b) }, [String(b), "h"]]; return z0 + w0 + v0; } catch { return ""; } }
//// TS2322 TS1108: a method that returns the call of one with two results (I-2094)
class K { x = 1; }
class M { run(): K { return this.make(); } make() { if ("a".length > 0) { return new K(); } return { x: 2 }; } }
return 1;
//// TS2322 TS1108 TS7027: a variable of an enum given a number before statements that never run (I-2094)
enum E { A, B } let n = 1; const e: E = n; return 1; n + 1;
//// TS2304 TS2349 TS18048 TS2532 TS2538 STC0025: a write to an element keyed by a top-level `this.a` beside syntax errors (I-2315)
T>{constructor(){}}
let l;[]
if(l){((l)(`${function(){l++}}`))}{}(m)[this.a]="x"
[(()=>{})]=Map
while(l++){}
//// TS2345: spreads of an empty tuple in a call around another (I-2789)
function num(x: number): number { return x; } function id<T>(x: T): T { return x; }
function f(...r: [] | [number]): number { return r.length; }
const { s, t = id(num(f(...s, ...s))) } = { s: [] as [] };
//// TS7022 TS2556 TS2339: a tagged template over a spread of a parameter of no type (I-2789)
function num(x: number): number { return x; }
class W { constructor([s, u = s, t = num(1, ...s).f`a`] = [1]) {} }
//// ok: a spread over a conditional (I-3601)
function g(w: boolean): void { const l: { v: string }[] = []; l.push(...(w ? [{ v: "a" }] : [])); }
//// ok: a spread over an assignment (I-3601)
function f(...p: { v: string }[]): number { return p.length; }
function g(): number { let q: { v: string }[]; return f(...(q = [{ v: "a" }])); }
//// ok: an array of literals in a variable of no written type, spread (I-3689)
function f(...p: { a: number }[]): number { return p.length; }
function g(): number { let r; r = [{ a: 1 }]; return f(...r); }
//// CheckDepth: an enum member that indexes an array by itself (I-2311)
const g = [1]; enum E { A = g[E.A] }
//// CheckDepth: a default of a pattern over an evolving variable's own value (I-2314)
let l; [{ l } = 1] = l;
//// CheckDepth: a default of an array's pattern over an evolving variable's own value (I-2314)
let l; [[l] = 1] = l;
//// CheckDepth: a default of an object's pattern over an evolving variable's own value (I-2314)
let l; ({ a: { l } = 1 } = l);
"#;

/// The runtime's declarations, which every script here is checked against.
struct Runtime {
    groups: [Vec<PackageDeclaration>; 3],
}

impl Runtime {
    fn new() -> Self {
        Self {
            groups: runtime_groups(),
        }
    }

    /// What the whole check and lowering of `source` gives with `limits`.
    fn check(&self, limits: Limits, source: &str) -> Result<Vec<Diagnostic>, CompileError> {
        let [prelude, host, stdlib] = self.groups.each_ref().map(|group| group.iter().collect());
        let (prelude, host): (Vec<_>, Vec<_>) = (prelude, host);
        let stdlib: Vec<&PackageDeclaration> = stdlib;
        let request = ScriptRequest {
            stdlib: &stdlib,
            ..ScriptRequest::new(&prelude, &host)
        };
        check_submilli_within(limits, Features::ALL, source, &request)
    }

    /// The least allowance of `counter` that the compile of `source` ends within,
    /// before what its text adds.
    fn least(&self, counter: Counter, source: &str) -> u64 {
        let (mut stopped, mut passed) = (0, Limits::default().counter(counter));
        while passed - stopped > 1 {
            let middle = stopped.midpoint(passed);
            let limits = Limits::default().with_counter(counter, middle);
            if self.check(limits, source).is_ok() {
                passed = middle;
            } else {
                stopped = middle;
            }
        }
        passed
    }

    /// The codes of `source`'s errors, each once, in order (but of its syntax
    /// errors, which the parse gives); `ok` for none, the bound of a program
    /// that nests too deep to check, and the failure of a compile that fails
    /// otherwise.
    fn outcome(&self, source: &str) -> String {
        match self.check(Limits::default(), source) {
            Ok(diagnostics) => {
                let mut codes: Vec<String> = Vec::new();
                for diagnostic in &diagnostics {
                    let code = diagnostic.code.to_string();
                    if !codes.contains(&code) {
                        codes.push(code);
                    }
                }
                if codes.is_empty() {
                    "ok".to_string()
                } else {
                    codes.join(" ")
                }
            }
            Err(CompileError {
                fatal: Some(CompilerFailure::Limit { message, .. }),
                ..
            }) if message == Bound::CheckDepth.message(MAX_CHECK_DEPTH) => "CheckDepth".to_string(),
            Err(failure) => format!("{failure:?}"),
        }
    }
}

#[test]
fn programs_that_were_internal_failures_have_their_errors_or_their_tree() {
    let runtime = Runtime::new();
    let mut wrong = Vec::new();
    for case in ONCE_INTERNAL_FAILURES.split("//// ").skip(1) {
        let (head, source) = case.split_once('\n').unwrap();
        let (wanted, _) = head.split_once(": ").unwrap();
        let found = runtime.outcome(source);
        if found != wanted {
            wrong.push(format!("{head}\n  {found}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A chain of `links` locals, each typed by a stored read that the check before
/// its own types (`lowering_retyped_reads.rs`).
fn chain_of_checks(links: usize) -> String {
    let mut source = String::from(
        "let G: number | undefined = 1;\nconst xs: number[] = [];\nfunction id<T>(x: T): T { return x; }\nG = xs[5];\nlet v0 = id(G); v0 = xs[5];\n",
    );
    for link in 1..links {
        writeln!(source, "let v{link} = id(v{}); v{link} = xs[5];", link - 1).unwrap();
    }
    writeln!(source, "let last; last = v{};", links - 1).unwrap();
    source
}

/// Where each check takes nearly all that one may, a program has four, and the last
/// refuses the read that it finds (I-1674).
#[test]
fn a_chain_of_checks_ends_within_the_programs_work() {
    let runtime = Runtime::new();
    for (links, wanted) in [(2, None), (3, Some("`v2`"))] {
        let source = chain_of_checks(links);
        let least = runtime.least(Counter::ProgramWork, &source);
        let limits = Limits::default().with_counter(Counter::ProgramWork, least);
        let found = runtime.check(limits, &source).unwrap();
        let named: Vec<bool> = found
            .iter()
            .map(|error| error.message.contains(wanted.unwrap_or("nothing")))
            .collect();
        assert_eq!(
            named,
            vec![true; usize::from(wanted.is_some())],
            "{found:#?}"
        );
    }
}

/// A program ends within the least allowance that it takes, and one less is its
/// limit, with the errors found before beside it; one that the lowering meets is
/// located where it is.
#[test]
fn a_programs_work_and_memory_end_at_their_allowance() {
    let runtime = Runtime::new();
    let mut source = String::from("const wrong: number = \"a\";\n");
    for i in 0..200 {
        writeln!(
            source,
            "const v{i} = {{ a: {i}, b: [{i}] }}; v{i}.b.push(v{i}.a);"
        )
        .unwrap();
    }
    for counter in [Counter::ProgramWork, Counter::ProgramMemory] {
        let least = runtime.least(counter, &source);
        let empty = runtime.least(counter, "");
        assert!(least > empty, "{counter:?}");
        let within = |max| runtime.check(Limits::default().with_counter(counter, max), &source);
        let found = within(least).unwrap();
        let codes: Vec<String> = found.iter().map(|error| error.code.to_string()).collect();
        assert_eq!(codes, ["TS2322"], "{counter:?}");
        // (The lowering is the last that takes much of either.)
        for (max, is_located) in [(least - 1, false), (least - (least - empty) / 5, true)] {
            let failure = within(max).unwrap_err();
            let Some(CompilerFailure::Limit { message, span, .. }) = &failure.fatal else {
                panic!("{failure:?}");
            };
            let before =
                |message: &str| message.split_once(" of ").map(|(said, _)| said.to_owned());
            assert_eq!(before(message), before(&counter.message(1)));
            assert!(span.is_some() || !is_located, "{failure:?}");
            assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
        }
    }
}

/// The failure of the package `name` of `modules` (path, text), the first its
/// root.
fn failure_of_package(name: &str, modules: &[(String, String)]) -> Option<CompilerFailure> {
    let mut sources = Sources::new();
    let parsed: Vec<_> = modules
        .iter()
        .map(|(path, text)| {
            let file = sources.add(path.as_str(), text.as_str()).unwrap();
            let (tree, diagnostics) = SyntaxTree::parse(text, file).unwrap();
            assert_eq!(diagnostics, [], "{path}");
            (ModulePath::from(path.as_str()), file, tree)
        })
        .collect();
    let packages = common::runtime()
        .into_iter()
        .map(|declaration| (declaration.package_name.clone(), declaration))
        .collect();
    infer_package_checked(
        name,
        ModulePath::from(modules[0].0.as_str()),
        parsed
            .iter()
            .map(|(path, file, tree)| (path.clone(), *file, tree))
            .collect(),
        &sources,
        packages,
        BTreeMap::new(),
    )
    .err()
    .and_then(|failure| failure.fatal)
}

fn is_out_of_memory(failure: Option<&CompilerFailure>) -> bool {
    matches!(failure, Some(CompilerFailure::Limit { message, .. })
        if message.starts_with("the types and the typed tree of the program take more than"))
}

/// A module's surface holds what its stars export, so a chain of them holds each
/// interface at each module, with the members of its bases (I-620): the copies
/// are memory of the program's.
#[test]
fn a_chain_of_modules_that_export_each_others_interfaces_ends_at_its_memory() {
    let chain = |length: usize| -> Vec<(String, String)> {
        (0..length)
            .map(|index| {
                let next = index + 1;
                let text = if next < length {
                    format!(
                        "export * from \"./m{next}\";\nimport type {{ I{next} }} from \"./m{next}\";\nexport interface I{index} extends I{next} {{ p{index}: number }}\n"
                    )
                } else {
                    format!("export interface I{index} {{ p{index}: number }}\n")
                };
                (format!("m{index}"), text)
            })
            .collect()
    };
    assert_eq!(failure_of_package("@acme/app", &chain(60)), None);
    let failure = failure_of_package("@acme/app", &chain(400));
    assert!(is_out_of_memory(failure.as_ref()), "{failure:?}");
}

/// Each name of a package's tree holds the package's, which a caller may give at
/// any length (I-100), and each error of an import the module's (I-091).
#[test]
fn the_copies_of_a_long_name_are_memory_of_the_programs() {
    let functions = |count: usize| {
        let mut text = String::new();
        for index in 0..count {
            writeln!(text, "export function f{index}(): void {{}}\nf{index}();").unwrap();
        }
        [("index".to_string(), text)]
    };
    let long = "n".repeat(200_000);
    assert_eq!(failure_of_package(&long, &functions(20)), None);
    let failure = failure_of_package(&long, &functions(4_000));
    assert!(is_out_of_memory(failure.as_ref()), "{failure:?}");
    assert_eq!(failure_of_package("@acme/app", &functions(4_000)), None);

    let imports = |count: usize| {
        let package = format!("@acme/{}", "x".repeat(400_000));
        let mut source = String::from("import {");
        for index in 0..count {
            write!(source, " default as d{index},").unwrap();
        }
        write!(source, " }} from \"{package}\";").unwrap();
        let [prelude, mut host, _] = runtime_groups();
        host.push(PackageDeclaration::with_package(package));
        let prelude: Vec<_> = prelude.iter().collect();
        let host: Vec<_> = host.iter().collect();
        let request = ScriptRequest::new(&prelude, &host);
        check_submilli_within(Limits::default(), Features::ALL, &source, &request)
    };
    assert_eq!(imports(10).unwrap().len(), 10);
    let failure = imports(4_000).unwrap_err();
    assert!(is_out_of_memory(failure.fatal.as_ref()));
}

/// An intersection of unions is that of their members but `undefined`: where the
/// program is out of work, which filters no member, it ends there too (a stack
/// overflow before, as the same intersection was asked for again).
#[test]
fn an_intersection_stopped_as_it_filters_its_members_ends() {
    let runtime = Runtime::new();
    let source = "interface Component<P> { props: Readonly<P> & Readonly<{ children?: {} }>; }
interface Props { children?: (items: { x: number }) => void }
declare function f<T extends Props>(i: Component<T>): void;
f({ props: { children: (({ x }) => { }) } });";
    for counter in [Counter::ProgramWork, Counter::ProgramMemory] {
        let first = runtime.least(counter, "");
        let last = runtime.least(counter, source);
        for stop in 0..150 {
            let max = first + (last - first) * stop / 150;
            let limits = Limits::default().with_counter(counter, max);
            if let Err(failure) = runtime.check(limits, source) {
                assert!(matches!(failure.fatal, Some(CompilerFailure::Limit { .. })));
            }
        }
    }
}

/// The body of an object's accessor declares types as a method's does: a getter
/// that gives back an enum of its own is no internal failure, whether the syntax
/// gate rejects the accessor or not.
#[test]
fn an_accessor_of_an_object_may_give_back_what_its_body_declares() {
    let [prelude, host, _] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let request = ScriptRequest::new(&prelude, &host);
    for (declared, value) in [
        ("enum E { X = 3 }", "E.X"),
        ("interface E { x: 3 } const e: E = { x: 3 };", "e"),
    ] {
        let source = format!(
            "const o = {{ get g() {{ {declared} return {value}; }}, set h(v: number) {{ {declared} const held = {value}; }} }};"
        );
        let check = |features| {
            check_submilli_within(Limits::default(), features, &source, &request)
                .unwrap()
                .iter()
                .map(|error| error.code.to_string())
                .collect::<Vec<_>>()
        };
        let off = Features::ALL.without(Feature::ObjectAccessors);
        assert_eq!(check(off), ["STC0049", "STC0049"], "{declared}");
        // (The lowering refuses the object for its accessors: EXT-001.)
        assert_eq!(check(Features::ALL), ["STC0025"], "{declared}");
    }
}

/// `text`, `count` times, each with its number in the place of each `#`.
fn numbered(text: &str, count: usize) -> String {
    (0..count)
        .map(|index| text.replace('#', &index.to_string()))
        .collect()
}

/// A program that repeats what it makes or reads, and one as long that does not:
/// what it repeats, the counter that it meets with its allowance, and both.
type Repeating = (&'static str, (Counter, u64), String, String);

const WORK: (Counter, u64) = (Counter::ProgramWork, 1 << 23);
const MEMORY: (Counter, u64) = (Counter::ProgramMemory, 1 << 24);

/// The programs whose checks repeat.
fn repeating_checks() -> Vec<Repeating> {
    let doubled = |link: &str| {
        (1..24).fold(String::new(), |mut source, index| {
            source.push_str(
                &link
                    .replace('@', &(index - 1).to_string())
                    .replace('#', &index.to_string()),
            );
            source
        })
    };
    let long = "a".repeat(20_000);
    let misspelled = |name: &str| format!("const {long}b = 1;\n{name};\n");
    let names = |used: &str| {
        let name = "abcdefghijklmnopqrstuvwxyz";
        numbered(&format!("const {name}# = 1;\n"), 400) + &numbered(&format!("{used}#;\n"), 400)
    };
    vec![
        (
            "the text of a constant of an enum",
            MEMORY,
            format!(
                "enum E {{ A0 = \"abcdefgh\", {} }}",
                doubled("A# = `${A@}${A@}`, ")
            ),
            format!(
                "enum E {{ A0 = \"abcdefgh\", {} }}",
                doubled("A# = `${A0}${A0}@`, ")
            ),
        ),
        (
            "the text of a template's type",
            MEMORY,
            format!(
                "const a0 = \"abcdefgh\" as const;\n{}",
                doubled("const a# = `${a@}${a@}` as const;\n")
            ),
            format!(
                "const a0 = \"abcdefgh\" as const;\n{}",
                doubled("const a# = `${a0}${a0}@` as const;\n")
            ),
        ),
        (
            "the value of a constant, asked for at each read",
            WORK,
            format!(
                "const c0 = 1;\n{}enum E {{ A = c23 }}",
                doubled("const c# = c@ + c@;\n")
            ),
            format!(
                "const c0 = 1;\n{}enum E {{ A = c23 }}",
                doubled("const c# = c0 + c0;\n")
            ),
        ),
        (
            "a long name that is misspelled",
            WORK,
            misspelled(&format!("{long}c")),
            misspelled("other"),
        ),
        (
            "many names that are misspelled",
            (Counter::ProgramWork, 1 << 25),
            names("abcdefghijklmnopqrstuvwxyy"),
            names("x"),
        ),
    ]
}

/// The programs whose scan or parse repeats.
fn repeating_parses() -> Vec<Repeating> {
    let conditionals = |token: &str| {
        format!(
            "type V = {}{token}{};\n",
            "(1 extends (infer U extends ".repeat(12),
            " ? 1 : 2) ? 1 : 2)".repeat(12)
        )
    };
    let groups = |used: &str| {
        let parts = numbered("(?<group#>a)", 400) + &numbered(&format!("\\k<{used}#>"), 400);
        format!("const r = /{parts}/u;\n")
    };
    vec![
        (
            "the names of a regular expression's groups",
            WORK,
            groups("groap"),
            groups("group"),
        ),
        (
            "the digits of a literal",
            WORK,
            format!("const n = 0x{}n;\n", "f".repeat(100_000)),
            format!("const n = \"0x{}n\";\n", "f".repeat(100_000)),
        ),
        (
            "a comment that a speculation reads again",
            WORK,
            conditionals(&format!("/*{}*/1", "c".repeat(5_000))),
            format!("type V = /*{}*/1;\n", "c".repeat(5_000)),
        ),
        (
            "a literal that a speculation keeps again",
            MEMORY,
            conditionals(&format!("\"{}\"", "c".repeat(5_000))),
            format!("type V = \"{}\";\n", "c".repeat(5_000)),
        ),
    ]
}

/// A short program whose checks make or read much is counted for what they make
/// and read, where one as long that does not repeat is far from the same limit.
#[test]
fn what_a_short_program_repeats_is_counted() {
    let runtime = Runtime::new();
    for (name, (counter, more), repeats, plain) in
        repeating_checks().into_iter().chain(repeating_parses())
    {
        // (Beside what the runtime's declarations take.)
        let limits = Limits::default().with_counter(counter, runtime.least(counter, "") + more);
        let failure = runtime.check(limits, &repeats).unwrap_err().fatal;
        let Some(CompilerFailure::Limit { message, .. }) = failure else {
            panic!("{name}: {failure:?}");
        };
        let said = counter.message(1);
        assert_eq!(
            message.split(" of ").next(),
            said.split(" of ").next(),
            "{name}"
        );
        assert!(runtime.check(limits, &plain).is_ok(), "{name}");
    }
}

/// Plain code as long as a person or a tool writes it, whose statements stand one
/// after another or choose among many, takes less than a tenth of the allowance: the
/// flow's answers are kept along it (D-2113).
#[test]
fn long_plain_code_is_far_from_the_limits() {
    let runtime = Runtime::new();
    let least = runtime.least(Counter::ProgramWork, "");
    let choice = numbered("c === # ? 'v#' : ", 400);
    let cases = numbered("    case #: break;\n", 400);
    for (name, source) in [
        (
            "a sum",
            format!(
                "function f(): number {{ const xs = [1, 2]; let n = 0;\n{}return n; }}\nf();",
                "n += xs.length;\n".repeat(1_900)
            ),
        ),
        (
            "writes by a count",
            format!(
                "function f(b: number[]): number {{ let p = 0;\n{}return p; }}\nf([1]);",
                numbered("b[p++] = #;\n", 1_300)
            ),
        ),
        (
            "a text of the top level",
            format!(
                "let out = '';\n{}console.log(out);",
                numbered("out += 'line #' + String(#);\n", 1_600)
            ),
        ),
        (
            "a choice of many",
            format!("function f(c: number): string {{ return {choice}'z'; }}\nf(3);"),
        ),
        (
            "reads past a switch",
            format!(
                "let x: string | undefined = 'a';\nfunction f(k: number): number {{\n  if (k === 0) {{ x = undefined; return 0; }}\n  if (x !== undefined) {{\n  switch (k) {{\n{cases}  }}\n  const ys: (string | undefined)[] = [{}];\n  return ys.length;\n  }}\n  return 1;\n}}\nf(1);",
                "x, ".repeat(200)
            ),
        ),
        (
            "equalities of two of many",
            format!(
                "type S = {}'z';\nfunction f(a: S, b: S): number {{ let t = 0;\n{}return t; }}\nf('z', 'v1');",
                numbered("'v#' | ", 200),
                "if (a === b) { t++; }\n".repeat(200)
            ),
        ),
    ] {
        let limits = Limits::default().with_counter(
            Counter::ProgramWork,
            least + Limits::default().counter(Counter::ProgramWork) / 10,
        );
        let found = runtime.check(limits, &source);
        assert_eq!(found.ok(), Some(Vec::new()), "{name}");
    }
}

/// A read of a container asks once what its own path is, and whether the elements of its array may be
/// moved, however many assignments and other names the program has of it (PRF-463, I-4048). (Asked at
/// each of them, the two programs take 196 and 804 million steps.)
#[test]
fn a_read_of_a_container_asks_once_what_it_reads() {
    let runtime = Runtime::new();
    let least = runtime.least(Counter::ProgramWork, "");
    let puts: String = (0..400)
        .map(|_| r#"m.get("a")!.push((b = [])); { const t: string = m.get("a")![0]![0] ?? "a"; }"#)
        .collect();
    let mut names = String::new();
    for at in 0..400 {
        let next = at + 1;
        let _ = write!(
            names,
            r#"const c{next} = c{at}; c{at}.at(0)!.push((b = [])); {{ const t: string = c{next}.at(0)!.at(1)!.at(0) ?? "a"; }}"#
        );
    }
    for (program, steps) in [
        (
            format!(r#"const m = new Map([["a", [(b = [])]]]); {puts}"#),
            120_000_000_u64,
        ),
        (format!("const c0 = [[(b = [])]]; {names}"), 300_000_000),
    ] {
        let source =
            format!("function main(): string {{ let b: string[] = []; {program} return \"\"; }}");
        let limits = Limits::default().with_counter(Counter::ProgramWork, least + steps);
        let found = runtime.check(limits, &source);
        assert_eq!(
            found.ok(),
            Some(Vec::new()),
            "{}",
            program.get(..40).unwrap()
        );
    }
}

/// Objects written out beside one another are counted as they are held, and not
/// more.
#[test]
fn what_the_tree_holds_is_not_counted_twice() {
    let runtime = Runtime::new();
    let source = format!(
        "const row = {{ {} }};\n{}",
        numbered("field#: #, ", 60),
        numbered("const copy# = { ...row, own#: 1 };\n", 400)
    );
    let taken =
        runtime.least(Counter::ProgramMemory, &source) - runtime.least(Counter::ProgramMemory, "");
    // (Each field of a spread holds the type of the whole object that it is read
    // of, so a copy holds 60 times 60 fields: each a name, a type and a place in
    // a map.)
    let of_a_field = taken / (400 * 60 * 60);
    assert!((150..300).contains(&of_a_field), "{of_a_field}");
}

/// A type is printed for each error that names it, and its texts are gone after:
/// five hundred errors of a literal of a million characters are each told.
#[test]
fn what_an_error_prints_is_not_held_after() {
    let source = format!(
        "type T0 = '{}';\n{}declare const t: T14;\n{}",
        "a".repeat(64),
        (1..=14).fold(String::new(), |types, step| {
            types + &format!("type T{step} = `${{T{0}}}${{T{0}}}`;\n", step - 1)
        }),
        numbered("const r#: `b#${string}` = t;\n", 500)
    );
    let found = Runtime::new().check(Limits::default(), &source);
    // (The `declare` has an error of its own.)
    assert_eq!(found.map_or(0, |errors| errors.len()), 501);
}

/// What is lowered apart, in the names of a generic method's own type parameters
/// or for a run-time test, is held for that alone: a chain of calls through a
/// generic interface compiles, whose types are lowered so at each step.
#[test]
fn what_is_lowered_apart_is_not_held_after() {
    let calls: String = (1..=160).fold(String::new(), |calls, step| {
        calls + &format!("  const b{step} = b{}.put({step});\n", step - 1)
    });
    let source = format!(
        "interface Box<T> {{ v: T; put<U>(u: U): Box<{{ a: T; b: U }}>; }}\nfunction f(b0: Box<number>) {{\n{calls}}}\n"
    );
    let runtime = Runtime::new();
    let found = runtime.check(Limits::default(), &source);
    assert_eq!(found.ok(), Some(Vec::new()));
}

/// The pairs of types whose maps satisfy an interface are held while they are
/// told apart from every pair: where every one fits, what was charged for them is
/// given back, so that forty such interfaces compile. (The pairs that a test
/// keeps are the crash corpus's `maps-of-object-candidates`.)
#[test]
fn what_every_map_satisfies_holds_no_pair_of_types() {
    let interfaces: String = (0..40).fold(String::new(), |interfaces, at| {
        let members = (0..60).fold(String::new(), |members, member| {
            members + &format!(" | {{ a{at}_{member}: number }}")
        });
        interfaces
            + &format!(
                "interface S{at} {{ readonly size: number{members}; has(k: never): boolean; get(k: never): unknown }}\nfunction f{at}(s: S{at}): void {{ s; }}\n"
            )
    });
    let runtime = Runtime::new();
    let found = runtime.check(Limits::default(), &interfaces);
    assert_eq!(found.ok(), Some(Vec::new()));
}

/// The programs of the parity crate's lowering scripts, by name.
fn scripts() -> Vec<(String, String)> {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../submilli-tsc-contract-parity/tests/lowering");
    let mut scripts: Vec<(String, String)> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    scripts.sort();
    scripts
}

/// A compile that is stopped anywhere ends in the limit that stopped it: the
/// neutral values of a stopped checker reach no panic, no internal failure and
/// no answer. Each script is stopped at other places of its work.
#[test]
fn a_compile_stopped_anywhere_is_the_limit_and_nothing_else() {
    let runtime = Runtime::new();
    let scripts = scripts();
    // (`SUBMILLI_TSC_STOPS=24` stops every script at 24 places.)
    let asked = std::env::var("SUBMILLI_TSC_STOPS")
        .ok()
        .and_then(|stops| stops.parse::<u64>().ok());
    let (each, stops, threads) = asked.map_or((12, 2, 4), |stops| (1, stops, 12));
    // What the runtime's declarations take, before anything of a script's.
    let [work, memory] = [Counter::ProgramWork, Counter::ProgramMemory]
        .map(|counter| (counter, runtime.least(counter, "")));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(each, std::sync::atomic::Ordering::Relaxed);
                    let Some((name, source)) = scripts.get(index) else {
                        return;
                    };
                    for stop in 0..stops {
                        // (A fixed sequence: no run tries other stops than the last.)
                        let mixed =
                            (index as u64 * 4_096 + stop).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                        let (counter, least) = if stop % 4 == 3 { memory } else { work };
                        // (As many stops in each doubling of what the script adds.)
                        let doubling = 1_u64 << (10 + (mixed >> 56) % 13);
                        let max = least + doubling + (mixed >> 20) % doubling;
                        let limits = Limits::default().with_counter(counter, max);
                        let Err(failure) = runtime.check(limits, source) else {
                            continue;
                        };
                        if !matches!(failure.fatal, Some(CompilerFailure::Limit { .. })) {
                            wrong
                                .lock()
                                .unwrap()
                                .push(format!("{name} with {counter:?} at {max}: {failure:?}"));
                        }
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}
