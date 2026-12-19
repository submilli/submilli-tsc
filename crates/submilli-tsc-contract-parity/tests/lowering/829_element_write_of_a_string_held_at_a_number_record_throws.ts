// throws: TypeError
// console: before
// A string is a value of `{ [k: number]: string }`: the write of its
// element throws in strict code, as JavaScript's (INT-120). The string
// reaches the record by a cast (PRF-020, D-933: O-22 rejects the implicit
// view; the cast keeps the run).
function put(x: string[] | { [k: number]: string }, i: number): void { x[i] = "a"; }
function main(): number {
  const xs = ["p"];
  put(xs, 0);
  console.log("before");
  // (PRF-020, D-933: O-22 rejects the implicit view; the cast keeps the run)
  put("str" as unknown as { [k: number]: string }, 0);
  console.log("after");
  return 0;
}
