//! Every construct of the typed AST is produced (INT-098, D-1782): each
//! `TypedExprKind` and `TypedStmtKind` and each table of `TypedAst`
//! (`docs/runtime-contract.md` §2.1 to §2.3) is in the tree that our front end
//! writes for the script `tests/lowering/constructs.tsv` names, which
//! `tests/lowering.rs` runs through the back end; or the table names the test
//! that holds it, or the plan row that owns it where this compiler writes none.
//!
//! The lists of the kinds are matches of every variant, so a re-pin that adds
//! one stops the build here; the list of the tables is held to the fields that
//! the tree's `Debug` form writes.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::back_end::{FRONT_END, stdlib};
use common::on_big_stack;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, FrontEnd, PackageDeclaration, StmtId, TypedAst};
use submilli_tsc_contract_parity::up;

const LOWERING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/lowering");

/// A function that gives the name of a kind, by a match of every variant, and
/// the list of the names it gives.
macro_rules! kinds {
    ($function:ident, $kind:ty, $names:ident: $($name:ident => $pattern:pat,)*) => {
        fn $function(kind: &$kind) -> &'static str {
            match kind {
                $($pattern => stringify!($name),)*
            }
        }
        const $names: &[&str] = &[$(stringify!($name)),*];
    };
}

kinds! { expression, TypedExprKind, EXPRESSIONS:
    Number => TypedExprKind::Number(..),
    BigInt => TypedExprKind::BigInt(..),
    String => TypedExprKind::String(..),
    Boolean => TypedExprKind::Boolean(..),
    Null => TypedExprKind::Null,
    Undefined => TypedExprKind::Undefined,
    This => TypedExprKind::This,
    Regex => TypedExprKind::Regex { .. },
    TemplateObject => TypedExprKind::TemplateObject { .. },
    LocalRef => TypedExprKind::LocalRef { .. },
    LocalNarrowRef => TypedExprKind::LocalNarrowRef { .. },
    GlobalRef => TypedExprKind::GlobalRef { .. },
    FunctionRef => TypedExprKind::FunctionRef { .. },
    ClassValue => TypedExprKind::ClassValue { .. },
    PrivateStaticDefined => TypedExprKind::PrivateStaticDefined { .. },
    EffectThen => TypedExprKind::EffectThen { .. },
    Sequence => TypedExprKind::Sequence { .. },
    Binary => TypedExprKind::Binary { .. },
    Unary => TypedExprKind::Unary { .. },
    Call => TypedExprKind::Call { .. },
    CallClosure => TypedExprKind::CallClosure { .. },
    VirtualCall => TypedExprKind::VirtualCall { .. },
    GenericCall => TypedExprKind::GenericCall { .. },
    IntrinsicCall => TypedExprKind::IntrinsicCall { .. },
    MethodCall => TypedExprKind::MethodCall { .. },
    SuperCtorCall => TypedExprKind::SuperCtorCall { .. },
    SuperMethodCall => TypedExprKind::SuperMethodCall { .. },
    SuperGet => TypedExprKind::SuperGet { .. },
    GenericMethodCall => TypedExprKind::GenericMethodCall { .. },
    ObjectLiteral => TypedExprKind::ObjectLiteral { .. },
    ArrayLiteral => TypedExprKind::ArrayLiteral { .. },
    TupleLiteral => TypedExprKind::TupleLiteral { .. },
    FieldAccess => TypedExprKind::FieldAccess { .. },
    DeleteField => TypedExprKind::DeleteField { .. },
    InterfacePropertyAccess => TypedExprKind::InterfacePropertyAccess { .. },
    NumberEnumMember => TypedExprKind::NumberEnumMember { .. },
    StringEnumMember => TypedExprKind::StringEnumMember { .. },
    IndexAccess => TypedExprKind::IndexAccess { .. },
    Closure => TypedExprKind::Closure { .. },
    InstantiateFunction => TypedExprKind::InstantiateFunction { .. },
    TypeofTag => TypedExprKind::TypeofTag { .. },
    Narrowed => TypedExprKind::Narrowed { .. },
    Ternary => TypedExprKind::Ternary { .. },
    NullishCoalesce => TypedExprKind::NullishCoalesce { .. },
    OptionalChain => TypedExprKind::OptionalChain { .. },
    PostfixUnary => TypedExprKind::PostfixUnary { .. },
    NonNullAssert => TypedExprKind::NonNullAssert { .. },
    Cast => TypedExprKind::Cast { .. },
    InstanceOf => TypedExprKind::InstanceOf { .. },
}

