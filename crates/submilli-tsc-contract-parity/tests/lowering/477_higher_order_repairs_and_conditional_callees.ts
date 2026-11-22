// result: 0
// Higher-order inference (INT-051, D-347): the repairs of a result held as
// a generic value (the place declared with the function type it is called
// at, one for each instance; the result called where the call makes it)
// run at those instances, and a conditional of higher-order calls as a
// callee (one generic function type, no union) runs each branch at the
// call's type arguments, inferred or written, nested, with a test of the
// type argument in the branch's body.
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
function main(): number {
  const hn: (a: number) => number = pipe(id);
  const hs: (a: string) => string = pipe(id);
  check(hn(3) === 3 && hs("s") === "s", 1);
  const g: (u: number) => number = pipe(id);
  check(g(4) === 4, 2);
  const o: { f: (a: number) => number } = { f: pipe(id) };
  check(o.f(5) === 5, 3);
  const flag = failed === 0;
  check((flag ? pipe(id) : pipe(id))(6) === 6, 4);
  check((flag ? pipe(id) : pipe(id))<string>("t") === "t", 5);
  check((!flag ? pipe(id) : flag ? (pipe(id)) : pipe2(id, id))(7) === 7, 6);
  const wrapped = (flag ? pipe(<U,>(x: U) => [x]) : pipe(<U,>(x: U) => [x, x]))(8);
  check(wrapped.length === 1 && wrapped[0] === 8, 7);
  return failed;
}
