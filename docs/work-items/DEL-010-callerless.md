# DEL-010 — Items left with test callers only

The reparser was the one production caller of these mutators of synthetic and
parsed node data. They stay with their unit tests until ARC-007, as D-033 did
for earlier issues, because they belong to the arena's data write rules
(`ast/synthetic.rs` module comment) that ARC-003 and ARC-004 rework:

- `set_node_modifiers`, `node_modifiers_value`, `push_node_owner_list`
  (`ast/synthetic.rs`).
- `replace_node_data`, `replace_synthetic_ast_node` (`ast/synthetic.rs`);
  `replace_store_node_data` (`ast/store.rs`).

Earlier test-only helpers (`parse_source_file_detached`,
`adopt_detached_parse`) are DEL-006's and stay on its list.
