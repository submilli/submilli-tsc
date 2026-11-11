// result: 0
// console: 1 text true
// console: text
// Values held, passed and returned as unknown.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
let held: unknown = 1;
function keep(value: unknown): unknown {
  held = value;
  return held;
}
function main(): number {
  let u: unknown = 1;
  const s: unknown = "text";
  const b: unknown = true;
  console.log(u, s, b);
  u = "text";
  console.log(u);
  check(String(keep(u)) === "text", 1);
  check(String(held) === "text", 2);
  check(String(keep(2)) === "2", 3);
  check(Number.isInteger(held), 4);
  check(Boolean(keep(true)), 5);
  check(!Boolean(keep(0)), 6);
  return failed;
}
