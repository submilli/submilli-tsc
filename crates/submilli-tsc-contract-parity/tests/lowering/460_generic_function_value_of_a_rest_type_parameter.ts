// result: 2|3
// A generic function value whose rest parameter is of its type
// parameter's type, called at the call's type arguments (INT-050), and a
// function of a tuple's rest parameter passed where one of `T` is taken.
// (PRF-020, D-933) a readonly bound: `T` escapes into `f`, and the tuple
// inferred for it fails a mutable `unknown[]` bound (`array-invariance`).
function call<T extends readonly unknown[]>(f: (...args: T) => number, ...args: T): number {
  return f(...args);
}
function main(): number | string {
  const f: <T extends unknown[]>(...a: T) => number = (...a) => a.length;
  return f(1, "x") + "|" + call((...xs: [number, string]): number => xs[0] + xs[1].length, 1, "ab");
}
