//! A seeded fuzz of programs with errors (INT-026): random scripts of the
//! constructs the lowering takes (functions, locals, globals, `if`,
//! `while`, calls of the script's functions and of the global scope,
//! members, literals, operators, conditions, narrowed reads, since
//! INT-024 a class's instance and static methods, and since INT-063 a
//! subclass's `super(…)`, its override through `super.m(…)` and the
//! static it inherits), each with
//! one type error injected at a random place. Every one comes back as its
//! whole tree (the front end validates it) with no panic, no failure and
//! no hang, and with the checker's diagnostics alone: those of
//! `submilli-tsc check`, which runs no lowering (I-052), and none of the
//! lowering's.
//!
//! The gate runs `SCRIPTS` scripts from `SEED`; a longer run takes its
//! count and seed from the environment:
//!
//! ```text
//! LOWERING_ERRORS_FUZZ=20000 LOWERING_ERRORS_SEED=7 \
//!   cargo test --release -p submilli-tsc --test lowering_errors_fuzz
//! ```

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

use submilli_front_end::{FileId, Severity};

const SCRIPTS: usize = 200;
const SEED: u64 = 0x1_2026;

/// A xorshift generator: the same scripts from the same seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// The types a value of the scripts has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ty {
    Number,
    String,
    Boolean,
}

impl Ty {
    fn text(self) -> &'static str {
        match self {
            Ty::Number => "number",
            Ty::String => "string",
            Ty::Boolean => "boolean",
        }
    }

    fn all() -> [Ty; 3] {
        [Ty::Number, Ty::String, Ty::Boolean]
    }
}

/// The errors injected, one per script, at the `site`-th place that
/// takes it.
#[derive(Clone, Copy, Debug)]
enum Fault {
    /// A read of a name that is not declared.
    UnresolvedName,
    /// A value of another type than the place's.
    WrongValue,
    /// A call with one argument too many.
    ExtraArgument,
    /// A call with one argument too few.
    MissingArgument,
    /// A member the value does not have.
    MissingMember,
    /// A call of a number.
    NotCallable,
    /// An annotation of a type that is not declared.
    UnresolvedType,
    /// An arithmetic operator on a string.
    StringOperand,
}

const FAULTS: [Fault; 8] = [
    Fault::UnresolvedName,
    Fault::WrongValue,
    Fault::ExtraArgument,
    Fault::MissingArgument,
    Fault::MissingMember,
    Fault::NotCallable,
    Fault::UnresolvedType,
    Fault::StringOperand,
];

/// A function of the script as its calls see it.
struct Function {
    name: String,
    params: Vec<Ty>,
    ret: Ty,
}

/// The writer of one script: its scope, and the place where the fault
/// goes in.
struct Writer<'r> {
    rng: &'r mut Rng,
    fault: Fault,
    /// The places that took the fault so far; the fault goes in at `site`.
    places: usize,
    site: usize,
    functions: Vec<Function>,
    /// While above zero, no place takes the fault: the operands of `+`,
    /// where a string is a concatenation, no error.
    no_fault: usize,
    /// The names in scope with their types, innermost last.
    scope: Vec<(String, Ty)>,
    next_name: usize,
}

