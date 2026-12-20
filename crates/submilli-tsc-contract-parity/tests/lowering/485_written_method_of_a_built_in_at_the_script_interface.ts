// result: 0
// Methods (INT-039): a method of the script's interface written by name
// onto a built-in value the interface holds (an array, a `Map`) gives the
// value its own property, which the interface's call then calls, as
// JavaScript writes and calls it. (The back end throws at the write:
// SUB-2357, row `built-in-expando-property`, I-161; in the ledger.)
// (PRF-024, D-949) method-slot-write: a write of a method is rejected
// since, so the interfaces declare fields of function types of the
// built-ins' methods' types (the row's repair), which hold the methods.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Joins {
  join: (separator?: string) => string;
}
interface Sized {
  has: (key: string) => boolean;
}
function main(): number {
  const l: Joins = [1, 2];
  check(l.join(",") === "1,2", 1);
  l.join = () => "x";
  check(l.join(",") === "x", 2);
  const m: Sized = new Map<string, number>();
  check(!m.has("a"), 3);
  m.has = () => true;
  check(m.has("a"), 4);
  return failed;
}
