// A read after a `??` condition that the left operand of a later `&&`
// governs.
function f(a: number | null, b: boolean): boolean {
  let s = false;
  if (a ?? b) {
    s = true;
  }
  return a !== null && a > 0 && s;
}
function main(): string {
  return String((f(null, true) ? 1 : 0) + (f(0, false) ? 10 : 0) + (f(3, true) ? 100 : 0));
}
