// result: 7
// sites: 7
// `n || d` with `n` of a type parameter constrained to `Number`, whose type
// facts are its constraint's, at `0`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
function f<T extends Number>(n: T, d: T): string {
  return String(n || d);
}
function main(): string {
  return f(0, 7);
}
