//! Queries of imports and exports: module specifiers, type-only forms, import
//! attributes, implied file format. Resolution itself is `frontend/module`.

use crate::prelude::*;
use submilli_tsc_core::budget::Bound;

// Go: ast/utilities.go:1968 IsAnyImportOrReExport
pub fn is_any_import_or_re_export(ast: &Ast, node: Node) -> bool {
    is_any_import_syntax(ast, node) || is_export_declaration(ast, node)
}

// Go: ast/utilities.go:1979 IsAnyImportSyntax
pub fn is_any_import_syntax(ast: &Ast, node: Node) -> bool {
    node_kind_is(
        ast,
        node,
        &[
            SyntaxKind::ImportDeclaration,
            SyntaxKind::ImportEqualsDeclaration,
        ],
    )
}

// Go: ast/utilities.go:1983 IsJsonSourceFile
pub fn is_json_source_file(ast: &Ast, file: Node) -> bool {
    with_source_file_info(ast, file, |info| info.script_kind == ScriptKind::JSON)
}

// Go: ast/utilities.go:1987 IsInJsonFile
pub fn is_in_json_file(ast: &Ast, node: Node) -> bool {
    node.flags(ast).intersects(NodeFlags::JSON_FILE)
}

// Go: ast/utilities.go:1991 GetExternalModuleName
pub fn get_external_module_name(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration => {
            return node.module_specifier(ast);
        }
        SyntaxKind::ImportEqualsDeclaration => {
            if node.module_reference(ast).kind(ast) == SyntaxKind::ExternalModuleReference {
                return node.module_reference(ast).expression(ast);
            }
            return Node::NIL;
        }
        SyntaxKind::ImportType => {
            return get_import_type_node_literal(ast, node);
        }
        SyntaxKind::CallExpression => {
            // Go core.FirstOrNil(node.Arguments())
            let args = node.arguments(ast);
            if args.is_empty() {
                return Node::NIL;
            }
            return args.get(0);
        }
        SyntaxKind::ModuleDeclaration => {
            if is_string_literal(ast, node.name(ast)) {
                return node.name(ast);
            }
            return Node::NIL;
        }
        _ => {}
    }
    // Go panics: an internal error, and nil.
    ast.fail("Unhandled case in getExternalModuleName");
    Node::NIL
}

// Go: ast/utilities.go:2013 HasImportAttributes (ts#63931)
pub fn has_import_attributes(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration | SyntaxKind::ImportType
    )
}

// Go: ast/utilities.go:2021 GetImportAttributes
pub fn get_import_attributes(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            return node.attributes(ast);
        }
        SyntaxKind::ExportDeclaration => {
            return node.attributes(ast);
        }
        SyntaxKind::ImportType => {
            return node.attributes(ast);
        }
        _ => {}
    }
    // Go panics: an internal error, and nil.
    ast.fail("Unhandled case in getImportAttributes");
    Node::NIL
}

