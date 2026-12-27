// result: threw
// `!bad && (a => …)` of a `bad` a closure set is `false`, where TypeScript has
// the function: JavaScript throws a `TypeError` at the call, and so does ours,
// which keeps the `false` in `join` (PRF-034, INT-161; row `stale-negation`).
function use(xs: number[]): string {
  let bad = false;
  xs.forEach(() => {
    bad = true;
  });
  const join = !bad && ((a: number): string => "f" + a);
  return join(1);
}
function main(): string {
  try {
    return use([1]);
  } catch (error) {
    return error instanceof TypeError ? "threw" : "other";
  }
}
