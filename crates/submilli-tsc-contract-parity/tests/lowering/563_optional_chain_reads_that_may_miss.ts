// result: 0
// An optional chain whose last step reads an element or a key that may
// be missing (INT-062): JavaScript gives `undefined` there, as it does
// where the `?.` finds no value; the chain's type admits it, so the read
// is no missing read (row `missing-value`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function rec(present: boolean): Record<string, number> | undefined {
  return present ? { a: 1 } : undefined;
}
function list(present: boolean): number[] | null {
  return present ? [1, 2] : null;
}
function main(): number {
  check(rec(true)?.["a"] === 1, 1);
  check(rec(true)?.["zz"] === undefined, 2);
  check(rec(false)?.["a"] === undefined, 3);
  check(rec(true)?.zz === undefined, 4);
  check(list(true)?.[5] === undefined, 5);
  check(list(true)?.[1] === 2, 6);
  check((rec(true)?.["zz"] ?? 7) === 7, 7);
  check(String(list(false)?.[0]) === "undefined", 8);
  return failed;
}
