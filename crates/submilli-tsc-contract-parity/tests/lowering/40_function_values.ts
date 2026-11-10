// result: 0
// Functions as values: compared, held by a global and a local, reassigned,
// passed and called through.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function inc(n: number): number {
  return n + 1;
}
function dec(n: number): number {
  return n - 1;
}
let current: (n: number) => number = inc;
function swap(): void {
  current = dec;
}
function pick(up: boolean): (n: number) => number {
  if (up) {
    return inc;
  }
  return dec;
}
function main(): number {
  const f = inc;
  check(f === inc, 1);
  check(f !== dec, 2);
  check(current(1) === 2, 3);
  swap();
  check(current(1) === 0, 4);
  check(current === dec, 5);
  let g = pick(true);
  check(g(5) === 6, 6);
  g = pick(false);
  check(g(5) === 4, 7);
  return failed;
}
