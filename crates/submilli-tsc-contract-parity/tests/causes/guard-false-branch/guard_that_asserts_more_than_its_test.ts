// result: text,7,6
// sites: 7
// A guard whose predicate names more than its body tests (`string |
// number` of a test for a string): true only for values of its type, and
// false for a number, which the read after it is typed without.
// Row `guard-false-branch` of docs/divergences.md §7: the back end runs it otherwise.
function isText(x: string | number | undefined): x is string | number {
  return typeof x === "string";
}
function describe(v: string | number | undefined): string {
  if (isText(v)) {
    return "text";
  }
  // (TypeScript reads `v` as `undefined` here; JavaScript: `5 + 1`.)
  const n: number = v ?? 7;
  return String(n === 7 ? n : n + 1);
}
function main(): string {
  return describe("a") + "," + describe(undefined) + "," + describe(5);
}
