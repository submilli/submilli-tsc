// result: 0
// Spreads of empty tuples at a generic rest's position, before the spread
// of the rest's value (INT-081, I-250, D-479, review round 1): the tail of
// the arguments, from the call's first argument where there is no fixed
// parameter, and after it (review round 2); and a spread of a tuple of
// optional elements into a rest parameter of a union, its elements read as
// the pin reads them. (PRF-158) optional-spread-last: the union has a member
// for the shorter tuple.
function h<T extends number[]>(f: (...ys: T) => number, xs: T): number { const t: [] = []; return f(...t, ...xs); }
function i<T extends number[]>(f: (a: number, ...ys: T) => number, xs: T): number { const t: [] = []; return f(1, ...t, ...xs); }
function j<T extends number[]>(f: (...ys: T) => number, xs: T): number { return f(...([] as []), ...xs); }
function k<T extends number[]>(f: (...ys: T) => number, xs: T): number { const t: [] = []; return f(...xs, ...t); }
function u(...xs: [number, string | undefined] | [number] | [boolean]): number { return xs.length; }
function main(): number {
  if (h((...ys) => ys.length, [1]) !== 1) return 1;
  if (i((a, ...ys) => a + ys.length, [1, 2]) !== 3) return 2;
  if (j((...ys) => ys.length, [4, 5]) !== 2) return 3;
  if (k((...ys) => ys.length, [4, 5]) !== 2) return 6;
  const two: [number, string?] = [1, "a"];
  if (u(...two) !== 2) return 4;
  const one: [number, string?] = [1];
  if (u(...one) !== 1) return 5;
  return 0;
}
