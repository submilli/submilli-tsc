// result: 0
// A field of an object whose type is an intersection with an array part,
// read as the object's element by a key that is a name (`o[K]`, INT-030's
// by-name element) or by a key of its literal type, gives the array
// (INT-031, review round 5). Until `00c48549` (INT-041's re-pin) the back
// end stopped with a type mismatch at the first read (SUB-2361, row
// `intersection-array-field`).
const K = "a";
function byName(o: { a: string[] & { e?: number } }): number { return o[K].length; }
function byKey(o: { a: string[] & { e?: number } }, k: "a"): number { return o[k].length; }
function byDot(o: { a: string[] & { e?: number } }): number { return o.a.length; }
function main(): number {
  const o: { a: string[] & { e?: number } } = { a: ["x", "y"] };
  let failed = 0;
  if (byDot(o) !== 2) {
    console.log(1);
    failed = failed === 0 ? 1 : failed;
  }
  if (byName(o) !== 2) {
    console.log(2);
    failed = failed === 0 ? 2 : failed;
  }
  if (byKey(o, "a") !== 2) {
    console.log(3);
    failed = failed === 0 ? 3 : failed;
  }
  return failed;
}
