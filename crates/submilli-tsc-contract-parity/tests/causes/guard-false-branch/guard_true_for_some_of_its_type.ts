// result: short:ab,5,long1
// sites: 7
// A type guard that tells the truth where it returns true, and returns
// false for some values of the type it guards: TypeScript types the read
// after the test `number`, and the value is a string.
// Row `guard-false-branch` of docs/divergences.md §7: the back end runs it otherwise.
function isShort(x: string | number): x is string {
  return typeof x === "string" && x.length < 3;
}
function describe(v: string | number): string {
  if (isShort(v)) {
    return "short:" + v;
  }
  // (JavaScript: `"long" + 1`.)
  return String(v + 1);
}
function main(): string {
  return describe("ab") + "," + describe(4) + "," + describe("long");
}
