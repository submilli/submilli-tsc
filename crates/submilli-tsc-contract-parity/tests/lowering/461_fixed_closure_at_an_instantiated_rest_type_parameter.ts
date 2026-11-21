// result: 3
// A closure of fixed parameters passed where a function of a rest
// parameter of `T` is taken, `T` the tuple of the arguments (INT-050):
// TypeScript reads it as a function of those parameters.
function call<T extends unknown[]>(f: (...args: T) => number, ...args: T): number {
  return f(...args);
}
function main(): number {
  return call((a: number, b: string): number => a + b.length, 1, "ab");
}
