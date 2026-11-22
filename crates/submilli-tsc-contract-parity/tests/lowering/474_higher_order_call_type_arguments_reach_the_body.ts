// result: 0
// A higher-order call runs at its instance's type arguments (INT-051):
// `pipe(load)<number>("n")` calls `load<number>`, and `via(id, "n")(3)`
// runs `via<number, number>`, whose closure reads the session at its own
// `B`. The session's `get<T>` tests what it reads at `T`, so each type
// argument reaches the body that tests it.
import { get, set } from "submilli:session";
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
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
function pipe<A, B>(f: (a: A) => B): (a: A) => B {
  return f;
}
function via<A, B>(f: (a: A) => B, key: string): (a: A) => B {
  return (a) => get<B>(key) ?? f(a);
}
function main(): number {
  set("n", 5);
  set("s", "text");
  check(pipe(load)<number>("n") === 5, 1);
  check(pipe(load)<string>("s") === "text", 2);
  const n: number | undefined = pipe(load)("n");
  check(n === 5, 3);
  check(via(id, "n")<number>(3) === 5, 4);
  check(via(id, "missing")<number>(3) === 3, 5);
  check(via(id, "s")<string>("x") === "text", 6);

  return failed;
}
