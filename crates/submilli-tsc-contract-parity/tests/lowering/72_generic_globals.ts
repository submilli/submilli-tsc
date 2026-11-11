// result: 0
// console: 3 three
// Generic calls at the top level and into globals.
function id<T>(x: T): T {
  return x;
}
function size<T extends string>(x: T): number {
  return x.length;
}
let n = id(3);
const s = id("three");
const len = size(s);
console.log(n, s);
function main(): number {
  n = id(n) + len;
  assert(n === 8, "eight");
  assert(s === "three");
  return n - 8;
}
