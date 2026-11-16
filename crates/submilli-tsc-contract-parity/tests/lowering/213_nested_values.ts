// result: 0
// Nested structural values (INT-019): a recursive object type read through
// its array field, and an array of arrays read and written.
type Node = { value: number; children: Node[] };
function sum(n: Node): number {
  let total = n.value;
  let i = 0;
  while (i < n.children.length) {
    total = total + sum(n.children[i]);
    i = i + 1;
  }
  return total;
}
function main(): number {
  const tree: Node = { value: 1, children: [{ value: 2, children: [] }, { value: 3, children: [{ value: 4, children: [] }] }] };
  if (sum(tree) !== 10) return 1;
  const grid = [[1, 2], [3, 4]];
  grid[1][0] = 5;
  if (grid[1][0] + grid[0][1] !== 7) return 2;
  return 0;
}
