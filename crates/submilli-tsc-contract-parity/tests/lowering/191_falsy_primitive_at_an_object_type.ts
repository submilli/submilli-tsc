// result: 0
// The truth of a falsy primitive held at an object type (INT-006): a
// `number` is a `Number` and an `Object` to TypeScript, a `string` a
// `{ readonly length: number }`, and `0`, `""` and `false` are falsy whatever type
// they are read at. Until `3f7ba121` the back end took a value of such a
// type as truthy (row `object-type-value-truthiness`, SUB-1848), and this
// script was in the ledger of upstream defects.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// (PRF-020, D-933: `length` is readonly, O-22 rejects a string at a
// writable `length`.)
interface Sized {
  readonly length: number;
}
function object(x: Object): string {
  return x ? "T" : "F";
}
function wrapper(x: Number): string {
  if (x) {
    return "T";
  }
  return "F";
}
function flag(x: Boolean): string {
  return x ? "T" : "F";
}
function sized(x: Sized): string {
  return x ? "T" : "F";
}
function turns(x: Number): number {
  let count = 0;
  while (x) {
    count = count + 1;
    if (count === 3) {
      return count;
    }
  }
  return count;
}
function absent(x: Number | null): string {
  return x ? "T" : "F";
}
function main(): number {
  check(object(1) === "T", 1);
  check(object(0) === "F", 2);
  check(object("") === "F", 3);
  check(object(false) === "F", 4);
  check(wrapper(2) === "T", 5);
  check(wrapper(0) === "F", 6);
  check(flag(true) === "T", 7);
  check(flag(false) === "F", 8);
  check(sized("ab") === "T", 9);
  check(sized("") === "F", 10);
  check(turns(1) === 3, 11);
  check(turns(0) === 0, 12);
  check(absent(null) === "F", 13);
  check(absent(0) === "F", 14);
  check(absent(4) === "T", 15);
  return failed;
}
