// result: 0
// The `&&` of a value of a type parameter that `typeof` narrowed to
// `boolean`, and a string (found by INT-032's differential fuzz): the left
// operand when it is falsy, else the right one. The pin types it `string`,
// leaving `T & false` out; `submilli` mode types it `string | (T & false)`
// (row `and-falsy-operand`, PRF-016); `String(…)` reads the value. The back
// end's module did not load until `fe70ef28` (SUB-2363).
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
