// A global a `??` condition of one function names, narrowed in another
// function: the `??` narrows nothing there (`coalesce-condition-narrowing`
// looks in the condition's own function).
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
let g: string | null = "a";
function f(): number {
  if (g ?? false) {
    return 1;
  }
  return 0;
}
function h(): number {
  g = "bc";
  return g.length;
}
function main(): string {
  return String(f() + h());
}
