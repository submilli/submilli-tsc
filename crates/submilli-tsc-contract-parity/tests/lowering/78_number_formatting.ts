// result: 0
// Number formatting away from a tie and with its digits given. (An exact
// tie: script 91; NaN as the digits: script 92; NaN as lastIndexOf's
// position: script 93.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check((1.25).toFixed(1) === "1.3", 1);
  check((2.5).toFixed(0) === "3", 2);
  check((1.35).toPrecision(2) === "1.4", 3);
  check("abc".lastIndexOf("c") === 2, 4);
  check((1.26).toPrecision(2) === "1.3", 5);
  check((1.26).toExponential(1) === "1.3e+0", 6);
  return failed;
}
