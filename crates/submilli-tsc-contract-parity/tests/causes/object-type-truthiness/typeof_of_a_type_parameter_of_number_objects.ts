// result: other
// sites: 7
// `typeof n === "object"` with `n: T | string`, `T extends Number`: the
// `Number` holds `0`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
function f<T extends Number>(n: T | string): string {
  if (typeof n === "object") {
    return "o";
  }
  if (typeof n === "string") {
    return "s";
  }
  return "other";
}
function main(): string {
  return f(0);
}
