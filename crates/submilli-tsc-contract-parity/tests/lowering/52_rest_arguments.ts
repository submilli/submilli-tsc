// result: 0
// console:
// console: one
// console: 1 2 3 4 5 6 7 8
// The arguments of a rest parameter are packed into its array, none included.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(Math.max() === -Infinity, 1);
  check(Math.min() === Infinity, 2);
  check(Math.max(7) === 7, 3);
  check(Math.hypot(3, 4) === 5, 4);
  check(Math.hypot() === 0, 5);
  check(Math.max(1, 2, 3, 4, 5, 6, 7, 8, 9, 10) === 10, 6);
  check("a".concat() === "a", 7);
  check("a".concat("b", "c", "d") === "abcd", 8);
  check(String.fromCharCode(72, 105) === "Hi", 9);
  check(String.fromCharCode() === "", 10);
  console.log();
  console.log("one");
  console.log(1, 2, 3, 4, 5, 6, 7, 8);
  return failed;
}
