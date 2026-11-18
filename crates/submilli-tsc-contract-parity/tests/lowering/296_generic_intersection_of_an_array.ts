// result: 0
// A member of a generic intersection's part that is its type parameter's
// bound (INT-033, I-173): `x.length`, `x.push(1)`, `x["length"]` of a `T &
// { extra?: number }` with `T extends number[]`, through one view of the
// value as the part of its base constraint; and of a union with such a
// member; and of one whose bound is a primitive (`T extends string`),
// through its view as its constraint. Until `00c48549` (INT-041's
// re-pin) the back end stopped at the call that passes an array at `T &
// { extra?: number }`, before the read, and at one that passes a string
// (SUB-2366, row `generic-refinement-array`).
const L = "length";
function f<T extends number[]>(x: T & { extra?: number }): number {
  x.push(1);
  return x.length + x["length"] + x[L];
}
function u<T extends number[]>(x: (T & { extra?: number }) | string): number {
  return x.length;
}
function s<T extends string>(x: T & { extra?: number }): string {
  return x.charAt(x.length - 1);
}
function main(): number {
  if (f([5]) !== 6) {
    return 1;
  }
  if (u([1, 2]) !== 2 || u("abc") !== 3) {
    return 2;
  }
  if (s("ab") !== "b") {
    return 3;
  }
  return 0;
}
