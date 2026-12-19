// result: 0
// A member a union of subclasses each redeclare over one class's (I-333,
// INT-067): JavaScript reads the instance's own (an override's method, the
// field the subclass's initializer set), read, called and written through
// the union; a pattern's computed key of several names, some of them
// numbers, over a class's instance reads each by its name.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  x: number = 0;
  m(): number {
    return 1;
  }
}
class B extends A {
  x: number = 20;
  m(): number {
    return 2;
  }
}
class C extends A {
  m(): number {
    return 3;
  }
}
function f(u: B | C): number {
  return u.m() * 100 + u.x;
}
// (PRF-021, D-935) union-member-write: the member is written on each class
// of the union, narrowed by `instanceof`.
function g(u: B | C): number {
  if (u instanceof B) u.x = 4;
  else u.x = 4;
  return u.x;
}
class A2 extends A {
  m(): number {
    return 5;
  }
}
class B2 extends A2 {
  m(): number {
    return 6;
  }
}
function f2(u: B2 | C): number {
  return u.m();
}
// (PRF-020, D-933) `extra` is declared optional on both classes (in `Q`
// with no initializer, `undefined`): a class lacking the target's optional member,
// or declaring it required and writable, no longer holds at `{ extra?: number }`.
class Q {
  n: number = 1;
  extra?: number;
}
class R extends Q {
  extra?: number = 7;
}
function extra(x: Q & { extra?: number }): number {
  return (x.extra ?? -1) * 10 + x.n;
}
class P {
  x: number = 1;
  [0]: number = 5;
  [1]: number = 6;
}
function key(p: P, k: "x" | 0 | 1): number {
  const { [k]: v } = p;
  return v;
}
function main(): number {
  check(f(new B()) === 220 && f(new C()) === 300, 1);
  const b = new B();
  check(g(b) === 4 && b.x === 4, 2);
  check(key(new P(), "x") === 1 && key(new P(), 0) === 5 && key(new P(), 1) === 6, 3);
  const { 0: zero, x } = new P();
  check(zero === 5 && x === 1, 4);
  check(f2(new B2()) === 6 && f2(new C()) === 3, 5);
  check(extra(new R()) === 71 && extra(new Q()) === -9, 6);
  return failed;
}
