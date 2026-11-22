// result: 0
// A function held at an interface with a call signature and members
// (INT-053, I-131): its `length` read through the interface and the
// function called, held, returned at the interface, through a generic
// function and a closure's result, and at an optional member it does not
// have; and a property of an interface type with a call signature called
// through it, of one receiver or a union's, asserted present, narrowed, of
// a generic call signature, of a constructor of the global scope, of a
// type parameter bounded by such an interface, in a dispatch group with
// its argument held; and a closure read back from a `Record` of such an
// interface, which its runtime test holds through the function carrier
// (I-131). The
// operator rejects an interface with a call signature plus fields in
// `submilli` mode (O-84, row `function-expando`, PRF-001's rule); the
// lowering expresses it.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface WithLen {
  (x: number): number;
  readonly length: number;
}
interface Opt {
  (x: number): number;
  tag?: string;
}
interface NumFn {
  (x: number): number;
}
interface Id {
  <T>(x: T): T;
}
interface H {
  f: NumFn;
  g?: NumFn;
  w: WithLen;
  id: Id;
  s: StringConstructor;
}
function double(x: number): number {
  return x * 2;
}
function ofEither(o: { f: NumFn; a: 1 } | { f: NumFn; b: 2 }): number {
  return o.f(3);
}
function id<T>(x: T): T {
  return x;
}
interface StrAt {
  (i: number): string;
}
let log = "";
function at(v: number): number {
  log = log + "n" + String(v);
  return v;
}
function dispatched(x: string | { charAt: StrAt }): string {
  return x.charAt(at(1));
}
function bound<F extends NumFn>(o: { f: F }): number {
  return o.f(5);
}
function viaConstructor<F extends StringConstructor>(o: { f: F }): string {
  return o.f(12);
}
function main(): number {
  const s: WithLen = double;
  check(s.length === 1 && s(4) === 8, 1);
  const t = id(s);
  check(t(5) === 10 && t.length === 1, 2);
  const mk: () => WithLen = () => double;
  check(mk()(6) === 12, 3);
  const o: Opt = double;
  check(o.tag === undefined && o(2) === 4, 4);
  const all: WithLen[] = [s, (x: number): number => x];
  check(all.map((f) => f(3)).join(",") === "6,3", 5);
  const h: H = { f: double, g: double, w: double, id: <T>(x: T): T => x, s: String };
  check(h.f(2) === 4 && h.w(3) === 6 && h.w.length === 1, 6);
  check(h.g!(4) === 8, 7);
  if (h.g) {
    check(h.g(5) === 10, 8);
  }
  check(h.id(3) === 3 && h.id("a") === "a", 9);
  check(h.s(12) === "12", 10);
  check(ofEither({ f: double, a: 1 }) === 6 && ofEither({ f: (x: number): number => x, b: 2 }) === 3, 11);
  check(dispatched("ab") + dispatched({ charAt: (i: number): string => "o" + String(i) }) === "bo1", 12);
  check(log === "n1n1", 13);
  check(bound({ f: double }) === 10 && viaConstructor({ f: String }) === "12", 14);
  const r: Record<string, NumFn> = { a: (x: number): number => x + 1 };
  check(r.a!(1) === 2 && r["a"]!(2) === 3, 15);
  const lens: Record<string, WithLen> = { d: double };
  const d = lens.d;
  check(d !== undefined && d(3) === 6 && d.length === 1, 16);
  return failed;
}
