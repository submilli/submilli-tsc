// result: undefined
// sites: 8
// A `string[]` that `reverse()` gives back, held at `(string | number)[]`
// and written through it.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const strs: string[] = "a,b".split(",");
  const wide: (string | number)[] = strs.reverse();
  wide.push(5);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
