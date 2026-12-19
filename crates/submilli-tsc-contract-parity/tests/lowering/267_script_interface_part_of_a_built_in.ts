// result: 0
// A field of the script's interface in an intersection with a built-in
// part, read by name, by `.` and by a literal key, on a built-in array
// value (INT-030, review round 13): JavaScript reads the array's own
// property, absent here. Until `00c48549` (INT-041's re-pin) the back
// end stopped the read with a cast failure (SUB-2341's form, fixed there;
// row `built-in-expando-property`).
interface I { tag?: string }
function g(x: number[] & I): string | undefined {
  return x.tag ?? x["tag"];
}
function main(): number {
  // (PRF-020, D-933) declared at the intersection: a `number[]` value lacks
  // the optional member it would be held at.
  const a: number[] & I = [1, 2, 3];
  if (g(a) !== undefined) return 1;
  return 0;
}
