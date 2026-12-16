// result: 2|7|5|3|1,2|2|2|3|3
// Rest parameters of a type parameter's type through flows (INT-050):
// a generic function among the packed arguments (at a bound that holds no
// function), a tuple of a plain function called by its element, a generic closure at a rest of `T`, a closure
// that keeps its packed arguments, the generic function as a value, at
// a plain function type of a tuple's rest, and tuple spreads.
function count<T extends unknown[]>(...a: T): number {
  return a.length;
}
function id<U>(x: U): U {
  return x;
}
function first<T extends [(x: number) => number]>(...a: T): number {
  return a[0](7);
}
function inc(x: number): number {
  return x;
}
function call<T extends unknown[]>(f: (...args: T) => number, ...args: T): number {
  return f(...args);
}
function apply<T extends unknown[], R>(f: (...args: T) => R, ...args: T): R {
  return f(...args);
}
function add(a: number, b: number): number {
  return a + b;
}
function wrap<T extends unknown[]>(...args: T): () => T {
  return () => args;
}
function take(k: (...a: [number, number]) => number): number {
  return k(1, 2);
}
function main(): string {
  const g = count;
  const xs: [number, string, boolean] = [1, "a", true];
  const ys: [number, string] = [1, "a"];
  return (
    count(id, 1) + "|" + first(inc) + "|" + call(<U>(...x: U[]): number => 5, "a") + "|" +
    apply((...p: [number, number]): number => add(...p), 1, 2) + "|" + String(wrap(1, 2)()) + "|" +
    g(1, 2) + "|" + take(count) + "|" + count(...xs) + "|" + count(0, ...ys)
  );
}
