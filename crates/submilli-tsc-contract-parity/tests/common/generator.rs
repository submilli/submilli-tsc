//! The differential fuzz's scripts (INT-027): random scripts from a seed,
//! inside the subset the lowering takes, whose runs under node and through
//! the back end the fuzz compares. Each script declares a function `f` of
//! three parameters, a few locals and globals of the script, setters of
//! the globals, and a `main` that calls `f` with values of each
//! parameter's type and joins what each call gives. `f`'s body is random
//! statements: conditions, narrowed reads and typed uses of them, `&&`,
//! `||`, `??`, `? :`, `!`, `typeof` and `===` tests, loops (each bounded
//! by a counter) that assign the locals to one another, calls of a setter
//! between a test of a global and a read of it, a `number` held at an
//! enum's type and an array held at a wider element type: the places where
//! INT-006's reviews found the causes of `docs/divergences.md` §7. Since
//! INT-019, a value may also pass through an object literal, a spread or
//! an array literal and be read back by its field or element (profile
//! `structures`); since INT-030, the parameters may be held in an object
//! and tested and read by their paths (`h.a`, profile `members`); since
//! INT-036, a value may pass through a generic method or a generic
//! construct signature of the global scope, and be tested by a type guard
//! of the script, written or inferred (profile `generics`); since INT-042,
//! a value may pass through a call a value's type decides: of a union of
//! function types, of a union with `StringConstructor`, of a type
//! parameter's value through its bound, by an element access, a method
//! under `!` of a union, and arithmetic on a type parameter's value
//! (profile `callees`); since INT-046, closures with a parameter declared
//! with a type beside one that is not, held at a contextual signature
//! (profile `parameters`); since INT-044, calls whose arguments are spread
//! from array literals (tuples) into `f`'s fixed and defaulted parameters,
//! and into a rest parameter's helpers, after fixed ones too (profile
//! `spreads`); since INT-039, a value computed in an object literal's
//! method, computed or not, called where it is written; since INT-052, a
//! function, a static method and an intrinsic of the global scope read as
//! values, and a method read off a value under `typeof` (profile
//! `callees`); since INT-024, the parameters held in a class's instance
//! (its parameter properties) and tested, read and written by their paths
//! (profile `classes`); since INT-063, held by a base class too, which the
//! instance's class extends, through `super(…)` or the constructor it
//! inherits; since INT-066, by a base two of whose subclasses the value
//! may be an instance of, read through the base's view.
//!
//! What it stays away from, as no cause of §7 and no defect to find here:
//! a value node and the back end print differently (no fractions, no
//! `-0`), an operator's approved run-time check (`x!` only of a value that
//! is never `null` or `undefined` at run time, O-42), `===` on arrays or
//! objects (O-125), an enum member that is falsy (SUB-2293), a `bigint`
//! (SUB-2294), a `number` compared with an enum member (SUB-2295; these
//! three back-end defects are fixed since `3f7ba121`, INT-029, so a later
//! generator may take them up), and a
//! primitive held at an object type of members (`{ length: number }`),
//! which the back end failed at the call until `00c48549` (SUB-2263 and
//! SUB-1832, fixed there, INT-041; `Number`, `String`, `Boolean` and
//! `Object` it took), so a later generator may take it up too.
//! A script may still not type check (a comparison TypeScript finds has no
//! overlap after the narrowings around it); the fuzz leaves such a script
//! out.

use std::fmt::Write as _;

/// A xorshift generator: the same scripts from the same seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n.max(1)).expect("a count")).expect("an index")
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// What a value of a type may be tested and used by.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Primitives and their unions: every operator.
    Primitive,
    /// `unknown` or the type parameter: truth, `typeof`, `&&`, `||`, `??`.
    Opaque,
    /// An object type a primitive is held at (`Number`, `String`, …).
    Boxed,
    /// The numeric enum `E`.
    Enum,
}

/// A type of the scripts: its text, the values a call gives a parameter of
/// it, the literals a value of it is compared with, whether its values may
/// be strings or numbers (a typed use), and its kind.
#[derive(Clone, Copy)]
struct Ty {
    text: &'static str,
    values: &'static [&'static str],
    literals: &'static [&'static str],
    strings: bool,
    numbers: bool,
    kind: Kind,
}

const fn ty(
    text: &'static str,
    values: &'static [&'static str],
    literals: &'static [&'static str],
    strings: bool,
    numbers: bool,
    kind: Kind,
) -> Ty {
    Ty {
        text,
        values,
        literals,
        strings,
        numbers,
        kind,
    }
}

/// The parameters' and globals' types.
const ZOO: &[Ty] = &[
    ty(
        "number",
        &["0", "5", "0 / 0", "-3"],
        &["0", "5"],
        false,
        true,
        Kind::Primitive,
    ),
    ty(
        "string",
        &["\"\"", "\"a\"", "\"0\""],
        &["\"\"", "\"a\""],
        true,
        false,
        Kind::Primitive,
    ),
    ty(
        "boolean",
        &["true", "false"],
        &["true", "false"],
        false,
        false,
        Kind::Primitive,
    ),
    ty(
        "\"a\" | \"b\" | \"\"",
        &["\"a\"", "\"b\"", "\"\""],
        &["\"a\"", "\"b\"", "\"\""],
        true,
        false,
        Kind::Primitive,
    ),
    ty(
        "0 | 1",
        &["0", "1"],
        &["0", "1"],
        false,
        true,
        Kind::Primitive,
    ),
    ty(
        "number | null",
        &["0", "7", "null", "0 / 0"],
        &["null", "0", "7"],
        false,
        true,
        Kind::Primitive,
    ),
    ty(
        "string | undefined",
        &["\"\"", "\"s\"", "undefined"],
        &["undefined", "\"\""],
        true,
        false,
        Kind::Primitive,
    ),
    ty(
        "boolean | null",
        &["true", "false", "null"],
        &["null", "true", "false"],
        false,
        false,
        Kind::Primitive,
    ),
    ty(
        "string | number",
        &["\"\"", "\"q\"", "0", "3"],
        &["\"\"", "0", "3"],
        true,
        true,
        Kind::Primitive,
    ),
    ty(
        "string | number | null",
        &["\"a\"", "\"\"", "0", "2", "null"],
        &["null", "0", "\"\""],
        true,
        true,
        Kind::Primitive,
    ),
    ty(
        "E",
        &["E.A", "E.B"],
        &["E.A", "E.B"],
        false,
        false,
        Kind::Enum,
    ),
    ty(
        "E | null",
        &["E.A", "null"],
        &["null", "E.A"],
        false,
        false,
        Kind::Enum,
    ),
    ty(
        "unknown",
        &[
            "0",
            "\"\"",
            "null",
            "undefined",
            "\"u\"",
            "4",
            "false",
            "true",
        ],
        &[],
        true,
        true,
        Kind::Opaque,
    ),
    ty("Number", &["0", "5"], &[], false, false, Kind::Boxed),
    ty("String", &["\"\"", "\"a\""], &[], false, false, Kind::Boxed),
    ty(
        "Object",
        &["0", "\"\"", "false", "1"],
        &[],
        false,
        false,
        Kind::Boxed,
    ),
    ty(
        "Boolean",
        &["true", "false"],
        &[],
        false,
        false,
        Kind::Boxed,
    ),
];

/// The type parameter `T`, a parameter's type in a generic `f`.
const TYPE_PARAMETER: Ty = ty(
    "T",
    &["0", "\"\"", "null", "undefined", "\"u\"", "4", "false"],
    &[],
    true,
    true,
    Kind::Opaque,
);

/// The locals' types: their values are never `null` or `undefined` at run
/// time, so `x!` of one is never the approved check's failure (O-42).
const LOCALS: &[Ty] = &[
    ty(
        "string | number | null",
        &["\"a\"", "\"\"", "0", "2"],
        &["null", "0", "\"\""],
        true,
        true,
        Kind::Primitive,
    ),
    ty(
        "boolean | string",
        &["true", "false", "\"t\"", "\"\""],
        &["true", "\"t\""],
        true,
        false,
        Kind::Primitive,
    ),
    ty(
        "number | boolean",
        &["0", "1", "true", "false"],
        &["0", "true"],
        false,
        true,
        Kind::Primitive,
    ),
    ty(
        "string | number",
        &["\"q\"", "0", "3"],
        &["0", "\"q\""],
        true,
        true,
        Kind::Primitive,
    ),
];

const TAGS: &[&str] = &["string", "number", "boolean", "undefined", "object"];

/// What a script may hold: each profile keeps to one family of causes,
/// so that a run that differs is told by one detector, and one in five
/// scripts mixes them all.
#[derive(Clone, Copy)]
struct Profile {
    /// Parameters of `unknown` or the type parameter.
    opaque: bool,
    /// Parameters of an object type a primitive is held at.
    boxed: bool,
    /// Globals of the script, their setters, and calls between a test of
    /// one and a read of it.
    globals: bool,
    /// Locals, assigned to one another, and loops.
    locals: bool,
    /// A `number` held at the enum's type, an array at a wider one.
    holds: bool,
    /// `??` and `NaN`, the places of `coalesce-condition-narrowing` and of
    /// what was `and-falsy-operand`'s `number` (a type since PRF-016):
    /// kept out of the profiles of the other causes, so that their runs
    /// are told by their own detectors.
    coalescing: bool,
    /// A value read back from an object literal's field, a spread's or
    /// an array literal's element (INT-019).
    structures: bool,
    /// The parameters held in an object's fields, tested and read by
    /// their paths (`h.a`: INT-030's narrowed paths).
    members: bool,
    /// INT-020's operators and literal forms: templates, `+` and `+=` with
    /// strings, `typeof` as a value, the comma, `void`, logical
    /// assignments, assignments used as values and counters' updates.
    operators: bool,
    /// INT-034's writes of members and elements: a counter object's field
    /// and an array's elements compounded and updated, as statements and
    /// as values, and the parameters' paths written by logical
    /// assignments and by `=` used as a value (with `members`).
    writes: bool,
    /// INT-021's closures: values computed in an arrow function or a
    /// function expression called where it is written, nested functions,
    /// closures that write the accumulator and the locals, a closure
    /// passed to a method of the global scope, and one that calls itself.
    closures: bool,
    /// INT-036's generic and type-guard calls: a value through `map`,
    /// `reduce`, `flat`, `Array.of`, `Array.isArray` or a `new Map`, and
    /// a value tested by a nested function's or a closure's type guard,
    /// written or inferred by TypeScript (each tells the truth: a guard
    /// that does not is row `user-predicates`).
    generics: bool,
    /// INT-042's calls by the value's type: a union callee, a union with an
    /// interface's call signature, a bounded callee, a member called by a
    /// literal key, a method under `!` of a union, and arithmetic on a
    /// type parameter's value, each through a helper the script declares.
    callees: bool,
    /// INT-037's argument binding: `f`'s later parameters defaulted, each
    /// call leaving out the trailing ones it may or passing `undefined`
    /// for a defaulted one.
    defaults: bool,
    /// INT-035's `delete`s: an object's optional field removed by a
    /// property access, a literal key, a constant key, in parentheses or
    /// through an alias, as a statement and as a value, written again,
    /// tested and read back (its value, `in`, its keys' count, a spread's).
    deletes: bool,
    /// INT-040's forward captures: a closure over a later `const`, two
    /// closures that call each other, a `let` closure that calls itself, a
    /// nested function called before a local it reads on a path that does
    /// not read it and after on one that does, a write of a later `let`,
    /// and a closure that narrows a later local (CD-014).
    forward: bool,
    /// INT-044's spread arguments: each call of `f` with a run of its
    /// arguments spread from an array literal (a tuple there), or an empty
    /// one spread among them, and calls of a rest parameter's helpers
    /// whose arguments are spread into the rest and before it.
    spreads: bool,
    /// INT-024's classes: with `members`, the parameters held in a class's
    /// instance (its parameter properties) instead of an object literal,
    /// tested and read by their paths through the instance.
    classes: bool,
}

