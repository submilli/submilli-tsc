// result: else
// sites: 6
// `n || b` as a condition, with `n: Number`, at `0`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
function either(n: Number, b: boolean): string {
  if (n || b) {
    return "then";
  }
  return "else";
}
function main(): string {
  return either(0, false);
}
