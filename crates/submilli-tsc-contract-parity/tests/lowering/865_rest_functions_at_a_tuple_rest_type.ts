// result: 0
// A function of a rest parameter of an array's type, and one of a tuple's,
// held at a function type whose rest parameter is a tuple of fixed
// elements (`(...a: (string | number)[]) => …` for `(...a: [string,
// number, number]) => …`, and the same through a variadic tuple
// instantiated at a tuple, INT-091's review): its rest is the arguments.
// A function of fixed parameters there is rejected since PRF-018 (row
// `rest-and-overrides`, O-35(b), D-918): a function type of a rest
// parameter is satisfied only by a function of as many declared
// parameters, the last a rest too.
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
// (PRF-020, D-933) a readonly bound: `A` escapes into `f`, and the tuple
// inferred for it fails a mutable `unknown[]` bound (`array-invariance`).
function ap<A extends readonly unknown[]>(f: (...a: [string, ...A]) => number, ...a: A): number {
  return f("t", ...a);
}
const h = (...a: (string | number)[]): number => a.length;
const t = (...a: [string, number, number]): number => a[1] * 10 + a[0].length;
function main(): number {
  check(fixed(h) === 3, 1);
  check(ap(h, 1, 2) === 3, 2);
  check(fixed(t) === 11, 3);
  return failed;
}
