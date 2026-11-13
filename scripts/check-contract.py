#!/usr/bin/env python3
"""The `contract` stage of scripts/check.sh (INT-018, D-224).

The runtime contract is upstream's crate `submilli-front-end`, which the
product crates take as a git dependency at the contract pin, and the parity
harness takes with the engine (`submilli-engine`) at the same commit. The
pin is `CONTRACT_PIN` of scripts/fetch-references.sh. This stage fails when:

- a manifest's dependency on submilli-runtime (`git =
  "https://github.com/submilli/submilli-runtime"`) has no `rev`, or a `rev`
  other than the pin, or a manifest turns on the crate's `test-support`
  feature (in the dependency or through a `[features]` entry);
- a crate that must take the contract from upstream does not
  (`REQUIRED`: the facade and the core crate take `submilli-front-end`, the
  parity harness both crates);
- a lock file holds a package of submilli-runtime at another commit, a
  `submilli-front-end` from another source, or two of them (the facade's
  types and the engine's must be one crate);
- cargo's own feature resolution of either workspace (`cargo metadata
  --locked`, every target, dev-dependencies included) turns on a feature
  of `submilli-front-end`, whatever spelling of TOML asked for it.

usage: check-contract.py [check|selftest]
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FETCH = ROOT / "scripts" / "fetch-references.sh"
UPSTREAM = "https://github.com/submilli/submilli-runtime"

# Manifest (relative to ROOT) -> the upstream crates it must take at the pin.
REQUIRED = {
    "crates/submilli-tsc/Cargo.toml": {"submilli-front-end"},
    "crates/submilli-tsc-core/Cargo.toml": {"submilli-front-end"},
    "crates/submilli-tsc-contract-parity/Cargo.toml": {"submilli-front-end", "submilli-engine"},
}
LOCKS = ["Cargo.lock", "crates/submilli-tsc-contract-parity/Cargo.lock"]
WORKSPACES = ["Cargo.toml", "crates/submilli-tsc-contract-parity/Cargo.toml"]

DEPENDENCY = re.compile(r"^\s*(?P<name>[A-Za-z0-9_-]+)\s*=\s*\{(?P<body>.*)\}\s*(#.*)?$")
FIELD = re.compile(r'(?P<key>[a-z-]+)\s*=\s*(?P<value>"[^"]*"|\[[^\]]*\]|true|false)')


def pin_of(script_text):
    """`CONTRACT_PIN` of fetch-references.sh's text, or None."""
    for line in script_text.splitlines():
        match = re.fullmatch(r"CONTRACT_PIN=([0-9a-f]{40})", line.strip())
        if match:
            return match.group(1)
    return None


TABLE = re.compile(r"^\s*\[(?P<path>[^\[\]]*dependencies\.(?P<name>[A-Za-z0-9_-]+))\]\s*(#.*)?$")


def dependency_entries(manifest_text):
    """(local name, body) of each dependency given as an inline table
    (`name = { ... }`) or as a table of its own (`[dependencies.name]`, in
    any dependency section, a target's too), the body its `key = value`
    text."""
    entries = []
    table = None
    for line in manifest_text.splitlines():
        header = TABLE.match(line)
        if header:
            table = [header.group("name"), ""]
            entries.append(table)
            continue
        if line.lstrip().startswith("["):
            table = None
            continue
        if table is not None:
            table[1] += line + "\n"
            continue
        match = DEPENDENCY.match(line)
        if match:
            entries.append([match.group("name"), match.group("body")])
    return entries


def upstream_dependencies(manifest_text):
    """(crate, local name, fields) of each dependency on submilli-runtime,
    the crate by its package name (`package = ...` when it renames one)."""
    found = []
    for name, body in dependency_entries(manifest_text):
        fields = {m.group("key"): m.group("value") for m in FIELD.finditer(body)}
        if fields.get("git", "").strip('"').removesuffix(".git") != UPSTREAM:
            continue
        crate = fields.get("package", '"' + name + '"').strip('"')
        found.append((crate, name, fields))
    return found


