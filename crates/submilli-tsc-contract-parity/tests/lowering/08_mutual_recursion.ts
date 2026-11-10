// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function even(n: number): boolean {
  if (n < 1) {
    return true;
  }
  return odd(n - 1);
}
function odd(n: number): boolean {
  if (n < 1) {
    return false;
  }
  return even(n - 1);
}
function main(): number {
  check(even(10), 1);
  check(!even(7), 2);
  check(odd(7), 3);
  check(!odd(0), 4);
  return failed;
}
