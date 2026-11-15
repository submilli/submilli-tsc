// result: d
// sites: 6
// `s || d` with `s: String` is typed as `s` alone, at `""`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
function pick(s: String, d: string): string {
  return String(s || d);
}
function main(): string {
  return pick("", "d");
}
