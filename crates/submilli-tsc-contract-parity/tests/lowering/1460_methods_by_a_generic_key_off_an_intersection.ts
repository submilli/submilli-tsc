// result: 0
// A member named by a key of a type parameter off an intersection with a
// class (I-604, INT-459): a method called, or tested, keeps its receiver, and
// a field is read. (The method kept as a value is refused, D-433.)
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
class D {
  least = 2;
  has(n: number): boolean {
    return n > this.least;
  }
}
type Has = { has(n: number): boolean };
function called<K extends "has", T extends Has>(s: T & D, k: K, n: number): boolean {
  return s[k](n);
}
function tested<K extends "has", T extends Has>(s: T & D, k: K): string {
  return s[k] ? typeof s[k] : "no";
}
function field<K extends "least", T extends { least: number }>(s: T & D, k: K): number {
  const g = s[k];
  return g;
}
function written<K extends "least", T extends { least: number }>(s: T & D, k: K): number {
  s[k] = 7 as (T & D)[K];
  return s[k];
}
function plain<K extends "has", T extends Has>(s: T & Has, k: K): string {
  const g = s[k];
  return typeof g;
}
function main(): number {
  const d = new D();
  check(1, `${called(d, "has", 1)} ${called(d, "has", 3)}`, "false true");
  check(2, tested(d, "has"), "function");
  check(3, `${field(d, "least")}`, "2");
  check(4, `${written(d, "least")} ${d.least}`, "7 7");
  check(5, plain({ has: (n) => n > 0 }, "has"), "function");
  return failed;
}
