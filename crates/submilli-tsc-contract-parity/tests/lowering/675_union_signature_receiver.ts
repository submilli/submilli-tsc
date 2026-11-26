// result: 0
// A call's `?.` of a member whose type is a union with an interface of a
// call signature (INT-073, I-350): called with its receiver as `this`
// (an array's `at` reads it), through the union signature's function type;
// a `StringConstructor` and the program's own function held there too.
interface AtFn { (i: number): number | undefined }
type H = { at?: AtFn | StringConstructor };
function f(x: H): unknown { return x.at?.(1); }
function main(): number {
  const arr: H = [5, 6];
  if (f(arr) !== 6) return 1;
  if (f({ at: String }) !== "1") return 2;
  if (f({ at: (i: number) => i * 7 }) !== 7) return 3;
  if (f({}) !== undefined) return 4;
  return 0;
}