// Go: ast/utilities.go:2033 getImportTypeNodeLiteral
pub fn get_import_type_node_literal(ast: &Ast, node: Node) -> Node {
    if is_import_type_node(ast, node) {
        let argument = node.argument(ast);
        if is_literal_type_node(ast, argument) {
            let literal = argument.literal(ast);
            if is_string_literal(ast, literal) {
                return literal;
            }
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:2672 IsDefaultImport
pub fn is_default_import(
    ast: &Ast,
    node: Node, /*ImportDeclaration | ImportEqualsDeclaration | ExportDeclaration*/
) -> bool {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            let import_clause = node.import_clause(ast);
            // PORT: Go reads the unexported ImportClause `name` field; `name()` returns it.
            return import_clause.is_some() && import_clause.name(ast).is_some();
        }
        _ => {}
    }
    false
}

// PORT: Go `tspath.FileExtensionIsOneOf`; tspath has no port in this crate, so
// this private copy follows `tspath.FileExtensionIs` exactly.
fn has_extension_in(path: &str, extensions: &[&str]) -> bool {
    extensions
        .iter()
        .any(|ext| path.len() > ext.len() && path.ends_with(ext))
}

// Go: ast/utilities.go:2681 GetImpliedNodeFormatForFile
pub fn get_implied_node_format_for_file(path: &str, package_json_type: &str) -> ModuleKind {
    // Go core.ResolutionModeNone / ESM / CommonJS are ModuleKind None / ESNext / CommonJS.
    let mut implied_node_format = ModuleKind::NONE;
    if has_extension_in(path, &[".d.mts", ".mts", ".mjs"]) {
        implied_node_format = ModuleKind::ES_NEXT;
    } else if has_extension_in(path, &[".d.cts", ".cts", ".cjs"]) {
        implied_node_format = ModuleKind::COMMON_JS;
    } else if has_extension_in(path, &[".d.ts", ".ts", ".tsx", ".js", ".jsx"]) {
        implied_node_format = if package_json_type == "module" {
            ModuleKind::ES_NEXT
        } else {
            ModuleKind::COMMON_JS
        };
    }

    implied_node_format
}

// Go: ast/utilities.go:2694 GetEmitModuleFormatOfFileWorker
pub fn get_emit_module_format_of_file_worker(
    file_name: &str,
    source_file_meta_data: &SourceFileMetaData,
) -> ModuleKind {
    let result = get_implied_node_format_for_emit_worker(file_name, source_file_meta_data);
    if result != ModuleKind::NONE {
        return result;
    }
    ModuleKind::ES_NEXT
}

// Go: ast/utilities.go:2702 GetImpliedNodeFormatForEmitWorker
pub fn get_implied_node_format_for_emit_worker(
    file_name: &str,
    source_file_meta_data: &SourceFileMetaData,
) -> ModuleKind {
    if source_file_meta_data.implied_node_format == ModuleKind::COMMON_JS
        && (source_file_meta_data.package_json_type == "commonjs"
            || has_extension_in(file_name, &[".cjs", ".cts"]))
    {
        return ModuleKind::COMMON_JS;
    }
    if source_file_meta_data.implied_node_format == ModuleKind::ES_NEXT
        && (source_file_meta_data.package_json_type == "module"
            || has_extension_in(file_name, &[".mjs", ".mts"]))
    {
        return ModuleKind::ES_NEXT;
    }
    ModuleKind::NONE
}

// Go: ast/utilities.go:2817 findImportOrRequire
// PORT: a text is at most `MAX_SOURCE_TEXT_BYTES` (`i32::MAX`) bytes, so an
// index fits the `i32` result.
pub fn find_import_or_require(text: &str, start: i32) -> (i32, i32) {
    let bytes = text.as_bytes();
    let mut index = usize::try_from(start).unwrap_or(0);
    // Go strings.IndexAny(text[index:], "ir"); both are ASCII so a byte scan matches.
    while let Some(rest) = bytes.get(index..)
        && let Some(next) = memchr::memchr2(b'i', b'r', rest)
    {
        index = index.saturating_add(next);
        let expected: &[u8] = if bytes.get(index) == Some(&b'i') {
            b"import"
        } else {
            b"require"
        };
        if bytes
            .get(index..)
            .is_some_and(|rest| rest.starts_with(expected))
        {
            let position = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
            return (position(index), position(expected.len()));
        }
        index = index.saturating_add(1);
    }

    (-1, 0)
}

// Go: ast/utilities.go:2844 ForEachDynamicImportOrRequireCall
pub fn for_each_dynamic_import_or_require_call(
    ast: &Ast,
    file: Node,
    include_type_space_imports: bool,
    require_string_literal_like_argument: bool,
    cb: &mut dyn FnMut(Node, Node) -> bool,
) -> bool {
    let text = source_file_text(ast, file);
    // PERF: loadcrit1 step 0. Go calls `GetNodeAtPosition` from the root for
    // each word. The cursor gives the same node for each word (see
    // `NodeAtPositionCursor`).
    let mut cursor = NodeAtPositionCursor::default();
    let (mut last_index, mut size) = find_import_or_require(&text, 0);
    while last_index >= 0 {
        let node = cursor.node_at(ast, file, last_index, false /*includeJSDoc*/);
        // PORT: each word costs the depth of its node, as Go's descent from
        // the root does, so a file of many words in deep syntax is quadratic
        // (I-018): the steps are bounded (D-071). Past the bound, and once the
        // budget holds any failure, the walk stops.
        if ast
            .budget()
            .check_at(Bound::DynamicImportWalk, cursor.steps(), || {
                node_span(ast, node)
            })
            .is_err()
        {
            return false;
        }
        ast.debug_ensure(
            || node == get_node_at_position(ast, file, last_index, false /*includeJSDoc*/),
            "the node-at-position cursor differs from Go's descent",
        );
        if is_import_call(ast, node)
            && node.arguments(ast).len() > 0
            && (!require_string_literal_like_argument
                || is_string_literal_like(ast, node.arguments(ast).get(0)))
        {
            if cb(node, node.arguments(ast).get(0)) {
                return true;
            }
        } else if include_type_space_imports && is_literal_import_type_node(ast, node) {
            if cb(node, node.argument(ast).literal(ast)) {
                return true;
            }
        }
        // skip past import/require
        last_index = last_index.saturating_add(size);
        (last_index, size) = find_import_or_require(&text, last_index);
    }
    false
}

// Go: ast/utilities.go:2877 IsRequireCall
pub fn is_require_call(ast: &Ast, node: Node, require_string_literal_like_argument: bool) -> bool {
    if !is_call_expression(ast, node) {
        return false;
    }
    let call = node;
    if !is_identifier(ast, call.expression(ast)) || call.expression(ast).text(ast) != "require" {
        return false;
    }
    if call.arguments(ast).len() != 1 {
        return false;
    }
    !require_string_literal_like_argument || is_string_literal_like(ast, call.arguments(ast).get(0))
}

// Go: ast/utilities.go:2998 IsModuleExportsAccessExpression
pub fn is_module_exports_access_expression(ast: &Ast, node: Node) -> bool {
    if is_access_expression(ast, node) && is_module_identifier(ast, node.expression(ast)) {
        let name = get_element_or_property_access_name(ast, node);
        if name.is_some() {
            return name.text(ast) == "exports";
        }
    }
    false
}

// Go: ast/utilities.go:3029 IsTypeOnlyImportDeclaration
pub fn is_type_only_import_declaration(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ImportSpecifier => {
            node.is_type_only(ast) || node.parent(ast).parent(ast).is_type_only(ast)
        }
        SyntaxKind::NamespaceImport => node.parent(ast).is_type_only(ast),
        SyntaxKind::ImportClause | SyntaxKind::ImportEqualsDeclaration => node.is_type_only(ast),
        _ => false,
    }
}