impl Writer<'_> {
    /// Whether this place, which takes `fault`, is where the fault goes.
    fn faulty(&mut self, fault: Fault) -> bool {
        if self.no_fault > 0
            || std::mem::discriminant(&fault) != std::mem::discriminant(&self.fault)
        {
            return false;
        }
        let here = self.places == self.site;
        self.places += 1;
        here
    }

    fn fresh(&mut self, prefix: &str) -> String {
        self.next_name += 1;
        format!("{prefix}{}", self.next_name)
    }

    fn annotation(&mut self, ty: Ty) -> String {
        if self.faulty(Fault::UnresolvedType) {
            "Nope".to_string()
        } else {
            ty.text().to_string()
        }
    }

    /// An expression of type `ty`, `depth` levels at most.
    fn expression(&mut self, ty: Ty, depth: usize) -> String {
        if self.faulty(Fault::WrongValue) {
            return match ty {
                Ty::String => "1".to_string(),
                Ty::Number | Ty::Boolean => "\"z\"".to_string(),
            };
        }
        if self.faulty(Fault::UnresolvedName) {
            return "missing".to_string();
        }
        if depth == 0 || self.rng.chance(30) {
            return self.leaf(ty);
        }
        let below = depth - 1;
        match (ty, self.rng.below(6)) {
            (_, 0) if self.rng.chance(25) => self.generic_call(ty, below),
            (_, 0) => self.call(ty, below),
            (_, 1) => {
                let condition = self.expression(Ty::Boolean, below);
                let then = self.expression(ty, below);
                let otherwise = self.expression(ty, below);
                format!("({condition} ? {then} : {otherwise})")
            }
            (Ty::Number, 2) => self.arithmetic(below),
            (Ty::Number, 3) => {
                let text = self.expression(Ty::String, below);
                let member = if self.faulty(Fault::MissingMember) {
                    "nope"
                } else {
                    "length"
                };
                format!("({text}).{member}")
            }
            (Ty::Number, _) => format!(
                "Math.max({}, {})",
                self.leaf(Ty::Number),
                self.leaf(Ty::Number)
            ),
            (Ty::String, 2) => {
                let text = self.expression(Ty::String, below);
                format!("({text}).trim()")
            }
            (Ty::String, 3) => {
                let text = self.expression(Ty::String, below);
                let method = if self.faulty(Fault::MissingMember) {
                    "nope"
                } else {
                    "toUpperCase"
                };
                format!("({text}).{method}()")
            }
            (Ty::String, _) => {
                let text = self.expression(Ty::String, below);
                let index = self.expression(Ty::Number, below);
                format!("({text}).charAt({index})")
            }
            (Ty::Boolean, 2) => {
                // An equality narrows what it compares: of a name, a
                // narrowed read; of a member, a narrowed property, which
                // the lowering takes from INT-019 on.
                let op = ["<", ">", "===", "!=="][self.rng.below(4)];
                let (left, right) = if op.starts_with('<') || op.starts_with('>') {
                    (
                        self.expression(Ty::Number, below),
                        self.expression(Ty::Number, below),
                    )
                } else {
                    (self.leaf(Ty::Number), self.leaf(Ty::Number))
                };
                format!("({left} {op} {right})")
            }
            (Ty::Boolean, 3) => {
                let left = self.expression(Ty::Boolean, below);
                let right = self.expression(Ty::Boolean, below);
                let op = ["&&", "||"][self.rng.below(2)];
                format!("({left} {op} {right})")
            }
            (Ty::Boolean, _) => format!("!{}", self.expression(Ty::Boolean, below)),
        }
    }

    /// A call of the script's generic function, at the argument's type.
    fn generic_call(&mut self, ty: Ty, below: usize) -> String {
        let mut arguments = vec![self.expression(ty, below)];
        if self.faulty(Fault::ExtraArgument) {
            arguments.push("1".to_string());
        }
        if self.faulty(Fault::MissingArgument) {
            arguments.clear();
        }
        format!("id({})", arguments.join(", "))
    }

    /// An arithmetic operator on numbers, or on a string where the fault
    /// goes in.
    fn arithmetic(&mut self, below: usize) -> String {
        // A string with `+` is a concatenation, no error.
        let string_operand = self.faulty(Fault::StringOperand);
        let ops: &[&str] = if string_operand {
            &["-", "*", "%"]
        } else {
            &["+", "-", "*", "%"]
        };
        let op = ops[self.rng.below(ops.len())];
        if op == "+" {
            self.no_fault += 1;
        }
        let left = if string_operand {
            self.expression(Ty::String, below)
        } else {
            self.expression(Ty::Number, below)
        };
        let right = self.expression(Ty::Number, below);
        if op == "+" {
            self.no_fault -= 1;
        }
        format!("({left} {op} {right})")
    }

    /// A literal or a name in scope of type `ty`.
    fn leaf(&mut self, ty: Ty) -> String {
        if self.faulty(Fault::NotCallable) {
            return match ty {
                Ty::Number => "(1)()".to_string(),
                Ty::String => "(\"a\")()".to_string(),
                Ty::Boolean => "(true)()".to_string(),
            };
        }
        let names: Vec<String> = self
            .scope
            .iter()
            .filter(|(_, of)| *of == ty)
            .map(|(name, _)| name.clone())
            .collect();
        if !names.is_empty() && self.rng.chance(60) {
            return names[self.rng.below(names.len())].clone();
        }
        match ty {
            Ty::Number if self.rng.chance(15) => {
                let member = if self.faulty(Fault::MissingMember) {
                    "C"
                } else {
                    ["A", "B"][self.rng.below(2)]
                };
                format!("E.{member}")
            }
            Ty::Number => format!("{}", self.rng.below(100)),
            Ty::String => format!("\"s{}\"", self.rng.below(10)),
            Ty::Boolean => ["true", "false"][self.rng.below(2)].to_string(),
        }
    }

    /// A call of a function of the script that gives `ty`, or a literal
    /// where none does.
    fn call(&mut self, ty: Ty, depth: usize) -> String {
        let candidates: Vec<usize> = self
            .functions
            .iter()
            .enumerate()
            .filter(|(_, function)| function.ret == ty)
            .map(|(index, _)| index)
            .collect();
        if candidates.is_empty() {
            return self.leaf(ty);
        }
        let index = candidates[self.rng.below(candidates.len())];
        let (name, params) = {
            let function = &self.functions[index];
            (function.name.clone(), function.params.clone())
        };
        let mut arguments: Vec<String> = params
            .iter()
            .map(|param| self.expression(*param, depth))
            .collect();
        if self.faulty(Fault::ExtraArgument) {
            arguments.push("1".to_string());
        }
        if !arguments.is_empty() && self.faulty(Fault::MissingArgument) {
            arguments.pop();
        }
        format!("{name}({})", arguments.join(", "))
    }

    /// The statements of a body that returns `ret`, at `indent`.
    fn body(&mut self, ret: Ty, indent: &str, depth: usize) -> String {
        let mut out = String::new();
        let marks = self.scope.len();
        for _ in 0..=self.rng.below(3) {
            match self.rng.below(5) {
                0 | 1 => {
                    let ty = Ty::all()[self.rng.below(3)];
                    let name = self.fresh("v");
                    let keyword = if self.rng.chance(50) { "let" } else { "const" };
                    let mut annotation = if self.rng.chance(50) {
                        format!(": {}", self.annotation(ty))
                    } else {
                        String::new()
                    };
                    let before = self.places;
                    let value = self.expression(ty, 2);
                    // A value that took the fault is of another type: the
                    // name keeps the intended one by an annotation, or a
                    // later `+` of it would be a concatenation, valid and
                    // not lowered, no fault's cascade.
                    if annotation.is_empty() && (before..self.places).contains(&self.site) {
                        annotation = format!(": {}", ty.text());
                    }
                    let _ = writeln!(out, "{indent}{keyword} {name}{annotation} = {value};");
                    self.scope.push((name, ty));
                }
                2 if depth > 0 => {
                    let condition = self.expression(Ty::Boolean, 2);
                    let inner = self.body(ret, &format!("{indent}  "), depth - 1);
                    let _ = writeln!(out, "{indent}if ({condition}) {{\n{inner}{indent}}}");
                }
                3 if depth > 0 => {
                    let counter = self.fresh("i");
                    let _ = writeln!(out, "{indent}let {counter} = 0;");
                    let limit = self.expression(Ty::Number, 1);
                    let _ = writeln!(
                        out,
                        "{indent}while ({counter} < {limit}) {{\n{indent}  {counter} = {counter} + 1;\n{indent}}}"
                    );
                }
                _ => {
                    let ty = Ty::all()[self.rng.below(3)];
                    let value = self.expression(ty, 2);
                    let _ = writeln!(out, "{indent}console.log({value});");
                }
            }
        }
        let value = self.expression(ret, 2);
        let _ = writeln!(out, "{indent}return {value};");
        self.scope.truncate(marks);
        out
    }

    /// A class of an instance method and a static method of generated
    /// bodies, where the fault may be too, called from `main` (on a new
    /// instance, through the class: each a "function" of the writer).
    fn class(&mut self) -> String {
        let class = self.fresh("K");
        let mut members = String::from("  constructor(public p: number) {}\n");
        // The instance method's and the static method's name, parameters
        // and result, for a subclass.
        let mut methods: Vec<(String, Vec<String>, Vec<Ty>, Ty)> = Vec::new();
        for (kind, instance) in [("", true), ("static ", false)] {
            let name = self.fresh("m");
            let params: Vec<Ty> = (0..self.rng.below(3))
                .map(|_| Ty::all()[self.rng.below(3)])
                .collect();
            let ret = Ty::all()[self.rng.below(3)];
            let marks = self.scope.len();
            let mut signature = Vec::new();
            for param in &params {
                let param_name = self.fresh("p");
                let annotation = self.annotation(*param);
                signature.push(format!("{param_name}: {annotation}"));
                self.scope.push((param_name, *param));
            }
            let body = self.body(ret, "    ", 2);
            self.scope.truncate(marks);
            let _ = writeln!(
                members,
                "  {kind}{name}({}): {} {{\n{body}  }}",
                signature.join(", "),
                ret.text()
            );
            methods.push((name.clone(), signature.clone(), params.clone(), ret));
            let called = if instance {
                format!("new {class}(1).{name}")
            } else {
                format!("{class}.{name}")
            };
            self.functions.push(Function {
                name: called,
                params,
                ret,
            });
        }
        let mut out = format!("class {class} {{\n{members}}}\n");
        // A subclass, half the time (INT-063): its constructor calls
        // `super(…)`, its override the base's method through `super`, and
        // the base's static is called through it.
        if self.rng.chance(50)
            && let [(method, signature, params, ret), (sm, _, sm_params, sm_ret)] =
                methods.as_slice()
        {
            let sub = format!("{class}D");
            let names: Vec<&str> = signature
                .iter()
                .filter_map(|parameter| parameter.split(':').next())
                .collect();
            let _ = writeln!(
                out,
                "class {sub} extends {class} {{\n  constructor() {{\n    super(2);\n  }}\n  {method}({}): {} {{\n    return super.{method}({});\n  }}\n}}",
                signature.join(", "),
                ret.text(),
                names.join(", ")
            );
            self.functions.push(Function {
                name: format!("new {sub}().{method}"),
                params: params.clone(),
                ret: *ret,
            });
            self.functions.push(Function {
                name: format!("{sub}.{sm}"),
                params: sm_params.clone(),
                ret: *sm_ret,
            });
        }
        out
    }

    /// A function that narrows a parameter of a union type.
    /// A function that narrows a parameter of a union type, and one that
    /// may be `undefined` with `??` and `!`.
    fn narrowing(&mut self, name: &str) -> String {
        let marks = self.scope.len();
        self.scope.push(("x".to_string(), Ty::Number));
        let number = self.expression(Ty::Number, 1);
        self.scope.pop();
        self.scope.push(("x".to_string(), Ty::String));
        // An operand of `+`: a fault of a string there is a concatenation.
        self.no_fault += 1;
        let text = self.expression(Ty::Number, 1);
        self.no_fault -= 1;
        self.scope.truncate(marks);
        let fallback = self.expression(Ty::Number, 1);
        let asserted = if self.faulty(Fault::UnresolvedName) {
            "missing"
        } else {
            "u"
        };
        let condition = if self.faulty(Fault::WrongValue) {
            "u === \"z\""
        } else {
            "u === undefined"
        };
        format!(
            "function {name}(x: number | string, u: number | undefined): number {{\n  if (typeof x === \"number\") {{\n    return {number};\n  }}\n  if ({condition}) {{\n    return (u ?? {fallback});\n  }}\n  return {text} + {asserted}!;\n}}\n"
        )
    }
}

