// result: 0
// A key that is a name, or a call of one literal type, written to a type
// parameter's value read through its bound's view: the raw value held,
// then the key, inside the view (INT-031, review round 2).
const K = "lastIndex";
const L = "length";
const KN = 1;
function key(): "lastIndex" { return "lastIndex"; }
function w<T extends RegExp>(r: T, v: number): void { r[K] = v; }
function c<T extends RegExp>(r: T, v: number): void { r[key()] = v; }
function cut<T extends number[]>(xs: T): void { xs[L] = 1; }
function put<T extends number[]>(xs: T): void { xs[KN] = 5; }
function last(r: RegExp): number { return r.lastIndex; }
function main(): number {
  const re = new RegExp("a", "g");
  w(re, 7);
  if (last(re) !== 7) return 1;
  c(re, 8);
  if (last(re) !== 8) return 2;
  const xs = [1, 2, 3];
  put(xs);
  if (xs[1] !== 5) return 3;
  cut(xs);
  if (xs.length !== 1) return 4;
  return 0;
}
