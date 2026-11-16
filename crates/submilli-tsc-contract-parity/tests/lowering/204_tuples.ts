// result: 0
// Tuple literals and their elements (INT-019): read and written by a
// literal index (row `tuple-index-write`).
function pair(): [number, string] {
  return [1, "one"];
}
function main(): number {
  const t: [number, string] = [2, "two"];
  if (t[0] !== 2 || t[1] !== "two") return 1;
  t[0] = 3;
  if (t[0] !== 3) return 2;
  t[1] = "three";
  if (t[1] !== "three") return 3;
  const p = pair();
  if (p[0] + p[1].length !== 4) return 4;
  if (t.length !== 2) return 5;
  return 0;
}
