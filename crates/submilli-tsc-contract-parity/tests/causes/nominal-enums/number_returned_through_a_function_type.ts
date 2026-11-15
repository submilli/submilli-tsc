// result: d
// sites: 14
// A function returning a `number` held at a function type returning the
// enum, then `||` on what it returns.
// Row `nominal-enums` of docs/divergences.md §7: the back end runs it otherwise.
enum E {
  A = 1,
  B,
}
function idn(x: number): number {
  return x;
}
function main(): string {
  const g: (x: number) => E = idn;
  const z = g(0);
  return String(z || "d");
}
