// result: d
// sites: 11
// A value of a type parameter constrained to `number` returned as the enum,
// then `||` on it.
// Row `nominal-enums` of docs/divergences.md §7: the back end runs it otherwise.
enum E {
  A = 1,
  B,
}
function g<T extends number>(t: T): E {
  return t;
}
function main(): string {
  return String(g(0) || "d");
}
