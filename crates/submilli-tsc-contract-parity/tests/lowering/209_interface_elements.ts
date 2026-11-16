// result: 0
// Element reads and writes of the script's interfaces (INT-019): one of
// an index signature, read and written by its key's name, and one of a
// property, written by a literal key.
interface Dict { [key: string]: number }
interface Box { value: number }
function main(): number {
  const d: Dict = { a: 1 };
  d["b"] = 2;
  const k = "b";
  if (d[k] !== 2 || d.a !== 1) return 1;
  const b: Box = { value: 1 };
  b["value"] = 3;
  b.value = b["value"] + 1;
  if (b.value !== 4) return 2;
  return 0;
}
