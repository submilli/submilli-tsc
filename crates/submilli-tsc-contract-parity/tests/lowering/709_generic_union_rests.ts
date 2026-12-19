// result: 0
// A generic function's rest parameter of a union or an intersection
// (INT-081, I-250, D-479): the declared member whose instance the
// arguments are of (written or spread), an intersection's array part; of
// a declared function, a closure, a value of a generic function type, a
// function held in a `const`, a class's generic method, and a recursive
// call in the function's own scope.
type F = <T>(...xs: [T] | [T, T]) => number;
function g<T>(...xs: [T] | [T, T]): number { return xs.length; }
// (PRF-021, D-935) generic-limits: the last element read by a literal
// index after the rest's `length` tells the tuples apart, not by
// `xs[xs.length - 1]`, a tuple's key that is no numeric literal (O-34).
function gs<T>(...xs: [T] | [T, T]): T { return xs.length === 1 ? xs[0] : xs[1]; }
function h<T>(...xs: T[] & { tag?: 1 }): number { return xs.length; }
function rec<T>(...xs: [T] | [T, T]): number { if (xs.length === 1) { return rec(xs[0], xs[0]) + 10; } return xs.length; }
function k<T>(a: T, ...xs: [number] | [string, string]): number { return xs.length; }
class H { g<U>(...xs: [U] | [U, U]): number { return xs.length; } }
function main(): number {
  if (g(1) !== 1) return 1;
  if (g(1, 2) !== 2) return 2;
  if (gs("a", "b") !== "b") return 3;
  const t: [number, number] = [3, 4];
  if (g(...t) !== 2) return 4;
  if (gs(...t) !== 4) return 5;
  const arr = [1, 2, 3, 4];
  if (h(...arr) !== 4) return 6;
  if (h(1, 2, 3) !== 3) return 7;
  if (rec(5) !== 12) return 8;
  if (k(true, "a", "b") !== 2) return 9;
  if (g<string>("x") !== 1) return 10;
  const f = <S>(...xs: [S] | [S, S, S]): number => xs.length;
  if (f(true) !== 1 || f(1, 2, 3) !== 3) return 11;
  const v: F = (...xs) => xs.length;
  if (v(1) !== 1 || v("a", "b") !== 2) return 12;
  const gg = g;
  if (gg(1) !== 1) return 13;
  const c = <T>(a: T, ...xs: [number] | [string, string]): number => xs.length;
  if (c(true, 1) !== 1) return 14;
  if (new H().g("a") !== 1 || new H().g(1, 2) !== 2) return 15;
  return 0;
}
