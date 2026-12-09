// result: 0
// I-680 (INT-142, D-784): an element read keyed by a module-level binding
// TypeScript narrows (`leaves[key]`, `key: string | null` tested), which it
// names by the binding, is narrowed by the binding's tests as a constant key.
class Leaf { z: number | null = 3; }
const key: string | null = "k";
let other: string | null = "k";
function read(): number {
  const leaves: Record<string, Leaf> = { k: new Leaf() };
  if (key !== null && leaves[key] !== undefined && leaves[key].z !== null) {
    const n: number = leaves[key].z;
    return n;
  }
  return 0;
}
function readLet(): number {
  const leaves: Record<string, Leaf> = { k: new Leaf() };
  if (other !== null && leaves[other] !== undefined) {
    return leaves[other].z ?? 1;
  }
  return 0;
}
function main(): number {
  let failures = 0;
  if (read() !== 3) failures++;
  if (readLet() !== 3) failures++;
  return failures;
}
