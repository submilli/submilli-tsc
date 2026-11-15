// result: 
// sites: 6
// `x && y` with `x: Uppercase<string>`, typed as `y` alone, at `""`.
// Row `and-falsy-operand` of docs/divergences.md §7: the back end runs it otherwise.
function f(x: Uppercase<string>, y: number): number {
  return x && y;
}
function main(): string {
  return String(f("", 1));
}
