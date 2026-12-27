// result: 2:1|2,2:1|2,3:1|2,4,a5,3,2:1,1:2,1:b,b:1,a|b,1:2:3,z:z,2:a
// `concat` of an array that is one element, written `[row]` or as a spread
// (row `concat-array-element`, O-251), and of arrays of elements; a tuple's
// elements in another order as a new array or tuple, and in place where they
// are of one type (row `tuple-element-order`, O-252). PRF-052.
function shape(rows: number[][]): string {
  return String(rows.length) + ":" + rows[rows.length - 1].join("|");
}
function append(xs: (string | number[])[], item: string | number[]): number {
  return [...xs, item].length;
}
function main(): string {
  const rows: number[][] = [[0]];
  const row = [1, 2];
  const range: [number, number] = [1, 2];
  const pair: [number, string] = [1, "b"];
  const swapped: [string, number] = [pair[1], pair[0]];
  const low: [number, number, number] = [3, 1, 2];
  const both: [string, string] = ["a", "b"];
  const copy = pair.toReversed();
  low.sort((a, b) => a - b);
  range.reverse();
  const wide: (string | number)[] = ["a"];
  const names: [string, string] = ["b", "a"];
  names.fill("z");
  return [
    shape(rows.concat([row])), shape([...rows, row]), shape(rows.concat([[5]], [row])),
    String([1].concat([2, 3], 4).length), wide.concat(5).join(""), String(append(["a"], "b") + 1),
    range.join(":"), range.toReversed().join(":"), pair.join(":"), swapped.join(":"),
    both.toSorted().join("|"), low.join(":"), names.join(":"), String(copy.length) + ":a",
  ].join(",");
}
