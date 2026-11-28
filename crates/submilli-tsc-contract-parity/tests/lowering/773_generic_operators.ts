// result: 0
// Operators on values a type parameter's bound decides (INT-088, D-523):
// an operand of a union that holds a type parameter's value is read
// through the union's base constraint (I-216, I-402), a compound
// assignment's target too; a concatenation of a generic intersection's
// value is a string concatenation (I-217).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function times<T extends number>(x: number | T): number {
  return x * 2;
}
function addTo<T extends number>(t: number | T): number {
  let n = 1;
  n += t;
  return n;
}
function step<T extends number>(t: T): number {
  let x: number | T = t;
  x += 1;
  return x;
}
function orElse<T extends number>(t: T): number {
  return (t || 5) + (t ?? 6);
}
interface P {
  a: number;
  b: string;
}
function keyed<K extends "a">(p: P, k: K): number {
  return (p[k] || 5) + (p[k] ?? 6);
}
function less<T extends number>(a: T | 5, b: T): boolean {
  return a < b;
}
function join<T extends string>(a: T | "x", b: string): string {
  return a + b;
}
function bang<T extends string>(t: T & { b?: 1 }): string {
  return t + "!";
}
type B<T> = T & { b?: 1 };
function aliased<T extends string>(t: B<T>): string {
  return t + "!";
}
function asserted<T extends string | undefined>(t: T): string {
  return t! + "x";
}
function main(): number {
  check(times(3) === 6, 1);
  check(addTo(3) === 4, 2);
  check(step(2) === 3, 3);
  check(orElse(0) === 5, 4);
  check(orElse(2) === 4, 5);
  check(keyed({ a: 0, b: "" }, "a") === 5, 6);
  check(keyed({ a: 3, b: "" }, "a") === 6, 7);
  check(less(3, 2) === false && less(1, 2) === true, 8);
  check(join("a", "b") === "ab" && join("x", "") === "x", 9);
  check(bang("a") === "a!", 10);
  check(aliased("q") === "q!", 11);
  check(asserted("a") === "ax", 12);
  return failed;
}
