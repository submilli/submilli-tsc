// result: 0
// Higher-order inference (INT-051): a call whose generic result
// TypeScript infers from a generic argument (`pipe(id)` is `<T>(a: T) =>
// T`, its type arguments `id`'s own `T`), called at once, runs at that
// call's type arguments: in parentheses, with written type arguments, of
// a generic closure, of a closure typed by the inferred type parameters,
// of a function of two parameters, nested, at a generic function type,
// through a value, a member and a conditional callee, in a closure, in a
// generic function, and of a generic closure with a bound.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function pipe<A, B>(f: (a: A) => B): (a: A) => B {
  return f;
}
function pipe2<A, B, C>(f: (a: A) => B, g: (b: B) => C): (a: A) => C {
  return (a) => g(f(a));
}
function two<A, B, C>(f: (a: A, b: B) => C): (a: A, b: B) => C {
  return f;
}
function pair<P, Q>(p: P, q: Q): [P, Q] {
  return [p, q];
}
const neg = (x: number): number => -x;
function outer<T>(v: T): T {
  return pipe(id)(v);
}
function main(): number {
  check(pipe(id)(3) === 3, 1);
  check(pipe(id)("s") === "s", 2);
  check(pipe(id)<number>(4) === 4, 3);
  check(pipe(<U,>(x: U) => [x, x])(5).length === 2, 4);
  const xs: number[] = pipe2(id, (x) => [x])(6);
  check(xs.length === 1 && xs[0] === 6, 5);
  const r = two(pair)(1, "s");
  check(r[0] === 1 && r[1] === "s", 6);
  check(pipe(pipe(pipe(id)))(7) === 7, 7);
  check(pipe(id)(id)(8) === 8, 8);
  const p = pipe;
  check(p(id)(9) === 9, 9);
  const o = { pipe };
  check(o.pipe(id)(10) === 10, 10);
  const flag = failed === 0;
  check((flag ? pipe(id) : neg)(11) === 11, 11);
  const f = (n: number) => pipe(id)(n);
  check(f(12) === 12, 12);
  check(outer("t") === "t", 13);
  check(pipe(<U extends string>(x: U) => x.length)("abc") === 3, 14);
  return failed;
}
