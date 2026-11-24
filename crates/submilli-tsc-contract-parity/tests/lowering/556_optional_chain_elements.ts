// result: 0
// Optional element accesses (INT-062): `xs?.[i]` reads the element of
// an array, a tuple, a record and a string; a key after a `?.` that found
// no value is not evaluated.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let keys = 0;
function key(k: number): number {
  keys = keys + 1;
  return k;
}
function main(): number {
  const xs: number[] | undefined = [10, 20];
  const none: number[] | undefined = undefined;
  check(xs?.[1] === 20, 1);
  check(none?.[1] === undefined, 2);
  check(xs?.[key(0)] === 10 && keys === 1, 3);
  check(none?.[key(0)] === undefined && keys === 1, 4);
  const pair: [string, number] | null = ["a", 2];
  check(pair?.[0] === "a" && pair?.[1] === 2, 5);
  const record: Record<string, number> | undefined = { a: 1 };
  check(record?.["a"] === 1, 6);
  const text: string | undefined = "xyz";
  check(text?.[2] === "z", 7);
  const grid: number[][] | undefined = [[1, 2], [3]];
  check(grid?.[1]?.[0] === 3, 8);
  check(grid?.[0]?.[1] === 2, 9);
  return failed;
}
