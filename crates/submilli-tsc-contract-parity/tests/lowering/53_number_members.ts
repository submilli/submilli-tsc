// result: 0
// console: 9007199254740991 Infinity NaN
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  const n = 3.14159;
  check(n.toFixed(2) === "3.14", 1);
  check((10).toString(2) === "1010", 2);
  check(Number.isInteger(5), 3);
  check(!Number.isInteger(5.5), 4);
  check(Number.MAX_SAFE_INTEGER === 9007199254740991, 5);
  check(Number.EPSILON > 0, 6);
  check(Number.parseFloat("1.5") === 1.5, 7);
  check(Number.parseInt("42", 10) === 42, 8);
  check(isNaN(NaN), 9);
  check(!isNaN(1), 10);
  check(isFinite(1), 11);
  check(!isFinite(Infinity), 12);
  check(Number.isFinite(2), 13);
  check(Number.isNaN(NaN), 14);
  check(!Number.isSafeInteger(9007199254740992), 15);
  check((0.5).toPrecision(2) === "0.50", 16);
  check(Number.NEGATIVE_INFINITY < 0, 17);
  check((5).valueOf() === 5, 18);
  console.log(Number.MAX_SAFE_INTEGER, Infinity, NaN);
  return failed;
}
