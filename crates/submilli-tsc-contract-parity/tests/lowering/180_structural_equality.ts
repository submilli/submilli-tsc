// result: 0
// `===` on two arrays or two objects (INT-006) is the runtime's
// structural equality, the operator's O-125 (row `structural-equality`):
// two arrays of equal elements, and two objects of equal fields, are
// equal, where JavaScript compares them by identity. (So checks 2, 6 and
// 8 state the runtime's result, not node's: the one difference the row
// approves.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function same(a: string[], b: string[]): boolean {
  return a === b;
}
function differ(a: string[], b: string[]): boolean {
  return a !== b;
}
function sameObject(a: object | null, b: object | null): boolean {
  return a === b;
}
function parsed(text: string): object | null {
  const value = JSON.parse(text);
  return typeof value === "object" ? value : null;
}
function main(): number {
  const a = parsed("{\"a\":1}");
  check(sameObject(a, a), 7);
  check(sameObject(a, parsed("{\"a\":1}")), 8);
  check(!sameObject(a, parsed("{\"a\":2}")), 9);
  check(!sameObject(a, null), 10);
  const xs = "a,b".split(",");
  const ys = "a,b".split(",");
  check(same(xs, xs), 1);
  check(same(xs, ys), 2);
  check(!same(xs, "a".split(",")), 3);
  check(!same(xs, "a,c".split(",")), 4);
  check(differ(xs, "b,a".split(",")), 5);
  check(!differ(xs, ys), 6);
  return failed;
}
