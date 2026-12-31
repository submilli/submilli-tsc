// result: 0
// A key of several names off a union with a type parameter (INT-098, I-600,
// I-601): each name's member, as its property access reads it, beside an
// interface, another type parameter, a built-in class and a script's class;
// in an element, a pattern's computed key with a default and without, and a
// destructuring assignment.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface I { size: number; has: number }
interface Maybe { size?: number; has?: number }
class D { size = 7; has = 8; }
function beside<T extends I>(m: T | I, k: "size" | "has"): number {
  return m[k];
}
function both<T extends I, U extends I>(m: T | U, k: "size" | "has"): number {
  return m[k];
}
function kind<T extends I>(m: T | Set<string>, k: "size" | "has"): string {
  return typeof m[k];
}
function field<T extends I>(m: T | D, k: "size" | "has"): number {
  return m[k];
}
function taken<T extends I>(m: T | I, k: "size" | "has"): number {
  const { [k]: v } = m;
  return v;
}
function assigned<T extends I>(m: T | I, k: "size" | "has"): number {
  let v = 0;
  ({ [k]: v } = m);
  return v;
}
function parameter<T extends I>(m: T | D, k: "size" | "has", { [k]: v } = m): number {
  return v;
}
function defaulted<T extends Maybe>(m: T | Maybe, k: "size" | "has"): number {
  const { [k]: v = 9 } = m;
  return v;
}
function view<T extends I>(m: (T & { c: 1 }) | I, k: "size" | "has"): number {
  const { [k]: v } = m;
  return m[k] + v;
}
function main(): number {
  const o = { size: 1, has: 2 };
  check(beside(o, "size") === 1 && beside(o, "has") === 2, 1);
  check(both(o, "size") === 1 && both(o, "has") === 2, 2);
  check(kind(new Set<string>(), "size") + kind(new Set<string>(), "has") === "numberfunction", 3);
  check(kind(o, "size") + kind(o, "has") === "numbernumber", 4);
  check(field(o, "has") === 2 && field(new D(), "has") === 8 && field(new D(), "size") === 7, 5);
  check(taken(o, "size") === 1 && taken(o, "has") === 2, 6);
  check(assigned(o, "size") === 1 && assigned(o, "has") === 2, 7);
  check(parameter(o, "size") === 1 && parameter(new D(), "has") === 8, 8);
  check(defaulted({ size: 1 }, "size") === 1 && defaulted({ size: 1 }, "has") === 9, 9);
  check(view(o, "has") === 4, 10);
  return failed;
}
