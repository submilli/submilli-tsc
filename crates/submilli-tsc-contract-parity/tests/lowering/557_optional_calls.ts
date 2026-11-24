// result: 0
// Optional calls (INT-062): `f?.()` calls a function value that may be
// `undefined` or `null`, and gives `undefined` without evaluating the
// arguments where it is; `o.m?.()` calls an optional method of an object.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let evaluated = 0;
function arg(n: number): number {
  evaluated = evaluated + 1;
  return n;
}
interface Handlers {
  done?: (n: number) => number;
  name: string;
}
interface Shape {
  area?(): number;
}
function run(f: ((n: number) => number) | undefined, n: number): number | undefined {
  return f?.(arg(n));
}
function noHandlers(): Handlers | undefined {
  return undefined;
}
function noFunction(): (() => string) | null {
  return null;
}
function main(): number {
  check(run((n: number): number => n * 2, 3) === 6 && evaluated === 1, 1);
  check(run(undefined, 3) === undefined && evaluated === 1, 2);
  const h: Handlers = { done: (n: number): number => n + 1, name: "h" };
  const empty: Handlers = { name: "e" };
  check(h.done?.(1) === 2, 3);
  check(empty.done?.(1) === undefined, 4);
  const maybe = noHandlers();
  check(maybe?.done?.(1) === undefined, 5);
  const some: Handlers | undefined = h;
  check(some?.done?.(5) === 6, 6);
  const nothing = noFunction();
  check(nothing?.() === undefined, 7);
  // An optional method, called where the object has it.
  const square: Shape = { area: (): number => 4 };
  const blank: Shape = {};
  check(square.area?.() === 4, 8);
  check(blank.area?.() === undefined, 9);
  return failed;
}
