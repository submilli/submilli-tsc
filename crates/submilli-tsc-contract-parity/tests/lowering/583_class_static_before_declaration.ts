// result: 0
// A static method called through a function that a statement before the
// class's declaration runs throws `ReferenceError`, as JavaScript's class
// does; after the declaration it runs (INT-024, D-414).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function early(): number { return Late.make(); }
let threw = false;
try {
  early();
} catch (e) {
  threw = e instanceof ReferenceError;
}
class Late {
  static base: number = 7;
  static make(): number { return Late.base + 1; }
}
const after = early();
function main(): number {
  check(threw, 1);
  check(after === 8, 2);
  return failed;
}
