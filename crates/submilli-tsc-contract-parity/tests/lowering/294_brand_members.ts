// result: 0
// A member of a branded primitive's other part (INT-033, I-170): read as
// JavaScript reads it, the primitive's property, `undefined`, after the
// receiver. (Its required form, of the type `undefined`:
// `1053_reads_of_a_required_brands_members.ts`, row `brand-member`.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Id = string & { __brand?: "id" };
type N = number & { __brand?: "n" };
interface O { a?: number }
function brand(b: Id): string { return String(b.__brand); }
function byKey(b: Id): string { return String(b["__brand"]); }
function own(b: Id): number { return b.length; }
function iface(x: string & O): number { return x.a ?? 7; }
function num(b: N): string { return String(b.__brand); }
function bound<T extends Id>(x: T): string { return String(x.__brand).concat(String(x.length)); }
function either(b: Id | number): string { return typeof b === "string" ? String(b.__brand) : "n"; }
let count = 0;
function make(): Id { count = count + 1; return "z"; }
function main(): number {
  check(brand("xy") === "undefined", 1);
  check(byKey("xy") === "undefined", 2);
  check(own("xy") === 2, 3);
  check(iface("q") === 7, 4);
  check(num(5) === "undefined", 5);
  check(either("q") === "undefined" && either(2) === "n", 6);
  check(bound("abc") === "undefined3", 8);
  const v = make().__brand;
  check(v === undefined && count === 1, 7);
  return failed;
}
