// result: 0
// Spreads (INT-019): of an object type that may be `undefined`, which
// copies nothing then; of a `Record`; and of a string into an array,
// collected by `Array.from` first.
type Opts = { a: number; b?: string };
function merge(o: Opts | undefined): number {
  const m = { a: 0, b: "d", ...o };
  return m.a;
}
function main(): number {
  if (merge(undefined) !== 0) return 1;
  if (merge({ a: 5 }) !== 5) return 2;
  const r: Record<string, number> = { x: 1 };
  const s = { ...r };
  if (s["x"] !== 1) return 3;
  const chars = [..."ab"];
  if (chars.length !== 2 || chars[1] !== "b") return 4;
  return 0;
}
