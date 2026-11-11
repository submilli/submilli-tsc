// result: 0
// console: 7 seven
// console: logged true
// console: undefined
// Function values over a type parameter, values of a type parameter
// passed to the global scope, and type arguments that are interfaces.
import { stat, writeText } from "submilli:fs";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function apply<T>(f: (x: T) => T, x: T): T {
  return f(x);
}
function twice<T>(f: (x: T) => T, x: T): T {
  return f(f(x));
}
function inc(n: number): number {
  return n + 1;
}
function shout(s: string): string {
  return s.toUpperCase();
}
function show<T>(x: T): T {
  console.log("logged", x);
  return x;
}
function id<T>(x: T): T {
  return x;
}
function noop(): void {}
function main(): number {
  check(apply(inc, 1) === 2, 1);
  check(twice(inc, 5) === 7, 2);
  check(apply(shout, "a") === "A", 3);
  check(twice(shout, "seven") === "SEVEN", 4);
  console.log(twice(inc, 5), id("seven"));
  check(show(true), 5);
  id(console).log(noop());
  check(id(Number).isInteger(3), 6);
  writeText("g.txt", "abc");
  check(id(stat("g.txt")).size === 3, 7);
  const held: unknown = id<unknown>(4);
  check(String(held) === "4", 8);
  return failed;
}
