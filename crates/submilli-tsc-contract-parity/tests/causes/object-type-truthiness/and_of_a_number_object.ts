// result: 0
// sites: 6
// `n && y` with `n: Number` is typed as `y` alone, at `0`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
function g(n: Number, y: string): string {
  return n && y;
}
function main(): string {
  return String(g(0, "y"));
}
