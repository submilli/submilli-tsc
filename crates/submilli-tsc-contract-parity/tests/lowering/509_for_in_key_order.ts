// result: 0
// `for…in` (INT-022, row `for-in`) visits an object literal's keys in the
// order the literal wrote them, as `Object.keys` gives them. Upstream
// defect, row `sorted-keys` (SUB-2168): the back end gives them sorted by
// name.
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
  let out = "";
  for (const k in { b: 1, a: 2 }) out += k;
  check(out === "ba", 1);
  let keys = "";
  let key = "";
  for (key in { z: 1, y: 2, x: 3 }) keys += key;
  check(keys === "zyx", 2);
  return failed;
}
