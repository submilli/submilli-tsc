// result: 0
// console: 3.141592653589793 2.718281828459045
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(Math.floor(2.7) === 2, 1);
  check(Math.ceil(2.1) === 3, 2);
  check(Math.round(2.5) === 3, 3);
  check(Math.abs(-4) === 4, 4);
  check(Math.sqrt(81) === 9, 5);
  check(Math.pow(2, 10) === 1024, 6);
  check(Math.trunc(-2.7) === -2, 7);
  check(Math.sign(-3) === -1, 8);
  check(Math.max(1, 5, 3) === 5, 9);
  check(Math.min(4, 2, 8) === 2, 10);
  check(Math.PI > 3.14 && Math.PI < 3.15, 11);
  check(Math.E > 2.71 && Math.E < 2.72, 12);
  check(Math.floor(-0.5) === -1, 13);
  check(Math.cbrt(27) === 3, 14);
  check(Math.imul(3, 4) === 12, 15);
  check(Math.atan2(0, 1) === 0, 16);
  const r = Math.random();
  check(r >= 0 && r < 1, 17);
  console.log(Math.PI, Math.E);
  return failed;
}
