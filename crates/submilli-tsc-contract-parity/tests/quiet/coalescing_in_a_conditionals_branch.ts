// A `??` in a branch of `? :`, which is no condition (only `? :`'s own
// condition is).
function f(a: number | null, c: boolean): number {
  const v = c ? (a ?? 1) : 0;
  a = 5;
  return a + v;
}
function main(): string {
  return String(f(null, true) + f(2, false));
}
