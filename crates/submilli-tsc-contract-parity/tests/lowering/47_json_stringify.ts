// result: 0
// console: 12.5 "a \"quoted\" word" true false
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function text(flag: boolean, count: number, word: string): string {
  return JSON.stringify(flag).concat(JSON.stringify(count), JSON.stringify(word));
}
function main(): number {
  const n = JSON.stringify(12.5);
  const s = JSON.stringify("a \"quoted\" word");
  const t = JSON.stringify(true);
  const f = JSON.stringify(1 > 2);
  check(text(true, 3, "w") === "true3\"w\"", 7);
  check(n === "12.5", 1);
  check(s.length === 19, 2);
  check(t === "true", 3);
  check(f === "false", 4);
  check(JSON.stringify(0 - 0) === "0", 5);
  check(JSON.stringify("") === "\"\"", 6);
  console.log(n, s, t, f);
  return failed;
}
