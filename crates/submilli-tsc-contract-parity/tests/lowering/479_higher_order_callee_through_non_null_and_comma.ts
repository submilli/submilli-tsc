// result: 0
// Higher-order inference (INT-051): a call whose generic result is the
// callee of a call through a `!` or as a comma's right operand is called
// once, there, at that call's type arguments (written or inferred), and
// the comma's left operand runs first; so is a conditional callee of
// higher-order calls through them, or with a branch in a comma.
let failed = 0;
let ticks = 0;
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
function tick(): number {
  ticks = ticks + 1;
  return ticks;
}
function main(): number {
  check(pipe(id)!(3) === 3, 1);
  check((pipe(id)!)<string>("s") === "s", 2);
  check((tick(), pipe(id))(4) === 4 && ticks === 1, 3);
  check((tick(), (pipe(<U,>(x: U) => [x])))(5).length === 1 && ticks === 2, 4);
  const flag = failed === 0;
  check((flag ? pipe(id) : pipe(id))!(6) === 6, 5);
  check((tick(), flag ? pipe(id) : pipe(id))(7) === 7 && ticks === 3, 6);
  check((flag ? (tick(), pipe(id)) : pipe(id))(8) === 8 && ticks === 4, 7);
  check((flag ? pipe(id)! : pipe(id))(9) === 9, 8);
  check((flag ? pipe(id)! : pipe(id)!)(10) === 10, 9);
  check((flag ? (tick(), pipe(id)) : (tick(), pipe(id)))(11) === 11 && ticks === 5, 10);
  return failed;
}
