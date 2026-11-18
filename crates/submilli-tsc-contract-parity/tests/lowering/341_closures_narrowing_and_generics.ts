// result: 0
// Reads the checker narrowed inside a closure, a closure in a generic
// function (the type parameters in scope are its `runtime_generics`), a
// closure passed to a method of the global scope and to a function of the
// script, and a closure a field holds (INT-021).
function wrap<T>(v: T): () => T {
  return () => v;
}
function pair<A, B>(a: A, b: B): () => [A, B] {
  const make = (): [A, B] => [a, b];
  return make;
}
function apply(f: (x: number) => number, v: number): number {
  return f(v);
}
function size(x: string | number): number {
  if (typeof x === "string") {
    const len = (): number => x.length;
    return len();
  }
  const same = (): number => x;
  return same();
}
type Ops = { inc: (n: number) => number; name: string };
function main(): number {
  if (wrap(7)() !== 7 || wrap("ab")().length !== 2) return 1;
  const p = pair(1, "x")();
  if (p[0] !== 1 || p[1] !== "x") return 2;
  if (apply((x) => x * 2, 4) !== 8) return 3;
  let total = 0;
  const xs = [1, 2, 3];
  xs.forEach((x) => {
    total = total + x;
  });
  if (total !== 6) return 4;
  if (size("abc") !== 3 || size(5) !== 5) return 5;
  const ops: Ops = { inc: (n) => n + 1, name: "ops" };
  if (ops.inc(1) !== 2) return 6;
  const maybe: (() => number) | undefined = xs.length > 0 ? () => 9 : undefined;
  if (maybe !== undefined && maybe() !== 9) return 7;
  return 0;
}
