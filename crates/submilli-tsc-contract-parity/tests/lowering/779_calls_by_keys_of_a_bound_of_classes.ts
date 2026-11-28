// result: 0
// A call by a key of several names of a type parameter's value whose bound
// holds several classes (INT-089, I-443): the member of the key's name of
// whatever object the value is, called with it as `this`.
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
  v = 1;
  m(...xs: number[]): number {
    return xs.length + this.v;
  }
  n(): number {
    return 7;
  }
  f = (x: number): number => x * 3;
}
class B {
  v = 2;
  m(...xs: number[]): number {
    return xs.length + this.v;
  }
  n(): number {
    return 8;
  }
  f = (x: number): number => x * 4;
}
class C extends A {
  n(): number {
    return 9;
  }
}
function call<T extends A | B, K extends "m" | "n">(c: T, k: K): number {
  return c[k]();
}
function through<U extends A | B, T extends U, K extends "m" | "n">(c: T, k: K): number {
  return c[k]();
}
function field<T extends A | B, K extends "m" | "f">(c: T, k: K): number {
  return c[k](10);
}
function optional<T extends A | B, K extends "m" | "n">(c: T | undefined, k: K): number {
  return c?.[k]() ?? -1;
}
class OfClass<T extends A | B> {
  f<K extends "m" | "n">(c: T, k: K): number {
    return c[k]();
  }
  g<U extends T, K extends "m" | "n">(c: U, k: K): number {
    return c[k]();
  }
}
class OfMethod {
  f<T extends A | B, K extends "m" | "n">(c: T, k: K): number {
    return c[k]();
  }
}
class Held<T extends A | B, K extends "m" | "n"> {
  constructor(
    public c: T,
    public k: K,
  ) {}
  get v(): number {
    return this.c[this.k]();
  }
  w = (): number => this.c[this.k]();
}
function inClosure<K extends "m" | "n">(k: K): number {
  const g = <T extends A | B>(c: T): number => c[k]();
  return g(new A()) * 10 + g(new B());
}
class D {
  m(): number {
    return 5;
  }
  n(): number {
    return 6;
  }
}
function ofUnion<U extends A | B, T extends U | D, K extends "m" | "n">(c: T, k: K): number {
  return c[k]();
}
function ofTwo<U extends A, V extends B, T extends U | V, K extends "m" | "n">(
  c: T,
  k: K,
): number {
  return c[k]();
}
function main(): number {
  check(call(new A(), "m") === 1, 1);
  check(call(new B(), "n") === 8, 2);
  check(call(new B(), "m") === 2, 3);
  check(call(new C(), "n") === 9, 4);
  check(through(new A(), "n") === 7, 5);
  check(through(new B(), "m") === 2, 6);
  check(field(new A(), "f") === 30, 7);
  check(field(new B(), "m") === 3, 8);
  check(optional(new B(), "n") === 8, 9);
  check(optional(undefined, "m") === -1, 10);
  check(new OfClass<A | B>().f(new B(), "n") === 8, 11);
  check(new OfClass<A | B>().g(new A(), "m") === 1, 12);
  check(new OfMethod().f(new C(), "n") === 9, 13);
  check(new Held(new B(), "m").v === 2, 14);
  check(new Held(new A(), "n").w() === 7, 15);
  check(inClosure("n") === 78, 16);
  check(ofUnion(new D(), "m") === 5, 17);
  check(ofUnion(new B(), "n") === 8, 18);
  check(ofTwo(new B(), "n") === 8, 19);
  check(ofTwo(new A(), "m") === 1, 20);
  return failed;
}
