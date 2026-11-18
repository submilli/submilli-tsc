// result: undefined
// sites: 9
// A `string[]` held at an intersection whose array part has a wider
// element type (`(string | number)[] & { tag?: string }`) and written
// through it.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const strs: string[] = "a,b".split(",");
  const wide: (string | number)[] & { tag?: string } = strs;
  wide.push(5);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
