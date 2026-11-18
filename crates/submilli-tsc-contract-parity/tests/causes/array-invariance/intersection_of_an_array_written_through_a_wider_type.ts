// result: undefined
// sites: 8
// A `string[] & { tag?: string }`, an intersection with an array part,
// held at `(string | number)[]` and written through it.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const strs: string[] & { tag?: string } = "a,b".split(",");
  const wide: (string | number)[] = strs;
  wide.push(5);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
