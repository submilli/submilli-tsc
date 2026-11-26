// throws: ReferenceError
// A use of a `case` clause's name from a clause that runs before its
// declaration throws `ReferenceError` (INT-072, D-453).
function run(x: number): number {
  switch (x) {
    case 0: const k: number | undefined = 5; return k ?? 0;
    case 1: return (k ?? 0) + 1;
  }
  return 0;
}
function main(): number {
  return run(0) + run(1);
}
