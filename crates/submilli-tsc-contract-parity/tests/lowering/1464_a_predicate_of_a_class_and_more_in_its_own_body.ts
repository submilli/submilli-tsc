// result: some1,3,10,otrue23,3,s1,3,;some1,3,10,otrue23,3,s1,3,;x1;none,-1,-2,-,0,n,0,;none,-1,-2,-,0,n,0,;e
// A predicate that intersects its own class with an object type, called on
// `this` and on an instance (INT-461, I-648).
class Opt {
  v: number | undefined = 1;
  w = 2;
  isSome(): this is Opt & { v: number } { return this.v !== undefined; }
  isBare(): this is { v: number } { return this.v !== undefined; }
  get(): number { if (this.isSome()) { return this.v + this.w; } return -1; }
  bare(): number { if (this.isBare()) { const n: number = this.v; return n * 10; } return -2; }
  self(): string { if (this.isSome()) { const o: Opt = this; return "o" + (o === this) + o.w + this.get(); } return "-"; }
  arrow(): number { if (!this.isSome()) return 0; const f = () => this.w; return f() + this.v; }
  static as(o: Opt): o is Opt & { v: number } { return o.v !== undefined; }
  other(o: Opt): string { if (Opt.as(o)) { return "s" + o.v; } return "n"; }
  has(o: Opt & { v: number }): number { return o.v + o.w; }
  next(): (Opt & { v: number }) | null { return null; }
}
class Sub extends Opt { x = "x"; both(): string { return this.isSome() ? this.x + this.v : "e"; } }
function isV(o: Opt): o is Opt & { v: number } { return o.v !== undefined; }
function use(o: Opt): string { if (o.isSome()) { const n: number = o.v; return "some" + n; } return "none"; }
function all(o: Opt): string {
  return [use(o), o.get(), o.bare(), o.self(), o.arrow(), o.other(o), isV(o) ? o.has(o) : 0, o.next()].join();
}
function main(): string {
  const o = new Opt();
  const s = new Sub();
  const first = [all(o), all(s), s.both()].join(";");
  o.v = undefined;
  s.v = undefined;
  return [first, all(o), all(s), s.both()].join(";");
}
