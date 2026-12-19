// result: 0
// A spread into a rest parameter of a union whose arguments are of no one
// tuple (INT-083, I-409, D-485): a copy of a value of a union of tuples,
// alone, after a written argument, before one, into a method, a closure,
// a dispatched method, a generic function's union and a generic class's
// constructor; a copy is no alias;
// a spread of `never`, which never completes (a program whose method's
// bivariance put a value there is rejected since PRF-018, row
// `method-parameter-variance`).
let log = "";
function L<T>(tag: string, v: T): T { log += tag; return v; }
function u(...xs: [number] | [string, string]): number { return xs.length; }
function w(...xs: [number, number] | [number, string, string]): number { return xs.length; }
// (PRF-021, D-935) generic-limits: `z` reads its last element by a literal
// index once `length` tells the tuples apart (a tuple's key that is no
// numeric literal is O-34's error); union-member-write: `mutate` writes
// the copy's first element in each tuple's branch (O-25 rejects the write
// through the union).
function z(...xs: [number, number] | [string, string, number]): number { return xs.length * 10 + (xs.length === 2 ? xs[1] : xs[2]); }
function g<T>(...xs: [T] | [string, string]): number { return xs.length; }
function m3(...xs: [number] | [string, string] | [boolean, boolean, boolean]): number { return xs.length; }
function mutate(...xs: [number] | [string, string]): number { if (xs.length === 1) { xs[0] = 9; } else { xs[0] = "9"; } return xs.length; }
class C { m(...xs: [number] | [string, string]): number { return xs.length; } }
class D { m(...xs: [number] | [string, string]): number { return xs.length + 100; } }
const closure = (...xs: [number] | [string, string]): number => xs.length;
function thrower(): never { throw new TypeError("never"); }
function pick(n: number): [number] | [string, string] { return n === 1 ? [1] : ["a", "b"]; }
class G<T> { n: number; constructor(...xs: [T] | [string, string]) { this.n = xs.length; } }
function main(): number {
  const v1 = pick(1);
  const v2 = pick(2);
  if (u(...v1) !== 1 || u(...v2) !== 2) return 1;
  if (w(1, ...v1) !== 2 || w(1, ...v2) !== 3) return 2;
  if (z(...v1, 4) !== 24 || z(...v2, 4) !== 34) return 3;
  if (new C().m(...v2) !== 2) return 4;
  if (closure(...v1) !== 1) return 5;
  const os: (C | D)[] = [new C(), new D()];
  if (os[1].m(...v2) !== 102 || os[0].m(...v1) !== 1) return 6;
  if (g(...v1) !== 1 || g(...v2) !== 2) return 7;
  if (m3(...v2) !== 2) return 8;
  const r: readonly [number] | readonly [string, string] = v2;
  if (u(...r) !== 2) return 9;
  if (mutate(...v2) !== 2 || v2[0] !== "a") return 10;
  log = "";
  if (w(L("a", 1), ...L("b", v1)) !== 2 || log !== "ab") return 11;
  if (new G(...v2).n !== 2) return 16;
  try {
    u(...thrower());
    return 12;
  } catch (e) {
    if (!(e instanceof TypeError)) return 13;
  }
  try {
    g(...thrower());
    return 14;
  } catch (e) {
    if (!(e instanceof TypeError)) return 15;
  }
  return 0;
}
