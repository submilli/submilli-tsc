// Reads where a type guard the script writes returned false, each guard
// the predicate TypeScript infers from its body (a function's, a nested
// function's, an arrow function's, a function expression's, and an
// interface's method held by an arrow function): false only for a value
// outside its type; the other side of `guard-false-branch`'s test that
// the predicate is the one TypeScript infers from the body.
interface Checks {
  isText(x: string | number): x is string;
}
function isNum(x: number | string): x is number {
  return typeof x === "number";
}
const isText = (x: number | string): x is string => typeof x === "string";
const isFlag = function (x: number | boolean): x is boolean {
  return typeof x === "boolean";
};
function f(v: number | string): number {
  if (isNum(v)) {
    return v + 1;
  }
  return v.length;
}
function g(v: number | string, w: number | boolean): number {
  function isBig(x: number | string): x is number {
    return typeof x === "number";
  }
  if (isText(v)) {
    return v.length;
  }
  if (!isBig(v)) {
    return -1;
  }
  if (isFlag(w)) {
    return w ? 1 : 0;
  }
  return v + w;
}
function h(c: Checks, v: string | number): number {
  if (c.isText(v)) {
    return v.length;
  }
  return v + 1;
}
function main(): string {
  const c: Checks = { isText };
  return [f(4), f("abc"), g("ab", 1), g(2, true), g(2, 3), h(c, "abcd"), h(c, 1)].join(",");
}
