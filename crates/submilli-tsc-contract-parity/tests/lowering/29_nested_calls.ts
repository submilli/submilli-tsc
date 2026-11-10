// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function square(n: number): number {
  return n * n;
}
function add(a: number, b: number): number {
  return a + b;
}
function main(): number {
  check(square(add(1, 2)) === 9, 1);
  check(add(square(add(1, 2)), square(add(square(1), 3)) + 1) === 26, 2);
  check(add(add(add(1, 1), 1), add(1, add(1, 1))) === 6, 3);
  return failed;
}
