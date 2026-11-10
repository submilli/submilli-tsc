// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function inc(n: number): number {
  return n + 1;
}
function double(n: number): number {
  return n * 2;
}
function twice(f: (n: number) => number, x: number): number {
  return f(f(x));
}
function compose(f: (n: number) => number, g: (n: number) => number, x: number): number {
  return g(f(x));
}
function main(): number {
  check(twice(inc, 9) === 11, 1);
  check(twice(double, 3) === 12, 2);
  check(compose(inc, double, 4) === 10, 3);
  check(compose(double, inc, 4) === 9, 4);
  return failed;
}
