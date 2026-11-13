// result: 0
// parseInt of an integer of more digits than a double holds is the
// double nearest to the digits, in any radix. Upstream defect, row
// `parse-int-precision`: since `b13b1727` the back end gives the nearest
// double in radix 10, but not in radix 36 (checks 2 and 3).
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
  check(parseInt("123456789012345678901234567890") === 1.2345678901234568e+29, 1);
  check(parseInt("123456789012345678901234567890", 36) === 1.436287679432363e+45, 2);
  check(parseInt("9007199254740993", 36) === 1.9896986116031812e+24, 3);
  check(parseInt("zz", 36) === 1295, 4);
  return failed;
}
