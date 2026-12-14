// result: 0
// A function held at an interface with a call signature (INT-053, I-131):
// a property of an interface type with a call signature called through
// it, of one receiver or a union's, asserted present, narrowed, of a
// generic call signature, of a constructor of the global scope, of a type
// parameter bounded by such an interface, in a dispatch group with its
// argument held; and a closure read back from a `Record` of such an
// interface, which its runtime test holds through the function carrier
// (I-131). An interface with a call signature beside fields, which this
// script held before, is row `function-expando`'s error in `submilli`
// mode since PRF-013 (O-84, STC0054): its parts left the script (checks
// 1 to 5 and 16; the lowering's tree of it is
// `crates/submilli-tsc/tests/lowering_functions_as_objects.rs`'s).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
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
  id: Id;
  s: StringConstructor;
}
function double(x: number): number {
  return x * 2;
}
function ofEither(o: { f: NumFn; a: 1 } | { f: NumFn; b: 2 }): number {
  return o.f(3);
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
  const h: H = { f: double, g: double, id: <T>(x: T): T => x, s: String };
  check(h.f(2) === 4, 6);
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
  return failed;
}
