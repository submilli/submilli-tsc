// result: 0
// A built-in function's `length` (INT-053): JavaScript's, which the
// language defines for each (ECMA-262: `parseInt` 2, `Math.max` 2,
// `Math.abs` 1, `isNaN` 1, the `String` constructor 1), read off the
// function of the global scope read as a value (INT-052), and `Date.UTC` 7
// (INT-155).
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
  check(parseInt.length === 2, 1);
  check(Math.max.length === 2, 2);
  check(Math.abs.length === 1, 3);
  check(isNaN.length === 1, 4);
  check(String.length === 1, 5);
  check(Date.UTC.length === 7, 6);
  return failed;
}
