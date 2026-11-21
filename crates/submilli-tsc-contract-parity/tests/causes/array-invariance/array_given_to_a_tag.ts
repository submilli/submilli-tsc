// result: undefined
// sites: 12
// A `string[]` given to a tag (INT-045: a tagged template's substitution
// is an argument of its tag's call) whose parameter is `(string |
// number)[]`, and written through it.
// Row `array-invariance` of docs/divergences.md §7: the back end runs it otherwise.
function widen(s: readonly string[], wide: (string | number)[]): void {
  wide.push(5);
}
function main(): string {
  const strs: string[] = "a,b".split(",");
  widen`${strs}`;
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length);
  }
  return "none";
}
