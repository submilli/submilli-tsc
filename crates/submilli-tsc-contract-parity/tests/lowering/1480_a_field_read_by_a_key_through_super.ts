// result: 98fundefinedtrueundefined; undefinedundefinedundefinedtd7; ks1; vundefinednf; undefinedundefined1; 11,12; 5g; 5; MissingValueError; k!nk!k; 6w; none4; none1; ci; abc; 112
// A base's field read by a key through `super`: no prototype has one, so
// JavaScript reads `undefined` where TypeScript types the field, a read that
// finds no value (row `missing-value`, I-3326, D-1933); and the call by `?.`
// of a local that holds such a read (I-3566).
class A { m(): number { return 5; } }
class B<T> extends A {
  x = 1;
  u: number | undefined = 3;
  o: { a: number } = { a: 1 };
  f: () => number = () => 4;
  t: T;
  "dash-ed" = 1;
  7 = 8;
  constructor(t: T, public q: string = "z") { super(); this.t = t; }
}
class C<T> extends B<T> { override x = 5; }
abstract class Shape { abstract sides: number; }
class Square extends Shape { override sides = 4; }
class Failure extends Error { extra = 1; }
let ran = 0;
function key(): "x" { ran += 1; return "x"; }
let order = "";
function functionKey(): "f" { order += "k"; return "f"; }
class D extends C<string> {
  tests(): string { return `${super["x"] ?? 9}${super["x"] || 8}${super["x"] ? "t" : "f"}${typeof super["x"]}${super["x"] === undefined}${super["u"]}`; }
  members(): string { return `${super["o"]?.a}${super["q"]?.length}${super["f"]?.()}${super["t"] ?? "t"}${super["dash-ed"] ?? "d"}${super[7] ?? "7"}`; }
  keys(): string { const k = "x" as const; return `${super[k] ?? "k"}${super[key()] ?? "s"}${ran}`; }
  local(): string { const v = super["x"]; const f = super["f"]; return `${v ?? "v"}${typeof v}${f?.() ?? "nf"}`; }
  place(): string { const h: { v: number | undefined } = { v: super["x"] }; const a: (number | undefined)[] = [super["x"]]; return `${h.v}${a[0]}${a.length}`; }
  arrow(): string { return [1, 2].map((n): number => n + (super["x"] ?? 10)).join(","); }
  get got(): string { return `${this.x}${super["x"] ?? "g"}`; }
  method(): number { return super["m"](); }
  uses(): string {
    try { return String(super["x"] + 1); } catch (error) { return error instanceof Error ? error.name : "?"; }
  }
  called(): string { try { super[functionKey()](); } catch { order += "!"; } return order + (super[functionKey()]?.() ?? "n") + order; }
  written(): string { super["x"] = 6; return `${this.x}${super["x"] ?? "w"}`; }
}
class E extends Square { read(): string { return `${super["sides"] ?? "none"}${this.sides}`; } }
class F extends Failure { read(): string { return `${super["extra"] ?? "none"}${this.extra}`; } }
class G extends B<number> { v: string; w = super["x"] ?? "i"; constructor() { super(1); this.v = `${super["x"] ?? "c"}`; } }
function local(xs: (() => number)[], r: Record<string, () => number>): string {
  const first = xs[0];
  const [head] = xs;
  let named = r["f"];
  return `${first?.() ?? "a"}${head?.() ?? "b"}${named?.() ?? "c"}`;
}
function main(): string {
  const d = new D("tt");
  return [
    d.tests(), d.members(), d.keys(), d.local(), d.place(), d.arrow(), d.got, String(d.method()), d.uses(), d.called(), d.written(),
    new E().read(), new F("m").read(), new G().v + String(new G().w), local([], {}), local([() => 1], { f: () => 2 }),
  ].join("; ");
}
