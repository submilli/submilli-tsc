// result: true
// sites: 6
// `!n` with `n: Number` is of type `false`, at `0`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
function f(n: Number): string {
  return String(!n);
}
function main(): string {
  return f(0);
}
