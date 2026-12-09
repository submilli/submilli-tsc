// result: 0
// INT-142's rust review, round 3: `{ zz?: number }` and `{ zz?: number } &
// Empty` lower to one object type, and a number the intersection holds
// (not weak, so TypeScript relates a number to it) is held by a `{ zz?:
// number }` too, to which the intersection is assignable: the one test
// carries what either carries, whichever is lowered first, so the checked
// cast in `g` passes the number (O-40, I-673, D-784; JavaScript runs either
// cast as nothing).
interface Empty {}
function g(x: unknown): number { return (x as { zz?: number }).zz ?? 0; }
function f(x: unknown): number {
  const o = x as { zz?: number } & Empty;
  const p: { zz?: number } = o;
  return g(p) + (p.zz ?? 1);
}
function main(): number {
  let failures = 0;
  if (f(5) !== 1) failures++;
  if (g(5) !== 0) failures++;
  if (f({ zz: 2 }) !== 4) failures++;
  return failures;
}
