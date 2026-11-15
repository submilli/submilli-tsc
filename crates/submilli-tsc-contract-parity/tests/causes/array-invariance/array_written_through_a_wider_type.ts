// result: undefined
// sites: 8
// A `string[]` held at `(string | number)[]`, a number pushed through it,
// then a member of an element read at `string`.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const strs: string[] = "a,b".split(",");
  const wide: (string | number)[] = strs;
  wide.push(5);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
