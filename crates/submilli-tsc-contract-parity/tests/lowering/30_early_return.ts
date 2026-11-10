// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function firstAbove(limit: number): number {
  let n = 1;
  while (n < 100) {
    if (n * n > limit) {
      return n;
    }
    n = n + 1;
  }
  return 0 - 1;
}
function main(): number {
  check(firstAbove(40) === 7, 1);
  check(firstAbove(0) === 1, 2);
  check(firstAbove(100000) === -1, 3);
  return failed;
}
