// result: short:ab,5,long1
// sites: 6
// The row's program with the guard's result held in a `const`, which
// TypeScript reads as the condition it holds.
// Row `guard-false-branch` of docs/divergences.md §7: the back end runs it otherwise.
function isShort(x: string | number): x is string {
  return typeof x === "string" && x.length < 3;
}
function describe(v: string | number): string {
  const short = isShort(v);
  if (!short) {
    // (JavaScript: `"long" + 1`.)
    return String(v + 1);
  }
  return "short:" + v;
}
function main(): string {
  return describe("ab") + "," + describe(4) + "," + describe("long");
}
