//! Shared helpers of the facade's integration tests.

#![allow(dead_code, clippy::unwrap_used)]

use submilli_front_end::compiler_error::CompileError;
use submilli_front_end::{
    CheckedScript, Diagnostic, FileId, FrontEnd, MangledName, ModulePath, PackageDeclaration,
    PackageModule, PackageRequest, PackageSurface, ScriptRequest, Sources, TypedAst, mangle,
};
use submilli_tsc::{Feature, FeaturedFrontEnd, Features};

/// The features this build has, and `delete`, which the product has off
/// (PRF-366): the rules that read a `delete` run where it is on.
pub const WITH_DELETE: Features = Features::BUILT.with(Feature::Delete);

pub mod constructor_values;
pub mod empties;
pub mod rows;
#[path = "../../src/time_limits.rs"]
pub mod time_limits;

/// The runtime's prelude, host and standard-library declarations at the
/// contract pin (`declarations/`, kept equal to upstream's by the parity
/// harness), which upstream's callers pass to inference with their own. In
/// the test target `callable_errors`, which runs the tests of other targets
/// too, the prelude's `Error` classes are values as well
/// ([`constructor_values`]).
pub fn runtime() -> Vec<PackageDeclaration> {
    runtime_of(env!("CARGO_CRATE_NAME") == "callable_errors")
}

/// [`runtime`], where `are_errors_values` with the constructors of the
/// prelude's `Error` classes as values.
pub fn runtime_of(are_errors_values: bool) -> Vec<PackageDeclaration> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("declarations");
    let mut declarations = Vec::new();
    for group in ["prelude", "host", "stdlib"] {
        let mut files: Vec<_> = std::fs::read_dir(dir.join(group))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let json = std::fs::read_to_string(file).unwrap();
            let mut declaration = serde_json::from_str(&json).unwrap();
            if are_errors_values && group == "prelude" {
                declaration = constructor_values::with_constructor_values(declaration);
            }
            declarations.push(serde_json::from_value(declaration).unwrap());
        }
    }
    declarations
}

/// The runtime's declarations in the groups a request takes them:
/// the prelude, the host packages and the standard library.
pub fn runtime_groups() -> [Vec<PackageDeclaration>; 3] {
    let mut declarations = runtime();
    let stdlib = declarations.split_off(3);
    let host = declarations.split_off(1);
    [declarations, host, stdlib]
}

/// Asserts the verdict of each of `cases`, a line `//// <verdict>: <what it tries>`
/// and its program: `ok`, a program that compiles to the `TypedAst`, or the one
/// code of its errors. `pin` mode has no error in any. The feature `delete` is on
/// ([`WITH_DELETE`]).
pub fn check_verdicts(cases: &str) {
    verdicts(cases, true);
}

/// [`check_verdicts`] of programs that loop over an `Iterator`, which has no
/// `[Symbol.iterator]` in the runtime's library: `pin` mode, whose own library
/// has it, is not asked.
pub fn check_verdicts_of_iterators(cases: &str) {
    verdicts(cases, false);
}

