// result: 0
// A `switch` on a value of a type parameter (INT-055): bounded by a union
// of strings and of numbers, compared with literal labels and with an
// expression label; a value of `unknown`; a value of an object type
// compared with `===` as the runtime compares objects, by structure (the
// operator's O-125, row `structural-equality`; JavaScript compares their
// identity, and gives 0 for check 8's call).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function named<T extends "a" | "b">(t: T): number {
  switch (t) {
    case "a":
      return 1;
    default:
      return 2;
  }
}
function numbered<N extends number>(n: N, other: N): string {
  switch (n) {
    case 0:
      return "zero";
    case other:
      return "same";
    default:
      return "else";
  }
}
function anything(u: unknown): string {
  switch (u) {
    case 1:
      return "one";
    case "1":
      return "string";
    case null:
      return "null";
    case undefined:
      return "undefined";
    default:
      return "other";
  }
}
const first = { id: 1 };
const second = { id: 2 };
function identity(o: { id: number }): number {
  switch (o) {
    case first:
      return 1;
    case second:
      return 2;
    default:
      return 0;
  }
}
function main(): number {
  check(named("a") === 1 && named("b") === 2, 1);
  check(numbered(0, 3) === "zero" && numbered(3, 3) === "same", 2);
  check(numbered(4, 3) === "else", 3);
  check(anything(1) === "one" && anything("1") === "string", 4);
  check(anything(null) === "null" && anything(undefined) === "undefined", 5);
  check(anything(true) === "other" && anything({}) === "other", 6);
  check(identity(first) === 1 && identity(second) === 2, 7);
  check(identity({ id: 1 }) === 1 && identity({ id: 3 }) === 0, 8);
  return failed;
}
