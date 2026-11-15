// A global a `??` condition of one function names, narrowed in another
// function: the `??` narrows nothing there (`coalesce-condition-narrowing`
// looks in the condition's own function).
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
