// result: 0
// An element of a union whose member is a generic intersection (INT-033's
// review, round 2): that member's `typeof` group, alone, reads through the
// view of the value as its constraint's indexed part (`T extends
// number[]`) or as its constraint (`T extends string`), by a number and by
// a key that may name a member. The calls pass the union's other member:
// a call that passes an array or a string at `T & { … }` stopped in the
// back end until `00c48549` (SUB-2366, parity 296; INT-041's re-pin).
function a<T extends number[]>(x: (T & { e?: number }) | string, k: "length" | 0): number | string {
  return x[k];
}
function b<T extends number[]>(x: (T & { e?: number }) | string, i: number): number | string {
  return x[i];
}
function c<T extends [number, string]>(x: (T & { e?: number }) | string): number | string {
  return x[0];
}
function d<T extends string>(x: (T & { e?: number }) | number[], i: number): number | string {
  return x[i];
}
function main(): number {
  if (a("abc", "length") !== 3 || a("abc", 0) !== "a") return 1;
  if (b("ab", 1) !== "b") return 2;
  if (c("q") !== "q") return 3;
  if (d([4, 5], 1) !== 5) return 4;
  return 0;
}
