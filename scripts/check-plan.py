#!/usr/bin/env python3
"""Validate the plan table and the references into it.

Checks docs/plan.md (ids, statuses, dependencies, readiness, at most one
active issue, work items for active and finished issues), that every owner
issue named in docs/divergences.md and docs/contract-divergences.md exists,
that decision ids are well formed, and that contract divergence rows follow
their workflow. Exit 1 with one line per problem.

    scripts/check-plan.py
    scripts/check-plan.py --approvals-unchanged <commit>

The second form also fails when, since <commit>, the working tree's
docs/contract-divergences.md gained an `Approved` or `Rejected` status,
changed an Approval cell, dropped a row, or marked a row `Implemented`
without an approval: only the operator approves (D-022). Notes appended to
an Approval cell pass (D-311), and so does a row going from `Approved` to
`Implemented` whose agent notes after the operator's words changed (D-749).
The loop script runs it after every session.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ID = re.compile(r"^[A-Z]+-[0-9]+$")
# A plan issue named in a table row; `SUB-<n>` is a Linear issue, never a
# plan issue.
ID_IN_TEXT = re.compile(r"\b(?!SUB-)[A-Z]{3}-[0-9]{3}\b")
STATUSES = {"Planned", "Ready", "In progress", "Review", "Blocked", "Done"}
CONTRACT = "docs/contract-divergences.md"
CONTRACT_ID = re.compile(r"^CD-[0-9]{3}$")
CONTRACT_STATUSES = {"Proposed", "Approved", "Rejected", "Implemented"}
CELL_SPLIT = re.compile(r"(?<!\\)\|")
# The end of the operator's words in an Approval cell: what follows is the
# agent's notes (D-749).
OPERATOR_WORDS_END = re.compile(r"at the operator's explicit request(?: \(D-[0-9]{3,4}\))?\.")


def table_rows(path, text=None):
    """Yield the cells of each markdown table row, splitting on unescaped pipes."""
    if text is None:
        text = path.read_text()
    for number, line in enumerate(text.splitlines(), 1):
        if line.startswith("|") and not re.match(r"^\|\s*-", line):
            cells = [c.strip() for c in CELL_SPLIT.split(line)[1:-1]]
            yield number, cells


def check_plan(problems):
    path = ROOT / "docs/plan.md"
    issues = {}
    order = []
    for number, cells in table_rows(path):
        if not cells or not ID.match(cells[0]):
            continue
        if len(cells) != 5:
            problems.append(f"docs/plan.md:{number}: {cells[0]} has {len(cells)} cells, expected 5")
            continue
        issue_id, status, _title, depends, acceptance = cells
        if issue_id in issues:
            problems.append(f"docs/plan.md:{number}: duplicate id {issue_id}")
        if status not in STATUSES:
            problems.append(f"docs/plan.md:{number}: {issue_id} has unknown status {status!r}")
        deps = [] if depends in ("—", "-", "") else [d.strip() for d in depends.split(",")]
        if not acceptance:
            problems.append(f"docs/plan.md:{number}: {issue_id} has no acceptance")
        issues[issue_id] = (number, status, deps)
        order.append(issue_id)

    position = {issue_id: index for index, issue_id in enumerate(order)}
    active = [i for i in order if issues[i][1] in ("In progress", "Review")]
    if len(active) > 1:
        problems.append(f"docs/plan.md: more than one active issue: {', '.join(active)}")
    for issue_id in order:
        number, status, deps = issues[issue_id]
        for dep in deps:
            if dep not in issues:
                problems.append(f"docs/plan.md:{number}: {issue_id} depends on unknown {dep}")
            elif position[dep] > position[issue_id]:
                problems.append(f"docs/plan.md:{number}: {issue_id} depends on {dep}, which comes later in the table")
        deps_done = all(issues.get(d, (0, ""))[1] == "Done" for d in deps)
        if status in ("Ready", "In progress", "Review", "Done") and not deps_done:
            problems.append(f"docs/plan.md:{number}: {issue_id} is {status} but not every dependency is Done")
        if status == "Planned" and deps_done:
            problems.append(f"docs/plan.md:{number}: {issue_id} is Planned but every dependency is Done (promote it to Ready)")
        if status in ("In progress", "Review", "Done", "Blocked"):
            if not (ROOT / "docs/work-items" / f"{issue_id}.md").is_file():
                problems.append(f"docs/plan.md:{number}: {issue_id} is {status} but docs/work-items/{issue_id}.md is missing")
    return set(issues)


def check_owner_references(plan_ids, problems):
    for name in ("docs/divergences.md", CONTRACT):
        path = ROOT / name
        for number, line in enumerate(path.read_text().splitlines(), 1):
            if not line.startswith("|"):
                continue
            for found in ID_IN_TEXT.findall(line):
                if found not in plan_ids:
                    problems.append(f"{name}:{number}: unknown plan issue {found}")


def contract_rows(text, problems=None):
    """Map CD id -> (status, approval cell); report malformed rows."""
    rows = {}
    for number, cells in table_rows(None, text):
        if not cells or not CONTRACT_ID.match(cells[0]):
            continue
        if len(cells) != 8:
            if problems is not None:
                problems.append(f"{CONTRACT}:{number}: {cells[0]} has {len(cells)} cells, expected 8")
            continue
        if cells[0] in rows and problems is not None:
            problems.append(f"{CONTRACT}:{number}: duplicate row {cells[0]}")
        rows[cells[0]] = (number, cells[6], cells[7])
    return rows


def check_contract(problems):
    for cd, (number, status, approval) in contract_rows((ROOT / CONTRACT).read_text(), problems).items():
        if status not in CONTRACT_STATUSES:
            problems.append(f"{CONTRACT}:{number}: {cd} has unknown status {status!r}")
        if status == "Proposed" and approval:
            problems.append(f"{CONTRACT}:{number}: {cd} is Proposed but has an approval")
        if status in ("Approved", "Rejected", "Implemented") and not approval:
            problems.append(f"{CONTRACT}:{number}: {cd} is {status} without the operator's approval")


def check_approvals_unchanged(base, problems):
    """Only the operator writes Approved, Rejected or the Approval column."""
    shown = subprocess.run(["git", "-C", str(ROOT), "show", f"{base}:{CONTRACT}"],
                           capture_output=True, text=True)
    before = contract_rows(shown.stdout) if shown.returncode == 0 else {}
    after = contract_rows((ROOT / CONTRACT).read_text())
    for cd, (_, status, approval) in before.items():
        if cd not in after:
            problems.append(f"{CONTRACT}: row {cd} was removed")
    for cd, (number, status, approval) in after.items():
        old_status, old_approval = before.get(cd, (0, "", ""))[1:]
        if status in ("Approved", "Rejected") and status != old_status:
            problems.append(f"{CONTRACT}:{number}: {cd} became {status} since {base}; only the operator approves or rejects")
        # A note appended after the operator's words (a build or pin note, as a
        # re-pin or the row that implements it writes) keeps the approval: the
        # operator's text must stay, unchanged, at the start of the cell (D-311).
        appended = bool(old_approval) and approval.startswith(old_approval)
        # The row that builds an approved divergence sets it `Implemented` and
        # may rewrite the agent's notes after the operator's words (its own
        # "INT-xxx builds it" pointer becomes the evidence); the operator's
        # words, through "entered by the agent at the operator's explicit
        # request (D-nnn).", must stay unchanged at the start of the cell
        # (D-749).
        operator_words = OPERATOR_WORDS_END.search(old_approval)
        built = (status == "Implemented" and old_status in ("Approved", "Implemented")
                 and operator_words is not None
                 and approval.startswith(old_approval[:operator_words.end()]))
        if approval != old_approval and not appended and not built:
            problems.append(f"{CONTRACT}:{number}: {cd} approval changed since {base}; only the operator writes it")
        if status == "Implemented" and old_status not in ("Approved", "Implemented"):
            problems.append(f"{CONTRACT}:{number}: {cd} marked Implemented but was {old_status or 'absent'} at {base}")


def check_decisions(problems):
    path = ROOT / "docs/decisions.md"
    seen = set()
    for number, cells in table_rows(path):
        if cells and re.match(r"^D-[0-9]{3}$", cells[0]):
            if cells[0] in seen:
                problems.append(f"docs/decisions.md:{number}: duplicate decision {cells[0]}")
            seen.add(cells[0])
            if len(cells) != 7:
                problems.append(f"docs/decisions.md:{number}: {cells[0]} has {len(cells)} cells, expected 7")


def main():
    args = sys.argv[1:]
    if args not in ([],) and not (len(args) == 2 and args[0] == "--approvals-unchanged"):
        print(__doc__)
        return 2
    problems = []
    plan_ids = check_plan(problems)
    check_owner_references(plan_ids, problems)
    check_decisions(problems)
    check_contract(problems)
    if args:
        check_approvals_unchanged(args[1], problems)
    for problem in problems:
        print(problem)
    if problems:
        return 1
    print(f"plan: {len(plan_ids)} issues, references consistent")
    return 0


if __name__ == "__main__":
    sys.exit(main())
