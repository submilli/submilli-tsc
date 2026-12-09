// result: 4
// INT-142's rust review, round 4: `{ index?: number }` (weak: a match
// array, which has `index`, and no array relates to it) and `{ index?:
// number } & Empty` (not weak: arrays relate) lower to one object type,
// whose test carries the arrays; a match array is an array, so its own
// carrier adds nothing, whichever of the two is lowered first (here the
// weak one). JavaScript runs both casts as nothing: 1 + 2 + 1.
interface Empty {}
function weak(v: unknown): number { return (v as { index?: number }).index ?? 1; }
function strong(v: unknown): number { return (v as { index?: number } & Empty).index ?? 2; }
function main(): number {
  const m = /a/.exec("ab");
  const n = m === null ? 0 : m.index + 1;
  return weak({}) + strong([1]) + n;
}
