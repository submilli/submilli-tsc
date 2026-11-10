// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  const a = -5;
  let b = 3;
  const c = -b;
  const d = ~a;
  check(c === -3, 1);
  check(d === 4, 2);
  check(+b === 3, 3);
  check(-(1) === -1, 4);
  check(~b === -4, 5);
  check(- -b === 3, 6);
  check(a + -c + d + +b - 3 + -(1) === 1, 7);
  return failed;
}