def check_manifest(label, text, pin, required):
    problems = []
    seen = set()
    front_end_names = {"submilli-front-end"}
    for crate, name, fields in upstream_dependencies(text):
        seen.add(crate)
        if crate == "submilli-front-end":
            front_end_names.add(name)
        rev = fields.get("rev", "").strip('"')
        if rev != pin:
            problems.append(f"{label}: {crate} is at rev {rev or '(none)'}, not the pin {pin}")
        if "test-support" in fields.get("features", ""):
            problems.append(f"{label}: {crate} turns on `test-support`")
    for crate in sorted(required - seen):
        problems.append(f"{label}: no {crate} from {UPSTREAM} at the pin")
    for name in sorted(front_end_names):
        if re.search(re.escape(name) + r"\??/test-support", text):
            problems.append(f"{label}: a feature turns on submilli-front-end's `test-support` ({name})")
    if re.search(r"(?m)^\s*submilli-tsc-contract\s*=", text) or re.search(
        r"(?m)^\s*\[[^\]]*dependencies\.submilli-tsc-contract\]", text
    ):
        problems.append(f"{label}: depends on the retired mirror submilli-tsc-contract")
    return problems


def lock_packages(lock_text):
    """(name, source) of each `[[package]]` of a Cargo.lock."""
    packages = []
    for block in lock_text.split("[[package]]")[1:]:
        name = re.search(r'(?m)^name = "([^"]+)"', block)
        source = re.search(r'(?m)^source = "([^"]+)"', block)
        packages.append((name.group(1) if name else "", source.group(1) if source else None))
    return packages


def check_lock(label, text, pin):
    problems = []
    front_ends = 0
    for name, source in lock_packages(text):
        if name == "submilli-tsc-contract":
            problems.append(f"{label}: holds the retired mirror submilli-tsc-contract")
        from_upstream = source is not None and "github.com/submilli/submilli-runtime" in source
        if from_upstream and source != f"git+{UPSTREAM}?rev={pin}#{pin}":
            problems.append(f"{label}: {name} comes from {source}, not the pin {pin}")
        if name == "submilli-front-end":
            front_ends += 1
            if not from_upstream:
                problems.append(f"{label}: submilli-front-end comes from {source or 'a path'}")
    if front_ends > 1:
        problems.append(f"{label}: {front_ends} packages named submilli-front-end")
    return problems


def check_features(label, metadata):
    """Problems of a `cargo metadata` result: a resolved `submilli-front-end`
    with any feature on, or none resolved at all."""
    problems = []
    nodes = [
        node
        for node in (metadata.get("resolve") or {}).get("nodes", [])
        if re.search(r"[#/]submilli-front-end@", node.get("id", ""))
    ]
    if not nodes:
        problems.append(f"{label}: cargo resolves no submilli-front-end")
    for node in nodes:
        if node.get("features"):
            problems.append(f"{label}: cargo turns on {node['features']} of {node['id']}")
    return problems


def resolved_features(manifest):
    """`check_features` of the workspace of `manifest`, as cargo resolves it."""
    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", str(ROOT / manifest)],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return [f"{manifest}: cargo metadata failed: {result.stderr.strip()[-300:]}"]
    return check_features(manifest, json.loads(result.stdout))


def check():
    pin = pin_of(FETCH.read_text())
    if pin is None:
        return ["scripts/fetch-references.sh sets no CONTRACT_PIN of 40 hex digits"]
    problems = []
    manifests = sorted({*REQUIRED, *(str(p.relative_to(ROOT)) for p in ROOT.glob("crates/*/Cargo.toml")), "Cargo.toml"})
    for manifest in manifests:
        path = ROOT / manifest
        if path.exists():
            problems += check_manifest(manifest, path.read_text(), pin, REQUIRED.get(manifest, set()))
        else:
            problems.append(f"{manifest} is missing")
    for lock in LOCKS:
        problems += check_lock(lock, (ROOT / lock).read_text(), pin)
    for workspace in WORKSPACES:
        problems += resolved_features(workspace)
    if not problems:
        print(f"contract: every dependency on {UPSTREAM} is at the pin {pin[:8]}")
    return problems


