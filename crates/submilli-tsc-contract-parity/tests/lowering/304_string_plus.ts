// result: 0
// `+` that TypeScript types `string` (INT-020, row `plus-no-coercion`,
// the operator's O-12): a primitive operand that is no string is converted
// by JavaScript's ToString, each operand evaluated left to right (one that
// may hold an object is the addition's to convert: 320).
enum Color { Red = "red" }
enum Level { Low = 1 }
let trace = "";
function note(s: string): string { trace = trace + s; return s; }
function num(s: string, n: number): number { trace = trace + s; return n; }
function main(): number {
  const n = 3; const s = "s"; const b = true; const z: null = null;
  const u: string | undefined = undefined; const xs = ["a", "b"]; const big = 5n;
  if (n + s !== "3s" || s + n !== "s3") return 1;
  if (s + b + z + u !== "struenullundefined") return 2;
  if (s + big !== "s5" || `${xs}` !== "a,b") return 3;
  if (Color.Red + s !== "reds" || s + Level.Low !== "s1") return 4;
  if (1 + 2 + s !== "3s" || s + 1 + 2 !== "s12") return 5;
  if (num("a", 1) + note("b") + num("c", 2) !== "1b2" || trace !== "abc") return 6;
  if (s + -0 !== "s0" || s + 1e21 !== "s1e+21" || s + NaN !== "sNaN") return 7;
  return 0;
}
