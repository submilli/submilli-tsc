// result: 0
// A regex match array's own fields read by name through a type
// parameter's value (`o[k]`, tsc's `O[K]`, INT-031) give their values, as
// `m.index` and `m.input` do (review round 1). Until `00c48549`
// (INT-041's re-pin) the back end read them as `undefined` (SUB-2360, row
// `generic-match-array-field`).
function get<O, K extends keyof O>(o: O, k: K): O[K] { return o[k]; }
function main(): number {
  const m = "ab".match(new RegExp("b"));
  if (m === null) return 9;
  let failed = 0;
  if (get(m, "index") !== 1) {
    console.log(1);
    failed = failed === 0 ? 1 : failed;
  }
  if (get(m, "input") !== "ab") {
    console.log(2);
    failed = failed === 0 ? 2 : failed;
  }
  if (get(m, 0) !== "b") {
    console.log(3);
    failed = failed === 0 ? 3 : failed;
  }
  return failed;
}
