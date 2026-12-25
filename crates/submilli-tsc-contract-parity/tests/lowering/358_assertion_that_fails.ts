// throws: not a number
// An assertion function that does not return (INT-036): the read after
// its call, which TypeScript narrows, never runs.
function assertNum(x: number | string): asserts x is number {
  if (typeof x !== "number") {
    throw new Error("not a number");
  }
}
function pick(i: number): number | string {
  return i > 0 ? i : "none";
}
function main(): number {
  const v = pick(0);
  assertNum(v);
  return v;
}
