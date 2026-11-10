// result: 0
// `%=` on a local, a parameter and a global, as `x = x % y`, with the
// runtime's results at the edge values of row `remainder-operator`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
let total = 100;
let atTop = 10;
atTop %= 4;
function wrap(n: number, m: number): number {
  n %= m;
  return n;
}
function main(): number {
  let x = 17;
  x %= 5;
  check(x === 2, 1);
  x %= 2;
  check(x === 0, 2);
  check(wrap(-7, 3) === -1, 3);
  check(wrap(5.5, -2) === 1.5, 4);
  total %= 7;
  check(total === 2, 5);
  check(atTop === 2, 6);
  let multiples = 0;
  let i = 0;
  while (i < 20) {
    let j = i;
    j %= 3;
    if (j === 0) {
      multiples = multiples + 1;
    }
    i = i + 1;
  }
  check(multiples === 7, 7);
  // The runtime's +0 (JavaScript: -0).
  let y = -1;
  y %= 1;
  check(1 / y > 0, 8);
  // The runtime's NaN (JavaScript: 5).
  let z = 5;
  z %= 1 / 0;
  check(z !== z, 9);
  return failed;
}
