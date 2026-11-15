// A read after a `??` condition that the left operand of a later `||`
// governs.
function f(a: number | null, b: boolean): number {
  let s = 0;
  if (a ?? b) {
    s = 1;
  }
  return a === null || a > s ? 1 : 0;
}
function main(): string {
  return String(f(null, true) + f(0, false) * 10 + f(3, true) * 100);
}
