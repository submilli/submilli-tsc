// result: 0
// Reads and writes of the fields of the script's own object types
// (INT-019): an interface, an alias of an object type, an object type
// written in place, a nested field, an optional field.
interface Box { value: number; label?: string }
type Pair = { left: Box; right: Box };
function total(pair: Pair): number {
  return pair.left.value + pair.right.value;
}
function main(): number {
  const pair: Pair = { left: { value: 1 }, right: { value: 2, label: "r" } };
  if (total(pair) !== 3) return 1;
  pair.left.value = 5;
  if (total(pair) !== 7) return 2;
  pair.right = { value: 10 };
  if (total(pair) !== 15) return 3;
  if (pair.left.label !== undefined) return 4;
  const point: { x: number; y: number } = { x: 1, y: 2 };
  point.y = point.x + point.y;
  if (point.y !== 3) return 5;
  const bracket = { k: 4 };
  if (bracket["k"] !== 4) return 6;
  bracket["k"] = 6;
  if (bracket.k !== 6) return 7;
  return 0;
}
