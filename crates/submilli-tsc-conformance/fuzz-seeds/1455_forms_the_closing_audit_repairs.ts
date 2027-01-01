// result: 0
// Forms that failed inside the compiler or gave a module that does not load
// until INT-098: a base's member of a `this` narrowed to a union of classes
// (I-605), a recursive alias of a generic signature written in a generic
// function (I-779) and in a closure's (I-2125), an optional call of a field of
// an interface intersected with a function type (I-2042), a tuple's `length`
// of an optional element by a type parameter's key (I-516); and `debugger`,
// which does nothing.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class X { x = 1; }
class Y { y = 2; }
function is(x: unknown): x is X | Y {
  return x instanceof X || x instanceof Y;
}
class B { n = 1; }
class E extends B {
  m(): number {
    if (is(this)) {
      return this.n + 10;
    }
    return this.n;
  }
}
function outer<P>(xv: P): P {
  type R = <P0>(x: P) => R;
  let r0: R | 0 = 0;
  return r0 === 0 ? xv : xv;
}
type Deep<P> = 1 extends 2 ? 1 : Pick<{ a: Deep<P>; x: P }, "a" | "x">;
function deep(): string {
  function f<T>(q: T, of: (q: T) => { a: Deep<T> } | undefined): string {
    return of(q) === undefined ? `${q}` : "some";
  }
  return f(3, () => undefined);
}
interface Named { (a: string): string }
const held: { m?: Named & ((a: number) => string) } = { m: (a: string | number): string => `${a}!` };
const empty: { m?: Named & ((a: number) => string) } = {};
function length<Q extends "length">(t: [number, number?], k: Q): number {
  return t[k];
}
function literal<Q extends "length">(t: [number, number?], k: Q): [number, number?][Q] {
  return t[k];
}
debugger;
function stopped(n: number): number {
  debugger;
  switch (n) {
    case 1:
      debugger;
      break;
  }
  if (n > 0) debugger;
  else return 0;
  return n;
}
function main(): number {
  check(new E().m() === 1, 1);
  check(outer(4) === 4, 2);
  check(deep() === "3", 3);
  check(held.m?.("s") === "s!" && empty.m?.("s") === undefined, 4);
  check(length([1], "length") === 1 && length([1, 2], "length") === 2, 5);
  check(literal([1], "length") === 1 && literal([1, 2], "length") === 2, 6);
  check(stopped(1) === 1 && stopped(0) === 0, 7);
  return failed;
}
