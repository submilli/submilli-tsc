// result: 0
// The `&&` of a value of a type parameter that `typeof` narrowed to
// `boolean`, and a string (found by INT-032's differential fuzz): of
// TypeScript's type `(T & false) | string`, the left operand when it is
// falsy, else the right one.
function f<T>(a: T, b: string): string {
  if (typeof a === "boolean") {
    const v = a && b;
    return String(v);
  }
  return "none";
}
function main(): number {
  if (f(false, "a") !== "false") return 1;
  if (f(true, "a") !== "a") return 2;
  if (f(5, "a") !== "none") return 3;
  return 0;
}
