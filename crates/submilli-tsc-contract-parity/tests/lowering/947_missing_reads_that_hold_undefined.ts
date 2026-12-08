// result: 0
// Row `missing-value` (INT-010), upstream's front-end tests
// `holds_undefined.ts` and `idioms.ts` (SUB-2148) as a script: a read
// whose type already has room for `undefined` gives it for a missing
// element or key, and never throws; the idioms that check for a missing
// value run as JavaScript runs them.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function describe(x: unknown): string {
  return x === undefined ? "undefined" : String(x);
}
interface Item {
  count: number;
}
function main(): number {
  const data: Record<string, unknown> = { a: 1 };
  check(describe(data["missing"]) === "undefined", "Record<string, unknown>");
  const id = data.sessionId;
  check(typeof id !== "string", "an envelope field checked by typeof");
  const maybe: (string | undefined)[] = ["x"];
  const element = maybe[3];
  check(element === undefined, "(string | undefined)[]");
  check(describe(maybe[-1]) === "undefined", "a negative index");

  const array: string[] = ["1", "2", "3"];
  const x = array[100] ?? "missing";
  check(x === "missing", "a missing element takes the default");
  const counts: Record<string, number> = {};
  for (const k of ["a", "b", "a"]) {
    counts[k] = (counts[k] ?? 0) + 1;
  }
  check(counts["a"] === 2 && counts["b"] === 1, "counting");
  const groups: Record<string, string[]> = {};
  for (const k of ["x", "y", "x"]) {
    if (!groups[k]) groups[k] = [];
    groups[k].push(k);
  }
  check(groups["x"].length === 2 && groups["y"].length === 1, "grouping");
  const byId: Record<string, Item> = {};
  for (const id of ["u1", "u2", "u1"]) {
    const existing = byId[id];
    if (!existing) byId[id] = { count: 1 };
    else existing.count += 1;
  }
  check(byId["u1"].count === 2 && byId["u2"].count === 1, "stored, then checked");
  return failures;
}
