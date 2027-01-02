#!/usr/bin/env python3
"""The `contract` stage of scripts/check.sh (INT-018, INT-150, D-224, D-994).

The runtime contract is upstream's crate `submilli-front-end`, which the
product crates take from crates.io, and the parity harness takes with the
engine (`submilli-engine`), whose own requirement names it. The pin is
three lines of scripts/fetch-references.sh: the two releases
(`CONTRACT_FRONT_END`, `CONTRACT_ENGINE`) and the upstream commit whose
sources they are (`CONTRACT_PIN`), which the reference checkout holds and
the docs cite. This stage fails when:

- a manifest takes either crate from git or a path, or with no version, or
  turns on the contract crate's `test-support` feature (in the dependency
  or through a `[features]` entry);
- a crate that must take the contract from upstream does not (`REQUIRED`:
  the facade and the core crate take `submilli-front-end`, the parity
  harness both crates);
- a lock file holds either crate at another version than the pin's, from
  another source than crates.io, or twice (the facade's types and the
  engine's must be one crate), or any package from submilli-runtime's
  repository;
- the engine's release was not made from `CONTRACT_PIN` (the commit cargo
  recorded in it, `.cargo_vcs_info.json`), or the contract crate's release
  from a commit whose `crates/submilli-front-end/src` is not the pin's;
- cargo's own feature resolution of either workspace (`cargo metadata
  --locked`, every target, dev-dependencies included) turns on a feature
  of `submilli-front-end`, whatever spelling of TOML asked for it.

usage: check-contract.py [check|selftest]
"""

import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FETCH = ROOT / "scripts" / "fetch-references.sh"
UPSTREAM = "github.com/submilli/submilli-runtime"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
FRONT_END = "submilli-front-end"
ENGINE = "submilli-engine"

# Manifest (relative to ROOT) -> the upstream crates it must take.
REQUIRED = {
    "crates/submilli-tsc/Cargo.toml": {FRONT_END},
    "crates/submilli-tsc-core/Cargo.toml": {FRONT_END},
    "crates/submilli-tsc-contract-parity/Cargo.toml": {FRONT_END, ENGINE},
}
# Lock file -> the upstream crates it must hold.
LOCKS = {
    "Cargo.lock": {FRONT_END},
    "crates/submilli-tsc-contract-parity/Cargo.lock": {FRONT_END, ENGINE},
}
PARITY = "crates/submilli-tsc-contract-parity/Cargo.toml"
WORKSPACES = ["Cargo.toml", PARITY]

# A dependency as an inline table or as a version alone.
DEPENDENCY = re.compile(r"^\s*(?P<name>[A-Za-z0-9_-]+)\s*=\s*(\{(?P<body>.*)\}|(?P<version>\"[^\"]*\"))\s*(#.*)?$")
FIELD = re.compile(r'(?P<key>[a-z-]+)\s*=\s*(?P<value>"[^"]*"|\[[^\]]*\]|true|false)')
TABLE = re.compile(r"^\s*\[(?P<path>[^\[\]]*dependencies\.(?P<name>[A-Za-z0-9_-]+))\]\s*(#.*)?$")
SECTION = re.compile(r"^\s*\[(?P<path>[^\[\]]*)\]\s*(#.*)?$")


def pin_of(script_text):
    """The pin of fetch-references.sh's text: `{"commit": …, "submilli-front-end":
    …, "submilli-engine": …}`, or None where a line of it is missing."""
    patterns = {
        "commit": r"CONTRACT_PIN=([0-9a-f]{40})",
        FRONT_END: r"CONTRACT_FRONT_END=(\d+\.\d+\.\d+)",
        ENGINE: r"CONTRACT_ENGINE=(\d+\.\d+\.\d+)",
    }
    pin = {}
    for line in script_text.splitlines():
        for key, pattern in patterns.items():
            match = re.fullmatch(pattern, line.strip())
            if match:
                pin[key] = match.group(1)
    return pin if len(pin) == len(patterns) else None


def dependency_entries(manifest_text):
    """(local name, body) of each dependency given as a version, as an
    inline table (`name = { ... }`) or as a table of its own
    (`[dependencies.name]`), in any dependency section, a target's too, the
    body its `key = value` text (a version alone as `version = "…"`)."""
    entries = []
    table = None
    in_dependencies = False
    for line in manifest_text.splitlines():
        header = TABLE.match(line)
        if header:
            table = [header.group("name"), ""]
            entries.append(table)
            continue
        section = SECTION.match(line)
        if section:
            table = None
            in_dependencies = section.group("path").endswith("dependencies")
            continue
        if table is not None:
            table[1] += line + "\n"
            continue
        match = DEPENDENCY.match(line)
        if match and in_dependencies:
            entries.append([match.group("name"), match.group("body") or "version = " + match.group("version")])
    return entries


