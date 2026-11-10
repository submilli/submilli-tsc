// result: 0
// A call signature in a type literal is a function type.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function apply(f: { (x: number): number }, x: number): number {
  return f(x);
}
function applyTwice(f: { (x: number): number }): { (x: number): number } {
  return f;
}
function square(x: number): number {
  return x * x;
}
function main(): number {
  check(apply(square, 4) === 16, 1);
  const h = applyTwice(square);
  check(h(5) === 25, 2);
  const g: { (x: number): number } = square;
  check(g(3) === 9, 3);
  return failed;
}
