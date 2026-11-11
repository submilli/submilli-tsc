// result: 0
// console: top
// console: hello
// console: 1 two true
// console:
// console: 3.5 -1 false
console.log("top");
function negate(on: boolean): boolean {
  return !on;
}
function main(): number {
  console.log("hello");
  console.log(1, "two", true);
  console.log();
  const n = 3.5;
  const off = negate(true);
  console.log(n, -1, off);
  return 0;
}
