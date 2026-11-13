// result: 0
// Recursive aliases of a script: a function type that returns itself,
// a union that holds arrays of itself, and a utility type applied to an
// alias inside its own definition (tsc accepts it; upstream's own front
// end does not, SUB-2154), each in signatures, calls and type arguments.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Counter = (by: number) => Counter;
type Nested = string[] | Nested[];
type Tree = { name: string; kids: Partial<Tree>[] };
type Grow<T> = { v: T; more: Grow<T[]> | null };
let total = 0;
function count(by: number): Counter {
  total = total + by;
  return count;
}
function id<T>(x: T): T {
  return x;
}
function show(n: Nested): string {
  return JSON.stringify(n);
}
function size(t: Tree | undefined): number {
  return 1;
}
function grown(g: Grow<number> | null): number {
  return 2;
}
function main(): number {
  const two = count(1);
  const three = two(2);
  three(3);
  check(total === 6, 1);
  const c: Counter = count;
  c(4);
  check(total === 10, 2);
  check(show("a,b".split(",")) === "[\"a\",\"b\"]", 3);
  check(size(undefined) === 1, 4);
  check(String(id<Tree | undefined>(undefined)) === "undefined", 5);
  check(grown(null) === 2, 6);
  check(String(id<Grow<string> | null>(null)) === "null", 7);
  const nested: Nested = id<Nested>("p,q".split(","));
  check(JSON.stringify(nested) === "[\"p\",\"q\"]", 8);
  const counter = id<Counter>(count);
  counter(5);
  check(total === 15, 9);
  return failed;
}
