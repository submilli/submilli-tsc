// result: 0
// `%` where the quotient is not computed exactly, or the result is a zero,
// or the divisor is infinite: a zero result has the dividend's sign, an
// infinite divisor gives the dividend, and the remainder is exact. The
// back end computed `a - trunc(a / b) * b` (+0, NaN, 0) until `b13b1727`
// (row `remainder-operator`, SUB-2201).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function rem(a: number, b: number): number {
  return a % b;
}
function main(): number {
  check(1 / rem(-1, 1) < 0, 1);
  check(1 / rem(-4, 2) < 0, 2);
  check(1 / rem(-0, 5) < 0, 3);
  check(rem(5, 1 / 0) === 5, 4);
  check(rem(1e17, 3) === 1, 5);
  check(rem(1, 0.1) === 0.09999999999999995, 6);
  check(rem(10, 0.2) === 0.19999999999999946, 7);
  return failed;
}