def selftest():
    pin = "a" * 40
    other = "b" * 40
    git = f'git = "{UPSTREAM}"'
    failures = []

    def expect(label, problems, wanted):
        text = "\n".join(problems)
        if (wanted == "") != (not problems) or wanted not in text:
            failures.append(f"{label}: expected {wanted!r}, got {problems!r}")

    expect("the pin is read", [] if pin_of(f"x\nCONTRACT_PIN={pin}\n") == pin else ["no"], "")
    expect("a short pin is none", [] if pin_of("CONTRACT_PIN=abc\n") is None else ["read"], "")
    good = f'submilli-front-end = {{ {git}, rev = "{pin}" }}\n'
    expect("a dependency at the pin", check_manifest("m", good, pin, {"submilli-front-end"}), "")
    expect(
        "another rev",
        check_manifest("m", good.replace(pin, other), pin, {"submilli-front-end"}),
        "is at rev " + other,
    )
    expect(
        "no rev",
        check_manifest("m", f"submilli-front-end = {{ {git} }}\n", pin, set()),
        "at rev (none)",
    )
    expect(
        "a renamed one",
        check_manifest("m", f'engine = {{ package = "submilli-engine", {git}, rev = "{other}" }}\n', pin, set()),
        "submilli-engine is at rev",
    )
    expect(
        "the .git suffix",
        check_manifest("m", good.replace(UPSTREAM, UPSTREAM + ".git").replace(pin, other), pin, set()),
        "is at rev",
    )
    expect(
        "test-support",
        check_manifest("m", good.replace("}", ', features = ["test-support"] }'), pin, set()),
        "turns on `test-support`",
    )
    expect(
        "test-support through a feature",
        check_manifest("m", good + '[features]\nx = ["submilli-front-end/test-support"]\n', pin, set()),
        "a feature turns on",
    )
    expect(
        "test-support through a weak feature",
        check_manifest("m", good + 'x = ["submilli-front-end?/test-support"]\n', pin, set()),
        "a feature turns on",
    )
    table = f'[dev-dependencies.submilli-front-end]\n{git}\nrev = "{pin}"\n'
    expect("a table at the pin", check_manifest("m", table, pin, {"submilli-front-end"}), "")
    expect(
        "a table at another rev",
        check_manifest("m", table.replace(pin, other), pin, set()),
        "is at rev " + other,
    )
    expect(
        "a table with test-support",
        check_manifest("m", good + table + 'features = ["test-support"]\n', pin, set()),
        "turns on `test-support`",
    )
    expect(
        "a target table",
        check_manifest("m", "[target.'cfg(unix)'.dependencies.submilli-front-end]\n" + git + "\n", pin, set()),
        "at rev (none)",
    )
    expect(
        "test-support through a renamed dependency's feature",
        check_manifest(
            "m",
            f'fe = {{ package = "submilli-front-end", {git}, rev = "{pin}" }}\n[features]\nx = ["fe/test-support"]\n',
            pin,
            {"submilli-front-end"},
        ),
        "(fe)",
    )
    expect("a required crate missing", check_manifest("m", "", pin, {"submilli-engine"}), "no submilli-engine")
    expect(
        "the mirror",
        check_manifest("m", good + 'submilli-tsc-contract = { path = "../x" }\n', pin, set()),
        "retired mirror",
    )
    source = f"git+{UPSTREAM}?rev={pin}#{pin}"
    lock = f'[[package]]\nname = "submilli-front-end"\nversion = "0.6.2"\nsource = "{source}"\n'
    expect("a lock at the pin", check_lock("l", lock, pin), "")
    expect("a lock at another commit", check_lock("l", lock.replace(f"#{pin}", f"#{other}"), pin), "not the pin")
    ssh = f'[[package]]\nname = "submilli-engine"\nsource = "git+ssh://git@github.com/submilli/submilli-runtime?rev={other}#{other}"\n'
    expect("another protocol at another commit", check_lock("l", ssh, pin), "not the pin")
    expect("a path front end", check_lock("l", '[[package]]\nname = "submilli-front-end"\n', pin), "comes from a path")
    expect("two front ends", check_lock("l", lock + lock, pin), "2 packages")
    expect("the mirror in a lock", check_lock("l", '[[package]]\nname = "submilli-tsc-contract"\n', pin), "retired")
    node = lambda features: {"id": f"git+{UPSTREAM}?rev={pin}#submilli-front-end@0.6.2", "features": features}
    expect("no feature resolved", check_features("w", {"resolve": {"nodes": [node([])]}}), "")
    expect(
        "test-support resolved",
        check_features("w", {"resolve": {"nodes": [node(["test-support"])]}}),
        "turns on ['test-support']",
    )
    expect("no front end resolved", check_features("w", {"resolve": {"nodes": []}}), "resolves no")
    for failure in failures:
        print(failure)
    if not failures:
        print("check-contract selftest: ok")
    return failures


def main(argv):
    command = argv[1] if len(argv) > 1 else "check"
    if command == "selftest":
        return 1 if selftest() else 0
    if command == "check":
        problems = check()
        for problem in problems:
            print(problem)
        return 1 if problems else 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
