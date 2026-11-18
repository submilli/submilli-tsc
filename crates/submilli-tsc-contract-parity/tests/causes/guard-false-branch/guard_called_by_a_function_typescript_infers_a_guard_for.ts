// result: short:ab,5,long1
// sites: 8
// A function with no predicate of its own that returns a call of the
// row's guard: TypeScript infers `x is string` for it from that call
// (its test that false means "not a string" reads the guard's own
// predicate), so the read after it is typed `number` as after the guard.
// Row `guard-false-branch` of docs/divergences.md §7: the back end runs it otherwise.
function isShort(x: string | number): x is string {
  return typeof x === "string" && x.length < 3;
}
function wrap(x: string | number) {
  return isShort(x);
}
function describe(v: string | number): string {
  if (wrap(v)) {
    return "short:" + v;
  }
  // (JavaScript: `"long" + 1`.)
  return String(v + 1);
}
function main(): string {
  return describe("ab") + "," + describe(4) + "," + describe("long");
}
