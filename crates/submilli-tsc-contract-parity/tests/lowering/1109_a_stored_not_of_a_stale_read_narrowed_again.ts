// result: other
// `r` holds the `!found` of a `found` a closure set, `false` where TypeScript
// has it `true`; `r &&= xs` then narrows `r` to the array. JavaScript reads
// the `false`; the back end reads the local, which nothing else writes, as
// the narrowed type and traps (PRF-034, row `stale-negation`, SUB-2825).
function kind(xs: number[]): string {
  let found = false;
  xs.forEach(() => {
    found = true;
  });
  let r: boolean | null | number[] = !found;
  r &&= xs;
  return r ? "array" : "other";
}
function main(): string {
  return kind([1]);
}
