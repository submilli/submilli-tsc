// result: 0
// A string and an array held at a script's own interface, as TypeScript
// lets them (a value with the interface's members): a property read and
// a method called through the interface.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Lengthy {
  readonly length: number;
}
interface Upper {
  toUpperCase(): string;
}
function len(x: Lengthy): number {
  return x.length;
}
function up(x: Upper): string {
  return x.toUpperCase();
}
function main(): number {
  check(len("abc") === 3, 1);
  check(len("a,b".split(",")) === 2, 2);
  check(up("ab") === "AB", 3);
  return failed;
}
