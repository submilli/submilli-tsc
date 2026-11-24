// result: 0
// A class's static fields as the targets of an array pattern, an object
// pattern and a `for…of` head, each written as its global (INT-024's
// review, round 1).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  static n: number = 0;
  static m: number = 0;
}
function main(): number {
  [C.n, C.m] = [1, 2];
  check(C.n === 1 && C.m === 2, 1);
  let sum = 0;
  for (C.n of [3, 4]) { sum += C.n; }
  check(sum === 7 && C.n === 4, 2);
  ({ a: C.m } = { a: 9 });
  check(C.m === 9, 3);
  return failed;
}
