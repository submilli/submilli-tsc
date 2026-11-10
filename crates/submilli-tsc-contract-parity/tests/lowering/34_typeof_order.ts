// result: 0
// `typeof` of a declaration made later in the script.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function call(f: typeof later): number {
  return f(2);
}
function same(x: typeof size): number {
  return x;
}
const size = 5;
const same1: typeof base = 1;
const base = 1;
function later(n: number): number {
  return n * 10;
}
function main(): number {
  check(call(later) === 20, 1);
  check(same(size) === 5, 2);
  check(same1 === base, 3);
  return failed;
}