/// The profiles by name, the share of scripts each takes (in percent).
pub const PROFILES: [(&str, usize); 20] = [
    ("plain", 5),
    ("operators", 5),
    ("writes", 5),
    ("closures", 5),
    ("forward", 5),
    ("opaque", 5),
    ("boxed", 5),
    ("globals", 5),
    ("locals", 5),
    ("spreads", 5),
    ("recipe", 5),
    ("holds", 5),
    ("structures", 5),
    ("members", 5),
    ("classes", 5),
    ("parameters", 5),
    ("generics", 5),
    ("callees", 5),
    ("deletes", 5),
    ("mixed", 5),
];

impl Profile {
    fn named(name: &str) -> Option<Self> {
        let none = Profile {
            opaque: false,
            boxed: false,
            globals: false,
            locals: false,
            holds: false,
            coalescing: false,
            structures: false,
            members: false,
            operators: false,
            writes: false,
            closures: false,
            generics: false,
            callees: false,
            defaults: false,
            deletes: false,
            forward: false,
            spreads: false,
            classes: false,
        };
        Some(match name {
            "generics" => Profile {
                coalescing: true,
                generics: true,
                ..none
            },
            "callees" => Profile {
                coalescing: true,
                callees: true,
                ..none
            },
            "parameters" => Profile {
                coalescing: true,
                defaults: true,
                ..none
            },
            "deletes" => Profile {
                coalescing: true,
                deletes: true,
                ..none
            },
            "closures" => Profile {
                coalescing: true,
                closures: true,
                ..none
            },
            "forward" => Profile {
                coalescing: true,
                forward: true,
                ..none
            },
            "spreads" => Profile {
                coalescing: true,
                defaults: true,
                spreads: true,
                ..none
            },
            "plain" => Profile {
                coalescing: true,
                ..none
            },
            "operators" => Profile {
                locals: true,
                coalescing: true,
                operators: true,
                ..none
            },
            "writes" => Profile {
                members: true,
                coalescing: true,
                writes: true,
                ..none
            },
            "opaque" => Profile {
                opaque: true,
                coalescing: true,
                ..none
            },
            "boxed" => Profile {
                boxed: true,
                ..none
            },
            "globals" => Profile {
                globals: true,
                ..none
            },
            "locals" | "recipe" => Profile {
                locals: true,
                ..none
            },
            "holds" => Profile {
                holds: true,
                ..none
            },
            "structures" => Profile {
                structures: true,
                coalescing: true,
                ..none
            },
            "members" => Profile {
                members: true,
                coalescing: true,
                ..none
            },
            "classes" => Profile {
                members: true,
                writes: true,
                coalescing: true,
                classes: true,
                ..none
            },
            "mixed" => Profile {
                opaque: true,
                boxed: true,
                globals: true,
                locals: true,
                holds: true,
                coalescing: true,
                structures: true,
                members: true,
                operators: true,
                writes: true,
                closures: true,
                generics: true,
                callees: true,
                defaults: true,
                deletes: true,
                forward: true,
                spreads: true,
                classes: true,
            },
            _ => return None,
        })
    }

    /// The profile `only`, or one by the profiles' shares.
    fn pick(rng: &mut Rng, only: Option<&str>) -> Self {
        let roll = rng.below(100);
        let name = only.unwrap_or_else(|| {
            let mut at = 0;
            PROFILES
                .iter()
                .find(|(_, share)| {
                    at += share;
                    roll < at
                })
                .map_or("mixed", |(name, _)| name)
        });
        Profile::named(name).unwrap_or_else(|| panic!("no profile {name}"))
    }

    /// Whether a parameter or a global may be of type `ty`.
    fn admits(self, ty: Ty) -> bool {
        match ty.kind {
            Kind::Primitive | Kind::Enum => true,
            Kind::Opaque => self.opaque,
            Kind::Boxed => self.boxed,
        }
    }
}

/// A name the body reads, and its type.
#[derive(Clone, Copy)]
struct Name {
    text: &'static str,
    ty: Ty,
    /// A local of the script, which loops assign and `!` may assert.
    local: bool,
}

/// The state of one script's generation.
struct Script {
    rng: Rng,
    profile: Profile,
    names: Vec<Name>,
    globals: Vec<Name>,
    counters: usize,
    constants: usize,
    /// How many closures the script names.
    closures: usize,
    /// The locals' type, when the script has locals.
    local_ty: Option<Ty>,
    /// The labels around the statement being made, innermost last, each
    /// with whether it is a loop's (INT-058).
    labels: Vec<(String, bool)>,
    /// How many labels the script has.
    labels_made: usize,
}

/// The helpers of profile `spreads` (INT-044): a rest parameter alone, and
/// after a fixed one, each telling the values it takes and their count.
const SPREAD_HELPERS: &str = "function rest(...xs: unknown[]): string {\n  return String(xs.length) + xs.map((x) => typeof x).join(\",\");\n}\nfunction lead(a: unknown, ...xs: unknown[]): string {\n  return typeof a + String(xs.length) + xs.map((x) => String(x)).join(\",\");\n}\n";

/// The helpers of profile `callees` (INT-042): a union of function types,
/// a union with `StringConstructor`, a bounded callee, a value of a
/// `string | number`, arithmetic on a type parameter's value, and a `new`
/// of a union of constructors and of a type parameter bounded by one
/// (INT-043; `typeof` of what it makes, as `String` of a `TextEncoder` is
/// row `host-object-tag`).
const CALLEE_HELPERS: &str = "function vcPick(c: boolean): ((v: unknown) => string) | ((v: unknown) => number) {\n  return c ? (v: unknown) => \"p\" + String(v) : (v: unknown) => 7;\n}\nfunction vcMixed(c: boolean): StringConstructor | ((v: unknown) => string) {\n  return c ? String : (v: unknown) => \"m\" + String(v);\n}\nfunction vcApply<F extends (v: unknown) => string>(f: F, v: unknown): string {\n  return f(v);\n}\nfunction vcSN(c: boolean): string | number {\n  return c ? \"s\" : 3;\n}\nfunction vcTwice<T extends number>(t: T): number {\n  return t * 2 + (t < 3 ? 1 : 0);\n}\nfunction vcMake(c: boolean): typeof RegExp | typeof TextEncoder {\n  return c ? RegExp : TextEncoder;\n}\nfunction vcBuild<C extends typeof RegExp | typeof TextEncoder>(c: C, s: string): string {\n  return typeof new c(s);\n}\nfunction vcTag(s: readonly string[], ...v: unknown[]): string {\n  return s.join(\"|\") + \":\" + String(v.length) + v.map((x) => typeof x).join(\",\");\n}\nfunction vcTags(c: boolean): ((s: readonly string[], v: unknown) => string) | ((s: readonly string[], v: unknown) => number) {\n  return c ? (s: readonly string[], v: unknown) => s[0] + typeof v : (s: readonly string[], v: unknown) => s.length;\n}\nfunction vcSite(v: unknown): readonly string[] {\n  return ((s: readonly string[], w: unknown): readonly string[] => s)`site${v}`;\n}\nfunction vcId<T>(x: T): T {\n  return x;\n}\nfunction vcPipe<A, B>(f: (a: A) => B): (a: A) => B {\n  return f;\n}\nfunction vcPipe2<A, B, C>(f: (a: A) => B, g: (b: B) => C): (a: A) => C {\n  return (a) => g(f(a));\n}\nfunction vcTagged(k: ((v: unknown) => string) & { tag?: 1 }, v: unknown): string {\n  return k(v);\n}\ninterface VcFn {\n  (v: unknown): string;\n}\nfunction vcHeld(h: { f: VcFn }, v: unknown): string {\n  return h.f(v);\n}\n";

const PARAMETERS: [&str; 3] = ["a", "b", "c"];
const LOCAL_NAMES: [&str; 3] = ["x", "y", "z"];
const GLOBAL_NAMES: [&str; 2] = ["g0", "g1"];
/// The parameters' paths in the object that holds them (profile
/// `members`).
const MEMBER_PATHS: [&str; 3] = ["h.a", "h.b", "h.c"];

/// The script of number `index` of the run from `seed`, of the profile
/// `only` when it names one (`PROFILES`).
pub fn script(seed: u64, index: u64, only: Option<&str>) -> String {
    let mut rng = Rng::new(seed ^ index.wrapping_mul(0x2545_F491_4F6C_DD1D));
    if only == Some("recipe") || only.is_none() && rng.chance(10) {
        return Recipe::new(rng).program();
    }
    let profile = Profile::pick(&mut rng, only.filter(|name| *name != "recipe"));
    let generic = profile.opaque && rng.chance(40);
    let zoo: Vec<Ty> = ZOO
        .iter()
        .copied()
        .filter(|&ty| profile.admits(ty))
        .collect();
    let mut names = Vec::new();
    let mut parameters = Vec::new();
    for (position, name) in PARAMETERS.into_iter().enumerate() {
        let ty = if generic && position == 0 {
            TYPE_PARAMETER
        } else {
            rng.pick(&zoo)
        };
        parameters.push(Name {
            text: name,
            ty,
            local: false,
        });
    }
    names.extend(parameters.iter().copied());
    let local_ty = profile.locals.then(|| rng.pick(LOCALS));
    let mut globals = Vec::new();
    if profile.globals {
        for name in GLOBAL_NAMES.iter().take(1 + rng.below(2)) {
            let ty = loop {
                let candidate = rng.pick(&zoo);
                if candidate.kind != Kind::Opaque {
                    break candidate;
                }
            };
            globals.push(Name {
                text: name,
                ty,
                local: false,
            });
        }
    }
    names.extend(globals.iter().copied());
    let mut script = Script {
        rng,
        profile,
        names,
        globals,
        counters: 0,
        constants: 0,
        closures: 0,
        local_ty,
        labels: Vec::new(),
        labels_made: 0,
    };
    script.render(&parameters, generic)
}

