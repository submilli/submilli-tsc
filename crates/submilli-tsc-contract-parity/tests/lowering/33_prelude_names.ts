// result: 0
// Top-level declarations named as values of the prelude shadow them.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
const NaN = 1;
let Infinity = 2;
function parseInt(s: string): number {
  return 7;
}
function isFinite(n: number): boolean {
  return n === 2;
}
function main(): number {
  check(NaN === 1, 1);
  Infinity = Infinity + 1;
  check(Infinity === 3, 2);
  check(parseInt("12") === 7, 3);
  check(isFinite(2), 4);
  check(!isFinite(3), 5);
  return failed;
}
