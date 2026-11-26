// result: 0
// `typeof` of a member read by a literal key through a `?.` that tests
// nothing (I-320, INT-025): the value TypeScript types as never nullish,
// whose chain is the plain access, and beside it one that may be absent.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const c = { f: 1 };
interface I {
  f: number;
  m(): number;
}
function of(i: I | undefined): string {
  return typeof i?.["m"];
}
function narrowed(o: { k?: number }): number {
  if (o?.["k"] !== undefined) {
    return o?.["k"] + 1;
  }
  return 0;
}
function main(): number {
  check(typeof c?.["toString"] === "function", 1);
  check(typeof c?.["f"] === "number", 2);
  check(of({ f: 1, m: (): number => 2 }) === "function" && of(undefined) === "undefined", 3);
  check(narrowed({ k: 2 }) === 3 && narrowed({}) === 0, 4);
  return failed;
}
