// result: short:ab,5,long1
// sites: 18
// The row's program with the guard a method of the script's interface,
// whose body the call does not see.
// Row `guard-false-branch` of docs/divergences.md §7: the back end runs it otherwise.
interface Checks {
  isShort(x: string | number): x is string;
}
function describe(c: Checks, v: string | number): string {
  if (c.isShort(v)) {
    return "short:" + v;
  }
  // (JavaScript: `"long" + 1`.)
  return String(v + 1);
}
function main(): string {
  const c: Checks = {
    isShort: (x: string | number): x is string => typeof x === "string" && x.length < 3,
  };
  return describe(c, "ab") + "," + describe(c, 4) + "," + describe(c, "long");
}
