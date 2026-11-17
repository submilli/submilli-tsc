// result: <2>|<x>|k3
// A template TypeScript types as a template literal type (in a place of
// a literal union, or of a template literal type annotation; INT-020's
// fuzz): a concatenation of that type. The back end at the pin rejects it
// in codegen (SUB-2378, in the ledger); one typed as a string literal type
// (`` `k${3}` ``, `"k3"`) runs (303).
function f(c: "a" | "", n: number): string {
  const k = c || `<${n}>`;
  return k;
}
function g(c: "a" | "", s: string): string {
  const k = c || `<${s}>`;
  return k;
}
function id(n: number): number { return n; }
function main(): string {
  const t: `k${number}` = `k${id(3)}`;
  return [f("", 2), g("", "x"), t].join("|");
}
