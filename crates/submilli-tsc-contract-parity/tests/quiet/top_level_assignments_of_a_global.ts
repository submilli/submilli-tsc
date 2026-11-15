// A global assigned at the top level only, narrowed in a function: no
// function assigns it (`narrowing-across-calls`).
let g: string | null = "a";
g = null;
g = "bc";
function f(): number {
  if (g !== null) {
    return g.length;
  }
  return 0;
}
function main(): string {
  return String(f());
}
