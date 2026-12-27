// result: 5
// The path is tested inside the `try` block, after its call, and read
// after the `finally` block: past the `finally`, the `try` block ended
// normally, so no call ran between the test and the read. TypeScript
// keeps the narrowing (the reduce label keeps the block's normal end),
// and so does `submilli` mode (row `path-narrowing-across-calls`, O-136).
type Box = { v: number | null };
let c = true;
function g(): void {}
function f(o: Box): number {
  try {
    g();
    if (o.v === null) {
      throw new Error("x");
    }
  } finally {
    c = false;
  }
  return o.v + 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
