// result: 0
// console: 1 s true
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function id<T>(x: T): T {
  return x;
}
function main(): number {
  const a = id(1);
  const b = id("s");
  const c = id(true);
  const d = id<number>(2.5);
  const e = id<string>("typed");
  let n = 4;
  n = id(n);
  check(a === 1, 1);
  check(b === "s", 2);
  check(c, 3);
  check(d === 2.5, 4);
  check(e === "typed", 5);
  check(n === 4, 6);
  check(id(id(id(7))) === 7, 7);
  check(id("abc").length === 3, 8);
  console.log(a, b, c);
  return failed;
}