kinds! { statement, TypedStmtKind, STATEMENTS:
    Let => TypedStmtKind::Let { .. },
    ReboxLocal => TypedStmtKind::ReboxLocal { .. },
    Const => TypedStmtKind::Const { .. },
    If => TypedStmtKind::If { .. },
    While => TypedStmtKind::While { .. },
    For => TypedStmtKind::For { .. },
    ForOf => TypedStmtKind::ForOf { .. },
    DoWhile => TypedStmtKind::DoWhile { .. },
    Switch => TypedStmtKind::Switch { .. },
    Break => TypedStmtKind::Break,
    Continue => TypedStmtKind::Continue,
    Return => TypedStmtKind::Return(..),
    Throw => TypedStmtKind::Throw { .. },
    Try => TypedStmtKind::Try { .. },
    Expr => TypedStmtKind::Expr(..),
    Block => TypedStmtKind::Block(..),
    AssignLocal => TypedStmtKind::AssignLocal { .. },
    AssignGlobal => TypedStmtKind::AssignGlobal { .. },
    AssignField => TypedStmtKind::AssignField { .. },
    SuperSet => TypedStmtKind::SuperSet { .. },
    AssignIndex => TypedStmtKind::AssignIndex { .. },
    NarrowRegion => TypedStmtKind::NarrowRegion { .. },
}

/// The tables of the tree, by their fields' names, each with whether it
/// holds something.
fn tables(tree: &TypedAst) -> Vec<(&'static str, bool)> {
    vec![
        (
            "call_spread_index_reads",
            !tree.call_spread_index_reads.is_empty(),
        ),
        (
            "maybe_missing_locals",
            !tree.maybe_missing_locals.is_empty(),
        ),
        (
            "widened_missing_reads",
            !tree.widened_missing_reads.is_empty(),
        ),
        (
            "missing_reads_undefined",
            !tree.missing_reads_undefined.is_empty(),
        ),
        ("widened_bindings", !tree.widened_bindings.is_empty()),
        ("call_spread_values", !tree.call_spread_values.is_empty()),
        (
            "tuple_call_spread_sources",
            !tree.tuple_call_spread_sources.is_empty(),
        ),
        (
            "parameter_default_prologues",
            !tree.parameter_default_prologues.is_empty(),
        ),
        ("closure_this", !tree.closure_this.is_empty()),
        ("closure_names", !tree.closure_names.is_empty()),
        (
            "nested_function_names",
            !tree.nested_function_names.is_empty(),
        ),
        (
            "placeholder_closures",
            !tree.placeholder_closures.is_empty(),
        ),
        ("authored_arguments", !tree.authored_arguments.is_empty()),
        ("rest_packed_calls", !tree.rest_packed_calls.is_empty()),
        (
            "authored_parameter_types",
            !tree.authored_parameter_types.is_empty(),
        ),
        (
            "postfix_operand_types",
            !tree.postfix_operand_types.is_empty(),
        ),
        ("parameter_inputs", !tree.parameter_inputs.is_empty()),
        (
            "parameter_initializations",
            !tree.parameter_initializations.is_empty(),
        ),
        (
            "runtime_source_types",
            !tree.runtime_source_types.is_empty(),
        ),
        ("runtime_chain_types", !tree.runtime_chain_types.is_empty()),
        ("spread_mask_fields", !tree.spread_mask_fields.is_empty()),
        (
            "spread_omitted_fields",
            !tree.spread_omitted_fields.is_empty(),
        ),
        (
            "inherited_static_receivers",
            !tree.inherited_static_receivers.is_empty(),
        ),
        ("exhaustive_switches", !tree.exhaustive_switches.is_empty()),
        ("globals", !tree.globals.is_empty()),
        ("rebindable_globals", !tree.rebindable_globals.is_empty()),
        ("functions", !tree.functions.is_empty()),
        ("unparsed_main", tree.unparsed_main),
        (
            "top_level_statements",
            !tree.top_level_statements.is_empty(),
        ),
        (
            "class_declaration_points",
            !tree.class_declaration_points.is_empty(),
        ),
        ("types", !tree.types.is_empty()),
        ("shapes", !tree.shapes.is_empty()),
        ("exports", !tree.exports.is_empty()),
        ("package_root_module", tree.package_root_module.is_some()),
        ("imported_packages", !tree.imported_packages.is_empty()),
        ("internal_modules", !tree.internal_modules.is_empty()),
        ("test_exports", !tree.test_exports.is_empty()),
        ("finalizer_argument", tree.finalizer_argument.is_some()),
        ("function_invoke", tree.function_invoke.is_some()),
        ("runtime_type_tests", !tree.runtime_type_tests.is_empty()),
        (
            "runtime_class_fields",
            !tree.runtime_class_fields.is_empty(),
        ),
        (
            "runtime_class_contexts",
            !tree.runtime_class_contexts.is_empty(),
        ),
        (
            "runtime_field_guards",
            !tree.runtime_field_guards.is_empty(),
        ),
    ]
}

