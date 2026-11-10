// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
let x = 1, y = 2, z = 3;
function main(): number {
  let a = x, b = y;
  const c = z, d = 0;
  check(a === 1, 1);
  check(b === 2, 2);
  check(c === 3, 3);
  check(d + a + b + c === 6, 4);
  return failed;
}
