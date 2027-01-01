// result: 0
// `&&` and `||` on booleans, and their short circuit.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
let calls = 0;
function yes(): boolean {
  calls = calls + 1;
  return true;
}
function no(): boolean {
  calls = calls + 1;
  return false;
}
function and(a: boolean, b: boolean): boolean {
  return a && b;
}
function or(a: boolean, b: boolean): boolean {
  return a || b;
}
function main(): number {
  check(and(true, true), 1);
  check(!and(true, false), 2);
  check(!and(false, true), 3);
  check(or(false, true), 4);
  check(or(true, false), 5);
  check(!or(false, false), 6);
  check(!(no() && yes()), 7);
  check(calls === 1, 8);
  check(yes() || no(), 9);
  check(calls === 2, 10);
  check(no() || yes() && yes(), 11);
  check(calls === 5, 12);
  check(true && 1 < 2, 13);
  check(false || 2 > 1, 14);
  return failed;
}
