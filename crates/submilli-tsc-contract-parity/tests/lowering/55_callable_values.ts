// result: 0
// console: 12 3.5 true false
// A value of the global scope with a call signature is called.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(String(12) === "12", 1);
  check(String(true) === "true", 2);
  check(String("s") === "s", 3);
  check(Number("3.5") === 3.5, 4);
  check(Number("") === 0, 5);
  check(Boolean(1), 6);
  check(!Boolean(0), 7);
  check(Boolean("x"), 8);
  check(!Boolean(""), 9);
  check(String() === "", 10);
  check(Number() === 0, 11);
  check(!Boolean(), 12);
  console.log(String(12), Number("3.5"), Boolean(1), Boolean(0));
  return failed;
}
