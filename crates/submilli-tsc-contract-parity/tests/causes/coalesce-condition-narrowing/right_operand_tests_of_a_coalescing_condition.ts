// result: NaN
// sites: 10
// `a ?? !x` as a condition: after it, `x` is read as a `number`, as if the
// right operand had run, though `a` is not nullish.
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(a: number, x: number | undefined): string {
  if (a ?? !x) {
    return "t";
  }
  return String(x + 1);
}
function main(): string {
  return f(0, undefined);
}
