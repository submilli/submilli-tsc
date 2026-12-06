// result: 0
// `x instanceof Object` of the global scope's `Object` (INT-071, D-731,
// I-593): true of every object and function (but JavaScript's objects of
// a null prototype, script 898), false of every primitive value, the
// value evaluated once. (The prelude's `ObjectConstructor`
// declares no construct signature, so the pin reports TS2359, which the
// directive suppresses: I-593's upstream note.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let runs = 0;
function once(x: unknown): unknown {
  runs = runs + 1;
  return x;
}
function isObject(x: unknown): boolean {
  // @ts-ignore
  return x instanceof Object;
}
class C {}
function main(): number {
  check(isObject({}), 1);
  check(isObject([1]), 2);
  check(isObject(() => 1), 3);
  check(isObject(new C()), 4);
  check(isObject(new Map<string, number>()), 5);
  check(!isObject(null), 6);
  check(!isObject(undefined), 7);
  check(!isObject(1), 8);
  check(!isObject("s"), 9);
  check(!isObject(true), 10);
  check(!isObject(1n), 11);
  // @ts-ignore
  check(once({}) instanceof Object, 12);
  check(runs === 1, 13);
  const c = new C();
  // @ts-ignore
  check(c instanceof Object, 14);
  // @ts-ignore
  const n: number = [1] instanceof Object ? 1 : 2;
  check(n === 1, 15);
  check(isObject(/a/), 16);
  check(isObject(new Error("e")), 17);
  return failed;
}
