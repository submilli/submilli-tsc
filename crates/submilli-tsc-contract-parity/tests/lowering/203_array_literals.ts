// result: 0
// Array literals with spread elements (INT-019): a spread copies the
// source's elements when it runs, and the elements run in source order.
let order = 0;
function at(step: number, v: number): number {
  order = order * 10 + step;
  return v;
}
function ordered(): number {
  return order;
}
function main(): number {
  const xs = [at(1, 1), at(2, 2), at(3, 3)];
  if (xs.length !== 3 || xs[0] !== 1 || xs[2] !== 3) return 1;
  if (ordered() !== 123) return 2;
  const ys = [0, ...xs, 4];
  if (ys.length !== 5 || ys[4] !== 4) return 3;
  xs[0] = 10;
  const copied = ys[1];
  if (copied !== 1) return 4;
  const empty: string[] = [];
  if (empty.length !== 0) return 5;
  const nested = [[1], [2, 3]];
  if (nested[1][1] !== 3) return 6;
  const strings = ["a", ...["b", "c"]];
  if (strings.join("") !== "abc") return 7;
  const mixed = [1, "s", true];
  if (mixed[1] !== "s") return 8;
  return 0;
}
