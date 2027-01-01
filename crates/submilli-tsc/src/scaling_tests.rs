//! How the parse, the bind and the check grow with a program (HRD-005): each
//! shape of source is timed at a size and at four times that size, each phase
//! alone, and its time may grow by the shape's power of the two doublings.
//! A shape that grows faster than its text does so in TypeScript too, whose
//! own binary gives the power its line states (`docs/work-items/HRD-005.md`).
//!
//! The times of the lowering and of the rules are bounded by the tests of each.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::string_slice
)]

use std::time::Duration;

use submilli_front_end::FileId;

use crate::boundary;
use crate::front_end::{Library, program_options};
use crate::global_scope::{GlobalScope, RuntimeDeclarations};
use crate::modules::{Modules, Resolution};
use crate::program::{self, CheckerPool};
use crate::sources::SourceModule;

/// The CPU time this thread has taken: what else the machine does adds little
/// to it, where it may add any to the time on the wall.
fn cpu_time() -> Duration {
    rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime)
        .try_into()
        .unwrap()
}

/// The phases timed, in order.
const PHASES: [&str; 3] = ["parse", "bind", "check"];

/// The phase of [`PHASES`] that needs the others.
const CHECK: usize = 2;

/// How many diagnostics the check of `source` as a script gives.
fn errors_of(source: &str, scope: &GlobalScope<'_>) -> usize {
    let (_, found) =
        crate::compile_thread::run("scaling", || phases_here(source, CHECK, scope)).unwrap();
    found
}

/// The time of the phase `phase` of `source` alone, the ones past it left out.
fn time_of(source: &str, phase: usize, scope: &GlobalScope<'_>) -> Duration {
    let (times, _) =
        crate::compile_thread::run("scaling", || phases_here(source, phase, scope)).unwrap();
    times[phase]
}

/// The times of the phases of `source` up to `last`, on this thread.
fn phases_here(source: &str, last: usize, scope: &GlobalScope<'_>) -> ([Duration; 3], usize) {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    let resolution = Resolution::new(Modules::Script, scope);
    let options = program_options(&modules, Library::Declarations(scope), &resolution).unwrap();
    let start = cpu_time();
    let program = boundary::load_program(options).unwrap();
    let parsed = cpu_time() - start;
    let start = cpu_time();
    program::bind_all(&program);
    let bound = cpu_time() - start;
    if last < CHECK {
        return ([parsed, bound, Duration::ZERO], 0);
    }
    let start = cpu_time();
    let pool = CheckerPool::new(&program);
    let found =
        boundary::check_loaded_with_pool(&program, pool, |_, _, found| found.len()).unwrap();
    ([parsed, bound, cpu_time() - start], found)
}

fn repeated(count: usize, line: impl Fn(usize) -> String) -> String {
    (0..count).map(line).collect()
}

/// How a phase's time may grow with a shape: by this power of its size.
const LINEAR: f64 = 1.0;
const QUADRATIC: f64 = 2.0;
const CUBIC: f64 = 3.0;
const QUARTIC: f64 = 4.0;

/// The power that a logarithm and a larger program's misses of the cache may add:
/// a linear shape that turned quadratic is past it (16 times, of 10.6 allowed).
const SLACK: f64 = 0.7;

/// The time that says nothing of a phase, added to the smaller program's.
const NOISE: Duration = Duration::from_micros(100);

/// The least time of a phase at the smaller size that is held to a power: past
/// [`NOISE`], so that one more power of the size is past the slack too. A shape
/// whose phase takes less is timed in as many copies as take it.
const TIMED: Duration = Duration::from_millis(1);

/// The most text of a shape's copies: of `comments`, whose check has nothing to
/// do, no number takes [`TIMED`].
const MOST_BYTES: usize = 1 << 20;

/// How often both sizes are timed at most, and at least twice, the least time of
/// each kept: what else the machine does makes none of them faster.
const ATTEMPTS: usize = 12;

