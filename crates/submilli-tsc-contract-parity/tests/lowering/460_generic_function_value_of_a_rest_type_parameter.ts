// result: 2|3
// A generic function value whose rest parameter is of its type
// parameter's type, called at the call's type arguments (INT-050), and a
// function of a tuple's rest parameter passed where one of `T` is taken.
function call<T extends unknown[]>(f: (...args: T) => number, ...args: T): number {
  return f(...args);
}
function main(): number | string {
  const f: <T extends unknown[]>(...a: T) => number = (...a) => a.length;
  return f(1, "x") + "|" + call((...xs: [number, string]): number => xs[0] + xs[1].length, 1, "ab");
}
