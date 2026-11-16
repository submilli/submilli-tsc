// result: 0
// A write of a tuple's `length`, by name (INT-030, review round 11). The
// back end at the pin gives a module that does not load (SUB-2358, row
// `tuple-length-write`).
function main(): number {
  const t: [number, number?] = [5, 6];
  t.length = 1;
  if (t.length !== 1) return 1;
  return 0;
}
