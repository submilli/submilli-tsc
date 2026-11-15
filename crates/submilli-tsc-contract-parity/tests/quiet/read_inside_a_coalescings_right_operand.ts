// A read inside the right operand of a `??` condition: `??` narrows it as
// a value does, whether or not the `??` is a condition.
function f(a: number | null): string {
  if (a ?? String(a) === "null") {
    return "t";
  }
  return "f";
}
function main(): string {
  return f(null).concat(f(0), f(2));
}
