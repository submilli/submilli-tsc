// result: a:a,5,long1
// sites: 12
// A guard that is the test of its body (`x is "a"`), taken at a function
// type whose guard asserts a wider type (`x is string`: TypeScript takes
// a narrower guard there): a call through that type takes `string` out
// of the read where the guard returned false for a string.
// Row `guard-false-branch` of docs/divergences.md §7: the back end runs it otherwise.
function isA(x: string | number): x is "a" {
  return x === "a";
}
function describe(v: string | number): string {
  const held: (x: string | number) => x is string = isA;
  if (held(v)) {
    return "a:" + v;
  }
  // (JavaScript: `"long" + 1`.)
  return String(v + 1);
}
function main(): string {
  return describe("a") + "," + describe(4) + "," + describe("long");
}