/// Script `index` of the run from `seed` with the fault injected in it,
/// the fault, and the same script without it.
fn script(seed: u64, index: usize) -> (String, Fault, String) {
    let base = (seed
        ^ u64::try_from(index)
            .unwrap()
            .wrapping_mul(0x9E37_79B9_7F4A_7C15))
        | 1;
    let mut picker = Rng(base.rotate_left(17) | 1);
    let fault = FAULTS[picker.below(FAULTS.len())];
    // Two passes: the first counts the places that take the fault, the
    // second puts it in one of them.
    let write = |rng: &mut Rng, site: usize| -> (String, usize) {
        let mut writer = Writer {
            rng,
            fault,
            places: 0,
            site,
            functions: Vec::new(),
            no_fault: 0,
            scope: Vec::new(),
            next_name: 0,
        };
        let mut out =
            String::from("enum E {\n  A,\n  B,\n}\nfunction id<T>(x: T): T {\n  return x;\n}\n");
        let globals = writer.rng.below(3);
        for _ in 0..globals {
            let ty = Ty::all()[writer.rng.below(3)];
            let name = writer.fresh("g");
            let value = writer.expression(ty, 1);
            let annotation = writer.annotation(ty);
            let _ = writeln!(out, "let {name}: {annotation} = {value};");
            writer.scope.push((name, ty));
        }
        for _ in 0..=writer.rng.below(3) {
            let name = writer.fresh("f");
            let params: Vec<Ty> = (0..writer.rng.below(3))
                .map(|_| Ty::all()[writer.rng.below(3)])
                .collect();
            let ret = Ty::all()[writer.rng.below(3)];
            let marks = writer.scope.len();
            let mut signature = Vec::new();
            for param in &params {
                let param_name = writer.fresh("p");
                let annotation = writer.annotation(*param);
                signature.push(format!("{param_name}: {annotation}"));
                writer.scope.push((param_name, *param));
            }
            let body = writer.body(ret, "  ", 2);
            writer.scope.truncate(marks);
            let _ = writeln!(
                out,
                "function {name}({}): {} {{\n{body}}}",
                signature.join(", "),
                ret.text()
            );
            writer.functions.push(Function { name, params, ret });
        }
        // A class (INT-024), half the time.
        if writer.rng.chance(50) {
            out.push_str(&writer.class());
        }
        let narrowing = writer.fresh("n");
        out.push_str(&writer.narrowing(&narrowing));
        let main = writer.body(Ty::Number, "  ", 1);
        let _ = writeln!(out, "function main(): number {{\n{main}}}");
        (out, writer.places)
    };
    // The same choices up to the place of the fault, in both passes.
    let (clean, places) = write(&mut Rng(base), usize::MAX);
    let site = if places == 0 { 0 } else { picker.below(places) };
    let (text, _) = write(&mut Rng(base), site);
    (text, fault, clean)
}

