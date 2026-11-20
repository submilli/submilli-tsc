// result: 0
// The `&&` of a value of a type parameter that `typeof` narrowed to
// `number`, and a boolean (found by INT-033's differential fuzz, older
// than it): the left operand when it is falsy, else the right one. The
// back end stopped codegen until `fe70ef28` (SUB-2363).
function f<T>(a: T, c: string | number): string {
  if (typeof a === "number") {
    const k = a && (c === 3);
    return String(k);
  }
  return "n";
}
function main(): number {
  if (f(0, 3) !== "0") return 1;
  if (f(2, 3) !== "true") return 2;
  if (f("x", 3) !== "n") return 3;
  return 0;
}
