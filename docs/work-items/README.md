# Work-item records

Create `<ID>.md` when a plan issue moves to `In progress`. Keep it short and
current: it is the only record besides the commit. Record the current state,
not a narrative; do not retell earlier rounds. Aim for under 20 KB; put a
large inventory (for example every panic site of a module group) in
`<ID>-inventory.md` next to it.

```markdown
# <ID> — <title>

Status: In progress | Review | Blocked | Done
Review base: <commit>
Kind: deletion | ownership | fallibility | representation | product | profile | infrastructure

## Sizing

Files and lines touched, split into mechanical (pure deletion, move, rename)
and semantic; the decision: proceed, or re-plan (decision ID).

## Change map

One row per item. Every item of the diff belongs to a row; a row without its
evidence is unfinished work.

| Item | Kind | What changes | Effect on retained behavior | Evidence |
|---|---|---|---|---|

- Deletion rows name the inbound references cut and where.
- Fallibility and safety rows name the sites (or the inventory file), the
  invariant, and whether it became unrepresentable or `Err`.
- Profile rows name the `docs/divergences.md` row and its hook site.
- Product rows name the `docs/runtime-contract.md` section they implement.

## Floor and ratchet

- Floor before (pin mode, and submilli mode from PRF-000): counts per kind.
- Exclusions added (`conformance/exclusions.tsv`): feature, count, evidence.
- Ratchet before → after (from SAF-001): totals per lint family for the
  touched modules; modules newly at zero and given an inner `deny`.

## Decisions and divergences

- Decisions appended to `docs/decisions.md`: <ids or `none`>
- `docs/divergences.md` rows added, changed or marked Done: <ids or `none`>
- Deferred with owner issue: <ID: what, why, condition> or `none`

## Failing evidence

For new behavior: the tests or probes that fail before the change, the
command and the observed output. `Not applicable` for pure refactors; name
the existing tests and floor kinds that cover the change instead.

## Verification

- `scripts/check.sh`:
- `scripts/check.sh --conformance` (counts before → after, time):
- Timings for `perf` rows (before → after, same machine, same run):

## Review

- Round 1: <reviewer> <major>/<minor>, ...; one line per major finding and its fix.
- Round 2 (only after a major finding):
- Light fix check: confirmed on <date>.

## Blocker

`None.` or: opened <date>, the failed prerequisite, command and output,
remedies tried, the external action needed; resolved <date>, evidence.
```
