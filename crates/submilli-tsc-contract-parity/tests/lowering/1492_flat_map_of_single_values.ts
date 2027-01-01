// result: 0
// The callback of `flatMap` gives an array, a read-only one, a single value, or
// one or the other (SUB-2923, INT-545): the elements of an array one by one, and
// any other result as one element. What it makes is the new array's alone.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Row {
  v: string | number;
}
const two: readonly number[] = [7, 8];
function main(): number {
  const xs = [1, 2, 3];
  check(JSON.stringify(xs.flatMap((x) => x * 2)) === "[2,4,6]", 1);
  check(JSON.stringify(xs.flatMap((x) => [x, x])) === "[1,1,2,2,3,3]", 2);
  check(JSON.stringify(xs.flatMap(() => two)) === "[7,8,7,8,7,8]", 3);
  check(JSON.stringify(xs.flatMap((x) => (x > 1 ? [x, x] : x))) === "[1,2,2,3,3]", 4);
  check(JSON.stringify(xs.flatMap((x) => (x > 1 ? [] : [[x]]))) === "[[1]]", 5);
  const rows: Row[] = xs.flatMap((x) => ({ v: "r" + x }));
  rows[0].v = 9;
  check(JSON.stringify(rows) === '[{"v":9},{"v":"r2"},{"v":"r3"}]', 6);
  const mixed: Row[] = xs.flatMap((x) => (x > 2 ? [{ v: "a" }, { v: "b" }] : { v: "c" }));
  mixed[3].v = 1;
  check(JSON.stringify(mixed) === '[{"v":"c"},{"v":"c"},{"v":"a"},{"v":1}]', 7);
  const words: readonly string[] = ["a b", "c"];
  check(words.flatMap((w) => w.split(" ")).join() === "a,b,c", 8);
  check(words.flatMap((w) => w.length).join() === "3,1", 9);
  return failed;
}
