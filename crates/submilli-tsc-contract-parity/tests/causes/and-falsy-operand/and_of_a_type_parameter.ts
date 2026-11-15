// result: no
// sites: 6
// `x && y` with `x` of a type parameter, typed as `y` alone, at a `null` `x`.
// Row `and-falsy-operand` of docs/divergences.md §7: the back end runs it otherwise.
function both<T>(x: T, y: number): string {
  if (x && y) {
    return "yes";
  }
  return "no";
}
function main(): string {
  return both(null, 7);
}