/// What the tree of the script `source` holds.
fn constructs(
    source: &str,
    packages: &[PackageDeclaration],
) -> BTreeSet<(&'static str, &'static str)> {
    let packages: Vec<&PackageDeclaration> = packages.iter().collect();
    let checked = FRONT_END
        .parse_script(source.to_string(), FileId(0))
        .check(&up::script_request(&packages))
        .expect("the script's check");
    let tree = &checked.typed_ast;
    let mut found = BTreeSet::new();
    for index in 0..tree.exprs_len() {
        let id = ExprId(u32::try_from(index).expect("an id"));
        found.insert((
            "expression",
            expression(&tree.try_expr(id).expect("an expression").kind),
        ));
    }
    for index in 0..tree.stmts_len() {
        let id = StmtId(u32::try_from(index).expect("an id"));
        found.insert((
            "statement",
            statement(&tree.try_stmt(id).expect("a statement").kind),
        ));
    }
    found.extend(
        tables(tree)
            .into_iter()
            .filter(|(_, held)| *held)
            .map(|(name, _)| ("table", name)),
    );
    found
}

/// The lines of `constructs.tsv`: each construct's kind and name, by what it
/// is produced, and the file or the reason.
fn lines(table: &str) -> Vec<[&str; 4]> {
    table
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            <[&str; 4]>::try_from(fields)
                .unwrap_or_else(|_| panic!("a line of four fields: {line}"))
        })
        .collect()
}

#[test]
fn each_construct_of_the_typed_ast_is_in_the_tree_of_the_script_that_the_table_names() {
    let table = std::fs::read_to_string(format!("{LOWERING}/constructs.tsv")).expect("the table");
    let failures = on_big_stack(move || {
        let mut failures = Vec::new();
        let mut scripts: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        for [kind, name, by, what] in lines(&table) {
            match by {
                "script" => scripts.entry(what).or_default().push((kind, name)),
                "test" => {
                    let path = format!("{}/../../{what}", env!("CARGO_MANIFEST_DIR"));
                    let named = std::fs::read_to_string(&path)
                        .is_ok_and(|text| text.contains(name) && text.contains("#[test]"));
                    if !named {
                        failures.push(format!("{kind} {name}: no test in {what}"));
                    }
                }
                "none" => {}
                _ => failures.push(format!("{kind} {name}: by {by}")),
            }
        }
        let packages = stdlib();
        for (script, wanted) in scripts {
            let source = std::fs::read_to_string(format!("{LOWERING}/{script}")).expect(script);
            let found = constructs(&source, &packages);
            for (kind, name) in wanted {
                if !found.contains(&(kind, name)) {
                    failures.push(format!("{kind} {name}: not in the tree of {script}"));
                }
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_table_names_each_construct_of_the_contract_once() {
    let table = std::fs::read_to_string(format!("{LOWERING}/constructs.tsv")).expect("the table");
    let mut named: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for [kind, name, ..] in lines(&table) {
        *named.entry((kind, name)).or_default() += 1;
    }
    let mut expected: BTreeSet<(&str, &str)> = tables(&TypedAst::default())
        .into_iter()
        .map(|(name, _)| ("table", name))
        .collect();
    expected.extend(EXPRESSIONS.iter().map(|name| ("expression", *name)));
    expected.extend(STATEMENTS.iter().map(|name| ("statement", *name)));
    let once: BTreeSet<(&str, &str)> = named
        .iter()
        .filter(|(_, count)| **count == 1)
        .map(|(construct, _)| *construct)
        .collect();
    assert_eq!(once, expected);
    assert_eq!(named.len(), expected.len());
}

#[test]
fn the_tables_are_every_field_of_the_tree_but_its_name_and_its_arenas() {
    // (The two arenas are private, so no pattern of the struct names all its
    // fields; its derived `Debug` does.)
    let written = format!("{:#?}", TypedAst::default());
    let fields: BTreeSet<&str> = written
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| !line.starts_with([' ', ']', '}', ')']))
        .filter_map(|line| line.split_once(':'))
        .map(|(name, _)| name)
        .filter(|name| !["package_name", "exprs", "stmts"].contains(name))
        .collect();
    let tables: BTreeSet<&str> = tables(&TypedAst::default())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(tables, fields);
}
