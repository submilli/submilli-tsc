// result: 0
// console: starting
// console: SHOUT 5
// console: done 3
// Calls into the global scope at the top level, in order.
console.log("starting");
const upper = "shout".toUpperCase();
let length = upper.length;
console.log(upper, length);
assert(length === 5, "the length");
length = Math.min(length, 3);
console.log("done", length);
function main(): number {
  assert(upper === "SHOUT");
  return length - 3;
}
