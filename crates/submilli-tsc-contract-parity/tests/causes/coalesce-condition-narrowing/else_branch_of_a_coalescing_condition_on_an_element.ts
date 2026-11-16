// result: 7
// sites: 12
// `h["a"] ?? false` as a condition: its false branch reads the element
// `h["a"]` as `never`, though `NaN` takes it (INT-030 lowers a narrowed
// element).
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
type Holder = {
  a: number;
  b: number;
};
function f(h: Holder): number {
  return (h["a"] ?? false) ? 1 : (h["a"] || h.b);
}
function main(): string {
  return String(f({ a: 0 / 0, b: 7 }));
}
