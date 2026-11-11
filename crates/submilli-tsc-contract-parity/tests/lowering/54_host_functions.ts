// result: 0
// The host package's functions, which the global scope holds.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(parseInt("42", 10) === 42, 1);
  check(parseInt("101", 2) === 5, 2);
  check(parseInt("7 apples", 10) === 7, 3);
  check(parseFloat("2.5") === 2.5, 4);
  check(parseFloat("1e3") === 1000, 5);
  check(isNaN(parseInt("x", 10)), 6);
  check(encodeURIComponent("a b&c") === "a%20b%26c", 7);
  check(decodeURIComponent("a%20b") === "a b", 8);
  check(encodeURI("a b/c") === "a%20b/c", 9);
  check(decodeURI("a%20b") === "a b", 10);
  check(encodeURIComponent(12) === "12", 11);
  check(encodeURIComponent(true) === "true", 12);
  return failed;
}
