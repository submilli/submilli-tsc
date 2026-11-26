// result: 0
// A member of a value that holds instances of several classes, or a
// class's instance beside other values (INT-065, D-444): each class's
// instances told apart by `instanceof`, a subclass's before its bases',
// the member read and called as the class's, by name, by a literal key,
// through an optional chain and a pattern; one generic class's
// instantiations (I-362) and a refined `this` (I-371).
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
  x: number = 1;
  a = 0;
  m(n: number): number {
    return n + this.x;
  }
  get g(): string {
    return "ga";
  }
}
class B {
  x: number = 2;
  b = 0;
  m(n: number): number {
    return n * this.x;
  }
  g: string = "gb";
}
class C extends A {
  override x: number = 3;
  override m(n: number): number {
    return -n;
  }
}
function read(u: A | B): number {
  return u.x * 10 + u.m(3);
}
function keyed(u: A | B): number {
  return u["x"];
}
function viaGetter(u: A | B): string {
  return u.g;
}
function ordered(u: A | B | C): number {
  return u.x;
}
function chained(u: A | B | undefined): number {
  return (u?.m(1) ?? 7) + (u?.x ?? 0);
}
function pattern(u: A | B): number {
  const { x } = u;
  let s = 0;
  for (const { x: y } of [u, u]) {
    s += y;
  }
  return x + s;
}
class E {
  kind: string = "e";
}
function mixed(r: E | { kind: string }): string {
  return r.kind;
}
class L {
  length: number = 7;
}
function primitive(u: L | string): number {
  return u.length;
}
class H {
  has(k: string): boolean {
    return k === "h";
  }
}
function builtIn(u: H | Map<string, number>, k: string): boolean {
  return u.has(k);
}
class F1 {
  f: (n: number) => number = (n) => n + 1;
}
class F2 {
  f: (n: number) => number = (n) => n * 2;
}
function field(u: F1 | F2): number {
  return u.f(5);
}
class O1 {
  m?(): number {
    return 1;
  }
}
class O2 {
  m?(): number {
    return 2;
  }
}
function optional(u: O1 | O2): number {
  return (u.m?.() ?? 9) * 10 + u.m!();
}
function maybe(u: O1 | O2 | undefined): number {
  return u?.m?.() ?? 5;
}
class G<T> {
  constructor(
    public v: T,
    public f: (t: T) => number,
  ) {}
}
function generic(c: G<number> | G<string>): number {
  const { v } = c;
  return (c.v === 1 ? 1 : 2) + (v === 1 ? 10 : 20);
}
class X extends G<number> {}
class Y extends G<string> {}
function subclasses(c: X | Y): number {
  return c.v === 1 ? 1 : 2;
}
class P {
  v = 1;
  c(o: (this & { extra?: number }) | P): number {
    const { v } = o;
    return v + o.v;
  }
}
class Q extends P {}
function main(): number {
  check(read(new A()) === 14 && read(new B()) === 26 && read(new C()) === 27, 1);
  check(keyed(new A()) === 1 && keyed(new B()) === 2, 2);
  check(viaGetter(new A()) === "ga" && viaGetter(new B()) === "gb", 3);
  check(ordered(new A()) === 1 && ordered(new B()) === 2 && ordered(new C()) === 3, 4);
  check(chained(new A()) === 3 && chained(new B()) === 4 && chained(undefined) === 7, 5);
  check(pattern(new A()) === 3 && pattern(new B()) === 6, 6);
  check(mixed(new E()) === "e" && mixed({ kind: "ok" }) === "ok", 7);
  check(primitive(new L()) === 7 && primitive("abc") === 3, 8);
  const map = new Map<string, number>();
  map.set("m", 1);
  check(builtIn(new H(), "h") && builtIn(map, "m") && !builtIn(map, "h"), 9);
  check(field(new F1()) === 6 && field(new F2()) === 10, 10);
  check(optional(new O1()) === 11 && optional(new O2()) === 22, 11);
  check(maybe(new O1()) === 1 && maybe(new O2()) === 2 && maybe(undefined) === 5, 15);
  const gn: G<number> = new G<number>(1, (t: number) => t);
  const gs: G<string> = new G<string>("a", (t: string) => t.length);
  check(generic(gn) === 11 && generic(gs) === 22, 12);
  check(subclasses(new X(1, (t: number) => t)) === 1 && subclasses(new Y("a", (t: string) => t.length)) === 2, 13);
  const p = new P();
  check(p.c(p) === 2 && p.c(new Q()) === 2, 14);
  return failed;
}
