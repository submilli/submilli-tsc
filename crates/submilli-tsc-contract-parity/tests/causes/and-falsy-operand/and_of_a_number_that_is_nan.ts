// result: NaN
// sites: 6
// `n && s` with `n: number` is typed `0 | string`, which leaves `NaN` out.
// Row `and-falsy-operand` of docs/divergences.md §7: the back end runs it otherwise.
function f(n: number, s: string): string {
  const r = n && s;
  if (r === 0) {
    return "zero";
  }
  return r;
}
function main(): string {
  return f(0 / 0, "x");
}
