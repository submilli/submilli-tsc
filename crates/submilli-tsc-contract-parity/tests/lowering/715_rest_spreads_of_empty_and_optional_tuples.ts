// result: 0
// Spreads of empty tuples at a generic rest's position, before the spread
// of the rest's value (INT-081, I-250, D-479, review round 1): the tail of
// the arguments, from the call's first argument where there is no fixed
// parameter, and after it (review round 2); a spread of a tuple of
// optional elements before a generic rest's spread, its positions the run
// time's as JavaScript's (row `optional-spread-generic-rest`, `Proposed`:
// TypeScript's behavior until decided); and a spread of a tuple of
// optional elements into a rest parameter of a union, its elements read as
// the pin reads them.
function h<T extends number[]>(f: (...ys: T) => number, xs: T): number { const t: [] = []; return f(...t, ...xs); }
function i<T extends number[]>(f: (a: number, ...ys: T) => number, xs: T): number { const t: [] = []; return f(1, ...t, ...xs); }
function j<T extends number[]>(f: (...ys: T) => number, xs: T): number { return f(...([] as []), ...xs); }
function k<T extends number[]>(f: (...ys: T) => number, xs: T): number { const t: [] = []; return f(...xs, ...t); }
function o<T extends number[]>(f: (a: number, b?: number, ...ys: T) => number, xs: T, pair: [number, number?]): number { return f(...pair, ...xs); }
function u(...xs: [number, string | undefined] | [boolean]): number { return xs.length; }
function main(): number {
  if (h((...ys) => ys.length, [1]) !== 1) return 1;
  if (i((a, ...ys) => a + ys.length, [1, 2]) !== 3) return 2;
  if (j((...ys) => ys.length, [4, 5]) !== 2) return 3;
  if (k((...ys) => ys.length, [4, 5]) !== 2) return 6;
  if (o((a, b, ...ys) => a * 100 + (b ?? 0) * 10 + ys.length, [5, 6, 7], [1]) !== 152) return 7;
  if (o((a, b, ...ys) => a * 100 + (b ?? 0) * 10 + ys.length, [5, 6, 7], [1, 2]) !== 123) return 8;
  const two: [number, string?] = [1, "a"];
  if (u(...two) !== 2) return 4;
  const one: [number, string?] = [1];
  if (u(...one) !== 1) return 5;
  return 0;
}
