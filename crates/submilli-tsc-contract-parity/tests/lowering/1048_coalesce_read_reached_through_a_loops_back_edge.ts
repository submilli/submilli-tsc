// result: a,0,
// `x ?? false` as a condition at a loop's end: its false branch reads `x`
// (a `number`) as `never`, so the loop's head reads `x` as a `string`, though
// the second turn holds `0` (INT-027's behavior review, round 2).
// In `submilli` mode a `??` in a condition narrows nothing (row
// `coalesce-condition-narrowing`, O-128, PRF-026): the head reads `x` as
// `string | number`, so a member read of a string no longer type checks, and
// the script copies the value instead; it runs as JavaScript.
function f(): string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    const s = x !== null ? x : "";
    acc = acc.concat(String(s), ",");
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
