// result: 0
// Generic function values (INT-038): a script's generic function read as
// a value, held by a local and a global and called through them at the
// type arguments the call resolves to, inferred and written; a parameter
// of a generic function type, called in the body; a value passed at a
// generic type of the same type parameters by position.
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
function first<T>(xs: T[]): T {
  return xs[0];
}
function pair<A, B>(a: A, b: B): [A, B] {
  return [a, b];
}
const held = first;
function twice<T>(f: <U>(x: U) => U, x: T): T {
  return f(f(x));
}
function main(): number {
  const f = id;
  check(f(3) === 3, 1);
  check(f<string>("a") === "a", 2);
  check(held<number>([4]) === 4, 3);
  const g: <U>(xs: U[]) => U = first;
  check(g<string>(["s"]) === "s", 4);
  check(twice(id, 5) === 5, 5);
  const p = pair;
  const made = p("x", 2);
  check(made[0] === "x" && made[1] === 2, 6);
  const n: number = held([7]);
  check(n === 7, 7);
  return failed;
}
