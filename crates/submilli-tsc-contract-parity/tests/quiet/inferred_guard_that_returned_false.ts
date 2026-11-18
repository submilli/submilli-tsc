// A read where a type guard TypeScript infers returned false: an
// inferred guard is the test of its body, false only for a value outside
// its type (TypeScript infers none otherwise); the other side of
// `guard-false-branch`'s test that the predicate is the one TypeScript
// infers from the body.
function f(v: number | string): number {
  const isNum = (x: number | string) => typeof x === "number";
  if (isNum(v)) {
    return v + 1;
  }
  return v.length;
}
function main(): string {
  return String(f(4)) + "," + String(f("abc"));
}
