// result: 0
// A script's own aliases: of a primitive, a union, an array, a function
// type and a generic function type, holding the values TypeScript lets
// into them.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Name = string;
type Id = number | string;
type Words = string[];
type Op = (x: number) => number;
type Map1<T> = (x: T) => T;
type Pair<A, B> = (a: A, b: B) => A;
function double(x: number): number {
  return x * 2;
}
function shout(x: string): string {
  return x.toUpperCase();
}
function first(a: string, b: number): string {
  return a;
}
function apply(op: Op, x: number): number {
  return op(x);
}
function applyTo<T>(f: Map1<T>, x: T): T {
  return f(x);
}
function show(id: Id): string {
  return String(id);
}
function count(words: Words): number {
  return words.length;
}
function greet(name: Name): Name {
  return name.concat("!");
}
function main(): number {
  check(apply(double, 4) === 8, 1);
  check(applyTo<string>(shout, "a") === "A", 2);
  check(applyTo(double, 5) === 10, 3);
  check(show(1) === "1", 4);
  check(show("x") === "x", 5);
  check(count("a,b,c".split(",")) === 3, 6);
  check(greet("bo") === "bo!", 7);
  const f: Pair<string, number> = first;
  check(f("p", 1) === "p", 8);
  const words: Words = "x y".split(" ");
  check(JSON.stringify(words) === "[\"x\",\"y\"]", 9);
  return failed;
}
