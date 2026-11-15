// result: d/1
// sites: 18
// A global narrowed to non-null, then a call that clears it, then `??` on it,
// which the pin types as its left operand alone.
// Row `narrowing-across-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: string | null = "a";
let n = 0;
function clear(): void {
  g = null;
}
function count(): string {
  n = n + 1;
  return "d";
}
function main(): string {
  if (g !== null) {
    clear();
    const v = g ?? count();
    return String(v).concat("/", String(n));
  }
  return "no";
}
