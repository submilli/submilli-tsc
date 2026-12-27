// result: other
// `r` holds the `!found` of a `found` a closure set, `false` where TypeScript
// has it `true`; `r &&= xs` then narrows `r` to the array. JavaScript reads
// the `false`, which the local's type has room for (PRF-034, INT-161).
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
