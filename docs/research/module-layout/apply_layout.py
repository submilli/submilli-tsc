#!/usr/bin/env python3
"""Stage A: move the code. Run from the repository root on a clean `crates/`."""
import os, re, sys, glob, subprocess, collections
TOOLS = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, TOOLS)
from module_docs import DOCS

SRC = "crates/ts_goport/src"
SPEC = os.path.join(TOOLS, "spec_sources.txt")

# whole files that change module (old module path relative to src, new)
RENAMES = {
    "checker/nodebuilder": "checker/display/node_builder",
    "checker/nodebuilder_hover": "checker/display/hover",
    "checker/nodebuilder_scopes": "checker/display/scopes",
    "checker/nodebuilder_types": "checker/display/builder_types",
    "checker/printer_impl": "checker/display/printing",
    "checker/pseudo_type_node_builder": "checker/display/pseudo_type_nodes",
    "checker/symbol_tracker": "checker/display/symbol_tracker",
    "checker/node_copy": "checker/display/node_copy",
    "checker/symbol_accessibility": "checker/symbols/accessibility",
    "checker/nameresolver": "checker/symbols/name_resolver",
    "checker/emit_support": "checker/symbols/declaration_visibility",
    "checker/mapper": "checker/instantiation/mapper",
    "checker/types": "checker/types/model",
}
NO_GLOB = {"checker/symbols/declaration_visibility"}


def rs_files():
    for base in ("crates", "tools"):
        for p in glob.glob(base + "/**/*.rs", recursive=True):
            yield p


def read_sources():
    cur = None
    src = collections.OrderedDict()
    for line in open(SPEC):
        p = line.split()
        if not p or p[0].startswith("#"):
            continue
        if p[0] == "source":
            cur = p[1]
            src[cur] = set()
        elif p[0] == "^":
            src[cur].add(p[1])
        else:
            src[cur].add(p[2])
    return src


def module_map(sources):
    """old leaf name, parent module path -> new path relative to the parent."""
    out = {}
    for rel, targets in sources.items():
        parent, leaf = os.path.split(rel[:-3])
        if len(targets) == 1:
            t = next(iter(targets))
            assert t.startswith(parent + "/"), (rel, t)
            out[(parent, leaf)] = t[len(parent) + 1 :].replace("/", "::")
        else:
            out[(parent, leaf)] = ""
    return out


def rewrite_paths(sources):
    mm = module_map(sources)
    for old, new in RENAMES.items():
        if old == "checker/types":
            continue
        parent, leaf = os.path.split(old)
        assert new.startswith(parent + "/")
        mm[(parent, leaf)] = new[len(parent) + 1 :].replace("/", "::")
    by_leaf = collections.defaultdict(list)
    for (parent, leaf), new in mm.items():
        by_leaf[leaf].append((parent, new))
    names = "|".join(sorted(map(re.escape, by_leaf), key=len, reverse=True))
    rx = re.compile(r"(?<![A-Za-z0-9_])((?:[a-z_][a-z_0-9]*::)*)(" + names + r")::")

    def sub_in(path):
        text = open(path).read()
        here = os.path.dirname(path[len(SRC) + 1 :]) if path.startswith(SRC) else None

        def repl(m):
            prefix, leaf = m.group(1), m.group(2)
            cands = by_leaf[leaf]
            if len(cands) == 1:
                parent, new = cands[0]
            else:
                # utilities_p1: by the prefix, else by the file
                mod = prefix.rstrip(":").split("::")[-1] if prefix else ""
                if mod == "ast" or (mod not in ("checker",) and here == "ast") or mod == "":
                    parent, new = next(c for c in cands if c[0] == "ast")
                else:
                    parent, new = next(c for c in cands if c[0] == "checker")
            full = parent.replace("/", "::")
            if prefix.startswith("super::") or prefix == "":
                base = "crate::" + full
            else:
                base = prefix[:-2]
            return base + ("::" + new if new else "") + "::"

        new = rx.sub(repl, text)
        if new != text:
            open(path, "w").write(new)

    for p in rs_files():
        if os.path.basename(p) == "mod.rs" and p.startswith(SRC):
            # `mod` lines go with the roots below
            continue
        sub_in(p)


