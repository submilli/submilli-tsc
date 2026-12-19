// result: 0
// An intersection's part written through an alias (a plain one, a
// generic one, `readonly`, a tuple) is viewed as the intersection's own
// member, its label kept (INT-031, review round 4).
type A = number[];
type R = readonly number[];
type P = [number, number];
type L<T> = T[];
const K = "length";
function len(x: A & { e?: number }): number { return x.length + x[K]; }
function at(x: R & { e?: number }, i: number): number { return x[i]; }
function first(x: P & { e?: number }): number { return x[0]; }
function put(x: L<number> & { e?: number }, k: `${number}`): void { x[k] = 9; }
function either(x: (A & { e?: number }) | string): number { return x.length; }
function main(): number {
  // (PRF-020, D-933) declared at the intersection: a `number[]` value lacks
  // the optional member it would be held at.
  const xs: number[] & { e?: number } = [4, 5];
  if (len(xs) !== 4) return 1;
  if (at(xs, 1) !== 5) return 2;
  const p: [number, number] & { e?: number } = [6, 7];
  if (first(p) !== 6) return 3;
  put(xs, "0");
  if (xs[0] !== 9) return 4;
  if (either(xs) !== 2 || either("abc") !== 3) return 5;
  return 0;
}