def upstream_dependencies(manifest_text):
    """(crate, local name, fields) of each dependency on an upstream crate,
    by its package name (`package = ...` when it renames one) or by a source
    in submilli-runtime's repository."""
    found = []
    for name, body in dependency_entries(manifest_text):
        fields = {m.group("key"): m.group("value").strip('"') for m in FIELD.finditer(body)}
        crate = fields.get("package", name)
        if crate in (FRONT_END, ENGINE) or UPSTREAM in fields.get("git", ""):
            found.append((crate, name, fields))
    return found


def check_manifest(label, text, required):
    problems = []
    seen = set()
    front_end_names = {FRONT_END}
    for crate, name, fields in upstream_dependencies(text):
        seen.add(crate)
        if crate == FRONT_END:
            front_end_names.add(name)
        for source in ("git", "path"):
            if source in fields:
                problems.append(f"{label}: {crate} comes from {source} {fields[source]}, not from crates.io")
        if "version" not in fields:
            problems.append(f"{label}: {crate} has no version")
        if "test-support" in fields.get("features", ""):
            problems.append(f"{label}: {crate} turns on `test-support`")
    for crate in sorted(required - seen):
        problems.append(f"{label}: does not depend on {crate}")
    for name in sorted(front_end_names):
        if re.search(re.escape(name) + r"\??/test-support", text):
            problems.append(f"{label}: a feature turns on submilli-front-end's `test-support` ({name})")
    if re.search(r"(?m)^\s*submilli-tsc-contract\s*=", text) or re.search(
        r"(?m)^\s*\[[^\]]*dependencies\.submilli-tsc-contract\]", text
    ):
        problems.append(f"{label}: depends on the retired mirror submilli-tsc-contract")
    return problems


def lock_packages(lock_text):
    """(name, version, source) of each `[[package]]` of a Cargo.lock."""
    packages = []
    for block in lock_text.split("[[package]]")[1:]:
        name, version, source = (
            re.search(rf'(?m)^{key} = "([^"]+)"', block) for key in ("name", "version", "source")
        )
        packages.append(tuple(match.group(1) if match else None for match in (name, version, source)))
    return packages


def check_lock(label, text, pin, required):
    problems = []
    counts = dict.fromkeys(required, 0)
    for name, version, source in lock_packages(text):
        if name == "submilli-tsc-contract":
            problems.append(f"{label}: holds the retired mirror submilli-tsc-contract")
        if source is not None and UPSTREAM in source:
            problems.append(f"{label}: {name} comes from {source}")
        elif name in (FRONT_END, ENGINE) and source != REGISTRY:
            problems.append(f"{label}: {name} comes from {source or 'a path'}, not from crates.io")
        if name in (FRONT_END, ENGINE):
            counts[name] = counts.get(name, 0) + 1
            if version != pin[name]:
                problems.append(f"{label}: {name} is at {version}, not the pin {pin[name]}")
    for name, count in sorted(counts.items()):
        if count != 1:
            problems.append(f"{label}: {count} packages named {name}")
    return problems


def check_release(crate, recorded, pin, same_sources):
    """Problems of the release of `crate` that cargo made from the commit
    `recorded`: the engine's is the pin's; the contract crate's has the
    pin's sources (`same_sources(commit)`), as it is released on its own."""
    if recorded == pin["commit"]:
        return []
    if recorded is None:
        return [f"{crate} {pin[crate]}: the release records no clean commit"]
    if crate == ENGINE:
        return [f"{crate} {pin[crate]} was made from {recorded}, not the pin {pin['commit']}"]
    if not same_sources(recorded):
        return [f"{crate} {pin[crate]} was made from {recorded}, whose sources are not the pin's ({pin['commit']})"]
    return []


def contract_sources_are_the_pins(pin):
    """Whether the contract crate's sources at a commit are those at the
    pin, by the reference checkout."""
    checkout = os.environ.get("SUBMILLI_PUBLIC_DIR") or str(Path.home() / "git" / "submilli-public")
    return sources_are_the_same(checkout, pin["commit"], "crates/submilli-front-end/src")


def sources_are_the_same(checkout, base, path):
    """Whether `path` at a commit is as at `base` in the repository
    `checkout`; exits where git cannot tell (no checkout, no such commit)."""

    def same(commit):
        result = subprocess.run(
            ["git", "-C", checkout, "diff", "--quiet", commit, base, "--", path],
            capture_output=True,
            text=True,
            check=False,
        )
        if result.returncode not in (0, 1):
            sys.exit(f"check-contract: {checkout} cannot compare {commit} with {base}: {result.stderr.strip()} (run scripts/fetch-references.sh)")
        return result.returncode == 0

    return same


