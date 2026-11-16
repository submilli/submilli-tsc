// result: 0
// A field of the script's interface in an intersection with a built-in
// part, read by name, by `.` and by a literal key, on a built-in array
// value (INT-030, review round 13): JavaScript reads the array's own
// property, absent here. The back end at the pin stops the read with a
// cast failure (SUB-2357, row `built-in-expando-property`).
interface I { tag?: string }
function g(x: number[] & I): string | undefined {
  return x.tag ?? x["tag"];
}
function main(): number {
  const a = [1, 2, 3];
  if (g(a) !== undefined) return 1;
  return 0;
}
