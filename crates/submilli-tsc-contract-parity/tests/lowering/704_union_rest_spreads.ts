// result: 0
// A spread into a rest parameter of a union (INT-081, I-250, D-479): the
// call packs the member the checker's tuple of the arguments is of, a
// spread's elements counted (an array's, a tuple's, another iterable's),
// after written arguments or after a tuple of required elements that fill
// the fixed parameters; the packed array is a copy; and the arguments are
// evaluated once, in order.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function u(...xs: [number] | [string, string]): number { return xs.length; }
// (PRF-021, D-935) union-member-write: the element is written on the member
// it is a number of, narrowed by `length`.
function m(...xs: [number] | [string, string]): number { if (xs.length === 1) xs[0] = 9; return xs.length; }
function a(...xs: [number] | string[]): number { return xs.length; }
function w(...xs: [number, string] | [string]): string { return String(xs[0]) + String(xs.length); }
function f(n: number, ...xs: [number] | [string, string]): number { return n + xs.length; }
function p(a: number, b: number, ...xs: [number] | [string, string]): number { return a * 10 + b + xs.length; }
function main(): number {
  const t: [number] = [1];
  const s: [string, string] = ["a", "b"];
  if (u(...t) !== 1) return 1;
  if (u(...s) !== 2) return 2;
  if (m(...t) !== 1 || t[0] !== 1) return 3;
  const arr: string[] = ["p", "q", "r"];
  if (a(...arr) !== 3) return 4;
  if (a(...t) !== 1) return 5;
  const one: [string] = ["z"];
  if (w(1, ...one) !== "12") return 6;
  if (w(...one) !== "z1") return 7;
  if (f(10, ...s) !== 12) return 8;
  const e: string[] = [];
  if (a(...e) !== 0) return 9;
  if (a(..."abc") !== 3) return 10;
  const pair: [number, number] = [1, 2];
  if (p(...L("p", pair), L("x", 7)) !== 13) return 11;
  if (p(...pair, "a", "b") !== 14) return 12;
  if (f(L("n", 1), ...L("s", s)) !== 3) return 13;
  if (logged() !== "pxns") return 14;
  return 0;
}
