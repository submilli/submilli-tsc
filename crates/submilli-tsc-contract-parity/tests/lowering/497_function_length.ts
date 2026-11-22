// result: 0
// A function's `length` (INT-053): the prelude's `Function#length`, its
// parameters before the first defaulted or rest one, of a declaration, an
// arrow function, a function expression, a method, a value held at a
// function type (the function's own), a type parameter's value, an
// interface's value with a call signature, a call's result, and a union of
// a string and a function, each value its own, and of a constructor of
// the global scope (a construct signature).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function add(a: number, b: number): number {
  return a + b;
}
function greet(name: string, greeting: string = "hi"): string {
  return greeting + name;
}
interface NumFn {
  (x: number): number;
}
function lengthOf<F extends (x: number) => number>(f: F): number {
  return f.length;
}
function either(x: string | ((a: number, b: number) => number)): number {
  return x.length;
}
function make(): (a: number, b: number, c: number) => number {
  return (a: number, b: number, c: number): number => a + b + c;
}
function main(): number {
  check(add.length === 2, 1);
  check(greet.length === 1, 2);
  const count = (...xs: number[]): number => xs.length;
  const pick = function (a: string, b: number = 1, ...rest: string[]): string {
    return a;
  };
  const none = (): number => 0;
  check(count.length === 0 && pick.length === 1 && none.length === 0, 3);
  const wide: (a: number, b: number, c: number) => number = add;
  check(wide.length === 2, 4);
  const shape = { area(w: number, h: number): number { return w * h; } };
  check(shape.area.length === 2, 5);
  check(lengthOf((x: number): number => x) === 1, 6);
  const n: NumFn = (x: number): number => x;
  check(n.length === 1, 7);
  check(make().length === 3, 8);
  check(either("abc") === 3 && either(add) === 2, 9);
  const fns: ((a: number, b: number) => number)[] = [add, (x: number): number => x];
  check(fns.map((f) => f.length).join(",") === "2,1", 10);
  const encoder: typeof TextEncoder = TextEncoder;
  check(encoder.length === 0, 11);
  return failed;
}
