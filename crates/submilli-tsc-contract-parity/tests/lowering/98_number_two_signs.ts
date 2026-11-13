// result: 0
// Number of a text with two signs is NaN (ECMA-262, StringToNumber). The
// back end read both signs (1, 1, -1, -1) until `b13b1727` (row
// `number-two-signs`, SUB-2250).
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
  check(Number.isNaN(Number("++1")), 1);
  check(Number.isNaN(Number("--1")), 2);
  check(Number.isNaN(Number("+-1")), 3);
  check(Number.isNaN(Number("-+1")), 4);
  return failed;
}
