// result: 7
// A bound that names another type parameter inside a type (`T extends ()
// => U`): at each call the bound is the type with that parameter's type
// argument.
function run<U, T extends () => U>(f: T): T {
  return f;
}
function seven(): number {
  return 7;
}
function main(): number {
  const g = run<number, () => number>(seven);
  return g();
}
