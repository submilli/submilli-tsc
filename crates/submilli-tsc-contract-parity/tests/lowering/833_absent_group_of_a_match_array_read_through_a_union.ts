// throws: MissingValueError
// A match array's group that took no part, read through a union of arrays
// (the dispatch's view as the match array, INT-120), is decided where it
// is read, as the match array's own read is (row `missing-value`).
function at(x: string[] | RegExpMatchArray, i: number): string { return x[i]; }
function main(): number {
  const m = "a".match(/(a)(x)?/)!;
  if (at(m, 1) !== "a") { return 1; }
  if (at(["p"], 0) !== "p") { return 2; }
  return at(m, 2).length;
}
