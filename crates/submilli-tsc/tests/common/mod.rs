//! Shared helpers of the facade's integration tests.

#![allow(dead_code, clippy::unwrap_used)]

use submilli_front_end::compiler_error::CompileError;
use submilli_front_end::{
    CheckedScript, Diagnostic, FileId, FrontEnd, PackageDeclaration, ScriptRequest, TypedAst,
};
use submilli_tsc::TscFrontEnd;

/// The runtime's prelude, host and standard-library declarations at the
/// contract pin (`declarations/`, kept equal to upstream's by the parity
/// harness), which upstream's callers pass to inference with their own.
pub fn runtime() -> Vec<PackageDeclaration> {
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
            declarations.push(serde_json::from_str(&json).unwrap());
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

/// `source` through `TscFrontEnd` as the engine runs a front end, against
/// the runtime's declarations: the checked script, or the compile's error
/// with a limit's span cut to its first line, as the engine's entry points
/// cut it.
pub fn check_script(source: &str, file: FileId) -> Result<CheckedScript, CompileError> {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    TscFrontEnd
        .parse_script(source.to_string(), file)
        .check(&request)
        .map_err(|error| {
            error.with_limit_span_cut(|span_file| (span_file == file).then_some(source))
        })
}

/// [`check_script`]'s tree and every diagnostic: the whole tree of a script
/// with errors too (INT-026), and an empty tree where the check has none
/// (a syntax error, a limit), with the error's diagnostics.
pub fn typecheck_to_typed_ast(source: &str, file: FileId) -> (TypedAst, Vec<Diagnostic>) {
    match check_script(source, file) {
        Ok(checked) => (checked.typed_ast, checked.diagnostics),
        Err(error) => (TypedAst::new(), error.into_diagnostics(file)),
    }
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
    let mut expressions: Vec<u32> = Vec::new();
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
