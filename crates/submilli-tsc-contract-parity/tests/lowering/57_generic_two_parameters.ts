// result: 0
// console: 1 two
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function first<A, B>(a: A, b: B): A {
  return a;
}
function second<A, B>(a: A, b: B): B {
  return b;
}
function count<A, B>(a: A, b: B, n: number): number {
  return n + 1;
}
function main(): number {
  const x = first(1, "two");
  const y = second(1, "two");
  check(x === 1, 1);
  check(y === "two", 2);
  check(first("s", false) === "s", 3);
  check(second("s", false) === false, 4);
  check(count(1, "x", 41) === 42, 5);
  check(first<number, string>(3, "t") === 3, 6);
  console.log(x, y);
  return failed;
}
