// result: 0
// Row `asserted-path-narrowing` (O-1087, PRF-446): an assignment of what a path
// goes through ends its narrowing past a `!` and parentheses. The repair is a
// test after it; a narrowing that no such assignment meets is TypeScript's.
type Cell = { q: string | number | null; note?: string };
type Row = { a?: { b?: Cell } };
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function row(q: string | number | null): Row {
  return { a: { b: { q } } };
}
function testedAgain(t: Row): string {
  if (typeof t.a!.b!.q !== "string") {
    return "first";
  }
  t = row(7);
  if (typeof t.a!.b!.q === "string") {
    return t.a!.b!.q.toUpperCase();
  }
  return `after ${t.a!.b!.q}`;
}
function keptPastOthers(t: Row, u: Row): number {
  t.a!.b!.q = 5;
  u = row("x");
  u.a!.b = { q: null };
  const n: number = (t.a!).b!.q;
  return u.a!.b!.q === null ? n : 0;
}
function assignedThenWritten(t: Row): string {
  t.a!.b!.q = 5;
  t = row(null);
  t.a!.b!.q = "s";
  const s: string = ((t.a)!.b)!.q;
  return s;
}
// By the value before the assignment TypeScript takes this for never true.
function comparedAfter(t: Row): boolean {
  t.a!.b!.q = 5;
  t = row("x");
  return t.a!.b!.q === "x";
}
function inALoop(ts: Row[]): string {
  let t = row(1);
  let seen = "";
  t.a!.b!.q = 0;
  for (const next of ts) {
    seen += `${typeof t.a!.b!.q},`;
    t = next;
  }
  return seen + typeof t.a!.b!.q;
}
function missingBefore(t: Row): string {
  t.a!.b!.note = undefined;
  t = { a: { b: { q: 1, note: "n" } } };
  return t.a!.b!.note ?? "none";
}
function main(): number {
  check(testedAgain(row("a")) === "after 7", 1);
  check(testedAgain(row(1)) === "first", 2);
  check(keptPastOthers(row(1), row(2)) === 5, 3);
  check(assignedThenWritten(row(1)) === "s", 4);
  check(comparedAfter(row(1)), 5);
  check(inALoop([row("a"), row(null), row(3)]) === "number,string,object,number", 6);
  check(missingBefore(row(1)) === "n", 7);
  return failed;
}