def do_renames():
    for old, new in RENAMES.items():
        a = f"{SRC}/{old}.rs"
        b = f"{SRC}/{new}.rs"
        os.makedirs(os.path.dirname(b), exist_ok=True)
        os.rename(a, b)


def module_doc(path):
    return "".join(("//! " + l).rstrip() + "\n" for l in DOCS[path].split("\n"))


def children(tree, d):
    return sorted(x for x in tree if os.path.dirname(x) == d)


def write_roots(sources):
    targets = set()
    for t in sources.values():
        targets |= t
    for new in RENAMES.values():
        targets.add(new)
    # every directory on the way
    dirs = set()
    for t in targets:
        d = os.path.dirname(t)
        while d:
            dirs.add(d)
            d = os.path.dirname(d)
    existing_dirs = {"checker", "binder", "ast", "printer", "frontend", "frontend/parser", "frontend/scanner", "frontend/module"}
    # directories that the move creates
    for d in sorted(dirs - existing_dirs):
        names = sorted({os.path.basename(x) for x in targets | dirs if os.path.dirname(x) == d})
        body = module_doc(d) + "\n"
        body += "".join(f"pub mod {n};\n" for n in names) + "\n"
        body += "".join(f"pub use {n}::*;\n" for n in names if f"{d}/{n}" not in NO_GLOB)
        open(f"{SRC}/{d}/mod.rs", "w").write(body)
    # roots that exist: drop the old modules and add the new ones
    gone = {r[:-3] for r in sources} | set(RENAMES)
    for d in sorted(existing_dirs):
        path = f"{SRC}/{d}/mod.rs"
        text = open(path).read()
        lines = text.split("\n")
        kept = []
        for l in lines:
            m = re.match(r"pub (?:mod|use) ([a-z_0-9]+)(?:::\*)?;$", l)
            if m and f"{d}/{m.group(1)}" in gone:
                continue
            kept.append(l)
        names = sorted({os.path.basename(x) for x in targets | dirs if os.path.dirname(x) == d})
        names = [n for n in names if f"pub mod {n};" not in kept]
        add = "".join(f"pub mod {n};\n" for n in names) + "".join(
            f"pub use {n}::*;\n" for n in names if f"{d}/{n}" not in NO_GLOB and f"pub use {n}::*;" not in kept
        )
        text = "\n".join(kept).rstrip("\n") + "\n" + add
        text = text.replace("//! Go package `checker`. One file per ported Go range.\n", module_doc("checker"))
        text = text.replace("//! Go package `binder`. One file per ported Go range.\n", module_doc("binder"))
        text = text.replace("//! Go package `ast`. One file per ported Go range.\n", "//! The syntax tree (Go package `ast`): nodes, their store, factories, visitors\n//! and syntax queries. It holds no semantic state beyond the fields the binder\n//! writes.\n")
        text = text.replace("//! Go package `printer`. One file per ported Go range.\n", "//! The printer (Go package `printer`): nodes to text. It serves type display;\n//! there is no JavaScript emit.\n")
        text = text.replace("//! Go package `parser`.\n", module_doc("frontend/parser"))
        open(path, "w").write(text)


def fill_docs():
    for p in glob.glob(SRC + "/**/*.rs", recursive=True):
        text = open(p).read()
        m = re.match(r"//! @MODULEDOC (\S+)\n", text)
        if m:
            text = module_doc(m.group(1)) + text[m.end() :]
            open(p, "w").write(text)


def main():
    sources = read_sources()
    rewrite_paths(sources)
    subprocess.check_call([sys.executable, os.path.join(TOOLS, "layout.py"), SRC, SPEC], stdout=subprocess.DEVNULL)
    do_renames()
    write_roots(sources)
    fill_docs()
    # prelude: the two line-range modules it named
    p = SRC + "/prelude.rs"
    t = open(p).read()
    t = t.replace("pub use crate::ast::{factory, utilities_p1, utilities_p2};", "pub use crate::ast::{factory, utilities};")
    open(p, "w").write(t)
    p = SRC + "/checker/symbols/declaration_visibility.rs"
    t = open(p).read()
    t = t.replace("pub(super) fn get_meaning_of_entity_name_reference", "pub(crate) fn get_meaning_of_entity_name_reference")
    open(p, "w").write(t)


main()
