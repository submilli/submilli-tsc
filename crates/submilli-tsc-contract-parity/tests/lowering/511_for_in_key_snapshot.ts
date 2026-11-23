// result: 0
// `for…in` (INT-022) over the keys `Object.keys` gives before the loop
// starts (row `for-in`, the operator's O-57: a `for…of` over
// `Object.keys`): a key the body deletes or an array's element it removes
// before the key is reached is still visited, where JavaScript skips it
// (JavaScript gives "a" for the first loop and "01" for the second; the
// row states this one). A key the body adds is not visited, as JavaScript
// may do.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  const o: { a?: number; b?: number } = { a: 1, b: 2 };
  let out = "";
  for (const k in o) {
    delete o.b;
    out += k;
  }
  check(out === "ab", 1);
  const xs = [1, 2, 3];
  out = "";
  for (const k in xs) {
    if (k === "0") xs.pop();
    out += k;
  }
  check(out === "012", 2);
  const r: Record<string, number> = { p: 1 };
  out = "";
  for (const k in r) {
    r["q"] = 2;
    out += k;
  }
  check(out === "p", 3);
  return failed;
}
