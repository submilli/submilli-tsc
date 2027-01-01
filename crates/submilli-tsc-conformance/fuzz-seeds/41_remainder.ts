// result: 0
// `%` on numbers: integers, fractions, signs, zero and NaN operands. (The
// values where the runtime's `a - trunc(a / b) * b` is not JavaScript's
// remainder: script 103.)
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
  return failed;
}
