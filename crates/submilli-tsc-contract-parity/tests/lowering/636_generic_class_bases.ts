// result: 0
// Generic bases (INT-064, D-437): a class that extends a generic class at
// a type, at its own type parameter and at a form over it; the base's
// constructor taken with its type arguments; `super(…)`, `super.m()` and
// a generic method overridden; inherited members read and called through
// a subclass and through the base's type; an abstract generic class; a
// receiver of a union of instances of one generic class, of subclasses
// at different type arguments, taken apart by patterns, and of a class
// and its `this`; and `instanceof` of a generic class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Base<T> {
  constructor(public v: T) {}
  get(): T {
    return this.v;
  }
  show(): string {
    return "b" + this.v;
  }
  map<U>(f: (t: T) => U): U {
    return f(this.v);
  }
}
class S extends Base<string> {
  constructor() {
    super("s");
  }
  len(): number {
    return this.get().length;
  }
}
class G<U> extends Base<U[]> {
  first(): U {
    return this.v[0];
  }
}
class Sub<U> extends Base<U> {
  constructor(v: U, public w: number) {
    super(v);
  }
  show(): string {
    return "s" + super.show() + this.w;
  }
  get(): U {
    return super.get();
  }
}
class Leaf extends Sub<number> {
  total(): number {
    return this.get() + this.w;
  }
}
class Over extends Base<number> {
  get(): number {
    return super.get() * 10;
  }
}
class W {
  wrap<T>(t: T): T[] {
    return [t];
  }
}
class W2 extends W {
  wrap<T>(t: T): T[] {
    return [t, t];
  }
}
abstract class Shape<T> {
  abstract area(): number;
  constructor(public tag: T) {}
  describe(): string {
    return this.tag + ":" + this.area();
  }
}
class Sq extends Shape<string> {
  constructor(public s: number) {
    super("sq");
  }
  area(): number {
    return this.s * this.s;
  }
}
abstract class Store<K, V> {
  protected data = new Map<K, V>();
  abstract key(v: V): K;
  put(v: V): void {
    this.data.set(this.key(v), v);
  }
  find(k: K): V | undefined {
    return this.data.get(k);
  }
}
class Users extends Store<string, { name: string; age: number }> {
  key(v: { name: string; age: number }): string {
    return v.name;
  }
}
class S1 extends Base<number> {}
class S2 extends Base<string> {}
class S3<U> extends Base<U[]> {}
class Mark<T> extends Base<T> {
  extra = 1;
}
function either(b: Base<number> | Base<string>): string {
  return "" + b.v;
}
function sub(b: S1 | S2): string {
  return "" + b.v + b.get();
}
function arrays(b: S3<number> | S3<string>): number {
  return b.v.length + b.get().length;
}
function test(x: Base<number> | string): number {
  if (x instanceof Base) {
    return x.v;
  }
  return x.length;
}
function taken(x: Base<number> | Base<string>, y: S1 | Mark<number>): number {
  const { v } = x;
  let w = 0;
  ({ v: w } = y);
  let s = 0;
  for (const { v: u } of [y, y]) {
    s += u;
  }
  return (typeof v === "number" ? v : v.length) + w * 10 + s * 100;
}
class Self<T> {
  constructor(public v: T) {}
  pick(o: Self<T> | this): T {
    return o.v;
  }
}
class U1 {
  s = 1;
  a = 0;
}
class U2 {
  s = 2;
  b = 0;
}
class E1 extends Error {
  a = 1;
}
class E2 extends Error {
  b = 2;
}
function unrelated(xs: (U1 | U2)[], e: E1 | E2): number {
  let t = 0;
  for (const { s } of xs) {
    t += s;
  }
  const { message } = e;
  return t * 10 + message.length;
}
class Plain {
  v = 4;
  pick(o: Plain | this): number {
    return o.v;
  }
}
function marked(b: Base<number>): number {
  const u: unknown = b;
  return u instanceof Mark ? 1 : 0;
}
function main(): number {
  const s = new S();
  check(s.len() === 1 && s.get() === "s", 1);
  const g = new G([4, 5]);
  check(g.first() === 4 && g.get().length === 2, 2);
  const sb = new Sub("x", 1);
  check(sb.show() === "sbx1", 3);
  const l = new Leaf(3, 4);
  check(l.total() === 7, 4);
  const asBase: Base<number> = l;
  check(asBase.get() === 3 && asBase.show() === "sb34", 5);
  check(new Over(2).get() === 20 && new Over(2).map((x) => x + 1) === 3, 6);
  const w: W = new W2();
  check(w.wrap(1).length === 2 && new W().wrap("x").length === 1, 7);
  const q: Shape<string> = new Sq(3);
  check(q.describe() === "sq:9", 8);
  const u = new Users();
  u.put({ name: "a", age: 3 });
  check(u.find("a")?.age === 3 && u.find("b") === undefined, 9);
  check(either(new Base(1)) === "1" && either(new Base("s")) === "s", 10);
  check(sub(new S1(1)) === "11" && sub(new S2("s")) === "ss", 11);
  check(arrays(new S3([1, 2])) === 4, 12);
  check(test(new Base(4)) === 4 && test("ab") === 2, 13);
  check(marked(new Mark(1)) === 1 && marked(new Base(1)) === 0, 14);
  check(taken(new Base("abc"), new Mark(2)) === 423, 15);
  check(new Self(5).pick(new Self(6)) === 6 && new Plain().pick(new Plain()) === 4, 16);
  check(unrelated([new U1(), new U2()], new E2("abcd")) === 34, 17);
  return failed;
}
