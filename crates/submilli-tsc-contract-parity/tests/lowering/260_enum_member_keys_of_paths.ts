// result: 0
// A narrowed element by an enum's member with no initializer (`t[Ix.Zero]`):
// its step is the element the key reads, `0` (INT-030, review round 12).
enum Ix { Zero, One }
function f(t: [number | null, string]): number {
  if (t[Ix.Zero] !== null) return t[Ix.Zero] + 1;
  return -1;
}
function g(xs: (number | null)[]): number { if (xs[Ix.One] !== null) return xs[Ix.One]! + 1; return -1; }
function h(r: Record<number, number | undefined>): number { if (r[Ix.One] !== undefined) return r[Ix.One] + 1; return -1; }
function main(): number { return f([5, ""]) === 6 && f([null, ""]) === -1 && g([0, 2]) === 3 && h({ 1: 4 }) === 5 ? 0 : 1; }
