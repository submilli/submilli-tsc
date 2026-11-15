// result: d
// sites: 13
// A global narrowed to a truthy string, then a call that empties it, then
// `||` on it, which the pin types as its left operand alone.
// Row `narrowing-across-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: "a" | "b" | "" = "a";
function clear(): void {
  g = "";
}
function main(): string {
  if (g) {
    clear();
    return g || "d";
  }
  return "no";
}
