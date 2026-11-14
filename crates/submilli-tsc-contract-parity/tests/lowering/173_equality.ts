// result: 0
// `===` and `!==` on values of any types (INT-006): numbers (`NaN`, the
// zeros), strings, `null` and `undefined`, unions that share a member or
// none, `unknown`, a type parameter, literals, functions (by identity)
// and one array with itself. Two arrays of equal elements are script
// 180: the runtime compares them by structure (O-125).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function eqn(a: number | null, b: number | null): boolean {
  return a === b;
}
function nes(a: string | undefined, b: string | undefined): boolean {
  return a !== b;
}
function equ(a: unknown, b: unknown): boolean {
  return a === b;
}
function eqt<T>(a: T, b: T): boolean {
  return a === b;
}
function mixed(a: string | number, b: number | boolean): boolean {
  return a === b;
}
function isNull(a: string | null): boolean {
  return a === null;
}
function isUndefined(a: number | undefined): boolean {
  return a === undefined;
}
function nullish(a: null | undefined): boolean {
  return a === null;
}
function lits(a: "a" | "b", b: "b" | "c"): boolean {
  return a === b;
}
function one(): number {
  return 1;
}
function two(): number {
  return 2;
}
function eqf(a: () => number, b: () => number): boolean {
  return a === b;
}
function main(): number {
  check(eqn(1, 1), 1);
  check(!eqn(1, 2), 2);
  check(!eqn(1, null), 3);
  check(eqn(null, null), 4);
  check(!eqn(NaN, NaN), 5);
  check(eqn(0, -0), 6);
  check(nes("a", "b"), 7);
  check(!nes("a", "a"), 8);
  check(nes("a", undefined), 9);
  check(!nes(undefined, undefined), 10);
  check(equ(1, 1), 11);
  check(!equ(1, "1"), 12);
  check(equ("x", "x"), 13);
  check(!equ(null, undefined), 14);
  check(equ(null, null), 15);
  check(equ(undefined, undefined), 16);
  check(!equ(0, false), 17);
  check(!equ("", false), 18);
  check(equ(true, true), 19);
  check(!equ(NaN, NaN), 20);
  check(eqt(1, 1), 21);
  check(!eqt("a", "b"), 22);
  check(eqt(null, null), 23);
  check(mixed(1, 1), 24);
  check(!mixed("1", 1), 25);
  check(!mixed(1, true), 26);
  check(isNull(null), 27);
  check(!isNull(""), 28);
  check(isUndefined(undefined), 29);
  check(!isUndefined(0), 30);
  check(nullish(null), 31);
  check(!nullish(undefined), 32);
  check(lits("b", "b"), 33);
  check(!lits("a", "b"), 34);
  check(eqf(one, one), 35);
  check(!eqf(one, two), 36);
  check(equ(one, one), 37);
  check(!equ(one, two), 38);
  const xs = "a,b".split(",");
  check(equ(xs, xs), 39);
  check(xs === xs, 40);
  return failed;
}
