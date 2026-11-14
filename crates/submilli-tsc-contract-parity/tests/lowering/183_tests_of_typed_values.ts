// result: 0
// `!`, a condition and `typeof` on values whose type the checker knows
// (INT-006): a string, a number, a bigint, an array, a type parameter,
// `null`, `undefined`, a function, a value of the global scope and a
// call's result; and a value of `unknown` narrowed to an object or
// `null` by `typeof`, then by its truth.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function notS(s: string): boolean {
  return !s;
}
function notN(n: number): boolean {
  return !n;
}
function notU(u: unknown): boolean {
  return !u;
}
function notA(a: string[] | null): boolean {
  return !a;
}
function notT<T>(t: T): boolean {
  return !t;
}
function big(b: bigint): boolean {
  return b ? true : false;
}
function bigEq(a: bigint, b: bigint): boolean {
  return a === b;
}
function tn(n: number): boolean {
  return typeof n === "number";
}
function ts(n: number): boolean {
  return typeof n === "string";
}
function tb(b: boolean): boolean {
  return typeof b === "boolean";
}
function tnull(n: null): boolean {
  return typeof n === "object";
}
function tund(n: undefined): boolean {
  return typeof n === "undefined";
}
function tarr(a: string[]): boolean {
  return typeof a === "object";
}
function tfun(f: () => number): boolean {
  return typeof f === "function";
}
function one(): number {
  return 1;
}
function obj(x: unknown): number {
  if (typeof x === "object") {
    const o = x;
    return o === null ? 1 : 2;
  }
  return 0;
}
function objTruthy(x: unknown): number {
  if (typeof x === "object" && x) {
    const o = x;
    return typeof o === "object" ? 1 : 2;
  }
  return 0;
}
function con(): boolean {
  return console ? true : false;
}
function main(): number {
  check(!notS("a"), 1);
  check(notS(""), 2);
  check(!notN(1), 3);
  check(notN(0), 4);
  check(notN(NaN), 5);
  check(notU(null), 6);
  check(!notU("x"), 7);
  check(notA(null), 8);
  check(!notA("".split(",")), 9);
  check(notT(0), 10);
  check(!notT("a"), 11);
  check(big(BigInt(1)), 12);
  check(!big(BigInt(0)), 13);
  check(bigEq(BigInt(5), BigInt(5)), 14);
  check(!bigEq(BigInt(5), BigInt(6)), 15);
  check(tn(1), 16);
  check(!ts(1), 17);
  check(tb(false), 18);
  check(tnull(null), 19);
  check(tund(undefined), 20);
  check(tarr("".split(",")), 21);
  check(tfun(one), 22);
  check(obj(null) === 1, 25);
  check(obj("a".split(",")) === 2, 26);
  check(obj(1) === 0, 27);
  check(objTruthy(null) === 0, 28);
  check(objTruthy("a".split(",")) === 1, 29);
  check(con(), 30);
  check(typeof main === "function", 31);
  check(typeof one() === "number", 32);
  return failed;
}
