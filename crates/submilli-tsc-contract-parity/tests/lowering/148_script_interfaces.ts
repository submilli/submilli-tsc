// result: 0
// A script's own interfaces with a call signature: a script function
// held at a callable interface and called through it, generic and not,
// and an interface as a type parameter's bound.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Op {
  (x: number): number;
}
interface Mapper<T> {
  (x: T): T;
}
function double(x: number): number {
  return x * 2;
}
function shout(x: string): string {
  return x.toUpperCase();
}
function apply(op: Op, x: number): number {
  return op(x);
}
function applyTo<T>(f: Mapper<T>, x: T): T {
  return f(x);
}
function twice<F extends Op>(f: F, x: number): number {
  return f(f(x));
}
function main(): number {
  check(apply(double, 3) === 6, 1);
  check(applyTo<string>(shout, "ab") === "AB", 2);
  check(twice(double, 1) === 4, 3);
  const op: Op = double;
  check(op(5) === 10, 4);
  return failed;
}
