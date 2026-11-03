#!/usr/bin/env python3
"""Stage B: renames. Run from the repository root after stage A."""
import os, re, subprocess, glob
R = "crates/ts_goport"
MOVES = [
    (f"{R}/src/goport_core_root.rs", f"{R}/src/compiler_root.rs"),
    (f"{R}/src/goport_util_root.rs", f"{R}/src/util_root.rs"),
    (f"{R}/src/gopanic.rs", f"{R}/src/panic_value.rs"),
    (f"{R}/src/program/go_frontend.rs", f"{R}/src/program/publish.rs"),
    (f"{R}/src/frontend/stringutil_ls.rs", f"{R}/src/frontend/stringutil_compare.rs"),
    (f"{R}/src/frontend/scanner/scanner_ls.rs", f"{R}/src/frontend/scanner/source_file_scanner.rs"),
    (f"{R}/parts/goport_core", f"{R}/parts/compiler"),
    (f"{R}/parts/goport_util", f"{R}/parts/util"),
    ("crates/ts_goport", "crates/submilli-tsc"),
]
for a, b in MOVES:
    os.rename(a, b)
os.remove("crates/submilli-tsc/src/frontend/core_ls_ext.rs")

# literal text, in order; the first group is paths, then package names
TEXT = [
    ("crates/ts_goport/parts/goport_core", "crates/submilli-tsc/parts/compiler"),
    ("crates/ts_goport/parts/goport_util", "crates/submilli-tsc/parts/util"),
    (r"crates\ts_goport\parts\goport_util", r"crates\submilli-tsc\parts\util"),
    (r"crates\ts_goport\src", r"crates\submilli-tsc\src"),
    ("crates/ts_goport", "crates/submilli-tsc"),
    ("parts/goport_core", "parts/compiler"),
    ("parts/goport_util", "parts/util"),
    ("src/goport_core_root.rs", "src/compiler_root.rs"),
    ("src/goport_util_root.rs", "src/util_root.rs"),
    ("goport_core_root", "compiler_root"),
    ("goport_util_root", "util_root"),
    ('name = "ts_goport"', 'name = "submilli-tsc"'),
    ('name = "goport_core"', 'name = "submilli-tsc-compiler"'),
    ('name = "goport_util"', 'name = "submilli-tsc-util"'),
    ("-p ts_goport", "-p submilli-tsc"),
    ("-p goport_core", "-p submilli-tsc-compiler"),
    ("-p goport_util", "-p submilli-tsc-util"),
    ("goport_core = { path", "submilli-tsc-compiler = { path"),
    ("goport_util = { path", "submilli-tsc-util = { path"),
    ('"goport_util/noembed"', '"submilli-tsc-util/noembed"'),
    ("<<goport panic:", "<<checker panic:"),
    ("goport-", "submilli-tsc-"),
    ("ts_goport", "submilli_tsc"),
    ("goport_core", "submilli_tsc_compiler"),
    ("goport_util", "submilli_tsc_util"),
    ("gopanic.rs", "panic_value.rs"),
    ("go_frontend.rs", "publish.rs"),
    ("stringutil_ls.rs", "stringutil_compare.rs"),
    ("scanner_ls.rs", "source_file_scanner.rs"),
]
# whole words
WORDS = {
    "GoFile": "LoadedFile",
    "go_file": "loaded_file",
    "try_go_file": "try_loaded_file",
    "go_files": "loaded_files",
    "go_files_of_built_stores": "loaded_files_of_built_stores",
    "go_files_of_unpublished_stores": "loaded_files_of_unpublished_stores",
    "GoPanic": "PanicValue",
    "GoFs": "OpenFs",
    "GoPcg": "Pcg",
    "GoPath": "TsPath",
    "GoOffsets": "MarkerOffsets",
    "GoOffsetUnit": "MarkerOffsetUnit",
    "go_frontend": "publish",
    "stringutil_ls": "stringutil_compare",
    "scanner_ls": "source_file_scanner",
    # line-range remnants in item names
    "p1_ctx": "nb_ctx",
    "p1_e": "nb_e",
    "p1_flags": "nb_flags",
    "p1_add_length": "nb_add_length",
    "p3_flow_flags": "flow_flags",
    "p3_flow_antecedents": "flow_antecedents",
    "p3_set_flow_antecedents": "set_flow_antecedents",
    "p3_set_node_flow": "set_node_flow",
    "p3_has_flow_node_data": "has_flow_node_data",
    "writer_p5": "writer_mut",
    "contains_reference_p25": "contains_reference",
    "or_else_type_p22": "type_or_else",
    "or_else_node_p04": "node_or_else",
    "or_else_symbol_p04": "symbol_or_else",
    "element_or_nil_p04": "element_or_nil",
    "file_extension_is_one_of_p3": "has_extension_in",
    "file_extension_is_one_of_p06": "has_extension_in",
    "file_extension_is_one_of_gc1": "has_extension_in",
    "core_p17": "core_helpers",
    "tspath_p17": "tspath_names",
    "module_p17": "module_helpers",
    "is_resolved_p17": "is_resolved_module",
    "message_is_p17": "message_is",
    "maps_clone_p17": "maps_clone",
    "constrained_type_variable_parts_p28": "constrained_type_variable_parts",
    "instantiate_mapped_type_constituent_p25": "instantiate_mapped_type_constituent",
    "import_attributes_list_p06": "import_attributes_of_node",
    "has_function_like_data_p4": "has_function_like_data",
    "append_if_unique_p22": "append_if_unique",
}
WORD_RX = re.compile(r"\b(" + "|".join(sorted(map(re.escape, WORDS), key=len, reverse=True)) + r")\b")

files = subprocess.check_output(["git", "ls-files", "-co", "--exclude-standard"], text=True).split("\n")
skip_dirs = ("docs/work-items/", "docs/research/", "conformance/", "target/")
docs_text_only = {"docs/decisions.md", "docs/refactor-rules.md"}
for f in files:
    if not f or f.startswith(skip_dirs) or f in docs_text_only or not os.path.isfile(f):
        continue
    if f.endswith((".gz", ".png", ".bin", ".d.ts", ".tsv", ".txt")) and "known_failures" not in f and "removed" not in f:
        continue
    try:
        t = open(f, encoding="utf-8").read()
    except UnicodeDecodeError:
        continue
    n = t
    for a, b in TEXT:
        if a in n:
            n = n.replace(a, b)
    if f.endswith(".rs") or f.endswith(".md"):
        n = WORD_RX.sub(lambda m: WORDS[m.group(1)], n)
    if n != t:
        open(f, "w", encoding="utf-8").write(n)
