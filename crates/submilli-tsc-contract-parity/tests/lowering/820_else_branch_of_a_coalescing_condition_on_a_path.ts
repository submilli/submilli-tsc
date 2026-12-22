// result: 7
// `h.a ?? false` as a condition (row `coalesce-condition-narrowing`): its
// false branch reads the path `h.a` as `never` (a `number` is never
// nullish), though `NaN` and `0` take it; `h.a || h.b` of that `never`
// keeps both operands (D-665), so it runs as JavaScript. Since PRF-026
// `submilli` mode narrows nothing by the `??` (O-128).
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
