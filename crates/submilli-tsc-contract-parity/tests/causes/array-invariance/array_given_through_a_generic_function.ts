// result: undefined
// sites: 11
// A generic function of a `(T | number)[]` parameter held at a function
// type of a `string[]` one, instantiated there at `T = string` (INT-038),
// called with a `string[]` it writes a number into.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function pushTo<T>(a: (T | number)[], x: T): void {
  a.push(5);
}
function main(): string {
  const g: (a: string[], x: string) => void = pushTo;
  const strs: string[] = "a,b".split(",");
  g(strs, "c");
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
