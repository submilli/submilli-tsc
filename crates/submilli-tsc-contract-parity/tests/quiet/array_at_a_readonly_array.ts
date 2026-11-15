// A `string[]` held at a read-only array of a wider element type, which
// nothing writes through: no cause (`array-invariance` keeps read-only arrays
// covariant).
function main(): string {
  const strs: string[] = "a,b".split(",");
  const wide: readonly (string | number)[] = strs;
  const p = strs.pop();
  if (p !== undefined) {
    return String(p.length).concat(String(wide.length));
  }
  return "none";
}
