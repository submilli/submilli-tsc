// result: 0
// parseInt of an integer of more digits than a double holds is the
// double nearest to the digits, in any radix. Upstream defect, row
// `parse-int-precision`: the back end gives 1.2345678901234566e+29, one
// unit in the last place below, and in radix 36 one above.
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
