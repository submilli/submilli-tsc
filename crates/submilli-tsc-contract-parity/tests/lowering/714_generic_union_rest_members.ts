// result: 0
// A generic function's rest parameter of a union (INT-081, I-250, D-479,
// review round 1): the declared member whose instance at the call's type
// arguments the arguments are of, where a member names a type parameter
// in a union, beside one that does not, and where members meet once
// instantiated; the callee reads the value it was passed.
function g<T>(...xs: [T | undefined] | [T]): string { return typeof xs[0]; }
function g2<T, U>(...xs: [T | undefined] | [U]): string { return typeof xs[0]; }
function c01<T>(...xs: [T] | [number]): number { return xs.length; }
function c12<T>(...xs: [T[]] | [T]): number { return xs.length; }
function c11<T>(...xs: [T | string] | [boolean, T]): number { return xs.length; }
function e01<T>(...xs: [T | undefined] | [T, T]): number { return xs.length; }
function e03<T>(...xs: [T[] | T] | [T, T]): number { return xs.length; }
function b01<T, U>(...xs: [T] | [U]): number { return xs.length; }
function e15<T>(...xs: [T[]] | [T]): T { const v = xs[0]; return Array.isArray(v) ? v[0] : v; }
function main(): number {
  if (g<number>(undefined) !== "undefined") return 1;
  if (g<number>(1) !== "number") return 2;
  if (g2<number, string>(1) !== "number") return 3;
  if (c01(1) !== 1) return 4;
  if (c12<number[]>([1]) !== 1) return 5;
  if (c11(1) !== 1) return 6;
  if (e01(1) !== 1 || e01(1, 2) !== 2) return 7;
  if (e03("a") !== 1) return 8;
  if (b01<number, number>(1) !== 1) return 9;
  if (e15([7]) !== 7) return 10;
  return 0;
}
