// result: undefined
// sites: 10
// A `string[]` held at an intersection whose object part comes before its
// array part of a wider element type (`Tag & (string | number)[]`), and
// written through it.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
type Tag = { tag?: string };
function main(): string {
  const strs: string[] = "a,b".split(",");
  const wide: Tag & (string | number)[] = strs;
  wide.push(5);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
