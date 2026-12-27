// result: threw
// `!bad && (a => …)` of a `bad` a closure set is `false`, where TypeScript has
// the function: JavaScript throws a `TypeError` at the call. No cast tests a
// function type, so the `false` is tested by itself, and throws where it is
// made (PRF-034, row `stale-negation`).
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
