// result: 3,2,6,5,2,3,3,3,3,3,3,2,3,7
// Calls of `flat` whose type is the value's (row `flat-static-type`'s
// other side, PRF-007): with no depth, with `0`, with a type parameter's
// depth that no caller can give `-1`, with the default depth written as a
// type argument, with a depth that may be `undefined` and is `1`
// otherwise, of elements no level flattens at a depth of type `number`,
// and of a method named `flat` that the script declares, called with `-1`;
// of arrays whose elements are arrays, primitives, a union of both, a
// tuple's, and objects with a required member that no array has (beside a
// `length`).
interface Own {
  flat(depth: -1): number;
}
interface Point {
  x: number;
}
interface Named {
  name: string;
  length: number;
}
function oneOrNone<D extends 0 | 1>(xs: number[][], d: D): number {
  return xs.flat(d).length;
}
function oneOrUndefined(n: number): 1 | undefined {
  return n > 0 ? 1 : undefined;
}
function main(): string {
  const xs: number[][] = [[1, 2], [3]];
  let d = -1;
  d = d * 1;
  const copy = [4, 5].flat(d);
  const own: Own = { flat: (depth: -1) => depth + 6 };
  const mixed: (number | number[])[] = [1, [2, 3]];
  const pair: [number[], string[]] = [[1], ["a", "b"]];
  const points: Point[][] = [[{ x: 1 }], [{ x: 2 }]];
  const deep: number[][][] = [[[1], [2]], [[3]]];
  const named: Named[] = [{ name: "n", length: 7 }];
  const parts = [
    xs.flat().length,
    xs.flat(0).length,
    copy[0] + copy.length,
    own.flat(-1),
    oneOrNone(xs, 0),
    oneOrNone(xs, 1),
    xs.flat<number[][], 1>().length,
    xs.flat(oneOrUndefined(0)).length,
    xs.flat(oneOrUndefined(1)).length,
    mixed.flat().length,
    pair.flat().length,
    points.flat()[1].x,
    deep.flat(2).length,
    named.flat()[0].length,
  ];
  return parts.join(",");
}
