// result: 0
// A member named by a parenthesized literal key, read and written as
// `m["size"]` is (INT-030, review round 13). A key that is a name
// (`o[K]`) is a read, evaluated: script 265.
function lengths(u: Uint8Array, s: string, xs: number[]): number {
  return u[("length")] + s[("length")] + xs[(0)];
}
function shorten(xs: number[]): number { xs[("length")] = 1; return xs.length; }
function main(): number {
  if (lengths(new Uint8Array(2), "abc", [5, 6]) !== 2 + 3 + 5) return 2;
  if (shorten([1, 2, 3]) !== 1) return 3;
  return 0;
}
