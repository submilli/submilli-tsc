// result: undefined
// sites: 8
// A `string[]` under `!`, held at `(string | number)[]` and written through
// it.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const strs: string[] = "a,b".split(",");
  const wide: (string | number)[] = strs!;
  wide.push(5);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