/// A shape of source: its name, the size it is first timed at, the power its
/// check grows by (its parse and its bind are linear, but a member chain's
/// bind), and the source of a
/// size.
type Shape = (&'static str, usize, f64, fn(usize) -> String);

/// Declarations and literals, one after the other or many in one.
const DECLARATIONS: &[Shape] = &[
    ("functions", 2000, LINEAR, |n| {
        repeated(n, |i| {
            format!(
                "function f{i}(a: number, b: string): string {{ const c = a + {i}; return b + String(c); }}\n"
            )
        })
    }),
    ("interfaces", 2000, LINEAR, |n| {
        repeated(n, |i| {
            format!(
                "interface I{i} {{ a: number; b: string; c?: I{}; }}\n",
                i.saturating_sub(1)
            )
        })
    }),
    ("classes", 1000, LINEAR, |n| {
        repeated(n, |i| {
            format!(
                "class C{i} {{ a = {i}; constructor(readonly b: string) {{}} m(): string {{ return this.b + String(this.a); }} }}\n"
            )
        })
    }),
    ("class-members", 1000, LINEAR, |n| {
        format!(
            "class C {{\n{}}}\n",
            repeated(n, |i| format!(
                "  m{i}(): number {{ return this.m{}(); }}\n",
                (i + 1) % n
            ))
        )
    }),
    ("overrides", 250, LINEAR, |n| {
        format!(
            "class C0 {{ m(): number {{ return 0; }} }}\n{}",
            repeated(n, |i| format!(
                "class C{} extends C0 {{ m(): number {{ return super.m() + {i}; }} }}\n",
                i + 1
            ))
        )
    }),
    ("union-of-literals", 8000, LINEAR, |n| {
        format!(
            "type U = {};\nfunction f(u: U): U {{ return u; }}\n",
            (0..n)
                .map(|i| format!("\"s{i}\""))
                .collect::<Vec<_>>()
                .join(" | ")
        )
    }),
    ("union-of-objects", 1000, LINEAR, |n| {
        format!(
            "type U = {};\nfunction f(u: U): string {{ return u.k; }}\n",
            (0..n)
                .map(|i| format!("{{ k: \"s{i}\"; v{i}: number }}"))
                .collect::<Vec<_>>()
                .join(" | ")
        )
    }),
    ("aliased-tuples", 250, LINEAR, |n| {
        repeated(n, |i| {
            format!("type T{i} = [number, string, {i}]; const t{i}: T{i} = [1, \"\", {i}];\n")
        })
    }),
    ("object-literal", 4000, LINEAR, |n| {
        format!(
            "const o = {{\n{}}};\n",
            repeated(n, |i| format!("  p{i}: {i},\n"))
        )
    }),
    ("object-literals", 1000, LINEAR, |n| {
        format!(
            "interface P {{ a: number; b: string; c: boolean }}\nconst o: P[] = [\n{}];\n",
            repeated(n, |i| format!("  {{ a: {i}, b: \"{i}\", c: true }},\n"))
        )
    }),
    ("array-literal", 4000, LINEAR, |n| {
        format!("const o = [{}];\n", repeated(n, |i| format!("{i}, ")))
    }),
];

/// Statements of a function or of the script. TypeScript walks back from each
/// call of a method past the ones before it, and from each read of a name past
/// the locals declared before it.
const STATEMENTS: &[Shape] = &[
    ("locals", 500, QUADRATIC, |n| {
        format!(
            "function f(): number {{\nlet x = 0;\n{}return x;\n}}\n",
            repeated(n, |i| format!("const v{i} = x + {i};\n"))
        )
    }),
    ("assignments", 4000, LINEAR, |n| {
        format!(
            "function f(): number {{\nlet x = 0;\n{}return x;\n}}\n",
            repeated(n, |i| format!("x = x + {i};\n"))
        )
    }),
    ("calls-of-a-function", 4000, LINEAR, |n| {
        format!(
            "function g(n: number): number {{ return n; }}\nfunction f(): void {{\n{}}}\n",
            repeated(n, |i| format!("g({i});\n"))
        )
    }),
    ("calls-of-a-method", 500, QUADRATIC, |n| {
        format!(
            "function f(): void {{\n{}}}\n",
            repeated(n, |_| "console.log(\"x\");\n".to_string())
        )
    }),
    ("top-level-calls-of-a-method", 500, QUADRATIC, |n| {
        repeated(n, |_| "console.log(\"x\");\n".to_string())
    }),
    ("calls-in-functions", 2000, LINEAR, |n| {
        repeated(n, |i| {
            format!("function f{i}(): void {{ console.log(\"x\"); }}\n")
        })
    }),
    ("generic-calls", 1000, LINEAR, |n| {
        format!(
            "function g<T>(t: T, u: T[]): T {{ return t; }}\n{}",
            repeated(n, |i| format!("const v{i} = g({i}, [{i}]);\n"))
        )
    }),
    ("callbacks", 1000, LINEAR, |n| {
        repeated(n, |i| {
            format!("const v{i} = [1, 2].map((x) => x + {i}).filter((x) => x > 1);\n")
        })
    }),
    ("comments", 20000, LINEAR, |n| {
        repeated(n, |i| format!("// The line {i}, of no statement.\n"))
    }),
    ("errors", 1000, LINEAR, |n| {
        repeated(n, |i| format!("const v{i}: string = {i};\n"))
    }),
    ("unknown-names", 1000, LINEAR, |n| {
        repeated(n, |i| format!("valeu{i};\n"))
    }),
];

/// Branches and loops: a name read past others' tests is walked back past
/// them.
const FLOW: &[Shape] = &[
    ("switch", 1000, LINEAR, |n| {
        format!(
            "type U = {};\nfunction f(u: U): number {{ switch (u) {{\n{}}} }}\n",
            (0..n)
                .map(|i| format!("\"s{i}\""))
                .collect::<Vec<_>>()
                .join(" | "),
            repeated(n, |i| format!("case \"s{i}\": return {i};\n"))
        )
    }),
    ("else-if", 150, QUADRATIC, |n| {
        format!(
            "function f(a: number): number {{ {} return 0; }}\n",
            repeated(n, |i| format!("if (a === {i}) {{ return {i}; }} else ")) + "{ }"
        )
    }),
    ("ifs", 100, QUADRATIC, |n| {
        format!(
            "function f(a: string | number): void {{\n{}}}\n",
            repeated(n, |_| "if (typeof a === \"string\") { a.length; }\n"
                .to_string())
        )
    }),
    ("loops", 500, LINEAR, |n| {
        format!(
            "function f(xs: number[]): number {{ let s = 0;\n{}return s; }}\n",
            repeated(n, |_| "for (const x of xs) { s = s + x; }\n".to_string())
        )
    }),
    ("loop-body", 1000, LINEAR, |n| {
        format!(
            "function f(a: number): number {{ let x = a; while (x < 10) {{\n{}}} return x; }}\n",
            repeated(n, |_| "x = x + 1;\n".to_string())
        )
    }),
    ("nested-loops", 10, LINEAR, |n| {
        format!(
            "function f(a: number): number {{ let x = a; {}x = x + 1;{} return x; }}\n",
            "while (x < 10) { ".repeat(n),
            " }".repeat(n)
        )
    }),
    ("logical", 150, QUADRATIC, |n| {
        format!(
            "function f(a: number): boolean {{ return a === 0{}; }}\n",
            repeated(n, |i| format!(" || a === {i}"))
        )
    }),
];

/// Chains and nested forms.
const EXPRESSIONS: &[Shape] = &[
    ("sum", 4000, LINEAR, |n| {
        format!(
            "function f(a: number): number {{ return a{}; }}\n",
            repeated(n, |i| format!(" + {i}"))
        )
    }),
    ("concatenation", 4000, LINEAR, |n| {
        format!(
            "function f(a: string): string {{ return a{}; }}\n",
            repeated(n, |i| format!(" + \"{i}\""))
        )
    }),
    ("template", 4000, LINEAR, |n| {
        format!(
            "function f(a: number): string {{ return `{}`; }}\n",
            repeated(n, |_| "${a} x ".to_string())
        )
    }),
    ("member-chain", 400, QUADRATIC, |n| {
        format!(
            "interface N {{ n: N }}\nfunction f(a: N): N {{ return a{}; }}\n",
            repeated(n, |_| ".n".to_string())
        )
    }),
    ("call-chain", 400, QUADRATIC, |n| {
        format!(
            "class B {{ m(): B {{ return this; }} }}\nfunction f(a: B): B {{ return a{}; }}\n",
            repeated(n, |_| ".m()".to_string())
        )
    }),
    ("nested-blocks", 100, LINEAR, |n| {
        format!(
            "function f(a: number): void {{ {}a;{} }}\n",
            "{ ".repeat(n),
            " }".repeat(n)
        )
    }),
    ("nested-parentheses", 100, LINEAR, |n| {
        format!("const a = {}1{};\n", "(".repeat(n), ")".repeat(n))
    }),
    ("nested-arrays", 24, QUADRATIC, |n| {
        format!("const a = {}1{};\n", "[".repeat(n), "]".repeat(n))
    }),
    ("nested-objects", 24, QUADRATIC, |n| {
        format!("const a = {}1{};\n", "{ a: ".repeat(n), " }".repeat(n))
    }),
    ("nested-functions", 100, QUADRATIC, |n| {
        format!("const a = {}1{};\n", "() => ".repeat(n), "")
    }),
    ("nested-calls", 50, LINEAR, |n| {
        format!(
            "function g<T>(t: T): T {{ return t; }}\nconst a = {}1{};\n",
            "g(".repeat(n),
            ")".repeat(n)
        )
    }),
    ("nested-conditionals", 30, CUBIC, |n| {
        format!(
            "function f(a: number): number {{ return {}0; }}\n",
            repeated(n, |i| format!("a === {i} ? {i} : "))
        )
    }),
    ("coalesced-conditionals", 30, CUBIC, |n| {
        let mut e = "xs[i]".to_string();
        for _ in 0..n {
            e = format!("((c ? {e} : xs[i]) ?? xs[i].p)");
        }
        format!(
            "interface P {{ p: P; x: number }}\nfunction f(xs: P[], i: number, c: boolean): P {{ return {e}; }}\n"
        )
    }),
    ("nested-this", 20, QUARTIC, |n| {
        format!(
            "class C {{ b = 1; m(): void {{ const o = {}this.b{}; }} }}\n",
            "{ g() { return this; }, h: ".repeat(n),
            " }".repeat(n)
        )
    }),
];

/// How many errors the check gives for the shape `name` of `size`: those it is
/// of.
fn errors(name: &str, size: usize) -> usize {
    if matches!(name, "errors" | "unknown-names") {
        size
    } else {
        0
    }
}

/// `copies` of `source`, each in a block of its own.
fn copied(source: &str, copies: usize) -> String {
    if copies == 1 {
        return source.to_string();
    }
    format!("{{\n{source}}}\n").repeat(copies)
}

/// The power the phase `phase` of `shape` may grow by.
fn power_of((name, _, power, _): &Shape, phase: usize) -> f64 {
    // (The binder reads a member chain again at each link:
    // `isNarrowableReference`.)
    if phase == CHECK || (PHASES[phase] == "bind" && *name == "member-chain") {
        *power
    } else {
        LINEAR
    }
}

/// Holds the phase `phase` of `shape` to its power from the shape's size to four
/// times that (two doublings): what is wrong with it.
fn grows_past(shape: &Shape, phase: usize, scope: &GlobalScope<'_>) -> Option<String> {
    let (name, size, _, source) = shape;
    // (Every program is loaded and checked with the declarations of the global
    // scope, whose time is timed beside each: the machine's speed changes.)
    let least = |source: &str, times: &mut [Duration; 2]| {
        for (least, source) in times.iter_mut().zip(["", source]) {
            *least = (*least).min(time_of(source, phase, scope));
        }
        times[1].saturating_sub(times[0])
    };
    let mut copies = 1;
    let mut few = source(*size);
    let is_short = |source: &str| {
        let mut times = [Duration::MAX; 2];
        (0..3).any(|attempt| least(source, &mut times) < TIMED && attempt > 0)
    };
    while few.len() < MOST_BYTES && is_short(&few) {
        copies *= 2;
        few = copied(&source(*size), copies);
    }
    let many = copied(&source(size * 4), copies);
    let most = 4f64.powf(power_of(shape, phase) + SLACK);
    let (mut small, mut large) = ([Duration::MAX; 2], [Duration::MAX; 2]);
    let mut times = (Duration::MAX, Duration::MAX);
    for attempt in 0..ATTEMPTS {
        times = (least(&few, &mut small), least(&many, &mut large));
        if attempt > 0 && times.1 <= (times.0 + NOISE).mul_f64(most) {
            return None;
        }
    }
    Some(format!(
        "{name}: the {} of {size} ({copies} times) takes {:?}, of four times as many {:?}\n",
        PHASES[phase], times.0, times.1
    ))
}

/// Holds each phase of each of `shapes` to its power.
fn grows_as_stated(shapes: &[Shape]) {
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let mut problems = String::new();
    for shape in shapes {
        let (name, size, _, source) = shape;
        for size in [*size, size * 4] {
            let found = errors_of(&source(size), &scope);
            assert_eq!(found, errors(name, size), "the errors of {name}");
        }
        for phase in 0..PHASES.len() {
            problems.extend(grows_past(shape, phase, &scope));
        }
    }
    assert!(problems.is_empty(), "{problems}");
}

#[test]
fn declarations_take_time_by_their_size() {
    grows_as_stated(DECLARATIONS);
}

#[test]
fn statements_take_time_by_their_size() {
    grows_as_stated(STATEMENTS);
}

#[test]
fn branches_and_loops_take_time_by_their_size() {
    grows_as_stated(FLOW);
}

#[test]
fn expressions_take_time_by_their_size() {
    grows_as_stated(EXPRESSIONS);
}
