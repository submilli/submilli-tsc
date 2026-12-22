// result: undefined
// `a ?? !x` as a condition: after it, `x` is read as a `number`, as if the
// right operand had run, though `a` is not nullish.
// In `submilli` mode a `??` in a condition narrows nothing (row
// `coalesce-condition-narrowing`, O-128, PRF-026): `x` keeps
// `number | undefined`, so arithmetic on it no longer type checks, and the
// script converts the value itself; it runs as JavaScript.
function f(a: number, x: number | undefined): string {
  if (a ?? !x) {
    return "t";
  }
  return String(x);
}
function main(): string {
  return f(0, undefined);
}
