// A read after a `??` condition and an assignment of the variable: the read
// takes the assigned type, which no flow condition of the `??` reaches.
function f(p: number | null): number {
  if (p ?? false) {
    return 1;
  }
  p = 5;
  return p + 1;
}
function main(): string {
  return String(f(0)).concat(String(f(null)), String(f(3)));
}
