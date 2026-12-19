// result: 0
// The edges of private names and auto-accessors (INT-130): two
// auto-accessors of one text, receivers of a union or
// an intersection on every route, generic brand checks, brand checks of
// `this`, a static's private call by the class's name, optional calls, a
// subclass's private name of another kind, a private static accessor
// through a subclass's `this` (JavaScript's `TypeError`), and a
// subclass's member named by a base's private name's text.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throwsTypeError(run: () => unknown, message: string): boolean {
  try {
    run();
    return false;
  } catch (e) {
    return e instanceof TypeError && e.message === message;
  }
}
class Twice {
  accessor x = 1;
  accessor #x = 2;
  get p(): number {
    return this.#x;
  }
  set p(v: number) {
    this.#x = v;
  }
}
class Base {
  #x = 1;
  #m(): number {
    return this.#x;
  }
  // (PRF-021, D-935) union-member-write: the private field is written in
  // the branch of each class (O-25 rejects a write through the union); the
  // call is still the union's.
  static write(o: Left | Right, v: number): number {
    if (o instanceof Left) {
      o.#x = v;
    } else {
      o.#x = v;
    }
    return o.#m();
  }
  static both(o: Base & { k: number }): number {
    o.#x = o.k;
    return o.#x + o.#m();
  }
}
class Left extends Base {}
class Right extends Base {
  k = 4;
}
class Box<T> {
  #v: T;
  constructor(v: T) {
    this.#v = v;
  }
  static is(o: object): boolean {
    return #v in o;
  }
  get v(): T {
    return this.#v;
  }
}
class Brand {
  #x = 1;
  static #s = 1;
  a(): boolean {
    return #s in this;
  }
  b(): boolean {
    return #x in this;
  }
}
class Calls {
  static #m(): number {
    return 2;
  }
  static f(): number {
    return Calls.#m();
  }
}
class Chain {
  #f: (() => number) | undefined = () => 2;
  #m(): number {
    return 3;
  }
  clear(): void {
    this.#f = undefined;
  }
  g(): number {
    return (this.#f?.() ?? -1) + (this.#m?.() ?? 0);
  }
}
class Kinds {
  #x(): number {
    return 1;
  }
  a(): number {
    return this.#x();
  }
}
class KindsSub extends Kinds {
  #x = 2;
  b(): number {
    return this.#x;
  }
}
class Statics {
  static #s = 1;
  static #m(): number {
    return 3;
  }
  static own(): number {
    return Statics.#s + Statics.#m();
  }
}
class Named {
  #x = 1;
  g(): number {
    return this.#x;
  }
}
class NamedSub extends Named {
  "#x"(): number {
    return 2;
  }
}
class Accessors {
  static get #g(): number {
    return 5;
  }
  static read(): number {
    return this.#g;
  }
}
class AccessorsSub extends Accessors {}
function main(): number {
  const t = new Twice();
  check(t.x === 1 && t.p === 2, 3);
  t.x = 3;
  t.p = 4;
  check(t.x === 3 && t.p === 4, 4);
  check(Base.write(new Right(), 5) === 5, 5);
  check(Base.write(new Left(), 6) === 6, 6);
  check(Base.both(new Right()) === 8, 7);
  check(Box.is(new Box(1)) && Box.is(new Box("s")), 8);
  check(!Box.is({}), 9);
  check(new Box("w").v === "w", 10);
  const brand = new Brand();
  check(!brand.a() && brand.b(), 11);
  check(Calls.f() === 2, 12);
  const chain = new Chain();
  check(chain.g() === 5, 13);
  chain.clear();
  check(chain.g() === 2, 14);
  const kinds = new KindsSub();
  check(kinds.a() === 1 && kinds.b() === 2, 15);
  check(Statics.own() === 4, 16);
  const text = new NamedSub();
  check(text.g() === 1 && text["#x"]() === 2, 21);
  check(Accessors.read() === 5, 22);
  check(throwsTypeError(() => AccessorsSub.read(), "Receiver must be class Accessors"), 23);
  return failed;
}
