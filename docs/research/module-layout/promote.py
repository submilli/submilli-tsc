#!/usr/bin/env python3
"""Give crate visibility to what a move put out of reach, from rustc's errors.
Logs each edit to promotions.tsv. Run until no error is of a kind it handles."""
import json, os, re, subprocess, sys, glob, collections
SRC = "crates/ts_goport/src"
LOG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "promotions.tsv")
pkg = sys.argv[1] if len(sys.argv) > 1 else "goport_core"
extra = sys.argv[2:]

def errors():
    p = subprocess.run(["cargo", "check", "-p", pkg, *extra, "--message-format=json"], capture_output=True, text=True)
    out = []
    for line in p.stdout.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if m.get("reason") != "compiler-message":
            continue
        msg = m["message"]
        if msg["level"] != "error":
            continue
        out.append(msg)
    return out

def rel(p):
    return p.split("/../../src/")[-1]

ITEM = r"^(?P<i>[ \t]*)(?P<q>(?:(?:const|async|unsafe)\s+)*)(?P<k>fn|struct|enum|const|static|type|trait|mod)\s+(?P<n>%s)\b"

def find_defs(name):
    hits = []
    for p in glob.glob(SRC + "/**/*.rs", recursive=True):
        t = open(p).read()
        for m in re.finditer(ITEM % re.escape(name), t, re.M):
            if m.group("i") in ("", "    "):
                hits.append((p, m.start(), m.group("i")))
    return hits

def promote_at(path, pos, indent, name, why):
    t = open(path).read()
    t2 = t[:pos] + indent + "pub(crate) " + t[pos + len(indent):]
    open(path, "w").write(t2)
    open(LOG, "a").write(f"{path[len(SRC)+1:]}\t{name}\t{why}\n")

done = 0
errs = errors()
counts = collections.Counter((e.get("code") or {}).get("code") for e in errs)
print(dict(counts))
names = collections.OrderedDict()
for e in errs:
    code = (e.get("code") or {}).get("code")
    text = e["message"]
    m = None
    if code in ("E0425", "E0433", "E0412", "E0422", "E0423", "E0432", "E0405", "E0531", "E0574"):
        m = re.search(r"`(?:[A-Za-z_0-9]+::)*([A-Za-z_0-9]+)`", text)
    elif code in ("E0603", "E0624"):
        m = re.search(r"`([A-Za-z_0-9]+)`", text)
    if m:
        names.setdefault(m.group(1), code)
for name, code in names.items():
    hits = find_defs(name)
    if code == "E0624":
        hits = [h for h in hits if h[2] == "    "]
    else:
        hits = [h for h in hits if h[2] == ""] or hits
    if len(hits) == 1:
        promote_at(hits[0][0], hits[0][1], hits[0][2], name, code)
        done += 1
    else:
        print("SKIP", code, name, [h[0][len(SRC)+1:] for h in hits][:4])
print("promoted", done)
fields = collections.OrderedDict()
for e in errs:
    if (e.get("code") or {}).get("code") in ("E0616", "E0451"):
        m = re.search(r"field `([a-z_0-9]+)` of (?:struct|type) `([A-Za-z_:0-9<>']+)`", e["message"])
        if m:
            fields[(m.group(2).split("<")[0].split("::")[-1], m.group(1))] = 1
for (st, f), _ in fields.items():
    print("FIELD", st, f)
