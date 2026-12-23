// result: 0
// A property of an intersection's object part, written and read by name
// on a built-in array value (INT-030, review round 10). The engine's
// rules reject the write since `e319ffe7`, where the back end threw at it
// (SUB-2357, row `built-in-expando-property`; the read before it,
// SUB-2341's form, runs since `00c48549`).
function f(x: number[] & { tag?: string }): number {
  x.tag = "t";
  return 0;
}
function g(x: number[] & { tag?: string }): string | undefined {
  return x.tag;
}
function main(): number {
  // (PRF-020, D-933) declared at the intersection: a `number[]` value lacks
  // the optional member it would be held at.
  const a: number[] & { tag?: string } = [1, 2, 3];
  if (g(a) !== undefined) return 1;
  f(a);
  if (g(a) !== "t") return 2;
  return 0;
}
