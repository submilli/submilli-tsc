// result: 0
// `%` on numbers. The runtime computes `a - trunc(a / b) * b` (row
// `remainder-operator`, docs/divergences.md §12): JavaScript's remainder for
// integers below 2^53 and quotients computed exactly, as checks 1 to 13 give
// it; elsewhere the checks state the runtime's results.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function rem(a: number, b: number): number {
  return a % b;
}
function main(): number {
  check(rem(7, 3) === 1, 1);
  check(rem(-7, 3) === -1, 2);
  check(rem(7, -3) === 1, 3);
  check(rem(-7, -3) === -1, 4);
  check(rem(5.5, 2) === 1.5, 5);
  check(rem(-5.5, 2) === -1.5, 6);
  check(rem(123456789, 1000) === 789, 7);
  check(rem(10000000000000000, 7) === 4, 8);
  check(rem(0, 5) === 0, 9);
  const byZero = rem(1, 0);
  check(byZero !== byZero, 10);
  const ofInfinity = rem(1 / 0, 2);
  check(ofInfinity !== ofInfinity, 11);
  check(7 % 3 === 1, 12);
  check(2 + 7 % 3 * 2 === 4, 13);
  // A zero result is +0 (JavaScript: -0 for a negative dividend).
  check(1 / rem(-1, 1) > 0, 14);
  check(1 / rem(-4, 2) > 0, 15);
  check(1 / rem(-0, 5) > 0, 16);
  // An infinite divisor gives NaN (JavaScript: the dividend, 5).
  const byInfinity = rem(5, 1 / 0);
  check(byInfinity !== byInfinity, 17);
  // Past 2^53 the quotient is inexact (JavaScript: 1).
  check(rem(1e17, 3) === 0, 18);
  // A quotient that rounds to an integer gives 0 (JavaScript:
  // 0.09999999999999995 and 0.19999999999999946).
  check(rem(1, 0.1) === 0, 19);
  check(rem(10, 0.2) === 0, 20);
  return failed;
}
