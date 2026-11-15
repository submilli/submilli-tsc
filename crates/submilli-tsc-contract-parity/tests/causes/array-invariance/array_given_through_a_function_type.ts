// result: undefined
// sites: 11
// A function of a `(string | number)[]` parameter held at a function type of
// a `string[]` one, called with a `string[]` it writes a number into.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function push5(a: (string | number)[]): void {
  a.push(5);
}
function main(): string {
  const strs: string[] = "a,b".split(",");
  const g: (a: string[]) => void = push5;
  g(strs);
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
