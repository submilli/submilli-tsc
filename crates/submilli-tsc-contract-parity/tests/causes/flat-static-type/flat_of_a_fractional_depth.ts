// result: undefined
// sites: 9
// A depth that is no integer: JavaScript truncates it (`0.5` runs as
// `0`, a copy of the array), and TypeScript's table of depths has no
// such level, so the call is typed flattened.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const xs: number[][] = [[1, 2], [3]];
  const ys = xs.flat(0.5);
  // (JavaScript: `[1, 2]`, an array, which is no index.)
  const first = ys[0];
  return String([10, 20, 30][first]);
}