impl Script {
    fn render(&mut self, parameters: &[Name], generic: bool) -> String {
        let mut out = String::from(
            "enum E {\n  A = 1,\n  B,\n}\nfunction keep<T>(v: T): T {\n  return v;\n}\n",
        );
        if self.profile.callees {
            out.push_str(CALLEE_HELPERS);
        }
        if self.profile.deletes {
            out.push_str("const DK = \"v\";\n");
        }
        if self.profile.spreads {
            out.push_str(SPREAD_HELPERS);
        }
        // The class that holds the parameters (profile `classes`): its
        // parameter properties of their types (no type parameter, which a
        // class of INT-024 holds none of); or (INT-063) a base that holds
        // the first, and the class the rest, passing the first to
        // `super(…)`; or a base that holds them all, whose constructor the
        // class inherits.
        // Or (INT-066) a base that holds them all, two of whose subclasses
        // the value may be an instance of (`H | H1`): each path read
        // through the base's view. Or (INT-070) an abstract base that
        // declares each as an abstract property, which the class's
        // parameter properties implement (CD-023); or a base whose
        // accessors hold them, which the class overrides through `super`
        // (CD-021).
        let held_by_class = self.profile.members && self.profile.classes && !generic;
        let mut held_by_union = false;
        if held_by_class {
            let properties: Vec<String> = parameters
                .iter()
                .map(|name| format!("public {}: {}", name.text, name.ty.text))
                .collect();
            match self.rng.below(6) {
                0 => {
                    let _ = writeln!(
                        out,
                        "class H {{\n  constructor({}) {{}}\n}}",
                        properties.join(", ")
                    );
                }
                1 => {
                    let (first, rest) = properties
                        .split_first()
                        .map_or((String::new(), Vec::new()), |(first, rest)| {
                            (first.clone(), rest.to_vec())
                        });
                    let first_name = parameters.first().map_or("", |name| name.text);
                    let first_ty = parameters.first().map_or("", |name| name.ty.text);
                    let mut own = vec![format!("{first_name}: {first_ty}")];
                    own.extend(rest);
                    let _ = writeln!(
                        out,
                        "class H0 {{\n  constructor({first}) {{}}\n}}\nclass H extends H0 {{\n  constructor({}) {{\n    super({first_name});\n  }}\n}}",
                        own.join(", ")
                    );
                }
                2 => {
                    let _ = writeln!(
                        out,
                        "class H0 {{\n  constructor({}) {{}}\n}}\nclass H extends H0 {{}}",
                        properties.join(", ")
                    );
                }
                3 => {
                    held_by_union = true;
                    let _ = writeln!(
                        out,
                        "class H0 {{\n  constructor({}) {{}}\n}}\nclass H extends H0 {{}}\nclass H1 extends H0 {{}}",
                        properties.join(", ")
                    );
                }
                4 => {
                    let abstracts: Vec<String> = parameters
                        .iter()
                        .map(|name| format!("  abstract {}: {};", name.text, name.ty.text))
                        .collect();
                    let _ = writeln!(
                        out,
                        "abstract class H0 {{\n{}\n}}\nclass H extends H0 {{\n  constructor({}) {{\n    super();\n  }}\n}}",
                        abstracts.join("\n"),
                        properties.join(", ")
                    );
                }
                _ => {
                    let stored: Vec<String> = parameters
                        .iter()
                        .map(|name| format!("private s_{}: {}", name.text, name.ty.text))
                        .collect();
                    let mut base = String::new();
                    let mut over = String::new();
                    for name in parameters.iter() {
                        let (text, ty) = (name.text, name.ty.text);
                        let _ = write!(
                            base,
                            "  get {text}(): {ty} {{\n    return this.s_{text};\n  }}\n  set {text}(v: {ty}) {{\n    this.s_{text} = v;\n  }}\n"
                        );
                        let _ = write!(
                            over,
                            "  override get {text}(): {ty} {{\n    return super.{text};\n  }}\n  override set {text}(v: {ty}) {{\n    super.{text} = v;\n  }}\n"
                        );
                    }
                    let _ = writeln!(
                        out,
                        "class H0 {{\n  constructor({}) {{}}\n{base}}}\nclass H extends H0 {{\n{over}}}",
                        stored.join(", ")
                    );
                }
            }
        }
        for (index, global) in self.globals.clone().iter().enumerate() {
            let initial = self.value_of(global.ty);
            let assigned = self.value_of(global.ty);
            let _ = writeln!(out, "let {}: {} = {initial};", global.text, global.ty.text);
            let _ = writeln!(
                out,
                "function set{index}(): void {{\n  {} = {assigned};\n}}",
                global.text
            );
        }
        // The later parameters each defaulted, or not (profile
        // `defaults`); a call may leave out those after the last that is
        // not.
        let defaulted: Vec<bool> = parameters
            .iter()
            .enumerate()
            .map(|(position, _)| self.profile.defaults && position > 0 && self.rng.chance(60))
            .collect();
        let omittable_from = defaulted
            .iter()
            .rposition(|defaulted| !defaulted)
            .map_or(0, |position| position + 1);
        let mut signature: Vec<String> = Vec::new();
        for (name, defaulted) in parameters.iter().zip(&defaulted) {
            signature.push(if *defaulted {
                let default = self.value_of(name.ty);
                format!("{}: {} = {default}", name.text, name.ty.text)
            } else {
                format!("{}: {}", name.text, name.ty.text)
            });
        }
        let type_parameters = if generic { "<T>" } else { "" };
        let _ = writeln!(
            out,
            "function f{type_parameters}({}): string {{\n  let acc = \"\";",
            signature.join(", ")
        );
        if self.profile.members {
            if held_by_union {
                let _ = writeln!(
                    out,
                    "  const h: H | H1 = Math.random() < 2 ? new H(a, b, c) : new H1(a, b, c);"
                );
            } else if held_by_class {
                let _ = writeln!(out, "  const h = new H(a, b, c);");
            } else {
                let _ = writeln!(out, "  const h = {{ a: a, b: b, c: c }};");
            }
            for (path, parameter) in MEMBER_PATHS.iter().zip(parameters) {
                self.names.push(Name {
                    text: path,
                    ty: parameter.ty,
                    local: false,
                });
            }
        }
        if self.profile.writes {
            let _ = writeln!(out, "  const cnt = {{ n: 0 }};\n  const cs = [0, 0];");
        }
        if self.profile.deletes {
            let _ = writeln!(
                out,
                "  const d: {{ v?: number; w: string }} = {{ v: 1, w: \"w\" }};\n  const da = d;"
            );
        }
        if let Some(local_ty) = self.local_ty {
            for name in LOCAL_NAMES.iter().take(2 + self.rng.below(2)) {
                let initial = self.rng.pick(local_ty.values);
                let _ = writeln!(out, "  let {name}: {} = {initial};", local_ty.text);
                self.names.push(Name {
                    text: name,
                    ty: local_ty,
                    local: true,
                });
            }
        }
        let body = self.statements(0, 0, "  ");
        out.push_str(&body);
        if self.profile.writes {
            out.push_str("  acc = acc.concat(String(cnt.n), \",\", cs.join(), \",\");\n");
        }
        out.push_str("  return acc;\n}\n");
        let calls: Vec<String> = (0..3 + self.rng.below(3))
            .map(|_| {
                let mut arguments: Vec<&str> = parameters
                    .iter()
                    .zip(&defaulted)
                    .map(|(name, defaulted)| {
                        if *defaulted && self.rng.chance(30) {
                            "undefined"
                        } else {
                            self.value_of(name.ty)
                        }
                    })
                    .collect();
                if omittable_from < arguments.len() && self.rng.chance(50) {
                    let keep = omittable_from + self.rng.below(arguments.len() - omittable_from);
                    arguments.truncate(keep);
                }
                if self.profile.spreads {
                    return format!("f({})", self.spread_arguments(&arguments));
                }
                format!("f({})", arguments.join(", "))
            })
            .collect();
        let calls = if self.profile.spreads {
            let mut calls = calls;
            calls.extend(self.rest_calls());
            calls
        } else {
            calls
        };
        let (first, rest) = calls.split_first().expect("a call");
        let joined: Vec<String> = rest.iter().map(|call| format!("\"|\", {call}")).collect();
        let _ = writeln!(
            out,
            "function main(): string {{\n  return {first}.concat({});\n}}",
            joined.join(", ")
        );
        out
    }

    /// `arguments` of a call written with a run of them spread from an
    /// array literal, which TypeScript reads as a tuple there, or with an
    /// empty one spread among them (profile `spreads`).
    fn spread_arguments(&mut self, arguments: &[&str]) -> String {
        let count = arguments.len();
        if count == 0 || self.rng.chance(20) {
            let at = self.rng.below(count + 1);
            let mut written: Vec<String> = arguments.iter().map(|a| (*a).to_string()).collect();
            written.insert(at, "...[]".to_string());
            return written.join(", ");
        }
        let start = self.rng.below(count);
        let end = start + 1 + self.rng.below(count - start);
        let mut written: Vec<String> = arguments[..start]
            .iter()
            .map(|a| (*a).to_string())
            .collect();
        written.push(format!("...[{}]", arguments[start..end].join(", ")));
        written.extend(arguments[end..].iter().map(|a| (*a).to_string()));
        written.join(", ")
    }

    /// Calls of the rest parameter's helpers (`SPREAD_HELPERS`), their
    /// arguments spread into the rest parameter, before it and after it.
    fn rest_calls(&mut self) -> Vec<String> {
        let values: Vec<&str> = (0..4)
            .map(|_| {
                self.rng
                    .pick(&["1", "\"s\"", "true", "undefined", "null", "2.5"])
            })
            .collect();
        let [a, b, c, d] = [values[0], values[1], values[2], values[3]];
        vec![match self.rng.below(4) {
            0 => format!("rest(...[{a}, {b}], {c}, ...[{d}])"),
            1 => format!("lead(...[{a}, {b}], {c})"),
            2 => format!("lead({a}, ...[{b}, {c}], ...[], {d})"),
            _ => format!("rest({a}, ...[], ...[{b}, {c}, {d}])"),
        }]
    }

