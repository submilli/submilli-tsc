// result: none1
// sites: 7
// An assertion function that returns without establishing what it
// asserts: TypeScript types the read after its call `number`, and the
// value is a string.
// Row `assertion-predicates` of docs/divergences.md §7: the back end runs it otherwise.
function assertNum(x: number | string): asserts x is number {}
function pick(i: number): number | string {
  return i > 0 ? i : "none";
}
function main(): string {
  const v = pick(0);
  assertNum(v);
  return String(v + 1);
}