// Go: ast/utilities.go:3041 isTypeOnlyExportDeclaration
pub fn is_type_only_export_declaration(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ExportSpecifier => {
            node.is_type_only(ast) || node.parent(ast).parent(ast).is_type_only(ast)
        }
        SyntaxKind::ExportDeclaration => {
            let d = node;
            d.is_type_only(ast)
                && d.module_specifier(ast).is_some()
                && d.export_clause(ast).is_nil()
        }
        SyntaxKind::NamespaceExport => node.parent(ast).is_type_only(ast),
        _ => false,
    }
}

// Go: ast/utilities.go:3054 IsTypeOnlyImportOrExportDeclaration
pub fn is_type_only_import_or_export_declaration(ast: &Ast, node: Node) -> bool {
    is_type_only_import_declaration(ast, node) || is_type_only_export_declaration(ast, node)
}

// Go: ast/utilities.go:3058 IsExclusivelyTypeOnlyImportOrExport
pub fn is_exclusively_type_only_import_or_export(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ExportDeclaration => {
            return node.is_type_only(ast);
        }
        SyntaxKind::ImportDeclaration => {
            let import_clause = node.import_clause(ast);
            if import_clause.is_some() {
                return import_clause.is_type_only(ast);
            }
        }
        SyntaxKind::JsDocImportTag => {
            let import_clause = node.import_clause(ast);
            if import_clause.is_some() {
                return import_clause.is_type_only(ast);
            }
        }
        _ => {}
    }
    false
}

// Go: ast/utilities.go:3249 IsValidTypeOnlyAliasUseSite
pub fn is_valid_type_only_alias_use_site(ast: &Ast, use_site: Node) -> bool {
    use_site
        .flags(ast)
        .intersects(NodeFlags::AMBIENT | NodeFlags::JS_DOC)
        || is_part_of_type_query(ast, use_site)
        || is_identifier_in_non_emitting_heritage_clause(ast, use_site)
        || is_part_of_possibly_valid_type_or_abstract_computed_property_name(ast, use_site)
        || !(is_expression_node(ast, use_site)
            || is_shorthand_property_name_use_site(ast, use_site))
}

// Go: ast/utilities.go:3257 isIdentifierInNonEmittingHeritageClause
pub fn is_identifier_in_non_emitting_heritage_clause(ast: &Ast, node: Node) -> bool {
    if !is_identifier(ast, node) {
        return false;
    }
    let mut parent = node.parent(ast);
    while is_property_access_expression(ast, parent)
        || is_expression_with_type_arguments(ast, parent)
    {
        parent = parent.parent(ast);
    }
    is_heritage_clause(ast, parent)
        && (parent.token(ast) == SyntaxKind::ImplementsKeyword
            || is_interface_declaration(ast, parent.parent(ast)))
}
