// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function n(x: number): number {
  return x;
}
function main(): number {
  check(n(1) + n(2) * n(3) === 7, 1);
  check(n(1) - n(4) / n(2) === -1, 2);
  check((n(5) - n(3)) * n(5) === 10, 3);
  check(n(7) / n(2) === 3.5, 4);
  check(n(10) - n(2) - n(3) === 5, 5);
  check(1 + 2 * 3 - 4 / 2 + (5 - 3) * 5 === 15, 6);
  return failed;
}