def recorded_commit(manifest_path):
    """The commit cargo recorded in the release whose manifest is
    `manifest_path`; None where it recorded none, or a tree with changes no
    commit holds (`dirty`)."""
    info = Path(manifest_path).parent / ".cargo_vcs_info.json"
    try:
        recorded = json.loads(info.read_text())["git"]
        return None if recorded.get("dirty") else recorded["sha1"]
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return None


def check_releases(metadata, pin):
    """`check_release` of each upstream crate of a `cargo metadata` result."""
    problems = []
    for package in metadata.get("packages", []):
        if package.get("name") in (FRONT_END, ENGINE):
            recorded = recorded_commit(package["manifest_path"])
            problems += check_release(package["name"], recorded, pin, contract_sources_are_the_pins(pin))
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


def cargo_metadata(manifest):
    """(`cargo metadata` of the workspace of `manifest`, its failure)."""
    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", str(ROOT / manifest)],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return None, f"{manifest}: cargo metadata failed: {result.stderr.strip()[-300:]}"
    return json.loads(result.stdout), None


def check():
    pin = pin_of(FETCH.read_text())
    if pin is None:
        return ["scripts/fetch-references.sh sets no CONTRACT_PIN, CONTRACT_FRONT_END and CONTRACT_ENGINE"]
    problems = []
    manifests = sorted({*REQUIRED, *(str(p.relative_to(ROOT)) for p in ROOT.glob("crates/*/Cargo.toml")), "Cargo.toml"})
    for manifest in manifests:
        path = ROOT / manifest
        if path.exists():
            problems += check_manifest(manifest, path.read_text(), REQUIRED.get(manifest, set()))
        else:
            problems.append(f"{manifest} is missing")
    for lock, required in LOCKS.items():
        problems += check_lock(lock, (ROOT / lock).read_text(), pin, required)
    for workspace in WORKSPACES:
        metadata, failure = cargo_metadata(workspace)
        if metadata is None:
            problems.append(failure)
            continue
        problems += check_features(workspace, metadata)
        if workspace == PARITY:
            problems += check_releases(metadata, pin)
    if not problems:
        print(
            f"contract: {FRONT_END} {pin[FRONT_END]} and {ENGINE} {pin[ENGINE]} "
            f"from crates.io, the sources of {pin['commit'][:8]}"
        )
    return problems


