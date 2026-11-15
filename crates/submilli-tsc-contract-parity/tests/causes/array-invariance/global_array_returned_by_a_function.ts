// result: undefined
// sites: 11
// A global `string[]` a function of the script returns, held at
// `(string | number)[]` and written through it.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
const strs: string[] = "a,b".split(",");
function get(): string[] {
  return strs;
}
function main(): string {
  const wide: (string | number)[] = get();
  wide.push(5);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
