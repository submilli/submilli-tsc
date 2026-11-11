// result: 0
// console: 12 text true
// console: 12
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function show(value: unknown): unknown {
  console.log(value);
  return value;
}
function main(): number {
  const n = JSON.parse("12");
  const s = JSON.parse("\"text\"");
  const b = JSON.parse("true");
  console.log(n, s, b);
  const again = show(n);
  check(String(again) === "12", 1);
  check(String(s) === "text", 2);
  check(Number.isInteger(n), 3);
  check(!Number.isInteger(s), 4);
  return failed;
}
