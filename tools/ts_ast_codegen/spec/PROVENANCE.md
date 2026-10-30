# TypeScript Go AST schema provenance

`ast.json` and `ast.schema.json` come from
[`microsoft/typescript-go`](https://github.com/microsoft/typescript-go):

- Commit: `dc37b5249ab60e2bbce936f71b883e6c8136167e`
- Upstream paths: `_scripts/ast.json`, `_scripts/ast.schema.json`
- Retrieved: 2026-06-22
- Upstream `ast.json` SHA-256: `9259791a628105b1ed375a1a69f2002ad478f10e60ae68e01e5527e0fe619546`
- Upstream `ast.schema.json` SHA-256: `c614df46892e8623fcb4ba9d2cbdc4da2537af140674776f3dbb78e96cdf16d2`

`ast.schema.json` is unchanged. It is equal to `tools/scripts/tsc/ast.schema.json` at
microsoft/TypeScript `3e9236361fa9` (the current Go pin) and at `fed0bf24149f`.

`ast.json` has hand edits for the Rust codegen: 5f68a9705, 2c834772b (nullable object
property type slots), 0d68d93aa (the optional `ModuleDeclaration.Attributes` member of
ts#63931) and the 4 hunks of ts#63915 (`SourceKeyword` after `DeferKeyword`, the new
`LastKeyword`, `LastToken` and `LastContextualKeyword`, and `ImportPhaseModifierSyntaxKind`),
equal to the Go `ast.json` change from `673a5f17d713` to `fed0bf24149f`. DEL-008 (D-046)
removed JSX: the `JsxText`, `JsxTextAllWhiteSpaces`, `LessThanSlashToken` and 12 JSX node
kinds, the `JSX` comment, the `JsxTokenSyntaxKind` kind alias, the 13 `Jsx*` node
definitions, the `Jsx*` node and list aliases, and the `Jsx*` members of the other aliases.
DEL-010 (D-048) removed JavaScript input: the `JSTypeAliasDeclaration` and
`JSImportDeclaration` kinds, their `Reparsed JS nodes` comment and their entries in the
`TypeAliasDeclaration` and `ImportDeclaration` definitions, the `FullSignature` field of
`FunctionLikeBase` with its 7 `members` entries, the `Type` members of `BinaryExpression`,
`ExportAssignment`, `PropertyAssignment` and `ShorthandPropertyAssignment`, and the `modifiers`
member and `ModifiersBase` of `BinaryExpression`: only the reparser wrote them.
Its SHA-256 is now `25de92c57e98f7457d989951012953fc5eee4a7ebaddf3823219779b70c5297d`.

The Go file at the current pin is `tools/scripts/tsc/ast.json` at microsoft/TypeScript
`3e9236361fa9`, byte-equal to the file at `fed0bf24149f`. It is not a drop-in replacement:
`ts_ast_codegen` stops on its `JsxTagNameExpression` alias member `JsxTagNamePropertyAccess`,
and it differs from this file in `brand` fields, `extends` lists and aliases (`DeclarationName`,
`HeritageClauseElement`). `ast_generated.rs` and `syntax_kind.rs` are checked against this file
(`check-ast`, `check`).

The upstream repositories are licensed under the Apache License 2.0.
