// result: 0
// A member of a type parameter's value read by its run-time tag, its
// values viewed as each group's types, and of a union that holds a type
// parameter, its value viewed through the bound (INT-030).
function id<U>(v: U): U {
  return v;
}
function viaParentheses<T extends string | string[]>(x: T): number {
  return (x).length;
}
function viaCall<T extends string | string[]>(x: T): number {
  return id(x).length;
}
function viaConditional<T extends string | string[]>(x: T, k: boolean): number {
  return (k ? x : x).indexOf("a");
}
function joined<T extends string[]>(x: T | number): string {
  return x.toString();
}
function found<T extends string[]>(x: T | string): number {
  return x.indexOf("a");
}
function main(): number {
  if (viaParentheses("abcd") !== 4 || viaParentheses(["x"]) !== 1) return 1;
  if (viaCall("abc") !== 3 || viaCall([]) !== 0) return 2;
  if (viaConditional("ba", true) !== 1 || viaConditional(["a"], false) !== 0) return 3;
  if (joined(["a", "b"]) !== "a,b" || joined(5) !== "5") return 4;
  if (found(["b", "a"]) !== 1 || found("xa") !== 1) return 5;
  return 0;
}