    /// A value a call or a global gives a place of type `ty`: no `NaN`
    /// outside the profiles that keep it.
    fn value_of(&mut self, ty: Ty) -> &'static str {
        let values: Vec<&'static str> = ty
            .values
            .iter()
            .copied()
            .filter(|value| self.profile.coalescing || *value != "0 / 0")
            .collect();
        self.rng.pick(&values)
    }

    /// Whether the script keeps to locals and loops: its statements are
    /// mostly assignments of the locals to one another, reads of them and
    /// loops, as INT-006's reviews found the loop cause in.
    fn loop_focus(&self) -> bool {
        self.profile.locals && !self.profile.globals
    }

    fn atom(&mut self) -> Name {
        if self.loop_focus() && self.rng.chance(75) {
            let locals: Vec<Name> = self
                .names
                .iter()
                .copied()
                .filter(|name| name.local)
                .collect();
            return self.rng.pick(&locals);
        }
        let names = self.names.clone();
        self.rng.pick(&names)
    }

    fn atom_where(&mut self, keep: impl Fn(&Name) -> bool) -> Option<Name> {
        let names: Vec<Name> = self
            .names
            .iter()
            .copied()
            .filter(|name| keep(name))
            .collect();
        (!names.is_empty()).then(|| self.rng.pick(&names))
    }

    /// A test of a value's truth or kind.
    fn condition(&mut self, depth: usize) -> String {
        let atom = self.atom();
        match self.rng.below(100) {
            0..=17 => atom.text.to_string(),
            18..=27 => format!("!{}", atom.text),
            28..=45 if !atom.ty.literals.is_empty() => {
                let operator = self.rng.pick(&["===", "!=="]);
                let literal = self.rng.pick(atom.ty.literals);
                format!("{} {operator} {literal}", atom.text)
            }
            46..=59 => {
                let operator = self.rng.pick(&["===", "!=="]);
                let tag = self.rng.pick(TAGS);
                format!("typeof {} {operator} \"{tag}\"", atom.text)
            }
            60..=67 if self.profile.coalescing => {
                let other = self.atom();
                let right = if self.rng.chance(50) {
                    self.rng.pick(&["false", "true"]).to_string()
                } else {
                    other.text.to_string()
                };
                format!("({} ?? {right})", atom.text)
            }
            68..=79 if depth < 2 => {
                format!(
                    "({} && {})",
                    self.condition(depth + 1),
                    self.condition(depth + 1)
                )
            }
            80..=91 if depth < 2 => {
                format!(
                    "({} || {})",
                    self.condition(depth + 1),
                    self.condition(depth + 1)
                )
            }
            92..=99 if depth < 2 => format!("!({})", self.condition(depth + 1)),
            _ => atom.text.to_string(),
        }
    }

    /// A value, of any type.
    fn value(&mut self, depth: usize) -> String {
        if self.profile.operators && depth < 2 && self.rng.chance(15) {
            return self.operator_value(depth);
        }
        if self.profile.closures && depth < 2 && self.rng.chance(15) {
            return self.closure_value(depth);
        }
        if self.profile.generics && depth < 2 && self.rng.chance(15) {
            return self.generic_value(depth);
        }
        if self.profile.callees && depth < 2 && self.rng.chance(15) {
            return self.callee_value(depth);
        }
        if depth >= 2 || self.rng.chance(25) {
            let atom = self.atom();
            if atom.local && self.rng.chance(15) {
                return format!("{}!", atom.text);
            }
            // INT-023's: a cast of the name to its declared type (a proven
            // cast of a narrowed read, or the read itself) and a
            // `satisfies` of it, which change no value.
            if self.rng.chance(6) {
                return format!("({} as {})", atom.text, atom.ty.text);
            }
            if self.rng.chance(3) {
                return format!("({} satisfies {})", atom.text, atom.ty.text);
            }
            if self.profile.structures && self.rng.chance(40) {
                return self.through_structure(atom.text, atom.ty.text);
            }
            return atom.text.to_string();
        }
        match self.rng.below(100) {
            0..=19 => format!("({} && {})", self.value(depth + 1), self.value(depth + 1)),
            20..=39 => format!("({} || {})", self.value(depth + 1), self.value(depth + 1)),
            40..=54 if self.profile.coalescing => {
                let atom = self.atom();
                format!("({} ?? {})", atom.text, self.value(2))
            }
            55..=74 => format!(
                "({} ? {} : {})",
                self.condition(depth + 1),
                self.value(depth + 1),
                self.value(depth + 1)
            ),
            75..=87 => format!("!{}", self.value(depth + 1)),
            _ => {
                let atom = self.atom();
                match atom.ty.literals.first() {
                    Some(_) => {
                        let literal = self.rng.pick(atom.ty.literals);
                        format!("({} === {literal})", atom.text)
                    }
                    None => atom.text.to_string(),
                }
            }
        }
    }

    /// A value computed in a closure called where it is written (INT-021):
    /// an arrow function of an expression or of a block, a function
    /// expression, an arrow function that is given the value, or an object
    /// literal's method, computed or not (INT-039).
    fn closure_value(&mut self, depth: usize) -> String {
        let inner = self.value(depth + 1);
        match self.rng.below(6) {
            0 => format!("(() => {inner})()"),
            1 => format!("(() => {{ return {inner}; }})()"),
            2 => format!("(function () {{ return {inner}; }})()"),
            3 => format!("({{ m() {{ return {inner}; }} }}).m()"),
            4 => format!("({{ [\"m\"]() {{ return {inner}; }} }}).m()"),
            _ => format!("((v: string) => v)(String({inner}))"),
        }
    }

    /// A value through a generic method or a generic construct signature
    /// of the global scope (INT-036): the method's type argument is the
    /// closure's result's or the value's type.
    fn generic_value(&mut self, depth: usize) -> String {
        let inner = self.value(depth + 1);
        match self.rng.below(6) {
            0 => format!("[{inner}].map((m) => String(m)).join(\"\")"),
            1 => {
                let other = self.value(depth + 1);
                format!("[{inner}, {other}].reduce((a, m) => a.concat(String(m), \";\"), \"\")")
            }
            2 => format!("[[{inner}]].flat().length"),
            3 => format!("new Map([[\"k\", String({inner})]]).get(\"k\")"),
            4 => format!("(Array.isArray([{inner}]) ? 1 : 0)"),
            _ => format!("Array.of({inner}).length"),
        }
    }

    /// A value through a call its callee's type decides (INT-042), of the
    /// helpers `CALLEE_HELPERS` declares.
    fn callee_value(&mut self, depth: usize) -> String {
        let inner = self.value(depth + 1);
        let condition = format!("!!({})", self.condition(depth + 1));
        match self.rng.below(23) {
            // Functions as objects (INT-053): a value of an intersection
            // of a function type and an object type called, a function's
            // `length`, a property of an interface with a call signature
            // called through it.
            20 => format!("vcTagged((v: unknown) => \"t\" + String(v), {inner})"),
            21 => "String(vcApply.length + ((a: unknown, b: unknown) => a).length)".to_string(),
            22 => format!("vcHeld({{ f: (v: unknown) => \"h\" + String(v) }}, {inner})"),
            // Callables read as values (INT-052): a function, a static
            // method and an intrinsic of the global scope, passed, picked
            // and called; a method read off a value, only tested.
            15 => format!("[String({inner})].map(String)[0]"),
            16 => format!("vcApply(JSON.stringify, String({inner}))"),
            17 => format!("(typeof String({inner}).charAt)"),
            18 => format!("String([String({inner})].map(parseFloat)[0])"),
            19 => format!(
                "String(({condition} ? Number.isInteger : Number.isFinite)(String({inner}).length))"
            ),
            // A call whose generic result TypeScript infers from a generic
            // argument, called at once (INT-051): at that call's type
            // arguments, of a generic function, a generic closure and a
            // closure typed by the inferred type parameters, and as the
            // branches of a conditional callee (D-347).
            11 => format!("String(vcPipe(vcId)({inner}))"),
            12 => format!("String(vcPipe(<U,>(x: U) => [x, x])({inner}).length)"),
            13 => format!("String(vcPipe2(vcId, (x) => [x])({inner})[0])"),
            14 => format!("String(({condition} ? vcPipe(vcId) : vcPipe2(vcId, vcId))({inner}))"),
            // A tagged template (INT-045): the template object and the
            // substitutions, through a tag of the script, a union of tags,
            // and a site's one object at each evaluation.
            8 => {
                let other = self.value(depth + 1);
                format!("vcTag`a${{{inner}}}b\\n${{{other}}}`")
            }
            9 => format!("String(vcTags({condition})`t${{{inner}}}`)"),
            10 => format!("String(Object.is(vcSite({inner}), vcSite(0)))"),
            0 => format!("String(vcPick({condition})({inner}))"),
            1 => format!("vcMixed({condition})({inner})"),
            2 => format!("vcApply((v: unknown) => \"a\" + String(v), {inner})"),
            3 => format!("String({inner})[\"concat\"](\"!\")"),
            4 => format!("vcSN({condition}).toString!()"),
            5 => format!("(typeof new (vcMake({condition}))(String({inner})))"),
            6 => format!("vcBuild(vcMake({condition}), String({inner}))"),
            _ => format!("String(vcTwice(String({inner}).length))"),
        }
    }

    /// Statements of INT-036's type guards: a nested function's, a
    /// closure's and one TypeScript infers, each telling the truth about
    /// a value held as `unknown`, whose narrowed read is used as its type;
    /// a guard passed to `filter`; and a `find` by a closure.
    fn generic_statement(&mut self, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let k = self.closures;
        self.closures += 1;
        let value = self.value(1);
        match self.rng.below(5) {
            0 => format!(
                "{indent}function tg{k}(x: unknown): x is string {{\n{inner}return typeof x === \"string\";\n{indent}}}\n{indent}const tv{k}: unknown = {value};\n{indent}if (tg{k}(tv{k})) {{\n{inner}acc = acc.concat(tv{k}, \",\");\n{indent}}} else {{\n{inner}acc = acc.concat(\"n\", \",\");\n{indent}}}\n"
            ),
            1 => format!(
                "{indent}const ng{k} = (x: unknown): x is number => typeof x === \"number\";\n{indent}acc = acc.concat(String([{value}, 1, \"s\"].filter(ng{k}).length), \",\");\n"
            ),
            2 => format!(
                "{indent}const ig{k} = (x: unknown) => typeof x === \"string\";\n{indent}const iv{k}: unknown = {value};\n{indent}acc = acc.concat(ig{k}(iv{k}) ? iv{k} : \"n\", \",\");\n"
            ),
            3 => format!(
                "{indent}const fd{k} = [{value}].find((m) => m !== undefined);\n{indent}acc = acc.concat(String(fd{k}), \",\");\n"
            ),
            _ => format!(
                "{indent}acc = acc.concat(String(new Set([String({value}), \"x\"]).size), \",\");\n"
            ),
        }
    }

    /// Statements of INT-021's closures: a nested function that gives a
    /// value's text, a closure that writes the accumulator, a closure
    /// passed to a method of the global scope, a `const` closure that
    /// calls itself, a function expression of a parameter, and, with
    /// locals, a closure that assigns one, called at once (a call between
    /// a test and a read: `narrowing-across-calls`).
    fn closure_statement(&mut self, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let k = self.closures;
        self.closures += 1;
        let value = self.value(1);
        let forms = if self.local_ty.is_some() { 6 } else { 5 };
        match self.rng.below(forms) {
            0 => format!(
                "{indent}function n{k}(): string {{\n{inner}return String({value});\n{indent}}}\n{indent}acc = acc.concat(n{k}(), \",\");\n"
            ),
            1 => format!(
                "{indent}const c{k} = (): void => {{\n{inner}acc = acc.concat(String({value}), \",\");\n{indent}}};\n{indent}c{k}();\n"
            ),
            2 => format!(
                "{indent}[1, 2].forEach((i{k}) => {{\n{inner}acc = acc.concat(String({value}), String(i{k}), \",\");\n{indent}}});\n"
            ),
            3 => format!(
                "{indent}const r{k} = (n: number): number => (n <= 0 ? 0 : 1 + r{k}(n - 1));\n{indent}acc = acc.concat(String(r{k}(3)), \",\");\n"
            ),
            4 => format!(
                "{indent}const e{k} = function (p{k}: string): string {{\n{inner}return p{k}.concat(String({value}));\n{indent}}};\n{indent}acc = acc.concat(e{k}(\"<\"), \",\");\n"
            ),
            _ => {
                let assignment = self.assignment(&inner);
                format!(
                    "{indent}const s{k} = (): void => {{\n{assignment}{indent}}};\n{indent}s{k}();\n"
                )
            }
        }
    }

    /// Statements of INT-046's context-sensitive closures: a closure with a
    /// parameter declared with a type beside one that is not (or that has
    /// a default), held at a variable's function type or passed to
    /// `forEach`, `map`, `filter` or `reduce`: an arrow function and a
    /// function expression, with a read of the declared parameter that is
    /// narrowed and one that is not.
    fn annotated_closure_statement(&mut self, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let k = self.closures;
        self.closures += 1;
        let value = self.value(1);
        match self.rng.below(6) {
            0 => format!(
                "{indent}const ac{k}: (p: string, q?: number) => string = (p: string, q = 1) => p.concat(String(q));\n{indent}acc = acc.concat(ac{k}(String({value})), ac{k}(\"<\", 2), \",\");\n"
            ),
            1 => format!(
                "{indent}[1, 2].forEach((i{k}, j{k}: number) => {{\n{inner}acc = acc.concat(String({value}), String(i{k} + j{k}), \",\");\n{indent}}});\n"
            ),
            2 => format!(
                "{indent}acc = acc.concat([{value}].map((m{k}: unknown, j{k}) => (typeof m{k} === \"string\" ? m{k} : String(m{k}).concat(String(j{k})))).join(\"\"), \",\");\n"
            ),
            3 => format!(
                "{indent}acc = acc.concat(String([3, 1, 2].filter((x{k}: number, j{k} = 0) => x{k} > j{k}).length), String({value}), \",\");\n"
            ),
            4 => format!(
                "{indent}const af{k}: (p: number, q?: string) => string = function (p: number, q = \"d\") {{\n{inner}return String(p + 1).concat(q, String({value}));\n{indent}}};\n{indent}acc = acc.concat(af{k}(1), af{k}(2, \"e\"), \",\");\n"
            ),
            _ => format!(
                "{indent}const an{k}: (p: string | number, q?: number) => string = (p: string | number, q = 0) => (typeof p === \"number\" ? String(p + q) : p);\n{indent}acc = acc.concat(an{k}(String({value})), an{k}(1, 2), String([4, 5].reduce((s{k}: number, v{k}, n{k}) => s{k} + v{k} * n{k}, 0)), \",\");\n"
            ),
        }
    }

    /// Statements of INT-040's forward captures (CD-014): each a closure
    /// or a nested function that uses a local declared after it, called
    /// once the local is declared, but for a nested function's call before
    /// on a path that does not read it.
    fn forward_statement(&mut self, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let k = self.closures;
        self.closures += 1;
        let value = self.value(1);
        match self.rng.below(6) {
            0 => format!(
                "{indent}const fa{k} = (): string => String(fv{k});\n{indent}const fv{k} = {value};\n{indent}acc = acc.concat(fa{k}(), \",\");\n"
            ),
            1 => format!(
                "{indent}const ev{k} = (n: number): boolean => (n <= 0 ? !!({value}) : od{k}(n - 1));\n{indent}const od{k} = (n: number): boolean => (n <= 0 ? !({value}) : ev{k}(n - 1));\n{indent}acc = acc.concat(String(ev{k}(3)), \",\");\n"
            ),
            2 => format!(
                "{indent}let lr{k} = (n: number): string => (n <= 0 ? String({value}) : \"<\".concat(lr{k}(n - 1)));\n{indent}acc = acc.concat(lr{k}(2), \",\");\n"
            ),
            3 => format!(
                "{indent}const pe{k} = np{k}(false);\n{indent}function np{k}(r: boolean): string {{\n{inner}return r ? String(nv{k}) : \"-\";\n{indent}}}\n{indent}const nv{k} = {value};\n{indent}acc = acc.concat(pe{k}, np{k}(true), \",\");\n"
            ),
            4 => format!(
                "{indent}const wf{k} = (v: string): void => {{\n{inner}wv{k} = wv{k}.concat(v);\n{indent}}};\n{indent}let wv{k} = String({value});\n{indent}wf{k}(\"!\");\n{indent}acc = acc.concat(wv{k}, \",\");\n"
            ),
            _ => format!(
                "{indent}const nr{k} = (): string => (typeof nt{k} === \"string\" ? nt{k} : String(nt{k}));\n{indent}const nt{k} = {value};\n{indent}acc = acc.concat(nr{k}(), \",\");\n"
            ),
        }
    }

    /// A value of INT-020's forms: a template, `+` with a string, `typeof`
    /// as a value, the comma after a call, or `void` of a value.
    fn operator_value(&mut self, depth: usize) -> String {
        let inner = self.value(depth + 1);
        let plain = self.plus_operand(&inner);
        match self.rng.below(6) {
            // In `String(…)`, whose parameter gives the template no literal
            // context: one typed as a template literal type the back end at
            // the pin rejects (SUB-2378, parity 321).
            0 => format!("String(`<${{{inner}}}>`)"),
            1 => format!("(\"<\" + {plain})"),
            2 => format!("({plain} + \">\")"),
            3 => format!("(typeof {inner})"),
            4 => format!("(String(0), {inner})"),
            _ => format!("(void {inner})"),
        }
    }

    /// `value` as an operand of `+` with a string: as it is where the
    /// profile's values are primitives, through `String` where they may be
    /// objects (opaque and boxed values), whose `+` the back end at the pin
    /// does not load (SUB-2376, parity 320).
    fn plus_operand(&self, value: &str) -> String {
        if self.profile.opaque || self.profile.boxed {
            format!("String({value})")
        } else {
            value.to_string()
        }
    }

    /// The value `atom` passed through a structural value and read back
    /// (INT-019): an object literal's field, beside another, over a spread
    /// or beside a spread of nothing, an array literal's element, after a
    /// spread of one; or the field of a literal of a union type, which a
    /// spread of a union of object types makes (INT-032); or read back
    /// through an optional chain (INT-062).
    fn through_structure(&mut self, atom: &str, ty: &str) -> String {
        let other = self.atom().text;
        match self.rng.below(11) {
            // INT-062's optional chains: a `?.` of a value never nullish
            // (the plain read), and of one typed as maybe absent, whose
            // `undefined` the `??` gives back as the name's value.
            7 => format!("[{atom}]?.[0]"),
            8 => format!("(([{atom}] as ({ty})[] | undefined)?.[0] ?? {atom})"),
            9 => format!("(({{ v: {atom} }} as {{ v: {ty} }} | null)?.v ?? {atom})"),
            10 => format!("(((() => {atom}) as (() => {ty}) | undefined)?.() ?? {atom})"),
            0 => format!("({{ v: {atom} }}).v"),
            1 => format!("({{ w: {other}, v: {atom} }}).v"),
            2 => format!("({{ ...{{ v: {other} }}, v: {atom} }}).v"),
            3 => format!("({{ v: {atom}, ...{{}} }}).v"),
            4 => format!("[{atom}][0]"),
            5 => format!("[...[{atom}], {atom}][1]"),
            _ => format!(
                "({{ z: 0, ...([0][0] === 0 ? {{ v: {atom} }} : {{ v: {atom}, w: {other} }}) }}).v"
            ),
        }
    }

    /// Statements of a body at `depth` of `if`s and `loops` of loops.
    fn statements(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let mut out = String::new();
        for _ in 0..1 + self.rng.below(3) {
            out.push_str(&self.statement(depth, loops, indent));
        }
        out
    }

    fn statement(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let inner = format!("{indent}  ");
        if self.loop_focus() {
            return self.loop_statement(depth, loops, indent);
        }
        if self.profile.closures && self.rng.chance(25) {
            return self.closure_statement(indent);
        }
        if self.profile.forward && self.rng.chance(30) {
            return self.forward_statement(indent);
        }
        if self.profile.generics && self.rng.chance(25) {
            return self.generic_statement(indent);
        }
        if self.profile.deletes && self.rng.chance(35) {
            return self.delete_statement(depth, loops, indent);
        }
        if self.profile.defaults && self.rng.chance(25) {
            return self.annotated_closure_statement(indent);
        }
        if depth < 4 && self.rng.chance(3) {
            return self.labeled_block(depth, loops, indent);
        }
        match self.rng.below(100) {
            0..=19 if depth < 3 => {
                let condition = self.condition(0);
                let then = self.statements(depth + 1, loops, &inner);
                let otherwise = if self.rng.chance(50) {
                    let body = self.statements(depth + 1, loops, &inner);
                    format!(" else {{\n{body}{indent}}}")
                } else {
                    String::new()
                };
                format!("{indent}if ({condition}) {{\n{then}{indent}}}{otherwise}\n")
            }
            20..=24 if loops == 0 => {
                let condition = self.condition(0);
                format!(
                    "{indent}if ({condition}) {{\n{inner}return acc.concat(\"R\");\n{indent}}}\n"
                )
            }
            25..=40 => {
                let value = self.value(0);
                self.accumulate(&value, indent)
            }
            // (A pattern, INT-057.)
            41..=44 => self.pattern_(indent),
            45..=52 => self.typed_use(indent),
            53..=57 => {
                let value = self.value(0);
                let name = format!("k{}", self.constants);
                self.constants += 1;
                format!(
                    "{indent}const {name} = {value};\n{indent}acc = acc.concat(String({name}), \",\");\n"
                )
            }
            58..=69 if self.profile.locals && loops < 3 && depth < 4 => {
                self.loop_(depth, loops, indent)
            }
            70..=81 if self.local_ty.is_some() => self.assignment(indent),
            82..=89 if !self.globals.is_empty() => self.call_between(indent),
            82..=89 if self.profile.writes && (self.globals.is_empty() || self.rng.chance(50)) => {
                self.member_write(indent)
            }
            90..=92 if self.profile.holds => self.enum_hold(indent),
            93..=94 if self.profile.holds => self.array_hold(indent),
            95..=97 if loops > 0 => {
                let condition = self.condition(0);
                let jump = self.jump();
                format!("{indent}if ({condition}) {{\n{inner}{jump};\n{indent}}}\n")
            }
            98..=99 if depth < 4 => self.switch_(depth, loops, indent),
            // (`95..=97` where no loop is around: a `try`, INT-056.)
            95..=97 if depth < 4 => self.try_(depth, loops, indent),
            _ => {
                let value = self.value(0);
                format!("{indent}acc = acc.concat(String({value}), \",\");\n")
            }
        }
    }

    /// A `switch` (INT-055): on a value, compared with its type's literals
    /// but `null` and `undefined` (a `case null` or `case undefined` of a
    /// value the back end keeps unboxed, a number's or a boolean's, fails
    /// its codegen, I-285, row `switch-nullish-case-unboxed`), or on its
    /// `typeof`, each clause running into the next or ending in a `break`
    /// (or, in a loop, a `continue`), a `default` among them (a `switch` of
    /// a literal type that misses a value with none is the engine's error,
    /// row `exhaustive-switch`).
    fn switch_(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let body = format!("{indent}    ");
        let atom = self.atom();
        let literals: Vec<String> = atom
            .ty
            .literals
            .iter()
            .filter(|label| !matches!(**label, "null" | "undefined"))
            .map(|label| (*label).to_string())
            .collect();
        let (discriminant, choices): (String, Vec<String>) =
            if !literals.is_empty() && self.rng.chance(70) {
                (atom.text.to_string(), literals)
            } else {
                (
                    format!("typeof {}", atom.text),
                    TAGS.iter().map(|tag| format!("\"{tag}\"")).collect(),
                )
            };
        let mut labels = Vec::new();
        for _ in 0..1 + self.rng.below(3) {
            let label = choices[self.rng.below(choices.len())].clone();
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        let default_at = self.rng.below(labels.len() + 1);
        let mut out = format!("{indent}switch ({discriminant}) {{\n");
        for index in 0..=labels.len() {
            let head = match labels.get(index) {
                Some(label) if index == default_at => {
                    out.push_str(&format!("{inner}default:\n"));
                    format!("case {label}:")
                }
                Some(label) => format!("case {label}:"),
                None if index == default_at => "default:".to_string(),
                None => continue,
            };
            out.push_str(&format!("{inner}{head}\n"));
            // (A clause of no statement shares the next one's.)
            if self.rng.chance(15) {
                continue;
            }
            out.push_str(&self.statements(depth + 1, loops, &body));
            match self.rng.below(3) {
                0 => out.push_str(&format!("{body}break;\n")),
                1 if loops > 0 => out.push_str(&format!("{body}continue;\n")),
                _ => {}
            }
        }
        out.push_str(&format!("{indent}}}\n"));
        out
    }

    /// A `try` (INT-056): statements that may `throw` an `Error` (one of
    /// another value fails the pinned back end, I-286, row
    /// `throw-non-error`), a catch clause with a variable or none, a
    /// `finally`, or both; the statements inside it jump out as they do
    /// anywhere (`return`, and in a loop `break` and `continue`), through
    /// the `finally`.
    fn try_(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let deeper = format!("{indent}    ");
        let mut out = format!("{indent}try {{\n");
        out.push_str(&self.statements(depth + 1, loops, &inner));
        if self.rng.chance(60) {
            let condition = self.condition(0);
            let value = self.value(0);
            let _ = writeln!(
                out,
                "{inner}if ({condition}) {{\n{deeper}throw new Error(String({value}));\n{inner}}}"
            );
            out.push_str(&self.statements(depth + 1, loops, &inner));
        }
        let _ = write!(out, "{indent}}}");
        let (catch, finally) = match self.rng.below(3) {
            0 => (true, false),
            1 => (false, true),
            _ => (true, true),
        };
        if catch {
            if self.rng.chance(70) {
                let name = format!("e{}", self.constants);
                self.constants += 1;
                let _ = writeln!(
                    out,
                    " catch ({name}) {{\n{inner}acc = acc.concat(\"c\", String({name}), \",\");"
                );
            } else {
                let _ = writeln!(out, " catch {{\n{inner}acc = acc.concat(\"c,\");");
            }
            out.push_str(&self.statements(depth + 1, loops, &inner));
            let _ = write!(out, "{indent}}}");
        }
        if finally {
            let _ = writeln!(out, " finally {{\n{inner}acc = acc.concat(\"f,\");");
            if self.rng.chance(40) {
                out.push_str(&self.statements(depth + 1, loops, &inner));
            }
            let _ = write!(out, "{indent}}}");
        }
        out.push('\n');
        out
    }

    /// A binding pattern (INT-057): of an object, with a default where the
    /// property may be absent; of an array of one or two strings, read
    /// past its end with a default, and its rest; nested in a tuple; an
    /// object's rest; a closure's parameters; a `for…of`'s head. An
    /// assignment pattern (INT-059): a swap, an object's with a default and
    /// a rest, properties and elements as targets, a `for…of`'s head (a
    /// pattern, a property), one used as a value. A pattern's keys and the
    /// reads its value decides (INT-060): a computed key of a record (with
    /// a default where it finds nothing, in an assignment pattern too), a
    /// read of a union with a primitive, a defaulted property an object
    /// literal lacks. A pattern's iteration and rests (INT-061): a default
    /// between a `Set`'s steps that adds to it, a rest of a tuple with an
    /// optional element and an object rest of a union, a rest beside a key
    /// of literals and a default of a string's element by a key. Each read
    /// of a value of the script's, as a string.
    fn pattern_(&mut self, indent: &str) -> String {
        let n = self.constants;
        self.constants += 1;
        let inner = format!("{indent}  ");
        let a = self.value(1);
        let b = self.value(1);
        match self.rng.below(17) {
            0 => {
                let q = if self.rng.chance(50) {
                    format!(", q: String({b})")
                } else {
                    String::new()
                };
                format!(
                    "{indent}const o{n}: {{ p: string; q?: string }} = {{ p: String({a}){q} }};\n{indent}const {{ p: x{n}, q: y{n} = \"d\" }} = o{n};\n{indent}acc = acc.concat(x{n}, y{n}, \",\");\n"
                )
            }
            1 => {
                let more = if self.rng.chance(50) {
                    format!(", String({b})")
                } else {
                    String::new()
                };
                format!(
                    "{indent}const t{n}: string[] = [String({a}){more}];\n{indent}const [a{n}, b{n} = \"z\", ...r{n}] = t{n};\n{indent}acc = acc.concat(a{n}, b{n}, String(r{n}.length), \",\");\n"
                )
            }
            2 => format!(
                "{indent}const [{{ p: z{n} }}, [w{n}, , v{n} = \"v\"]] = [{{ p: String({a}) }}, [String({b}), \"h\"]];\n{indent}acc = acc.concat(z{n}, w{n}, v{n}, \",\");\n"
            ),
            3 => format!(
                "{indent}const {{ p: p{n}, ...rest{n} }} = {{ p: String({a}), q: String({b}), r: 2 }};\n{indent}acc = acc.concat(p{n}, rest{n}.q, String(rest{n}.r), \",\");\n"
            ),
            4 => format!(
                "{indent}const f{n} = ({{ p, q = \"d\" }}: {{ p: string; q?: string }}, [r]: string[]): string => p + q + r;\n{indent}acc = acc.concat(f{n}({{ p: String({a}) }}, [String({b})]), \",\");\n"
            ),
            5 => format!(
                "{indent}const e{n}: [string, string][] = [[\"k\", String({a})], [String({b}), \"v\"]];\n{indent}for (const [k{n}, v{n}] of e{n}) {{\n{inner}acc = acc.concat(k{n}, v{n}, \",\");\n{indent}}}\n"
            ),
            6 => format!(
                "{indent}let s{n} = String({a});\n{indent}let t{n} = String({b});\n{indent}[s{n}, t{n}] = [t{n}, s{n}];\n{indent}acc = acc.concat(s{n}, t{n}, \",\");\n"
            ),
            7 => {
                let q = if self.rng.chance(50) {
                    format!(", q: String({b})")
                } else {
                    String::new()
                };
                format!(
                    "{indent}let x{n} = \"\";\n{indent}let y{n} = \"\";\n{indent}let r{n}: {{ r: number }} = {{ r: 0 }};\n{indent}const o{n}: {{ p: string; q?: string; r: number }} = {{ p: String({a}){q}, r: 1 }};\n{indent}({{ p: x{n}, q: y{n} = \"d\", ...r{n} }} = o{n});\n{indent}acc = acc.concat(x{n}, y{n}, String(r{n}.r), \",\");\n"
                )
            }
            8 => format!(
                "{indent}const h{n} = {{ p: \"\", q: [\"\", \"\"] }};\n{indent}[h{n}.p, h{n}.q[1]] = [String({a}), String({b})];\n{indent}acc = acc.concat(h{n}.p, h{n}.q[0], h{n}.q[1], \",\");\n"
            ),
            9 => format!(
                "{indent}let k{n} = \"\";\n{indent}let v{n} = \"\";\n{indent}const e{n}: [string, string][] = [[\"k\", String({a})], [String({b}), \"v\"]];\n{indent}for ([k{n}, v{n}] of e{n}) {{\n{inner}acc = acc.concat(k{n}, v{n}, \",\");\n{indent}}}\n{indent}const m{n} = {{ s: \"\" }};\n{indent}for (m{n}.s of [String({a}), String({b})]) {{\n{inner}acc = acc.concat(m{n}.s, \",\");\n{indent}}}\n"
            ),
            10 => format!(
                "{indent}const c{n}: Record<string, string> = {{ [String({a})]: \"x\" }};\n{indent}const {{ [String({a})]: k{n}, [String({b})]: d{n} = \"d\" }} = c{n};\n{indent}let e{n} = \"\";\n{indent}({{ [String({b})]: e{n} = \"e\" }} = c{n});\n{indent}acc = acc.concat(k{n}, d{n}, e{n}, \",\");\n"
            ),
            11 => format!(
                "{indent}const w{n}: string | string[] = String({a}).length > 1 ? String({a}) : [String({b})];\n{indent}const {{ length: l{n} }} = w{n};\n{indent}let m{n} = 0;\n{indent}({{ length: m{n} }} = w{n});\n{indent}acc = acc.concat(String(l{n}), String(m{n}), \",\");\n"
            ),
            12 => format!(
                "{indent}const {{ p: p{n} = String({a}) }} = {{}};\n{indent}let q{n} = \"\";\n{indent}({{ q: q{n} = String({b}) }} = {{}});\n{indent}acc = acc.concat(p{n}, q{n}, \",\");\n"
            ),
            13 => format!(
                "{indent}let u{n} = \"\";\n{indent}const w{n} = ([u{n}, , u{n} = \"z\"] = [String({a}), String({b})]);\n{indent}acc = acc.concat(u{n}, w{n}[1], String(w{n}.length), \",\");\n"
            ),
            14 => format!(
                "{indent}const s{n} = new Set<string | undefined>([String({a}).length > 1 ? undefined : String({a})]);\n{indent}const [x{n} = (s{n}.add(String({b})), \"z\"), y{n} = \"y\", ...r{n}] = s{n};\n{indent}let t{n}: string | undefined = \"\";\n{indent}[t{n} = \"t\"] = s{n};\n{indent}acc = acc.concat(x{n}, y{n}, String(r{n}.length), String(t{n}), \",\");\n"
            ),
            15 => format!(
                "{indent}const t{n}: [string, string?] = String({a}).length > 1 ? [String({a})] : [String({a}), String({b})];\n{indent}const [h{n}, ...r{n}] = t{n};\n{indent}const u{n}: {{ p: string; q: string }} | {{ p: string; r: number }} = String({b}).length > 1 ? {{ p: String({a}), q: String({b}) }} : {{ p: String({b}), r: 1 }};\n{indent}const {{ p: p{n}, ...o{n} }} = u{n};\n{indent}acc = acc.concat(h{n}, String(r{n}.length), p{n}, JSON.stringify(o{n}), \",\");\n"
            ),
            _ => format!(
                "{indent}const k{n}: \"p\" | \"q\" = String({a}).length > 1 ? \"p\" : \"q\";\n{indent}const {{ [k{n}]: v{n}, ...o{n} }} = {{ p: String({a}), q: String({b}) }};\n{indent}const i{n} = String({b}).length;\n{indent}const {{ [i{n} - 1]: c{n} = \"z\", [i{n}]: d{n} = \"d\" }} = String({a});\n{indent}acc = acc.concat(v{n}, JSON.stringify(o{n}), c{n}, d{n}, \",\");\n"
            ),
        }
    }

    /// `acc` with `value` and a comma appended: by `concat`, or, with
    /// INT-020's forms, by `+=` or a template.
    fn accumulate(&mut self, value: &str, indent: &str) -> String {
        if self.profile.operators {
            let plain = self.plus_operand(value);
            match self.rng.below(3) {
                0 => return format!("{indent}acc += {plain} + \",\";\n"),
                1 => return format!("{indent}acc = `${{acc}}${{{value}}},`;\n"),
                _ => {}
            }
        }
        format!("{indent}acc = acc.concat(String({value}), \",\");\n")
    }

    /// A statement of a script that keeps to locals and loops.
    fn loop_statement(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let inner = format!("{indent}  ");
        if depth < 4 && self.rng.chance(4) {
            return self.labeled_block(depth, loops, indent);
        }
        match self.rng.below(100) {
            0..=29 => self.assignment(indent),
            30..=49 => {
                let atom = self.atom();
                let read = if atom.local && self.rng.chance(30) {
                    format!("{}!", atom.text)
                } else {
                    atom.text.to_string()
                };
                format!("{indent}acc = acc.concat(String({read}), \",\");\n")
            }
            50..=66 if depth < 4 => {
                let condition = self.condition(0);
                let then = self.statements(depth + 1, loops, &inner);
                let otherwise = if self.rng.chance(40) {
                    let body = self.statements(depth + 1, loops, &inner);
                    format!(" else {{\n{body}{indent}}}")
                } else {
                    String::new()
                };
                format!("{indent}if ({condition}) {{\n{then}{indent}}}{otherwise}\n")
            }
            67..=78 if loops < 3 && depth < 5 => self.loop_(depth, loops, indent),
            79..=86 => self.typed_use(indent),
            87..=88 if depth < 4 => self.switch_(depth, loops, indent),
            93..=94 if depth < 4 => self.try_(depth, loops, indent),
            89..=92 if loops > 0 => {
                let condition = self.condition(0);
                let jump = self.jump();
                format!("{indent}if ({condition}) {{\n{inner}{jump};\n{indent}}}\n")
            }
            _ => {
                let value = self.value(0);
                format!("{indent}acc = acc.concat(String({value}), \",\");\n")
            }
        }
    }

    /// A jump of a loop's body: `break` or `continue` of the innermost
    /// loop, or, at times, with a label around it that it may name
    /// (INT-058): any for a `break`, a loop's for a `continue`.
    fn jump(&mut self) -> String {
        let jump = self.rng.pick(&["break", "continue"]);
        let named: Vec<String> = self
            .labels
            .iter()
            .filter(|(_, is_loop)| jump == "break" || *is_loop)
            .map(|(name, _)| name.clone())
            .collect();
        if named.is_empty() || !self.rng.chance(50) {
            return jump.to_string();
        }
        let index = self.rng.below(named.len());
        format!("{jump} {}", named[index])
    }

    /// A labeled block (INT-058): statements, a `break` of its label under
    /// a condition, which leaves the block, and the statements it skips.
    fn labeled_block(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let deeper = format!("{indent}    ");
        let label = format!("B{}", self.labels_made);
        self.labels_made += 1;
        self.labels.push((label.clone(), false));
        let mut out = format!("{indent}{label}: {{\n");
        out.push_str(&self.statements(depth + 1, loops, &inner));
        let condition = self.condition(0);
        let _ = writeln!(
            out,
            "{inner}if ({condition}) {{\n{deeper}break {label};\n{inner}}}"
        );
        out.push_str(&self.statements(depth + 1, loops, &inner));
        self.labels.pop();
        let _ = writeln!(out, "{indent}}}");
        out
    }

    /// A narrowed read used at the type it was narrowed to.
    fn typed_use(&mut self, indent: &str) -> String {
        let inner = format!("{indent}  ");
        if self.rng.chance(50)
            && let Some(atom) = self.atom_where(|name| name.ty.strings)
        {
            return format!(
                "{indent}if (typeof {0} === \"string\") {{\n{inner}acc = acc.concat(String({0}.length), \",\");\n{indent}}}\n",
                atom.text
            );
        }
        match self.atom_where(|name| name.ty.numbers) {
            Some(atom) => format!(
                "{indent}if (typeof {0} === \"number\") {{\n{inner}acc = acc.concat(String({0} + 1), \",\");\n{indent}}}\n",
                atom.text
            ),
            None => String::new(),
        }
    }

    /// A loop bounded by a counter, its counter's step first: a `while`, a
    /// `for` (its step the update), a `do`…`while` of a counter declared
    /// with no initializer, or a `for…of` or a `for…in` of as many values
    /// (INT-022).
    fn loop_(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let counter = format!("i{}", self.counters);
        self.counters += 1;
        let bound = 1 + self.rng.below(3);
        let step = if self.profile.operators {
            match self.rng.below(4) {
                0 => format!("{counter}++"),
                1 => format!("++{counter}"),
                2 => format!("{counter} += 1"),
                _ => format!("{counter} = {counter} + 1"),
            }
        } else {
            format!("{counter} = {counter} + 1")
        };
        let form = self.rng.below(5);
        // A label of the loop, at times, which its body's jumps may name
        // (INT-058).
        let label = self.rng.chance(30).then(|| {
            let label = format!("L{}", self.labels_made);
            self.labels_made += 1;
            label
        });
        if let Some(label) = &label {
            self.labels.push((label.clone(), true));
        }
        let body = self.statements(depth + 1, loops + 1, &inner);
        if label.is_some() {
            self.labels.pop();
        }
        let named = label.map(|label| format!("{label}: ")).unwrap_or_default();
        match form {
            1 => format!(
                "{indent}{named}for (let {counter} = 0; {counter} < {bound}; {step}) {{\n{body}{indent}}}\n"
            ),
            2 => format!(
                "{indent}let {counter}: number;\n{indent}{counter} = 0;\n{indent}{named}do {{\n{inner}{step};\n{body}{indent}}} while ({counter} < {bound});\n"
            ),
            3 => {
                let values: Vec<String> = (0..bound).map(|value| value.to_string()).collect();
                format!(
                    "{indent}{named}for (const {counter} of [{}]) {{\n{body}{indent}}}\n",
                    values.join(", ")
                )
            }
            4 => {
                let keys: Vec<String> = (0..bound).map(|key| format!("k{key}: {key}")).collect();
                format!(
                    "{indent}{named}for (const {counter} in {{ {} }}) {{\n{body}{indent}}}\n",
                    keys.join(", ")
                )
            }
            _ => format!(
                "{indent}let {counter} = 0;\n{indent}{named}while ({counter} < {bound}) {{\n{inner}{step};\n{body}{indent}}}\n"
            ),
        }
    }

    /// An assignment of a local: another local, or a value of its type,
    /// under a condition or not.
    fn assignment(&mut self, indent: &str) -> String {
        let Some(local_ty) = self.local_ty else {
            return String::new();
        };
        let locals: Vec<Name> = self
            .names
            .iter()
            .copied()
            .filter(|name| name.local)
            .collect();
        let target = self.rng.pick(&locals);
        let other = self.rng.pick(&locals).text;
        let literal = self.rng.pick(local_ty.values);
        // Each of these is of the locals' type. A generic call's inference
        // asks the flow walk about its argument while the analysis that
        // reached the assignment is unfinished (way (a) of the loop cause).
        let source = match self.rng.below(8) {
            0 | 1 => other.to_string(),
            2 => literal.to_string(),
            3 if self.profile.coalescing => format!("({other} ?? {literal})"),
            3 => format!("({other} || {literal})"),
            4 => format!("({other} || {literal})"),
            5 => format!("keep({other})"),
            6 => format!("keep(({other} || {literal}))"),
            _ => format!("({} ? {other} : {literal})", self.condition(1)),
        };
        // INT-020's forms: a logical assignment (of the locals' type, as
        // the operator's value is), or the assignment used as a value.
        let write = if self.profile.operators {
            match self.rng.below(5) {
                0 => format!("{} ||= {source}", target.text),
                1 => format!("{} &&= {source}", target.text),
                2 => format!("{} ??= {source}", target.text),
                3 => format!(
                    "acc = acc.concat(String(({} = {source})), \",\")",
                    target.text
                ),
                _ => format!("{} = {source}", target.text),
            }
        } else {
            format!("{} = {source}", target.text)
        };
        if self.rng.chance(40) {
            let condition = self.condition(0);
            format!("{indent}if ({condition}) {{\n{indent}  {write};\n{indent}}}\n")
        } else {
            format!("{indent}{write};\n")
        }
    }

    /// A write of a member or an element (INT-034): the counter's field or
    /// one of the array's elements compounded or updated, as a statement or
    /// as a value; a parameter's path written by a logical assignment or by
    /// `=` used as a value.
    fn member_write(&mut self, indent: &str) -> String {
        let element = format!("cs[{}]", self.rng.pick(&["0", "1", "cnt.n & 1"]));
        let target = if self.rng.chance(50) {
            "cnt.n".to_string()
        } else {
            element
        };
        let step = 1 + self.rng.below(3);
        match self.rng.below(8) {
            0 => format!("{indent}{target} += {step};\n"),
            1 => format!("{indent}{target} *= {step};\n"),
            2 => format!("{indent}{target}++;\n"),
            3 => format!("{indent}--{target};\n"),
            4 => format!("{indent}acc = acc.concat(String({target}++), \",\");\n"),
            5 => format!("{indent}acc = acc.concat(String({target} -= {step}), \",\");\n"),
            _ => {
                let paths: Vec<Name> = self
                    .names
                    .iter()
                    .copied()
                    .filter(|name| name.text.starts_with("h."))
                    .collect();
                if paths.is_empty() {
                    return format!("{indent}acc = acc.concat(String(++{target}), \",\");\n");
                }
                let path = self.rng.pick(&paths);
                let value = self.value_of(path.ty);
                match self.rng.below(3) {
                    0 => format!("{indent}{} ||= {value};\n", path.text),
                    1 => format!("{indent}{} &&= {value};\n", path.text),
                    _ => format!(
                        "{indent}acc = acc.concat(String(({} = {value})), \",\");\n",
                        path.text
                    ),
                }
            }
        }
    }

    /// A statement of profile `deletes` (INT-035) on `d`'s optional `v`:
    /// a `delete` of it (by the property, a literal key, the constant
    /// `DK`, in parentheses, or through the alias `da`) as a statement or
    /// a value, a write of it, a test of it governing statements, and a
    /// read back of it (its value, through `??`, `in`, the count of `d`'s
    /// keys, a spread copy's `in`). (The keys' order is row
    /// `sorted-keys`'.)
    fn delete_statement(&mut self, depth: usize, loops: usize, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let deleted = self.rng.pick(&[
            "delete d.v",
            "delete d[\"v\"]",
            "delete d[DK]",
            "delete (d.v)",
            "delete da.v",
        ]);
        match self.rng.below(9) {
            0 => format!("{indent}{deleted};\n"),
            1 => format!("{indent}acc = acc.concat(String({deleted}), \",\");\n"),
            2 => {
                let value = self.rng.pick(&["0", "2", "-1"]);
                format!("{indent}d.v = {value};\n")
            }
            3 if depth < 3 => {
                let test = self.rng.pick(&[
                    "d.v !== undefined",
                    "d.v === undefined",
                    "typeof d.v === \"number\"",
                    "\"v\" in d",
                ]);
                let then = self.statements(depth + 1, loops, &inner);
                format!("{indent}if ({test}) {{\n{then}{indent}}}\n")
            }
            4 => format!("{indent}acc = acc.concat(String(d.v ?? 9), \",\");\n"),
            5 => format!(
                "{indent}acc = acc.concat(String(d.v !== undefined ? d.v + 1 : -1), \",\");\n"
            ),
            6 => format!("{indent}acc = acc.concat(String(\"v\" in d), \",\");\n"),
            7 => format!("{indent}acc = acc.concat(String(Object.keys(d).length), \",\");\n"),
            _ => format!("{indent}acc = acc.concat(String(\"v\" in {{ ...d }}), \",\");\n"),
        }
    }

    /// A global tested, a setter called, and the global read.
    fn call_between(&mut self, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let index = self.rng.below(self.globals.len());
        let global = self.globals[index];
        let setter = self.rng.below(self.globals.len());
        let test = match global.ty.literals.first() {
            Some(_) if self.rng.chance(50) => {
                let literal = self.rng.pick(global.ty.literals);
                format!("{} !== {literal}", global.text)
            }
            _ if self.rng.chance(50) => {
                let tag = self.rng.pick(TAGS);
                format!("typeof {} === \"{tag}\"", global.text)
            }
            _ => global.text.to_string(),
        };
        let read = match self.rng.below(4) {
            0 if self.profile.coalescing => format!("{} ?? \"d\"", global.text),
            0 | 1 => format!("{} || \"d\"", global.text),
            _ => global.text.to_string(),
        };
        format!(
            "{indent}if ({test}) {{\n{inner}set{setter}();\n{inner}acc = acc.concat(String({read}), \",\");\n{indent}}}\n"
        )
    }

    /// A `number` held at the enum's type, then tested.
    fn enum_hold(&mut self, indent: &str) -> String {
        let Some(number) = self.atom_where(|name| name.ty.text == "number") else {
            return String::new();
        };
        let name = format!("k{}", self.constants);
        self.constants += 1;
        let use_ = match self.rng.below(3) {
            0 => format!("String({name} || \"d\")"),
            1 => format!("String(!{name})"),
            _ => format!("String({name} ? \"t\" : \"f\")"),
        };
        format!(
            "{indent}const {name}: E = {};\n{indent}acc = acc.concat({use_}, \",\");\n",
            number.text
        )
    }

    /// An array held at a wider element type and written through it.
    fn array_hold(&mut self, indent: &str) -> String {
        let n = self.constants;
        self.constants += 1;
        // A string pushed holds the element type; a number does not.
        let pushed = self.rng.pick(&["5", "0", "\"c\""]);
        let inner = format!("{indent}  ");
        format!(
            "{indent}const s{n}: string[] = \"a,b\".split(\",\");\n{indent}const w{n}: (string | number)[] = s{n};\n{indent}w{n}.push({pushed});\n{indent}const p{n} = s{n}.pop();\n{indent}if (p{n} !== undefined) {{\n{inner}acc = acc.concat(String(p{n}.length), \",\");\n{indent}}}\n"
        )
    }
}

