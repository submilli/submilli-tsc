// result: 0
// A method call through a generic intersection's interface constraint
// (`x.m()` of a `T & { e?: number }`, `T extends M`; I-186, INT-042): the
// field's function read through the value's view as its constraint, then
// called; and a field's function so (`x.a()`, `T extends { a: () =>
// number }`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface M {
  m(n: number): number;
}
function method<T extends M>(x: T & { e?: number }): number {
  return x.m(4) + (x.e ?? 0);
}
function field<T extends { a: () => number }>(x: T & { e?: number }): number {
  return x.a();
}
function dispatched<T extends { toFixed(): string }>(x: (T & { e?: number }) | number): string {
  return x.toFixed();
}
interface F {
  toFixed: () => string;
}
function interfaceField<T extends F>(x: (T & { e?: number }) | number): string {
  return x.toFixed();
}
function twoReadings<T extends M>(x: (T & { e?: number }) | { m: (n: number) => number }): number {
  return x.m(2);
}
function main(): number {
  check(method({ m: (n: number) => n * 3, e: 1 }) === 13, 1);
  check(method({ m: (n: number) => n - 1 }) === 3, 2);
  check(field({ a: () => 7 }) === 7, 3);
  check(dispatched({ toFixed: () => "o" }) === "o" && dispatched(1.5) === "2", 4);
  check(interfaceField({ toFixed: () => "i" }) === "i" && interfaceField(1.5) === "2", 5);
  check(twoReadings({ m: (n: number) => n * 5 }) === 10, 6);
  return failed;
}
