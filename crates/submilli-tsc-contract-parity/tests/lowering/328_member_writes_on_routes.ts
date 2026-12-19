// result: 0
// The writes of properties and elements on every route a read and an `=`
// take (INT-034): a union's field, a union of an array and a tuple, an
// intersection's indexed part, a type parameter's value through its
// bound, keys that are names or of one literal type, a narrowed target.
type A = { n: number; a: string };
type B = { n: number; b: boolean };
type P = { p: number; q: number; r?: number };
const K = "p";
function key(): "q" { return "q"; }
// (PRF-021, D-935) union-member-write: the union's field is written on each
// member, narrowed by `in`, and the union of an array and a tuple at the
// array type both are.
function bump(u: A | B): number { if ("a" in u) { u.n += 1; return u.n++; } u.n += 1; return u.n++; }
function first(u: number[] | [number, number]): number { const xs: number[] = u; xs[0] *= 2; return ++xs[0]; }
function part(x: number[] & { extra?: number }): number { x[1] += 5; return x[1]--; }
function inc<T extends { n: number }>(o: T): number { o.n += 1; ++o.n; return o.n--; }
function head<T extends number[]>(xs: T): number { xs[0] += 10; return xs[0]++; }
function at(xs: number[], i: number): number { return xs[i]; }
function main(): number {
  const a: A = { n: 1, a: "x" };
  if (bump(a) !== 2 || a.n !== 3) return 1;
  if (first([3, 4]) !== 7) return 2;
  const x: number[] & { extra?: number } = [1, 2];
  if (part(x) !== 7 || at(x, 1) !== 6) return 3;
  const o = { n: 1, m: "a" };
  if (inc(o) !== 3 || o.n !== 2) return 4;
  const xs = [1];
  if (head(xs) !== 11 || at(xs, 0) !== 12) return 5;
  const p: P = { p: 1, q: 10 };
  p[K] += 1;
  p[key()] *= 3;
  const was = p["p"]++;
  if (was !== 2 || p.p !== 3 || p.q !== 30) return 6;
  if (p.r === undefined) { p.r = 1; }
  p.r += 1;
  p.r++;
  if (p.r !== 3) return 7;
  return 0;
}
