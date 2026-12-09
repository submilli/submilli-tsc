// result: 0
// Rows `missing-read-storage` and `missing-value` (INT-141, D-780): a
// branch of `?:` and a `satisfies` are checked where their value is: a
// stored read in a branch of a conditional that `??` or a test checks is
// checked there, and a read or a chain TypeScript narrows to `never` in
// such a branch takes the check's missing path.
interface P { x: number }
let G: number | undefined = 0;
function a(xs: number[]): number { G = xs[5]; return (xs.length ? G : 0) ?? 1; }
function b(xs: number[]): number { G = xs[5]; return (G satisfies number | undefined) ?? 2; }
function c(xs: number[]): number { G = xs[5]; return (xs.length ? 0 : xs.length ? 5 : G) ?? 3; }
function d(xs: number[]): number { G = xs[5]; if (xs.length === 0 ? G : 1) return 9; return 4; }
function e(xs: P[], i: number, c: boolean): boolean { return xs[i]?.x === undefined && ((c ? xs[i]?.x : i) ?? 7) === 7; }
function g(xs: number[], c: boolean): number { return xs[0] ?? ((c ? xs[0] : 2) ?? 1); }
function main(): number {
  let failures = 0;
  if (a([]) !== 0) failures++;
  if (b([]) !== 2) failures++;
  if (c([]) !== 3) failures++;
  if (d([]) !== 4) failures++;
  if (!e([], 0, true)) failures++;
  if (!e([], 7, false)) failures++;
  if (g([], true) !== 1) failures++;
  if (g([], false) !== 2) failures++;
  return failures;
}
