// result: d
// sites: 14
// `e %= 2` holds the `number` `e % 2` at the enum's type, then `||` on it.
// Row `nominal-enums` of docs/divergences.md §7: the back end runs it otherwise.
enum E {
  A = 1,
  B = 4,
}
function v(e: E, d: string): string {
  return String(e || d);
}
function main(): string {
  let e: E = E.B;
  e %= 2;
  return v(e, "d");
}
