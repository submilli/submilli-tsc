// result: 0
// console: HELLO, WORLD 12
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  const s = "Hello, World";
  check(s.length === 12, 1);
  check(s.toUpperCase() === "HELLO, WORLD", 2);
  check(s.toLowerCase() === "hello, world", 3);
  check("  pad  ".trim() === "pad", 4);
  check(s.charAt(4) === "o", 5);
  check(s.indexOf("World", 0) === 7, 6);
  check(s.includes("lo, W", 0), 7);
  check(s.startsWith("Hell", 0), 8);
  check(s.endsWith("World", 12), 9);
  check(s.slice(7, 12) === "World", 10);
  check(s.substring(0, 5) === "Hello", 11);
  check("ab".repeat(3) === "ababab", 12);
  check("7".padStart(3, "0") === "007", 13);
  check("7".padEnd(3, "!") === "7!!", 14);
  check(s.lastIndexOf("o", 11) === 8, 15);
  check(s.charCodeAt(0) === 72, 16);
  check("  x ".trimStart() === "x ", 17);
  check("  x ".trimEnd() === "  x", 18);
  check("a".localeCompare("b") < 0, 19);
  check(!s.includes("xyz", 0), 20);
  console.log(s.toUpperCase(), s.length);
  return failed;
}
