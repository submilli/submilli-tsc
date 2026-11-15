// result: 5
// sites: 7
// `typeof h === "object"` with `h: Number | string`: a `string` where it is
// false, though a `Number` may hold `5`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
function k(h: Number | string): string {
  if (typeof h === "object") {
    return "object";
  }
  return h;
}
function main(): string {
  return String(k(5));
}
