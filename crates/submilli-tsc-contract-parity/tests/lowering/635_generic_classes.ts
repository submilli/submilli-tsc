// result: 0
// Generic classes (INT-064, D-437): a class's type parameters in its
// fields, constructor, methods, accessors and closures; `new` at an
// inferred, written and defaulted instantiation; reads, writes and calls
// at an instantiation; a method's own type parameters (one that shadows
// the class's, named apart); a bound on a class's type parameter and on a
// method's; a static generic method; a recursive generic class; a value
// of a type parameter narrowed and cast; an optional chain; a spread and
// a pattern of an instance; nested instantiations.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Box<T> {
  v: T;
  constructor(v: T) {
    this.v = v;
  }
  get(): T {
    return this.v;
  }
  set(v: T): void {
    this.v = v;
  }
  map<U>(f: (x: T) => U): Box<U> {
    return new Box(f(this.v));
  }
  conv<T>(t: T): T[] {
    const out: T[] = [t];
    return out;
  }
  parse<T>(s: string): T {
    const u: unknown = JSON.parse(s);
    return u as T;
  }
  own(s: string): T {
    const u: unknown = JSON.parse(s);
    return u as T;
  }
}
interface HasN {
  n: number;
}
class H<T extends HasN> {
  constructor(public v: T) {}
  twice(): number {
    return this.v.n * 2;
  }
  with<U extends T>(u: U): U {
    this.v = u;
    return u;
  }
}
class D<T = number> {
  items: T[] = [];
  add(t: T): this {
    this.items.push(t);
    return this;
  }
  get size(): number {
    return this.items.length;
  }
}
class A<T> {
  private _v: T;
  constructor(v: T) {
    this._v = v;
  }
  get v(): T {
    return this._v;
  }
  set v(x: T) {
    this._v = x;
  }
  opt?: T;
}
class List<T> {
  items: T[] = [];
  push(t: T): void {
    this.items.push(t);
  }
  map<U>(f: (t: T) => U): List<U> {
    const out = new List<U>();
    this.items.forEach((t) => out.push(f(t)));
    return out;
  }
  find(p: (t: T) => boolean): T | undefined {
    for (const t of this.items) {
      if (p(t)) {
        return t;
      }
    }
    return undefined;
  }
  reduce<R>(f: (a: R, t: T) => R, a: R): R {
    let acc = a;
    for (const t of this.items) {
      acc = f(acc, t);
    }
    return acc;
  }
}
class Link<T> {
  next: Link<T> | null = null;
  constructor(public value: T) {}
}
class Stack<T> {
  head: Link<T> | null = null;
  size = 0;
  push(v: T): void {
    const n = new Link(v);
    n.next = this.head;
    this.head = n;
    this.size++;
  }
  toArray(): T[] {
    const out: T[] = [];
    let c = this.head;
    while (c !== null) {
      out.push(c.value);
      c = c.next;
    }
    return out;
  }
}
class Opt<T> {
  constructor(public v: T | null) {}
  orElse(d: T): T {
    return this.v === null ? d : this.v;
  }
}
class V<T> {
  constructor(public v: T) {}
  kind(): string {
    const v = this.v;
    if (typeof v === "string") {
      return "s" + v.length;
    }
    if (typeof v === "number") {
      return "n";
    }
    return "o";
  }
}
class Reg<T> {
  static count = 0;
  static of<S>(s: S): Reg<S> {
    return new Reg(s);
  }
  constructor(public v: T) {
    Reg.count++;
  }
}
class F<T> {
  id = (x: T): T => x;
  constructor(public seed: T) {}
  run(): T {
    return this.id(this.seed);
  }
}
class P<T> {
  constructor(public a: T, public b: number) {}
}
function wrap<T>(t: T): Box<T> {
  return new Box(t);
}
function unwrap<T>(b: Box<T>): T {
  return b.get();
}
function opt(b: Box<number> | undefined): number {
  return (b?.get() ?? 0) + (b?.v ?? 0);
}
function main(): number {
  const b = new Box(1);
  const s = new Box<string>("a");
  check(b.get() === 1, 1);
  b.set(5);
  check(b.v === 5, 2);
  b.v = 7;
  check(b.get() + 1 === 8 && s.get().length === 1, 3);
  const m = new Box(2).map((x) => x * 3).map((x) => "n" + x);
  check(m.v === "n6", 4);
  check(s.conv(3)[0] === 3 && s.parse<number>("3") === 3, 5);
  check(s.own('"q"') === "q", 6);
  const h = new H({ n: 3, s: "x" });
  check(h.twice() === 6 && h.with({ n: 4, s: "y" }).s === "y" && h.v.n === 4, 7);
  const d = new D();
  d.add(1).add(2);
  const e = new D<string>().add("a");
  check(d.size === 2 && e.size === 1 && e.items[0] === "a", 8);
  const a = new A(1);
  a.v = 5;
  check(a.v === 5 && a.opt === undefined, 9);
  a.opt = 3;
  check((a.opt ?? 0) === 3, 10);
  const l = new List<number>();
  l.push(1);
  l.push(2);
  l.push(3);
  check(l.map((x) => x * 10).reduce((acc, x) => acc + x, 0) === 60, 11);
  check(l.find((x) => x > 1) === 2 && l.map((x) => "v" + x).items.join(",") === "v1,v2,v3", 12);
  const st = new Stack<string>();
  st.push("a");
  st.push("b");
  check(st.toArray().join("") === "ba" && st.size === 2, 13);
  check(new Opt<number>(null).orElse(5) === 5 && new Opt(7).orElse(5) === 7, 14);
  check(new V("ab").kind() === "s2" && new V(1).kind() === "n" && new V(true).kind() === "o", 15);
  Reg.of(1);
  new Reg("a");
  Reg.of<boolean>(true);
  check(Reg.count === 3, 16);
  const f = new F(5);
  check(f.run() === 5 && f.id(6) === 6, 17);
  check(unwrap(wrap(5)) === 5 && unwrap(wrap("x")) === "x", 18);
  check(opt(new Box(2)) === 4 && opt(undefined) === 0, 19);
  const bb = new Box(new Box(2));
  check(bb.get().get() === 2, 20);
  const p = new P("x", 2);
  const o = { ...p };
  const { a: pa, ...rest } = p;
  check(o.a === "x" && o.b === 2 && pa === "x" && rest.b === 2, 21);
  check(JSON.stringify(p) === '{"a":"x","b":2}', 22);
  const t = new Box<[number, string]>([1, "a"]);
  check(t.get()[1] === "a", 23);
  const n = new Box<number | null>(3);
  const x = n.get();
  check(x !== null && x + 1 === 4, 24);
  const bm = new Map<string, Box<boolean>>();
  bm.set("a", new Box(true));
  check(bm.get("a")?.v === true, 25);
  return failed;
}