def selftest():
    commit = "a" * 40
    other = "b" * 40
    pin = {"commit": commit, FRONT_END: "0.9.1", ENGINE: "0.6.10"}
    failures = []

    def expect(label, problems, wanted):
        text = "\n".join(problems)
        if (wanted == "") != (not problems) or wanted not in text:
            failures.append(f"{label}: expected {wanted!r}, got {problems!r}")

    lines = f"x\nCONTRACT_PIN={commit}\nCONTRACT_FRONT_END=0.9.1\nCONTRACT_ENGINE=0.6.10\n"
    expect("the pin is read", [] if pin_of(lines) == pin else ["no"], "")
    expect("a short commit is none", [] if pin_of(lines.replace(commit, "abc")) is None else ["read"], "")
    expect("a missing version is none", [] if pin_of(lines.replace("CONTRACT_ENGINE=0.6.10", "")) is None else ["read"], "")
    git = f'git = "https://{UPSTREAM}"'
    section = "[dependencies]\n"
    good = section + 'submilli-front-end = "0.9"\n'
    front_end = {FRONT_END}
    expect("a version", check_manifest("m", good, front_end), "")
    inline = section + 'submilli-front-end = { version = "0.9", default-features = false }\n'
    expect("an inline table", check_manifest("m", inline, front_end), "")
    expect(
        "a git source",
        check_manifest("m", section + f'submilli-front-end = {{ {git}, rev = "{commit}" }}\n', front_end),
        "comes from git",
    )
    expect(
        "a path",
        check_manifest("m", section + 'submilli-front-end = { version = "0.9", path = "../x" }\n', front_end),
        "comes from path",
    )
    expect("no version", check_manifest("m", section + "submilli-front-end = { optional = true }\n", front_end), "no version")
    expect(
        "a renamed one from git",
        check_manifest("m", section + f'engine = {{ package = "submilli-engine", {git} }}\n', set()),
        "submilli-engine comes from git",
    )
    expect(
        "another crate of the repository",
        check_manifest("m", section + f'submilli-build = {{ {git} }}\n', set()),
        "submilli-build comes from git",
    )
    expect(
        "test-support",
        check_manifest("m", inline.replace("default-features = false", 'features = ["test-support"]'), front_end),
        "turns on `test-support`",
    )
    expect(
        "test-support through a feature",
        check_manifest("m", good + '[features]\nx = ["submilli-front-end/test-support"]\n', front_end),
        "a feature turns on",
    )
    expect(
        "test-support through a weak feature",
        check_manifest("m", good + '[features]\nx = ["submilli-front-end?/test-support"]\n', front_end),
        "a feature turns on",
    )
    table = '[dev-dependencies.submilli-front-end]\nversion = "0.9"\n'
    expect("a table", check_manifest("m", table, front_end), "")
    expect("a table from git", check_manifest("m", table + git + "\n", front_end), "comes from git")
    expect(
        "a table with test-support",
        check_manifest("m", table + 'features = ["test-support"]\n', front_end),
        "turns on `test-support`",
    )
    expect(
        "a target table",
        check_manifest("m", "[target.'cfg(unix)'.dependencies.submilli-front-end]\n" + git + "\n", front_end),
        "no version",
    )
    expect(
        "test-support through a renamed dependency's feature",
        check_manifest(
            "m",
            section
            + 'fe = { package = "submilli-front-end", version = "0.9" }\n[features]\nx = ["fe/test-support"]\n',
            front_end,
        ),
        "(fe)",
    )
    expect(
        "a name outside the dependencies",
        check_manifest("m", '[features]\nsubmilli-front-end = "0.9"\n', front_end),
        "does not depend on submilli-front-end",
    )
    expect("a required crate missing", check_manifest("m", "", {ENGINE}), "does not depend on submilli-engine")
    expect(
        "the mirror",
        check_manifest("m", good + 'submilli-tsc-contract = { path = "../x" }\n', front_end),
        "retired mirror",
    )
    lock = f'[[package]]\nname = "submilli-front-end"\nversion = "0.9.1"\nsource = "{REGISTRY}"\n'
    expect("a lock at the pin", check_lock("l", lock, pin, front_end), "")
    expect("a lock at another version", check_lock("l", lock.replace("0.9.1", "0.9.2"), pin, front_end), "not the pin 0.9.1")
    from_git = lock.replace(REGISTRY, f"git+https://{UPSTREAM}?rev={commit}#{commit}")
    expect("a lock from git", check_lock("l", from_git, pin, front_end), "comes from git+")
    ssh = f'[[package]]\nname = "submilli-build"\nsource = "git+ssh://git@{UPSTREAM}?rev={other}#{other}"\n'
    expect("another crate of the repository locked", check_lock("l", lock + ssh, pin, front_end), "submilli-build comes from")
    path = '[[package]]\nname = "submilli-front-end"\nversion = "0.9.1"\n'
    expect("a path front end", check_lock("l", path, pin, front_end), "comes from a path")
    expect("two front ends", check_lock("l", lock + lock, pin, front_end), "2 packages")
    expect("no engine", check_lock("l", lock, pin, {FRONT_END, ENGINE}), "0 packages named submilli-engine")
    expect(
        "the mirror in a lock",
        check_lock("l", lock + '[[package]]\nname = "submilli-tsc-contract"\n', pin, front_end),
        "retired",
    )
    same, differ = (lambda _: True), (lambda _: False)
    expect("the engine at the pin", check_release(ENGINE, commit, pin, differ), "")
    expect("the engine of another commit", check_release(ENGINE, other, pin, same), "not the pin")
    expect("the contract of the pin's sources", check_release(FRONT_END, other, pin, same), "")
    expect("the contract of other sources", check_release(FRONT_END, other, pin, differ), "are not the pin's")
    expect("a release of no commit", check_release(ENGINE, None, pin, same), "records no clean commit")
    with tempfile.TemporaryDirectory() as directory:
        manifest = Path(directory) / "Cargo.toml"
        info = Path(directory) / ".cargo_vcs_info.json"
        packages = {"packages": [{"name": ENGINE, "manifest_path": str(manifest)}, {"name": "serde", "manifest_path": "-"}]}
        expect("a release with no record", check_releases(packages, pin), "records no clean commit")
        for text, wanted in (
            ("not json", "records no clean commit"),
            ("[]", "records no clean commit"),
            ('{"git": {"sha1": "%s", "dirty": true}}' % commit, "records no clean commit"),
            ('{"git": {"sha1": "%s"}}' % other, "not the pin"),
            ('{"git": {"sha1": "%s"}}' % commit, ""),
        ):
            info.write_text(text)
            expect(f"a release that records {text[:40]}", check_releases(packages, pin), wanted)
    # This repository's own history stands for upstream's: a path no commit
    # has is the same at both, the empty tree differs from it, and an
    # unknown commit is no answer.
    same = sources_are_the_same(str(ROOT), "HEAD", "no-such-path")
    expect("the same sources", [] if same("HEAD") else ["differ"], "")
    empty_tree = "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
    differs = sources_are_the_same(str(ROOT), "HEAD", "scripts")(empty_tree)
    expect("other sources", ["differ"] if not differs else [], "differ")
    try:
        same("0" * 40)
        failures.append("an unknown commit: compared")
    except SystemExit:
        pass
    node = lambda features: {"id": f"{REGISTRY}#submilli-front-end@0.9.1", "features": features}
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
