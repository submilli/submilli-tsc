// result: 0
// A function of a rest parameter of an array's type held at a function
// type whose rest parameter is a tuple of fixed elements (`(s: string,
// ...xs: number[]) => …` for `(...a: [string, number, number]) => …`,
// and the same through a variadic tuple instantiated at a tuple,
// INT-091's review): JavaScript gives the function its arguments one by
// one, its rest the ones after `s` (I-219's adapter, SUB-1828).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function fixed(f: (...a: [string, number, number]) => number): number {
  return f("t", 1, 2);
}
function ap<A extends unknown[]>(f: (...a: [string, ...A]) => number, ...a: A): number {
  return f("t", ...a);
}
const h = (s: string, ...xs: number[]): number => xs.length * 10 + s.length;
function main(): number {
  check(fixed(h) === 21, 1);
  check(ap(h, 1, 2) === 21, 2);
  return failed;
}
