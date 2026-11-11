// result: 0
// toPrecision and toExponential at an exact tie take the larger value
// (ECMA-262: "if there are two such values of n, pick the larger").
// Upstream defect, row `number-format-ties`: the back end rounds the tie
// to even (1.2, 2, 1.2e+0, 2e+0).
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
  check((1.25).toPrecision(2) === "1.3", 1);
  check((2.5).toPrecision(1) === "3", 2);
  check((1.25).toExponential(1) === "1.3e+0", 3);
  check((2.5).toExponential(0) === "3e+0", 4);
  return failed;
}
