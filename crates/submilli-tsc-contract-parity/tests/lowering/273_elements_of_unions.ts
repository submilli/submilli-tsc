// result: 0
// An element of a union's values: on the receiver as it is where they
// read it one way (arrays and tuples by index, objects by name), else by
// the value's `typeof`, the key held after the receiver (INT-031, D-262).
function a(x: number[] | string[], i: number): number | string { return x[i]; }
function t(x: [number, string] | [number]): number { return x[0]; }
function o(x: { a: number; b: number } | { a: string; b: string }, k: "a" | "b"): number | string { return x[k]; }
function s(x: string | string[]): string { return x[0]; }
function m(x: string | number[], i: number): string | number { return x[i]; }
// (PRF-021, D-935) union-member-write, generic-limits: the write is made at
// the array type both members are.
function w(x: number[] | [number, number], i: number): void { const xs: number[] = x; xs[i] = 3; }
function main(): number {
  if (a([1, 2], 1) !== 2 || a(["p"], 0) !== "p") return 1;
  if (t([3]) !== 3 || t([4, "x"]) !== 4) return 2;
  if (o({ a: 1, b: 2 }, "b") !== 2 || o({ a: "p", b: "q" }, "a") !== "p") return 3;
  if (s("ab") !== "a" || s(["c"]) !== "c") return 4;
  if (m("ab", 1) !== "b" || m([7, 8], 0) !== 7) return 5;
  const xs = [1, 2];
  w(xs, 0);
  if (xs[0] !== 3) return 6;
  return 0;
}
