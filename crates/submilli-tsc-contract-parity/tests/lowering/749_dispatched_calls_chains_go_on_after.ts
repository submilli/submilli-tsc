// result: 0
// A `?.` call its dispatch tests that the chain goes on after (INT-084,
// D-502, I-394): where no value holds a function the whole chain gives
// `undefined` and no argument is evaluated; otherwise the call's value,
// then the rest of the chain on it (`?.`, a plain step, `!`, another
// dispatched call, a `delete`, an asserted call, under a cast to its own
// type).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let evaluated = 0;
function arg(): number {
  evaluated++;
  return 1;
}
type H = { at?: (i: number) => string | undefined };
function len(h: H): number | undefined {
  return h.at?.(arg())?.length;
}
function asserted(h: H): number | undefined {
  return h.at?.(1)!.length;
}
function nested(x: { h: H } | undefined): number | undefined {
  return x?.h.at?.(1)?.length;
}
class N {
  n?(): number {
    return 7;
  }
}
class A {
  v = 1.5;
  m?(): number {
    return this.v;
  }
  k?(): N {
    return new N();
  }
}
class B {
  m?: () => number;
  k?: () => N;
}
function fixed(u: A | B): string | undefined {
  return u.m?.().toFixed(1);
}
function twice(u: A | B): number | undefined {
  return u.k?.().n?.();
}
function tested(w: A | B | undefined): string | undefined {
  return w?.m?.().toFixed(2);
}
class P {
  p?: number = 3;
  m = (i: number): number => i + 1;
}
class Q {
  held = new P();
  k?(): P {
    return this.held;
  }
}
class R {
  k?: () => P;
}
function removed(u: Q | R): boolean {
  return delete u.k?.().p;
}
function asserted2(u: Q | R): number {
  return (u.k?.().m!)(5);
}
type G = (i: number) => string | undefined;
interface HasAt {
  at?: G;
}
function cast(h: HasAt): number | undefined {
  return (h.at as G | undefined)?.(1)?.length;
}
function main(): number {
  check(len({}) === undefined, 1);
  check(evaluated === 0, 2);
  check(len("abc") === 1, 3);
  check(evaluated === 1, 4);
  check(len({ at: (i: number) => "xy" + String(i) }) === 3, 5);
  check(len({ at: () => undefined }) === undefined, 6);
  check(asserted({}) === undefined, 7);
  check(asserted("abc") === 1, 8);
  check(nested(undefined) === undefined, 9);
  check(nested({ h: {} }) === undefined, 10);
  check(nested({ h: "abc" }) === 1, 11);
  check(fixed(new A()) === "1.5", 12);
  check(fixed(new B()) === undefined, 13);
  check(twice(new A()) === 7, 14);
  check(twice(new B()) === undefined, 15);
  check(tested(new A()) === "1.50", 16);
  check(tested(new B()) === undefined, 17);
  check(tested(undefined) === undefined, 18);
  const q = new Q();
  check(removed(q) === true, 19);
  check(q.held.p === undefined, 20);
  check(removed(new R()) === true, 21);
  check(asserted2(new Q()) === 6, 22);
  check(cast({}) === undefined, 23);
  check(cast({ at: (i: number) => "ab" + String(i) }) === 3, 24);
  return failed;
}
