// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function fact(n: number): number {
  if (n < 2) {
    return 1;
  }
  return n * fact(n - 1);
}
function main(): number {
  check(fact(0) === 1, 1);
  check(fact(1) === 1, 2);
  check(fact(5) === 120, 3);
  check(fact(10) === 3628800, 4);
  return failed;
}
