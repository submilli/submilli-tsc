// result: 0
// A write by a key whose values may name a member as well as an element
// (INT-034, I-181): JavaScript writes the property of the key's name, the
// array's `length` for `"length"`, the element for `0`; as a statement
// and as a value.
function pick(b: boolean): "length" | 0 { return b ? "length" : 0; }
function w(x: number[], k: "length" | 0, v: number): number { x[k] = v; return x.length; }
function at(xs: number[], i: number): number { return xs[i]; }
function len(xs: number[]): number { return xs.length; }
function main(): number {
  const xs = [1, 2, 3];
  if (w(xs, 0, 9) !== 3 || at(xs, 0) !== 9) return 1;
  if (w(xs, "length", 1) !== 1) return 2;
  const ys = [4, 5];
  const r = (ys[pick(false)] = 7);
  if (r !== 7 || at(ys, 0) !== 7 || len(ys) !== 2) return 3;
  const s = (ys[pick(true)] = 0);
  if (s !== 0 || len(ys) !== 0) return 4;
  return 0;
}
