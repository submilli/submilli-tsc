// result: 0
// A match array's element by a number key, a parenthesized one and a
// constant: its element, though the interface declares a property `0`
// (INT-030, review round 13).
const N0 = 0;
function lit(m: RegExpMatchArray): string { return m[0]; }
function paren(m: RegExpMatchArray): string { return m[(0)]; }
function konst(m: RegExpMatchArray): string { return m[N0]; }
function main(): number {
  const m = "ab".match(new RegExp("a"));
  if (m === null) return 1;
  if (lit(m) !== "a" || paren(m) !== "a" || konst(m) !== "a") return 2;
  return 0;
}
