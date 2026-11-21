// result: ab|X
// A call of a member of a union of a string and an object whose field
// is of a type parameter bounded by a function type (I-215, INT-050):
// `String#trim` or the object's function.
function f<F extends () => string>(x: string | { trim: F }): string {
  return x.trim();
}
function main(): string {
  return f("  ab  ") + "|" + f({ trim: (): string => "X" });
}
