// result: NaN
// sites: 7
// `asserts x` of a function that returns whatever its argument is:
// TypeScript types the read after its call `number`, and the value is
// `undefined`.
// Row `assertion-predicates` of docs/divergences.md §7: the back end runs it otherwise.
function ok(x: unknown): asserts x {}
function maybe(i: number): number | undefined {
  return i > 0 ? i : undefined;
}
function main(): string {
  const v = maybe(0);
  ok(v);
  return String(v + 1);
}
