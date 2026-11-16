// result: 0
// Element reads and writes (INT-019): arrays, strings, a `Record`, an index
// signature of numbers (row `number-index`) and of a template pattern (row
// `template-index`), and a regex match array (row `match-array-write`).
function main(): number {
  const xs: number[] = [1, 2, 3];
  let i = 0;
  xs[i + 1] = 20;
  if (xs[1] !== 20) return 1;
  const s = "abc";
  if (s[1] !== "b") return 2;
  const r: Record<string, number> = { a: 1 };
  r["b"] = 2;
  const k = "b";
  if (r[k] !== 2 || r.a !== 1) return 3;
  r.c = 3;
  if (r["c"] !== 3) return 4;
  const byNumber: { [n: number]: string } = { 1: "one" };
  byNumber[2] = "two";
  if (byNumber[1] !== "one" || byNumber[2] !== "two") return 5;
  const ids: { [k: `id${string}`]: number } = { id1: 1 };
  ids["id2"] = 2;
  if (ids["id1"] + ids["id2"] !== 3) return 6;
  const m = "ab".match("(a)(b)");
  if (m !== null) {
    m[1] = "x";
    if (m[1] !== "x" || m[2] !== "b") return 7;
  }
  return 0;
}
