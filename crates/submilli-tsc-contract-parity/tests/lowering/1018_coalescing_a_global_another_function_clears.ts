// result: d/1
// A global narrowed to non-null, then a call that clears it, then `??` on it.
// The pin types the `??` as its left operand alone; in `submilli` mode the
// read has the declared type, which another function assigns (row
// `narrowing-across-calls`, PRF-005), and the `??` takes its right operand,
// as in JavaScript.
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
