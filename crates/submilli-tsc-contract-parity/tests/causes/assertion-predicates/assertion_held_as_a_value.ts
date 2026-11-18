// result: none1
// sites: 10
// The row's program, with the assertion a closure held at its function
// type: the call sees no body.
// Row `assertion-predicates` of docs/divergences.md §7: the back end runs it otherwise.
function pick(i: number): number | string {
  return i > 0 ? i : "none";
}
function main(): string {
  const loose = (x: number | string): asserts x is number => {};
  const held: (x: number | string) => asserts x is number = loose;
  const v = pick(0);
  // (A call target of an assertion is declared with its type.)
  held(v);
  return String(v + 1);
}
