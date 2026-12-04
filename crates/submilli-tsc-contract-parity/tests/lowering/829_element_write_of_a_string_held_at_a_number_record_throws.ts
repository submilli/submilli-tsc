// throws: TypeError
// console: before
// A string is a value of `{ [k: number]: string }`: the write of its
// element throws in strict code, as JavaScript's (INT-120).
function put(x: string[] | { [k: number]: string }, i: number): void { x[i] = "a"; }
function main(): number {
  const xs = ["p"];
  put(xs, 0);
  console.log("before");
  put("str", 0);
  console.log("after");
  return 0;
}
