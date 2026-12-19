// result: 0
// Held calls and keys left of INT-085's first round (its rust review,
// D-507): a dispatched call holding its arguments whose value a string
// conversion takes; a type parameter's value of a bound of classes by a
// key of its type parameter, called, asserted, written and updated (read
// by the key's name, no dispatch over the bound's classes; by a key of
// several names, refused, I-443); and dispatched
// calls in a static member whose copies lower other forms before them (a
// write through `this` to a redeclared accessor, a redeclared static of a
// wider type): each copy names its held arguments by their place. (`C`
// extends `B`: a class's place holds only its instances, row
// `nominal-classes`, PRF-019.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const pair: [string, number] = ["b", 0];
const nums: number[] = [1, 2, 3];
function pick(n: number): string | string[] {
  return n > 0 ? ["a", "b"] : "abc";
}
class A {
  v = 1;
  x = 3;
  m(...xs: number[]): number {
    return this.v + xs.length;
  }
  n(): number {
    return 7;
  }
}
class B {
  w = 2;
  x = 4;
  m(...xs: number[]): number {
    return this.w * 10 + xs.length;
  }
  n(): number {
    return 70;
  }
}
class C extends B {
  override w = 3;
  override x = 5;
  override m(...xs: number[]): number {
    return xs.length * 100;
  }
  override n(): number {
    return 700;
  }
}
function call<T extends A | B, K extends "m">(c: T, k: K): number {
  return c[k]();
}
function asserted<T extends A | B, K extends "m">(c: T, k: K): number {
  return c[k]!();
}
// (PRF-021, D-935) union-member-write: the write and the update by the key
// are through the value held at its class in the class's branch (O-25
// rejects a write through a value whose bound is a union, and `T & A` is
// read as `A | (B & A)`).
function write<T extends A | B, K extends "x">(c: T, k: K): number {
  if (c instanceof A) {
    const a: A = c;
    a[k] = 9;
  } else if (c instanceof B) {
    const b: B = c;
    b[k] = 9;
  }
  return c.x;
}
function update<T extends A | B, K extends "x">(c: T, k: K): number {
  if (c instanceof A) {
    const a: A = c;
    a[k] += 9;
  } else if (c instanceof B) {
    const b: B = c;
    b[k] += 9;
  }
  return c.x;
}
class P {
  static tag: string = "p";
  static s: number = 1;
  static u: A | B = new A();
  static h(v: number): number {
    this.tag = "y";
    return pick(v).indexOf(...pair);
  }
  static f(u: A | B): number {
    this.s += 1;
    return this.s + u.m(...nums);
  }
  static g(): number {
    return this.u.m(...nums);
  }
}
class Q extends P {
  static get s(): number {
    return 5;
  }
  static set s(v: number) {}
  static u: A | B | C = new C();
}
function main(): number {
  check(("x" + pick(1).indexOf(...pair)).length === 2, 1);
  check(`${pick(0).indexOf(...pair)}` === "1", 2);
  check(call(new A(), "m") === 1 && call(new B(), "m") === 20, 3);
  check(asserted(new B(), "m") === 20, 4);
  check(write(new A(), "x") === 9 && update(new B(), "x") === 13, 6);
  check(Q.h(1) === 1 && P.h(0) === 1 && P.tag === "y" && Q.tag === "y", 7);
  check(P.f(new A()) === 6 && Q.f(new B()) === 28, 8);
  check(P.g() === 4 && Q.g() === 300, 9);
  return failed;
}
