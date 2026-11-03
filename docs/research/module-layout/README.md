# Module layout tools (ARC-006)

How the Go line-range files became semantic modules, and how the change is
checked. D-061 records the decisions; `docs/work-items/ARC-006.md` the results.
These scripts ran once, from `/tmp/arc006/tools`, and name that path; they are the
record, not part of any gate.

## The change

1. `spec_sources.txt` says where each item goes. `> item target` starts a run at
   `item`; `= item target` moves one item out of a run; `^ target` starts at the
   top of the file.
2. `apply_layout.py` rewrites the explicit paths into old modules, runs `layout.py`,
   which splits files with `rsitems.py` and writes the targets, moves whole files,
   and writes the `mod.rs` roots. `moves.tsv` is the result: source, kind, item,
   target.
3. `promote.py` reads rustc's errors and gives crate visibility to what a move put
   out of reach (`promotions.tsv`). `prune_imports.py` drops the imports that the
   union of a target's sources left unused in both the library and the test build.
4. `stage_b.py` renames paths, packages and items.
5. `moveitems.py` made the one correction after review: a spec breakpoint had matched
   by prefix, so `layout.py` now prefers an exact name, and the items that changed
   target moved on the final tree, in Go order. `moves.tsv` and `spec_sources.txt`
   are the corrected ones: they describe the tree.

## The checks

- `movecheck.py` lexes the base (with only the path and word rewrites applied, by
  `base_norm.py`) and the candidate into items, a method of a split `impl` being
  one, and compares their tokens, comments included. `pub`, `pub(crate)` and
  `pub(super)` are dropped on both sides, so a visibility change does not show:
  `promotions.tsv` lists those.
- `mirdiff.py` compares `--emit=mir` dumps (with `extra_renames.tsv`, which
  `extra_renames_gen.py` writes from `stage_b.py`) made with
  `RUSTC_BOOTSTRAP=1 cargo rustc -p <crate> --lib -- --emit=mir -Ztrim-diagnostic-paths=no`.
  Each function, constant and static is a block. Spans, allocation numbers and
  closure locations are erased, and in the base each moved path becomes its new
  path by `moves.tsv` and the rename table, item by item, so a call that resolves
  to a different item of the same name shows as a difference. An inherent method
  prints by its type (`Checker::<'_>::x`), so a move of its `impl` block does not
  show. The dump covers library code, not `#[cfg(test)]` code, which `movecheck.py`
  covers.
- `deep.py` bisects the deepest input of each shape that a binary survives. Only a
  signal lowers the limit; a timeout counts as a pass.
- `frames.py` compares prologue frames of two binaries by function name, and
  `callsdiff.py` and `fn.py` show what changed in one function: a move changes the
  codegen units, so it changes what LLVM inlines.
- `deep2.py` is the first review's wider bisect: two binaries, 44 shapes, and it
  records which steps timed out. `deep_all.py` holds every shape of the three
  bisects and of both reviews, 118 in all.
