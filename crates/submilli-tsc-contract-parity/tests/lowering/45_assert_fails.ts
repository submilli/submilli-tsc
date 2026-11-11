// throws: the sum is wrong
// console: before
function main(): number {
  console.log("before");
  assert(1 + 1 === 3, "the sum is wrong");
  console.log("after");
  return 0;
}