fn env_number(name: &str) -> Option<u64> {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
}

/// The checker's diagnostics of each file of `dir`, as
/// `submilli-tsc check --json` gives them: (message, start, end).
fn checker_diagnostics(
    dir: &PathBuf,
    files: &[String],
) -> BTreeMap<String, Vec<(String, u64, u64)>> {
    let mut by_file: BTreeMap<String, Vec<(String, u64, u64)>> = BTreeMap::new();
    for chunk in files.chunks(500) {
        let mut args = vec!["check".to_string(), "--json".to_string()];
        args.extend(chunk.iter().cloned());
        let output = Command::new(env!("CARGO_BIN_EXE_submilli-tsc"))
            .args(&args)
            .current_dir(dir)
            .output()
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        for diagnostic in json["diagnostics"].as_array().unwrap() {
            let span = &diagnostic["span"];
            by_file
                .entry(span["file"].as_str().unwrap().to_string())
                .or_default()
                .push((
                    diagnostic["message"].as_str().unwrap().to_string(),
                    span["start"].as_u64().unwrap(),
                    span["end"].as_u64().unwrap(),
                ));
        }
    }
    by_file
}

#[test]
fn the_scripts_without_their_faults_are_constructs_the_lowering_takes() {
    // The generator's own check: a script without its fault has no
    // refusal of the lowering's, so that one with it is held to none.
    let count =
        env_number("LOWERING_ERRORS_FUZZ").map_or(SCRIPTS, |count| usize::try_from(count).unwrap());
    let seed = env_number("LOWERING_ERRORS_SEED").unwrap_or(SEED);
    let mut failures = Vec::new();
    for index in 0..count {
        let (_, _, clean) = script(seed, index);
        let checked = common::check_script(&clean, FileId(0)).unwrap();
        if let Some(refusal) = checked
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.message.starts_with("this compiler cannot lower"))
        {
            failures.push(format!("{}\n{clean}", refusal.message));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn random_scripts_with_an_error_come_back_whole_with_the_checkers_diagnostics() {
    let count =
        env_number("LOWERING_ERRORS_FUZZ").map_or(SCRIPTS, |count| usize::try_from(count).unwrap());
    let seed = env_number("LOWERING_ERRORS_SEED").unwrap_or(SEED);
    let dir = std::env::temp_dir().join(format!("submilli-tsc-fuzz-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let scripts: Vec<(String, String, Fault)> = (0..count)
        .map(|index| {
            let (text, fault, _) = script(seed, index);
            (format!("s{index}.ts"), text, fault)
        })
        .collect();
    for (name, text, _) in &scripts {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let names: Vec<String> = scripts.iter().map(|(name, ..)| name.clone()).collect();
    let oracle = checker_diagnostics(&dir, &names);
    let mut failures = Vec::new();
    let mut with_errors = 0;
    for (name, text, fault) in &scripts {
        let expected = oracle.get(name).cloned().unwrap_or_default();
        let checked = match common::check_script(text, FileId(0)) {
            Ok(checked) => checked,
            Err(error) => {
                failures.push(format!("{name} ({fault:?}): {error:?}\n{text}"));
                continue;
            }
        };
        if checked
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
        {
            with_errors += 1;
        }
        let found: Vec<(String, u64, u64)> = checked
            .diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.message.clone(),
                    u64::from(diagnostic.span.start),
                    u64::from(diagnostic.span.end),
                )
            })
            .collect();
        if found != expected {
            failures.push(format!(
                "{name} ({fault:?}): {found:#?}\nthe checker's: {expected:#?}\n{text}"
            ));
        }
    }
    if failures.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(
        failures.is_empty(),
        "{} of {count} scripts (seed {seed}):\n{}",
        failures.len(),
        failures
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n\n")
    );
    // Nearly every script has its error: a fault some script has no place
    // for leaves it whole.
    assert!(with_errors * 10 >= count * 8, "{with_errors} of {count}");
}
