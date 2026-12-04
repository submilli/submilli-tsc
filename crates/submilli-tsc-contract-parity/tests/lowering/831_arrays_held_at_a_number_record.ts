// result: 0
// An array is a value of `{ [n: number]: string }` (I-299): held at the
// record type, beside a string, it reads its elements by index.
type Dict = { [n: number]: string };
function at(o: string | Dict, i: number): string { return o[i]; }
function plain(o: Dict, i: number): string { return o[i]; }
function pattern(o: Dict, i: number): string { const { [i]: c = "d" } = o; return c; }
function main(): number {
  const held: Dict[] = [["x", "y"], { 1: "z" }];
  if (at(held[0], 1) !== "y") { return 1; }
  if (at(held[1], 1) !== "z") { return 2; }
  if (at("ab", 0) !== "a") { return 3; }
  if (plain(held[0], 0) !== "x") { return 4; }
  if (plain(held[1], 1) !== "z") { return 5; }
  if (pattern(held[0], 1) !== "y") { return 6; }
  if (pattern(held[1], 0) !== "d") { return 7; }
  return 0;
}
