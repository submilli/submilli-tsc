// result: 0
// Arguments a call leaves out are the parameters' defaults.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  const s = "abcabc";
  check(s.slice() === "abcabc", 1);
  check(s.slice(2) === "cabc", 2);
  check(s.slice(-2) === "bc", 3);
  check(s.indexOf("c") === 2, 4);
  check(s.lastIndexOf("c") === 5, 5);
  check(s.includes("ca"), 6);
  check(s.startsWith("abc"), 7);
  check(s.endsWith("abc"), 8);
  check(s.substring(4) === "bc", 9);
  check("x".padStart(3) === "  x", 10);
  check("x".padEnd(3) === "x  ", 11);
  check(s.substring() === "abcabc", 12);
  check(s.endsWith("ab", 5), 13);
  check((255).toString() === "255", 14);
  check((255).toString(16) === "ff", 15);
  check((1.005).toFixed() === "1", 16);
  check(parseInt("12") === 12, 17);
  check(parseInt("ff", 16) === 255, 18);
  return failed;
}
