// result: d
// sites: 15
// A `number` that is no member held at the enum's type, then `||` on it,
// which the pin types as the enum alone (no member is falsy).
// Row `nominal-enums` of docs/divergences.md §7: the back end runs it otherwise.
enum E {
  A = 1,
  B,
}
function v(e: E, d: string): string {
  return String(e || d);
}
function main(): string {
  const zero: number = 0;
  const z: E = zero;
  return v(z, "d");
}
