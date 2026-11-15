// result: 1,undefined,
// sites: 13
// `x ?? false` as a condition at a loop's end: its false branch reads `x`
// (a `number`) as `never`, so the loop's head reads `x` as a `string`, though
// the second turn holds `0` (INT-027's behavior review, round 2).
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(): string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    acc = acc.concat(String(x !== null ? x.length : -1), ",");
    x = 0;
    if (x ?? false) {
      return acc;
    }
  }
  return acc;
}
function main(): string {
  return f();
}
