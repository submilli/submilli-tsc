// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  let x = 1;
  let seen = 0;
  if (x < 2) {
    let x = 10;
    seen = seen + x;
    check(x === 10, 1);
    if (x > 5) {
      const x = 9;
      seen = seen + x;
      check(x === 9, 2);
    }
    x = x + 1;
    check(x === 11, 3);
  }
  check(x === 1, 4);
  check(seen === 19, 5);
  return failed;
}
