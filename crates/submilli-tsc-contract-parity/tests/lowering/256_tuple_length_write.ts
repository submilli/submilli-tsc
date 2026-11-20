// result: 0
// A write of a tuple's `length`, by name (INT-030, review round 11). The
// back end gave a module that did not load until `fe70ef28` (SUB-2358,
// row `tuple-length-write`).
function main(): number {
  const t: [number, number?] = [5, 6];
  t.length = 1;
  if (t.length !== 1) return 1;
  return 0;
}
