// result: 7
// sites: 12
// `h.a ?? false` as a condition: its false branch reads the path `h.a` as
// `never` (a `number` is never nullish), though `NaN` and `0` take it
// (INT-030 lowers a narrowed path).
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
type Holder = {
  a: number;
  b: number;
};
function f(h: Holder): number {
  return (h.a ?? false) ? 1 : (h.a || h.b);
}
function main(): string {
  return String(f({ a: 0 / 0, b: 7 }));
}
