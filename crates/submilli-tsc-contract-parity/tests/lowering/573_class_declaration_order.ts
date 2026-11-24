// result: 0
// Where a class is declared (INT-024, D-414): a function that constructs
// it, run by a statement before the declaration, throws `ReferenceError`
// as JavaScript's class does before its declaration; after the
// declaration it runs; a static initializer calls a static method
// declared after it, and a field initializer a function of the script.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function makePoint(): number {
  return new Point(1, 2).sum();
}
let early = "";
try {
  makePoint();
  early = "ran";
} catch (e) {
  early = e instanceof ReferenceError ? "reference" : "other";
}
function seed(): number {
  return 5;
}
class Point {
  static readonly origin: number = Point.zero();
  z: number = seed();
  constructor(public x: number, public y: number) {}
  static zero(): number {
    return 0;
  }
  sum(): number {
    return this.x + this.y + this.z;
  }
}
const late = makePoint();
function main(): number {
  check(early === "reference", 1);
  check(late === 8 && Point.origin === 0, 2);
  return failed;
}
