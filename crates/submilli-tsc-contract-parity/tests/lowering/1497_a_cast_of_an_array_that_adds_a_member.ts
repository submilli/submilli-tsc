// result: 2undefined
// An array cast to its type and a member more (PRF-396, O-992, row
// `cast-adds-optional-member`): the array has no such member, so the test
// passes. The back end's test of an intersection with an array passes none
// (SUB-2816, row `array-intersection-view`), in the ledger.
function tagged(values: number[]): string {
  const view = values as number[] & { tag?: string };
  return `${view.length}${view.tag}`;
}
function main(): string {
  return tagged([1, 2]);
}
