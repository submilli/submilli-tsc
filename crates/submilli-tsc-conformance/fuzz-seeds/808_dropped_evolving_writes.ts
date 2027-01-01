// result: 0
// The writes INT-105 lowers whose value is dropped: a logical assignment
// of an evolving variable (`let v;`, TypeScript's auto type) as a comma's
// operand, in parentheses, under `void` and in a `for`'s initializer and
// update, each the write of its statement form (the slot's value, I-524);
// an assignment in parentheses as a statement.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  let a;
  a ??= 1, a ??= 2;
  check(a === 1, 1);
  let b;
  (b ||= "x");
  check(b === "x", 2);
  let c;
  void (c ??= 3);
  check(c === 3, 3);
  let d;
  void (d ??= 4, d ||= 5);
  check(d === 4, 4);
  let e;
  let n = 0;
  for (e ??= 10; n < 2; e ??= 20) {
    n = n + 1;
  }
  check(e === 10 && n === 2, 5);
  let f;
  f = 6;
  (f &&= 7), (f ??= 8);
  check(f === 7, 6);
  let g = 0;
  (g = 9);
  check(g === 9, 7);
  return failed;
}
