// result: 0
// Higher-order inference (INT-051): a call lowered at the instance of its
// generic result writes every type inside it as the checker's instance at
// the instance's type arguments, so a type operator of the result's type
// parameters resolves as TypeScript resolves it (`keyof U`, `U["a"]`, a
// conditional, a mapped type): the type argument a body tests is the
// resolved one.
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
function via<A, B>(f: (a: A) => B, key: string): (a: A) => B {
  return (a) => get<B>(key) ?? f(a);
}
function bottom<V>(): V {
  return bottom<V>();
}
function main(): number {
  set("k", "a");
  const k = via(<U,>(x: U): keyof U => bottom<keyof U>(), "k")({ a: 1 });
  check(k === "a", 1);
  set("n", 7);
  check(via(<U extends { a: number },>(x: U): U["a"] => x.a, "n")({ a: 1 }) === 7, 2);
  set("c", 1);
  const c = via(<U,>(x: U): U extends string ? 1 : 2 => bottom<U extends string ? 1 : 2>(), "c")("s");
  check(c === 1, 3);
  set("m", { a: 4 });
  const m = via(<U,>(x: U): { [K in keyof U]: U[K] } => bottom<{ [K in keyof U]: U[K] }>(), "m")({ a: 1 });
  check(m.a === 4, 4);
  return failed;
}