fn verdicts(cases: &str, is_pin_asked: bool) {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let mut wrong = Vec::new();
    for case in cases.split("//// ").skip(1) {
        let (head, source) = case.split_once('\n').expect("a program");
        let (wanted, _) = head.split_once(": ").expect("a verdict");
        if is_pin_asked {
            let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
            assert!(pin.is_empty(), "{head}\n{source}\n{pin:#?}");
        }
        let found = submilli_tsc::oracle::check_submilli_with(WITH_DELETE, source, &request)
            .unwrap()
            .expect("no syntax error");
        let mut codes: Vec<String> = found.iter().map(|one| one.code.to_string()).collect();
        codes.dedup();
        if wanted == "ok" && codes.is_empty() {
            let (_, lowered) = typecheck_to_typed_ast(source, FileId(4));
            assert!(lowered.is_empty(), "{head}\n{source}\n{lowered:#?}");
        } else if codes != [wanted] {
            wrong.push(format!("{head}\n{source}{found:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [`check_verdicts`], each of the one module of a package; `pin` mode is not asked.
pub fn check_verdicts_of_package(cases: &str) {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let mut wrong = Vec::new();
    for case in cases.split("//// ").skip(1) {
        let (head, source) = case.split_once('\n').expect("a program");
        let (wanted, _) = head.split_once(": ").expect("a verdict");
        let mut sources = Sources::new();
        let path = ModulePath::from("lib");
        let file = sources.add("lib", source).unwrap();
        let modules = [PackageModule { path: &path, file }];
        let request = PackageRequest {
            name: "@acme/guards",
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
        let found = submilli_tsc::oracle::check_submilli_package_with(WITH_DELETE, &request)
            .unwrap()
            .unwrap_or_else(|| panic!("a syntax error: {head}"));
        let mut codes: Vec<String> = found.iter().map(|one| one.code.to_string()).collect();
        codes.dedup();
        let is_wanted = if wanted == "ok" {
            codes.is_empty()
        } else {
            codes == [wanted]
        };
        if !is_wanted {
            wrong.push(format!("{head}\n{source}{found:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `source` through `TscFrontEnd` as the engine runs a front end, against
/// the runtime's declarations, with every feature on (the lowering's tests
/// read the forms the gate rejects while a feature is off, D-857): the
/// checked script, or the compile's error with a limit's span cut to its
/// first line, as the engine's entry points cut it.
pub fn check_script(source: &str, file: FileId) -> Result<CheckedScript, CompileError> {
    check_script_with(Features::ALL, source, file)
}

/// [`check_script`] with the features `features` on.
pub fn check_script_with(
    features: Features,
    source: &str,
    file: FileId,
) -> Result<CheckedScript, CompileError> {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    FeaturedFrontEnd(features)
        .parse_script(source.to_string(), file)
        .check(&request)
        .map_err(|error| {
            error.with_limit_span_cut(|span_file| (span_file == file).then_some(source))
        })
}

/// The checker's own diagnostics of the script `source`, with their hints, by
/// no rule after the check and no lowering (`oracle::check_alone`).
pub fn check_alone(source: &str) -> Vec<submilli_tsc::diagnostic::Diagnostic> {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    submilli_tsc::oracle::check_alone(source, &request).expect("a program the check ends of")
}

/// [`check_script`]'s tree and every diagnostic: the whole tree of a script
/// with errors too (INT-026), and an empty tree where the check has none
/// (a syntax error, a limit), with the error's diagnostics.
pub fn typecheck_to_typed_ast(source: &str, file: FileId) -> (TypedAst, Vec<Diagnostic>) {
    let (typed_ast, mut diagnostics) = match check_script(source, file) {
        Ok(checked) => (checked.typed_ast, checked.diagnostics),
        Err(error) => (TypedAst::new(), error.into_diagnostics(file)),
    };
    if TRUSTS_GUARDS.get() {
        diagnostics.retain(|diagnostic| !is_unkept_predicate(&diagnostic.message));
    }
    if ASSERTS_FIELDS.get() {
        diagnostics.retain(|diagnostic| diagnostic.message != ASSERTED_FIELD);
    }
    (typed_ast, diagnostics)
}

/// [`check_script`]'s diagnostics, errors included, or its error where the
/// check has no tree.
pub fn typecheck_checked(source: &str, file: FileId) -> Result<Vec<Diagnostic>, CompileError> {
    check_script(source, file).map(|checked| checked.diagnostics)
}

/// The ids a node's `Debug` names after `prefix` (`ExprId(` or
/// `StmtId(`): its children of that arena.
fn ids_named(debug: &str, prefix: &str) -> Vec<u32> {
    debug
        .match_indices(prefix)
        .filter_map(|(at, _)| {
            let digits: String = debug[at + prefix.len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().ok()
        })
        .collect()
}

/// The placeholders of `typed_ast` (INT-026) that are in the tree: its
/// expressions of `null` typed `Type::Error` reached from the top-level
/// statements and the functions' bodies, by their spans. A walk that a
/// placeholder replaced leaves its nodes in the arena, which no root
/// reaches; they are not counted.
pub fn placeholders(typed_ast: &TypedAst) -> Vec<submilli_front_end::Span> {
    use submilli_front_end::{ExprId, StmtId};
    let mut statements: Vec<u32> = typed_ast
        .top_level_statements
        .iter()
        .map(|id| id.0)
        .collect();
    statements.extend(typed_ast.functions.iter().map(|function| function.body.0));
    // A class's bodies and its fields' initializers (INT-024).
    statements.extend(typed_ast.class_body_roots().iter().map(|body| body.0));
    let mut expressions: Vec<u32> = typed_ast
        .class_field_initializers()
        .iter()
        .map(|initializer| initializer.0)
        .collect();
    let mut seen_statements = std::collections::BTreeSet::new();
    let mut seen_expressions = std::collections::BTreeSet::new();
    let mut found = Vec::new();
    loop {
        if let Some(id) = statements.pop() {
            if seen_statements.insert(id) {
                let debug = format!("{:?}", typed_ast.try_stmt(StmtId(id)).unwrap().kind);
                statements.extend(ids_named(&debug, "StmtId("));
                expressions.extend(ids_named(&debug, "ExprId("));
            }
            continue;
        }
        let Some(id) = expressions.pop() else {
            break;
        };
        if !seen_expressions.insert(id) {
            continue;
        }
        let expr = typed_ast.try_expr(ExprId(id)).unwrap();
        if matches!(
            expr.kind,
            submilli_front_end::typed_ast::TypedExprKind::Null
        ) && expr.ty == submilli_front_end::Type::Error
        {
            found.push((id, expr.span));
        }
        let debug = format!("{:?}", expr.kind);
        statements.extend(ids_named(&debug, "StmtId("));
        expressions.extend(ids_named(&debug, "ExprId("));
    }
    found.sort_by_key(|(id, _)| *id);
    found.into_iter().map(|(_, span)| span).collect()
}

/// A call's predicate as [`described_calls`] writes it: ` [<kind> of
/// <parameter index or this>: <asserted type>]`, or nothing.
fn described_predicate(predicate: Option<&submilli_front_end::TypePredicate>) -> String {
    let Some(predicate) = predicate else {
        return String::new();
    };
    let subject = match predicate.subject {
        submilli_front_end::PredicateSubject::Parameter => predicate.parameter_index.to_string(),
        submilli_front_end::PredicateSubject::This => "this".to_string(),
    };
    format!(
        " [{:?} of {subject}: {}]",
        predicate.kind, predicate.asserted_type
    )
}

/// The calls of `typed_ast` of a function or of a method, in the order
/// they were made, each as a text of what the tree says of it: the
/// callee (a function's mangled name; a method's interface and member),
/// the type arguments it passes (`<…>`, of a generic call), its
/// arguments (their number, or, of a generic call, whether each sits in
/// the erased slot: `boxed` or `plain`), the cast of its result (`as …`),
/// its predicate (`[<kind> of <parameter>: <type>]`) and its type.
pub fn described_calls(typed_ast: &TypedAst) -> Vec<String> {
    use submilli_front_end::typed_ast::{GenericArgument, TypedExprKind};
    use submilli_front_end::{ExprId, Member, Type, TypePredicate};
    let types = |types: &[Type]| {
        types
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let flags = |args: &[GenericArgument]| {
        args.iter()
            .map(|arg| if arg.is_generic { "boxed" } else { "plain" })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let cast = |cast: &Option<Type>| match cast {
        Some(ty) => format!(" as {ty}"),
        None => String::new(),
    };
    let guard = |predicate: &Option<Box<TypePredicate>>| described_predicate(predicate.as_deref());
    let member = |member: &Member| match member {
        Member::Named(name) => name.name.clone(),
        Member::CallSignature(_) => "(call)".to_string(),
        Member::ConstructSignature(_) => "(new)".to_string(),
    };
    (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let expr = typed_ast
                .try_expr(ExprId(u32::try_from(index).ok()?))
                .ok()?;
            let call = match &expr.kind {
                TypedExprKind::Call {
                    mangled,
                    args,
                    type_predicate,
                } => format!(
                    "{}({}){}",
                    mangled.as_str(),
                    args.len(),
                    guard(type_predicate)
                ),
                TypedExprKind::GenericCall {
                    mangled,
                    type_args,
                    args,
                    return_cast,
                    type_predicate,
                } => format!(
                    "{}<{}>({}){}{}",
                    mangled.as_str(),
                    types(type_args),
                    flags(args),
                    cast(return_cast),
                    guard(type_predicate)
                ),
                TypedExprKind::MethodCall {
                    iface,
                    member: called,
                    args,
                    type_predicate,
                    ..
                } => format!(
                    "{}.{}({}){}",
                    iface.as_str(),
                    member(called),
                    args.len(),
                    guard(type_predicate)
                ),
                TypedExprKind::GenericMethodCall {
                    iface,
                    member: called,
                    type_args,
                    args,
                    return_cast,
                    type_predicate,
                    ..
                } => format!(
                    "{}.{}<{}>({}){}{}",
                    iface.as_str(),
                    member(called),
                    types(type_args),
                    flags(args),
                    cast(return_cast),
                    guard(type_predicate)
                ),
                _ => return None,
            };
            Some(format!("{call}: {}", expr.ty))
        })
        .collect()
}

/// The note of a refusal of a construct a Cargo feature lets through
/// (PRF-001, D-859): `construct` as the note names it, and the feature;
/// for `class-values`, whose nodes the runtime's contract has, that this
/// compiler does not lower it yet.
pub fn runtime_note(construct: &str, feature: &str) -> String {
    let what = if feature == "class-values" {
        format!("this compiler does not lower {construct} yet (owner EXT-001)")
    } else {
        format!("the runtime does not run {construct} yet")
    };
    format!(
        "{what}: the Cargo feature `{feature}` lifts this compiler's rejection only (`docs/divergences.md` §3)"
    )
}

/// `diagnostic` with [`runtime_note`] of `construct` and `feature` after its
/// help.
pub fn with_runtime_note(mut diagnostic: Diagnostic, construct: &str, feature: &str) -> Diagnostic {
    diagnostic.help.push(runtime_note(construct, feature));
    diagnostic
}

/// The note of a refusal for a `symbol` (INT-461, `lowering/types.rs`
/// `Cause`).
pub const OF_SYMBOL: &str = "`symbol` has no form in the runtime's typed AST (row `symbols`, the Cargo feature `symbols`: its contract form is EXT-001's); use a string";

/// The note of a refusal for a class's value or a constructor type.
pub const OF_CLASS_VALUE: &str = "a constructor type, or the type of a class's own value (`typeof C`), has no form in the runtime's typed AST (row `construct-signatures`, the operator's O-64: its contract form is EXT-001's); pass a function that makes the instance (`() => C`)";

/// The note of a refusal for a call signature beside other members.
pub const OF_FUNCTION_WITH_MEMBERS: &str = "a call signature beside other members (`{ (): void; p: number }`) has no form in the runtime's typed AST (row `function-expando`, the operator's O-84: its contract form is EXT-001's); declare an interface of the fields with the function as a method beside them, or a function type of the call signature alone";

/// `diagnostic` with the note `note` at its own place.
pub fn with_note(mut diagnostic: Diagnostic, note: &str) -> Diagnostic {
    diagnostic.notes.push((diagnostic.span, note.to_string()));
    diagnostic
}

/// The end of row `method-slot-write`'s message (STC0078, PRF-024,
/// D-949): every write to a method is the row's error.
pub const METHOD_WRITE: &str = "a write to a method is excluded from this language profile.";

/// `diagnostics` of `source` without row `method-slot-write`'s errors,
/// which TypeScript does not make and the lowering does not read (the
/// program is lowered as without them, D-949): asserts that they are at
/// each write's text of `writes`, in order.
pub fn without_method_writes(
    source: &str,
    diagnostics: Vec<Diagnostic>,
    writes: &[&str],
) -> Vec<Diagnostic> {
    let (methods, others): (Vec<Diagnostic>, Vec<Diagnostic>) = diagnostics
        .into_iter()
        .partition(|diagnostic| diagnostic.message.ends_with(METHOD_WRITE));
    let at: Vec<&str> = methods
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            source.get(start..end).unwrap_or("")
        })
        .collect();
    assert_eq!(at, writes, "{source}");
    others
}

/// [`typecheck_to_typed_ast`] of a program that writes a method, which
/// TypeScript accepts and row `method-slot-write` rejects (the program is
/// lowered all the same, D-235): its tree and its other diagnostics, the
/// row's errors asserted at each write's text of `writes`, in order.
pub fn typecheck_writing_methods(
    source: &str,
    file: FileId,
    writes: &[&str],
) -> (TypedAst, Vec<Diagnostic>) {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, file);
    (
        typed_ast,
        without_method_writes(source, diagnostics, writes),
    )
}

/// [`typecheck_writing_through_unions`] of a program that also writes a
/// method through a union (rows `union-member-write` and
/// `method-slot-write`, each error asserted at its writes' texts).
pub fn typecheck_writing_methods_through_unions(
    source: &str,
    file: FileId,
    unions: &[&str],
    methods: &[&str],
) -> (TypedAst, Vec<Diagnostic>) {
    let (typed_ast, others) = typecheck_writing_through_unions(source, file, unions);
    (typed_ast, without_method_writes(source, others, methods))
}

/// The end of row `union-member-write`'s message (STC0075, PRF-021,
/// D-935): every write through a union is the row's error.
pub const UNION_WRITE: &str = "a write through a union is excluded from this language profile.";

/// [`typecheck_to_typed_ast`] of a program that writes through a union,
/// which TypeScript accepts and row `union-member-write` rejects (the
/// program is lowered all the same, D-235): its tree and its other
/// diagnostics. Asserts that it has the row's error, at each write's text
/// of `writes`, in order.
pub fn typecheck_writing_through_unions(
    source: &str,
    file: FileId,
    writes: &[&str],
) -> (TypedAst, Vec<Diagnostic>) {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, file);
    let (unions, others): (Vec<Diagnostic>, Vec<Diagnostic>) = diagnostics
        .into_iter()
        .partition(|diagnostic| diagnostic.message.ends_with(UNION_WRITE));
    let at: Vec<&str> = unions
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            source.get(start..end).unwrap_or("")
        })
        .collect();
    assert_eq!(at, writes, "{source}");
    (typed_ast, others)
}

/// The words each message of the rows about narrowing has (STC0079,
/// PRF-028, D-989).
pub const UNNARROWED: &str = "' here, this language profile '";

/// [`typecheck_to_typed_ast`] of a program that reads a getter, an element
/// or a path narrowed by a predicate's call at its narrowed type, which
/// TypeScript accepts and rows `getter-narrowing` and
/// `stable-predicate-reference` reject (the program is lowered all the
/// same, D-235): its tree and its other diagnostics. Asserts that it has a
/// row's error at each read's text of `reads`, in order.
pub fn typecheck_reading_unnarrowed(
    source: &str,
    file: FileId,
    reads: &[&str],
) -> (TypedAst, Vec<Diagnostic>) {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, file);
    let (unnarrowed, others): (Vec<Diagnostic>, Vec<Diagnostic>) = diagnostics
        .into_iter()
        .partition(|diagnostic| diagnostic.message.contains(UNNARROWED));
    let at: Vec<&str> = unnarrowed
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            source.get(start..end).unwrap_or("")
        })
        .collect();
    assert_eq!(at, reads, "{source}");
    (typed_ast, others)
}

/// The tree of a program with no other diagnostic than those of
/// [`typecheck_reading_unnarrowed`] at `reads`.
pub fn lowered_reading_unnarrowed(source: &str, file: FileId, reads: &[&str]) -> TypedAst {
    let (typed_ast, others) = typecheck_reading_unnarrowed(source, file, reads);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// Whether `message` is of an error of the rows that hold a function to the
/// type predicate it writes (`user-predicates`, `guard-false-branch` and
/// `assertion-predicates`; STC0082 to STC0084, PRF-006, D-1012).
pub fn is_unkept_predicate(message: &str) -> bool {
    [
        "the guard says `",
        "the function says `",
        "the predicate `",
        "one of these guards is called",
    ]
    .iter()
    .any(|start| message.starts_with(start))
}

std::thread_local! {
    /// Whether the test running trusts its programs' guards
    /// ([`trusting_guards`]).
    static TRUSTS_GUARDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While it lives, [`typecheck_to_typed_ast`] leaves out the errors of the
/// rows of [`is_unkept_predicate`].
pub struct TrustingGuards(());

impl Drop for TrustingGuards {
    fn drop(&mut self) {
        TRUSTS_GUARDS.set(false);
    }
}

/// For a test of what the lowering makes of a value a predicate narrowed,
/// whose functions do not keep the predicates they write (`isG(): this is G
/// { return true; }`): TypeScript accepts them, the rows of
/// [`is_unkept_predicate`] reject them, and the lowering lowers them all the
/// same (D-235), which the test holds. `predicate_rules.rs` tests the rows'
/// errors.
#[must_use]
pub fn trusting_guards() -> TrustingGuards {
    TRUSTS_GUARDS.set(true);
    TrustingGuards(())
}

/// Row `definite-assignment-field`'s error (STC0063, PRF-158) at a class
/// field's `!`.
pub const ASSERTED_FIELD: &str =
    "A definite assignment assertion on a class field is excluded from this language profile.";

std::thread_local! {
    /// Whether the test running declares fields `x!: T`
    /// ([`asserting_fields`]).
    static ASSERTS_FIELDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While it lives, [`typecheck_to_typed_ast`] leaves out the errors at
/// [`ASSERTED_FIELD`].
pub struct AssertingFields(());

impl Drop for AssertingFields {
    fn drop(&mut self) {
        ASSERTS_FIELDS.set(false);
    }
}

/// For a test of what the lowering makes of a class with a field `x!: T`,
/// which has no initializer: TypeScript accepts it, row
/// `definite-assignment-field` rejects it, and the lowering lowers it all the
/// same (D-235), which the test holds. `declaration_rules.rs` tests the row's
/// errors.
#[must_use]
pub fn asserting_fields() -> AssertingFields {
    ASSERTS_FIELDS.set(true);
    AssertingFields(())
}

/// Whether `rule` is a row whose errors the lowering reports: a refusal of
/// what it does not lower yet, or a cast no run-time test checks (rows
/// `cast-erased` and `cast-targets`, PRF-006, D-1013), which tests of the
/// checks before it leave out.
pub fn is_lowerings(rule: Option<&str>) -> bool {
    matches!(rule, Some("not-lowered" | "cast-erased" | "cast-targets"))
}

/// Whether `rule` is a row of PRF-008 that a program of another row's tests
/// may break beside it: a `this` parameter (O-60), or an interface merged
/// with a class (O-73). `class_declaration_rules.rs` tests them.
pub fn is_class_declarations(rule: Option<&str>) -> bool {
    matches!(rule, Some("this-outside-class" | "interface-merging"))
}

/// Row `this-outside-class`' error (STC0113) at a `this` parameter.
pub const THIS_PARAMETER: &str = "a `this` parameter is not supported: the function runs with any `this` once it is read off its object";

/// Row `this-outside-class`' error (STC0113) at a `this` outside a class.
pub const THIS_OUTSIDE_CLASS: &str =
    "`this` is only valid inside a class method or constructor body";

/// Row `default-exports`' error (STC0115) at an `export default`.
pub const DEFAULT_EXPORT: &str = "`export default` is not supported";

/// Row `default-exports`' error (STC0115) at an export named `default`.
pub const EXPORT_AS_DEFAULT: &str =
    "an export of the name `default` is a default export, which is not supported";

/// Row `interface-merging`'s error (STC0114) at an interface merged with
/// the class `name`.
pub fn merged_with_class(name: &str) -> String {
    format!("the class `{name}` cannot merge with an interface of its name")
}

/// Row `static-field-init`'s error (STC0116) at the static field `name` of
/// no initializer.
pub fn static_without_value(name: &str) -> String {
    format!("the static field `{name}` must be initialized")
}

/// Row `static-field-init`'s error (STC0116) at the optional static field
/// `name`.
pub fn static_optional(name: &str) -> String {
    format!("the static field `{name}` cannot be optional")
}

/// Row `setter-only-read`'s error (STC0118) at a read of the setter `name`.
pub fn write_only(name: &str) -> String {
    format!("property `{name}` is write-only (no getter)")
}

/// The message of a cast to `target`, which no run-time test checks (rows
/// `cast-erased` and `cast-targets`, STC0085 and STC0086).
pub fn untested_cast(target: &str) -> String {
    format!("a cast to `{target}` cannot be checked at run time")
}

/// The name of what the lowering makes beside the static `<name>` of the
/// class `class`, `marked` its name and the marks after it
/// (`s#<own>#<get>`), each mark a segment of its own (`static_names`).
pub fn marked_static(class: &MangledName, marked: &str) -> MangledName {
    let mut segments = marked.split("#<");
    let name = segments.next().unwrap();
    segments.fold(mangle::static_member(class, name), |name, mark| {
        mangle::extend(&name, &format!("<{mark}"))
    })
}

/// The helps a rule gave `diagnostic`, without the repair's rewrites after
/// them (DIA-004), which their own goldens state
/// (`tests/goldens/repairs.txt`). A rewrite reads as its label, a colon, and
/// the text in backquotes or `remove it`.
pub fn rule_help(diagnostic: &Diagnostic) -> Vec<String> {
    let mut helps = diagnostic.help.clone();
    while helps.len() > 1 && helps.last().is_some_and(|last| is_rewrite(last)) {
        helps.pop();
    }
    helps
}

/// Whether `help` reads as a rewrite.
fn is_rewrite(help: &str) -> bool {
    help.ends_with(": remove it") || (help.contains(": `") && help.ends_with('`'))
}
