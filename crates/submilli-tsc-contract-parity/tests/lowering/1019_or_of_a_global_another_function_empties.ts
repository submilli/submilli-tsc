// result: d
// A global narrowed to a truthy string, then a call that empties it, then
// `||` on it. The pin types the `||` as its left operand alone; in
// `submilli` mode the read has the declared type, which another function
// assigns (row `narrowing-across-calls`, PRF-005), and the `||` takes its
// right operand, as in JavaScript.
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
