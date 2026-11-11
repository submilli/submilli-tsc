// result: 0
// `%=` at the edge values of `%`: a zero result has the dividend's sign,
// and an infinite divisor gives the dividend. Upstream defect, row
// `remainder-operator` (SUB-2201): the back end gives +0 and NaN.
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
  let y = -1;
  y %= 1;
  check(1 / y < 0, 1);
  let z = 5;
  z %= 1 / 0;
  check(z === 5, 2);
  return failed;
}