/// The `recipe` profile: the shape of program in which INT-006's review
/// (round 6) found most programs of the loop cause. One loop in a
/// function `h` of no return type (three times in four), declared after
/// `main` (seven times in ten, so that `main`'s check infers its return
/// type from another state of the walk); two locals tested by `typeof`
/// and `===`, a guarded body that assigns a third, `w`, from expressions
/// of the two through generic calls, and an assignment of one of the two
/// at the loop's end. No value is `null` at run time (the type has it):
/// `x!` of a `null` stops at the approved check (O-42), which tells
/// nothing of a cause.
struct Recipe {
    rng: Rng,
    names: usize,
    constants: Vec<String>,
}

const RECIPE_PRELUDE: &str = "function id<T>(v: T): T {\n  return v;\n}\nfunction pick<T>(a: T | number, b: T): T {\n  return b;\n}\nfunction first<T>(a: T, b: T): T {\n  return a;\n}\nfunction truthy(v: string | number | null): boolean {\n  return v !== null && v !== 0 && v !== \"\";\n}\n";

impl Recipe {
    fn new(rng: Rng) -> Self {
        Recipe {
            rng,
            names: 0,
            constants: Vec::new(),
        }
    }

    fn literal(&mut self) -> &'static str {
        self.rng
            .pick(&["\"a\"", "\"b\"", "\"\"", "0", "1", "5", "7"])
    }

    fn reference(&mut self) -> &'static str {
        self.rng.pick(&["x", "y"])
    }

    /// A value of type `string | number`.
    fn value(&mut self, depth: usize) -> String {
        let v = self.reference();
        let roll = self.rng.below(if depth < 2 { 25 } else { 21 });
        match roll {
            0 => format!("{v}!"),
            1 => format!("({v} ?? {})", self.literal()),
            2 => format!("({v} || {})", self.literal()),
            3 => format!("({v}! || id({}))", self.literal()),
            4 => format!("({v}! && id({}))", self.literal()),
            5 => format!("(c ? {v}! : {})", self.literal()),
            6 => format!("(b && {v}! ? 1 : \"s\")"),
            7 => format!("(b && !{v} ? 1 : \"s\")"),
            8 => format!("pick({v}!, {})", self.literal()),
            9 => format!("first({v}!, {})", self.literal()),
            10 => format!("id({v}!)"),
            11 => format!("(typeof {v} === \"number\" ? {v} : 0)"),
            12 => format!("(typeof {v} === \"string\" ? {v} : \"t\")"),
            13 => "(x === y ? 1 : 2)".to_string(),
            14 => format!("(!{v} ? 1 : 0)"),
            15 => format!("({v} === null ? \"n\" : {v})"),
            16 => format!("(truthy({v}) ? {v}! : {})", self.literal()),
            17 => "w".to_string(),
            18 if !self.constants.is_empty() => {
                let at = self.rng.below(self.constants.len());
                self.constants[at].clone()
            }
            19 | 20 => self.literal().to_string(),
            21 => format!(
                "({} ? {} : {})",
                self.condition(depth + 1),
                self.value(depth + 1),
                self.value(depth + 1)
            ),
            22 => format!("({} || {})", self.value(depth + 1), self.value(depth + 1)),
            23 => format!("pick({}, {})", self.value(depth + 1), self.value(depth + 1)),
            _ => format!("id({})", self.value(depth + 1)),
        }
    }

    fn condition(&mut self, depth: usize) -> String {
        let v = self.reference();
        let roll = self.rng.below(if depth < 2 { 18 } else { 14 });
        match roll {
            0 => format!("typeof {v} === \"string\""),
            1 => format!("typeof {v} === \"number\""),
            2 => format!("typeof {v} !== \"number\""),
            3 => format!("{v} === null"),
            4 => format!("{v} !== null"),
            5 => "x === y".to_string(),
            6 => "c".to_string(),
            7 => "b".to_string(),
            8 => format!("!{v}"),
            9 => v.to_string(),
            10 => "w === 1".to_string(),
            11 => "typeof w === \"string\"".to_string(),
            12 => format!("truthy({v})"),
            13 => format!("id({v}) === y"),
            14 => format!(
                "{} && {}",
                self.condition(depth + 1),
                self.condition(depth + 1)
            ),
            15 => format!(
                "({} || {})",
                self.condition(depth + 1),
                self.condition(depth + 1)
            ),
            16 => format!("!({})", self.condition(depth + 1)),
            _ => format!("{} === {}", self.value(depth + 1), self.value(depth + 1)),
        }
    }

    fn body(&mut self, indent: &str) -> Vec<String> {
        let mut lines = Vec::new();
        for _ in 0..1 + self.rng.below(3) {
            match self.rng.below(100) {
                0..=34 => {
                    self.names += 1;
                    let name = format!("v{}", self.names);
                    let value = self.value(0);
                    lines.push(format!("{indent}const {name} = {value};"));
                    lines.push(format!("{indent}w = {name};"));
                    self.constants.push(name);
                }
                35..=49 => {
                    let value = self.value(0);
                    lines.push(format!("{indent}w = {value};"));
                }
                50..=69 => {
                    let value = self.value(0);
                    lines.push(format!("{indent}acc = acc.concat(String({value}), \",\");"));
                }
                70..=84 => {
                    let condition = self.condition(0);
                    let value = self.value(0);
                    lines.push(format!("{indent}if ({condition}) {{"));
                    lines.push(format!(
                        "{indent}  acc = acc.concat(String({value}), \";\");"
                    ));
                    lines.push(format!("{indent}}}"));
                }
                _ => {
                    let value = self.value(0);
                    lines.push(format!("{indent}return acc.concat(String({value}));"));
                }
            }
        }
        lines
    }

    fn program(mut self) -> String {
        let annotated = self.rng.chance(25);
        let first = self.rng.chance(30);
        let ret = if annotated { ": string" } else { "" };
        let mut init = || self.rng.pick(&["\"a\"", "5"]);
        let (x, y) = (init(), init());
        let b = self.rng.pick(&["true", "false", "\"q\""]);
        let w = self.rng.pick(&["0", "1", "\"s\""]);
        let bound = 1 + self.rng.below(3);
        let mut h = vec![
            format!("function h(c: boolean){ret} {{"),
            format!("  let x: string | number | null = {x};"),
            format!("  let y: string | number | null = {y};"),
            format!("  let b: boolean | string = {b};"),
            format!("  let w: string | number = {w};"),
            "  let acc = \"\";".to_string(),
            "  let i = 0;".to_string(),
            format!("  while (i < {bound}) {{"),
            "    i = i + 1;".to_string(),
        ];
        if self.rng.chance(50) {
            let tag = self.rng.pick(&["string", "number"]);
            h.push(format!("    if (typeof w === \"{tag}\") {{"));
            h.push("      acc = acc.concat(\"W\");".to_string());
            h.push("    }".to_string());
        }
        let v = self.reference();
        if self.rng.chance(80) {
            let test = self.rng.pick(&[
                "typeof {} === \"string\"",
                "typeof {} === \"number\"",
                "{} === null",
            ]);
            h.push(format!("    if ({}) {{", test.replace("{}", v)));
            h.push("      acc = acc.concat(\"s\");".to_string());
            h.push("    }".to_string());
        }
        let guard = self.rng.pick(&[
            "typeof {} === \"number\"",
            "typeof {} === \"string\"",
            "{} !== null",
            "typeof {} !== \"string\"",
            "c",
            "{}",
        ]);
        h.push(format!("    if ({}) {{", guard.replace("{}", v)));
        h.extend(self.body("      "));
        h.push("    }".to_string());
        self.constants.clear();
        if self.rng.chance(40) {
            h.extend(self.body("    "));
            self.constants.clear();
        }
        let when = self.rng.pick(&["c", "c", "b", "i === 1"]);
        let assigned = self.rng.pick(&["5", "\"ab\"", "w", "i"]);
        h.push(format!("    if ({when}) {{"));
        h.push(format!("      {v} = {assigned};"));
        h.push("    }".to_string());
        if self.rng.chance(30) {
            let other = if v == "x" { "y" } else { "x" };
            let assigned = self.rng.pick(&[v, "w", "i", "\"k\""]);
            h.push(format!("    {other} = {assigned};"));
        }
        h.push("  }".to_string());
        h.push("  return acc.concat(String(w));".to_string());
        h.push("}".to_string());
        let main = [
            "function main(): string {".to_string(),
            "  return h(true).concat(\"|\", h(false));".to_string(),
            "}".to_string(),
        ];
        let parts: Vec<String> = if first {
            h.into_iter().chain(main).collect()
        } else {
            main.into_iter().chain(h).collect()
        };
        format!("{RECIPE_PRELUDE}{}\n", parts.join("\n"))
    }
}
