// result: 0
// A function's `length` counts a parameter `b?` with no default
// (INT-053): TypeScript erases the `?`, so JavaScript's function has the
// parameter, and its `length` counts the parameters before the first
// defaulted or rest one.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function opt(a: number, b?: number): number {
  return a;
}
function main(): number {
  check(opt.length === 2, 1);
  const arrow = (a: number, b?: string, c?: boolean): number => a;
  check(arrow.length === 3, 2);
  const mixed = (a?: number, b: number = 1): number => b;
  check(mixed.length === 1, 3);
  return failed;
}
